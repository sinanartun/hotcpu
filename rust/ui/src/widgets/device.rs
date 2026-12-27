//! The widgets for processors and graphics cards in all fifteen styles.

use hotcpu_core::monitor::History;
use hotcpu_core::number::Culture;
use hotcpu_core::theme::{Color, Theme};
use hotcpu_core::widgets::{Slot, Style};

use super::parts::{bar, bolt, card, faint, glow, points, text_around, text_left_of};
use super::{Device, Look};
use crate::canvas::{Align, Canvas, Font, Paint, Pen, Rect};

const HEADER: Font = Font::semibold(9.5);
const LABEL: Font = Font::regular(8.25);
const MODEL: Font = Font::regular(8.75);
const VALUE: Font = Font::bold(14.5);
const HERO: Font = Font::bold(22.0);
const BIG_HERO: Font = Font::bold(30.0);
const MONO: Font = Font::mono(9.0);
const MONO_BOLD: Font = Font::mono_bold(9.5);
const SMALL: Font = Font::regular(7.5);

/// The red dot of the Nothing style.
const RED: Color = Color::rgb(224, 46, 46);

pub fn draw(c: &Canvas, look: &Look, device: &Device, area: Rect) {
    glow(c, look.theme, area);
    let metrics = device.metrics;
    let title = if device.slot == Slot::Cpu { "CPU" } else { "GPU" };
    let page = Page {
        c,
        look,
        theme: look.theme,
        device,
        w: area.w,
        h: area.h,
        title,
        model: metrics.map_or(look.texts.get("Widget_Loading"), |m| &m.model),
        celsius: metrics.and_then(|m| m.celsius),
        load: metrics.and_then(|m| m.load),
        megahertz: metrics.and_then(|m| m.megahertz).filter(|v| *v > 0.0),
        watts: metrics.and_then(|m| m.watts).filter(|v| *v > 0.0),
        bar_celsius: device.bar_celsius.or(metrics.and_then(|m| m.celsius)),
        bar_load: device.bar_load.or(metrics.and_then(|m| m.load)).unwrap_or(0.0).clamp(0.0, 100.0),
    };
    match look.style {
        Style::Bento => page.bento(),
        Style::Compact => page.compact(),
        Style::Gauge => page.gauge(),
        Style::Minimal => page.minimal(),
        Style::Terminal => page.terminal(),
        Style::Editorial => page.editorial(),
        Style::Nothing => page.nothing(),
        Style::IStat => page.bars(),
        Style::Cockpit => page.cockpit(),
        Style::Pillar => page.pillar(),
        Style::SciFi => page.sci_fi(),
        Style::AnalogVu => page.analog(),
        Style::Histogram => page.histogram(),
        Style::WideBanner => page.banner(),
        Style::RingMatrix => page.ring_matrix(),
    }
}

struct Page<'a> {
    c: &'a Canvas,
    look: &'a Look<'a>,
    theme: &'a Theme,
    device: &'a Device<'a>,
    w: f32,
    h: f32,
    title: &'static str,
    model: &'a str,
    celsius: Option<f32>,
    load: Option<f32>,
    megahertz: Option<f32>,
    watts: Option<f32>,
    bar_celsius: Option<f32>,
    /// 0 to 100.
    bar_load: f32,
}

