#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod hardware;
mod i18n;
mod renderer;
mod result;
mod scene;
mod theme;
mod ui;
mod upload;

use app::{optional_name, HotCpuApp};
use config::Config;
use eframe::egui;
use renderer::{render, RenderMessage};
use result::BenchmarkResult;
use scene::Scene;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use upload::{upload_result, UploadOutcome};

fn main() -> eframe::Result<()> {
    let cfg = Config::from_args();
    if let Some(spec) = &cfg.theme {
        theme::set(theme::Theme::parse(spec));
    }

    if let Some(lang) = &cfg.lang {
        i18n::set(lang);
    }

    if cfg.headless {
        return run_headless(cfg);
    }

    let mut viewport = egui::ViewportBuilder::default();
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_inner_size([1180.0, 820.0])
            .with_min_inner_size([940.0, 660.0])
            .with_title("HotCPU Benchmark"),
        ..Default::default()
    };

    eframe::run_native(
        "HotCPU Benchmark",
        options,
        Box::new(move |_cc| Box::new(HotCpuApp::new(cfg))),
    )
}

/// HotCPU's icon for the title bar and taskbar, instead of egui's default.
fn app_icon() -> Option<egui::IconData> {
    let icon = image::load_from_memory(include_bytes!("../../Images/AppIcon.ico")).ok()?.into_rgba8();
    let (width, height) = icon.dimensions();
    Some(egui::IconData { rgba: icon.into_raw(), width, height })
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
        // Hardware details only go out from the window, where the user sees them first.
        match upload_result(&cfg.upload_url, &result, cfg.thermals_path.as_deref(), None) {
            UploadOutcome::Success { status, .. } => {
                eprintln!("Upload OK (HTTP {status})");
            }
            UploadOutcome::Skipped { reason } => {
                eprintln!("Upload skipped: {reason}");
            }
            UploadOutcome::Failed { message } => {
                eprintln!("Upload failed: {message}");
            }
        }
    }

    match result.to_pretty_json() {
        Ok(json) => println!("{json}"),
        Err(e) => eprintln!("serialize error: {e}"),
    }

    Ok(())
}
