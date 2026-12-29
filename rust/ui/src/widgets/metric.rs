//! The other fourteen styles of the widgets for costs, memory, network and disk. Each style shows
//! the same few values, whatever they are.

use hotcpu_core::disks::Disk;
use hotcpu_core::metrics::{Session, format_bytes_per_second, format_data, format_disk_size, format_speed};
use hotcpu_core::power::{format_duration, with_currency};
use hotcpu_core::texts::Texts;
use hotcpu_core::theme::{Color, Theme};
use hotcpu_core::widgets::Style;

use super::parts::{self, faint, number};
use super::{Content, Look};
use crate::canvas::Align::{Center, Left, Right};
use crate::canvas::{Align, Canvas, Font, Pen, Rect};

/// Full scale of the bar for the power from the wall.
const MAX_WATTS: f32 = 600.0;

/// Percentages are from 0 to 100.
pub struct Values {
    title: String,
    command: &'static str,
    subtitle: String,
    hero: String,
    badge: String,
    color: Color,
    second_color: Color,
    percent: f32,
    second_percent: f32,
    third_percent: f32,
    first: Stat,
    second: Stat,
    third: Stat,
    /// Where the first value has a dial of its own.
    first_percent: Option<f32>,
    history: Vec<f32>,
    second_history: Vec<f32>,
}

struct Stat {
    label: String,
    value: String,
}

fn stat(label: impl Into<String>, value: impl Into<String>) -> Stat {
    Stat { label: label.into(), value: value.into() }
}

pub struct DiskValues {
    pub temperature: String,
    pub read: String,
    pub write: String,
    pub used: String,
    pub used_percent: f32,
    pub free: String,
}

impl DiskValues {
    pub fn of(disk: Option<&Disk>, look: &Look) -> Self {
        let culture = &look.texts.culture;
        let missing = || String::from("--");
        let speed = |speed: Option<f64>| speed.map_or_else(missing, |s| format_bytes_per_second(s as f32, culture));
        let used = disk.and_then(Disk::used_percent);
        let known = disk.filter(|d| d.sample.total_bytes > 0);
        Self {
            temperature: disk
                .and_then(|d| d.sample.celsius)
                .map_or_else(missing, |celsius| look.unit.text(celsius, culture)),
            read: speed(disk.map(|d| d.read_speed)),
            write: speed(disk.map(|d| d.write_speed)),
            used: used.map_or_else(missing, |percent| format!("{}%", number(percent, 0))),
            used_percent: used.unwrap_or(0.0) as f32,
            free: known.map_or_else(missing, |d| format_disk_size(d.free_bytes(), culture)),
        }
    }
}

/// "Network" stands for an adapter whose name is not known yet.
pub fn adapter<'a>(session: &'a Session, texts: &'a Texts) -> &'a str {
    if session.now.adapter == "Network" { texts.get("Widget_NetworkShort") } else { &session.now.adapter }
}

fn part(value: f64, whole: f64) -> f32 {
    (100.0 * value / whole).clamp(0.0, 100.0) as f32
}

/// The same scale as the watt dial, integrated over the session. A session
/// at a constant 300 W uses half the energy of one at 600 W for the same time.
fn energy_percent(kwh: f64, seconds: f64) -> f32 {
    if seconds > 0.0 { part(kwh, f64::from(MAX_WATTS) * seconds / 3_600_000.0) } else { 0.0 }
}

