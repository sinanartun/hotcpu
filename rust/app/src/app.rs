//! The running program: hands the readings to the icons, the widgets and the logs, and does what the
//! user asks for in the menu.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use hotcpu_core::alerts::{Alert, AlertMonitor};
use hotcpu_core::benchmark::Files;
use hotcpu_core::benchmark::run::{self, Benchmark, Request};
use hotcpu_core::disks::DiskMonitor;
use hotcpu_core::driver::{self, SetupMode};
use hotcpu_core::errors;
use hotcpu_core::hotkey::Hotkey;
use hotcpu_core::layout::Point;
use hotcpu_core::log::{self, Problem};
use hotcpu_core::metrics::{MetricsTracker, Session, Traffic};
use hotcpu_core::monitor::{Monitor, Service};
use hotcpu_core::monitors;
use hotcpu_core::power::PowerTracker;
use hotcpu_core::reading::{CpuStatus, Reading};
use hotcpu_core::sensor_log::SensorLog;
use hotcpu_core::settings::{Settings, SettingsFile};
use hotcpu_core::startup;
use hotcpu_core::texts::Texts;
use hotcpu_core::theme::{self, Theme};
use hotcpu_core::time::{DateTime, Utc};
use hotcpu_core::tray;
use hotcpu_core::update::{self, Next, UpdateReminder};
use hotcpu_core::widgets::{DeviceMetrics, Slot};
use hotcpu_ui::desk::{self, Desk, DeviceValues, Values};
use hotcpu_ui::dialog::{Block, Content, Dialog, Event, Options};
use hotcpu_ui::hotkey::GlobalHotkey;
use hotcpu_ui::menu::{self, Corner, Entry, Item};
use hotcpu_ui::painter::Painter;
use hotcpu_ui::screens;
use hotcpu_ui::settings::SettingsWindow;
use hotcpu_ui::tray::{self as notification, Tray};
use hotcpu_ui::window::{Handler, Window};
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::inbox::{self, Inbox};
use crate::process;
use crate::setup::Setup;

const MINUTE_TIMER: usize = 1;
const LOG_TIMER: usize = 2;
pub const CHECK_TIMER: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    SetUpDriver,
    RetrySensors,
    ShowWidget(Slot, bool),
    HideWidgets,
    ClickThrough,
    Benchmark,
    Settings,
    Exit,
}

pub struct App {
    pub settings: Rc<RefCell<Settings>>,
    settings_file: SettingsFile,
    pub texts: RefCell<Rc<Texts>>,
    pub painter: Rc<Painter>,
    // Set once by `start`.
    pub window: OnceCell<Window>,
    pub inbox: OnceCell<Inbox>,
    tray: OnceCell<Tray>,
    desk: OnceCell<Rc<Desk>>,
    pub hotkey: OnceCell<RefCell<GlobalHotkey>>,

    pub service: RefCell<Option<Service>>,
    pub reading: RefCell<Option<Arc<Reading>>>,
    has_skipped_hardware: Cell<bool>,
    power: RefCell<PowerTracker>,
    metrics: RefCell<MetricsTracker>,
    disks: DiskMonitor,
    /// For the power of the monitors.
    connected: RefCell<Vec<String>>,
    pub benchmark: Benchmark,
    alerts: RefCell<AlertMonitor>,
    log: RefCell<SensorLog>,
    pub updates: RefCell<UpdateReminder>,

    pub setup: RefCell<Option<Setup>>,
    pub settings_window: RefCell<Option<SettingsWindow>>,
    update_notice: RefCell<Option<Dialog>>,
    error_question: RefCell<Option<Dialog>>,

    is_driver_warning_shown: Cell<bool>,
    message_opens_setup: Cell<bool>,
    is_menu_open: Cell<bool>,
}

/// The window behind the program, which is never shown.
struct Messages(Weak<App>);

