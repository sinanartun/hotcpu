//! A slider: one of Windows, which jumps to the mouse and is drawn like the rest.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::*;
use windows::Win32::UI::Controls::{TBM_GETRANGEMAX, TBM_GETRANGEMIN, TBM_SETPOS, TBM_SETRANGE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{Control, Kind};
use crate::window::position;

// The windows crate leaves it out.
const TBM_GETPOS: u32 = WM_USER;

/// Room for the thumb at both ends.
pub(super) const PAD: f32 = 9.0;

pub(crate) struct Slider {
    /// The values that can be chosen, with the same distance between all of them.
    stops: RefCell<Vec<i32>>,
    is_dragged: Cell<bool>,
}

impl Slider {
    pub(crate) fn new() -> Self {
        Self { stops: RefCell::new(vec![0]), is_dragged: Cell::new(false) }
    }

    pub(super) fn is_dragged(&self) -> bool {
        self.is_dragged.get()
    }
}

impl Control {
    /// Chooses from a list. A current value that is not in it gets a place of its own, so that it
    /// stays as it is until the slider is moved.
    pub fn set_stops(&self, stops: impl IntoIterator<Item = i32>, current: i32) {
        let Kind::Slider(slider) = &self.kind else { return };
        let mut stops: Vec<i32> = stops.into_iter().chain([current]).collect();
        stops.sort_unstable();
        stops.dedup();
        let at = stops.iter().position(|&stop| stop == current).unwrap_or(0);
        let last = stops.len() - 1;
        *slider.stops.borrow_mut() = stops;
        self.send(TBM_SETRANGE, 1, (last << 16) as isize);
        self.send(TBM_SETPOS, 1, at as isize);
        self.redraw();
    }

    pub fn stop(&self) -> i32 {
        let Kind::Slider(slider) = &self.kind else { return 0 };
        let at = usize::try_from(self.send(TBM_GETPOS, 0, 0)).unwrap_or(0);
        let stops = slider.stops.borrow();
        stops[at.min(stops.len() - 1)]
    }

    /// Where the thumb is, from 0 to 1.
    pub(super) fn slider_part(&self) -> f32 {
        let [min, max, now] = [TBM_GETRANGEMIN, TBM_GETRANGEMAX, TBM_GETPOS].map(|m| self.send(m, 0, 0) as f32);
        if max > min { (now - min) / (max - min) } else { 0.0 }
    }

    /// Moves the thumb and tells the window about it.
    fn move_slider(&self, to: isize) {
        let last = self.send(TBM_GETRANGEMAX, 0, 0);
        let to = to.clamp(0, last);
        if to != self.send(TBM_GETPOS, 0, 0) {
            self.send(TBM_SETPOS, 1, to);
            self.redraw();
            self.changed();
        }
    }

    pub(super) fn slider_message(&self, slider: &Slider, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let window = self.handle();
        let follow = || {
            let pad = PAD * self.look.scale();
            let width = (self.place.get().w * self.look.scale() - 2.0 * pad).max(1.0);
            let part = ((position(l).0 as f32 - pad) / width).clamp(0.0, 1.0);
            let last = self.send(TBM_GETRANGEMAX, 0, 0) as f32;
            self.move_slider((part * last).round() as isize);
        };
        match message {
            WM_LBUTTONDOWN => {
                slider.is_dragged.set(true);
                // SAFETY: our own window.
                unsafe {
                    let _ = SetFocus(Some(window));
                    SetCapture(window);
                }
                follow();
            }
            WM_MOUSEMOVE if slider.is_dragged() => follow(),
            WM_LBUTTONUP => {
                // SAFETY: no preconditions.
                let _ = unsafe { ReleaseCapture() };
            }
            WM_CAPTURECHANGED => {
                slider.is_dragged.set(false);
                self.redraw();
            }
            // Of its own accord Windows moves it down with the "up" key.
            WM_KEYDOWN => {
                let now = self.send(TBM_GETPOS, 0, 0);
                let to = match VIRTUAL_KEY(w.0 as u16) {
                    VK_RIGHT | VK_UP => now + 1,
                    VK_LEFT | VK_DOWN => now - 1,
                    VK_HOME => 0,
                    VK_END => isize::MAX,
                    _ => return None,
                };
                self.move_slider(to);
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
