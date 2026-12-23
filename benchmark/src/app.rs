//! Interactive `eframe::App` state machine for the HotCPU Benchmark GUI.
//! Features progressive path-trace accumulation so the 3D showcase refines to
//! studio-grade clarity throughout the 15-second race.

use crate::config::Config;
use crate::renderer::{render, RenderMessage};
use crate::result::{self, BenchmarkResult, SubScores};
use crate::scene::Scene;
use crate::ui;
use crate::upload::{upload_result, UploadOutcome};
use crate::workloads::BenchmarkStage;
use eframe::egui::{self, Color32, Margin, RichText, Rounding, Stroke};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// The leaderboard keeps at most this many characters of a name.
const MAX_NAME_CHARS: usize = 40;

pub fn optional_name(name: &str) -> Option<String> {
    let t = name.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

pub struct HotCpuApp {
    cfg: Config,
    theme_configured: bool,
    cpu_hint: String,
    logical_threads: usize,
    is_running: bool,
    rx: Option<Receiver<RenderMessage>>,
    upload_rx: Option<Receiver<UploadOutcome>>,
    pixels_processed: u64,
    frames_completed: u32,
    active_stage: BenchmarkStage,
    stage_started_at: Option<Instant>,
    stage_fraction: f32,
    stage_ops: u64,
    completed_scores: [Option<f64>; 4],
    image_texture: Option<egui::TextureHandle>,
    racer_texture: Option<egui::TextureHandle>,
    displayed_image: egui::ColorImage,
    start_time: Option<Instant>,
    started_at_utc: Option<String>,
    final_duration: Option<Duration>,
    last_result: Option<BenchmarkResult>,
    status_message: String,
    auto_started: bool,
    display_name_edit: String,
    confetti: ui::ConfettiSystem,
    celebration: Option<ui::CelebrationInfo>,
}

impl HotCpuApp {
    pub fn new(cfg: Config) -> Self {
        // HotCPU passes the name from its settings; otherwise reuse the last uploaded one.
        let display_name_edit = optional_name(&cfg.display_name)
            .or_else(result::load_saved_name)
            .unwrap_or_default();
        let (cpu_hint, logical_threads) = {
            let mut sys = sysinfo::System::new();
            sys.refresh_cpu();
            let count = sys.cpus().len().max(1);
            let name = sys
                .cpus()
                .first()
                .map(|c| c.brand().trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Unknown CPU".into());
            (name, count)
        };

        Self {
            cfg,
            theme_configured: false,
            cpu_hint: cpu_hint.clone(),
            logical_threads,
            is_running: false,
            rx: None,
            upload_rx: None,
            pixels_processed: 0,
            frames_completed: 0,
            active_stage: BenchmarkStage::RayTrace,
            stage_started_at: None,
            stage_fraction: 0.0,
            stage_ops: 0,
            completed_scores: [None; 4],
            image_texture: None,
            racer_texture: None,
            displayed_image: egui::ColorImage::new(
                [result::IMAGE_WIDTH as usize, result::IMAGE_HEIGHT as usize],
                ui::BG_CANVAS,
            ),
            start_time: None,
            started_at_utc: None,
            final_duration: None,
            last_result: None,
            status_message: format!("Ready · {cpu_hint}"),
            auto_started: false,
            display_name_edit,
            confetti: ui::ConfettiSystem::new(),
            celebration: None,
        }
    }

    fn is_upload_busy(&self) -> bool {
        self.upload_rx.is_some()
    }

    fn start_race(&mut self, ctx: &egui::Context) {
        if self.is_running {
            return;
        }

        self.is_running = true;
        self.celebration = None;
        self.final_duration = None;
        self.last_result = None;
        self.start_time = Some(Instant::now());
        self.started_at_utc = Some(result::utc_now_rfc3339());
        self.pixels_processed = 0;
        self.frames_completed = 0;
        self.active_stage = BenchmarkStage::RayTrace;
        self.stage_started_at = Some(Instant::now());
        self.stage_fraction = 0.0;
        self.stage_ops = 0;
        self.completed_scores = [None; 4];
        self.status_message = format!(
            "Running 4-stage CPU suite ({}s) across {} threads…",
            result::BENCHMARK_DURATION_SECS,
            self.logical_threads
        );

        self.displayed_image = egui::ColorImage::new(
            [result::IMAGE_WIDTH as usize, result::IMAGE_HEIGHT as usize],
            Color32::from_rgb(10, 13, 20),
        );
        self.update_render_texture(ctx);

        let (tx, rx): (Sender<RenderMessage>, Receiver<RenderMessage>) = channel();
        self.rx = Some(rx);
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let scene = Scene::random_scene();
            render(tx, &scene);
            ctx_clone.request_repaint();
        });
    }

    fn update_render_texture(&mut self, ctx: &egui::Context) {
        if let Some(tex) = &mut self.image_texture {
            tex.set(self.displayed_image.clone(), egui::TextureOptions::LINEAR);
        } else {
            self.image_texture = Some(ctx.load_texture(
                "render_result",
                self.displayed_image.clone(),
                egui::TextureOptions::LINEAR,
            ));
        }
    }

    fn ensure_racer_texture(&mut self, ctx: &egui::Context) {
        if self.racer_texture.is_some() {
            return;
        }
        let icon_data = include_bytes!("../../Images/AppIcon.ico");
        if let Ok(image) = image::load_from_memory(icon_data) {
            let size = [image.width() as usize, image.height() as usize];
            let image_buffer = image.to_rgba8();
            let pixels = image_buffer.as_flat_samples();
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_slice());
            self.racer_texture = Some(ctx.load_texture(
                "racer_icon",
                color_image,
                egui::TextureOptions::LINEAR,
            ));
        }
    }

    fn finish_run(
        &mut self,
        ctx: &egui::Context,
        duration: Duration,
        pixels_rendered: u64,
        samples_rendered: u64,
        sub_scores: SubScores,
    ) {
        self.is_running = false;
        self.rx = None;
        self.final_duration = Some(duration);
        self.pixels_processed = pixels_rendered;

        let started = self
            .started_at_utc
            .clone()
            .unwrap_or_else(result::utc_now_rfc3339);
        let display = optional_name(&self.display_name_edit);
        let mut res = BenchmarkResult::from_suite_run(
            duration,
            pixels_rendered,
            samples_rendered,
            Some(sub_scores),
            display,
            &self.cfg.app_version,
            started,
        );
        if let Some(mid) = &self.cfg.machine_id {
            res.machine_id_hash = mid.clone();
        }

        match res.save_to_file(&self.cfg.output_path) {
            Ok(()) => {
                self.status_message = format!(
                    "Finished · {} · {:.1}s · saved",
                    res.score_label(),
                    res.duration_secs,
                );
            }
            Err(e) => {
                self.status_message =
                    format!("Finished · {} · save failed: {e}", res.score_label());
            }
        }

        if self.cfg.auto_upload {
            if res.display_name.is_some() {
                self.start_upload(ctx, res.clone());
            } else {
                self.status_message = "Enter a username to upload this result.".into();
            }
        }

        self.last_result = Some(res);
    }

    fn start_upload(&mut self, ctx: &egui::Context, res: BenchmarkResult) {
        if self.is_upload_busy() {
            return;
        }
        let url = self.cfg.upload_url.clone();
        let (tx, rx) = channel();
        self.upload_rx = Some(rx);
        self.status_message = "Uploading benchmark result…".into();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let outcome = upload_result(&url, &res);
            let _ = tx.send(outcome);
            ctx_clone.request_repaint();
        });
    }

    fn poll_upload(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.upload_rx else { return };
        if let Ok(outcome) = rx.try_recv() {
            self.upload_rx = None;
            match outcome {
                UploadOutcome::Success { status, body } => {
                    if let Some(name) = optional_name(&self.display_name_edit) {
                        result::save_name(&name);
                    }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
                        let rank = v.get("rank").and_then(|x| x.as_u64()).unwrap_or(0);
                        let best = v.get("bestScore").and_then(|x| x.as_f64()).unwrap_or(0.0);
                        let last = v
                            .get("score")
                            .and_then(|x| x.as_f64())
                            .or_else(|| self.last_result.as_ref().map(|r| r.score))
                            .unwrap_or(best);
                        let name = v
                            .get("displayName")
                            .and_then(|x| x.as_str())
                            .unwrap_or("Champion")
                            .to_string();
                        let updated = v.get("updated").and_then(|x| x.as_bool()).unwrap_or(false);
                        let url = v
                            .get("leaderboardUrl")
                            .and_then(|x| x.as_str())
                            .unwrap_or("https://hotcpu.github.rocks/leaderboard")
                            .to_string();
                        let verb = if updated { "Updated" } else { "Published" };
                        if rank > 0 {
                            self.status_message = format!(
                                "{verb} on hotcpu.github.rocks · Rank #{rank} · Best {best:.1}k Apollo"
                            );
                            self.celebration = Some(ui::CelebrationInfo {
                                rank,
                                best_score: best,
                                last_score: last,
                                display_name: name,
                                updated,
                                leaderboard_url: url,
                                started_at: Instant::now(),
                            });
                            self.confetti.burst(ctx.screen_rect());
                            ctx.request_repaint();
                        } else {
                            self.status_message = format!("Uploaded successfully (HTTP {status}).");
                        }
                    } else {
                        self.status_message = format!("Uploaded successfully (HTTP {status}).");
                    }
                }
                UploadOutcome::Skipped { reason } => {
                    self.status_message = reason;
                }
                UploadOutcome::Failed { message } => {
                    self.status_message = message;
                }
            }
        }
    }

    fn poll_render(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };

        let mut updated = false;
        let mut done_summary: Option<(Duration, u64, u64, SubScores)> = None;

        while let Ok(msg) = rx.try_recv() {
            match msg {
                RenderMessage::StageStarted { stage } => {
                    self.active_stage = stage;
                    self.stage_started_at = Some(Instant::now());
                    self.stage_fraction = 0.0;
                    self.stage_ops = 0;
                    self.status_message = format!("Stage {}/4 · {}", stage.index() + 1, stage.title());
                    updated = true;
                }
                RenderMessage::StageProgress { stage, fraction, ops } => {
                    self.active_stage = stage;
                    self.stage_fraction = fraction;
                    self.stage_ops = ops;
                    updated = true;
                }
                RenderMessage::StageCompleted { stage, score } => {
                    self.completed_scores[stage.index()] = Some(score);
                    self.stage_fraction = 1.0;
                    updated = true;
                }
                RenderMessage::Frame {
                    data,
                    frame_index,
                    pixels_rendered,
                } => {
                    self.frames_completed = frame_index;
                    self.pixels_processed = pixels_rendered;
                    for (px, rgb) in self
                        .displayed_image
                        .pixels
                        .iter_mut()
                        .zip(data.chunks_exact(3))
                    {
                        *px = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    }
                    updated = true;
                }
                RenderMessage::Done {
                    duration,
                    pixels_rendered,
                    samples_rendered,
                    sub_scores,
                } => {
                    done_summary = Some((duration, pixels_rendered, samples_rendered, sub_scores));
                    updated = true;
                    break;
                }
            }
        }

        if let Some((d, px, samples, sub_scores)) = done_summary {
            self.finish_run(ctx, d, px, samples, sub_scores);
        }

        if updated {
            self.update_render_texture(ctx);
        }
        if updated || self.is_running {
            ctx.request_repaint();
        }
    }
}

