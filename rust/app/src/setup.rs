//! The one window for getting a CPU temperature: why the driver is needed, the progress of the
//! installation and the result. What happens is decided by [`DriverSetup`].

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hotcpu_core::driver::install::{self, Detail, InstallResult, Outcome};
use hotcpu_core::driver::setup::{Do, DriverSetup, Relaunch, Situation, Step};
use hotcpu_core::driver::{self, DriverState, NO_ELEVATE, REINSTALL_DRIVER, RELEASES_PAGE, SETUP_DRIVER, SetupMode};
use hotcpu_core::folders;
use hotcpu_core::log::{self, Problem};
use hotcpu_core::reading::Reading;
use hotcpu_core::texts::Texts;
use hotcpu_ui::dialog::{Block, Content, Dialog, Event, Options};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostQuitMessage, SetTimer};

use crate::app::{App, CHECK_TIMER};
use crate::process::{self, RESTARTED};

const CHECK_EVERY_MS: u32 = 500;
/// The driver may need a moment after its installation.
const CHECKS_FOR_DRIVER: u32 = 10;
const CHECKS_FOR_TEMPERATURE: u32 = 12;

/// The setup while its window is open.
pub struct Setup {
    steps: DriverSetup,
    dialog: Option<Dialog>,
    is_cancelled: Arc<AtomicBool>,
    /// Checks since the sensors were started, or before that.
    checks: u32,
    has_sensors: bool,
}

impl App {
    fn cpu_temperature(&self) -> Option<f32> {
        // Before the first reading, and while the sensors are stopped for the installation.
        self.service.borrow().as_ref()?;
        temperature(self.reading.borrow().as_ref()?)
    }

    fn situation(&self) -> Situation {
        Situation {
            driver: driver::state(),
            is_administrator: driver::is_administrator(),
            // Its process is started again after the installation.
            can_find_new_driver: true,
            cpu_temperature: self.cpu_temperature(),
        }
    }

    pub fn show_setup(self: &Rc<Self>, mode: SetupMode) {
        if let Some(setup) = &*self.setup.borrow() {
            if let Some(dialog) = &setup.dialog {
                dialog.activate();
            }
            return;
        }
        let now = self.situation();
        log::info("Setup", &format!("Opening; driver={:?}, isAdmin={}", now.driver, now.is_administrator));
        let (steps, next) = match mode {
            SetupMode::WhenNeeded => DriverSetup::begin(&now),
            mode => DriverSetup::resume(mode == SetupMode::Reinstall, &now),
        };

        let texts = Rc::clone(&self.texts.borrow());
        let options = Options {
            theme: self.theme(),
            is_right_to_left: texts.is_right_to_left(),
            width: 420,
            is_notice: false,
            enter_accepts: true,
        };
        let weak = Rc::downgrade(self);
        let content = self.describe(&steps, &texts);
        let dialog = Dialog::open(options, content, move |event| {
            if let Some(app) = weak.upgrade() {
                app.on_setup(event);
            }
        });
        match dialog {
            Ok(dialog) => {
                let dialog = Some(dialog);
                let setup = Setup { steps, dialog, is_cancelled: Arc::default(), checks: 0, has_sensors: false };
                *self.setup.borrow_mut() = Some(setup);
                self.go_on_with_setup(next);
            }
            Err(e) => {
                log::error("Setup", "Opening the setup window failed", &Problem::from(e));
                self.start_missing_sensors();
            }
        }
    }

    fn start_missing_sensors(&self) {
        if self.service.borrow().is_none() {
            self.start_sensors();
        }
    }

    fn on_setup(self: &Rc<Self>, event: Event) {
        match event {
            Event::Link => process::open(RELEASES_PAGE),
            Event::Accept => {
                let now = self.situation();
                self.change_setup(|steps| steps.proceed(&now));
            }
            Event::Close => {
                let Some(setup) = self.setup.take() else { return };
                if setup.steps.can_cancel() {
                    setup.is_cancelled.store(true, Ordering::Relaxed);
                }
                drop(setup);
                self.stop_checking();
                self.start_missing_sensors();
            }
        }
    }

    /// Goes to the next step, shows it and does what it asks for. Nothing happens after the window
    /// was closed.
    fn change_setup(self: &Rc<Self>, change: impl FnOnce(&mut DriverSetup) -> Do) {
        let Some(next) = self.setup.borrow_mut().as_mut().map(|setup| change(&mut setup.steps)) else { return };
        self.show_step();
        self.go_on_with_setup(next);
    }

