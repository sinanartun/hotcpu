mod config;
mod ranking;
mod renderer;
mod result;
mod scene;
mod upload;

use config::Config;
use eframe::egui;
use renderer::{render, RenderMessage};
use result::BenchmarkResult;
use scene::Scene;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Instant;
use upload::{upload_result, UploadOutcome};

fn main() -> eframe::Result<()> {
    let cfg = Config::from_args();

    if cfg.headless {
        return run_headless(cfg);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([980.0, 740.0])
            .with_min_inner_size([800.0, 600.0])
            .with_title("HotCPU Benchmark"),
        ..Default::default()
    };

    eframe::run_native(
        "HotCPU Benchmark",
        options,
        Box::new(move |_cc| Box::new(HotCpuApp::new(cfg))),
    )
}

fn run_headless(cfg: Config) -> eframe::Result<()> {
    let started = result::utc_now_rfc3339();
    let scene = Scene::random_scene();
    let (tx, rx): (Sender<RenderMessage>, Receiver<RenderMessage>) = channel();

    thread::spawn(move || {
        render(tx, &scene);
    });

    let mut done = None;
    while let Ok(msg) = rx.recv() {
        if let RenderMessage::Done {
            duration,
            pixels_rendered,
            samples_rendered,
        } = msg
        {
            done = Some((duration, pixels_rendered, samples_rendered));
            break;
        }
    }

    let (duration, pixels, samples) = done.unwrap_or_default();
    let result = BenchmarkResult::from_run(
        duration,
        pixels,
        samples,
        optional_name(&cfg.display_name),
        &cfg.app_version,
        started,
    );

    if let Err(e) = result.save_to_file(&cfg.output_path) {
        eprintln!("Failed to write results: {e}");
    }

    if cfg.auto_upload {
        match upload_result(&cfg.upload_url, &result) {
            UploadOutcome::Success { status, .. } => {
                eprintln!("Upload OK (HTTP {status})");
            }
            UploadOutcome::Skipped { reason } => {
                eprintln!("Upload skipped: {reason}");
            }
            UploadOutcome::Failed { message } => {
                eprintln!("Upload failed: {message}");
                // Still print JSON so the host can capture the score.
            }
        }
    }

    match result.to_pretty_json() {
        Ok(json) => println!("{json}"),
        Err(e) => eprintln!("serialize error: {e}"),
    }

    // eframe::Result is Result<(), eframe::Error>; headless is fine with Ok.
    Ok(())
}

fn optional_name(name: &str) -> Option<String> {
    let t = name.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

/// Friendly results panel: big “Raspberry Power” story first, tech details second.
fn draw_result_card(ui: &mut egui::Ui, res: &BenchmarkResult) {
    // --- Hero block ---
    egui::Frame::none()
        .fill(egui::Color32::from_rgb(28, 32, 40))
        .rounding(8.0)
        .inner_margin(egui::Margin::same(12.0))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new("RASPBERRY POWER")
                    .small()
                    .strong()
                    .color(egui::Color32::from_rgb(120, 200, 140)),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Your computer has the power of")
                    .size(13.0)
                    .color(egui::Color32::from_gray(200)),
            );

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(res.score_display())
                        .strong()
                        .size(44.0)
                        .color(egui::Color32::from_rgb(255, 210, 80)),
                );
            });
            ui.label(
                egui::RichText::new("Raspberry Pi 5 boards")
                    .strong()
                    .size(18.0)
                    .color(egui::Color32::WHITE),
            );

            ui.add_space(8.0);
            // Tier chip
            ui.label(
                egui::RichText::new(format!("  {}  ", res.power_tier()))
                    .small()
                    .strong()
                    .background_color(egui::Color32::from_rgb(50, 70, 90))
                    .color(egui::Color32::from_rgb(180, 220, 255)),
            );

            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(res.power_summary())
                    .size(13.5)
                    .color(egui::Color32::from_rgb(230, 230, 230)),
            );

            ui.add_space(12.0);
            draw_power_bars(ui, res.score);

            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "How to read this: 1.0 = one Raspberry Pi 5 doing the same 15-second test.",
                )
                .small()
                .color(egui::Color32::from_gray(160)),
            );
        });

    ui.add_space(12.0);

    // --- System details (secondary) ---
    ui.label(egui::RichText::new("About this run").strong().size(14.0));
    ui.add_space(4.0);
    detail_row(ui, "Your CPU", &res.cpu_name);
    detail_row(
        ui,
        "Cores",
        &format!(
            "{} physical · {} logical",
            res.physical_cores, res.logical_processors
        ),
    );
    detail_row(ui, "Memory", &format!("{} MB", res.total_memory_mb));
    detail_row(
        ui,
        "Test length",
        &format!("{:.1}s timed run", res.duration_secs),
    );
    if res.samples >= 1_000_000 {
        detail_row(
            ui,
            "Work done",
            &format!("{} million ray samples", res.samples / 1_000_000),
        );
    } else {
        detail_row(ui, "Work done", &format!("{} ray samples", res.samples));
    }
}

