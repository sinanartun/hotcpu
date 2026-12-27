//! Inputs for texts, numbers and shortcuts, with a frame in the colors of the theme.

use std::cell::Cell;

use hotcpu_core::hotkey::Hotkey;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{Control, Kind};
use crate::menu::colorref;

/// The space beside the text, and the arrows of a number, at 100% scaling.
const SIDE: f32 = 7.0;
pub(super) const ARROWS: f32 = 18.0;
const REPEAT_TIMER: usize = 77;

pub(crate) struct Number {
    pub min: Cell<i32>,
    pub max: Cell<i32>,
    pub step: i32,
    /// What it was when the window was told last.
    value: Cell<i32>,
    /// The arrow that is held down: 1 or -1.
    held: Cell<i32>,
    /// On mirrored pages Windows can count the sides of the inside the other way round.
    is_swapped: Cell<bool>,
}

impl Number {
    pub(crate) fn new(min: i32, max: i32, step: i32) -> Self {
        Self {
            min: Cell::new(min),
            max: Cell::new(max),
            step,
            value: Cell::new(min),
            held: Cell::new(0),
            is_swapped: Cell::new(false),
        }
    }
}

pub(crate) struct HotkeyInput {
    pub hotkey: Cell<Option<Hotkey>>,
    /// The combination that was pressed, or nothing to clear it. It is only shown when it is set.
    pub pressed: Cell<Option<Hotkey>>,
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: no preconditions.
    unsafe { GetKeyState(key.0.into()) < 0 }
}

impl Control {
    /// The number as it is typed, within its limits.
    pub fn number(&self) -> i32 {
        let Kind::Number(number) = &self.kind else { return 0 };
        let typed = self.text().trim().parse().unwrap_or(number.value.get());
        typed.clamp(number.min.get(), number.max.get())
    }

    pub fn set_number(&self, value: i32) {
        let Kind::Number(number) = &self.kind else { return };
        number.value.set(value.clamp(number.min.get(), number.max.get()));
        self.set_text(&number.value.get().to_string());
    }

    pub fn set_limits(&self, min: i32, max: i32) {
        if let Kind::Number(number) = &self.kind {
            number.min.set(min);
            number.max.set(max);
        }
    }

    /// Takes over what was typed.
    pub(super) fn finish_number(&self) {
        let Kind::Number(number) = &self.kind else { return };
        let (before, now) = (number.value.get(), self.number());
        self.set_number(now);
        if now != before {
            self.changed();
        }
    }

    fn step_number(&self, number: &Number, direction: i32) {
        self.set_text(&(self.number() + direction * number.step).clamp(number.min.get(), number.max.get()).to_string());
        self.finish_number();
        self.send(EM_SETSEL, 0, -1);
    }

    /// Sets the shortcut that is shown.
    pub fn set_hotkey(&self, hotkey: Option<Hotkey>) {
        if let Kind::Hotkey(input) = &self.kind {
            input.hotkey.set(hotkey);
            self.set_text(&hotkey.map(|hotkey| hotkey.to_string()).unwrap_or_default());
        }
    }

    pub fn pressed_hotkey(&self) -> Option<Hotkey> {
        if let Kind::Hotkey(input) = &self.kind { input.pressed.get() } else { None }
    }

    pub(super) fn hotkey_message(&self, input: &HotkeyInput, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let key = VIRTUAL_KEY(w.0 as u16);
        match message {
            // All keys but those that lead through the window, with or without Alt.
            WM_GETDLGCODE => {
                let is_leading = matches!(key, VK_TAB | VK_ESCAPE | VK_RETURN);
                return Some(LRESULT(if is_leading { DLGC_HASSETSEL } else { DLGC_WANTALLKEYS } as isize));
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let (ctrl, alt, shift) = (is_down(VK_CONTROL), is_down(VK_MENU), is_down(VK_SHIFT));
                match key {
                    VK_TAB | VK_ESCAPE | VK_RETURN => return None,
                    VK_F4 if alt && !ctrl => return None,
                    // Pressed on the way to the full combination.
                    VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN => {}
                    VK_BACK | VK_DELETE if !(ctrl || alt || shift) => {
                        input.pressed.set(None);
                        self.changed();
                    }
                    key => {
                        input.pressed.set(Some(Hotkey { ctrl, alt, shift, key: key.0 }));
                        self.changed();
                    }
                }
            }
            WM_CHAR | WM_SYSCHAR | WM_CONTEXTMENU => {}
            _ => return self.frame_message(message, w, l),
        }
        Some(LRESULT(0))
    }

