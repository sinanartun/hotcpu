//! The memory widget in the Bento style and the Dark theme, drawn like RamWidgetForm.PaintWidget.

use std::path::Path;
use std::time::Instant;

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
};
use windows::core::Result;
use windows_numerics::Vector2;

use crate::draw::{Canvas, Color, Font, Rect, Text, argb, rgb};
use crate::strings::Texts;

const WIDTH: f32 = 276.0;
const HEIGHT: f32 = 236.0;

const HEADER: Font = Font { points: 9.0, weight: DWRITE_FONT_WEIGHT_SEMI_BOLD };
const HERO: Font = Font { points: 22.0, weight: DWRITE_FONT_WEIGHT_BOLD };
const PILL: Font = Font { points: 8.5, weight: DWRITE_FONT_WEIGHT_SEMI_BOLD };
const TILE_VALUE: Font = Font { points: 10.5, weight: DWRITE_FONT_WEIGHT_SEMI_BOLD };
const SMALL: Font = Font { points: 7.8, weight: DWRITE_FONT_WEIGHT_NORMAL };

// The same made-up reading as in ../compare/WidgetSheet.cs.
const USED: f32 = 18.4;
const TOTAL: f32 = 63.7;
const PERCENT: f32 = 29.0;

/// The space GDI+ leaves around a text, as a part of the font size.
const GDI_PADDING: f32 = 1.0 / 6.0;

/// Draws the widget once in every language, next to each other, at 150% scaling.
pub fn contact_sheet(file: &Path) -> Result<bool> {
    const COLUMNS: usize = 6;
    const SCALE: f32 = 1.5;
    const GAP: f32 = 16.0;
    let count = Texts::all().count();
    let cell = (WIDTH * SCALE + GAP, HEIGHT * SCALE + GAP);
    let width = cell.0 * COLUMNS as f32 + GAP;
    let height = cell.1 * count.div_ceil(COLUMNS) as f32 + GAP;
    let canvas = Canvas::new(width as u32, height as u32)?;

    canvas.paint(|c| {
        c.move_to(0.0, 0.0, 1.0);
        c.clear(rgb(96, 104, 116));
        for (i, texts) in Texts::all().enumerate() {
            let (column, row) = (i % COLUMNS, i / COLUMNS);
            c.move_to(GAP + column as f32 * cell.0, GAP + row as f32 * cell.1, SCALE);
            paint(c, &texts)?;
        }
        Ok(())
    })?;
    canvas.save_png(file)?;

    // Drawn in software, so the time on a graphics card will be shorter.
    let english = Texts::all().find(|t| t.language == "en-US").expect("English is always there");
    let start = Instant::now();
    const FRAMES: u32 = 200;
    for _ in 0..FRAMES {
        canvas.paint(|c| {
            c.move_to(GAP, GAP, SCALE);
            paint(c, &english)
        })?;
    }
    println!("{count} languages drawn; {:.2} ms per widget", start.elapsed().as_secs_f64() * 1000.0 / FRAMES as f64);
    Ok(true)
}

/// Looks at every text of every language, not only the ones in this widget.
pub fn check_glyphs() -> Result<bool> {
    let text = Text::new()?;
    let mut checked = 0;
    let mut bad = 0;
    for texts in Texts::all() {
        for (key, value) in texts.iter() {
            // Line ends have no glyph of their own.
            for line in value.lines().filter(|l| !l.is_empty()) {
                checked += 1;
                let missing = Text::missing_glyphs(&text.layout(line, SMALL, texts.language, texts.is_rtl())?)?;
                if missing > 0 {
                    bad += 1;
                    println!("{} {key}: {missing} missing in {line:?}", texts.language);
                }
            }
        }
    }
    println!("{checked} lines checked, {bad} with missing letters");
    Ok(bad == 0)
}

