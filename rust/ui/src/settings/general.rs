//! The theme, the icon's font, the language, starting with Windows, updates and the settings file.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use hotcpu_core::errors;
use hotcpu_core::log::Problem;
use hotcpu_core::settings::Settings;
use hotcpu_core::temperature::{CELSIUS, Level};
use hotcpu_core::texts::LANGUAGES_IN_ORDER;
use hotcpu_core::theme::{self, Color, Theme};
use hotcpu_core::tray::MAIN;
use hotcpu_core::update::{self, Found};
use hotcpu_core::{backup, text};
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SENGLISHDISPLAYNAME};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result};

use super::temperature::{choose_on_click, to_argb};
use super::{ASK_RESTART, Before, Builder, Parts, Shell, report};
use crate::canvas::{Align, Canvas, Rect, UserFont};
use crate::controls::{BOLD, CardState, Control, FONT, Page, Role, Tone};

const X: f32 = 20.0;
const FONT_SIZES: [i32; 6] = [10, 12, 13, 14, 15, 16];
/// Milliseconds, closer together where the difference is felt most.
const INTERVALS: [i32; 16] =
    [250, 500, 750, 1000, 1500, 2000, 2500, 3000, 4000, 5000, 10_000, 15_000, 20_000, 30_000, 45_000, 60_000];

