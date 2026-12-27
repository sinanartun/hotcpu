//! Asks for the name on the leaderboard and shows everything that is published with it.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use hotcpu_core::benchmark::hardware::Hardware;
use hotcpu_core::benchmark::leaderboard::SITE;
use hotcpu_core::layout::Point;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

use crate::canvas::Rect;
use crate::controls::{BOLD, Backdrop, Border, Control, FONT, Look, Page, Role, Tone};
use crate::window::{Handler, Window};
use crate::{dialog, screens};

pub(crate) const CLASS: PCWSTR = w!("HotCPU.Publish");

const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0);
// The page adds 12 on both sides and 8 above and below.
const X: f32 = 4.0;
const WIDTH: f32 = 440.0;
const INDENT: f32 = 20.0;
/// Sent to itself, so that a button is finished with its click when its window goes.
const ACCEPT: u32 = WM_APP + 1;
const CANCEL: u32 = WM_APP + 2;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Choice {
    pub name: String,
    pub shares_hardware: bool,
}

/// Closes when dropped. Until then the window behind it does not react.
pub(super) struct PublishDialog {
    // Before the rest, so that the window goes first.
    _window: Window,
    state: Rc<State>,
}

struct State {
    owner: HWND,
    look: Rc<Look>,
    page: OnceCell<Rc<Page>>,
    parts: OnceCell<Parts>,
    /// At 100% scaling.
    height: Cell<f32>,
    on_answer: Box<dyn Fn(Option<Choice>)>,
}

struct Parts {
    name: Rc<Control>,
    share: Option<Rc<Control>>,
    cancel: Rc<Control>,
}

impl PublishDialog {
    /// `on_answer` gets nothing when the user does not want to, and may drop the dialog.
    pub fn open(
        owner: HWND,
        look: &Rc<Look>,
        name: &str,
        is_first_time: bool,
        hardware: &Hardware,
        shares_hardware: bool,
        on_answer: impl Fn(Option<Choice>) + 'static,
    ) -> Result<Self> {
        let dpi = (look.scale() * 96.0).round() as i32;
        let state = Rc::new(State {
            owner,
            look: Look::new(Rc::clone(&look.painter), Rc::clone(&look.texts), look.theme(), dpi),
            page: OnceCell::new(),
            parts: OnceCell::new(),
            height: Cell::default(),
            on_answer: Box::new(on_answer),
        });
        let mirrored = if look.is_right_to_left() {
            WS_EX_LAYOUTRTL | WS_EX_NOINHERITLAYOUT | WS_EX_RTLREADING
        } else {
            WINDOW_EX_STYLE(0)
        };
        let mut behind = RECT::default();
        // SAFETY: a plain question.
        unsafe { GetWindowRect(owner, &mut behind)? };
        let middle = ((behind.left + behind.right) / 2, (behind.top + behind.bottom) / 2);
        let handler = Rc::clone(&state) as Rc<dyn Handler>;
        let ex_style = WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT | mirrored;
        let window = Window::owned(owner, CLASS, handler, STYLE, ex_style, (middle.0, middle.1, 10, 10))?;
        let handle = window.handle();
        // SAFETY: the window is ours and the value lives for the length of the call.
        unsafe {
            let is_dark = BOOL::from(look.theme().is_dark);
            let _ = DwmSetWindowAttribute(handle, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const is_dark).cast(), 4);
            SetWindowTextW(handle, &HSTRING::from(look.text("Bench_Publish")))?;
            dialog::set_icon(handle);
            drop(state.look.change(look.theme(), GetDpiForWindow(handle) as i32));
        }
        state.build(handle, name, is_first_time, hardware, shares_hardware)?;
        state.resize(handle, Some(middle));
        // SAFETY: our own windows.
        unsafe {
            SendMessageW(handle, WM_CHANGEUISTATE, Some(WPARAM(UIS_INITIALIZE as usize)), None);
            let _ = EnableWindow(owner, false);
            let _ = ShowWindow(handle, SW_SHOW);
            let _ = SetForegroundWindow(handle);
        }
        Ok(Self { _window: window, state })
    }
}