impl Values {
    pub fn of(content: &Content, look: &Look) -> Self {
        let Look { style, theme, texts, .. } = look;
        match content {
            Content::Device(_) => unreachable!("has styles of its own"),
            Content::Cost { snapshot, bar_watts } => {
                let now = &snapshot.now;
                let money = |amount: f64, decimals| with_currency(&number(amount, decimals), &snapshot.currency);
                let available = now.wall > 0.0;
                let wall = if available {
                    let prefix = if now.is_estimated { "≈ " } else { "" };
                    format!("{prefix}{} W", now.wall.round_ties_even())
                } else {
                    "-- W".into()
                };
                let duration = format_duration(snapshot.duration);
                let cost = if available || !snapshot.duration.is_zero() {
                    money(snapshot.cost, if snapshot.cost < 0.1 { 3 } else { 2 })
                } else {
                    "--".into()
                };
                let watts = if available { (100.0 * bar_watts / MAX_WATTS).clamp(0.0, 100.0) } else { 0.0 };
                Self {
                    title: texts.upper("Widget_CostShort"),
                    command: "cost",
                    subtitle: format!("{wall} · {duration}"),
                    hero: cost,
                    badge: wall.clone(),
                    color: theme.power,
                    second_color: theme.accent,
                    percent: watts,
                    second_percent: energy_percent(snapshot.kwh, snapshot.duration.as_secs_f64()),
                    third_percent: watts,
                    first: stat(texts.upper("Widget_Wall"), wall),
                    second: stat(texts.upper("Widget_Energy"), format!("{} kWh", number(snapshot.kwh, 3))),
                    third: stat(
                        texts.upper("Widget_Rate"),
                        if available {
                            texts.format("Widget_PerHour", &[&money(snapshot.hourly_cost, 2)])
                        } else {
                            "--".into()
                        },
                    ),
                    first_percent: None,
                    history: snapshot.history.clone(),
                    second_history: Vec::new(),
                }
            }
            Content::Memory { memory, history, bar_percent } => {
                let available = memory.total_gb > 0.0;
                let percent = if available { *bar_percent } else { 0.0 };
                let [used, free, total] = [memory.used_gb, memory.available_gb, memory.total_gb]
                    .map(|gb| if available { format!("{} GB", number(gb, 1)) } else { "--".into() });
                Self {
                    title: "RAM".into(),
                    command: "ram",
                    subtitle: if available { format!("{used} / {total}") } else { texts.get("Widget_Reading").into() },
                    hero: if available { format!("{}%", memory.percent.round_ties_even()) } else { "--%".into() },
                    badge: if available {
                        format!("{}/{} GB", number(memory.used_gb, 1), number(memory.total_gb, 1))
                    } else {
                        "--".into()
                    },
                    color: if memory.percent >= 85.0 {
                        theme.temperature
                    } else if memory.percent >= 70.0 {
                        theme.warning
                    } else {
                        theme.accent
                    },
                    second_color: theme.clock,
                    percent,
                    second_percent: if available { (100.0 - percent).clamp(0.0, 100.0) } else { 0.0 },
                    third_percent: if available { 100.0 } else { 0.0 },
                    first: stat(texts.upper("Widget_InUse"), used),
                    second: stat(texts.upper("Widget_Free"), free),
                    third: stat(texts.upper("Widget_Total"), total),
                    first_percent: None,
                    history: history.to_vec(),
                    second_history: Vec::new(),
                }
            }
            Content::Network(session) => {
                let now = &session.now;
                let full = session.peak_download.max(1e6);
                let (down, up) = (format_speed(now.download), format_speed(now.upload));
                let totals =
                    format!("↓ {} · ↑ {}", format_data(session.downloaded_bytes), format_data(session.uploaded_bytes));
                Self {
                    title: texts.upper("Widget_NetworkShort"),
                    command: "network",
                    subtitle: adapter(session, texts).into(),
                    hero: if *style == Style::Minimal { format!("↓ {down}") } else { down.clone() },
                    badge: format!("↑ {up}"),
                    color: theme.clock,
                    second_color: theme.accent,
                    percent: part(now.download, full),
                    second_percent: part(now.upload, full),
                    third_percent: 0.0, // A session total has no capacity limit.
                    first: stat(texts.upper("Widget_Down"), down),
                    second: stat(texts.upper("Widget_Up"), up),
                    third: stat(texts.upper("Widget_Session"), totals),
                    first_percent: None,
                    history: session.download_history.clone(),
                    second_history: session.upload_history.clone(),
                }
            }
            Content::Disk(disk) => {
                let DiskValues { temperature, read, write, used, used_percent, free } = DiskValues::of(*disk, look);
                let speed = disk.map(|d| d.read_speed + d.write_speed);
                let both = speed.map_or("--".into(), |s| format_bytes_per_second(s as f32, &texts.culture));
                let peak = disk.map_or(0.0, |d| d.peak_speed);
                Self {
                    title: texts.upper("Widget_DiskShort"),
                    command: "disk",
                    subtitle: disk.map_or(texts.get("Widget_Reading"), |d| &d.sample.name).into(),
                    hero: used,
                    badge: if *style == Style::Minimal {
                        format!("{temperature} · {both}")
                    } else {
                        format!("{} {}", texts.get("Widget_Free"), texts.keep_together(&free))
                    },
                    color: theme.load,
                    second_color: theme.accent,
                    percent: used_percent,
                    second_percent: if peak > 0.0 { part(speed.unwrap_or(0.0), peak) } else { 0.0 },
                    third_percent: disk.and_then(Disk::used_percent).map_or(0.0, |used| (100.0 - used) as f32),
                    first: stat(texts.get("Widget_TempShort"), temperature),
                    second: stat(texts.upper("Widget_Speed"), both),
                    // These two do not show the free space elsewhere.
                    third: if matches!(style, Style::Cockpit | Style::RingMatrix) {
                        stat(texts.upper("Widget_Free"), free)
                    } else {
                        let label = format!("{} · {}", texts.upper("Widget_Read"), texts.upper("Widget_Write"));
                        stat(label, format!("{read} · {write}"))
                    },
                    first_percent: Some(disk.and_then(|d| d.sample.celsius).unwrap_or(0.0).clamp(0.0, 100.0) as f32),
                    history: disk.map(|d| d.read_history.clone()).unwrap_or_default(),
                    second_history: disk.map(|d| d.write_history.clone()).unwrap_or_default(),
                }
            }
        }
    }
}