pub(super) struct General {
    page: Rc<Page>,
    interval: (Rc<Control>, Rc<Control>),
    font_size: (Rc<Control>, Rc<Control>),
    font: Rc<Control>,
    fonts: Vec<String>,
    themes: Vec<(&'static str, Rc<Control>)>,
    light_text: Rc<Control>,
    dark_text: Rc<Control>,
    language: Rc<Control>,
    /// The language that HotCPU runs in, and whether the user was asked about a restart.
    running_language: Cell<usize>,
    was_asked: Cell<bool>,
    starts_with_windows: Rc<Control>,
    shows_temperature: Rc<Control>,
    checks_for_updates: Rc<Control>,
    check_now: Rc<Control>,
    update_status: (Rc<Control>, Rc<Control>),
    /// Of the status and its link.
    status_place: Rect,
    sends_errors: Rc<Control>,
}

impl General {
    pub fn build(builder: &Builder, page: &Rc<Page>) -> Result<Self> {
        let look = builder.look;
        let text = |key| look.text(key);
        // The same column as the inputs below, with the value beside the slider.
        let slider = |key, y: f32| {
            page.label(text(key), X, y)?;
            let slider = page.slider(text(key), Rect::new(170.0, y - 5.0, 250.0, 28.0))?;
            let value = page.paragraph("", FONT, Tone::Normal, Rect::new(428.0, y, 90.0, 20.0))?;
            Ok::<_, windows::core::Error>((slider, value))
        };
        let interval = slider("SettingsForm_General_RefreshInterval", 20.0)?;
        builder.on_change(&interval.0, |shell, parts| parts.general.show_interval(shell));
        let font_size = slider("SettingsForm_General_FontSize", 60.0)?;
        builder.on_change(&font_size.0, |shell, parts| {
            shell.settings.borrow_mut().font_size = parts.general.font_size.0.stop();
            parts.general.show_font_size();
            shell.host.changed();
        });

        page.label(text("SettingsForm_General_TrayFont"), X, 100.0)?;
        let host = Rc::clone(&builder.shell.host);
        let settings = Rc::clone(&builder.shell.settings);
        let sample = move |c: &Canvas, font: &str, room: Rect| {
            let reading = host.reading();
            let (value, color) = sample(reading.as_deref(), &settings.borrow());
            let font = UserFont { family: font, pixels: 11.0 * 96.0 / 72.0, is_bold: false, is_italic: false };
            let (x, y) = room.center();
            c.text_around(&value, &font, color, x, y);
        };
        let font = page.combo(170.0, 94.0, 220.0, Some(Box::new(sample)))?;
        font.set_open_width(270.0);
        let fonts = installed_fonts();
        font.add_choices(fonts.iter().map(String::as_str));

        page.label(text("SettingsForm_General_Theme"), X, 140.0)?;
        let gallery = page.gallery(Rect::new(X, 162.0, 520.0, 148.0), 96.0, 60.0)?;
        let mut themes = Vec::new();
        for id in theme::names() {
            let label = theme::label(id, &look.texts).to_owned();
            let active = Rc::clone(look);
            let draw = move |c: &Canvas, area: Rect, state: &CardState| {
                draw_theme(c, area, state, id, &label, active.theme());
            };
            let card = gallery.card(theme::label(id, &look.texts), Box::new(draw))?;
            builder.on_change(&card, move |shell, parts| parts.general.choose_theme(shell, id));
            themes.push((id, card));
        }

        let mut y = 318.0;
        page.label(text("SettingsForm_General_TextColorLight"), X, y)?;
        let light_text = page.color(text("SettingsForm_General_TextColorLight"), 170.0, y - 4.0)?;
        let name = text("SettingsForm_General_TextColorDark");
        page.label(name, 272.0, y)?;
        let dark_text = page.color(name, (272.0 + builder.width(name) + 4.0).max(422.0), y - 4.0)?;
        [&light_text, &dark_text].into_iter().for_each(|button| choose_on_click(builder, button));
        y += 36.0;

        page.label(text("SettingsForm_General_Language"), X, y)?;
        let language = page.combo(170.0, y - 6.0, 240.0, None)?;
        language.add_choices([text("SettingsForm_General_LanguageAuto")]);
        let names: Vec<String> = LANGUAGES_IN_ORDER.iter().map(|code| language_name(code)).collect();
        language.add_choices(names.iter().map(String::as_str));
        builder.on_change(&language, |shell, parts| parts.general.language_changed(shell));
        page.line(text("SettingsForm_General_LanguageRestart"), FONT, Tone::Dim, X + 5.0, y + 28.0)?;
        y += 52.0;

        let starts_with_windows = page.check(text("SettingsForm_General_StartWithWindows"), X, y)?;
        let shows_temperature = page.check(text("SettingsForm_General_ShowTrayTemperature"), X, y + 25.0)?;
        let checks_for_updates = page.check(text("SettingsForm_General_CheckForUpdates"), X, y + 50.0)?;
        y += 78.0;
        let check_now = page.button(text("Update_CheckNow"), Role::Normal, X, y, 130.0)?;
        builder.on_change(&check_now, |shell, parts| {
            parts.general.check_now.set_enabled(false);
            parts.general.show_status(shell, shell.look.text("Update_Checking"), false);
            shell.host.check_for_updates();
        });
        let left = X + (builder.width(text("Update_CheckNow")) + 20.0).max(130.0) + 10.0;
        let status_place = Rect::new(left, y, 520.0 - left, 28.0);
        let status = page.paragraph("", FONT, Tone::Normal, status_place)?;
        let store = page.link(text("Update_OpenStore"), left, y)?;
        store.set_visible(false);
        builder.on_change(&store, |shell, _| shell.host.open(update::PRODUCT_PAGE));
        y += 46.0;

        let sends_errors = page.check(text("SettingsForm_General_SendErrorReports"), X, y)?;
        let details = page.link(text("ErrorReport_Details"), X + 18.0, y + 23.0)?;
        builder.on_change(&details, |shell, _| shell.host.open(errors::DETAILS_PAGE));
        y += 57.0;

        page.heading(text("SettingsForm_Backup_Title"), X, y)?;
        y += 24.0;
        let (save, load) = (text("SettingsForm_Backup_Save"), text("SettingsForm_Backup_Load"));
        let second = X + (builder.width(save) + 20.0).max(130.0) + 10.0;
        let save = page.button(save, Role::Normal, X, y, 130.0)?;
        builder.on_change(&save, |shell, _| save_backup(shell));
        let load = page.button(load, Role::Normal, second, y, 130.0)?;
        builder.on_change(&load, load_backup);
        page.set_height(y + 42.0);

        Ok(Self {
            page: Rc::clone(page),
            interval,
            font_size,
            font,
            fonts,
            themes,
            light_text,
            dark_text,
            language,
            running_language: Cell::new(language_index(&builder.shell.settings.borrow())),
            was_asked: Cell::default(),
            starts_with_windows,
            shows_temperature,
            checks_for_updates,
            check_now,
            update_status: (status, store),
            status_place,
            sends_errors,
        })
    }

