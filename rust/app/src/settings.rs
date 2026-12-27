//! What the Settings window needs from the program.

use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use hotcpu_core::alerts::Alert;
use hotcpu_core::benchmark::run::Benchmark;
use hotcpu_core::driver::NO_ELEVATE;
use hotcpu_core::driver::SetupMode;
use hotcpu_core::driver::setup::Relaunch;
use hotcpu_core::hotkey::Hotkey;
use hotcpu_core::log::{self, Problem};
use hotcpu_core::reading::Reading;
use hotcpu_core::time::Utc;
use hotcpu_core::{errors, folders};
use hotcpu_ui::settings::{Host, Options, SettingsWindow};
use windows::Win32::UI::WindowsAndMessaging::PostQuitMessage;

use crate::app::{App, benchmark_program, needs_driver};
use crate::process::{self, RESTARTED};

struct Program(Weak<App>);

impl App {
    /// Opens the window, or brings the open one to the front.
    pub fn show_settings(self: &Rc<Self>) {
        if let Some(window) = &*self.settings_window.borrow() {
            return window.activate();
        }
        let options = Options {
            version: crate::start::version(),
            offers_setup: self.reading.borrow().as_ref().is_some_and(|reading| needs_driver(reading)),
            controls_startup: folders::trial_arguments().is_empty(),
        };
        let host = Rc::new(Program(Rc::downgrade(self)));
        let texts = Rc::clone(&self.texts.borrow());
        match SettingsWindow::open(Rc::clone(&self.settings), texts, Rc::clone(&self.painter), host, options) {
            Ok(window) => *self.settings_window.borrow_mut() = Some(window),
            Err(e) => log::error("Settings", "Opening the window failed", &Problem::from(e)),
        }
    }

    /// Makes everything follow the settings.
    fn settings_changed(self: &Rc<Self>) {
        let interval = Duration::from_millis(self.settings.borrow().refresh_interval_ms.max(0) as u64);
        if let Some(service) = &*self.service.borrow() {
            service.set_interval(interval);
        }
        if let Some(reporter) = errors::reporter() {
            reporter.follow(&self.settings.borrow());
        }
        self.apply_log();
        self.show_icons();
        self.apply_hotkey();
        self.apply_to_desk();
        self.show_values();
    }
}

impl Program {
    fn with(&self, run: impl FnOnce(&Rc<App>)) {
        if let Some(app) = self.0.upgrade() {
            run(&app);
        }
    }
}

impl Host for Program {
    fn changed(&self) {
        self.with(App::settings_changed);
    }

    fn save(&self) {
        self.with(|app| app.save());
    }

    fn closed(&self) {
        self.with(|app| drop(app.settings_window.take()));
    }

    fn restart(&self) {
        // Who started it without asking for administrator rights does not get the question now either.
        let no_elevate = std::env::args().any(|argument| argument == NO_ELEVATE);
        let no_elevate = if no_elevate { format!(" {NO_ELEVATE}") } else { String::new() };
        let arguments = format!("{RESTARTED}{no_elevate}{}", folders::trial_arguments());
        if process::relaunch(&arguments, false) == Relaunch::Started {
            // SAFETY: ends the message loop of this thread.
            unsafe { PostQuitMessage(0) };
        }
    }

    fn reading(&self) -> Option<Arc<Reading>> {
        self.0.upgrade()?.reading.borrow().clone()
    }

    fn show_test_alert(&self, with_sound: bool) {
        self.with(|app| {
            let reading = app.reading.borrow().clone();
            let settings = app.settings.borrow().clone();
            let limit = settings.cpu_limits().critical as f32;
            let celsius = reading.as_ref().map_or(limit, |reading| reading.temperature.max(limit));
            let device = reading.map(|r| r.cpu_name.clone()).filter(|name| !name.trim().is_empty());
            app.show_alert(&Alert { device: device.unwrap_or_else(|| "CPU".into()), celsius }, with_sound);
        });
    }

    fn is_hotkey_free(&self, hotkey: Hotkey) -> bool {
        let app = self.0.upgrade();
        app.is_none_or(|app| app.hotkey.get().is_none_or(|global| global.borrow().is_available(hotkey)))
    }

    fn check_for_updates(&self) {
        self.with(|app| {
            let next = app.updates.borrow_mut().check_now(Utc::now());
            app.go_on(next);
        });
    }

    fn set_up_driver(&self) {
        self.with(|app| app.show_setup(SetupMode::WhenNeeded));
    }

    fn benchmark(&self) -> Option<Benchmark> {
        Some(self.0.upgrade()?.benchmark.clone())
    }

    fn has_benchmark(&self) -> bool {
        benchmark_program().is_some()
    }

    fn start_benchmark(&self) {
        self.with(App::start_benchmark);
    }

    fn open(&self, address: &str) {
        process::open(address);
    }
}
