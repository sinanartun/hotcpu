//! Drawing with Direct2D and DirectWrite into a picture.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{HSTRING, Result, w};
use windows_numerics::Vector2;

pub type Color = D2D1_COLOR_F;

pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    argb(255, r, g, b)
}

pub fn argb(a: u8, r: u8, g: u8, b: u8) -> Color {
    let f = |v: u8| v as f32 / 255.0;
    D2D1_COLOR_F { r: f(r), g: f(g), b: f(b), a: f(a) }
}

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }

    fn rounded(self, radius: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT { rect: self.d2d(), radiusX: radius, radiusY: radius }
    }
}

/// A font size in points, as Windows Forms counts them, and a weight.
#[derive(Clone, Copy)]
pub struct Font {
    pub points: f32,
    pub weight: DWRITE_FONT_WEIGHT,
}

impl Font {
    pub fn pixels(self) -> f32 {
        self.points * 96.0 / 72.0
    }
}

pub struct Canvas {
    imaging: IWICImagingFactory,
    bitmap: IWICBitmap,
    factory: ID2D1Factory,
    target: ID2D1RenderTarget,
    pub text: Text,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        // SAFETY: COM is started on this thread before any of its objects are made, and every
        // description passed lives for the length of the call.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let imaging: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = imaging.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand)?;
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateWicBitmapRenderTarget(
                &bitmap,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                },
            )?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Self { imaging, bitmap, factory, target, text: Text::new()? })
        }
    }

    pub fn paint(&self, draw: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        // SAFETY: BeginDraw and EndDraw are paired.
        unsafe {
            self.target.BeginDraw();
            let drawn = draw(self);
            let ended = self.target.EndDraw(None, None);
            drawn.and(ended)
        }
    }

    pub fn move_to(&self, x: f32, y: f32, scale: f32) {
        let m = windows_numerics::Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x, m32: y };
        // SAFETY: only sets the transform.
        unsafe { self.target.SetTransform(&m) };
    }

    fn solid(&self, color: Color) -> Result<ID2D1SolidColorBrush> {
        // SAFETY: the color lives for the length of the call.
        unsafe { self.target.CreateSolidColorBrush(&color, None) }
    }

    fn gradient(&self, from: Vector2, to: Vector2, start: Color, end: Color) -> Result<ID2D1LinearGradientBrush> {
        let stops =
            [D2D1_GRADIENT_STOP { position: 0.0, color: start }, D2D1_GRADIENT_STOP { position: 1.0, color: end }];
        // SAFETY: the stops are copied during the call.
        unsafe {
            let stops = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: from, endPoint: to };
            self.target.CreateLinearGradientBrush(&line, None, &stops)
        }
    }

    pub fn clear(&self, color: Color) {
        // SAFETY: called while painting.
        unsafe { self.target.Clear(Some(&color)) };
    }

    pub fn fill(&self, rect: Rect, radius: f32, color: Color) -> Result<()> {
        let brush = self.solid(color)?;
        // SAFETY: called while painting, with a brush of this target.
        unsafe { self.target.FillRoundedRectangle(&rect.rounded(radius), &brush) };
        Ok(())
    }

    /// Fills with a gradient that runs along `line`, which may be longer than the rectangle.
    pub fn fill_gradient(
        &self,
        rect: Rect,
        radius: f32,
        line: (Vector2, Vector2),
        colors: (Color, Color),
    ) -> Result<()> {
        let brush = self.gradient(line.0, line.1, colors.0, colors.1)?;
        // SAFETY: as in fill.
        unsafe { self.target.FillRoundedRectangle(&rect.rounded(radius), &brush) };
        Ok(())
    }

    pub fn outline(&self, rect: Rect, radius: f32, color: Color, width: f32) -> Result<()> {
        let brush = self.solid(color)?;
        // SAFETY: as in fill.
        unsafe { self.target.DrawRoundedRectangle(&rect.rounded(radius), &brush, width, None) };
        Ok(())
    }

    pub fn dot(&self, x: f32, y: f32, radius: f32, color: Color) -> Result<()> {
        let brush = self.solid(color)?;
        let ellipse = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius };
        // SAFETY: as in fill.
        unsafe { self.target.FillEllipse(&ellipse, &brush) };
        Ok(())
    }

    /// A line chart of values from 0 to 100 with a fading area under it.
    pub fn sparkline(&self, rect: Rect, samples: &[f32], color: Color, width: f32) -> Result<()> {
        if samples.len() < 2 {
            return Ok(());
        }
        let step = rect.w / (samples.len() - 1) as f32;
        let bottom = rect.y + rect.h;
        let points: Vec<Vector2> = samples
            .iter()
            .enumerate()
            .map(|(i, s)| Vector2 { x: rect.x + i as f32 * step, y: bottom - (s / 100.0).clamp(0.0, 1.0) * rect.h })
            .collect();
        let first = Vector2 { x: rect.x, y: bottom };
        let last = Vector2 { x: rect.x + rect.w, y: bottom };

        let area = self.path(first, &[&points[..], &[last]].concat(), true)?;
        let line = self.path(points[0], &points[1..], false)?;
        let fade = self.gradient(
            Vector2 { x: rect.x, y: rect.y },
            first,
            Color { a: 80.0 / 255.0, ..color },
            Color { a: 0.0, ..color },
        )?;
        let brush = self.solid(color)?;
        // SAFETY: as in fill.
        unsafe {
            self.target.FillGeometry(&area, &fade, None);
            self.target.DrawGeometry(&line, &brush, width, None);
        }
        Ok(())
    }

    fn path(&self, start: Vector2, lines: &[Vector2], closed: bool) -> Result<ID2D1PathGeometry> {
        // SAFETY: the sink is closed before the geometry is used.
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(start, if closed { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            sink.AddLines(lines);
            sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close()?;
            Ok(path)
        }
    }

    /// Draws a line of text with its top left corner at the point.
    pub fn draw_text(&self, layout: &IDWriteTextLayout, x: f32, y: f32, color: Color) -> Result<()> {
        let brush = self.solid(color)?;
        let options = D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
        // SAFETY: as in fill.
        unsafe { self.target.DrawTextLayout(Vector2 { x, y }, layout, &brush, options) };
        Ok(())
    }

    pub fn save_png(&self, file: &Path) -> Result<()> {
        // SAFETY: the encoder's objects are committed in the order WIC wants.
        unsafe {
            let stream = self.imaging.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
            let encoder = self.imaging.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.expect("CreateNewFrame succeeded");
            frame.Initialize(None)?;
            frame.WriteSource(&self.bitmap, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()
        }
    }
}

pub struct Text {
    factory: IDWriteFactory,
}

impl Text {
    pub fn new() -> Result<Self> {
        // SAFETY: no preconditions.
        Ok(Self { factory: unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? } })
    }

    /// One line of text. Windows chooses other fonts for letters that Segoe UI lacks, joins
    /// and orders them. The language matters for that: Chinese and Japanese share letters.
    pub fn layout(&self, text: &str, font: Font, language: &str, rtl: bool) -> Result<IDWriteTextLayout> {
        // SAFETY: all strings live for the length of the calls.
        unsafe {
            let format = self.factory.CreateTextFormat(
                w!("Segoe UI"),
                None,
                font.weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font.pixels(),
                &HSTRING::from(language),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = self.factory.CreateTextLayout(&wide, &format, 0.0, 0.0)?;
            if rtl {
                // Ordered from the right, but still placed by its left edge.
                layout.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            }
            Ok(layout)
        }
    }

    pub fn size(layout: &IDWriteTextLayout) -> Result<(f32, f32)> {
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: m is a valid place for the result.
        unsafe { layout.GetMetrics(&mut m)? };
        Ok((m.widthIncludingTrailingWhitespace, m.height))
    }

    /// How many letters no installed font has. They would be drawn as empty boxes.
    pub fn missing_glyphs(layout: &IDWriteTextLayout) -> Result<usize> {
        let missing = Arc::new(AtomicUsize::new(0));
        let counter: IDWriteTextRenderer = GlyphCounter(missing.clone()).into();
        // SAFETY: the renderer only looks at the glyph runs it gets.
        unsafe { layout.Draw(None, &counter, 0.0, 0.0)? };
        Ok(missing.load(Ordering::Relaxed))
    }
}

#[windows_core::implement(IDWriteTextRenderer)]
struct GlyphCounter(Arc<AtomicUsize>);

impl IDWritePixelSnapping_Impl for GlyphCounter_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const std::ffi::c_void) -> Result<windows::core::BOOL> {
        Ok(true.into())
    }

    fn GetCurrentTransform(&self, _: *const std::ffi::c_void, transform: *mut DWRITE_MATRIX) -> Result<()> {
        // SAFETY: DirectWrite passes a place for the result.
        unsafe { *transform = DWRITE_MATRIX { m11: 1.0, m22: 1.0, ..Default::default() } };
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const std::ffi::c_void) -> Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for GlyphCounter_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const std::ffi::c_void,
        _: f32,
        _: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: windows::core::Ref<windows::core::IUnknown>,
    ) -> Result<()> {
        // SAFETY: DirectWrite passes a valid run with glyphCount indices.
        let glyphs = unsafe { std::slice::from_raw_parts((*run).glyphIndices, (*run).glyphCount as usize) };
        self.0.fetch_add(glyphs.iter().filter(|&&g| g == 0).count(), Ordering::Relaxed);
        Ok(())
    }

    fn DrawUnderline(
        &self,
        _: *const std::ffi::c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: windows::core::Ref<windows::core::IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _: *const std::ffi::c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: windows::core::Ref<windows::core::IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        _: *const std::ffi::c_void,
        _: f32,
        _: f32,
        _: windows::core::Ref<IDWriteInlineObject>,
        _: windows::core::BOOL,
        _: windows::core::BOOL,
        _: windows::core::Ref<windows::core::IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
}
