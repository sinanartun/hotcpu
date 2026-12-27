//! Drawing with Direct2D and DirectWrite. All sizes are for 96 DPI; the canvas enlarges them.
//!
//! Direct2D reports most problems only at the end, so the drawing methods return nothing and
//! `paint` returns the first error.

use std::cell::{Cell, RefCell};
use std::ops::Range;

use hotcpu_core::theme::Color;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{HSTRING, Interface, PCWSTR, Param, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

/// GDI+, which the C# program draws with, leaves this space on both sides of a text, as a part of
/// the font size.
const TEXT_MARGIN: f32 = 1.0 / 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Smaller by this much on every side.
    pub fn inset(self, x: f32, y: f32) -> Self {
        Self::new(self.x + x, self.y + y, self.w - 2.0 * x, self.h - 2.0 * y)
    }

    pub fn circle(x: f32, y: f32, radius: f32) -> Self {
        Self::new(x - radius, y - radius, 2.0 * radius, 2.0 * radius)
    }

    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }

    fn rounded(self, radius: f32) -> D2D1_ROUNDED_RECT {
        let radius = radius.min(self.w / 2.0).min(self.h / 2.0);
        D2D1_ROUNDED_RECT { rect: self.d2d(), radiusX: radius, radiusY: radius }
    }

    fn ellipse(self) -> D2D1_ELLIPSE {
        let (x, y) = self.center();
        D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: self.w / 2.0, radiusY: self.h / 2.0 }
    }
}

/// A size in points and a weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
    family: PCWSTR,
    pub points: f32,
    weight: DWRITE_FONT_WEIGHT,
}

impl Font {
    pub const fn regular(points: f32) -> Self {
        Self { family: w!("Segoe UI"), points, weight: DWRITE_FONT_WEIGHT_NORMAL }
    }

    pub const fn light(points: f32) -> Self {
        Self { weight: DWRITE_FONT_WEIGHT_LIGHT, ..Self::regular(points) }
    }

    pub const fn semibold(points: f32) -> Self {
        Self { weight: DWRITE_FONT_WEIGHT_SEMI_BOLD, ..Self::regular(points) }
    }

    pub const fn bold(points: f32) -> Self {
        Self { weight: DWRITE_FONT_WEIGHT_BOLD, ..Self::regular(points) }
    }

    pub const fn mono(points: f32) -> Self {
        Self { family: w!("Consolas"), ..Self::regular(points) }
    }

    pub const fn mono_bold(points: f32) -> Self {
        Self { weight: DWRITE_FONT_WEIGHT_BOLD, ..Self::mono(points) }
    }

    fn pixels(self) -> f32 {
        self.points * 96.0 / 72.0
    }

    fn margin(self) -> f32 {
        self.pixels() * TEXT_MARGIN
    }
}

/// For the numbers in the tray icons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UserFont<'a> {
    pub family: &'a str,
    pub pixels: f32,
    pub is_bold: bool,
    pub is_italic: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Solid(Color),
    /// Runs through a rectangle in a direction: 0 is to the right, 90 is down.
    Linear(Rect, f32, Color, Color),
    /// From the middle of an ellipse to its edge.
    Radial(Rect, Color, Color),
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Paint::Solid(color)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ends {
    Flat,
    Round,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub paint: Paint,
    pub width: f32,
    pub ends: Ends,
}

impl Pen {
    pub fn new(paint: impl Into<Paint>, width: f32) -> Self {
        Self { paint: paint.into(), width, ends: Ends::Flat }
    }