    pub fn load(&self, shell: &Shell, settings: &Settings) {
        self.interval.0.set_stops(INTERVALS, settings.refresh_interval_ms);
        self.show_interval(shell);
        self.font_size.0.set_stops(FONT_SIZES, settings.font_size);
        self.show_font_size();
        let find = |name: &str| self.fonts.iter().position(|font| text::same(font, name));
        self.font.choose(find(&settings.tray_font_family).or_else(|| find("Segoe UI")).unwrap_or(0));
        self.show_theme(settings);
        self.light_text.set_color(Color::from_argb(settings.light_text_color));
        self.dark_text.set_color(Color::from_argb(settings.dark_text_color));
        self.language.choose(language_index(settings));
        self.starts_with_windows.set_checked(settings.start_with_windows);
        self.shows_temperature.set_checked(settings.show_tray_icon_temperature);
        self.checks_for_updates.set_checked(settings.check_for_updates);
        self.sends_errors.set_checked(settings.send_error_reports);
    }

    pub fn store(&self, settings: &mut Settings) {
        settings.refresh_interval_ms = self.interval.0.stop();
        settings.font_size = self.font_size.0.stop();
        if let Some(font) = self.font.choice().and_then(|at| self.fonts.get(at)) {
            settings.tray_font_family.clone_from(font);
        }
        settings.light_text_color = to_argb(self.light_text.color());
        settings.dark_text_color = to_argb(self.dark_text.color());
        // The first entry leaves it to Windows.
        let language = self.language.choice().and_then(|at| LANGUAGES_IN_ORDER.get(at.checked_sub(1)?));
        settings.language = language.map(|&code| code.into());
        settings.start_with_windows = self.starts_with_windows.is_checked();
        settings.show_tray_icon_temperature = self.shows_temperature.is_checked();
        settings.check_for_updates = self.checks_for_updates.is_checked();
        settings.send_error_reports = self.sends_errors.is_checked();
    }

    fn show_interval(&self, shell: &Shell) {
        let texts = &shell.look.texts;
        let seconds = texts.culture.custom(f64::from(self.interval.0.stop()) / 1000.0, 0, 3);
        self.interval.1.set_text(&texts.format("SettingsForm_General_SecondsValue", &[&seconds]));
    }

    fn show_font_size(&self) {
        self.font_size.1.set_text(&self.font_size.0.stop().to_string());
    }

    pub fn show_theme(&self, settings: &Settings) {
        for (id, card) in &self.themes {
            card.set_checked(id.eq_ignore_ascii_case(settings.theme_mode.trim()));
        }
    }

    fn choose_theme(&self, shell: &Shell, id: &str) {
        if shell.settings.borrow().theme_mode == id {
            return;
        }
        shell.settings.borrow_mut().theme_mode = id.into();
        self.show_theme(&shell.settings.borrow().clone());
        shell.apply_theme();
        shell.host.changed();
    }

    /// Asks once about a restart, after the list has closed.
    fn language_changed(&self, shell: &Shell) {
        if self.language.choice() != Some(self.running_language.get()) && !self.was_asked.replace(true) {
            shell.post(ASK_RESTART);
        }
    }

    pub fn show_startup(&self, is_on: bool) {
        self.starts_with_windows.set_checked(is_on);
    }

    pub fn show_update_result(&self, shell: &Shell, found: Found) {
        self.check_now.set_enabled(true);
        match found {
            // It has a window of its own.
            Found::Update => self.show_status(shell, "", false),
            Found::None => {
                let text = shell.look.texts.format("Update_None", &[&shell.options.version]);
                self.show_status(shell, &text, false);
            }
            Found::NoAnswer => self.show_status(shell, shell.look.text("Update_NoAnswer"), true),
        }
    }

