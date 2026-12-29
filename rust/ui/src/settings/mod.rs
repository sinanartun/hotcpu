//! The Settings window. What the user changes counts when it is saved; only the theme, the look of
//! the widgets and the temperature unit show at once, and closing the window takes them back.

mod benchmark;
mod general;
mod logging;
mod publish;
mod sensors;
mod temperature;
mod tray_scene;
mod updates;
mod widgets;

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use hotcpu_core::benchmark::run::Benchmark;
use hotcpu_core::hotkey::Hotkey;
use hotcpu_core::log::{self, Problem};
use hotcpu_core::reading::Reading;
use hotcpu_core::sensor_log;
use hotcpu_core::settings::Settings;
use hotcpu_core::startup::{self, Change};
use hotcpu_core::texts::Texts;
use hotcpu_core::theme::{self, Color, Theme};
use hotcpu_core::update::Found;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, Result, h, w};

use crate::canvas::{Font, Rect};
use crate::controls::{BOLD, Backdrop, Border, Control, Look, Page, Role, Tone, with};
use crate::menu::colorref;
use crate::painter::Painter;
use crate::window::{Handler, Window};
use crate::{dialog, screens};

pub(crate) use publish::CLASS as PUBLISH_CLASS;

pub(crate) const CLASS: PCWSTR = w!("HotCPU.Settings");

const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_THICKFRAME.0 | WS_CLIPCHILDREN.0);
/// The inside and the smallest window, at 100% scaling.
const SIZE: (i32, i32) = (780, 580);
const MIN_SIZE: (f32, f32) = (640.0, 440.0);
const SIDEBAR: f32 = 196.0;
const BOTTOM_BAR: f32 = 60.0;
/// Where the rows of a page end at the smallest useful width.
const RIGHT_EDGE: f32 = 540.0;

const TIMER: usize = 1;
const COPIED_TIMER: usize = 2;
/// The page of the tray icons.
const TRAY: usize = 2;
const LOGGING: usize = 4;
/// The page of the benchmark.
const BENCHMARK: usize = 5;
const UPDATES: usize = 6;
/// Sent to itself, so that a button is finished with its click when its window goes.
const CLOSE: u32 = WM_APP + 1;
const ASK_RESTART: u32 = WM_APP + 2;
/// Windows answered whether HotCPU may start with it.
const STARTUP_KNOWN: u32 = WM_APP + 3;
const STARTUP_SET: u32 = WM_APP + 4;
/// Another thread has something for the page of the benchmark.
const ANSWERED: u32 = WM_APP + 5;

/// The program behind the window.
pub trait Host {
    /// The settings have changed and take effect now.
    fn changed(&self);
    fn save(&self);
    /// The window is done and can be dropped.
    fn closed(&self);
    fn restart(&self);
    fn reading(&self) -> Option<Arc<Reading>>;
    fn show_test_alert(&self, with_sound: bool);
    fn is_hotkey_free(&self, hotkey: Hotkey) -> bool;
    /// The answer comes with [`SettingsWindow::show_update_result`].
    fn check_for_updates(&self);
    fn set_up_driver(&self);
    fn benchmark(&self) -> Option<Benchmark>;
    fn has_benchmark(&self) -> bool;
    /// What it does comes with [`SettingsWindow::benchmark_changed`].
    fn start_benchmark(&self);
    /// Opens a page in the browser or the Store, or a folder.
    fn open(&self, address: &str);
}

pub struct Options {
    pub version: String,
    /// The CPU temperature is missing and the setup may help.
    pub offers_setup: bool,
    /// Without this HotCPU's start with Windows is left alone, for trials.
    pub controls_startup: bool,
}

pub struct SettingsWindow {
    window: Window,
    shell: Rc<Shell>,
}

struct Shell {
    window: Cell<HWND>,
    host: Rc<dyn Host>,
    settings: Rc<RefCell<Settings>>,
    options: Options,
    look: Rc<Look>,
    parts: OnceCell<Parts>,
    /// What closing without saving brings back.
    before: RefCell<Before>,
    is_saved: Cell<bool>,
    /// What to do when Windows has answered.
    restarts: Cell<bool>,
    focus: Cell<HWND>,
}

