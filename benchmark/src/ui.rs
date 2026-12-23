//! `egui` styling, cards, and race-track visuals for HotCPU Benchmark.

use crate::result::{self, BenchmarkResult};
use crate::theme::theme;
use eframe::egui::{self, Color32, Margin, RichText, Rounding, Stroke, Vec2};
use std::time::{Duration, Instant};

/// Padding between the results sidebar's edges and its cards.
pub const SIDE_MARGIN: f32 = 16.0;

/// Applies the active HotCPU theme to `egui`.
pub fn configure_theme(ctx: &egui::Context) {
    let t = theme();
    let mut visuals = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    visuals.window_fill = t.background;
    visuals.panel_fill = t.background;
    visuals.extreme_bg_color = t.track;
    visuals.faint_bg_color = t.panel;
    visuals.override_text_color = Some(t.text);
    visuals.selection.bg_fill = lerp_color(t.track, t.accent, 0.3);
    visuals.selection.stroke = Stroke::new(1.0_f32, t.accent);

    let states = [
        (&mut visuals.widgets.noninteractive, 0.0, t.border),
        (&mut visuals.widgets.inactive, 0.05, t.border),
        (&mut visuals.widgets.hovered, 0.12, t.accent),
        (&mut visuals.widgets.active, 0.2, t.accent),
    ];
    for (widget, lift, border) in states {
        widget.bg_fill = lerp_color(t.card, t.text, lift);
        widget.weak_bg_fill = widget.bg_fill;
        widget.bg_stroke = Stroke::new(1.0_f32, border);
        widget.rounding = Rounding::same(4.0);
        widget.fg_stroke = Stroke::new(1.0_f32, t.text);
    }

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(10.0, 9.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
    style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(14.5));
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(22.0));
    ctx.set_style(style);

    // Same font as the HotCPU windows; the built-in fonts stay as fallback.
    if let Some(data) = segoe_ui() {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("segoe".into(), egui::FontData::from_static(data));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoe".into());
        ctx.set_fonts(fonts);
    }
}

fn segoe_ui() -> Option<&'static [u8]> {
    static DATA: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        let windows = std::env::var_os("SystemRoot")?;
        std::fs::read(std::path::Path::new(&windows).join("Fonts").join("segoeui.ttf")).ok()
    })
    .as_deref()
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(theme().card)
        .stroke(Stroke::new(1.0_f32, theme().border))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::same(16.0))
}

pub fn draw_pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    let fill = lerp_color(theme().panel, color, 0.14);
    let border = lerp_color(theme().panel, color, 0.55);
    let text_col = theme().text;
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(4.0))
        .inner_margin(Margin::symmetric(10.0, 4.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(13.0).strong().color(text_col));
        });
}

/// High-contrast status badge with a crisp painted indicator dot (avoids missing Unicode glyphs).
pub fn draw_status_pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    let fill = lerp_color(theme().panel, color, 0.14);
    let border = lerp_color(theme().panel, color, 0.55);
    let text_col = theme().text;
    egui::Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(4.0))
        .inner_margin(Margin::symmetric(10.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.6, color);
                ui.label(RichText::new(text).size(13.0).strong().color(text_col));
            });
        });
}

/// Friendly results panel: big "Apollo Power" hero card first, hardware details second.
pub fn draw_result_card(ui: &mut egui::Ui, res: &BenchmarkResult) {
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("APOLLO POWER")
                    .small()
                    .strong()
                    .color(theme().accent),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                draw_pill(ui, res.power_tier(), theme().info);
            });
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(res.score_display())
                    .strong()
                    .size(48.0)
                    .color(theme().accent),
            );
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(16.0);
                ui.label(
                    RichText::new("Apollo Moon Computers")
                        .strong()
                        .size(16.0)
                        .color(theme().text),
                );
            });
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new(res.power_summary())
                .size(14.0)
                .color(theme().muted),
        );

        ui.add_space(12.0);
        draw_power_bars(ui, res.score);
    });

    ui.add_space(10.0);

    // Hardware & workload details card
    card_frame().show(ui, |ui| {
        ui.label(
            RichText::new("RUN DETAILS")
                .small()
                .strong()
                .color(theme().muted),
        );
        ui.add_space(6.0);
        detail_row(ui, "CPU", &res.cpu_name);
        detail_row(
            ui,
            "Cores",
            &format!("{}C / {}T", res.physical_cores, res.logical_processors),
        );
        detail_row(ui, "Memory", &format!("{:.1} GB", res.total_memory_mb as f64 / 1024.0));
        detail_row(ui, "Duration", &format!("{:.2}s timed", res.duration_secs));
        let rate_ms = if res.duration_secs > 0.01 {
            (res.samples as f64 / res.duration_secs) / 1_000_000.0
        } else {
            0.0
        };
        detail_row(
            ui,
            "Throughput",
            &format!("{:.1}M samples/s ({:.1}M total)", rate_ms, res.samples as f64 / 1_000_000.0),
        );
    });
}