impl Handler for Messages {
    fn message(&self, _: HWND, message: u32, w: WPARAM, _: LPARAM) -> Option<LRESULT> {
        let app = self.0.upgrade()?;
        match message {
            inbox::MESSAGE => {
                let next = || app.inbox.get()?.next();
                while let Some(work) = next() {
                    work(&app);
                }
            }
            WM_HOTKEY => app.toggle_widgets(),
            WM_TIMER if w.0 == MINUTE_TIMER => app.every_minute(),
            WM_TIMER if w.0 == LOG_TIMER => app.write_log(),
            WM_TIMER if w.0 == CHECK_TIMER => app.check_setup(),
            WM_DISPLAYCHANGE => app.find_monitors(),
            WM_POWERBROADCAST if matches!(w.0 as u32, PBT_APMSUSPEND | PBT_APMRESUMEAUTOMATIC) => {
                app.power.borrow_mut().pause();
                app.metrics.borrow_mut().pause();
                app.disks.pause();
                return Some(LRESULT(1));
            }
            // Windows shuts down: nothing may be left half written.
            WM_ENDSESSION if w.0 != 0 => app.close(),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

impl App {
    /// `local` is the folder for logs and results.
    pub fn start(
        settings: Settings,
        settings_file: SettingsFile,
        local: PathBuf,
        texts: Rc<Texts>,
        setup: SetupMode,
    ) -> Result<Rc<Self>> {
        let app = Rc::new(Self {
            settings: Rc::new(RefCell::new(settings)),
            settings_file,
            texts: RefCell::new(texts),
            painter: Rc::default(),
            window: OnceCell::new(),
            inbox: OnceCell::new(),
            tray: OnceCell::new(),
            desk: OnceCell::new(),
            hotkey: OnceCell::new(),
            service: RefCell::default(),
            reading: RefCell::default(),
            has_skipped_hardware: Cell::default(),
            power: RefCell::default(),
            metrics: RefCell::default(),
            disks: DiskMonitor::default(),
            connected: RefCell::default(),
            benchmark: Benchmark::new(Files(local)),
            alerts: RefCell::default(),
            log: RefCell::default(),
            updates: RefCell::default(),
            setup: RefCell::default(),
            settings_window: RefCell::default(),
            update_notice: RefCell::default(),
            error_question: RefCell::default(),
            is_driver_warning_shown: Cell::default(),
            message_opens_setup: Cell::default(),
            is_menu_open: Cell::default(),
        });

        let messages = Rc::new(Messages(Rc::downgrade(&app)));
        let window = Window::new(w!("HotCPU"), messages, WS_POPUP, WS_EX_TOOLWINDOW, (0, 0, 0, 0))?;
        let handle = window.handle();
        let _ = app.window.set(window);
        let _ = app.inbox.set(Inbox::new(handle));
        let _ = app.hotkey.set(RefCell::new(GlobalHotkey::new(handle)));
        app.find_monitors();

        let weak = Rc::downgrade(&app);
        let tray = Tray::new(move |event| {
            if let Some(app) = weak.upgrade() {
                app.on_tray(event);
            }
        })?;
        let _ = app.tray.set(tray);

        let weak = Rc::downgrade(&app);
        let on_desk = move |event| {
            if let Some(app) = weak.upgrade() {
                app.on_desk(event);
            }
        };
        let texts = Rc::clone(&app.texts.borrow());
        let values = app.first_values();
        let desk = Desk::new(Rc::clone(&app.settings), texts, Rc::clone(&app.painter), values, on_desk)?;
        let _ = app.desk.set(desk);

        app.apply_hotkey();
        app.apply_log();
        // SAFETY: the timer ends with the window.
        unsafe { SetTimer(Some(handle), MINUTE_TIMER, 60_000, None) };
        match setup {
            SetupMode::WhenNeeded => app.start_sensors(),
            // The setup starts the sensors after the installation, or closing its window does.
            mode => app.show_setup(mode),
        }
        Ok(app)
    }

    /// Releases the icons and the sensors. Can be called twice.
    pub fn close(&self) {
        // Its thread ends by itself, and the sensor processes with it.
        drop(self.service.take());
        drop(self.setup.take());
        drop(self.settings_window.take());
        if let Some(hotkey) = self.hotkey.get() {
            hotkey.borrow_mut().set(None);
        }
        if let Some(tray) = self.tray.get() {
            tray.show(Vec::new(), &self.settings.borrow());
        }
    }

    pub fn start_sensors(&self) {
        let Some(inbox) = self.inbox.get().cloned() else { return };
        let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf())).unwrap_or_default();
        // In the package it has a folder of its own.
        let places = [folder.join("sensors").join("hotcpu-sensors.exe"), folder.join("hotcpu-sensors.exe")];
        let sensors = places.iter().find(|path| path.exists()).unwrap_or(&places[0]);
        let interval = Duration::from_millis(self.settings.borrow().refresh_interval_ms.max(0) as u64);
        let service = Service::start(Monitor::new(sensors), interval, move |reading, has_skipped| {
            inbox.send(move |app| app.on_reading(reading, has_skipped));
        });
        *self.service.borrow_mut() = Some(service);
    }

    fn on_reading(self: &Rc<Self>, reading: Arc<Reading>, has_skipped_hardware: bool) {
        // A reading that was on its way when HotCPU closed.
        if self.service.borrow().is_none() {
            return;
        }
        let now = Utc::now();
        self.power.borrow_mut().record(Some(&reading), &self.settings.borrow(), &self.connected.borrow(), now);
        self.metrics.borrow_mut().record(&reading, now, self.settings.borrow().refresh_interval_ms);
        self.benchmark.record(&reading);
        *self.reading.borrow_mut() = Some(Arc::clone(&reading));
        self.show_icons();
        self.show_values();
        self.update_setup(&reading);
        self.warn_about_sensors(&reading, has_skipped_hardware);

        let alerts = self.alerts.borrow_mut().update(&reading, &self.settings.borrow(), now);
        let with_sound = self.settings.borrow().temperature_alert_sound;
        for alert in alerts {
            self.show_alert(&alert, with_sound);
        }
    }

    pub fn theme(&self) -> &'static Theme {
        Theme::find(&self.settings.borrow().theme_mode, theme::windows_is_light())
    }