fn detail_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("{label}:"))
                .small()
                .color(egui::Color32::from_gray(150))
                .strong(),
        );
        ui.label(egui::RichText::new(value).small().color(egui::Color32::from_gray(220)));
    });
}

/// Simple visual: one unit for a Pi 5 vs your PC (bars).
fn draw_power_bars(ui: &mut egui::Ui, score: f64) {
    let width = ui.available_width().max(120.0);
    let bar_h = 14.0;
    let max_visual = score.max(1.0);

    ui.label(egui::RichText::new("Compared to one Raspberry Pi 5").small().weak());
    ui.add_space(4.0);

    // Pi 5 bar = full width of "1 unit" scaled so Your PC uses full width when score >= 1
    let pi_frac = (1.0 / max_visual) as f32;
    let you_frac = (score / max_visual).clamp(0.0, 1.0) as f32;

    // Raspberry Pi 5
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Pi 5").small().color(egui::Color32::from_gray(180)));
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(width * 0.72, bar_h),
            egui::Sense::hover(),
        );
        let fill_w = (rect.width() * pi_frac).max(4.0);
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
        ui.painter()
            .rect_filled(rect, 3.0, egui::Color32::from_rgb(40, 45, 55));
        ui.painter()
            .rect_filled(fill, 3.0, egui::Color32::from_rgb(90, 160, 100));
        ui.label(egui::RichText::new("1×").small().strong());
    });

    // Your PC
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("You ").small().color(egui::Color32::from_gray(180)));
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(width * 0.72, bar_h),
            egui::Sense::hover(),
        );
        let fill_w = (rect.width() * you_frac).max(4.0);
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
        ui.painter()
            .rect_filled(rect, 3.0, egui::Color32::from_rgb(40, 45, 55));
        ui.painter()
            .rect_filled(fill, 3.0, egui::Color32::from_rgb(255, 180, 60));
        ui.label(
            egui::RichText::new(format!("{}×", format_score_number_ui(score)))
                .small()
                .strong()
                .color(egui::Color32::from_rgb(255, 210, 80)),
        );
    });
}

fn format_score_number_ui(score: f64) -> String {
    result::format_score_number(score)
}

fn draw_running_card(ui: &mut egui::Ui, start_time: Option<std::time::Instant>) {
    egui::Frame::none()
        .fill(egui::Color32::from_rgb(28, 32, 40))
        .rounding(8.0)
        .inner_margin(egui::Margin::same(12.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    egui::RichText::new("Measuring Raspberry Power…")
                        .strong()
                        .size(15.0),
                );
            });
            ui.add_space(8.0);
            if let Some(start) = start_time {
                let elapsed = start.elapsed().as_secs_f32();
                let total = result::BENCHMARK_DURATION_SECS as f32;
                let left = (total - elapsed).max(0.0);
                ui.label(format!(
                    "{:.0}s elapsed · ~{:.0}s left",
                    elapsed.min(total),
                    left
                ));
                ui.add(
                    egui::ProgressBar::new((elapsed / total).clamp(0.0, 1.0))
                        .desired_width(ui.available_width())
                        .show_percentage(),
                );
            }
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "We run the same 15-second CPU test that we use to rate a Raspberry Pi 5.",
                )
                .small()
                .weak(),
            );
        });
}