pub fn draw_running_card(ui: &mut egui::Ui, start_time: Option<Instant>, rays: u64) {
    card_frame().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                RichText::new("3D Ray-Trace (Multi-Core)")
                    .strong()
                    .size(15.0)
                    .color(theme().accent),
            );
        });
        ui.add_space(8.0);

        let total = result::BENCHMARK_DURATION_SECS as f32;
        let elapsed = start_time.map_or(0.0, |s| s.elapsed().as_secs_f32()).min(total);
        let frac = elapsed / total;

        ui.horizontal(|ui| {
            ui.label(RichText::new("Progress").small().color(theme().muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{:.0}%", frac * 100.0)).small().strong().color(theme().text));
            });
        });
        draw_gradient_bar(ui, frac, 8.0);
        ui.add_space(8.0);

        detail_row(ui, "Elapsed", &format!("{elapsed:.1}s / {total:.0}s ({:.0}s left)", total - elapsed));
        detail_row(ui, "Rays traced", &format!("{:.1}M", rays as f64 / 1_000_000.0));
    });
}

pub fn draw_idle_card(ui: &mut egui::Ui, cpu_name: &str, logical_threads: usize) {
    card_frame().show(ui, |ui| {
        ui.label(
            RichText::new("APOLLO POWER")
                .small()
                .strong()
                .color(theme().accent),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Ready to Benchmark")
                .strong()
                .size(16.0)
                .color(theme().text),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!(
                "Runs a {}-second 3D ray-trace on every CPU thread and scores your CPU in Apollo Moon Computers (1969 AGC).",
                result::BENCHMARK_DURATION_SECS
            ))
            .size(12.5)
            .color(theme().muted),
        );

        ui.add_space(10.0);
        detail_row(ui, "Processor", cpu_name);
        detail_row(ui, "Threads", &format!("{logical_threads} logical threads"));
        detail_row(ui, "Duration", &format!("{} seconds", result::BENCHMARK_DURATION_SECS));

        ui.add_space(10.0);
        ui.label(RichText::new("Reference Scale").small().strong().color(theme().text));
        ui.label(RichText::new("•  1k   = 1,000 Apollo Moon Computers").small().color(theme().muted));
        ui.label(RichText::new("•  25k  = Modern desktop CPU").small().color(theme().muted));
        ui.label(RichText::new("•  150k+ = Extreme multi-core workstation").small().color(theme().muted));
    });
}