    pub fn round(paint: impl Into<Paint>, width: f32) -> Self {
        Self { ends: Ends::Round, ..Self::new(paint, width) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

struct Strokes {
    flat: ID2D1StrokeStyle,
    round: ID2D1StrokeStyle,
}

pub struct Canvas {
    target: ID2D1RenderTarget,
    factory: ID2D1Factory,
    write: IDWriteFactory,
    strokes: Strokes,
    dpi_scale: Cell<f32>,
    zoom: Cell<f32>,
    language: RefCell<HSTRING>,
    is_right_to_left: Cell<bool>,
    error: RefCell<Option<windows::core::Error>>,
}

impl Canvas {
    pub fn new(factory: &ID2D1Factory, target: ID2D1RenderTarget) -> Result<Self> {
        let stroke = |cap| {
            let style = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: cap,
                endCap: cap,
                dashCap: D2D1_CAP_STYLE_FLAT,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
            };
            // SAFETY: the style is copied during the call.
            unsafe { factory.CreateStrokeStyle(&style, None) }
        };
        let strokes = Strokes { flat: stroke(D2D1_CAP_STYLE_FLAT)?, round: stroke(D2D1_CAP_STYLE_ROUND)? };
        // SAFETY: no preconditions.
        unsafe {
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Self {
                target,
                factory: factory.clone(),
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                strokes,
                dpi_scale: Cell::new(1.0),
                zoom: Cell::new(1.0),
                language: RefCell::new(HSTRING::from("en-US")),
                is_right_to_left: Cell::new(false),
                error: RefCell::new(None),
            })
        }
    }

    /// Everything on the target is drawn within one call of this.
    pub fn paint(&self, draw: impl FnOnce(&Self)) -> Result<()> {
        // SAFETY: BeginDraw and EndDraw are paired.
        unsafe {
            self.target.BeginDraw();
            draw(self);
            let ended = self.target.EndDraw(None, None);
            self.error.take().map_or(Ok(()), Err).and(ended)
        }
    }

    /// From here on (0, 0) is this pixel. `dpi_scale` is the scaling of the monitor and `zoom` is
    /// the user's own.
    pub fn move_to(&self, x: f32, y: f32, dpi_scale: f32, zoom: f32) {
        self.dpi_scale.set(dpi_scale);
        self.zoom.set(zoom);
        let scale = dpi_scale * zoom;
        // SAFETY: only sets the transform.
        unsafe { self.target.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x, m32: y }) };
    }

    /// Chinese and Japanese share letters that look different, so the font depends on the language.
    /// `is_right_to_left` is for sentences in Arabic and the like. The widgets do without it: a line
    /// such as "18.4 GB" must not turn around, and the letters of a word are ordered anyway. For the
    /// same reason a text without such letters still reads from left to right.
    pub fn set_language(&self, language: &str, is_right_to_left: bool) {
        *self.language.borrow_mut() = HSTRING::from(language);
        self.is_right_to_left.set(is_right_to_left);
    }

    /// The width of a thin line. It does not grow with the scaling of the monitor.
    pub fn hairline(&self) -> f32 {
        1.0 / self.dpi_scale.get()
    }

    /// The size of a pixel on the screen.
    pub fn pixel(&self) -> f32 {
        self.hairline() / self.zoom.get()
    }

    /// GDI+ draws lines of up to one and a half pixels with one pixel, which keeps frames and curves
    /// fine. The widgets were designed with it.
    fn stroke_width(&self, width: f32) -> f32 {
        let pixel = self.pixel();
        if width <= 1.5 * pixel + 0.001 { pixel } else { width }
    }

    fn check<T>(&self, result: Result<T>) -> Option<T> {
        result.map_err(|e| self.error.borrow_mut().get_or_insert(e).code()).ok()
    }

    fn brush(&self, paint: Paint) -> Option<ID2D1Brush> {
        // SAFETY: everything passed is copied during the calls.
        self.check(unsafe {
            match paint {
                Paint::Solid(color) => {
                    self.target.CreateSolidColorBrush(&d2d(color), None).and_then(|brush| brush.cast())
                }
                Paint::Linear(rect, degrees, start, end) => self.stops(start, end).and_then(|stops| {
                    let (sin, cos) = degrees.to_radians().sin_cos();
                    let half = ((rect.w * cos).abs() + (rect.h * sin).abs()) / 2.0;
                    let (x, y) = rect.center();
                    let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 { x: x - cos * half, y: y - sin * half },
                        endPoint: Vector2 { x: x + cos * half, y: y + sin * half },
                    };
                    self.target.CreateLinearGradientBrush(&line, None, &stops)?.cast()
                }),
                Paint::Radial(rect, center, edge) => self.stops(center, edge).and_then(|stops| {
                    let D2D1_ELLIPSE { point, radiusX, radiusY } = rect.ellipse();
                    let circle = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: point,
                        gradientOriginOffset: Vector2 { x: 0.0, y: 0.0 },
                        radiusX,
                        radiusY,
                    };
                    self.target.CreateRadialGradientBrush(&circle, None, &stops)?.cast()
                }),
            }
        })
    }

    fn stops(&self, start: Color, end: Color) -> Result<ID2D1GradientStopCollection> {
        let stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: d2d(start) },
            D2D1_GRADIENT_STOP { position: 1.0, color: d2d(end) },
        ];
        // SAFETY: the stops are copied during the call.
        unsafe { self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }

    /// Draws only within the rectangle.
    pub fn within(&self, rect: Rect, draw: impl FnOnce(&Self)) {
        // SAFETY: both calls are paired.
        unsafe {
            self.target.PushAxisAlignedClip(&rect.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            draw(self);
            self.target.PopAxisAlignedClip();
        }
    }

    pub fn clear(&self, color: Color) {
        // SAFETY: called while painting.
        unsafe { self.target.Clear(Some(&d2d(color))) };
    }

    pub fn fill(&self, rect: Rect, radius: f32, paint: impl Into<Paint>) {
        let Some(brush) = self.brush(paint.into()) else { return };
        // SAFETY: called while painting, with a brush of this target.
        unsafe { self.target.FillRoundedRectangle(&rect.rounded(radius), &brush) };
    }

    pub fn outline(&self, rect: Rect, radius: f32, paint: impl Into<Paint>, width: f32) {
        let Some(brush) = self.brush(paint.into()) else { return };
        // SAFETY: as in fill.
        unsafe { self.target.DrawRoundedRectangle(&rect.rounded(radius), &brush, self.stroke_width(width), None) };
    }

    pub fn ellipse(&self, rect: Rect, paint: impl Into<Paint>) {
        let Some(brush) = self.brush(paint.into()) else { return };
        // SAFETY: as in fill.
        unsafe { self.target.FillEllipse(&rect.ellipse(), &brush) };
    }

    pub fn ring(&self, rect: Rect, paint: impl Into<Paint>, width: f32) {
        let Some(brush) = self.brush(paint.into()) else { return };
        // SAFETY: as in fill.
        unsafe { self.target.DrawEllipse(&rect.ellipse(), &brush, self.stroke_width(width), None) };
    }

    /// A part of the ellipse in the rectangle. 0° is on the right and angles go clockwise.
    pub fn arc(&self, rect: Rect, start: f32, sweep: f32, pen: Pen) {
        if sweep >= 360.0 {
            return self.ring(rect, pen.paint, pen.width);
        }
        let D2D1_ELLIPSE { point, radiusX, radiusY } = rect.ellipse();
        // As curves of at most 90°, which look the same. Wine, which draws the pictures for the tests on
        // Linux, has no arcs.
        let pieces = (sweep / 90.0).ceil().max(1.0);
        let step = (sweep / pieces).to_radians();
        let handle = 4.0 / 3.0 * (step / 4.0).tan();
        // A point on the ellipse, moved along the edge.
        let at = |angle: f32, along: f32| {
            let (sin, cos) = angle.sin_cos();
            Vector2 { x: point.x + (cos - sin * along) * radiusX, y: point.y + (sin + cos * along) * radiusY }
        };
        let start = start.to_radians();
        let piece = |i: usize| {
            let (from, to) = (start + step * i as f32, start + step * (i + 1) as f32);
            D2D1_BEZIER_SEGMENT { point1: at(from, handle), point2: at(to, -handle), point3: at(to, 0.0) }
        };
        let curves: Vec<_> = (0..pieces as usize).map(piece).collect();
        // SAFETY: the curves live for the length of the call.
        self.stroke(at(start, 0.0), false, pen, |sink| unsafe { sink.AddBeziers(&curves) });
    }

    pub fn line(&self, points: &[(f32, f32)], pen: Pen) {
        let Some((first, rest)) = split(points) else { return };
        // SAFETY: the points live for the length of the call.
        self.stroke(first, false, pen, |sink| unsafe { sink.AddLines(&rest) });
    }

    /// A level line in which every second pixel is left out. The dashes of Direct2D can start between
    /// two pixels, and then blur into an even line.
    pub fn dots(&self, left: f32, right: f32, y: f32, color: Color) {
        let Some(brush) = self.brush(Paint::Solid(color)) else { return };
        let pixel = self.pixel();
        let top = (y / pixel).round() * pixel;
        for x in ((left / pixel).round() as i32..(right / pixel).round() as i32).step_by(2) {
            let x = x as f32 * pixel;
            let dot = D2D_RECT_F { left: x, top, right: x + pixel, bottom: top + pixel };
            // SAFETY: as in fill.
            unsafe { self.target.FillRectangle(&dot, &brush) };
        }
    }

    pub fn polygon(&self, points: &[(f32, f32)], paint: impl Into<Paint>) {
        let Some((first, rest)) = split(points) else { return };
        let path = self.path(first, true, |sink| {
            // SAFETY: the points live for the length of the call.
            unsafe { sink.AddLines(&rest) }
        });
        self.fill_path(path, paint.into());
    }

    /// A curve through the points. `tension` 0 gives straight lines.
    pub fn curve(&self, points: &[(f32, f32)], tension: f32, pen: Pen) {
        let Some((first, _)) = split(points) else { return };
        // SAFETY: the pieces live for the length of the call.
        self.stroke(first, false, pen, |sink| unsafe { sink.AddBeziers(&beziers(points, tension)) });
    }

    /// The area between such a curve and the bottom.
    pub fn area(&self, points: &[(f32, f32)], tension: f32, bottom: f32, paint: impl Into<Paint>) {
        let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
        let path = self.path(Vector2 { x: first.0, y: bottom }, true, |sink| {
            // SAFETY: the pieces live for the length of the calls.
            unsafe {
                sink.AddLine(Vector2 { x: first.0, y: first.1 });
                sink.AddBeziers(&beziers(points, tension));
                sink.AddLine(Vector2 { x: last.0, y: bottom });
            }
        });
        self.fill_path(path, paint.into());
    }

    fn fill_path(&self, path: Option<ID2D1PathGeometry>, paint: Paint) {
        let (Some(path), Some(brush)) = (path, self.brush(paint)) else { return };
        // SAFETY: as in fill.
        unsafe { self.target.FillGeometry(&path, &brush, None) };
    }

    fn stroke(&self, start: Vector2, is_closed: bool, pen: Pen, draw: impl FnOnce(&ID2D1GeometrySink)) {
        let (Some(path), Some(brush)) = (self.path(start, is_closed, draw), self.brush(pen.paint)) else { return };
        let style = match pen.ends {
            Ends::Flat => &self.strokes.flat,
            Ends::Round => &self.strokes.round,
        };
        // SAFETY: as in fill.
        unsafe { self.target.DrawGeometry(&path, &brush, self.stroke_width(pen.width), style) };
    }

    fn path(
        &self,
        start: Vector2,
        is_closed: bool,
        draw: impl FnOnce(&ID2D1GeometrySink),
    ) -> Option<ID2D1PathGeometry> {
        // SAFETY: the sink is closed before the geometry is used.
        self.check(unsafe {
            self.factory.CreatePathGeometry().and_then(|path| {
                let sink = path.Open()?;
                sink.BeginFigure(start, if is_closed { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                draw(&sink);
                sink.EndFigure(if is_closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                sink.Close()?;
                Ok(path)
            })
        })
    }

    /// Width and height of one line of text, with the margin on both sides.
    pub fn measure(&self, text: &str, font: Font) -> (f32, f32) {
        self.layout(text, font).map_or((0.0, 0.0), |(_, width, height)| (width + 2.0 * font.margin(), height))
    }

    /// One line of text with its top left corner at the point.
    pub fn text(&self, text: &str, font: Font, color: Color, x: f32, y: f32) {
        let Some((layout, ..)) = self.layout(text, font) else { return };
        self.draw_layout(&layout, x + font.margin(), y, color);
    }

    /// The height of a text in as many lines as it needs, in logical pixels.
    pub fn measure_paragraph(&self, text: &str, font: Font, width: f32) -> f32 {
        self.wrap(text, font, width).map_or(0.0, |(_, height)| height)
    }

    /// A text in as many lines as it needs. Texts that read from right to left end at the right.
    pub fn paragraph(&self, text: &str, font: Font, color: Color, rect: Rect) {
        let Some((layout, _)) = self.wrap(text, font, rect.w) else { return };
        self.draw_layout(&layout, rect.x, rect.y, color);
    }

    fn wrap(&self, text: &str, font: Font, width: f32) -> Option<(IDWriteTextLayout, f32)> {
        let (layout, ..) = self.layout(text, font)?;
        // SAFETY: the metrics live for the length of the call.
        self.check(unsafe {
            (|| {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                if self.is_right_to_left.get() && !reads_from_right(text) {
                    layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
                }
                layout.SetMaxWidth(width.max(1.0))?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                Ok((layout.clone(), metrics.height))
            })()
        })
    }

    /// One line of text in the middle of the height of the rectangle, cut off when it is too long.
    pub fn text_in(&self, text: &str, font: Font, color: Color, rect: Rect, align: Align) {
        let Some((layout, width, height)) = self.layout(text, font) else { return };
        let room = (rect.w - 2.0 * font.margin()).max(0.0);
        if width > room && self.check(self.shorten(&layout, room)).is_none() {
            return;
        }
        let free = (room - width).max(0.0);
        let indent = match align {
            Align::Left => 0.0,
            Align::Center => free / 2.0,
            Align::Right => free,
        };
        self.draw_layout(&layout, rect.x + font.margin() + indent, rect.y + (rect.h - height) / 2.0, color);
    }

    fn draw_layout(&self, layout: &IDWriteTextLayout, x: f32, y: f32, color: Color) {
        let Some(brush) = self.brush(color.into()) else { return };
        // Without colors for signs such as "⚡": they are in the color of the text.
        let options = D2D1_DRAW_TEXT_OPTIONS_NONE;
        // SAFETY: as in fill.
        unsafe { self.target.DrawTextLayout(Vector2 { x, y }, layout, &brush, options) };
    }

    /// One line of text in a font of the user's choice, around a point. Width and height tell how
    /// much room the lines of the font take.
    pub fn text_around(&self, text: &str, font: &UserFont, color: Color, x: f32, y: f32) {
        let Some((layout, width, height)) = self.user_layout(text, font) else { return };
        self.draw_layout(&layout, x - width / 2.0, y - height / 2.0, color);
    }

    pub fn measure_user(&self, text: &str, font: &UserFont) -> (f32, f32) {
        self.user_layout(text, font).map_or((0.0, 0.0), |(_, width, height)| (width, height))
    }

    fn user_layout(&self, text: &str, font: &UserFont) -> Option<(IDWriteTextLayout, f32, f32)> {
        let weight = if font.is_bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let style = if font.is_italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
        self.lay_out(text, &HSTRING::from(font.family), font.pixels, weight, style)
    }

    fn layout(&self, text: &str, font: Font) -> Option<(IDWriteTextLayout, f32, f32)> {
        self.lay_out(text, font.family, font.pixels(), font.weight, DWRITE_FONT_STYLE_NORMAL)
    }

    /// Windows chooses other fonts for letters that the font lacks, and when there is no such font.
    fn lay_out(
        &self,
        text: &str,
        family: impl Param<PCWSTR>,
        pixels: f32,
        weight: DWRITE_FONT_WEIGHT,
        style: DWRITE_FONT_STYLE,
    ) -> Option<(IDWriteTextLayout, f32, f32)> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: all strings and `metrics` live for the length of the calls.
        self.check(unsafe {
            (|| {
                let format = self.write.CreateTextFormat(
                    family,
                    None,
                    weight,
                    style,
                    DWRITE_FONT_STRETCH_NORMAL,
                    pixels,
                    &*self.language.borrow(),
                )?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let layout = self.write.CreateTextLayout(&wide, &format, 0.0, 0.0)?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                if self.is_right_to_left.get() && reads_from_right(text) {
                    // It starts at the right end, so it needs one.
                    layout.SetMaxWidth(metrics.width)?;
                    layout.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
                }
                Ok((layout, metrics.width, metrics.height))
            })()
        })
    }

    /// Ends the text with "…" where the room ends.
    fn shorten(&self, layout: &IDWriteTextLayout, room: f32) -> Result<()> {
        let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        // SAFETY: the trimming lives for the length of the call.
        unsafe {
            let sign = self.write.CreateEllipsisTrimmingSign(layout)?;
            layout.SetTrimming(&trimming, &sign)?;
            layout.SetMaxWidth(room)
        }
    }

    /// The text, or its beginning with "…" when it is wider.
    pub fn cut(&self, text: &str, font: Font, width: f32) -> String {
        if self.measure(text, font).0 <= width {
            return text.into();
        }
        let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).skip(2).collect();
        let short = |end: usize| format!("{}…", text[..end].trim_end());
        // Longer beginnings are wider, so half of them can be ruled out each time.
        let fitting = ends.partition_point(|&end| self.measure(&short(end), font).0 <= width);
        fitting.checked_sub(1).map_or(text.into(), |at| short(ends[at]))
    }

    /// The font, or a smaller one that shows the whole text. Not below 60%.
    pub fn fit(&self, text: &str, font: Font, width: f32) -> Font {
        let needed = self.measure(text, font).0;
        if needed <= width {
            return font;
        }
        let min = font.points * 0.6;
        let mut points = (font.points * width.max(0.0) / needed).max(min);
        while points > min && self.measure(text, Font { points, ..font }).0 > width {
            points = (points - 0.25).max(min);
        }
        Font { points, ..font }
    }
}

/// Before a text that reads from left to right although it has Arabic letters.
pub const LEFT_TO_RIGHT: char = '\u{200E}';

/// Whether it has letters of Arabic, Persian or Urdu.
fn reads_from_right(text: &str) -> bool {
    !text.starts_with(LEFT_TO_RIGHT) && text.chars().any(|c| c.is_alphabetic() && matches!(c, '\u{600}'..='\u{6FF}'))
}

fn d2d(color: Color) -> D2D1_COLOR_F {
    let part = |v: u8| f32::from(v) / 255.0;
    D2D1_COLOR_F { r: part(color.r), g: part(color.g), b: part(color.b), a: part(color.a) }
}

fn vector(point: (f32, f32)) -> Vector2 {
    Vector2 { x: point.0, y: point.1 }
}

fn split(points: &[(f32, f32)]) -> Option<(Vector2, Vec<Vector2>)> {
    let (first, rest) = points.split_first().filter(|(_, rest)| !rest.is_empty())?;
    Some((vector(*first), rest.iter().copied().map(vector).collect()))
}

/// GDI+'s cardinal spline.
fn beziers(points: &[(f32, f32)], tension: f32) -> Vec<D2D1_BEZIER_SEGMENT> {
    let last = points.len().saturating_sub(1);
    let toward = |from: usize, Range { start, end }: Range<usize>, sign: f32| Vector2 {
        x: points[from].0 + sign * tension / 3.0 * (points[end].0 - points[start].0),
        y: points[from].1 + sign * tension / 3.0 * (points[end].1 - points[start].1),
    };
    let piece = |i: usize| D2D1_BEZIER_SEGMENT {
        point1: toward(i, i.saturating_sub(1)..i + 1, 1.0),
        point2: toward(i + 1, i..(i + 2).min(last), -1.0),
        point3: vector(points[i + 1]),
    };
    (0..last).map(piece).collect()
}