pub fn draw(c: &Canvas, look: &Look, values: &Values, area: Rect) {
    let Look { theme, texts, .. } = look;
    let page = Page {
        c,
        theme,
        texts,
        v: values,
        w: area.w,
        h: area.h,
        accent: values.color.readable_on(theme.surface, 4.5),
        second: values.second_color.readable_on(theme.surface, 4.5),
    };
    match look.style {
        Style::Cockpit => page.cockpit(),
        Style::RingMatrix => page.ring_matrix(),
        Style::AnalogVu => page.analog(),
        Style::Histogram => page.histogram(),
        Style::IStat => page.bars(),
        Style::Nothing => page.dots(),
        Style::Editorial => page.editorial(),
        Style::SciFi => page.sci_fi(),
        Style::Terminal => page.terminal(),
        Style::WideBanner => page.banner(),
        Style::Pillar => page.pillar(),
        Style::Compact => page.compact(),
        Style::Minimal => page.minimal(),
        Style::Gauge | Style::Bento => page.gauge(),
    }
}

struct Page<'a> {
    c: &'a Canvas,
    theme: &'a Theme,
    texts: &'a Texts,
    v: &'a Values,
    w: f32,
    h: f32,
    /// Readable as a text.
    accent: Color,
    second: Color,
}

impl Page<'_> {
    fn text(&self, text: &str, font: Font, color: Color, (x, y, w, h): (f32, f32, f32, f32), align: Align) {
        self.c.text_in(text, font, color, Rect::new(x, y, w, h), align);
    }

    /// The most important value, made smaller when it is long.
    fn hero(&self, font: Font, color: Color, (x, y, w, h): (f32, f32, f32, f32), align: Align) {
        let font = self.c.fit(&self.v.hero, font, w);
        self.text(&self.v.hero, font, color, (x, y, w, h), align);
    }

    fn header(&self, note: &str, pad: f32, y: f32) {
        let width = self.w - pad * 2.0 - 22.0;
        self.text(&self.v.title, Font::semibold(8.8), self.theme.text, (pad, y, width * 0.52, 18.0), Left);
        if note.trim().is_empty() {
            return;
        }
        let font = Font::semibold(7.6);
        let badge = (self.c.measure(note, font).0 + 12.0).min(width * 0.5);
        let rect = Rect::new(pad + width - badge, y + 0.5, badge, 17.0);
        parts::badge(self.c, self.theme, rect, self.theme.surface, self.accent, note, font);
    }

    fn dial(&self, rect: Rect, percent: f32, color: Color, width: f32) {
        self.c.arc(rect, 150.0, 240.0, Pen::round(track(self.theme), width));
        let sweep = 240.0 * percent.clamp(0.0, 100.0) / 100.0;
        if sweep > 0.5 {
            self.c.arc(rect, 150.0, sweep, Pen::round(color, width));
        }
    }

    /// The first two values next to each other.
    fn tiles(&self, pad: f32, y: f32, height: f32, colors: (Color, Color)) {
        let width = (self.w - pad * 2.0 - 8.0) / 2.0;
        for (i, (stat, color)) in [(&self.v.first, colors.0), (&self.v.second, colors.1)].into_iter().enumerate() {
            let rect = Rect::new(pad + i as f32 * (width + 8.0), y, width, height);
            tile(self.c, self.theme, rect, &stat.label, &stat.value, color);
        }
    }

    fn chart(&self, x: f32, y: f32, w: f32, h: f32) {
        let colors = (self.v.color, self.v.second_color);
        chart(self.c, self.theme, Rect::new(x, y, w, h), &self.v.history, &self.v.second_history, colors);
    }

    fn progress(&self, x: f32, y: f32, w: f32, h: f32) {
        bar(self.c, self.theme, Rect::new(x, y, w, h), self.v.percent, self.v.color);
    }

    /// "Label: value", with the label shortened when both do not fit.
    fn label_value(&self, stat: &Stat, font: Font, width: f32) -> String {
        let value = format!(": {}", self.texts.keep_together(&stat.value));
        self.c.cut(&stat.label, font, width - self.c.measure(&value, font).0) + &value
    }

    /// How many of `count` pieces are lit.
    fn lit(&self, count: usize) -> usize {
        (self.v.percent.clamp(0.0, 100.0) / 100.0 * count as f32).round_ties_even() as usize
    }

    fn gauge(&self) {
        let (v, w) = (self.v, self.w);
        let pad = 14.0;
        self.header(&v.badge, pad, 10.0);
        let size = (w - pad * 2.4).min(134.0);
        let dial = Rect::new((w - size) / 2.0, 44.0, size, size);
        self.dial(dial, v.percent, v.color, 10.0);
        let hero = (dial.x + 8.0, dial.y + size * 0.34, size - 16.0, 28.0);
        self.hero(Font::bold(15.5), self.theme.text, hero, Center);
        let subtitle = (dial.x + 10.0, dial.y + size * 0.6, size - 20.0, 18.0);
        self.text(&v.subtitle, Font::regular(7.8), self.theme.dim_text, subtitle, Center);
        self.tiles(pad, self.h - 58.0, 44.0, (self.accent, self.theme.text));
    }

    fn cockpit(&self) {
        let (v, w, h) = (self.v, self.w, self.h);
        let pad = 12.0;
        self.header(&v.subtitle, pad, 9.0);
        let (size, y, gap) = (86.0, 38.0, 18.0);
        let x = (w - (size * 2.0 + gap)) / 2.0;
        let dials = [
            (x, v.first_percent.unwrap_or(v.percent), v.color, &v.first, self.accent),
            (x + size + gap, v.second_percent, v.second_color, &v.second, self.second),
        ];
        for (x, percent, color, stat, readable) in dials {
            self.dial(Rect::new(x, y, size, size), percent, color, 8.0);
            let value = (x + 4.0, y + size * 0.34, size - 8.0, 20.0);
            self.text(&stat.value, Font::semibold(9.4), self.theme.text, value, Center);
            let label = (x + 4.0, y + size * 0.6, size - 8.0, 15.0);
            self.text(&stat.label, Font::bold(7.2), readable, label, Center);
        }

        let strip = Rect::new(pad, h - 38.0, w - pad * 2.0, 26.0);
        card(self.c, self.theme, strip, 4.0);
        let font = Font::semibold(8.0);
        let label = (strip.x + 8.0, strip.y, strip.w * 0.4, strip.h);
        self.text(&v.third.label, font, self.theme.dim_text, label, Left);
        let value = (strip.x + strip.w * 0.38, strip.y, strip.w * 0.62 - 8.0, strip.h);
        self.text(&v.third.value, font, self.theme.text, value, Right);
    }

    fn ring_matrix(&self) {
        let (v, c) = (self.v, self.c);
        let (pad, top, gap) = (12.0, 40.0, 8.0);
        self.header(&v.badge, pad, 10.0);
        let w = (self.w - pad * 2.0 - gap) / 2.0;
        let h = (self.h - top - pad - gap) / 2.0;
        let cells = [
            (v.percent, v.color, &v.hero, &v.title),
            (v.second_percent, v.second_color, &v.second.value, &v.second.label),
            (v.first_percent.unwrap_or(v.percent), self.accent, &v.first.value, &v.first.label),
            (v.third_percent, self.second, &v.third.value, &v.third.label),
        ];
        for (i, (percent, color, value, label)) in cells.into_iter().enumerate() {
            let rect = Rect::new(pad + (i % 2) as f32 * (w + gap), top + (i / 2) as f32 * (h + gap), w, h);
            card(c, self.theme, rect, 5.0);
            let size = (w - 22.0).min(h - 26.0);
            let ring = Rect::new(rect.x + (w - size) / 2.0, rect.y + 6.0, size, size);
            c.ring(ring, track(self.theme), 5.5);
            let sweep = 360.0 * percent.clamp(0.0, 100.0) / 100.0;
            if sweep > 1.0 {
                c.arc(ring, -90.0, sweep, Pen::round(color, 5.5));
            }
            // Kept inside the ring, so that a long amount does not run over it.
            let inner = size - 4.0;
            let font = c.fit(value, Font::semibold(8.6), inner);
            self.text(value, font, self.theme.text, (ring.x + 2.0, ring.y + (size - 16.0) / 2.0, inner, 16.0), Center);
            let place = (rect.x + 4.0, rect.bottom() - 18.0, w - 8.0, 14.0);
            self.text(label, Font::bold(7.0), self.theme.dim_text, place, Center);
        }
    }

    fn analog(&self) {
        let (v, c, theme) = (self.v, self.c, self.theme);
        let pad = 12.0;
        self.header(&v.subtitle, pad, 9.0);
        let meter = Rect::new(pad, 36.0, self.w - pad * 2.0, 102.0);
        card(c, theme, meter, 5.0);

        let (x, y) = (meter.x + meter.w / 2.0, meter.bottom() - 12.0);
        let radius = (meter.w * 0.4).min(meter.h - 22.0);
        let at = |degrees: f32, radius: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            (x + cos * radius, y + sin * radius)
        };
        for i in 0..=10 {
            let angle = -160.0 + i as f32 * 14.0;
            let (length, width) = if i % 5 == 0 { (10.0, 2.0) } else { (6.0, 1.2) };
            let color = if i >= 8 { theme.temperature } else { theme.dim_text };
            c.line(&[at(angle, radius - length), at(angle, radius)], Pen::new(color, width));
        }
        let angle = -160.0 + v.percent.clamp(0.0, 100.0) * 1.4;
        c.line(&[(x, y), at(angle, radius - 6.0)], Pen::round(v.color, 2.4));
        c.ellipse(Rect::circle(x, y, 4.0), theme.text);
        self.hero(Font::bold(12.5), self.accent, (meter.x + 8.0, meter.y + 8.0, meter.w - 16.0, 22.0), Center);

        let top = meter.bottom() + 8.0;
        self.tiles(pad, top, self.h - top - pad, (theme.text, self.accent));
    }

    fn histogram(&self) {
        const BARS: usize = 24;
        let (v, c, theme, w, h) = (self.v, self.c, self.theme, self.w, self.h);
        let pad = 12.0;
        self.header(&v.badge, pad, 10.0);
        self.hero(Font::bold(18.0), theme.text, (pad, 34.0, w * 0.56, 30.0), Left);
        self.text(&v.subtitle, Font::regular(8.0), theme.dim_text, (w * 0.5, 42.0, w * 0.5 - pad, 18.0), Right);

        let place = Rect::new(pad, 72.0, w - pad * 2.0, h - 118.0);
        card(c, theme, place, 5.0);
        let only_now = [v.percent];
        let samples = if v.history.is_empty() { &only_now[..] } else { &v.history };
        let samples = &samples[samples.len().saturating_sub(BARS)..];
        let high = samples.iter().copied().fold(1.0, f32::max);
        let step = (place.w - 12.0) / BARS as f32;
        for (i, value) in samples.iter().enumerate() {
            let height = (place.h - 12.0) * (value / high).clamp(0.06, 1.0);
            let x = place.right() - 6.0 - (samples.len() - i) as f32 * step;
            c.fill(Rect::new(x, place.bottom() - 6.0 - height, (step - 2.0).max(2.0), height), 1.5, v.color);
        }

        let font = Font::semibold(8.0);
        let width = (w - pad * 2.0) * 0.52;
        let first = self.label_value(&v.first, font, width);
        self.text(&first, font, theme.dim_text, (pad, h - 34.0, width, 22.0), Left);
        let second = self.label_value(&v.second, font, width);
        self.text(&second, font, self.accent, (w * 0.48, h - 34.0, w * 0.52 - pad, 22.0), Right);
    }

    fn bars(&self) {
        let (v, theme, h) = (self.v, self.theme, self.h);
        let pad = 12.0;
        self.header(&v.hero, pad, 10.0);
        let width = self.w - pad * 2.0;
        let rows =
            [(&v.first, v.first_percent.unwrap_or(v.percent), v.color), (&v.second, v.second_percent, v.second_color)];
        let mut y = 42.0;
        for (stat, percent, color) in rows {
            self.text(&stat.label, Font::bold(7.6), theme.dim_text, (pad, y, width * 0.5, 16.0), Left);
            let value = (pad + width * 0.45, y, width * 0.55, 16.0);
            self.text(&stat.value, Font::semibold(8.2), theme.text, value, Right);
            bar(self.c, theme, Rect::new(pad, y + 18.0, width, 9.0), percent, color);
            y += 38.0;
        }
        self.chart(pad, y + 4.0, width, h - y - 42.0);
        let font = Font::regular(7.8);
        self.text(&v.third.label, font, theme.dim_text, (pad, h - 28.0, width * 0.4, 18.0), Left);
        let value = (pad + width * 0.35, h - 28.0, width * 0.65, 18.0);
        self.text(&v.third.value, font, self.second, value, Right);
    }

    fn dots(&self) {
        const COLUMNS: usize = 16;
        let (v, c, theme, w) = (self.v, self.c, self.theme, self.w);
        let pad = 14.0;
        let width = w - pad * 2.0;
        self.text(&v.title, Font::mono_bold(9.5), self.accent, (pad, 10.0, w * 0.6, 20.0), Left);
        for i in 0..((width - 22.0) / 6.0).ceil() as usize {
            c.ellipse(Rect::new(pad + i as f32 * 6.0, 34.0, 2.2, 2.2), theme.border);
        }
        self.hero(Font::mono_bold(19.5), theme.text, (pad, 42.0, width, 34.0), Left);
        self.text(&v.subtitle, Font::mono(8.2), theme.dim_text, (pad, 78.0, width, 18.0), Left);

        let step = width / COLUMNS as f32;
        let size = (step * 0.62).min(6.5);
        let lit = self.lit(COLUMNS);
        for i in 0..COLUMNS * 3 {
            let (column, row) = (i % COLUMNS, i / COLUMNS);
            let color = if column < lit { v.color } else { theme.dim_text.with_alpha(55) };
            let (x, y) = (pad + column as f32 * step + 1.0, 104.0 + row as f32 * (size + 5.0));
            c.ellipse(Rect::new(x, y, size, size), color);
        }
        self.tiles(pad, self.h - 64.0, 48.0, (theme.text, self.accent));
    }

    fn editorial(&self) {
        let (v, c, theme) = (self.v, self.c, self.theme);
        let pad = 16.0;
        let width = self.w - pad * 2.0;
        c.fill(Rect::new(pad, 12.0, 32.0, 3.0), 0.0, v.color);
        self.text(&v.title, Font::semibold(8.2), theme.dim_text, (pad, 20.0, width - 22.0, 18.0), Left);
        self.hero(Font::light(25.0), theme.text, (pad - 2.0, 40.0, width, 46.0), Left);
        self.text(&v.subtitle, Font::regular(8.5), self.accent, (pad, 92.0, width, 18.0), Left);
        c.line(&[(pad, 118.0), (pad + width, 118.0)], Pen::new(theme.border, c.hairline()));

        let column = (width - 12.0) / 2.0;
        for (i, stat) in [&v.first, &v.second].into_iter().enumerate() {
            let x = pad + i as f32 * (column + 12.0);
            self.text(&stat.label, Font::bold(7.2), theme.dim_text, (x, 128.0, column, 14.0), Left);
            self.text(&stat.value, Font::semibold(10.2), theme.text, (x, 143.0, column, 20.0), Left);
        }
        self.progress(pad, self.h - 22.0, width, 5.0);
    }

    fn sci_fi(&self) {
        const PIECES: usize = 18;
        let (v, c, theme, w, h) = (self.v, self.c, self.theme, self.w, self.h);
        let pad = 14.0;
        let width = w - pad * 2.0;
        let pen = Pen::new(v.color, 2.0);
        c.line(&[(4.0, 16.0), (4.0, 4.0), (16.0, 4.0)], pen);
        c.line(&[(w - 16.0, h - 4.0), (w - 4.0, h - 4.0), (w - 4.0, h - 16.0)], pen);
        self.text(&format!("// {}", v.title), Font::mono_bold(8.8), self.accent, (pad, 10.0, w * 0.65, 18.0), Left);
        self.hero(Font::mono_bold(18.5), theme.text, (pad, 34.0, width, 30.0), Left);

        let (step, lit) = (width / PIECES as f32, self.lit(PIECES));
        for i in 0..PIECES {
            let color = if i < lit { v.color } else { theme.dim_text.with_alpha(45) };
            c.fill(Rect::new(pad + i as f32 * step, 70.0, (step - 3.0).max(3.0), 10.0), 0.0, color);
        }
        self.chart(pad, 88.0, width, 62.0);

        let font = Font::mono_bold(8.0);
        let [first, second] =
            [&v.first, &v.second].map(|stat| format!("{}:{}", stat.label, self.texts.keep_together(&stat.value)));
        self.text(&first, font, theme.dim_text, (pad, h - 52.0, width, 18.0), Left);
        let line = format!("{second}  |  {}", v.third.value);
        self.text(&line, font, self.accent, (pad, h - 32.0, width, 18.0), Left);
    }

    fn terminal(&self) {
        const PIECES: usize = 20;
        let (v, theme) = (self.v, self.theme);
        let pad = 12.0;
        let width = self.w - pad * 2.0;
        let command = format!("> hotcpu --{}", v.command);
        self.text(&command, Font::mono_bold(9.0), self.accent, (pad, 10.0, width - 22.0, 18.0), Left);
        self.hero(Font::mono_bold(15.0), theme.text, (pad, 34.0, width, 26.0), Left);
        let lit = self.lit(PIECES);
        let label = if v.command == "ram" || v.command == "disk" {
            v.hero.clone()
        } else {
            format!("{}%", number(v.percent.into(), 0))
        };
        let meter = format!("[{}{}] {label}", "#".repeat(lit), "-".repeat(PIECES - lit));
        let font = Font::mono(8.4);
        self.text(&meter, font, self.accent, (pad, 64.0, width, 18.0), Left);

        let mut y = 92.0;
        for stat in [&v.first, &v.second, &v.third] {
            let label = format!("{}:", self.texts.culture.lower(&stat.label));
            self.text(&label, font, theme.dim_text, (pad, y, width * 0.44, 18.0), Left);
            self.text(&stat.value, font, theme.text, (pad + width * 0.4, y, width * 0.6, 18.0), Right);
            y += 22.0;
        }
        y += 4.0;
        self.chart(pad, y, width, self.h - y - pad);
    }

    fn banner(&self) {
        let (v, theme, h) = (self.v, self.theme, self.h);
        let x = 14.0;
        self.c.fill(Rect::new(0.0, 0.0, 4.0, h), 0.0, v.color);
        self.text(&v.title, Font::semibold(8.2), self.accent, (x, 10.0, 130.0, 16.0), Left);
        self.hero(Font::bold(16.5), theme.text, (x, 28.0, 140.0, 28.0), Left);
        self.text(&v.subtitle, Font::regular(7.8), theme.dim_text, (x, 60.0, 138.0, 18.0), Left);
        self.chart(158.0, 14.0, 114.0, h - 28.0);

        let x = 282.0;
        let (width, font) = (self.w - x - 28.0, Font::semibold(8.2));
        let first = self.label_value(&v.first, font, width);
        self.text(&first, font, theme.text, (x, 14.0, width, 18.0), Left);
        let second = self.label_value(&v.second, font, width);
        self.text(&second, font, theme.dim_text, (x, 36.0, width, 18.0), Left);
        self.progress(x, 62.0, width, 8.0);
    }

    fn pillar(&self) {
        let (v, c, theme, w) = (self.v, self.c, self.theme, self.w);
        let pad = 10.0;
        let width = w - pad * 2.0;
        self.text(&v.title, Font::semibold(8.0), self.accent, (pad, 10.0, w - pad - 24.0, 18.0), Left);
        self.hero(Font::bold(12.2), theme.text, (pad, 34.0, width, 24.0), Center);

        let track = Rect::new((w - 24.0) / 2.0, 66.0, 24.0, 128.0);
        card(c, theme, track, 4.0);
        let height = ((track.h - 4.0) * v.percent.clamp(0.0, 100.0) / 100.0).max(4.0);
        c.fill(Rect::new(track.x + 2.0, track.bottom() - 2.0 - height, 20.0, height), 3.0, v.color);

        let y = track.bottom() + 12.0;
        for (y, stat, color) in [(y, &v.first, theme.text), (y + 36.0, &v.second, self.accent)] {
            self.text(&stat.label, Font::bold(7.2), theme.dim_text, (pad, y, width, 13.0), Center);
            self.text(&stat.value, Font::semibold(8.4), color, (pad, y + 13.0, width, 16.0), Center);
        }
    }

    fn compact(&self) {
        let (v, theme, w) = (self.v, self.theme, self.w);
        let pad = 12.0;
        self.header(&v.badge, pad, 9.0);
        self.hero(Font::bold(16.0), theme.text, (pad, 34.0, w * 0.52, 28.0), Left);
        let both = format!("{} · {}", v.first.value, v.second.value);
        self.text(&both, Font::semibold(8.2), theme.dim_text, (w * 0.45, 40.0, w * 0.55 - pad, 18.0), Right);
        self.progress(pad, self.h - 22.0, w - pad * 2.0, 8.0);
    }

    fn minimal(&self) {
        let (v, w) = (self.v, self.w);
        let pad = 11.0;
        let font = Font::semibold(7.8);
        self.text(&v.title, font, self.accent, (pad, 8.0, 64.0, 16.0), Left);
        self.text(&v.badge, font, self.second, (pad + 58.0, 8.0, w - 26.0 - (pad + 58.0), 16.0), Right);
        self.hero(Font::bold(14.5), self.theme.text, (pad, 26.0, w - pad * 2.0, 26.0), Left);
        self.progress(pad, self.h - 13.0, w - pad * 2.0, 5.0);
    }
}

