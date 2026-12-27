//! The parts of the Settings window. Every one is a control of Windows, so the keyboard and screen
//! readers work as everywhere; only the looks are drawn here, in the colors of the theme.

mod input;
mod limits;
mod list;
mod page;
mod paint;
mod slider;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use hotcpu_core::hotkey::Hotkey;
use hotcpu_core::texts::Texts;
use hotcpu_core::theme::{Color, Theme};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

use crate::canvas::{Canvas, Font, Rect};
use crate::menu::colorref;
use crate::painter::Painter;

pub use page::{Backdrop, Border, Page, Stretch};
pub(crate) use paint::draw_box;

pub const FONT: Font = Font::regular(9.0);
pub const BOLD: Font = Font::bold(9.0);

/// What all controls of a window share.
pub struct Look {
    pub painter: Rc<Painter>,
    pub texts: Rc<Texts>,
    theme: Cell<&'static Theme>,
    dpi: Cell<i32>,
    /// For the controls that Windows draws: inputs and lists.
    tools: RefCell<Tools>,
}

struct Tools {
    font: HFONT,
    surface: HBRUSH,
}

impl Tools {
    fn new(dpi: i32, theme: &Theme) -> Self {
        // SAFETY: plain values and a constant name.
        unsafe {
            Self {
                font: CreateFontW(
                    -(12 * dpi / 96),
                    0,
                    0,
                    0,
                    FW_NORMAL.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    0,
                    w!("Segoe UI"),
                ),
                surface: CreateSolidBrush(colorref(theme.surface)),
            }
        }
    }
}

impl Drop for Tools {
    fn drop(&mut self) {
        // SAFETY: created by `new` and no longer used.
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.surface.into());
        }
    }
}

impl Look {
    pub fn new(painter: Rc<Painter>, texts: Rc<Texts>, theme: &'static Theme, dpi: i32) -> Rc<Self> {
        let tools = RefCell::new(Tools::new(dpi, theme));
        Rc::new(Self { painter, texts, theme: Cell::new(theme), dpi: Cell::new(dpi), tools })
    }

    pub fn theme(&self) -> &'static Theme {
        self.theme.get()
    }

    /// The pages have to be told afterwards: see [`Page::refresh`].
    pub fn change(&self, theme: &'static Theme, dpi: i32) -> impl Drop + use<> {
        self.theme.set(theme);
        self.dpi.set(dpi);
        // The controls still use the old ones, so the caller keeps them until all pages know.
        self.tools.replace(Tools::new(dpi, theme))
    }

    pub fn scale(&self) -> f32 {
        self.dpi.get() as f32 / 96.0
    }

    pub fn px(&self, size: f32) -> i32 {
        (size * self.scale()).round() as i32
    }

    pub fn is_right_to_left(&self) -> bool {
        self.texts.is_right_to_left()
    }

    pub fn text<'a>(&'a self, key: &'a str) -> &'a str {
        self.texts.get(key)
    }

    /// At 100% scaling.
    pub fn text_width(&self, text: &str, font: Font) -> f32 {
        self.measure(|c| c.measure(text, font).0).ceil()
    }

    pub fn text_height(&self, text: &str, font: Font, width: f32) -> f32 {
        self.measure(|c| c.measure_paragraph(text, font, width - 2.0 * paint::TEXT_INDENT)).ceil()
    }

    fn measure(&self, work: impl FnOnce(&Canvas) -> f32) -> f32 {
        self.painter
            .measure(|c| {
                c.set_language(self.texts.language, self.is_right_to_left());
                work(c)
            })
            .unwrap_or(0.0)
    }

    /// The width of a check box with this text.
    pub fn check_width(&self, text: &str) -> f32 {
        self.text_width(text, FONT) + paint::CHECK_TEXT + 2.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Normal,
    Dim,
    Accent,
    Warning,
    /// Something went well, or badly.
    Good,
    Bad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The main button of the window.
    Main,
    Normal,
}