    pub fn show_icons(&self) {
        let (Some(tray), Some(reading)) = (self.tray.get(), self.reading.borrow().clone()) else { return };
        let settings = self.settings.borrow();
        tray.show(tray::icons(&reading, &settings, &self.texts.borrow(), self.theme().is_dark), &settings);
    }

    fn first_values(&self) -> Values {
        Values {
            cpu: DeviceValues::default(),
            gpu: DeviceValues::default(),
            gpu_scale: Default::default(),
            needs_driver: false,
            power: self.power.borrow().snapshot(&self.settings.borrow()),
            power_devices: String::new(),
            memory: Default::default(),
            memory_history: Vec::new(),
            session: Session {
                now: Traffic::default(),
                peak_download: 0.0,
                downloaded_bytes: 0.0,
                uploaded_bytes: 0.0,
                download_history: Vec::new(),
                upload_history: Vec::new(),
            },
            disks: Vec::new(),
        }
    }

    /// Hands everything that is known to the widgets.
    pub fn show_values(&self) {
        let (Some(desk), Some(reading)) = (self.desk.get(), self.reading.borrow().clone()) else { return };
        let device = |metrics: DeviceMetrics| {
            let service = self.service.borrow();
            let history = service.as_ref().zip(metrics.load_identifier.as_ref()).map(|(s, id)| s.history(id));
            DeviceValues { metrics: Some(metrics), load_history: history.unwrap_or_default() }
        };
        let (cpu, gpu) = (device(DeviceMetrics::cpu(&reading)), device(DeviceMetrics::gpu(&reading)));
        let power = self.power.borrow().snapshot(&self.settings.borrow());
        let is_counted = |kind: &str| kind == "Cpu" || kind.starts_with("Gpu");
        let devices = reading.devices.iter().filter(|d| is_counted(&d.kind)).map(|d| d.name.as_str());
        let power_devices = devices.collect::<Vec<_>>().join("\n");
        let (memory, memory_history) = {
            let metrics = self.metrics.borrow();
            let (memory, history) = metrics.memory();
            (memory.clone(), history)
        };
        let session = self.metrics.borrow().session();
        desk.update(|values| {
            if let Some(current) = &gpu.metrics {
                if values.gpu.metrics.as_ref().is_none_or(|last| last.model != current.model) {
                    values.gpu_scale = Default::default();
                }
                values.gpu_scale.record(current, &reading);
            }
            (values.cpu, values.gpu, values.needs_driver) = (cpu, gpu, needs_driver(&reading));
            (values.power, values.power_devices) = (power, power_devices);
            (values.memory, values.memory_history, values.session) = (memory, memory_history, session);
        });

        if desk.is_visible(Slot::Disk)
            && let Some(inbox) = self.inbox.get().cloned()
        {
            let interval_ms = self.settings.borrow().refresh_interval_ms;
            self.disks.poll(reading, interval_ms, move |disks| {
                inbox.send(move |app| {
                    if let Some(desk) = app.desk.get() {
                        desk.update(|values| values.disks = disks);
                    }
                });
            });
        }
    }