struct Parts {
    sidebar: Rc<Page>,
    bottom: Rc<Page>,
    save: Rc<Control>,
    navigation: Vec<Rc<Control>>,
    pages: Vec<Rc<Page>>,
    general: general::General,
    updates: updates::Updates,
    temperature: temperature::Temperature,
    tray_scene: tray_scene::TrayScene,
    tray: sensors::SensorList,
    widgets: widgets::Widgets,
    logging: logging::Logging,
    benchmark: benchmark::BenchmarkPage,
}

struct Before {
    theme: String,
    style: String,
    opacity: f64,
    scale: i32,
    use_fahrenheit: bool,
}

impl Before {
    fn of(settings: &Settings) -> Self {
        Self {
            theme: settings.theme_mode.clone(),
            style: settings.widget_style.clone(),
            opacity: settings.widget_opacity,
            scale: settings.widget_scale_percent,
            use_fahrenheit: settings.use_fahrenheit,
        }
    }

    /// Says whether anything was different.
    fn restore(&self, settings: &mut Settings) -> bool {
        let changed = settings.clone();
        settings.theme_mode.clone_from(&self.theme);
        settings.widget_style.clone_from(&self.style);
        settings.widget_opacity = self.opacity;
        settings.widget_scale_percent = self.scale;
        settings.use_fahrenheit = self.use_fahrenheit;
        *settings != changed
    }
}

/// What the pages need while they are built.
struct Builder<'a> {
    shell: &'a Rc<Shell>,
    owner: Weak<Shell>,
    look: &'a Rc<Look>,
}

impl Builder<'_> {
    fn text(&self, key: &str) -> String {
        self.look.text(key).to_owned()
    }

    fn width(&self, text: &str) -> f32 {
        self.look.text_width(text, crate::controls::FONT)
    }

    /// Runs with the window after the user changed the control.
    fn on_change(&self, control: &Control, run: impl Fn(&Rc<Shell>, &Parts) + 'static) {
        control.on_change(with(&self.owner, move |shell: &Rc<Shell>| {
            if let Some(parts) = shell.parts.get() {
                run(shell, parts);
            }
        }));
    }
}

impl SettingsWindow {
    /// Opens it in the middle of the main screen.
    pub fn open(
        settings: Rc<RefCell<Settings>>,
        texts: Rc<Texts>,
        painter: Rc<Painter>,
        host: Rc<dyn Host>,
        options: Options,
    ) -> Result<Self> {
        let theme = Theme::find(&settings.borrow().theme_mode, theme::windows_is_light());
        let title = texts.get("SettingsForm_Title").to_owned();
        let mirrored =
            if texts.is_right_to_left() { WS_EX_LAYOUTRTL | WS_EX_NOINHERITLAYOUT } else { WINDOW_EX_STYLE(0) };
        let before = RefCell::new(Before::of(&settings.borrow()));
        let shell = Rc::new(Shell {
            window: Cell::default(),
            host,
            settings,
            options,
            look: Look::new(painter, texts, theme, 96),
            parts: OnceCell::new(),
            before,
            is_saved: Cell::default(),
            restarts: Cell::default(),
            focus: Cell::default(),
        });
        let screen = screens::all().first().map(|screen| screen.working).unwrap_or_default();
        let handler = Rc::clone(&shell) as Rc<dyn Handler>;
        let ex_style = WS_EX_CONTROLPARENT | mirrored;
        // On the main screen at once, so that Windows reports its DPI.
        let window = Window::new(CLASS, handler, STYLE, ex_style, (screen.x, screen.y, 100, 100))?;
        let this = Self { window, shell };
        let (handle, shell) = (this.window.handle(), &this.shell);
        shell.window.set(handle);
        // SAFETY: the window is ours.
        unsafe {
            let dpi = GetDpiForWindow(handle);
            drop(shell.look.change(theme, dpi as i32));
            SetWindowTextW(handle, &HSTRING::from(title))?;
            dialog::set_icon(handle);
            color_title(shell.window.get(), shell.look.theme());
            shell.build()?;

            // Small screens at 150% have less room than the window wants; the pages scroll.
            let mut size =
                RECT { left: 0, top: 0, right: shell.look.px(SIZE.0 as f32), bottom: shell.look.px(SIZE.1 as f32) };
            AdjustWindowRectExForDpi(&mut size, STYLE, false, ex_style, dpi)?;
            let width = (size.right - size.left).min(screen.width);
            let height = (size.bottom - size.top).min(screen.height);
            let (x, y) = (screen.x + (screen.width - width) / 2, screen.y + (screen.height - height) / 2);
            SetWindowPos(handle, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE)?;
            shell.arrange();
            // Where the keyboard is shows after its first use.
            SendMessageW(handle, WM_CHANGEUISTATE, Some(WPARAM(UIS_INITIALIZE as usize)), None);
            shell.show_page(0);
            let _ = ShowWindow(handle, SW_SHOW);
            SetTimer(Some(handle), TIMER, 1000, None);
        }
        shell.find_startup();
        this.activate();
        Ok(this)
    }