/// Sleek glowing race track showing elapsed progress, ember-to-amber fill, and live timer.
pub fn draw_race_track(
    ui: &mut egui::Ui,
    progress: f32,
    racer_texture: Option<&egui::TextureHandle>,
    elapsed: Option<Duration>,
    live_rate_ms: Option<f64>,
) {
    let clamped = progress.clamp(0.0, 1.0);

    ui.horizontal(|ui| {
        if let Some(rate) = live_rate_ms {
            draw_pill(ui, &format!("⚡ {:.1}M rays/s", rate), theme().accent);
        } else {
            draw_pill(ui, "Multi-Threaded Ray Trace", theme().info);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let secs = elapsed.map(|d| d.as_secs_f64()).unwrap_or(0.0);
            ui.label(
                RichText::new(format!(
                    "{:.1}s / {}s  ({:.0}%)",
                    secs.min(result::BENCHMARK_DURATION_SECS as f64),
                    result::BENCHMARK_DURATION_SECS,
                    clamped * 100.0
                ))
                .monospace()
                .strong()
                .size(15.0)
                .color(if elapsed.is_some() { theme().accent } else { theme().muted }),
            );
        });
    });

    ui.add_space(4.0);

    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), egui::Sense::hover());
    let painter = ui.painter();

    let track_h = 10.0_f32;
    let track_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 4.0, rect.center().y - track_h * 0.5),
        egui::pos2(rect.right() - 18.0, rect.center().y + track_h * 0.5),
    );

    // Track background
    painter.rect_filled(track_rect, 3.0, theme().track);
    painter.rect_stroke(track_rect, 3.0, Stroke::new(1.0_f32, theme().border));

    // Filled glowing progress bar (segmented gradient)
    let fill_w = track_rect.width() * clamped;
    if fill_w > 2.0 {
        let steps = 20;
        let seg_w = fill_w / steps as f32;
        for i in 0..steps {
            let t = i as f32 / (steps - 1).max(1) as f32;
            let col = lerp_color(theme().hot, theme().accent, t);
            let seg = egui::Rect::from_min_max(
                egui::pos2(track_rect.left() + i as f32 * seg_w, track_rect.top()),
                egui::pos2((track_rect.left() + (i + 1) as f32 * seg_w + 0.5).min(track_rect.left() + fill_w), track_rect.bottom()),
            );
            let rounding = if i == 0 || i == steps - 1 { 3.0 } else { 0.0 };
            painter.rect_filled(seg, rounding, col);
        }
    }

    // Finish marker
    let finish_x = track_rect.right();
    painter.line_segment(
        [
            egui::pos2(finish_x, track_rect.top() - 4.0),
            egui::pos2(finish_x, track_rect.bottom() + 4.0),
        ],
        Stroke::new(3.0_f32, if clamped >= 0.999 { theme().good } else { theme().text }),
    );

    // Racer icon
    let current_x = track_rect.left() + fill_w;

    if let Some(texture) = racer_texture {
        let icon_size = 24.0;
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(current_x, track_rect.center().y),
            Vec2::splat(icon_size),
        );
        painter.image(
            texture.id(),
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        painter.circle_filled(egui::pos2(current_x, track_rect.center().y), 6.0, theme().accent);
    }
}

fn draw_gradient_bar(ui: &mut egui::Ui, frac: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::hover());
    let painter = ui.painter();
    let r = 3.0_f32;
    painter.rect_filled(rect, r, theme().track);
    let fill_w = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.01 { height } else { 0.0 });
    if fill_w > 1.0 {
        let fill = egui::Rect::from_min_size(rect.min, Vec2::new(fill_w, height));
        painter.rect_filled(fill, r, lerp_color(theme().hot, theme().accent, frac));
    }
}

fn detail_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.5).color(theme().muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Long values (CPU names) are cut with "…" and shown in full on hover.
            ui.add(
                egui::Label::new(RichText::new(value).size(13.5).strong().color(theme().text))
                    .truncate(true),
            );
        });
    });
}

