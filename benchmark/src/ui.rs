//! `egui` styling, cards, and race-track visuals for HotCPU Benchmark.

use crate::i18n::{self, t, tf, upper, vis, wrapped};
use crate::hardware::Hardware;
use crate::result::{self, BenchmarkResult};
use crate::theme::theme;
use eframe::egui::{self, Color32, Margin, RichText, Rounding, Stroke, Vec2};
use std::time::{Duration, Instant};

/// Padding between the results sidebar's edges and its cards.
pub const SIDE_MARGIN: f32 = 16.0;

/// Size of `RichText::small()`.
pub const SMALL: f32 = 13.0;

/// The leaderboard keeps at most this many characters of a name.
const MAX_NAME_CHARS: usize = 40;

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
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(SMALL));
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
    style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(14.5));
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(22.0));
    ctx.set_style(style);

    // Same font as the HotCPU windows, then one with the characters of the chosen language;
    // the built-in fonts stay as fallback.
    let mut fonts = egui::FontDefinitions::default();
    let own = [Some(("segoeui.ttf", 0)), i18n::fallback_font(i18n::language())];
    let mut place = 0;
    for (file, index) in own.into_iter().flatten() {
        let Ok(bytes) = std::fs::read(i18n::fonts_dir().join(file)) else { continue };
        let mut data = egui::FontData::from_owned(bytes);
        data.index = index;
        fonts.font_data.insert(file.into(), data);
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(place, file.into());
        place += 1;
    }
    ctx.set_fonts(fonts);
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
            ui.label(RichText::new(vis(text)).size(13.0).strong().color(text_col));
        });
}

fn pill_width(ui: &egui::Ui, text: &str) -> f32 {
    text_width(ui, &vis(text), 13.0) + 24.0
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
                ui.label(RichText::new(vis(text)).size(13.0).strong().color(text_col));
            });
        });
}

/// Friendly results panel: big "Apollo Power" hero card first, hardware details second.
pub fn draw_result_card(ui: &mut egui::Ui, res: &BenchmarkResult) {
    card_frame().show(ui, |ui| i18n::column(ui, |ui| {
        let tier_shown = i18n::row(ui, |ui| {
            ui.label(
                RichText::new(vis(&upper("BenchWin_ApolloPower")))
                    .small()
                    .strong()
                    .color(theme().accent),
            );
            // A long tier name gets a line of its own.
            if pill_width(ui, res.power_tier()) <= ui.available_width() {
                ui.with_layout(i18n::row_end(), |ui| draw_pill(ui, res.power_tier(), theme().info));
                true
            } else {
                false
            }
        });
        if !tier_shown {
            draw_pill(ui, res.power_tier(), theme().info);
        }

        ui.add_space(6.0);
        let score = |ui: &mut egui::Ui| {
            ui.label(RichText::new(res.score_display()).strong().size(48.0).color(theme().accent));
        };
        let unit = |ui: &mut egui::Ui| {
            ui.label(RichText::new(vis(t("Bench_Apollo"))).strong().size(16.0).color(theme().text));
        };
        // Beside the score if its longest word fits there, otherwise below.
        let word = t("Bench_Apollo").split([' ', '-']).map(|w| text_width(ui, w, 16.0)).fold(0.0, f32::max);
        let beside = text_width(ui, &res.score_display(), 48.0) + word + 40.0 <= ui.available_width();
        if i18n::is_rtl() || !beside {
            score(ui);
            unit(ui);
        } else {
            ui.horizontal_wrapped(|ui| {
                score(ui);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.add_space(16.0);
                    unit(ui);
                });
            });
        }

        ui.add_space(6.0);
        ui.label(
            RichText::new(wrapped(ui, &res.power_summary(), 14.0))
                .size(14.0)
                .color(theme().muted),
        );
    }));

    ui.add_space(10.0);

    // Hardware & workload details card
    card_frame().show(ui, |ui| i18n::column(ui, |ui| {
        ui.label(
            RichText::new(vis(&upper("BenchWin_RunDetails")))
                .small()
                .strong()
                .color(theme().muted),
        );
        ui.add_space(6.0);
        detail_row(ui, "CPU", &res.cpu_name);
        detail_row(
            ui,
            t("BenchWin_Cores"),
            &format!("{}C / {}T", res.physical_cores, res.logical_processors),
        );
        detail_row(ui, t("Widget_Memory"), &format!("{:.1} GB", res.total_memory_mb as f64 / 1024.0));
        detail_row(ui, t("Bench_Duration"), &format!("{:.2}s", res.duration_secs));
        let rate_ms = if res.duration_secs > 0.01 {
            (res.samples as f64 / res.duration_secs) / 1_000_000.0
        } else {
            0.0
        };
        detail_row(
            ui,
            t("BenchWin_Throughput"),
            &tf(
                "BenchWin_Rate",
                &[&format!("{rate_ms:.1}"), &format!("{:.1}", res.samples as f64 / 1_000_000.0)],
            ),
        );
    }));
}

