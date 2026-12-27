//! The pictures next to the clock: a number, or HotCPU's pepper with a colored dot.

use std::cell::RefCell;

use hotcpu_core::settings::Settings;
use hotcpu_core::theme::Color;
use hotcpu_core::tray::Face;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::canvas::{Ends, Paint, Pen, Rect, UserFont};
use crate::picture::Picture;

/// Pixels with this much alpha count as drawn.
const INK: u8 = 8;
const MIN_FONT: f32 = 6.0;

/// A square of pixels: blue, green, red and alpha, with the colors multiplied by alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

/// The part that is drawn on: left, top, right and bottom.
type Bounds = (usize, usize, usize, usize);

impl Pixels {
    fn new(width: usize, height: usize) -> Self {
        Self { width, height, data: vec![0; width * height * 4] }
    }

    fn at(&mut self, x: usize, y: usize) -> &mut [u8] {
        let start = (y * self.width + x) * 4;
        &mut self.data[start..start + 4]
    }

    fn ink(&self) -> Option<Bounds> {
        let mut bounds: Option<Bounds> = None;
        for (i, pixel) in self.data.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] > INK {
                let (x, y) = (i % self.width, i / self.width);
                let (left, top, right, bottom) = bounds.unwrap_or((x, y, x, y));
                bounds = Some((left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)));
            }
        }
        bounds
    }

    /// Draws a circle, with soft edges, over what is there.
    fn dot(&mut self, x: f32, y: f32, radius: f32, color: Color) {
        self.each_in_circle(x, y, radius, |pixel, part| {
            for (value, new) in pixel.iter_mut().zip([color.b, color.g, color.r, 255]) {
                *value = (f32::from(*value) * (1.0 - part) + f32::from(new) * part).round() as u8;
            }
        });
    }

    fn erase_dot(&mut self, x: f32, y: f32, radius: f32) {
        self.each_in_circle(x, y, radius, |pixel, part| {
            pixel.iter_mut().for_each(|value| *value = (f32::from(*value) * (1.0 - part)).round() as u8);
        });
    }

    fn each_in_circle(&mut self, x: f32, y: f32, radius: f32, mut change: impl FnMut(&mut [u8], f32)) {
        for row in 0..self.height {
            for column in 0..self.width {
                let distance = (column as f32 + 0.5 - x).hypot(row as f32 + 0.5 - y);
                let part = (radius + 0.5 - distance).clamp(0.0, 1.0);
                if part > 0.0 {
                    change(self.at(column, row), part);
                }
            }
        }
    }
}

/// COM has to be started on this thread.
pub fn draw(face: &Face, size: usize, settings: &Settings) -> Result<Pixels> {
    match face {
        Face::Text { text, color, is_speed } => draw_text(text, *color, *is_speed, size, settings),
        Face::Pepper(color) => draw_pepper(*color, size),
        Face::Warning => draw_warning(size),
    }
}

/// HotCPU's pepper, with a dot in the color of the temperature.
fn draw_pepper(color: Color, size: usize) -> Result<Pixels> {
    thread_local! {
        /// The last size, because reading the picture takes much longer than all the rest.
        static PEPPER: RefCell<Option<(usize, Pixels)>> = const { RefCell::new(None) };
    }
    let mut pixels = PEPPER.with_borrow_mut(|known| -> Result<Pixels> {
        match known {
            Some((known, pixels)) if *known == size => Ok(pixels.clone()),
            _ => {
                let pepper = pepper(size)?;
                *known = Some((size, pepper.clone()));
                Ok(pepper)
            }
        }
    })?;
    let s = size as f32;
    let dot = (s * 0.44).round_ties_even();
    let (middle, radius) = (s - dot / 2.0, dot / 2.0);
    // A clear gap separates the dot from the pepper on any taskbar color, and a darker rim keeps
    // light colors such as cyan visible on a light taskbar.
    pixels.erase_dot(middle, middle, radius + (s * 0.07).max(1.0));
    let darker = |v: u8| (u32::from(v) * 6 / 10) as u8;
    pixels.dot(middle, middle, radius, Color::rgb(darker(color.r), darker(color.g), darker(color.b)));
    pixels.dot(middle, middle, radius - (s * 0.05).max(0.75), color);
    Ok(pixels)
}