    fn warn_about_sensors(self: &Rc<Self>, reading: &Reading, has_skipped_hardware: bool) {
        // Again only after the hardware worked in between.
        if has_skipped_hardware && !self.has_skipped_hardware.replace(has_skipped_hardware) {
            self.notify("Tray_Balloon_SkippedTitle", "Tray_Balloon_SkippedText");
        }
        self.has_skipped_hardware.set(has_skipped_hardware);
        if !needs_driver(reading) || self.is_driver_warning_shown.replace(true) || self.setup.borrow().is_some() {
            return;
        }
        if self.offers_setup(reading) {
            self.settings.borrow_mut().driver_setup_offered = true;
            self.save();
            self.show_setup(SetupMode::WhenNeeded);
        } else {
            self.notify("Tray_Balloon_SensorTitle", "Tray_Balloon_SensorText");
            self.message_opens_setup.set(true);
        }
    }

    /// Once: on the first start by hand that finds no driver, and not over a game or video.
    fn offers_setup(&self, reading: &Reading) -> bool {
        let at_sign_in = startup::is_started_by_windows();
        driver::should_offer_setup(&self.settings.borrow(), reading.cpu_status, driver::state(), at_sign_in)
            && !screens::is_fullscreen_program_active()
    }

    fn notify(&self, title: &str, text: &str) {
        let texts = Rc::clone(&self.texts.borrow());
        self.notify_text(texts.get(title), texts.get(text));
    }

    fn notify_text(&self, title: &str, text: &str) {
        self.message_opens_setup.set(false);
        if let Some(tray) = self.tray.get() {
            tray.notify(title, text, false);
        }
    }

    pub fn show_alert(&self, alert: &Alert, with_sound: bool) {
        let texts = Rc::clone(&self.texts.borrow());
        let degrees = self.settings.borrow().unit().text(alert.celsius.into(), &texts.culture);
        log::info("Tray", &format!("Temperature alert: {} at {:.1} °C", alert.device, alert.celsius));
        if let Some(tray) = self.tray.get() {
            self.message_opens_setup.set(false);
            // The sound comes from HotCPU, so that it is heard even while Windows holds messages
            // back, for example during a game.
            tray.notify(&texts.format("Alert_Title", &[&degrees]), &texts.format("Alert_Text", &[&alert.device]), true);
        }
        if with_sound {
            // SAFETY: no preconditions.
            let _ = unsafe { MessageBeep(MB_ICONHAND) };
        }
    }

    pub fn save(&self) {
        self.settings_file.save(&mut self.settings.borrow_mut());
    }

    fn on_desk(self: &Rc<Self>, event: desk::Event) {
        match event {
            desk::Event::Save => self.save(),
            desk::Event::ThemeChanged => {
                self.show_icons();
                if let Some(window) = &*self.settings_window.borrow() {
                    window.refresh_theme();
                }
            }
            desk::Event::ResetPower => {
                self.power.borrow_mut().reset(Utc::now());
                self.show_values();
            }
            desk::Event::ResetTraffic => {
                self.metrics.borrow_mut().reset_session(Utc::now());
                self.show_values();
            }
            desk::Event::SetUpDriver => self.run_command(Command::SetUpDriver),
        }
    }

    fn on_tray(self: &Rc<Self>, event: notification::Event) {
        match event {
            notification::Event::Open => self.run_command(Command::Settings),
            notification::Event::Menu(at) => self.show_menu(at),
            notification::Event::MessageClicked if self.message_opens_setup.get() => {
                self.run_command(Command::SetUpDriver);
            }
            notification::Event::MessageClicked => {}
        }
    }