impl eframe::App for HotCpuApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.draw(ctx);
    }
}

impl HotCpuApp {
    fn draw(&mut self, ctx: &egui::Context) {
        if !self.theme_configured {
            ui::configure_theme(ctx);
            self.theme_configured = true;
        }

        if self.cfg.auto_start && !self.auto_started {
            self.auto_started = true;
            self.start_race(ctx);
        }

        self.poll_render(ctx);
        self.poll_upload(ctx);

        if self.cfg.auto_close
            && self.last_result.is_some()
            && !self.is_running
            && !self.is_upload_busy()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        self.ensure_racer_texture(ctx);

        // --- Header Bar ---
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::none()
                    .fill(ui::BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, ui::BORDER_SUBTLE))
                    .inner_margin(Margin::symmetric(16.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.racer_texture {
                        ui.image((tex.id(), egui::vec2(22.0, 22.0)));
                    }
                    ui.label(
                        RichText::new("HotCPU Benchmark")
                            .strong()
                            .size(21.0)
                            .color(ui::TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    ui::draw_pill(
                        ui,
                        &format!("{} · {}T", self.cpu_hint, self.logical_threads),
                        ui::ACCENT_CYAN,
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (status_label, status_col) = if self.is_running {
                            ("RACING", ui::ACCENT_AMBER)
                        } else if self.last_result.is_some() {
                            ("COMPLETE", ui::ACCENT_GREEN)
                        } else {
                            ("READY", ui::TEXT_MUTED)
                        };
                        ui::draw_status_pill(ui, status_label, status_col);
                    });
                });
            });

        // --- Right Results Sidebar (capped to ~36% of window so the 3D stage is never crushed) ---
        let win_w = ctx.screen_rect().width();
        let side_w = (win_w * 0.36).clamp(350.0, 440.0);
        egui::SidePanel::right("results")
            .frame(
                egui::Frame::none()
                    .fill(ui::BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, ui::BORDER_SUBTLE)),
            )
            .resizable(false)
            .exact_width(side_w)
            .show(ctx, |ui| {
                // SidePanel forces its content to the full panel width without subtracting the
                // panel frame's margin, so the margin has to live on a frame inside the panel.
                egui::Frame::none().inner_margin(Margin::same(ui::SIDE_MARGIN)).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                    let finished = self.last_result.clone();
                    if let Some(res) = finished {
                        ui::draw_result_card(ui, &res);

                        ui.add_space(12.0);
                        let has_name = optional_name(&self.display_name_edit).is_some();
                        ui.label(
                            RichText::new("USERNAME")
                                .small()
                                .strong()
                                .color(ui::TEXT_MUTED),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.display_name_edit)
                                .desired_width(ui.available_width())
                                .margin(egui::vec2(10.0, 7.0))
                                .char_limit(MAX_NAME_CHARS)
                                .hint_text(RichText::new("Enter your username").color(ui::TEXT_MUTED)),
                        );
                        if !has_name {
                            ui.label(
                                RichText::new("A username is required to upload your result.")
                                    .small()
                                    .color(ui::ACCENT_AMBER),
                            );
                        }

                        let upload_label = if self.is_upload_busy() {
                            "Uploading…"
                        } else if self.cfg.upload_url.trim().is_empty() {
                            "Upload (not configured)"
                        } else {
                            "Upload Result"
                        };
                        let size = egui::vec2(ui.available_width(), 38.0);
                        let clicked = ui
                            .add_enabled_ui(has_name && !self.is_upload_busy(), |ui| {
                                ui.add_sized(size, egui::Button::new(upload_label)).clicked()
                            })
                            .inner;
                        if clicked {
                            let mut to_upload = res.clone();
                            to_upload.display_name = optional_name(&self.display_name_edit);
                            self.start_upload(ctx, to_upload);
                        }
                    } else if self.is_running {
                        let (stage_frac, stage_ops) = if self.active_stage == BenchmarkStage::RayTrace {
                            let el = self.stage_started_at.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
                            (
                                (el / self.active_stage.duration_secs() as f32).clamp(0.0, 1.0),
                                self.pixels_processed.saturating_mul(result::SAMPLES_PER_PIXEL as u64),
                            )
                        } else {
                            (self.stage_fraction, self.stage_ops)
                        };
                        ui::draw_running_card(
                            ui,
                            self.start_time,
                            self.active_stage,
                            stage_frac,
                            stage_ops,
                            &self.completed_scores,
                        );
                    } else {
                        ui::draw_idle_card(ui, &self.cpu_hint, self.logical_threads);
                    }

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(&self.status_message)
                            .small()
                            .color(ui::TEXT_MUTED),
                    );
                });
                });
            });

        // --- Main Showcase Stage ---
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(ui::BG_CANVAS).inner_margin(Margin::same(16.0)))
            .show(ctx, |ui| {
                let progress = if let Some(start) = self.start_time {
                    if self.is_running {
                        (start.elapsed().as_secs_f32() / result::BENCHMARK_DURATION_SECS as f32)
                            .clamp(0.0, 1.0)
                    } else if self.last_result.is_some() {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                let elapsed = self.start_time.map(|start| {
                    if self.is_running {
                        start.elapsed()
                    } else {
                        self.final_duration.unwrap_or_default()
                    }
                });

                let live_rate_ms = if let Some(el) = elapsed {
                    let s = el.as_secs_f64();
                    if s > 0.25 && self.pixels_processed > 0 {
                        let samples =
                            self.pixels_processed as f64 * result::SAMPLES_PER_PIXEL as f64;
                        Some((samples / s) / 1_000_000.0)
                    } else {
                        None
                    }
                } else {
                    None
                };

                ui::draw_race_track(
                    ui,
                    progress,
                    self.racer_texture.as_ref(),
                    elapsed,
                    live_rate_ms,
                );

                ui.add_space(6.0);
                ui::draw_stage_stepper(
                    ui,
                    if self.is_running { Some(self.active_stage) } else { None },
                    &self.completed_scores,
                );

                ui.add_space(8.0);

                // Framed 3D Render Viewport (exact 4:3 aspect ratio)
                let avail_w = (ui.available_width() - 12.0).max(200.0);
                let reserve_bottom = if self.is_running { 18.0 } else { 66.0 };
                let avail_h = (ui.available_height() - reserve_bottom).max(150.0);
                let aspect = result::IMAGE_WIDTH as f32 / result::IMAGE_HEIGHT as f32;
                let mut w = avail_w;
                let mut h = w / aspect;
                if h > avail_h {
                    h = avail_h;
                    w = h * aspect;
                }

                ui.vertical_centered(|ui| {
                    egui::Frame::none()
                        .fill(Color32::from_rgb(10, 13, 20))
                        .stroke(Stroke::new(
                            1.5_f32,
                            if self.is_running {
                                ui::ACCENT_AMBER
                            } else {
                                ui::BORDER_SUBTLE
                            },
                        ))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(Margin::same(4.0))
                        .show(ui, |ui| {
                            if let Some(texture) = &self.image_texture {
                                ui.add(
                                    egui::Image::new(egui::load::SizedTexture::new(
                                        texture.id(),
                                        egui::vec2(w, h),
                                    ))
                                    .rounding(Rounding::same(4.0)),
                                );
                            } else {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(w, h),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(rect, 4.0, Color32::from_rgb(14, 18, 28));
                                ui.painter().text(
                                    rect.center() - egui::vec2(0.0, 12.0),
                                    egui::Align2::CENTER_CENTER,
                                    "3D Ray-Trace Showcase",
                                    egui::FontId::proportional(20.0),
                                    ui::TEXT_PRIMARY,
                                );
                                ui.painter().text(
                                    rect.center() + egui::vec2(0.0, 14.0),
                                    egui::Align2::CENTER_CENTER,
                                    "Press START RACE below to begin the 15-second CPU benchmark",
                                    egui::FontId::proportional(13.0),
                                    ui::TEXT_MUTED,
                                );
                            }
                        });
                });

                if !self.is_running {
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        let label = if self.last_result.is_some() {
                            "RUN AGAIN"
                        } else {
                            "START RACE"
                        };
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(17.0)
                                .strong()
                                .color(Color32::from_rgb(18, 20, 26)),
                        )
                        .fill(ui::ACCENT_AMBER)
                        .stroke(Stroke::NONE)
                        .rounding(Rounding::same(5.0))
                        .min_size(egui::vec2(220.0, 44.0));

                        if ui.add(btn).clicked() {
                            self.start_race(ctx);
                        }
                    });
                }
            });

        // --- Celebration Rank Card + Party Confetti Overlay ---
        if let Some(info) = self.celebration.clone() {
            if ui::draw_celebration_overlay(ctx, &info) {
                self.celebration = None;
            }
        }
        self.confetti.update_and_paint(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finished_app(cpu: &str, score: f64) -> HotCpuApp {
        let mut app = HotCpuApp::new(Config::default());
        let sub = SubScores {
            raytrace: 180.18,
            single_core: 179.94,
            ai_matrix: 4606.46,
            integer_cache: 4087.25,
        };
        let mut res = BenchmarkResult::from_suite_run(
            Duration::from_secs(20),
            24_000_000,
            242_600_000,
            Some(sub),
            None,
            "test",
            result::utc_now_rfc3339(),
        );
        res.cpu_name = cpu.into();
        res.score = score;
        app.cpu_hint = cpu.into();
        app.last_result = Some(res);
        app.status_message = "Done".into();
        app.display_name_edit = "synan".into();
        app
    }

    fn assert_sidebar_fits(app: &mut HotCpuApp, width: f32, scale: f32) {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(scale);
        // Tall enough that no card is scrolled out of view.
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1600.0));
        let mut shapes = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            shapes = ctx.run(input, |ctx| app.draw(ctx)).shapes;
        }

        let panel_left = width - (width * 0.36).clamp(350.0, 440.0);
        let mut texts = 0;
        for s in &shapes {
            let r = s.shape.visual_bounding_rect();
            // Sidebar content only: skip the header, the panel background and the main stage.
            if !r.is_finite() || r.left() < panel_left + 8.0 || r.top() < 60.0 {
                continue;
            }
            // Card text also has to respect the card's own 16 px padding.
            let (limit, what) = match &s.shape {
                egui::Shape::Text(t) => {
                    texts += 1;
                    (width - ui::SIDE_MARGIN - 16.0, t.galley.text().to_owned())
                }
                _ => (width - ui::SIDE_MARGIN, "shape".to_owned()),
            };
            assert!(
                r.right() <= limit + 1.5,
                "{what:?} ends at {} (limit {limit}) at width {width}, scale {scale}",
                r.right()
            );
        }
        assert!(texts > 8, "sidebar was not drawn");
    }

    /// Clicks the upload button and reports whether an upload started. The URL is empty, so
    /// nothing leaves the machine.
    fn upload_starts_with_name(name: &str) -> bool {
        let mut app = finished_app("CPU", 1.0);
        app.cfg.upload_url.clear();
        app.display_name_edit = name.into();
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1180.0, 1600.0));
        let mut run = |events| {
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            ctx.run(input, |ctx| app.draw(ctx)).shapes
        };
        run(vec![]);
        let shapes = run(vec![]);
        let texts: Vec<_> = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t.galley.text(), s.shape.visual_bounding_rect())),
                _ => None,
            })
            .collect();
        assert!(!texts.iter().any(|(t, _)| t.contains("Copy")));
        let pos = texts.iter().find(|(t, _)| *t == "Upload (not configured)").unwrap().1.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        run(vec![egui::Event::PointerMoved(pos)]);
        run(vec![button(true)]);
        run(vec![button(false)]);
        app.upload_rx.is_some() || app.status_message != "Done"
    }

    #[test]
    fn upload_requires_a_username() {
        assert!(!upload_starts_with_name(""));
        assert!(!upload_starts_with_name("   "));
        assert!(upload_starts_with_name("synan"));
    }

    #[test]
    fn sidebar_fits_at_every_window_size_and_scale() {
        let cpus = [
            "AMD Ryzen 9 9950X3D 16-Core Processor",
            "Intel(R) Xeon(R) Platinum 8488C Processor with a Very Long Marketing Name @ 3.80GHz",
        ];
        for width in [940.0, 1024.0, 1180.0, 1366.0, 1920.0, 2560.0] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                for cpu in cpus {
                    for score in [0.85, 643.04, 12345.67] {
                        let mut app = finished_app(cpu, score);
                        assert_sidebar_fits(&mut app, width, scale);
                        app.display_name_edit.clear();
                        assert_sidebar_fits(&mut app, width, scale);
                    }
                    let mut idle = finished_app(cpu, 1.0);
                    idle.last_result = None;
                    assert_sidebar_fits(&mut idle, width, scale);
                    idle.is_running = true;
                    idle.start_time = Some(Instant::now());
                    idle.active_stage = BenchmarkStage::IntegerCache;
                    idle.stage_ops = 987_654_321;
                    idle.completed_scores = [Some(180.18), Some(179.94), Some(4606.46), None];
                    assert_sidebar_fits(&mut idle, width, scale);
                }
            }
        }
    }
}