pub fn draw_running_card(ui: &mut egui::Ui, start_time: Option<Instant>, rays: u64) {
    card_frame().show(ui, |ui| i18n::column(ui, |ui| {
        i18n::row(ui, |ui| {
            ui.spinner();
            let title = wrapped(ui, t("BenchWin_RayTrace"), 15.0);
            ui.add(egui::Label::new(RichText::new(title).strong().size(15.0).color(theme().accent)).wrap(true));
        });
        ui.add_space(8.0);

        let total = result::BENCHMARK_DURATION_SECS as f32;
        let elapsed = start_time.map_or(0.0, |s| s.elapsed().as_secs_f32()).min(total);
        let frac = elapsed / total;

        i18n::row(ui, |ui| {
            ui.label(RichText::new(vis(t("BenchWin_Progress"))).small().color(theme().muted));
            ui.with_layout(i18n::row_end(), |ui| {
                ui.label(RichText::new(format!("{:.0}%", frac * 100.0)).small().strong().color(theme().text));
            });
        });
        draw_gradient_bar(ui, frac, 8.0);
        ui.add_space(8.0);

        let left = tf("BenchWin_SecondsLeft", &[&format!("{:.0}", total - elapsed)]);
        detail_row(ui, t("BenchWin_Elapsed"), &format!("{elapsed:.1}s / {total:.0}s ({left})"));
        detail_row(ui, t("BenchWin_RaysTraced"), &format!("{:.1}M", rays as f64 / 1_000_000.0));
    }));
}

pub fn draw_idle_card(ui: &mut egui::Ui, cpu_name: &str, logical_threads: usize) {
    card_frame().show(ui, |ui| i18n::column(ui, |ui| {
        ui.label(
            RichText::new(vis(&upper("BenchWin_ApolloPower")))
                .small()
                .strong()
                .color(theme().accent),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(vis(t("BenchWin_ReadyTitle")))
                .strong()
                .size(16.0)
                .color(theme().text),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(wrapped(
                ui,
                &tf("BenchWin_Idle", &[&result::BENCHMARK_DURATION_SECS.to_string()]),
                12.5,
            ))
            .size(12.5)
            .color(theme().muted),
        );

        ui.add_space(10.0);
        detail_row(ui, t("BenchWin_Processor"), cpu_name);
        detail_row(ui, t("BenchWin_Threads"), &logical_threads.to_string());
        detail_row(ui, t("Bench_Duration"), &format!("{}s", result::BENCHMARK_DURATION_SECS));

        ui.add_space(10.0);
        ui.label(RichText::new(vis(t("BenchWin_Scale"))).small().strong().color(theme().text));
        for (score, meaning) in [
            (i18n::whole_number(25_000), t("BenchWin_ScaleModern")),
            (i18n::whole_number(150_000) + "+", t("BenchWin_ScaleExtreme")),
        ] {
            let line = format!("•  {score}{} = {meaning}", i18n::LRM);
            ui.label(RichText::new(wrapped(ui, &line, SMALL)).small().color(theme().muted));
        }
    }));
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
            draw_pill(ui, &format!("⚡ {}", tf("BenchWin_RaysPerSec", &[&format!("{rate:.1}")])), theme().accent);
        } else {
            draw_pill(ui, t("BenchWin_RayTrace"), theme().info);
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
    i18n::row(ui, |ui| {
        ui.label(RichText::new(vis(label)).size(13.5).color(theme().muted));
        ui.with_layout(i18n::row_end(), |ui| {
            // Long values (CPU names) are cut with "…" and shown in full on hover.
            ui.add(
                egui::Label::new(RichText::new(vis(value)).size(13.5).strong().color(theme().text))
                    .truncate(true),
            );
        });
    });
}