    fn show_menu(self: &Rc<Self>, at: Point) {
        // A second right click comes while the first menu closes.
        if self.is_menu_open.replace(true) {
            return;
        }
        let texts = Rc::clone(&self.texts.borrow());
        let choice = menu::show(self.menu(&texts), at, Corner::BottomLeft, self.theme(), &texts, &self.painter);
        self.is_menu_open.set(false);
        match choice {
            Ok(Some(command)) => self.run_command(command),
            Ok(None) => {}
            Err(e) => log::error("Menu", "Showing the menu failed", &Problem::from(e)),
        }
    }

    fn menu(&self, texts: &Texts) -> Vec<Entry<Command>> {
        let settings = self.settings.borrow();
        let is_hidden = self.desk.get().is_some_and(|desk| desk.is_hidden());
        let mut entries = Vec::new();
        let status = self.reading.borrow().as_ref().map(|reading| reading.cpu_status);
        match status {
            Some(CpuStatus::ElevationRequired) => {
                entries.push(Entry::new(texts.get("Tray_Menu_RestartAsAdmin"), Command::SetUpDriver));
            }
            Some(CpuStatus::DriverMissing) => {
                entries.push(Entry::new(texts.get("Tray_Menu_InstallPawnIo"), Command::SetUpDriver));
            }
            _ => {}
        }
        if self.has_skipped_hardware.get() {
            entries.push(Entry::new(texts.get("Tray_Menu_RetrySensors"), Command::RetrySensors));
        }
        if !entries.is_empty() {
            entries.push(Entry::Separator);
        }

        let widget = |slot: &Slot| {
            let is_shown = settings.is_shown(*slot);
            let name = texts.get(&format!("Widget_{}", slot.name())).to_owned();
            Entry::checked(name, is_shown, Command::ShowWidget(*slot, !is_shown))
        };
        let mut widgets: Vec<_> = Slot::ALL.iter().map(widget).collect();
        let hotkey = self.hotkey.get().and_then(|hotkey| hotkey.borrow().active());
        widgets.push(Entry::Separator);
        widgets.push(Entry::Item(Item {
            text: texts.get(if is_hidden { "Tray_Menu_ShowWidgets" } else { "Tray_Menu_HideWidgets" }).into(),
            shortcut: hotkey.map(|hotkey| hotkey.to_string()).unwrap_or_default(),
            is_checked: false,
            is_enabled: Slot::ALL.iter().any(|slot| settings.is_shown(*slot)),
            action: Command::HideWidgets,
        }));
        // Also here and not only in Settings: widgets that let clicks through have no menu of their
        // own to turn it off again.
        let lets_through = settings.widget_click_through;
        widgets.push(Entry::checked(texts.get("Widget_ClickThrough"), lets_through, Command::ClickThrough));

        entries.extend([
            Entry::Menu(texts.get("Widget_Desktop").into(), widgets),
            Entry::new(texts.get("Tray_Menu_Benchmark"), Command::Benchmark),
            Entry::new(texts.get("Tray_Menu_Settings"), Command::Settings),
            Entry::Separator,
            Entry::new(texts.get("Tray_Menu_Exit"), Command::Exit),
        ]);
        entries
    }

    fn run_command(self: &Rc<Self>, command: Command) {
        log::info("Menu", &format!("{command:?}"));
        match command {
            Command::SetUpDriver => self.show_setup(SetupMode::WhenNeeded),
            Command::RetrySensors => {
                if let Some(service) = &*self.service.borrow() {
                    service.retry();
                }
            }
            Command::ShowWidget(slot, is_shown) => {
                if let Some(desk) = self.desk.get()
                    && let Err(e) = desk.set_shown(slot, is_shown)
                {
                    log::error("Tray", "Showing a widget failed", &Problem::from(e));
                }
                self.show_values();
            }
            Command::HideWidgets => self.toggle_widgets(),
            Command::ClickThrough => {
                {
                    let settings = &mut *self.settings.borrow_mut();
                    settings.widget_click_through = !settings.widget_click_through;
                }
                self.save();
                self.apply_to_desk();
                if let Some(window) = &*self.settings_window.borrow() {
                    window.show_click_through(self.settings.borrow().widget_click_through);
                }
            }
            // SAFETY: ends the message loop of this thread.
            Command::Exit => unsafe { PostQuitMessage(0) },
            Command::Benchmark => self.start_benchmark(),
            Command::Settings => self.show_settings(),
        }
    }