fn paint(c: &Canvas, texts: &Texts) -> Result<()> {
    let white = rgb(255, 255, 255);
    let dim = rgb(211, 211, 211);
    let accent = rgb(255, 165, 0);
    let full = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
    let background = 31.0 / 255.0;

    // The gradient runs from the top right to the bottom left corner, like GDI+'s 135°.
    let half = (WIDTH + HEIGHT) / 4.0;
    let (cx, cy) = (WIDTH / 2.0, HEIGHT / 2.0);
    c.fill_gradient(
        full,
        0.0,
        (Vector2 { x: cx + half, y: cy - half }, Vector2 { x: cx - half, y: cy + half }),
        (rgb(31, 31, 31), rgb(20, 20, 20)),
    )?;
    c.outline(Rect::new(0.5, 0.5, WIDTH - 1.0, HEIGHT - 1.0), 0.0, argb(46, 255, 255, 255), 1.0)?;

    let pad = 14.0;
    let content = WIDTH - pad * 2.0;
    let mut y = pad;
    let draw = |s: &str, font: Font, color: Color, x: f32, y: f32| -> Result<()> {
        // Left to right in every language, like today: a line such as "18.4 GB" must not turn
        // around in Arabic. The letters of a word are still ordered by the script itself.
        let layout = c.text.layout(s, font, texts.language, false)?;
        c.draw_text(&layout, x + font.pixels() * GDI_PADDING, y, color)
    };

    c.fill(Rect::new(pad, y + 3.0, 4.0, 12.0), 0.0, accent)?;
    draw(&format!("{} · RAM", texts.upper("Widget_Memory")), HEADER, white, pad + 10.0, y)?;
    y += 22.0;

    draw(&format!("{PERCENT:.0}%"), HERO, white, pad - 2.0, y)?;

    let pill_text = c.text.layout(&format!("{USED:.1} / {TOTAL:.1} GB"), PILL, texts.language, false)?;
    let (tw, th) = Text::size(&pill_text)?;
    let pill_w = tw + PILL.pixels() * GDI_PADDING * 2.0 + 14.0;
    let pill = Rect::new(WIDTH - pad - pill_w, y + 8.0, pill_w, 22.0);
    let over = |alpha: f32| Color {
        r: accent.r * alpha + background * (1.0 - alpha),
        g: accent.g * alpha + background * (1.0 - alpha),
        b: accent.b * alpha + background * (1.0 - alpha),
        a: 1.0,
    };
    c.fill(pill, 4.0, over(34.0 / 255.0))?;
    c.outline(pill, 4.0, over(120.0 / 255.0), 1.0)?;
    c.draw_text(&pill_text, pill.x + (pill.w - tw) / 2.0, pill.y + (pill.h - th) / 2.0, accent)?;
    y += 42.0;

    let track = Rect::new(pad, y, content, 7.0);
    c.fill(track, 3.0, argb(40, 255, 255, 255))?;
    c.fill_gradient(
        Rect { w: content * PERCENT / 100.0, ..track },
        3.0,
        (Vector2 { x: pad, y }, Vector2 { x: pad + content, y }),
        (accent, rgb(0, 255, 0)),
    )?;
    y += 16.0;

    let gap = 8.0;
    let tile_w = (content - gap) / 2.0;
    let tile_h = 44.0;
    for (x, key, value) in [(pad, "Widget_InUse", USED), (pad + tile_w + gap, "Widget_Available", TOTAL - USED)] {
        card(c, Rect::new(x, y, tile_w, tile_h))?;
        draw(texts.get(key), SMALL, dim, x + 8.0, y + 5.0)?;
        draw(&format!("{value:.1} GB"), TILE_VALUE, white, x + 8.0, y + 19.0)?;
    }
    y += tile_h + 10.0;

    let spark = Rect::new(pad, y, content, (HEIGHT - y - pad).max(42.0));
    card(c, spark)?;
    draw(texts.get("Widget_MemoryTrend"), SMALL, dim, spark.x + 8.0, spark.y + 4.0)?;
    let samples: Vec<f32> = (0..40).map(|i| 35.0 + 20.0 * (i as f32 * 0.45).sin()).collect();
    let graph = Rect::new(spark.x + 8.0, spark.y + 18.0, spark.w - 16.0, (spark.h - 24.0).max(10.0));
    c.sparkline(graph, &samples, accent, 1.7)?;

    for i in -1..=1 {
        c.dot(WIDTH - 16.0, 16.0 + i as f32 * 4.2, 1.45, dim)?;
    }
    Ok(())
}

fn card(c: &Canvas, rect: Rect) -> Result<()> {
    c.fill(rect, 5.0, argb(28, 255, 255, 255))?;
    c.outline(rect, 5.0, argb(26, 255, 255, 255), 1.0)
}