fn draw_idle_card(ui: &mut egui::Ui) {
    egui::Frame::none()
        .fill(egui::Color32::from_rgb(28, 32, 40))
        .rounding(8.0)
        .inner_margin(egui::Margin::same(12.0))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new("What is Raspberry Power?")
                    .strong()
                    .size(15.0),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Press START RACE to measure how strong your CPU is compared to a Raspberry Pi 5 — a small, popular computer.",
                )
                .size(13.0),
            );
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Examples").strong().small());
            ui.label(egui::RichText::new("• 1×  = same power as one Pi 5").small().weak());
            ui.label(egui::RichText::new("• 10× = about ten Pi 5 boards").small().weak());
            ui.label(egui::RichText::new("• 50× = a strong desktop PC").small().weak());
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(format!(
                    "The race always lasts {} seconds so every PC is graded fairly.",
                    result::BENCHMARK_DURATION_SECS
                ))
                .small()
                .weak(),
            );
        });
}

struct HotCpuApp {
    cfg: Config,
    is_running: bool,
    rx: Option<Receiver<RenderMessage>>,
    pixels_processed: usize,
    image_texture: Option<egui::TextureHandle>,
    racer_texture: Option<egui::TextureHandle>,
    displayed_image: egui::ColorImage,
    start_time: Option<Instant>,
    started_at_utc: Option<String>,
    final_duration: Option<std::time::Duration>,
    last_result: Option<BenchmarkResult>,
    status_message: String,
    upload_busy: bool,
    auto_started: bool,
    display_name_edit: String,
}

impl HotCpuApp {
    fn new(cfg: Config) -> Self {
        let display_name_edit = cfg.display_name.clone();
        let cpu_hint = {
            let mut sys = sysinfo::System::new();
            sys.refresh_cpu();
            sys.cpus()
                .first()
                .map(|c| c.brand().to_string())
                .unwrap_or_else(|| "Unknown CPU".into())
        };

        Self {
            cfg,
            is_running: false,
            rx: None,
            pixels_processed: 0,
            image_texture: None,
            racer_texture: None,
            displayed_image: egui::ColorImage::new([800, 600], egui::Color32::BLACK),
            start_time: None,
            started_at_utc: None,
            final_duration: None,
            last_result: None,
            status_message: format!("Ready · {cpu_hint}"),
            upload_busy: false,
            auto_started: false,
            display_name_edit,
        }
    }

    fn start_race(&mut self, ctx: &egui::Context) {
        if self.is_running {
            return;
        }

        self.is_running = true;
        self.final_duration = None;
        self.last_result = None;
        self.start_time = Some(Instant::now());
        self.started_at_utc = Some(result::utc_now_rfc3339());
        self.pixels_processed = 0;
        self.status_message = format!(
            "Running {}s multi-threaded CPU ray-trace…",
            result::BENCHMARK_DURATION_SECS
        );

        self.displayed_image = egui::ColorImage::new([800, 600], egui::Color32::BLACK);
        self.image_texture = Some(ctx.load_texture(
            "render_result",
            self.displayed_image.clone(),
            Default::default(),
        ));

        let (tx, rx): (Sender<RenderMessage>, Receiver<RenderMessage>) = channel();
        self.rx = Some(rx);
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let scene = Scene::random_scene();
            render(tx, &scene);
            ctx_clone.request_repaint();
        });
    }

    fn finish_run(
        &mut self,
        duration: std::time::Duration,
        pixels_rendered: u64,
        samples_rendered: u64,
    ) {
        self.is_running = false;
        self.rx = None;
        self.final_duration = Some(duration);
        self.pixels_processed = pixels_rendered as usize;

        let started = self
            .started_at_utc
            .clone()
            .unwrap_or_else(result::utc_now_rfc3339);
        let display = optional_name(&self.display_name_edit);
        let result = BenchmarkResult::from_run(
            duration,
            pixels_rendered,
            samples_rendered,
            display,
            &self.cfg.app_version,
            started,
        );

        match result.save_to_file(&self.cfg.output_path) {
            Ok(()) => {
                self.status_message = format!(
                    "Finished · {} · {:.1}s · saved to {}",
                    result.score_label(),
                    result.duration_secs,
                    self.cfg.output_path.display()
                );
            }
            Err(e) => {
                self.status_message =
                    format!("Finished · {} · save failed: {e}", result.score_label());
            }
        }

        if self.cfg.auto_upload {
            self.do_upload(&result);
        }

        self.last_result = Some(result);
    }

    fn do_upload(&mut self, result: &BenchmarkResult) {
        self.upload_busy = true;
        // Blocking upload on UI thread is OK for a short POST; keeps code simple.
        // If the remote is slow, the spinner still shows via status text.
        let outcome = upload_result(&self.cfg.upload_url, result);
        self.upload_busy = false;
        match outcome {
            UploadOutcome::Success { status, .. } => {
                self.status_message = format!("Uploaded successfully (HTTP {status}).");
            }
            UploadOutcome::Skipped { reason } => {
                self.status_message = reason;
            }
            UploadOutcome::Failed { message } => {
                self.status_message = message;
            }
        }
    }

    fn poll_render(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };

        let mut updated = false;
        let mut done_duration: Option<(std::time::Duration, u64, u64)> = None;

        while let Ok(msg) = rx.try_recv() {
            match msg {
                RenderMessage::Tile {
                    x,
                    y,
                    width,
                    height,
                    data,
                } => {
                    let img_width = self.displayed_image.width();
                    let img_height = self.displayed_image.height();
                    // Preview counter only — official score uses the Done totals.
                    self.pixels_processed = self
                        .pixels_processed
                        .saturating_add((width * height) as usize);

                    for dy in 0..height as usize {
                        let curr_y = y as usize + dy;
                        if curr_y >= img_height {
                            break;
                        }
                        for dx in 0..width as usize {
                            let curr_x = x as usize + dx;
                            if curr_x >= img_width {
                                break;
                            }
                            let src_offset = (dy * width as usize + dx) * 3;
                            let r = data[src_offset];
                            let g = data[src_offset + 1];
                            let b = data[src_offset + 2];
                            let dest_idx = curr_y * img_width + curr_x;
                            self.displayed_image.pixels[dest_idx] =
                                egui::Color32::from_rgb(r, g, b);
                        }
                    }
                    updated = true;
                }
                RenderMessage::Done {
                    duration,
                    pixels_rendered,
                    samples_rendered,
                } => {
                    done_duration = Some((duration, pixels_rendered, samples_rendered));
                    updated = true;
                    break;
                }
            }
        }

        if let Some((d, px, samples)) = done_duration {
            self.finish_run(d, px, samples);
        }

        if updated || self.is_running {
            self.image_texture = Some(ctx.load_texture(
                "render_result",
                self.displayed_image.clone(),
                Default::default(),
            ));
            ctx.request_repaint();
        }
    }
}