    pub(super) fn number_message(&self, number: &Number, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match message {
            WM_KEYDOWN => match VIRTUAL_KEY(w.0 as u16) {
                VK_UP => self.step_number(number, 1),
                VK_DOWN => self.step_number(number, -1),
                _ => return None,
            },
            WM_CHAR => {
                let typed = char::from_u32(w.0 as u32).unwrap_or_default();
                if typed.is_control() || typed.is_ascii_digit() {
                    return None;
                }
            }
            // The arrows are on the frame.
            WM_NCHITTEST => {
                let mut place = RECT::default();
                // SAFETY: a plain question.
                let _ = unsafe { GetWindowRect(self.handle(), &mut place) };
                let x = i32::from(l.0 as u16 as i16);
                if x >= place.right - self.look.px(ARROWS) {
                    return Some(LRESULT(HTBORDER as isize));
                }
                return None;
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w.0 == HTBORDER as usize => {
                let mut place = RECT::default();
                // SAFETY: our own window.
                unsafe {
                    let _ = GetWindowRect(self.handle(), &mut place);
                    let _ = SetFocus(Some(self.handle()));
                    SetCapture(self.handle());
                    SetTimer(Some(self.handle()), REPEAT_TIMER, 400, None);
                }
                let y = i32::from((l.0 >> 16) as u16 as i16);
                let direction = if y < (place.top + place.bottom) / 2 { 1 } else { -1 };
                number.held.set(direction);
                self.step_number(number, direction);
            }
            WM_TIMER if w.0 == REPEAT_TIMER => {
                self.step_number(number, number.held.get());
                // SAFETY: our own window.
                unsafe { SetTimer(Some(self.handle()), REPEAT_TIMER, 60, None) };
            }
            WM_LBUTTONUP if number.held.get() != 0 => {
                // SAFETY: no preconditions.
                let _ = unsafe { ReleaseCapture() };
            }
            WM_CAPTURECHANGED if number.held.replace(0) != 0 => {
                // SAFETY: our own window.
                let _ = unsafe { KillTimer(Some(self.handle()), REPEAT_TIMER) };
            }
            _ => return self.frame_message(message, w, l),
        }
        Some(LRESULT(0))
    }

    /// Makes room for the frame and draws it.
    pub(super) fn frame_message(&self, message: u32, _: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match message {
            WM_NCCALCSIZE => {
                let line = self.line_height();
                // SAFETY: with and without the longer description the area comes first.
                let area = unsafe { &mut *(l.0 as *mut RECT) };
                let above = ((area.bottom - area.top - line) / 2).max(1);
                let below = (area.bottom - area.top - line - above).max(1);
                let (left, right) = match &self.kind {
                    Kind::Number(number) if number.is_swapped.get() => (ARROWS, SIDE),
                    Kind::Number(_) => (SIDE, ARROWS),
                    _ => (SIDE, SIDE),
                };
                area.left += self.look.px(left);
                area.right -= self.look.px(right);
                area.top += above;
                area.bottom -= below;
                Some(LRESULT(0))
            }
            WM_NCPAINT => {
                self.paint_frame();
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn line_height(&self) -> i32 {
        let mut metrics = TEXTMETRICW::default();
        // SAFETY: the device context of the screen is given back.
        unsafe {
            let dc = GetDC(None);
            let before = SelectObject(dc, self.look.tools.borrow().font.into());
            let _ = GetTextMetricsW(dc, &mut metrics);
            SelectObject(dc, before);
            ReleaseDC(None, dc);
        }
        metrics.tmHeight.max(1)
    }

    /// Makes sure that the arrows have their room on the right.
    pub(super) fn check_number_frame(&self) {
        let Kind::Number(number) = &self.kind else { return };
        let (place, inside, (x, _)) = self.outline();
        if x > place.right - place.left - inside.right - x {
            number.is_swapped.set(!number.is_swapped.get());
            let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            // SAFETY: our own control.
            let _ = unsafe { SetWindowPos(self.handle(), None, 0, 0, 0, 0, flags) };
        }
    }

    /// The place on the screen, the inside, and where that starts.
    fn outline(&self) -> (RECT, RECT, (i32, i32)) {
        let (mut place, mut inside, mut corner) = (RECT::default(), RECT::default(), POINT::default());
        // SAFETY: plain questions.
        unsafe {
            let _ = GetWindowRect(self.handle(), &mut place);
            let _ = GetClientRect(self.handle(), &mut inside);
            let _ = ClientToScreen(self.handle(), &mut corner);
        }
        (place, inside, (corner.x - place.left, corner.y - place.top))
    }

    fn paint_frame(&self) {
        let theme = self.look.theme();
        let has_focus = self.has_focus();
        let (place, inside, (x, y)) = self.outline();
        // SAFETY: the device context is given back, and what is selected is put back.
        unsafe {
            let all = RECT { left: 0, top: 0, right: place.right - place.left, bottom: place.bottom - place.top };
            let dc = GetWindowDC(Some(self.handle()));
            ExcludeClipRect(dc, x, y, x + inside.right, y + inside.bottom);
            let fill = |area: RECT, color| {
                let brush = CreateSolidBrush(colorref(color));
                FillRect(dc, &area, brush);
                let _ = DeleteObject(brush.into());
            };
            fill(all, if has_focus { theme.accent } else { theme.border });
            let line = if has_focus { 2 } else { 1 };
            fill(RECT { left: 1, top: 1, right: all.right - 1, bottom: all.bottom - line }, theme.surface);
            if matches!(self.kind, Kind::Number(_)) {
                let color = if self.is_enabled() { theme.dim_text } else { theme.border };
                let brush = CreateSolidBrush(colorref(color));
                let pen = CreatePen(PS_SOLID, 1, colorref(color));
                let before = (SelectObject(dc, brush.into()), SelectObject(dc, pen.into()));
                let middle = all.right - self.look.px(ARROWS) / 2 - 1;
                let (size, gap) = (self.look.px(3.0), self.look.px(3.0));
                for direction in [-1, 1] {
                    let base = all.bottom / 2 + direction * gap;
                    let points = [
                        POINT { x: middle - size, y: base },
                        POINT { x: middle + size, y: base },
                        POINT { x: middle, y: base + direction * size },
                    ];
                    let _ = Polygon(dc, &points);
                }
                SelectObject(dc, before.0);
                SelectObject(dc, before.1);
                let _ = DeleteObject(brush.into());
                let _ = DeleteObject(pen.into());
            }
            ReleaseDC(Some(self.handle()), dc);
        }
    }
}
