//! The animation at the start. HotCPU starts meanwhile.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use hotcpu_core::log::{self, Problem};
use hotcpu_core::settings::Spot as Rect;
use hotcpu_core::theme::Color;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::picture;
use crate::screens;
use crate::window::{Handler, Window};

/// Both pictures hold all frames, 8 in a row. They differ in the color of the texts.
const FOR_DARK: &[u8] = include_bytes!("../images/SplashOnDark.png");
const FOR_LIGHT: &[u8] = include_bytes!("../images/Splash.png");
const SIZE: i32 = 256;
const COLUMNS: i32 = 8;
const FRAMES: i32 = 32;
const DURATION_MS: u128 = 1000;
const TIMER: usize = 1;

/// Where the texts are during the whole animation: HOT, CPU and the address.
const TEXTS: [Rect; 3] = [
    Rect { x: 124, y: 65, width: 123, height: 42 },
    Rect { x: 122, y: 126, width: 117, height: 41 },
    Rect { x: 66, y: 217, width: 177, height: 27 },
];

/// Runs for a second on a thread of its own, so that it moves evenly while HotCPU starts.
pub fn start() {
    std::thread::spawn(|| {
        if let Err(e) = run() {
            log::error("App", "The start animation failed", &Problem::from(e));
        }
    });
}

struct State {
    frames: Bitmap,
    started: Instant,
    shown: Cell<i32>,
}

/// In the middle of the main screen.
fn run() -> Result<()> {
    // SAFETY: the first use of COM on this thread, which ends with the animation.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let screen = screens::all().first().map(|screen| screen.working).unwrap_or_default();
    let (x, y) = (screen.x + (screen.width - SIZE) / 2, screen.y + (screen.height - SIZE) / 2);
    let frames = Bitmap::new(SIZE * COLUMNS, SIZE * FRAMES / COLUMNS)?;
    // SAFETY: nobody else holds the pixels.
    let pixels = unsafe { frames.pixels() };
    pixels.copy_from_slice(&picture::read_png(FOR_DARK)?);
    choose_texts(pixels, &behind(x, y)?)?;

    let state = Rc::new(State { frames, started: Instant::now(), shown: Cell::new(-1) });
    let ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    let handler = Rc::clone(&state) as Rc<dyn Handler>;
    let window = Window::new(w!("HotCPU.Splash"), handler, WS_POPUP, ex_style, (x, y, SIZE, SIZE))?;
    state.show_frame(window.handle(), 0)?;
    let mut message = MSG::default();
    // SAFETY: the window is ours, and an ordinary message loop.
    unsafe {
        let _ = ShowWindow(window.handle(), SW_SHOWNOACTIVATE);
        SetTimer(Some(window.handle()), TIMER, 15, None);
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

impl State {
    fn show_frame(&self, window: HWND, frame: i32) -> Result<()> {
        if self.shown.replace(frame) == frame {
            return Ok(());
        }
        let from = POINT { x: frame % COLUMNS * SIZE, y: frame / COLUMNS * SIZE };
        let size = windows::Win32::Foundation::SIZE { cx: SIZE, cy: SIZE };
        let blend = BLENDFUNCTION { SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        // SAFETY: everything lives for the length of the call.
        unsafe {
            UpdateLayeredWindow(
                window,
                None,
                None,
                Some(&size),
                Some(self.frames.dc),
                Some(&from),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }
}

impl Handler for State {
    fn message(&self, window: HWND, message: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
        if message != WM_TIMER {
            return None;
        }
        // Late frames are left out.
        let passed = self.started.elapsed().as_millis();
        let frame = (passed * FRAMES as u128 / DURATION_MS) as i32;
        if frame >= FRAMES || self.show_frame(window, frame).is_err() {
            // SAFETY: ends the message loop of this thread.
            unsafe { PostQuitMessage(0) };
        }
        Some(LRESULT(0))
    }
}

/// Takes the dark texts where the screen behind is bright.
fn choose_texts(frames: &mut [u8], behind: &[u8]) -> Result<()> {
    let bright: Vec<_> = TEXTS.into_iter().filter(|&text| is_bright(behind, text)).collect();
    if bright.is_empty() {
        return Ok(());
    }
    let other = picture::read_png(FOR_LIGHT)?;
    let width = (SIZE * COLUMNS) as usize;
    for frame in 0..FRAMES {
        for text in &bright {
            let x = (frame % COLUMNS * SIZE + text.x) as usize;
            let y = (frame / COLUMNS * SIZE + text.y) as usize;
            for row in y..y + text.height as usize {
                let line = (row * width + x) * 4..(row * width + x + text.width as usize) * 4;
                frames[line.clone()].copy_from_slice(&other[line]);
            }
        }
    }
    Ok(())
}

/// Votes over a grid, so that a few bright or dark details do not decide.
fn is_bright(behind: &[u8], area: Rect) -> bool {
    let rows = (area.y + 2..area.y + area.height).step_by(5);
    let points = rows.flat_map(|y| (area.x + 2..area.x + area.width).step_by(5).map(move |x| (x, y)));
    let votes = points.map(|(x, y)| {
        let at = ((y * SIZE + x) * 4) as usize;
        let color = Color::rgb(behind[at + 2], behind[at + 1], behind[at]);
        // Black and white can be read equally well on this luminance.
        if color.luminance() > 0.18 { 1 } else { -1 }
    });
    votes.sum::<i32>() > 0
}

/// What the screen shows where the animation will be.
fn behind(x: i32, y: i32) -> Result<Vec<u8>> {
    let copy = Bitmap::new(SIZE, SIZE)?;
    // SAFETY: the device context of the screen is given back, and nobody else holds the pixels.
    unsafe {
        let screen = GetDC(None);
        let result = BitBlt(copy.dc, 0, 0, SIZE, SIZE, Some(screen), x, y, SRCCOPY);
        ReleaseDC(None, screen);
        result?;
        let _ = GdiFlush();
        Ok(copy.pixels().to_vec())
    }
}

/// A picture that GDI can draw, with its pixels in memory: blue, green, red and alpha.
struct Bitmap {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u8,
    length: usize,
}

impl Bitmap {
    fn new(width: i32, height: i32) -> Result<Self> {
        let description = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // From the top.
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: the description lives for the length of the call.
        unsafe {
            let bitmap = CreateDIBSection(None, &description, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let before = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, before, bits: bits.cast(), length: (width * height * 4) as usize })
        }
    }

    /// # Safety
    /// Only one at a time, and not while GDI draws on it.
    #[expect(clippy::mut_from_ref)]
    unsafe fn pixels(&self) -> &mut [u8] {
        // SAFETY: Windows gave this much memory, and it lives as long as the bitmap.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.length) }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: created by `new`.
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_of_the_background_decides() {
        let mut behind = vec![255; (SIZE * SIZE * 4) as usize];
        assert!(TEXTS.into_iter().all(|text| is_bright(&behind, text)));
        // Dark on the left of x = 220, so on most of every text.
        for (i, value) in behind.iter_mut().enumerate() {
            if (i as i32 / 4) % SIZE < 220 {
                *value = 0;
            }
        }
        assert!(!TEXTS.into_iter().any(|text| is_bright(&behind, text)));
    }
}