    /// Opens the benchmark, or says why that does not work.
    pub fn start_benchmark(self: &Rc<Self>) {
        let Some(inbox) = self.inbox.get().cloned() else { return };
        let Some(program) = benchmark_program() else {
            let texts = Rc::clone(&self.texts.borrow());
            let text = format!(
                "{}\n\ncd benchmark\ncargo build --release\ntarget\\release\\hotcpu-benchmark.exe → benchmark\\",
                texts.get("Bench_NotFound")
            );
            return crate::start::tell(&texts, &text, texts.get("Bench_NotFound_Title"), MB_ICONWARNING);
        };
        let request = Request {
            program,
            version: crate::start::version(),
            language: self.texts.borrow().language,
            theme: self.theme(),
            name: self.settings.borrow().benchmark_display_name.clone(),
        };
        self.benchmark.start(request, move |event| {
            inbox.send(move |app| {
                app.benchmark_changed();
                if let run::Event::Failed(problem) = event {
                    let texts = Rc::clone(&app.texts.borrow());
                    let text = texts.format("Bench_StartFailed", &[&problem.message]);
                    crate::start::tell(&texts, &text, "HotCPU Benchmark", MB_ICONERROR);
                }
            });
        });
        if let Some(reading) = &*self.reading.borrow() {
            self.benchmark.record(reading);
        }
        self.benchmark_changed();
    }

    fn benchmark_changed(&self) {
        if let Some(window) = &*self.settings_window.borrow() {
            window.benchmark_changed();
        }
    }

    fn toggle_widgets(&self) {
        if let Some(desk) = self.desk.get() {
            desk.set_hidden(!desk.is_hidden());
        }
    }

    pub fn apply_to_desk(&self) {
        if let Some(desk) = self.desk.get()
            && let Err(e) = desk.apply_settings()
        {
            log::error("Tray", "Changing the widgets failed", &Problem::from(e));
        }
    }

    pub fn apply_hotkey(&self) {
        let wanted = Hotkey::parse(&self.settings.borrow().widget_hotkey);
        let is_free = self.hotkey.get().is_some_and(|hotkey| hotkey.borrow_mut().set(wanted));
        if let (Some(wanted), false) = (wanted, is_free) {
            log::info("Tray", &format!("Shortcut {wanted} is taken by another program"));
            let text = self.texts.borrow().format("Hotkey_InUse", &[&wanted.to_string()]);
            self.notify_text("HotCPU", &text);
        }
    }

    pub fn apply_log(&self) {
        let window = self.window.get().map(Window::handle);
        let settings = self.settings.borrow();
        // SAFETY: a timer of this window.
        unsafe {
            if settings.log_enabled {
                SetTimer(window, LOG_TIMER, settings.log_interval_seconds.max(1) as u32 * 1000, None);
            } else {
                let _ = KillTimer(window, LOG_TIMER);
            }
        }
    }

    fn write_log(&self) {
        let Some(reading) = self.reading.borrow().clone() else { return };
        let (settings, now) = (self.settings.borrow(), DateTime::local());
        if !settings.log_enabled {
            return;
        }
        let mut log = self.log.borrow_mut();
        if let Some(entry) = log.entry(&reading, &settings, now)
            && let Some(warning) = log.write(&entry, &settings, now)
        {
            drop(log);
            drop(settings);
            self.notify("SettingsForm_Tab_Logging", warning);
        }
    }

    fn find_monitors(&self) {
        *self.connected.borrow_mut() = monitors::connected().into_iter().map(|monitor| monitor.id).collect();
    }

    fn every_minute(self: &Rc<Self>) {
        let is_busy = screens::is_fullscreen_program_active();
        let next = self.updates.borrow_mut().tick(&mut self.settings.borrow_mut(), Utc::now(), is_busy);
        self.go_on(next);
        if !is_busy && errors::reporter().is_some_and(|reporter| reporter.needs_permission()) {
            self.ask_about_errors();
        }
    }