    fn show_step(&self) {
        let texts = Rc::clone(&self.texts.borrow());
        let Some(content) = self.setup.borrow().as_ref().map(|setup| self.describe(&setup.steps, &texts)) else {
            return;
        };
        // Changing a window sends messages, but none that changes the setup: those are posted.
        if let Some(setup) = &*self.setup.borrow()
            && let Some(dialog) = &setup.dialog
        {
            dialog.set(content);
        }
    }

    fn go_on_with_setup(self: &Rc<Self>, next: Do) {
        let Some(inbox) = self.inbox.get().cloned() else { return };
        match next {
            Do::Nothing => {}
            Do::Relaunch { reinstall } => {
                let argument = if reinstall { REINSTALL_DRIVER } else { SETUP_DRIVER };
                let arguments = format!("{RESTARTED} {NO_ELEVATE} {argument}{}", folders::trial_arguments());
                // Waits for the approval; meanwhile the window keeps working.
                std::thread::spawn(move || {
                    let result = process::relaunch(&arguments, true);
                    inbox.send(move |app| app.on_relaunched(result));
                });
            }
            Do::Install => {
                // A driver that is in use can only be replaced after a restart of Windows.
                if driver::state() != DriverState::NotInstalled {
                    drop(self.service.take());
                }
                let is_cancelled = Arc::<AtomicBool>::default();
                if let Some(setup) = &mut *self.setup.borrow_mut() {
                    setup.is_cancelled = Arc::clone(&is_cancelled);
                }
                std::thread::spawn(move || {
                    let progress = inbox.clone();
                    let result = install::download_and_run(
                        move |part| {
                            progress.send(move |app| {
                                app.change_setup(|steps| {
                                    steps.downloaded(part);
                                    Do::Nothing
                                });
                            });
                        },
                        &is_cancelled,
                    );
                    let driver = driver::state();
                    inbox.send(move |app| app.change_setup(|steps| steps.installed(result, driver)));
                });
            }
            Do::Check => {
                if let Some(setup) = &mut *self.setup.borrow_mut() {
                    (setup.checks, setup.has_sensors) = (0, false);
                }
                let window = self.window.get().map(|window| window.handle());
                // SAFETY: a timer of our window.
                unsafe { SetTimer(window, CHECK_TIMER, CHECK_EVERY_MS, None) };
            }
        }
    }

    fn on_relaunched(self: &Rc<Self>, result: Relaunch) {
        if result != Relaunch::Started {
            return self.change_setup(|steps| {
                steps.relaunched(result);
                Do::Nothing
            });
        }
        // The user chose Administrator again: a later start by hand may ask for it, never one at
        // sign-in.
        if !self.settings.borrow().auto_elevate_at_startup {
            self.settings.borrow_mut().auto_elevate_at_startup = true;
            self.save();
        }
        // SAFETY: ends the message loop of this thread.
        unsafe { PostQuitMessage(0) };
    }

    fn stop_checking(&self) {
        let window = self.window.get().map(|window| window.handle());
        // SAFETY: a timer of our window; it may be gone already.
        let _ = unsafe { KillTimer(window, CHECK_TIMER) };
    }

    /// Runs twice a second while the setup waits for the first CPU temperature.
    pub fn check_setup(self: &Rc<Self>) {
        let step = self.setup.borrow_mut().as_mut().map(|setup| {
            setup.checks += 1;
            (setup.steps.step, setup.checks, setup.has_sensors)
        });
        let Some((Step::Checking, checks, has_sensors)) = step else { return self.stop_checking() };
        if !has_sensors {
            if checks > CHECKS_FOR_DRIVER || driver::state() == DriverState::Ready {
                if let Some(setup) = &mut *self.setup.borrow_mut() {
                    (setup.checks, setup.has_sensors) = (0, true);
                }
                let is_running = self.service.borrow().as_ref().map(|service| service.reload()).is_some();
                if !is_running {
                    self.start_sensors();
                }
            }
            return;
        }
        let temperature = self.cpu_temperature();
        if temperature.is_some() || checks > CHECKS_FOR_TEMPERATURE {
            self.stop_checking();
            self.change_setup(|steps| {
                steps.checked(temperature);
                Do::Nothing
            });
        }
    }

    /// The temperature may also appear by itself, and the text shows it.
    pub fn update_setup(self: &Rc<Self>, reading: &Reading) {
        if self.setup.borrow().is_some() {
            self.change_setup(|steps| {
                steps.on_reading(temperature(reading));
                Do::Nothing
            });
        }
    }