/// The username, as a text field over the full width.
pub fn name_field(ui: &mut egui::Ui, name: &mut String) -> egui::Response {
    let rtl = i18n::is_rtl();
    let hint = vis(t("BenchWin_NameHint"));
    let mut edit = egui::TextEdit::singleline(name)
        .desired_width(ui.available_width())
        .margin(egui::vec2(10.0, 7.0))
        .char_limit(MAX_NAME_CHARS);
    edit = if rtl {
        edit.horizontal_align(egui::Align::Max)
    } else {
        edit.hint_text(RichText::new(&hint).color(theme().muted))
    };
    let field = ui.add(edit);
    // egui always starts its hint on the left.
    if rtl && name.is_empty() {
        ui.painter().text(
            field.rect.right_center() - egui::vec2(10.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            hint,
            egui::TextStyle::Body.resolve(ui.style()),
            theme().muted,
        );
    }
    field
}

pub enum StageButton {
    Run,
    Upload,
}

/// The large buttons under the picture. A result that can be uploaded has the upload as the
/// main button and the next run beside it.
pub fn draw_stage_buttons(ui: &mut egui::Ui, run: &str, upload: Option<&str>, enabled: bool) -> Option<StageButton> {
    const GAP: f32 = 12.0;
    let button = |ui: &mut egui::Ui, text: &str, main: bool, width: f32| {
        let color = if main { theme().on_accent() } else { theme().text };
        let mut button = egui::Button::new(RichText::new(vis(text)).size(17.0).strong().color(color))
            .rounding(Rounding::same(5.0))
            .min_size(Vec2::new(width, 44.0));
        if main {
            button = button.fill(theme().accent).stroke(Stroke::NONE);
        }
        ui.add_enabled(enabled, button).clicked()
    };
    let width = |ui: &egui::Ui, text: &str| (text_width(ui, &vis(text), 17.0) + 32.0).max(220.0);

    let run_w = width(ui, run);
    let upload_w = upload.map(|text| width(ui, text));
    let total = run_w + upload_w.map_or(0.0, |w| w + GAP);
    let mut clicked = None;
    i18n::row(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(((ui.available_width() - total) * 0.5).max(0.0));
        if let (Some(text), Some(w)) = (upload, upload_w) {
            if button(ui, text, true, w) {
                clicked = Some(StageButton::Upload);
            }
            ui.add_space(GAP);
        }
        if button(ui, run, upload.is_none(), run_w) {
            clicked = Some(StageButton::Run);
        }
    });
    clicked
}

/// Shows everything an upload publishes, on top of the window, with the name to publish it
/// under and a box to leave the hardware details out. Returns `Some(true)` to publish and `Some(false)` to go back.
pub fn draw_upload_confirmation(
    ctx: &egui::Context,
    name: &mut String,
    hardware: Option<&Hardware>,
    share: &mut bool,
) -> Option<bool> {
    // Darkens the window and keeps clicks away from it.
    egui::Area::new(egui::Id::new("upload_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            let screen = ctx.screen_rect();
            ui.allocate_response(screen.size(), egui::Sense::click_and_drag());
            ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
        });

    let mut answer = None;
    egui::Area::new(egui::Id::new("upload_confirmation"))
        // A text field in a `Tooltip` area cannot be typed in.
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            card_frame().inner_margin(Margin::symmetric(24.0, 20.0)).show(ui, |ui| {
                ui.set_width(480.0);
                i18n::column(ui, |ui| {
                    let line = |ui: &mut egui::Ui, text: &str, size: f32, color: Color32| {
                        ui.label(RichText::new(wrapped(ui, text, size)).size(size).color(color));
                    };
                    line(ui, t("Bench_Publish"), 18.0, theme().text);
                    ui.add_space(4.0);
                    // The marks keep values like "96 GB" in that order in right-to-left languages.
                    let pair = |label: &str, value: &str| format!("{}: {}{value}{}", t(label), i18n::LRM, i18n::LRM);
                    line(ui, t("BenchWin_Username"), 14.0, theme().text);
                    let field = name_field(ui, name);
                    let has_name = !name.trim().is_empty();
                    if !has_name {
                        // Ready to type, whatever was clicked before.
                        field.request_focus();
                        line(ui, t("BenchWin_NameRequired"), SMALL, theme().warning);
                    }
                    line(ui, t("Bench_AlwaysSent"), SMALL, theme().muted);

                    if let Some(hardware) = hardware {
                        ui.add_space(8.0);
                        i18n::row(ui, |ui| {
                            ui.checkbox(share, "");
                            let text = RichText::new(vis(t("Bench_ShareHardware"))).size(15.0).strong().color(theme().text);
                            if ui.add(egui::Label::new(text).sense(egui::Sense::click())).clicked() {
                                *share = !*share;
                            }
                        });
                        let color = if *share { theme().text } else { theme().muted };
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for (label, value) in hardware.rows() {
                            line(ui, &pair(label, value), 14.0, color);
                        }
                        line(ui, t("Bench_HardwareNote"), SMALL, theme().muted);
                    }

                    ui.add_space(14.0);
                    i18n::row(ui, |ui| {
                        let publish = egui::Button::new(
                            RichText::new(vis(t("Bench_PublishButton"))).size(15.0).strong().color(theme().on_accent()),
                        )
                        .fill(theme().accent)
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::new(150.0, 38.0));
                        if ui.add_enabled(has_name, publish).clicked() {
                            answer = Some(true);
                        }
                        let cancel = egui::Button::new(RichText::new(vis(t("Common_Cancel"))).size(15.0)).min_size(Vec2::new(110.0, 38.0));
                        if ui.add(cancel).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            answer = Some(false);
                        }
                    });
                });
            });
        });
    answer
}