    /// In the middle of the height of the button beside it.
    fn show_status(&self, shell: &Shell, text: &str, with_link: bool) {
        let (label, link) = &self.update_status;
        let room = self.status_place;
        let height = shell.look.text_height(text, FONT, room.w);
        let link_height = if with_link { 18.0 } else { 0.0 };
        let top = room.y + (room.h - height - link_height) / 2.0;
        label.set_text(text);
        self.page.put(label, Rect { y: top, h: height, ..room });
        let width = shell.look.text_width(shell.look.text("Update_OpenStore"), FONT) + 4.0;
        self.page.put(link, Rect::new(room.x, top + height, width, 18.0));
        link.set_visible(with_link);
    }
}

/// A theme in small: its colors above and its name below, in the colors of the current theme.
fn draw_theme(c: &Canvas, area: Rect, state: &CardState, id: &str, label: &str, active: &Theme) {
    const PREVIEW: f32 = 34.0;
    let theme = Theme::find(id, theme::windows_is_light());
    let area = area.inset(1.0, 1.0);
    let preview = Rect { h: PREVIEW, ..area };
    if id == theme::AUTO {
        let half = preview.w / 2.0;
        c.fill(Rect { w: half, ..preview }, 0.0, Theme::find("Light", false).header);
        c.fill(Rect { x: preview.x + half, w: half, ..preview }, 0.0, Theme::find("Dark", false).header);
    } else if let Some((start, end)) = theme.gradient {
        c.fill(preview, 0.0, crate::canvas::Paint::Linear(preview, 135.0, start, end));
    } else {
        c.fill(preview, 0.0, theme.header);
    }
    let (x, y) = preview.center();
    for (i, color) in [theme.accent, theme.temperature, theme.load, theme.clock].into_iter().enumerate() {
        c.ellipse(Rect::circle(x + (i as f32 - 1.5) * 13.0, y, 4.0), color);
    }
    let footer = Rect::new(area.x, preview.bottom(), area.w, area.h - PREVIEW);
    draw_card_label(c, area, footer, footer, state, label, active);
}

/// The face of a card behind its name, the name, and the frame.
pub(super) fn draw_card_label(
    c: &Canvas,
    area: Rect,
    face: Rect,
    label_place: Rect,
    state: &CardState,
    label: &str,
    theme: &Theme,
) {
    let color = match state {
        CardState { is_selected: true, .. } => {
            theme.header.blend(theme.accent, if theme.is_dark { 0.22 } else { 0.14 })
        }
        CardState { is_hot: true, .. } => theme.selection,
        _ => theme.surface,
    };
    c.fill(face, 0.0, color);
    let (font, text) = if state.is_selected { (BOLD, theme.accent) } else { (FONT, theme.text) };
    c.text_in(label, font, text, label_place, Align::Center);
    let (border, width) = if state.is_selected { (theme.accent, 2.0) } else { (theme.border, c.hairline()) };
    let half = if state.is_selected { 0.5 } else { c.pixel() / 2.0 };
    c.outline(area.inset(half, half), 0.0, border, width);
}

/// The value of the first sensor beside the clock, in the color of its level.
fn sample(reading: Option<&hotcpu_core::reading::Reading>, settings: &Settings) -> (String, Color) {
    let chosen = settings.tray_sensor_ids.first();
    let is_cpu = chosen.is_none_or(|id| id == MAIN);
    let sensors = reading.into_iter().flat_map(|r| &r.devices).flat_map(|d| d.sensors.iter().map(move |s| (d, s)));
    let found = sensors.filter(|(_, s)| s.value > 0.0).find(|(_, s)| Some(&s.identifier) == chosen);
    let (text, celsius, limits) = match found {
        Some((device, sensor)) => {
            let is_temperature = sensor.unit == CELSIUS;
            let value = f64::from(sensor.value);
            let shown = if is_temperature { settings.unit().from_celsius(value) } else { value };
            (format!("{}", shown.round_ties_even()), value, settings.limits_for(&device.kind))
        }
        None => match reading.filter(|r| is_cpu && r.has_cpu_temperature()) {
            Some(reading) => {
                let celsius = f64::from(reading.temperature);
                (settings.unit().from_celsius(celsius).round_ties_even().to_string(), celsius, settings.cpu_limits())
            }
            None => ("88".into(), 0.0, settings.cpu_limits()),
        },
    };
    let color = match limits.level(celsius) {
        Level::Critical => settings.critical_color,
        Level::Hot => settings.hot_color,
        Level::Warm => settings.warm_color,
        _ => settings.cool_color,
    };
    (text, Color::from_argb(color))
}

/// In the order of the alphabet.
fn installed_fonts() -> Vec<String> {
    unsafe extern "system" fn add(font: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, list: LPARAM) -> i32 {
        // SAFETY: Windows describes the font, and the list is the one passed below.
        unsafe {
            let name = &(*font).lfFaceName;
            let length = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            let name = String::from_utf16_lossy(&name[..length]);
            // Those with "@" are for vertical text.
            if !name.is_empty() && !name.starts_with('@') {
                (*(list.0 as *mut BTreeMap<String, String>)).insert(text::fold(&name), name);
            }
        }
        1
    }
    let mut fonts: BTreeMap<String, String> = BTreeMap::new();
    let every = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
    // SAFETY: the list outlives the call, and the device context of the screen is given back.
    unsafe {
        let dc = GetDC(None);
        EnumFontFamiliesExW(dc, &every, Some(add), LPARAM(&raw mut fonts as isize), 0);
        ReleaseDC(None, dc);
    }
    fonts.into_values().collect()
}

fn language_index(settings: &Settings) -> usize {
    let wanted = settings.language.as_deref().unwrap_or_default();
    LANGUAGES_IN_ORDER.iter().position(|code| code.eq_ignore_ascii_case(wanted)).map_or(0, |at| at + 1)
}

/// "German (Germany) [de-DE]".
fn language_name(code: &str) -> String {
    let mut name = [0u16; 128];
    // SAFETY: the buffer is as long as said.
    let length = unsafe { GetLocaleInfoEx(&HSTRING::from(code), LOCALE_SENGLISHDISPLAYNAME, Some(&mut name)) };
    match usize::try_from(length - 1) {
        Ok(length) if length > 0 => format!("{} [{code}]", String::from_utf16_lossy(&name[..length])),
        _ => code.into(),
    }
}

fn save_backup(shell: &Rc<Shell>) {
    let filter = format!("{}|*.json", shell.look.text("SettingsForm_Backup_Filter"));
    let Some(file) = shell.choose_file(&filter, "HotCPU-settings.json", true) else { return };
    let text = backup::export(&shell.settings.borrow());
    if let Err(e) = std::fs::write(file, text) {
        let message = format!("{}\n\n{e}", shell.look.text("SettingsForm_Backup_SaveFailed"));
        report("Saving the settings file failed", Problem::from(e));
        shell.message(&message, "HotCPU", MB_OK | MB_ICONWARNING);
    }
}

fn load_backup(shell: &Rc<Shell>, parts: &Parts) {
    let filter = format!("{}|*.json", shell.look.text("SettingsForm_Backup_Filter"));
    let Some(file) = shell.choose_file(&filter, "", false) else { return };
    let imported = backup::import_file(&file, &shell.settings.borrow());
    let Some(imported) = imported else {
        shell.message(shell.look.text("SettingsForm_Backup_Invalid"), "HotCPU", MB_OK | MB_ICONWARNING);
        return;
    };
    let question = shell.look.text("SettingsForm_Backup_Confirm");
    if shell.message(question, "HotCPU", MB_YESNO | MB_ICONQUESTION) != IDYES {
        return;
    }
    // Cancel must not bring the old ones back.
    *shell.before.borrow_mut() = Before::of(&imported);
    *shell.settings.borrow_mut() = imported;
    shell.host.save();
    parts.tray.forget();
    parts.logging.sensors.forget();
    if let Err(e) = shell.load() {
        report("Showing the loaded settings failed", e);
    }
    shell.apply_theme();
    shell.host.changed();
    parts.general.was_asked.set(false);
    parts.general.language_changed(shell);
}
