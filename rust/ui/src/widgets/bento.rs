//! The Bento style of the widgets for costs, memory, network and disk.

use hotcpu_core::disks::Disk;
use hotcpu_core::metrics::{Memory, Session, format_data, format_disk_size, format_speed};
use hotcpu_core::power::{Snapshot, format_cost, format_duration};
use hotcpu_core::theme::{Color, Theme};

use super::parts::{self, bar, card, faint, number, text_left_of};
use super::{Look, metric};
use crate::canvas::{Align, Canvas, Font, Paint, Rect};

const TITLE: Font = Font::semibold(9.0);
const HERO: Font = Font::bold(22.0);
const PILL: Font = Font::semibold(8.5);
const SMALL: Font = Font::regular(7.8);
const TILE_VALUE: Font = Font::semibold(10.5);

const PAD: f32 = 14.0;

fn title(c: &Canvas, theme: &Theme, text: &str) {
    c.fill(Rect::new(PAD, PAD + 3.0, 4.0, 12.0), 0.0, theme.accent);
    c.text(text, TITLE, theme.text, PAD + 10.0, PAD);
}

fn tile_card(c: &Canvas, theme: &Theme, rect: Rect, radius: f32) {
    card(c, rect, radius, faint(theme, 28, 14), faint(theme, 26, 28));
}

/// The card at the bottom with its heading; returns the place for the chart.
fn chart_card(
    c: &Canvas,
    theme: &Theme,
    area: Rect,
    y: f32,
    radius: f32,
    (heading, note): (&str, &str),
    font: Font,
) -> Rect {
    let rect = Rect::new(PAD, y, area.w - 2.0 * PAD, area.h - y - PAD);
    tile_card(c, theme, rect, radius);
    c.text(heading, font, theme.dim_text, rect.x + 8.0, rect.y + 5.0);
    text_left_of(c, note, font, theme.dim_text, rect.right() - 8.0, rect.y + 5.0);
    Rect::new(rect.x + 8.0, rect.y + 20.0, rect.w - 16.0, rect.h - 26.0)
}

pub fn memory(c: &Canvas, look: &Look, memory: &Memory, history: &[f32], bar_percent: f32, area: Rect) {
    let Look { theme, texts, .. } = look;
    let width = area.w - 2.0 * PAD;
    title(c, theme, &format!("{} · RAM", texts.upper("Widget_Memory")));

    let mut y = PAD + 22.0;
    let available = memory.total_gb > 0.0;
    let percent = if available { format!("{}%", memory.percent.round_ties_even()) } else { "--%".into() };
    c.text(&percent, HERO, theme.text, PAD - 2.0, y);
    let amount = if memory.total_gb > 0.0 {
        format!("{} / {} GB", number(memory.used_gb, 1), number(memory.total_gb, 1))
    } else {
        texts.get("Widget_Reading").into()
    };
    let pill = c.measure(&amount, PILL).0 + 14.0;
    let pill = Rect::new(area.w - PAD - pill, y + 8.0, pill, 22.0);
    parts::badge(c, theme, pill, theme.background_gradient().0, theme.accent, &amount, PILL);

    y += 42.0;
    let track = Rect::new(PAD, y, width, 7.0);
    let paint = Paint::Linear(track, 0.0, theme.accent, theme.load);
    bar(c, track, 3.0, if available { bar_percent / 100.0 } else { 0.0 }, faint(theme, 40, 26), paint);

    y += 16.0;
    let tile = (width - 8.0) / 2.0;
    let values = [("Widget_InUse", memory.used_gb), ("Widget_Available", memory.available_gb)];
    for (i, (label, gb)) in values.into_iter().enumerate() {
        let rect = Rect::new(PAD + i as f32 * (tile + 8.0), y, tile, 44.0);
        tile_card(c, theme, rect, 5.0);
        c.text(texts.get(label), SMALL, theme.dim_text, rect.x + 8.0, rect.y + 5.0);
        let value = if available { format!("{} GB", number(gb, 1)) } else { "--".into() };
        c.text(&value, TILE_VALUE, theme.text, rect.x + 8.0, rect.y + 19.0);
    }

    let chart = chart_card(c, theme, area, y + 54.0, 5.0, (texts.get("Widget_MemoryTrend"), ""), SMALL);
    parts::trend(c, chart, &parts::points(chart, history, 0.0, 100.0), theme.accent, 80, 1.7);
}