pub struct CardState {
    pub is_selected: bool,
    pub is_hot: bool,
    /// How many pixels a logical one has.
    pub scale: f32,
}

/// Draws something of its own in this area, at 100% scaling.
pub type DrawPicture = Box<dyn Fn(&Canvas, Rect)>;

/// Draws a card in this area, at 100% scaling.
pub type DrawCard = Box<dyn Fn(&Canvas, Rect, &CardState)>;

pub(crate) enum Kind {
    Label {
        font: Font,
        tone: Cell<Tone>,
        /// Takes as many lines as it needs.
        wraps: bool,
    },
    Link,
    Check,
    Button(Role),
    /// Chooses a page. With the sign before the name.
    Navigation {
        sign: &'static str,
        is_active: Cell<bool>,
    },
    Color(Cell<Color>),
    Card(DrawCard),
    Picture(DrawPicture),
    Slider(slider::Slider),
    Combo {
        draw_item: Option<DrawItem>,
    },
    Text,
    Number(input::Number),
    Hotkey(input::HotkeyInput),
    List(list::List),
    Limits(limits::Track),
}

/// Draws something at the end of an entry of an open list: gets the text and the area.
pub type DrawItem = Box<dyn Fn(&Canvas, &str, Rect)>;

pub struct Control {
    window: Cell<HWND>,
    look: Rc<Look>,
    kind: Kind,
    /// At 100% scaling, from the top left of the page, or top right for languages that start there.
    place: Cell<Rect>,
    stretch: Cell<Stretch>,
    backdrop: Backdrop,
    is_hot: Cell<bool>,
    hint: RefCell<HSTRING>,
    on_change: RefCell<Option<Rc<dyn Fn()>>>,
}

const SUBCLASS: usize = 1;