/// As high as the icon.
fn pepper(size: usize) -> Result<Pixels> {
    let file = include_bytes!("../images/pepper.png");
    // SAFETY: the file outlives the stream, and every buffer has the size that is given with it.
    unsafe {
        let imaging: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = imaging.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let decoder = imaging.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &decoder.GetFrame(0)?)?;
        let copy = |source: &IWICBitmapSource| -> Result<Pixels> {
            let (mut width, mut height) = (0, 0);
            source.GetSize(&mut width, &mut height)?;
            let mut pixels = Pixels::new(width as usize, height as usize);
            source.CopyPixels(std::ptr::null(), width * 4, &mut pixels.data)?;
            Ok(pixels)
        };
        let Some((left, top, right, bottom)) = copy(&source)?.ink() else { return Ok(Pixels::new(size, size)) };
        let clipper = imaging.CreateBitmapClipper()?;
        let ink =
            WICRect { X: left as i32, Y: top as i32, Width: (right - left) as i32, Height: (bottom - top) as i32 };
        clipper.Initialize(&source, &ink)?;
        let scaler = imaging.CreateBitmapScaler()?;
        let width = (size * (right - left)).div_ceil(bottom - top).min(size);
        scaler.Initialize(&clipper, width as u32, size as u32, WICBitmapInterpolationModeFant)?;
        let small = copy(&windows::core::Interface::cast(&scaler)?)?;

        let mut pixels = Pixels::new(size, size);
        let indent = ((size as f32 * 0.06).round() as usize).min(size - width);
        paste(&small, (0, 0, width, size), &mut pixels, (indent, 0));
        Ok(pixels)
    }
}

fn paste(from: &Pixels, (left, top, right, bottom): Bounds, to: &mut Pixels, (x, y): (usize, usize)) {
    for row in 0..bottom - top {
        let start = ((top + row) * from.width + left) * 4;
        let target = ((y + row) * to.width + x) * 4;
        let length = (right - left) * 4;
        to.data[target..target + length].copy_from_slice(&from.data[start..start + length]);
    }
}

/// An amber triangle with an exclamation mark.
fn draw_warning(size: usize) -> Result<Pixels> {
    let picture = Picture::new(size as u32, size as u32)?;
    let s = size as f32;
    let margin = (s * 0.08).max(1.0);
    let middle = s / 2.0;
    let bottom = s - margin - s * 0.04;
    let side = margin + s * 0.02;
    let triangle = [(middle, margin + s * 0.04), (s - side, bottom), (side, bottom)];
    let mark = Color::rgb(28, 28, 28);
    picture.canvas.paint(|c| {
        c.clear(Color::argb(0, 0, 0, 0));
        c.polygon(&triangle, Color::rgb(255, 185, 0));
        let edge =
            Pen { paint: Paint::Solid(Color::rgb(210, 130, 0)), width: s * 0.07, ends: Ends::Round, is_dotted: false };
        c.line(&[triangle[0], triangle[1], triangle[2], triangle[0]], edge);
        c.line(&[(middle, s * 0.34), (middle, s * 0.65)], Pen::round(mark, (s * 0.13).max(1.6)));
        c.ellipse(Rect::circle(middle, s * 0.78, (s * 0.07).max(0.9)), mark);
    })?;
    Ok(Pixels { width: size, height: size, data: picture.pixels()? })
}

