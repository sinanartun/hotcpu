//! What several widgets and styles share.

use hotcpu_core::number::Culture;
use hotcpu_core::theme::{Color, Theme};

use crate::canvas::{Align, Canvas, Font, Paint, Pen, Rect};

/// White on dark themes and black on light ones, both nearly transparent.
pub fn faint(theme: &Theme, on_dark: u8, on_light: u8) -> Color {
    if theme.is_dark { Color::argb(on_dark, 255, 255, 255) } else { Color::argb(on_light, 0, 0, 0) }
}

/// With a point in every language, like the units behind it.
pub fn number(value: f64, decimals: usize) -> String {
    Culture::invariant().custom(value, decimals, decimals)
}

pub fn background(c: &Canvas, theme: &Theme, area: Rect) {
    let (top, bottom) = theme.background_gradient();
    c.fill(area, 0.0, Paint::Linear(area, 135.0, top, bottom));
}

/// A soft light in the top right corner.
pub fn glow(c: &Canvas, theme: &Theme, area: Rect) {
    let size = area.w * 0.95;
    let place = Rect::new(area.w - size * 0.55, -size * 0.45, size, size);
    let center = theme.accent.with_alpha(if theme.is_dark { 34 } else { 20 });
    c.within(area, |c| c.ellipse(place, Paint::Radial(place, center, theme.accent.with_alpha(0))));
}

/// Always one pixel wide.
pub fn frame(c: &Canvas, theme: &Theme, area: Rect) {
    let color = if theme.is_dark { faint(theme, 46, 0) } else { theme.border.with_alpha(90) };
    let pixel = c.pixel();
    c.outline(area.inset(pixel / 2.0, pixel / 2.0), 0.0, color, pixel);
}

pub fn menu_button(c: &Canvas, theme: &Theme, button: Rect, is_hovered: bool) {
    if is_hovered {
        c.fill(button, 4.0, faint(theme, 42, 26));
    }
    let (x, y) = button.center();
    for step in [-4.2, 0.0, 4.2] {
        c.ellipse(Rect::circle(x, y + step, 1.45), if is_hovered { theme.text } else { theme.dim_text });
    }
}

pub fn card(c: &Canvas, rect: Rect, radius: f32, fill: Color, border: Color) {
    c.fill(rect, radius, fill);
    c.outline(rect, radius, border, c.hairline());
}

/// A bar that is never shorter than its round ends, or empty.
pub fn bar(c: &Canvas, track: Rect, radius: f32, part: f32, track_color: Color, paint: impl Into<Paint>) {
    c.fill(track, radius, track_color);
    let part = part.clamp(0.0, 1.0);
    if part > 0.01 {
        c.fill(Rect { w: (track.w * part).max(2.0 * radius), ..track }, radius, paint);
    }
}

/// `right` is where the text ends.
pub fn text_left_of(c: &Canvas, text: &str, font: Font, color: Color, right: f32, y: f32) {
    c.text(text, font, color, right - c.measure(text, font).0, y);
}

pub fn text_around(c: &Canvas, text: &str, font: Font, color: Color, middle: f32, y: f32) {
    c.text(text, font, color, middle - c.measure(text, font).0 / 2.0, y);
}

/// A colored label with its text in the middle.
pub fn badge(c: &Canvas, theme: &Theme, rect: Rect, surface: Color, accent: Color, text: &str, font: Font) {
    let colors = theme.badge(accent, surface);
    card(c, rect, 4.0, colors.fill, colors.border);
    c.text_in(text, font, colors.text, rect, Align::Center);
}

/// The values from left to right; `low` is at the bottom of the rectangle and `high` at the top.
pub fn points(rect: Rect, values: &[f32], low: f32, high: f32) -> Vec<(f32, f32)> {
    let step = rect.w / values.len().saturating_sub(1).max(1) as f32;
    let height = |v: f32| ((v - low) / (high - low)).clamp(0.0, 1.0) * rect.h;
    values.iter().enumerate().map(|(i, v)| (rect.x + i as f32 * step, rect.bottom() - height(*v))).collect()
}

/// A line chart with a fading area under it.
pub fn trend(c: &Canvas, rect: Rect, points: &[(f32, f32)], color: Color, area_alpha: u8, width: f32) {
    if points.len() < 2 {
        return;
    }
    let fade = Paint::Linear(rect, 90.0, color.with_alpha(area_alpha), color.with_alpha(0));
    c.area(points, 0.0, rect.bottom(), fade);
    c.line(points, Pen::new(color, width));
}

pub fn bolt(c: &Canvas, x: f32, y: f32, size: f32, color: Color) {
    let points = [(0.58, 0.0), (0.16, 0.54), (0.48, 0.54), (0.37, 1.0), (0.84, 0.43), (0.52, 0.43)];
    c.polygon(&points.map(|(px, py)| (x + size * px, y + size * py)), color);
}