    fn describe(&self, setup: &DriverSetup, texts: &Texts) -> Content {
        let theme = self.theme();
        let text = |key: &str| texts.get(key).to_owned();
        let title = text("Setup_Title");
        let (mut heading, mut body, mut note) = (title.clone(), String::new(), String::new());
        let (mut accept, mut close, mut has_link) = (None, Some("Setup_Close"), false);
        match setup.step {
            Step::Offer => {
                if setup.driver == DriverState::NotRunning {
                    body = text("PawnIO_NotRunning") + "\n\n";
                }
                body += texts.get("Setup_Offer");
                note = text("Setup_Steps");
                if !driver::is_administrator() {
                    note = note + "\n\n" + texts.get("Setup_Approval");
                }
                (accept, close, has_link) = (Some("Setup_Install"), Some("Setup_NotNow"), true);
            }
            Step::NeedsAdministrator => {
                body = text("Setup_RestartText");
                (accept, close) = (Some("Setup_RestartButton"), Some("Setup_NotNow"));
            }
            Step::WaitingForApproval => heading = text("Setup_Waiting"),
            Step::Downloading => {
                heading = text("Tray_Menu_DownloadingPawnIo");
                close = Some("Common_Cancel");
            }
            Step::Installing => {
                heading = text("Tray_Menu_InstallingPawnIo");
                // The installer cannot be stopped halfway, and its result is still to come.
                close = None;
            }
            Step::Checking => heading = text("Setup_Checking"),
            Step::Done => {
                let unit = self.settings.borrow().unit();
                let degrees = self.cpu_temperature().map(|celsius| unit.text(celsius.into(), &texts.culture));
                heading = texts.format("Setup_Done", &[degrees.as_deref().unwrap_or("--")]);
                body = text("Setup_DoneText");
            }
            Step::RebootNeeded => body = text("PawnIO_Reboot"),
            Step::InstallFailed => {
                if let Some(problem) = &setup.install_problem {
                    (heading, body) = describe_problem(problem, texts);
                }
                (accept, has_link) = (Some("Setup_TryAgain"), true);
            }
            Step::NoReading => {
                body = text("Setup_NoReading");
                (accept, has_link) = (Some("Setup_TryAgain"), true);
            }
        }
        // Before the approval, so that nobody is surprised by the question for a password.
        if accept.is_some() && driver::needs_other_account() {
            note = (note + "\n\n" + texts.get("Setup_OtherAccount")).trim().to_owned();
        }

        let mut blocks = vec![Block::Heading(heading)];
        blocks.extend((!body.is_empty()).then_some(Block::Text(body, theme.text)));
        blocks.extend((!note.is_empty()).then_some(Block::Text(note, theme.dim_text)));
        if let Some(problem) = setup.relaunch_problem
            && !setup.is_busy()
        {
            let key = if problem == Relaunch::Refused { "Setup_Refused" } else { "Setup_RestartFailed" };
            blocks.push(Block::Text(text(key), theme.warning));
        }
        if setup.is_busy() {
            let is_measured = setup.step == Step::Downloading && setup.download_progress > 0.0;
            blocks.push(Block::Progress(is_measured.then_some(setup.download_progress)));
        }
        blocks.extend(has_link.then(|| Block::Link(text("Setup_ManualLink"))));
        Content { title, blocks, accept: accept.map(text), close: close.map(text) }
    }
}

fn temperature(reading: &Reading) -> Option<f32> {
    reading.has_cpu_temperature().then_some(reading.temperature)
}

fn describe_problem(result: &InstallResult, texts: &Texts) -> (String, String) {
    let detail = result.detail.as_ref().map(|detail| match detail {
        Detail::Text(key) => texts.get(key),
        Detail::Message(message) => message.as_str(),
    });
    let reason = detail.map(|detail| texts.format("PawnIO_Reason", &[detail]) + "\n\n").unwrap_or_default();
    let retry = texts.get("PawnIO_Retry");
    let heading = match result.outcome {
        Outcome::NotGenuine => "PawnIO_VerifyFailed",
        Outcome::InstallerFailed => "PawnIO_InstallerError",
        _ => "PawnIO_DownloadFailed",
    };
    let body = if result.outcome == Outcome::InstallerFailed {
        // The installer uses the error numbers of Windows: "net helpmsg <number>" explains them.
        let code = match result.exit_code {
            Some(code) => texts.format("PawnIO_ExitCode", &[&format!("{} (0x{code:X})", code as i32)]),
            None => texts.get("PawnIO_NoExitCode").to_owned(),
        };
        code + "\n" + if reason.is_empty() { "\n" } else { &reason } + retry
    } else {
        reason + retry
    };
    (texts.get(heading).to_owned(), body)
}
