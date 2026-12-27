//! One slider with three thumbs for the limits of a device. The numbers below it do the same with
//! the keyboard.

use std::cell::Cell;
use std::sync::Once;

use hotcpu_core::temperature::{Limits, MAX_LIMIT, MIN_LIMIT};
use hotcpu_core::theme::Color;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::{Control, Kind};
use crate::canvas::{Canvas, Paint, Rect};
use crate::window::position;

const THUMB: f32 = 12.0;
const TRACK: f32 = 10.0;

pub(crate) struct Track {
    pub limits: Cell<Limits>,
    /// Cool, warm, hot and critical.
    pub colors: Cell<[Color; 4]>,
    dragged: Cell<Option<usize>>,
}

impl Track {
    pub(crate) fn new() -> Self {
        let colors = Cell::new([Color::WHITE; 4]);
        Self { limits: Cell::new(Limits::new(60.0, 80.0, 90.0)), colors, dragged: Cell::new(None) }
    }
}

pub(super) fn class() -> PCWSTR {
    static REGISTERED: Once = Once::new();
    let name = w!("HotCPU.Limits");
    REGISTERED.call_once(|| {
        // SAFETY: the description lives for the length of the call.
        unsafe {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(plain),
                hInstance: GetModuleHandleW(None).map(Into::into).unwrap_or_default(),
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassExW(&class);
        }
    });
    name
}

unsafe extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: handed on as it came.
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn values(limits: Limits) -> [f64; 3] {
    [limits.warm, limits.hot, limits.critical]
}

impl Control {
    pub fn limits(&self) -> Limits {
        if let Kind::Limits(track) = &self.kind { track.limits.get() } else { Limits::new(60.0, 80.0, 90.0) }
    }

    pub fn show_limits(&self, limits: Limits) {
        if let Kind::Limits(track) = &self.kind {
            track.limits.set(limits.repaired());
            self.redraw();
        }
    }

    pub fn set_colors(&self, colors: [Color; 4]) {
        if let Kind::Limits(track) = &self.kind {
            track.colors.set(colors);
            self.redraw();
        }
    }

    /// From the left end of the track to a limit, or the other way: right to left, the lowest limit
    /// is on the right, like the numbers below.
    fn in_reading_direction(&self, part: f32) -> f32 {
        if self.look.is_right_to_left() { 1.0 - part } else { part }
    }

    fn thumb_x(&self, value: f64) -> f32 {
        let part = ((value - MIN_LIMIT) / (MAX_LIMIT - MIN_LIMIT)).clamp(0.0, 1.0) as f32;
        THUMB / 2.0 + (self.place.get().w - THUMB) * self.in_reading_direction(part)
    }

    pub(super) fn limits_message(&self, track: &Track, message: u32, _: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let x = position(l).0 as f32 / self.look.scale();
        match message {
            WM_LBUTTONDOWN => {
                let distance = |i: &usize| (self.thumb_x(values(track.limits.get())[*i]) - x).abs();
                let nearest = (0..3).min_by(|a, b| distance(a).total_cmp(&distance(b)));
                track.dragged.set(nearest.filter(|i| distance(i) < THUMB));
                // SAFETY: our own window.
                unsafe { SetCapture(self.handle()) };
            }
            WM_MOUSEMOVE => {
                let dragged = track.dragged.get()?;
                let part = (x - THUMB / 2.0) / (self.place.get().w - THUMB).max(1.0);
                let part = f64::from(self.in_reading_direction(part).clamp(0.0, 1.0));
                let value = (MIN_LIMIT + part * (MAX_LIMIT - MIN_LIMIT)).trunc();
                let mut limits = track.limits.get();
                match dragged {
                    0 => limits.warm = value.min(limits.hot - 1.0).max(MIN_LIMIT),
                    1 => limits.hot = value.min(limits.critical - 1.0).max(limits.warm + 1.0),
                    _ => limits.critical = value.max(limits.hot + 1.0).min(MAX_LIMIT),
                }
                if limits != track.limits.replace(limits) {
                    self.redraw();
                    self.changed();
                }
            }
            WM_LBUTTONUP => {
                // SAFETY: no preconditions.
                let _ = unsafe { ReleaseCapture() };
            }
            WM_CAPTURECHANGED => track.dragged.set(None),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    pub(super) fn draw_limits(&self, c: &Canvas, track: &Track, area: Rect) {
        let y = (area.h - TRACK) / 2.0;
        let bar = Rect::new(THUMB / 2.0, y, area.w - THUMB, TRACK);
        let colors = track.colors.get();
        let limits = values(track.limits.get());
        // From one limit to the next, and the last color up to the end.
        let start = self.thumb_x(MIN_LIMIT);
        let ends = [self.thumb_x(limits[0]), self.thumb_x(limits[1]), self.thumb_x(limits[2])];
        let mut from = start;
        // The rounded ends come first, and the pieces cover the rest.
        let half = Rect::new(bar.x, bar.y, bar.w / 2.0, bar.h);
        let other = Rect::new(bar.x + bar.w / 2.0, bar.y, bar.w / 2.0, bar.h);
        let (left, right) = if self.look.is_right_to_left() { (colors[3], colors[0]) } else { (colors[0], colors[3]) };
        c.fill(half, 4.0, left);
        c.fill(other, 4.0, right);
        let inside = |x: f32| x.clamp(bar.x + 4.0, bar.right() - 4.0);
        for (i, end) in ends.into_iter().chain([self.thumb_x(MAX_LIMIT)]).enumerate() {
            let (a, b) = (inside(from.min(end)), inside(from.max(end)));
            let (first, second) = (colors[i], colors[(i + 1).min(3)]);
            let (first, second) = if end < from { (second, first) } else { (first, second) };
            if b > a {
                let piece = Rect::new(a, bar.y, b - a, bar.h);
                c.fill(piece, 0.0, Paint::Linear(piece, 0.0, first, second));
            }
            from = end;
        }
        for (i, value) in limits.into_iter().enumerate() {
            let (x, y, radius) = (self.thumb_x(value), area.h / 2.0, THUMB / 2.0);
            c.ellipse(Rect::circle(x + 1.0, y + 1.0, radius), Color::argb(50, 0, 0, 0));
            c.ellipse(Rect::circle(x, y, radius), colors[i + 1]);
            c.ring(Rect::circle(x, y, radius), Color::WHITE, 2.0);
        }
    }
}