impl Drop for PublishDialog {
    fn drop(&mut self) {
        // Before this window goes: Windows would bring another program to the front.
        // SAFETY: a window that is gone is refused.
        unsafe {
            let _ = EnableWindow(self.state.owner, true);
            let _ = SetForegroundWindow(self.state.owner);
        }
    }
}

impl State {
    fn build(
        self: &Rc<Self>,
        window: HWND,
        name: &str,
        is_first_time: bool,
        hardware: &Hardware,
        shares_hardware: bool,
    ) -> Result<()> {
        let look = &self.look;
        let text = |key| look.text(key);
        let page = Page::new(window, look, Backdrop::Page, Border::None)?;
        let paragraph = |text: &str, tone, x: f32, y: f32, width: f32| {
            let height = look.text_height(text, FONT, width);
            let label = page.paragraph(text, FONT, tone, Rect::new(x, y, width, height))?;
            Ok::<_, windows::core::Error>((label, y + height))
        };

        let question =
            if is_first_time { look.texts.format("Bench_FirstTime", &[SITE]) } else { text("Bench_Username").into() };
        let (_, y) = paragraph(&question, Tone::Normal, X, 6.0, WIDTH)?;
        let input = page.input(X, y + 6.0, WIDTH)?;
        input.set_hint(&look.texts.format("Bench_NameExample", &["Gaming-PC"]), 40);
        input.set_text(name);
        let (_, mut y) = paragraph(text("Bench_AlwaysSent"), Tone::Dim, X, y + 46.0, WIDTH)?;
        y += 12.0;

        let mut share = None;
        if !hardware.is_empty() {
            let check = page.check(text("Bench_ShareHardware"), X, y)?;
            check.set_checked(shares_hardware);
            y += 26.0;
            let column = hardware.rows().map(|(key, _)| look.text_width(text(key), FONT)).fold(0.0, f32::max) + 8.0;
            let mut values = Vec::new();
            for (key, value) in hardware.rows() {
                let (_, title_end) = paragraph(text(key), Tone::Dim, X + INDENT, y, column)?;
                let left = X + INDENT + column;
                let (value, value_end) = paragraph(value, Tone::Normal, left, y, WIDTH - INDENT - column)?;
                values.push(value);
                y = title_end.max(value_end) + 3.0;
            }
            (_, y) = paragraph(text("Bench_HardwareNote"), Tone::Dim, X + INDENT, y + 3.0, WIDTH - INDENT)?;
            let state = Rc::downgrade(&check);
            let show = move || {
                let is_on = state.upgrade().is_some_and(|check| check.is_checked());
                values.iter().for_each(|value| value.set_tone(if is_on { Tone::Normal } else { Tone::Dim }));
            };
            show();
            check.on_change(show);
            share = Some(check);
        }
        y += 18.0;

        let (yes, no) = (text("Bench_PublishButton"), text("Common_Cancel"));
        let (yes_width, no_width) =
            ((look.text_width(yes, BOLD) + 20.0).max(80.0), (look.text_width(no, FONT) + 16.0).max(80.0));
        let left = X + WIDTH - no_width;
        let accept = page.button_in(yes, Role::Main, Rect::new(left - 6.0 - yes_width, y, yes_width, 30.0))?;
        let cancel = page.button_in(no, Role::Normal, Rect::new(left, y, no_width, 30.0))?;
        let post = move |message| {
            // SAFETY: a message to our own window.
            let _ = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
        };
        accept.on_change(move || post(ACCEPT));
        cancel.on_change(move || post(CANCEL));
        accept.set_enabled(!name.trim().is_empty());
        let (typed, button) = (Rc::downgrade(&input), Rc::downgrade(&accept));
        input.on_change(move || {
            if let (Some(input), Some(button)) = (typed.upgrade(), button.upgrade()) {
                let has_name = !input.text().trim().is_empty();
                if button.is_enabled() != has_name {
                    button.set_enabled(has_name);
                }
            }
        });
        page.set_height(y + 40.0);
        self.height.set(y + 40.0 + 16.0);
        page.set_visible(true);
        let _ = self.page.set(page);
        let _ = self.parts.set(Parts { name: input, share, cancel });
        Ok(())
    }

