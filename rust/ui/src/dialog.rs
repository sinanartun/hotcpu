//! Small windows with a heading, texts and up to two buttons. Everything in them is a control of
//! Windows, so the keyboard and screen readers work as everywhere.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use hotcpu_core::theme::{Color, Theme};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

use crate::menu::colorref;
use crate::screens;
use crate::window::{Handler, Window};

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(String),
    Text(String, Color),
    /// From 0 to 1, or nothing while the end is not known.
    Progress(Option<f64>),
    Link(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    pub title: String,
    pub blocks: Vec<Block>,
    /// The main button.
    pub accept: Option<String>,
    /// The other button. The Esc key and the cross in the title do the same.
    pub close: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Accept,
    Close,
    Link,
}

pub struct Options {
    pub theme: &'static Theme,
    pub is_right_to_left: bool,
    /// Of the texts, at 96 DPI.
    pub width: i32,
    /// Stays in front, without taking the keyboard from the window in use.
    pub is_notice: bool,
    /// Whether the Enter key presses the main button. If not, it has to be chosen on purpose.
    pub enter_accepts: bool,
}

const CLASS: PCWSTR = w!("HotCPU.Dialog");
/// Sent to the window itself, so that a control is never destroyed while it still handles a click.
const PRESSED: u32 = WM_APP + 1;

const ACCEPT: i32 = IDOK.0;
const CLOSE: i32 = IDCANCEL.0;
const LINK: i32 = 100;

// Sizes at 96 DPI.
const SIDE: i32 = 20;
const TOP: i32 = 18;
const BOTTOM: i32 = 16;
const BUTTON_GAP: i32 = 8;

/// Closes when dropped.
pub struct Dialog {
    window: Window,
    state: Rc<State>,
}

struct State {
    options: Options,
    on_event: Box<dyn Fn(Event)>,
    dpi: Cell<i32>,
    content: RefCell<Option<Content>>,
    controls: RefCell<Vec<Control>>,
    tools: RefCell<Option<Tools>>,
    /// Gets the keyboard when the window does.
    focus: Cell<HWND>,
}

#[derive(Clone, Copy)]
struct Control {
    window: HWND,
    id: i32,
    color: Color,
    is_progress: bool,
}

/// What GDI needs, for one size of the screen.
struct Tools {
    regular: HFONT,
    bold: HFONT,
    underlined: HFONT,
    background: HBRUSH,
}

impl Tools {
    fn new(dpi: i32, theme: &Theme) -> Self {
        let font = |points: f64, weight: FONT_WEIGHT, underline: bool| {
            // SAFETY: plain values and a constant name.
            unsafe {
                CreateFontW(
                    -(points * f64::from(dpi) / 72.0).round() as i32,
                    0,
                    0,
                    0,
                    weight.0 as i32,
                    0,
                    underline.into(),
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    0,
                    w!("Segoe UI"),
                )
            }
        };
        Self {
            regular: font(9.0, FW_NORMAL, false),
            bold: font(13.0, FW_BOLD, false),
            underlined: font(9.0, FW_NORMAL, true),
            // SAFETY: no preconditions.
            background: unsafe { CreateSolidBrush(colorref(theme.background)) },
        }
    }
}

impl Drop for Tools {
    fn drop(&mut self) {
        for tool in [self.regular.into(), self.bold.into(), self.underlined.into(), self.background.into()] {
            // SAFETY: created by `new` and no longer used.
            let _ = unsafe { DeleteObject(tool) };
        }
    }
}

impl Dialog {
    /// Opens it in the middle of the main screen. `on_event` may drop the dialog.
    pub fn open(options: Options, content: Content, on_event: impl Fn(Event) + 'static) -> Result<Self> {
        let is_notice = options.is_notice;
        // Windows then puts everything in the window the other way round, the title too.
        let mirrored =
            if options.is_right_to_left { WS_EX_LAYOUTRTL | WS_EX_NOINHERITLAYOUT } else { WINDOW_EX_STYLE(0) };
        let front = if is_notice { WS_EX_TOPMOST } else { WINDOW_EX_STYLE(0) };
        let state = Rc::new(State {
            options,
            on_event: Box::new(on_event),
            dpi: Cell::new(96),
            content: RefCell::default(),
            controls: RefCell::default(),
            tools: RefCell::default(),
            focus: Cell::default(),
        });
        let screen = screens::all().first().map(|screen| screen.working).unwrap_or_default();
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
        let ex_style = WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT | mirrored | front;
        // On the main screen at once, so that Windows reports its DPI.
        let handler = Rc::clone(&state) as Rc<dyn Handler>;
        let window = Window::new(CLASS, handler, style, ex_style, (screen.x, screen.y, 100, 100))?;
        let dialog = Self { window, state };
        let handle = dialog.window.handle();
        let is_dark = BOOL::from(dialog.state.options.theme.is_dark);
        // SAFETY: the window is ours and the value lives for the length of the call.
        unsafe {
            dialog.state.dpi.set(GetDpiForWindow(handle) as i32);
            // Windows 10 before 2004 does not know it.
            let _ = DwmSetWindowAttribute(
                handle,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const is_dark).cast(),
                size_of::<BOOL>() as u32,
            );
            set_icon(handle);
        }
        dialog.set(content);