fn text_width(ui: &egui::Ui, text: &str, size: f32) -> f32 {
    ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::proportional(size), Color32::WHITE).size().x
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
    let age = info.started_at.elapsed().as_secs_f32();
    // Subtle spring entrance pop-in (0.28s)
    let pop = (age / 0.28).clamp(0.0, 1.0);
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
                            upper("BenchWin_Leader")
                        } else if info.rank <= 3 {
                            upper("BenchWin_Podium")
                        } else if info.updated {
                            upper("BenchWin_ScoreUpdated")
                        } else {
                            upper("BenchWin_ScorePublished")
                        };
                        ui.horizontal(|ui| {
                            let width = text_width(ui, &vis(&badge), 13.0) + 20.0;
                            ui.add_space((ui.available_width() - width) * 0.5);
                            draw_pill(ui, &badge, theme().good);
                        });

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(vis(&tf("BenchWin_Rank", &[&info.rank.to_string()]).to_uppercase()))
                                .strong()
                                .size(50.0)
                                .color(theme().accent),
                        );

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(wrapped(
                                ui,
                                &format!(
                                    "{} · {}",
                                    info.display_name,
                                    tf(
                                        "BenchWin_BestLast",
                                        &[
                                            &format!("{} Apollo", result::format_score_number(info.best_score)),
                                            &result::format_score_number(info.last_score),
                                        ],
                                    )
                                ),
                                16.0,
                            ))
                            .size(16.0)
                            .strong()
                            .color(theme().text),
                        );

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(wrapped(
                                ui,
                                &tf("BenchWin_Live", &["hotcpu.github.rocks/leaderboard"]),
                                13.5,
                            ))
                                .size(13.5)
                                .color(theme().muted),
                        );

                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            let view = vis(t("BenchWin_ViewLeaderboard"));
                            let close = vis(t("BenchWin_Close"));
                            let gap = 10.0;
                            let space = ui.available_width() - gap - 2.0 * ui.spacing().item_spacing.x;
                            // 175 each; a longer text takes its room from the other button.
                            let view_w = (text_width(ui, &view, 15.0) + 32.0).max(175.0);
                            let close_w = (text_width(ui, &close, 15.0) + 32.0).max(175.0_f32.min(space - view_w));
                            ui.add_space(((space - view_w - close_w) * 0.5).max(0.0));
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(view)
                                            .size(15.0)
                                            .strong()
                                            .color(theme().on_accent()),
                                    )
                                    .fill(theme().accent)
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(4.0))
                                    .min_size(Vec2::new(view_w, 38.0)),
                                )
                                .clicked()
                            {
                                ctx.open_url(egui::OpenUrl::new_tab(&info.leaderboard_url));
                            }
                            ui.add_space(gap);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(close).size(15.0).strong())
                                        .rounding(Rounding::same(4.0))
                                        .min_size(Vec2::new(close_w, 38.0)),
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