impl eframe::App for HotCpuApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.cfg.auto_start && !self.auto_started {
            self.auto_started = true;
            self.start_race(ctx);
        }

        self.poll_render(ctx);

        if self.cfg.auto_close && self.last_result.is_some() && !self.is_running {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("HotCPU Benchmark");
                ui.label(egui::RichText::new("· multi-threaded CPU ray tracer").weak());
            });
            ui.label(
                egui::RichText::new(&self.status_message)
                    .small()
                    .color(egui::Color32::LIGHT_GRAY),
            );
            ui.add_space(4.0);
        });

        egui::SidePanel::right("results")
            .resizable(true)
            .default_width(320.0)
            .min_width(280.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.heading("Your result");
                ui.separator();

                ui.label(egui::RichText::new("Display name (optional)").small().weak());
                ui.add_enabled(
                    !self.is_running,
                    egui::TextEdit::singleline(&mut self.display_name_edit)
                        .hint_text("Name on the leaderboard"),
                );

                ui.add_space(10.0);

                // Clone so we can mutably call do_upload without borrow conflicts.
                let finished = self.last_result.clone();
                if let Some(res) = finished {
                    draw_result_card(ui, &res);

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(8.0);

                    let upload_enabled = !self.is_running && !self.upload_busy;
                    if ui
                        .add_enabled(
                            upload_enabled,
                            egui::Button::new(if self.cfg.upload_url.trim().is_empty() {
                                "Upload (not configured)"
                            } else {
                                "Upload result"
                            })
                            .min_size(egui::vec2(ui.available_width(), 36.0)),
                        )
                        .clicked()
                    {
                        self.do_upload(&res);
                    }

                    if self.cfg.upload_url.trim().is_empty() {
                        ui.label(
                            egui::RichText::new(
                                "Leaderboard URL is not set yet. Your score is saved on this PC.",
                            )
                            .small()
                            .weak(),
                        );
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Copy result").clicked() {
                            let text = format!("{}\n{}", res.score_label(), res.power_summary());
                            ui.output_mut(|o| o.copied_text = text);
                            self.status_message = "Result copied to clipboard.".into();
                        }
                        if ui.button("Copy JSON").clicked() {
                            if let Ok(json) = res.to_pretty_json() {
                                ui.output_mut(|o| o.copied_text = json);
                                self.status_message = "JSON copied to clipboard.".into();
                            }
                        }
                    });
                } else if self.is_running {
                    draw_running_card(ui, self.start_time);
                } else {
                    draw_idle_card(ui);
                }
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            // Progress is wall-clock over the fixed timed window.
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

            ui.add_space(6.0);
            let (rect, _response) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 60.0), egui::Sense::hover());
            let painter = ui.painter();

            let track_rect = rect.shrink2(egui::vec2(0.0, 20.0));
            painter.rect_filled(track_rect, 5.0, egui::Color32::from_gray(40));

            let finish_line_x = track_rect.right() - 20.0;
            painter.line_segment(
                [
                    egui::pos2(finish_line_x, track_rect.top()),
                    egui::pos2(finish_line_x, track_rect.bottom()),
                ],
                egui::Stroke::new(4.0, egui::Color32::WHITE),
            );
            painter.text(
                egui::pos2(finish_line_x, track_rect.bottom() + 5.0),
                egui::Align2::CENTER_TOP,
                "FINISH",
                egui::FontId::proportional(12.0),
                egui::Color32::WHITE,
            );

            let start_x = track_rect.left() + 10.0;
            let current_x = start_x + (finish_line_x - start_x) * progress;

            if self.racer_texture.is_none() {
                let icon_data = include_bytes!("../../Images/AppIcon.ico");
                if let Ok(image) = image::load_from_memory(icon_data) {
                    let size = [image.width() as usize, image.height() as usize];
                    let image_buffer = image.to_rgba8();
                    let pixels = image_buffer.as_flat_samples();
                    let color_image =
                        egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_slice());
                    self.racer_texture =
                        Some(ctx.load_texture("racer_icon", color_image, Default::default()));
                }
            }

            if let Some(texture) = &self.racer_texture {
                let icon_size = 24.0;
                let half_size = icon_size / 2.0;
                let icon_rect = egui::Rect::from_min_size(
                    egui::pos2(current_x - half_size, track_rect.center().y - half_size),
                    egui::vec2(icon_size, icon_size),
                );
                painter.image(
                    texture.id(),
                    icon_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else {
                painter.text(
                    egui::pos2(current_x, track_rect.center().y),
                    egui::Align2::CENTER_CENTER,
                    ">>",
                    egui::FontId::proportional(18.0),
                    egui::Color32::YELLOW,
                );
            }

            if let Some(start) = self.start_time {
                let elapsed = if self.is_running {
                    start.elapsed()
                } else {
                    self.final_duration.unwrap_or_default()
                };
                let time_text = format!("{:.0} ms", elapsed.as_secs_f64() * 1000.0);
                painter.text(
                    egui::pos2(finish_line_x, track_rect.top() - 15.0),
                    egui::Align2::RIGHT_BOTTOM,
                    time_text,
                    egui::FontId::monospace(14.0),
                    egui::Color32::YELLOW,
                );
            }

            ui.add_space(12.0);

            if self.is_running {
                ui.horizontal(|ui| {
                    ui.spinner();
                    let elapsed = self
                        .start_time
                        .map(|s| s.elapsed().as_secs_f32())
                        .unwrap_or(0.0);
                    ui.label(format!(
                        "Rendering… {:.0}%  ({:.1}s / {}s)",
                        progress * 100.0,
                        elapsed.min(result::BENCHMARK_DURATION_SECS as f32),
                        result::BENCHMARK_DURATION_SECS
                    ));
                });
            } else {
                ui.vertical_centered(|ui| {
                    let label = if self.last_result.is_some() {
                        "RUN AGAIN"
                    } else {
                        "START RACE"
                    };
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new(label).size(22.0).strong())
                                .min_size(egui::vec2(220.0, 48.0)),
                        )
                        .clicked()
                    {
                        self.start_race(ctx);
                    }
                });
            }

            ui.add_space(8.0);
            if let Some(texture) = &self.image_texture {
                let max_w = ui.available_width();
                let max_h = ui.available_height().max(120.0);
                let aspect = 800.0 / 600.0;
                let mut w = max_w;
                let mut h = w / aspect;
                if h > max_h {
                    h = max_h;
                    w = h * aspect;
                }
                ui.image((texture.id(), egui::vec2(w, h)));
            }
        });
    }
}
