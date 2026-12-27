//! From the command line to the running program.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use hotcpu_core::driver::setup::Relaunch;
use hotcpu_core::driver::{self, NO_ELEVATE, SetupMode, Start};
use hotcpu_core::errors::{self, About, Reporter};
use hotcpu_core::folders::{self, TRIAL, trial_arguments};
use hotcpu_core::log::{self, Problem};
use hotcpu_core::settings::{self, Settings, SettingsFile};
use hotcpu_core::startup;
use hotcpu_core::texts::Texts;
use hotcpu_core::time::Utc;
use hotcpu_ui::{dialog, splash};
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

use crate::app::App;
use crate::process::{self, AFTER_CRASH, OnlyOne, RESTARTED};

/// The same as in the C# program: the two never run together.
const ONLY_ONE: &str = r"Local\HotCPU_SingleInstance_Mutex";

/// Where HotCPU keeps its files.
struct Places {
    settings: PathBuf,
    /// For logs.
    local: PathBuf,
    is_trial: bool,
}

impl Places {
    fn find(args: &[String]) -> Self {
        let trial = args.iter().position(|a| a == TRIAL).and_then(|i| args.get(i + 1));
        match trial {
            Some(folder) => Self { settings: folder.into(), local: folder.into(), is_trial: true },
            None => Self { settings: folders::settings(), local: folders::local(), is_trial: false },
        }
    }
}

pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let places = Places::find(&args);
    let settings_file = places.settings.join("settings.json");

    let has = |name: &str| args.iter().any(|a| a == name);
    let wait = if has(RESTARTED) { Duration::from_secs(15) } else { Duration::ZERO };
    let name = if places.is_trial { format!("{ONLY_ONE}_Trial") } else { ONLY_ONE.into() };
    let Some(only_one) = OnlyOne::claim(&name, wait) else {
        if has(AFTER_CRASH) {
            return; // Both sensor processes start one, or the user was faster.
        }
        let settings = Settings::load(&settings_file, &settings::region());
        let texts = texts_for(&settings);
        return tell(&texts, texts.get("App_AlreadyRunning"), "HotCPU", MB_ICONINFORMATION);
    };

    log::start(places.local.join("hotcpu-debug.log"));
    let (settings_file, mut settings) = SettingsFile::open(settings_file, &settings::region());
    if !places.is_trial {
        let history = places.local.join("error-reports.json");
        errors::start(Reporter::new(&settings, about(), history, errors::send, Utc::now));
    }
    let start = Start::from_args(&args);
    if elevate(start, &mut settings, &settings_file) {
        return;
    }

    // SAFETY: nothing else has started COM on this thread.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let texts = Rc::new(texts_for(&settings));
    log::info("App", &format!("HotCPU {} started", version()));
    if let Some(at) = args.iter().position(|a| a == AFTER_CRASH) {
        let code = args.get(at + 1).map_or("?", String::as_str);
        log::warn("App", &format!("The copy before crashed with {code}"));
    }
    let setup = start.setup_mode(driver::is_administrator());
    // Someone in the middle of the setup is waiting for its window.
    if setup == SetupMode::WhenNeeded && !has(AFTER_CRASH) {
        splash::start();
    }
    match App::start(settings, settings_file, places.local, Rc::clone(&texts), setup) {
        Ok(app) => {
            run_messages();
            app.close();
            log::info("App", "HotCPU ended");
        }
        Err(e) => {
            log::error("App", "Starting failed", &Problem::from(e));
            let place = r"%LOCALAPPDATA%\HotCPU\hotcpu-debug.log";
            tell(&texts, &texts.format("App_StartFailed", &[place]), "HotCPU", MB_ICONERROR);
        }
    }
    if let Some(reporter) = errors::reporter() {
        reporter.flush(Duration::from_secs(3));
    }
    drop(only_one);
}

fn run_messages() {
    let mut message = MSG::default();
    // SAFETY: an ordinary message loop.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if !dialog::handles(&message) {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

/// PawnIO runs but only lets administrators in: asks for the rights before anything is shown. Says
/// whether another copy takes over.
fn elevate(start: Start, settings: &mut Settings, settings_file: &SettingsFile) -> bool {
    let is_administrator = driver::is_administrator();
    if !start.should_elevate(settings, is_administrator, driver::state(), startup::is_started_by_windows()) {
        return false;
    }
    log::info("App", "PawnIO needs Administrator rights; asking for them");
    match process::relaunch(&format!("{RESTARTED} {NO_ELEVATE}{}", trial_arguments()), true) {
        Relaunch::Started => true,
        Relaunch::Refused => {
            // Not again at every start.
            settings.auto_elevate_at_startup = false;
            settings_file.save(settings);
            false
        }
        Relaunch::Failed => false,
    }
}

/// In the language of the settings, or the one of Windows.
pub fn texts_for(settings: &Settings) -> Texts {
    let mut name = [0u16; 85];
    // SAFETY: the buffer is as long as said.
    let length = unsafe {
        let language = GetUserDefaultUILanguage();
        LCIDToLocaleName(language.into(), Some(&mut name), LOCALE_ALLOW_NEUTRAL_NAMES)
    };
    let windows = String::from_utf16_lossy(&name[..usize::try_from(length - 1).unwrap_or(0)]);
    Texts::for_setting(settings.language.as_deref(), &windows)
}

pub fn tell(texts: &Texts, text: &str, title: &str, icon: MESSAGEBOX_STYLE) {
    let mut style = MB_OK | icon;
    if texts.is_right_to_left() {
        style |= MB_RTLREADING | MB_RIGHT;
    }
    // SAFETY: the texts live for the length of the call.
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) };
}

/// As the user knows it: "1.15", or "1.15.1".
pub fn version() -> String {
    let version = env!("CARGO_PKG_VERSION");
    version.strip_suffix(".0").unwrap_or(version).into()
}

fn about() -> About {
    let mut windows = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    // SAFETY: the size says how much may be written.
    let _ = unsafe { RtlGetVersion(&raw mut windows) };
    let names = ["USERNAME", "USERDOMAIN", "COMPUTERNAME"];
    About {
        app_version: version(),
        windows_version: format!("{}.{}.{}.0", windows.dwMajorVersion, windows.dwMinorVersion, windows.dwBuildNumber),
        names: names.iter().filter_map(|name| std::env::var(name).ok()).collect(),
    }
}