        let mut size = RECT::default();
        // SAFETY: as above.
        unsafe {
            GetWindowRect(handle, &mut size)?;
            let (width, height) = (size.right - size.left, size.bottom - size.top);
            let (x, y) = (screen.x + (screen.width - width) / 2, screen.y + (screen.height - height) / 2);
            SetWindowPos(handle, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE)?;
            let _ = ShowWindow(handle, if is_notice { SW_SHOWNOACTIVATE } else { SW_SHOW });
        }
        if !is_notice {
            dialog.activate();
        }
        Ok(dialog)
    }

    /// Shows other contents. The window keeps its place and grows or shrinks.
    pub fn set(&self, content: Content) {
        self.state.set(self.window.handle(), content);
    }

    pub fn activate(&self) {
        // SAFETY: the window is ours.
        unsafe {
            let _ = SetForegroundWindow(self.window.handle());
        }
    }
}

/// For the message loop: the Tab, Enter and Esc keys. Says whether the message is done.
pub fn handles(message: &MSG) -> bool {
    // SAFETY: plain questions about a window; the buffer is as long as said.
    unsafe {
        let window = GetAncestor(message.hwnd, GA_ROOT);
        let mut name = [0u16; 32];
        let length = GetClassNameW(window, &mut name) as usize;
        let name = &name[..length];
        let ours = [CLASS, crate::settings::CLASS, crate::settings::PUBLISH_CLASS];
        let is_ours = ours.iter().any(|class| *name == *class.as_wide());
        is_ours && IsDialogMessageW(window, message).as_bool()
    }
}

impl State {
    fn px(&self, size: i32) -> i32 {
        size * self.dpi.get() / 96
    }

    fn set(&self, window: HWND, content: Content) {
        let before = self.content.replace(Some(content.clone()));
        if before.as_ref() == Some(&content) {
            return;
        }
        // Only the bar moves: the rest stays, with the keyboard focus.
        let without_progress = |content: &Content| {
            let mut content = content.clone();
            content.blocks.iter_mut().for_each(|block| {
                if let Block::Progress(part) = block {
                    *part = part.map(|_| 0.0);
                }
            });
            content
        };
        if before.is_some_and(|before| without_progress(&before) == without_progress(&content)) {
            let bar = self.controls.borrow().iter().find(|control| control.is_progress).map(|control| control.window);
            let part =
                content.blocks.iter().find_map(|block| if let Block::Progress(part) = block { *part } else { None });
            if let (Some(bar), Some(part)) = (bar, part) {
                send(bar, PBM_SETPOS, (part * 100.0) as usize, 0);
            }
            return;
        }
        self.build(window);
    }