/// As large as fits. The letters are placed by what is drawn of them: the room that a font keeps
/// around them is worth a lot in so few pixels.
fn draw_text(text: &str, color: Color, is_speed: bool, size: usize, settings: &Settings) -> Result<Pixels> {
    let scale = size as f32 / 16.0;
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    let Some(first) = lines.first() else { return Ok(Pixels::new(size, size)) };
    let mut start = settings.font_size as f32
        + match first.chars().count() {
            0..=2 => 8.0,
            3 => 5.0,
            4 => 3.0,
            _ => 1.0,
        };
    if first.contains(['↑', '↓']) {
        start -= 1.0;
    }
    if lines.len() > 1 {
        start -= 1.0;
    }
    if is_speed {
        start += 3.0;
    }

    let font = |pixels| UserFont {
        family: &settings.tray_font_family,
        pixels,
        is_bold: settings.tray_font_style & 1 != 0,
        is_italic: settings.tray_font_style & 2 != 0,
    };
    // Large enough for letters that do not fit yet.
    let room = size * 4;
    let picture = Picture::new(room as u32, room as u32)?;
    let mut pixels = start * scale;
    if lines.len() == 1 {
        // Makes "9" as high as "10", although there is room for a larger one.
        let fits = |pixels| {
            let (width, height) = picture.canvas.measure_user(first, &font(pixels));
            width.max(height) <= size as f32
        };
        for _ in 0..12 {
            if fits(pixels) || pixels - scale / 2.0 < MIN_FONT {
                break;
            }
            pixels -= scale / 2.0;
        }
    }
    loop {
        // Each line on its own: first the number, then its unit in smaller letters.
        let mut parts: Vec<(Pixels, Bounds)> = Vec::new();
        for (i, line) in lines.iter().take(2).enumerate() {
            let font = font(if i == 0 { pixels } else { (pixels * 0.55).max(5.0) });
            picture.canvas.paint(|c| {
                c.clear(Color::argb(0, 0, 0, 0));
                c.text_around(line, &font, color, room as f32 / 2.0, room as f32 / 2.0);
            })?;
            let drawn = Pixels { width: room, height: room, data: picture.pixels()? };
            if let Some(ink) = drawn.ink() {
                parts.push((drawn, ink));
            }
        }
        let gap = if parts.len() > 1 { scale.round().max(1.0) as usize } else { 0 };
        let width = parts.iter().map(|(_, (left, _, right, _))| right - left).max().unwrap_or(0);
        let height = parts.iter().map(|(_, (_, top, _, bottom))| bottom - top).sum::<usize>() + gap;
        let fits = width <= size && height <= size;
        if !fits && pixels > MIN_FONT {
            pixels = (pixels - 0.5).max(MIN_FONT);
            continue;
        }
        let mut icon = Pixels::new(size, size);
        let mut y = size.saturating_sub(height) / 2;
        for (drawn, (left, top, right, bottom)) in parts {
            // Even the smallest letters can be too wide; then the ends are cut.
            let (width, height) = ((right - left).min(size), (bottom - top).min(size - y));
            let left = left + (right - left - width) / 2;
            paste(&drawn, (left, top, left + width, top + height), &mut icon, ((size - width) / 2, y));
            y = (y + height + gap).min(size);
        }
        return Ok(icon);
    }
}

/// Destroyed when dropped.
#[derive(Debug, PartialEq)]
pub struct Icon(HICON);

impl Icon {
    pub fn new(pixels: &Pixels) -> Result<Self> {
        let (width, height) = (pixels.width, pixels.height);
        // The same as in an icon file: a header, the rows from the bottom up, and a mask that only
        // very old programs read. The colors there are not multiplied by alpha.
        let mask_row = width.div_ceil(32) * 4;
        let mut data = Vec::with_capacity(40 + pixels.data.len() + mask_row * height);
        for value in [40, width as u32, 2 * height as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            data.extend(value.to_le_bytes());
        }
        for row in pixels.data.chunks_exact(width * 4).rev() {
            for pixel in row.as_chunks::<4>().0.iter() {
                let alpha = u32::from(pixel[3]);
                let plain =
                    |value: u8| (u32::from(value) * 255 + alpha / 2).checked_div(alpha).unwrap_or(0).min(255) as u8;
                data.extend([plain(pixel[0]), plain(pixel[1]), plain(pixel[2]), pixel[3]]);
            }
        }
        data.resize(data.len() + mask_row * height, 0);
        /// The version of the format, the only one there is.
        const VERSION: u32 = 0x0003_0000;
        // SAFETY: the data is complete and is copied.
        unsafe { CreateIconFromResourceEx(&data, true, VERSION, width as i32, height as i32, LR_DEFAULTCOLOR) }
            .map(Self)
    }

    pub fn handle(&self) -> HICON {
        self.0
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: created by `new`; Windows has a copy of what it shows.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}