fn draw_power_bars(ui: &mut egui::Ui, score: f64) {
    let max_visual = score.max(1.0);

    ui.label(RichText::new("Comparison vs 1,000 Apollo Computers").small().color(theme().muted));
    ui.add_space(4.0);

    let rows = [
        ("Apollo", "1k".to_owned(), 1.0, theme().muted, theme().muted, theme().good),
        (
            "You",
            format!("{}k", result::format_score_number(score)),
            score,
            theme().text,
            theme().accent,
            theme().accent,
        ),
    ];

    // Size the bars from the real text widths so both rows line up and never outgrow the card.
    let font = egui::TextStyle::Small.resolve(ui.style());
    let text_w = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), theme().text)
            .size()
            .x
    };
    let label_w = rows.iter().map(|r| text_w(r.0)).fold(0.0, f32::max);
    let value_w = rows.iter().map(|r| text_w(&r.1)).fold(0.0, f32::max);
    let gap = 10.0_f32;
    let bar_h = 12.0_f32;
    let bar_w = (ui.available_width() - label_w - value_w - 2.0 * gap).max(40.0);

    for (label, value, amount, label_col, value_col, bar_col) in rows {
        let (row, _) = ui.allocate_exact_size(
            Vec2::new(label_w + value_w + 2.0 * gap + bar_w, 18.0),
            egui::Sense::hover(),
        );
        let bar = egui::Rect::from_min_size(
            egui::pos2(row.left() + label_w + gap, row.center().y - bar_h * 0.5),
            Vec2::new(bar_w, bar_h),
        );
        let frac = (amount / max_visual).clamp(0.0, 1.0) as f32;
        let fill = Vec2::new((bar_w * frac).max(5.0), bar_h);
        let painter = ui.painter();
        painter.text(row.left_center(), egui::Align2::LEFT_CENTER, label, font.clone(), label_col);
        painter.rect_filled(bar, 2.0, theme().track);
        painter.rect_filled(egui::Rect::from_min_size(bar.min, fill), 2.0, bar_col);
        painter.text(
            egui::pos2(bar.right() + gap, row.center().y),
            egui::Align2::LEFT_CENTER,
            value,
            font.clone(),
            value_col,
        );
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

// --- Party Confetti Celebration System -------------------------------------

#[derive(Clone)]
pub struct CelebrationInfo {
    pub rank: u64,
    pub best_score: f64,
    pub last_score: f64,
    pub display_name: String,
    pub updated: bool,
    pub leaderboard_url: String,
    pub started_at: Instant,
}

struct ConfettiPiece {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    w: f32,
    h: f32,
    angle: f32,
    spin: f32,
    flutter_phase: f32,
    color: Color32,
    life: f32,
    max_life: f32,
}

pub struct ConfettiSystem {
    pieces: Vec<ConfettiPiece>,
    last_tick: Instant,
}

impl ConfettiSystem {
    pub fn new() -> Self {
        Self {
            pieces: Vec::new(),
            last_tick: Instant::now(),
        }
    }

    pub fn is_active(&self) -> bool {
        !self.pieces.is_empty()
    }

    /// Fires twin party-popper bursts from left & right plus a top shower.
    pub fn burst(&mut self, viewport: egui::Rect) {
        use rand::Rng;
        let mut rng = rand::rng();
        let palette = [
            theme().accent,
            theme().hot,
            theme().info,
            theme().good,
            Color32::from_rgb(244, 114, 182), // party pink
            Color32::from_rgb(167, 139, 250), // violet
            Color32::from_rgb(253, 224, 71),  // bright gold
            Color32::WHITE,
        ];

        self.pieces.clear();
        self.last_tick = Instant::now();

        let w = viewport.width().max(640.0);
        let h = viewport.height().max(480.0);

        // 150 colorful tumbling confetti ribbons
        for i in 0..150 {
            let (x, y, vx, vy) = match i % 3 {
                0 => {
                    // Left party cannon shooting up & right
                    (
                        viewport.left() + 24.0,
                        viewport.bottom() - 40.0,
                        rng.random_range(160.0..520.0),
                        rng.random_range(-780.0..-420.0),
                    )
                }
                1 => {
                    // Right party cannon shooting up & left
                    (
                        viewport.right() - 24.0,
                        viewport.bottom() - 40.0,
                        rng.random_range(-520.0..-160.0),
                        rng.random_range(-780.0..-420.0),
                    )
                }
                _ => {
                    // Top festive shower across the window
                    (
                        viewport.left() + rng.random_range(0.0..w),
                        viewport.top() - rng.random_range(10.0..180.0),
                        rng.random_range(-90.0..90.0),
                        rng.random_range(90.0..260.0),
                    )
                }
            };

            let max_life = rng.random_range(3.2..5.0);
            self.pieces.push(ConfettiPiece {
                x,
                y,
                vx,
                vy,
                w: rng.random_range(6.0..11.0),
                h: rng.random_range(4.0..7.0),
                angle: rng.random_range(0.0..std::f32::consts::TAU),
                spin: rng.random_range(-9.0..9.0),
                flutter_phase: rng.random_range(0.0..std::f32::consts::TAU),
                color: palette[rng.random_range(0..palette.len())],
                life: 0.0,
                max_life,
            });
        }
        let _ = h;
    }

    pub fn update_and_paint(&mut self, ctx: &egui::Context) {
        if self.pieces.is_empty() {
            return;
        }

        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;

        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("confetti_layer"),
        ));

        let gravity = 520.0_f32;
        self.pieces.retain_mut(|p| {
            p.life += dt;
            if p.life >= p.max_life || p.y > screen.bottom() + 40.0 {
                return false;
            }

            // Air drag + gentle flutter sway
            p.vx *= 1.0 - (0.65 * dt).min(0.2);
            p.vy += gravity * dt;
            p.vy = p.vy.min(460.0);
            p.x += (p.vx + (p.life * 6.0 + p.flutter_phase).sin() * 28.0) * dt;
            p.y += p.vy * dt;
            p.angle += p.spin * dt;

            let fade = if p.life > p.max_life - 0.8 {
                ((p.max_life - p.life) / 0.8).clamp(0.0, 1.0)
            } else {
                1.0
            };

            let col = Color32::from_rgba_unmultiplied(
                p.color.r(),
                p.color.g(),
                p.color.b(),
                (255.0 * fade) as u8,
            );

            // 3D tumbling ribbon projection via rotated quad
            let flip = (p.life * 10.0 + p.flutter_phase).cos().abs().max(0.25);
            let hw = p.w * 0.5;
            let hh = p.h * 0.5 * flip;
            let (s, c) = p.angle.sin_cos();
            let rot = |dx: f32, dy: f32| egui::pos2(p.x + dx * c - dy * s, p.y + dx * s + dy * c);

            let quad = vec![rot(-hw, -hh), rot(hw, -hh), rot(hw, hh), rot(-hw, hh)];
            painter.add(egui::Shape::convex_polygon(quad, col, Stroke::NONE));
            true
        });

        if !self.pieces.is_empty() {
            ctx.request_repaint();
        }
    }
}