    pub fn activate(&self) {
        // SAFETY: the window is ours.
        unsafe {
            let _ = SetForegroundWindow(self.window.handle());
        }
    }

    /// The menu of a widget or Windows changed the theme.
    pub fn refresh_theme(&self) {
        self.shell.apply_theme();
    }

    /// The menu of the icon changed it.
    pub fn show_click_through(&self, is_on: bool) {
        if let Some(parts) = self.shell.parts.get() {
            parts.widgets.show_click_through(is_on);
        }
    }

    /// It was opened or closed, or a run has ended.
    pub fn benchmark_changed(&self) {
        if let Some(parts) = self.shell.parts.get() {
            parts.benchmark.refresh(&self.shell);
        }
    }

    pub fn show_update_result(&self, found: Found, package: Option<hotcpu_core::update::PackageUpdate>) -> bool {
        if let Some(parts) = self.shell.parts.get() {
            parts.updates.show_result(&self.shell, found, package);
            return unsafe { IsWindowVisible(parts.updates.check.handle()).as_bool() };
        }
        false
    }
}

impl Shell {
    fn build(self: &Rc<Self>) -> Result<()> {
        let builder = Builder { shell: self, owner: Rc::downgrade(self), look: &self.look };
        let page = |backdrop, border| Page::new(self.window.get(), &self.look, backdrop, border);

        let sidebar = page(Backdrop::Navigation, Border::End)?;
        sidebar.line("HotCPU", Font::semibold(13.0), Tone::Normal, 18.0, 16.0)?;
        let version = format!("v{}", self.options.version);
        sidebar.line(&version, Font::regular(8.25), Tone::Dim, 19.0, 41.0)?;

        let names = [
            ("SettingsForm_Tab_General", "⚙"),
            ("SettingsForm_Tab_Temperature", "🌡"),
            ("SettingsForm_Tab_Tray", "🖥"),
            ("SettingsForm_Tab_Widgets", "🧩"),
            ("SettingsForm_Tab_Logging", "📝"),
            ("SettingsForm_Tab_Benchmark", "⚡"),
            ("Update_Button", "↻"),
        ];
        let pages = (0..names.len()).map(|_| page(Backdrop::Page, Border::None)).collect::<Result<Vec<_>>>()?;
        let mut navigation = Vec::new();
        for (at, (name, sign)) in names.into_iter().enumerate() {
            let place = Rect::new(10.0, 74.0 + 44.0 * at as f32, 176.0, 40.0);
            let button = sidebar.navigation(self.look.text(name), sign, place)?;
            button.on_change(with(&builder.owner, move |shell: &Rc<Shell>| shell.show_page(at)));
            navigation.push(button);
        }

        let bottom = page(Backdrop::Header, Border::Top)?;
        let (save, cancel) = (builder.text("Common_Save"), builder.text("Common_Cancel"));
        let save_width = (self.look.text_width(&save, BOLD) + 24.0).max(96.0);
        let cancel_width = (builder.width(&cancel) + 20.0).max(90.0);
        // The places count from the end. First the button that is reached first with the Tab key.
        let cancel_place = Rect::new(18.0 + save_width + 10.0, 14.0, cancel_width, 32.0);
        let cancel = bottom.end_button(&cancel, Role::Normal, cancel_place)?;
        let save = bottom.end_button(&save, Role::Main, Rect::new(18.0, 14.0, save_width, 32.0))?;
        cancel.on_change(with(&builder.owner, |shell: &Rc<Shell>| shell.post(CLOSE)));
        save.on_change(with(&builder.owner, |shell: &Rc<Shell>| shell.save(false)));

        let parts = Parts {
            updates: updates::Updates::build(&builder, &pages[UPDATES])?,
            general: general::General::build(&builder, &pages[0])?,
            temperature: temperature::Temperature::build(&builder, &pages[1])?,
            tray_scene: tray_scene::TrayScene::build(
                &self.look,
                &pages[TRAY],
                Rect::new(10.0, 10.0, 540.0, tray_scene::HEIGHT),
            )?,
            tray: sensors::SensorList::for_tray(&builder, &pages[TRAY])?,
            widgets: widgets::Widgets::build(&builder, &pages[3])?,
            logging: logging::Logging::build(&builder, &pages[LOGGING])?,
            benchmark: benchmark::BenchmarkPage::build(&builder, &pages[BENCHMARK])?,
            sidebar,
            bottom,
            save,
            navigation,
            pages,
        };
        let _ = self.parts.set(parts);
        for part in self.parts.get().iter().flat_map(|parts| [&parts.sidebar, &parts.bottom]) {
            part.set_visible(true);
        }
        self.load()
    }