    /// As high as the contents, or as the screen. With the middle at this point, or where it is.
    fn resize(&self, window: HWND, middle: Option<(i32, i32)>) {
        let look = &self.look;
        // SAFETY: the window is ours.
        unsafe {
            let style = WINDOW_STYLE(GetWindowLongPtrW(window, GWL_STYLE) as u32);
            let ex_style = WINDOW_EX_STYLE(GetWindowLongPtrW(window, GWL_EXSTYLE) as u32);
            let (right, bottom) = (look.px(WIDTH + 32.0), look.px(self.height.get()));
            let mut size = RECT { left: 0, top: 0, right, bottom };
            let _ = AdjustWindowRectExForDpi(&mut size, style, false, ex_style, GetDpiForWindow(window));
            let mut now = RECT::default();
            let _ = GetWindowRect(window, &mut now);
            let (x, y) = middle.unwrap_or(((now.left + now.right) / 2, (now.top + now.bottom) / 2));
            let area = screens::at(Point { x, y }).map(|screen| screen.working).unwrap_or_default();
            let (width, height) = (size.right - size.left, (size.bottom - size.top).min(area.height));
            let left = (x - width / 2).clamp(area.x, (area.x + area.width - width).max(area.x));
            let top = (y - height / 2).clamp(area.y, (area.y + area.height - height).max(area.y));
            let _ = SetWindowPos(window, None, left, top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    fn accept(&self) {
        let Some(parts) = self.parts.get() else { return };
        let name = parts.name.text().trim().to_owned();
        if !name.is_empty() {
            let shares_hardware = parts.share.as_ref().is_some_and(|share| share.is_checked());
            (self.on_answer)(Some(Choice { name, shares_hardware }));
        }
    }
}

impl Handler for State {
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match message {
            // The keys Enter and Esc.
            WM_COMMAND if l.0 == 0 || w.0 <= 2 => {
                // SAFETY: no preconditions.
                let focus = unsafe { GetFocus() };
                let is_on_cancel = self.parts.get().is_some_and(|parts| parts.cancel.handle() == focus);
                match MESSAGEBOX_RESULT(w.0 as u16 as i32) {
                    // The number of the button that has the keyboard: ours have none.
                    IDOK | MESSAGEBOX_RESULT(0) if !is_on_cancel => self.accept(),
                    IDOK | MESSAGEBOX_RESULT(0) | IDCANCEL => (self.on_answer)(None),
                    _ => return None,
                }
            }
            ACCEPT => self.accept(),
            WM_CLOSE | CANCEL => (self.on_answer)(None),
            WM_SETFOCUS => {
                if let Some(parts) = self.parts.get() {
                    // SAFETY: a control of our own.
                    let _ = unsafe { SetFocus(Some(parts.name.handle())) };
                    parts.name.send(EM_SETSEL, 0, -1);
                }
            }
            WM_SIZE => {
                let mut size = RECT::default();
                // SAFETY: a plain question.
                let _ = unsafe { GetClientRect(window, &mut size) };
                if let Some(page) = self.page.get() {
                    page.move_to(size);
                }
            }
            WM_DPICHANGED => {
                let old = self.look.change(self.look.theme(), (w.0 & 0xffff) as i32);
                if let Some(page) = self.page.get() {
                    page.refresh();
                }
                drop(old);
                self.resize(window, None);
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