impl Control {
    pub(crate) fn new(parent: HWND, look: &Rc<Look>, backdrop: Backdrop, kind: Kind, text: &str) -> Result<Rc<Self>> {
        let tab = WS_TABSTOP;
        let button = |style: i32| (w!("BUTTON"), WINDOW_STYLE(style as u32) | tab);
        let (class, style) = match &kind {
            Kind::Label { .. } | Kind::Picture(_) => (w!("STATIC"), WINDOW_STYLE(SS_NOPREFIX)),
            Kind::Link | Kind::Button(_) | Kind::Navigation { .. } | Kind::Color(_) => button(BS_PUSHBUTTON),
            Kind::Check => button(BS_AUTOCHECKBOX),
            Kind::Card(_) => button(BS_AUTORADIOBUTTON),
            Kind::Slider(_) => (TRACKBAR_CLASSW, WINDOW_STYLE(TBS_NOTICKS) | tab),
            Kind::Combo { .. } => {
                let style = CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS;
                (w!("COMBOBOX"), WINDOW_STYLE(style as u32) | tab | WS_VSCROLL)
            }
            Kind::Text => (w!("EDIT"), WINDOW_STYLE(ES_AUTOHSCROLL as u32) | tab),
            Kind::Number(_) => (w!("EDIT"), WINDOW_STYLE(ES_AUTOHSCROLL as u32) | tab),
            Kind::Hotkey(_) => (w!("EDIT"), WINDOW_STYLE((ES_READONLY | ES_AUTOHSCROLL) as u32) | tab),
            Kind::List(_) => list::class(),
            Kind::Limits(_) => (limits::class(), WINDOW_STYLE(0)),
        };
        // Numbers, paths and shortcuts read from left to right in every language.
        let ex_style = match kind {
            _ if !look.is_right_to_left() => WINDOW_EX_STYLE(0),
            Kind::Combo { .. } => WS_EX_RTLREADING | WS_EX_RIGHT,
            Kind::List(_) => WS_EX_LAYOUTRTL | WS_EX_NOINHERITLAYOUT,
            _ => WINDOW_EX_STYLE(0),
        };
        let is_list = matches!(kind, Kind::List(_));
        let control = Rc::new(Self {
            window: Cell::default(),
            look: Rc::clone(look),
            kind,
            place: Cell::new(Rect::new(0.0, 0.0, 0.0, 0.0)),
            stretch: Cell::new(Stretch::None),
            backdrop,
            is_hot: Cell::new(false),
            hint: RefCell::default(),
            on_change: RefCell::default(),
        });
        // SAFETY: the parent is ours. The control gets a share of the object, which it gives back
        // when it is destroyed.
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | style;
            let text = HSTRING::from(text);
            let window =
                CreateWindowExW(ex_style, class, &text, style, 0, 0, 10, 10, Some(parent), None, Some(instance), None)?;
            control.window.set(window);
            let share = Rc::into_raw(Rc::clone(&control)) as usize;
            if !SetWindowSubclass(window, Some(procedure), SUBCLASS, share).as_bool() {
                drop(Rc::from_raw(share as *const Self));
                return Err(windows::core::Error::from_thread());
            }
        }
        if is_list {
            control.prepare_list();
        }
        control.refresh();
        Ok(control)
    }

    pub fn handle(&self) -> HWND {
        self.window.get()
    }

    /// Runs after the user changed the value or pressed the button, never for changes by the program.
    pub fn on_change(&self, run: impl Fn() + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(run));
    }

    pub(crate) fn changed(&self) {
        let run = self.on_change.borrow().clone();
        if let Some(run) = run {
            run();
        }
    }

    pub(crate) fn send(&self, message: u32, w: usize, l: isize) -> isize {
        // SAFETY: a message to our own control; pointers in it live for the length of the call.
        unsafe { SendMessageW(self.handle(), message, Some(WPARAM(w)), Some(LPARAM(l))).0 }
    }

    pub fn redraw(&self) {
        // SAFETY: a window that is gone is refused.
        unsafe {
            let flags = RDW_INVALIDATE | RDW_FRAME;
            let _ = RedrawWindow(Some(self.handle()), None, None, flags);
        }
    }

    pub fn text(&self) -> String {
        // SAFETY: the buffer is as long as said.
        unsafe {
            let mut text = vec![0; GetWindowTextLengthW(self.handle()) as usize + 1];
            let length = GetWindowTextW(self.handle(), &mut text) as usize;
            String::from_utf16_lossy(&text[..length])
        }
    }

    pub fn set_text(&self, text: &str) {
        if self.text() != text {
            // SAFETY: the text lives for the length of the call.
            let _ = unsafe { SetWindowTextW(self.handle(), &HSTRING::from(text)) };
            self.redraw();
        }
    }

    /// What an empty input shows, and how much can be typed.
    pub fn set_hint(&self, hint: &str, max_length: usize) {
        // Windows' own is too dark on dark themes.
        *self.hint.borrow_mut() = HSTRING::from(hint);
        self.redraw();
        self.send(EM_LIMITTEXT, max_length, 0);
    }

    /// After Windows painted the empty input.
    fn paint_hint(&self) {
        let theme = self.look.theme();
        let mut text = self.hint.borrow().to_vec();
        let mut area = RECT::default();
        self.send(EM_GETRECT, 0, &raw mut area as isize);
        let reading = if self.look.is_right_to_left() { DT_RTLREADING } else { DRAW_TEXT_FORMAT(0) };
        // SAFETY: our own window, and everything that is taken here is given back here.
        unsafe {
            let window = self.handle();
            let _ = HideCaret(Some(window));
            let dc = GetDC(Some(window));
            let before = SelectObject(dc, HGDIOBJ(self.send(WM_GETFONT, 0, 0) as *mut _));
            SetTextColor(dc, colorref(theme.dim_text));
            SetBkMode(dc, TRANSPARENT);
            FillRect(dc, &area, self.look.tools.borrow().surface);
            DrawTextW(dc, &mut text, &mut area, DT_LEFT | DT_SINGLELINE | DT_NOPREFIX | reading);
            SelectObject(dc, before);
            ReleaseDC(Some(window), dc);
            let _ = ShowCaret(Some(window));
        }
    }

    pub fn set_tone(&self, new: Tone) {
        if let Kind::Label { tone, .. } = &self.kind {
            tone.set(new);
            self.redraw();
        }
    }

    /// For check boxes and cards.
    pub fn is_checked(&self) -> bool {
        self.send(BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize
    }

    pub fn set_checked(&self, is_checked: bool) {
        self.send(BM_SETCHECK, usize::from(is_checked), 0);
        // Only the chosen card can be reached with the Tab key.
        if matches!(self.kind, Kind::Card(_)) {
            self.set_tab_stop(is_checked);
        }
        self.redraw();
    }

    fn set_tab_stop(&self, is_stop: bool) {
        // SAFETY: a style of our own control.
        unsafe {
            let style = GetWindowLongPtrW(self.handle(), GWL_STYLE) & !(WS_TABSTOP.0 as isize);
            let stop = if is_stop { WS_TABSTOP.0 as isize } else { 0 };
            SetWindowLongPtrW(self.handle(), GWL_STYLE, style | stop);
        }
    }

    pub fn set_active(&self, now: bool) {
        if let Kind::Navigation { is_active, .. } = &self.kind {
            is_active.set(now);
            self.redraw();
        }
    }

    pub fn is_enabled(&self) -> bool {
        // SAFETY: a plain question.
        unsafe { IsWindowEnabled(self.handle()).as_bool() }
    }

    pub fn set_enabled(&self, is_enabled: bool) {
        // SAFETY: our own control.
        let _ = unsafe { EnableWindow(self.handle(), is_enabled) };
        self.redraw();
    }

    pub fn set_visible(&self, is_visible: bool) {
        // SAFETY: our own control.
        let _ = unsafe { ShowWindow(self.handle(), if is_visible { SW_SHOWNA } else { SW_HIDE }) };
    }

    pub fn color(&self) -> Color {
        if let Kind::Color(color) = &self.kind { color.get() } else { Color::WHITE }
    }

    pub fn set_color(&self, new: Color) {
        if let Kind::Color(color) = &self.kind {
            color.set(new);
            self.redraw();
        }
    }

    pub fn hotkey(&self) -> Option<Hotkey> {
        if let Kind::Hotkey(input) = &self.kind { input.hotkey.get() } else { None }
    }

    // For lists to choose from.

    pub fn add_choices<'a>(&self, choices: impl IntoIterator<Item = &'a str>) {
        for choice in choices {
            let text = HSTRING::from(choice);
            self.send(CB_ADDSTRING, 0, text.as_ptr() as isize);
        }
    }

    pub fn choice(&self) -> Option<usize> {
        usize::try_from(self.send(CB_GETCURSEL, 0, 0)).ok()
    }

    pub fn choose(&self, index: usize) {
        self.send(CB_SETCURSEL, index, 0);
        self.redraw();
    }

    /// Wider than the closed list, at 100% scaling.
    pub fn set_open_width(&self, width: f32) {
        self.send(CB_SETDROPPEDWIDTH, self.look.px(width) as usize, 0);
    }

    fn choice_text(&self, index: usize) -> String {
        let length = self.send(CB_GETLBTEXTLEN, index, 0);
        let mut text = vec![0u16; usize::try_from(length).unwrap_or(0) + 1];
        if length >= 0 {
            self.send(CB_GETLBTEXT, index, text.as_mut_ptr() as isize);
        }
        text.pop();
        String::from_utf16_lossy(&text)
    }

    /// Takes over the font and the colors, after the theme or the scaling changed.
    pub(crate) fn refresh(&self) {
        let font = self.look.tools.borrow().font;
        self.send(WM_SETFONT, font.0 as usize, 0);
        let is_dark = self.look.theme().is_dark;
        match &self.kind {
            Kind::Combo { .. } => {
                // Windows adds three pixels on both sides.
                self.send(CB_SETITEMHEIGHT, usize::MAX, self.look.px(28.0) as isize - 6);
                self.send(CB_SETITEMHEIGHT, 0, self.look.px(22.0) as isize);
                self.send(CB_SETMINVISIBLE, 14, 0);
                let mut parts = COMBOBOXINFO { cbSize: size_of::<COMBOBOXINFO>() as u32, ..Default::default() };
                // SAFETY: the size says how much may be written.
                if unsafe { GetComboBoxInfo(self.handle(), &mut parts) }.is_ok() {
                    set_scroll_bar_theme(parts.hwndList, is_dark);
                }
            }
            Kind::List(_) => self.refresh_list(),
            Kind::Text | Kind::Number(_) | Kind::Hotkey(_) => {
                self.send(EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize, 0);
            }
            _ => {}
        }
        self.redraw();
    }

    pub(crate) fn is_frameless_input(&self) -> bool {
        matches!(self.kind, Kind::Text | Kind::Number(_) | Kind::Hotkey(_))
    }

    /// What a message to the page about this control means.
    pub(crate) fn notified(&self, code: u32) {
        match &self.kind {
            Kind::Link | Kind::Check | Kind::Button(_) | Kind::Navigation { .. } | Kind::Color(_) | Kind::Card(_)
                if code == BN_CLICKED =>
            {
                self.changed();
            }
            Kind::Combo { .. } if code == CBN_SELCHANGE => self.changed(),
            // Its frame depends on whether the list is open.
            Kind::Combo { .. } if code == CBN_DROPDOWN || code == CBN_CLOSEUP => self.redraw(),
            Kind::Text if code == EN_CHANGE => {
                // The input draws what is typed at once, without the message for painting.
                if !self.hint.borrow().is_empty() {
                    self.redraw();
                }
                self.changed();
            }
            Kind::Number(_) if code == EN_KILLFOCUS => self.finish_number(),
            _ => {}
        }
    }

    fn message(&self, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let window = self.handle();
        match message {
            WM_MOUSEMOVE if !self.is_hot.replace(true) => {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                // SAFETY: the description lives for the length of the call.
                let _ = unsafe { TrackMouseEvent(&mut track) };
                self.redraw_unless_native();
            }
            WM_MOUSELEAVE => {
                self.is_hot.set(false);
                self.redraw_unless_native();
            }
            // A closed list would change its choice while the user scrolls the page.
            WM_MOUSEWHEEL if !matches!(self.kind, Kind::List(_)) => {
                let is_open = matches!(self.kind, Kind::Combo { .. }) && self.send(CB_GETDROPPEDSTATE, 0, 0) != 0;
                if !is_open {
                    // SAFETY: our own window.
                    unsafe {
                        let parent = GetParent(window).unwrap_or_default();
                        return Some(SendMessageW(parent, message, Some(w), Some(l)));
                    }
                }
            }
            WM_SETCURSOR if self.is_clickable() => {
                // SAFETY: a cursor of Windows, which is not freed.
                if let Ok(hand) = unsafe { LoadCursorW(None, IDC_HAND) } {
                    // SAFETY: as above.
                    unsafe { SetCursor(Some(hand)) };
                    return Some(LRESULT(1));
                }
            }
            // SAFETY: a plain question, and the message goes on unchanged.
            WM_PAINT if !self.hint.borrow().is_empty() && unsafe { GetWindowTextLengthW(window) } == 0 => {
                let done = unsafe { DefSubclassProc(window, message, w, l) };
                self.paint_hint();
                return Some(done);
            }
            WM_ERASEBKGND if !self.is_native() => return Some(LRESULT(1)),
            WM_PAINT if !self.is_native() => {
                self.paint();
                return Some(LRESULT(0));
            }
            _ => {}
        }
        match &self.kind {
            Kind::Slider(slider) => self.slider_message(slider, message, w, l),
            Kind::Number(number) => self.number_message(number, message, w, l),
            Kind::Hotkey(input) => self.hotkey_message(input, message, w, l),
            Kind::Text => self.frame_message(message, w, l),
            Kind::Limits(track) => self.limits_message(track, message, w, l),
            _ => None,
        }
    }

    /// Whether Windows draws the inside.
    fn is_native(&self) -> bool {
        self.is_frameless_input() || matches!(self.kind, Kind::List(_))
    }

    fn redraw_unless_native(&self) {
        if !self.is_native() {
            self.redraw();
        }
    }

    fn is_clickable(&self) -> bool {
        !self.is_native() && !matches!(self.kind, Kind::Label { .. } | Kind::Picture(_) | Kind::Combo { .. })
    }

    pub fn has_focus(&self) -> bool {
        // SAFETY: no preconditions.
        unsafe { GetFocus() == self.handle() }
    }

    pub fn focus(&self) {
        // SAFETY: our own control.
        let _ = unsafe { SetFocus(Some(self.handle())) };
    }

    /// Whether to show where the keyboard is: only after the user used it.
    fn shows_focus(&self) -> bool {
        self.has_focus() && self.send(WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0
    }
}