    /// Shows the values of the settings.
    fn load(self: &Rc<Self>) -> Result<()> {
        let Some(parts) = self.parts.get() else { return Ok(()) };
        let settings = self.settings.borrow().clone();
        parts.general.load(self, &settings);
        parts.updates.daily.set_checked(settings.check_for_updates);
        parts.temperature.load(&settings);
        parts.widgets.load(self, &settings)?;
        parts.logging.load(&settings);
        parts.benchmark.load(&settings);
        self.show_sensors();
        Ok(())
    }

    fn show_sensors(&self) {
        let (Some(parts), Some(reading)) = (self.parts.get(), self.host.reading()) else { return };
        let settings = self.settings.borrow().clone();
        parts.tray.show(&reading, &settings, &self.look.texts, &settings.tray_sensor_ids);
        parts.logging.sensors.show(&reading, &settings, &self.look.texts, &settings.log_sensor_ids);
    }

    fn show_page(&self, at: usize) {
        let Some(parts) = self.parts.get() else { return };
        parts.pages.iter().enumerate().for_each(|(i, page)| page.set_visible(i == at));
        parts.navigation.iter().enumerate().for_each(|(i, button)| button.set_active(i == at));
        parts.tray_scene.set_running(self.window.get(), at == TRAY);
        if at == BENCHMARK {
            parts.benchmark.refresh(self);
        }
    }

    fn arrange(&self) {
        let Some(parts) = self.parts.get() else { return };
        let mut size = RECT::default();
        // SAFETY: a plain question.
        let _ = unsafe { GetClientRect(self.window.get(), &mut size) };
        let sidebar = self.look.px(SIDEBAR);
        let bar = size.bottom - self.look.px(BOTTOM_BAR);
        let (right, bottom) = (size.right, size.bottom);
        parts.sidebar.move_to(RECT { left: 0, top: 0, right: sidebar, bottom });
        parts.bottom.move_to(RECT { left: sidebar, top: bar, right, bottom });
        for page in &parts.pages {
            page.move_to(RECT { left: sidebar, top: 0, right, bottom: bar });
        }
    }