/// Draws the celebratory rank banner overlay after a successful upload.
/// Returns `true` if the user clicked Close / dismissed it.
pub fn draw_celebration_overlay(ctx: &egui::Context, info: &CelebrationInfo) -> bool {
    let mut dismissed = false;
    let t = info.started_at.elapsed().as_secs_f32();
    // Subtle spring entrance pop-in (0.28s)
    let pop = (t / 0.28).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - pop).powi(3);

    egui::Area::new(egui::Id::new("celebration_rank_overlay"))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, (1.0 - ease) * 24.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(theme().card)
                .stroke(Stroke::new(2.0_f32, theme().accent))
                .rounding(Rounding::same(8.0))
                .shadow(egui::epaint::Shadow {
                    extrusion: 24.0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 185),
                })
                .inner_margin(Margin::symmetric(28.0, 22.0))
                .show(ui, |ui| {
                    ui.set_width(430.0);
                    ui.vertical_centered(|ui| {
                        let badge = if info.rank == 1 {
                            "NEW #1 LEADER!"
                        } else if info.rank <= 3 {
                            "PODIUM FINISH!"
                        } else if info.updated {
                            "SCORE UPDATED!"
                        } else {
                            "SCORE PUBLISHED!"
                        };
                        ui.horizontal(|ui| {
                            ui.add_space(130.0);
                            draw_pill(ui, badge, theme().good);
                        });

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(format!("RANK #{}", info.rank))
                                .strong()
                                .size(50.0)
                                .color(theme().accent),
                        );

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "{} · Best {:.1}k Apollo  (Last {:.1}k)",
                                info.display_name, info.best_score, info.last_score
                            ))
                            .size(16.0)
                            .strong()
                            .color(theme().text),
                        );

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Your benchmark is now live on hotcpu.github.rocks/leaderboard")
                                .size(13.5)
                                .color(theme().muted),
                        );

                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            ui.add_space(34.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("View Leaderboard")
                                            .size(15.0)
                                            .strong()
                                            .color(theme().on_accent()),
                                    )
                                    .fill(theme().accent)
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(4.0))
                                    .min_size(Vec2::new(175.0, 38.0)),
                                )
                                .clicked()
                            {
                                ctx.open_url(egui::OpenUrl::new_tab(&info.leaderboard_url));
                            }
                            ui.add_space(10.0);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Close").size(15.0).strong())
                                        .rounding(Rounding::same(4.0))
                                        .min_size(Vec2::new(175.0, 38.0)),
                                )
                                .clicked()
                            {
                                dismissed = true;
                            }
                        });
                    });
                });
        });

    if pop < 1.0 {
        ctx.request_repaint();
    }
    dismissed
}