    /// A small window in front of the others, with a text and two buttons.
    fn notice(
        self: &Rc<Self>,
        [title, text, accept, close]: [String; 4],
        link: Option<String>,
        enter_accepts: bool,
        on_event: fn(&Rc<Self>, Event),
    ) -> Option<Dialog> {
        let theme = self.theme();
        let is_right_to_left = self.texts.borrow().is_right_to_left();
        let options = Options { theme, is_right_to_left, width: 380, is_notice: true, enter_accepts };
        let mut blocks = vec![Block::Heading(title), Block::Text(text, theme.text)];
        blocks.extend(link.map(Block::Link));
        let content = Content { title: "HotCPU".into(), blocks, accept: Some(accept), close: Some(close) };
        let weak = Rc::downgrade(self);
        let dialog = Dialog::open(options, content, move |event| {
            if let Some(app) = weak.upgrade() {
                on_event(&app, event);
            }
        });
        dialog.inspect_err(|e| log::error("App", "Opening a window failed", &Problem::from(e.clone()))).ok()
    }

    fn show_update(self: &Rc<Self>) {
        if self.update_notice.borrow().is_some() {
            return;
        }
        let texts = Rc::clone(&self.texts.borrow());
        let text = |key: &str| texts.get(key).to_owned();
        let content = texts.format("Update_Text", &[&crate::start::version()]);
        let content = [text("Update_Title"), content, text("Update_Button"), text("Setup_NotNow")];
        let notice = self.notice(content, None, true, |app, event| {
            drop(app.update_notice.take());
            if event == Event::Accept {
                process::open(update::PRODUCT_PAGE);
            }
        });
        *self.update_notice.borrow_mut() = notice;
    }

    /// Whether errors may be sent from now on. Closing the window means no.
    fn ask_about_errors(self: &Rc<Self>) {
        let is_open = |notice: &RefCell<Option<Dialog>>| notice.borrow().is_some();
        if is_open(&self.error_question) || is_open(&self.update_notice) || self.setup.borrow().is_some() {
            return;
        }
        let texts = Rc::clone(&self.texts.borrow());
        let text = |key: &str| texts.get(key).to_owned();
        let keys = ["ErrorReport_Title", "ErrorReport_Text", "ErrorReport_Allow", "ErrorReport_Decline"];
        let notice = self.notice(keys.map(text), Some(text("ErrorReport_Details")), false, |app, event| {
            if event == Event::Link {
                return process::open(errors::DETAILS_PAGE);
            }
            drop(app.error_question.take());
            if let Some(reporter) = errors::reporter() {
                reporter.answer(event == Event::Accept, &mut app.settings.borrow_mut());
                app.save();
            }
        });
        *self.error_question.borrow_mut() = notice;
    }

    /// What the check for updates needs.
    pub fn go_on(self: &Rc<Self>, next: Next) {
        self.handle_update(next, None);
    }

    fn handle_update(self: &Rc<Self>, next: Next, package: Option<update::PackageUpdate>) {
        if next.save_settings {
            self.save();
        }
        // Keep manual checks on the Update page. If it was closed or the user
        // switched pages while waiting, still notify them of an available update.
        let shown_inline = next.tell.is_some_and(|found| {
            self.settings_window.borrow().as_ref().is_some_and(|window| window.show_update_result(found, package))
        });
        if next.show_window && !shown_inline {
            self.show_update();
        }
        if next.ask_store
            && let Some(inbox) = self.inbox.get().cloned()
        {
            std::thread::spawn(move || {
                let mut package = None;
                let answer = update::find().map(|result| {
                    result.map(|(version, item)| {
                        package = Some(item);
                        version
                    })
                });
                inbox.send(move |app| {
                    let is_busy = screens::is_fullscreen_program_active();
                    let next = app.updates.borrow_mut().answered(&mut app.settings.borrow_mut(), answer, is_busy);
                    app.handle_update(next, package);
                });
            });
        }
    }
}

pub fn benchmark_program() -> Option<PathBuf> {
    run::find_program(std::env::current_exe().ok()?.parent()?)
}

pub fn needs_driver(reading: &Reading) -> bool {
    matches!(reading.cpu_status, CpuStatus::DriverMissing | CpuStatus::ElevationRequired)
}