fn track(theme: &Theme) -> Color {
    faint(theme, 65, 38)
}

pub fn card(c: &Canvas, theme: &Theme, rect: Rect, radius: f32) {
    let fill = if theme.is_dark { Color::argb(42, 0, 0, 0) } else { theme.background.with_alpha(185) };
    parts::card(c, rect, radius, fill, theme.border);
}

pub fn bar(c: &Canvas, theme: &Theme, rect: Rect, percent: f32, color: Color) {
    let radius = (rect.h / 2.0).min(3.0);
    parts::bar(c, rect, radius, percent / 100.0, track(theme), color);
}

/// A label with a value under it.
pub fn tile(c: &Canvas, theme: &Theme, rect: Rect, label: &str, value: &str, color: Color) {
    card(c, theme, rect, 4.0);
    let width = rect.w - 16.0;
    c.text_in(label, Font::bold(7.0), theme.dim_text, Rect::new(rect.x + 8.0, rect.y + 4.0, width, 13.0), Left);
    c.text_in(value, Font::semibold(9.2), color, Rect::new(rect.x + 8.0, rect.y + 18.0, width, rect.h - 22.0), Left);
}

/// One or two series against their highest value. The first one has an area under it.
pub fn chart(c: &Canvas, theme: &Theme, rect: Rect, first: &[f32], second: &[f32], colors: (Color, Color)) {
    card(c, theme, rect, 4.0);
    let place = rect.inset(5.0, 5.0);
    let high = first.iter().chain(second).copied().fold(1.0, f32::max);
    if first.len() > 1 {
        let points = parts::points(place, first, 0.0, high);
        c.area(&points, 0.0, place.bottom(), colors.0.with_alpha(42));
        c.line(&points, Pen::new(colors.0, 1.5));
    }
    if second.len() > 1 {
        c.line(&parts::points(place, second, 0.0, high), Pen::new(colors.1, 1.5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hotcpu_core::{metrics::Memory, power::PowerTracker, settings::Settings, temperature::Unit};
    use std::time::Duration;

    #[test]
    fn ram_numbers_do_not_lag_the_reading_and_the_total_ring_is_full() {
        let texts = Texts::new("tr-TR");
        let look =
            Look { style: Style::RingMatrix, theme: Theme::find("Dark", false), texts: &texts, unit: Unit::Celsius };
        let ram = Memory { used_gb: 12.0, available_gb: 4.0, total_gb: 16.0, percent: 75.0 };
        let values = |memory, bar_percent| Values::of(&Content::Memory { memory, history: &[], bar_percent }, &look);
        let moving = values(&ram, 40.0);
        assert_eq!(moving.hero, "75%");
        let settled = values(&ram, 75.0);
        assert_eq!(
            (settled.first_percent.unwrap_or(settled.percent), settled.second_percent, settled.third_percent),
            (75.0, 25.0, 100.0)
        );
        let missing = values(&Memory::default(), 75.0);
        assert_eq!((missing.hero.as_str(), missing.first.value.as_str(), missing.third_percent), ("--%", "--", 0.0));
    }

    #[test]
    fn energy_dial_uses_kwh_and_duration_and_hours_do_not_wrap() {
        let texts = Texts::new("en-US");
        let look =
            Look { style: Style::Cockpit, theme: Theme::find("Dark", false), texts: &texts, unit: Unit::Celsius };
        let mut snapshot = PowerTracker::default().snapshot(&Settings::default());
        let values =
            |snapshot: &hotcpu_core::power::Snapshot| Values::of(&Content::Cost { snapshot, bar_watts: 150.0 }, &look);
        assert_eq!(values(&snapshot).hero, "--");
        snapshot.duration = Duration::from_secs(25 * 3600);
        snapshot.kwh = 7.5;
        snapshot.now.wall = 150.0;
        let before = values(&snapshot);
        assert!(before.subtitle.ends_with("25:00:00"));
        assert_eq!(before.second_percent, 50.0);
        snapshot.now.gpu = 120.0;
        assert_eq!(values(&snapshot).second_percent, 50.0);
        snapshot.kwh = 3.75;
        assert_eq!(values(&snapshot).second_percent, 25.0);
    }
}