    /// Makes all controls anew.
    fn build(&self, window: HWND) {
        let Some(content) = self.content.borrow().clone() else { return };
        let old = self.controls.take();
        // SAFETY: the windows are ours.
        let had_focus = unsafe {
            let focus = GetFocus();
            for control in &old {
                let _ = DestroyWindow(control.window);
            }
            old.iter().any(|control| control.window == focus)
        };
        let tools = Tools::new(self.dpi.get(), self.options.theme);
        let (regular, bold, underlined) = (tools.regular, tools.bold, tools.underlined);
        *self.tools.borrow_mut() = Some(tools);

        let (theme, width) = (self.options.theme, self.px(self.options.width));
        let is_rtl = self.options.is_right_to_left;
        let text_style = SS_NOPREFIX | if is_rtl { SS_RIGHT } else { 0 };
        let mut controls = Vec::new();
        let mut add = |class: PCWSTR, text: &str, font: HFONT, style: u32, id: i32, color: Color, area: RECT| {
            let reading = if is_rtl { WS_EX_RTLREADING } else { WINDOW_EX_STYLE(0) };
            // SAFETY: the parent is our window, and the texts live for the length of the call.
            let control = unsafe {
                CreateWindowExW(
                    reading,
                    class,
                    &HSTRING::from(text),
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    Some(window),
                    Some(HMENU(id as usize as *mut _)),
                    GetModuleHandleW(None).ok().map(Into::into),
                    None,
                )
            };
            let Ok(control) = control else { return HWND::default() };
            send(control, WM_SETFONT, font.0 as usize, 0);
            controls.push(Control { window: control, id, color, is_progress: class == PROGRESS_CLASSW });
            control
        };
        let area =
            |x: i32, y: i32, width: i32, height: i32| RECT { left: x, top: y, right: x + width, bottom: y + height };

        let left = self.px(SIDE);
        let mut y = self.px(TOP);
        for block in &content.blocks {
            match block {
                Block::Heading(text) | Block::Text(text, _) => {
                    let (font, color) = match block {
                        Block::Text(_, color) => (regular, *color),
                        _ => (bold, theme.text),
                    };
                    let height = measure(text, font, Some(width)).cy;
                    add(w!("STATIC"), text, font, text_style, 0, color, area(left, y, width, height));
                    y += height + self.px(10);
                }
                Block::Progress(part) => {
                    y += self.px(2);
                    let marquee = if part.is_none() { PBS_MARQUEE } else { 0 };
                    let bar = area(left, y, width, self.px(16));
                    let bar = add(PROGRESS_CLASSW, "", regular, marquee, 0, theme.text, bar);
                    let colors = colorref(theme.accent).0 as usize | (colorref(theme.selection).0 as usize) << 32;
                    // SAFETY: the procedure removes itself with the bar, and the timer ends with it.
                    unsafe {
                        let _ = SetWindowSubclass(bar, Some(paint_bar), BAR, colors);
                        match part {
                            Some(part) => send(bar, PBM_SETPOS, (part * 100.0) as usize, 0),
                            None => _ = SetTimer(Some(bar), BAR, 30, None),
                        }
                    }
                    y += self.px(16 + 10);
                }
                Block::Link(text) => {
                    let size = measure(text, underlined, None);
                    let place = area(left, y, size.cx.min(width) + 2, size.cy);
                    let style = BS_OWNERDRAW as u32 | WS_TABSTOP.0;
                    watch(add(w!("BUTTON"), text, underlined, style, LINK, theme.accent, place));
                    y += size.cy + self.px(8);
                }
            }
        }

        let button_size = |text: &str| {
            let need = measure(text, regular, None);
            (self.px(96).max(need.cx + self.px(24)), need.cy + self.px(14))
        };
        let buttons: Vec<_> = [(ACCEPT, &content.accept), (CLOSE, &content.close)]
            .into_iter()
            .filter_map(|(id, text)| Some((id, text.as_ref()?, button_size(text.as_ref()?))))
            .collect();
        let mut accept = None;
        if !buttons.is_empty() {
            y += self.px(8);
            let gaps = self.px(BUTTON_GAP) * (buttons.len() as i32 - 1);
            let mut x = left + width - buttons.iter().map(|(_, _, size)| size.0).sum::<i32>() - gaps;
            for &(id, text, size) in &buttons {
                let style = BS_OWNERDRAW as u32 | WS_TABSTOP.0;
                let button = add(w!("BUTTON"), text, regular, style, id, theme.text, area(x, y, size.0, size.1));
                watch(button);
                accept.get_or_insert((button, id));
                x += size.0 + self.px(BUTTON_GAP);
            }
            y += buttons.iter().map(|(_, _, size)| size.1).max().unwrap_or(0);
        }
        *self.controls.borrow_mut() = controls;

        let mut size = RECT { left: 0, top: 0, right: width + 2 * left, bottom: y + self.px(BOTTOM) };
        // SAFETY: the window is ours.
        unsafe {
            let _ = SetWindowTextW(window, &HSTRING::from(&content.title));
            let style = WINDOW_STYLE(GetWindowLongPtrW(window, GWL_STYLE) as u32);
            let ex_style = WINDOW_EX_STYLE(GetWindowLongPtrW(window, GWL_EXSTYLE) as u32);
            let _ = AdjustWindowRectExForDpi(&mut size, style, false, ex_style, self.dpi.get() as u32);
            let (width, height) = (size.right - size.left, size.bottom - size.top);
            let _ = SetWindowPos(window, None, 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = InvalidateRect(Some(window), None, true);
            // The main button, unless it has to be chosen on purpose.
            let first = accept.filter(|&(_, id)| id != ACCEPT || self.options.enter_accepts);
            let close =
                || self.controls.borrow().iter().find(|control| control.id == CLOSE).map(|control| control.window);
            self.focus.set(first.map(|(button, _)| button).or_else(close).unwrap_or_default());
            if had_focus {
                let _ = SetFocus(Some(window));
            }
        }
    }

    fn draw_button(&self, item: &DRAWITEMSTRUCT) {
        let theme = self.options.theme;
        let id = item.CtlID as i32;
        let is_hot = is_hot(item.hwndItem);
        let is_pressed = item.itemState.0 & ODS_SELECTED.0 != 0;
        let (face, text, border) = match id {
            ACCEPT => (theme.accent, contrast_text(theme.accent), theme.accent),
            CLOSE => (theme.surface, theme.text, theme.border),
            _ => (theme.background, if is_hot { theme.text } else { theme.accent }, theme.background),
        };
        let shade = if is_pressed { 0.2 } else { 0.1 };
        let face = if id != LINK && (is_hot || is_pressed) { face.blend(text, shade) } else { face };
        let font = match (&*self.tools.borrow(), id) {
            (Some(tools), LINK) => tools.underlined,
            (Some(tools), _) => tools.regular,
            _ => return,
        };
        let mut caption = window_text(item.hwndItem);
        let mut area = item.rcItem;
        let reading = if self.options.is_right_to_left { DT_RTLREADING } else { DRAW_TEXT_FORMAT(0) };
        // SAFETY: Windows gave the device context for this drawing; the tools are ours.
        unsafe {
            fill(item.hDC, &area, border);
            let line = self.px(1).max(1);
            let inner = if id == LINK { area } else { inset(area, line) };
            fill(item.hDC, &inner, face);
            let before = SelectObject(item.hDC, font.into());
            SetBkMode(item.hDC, TRANSPARENT);
            SetTextColor(item.hDC, colorref(text));
            let format = DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX | reading;
            DrawTextW(item.hDC, &mut caption, &mut area, format);
            SelectObject(item.hDC, before);
            if item.itemState.0 & ODS_FOCUS.0 != 0 && item.itemState.0 & ODS_NOFOCUSRECT.0 == 0 {
                SetTextColor(item.hDC, colorref(text));
                SetBkColor(item.hDC, colorref(face));
                let mark = if id == LINK { item.rcItem } else { inset(item.rcItem, self.px(3)) };
                let _ = DrawFocusRect(item.hDC, &mark);
            }
        }
    }
}

impl Handler for State {
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match message {
            WM_COMMAND => {
                let mut id = i32::from(w.0 as u16);
                // The Enter key arrives as the main button, whichever button has the focus.
                if l.0 == 0 && id == ACCEPT {
                    // SAFETY: no preconditions.
                    let focus = unsafe { GetFocus() };
                    let focused = self.controls.borrow().iter().find(|c| c.window == focus && c.id != 0).map(|c| c.id);
                    match focused {
                        Some(focused) => id = focused,
                        None if !self.options.enter_accepts => return Some(LRESULT(0)),
                        None => {}
                    }
                }
                // SAFETY: a message to our own window.
                let _ = unsafe { PostMessageW(Some(window), PRESSED, WPARAM(id as usize), LPARAM(0)) };
            }
            PRESSED => {
                let id = w.0 as i32;
                // A second press can arrive after the button is gone.
                let is_there = self.controls.borrow().iter().any(|control| control.id == id);
                match id {
                    ACCEPT if is_there => (self.on_event)(Event::Accept),
                    LINK if is_there => (self.on_event)(Event::Link),
                    CLOSE if is_there => (self.on_event)(Event::Close),
                    _ => {}
                }
            }
            // Without its button the window can't be closed at the moment.
            WM_CLOSE => {
                // SAFETY: a message to our own window.
                let _ = unsafe { PostMessageW(Some(window), PRESSED, WPARAM(CLOSE as usize), LPARAM(0)) };
            }
            WM_ACTIVATE if w.0 as u16 as u32 == WA_INACTIVE => {
                // SAFETY: no preconditions.
                let focus = unsafe { GetFocus() };
                if self.controls.borrow().iter().any(|control| control.window == focus) {
                    self.focus.set(focus);
                }
                return None;
            }
            WM_SETFOCUS => {
                let button = self.focus.get();
                if !button.is_invalid() {
                    // SAFETY: a control that is gone is refused.
                    let _ = unsafe { SetFocus(Some(button)) };
                }
            }
            DM_GETDEFID => return Some(LRESULT(((DC_HASDEFID as isize) << 16) | ACCEPT as isize)),
            WM_DRAWITEM => {
                // SAFETY: Windows points at the description for the length of this message.
                self.draw_button(unsafe { &*(l.0 as *const DRAWITEMSTRUCT) });
                return Some(LRESULT(1));
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let control = HWND(l.0 as *mut _);
                let color = self.controls.borrow().iter().find(|c| c.window == control).map(|c| c.color);
                let background = self.tools.borrow().as_ref().map(|tools| tools.background)?;
                let dc = HDC(w.0 as *mut _);
                // SAFETY: Windows gave the device context for this message.
                unsafe {
                    SetTextColor(dc, colorref(color.unwrap_or(self.options.theme.text)));
                    SetBkColor(dc, colorref(self.options.theme.background));
                }
                return Some(LRESULT(background.0 as isize));
            }
            WM_ERASEBKGND => {
                let mut area = RECT::default();
                // SAFETY: as above.
                unsafe {
                    let _ = GetClientRect(window, &mut area);
                    fill(HDC(w.0 as *mut _), &area, self.options.theme.background);
                }
                return Some(LRESULT(1));
            }
            WM_DPICHANGED => {
                self.dpi.set((w.0 & 0xffff) as i32);
                // SAFETY: Windows points at the place it suggests for the length of this message.
                unsafe {
                    let place = *(l.0 as *const RECT);
                    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
                    let _ = SetWindowPos(window, None, place.left, place.top, 0, 0, flags);
                }
                self.build(window);
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

/// Black or white, whichever can be read on this color.
fn contrast_text(background: Color) -> Color {
    let part = |value: u8, weight: f64| f64::from(value) * weight;
    let brightness = part(background.r, 0.299) + part(background.g, 0.587) + part(background.b, 0.114);
    if brightness > 155.0 { Color::rgb(20, 20, 20) } else { Color::WHITE }
}

fn send(window: HWND, message: u32, w: usize, l: isize) {
    // SAFETY: only for controls of our own, with plain values.
    unsafe { SendMessageW(window, message, Some(WPARAM(w)), Some(LPARAM(l))) };
}

fn inset(area: RECT, by: i32) -> RECT {
    RECT { left: area.left + by, top: area.top + by, right: area.right - by, bottom: area.bottom - by }
}

/// # Safety
/// The device context must be valid.
unsafe fn fill(dc: HDC, area: &RECT, color: Color) {
    // SAFETY: the brush lives until the area is filled.
    unsafe {
        let brush = CreateSolidBrush(colorref(color));
        FillRect(dc, area, brush);
        let _ = DeleteObject(brush.into());
    }
}

/// In one line, or in as many as it needs in this width.
fn measure(text: &str, font: HFONT, width: Option<i32>) -> SIZE {
    let mut text: Vec<u16> = text.encode_utf16().collect();
    let mut area = RECT { right: width.unwrap_or(0), ..Default::default() };
    let lines = if width.is_some() { DT_WORDBREAK | DT_EXPANDTABS } else { DT_SINGLELINE };
    // SAFETY: the device context of the screen is given back.
    unsafe {
        let dc = GetDC(None);
        let before = SelectObject(dc, font.into());
        DrawTextW(dc, &mut text, &mut area, DT_CALCRECT | DT_NOPREFIX | lines);
        SelectObject(dc, before);
        ReleaseDC(None, dc);
    }
    SIZE { cx: area.right, cy: area.bottom }
}

fn window_text(window: HWND) -> Vec<u16> {
    // SAFETY: the buffer is as long as said.
    unsafe {
        let mut text = vec![0; GetWindowTextLengthW(window) as usize + 1];
        let length = GetWindowTextW(window, &mut text) as usize;
        text.truncate(length);
        text
    }
}

/// The program's own icon, when it has one.
///
/// # Safety
/// The window must be valid.
pub(crate) unsafe fn set_icon(window: HWND) {
    // SAFETY: icons that are loaded as shared are not freed.
    unsafe {
        let Ok(program) = GetModuleHandleW(None) else { return };
        for (kind, size) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let size = GetSystemMetrics(size);
            let number = PCWSTR(std::ptr::without_provenance(1));
            if let Ok(icon) = LoadImageW(Some(program.into()), number, IMAGE_ICON, size, size, LR_SHARED) {
                send(window, WM_SETICON, kind as usize, icon.0 as isize);
            }
        }
    }
}

// Of static controls; the windows crate leaves them out.
const SS_RIGHT: u32 = 2;
const SS_NOPREFIX: u32 = 0x80;

const HOVER: usize = 1;

/// Windows does not say when the mouse is over a button that the program draws itself.
fn watch(button: HWND) {
    // SAFETY: the procedure removes itself with the button.
    let _ = unsafe { SetWindowSubclass(button, Some(hover), HOVER, 0) };
}

fn is_hot(button: HWND) -> bool {
    let (mut place, mut mouse) = (RECT::default(), POINT::default());
    // SAFETY: plain questions.
    unsafe {
        GetWindowRect(button, &mut place).is_ok()
            && GetCursorPos(&mut mouse).is_ok()
            && PtInRect(&place, mouse).as_bool()
            && WindowFromPoint(mouse) == button
    }
}

unsafe extern "system" fn hover(
    button: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    is_inside: usize,
) -> LRESULT {
    // SAFETY: only calls about this button, with its own messages.
    unsafe {
        match message {
            WM_MOUSEMOVE if is_inside == 0 => {
                let _ = SetWindowSubclass(button, Some(hover), HOVER, 1);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: button,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut track);
                let _ = InvalidateRect(Some(button), None, false);
            }
            WM_MOUSELEAVE => {
                let _ = SetWindowSubclass(button, Some(hover), HOVER, 0);
                let _ = InvalidateRect(Some(button), None, false);
            }
            WM_SETCURSOR => {
                if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
                    SetCursor(Some(hand));
                    return LRESULT(1);
                }
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(button, Some(hover), HOVER);
            }
            _ => {}
        }
        DefSubclassProc(button, message, w, l)
    }
}

const BAR: usize = 2;

/// Progress in the colors of HotCPU: those of Windows are green on white. `colors` are the one of the
/// bar and, 32 bits higher, the one behind it.
unsafe extern "system" fn paint_bar(bar: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, colors: usize) -> LRESULT {
    const ROUND: u64 = 1800;
    // SAFETY: only calls about this bar, with its own messages; what is created is released.
    unsafe {
        let redraw = || _ = InvalidateRect(Some(bar), None, false);
        match message {
            WM_ERASEBKGND => return LRESULT(1),
            WM_TIMER if w.0 == BAR => {
                redraw();
                return LRESULT(0);
            }
            WM_PAINT => {
                let (mut paint, mut area) = (PAINTSTRUCT::default(), RECT::default());
                let _ = GetClientRect(bar, &mut area);
                let is_endless = GetWindowLongPtrW(bar, GWL_STYLE) as u32 & PBS_MARQUEE != 0;
                let (start, end) = if is_endless {
                    // A piece that runs through again and again.
                    let piece = area.right / 4;
                    let way = i64::from(area.right + piece) * (GetTickCount64() % ROUND) as i64 / ROUND as i64;
                    (way as i32 - piece, way as i32)
                } else {
                    (0, area.right * SendMessageW(bar, PBM_GETPOS, None, None).0 as i32 / 100)
                };
                let (start, end) = (start.clamp(0, area.right), end.clamp(0, area.right));
                let dc = BeginPaint(bar, &mut paint);
                for (left, right, color) in
                    [(0, start, colors >> 32), (start, end, colors & 0xffff_ffff), (end, area.right, colors >> 32)]
                {
                    let brush = CreateSolidBrush(COLORREF(color as u32));
                    FillRect(dc, &RECT { left, right, ..area }, brush);
                    let _ = DeleteObject(brush.into());
                }
                let _ = EndPaint(bar, &paint);
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(bar, Some(paint_bar), BAR);
            }
            _ => {}
        }
        let result = DefSubclassProc(bar, message, w, l);
        if message == PBM_SETPOS {
            redraw();
        }
        result
    }
}