pub fn network(c: &Canvas, look: &Look, session: &Session, area: Rect) {
    let Look { theme, texts, .. } = look;
    let width = area.w - 2.0 * PAD;
    title(c, theme, &texts.upper("Widget_NetworkShort"));
    let adapter = Rect::new(PAD, PAD + 18.0, width, 16.0);
    c.text_in(metric::adapter(session, texts), SMALL, theme.dim_text, adapter, Align::Left);

    let y = PAD + 38.0;
    let tile = (width - 8.0) / 2.0;
    let (down, up) = (theme.accent, theme.warning);
    let now = &session.now;
    let directions = [
        ("↓", "Widget_Download", now.download, session.downloaded_bytes, down),
        ("↑", "Widget_Upload", now.upload, session.uploaded_bytes, up),
    ];
    for (i, (arrow, label, speed, total, color)) in directions.into_iter().enumerate() {
        let rect = Rect::new(PAD + i as f32 * (tile + 8.0), y, tile, 66.0);
        tile_card(c, theme, rect, 5.0);
        let font = Font::semibold(7.8);
        let label = c.cut(&format!("{arrow} {}", texts.upper(label)), font, rect.w - 9.0);
        c.text(&label, font, color.readable_on(theme.surface, 4.2), rect.x + 8.0, rect.y + 6.0);
        c.text(&format_speed(speed), Font::bold(13.5), theme.text, rect.x + 8.0, rect.y + 22.0);
        let total = texts.format("Widget_SessionTotal", &[&format_data(total)]);
        c.text(&total, SMALL, theme.dim_text, rect.x + 8.0, rect.y + 46.0);
    }

    let peak = texts.format("Widget_Peak", &[&format_speed(session.peak_download)]);
    let chart = chart_card(c, theme, area, y + 76.0, 5.0, (texts.get("Widget_TrafficTrend"), &peak), SMALL);
    let (downloads, uploads) = (&session.download_history, &session.upload_history);
    // At least 10 KB/s, so that a few bytes in the background do not look like a storm.
    let high = downloads.iter().chain(uploads).copied().fold(10_000.0, f32::max);
    parts::trend(c, chart, &parts::points(chart, downloads, 0.0, high), down, 75, 1.6);
    parts::trend(c, chart, &parts::points(chart, uploads, 0.0, high), up, 0, 1.6);
}

pub fn disk(c: &Canvas, look: &Look, disk: Option<&Disk>, area: Rect) {
    let Look { theme, texts, .. } = look;
    let width = area.w - 2.0 * PAD;
    title(c, theme, &texts.upper("Widget_DiskShort"));
    let name = disk.map_or(texts.get("Widget_Reading").into(), Disk::label);
    c.text_in(&name, SMALL, theme.dim_text, Rect::new(PAD, PAD + 19.0, width, 16.0), Align::Left);

    let values = metric::DiskValues::of(disk, look);
    let full = Rect::new(PAD, PAD + 40.0, width, 60.0);
    metric::card(c, theme, full, 5.0);
    let line = Rect::new(full.x + 8.0, full.y + 5.0, full.w - 16.0, 32.0);
    c.text_in(&values.used, Font::bold(16.0), theme.text, Rect { w: line.w * 0.36, ..line }, Align::Left);
    let space = match disk.filter(|d| d.sample.total_bytes > 0) {
        Some(d) => {
            let total = format_disk_size(d.sample.total_bytes, &texts.culture);
            let space = texts.keep_together(&format!("{} / {total}", values.free));
            format!("{} {space}", texts.get("Widget_Free"))
        }
        None => "--".into(),
    };
    let place = Rect::new(line.x + line.w * 0.34, line.y, line.w * 0.66, line.h);
    c.text_in(&space, SMALL, theme.dim_text, place, Align::Right);
    metric::bar(c, theme, Rect::new(line.x, full.bottom() - 15.0, line.w, 7.0), values.used_percent, theme.load);

    // Speeds are longer than temperatures: "184.0 MB/s".
    let (mut x, y) = (PAD, full.bottom() + 8.0);
    let tiles = [
        (0.24, texts.get("Widget_TempShort").into(), &values.temperature),
        (0.38, texts.upper("Widget_Read"), &values.read),
        (0.38, texts.upper("Widget_Write"), &values.write),
    ];
    for (part, label, value) in tiles {
        let rect = Rect::new(x, y, (width - 16.0) * part, 42.0);
        metric::tile(c, theme, rect, &label, value, theme.text);
        x = rect.right() + 8.0;
    }

    let y = y + 50.0;
    let (reads, writes) = disk.map_or((&[][..], &[][..]), |d| (&d.read_history, &d.write_history));
    metric::chart(c, theme, Rect::new(PAD, y, width, area.h - y - PAD), reads, writes, (theme.load, theme.accent));
}