/// Dark scroll bars exist only as a theme without a documented name.
pub(crate) fn set_scroll_bar_theme(window: HWND, is_dark: bool) {
    let name = if is_dark { w!("DarkMode_Explorer") } else { w!("Explorer") };
    // SAFETY: our own window, and a constant name.
    let _ = unsafe { SetWindowTheme(window, name, None) };
}

// Of static controls; the windows crate leaves it out.
const SS_NOPREFIX: u32 = 0x80;

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    share: usize,
) -> LRESULT {
    // SAFETY: the share is the one that `new` gave, until WM_NCDESTROY takes it back. The clone
    // keeps the object alive when the control is destroyed meanwhile.
    unsafe {
        let control = Rc::clone(&*std::mem::ManuallyDrop::new(Rc::from_raw(share as *const Control)));
        if message == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(window, Some(procedure), SUBCLASS);
            drop(Rc::from_raw(share as *const Control));
            return DefSubclassProc(window, message, w, l);
        }
        if let Some(result) = control.message(message, w, l) {
            return result;
        }
        let result = if !control.is_native() && matches!(message, WM_ENABLE | WM_SETTEXT | BM_SETSTATE | BM_SETCHECK) {
            // Windows would draw its own looks at once, not only with the next WM_PAINT.
            let style = GetWindowLongPtrW(window, GWL_STYLE);
            SetWindowLongPtrW(window, GWL_STYLE, style & !(WS_VISIBLE.0 as isize));
            let result = DefSubclassProc(window, message, w, l);
            let now = GetWindowLongPtrW(window, GWL_STYLE);
            SetWindowLongPtrW(window, GWL_STYLE, now | style & WS_VISIBLE.0 as isize);
            result
        } else {
            DefSubclassProc(window, message, w, l)
        };
        if message == WM_NCPAINT && matches!(control.kind, Kind::List(_)) {
            control.paint_list_frame();
        }
        // These change the looks, and Windows draws only its own.
        if matches!(message, WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | WM_UPDATEUISTATE | BM_SETSTATE | BM_SETCHECK)
            || (message == WM_LBUTTONUP || message == WM_KEYUP) && !control.is_native()
        {
            control.redraw();
        }
        result
    }
}

/// A control that calls back into its window: does nothing once the window is gone.
pub fn with<T: 'static>(owner: &Weak<T>, run: impl Fn(&Rc<T>) + 'static) -> impl Fn() + 'static {
    let owner = Weak::clone(owner);
    move || {
        if let Some(owner) = owner.upgrade() {
            run(&owner);
        }
    }
}