impl Page<'_> {
    fn culture(&self) -> &Culture {
        &self.look.texts.culture
    }

    /// "65°C"
    fn temperature(&self) -> String {
        let unit = self.look.unit;
        self.celsius.map_or(format!("--{}", unit.sign()), |v| unit.text(v.into(), self.culture()))
    }

    /// "65"
    fn degrees(&self) -> String {
        self.celsius.map_or("--".into(), |v| self.look.unit.number(v.into(), self.culture()))
    }

    fn percent(&self, decimals: usize) -> String {
        self.load.map_or("--%".into(), |v| format!("{}%", self.culture().fixed(v, decimals)))
    }

    /// The number and the unit.
    fn clock_parts(&self, decimals: usize) -> (String, &'static str) {
        match self.megahertz {
            Some(v) if v < 1000.0 => (v.round_ties_even().to_string(), "MHz"),
            Some(v) => (self.culture().fixed(v / 1000.0, decimals), "GHz"),
            None => ("--".into(), "GHz"),
        }
    }

    /// "5.42 GHz"
    fn clock(&self) -> String {
        let (value, unit) = self.clock_parts(2);
        format!("{value} {unit}")
    }

    /// "5.42G"
    fn short_clock(&self, decimals: usize) -> String {
        let (value, unit) = self.clock_parts(decimals);
        if self.megahertz.is_some() { value + &unit[..1] } else { value }
    }

    fn power(&self, decimals: usize) -> String {
        format!("{} W", self.watts.map_or("--".into(), |v| self.culture().fixed(v, decimals)))
    }

    /// "118W"
    fn short_power(&self) -> String {
        self.power(0).replace(' ', "")
    }

    fn upper(&self, key: &str) -> String {
        self.look.texts.upper(key)
    }

    /// Where the temperature stands between two others, 0 to 1.
    fn heat(&self, from: f32, to: f32) -> f32 {
        self.bar_celsius.map_or(0.0, |v| ((v - from) / (to - from)).clamp(0.0, 1.0))
    }

    fn clock_part(&self) -> f32 {
        self.megahertz.map_or(0.0, |v| (v / self.device.max_megahertz).clamp(0.02, 1.0))
    }

    fn power_part(&self) -> f32 {
        self.watts.map_or(0.0, |v| (v / self.device.max_watts).clamp(0.02, 1.0))
    }

    /// "CPU  ·  AMD Ryzen 9", shortened to the width.
    /// Title and model, no wider than this.
    fn name(&self, font: Font, width: f32) -> String {
        self.c.cut(&format!("{}  ·  {}", self.title, self.model), font, width)
    }

    fn cut_text(&self, text: &str, font: Font, color: Color, x: f32, y: f32, width: f32) {
        self.c.text(&self.c.cut(text, font, width), font, color, x, y);
    }

    fn rule(&self, from: (f32, f32), to: (f32, f32), alpha: u8) {
        let color = if self.theme.is_dark { faint(self.theme, alpha, 0) } else { self.theme.border };
        self.c.line(&[from, to], Pen::new(color, self.c.hairline()));
    }

    fn frosted(&self, rect: Rect, radius: f32) {
        let theme = self.theme;
        let fill = if theme.gradient.is_some() {
            Color::argb(95, 6, 14, 18)
        } else if theme.is_dark {
            theme.surface.with_alpha(140)
        } else {
            Color::WHITE.with_alpha(215)
        };
        let rim = if theme.is_dark { faint(theme, 34, 0) } else { theme.border.with_alpha(120) };
        card(self.c, rect, radius, fill, rim);
    }

    /// The load of the last minutes. New values come in on the right.
    fn chart(&self, rect: Rect) {
        let (c, theme) = (self.c, self.theme);
        let grid = Pen::dotted(theme.dim_text.with_alpha(45), c.hairline());
        for y in [rect.y, rect.y + rect.h / 2.0, rect.bottom()] {
            c.line(&[(rect.x, y), (rect.right(), y)], grid);
        }
        let history = self.device.history;
        if history.len() < 2 {
            return;
        }
        let step = rect.w / (History::LENGTH - 1) as f32;
        let width = step * (history.len() - 1) as f32;
        let part = Rect { x: rect.right() - width, w: width, ..rect };
        let points = points(part, history, 0.0, 100.0);
        let color = theme.clock;
        let fade = Paint::Linear(rect, 90.0, color.with_alpha(95), color.with_alpha(8));
        c.area(&points, 0.35, rect.bottom(), fade);
        c.curve(&points, 0.35, Pen::round(color, 2.0));

        let (x, y) = points[points.len() - 1];
        c.ellipse(Rect::circle(x, y, 6.0), color.with_alpha(85));
        c.ellipse(Rect::circle(x, y, 1.95), Color::WHITE);
        c.ring(Rect::circle(x, y, 3.0), color, 1.5);
    }

    fn chip_icon(&self, x: f32, y: f32, size: f32) {
        let c = self.c;
        let pen = Pen::new(self.theme.accent, (size * 0.11).max(1.2 * c.hairline()));
        let inset = size * 0.22;
        c.outline(Rect::new(x, y, size, size).inset(inset, inset), 0.0, self.theme.accent, pen.width);
        for pin in [size * 0.35, size * 0.65] {
            for start in [0.0, size - inset] {
                c.line(&[(x + pin, y + start), (x + pin, y + start + inset)], pen);
                c.line(&[(x + start, y + pin), (x + start + inset, y + pin)], pen);
            }
        }
    }

    /// A dot in the color of the temperature, with a halo.
    fn heat_dot(&self, x: f32, y: f32, radius: f32) {
        self.c.ellipse(Rect::circle(x, y, radius + 2.0), self.theme.temperature.with_alpha(75));
        self.c.ellipse(Rect::circle(x, y, radius), self.theme.temperature);
    }

    fn bento(&self) {
        let (c, theme, w, texts) = (self.c, self.theme, self.w, self.look.texts);
        let pad = 16.0;
        let width = w - pad * 2.0;
        self.chip_icon(pad, 15.0, 14.0);
        c.text(self.title, HEADER, theme.accent, pad + 20.0, 14.0);

        let temperature = self.temperature();
        let text = c.measure(&temperature, HEADER).0;
        let pill = Rect::new(w - pad - 18.0 - (29.5 + text), 12.0, 29.5 + text, 24.0);
        let fill = if theme.is_dark { Color::argb(185, 16, 18, 22) } else { Color::WHITE.with_alpha(235) };
        c.fill(pill, 12.0, fill);
        let rim = theme.temperature.with_alpha(if theme.is_dark { 175 } else { 150 });
        c.outline(pill, 12.0, rim, 1.2 * c.hairline());
        self.heat_dot(pill.x + 12.25, pill.y + 12.0, 3.25);
        let place = Rect::new(pill.x + 19.5, pill.y, text + 2.0, pill.h);
        c.text_in(&temperature, HEADER, theme.text, place, Align::Left);
        self.cut_text(self.model, MODEL, theme.dim_text, pad, 34.0, width - pill.w - 6.0);

        let usage = Rect::new(pad, 58.0, width, 54.0);
        self.frosted(usage, 10.0);
        let label = if self.device.slot == Slot::Cpu { "Widget_Utilization" } else { "Widget_GpuLoad" };
        c.text(texts.get(label), LABEL, theme.dim_text, usage.x + 11.0, usage.y + 9.0);
        text_left_of(c, &self.percent(1), HEADER, theme.text, usage.right() - 11.0, usage.y + 7.0);
        let track = Rect::new(usage.x + 11.0, usage.y + 32.0, usage.w - 22.0, 8.0);
        let part = self.bar_load / 100.0;
        let filled = Rect { w: (track.w * part).max(track.h), ..track };
        bar(c, track, 4.0, part, faint(theme, 45, 30), Paint::Linear(filled, 0.0, theme.clock, theme.load));

        let half = (width - 10.0) / 2.0;
        let clock = Rect::new(pad, 122.0, half, 64.0);
        self.frosted(clock, 10.0);
        let (x, y) = (clock.x + 11.0, clock.y + 10.0);
        let pen = Pen::round(theme.clock, 1.43);
        c.arc(Rect::new(x, y, 11.0, 11.0), 150.0, 240.0, pen);
        c.line(&[(x + 5.5, y + 6.05), (x + 8.58, y + 3.08)], pen);
        c.text(texts.get("Widget_Clock"), LABEL, theme.dim_text, x + 15.0, clock.y + 8.0);
        let (value, unit) = self.clock_parts(2);
        self.value_with_unit(&value, unit, x, clock.y + 28.0);

        let power = Rect::new(pad + half + 10.0, 122.0, half, 64.0);
        self.frosted(power, 10.0);
        let x = power.x + 11.0;
        bolt(c, x, power.y + 9.0, 11.0, theme.power);
        c.text(texts.get("Widget_Power"), LABEL, theme.dim_text, x + 14.0, power.y + 8.0);
        self.value_with_unit(self.power(1).trim_end_matches(" W"), "W", x, power.y + 28.0);

        let graph = Rect::new(pad, 196.0, width, self.h - 210.0);
        self.frosted(graph, 10.0);
        c.text(texts.get("Widget_Activity"), SMALL, theme.dim_text, graph.x + 11.0, graph.y + 7.0);
        text_left_of(c, "100%", SMALL, theme.dim_text, graph.right() - 11.0, graph.y + 7.0);
        self.chart(Rect::new(graph.x + 11.0, graph.y + 23.0, graph.w - 22.0, graph.h - 36.0));
    }

    fn value_with_unit(&self, value: &str, unit: &str, x: f32, y: f32) {
        const UNIT: Font = Font::regular(8.5);
        let (width, height) = self.c.measure(value, VALUE);
        self.c.text(value, VALUE, self.theme.text, x, y);
        let y = y + height - self.c.measure(unit, UNIT).1 - 2.5;
        self.c.text(unit, UNIT, self.theme.dim_text, x + width - 3.0, y);
    }

    fn compact(&self) {
        let (c, theme) = (self.c, self.theme);
        let pad = 14.0;
        self.chip_icon(pad, 12.0, 13.0);
        c.text(self.title, HEADER, theme.accent, pad + 18.0, 11.0);

        // Leaves room for the menu button.
        let right = self.w - pad - 20.0;
        let temperature = self.temperature();
        let (width, height) = c.measure(&temperature, HERO);
        c.text(&temperature, HERO, theme.text, right - width + 2.0, 6.0);
        let dot = right - width - 11.0;
        self.heat_dot(dot + 3.5, 6.0 + height / 2.0, 3.5);
        self.cut_text(self.model, SMALL, theme.dim_text, pad, 31.0, (dot - pad - 8.0).max(60.0));

        let summary = format!("{}  ·  {}  ·  {}", self.percent(0), self.clock(), self.power(0));
        c.text(&summary, LABEL, theme.dim_text, pad, self.h - 24.0);
        self.chart(Rect::new(pad, 48.0, self.w - pad * 2.0, 24.0));
    }

    fn gauge(&self) {
        let (c, theme, w, texts) = (self.c, self.theme, self.w, self.look.texts);
        let pad = 16.0;
        text_around(c, &self.name(SMALL, w - 56.0), SMALL, theme.dim_text, w / 2.0, 12.0);

        let size = 148.0;
        let dial = Rect::new((w - size) / 2.0, 34.0, size, size);
        c.arc(dial, 135.0, 270.0, Pen::round(faint(theme, 48, 32), 11.0));
        if self.bar_celsius.is_some() {
            let paint = Paint::Linear(dial, 45.0, theme.clock, theme.temperature);
            c.arc(dial, 135.0, 270.0 * self.heat(25.0, 100.0).max(0.04), Pen::round(paint, 11.0));
        }
        let inner = dial.inset(17.0, 17.0);
        c.arc(inner, 135.0, 270.0, Pen::round(faint(theme, 28, 22), 4.0));
        if self.bar_load > 1.0 {
            c.arc(inner, 135.0, 2.7 * self.bar_load, Pen::round(theme.load, 4.0));
        }
        text_around(c, &self.temperature(), HERO, theme.text, w / 2.0, dial.y + size * 0.34);
        let load = texts.format("Widget_LoadPercent", &[&self.percent(0)]);
        text_around(c, &load, LABEL, theme.accent, w / 2.0, dial.y + size * 0.62);

        let half = (w - pad * 2.0 - 8.0) / 2.0;
        for (i, (label, value)) in [("Widget_Clock", self.clock()), ("Widget_Power", self.power(1))].iter().enumerate()
        {
            let rect = Rect::new(pad + i as f32 * (half + 8.0), self.h - 64.0, half, 50.0);
            self.frosted(rect, 10.0);
            c.text(texts.get(label), SMALL, theme.dim_text, rect.x + 10.0, rect.y + 6.0);
            c.text(value, HEADER, theme.text, rect.x + 10.0, rect.y + 23.0);
        }
    }

    fn minimal(&self) {
        let (c, theme, h) = (self.c, self.theme, self.h);
        let pad = 14.0;
        let temperature = format!("{}°", self.degrees());
        let (width, height) = c.measure(&temperature, HERO);
        c.text(&temperature, HERO, theme.text, pad, (h - height) / 2.0);
        let x = pad + width + 8.0;
        self.rule((x, 14.0), (x, h - 14.0), 45);

        let x = x + 10.0;
        c.text(self.title, HEADER, theme.accent, x, 15.0);
        c.text(&self.percent(0), HEADER, theme.text, x + c.measure(self.title, HEADER).0 + 4.0, 15.0);
        let below = if self.megahertz.is_none() && self.watts.is_some() { self.power(0) } else { self.clock() };
        c.text(&below, LABEL, theme.dim_text, x, 39.0);
        c.ellipse(Rect::new(self.w - 14.0, h - 16.0, 6.0, 6.0), theme.temperature);
    }

    fn terminal(&self) {
        const PIECES: usize = 20;
        let (c, theme) = (self.c, self.theme);
        let pad = 14.0;
        let width = self.w - pad * 2.0;
        let command = format!("$ hotcpu --{}", self.title.to_ascii_lowercase());
        c.text(&command, MONO_BOLD, theme.accent, pad, 12.0);
        self.cut_text(self.model, MONO, theme.dim_text, pad, 30.0, width);
        c.line(&[(pad, 48.0), (pad + width, 48.0)], Pen::new(theme.border.with_alpha(80), c.hairline()));

        let clock = if self.megahertz.is_some_and(|v| v < 1000.0) {
            format!("{:>8}", self.clock())
        } else {
            format!("{:>9}", self.clock())
        };
        let load = format!("{:>6}", self.percent(1));
        let (temperature, power) = (format!("{:>5}", self.temperature()), format!("{:>7}", self.power(1)));
        // Where the label and its value start, and how wide the label may be.
        let cells = [
            ("Widget_TempShort", 0.0, 52.0, 52.0, 56.0, &temperature, theme.temperature),
            ("Widget_LoadShort", 126.0, 174.0, 50.0, 56.0, &load, theme.load),
            ("Widget_FreqShort", 0.0, 46.0, 48.0, 75.0, &clock, theme.text),
            ("Widget_PowerShort", 134.0, 170.0, 38.0, 75.0, &power, theme.text),
        ];
        for (label, x, value_x, room, y, value, color) in cells {
            self.cut_text(&self.upper(label), MONO, theme.dim_text, pad + x, y, room);
            c.text(value, MONO_BOLD, color, pad + value_x, y);
        }

        let hot = |i| if i > 15 { theme.temperature } else { theme.load };
        self.pieces(Rect::new(pad, 97.0, width, 9.0), PIECES, 2.5, faint(theme, 42, 30), hot);
        self.chart(Rect::new(pad, 115.0, width, self.h - 129.0));
    }

    /// A bar of separate pieces for the load.
    fn pieces(&self, rect: Rect, count: usize, gap: f32, off: Color, on: impl Fn(usize) -> Color) {
        let width = (rect.w - gap * (count - 1) as f32) / count as f32;
        let lit = self.lit(self.bar_load, count);
        for i in 0..count {
            let piece = Rect { x: rect.x + i as f32 * (width + gap), w: width, ..rect };
            self.c.fill(piece, 0.0, if i < lit { on(i) } else { off });
        }
    }

    fn lit(&self, percent: f32, count: usize) -> usize {
        (percent / 100.0 * count as f32).round_ties_even() as usize
    }

    fn editorial(&self) {
        let (c, theme, w, texts) = (self.c, self.theme, self.w, self.look.texts);
        let pad = 18.0;
        let width = w - pad * 2.0;
        c.text(&texts.format("Widget_Telemetry", &[self.title]), LABEL, theme.dim_text, pad, 14.0);
        self.cut_text(self.model, SMALL, theme.dim_text, pad, 30.0, width);

        let y = 50.0;
        let degrees = self.degrees();
        c.text(&degrees, BIG_HERO, theme.text, pad - 2.0, y);
        let badge = Rect::new(pad + c.measure(&degrees, BIG_HERO).0 + 2.0, y + 6.0, 26.0, 26.0);
        c.ellipse(badge, theme.accent);
        let [r, g, b] = [theme.accent.r, theme.accent.g, theme.accent.b].map(f64::from);
        let is_bright = 0.299 * r + 0.587 * g + 0.114 * b > 150.0;
        let ink = if is_bright { Color::rgb(20, 20, 20) } else { Color::WHITE };
        // Wider than the circle: the text may touch its edge, but must not be cut off.
        c.text_in(self.look.unit.sign(), HEADER, ink, badge.inset(-10.0, 0.0), Align::Center);

        const COLUMNS: usize = 6;
        let x = w - pad - (COLUMNS as f32 * 10.0 - 4.5);
        let lit = self.lit(self.bar_load, COLUMNS * 5);
        for i in 0..COLUMNS * 5 {
            let dot = Rect::new(x + (i % COLUMNS) as f32 * 10.0, y + 6.0 + (i / COLUMNS) as f32 * 10.0, 5.5, 5.5);
            c.ellipse(dot, if i < lit { theme.text } else { faint(theme, 52, 40) });
        }

        self.rule((pad, 116.0), (w - pad, 116.0), 48);
        let column = width / 3.0;
        let values =
            [("Widget_Load", self.percent(1)), ("Widget_Clock", self.clock()), ("Widget_Power", self.power(1))];
        for (i, (label, value)) in values.iter().enumerate() {
            let x = pad + column * i as f32;
            self.cut_text(texts.get(label), SMALL, theme.dim_text, x, 128.0, column);
            c.text(value, HEADER, theme.text, x, 144.0);
        }
    }

    fn nothing(&self) {
        let (c, theme, w) = (self.c, self.theme, self.w);
        let pad = 16.0;
        let width = w - pad * 2.0;
        for row in 1..=((self.h - 10.0) / 10.0).ceil() as usize - 1 {
            for column in 1..=((w - 10.0) / 10.0).ceil() as usize - 1 {
                let dot = Rect::new(column as f32 * 10.0, row as f32 * 10.0, 1.6, 1.6);
                c.ellipse(dot, faint(theme, 20, 18));
            }
        }
        c.ellipse(Rect::new(pad, 17.0, 7.0, 7.0), RED);
        c.text(&format!("{} // {}", self.title, self.upper("Widget_Live")), MONO_BOLD, theme.text, pad + 12.0, 13.0);
        self.cut_text(self.model, MONO, theme.dim_text, pad, 33.0, width);

        let color = if theme.is_dark { faint(theme, 70, 0) } else { theme.border };
        let dotted = Pen::dotted(color, c.hairline());
        c.line(&[(pad, 55.0), (w - pad, 55.0)], dotted);
        c.text(&format!("{}°", self.degrees()), BIG_HERO, theme.text, pad - 2.0, 65.0);

        // Four columns for the temperature and four for the load.
        const COLUMNS: usize = 8;
        const ROWS: usize = 6;
        let x = w - pad - (COLUMNS as f32 * 8.4 - 3.8);
        let heat = self.bar_celsius.map_or(5.0 / 75.0, |_| self.heat(25.0, 100.0)) * 100.0;
        for column in 0..COLUMNS {
            let is_heat = column < COLUMNS / 2;
            let lit = self.lit(if is_heat { heat } else { self.bar_load }, ROWS);
            for row in 0..ROWS {
                let color = match (row < lit, is_heat) {
                    (false, _) => faint(theme, 40, 30),
                    (true, true) if row >= 4 => RED,
                    (true, true) => theme.text,
                    (true, false) => theme.accent,
                };
                let y = 69.0 + (ROWS - 1 - row) as f32 * 8.4;
                c.ellipse(Rect::new(x + column as f32 * 8.4, y, 4.6, 4.6), color);
            }
        }

        c.line(&[(pad, 127.0), (w - pad, 127.0)], dotted);
        let column = width / 3.0;
        let values = [
            ("Widget_LoadShort", self.percent(0), theme.accent),
            ("Widget_FreqShort", self.short_clock(2), theme.text),
            ("Widget_PowerShort", self.short_power(), theme.text),
        ];
        for (i, (label, value, color)) in values.iter().enumerate() {
            let x = pad + column * i as f32;
            self.cut_text(&self.upper(label), SMALL, theme.dim_text, x, 137.0, column);
            c.text(value, MONO_BOLD, *color, x, 151.0);
        }
    }

    fn bars(&self) {
        let (c, theme, w, texts) = (self.c, self.theme, self.w, self.look.texts);
        let pad = 15.0;
        let width = w - pad * 2.0;
        self.chip_icon(pad, 13.0, 13.0);
        c.text(&self.name(HEADER, w - pad - 46.0), HEADER, theme.text, pad + 18.0, 11.0);
        let rows = [
            ("Widget_Temperature", self.temperature(), self.heat(20.0, 100.0), theme.temperature),
            ("Widget_Utilization", self.percent(1), self.bar_load / 100.0, theme.load),
            ("Widget_ClockSpeed", self.clock(), self.clock_part(), theme.clock),
            ("Widget_PackagePower", self.power(1), self.power_part(), theme.power),
        ];
        let mut y = 36.0;
        for (label, value, part, color) in rows {
            c.text(texts.get(label), LABEL, theme.dim_text, pad, y);
            text_left_of(c, &value, HEADER, theme.text, w - pad, y - 1.0);
            bar(c, Rect::new(pad, y + 18.0, width, 5.5), 2.75, part, faint(theme, 42, 28), color);
            y += 32.0;
        }
        self.chart(Rect::new(pad, y + 4.0, width, self.h - y - 14.0));
    }

    fn cockpit(&self) {
        let (c, theme, w) = (self.c, self.theme, self.w);
        let (pad, size) = (14.0, 102.0);
        c.text(&self.name(SMALL, w - pad - 28.0), SMALL, theme.dim_text, pad, 10.0);
        let heat = if self.bar_celsius.is_some() { self.heat(25.0, 100.0).max(0.03) } else { 0.0 };
        let load = if self.load.is_some() { (self.bar_load / 100.0).max(0.02) } else { 0.0 };
        let dials = [
            (pad + 12.0, heat, self.temperature(), "Widget_TempShort", theme.temperature),
            (w - pad - size - 12.0, load, self.percent(0), "Widget_Load", theme.load),
        ];
        for (x, part, value, label, color) in dials {
            let dial = Rect::new(x, 30.0, size, size);
            c.arc(dial, 160.0, 220.0, Pen::round(faint(theme, 46, 28), 8.5));
            if part > 0.0 {
                c.arc(dial, 160.0, 220.0 * part, Pen::round(Paint::Linear(dial, 0.0, theme.clock, color), 8.5));
            }
            text_around(c, &value, VALUE, theme.text, x + size / 2.0, dial.y + size * 0.34);
            text_around(c, &self.upper(label), SMALL, theme.dim_text, x + size / 2.0, dial.y + size * 0.66);
        }
        let pill = Rect::new(pad, self.h - 40.0, w - pad * 2.0, 28.0);
        self.frosted(pill, 14.0);
        let footer = format!("⚡ {}    ·    {}", self.clock(), self.power(1));
        c.text_in(&footer, LABEL, theme.text, pill, Align::Center);
    }

    fn pillar(&self) {
        let (c, theme, w, texts) = (self.c, self.theme, self.w, self.look.texts);
        c.text(self.title, HEADER, theme.accent, 12.0, 12.0);
        text_around(c, &format!("{}°", self.degrees()), HERO, theme.text, w / 2.0, 34.0);

        let x = (w - 64.0) / 2.0;
        let pillars = [
            (x, self.heat(25.0, 100.0), theme.temperature, self.look.unit.sign()),
            (x + 40.0, self.bar_load / 100.0, theme.load, "%"),
        ];
        for (x, part, color, unit) in pillars {
            let track = Rect::new(x, 76.0, 24.0, 128.0);
            c.fill(track, 12.0, faint(theme, 44, 26));
            let height = (track.h * part).max(track.w);
            let filled = Rect { y: track.bottom() - height, h: height, ..track };
            c.fill(filled, 12.0, Paint::Linear(filled, 90.0, color, color.with_alpha(145)));
            text_around(c, unit, SMALL, theme.dim_text, x + 12.0, track.bottom() + 4.0);
        }

        let load = texts.format("Widget_LoadPercent", &[&self.percent(0)]);
        text_around(c, &load, LABEL, theme.text, w / 2.0, 226.0);
        text_around(c, &self.clock(), SMALL, theme.dim_text, w / 2.0, 244.0);
        text_around(c, &self.power(0), SMALL, theme.dim_text, w / 2.0, 259.0);
    }

    fn sci_fi(&self) {
        let (c, theme, w, h, texts) = (self.c, self.theme, self.w, self.h, self.look.texts);
        let pad = 12.0;
        let width = w - pad * 2.0;
        let grid = Pen::new(theme.accent.with_alpha(if theme.is_dark { 18 } else { 14 }), c.hairline());
        for x in (1..).map(|i| i as f32 * 18.0).take_while(|x| *x < w) {
            c.line(&[(x, 0.0), (x, h)], grid);
        }
        for y in (1..).map(|i| i as f32 * 18.0).take_while(|y| *y < h) {
            c.line(&[(0.0, y), (w, y)], grid);
        }
        // The corners, except the one with the menu button.
        let (right, bottom, length) = (w - pad, h - pad, 14.0);
        let pen = Pen::new(theme.accent, 2.0);
        c.line(&[(pad, pad + length), (pad, pad), (pad + length, pad)], pen);
        c.line(&[(right - length, bottom), (right, bottom), (right, bottom - length)], pen);
        c.line(&[(pad, bottom - length), (pad, bottom), (pad + length, bottom)], pen);

        let x = pad + 6.0;
        let heading = texts.culture.upper(&texts.format("Widget_Telemetry", &[self.title]));
        self.cut_text(&format!("SYS // {heading}"), MONO_BOLD, theme.accent, x, 16.0, width - 26.0);
        self.cut_text(&Culture::invariant().upper(self.model), SMALL, theme.dim_text, x, 34.0, width - 14.0);

        let column = (width - 12.0) / 4.0;
        let cells = [
            ("Widget_TempShort", self.temperature(), theme.temperature),
            ("Widget_LoadShort", self.percent(0), theme.accent),
            ("Widget_FreqShort", self.short_clock(2), theme.text),
            ("Widget_PowerShort", self.short_power(), theme.text),
        ];
        for (i, (label, value, color)) in cells.iter().enumerate() {
            let x = x + column * i as f32;
            self.cut_text(&self.upper(label), SMALL, theme.dim_text, x, 52.0, column);
            c.text(value, MONO_BOLD, *color, x, 66.0);
        }
        let hot = |i| if i >= 13 { theme.temperature } else { theme.accent };
        self.pieces(Rect::new(x, 94.0, width - 12.0, 7.0), 16, 3.0, faint(theme, 38, 26), hot);
        self.chart(Rect::new(x, 110.0, width - 12.0, h - 134.0));
    }

    fn analog(&self) {
        let (c, theme, w) = (self.c, self.theme, self.w);
        let pad = 16.0;
        let texts = self.look.texts;
        let heading = texts.culture.upper(&texts.format("Widget_AnalogMeter", &[self.title]));
        c.text(&heading, SMALL, theme.dim_text, pad, 11.0);

        // From 20 °C on the left to 100 °C on the right.
        let radius = 102.0;
        let (x, y) = (w / 2.0, 34.0 + radius);
        let dial = Rect::circle(x, y, radius);
        c.arc(dial, 180.0, 95.0, Pen::new(theme.clock.with_alpha(170), 5.0));
        c.arc(dial, 275.0, 45.0, Pen::new(theme.power.with_alpha(185), 5.0));
        c.arc(dial, 320.0, 40.0, Pen::new(theme.temperature.with_alpha(220), 6.0));
        let at = |degrees: f32, radius: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            (x + cos * radius, y + sin * radius)
        };
        for i in 0..=8 {
            let angle = 180.0 + i as f32 * 22.5;
            let (end, line) = if i % 2 == 0 { (15.0, 1.6) } else { (11.0, 1.0) };
            let color = if i >= 6 { theme.temperature } else { theme.dim_text };
            c.line(&[at(angle, radius - 6.0), at(angle, radius - end)], Pen::new(color, line));
        }
        let tip = at(180.0 + self.heat(20.0, 100.0) * 180.0, radius - 14.0);
        c.line(&[(x, y + 2.0), (tip.0, tip.1 + 2.0)], Pen::round(Color::argb(80, 0, 0, 0), 3.5));
        c.line(&[(x, y), tip], Pen::round(theme.accent, 2.4));
        c.ellipse(Rect::circle(x, y, 6.0), theme.text);
        c.ellipse(Rect::circle(x, y, 2.7), theme.accent);
        text_around(c, &self.temperature(), VALUE, theme.text, x, y - 48.0);

        let foot = self.h - 30.0;
        self.rule((pad, foot - 6.0), (w - pad, foot - 6.0), 40);
        let load = format!("{} {}", self.upper("Widget_LoadShort"), self.percent(0));
        let footer = format!("{load}   ·   {}   ·   {}", self.clock(), self.power(0));
        text_around(c, &footer, SMALL, theme.dim_text, x, foot);
    }

    fn histogram(&self) {
        const BARS: usize = 24;
        let (c, theme, w) = (self.c, self.theme, self.w);
        let pad = 16.0;
        let width = w - pad * 2.0;
        c.ellipse(Rect::new(pad, 17.0, 6.5, 6.5), theme.load);
        c.text(
            &format!("{} // {}", self.title, self.upper("Widget_Activity")),
            SMALL,
            theme.dim_text,
            pad + 11.0,
            14.0,
        );
        let clock = self.clock();
        let pill = c.measure(&clock, SMALL).0 + 12.0;
        let pill = Rect::new(w - pad - 20.0 - pill, 12.0, pill, 18.0);
        card(c, pill, 9.0, theme.clock.with_alpha(42), theme.clock.with_alpha(120));
        c.text_in(&clock, SMALL, theme.text, pill, Align::Center);

        c.text(&self.percent(0), HERO, theme.text, pad - 1.0, 37.0);
        self.cut_text(self.model, SMALL, theme.dim_text, pad, 73.0, width * 0.58);
        text_left_of(c, &self.temperature(), VALUE, theme.accent, w - pad, 41.0);
        text_left_of(c, &self.power(1), SMALL, theme.dim_text, w - pad, 71.0);

        let (y, height) = (95.0, self.h - 109.0);
        let bar_width = (width - 3.0 * (BARS - 1) as f32) / BARS as f32;
        let history = self.device.history;
        for i in 0..BARS {
            let value = match (history.len() + i).checked_sub(BARS) {
                _ if i == BARS - 1 && self.load.is_some() => self.bar_load,
                Some(at) => history.get(at).copied().unwrap_or(0.0).clamp(0.0, 100.0),
                None => 0.0,
            };
            let track = Rect::new(pad + i as f32 * (bar_width + 3.0), y, bar_width, height);
            c.fill(track, 0.0, faint(theme, 26, 18));
            if value > 0.5 {
                let filled = (height * value / 100.0).max(3.0);
                let is_now = i == BARS - 1;
                let color = if is_now { theme.accent } else { theme.clock.with_alpha(150 + 4 * i as u8) };
                c.fill(Rect { y: y + height - filled, h: filled, ..track }, 2.0, color);
            }
        }
    }

    fn banner(&self) {
        let (c, theme, h) = (self.c, self.theme, self.h);
        let pad = 14.0;
        let column = (self.w - pad * 2.0 - 18.0) / 4.0;
        for i in 1..4 {
            let x = pad + column * i as f32;
            self.rule((x, 14.0), (x, h - 14.0), 38);
        }
        let heat = format!("{} {}", self.title, self.upper("Widget_TempShort"));
        let (clock, clock_unit) = self.clock_parts(2);
        let columns = [
            (heat, column, self.temperature(), theme.accent),
            (self.upper("Widget_Load"), column - 8.0, self.percent(1), theme.dim_text),
            (self.upper("Widget_Clock"), column - 8.0, clock, theme.dim_text),
            (self.upper("Widget_Power"), column - 12.0, self.short_power(), theme.dim_text),
        ];
        let start = |i: usize| pad + column * i as f32 + if i == 0 { 0.0 } else { 10.0 };
        for (i, (label, room, value, color)) in columns.into_iter().enumerate() {
            self.cut_text(&label, SMALL, color, start(i), 14.0, room);
            c.text(&value, VALUE, theme.text, start(i), 31.0);
        }
        let track = faint(theme, 40, 24);
        let thin = |i: usize, room: f32| Rect::new(start(i), h - 16.0, column - room, 4.0);
        bar(c, thin(0, 14.0), 2.0, self.heat(25.0, 100.0), track, theme.temperature);
        bar(c, thin(1, 18.0), 2.0, self.bar_load / 100.0, track, theme.load);
        c.text(clock_unit, SMALL, theme.dim_text, start(2), h - 20.0);
        self.cut_text(self.model, SMALL, theme.dim_text, start(3), h - 20.0, column - 12.0);
    }

    fn ring_matrix(&self) {
        let (c, theme) = (self.c, self.theme);
        let (pad, top, gap) = (14.0, 32.0, 10.0);
        self.chip_icon(pad, 12.0, 12.0);
        c.text(&self.name(SMALL, self.w - pad - 45.0), SMALL, theme.dim_text, pad + 17.0, 11.0);
        let w = (self.w - pad * 2.0 - gap) / 2.0;
        let h = (self.h - top - pad - gap) / 2.0;
        let clock = self.short_clock(1);
        let clock = if clock.ends_with('M') { clock.trim_end_matches('M').into() } else { clock };
        let load = (self.bar_load / 100.0).max(0.02);
        let tiles = [
            (self.heat(25.0, 100.0).max(0.03), format!("{}°", self.degrees()), "Widget_TempShort", theme.temperature),
            (load, self.percent(0), "Widget_Load", theme.load),
            (self.clock_part(), clock, "Widget_Clock", theme.clock),
            (self.power_part(), self.short_power(), "Widget_Power", theme.power),
        ];
        for (i, (part, value, label, color)) in tiles.into_iter().enumerate() {
            let rect = Rect::new(pad + (i % 2) as f32 * (w + gap), top + (i / 2) as f32 * (h + gap), w, h);
            self.frosted(rect, 11.0);
            let size = w.min(h) - 30.0;
            let ring = Rect::new(rect.x + (w - size) / 2.0, rect.y + 8.0, size, size);
            c.ring(ring, faint(theme, 44, 26), 5.5);
            if part > 0.0 {
                c.arc(ring, -90.0, 360.0 * part, Pen::round(color, 5.5));
            }
            c.text_in(&value, HEADER, theme.text, ring, Align::Center);
            let label = self.upper(label);
            let height = c.measure(&label, SMALL).1;
            text_around(c, &label, SMALL, theme.dim_text, rect.x + w / 2.0, rect.bottom() - height - 4.0);
        }
    }
}