pub fn cost(c: &Canvas, look: &Look, snapshot: &Snapshot, bar_watts: f32, area: Rect) {
    const LABEL: Font = Font::regular(8.0);
    const NOTE: Font = Font::regular(7.5);
    const VALUE: Font = Font::semibold(9.5);

    let Look { theme, texts, .. } = look;
    let width = area.w - 2.0 * PAD;
    let right = area.w - PAD;
    let now = &snapshot.now;
    let available = now.wall > 0.0;
    let watts = |w: f64| format!("{} W", w.round_ties_even());
    let money = |amount: f64| format_cost(amount, &snapshot.currency);
    parts::glow(c, theme, area);

    parts::bolt(c, PAD, PAD + 1.0, 13.0, theme.accent);
    c.text(&c.cut(&texts.upper("Widget_SessionCost"), TITLE, width - 84.0), TITLE, theme.text, PAD + 16.0, PAD);
    text_left_of(c, &format_duration(snapshot.duration), NOTE, theme.dim_text, right - 22.0, PAD + 2.0);
    let source = if !available {
        "CPU · -- W".into()
    } else if now.is_estimated {
        texts.format("Widget_EstWallDraw", &[&snapshot.psu_efficiency_percent.to_string()])
    } else {
        texts.get("Widget_DirectPsu").into()
    };
    c.text(&source, NOTE, theme.dim_text, PAD, PAD + 18.0);

    let mut y = PAD + 36.0;
    let hourly = if available { texts.format("Widget_PerHour", &[&money(snapshot.hourly_cost)]) } else { "--".into() };
    let pill = c.measure(&hourly, PILL).0 + 14.0;
    let pill = Rect::new(right - pill, y + 3.0, pill, 22.0);
    parts::badge(c, theme, pill, theme.background_gradient().0, theme.accent, &hourly, PILL);
    let has_total = available || !snapshot.duration.is_zero();
    let daily = if has_total {
        format!("≈ {}", texts.format("Widget_PerDay", &[&money(snapshot.daily_cost)]))
    } else {
        "--".into()
    };
    text_left_of(c, &daily, NOTE, theme.dim_text, right - 2.0, pill.bottom() + 2.0);

    // The amount gives way to the two on the right when it is long.
    let total = if has_total { money(snapshot.cost) } else { "--".into() };
    let room = pill.x.min(right - 2.0 - c.measure(&daily, NOTE).0) - (PAD - 2.0);
    let font = c.fit(&total, HERO, room);
    let drop = (c.measure(&total, HERO).1 - c.measure(&total, font).1) / 2.0;
    c.text(&total, font, theme.text, PAD - 2.0, y + drop);

    y += 42.0;
    c.text(texts.get("Widget_WallPower"), LABEL, theme.dim_text, PAD, y);
    let wall = if available { watts(now.wall) } else { "-- W".into() };
    let energy = format!("{wall}  ·  {} kWh", texts.culture.fixed(snapshot.kwh, 3));
    text_left_of(c, &energy, VALUE, theme.text, right, y - 1.0);

    y += 18.0;
    let track = Rect::new(PAD, y, width, 7.0);
    let high = (snapshot.peak_watts * 1.15).max(600.0) as f32;
    let light = theme.accent.blend(Color::WHITE, if theme.is_dark { 0.25 } else { 0.05 });
    bar(c, track, 3.5, bar_watts / high, faint(theme, 40, 26), Paint::Linear(track, 0.0, theme.accent, light));

    y += 16.0;
    let mut tiles = vec![("CPU", now.cpu), ("GPU", now.gpu), (texts.get("Widget_System"), now.overhead)];
    if now.monitors > 0.0 {
        tiles.push((texts.get("Widget_Display"), now.monitors));
    }
    let tile = (width - 6.0 * (tiles.len() - 1) as f32) / tiles.len() as f32;
    for (i, (label, value)) in tiles.into_iter().enumerate() {
        let rect = Rect::new(PAD + i as f32 * (tile + 6.0), y, tile, 44.0);
        tile_card(c, theme, rect, 9.0);
        c.text(&c.cut(label, NOTE, rect.w - 9.0), NOTE, theme.dim_text, rect.x + 8.0, rect.y + 5.0);
        let value = if i == 0 && now.cpu_missing { "-- W".into() } else { watts(value) };
        let is_long = c.measure(&value, TILE_VALUE).0 > rect.w - 10.0;
        let font = if is_long { Font::semibold(9.0) } else { TILE_VALUE };
        c.text(&value, font, theme.text, rect.x + 8.0, rect.y + 19.0);
    }

    let peak = texts.format("Widget_Peak", &[&watts(snapshot.peak_watts)]);
    let chart = chart_card(c, theme, area, y + 54.0, 10.0, (texts.get("Widget_PowerTrend"), &peak), NOTE);
    let history = &snapshot.history;
    let mut low = history.iter().copied().fold(f32::MAX, f32::min);
    let mut high = history.iter().copied().fold(f32::MIN, f32::max);
    // A steady draw would otherwise look like a mountain range.
    if high - low < 20.0 {
        low = (low - 10.0).max(0.0);
        high = low + 40.0;
    }
    parts::trend(c, chart, &parts::points(chart, history, low, high), theme.accent, 85, 1.7);
}