    /// The settings have a new theme, or Windows has.
    fn apply_theme(&self) {
        let theme = Theme::find(&self.settings.borrow().theme_mode, theme::windows_is_light());
        self.change_look(theme, (self.look.scale() * 96.0).round() as i32);
        color_title(self.window.get(), self.look.theme());
    }

    fn change_look(&self, theme: &'static Theme, dpi: i32) {
        let old = self.look.change(theme, dpi);
        if let Some(parts) = self.parts.get() {
            [&parts.sidebar, &parts.bottom].into_iter().chain(&parts.pages).for_each(|page| page.refresh());
        }
        drop(old);
    }

    fn post(&self, message: u32) {
        // SAFETY: a message to our own window.
        let _ = unsafe { PostMessageW(Some(self.window.get()), message, WPARAM(0), LPARAM(0)) };
    }

    /// Saves the name for the leaderboard at once, but nothing else that is only shown until now.
    fn save_name(&self, name: &str) {
        let shown = {
            let mut settings = self.settings.borrow_mut();
            settings.benchmark_display_name = name.into();
            let shown = settings.clone();
            self.before.borrow().restore(&mut settings);
            shown
        };
        self.host.save();
        *self.settings.borrow_mut() = shown;
    }

    /// Asks Windows on another thread, because that can take a moment.
    fn ask_startup(&self, message: u32, ask: impl FnOnce() -> (usize, bool) + Send + 'static) {
        let window = self.window.get().0 as usize;
        std::thread::spawn(move || {
            let (change, is_on) = ask();
            // SAFETY: a window that is gone is refused.
            let _ = unsafe {
                PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(change), LPARAM(isize::from(is_on)))
            };
        });
    }

    fn find_startup(&self) {
        if self.options.controls_startup {
            self.ask_startup(STARTUP_KNOWN, || (0, startup::is_enabled()));
        }
    }

    /// Takes over all values. The file is written when Windows has answered.
    fn save(&self, restarts: bool) {
        let Some(parts) = self.parts.get() else { return };
        let wants_start = {
            // Asking the controls sends messages, so the settings are borrowed only afterwards.
            let mut settings = self.settings.borrow().clone();
            parts.logging.store(&mut settings);
            // An empty path returns to the default when the settings are saved.
            if settings.log_enabled
                && !settings.log_path.trim().is_empty()
                && sensor_log::check_path(&settings.log_path).is_err()
            {
                self.show_page(LOGGING);
                self.message(
                    self.look.text("SettingsForm_Logging_WriteFailed"),
                    self.look.text("SettingsForm_Tab_Logging"),
                    MB_OK | MB_ICONWARNING,
                );
                parts.logging.path.focus();
                return;
            }
            self.restarts.set(restarts);
            parts.save.set_enabled(false);
            parts.general.store(&mut settings);
            settings.check_for_updates = parts.updates.daily.is_checked();
            parts.temperature.store(&mut settings);
            parts.tray.store(&mut settings.tray_sensor_ids);
            parts.widgets.store(&mut settings);
            settings.benchmark_display_name = parts.benchmark.name();
            let wants_start = settings.start_with_windows;
            *self.settings.borrow_mut() = settings;
            wants_start
        };
        if !self.options.controls_startup {
            return self.finish(true, wants_start);
        }
        self.ask_startup(STARTUP_SET, move || {
            let change = startup::set_enabled(wants_start);
            (CHANGES.iter().position(|c| *c == change).unwrap_or(0), startup::is_enabled())
        });
    }

    fn startup_answered(&self, change: Change, is_on: bool) {
        let wanted = self.settings.borrow().start_with_windows;
        let problem = match change {
            Change::Done => None,
            Change::DisabledByUser => Some("Startup_BlockedByUser"),
            Change::DisabledByPolicy => Some("Startup_BlockedByPolicy"),
            Change::Failed => Some("Startup_Failed"),
        };
        if let Some(problem) = problem.filter(|_| wanted) {
            let title = self.look.text("SettingsForm_General_StartWithWindows");
            self.message(self.look.text(problem), title, MB_OK | MB_ICONWARNING);
        }
        self.finish(false, is_on);
    }

    fn finish(&self, is_trial: bool, starts_with_windows: bool) {
        if !is_trial {
            self.settings.borrow_mut().start_with_windows = starts_with_windows;
        }
        self.host.save();
        self.is_saved.set(true);
        self.host.changed();
        if self.restarts.get() { self.host.restart() } else { self.post(CLOSE) }
    }

    fn close(&self) {
        if !self.is_saved.get() && self.before.borrow().restore(&mut self.settings.borrow_mut()) {
            self.host.changed();
        }
        self.host.closed();
    }

    /// The language counts after a restart. Saves everything when the user wants that now.
    fn ask_restart(&self) {
        let text = |key| self.look.text(key);
        let question =
            format!("{}\n\n{}", text("SettingsForm_General_LanguageRestart"), text("SettingsForm_General_RestartNow"));
        if self.message(&question, "HotCPU", MB_YESNO | MB_ICONINFORMATION) == IDYES {
            self.save(true);
        }
    }

    fn message(&self, text: &str, title: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
        let direction = if self.look.is_right_to_left() { MB_RTLREADING | MB_RIGHT } else { MESSAGEBOX_STYLE(0) };
        let (text, title) = (HSTRING::from(text), HSTRING::from(title));
        // SAFETY: the texts live for the length of the call.
        unsafe { MessageBoxW(Some(self.window.get()), &text, &title, style | direction) }
    }

    /// Lets the user choose a color, starting from this one.
    fn choose_color(&self, now: Color) -> Option<Color> {
        // The colors that the user mixes stay for the next time.
        thread_local!(static MIXED: Cell<[COLORREF; 16]> = const { Cell::new([COLORREF(0x00ff_ffff); 16]) });
        let mut mixed = MIXED.get();
        let mut choice = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: self.window.get(),
            rgbResult: colorref(now),
            lpCustColors: mixed.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_ANYCOLOR,
            ..Default::default()
        };
        // SAFETY: everything lives for the length of the call.
        let is_chosen = unsafe { ChooseColorW(&mut choice) }.as_bool();
        MIXED.set(mixed);
        let [r, g, b, _] = choice.rgbResult.0.to_le_bytes();
        is_chosen.then_some(Color::rgb(r, g, b))
    }

    /// Asks for a file. The filter is "name|*.end|name|*.end".
    fn choose_file(&self, filter: &str, name: &str, is_new: bool) -> Option<std::path::PathBuf> {
        let filter: Vec<u16> = filter.split('|').flat_map(|part| part.encode_utf16().chain([0])).chain([0]).collect();
        let mut path = [0u16; 1024];
        for (to, from) in path.iter_mut().zip(name.encode_utf16().take(1000)) {
            *to = from;
        }
        let mut choice = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.window.get(),
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(path.as_mut_ptr()),
            nMaxFile: path.len() as u32,
            // Replaced by the end that the chosen filter names.
            lpstrDefExt: PCWSTR(h!("json").as_ptr()),
            Flags: OFN_EXPLORER | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
            ..Default::default()
        };
        choice.Flags |= if is_new { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST };
        // SAFETY: everything lives for the length of the call, and the buffer is as long as said.
        let is_chosen = unsafe { if is_new { GetSaveFileNameW(&mut choice) } else { GetOpenFileNameW(&mut choice) } };
        let length = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        is_chosen.as_bool().then(|| String::from_utf16_lossy(&path[..length]).into())
    }

    /// The Enter key presses the button that has the keyboard, and does nothing elsewhere.
    fn press_focused(&self) {
        // SAFETY: plain questions, and a message to a control.
        unsafe {
            let focus = GetFocus();
            let mut name = [0u16; 16];
            let length = GetClassNameW(focus, &mut name) as usize;
            let kind = GetWindowLongPtrW(focus, GWL_STYLE) as i32 & BS_TYPEMASK;
            if name[..length] == *w!("Button").as_wide() && (kind == BS_PUSHBUTTON || kind == BS_DEFPUSHBUTTON) {
                let _ = PostMessageW(Some(focus), BM_CLICK, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// Before Windows 11 only light or dark.
fn color_title(window: HWND, theme: &Theme) {
    let face = theme.gradient.map_or(theme.navigation, |(start, _)| start);
    let is_dark = BOOL::from(theme.is_dark);
    let values = [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, is_dark.0 as u32),
        (DWMWA_CAPTION_COLOR, colorref(face).0),
        (DWMWA_TEXT_COLOR, colorref(theme.text).0),
    ];
    for (name, value) in values {
        // SAFETY: the value lives for the length of the call; unknown names are refused.
        let _ = unsafe { DwmSetWindowAttribute(window, name, (&raw const value).cast(), 4) };
    }
}

const CHANGES: [Change; 4] = [Change::Done, Change::DisabledByUser, Change::DisabledByPolicy, Change::Failed];

impl Handler for Shell {
    fn message(&self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match message {
            WM_COMMAND if l.0 == 0 || w.0 <= 2 => match MESSAGEBOX_RESULT(w.0 as u16 as i32) {
                // Windows sends the number of the button that has the keyboard, and ours have none.
                IDOK | MESSAGEBOX_RESULT(0) => self.press_focused(),
                IDCANCEL => self.post(CLOSE),
                _ => return None,
            },
            WM_CLOSE => self.post(CLOSE),
            CLOSE => self.close(),
            ASK_RESTART => self.ask_restart(),
            STARTUP_KNOWN => {
                if let Some(parts) = self.parts.get() {
                    parts.general.show_startup(l.0 != 0);
                }
            }
            STARTUP_SET => self.startup_answered(*CHANGES.get(w.0).unwrap_or(&Change::Failed), l.0 != 0),
            WM_TIMER if w.0 == TIMER => {
                if let Some(parts) = self.parts.get() {
                    parts.updates.poll(self);
                }
                self.show_sensors();
            }
            WM_TIMER if w.0 == COPIED_TIMER => {
                if let Some(parts) = self.parts.get() {
                    parts.benchmark.end_copied(self);
                }
            }
            WM_TIMER if w.0 == tray_scene::TIMER => {
                if let Some(parts) = self.parts.get() {
                    parts.tray_scene.tick(window);
                }
            }
            ANSWERED => {
                if let Some(parts) = self.parts.get() {
                    parts.benchmark.answered(self);
                }
            }
            WM_SIZE => self.arrange(),
            WM_GETMINMAXINFO => {
                // SAFETY: Windows points at the description for the length of this message.
                let info = unsafe { &mut *(l.0 as *mut MINMAXINFO) };
                info.ptMinTrackSize = POINT { x: self.look.px(MIN_SIZE.0), y: self.look.px(MIN_SIZE.1) };
            }
            WM_DPICHANGED => {
                self.change_look(self.look.theme(), (w.0 & 0xffff) as i32);
                // SAFETY: Windows points at the place it suggests for the length of this message.
                unsafe {
                    let place = *(l.0 as *const RECT);
                    let (width, height) = (place.right - place.left, place.bottom - place.top);
                    let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                    let _ = SetWindowPos(window, None, place.left, place.top, width, height, flags);
                }
                self.arrange();
            }
            WM_ACTIVATE if w.0 as u16 as u32 == WA_INACTIVE => {
                // SAFETY: no preconditions.
                unsafe {
                    let focus = GetFocus();
                    if IsChild(window, focus).as_bool() {
                        self.focus.set(focus);
                    }
                }
                return None;
            }
            WM_SETFOCUS => {
                let first = || self.parts.get().map(|parts| parts.navigation[0].handle());
                let focus = Some(self.focus.get()).filter(|focus| !focus.is_invalid()).or_else(first);
                // SAFETY: a control that is gone is refused.
                let _ = unsafe { SetFocus(focus) };
            }
            WM_ERASEBKGND => return Some(LRESULT(1)),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

fn report(context: &str, problem: impl Into<Problem>) {
    log::error("Settings", context, &problem.into());
}
