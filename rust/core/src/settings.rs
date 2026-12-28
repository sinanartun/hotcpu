//! The settings and their file, `settings.json`. The C# program reads and writes the same file, so
//! names, defaults and repairs have to stay the same.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::currency;
use crate::hotkey::Hotkey;
use crate::log;
use crate::temperature::{Limits, Unit};
use crate::text::{cut, fold, is_blank};
use crate::time::Utc;
use crate::widgets::{Slot, Style};
use crate::{files, folders, sensor_log};

pub const ALERT_SECONDS: (i32, i32) = (5, 600);
/// What one kWh may cost, in any currency.
pub const RATE: (f64, f64) = (0.0001, 100_000.0);
/// Range of the widget size in Settings (percent).
pub const WIDGET_SCALE: (i32, i32) = (75, 200);

/// A color as 0xAARRGGBB, stored as a signed number.
pub type Argb = i32;

const fn argb(color: u32) -> Argb {
    color as Argb
}

/// A widget's place and size on screen, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// One monitor's power draw. Entries for monitors that are not connected are kept but not counted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct MonitorPower {
    #[serde(deserialize_with = "or_empty")]
    pub id: String,
    #[serde(deserialize_with = "or_empty")]
    pub name: String,
    pub enabled: bool,
    pub watts: i32,
}

impl Default for MonitorPower {
    fn default() -> Self {
        Self { id: String::new(), name: String::new(), enabled: true, watts: 0 }
    }
}

/// Where the user put the widgets, by style and then by widget.
pub type Positions = BTreeMap<String, BTreeMap<String, Spot>>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Settings {
    pub refresh_interval_ms: i32,

    // CPU limits, also for sensors that are neither CPU nor GPU. Always in °C; fractions come from
    // limits that were typed in °F.
    pub warm_threshold: f64,
    pub hot_threshold: f64,
    pub critical_threshold: f64,
    // Missing in files from versions that had one set for both; those count for the GPU too.
    pub gpu_warm_threshold: Option<f64>,
    pub gpu_hot_threshold: Option<f64>,
    pub gpu_critical_threshold: Option<f64>,
    /// Only for the display: every stored temperature is in °C.
    pub use_fahrenheit: bool,

    pub temperature_alert_enabled: bool,
    pub temperature_alert_seconds: i32,
    pub temperature_alert_sound: bool,
    pub start_with_windows: bool,
    pub font_size: i32,
    pub show_tray_icon_temperature: bool,
    #[serde(deserialize_with = "or_empty")]
    pub tray_font_family: String,
    /// 0 regular, 1 bold, 2 italic, 3 both.
    pub tray_font_style: i32,
    /// Auto, Light or Dark.
    #[serde(deserialize_with = "or_empty")]
    pub theme_mode: String,
    pub light_text_color: Argb,
    pub dark_text_color: Argb,
    #[serde(deserialize_with = "without_nulls")]
    pub tray_sensor_ids: Vec<String>,
    /// Such as "de-DE"; the one of Windows when there is none.
    pub language: Option<String>,

    #[serde(deserialize_with = "or_empty")]
    pub benchmark_upload_url: String,
    #[serde(deserialize_with = "or_empty")]
    pub benchmark_display_name: String,

    pub log_enabled: bool,
    #[serde(deserialize_with = "or_empty")]
    pub log_path: String,
    pub log_interval_seconds: i32,
    /// CSV, JSON or TXT.
    #[serde(deserialize_with = "or_empty")]
    pub log_format: String,
    #[serde(deserialize_with = "without_nulls")]
    pub log_sensor_ids: Vec<String>,
    pub log_average: bool,
    pub log_min: bool,
    pub log_max: bool,

    pub cool_color: Argb,
    pub warm_color: Argb,
    pub hot_color: Argb,
    pub critical_color: Argb,
    pub use_gradient_colors: bool,

    /// Watts.
    pub cpu_tdp: i32,
    /// MHz.
    pub cpu_base_clock: i32,
    pub cpu_boost_clock: i32,

    // The X and Y values are from versions that kept one position for all styles. They move to
    // `widget_positions`; after that they are empty.
    pub show_cpu_widget: bool,
    pub cpu_widget_x: Option<i32>,
    pub cpu_widget_y: Option<i32>,
    pub show_gpu_widget: bool,
    pub gpu_widget_x: Option<i32>,
    pub gpu_widget_y: Option<i32>,
    pub show_cost_widget: bool,
    pub cost_widget_x: Option<i32>,
    pub cost_widget_y: Option<i32>,
    pub show_ram_widget: bool,
    pub ram_widget_x: Option<i32>,
    pub ram_widget_y: Option<i32>,
    pub show_network_widget: bool,
    pub network_widget_x: Option<i32>,
    pub network_widget_y: Option<i32>,
    pub show_disk_widget: bool,
    pub disk_widget_x: Option<i32>,
    pub disk_widget_y: Option<i32>,
    /// A widget without an entry for the current style is placed automatically. Negative positions
    /// are valid (monitors left of or above the main one).
    #[serde(deserialize_with = "positions")]
    pub widget_positions: Positions,
    /// The style in which the user last moved a widget; other styles follow its arrangement.
    pub arranged_widget_style: Option<String>,
    /// The disk to show; the Windows disk when there is none.
    pub disk_widget_disk_id: Option<String>,
    pub electricity_rate_per_kwh: f64,
    #[serde(deserialize_with = "or_empty")]
    pub currency_symbol: String,
    /// Tells apart the currencies that share a sign. Versions until 1.15 did not have it.
    pub currency_code: Option<String>,
    pub psu_efficiency_percent: i32,
    pub base_system_overhead_watts: i32,
    #[serde(deserialize_with = "without_nulls")]
    pub monitors: Vec<MonitorPower>,
    pub widget_top_most: bool,
    pub widget_locked: bool,
    /// Widgets ignore the mouse; clicks reach the window behind.
    pub widget_click_through: bool,
    /// Hides or shows all widgets, such as "Ctrl+Alt+H". Empty when off.
    #[serde(deserialize_with = "or_empty")]
    pub widget_hotkey: String,
    pub widget_opacity: f64,
    /// On top of the display scaling of Windows.
    pub widget_scale_percent: i32,
    #[serde(deserialize_with = "or_empty")]
    pub widget_style: String,
    pub enable_widget_animations: bool,
    pub pause_widgets_in_fullscreen: bool,

    /// Ask for Administrator rights at startup when PawnIO is in restricted mode. Turned off when the
    /// user declines, so that the question does not come at every start.
    pub auto_elevate_at_startup: bool,
    /// The setup window for the CPU temperature opened by itself once; it does not do that again.
    pub driver_setup_offered: bool,

    pub check_for_updates: bool,
    /// The last check that the Store answered.
    #[serde(deserialize_with = "time_or_none")]
    pub last_update_check_utc: Option<Utc>,
    /// The newer version that the user was told about; the window does not come again for it.
    pub offered_update: Option<String>,

    pub send_error_reports: bool,
    /// The user was asked about it; the window does not come again.
    pub error_reports_offered: bool,
}

/// What a setting has when the file does not name it.
impl Default for Settings {
    fn default() -> Self {
        Self {
            refresh_interval_ms: 1000,
            warm_threshold: 55.0,
            hot_threshold: 65.0,
            critical_threshold: 78.0,
            gpu_warm_threshold: None,
            gpu_hot_threshold: None,
            gpu_critical_threshold: None,
            use_fahrenheit: false,
            temperature_alert_enabled: false,
            temperature_alert_seconds: 30,
            temperature_alert_sound: false,
            start_with_windows: false,
            font_size: 14,
            show_tray_icon_temperature: true,
            tray_font_family: "Segoe UI".into(),
            tray_font_style: 0,
            theme_mode: "Auto".into(),
            light_text_color: argb(0xFF00_0000),
            dark_text_color: argb(0xFFFF_FFFF),
            tray_sensor_ids: Vec::new(),
            language: None,
            benchmark_upload_url: String::new(),
            benchmark_display_name: String::new(),
            log_enabled: false,
            log_path: default_log_path(),
            log_interval_seconds: 5,
            log_format: "CSV".into(),
            log_sensor_ids: Vec::new(),
            log_average: false,
            log_min: false,
            log_max: false,
            cool_color: argb(0xFF00_FFFF),
            warm_color: argb(0xFF00_FF00),
            hot_color: argb(0xFFFF_A500),
            critical_color: argb(0xFFFF_0000),
            use_gradient_colors: true,
            cpu_tdp: 125,
            cpu_base_clock: 3500,
            cpu_boost_clock: 5500,
            show_cpu_widget: false,
            cpu_widget_x: None,
            cpu_widget_y: None,
            show_gpu_widget: false,
            gpu_widget_x: None,
            gpu_widget_y: None,
            show_cost_widget: false,
            cost_widget_x: None,
            cost_widget_y: None,
            show_ram_widget: false,
            ram_widget_x: None,
            ram_widget_y: None,
            show_network_widget: false,
            network_widget_x: None,
            network_widget_y: None,
            show_disk_widget: false,
            disk_widget_x: None,
            disk_widget_y: None,
            widget_positions: Positions::new(),
            arranged_widget_style: None,
            disk_widget_disk_id: None,
            electricity_rate_per_kwh: currency::ALL[0].rate,
            currency_symbol: currency::ALL[0].sign.into(),
            currency_code: None,
            psu_efficiency_percent: 91,
            base_system_overhead_watts: 40,
            monitors: Vec::new(),
            widget_top_most: false,
            widget_locked: false,
            widget_click_through: false,
            widget_hotkey: String::new(),
            widget_opacity: 0.94,
            widget_scale_percent: 100,
            widget_style: "Bento".into(),
            enable_widget_animations: true,
            pause_widgets_in_fullscreen: true,
            auto_elevate_at_startup: true,
            driver_setup_offered: false,
            check_for_updates: true,
            last_update_check_utc: None,
            offered_update: None,
            send_error_reports: false,
            error_reports_offered: false,
        }
    }
}

/// Where the settings of the running program are kept.
pub struct SettingsFile {
    path: PathBuf,
    /// The user's settings are in the file, but it could not be read.
    is_unread: bool,
}

impl SettingsFile {
    /// How long a start waits for a file that another program is using.
    const PATIENCE: Duration = Duration::from_secs(3);

    /// Never fails: without a file that can be used, the settings are those of a first start.
    pub fn open(path: PathBuf, region: &str) -> (Self, Settings) {
        Self::open_within(Self::PATIENCE, path, region)
    }

    fn open_within(patience: Duration, path: PathBuf, region: &str) -> (Self, Settings) {
        let bytes = files::read(&path, patience);
        let is_unread = bytes.is_err();
        let read = bytes.map_err(log::Problem::from).and_then(|bytes| Settings::parse(&bytes.unwrap_or_default()));
        let read = read.unwrap_or_else(|problem| {
            let message = format!("Loading settings from {} failed; using defaults", path.display());
            log::error("Settings", &message, &problem);
            None
        });
        let mut settings = read.unwrap_or_else(|| Settings::for_first_start(region));
        settings.repair();
        (Self { path, is_unread }, settings)
    }

    /// Does nothing until the next start when the file could not be read: the defaults would replace
    /// everything that the user has set.
    pub fn save(&self, settings: &mut Settings) {
        if self.is_unread {
            settings.repair();
            log::warn("Settings", "Not saved, to keep the settings that could not be read at the start");
        } else {
            settings.save(&self.path);
        }
    }
}

impl Settings {
    /// For a first start. GPUs normally run hotter than CPUs.
    pub fn for_first_start(region: &str) -> Self {
        let mut settings = Self { use_fahrenheit: Unit::for_region(region) == Unit::Fahrenheit, ..Self::default() };
        settings.set_gpu_limits(Limits::new(60.0, 75.0, 85.0));
        settings
    }

    /// Never fails: a missing or damaged file gives the settings of a first start.
    pub fn load(path: &Path, region: &str) -> Self {
        SettingsFile::open(path.into(), region).1
    }

    fn parse(bytes: &[u8]) -> Result<Option<Self>, log::Problem> {
        let json = decode(bytes);
        if is_blank(&json) {
            return Ok(None);
        }
        // Through a `Value`, where the last one counts when a name comes twice, as in the C# program.
        match serde_json::from_str(&json)? {
            Value::Null => Ok(None),
            values @ Value::Object(_) => Ok(Some(serde_json::from_value(values)?)),
            _ => Err(log::Problem::new("Settings", "The file has no settings")),
        }
    }

    /// Writes a file next to the old one and then puts it in its place, so that the settings survive
    /// when HotCPU is ended in between. Never fails, but leaves a trace.
    pub fn save(&mut self, path: &Path) {
        self.repair();
        if let Err(problem) = self.write(path) {
            log::error("Settings", &format!("Saving settings to {} failed", path.display()), &problem);
        }
    }

    fn write(&self, path: &Path) -> Result<(), log::Problem> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut new = path.as_os_str().to_owned();
        new.push(".tmp");
        std::fs::write(&new, serde_json::to_string_pretty(self)?)?;
        if std::fs::rename(&new, path).is_err() {
            std::fs::copy(&new, path)?;
            let _ = std::fs::remove_file(&new);
        }
        Ok(())
    }

    /// The settings as a JSON object.
    pub(crate) fn to_value(&self) -> serde_json::Map<String, Value> {
        match serde_json::to_value(self) {
            Ok(Value::Object(object)) => object,
            _ => unreachable!("the settings are an object"),
        }
    }

    pub fn unit(&self) -> Unit {
        if self.use_fahrenheit { Unit::Fahrenheit } else { Unit::Celsius }
    }

    pub fn style(&self) -> Style {
        Style::parse(&self.widget_style)
    }

    pub fn cpu_limits(&self) -> Limits {
        Limits::new(self.warm_threshold, self.hot_threshold, self.critical_threshold)
    }

    pub fn set_cpu_limits(&mut self, limits: Limits) {
        (self.warm_threshold, self.hot_threshold, self.critical_threshold) = (limits.warm, limits.hot, limits.critical);
    }

    pub fn gpu_limits(&self) -> Limits {
        Limits::new(
            self.gpu_warm_threshold.unwrap_or(self.warm_threshold),
            self.gpu_hot_threshold.unwrap_or(self.hot_threshold),
            self.gpu_critical_threshold.unwrap_or(self.critical_threshold),
        )
    }

    pub fn set_gpu_limits(&mut self, limits: Limits) {
        self.gpu_warm_threshold = Some(limits.warm);
        self.gpu_hot_threshold = Some(limits.hot);
        self.gpu_critical_threshold = Some(limits.critical);
    }

    /// Limits for a kind of device such as "Cpu" or "GpuNvidia".
    pub fn limits_for(&self, kind: &str) -> Limits {
        if crate::text::contains(kind, "Gpu") { self.gpu_limits() } else { self.cpu_limits() }
    }

    /// Whether the user turned this widget on.
    pub fn is_shown(&self, slot: Slot) -> bool {
        match slot {
            Slot::Cpu => self.show_cpu_widget,
            Slot::Gpu => self.show_gpu_widget,
            Slot::Cost => self.show_cost_widget,
            Slot::Ram => self.show_ram_widget,
            Slot::Network => self.show_network_widget,
            Slot::Disk => self.show_disk_widget,
        }
    }

    pub fn set_shown(&mut self, slot: Slot, is_shown: bool) {
        *match slot {
            Slot::Cpu => &mut self.show_cpu_widget,
            Slot::Gpu => &mut self.show_gpu_widget,
            Slot::Cost => &mut self.show_cost_widget,
            Slot::Ram => &mut self.show_ram_widget,
            Slot::Network => &mut self.show_network_widget,
            Slot::Disk => &mut self.show_disk_widget,
        } = is_shown;
    }

    /// The user's own scale for the widgets (1 = 100%).
    pub fn widget_scale(&self) -> f32 {
        self.widget_scale_percent as f32 / 100.0
    }

    /// Where the user put this widget in the current style. The size is the one it had there, or
    /// nothing when it came from an older version.
    pub fn spot(&self, slot: Slot) -> Option<Spot> {
        self.widget_positions.get(self.style().name())?.get(slot.name()).copied()
    }

    pub fn set_spot(&mut self, slot: Slot, spot: Option<Spot>) {
        let style = self.style().name();
        if let Some(spot) = spot {
            self.widget_positions.entry(style.into()).or_default().insert(slot.name().into(), spot);
            self.arranged_widget_style = Some(style.into());
        } else if let Some(spots) = self.widget_positions.get_mut(style) {
            spots.remove(slot.name());
        }
    }

    /// The user's latest arrangement, in whichever style it was made. Empty when there is none.
    pub fn arranged_spots(&self) -> Vec<(Slot, Spot)> {
        let spots = self.arranged_widget_style.as_ref().and_then(|style| self.widget_positions.get(style));
        Slot::ALL.iter().filter_map(|&slot| Some((slot, *spots?.get(slot.name())?))).collect()
    }

    /// Puts the current style back to the default places. Positions in other styles stay. The latest
    /// arrangement is no longer followed either: it may be what made this style untidy.
    pub fn reset_spots(&mut self) {
        self.widget_positions.remove(self.style().name());
        self.arranged_widget_style = None;
    }

    /// Puts right what a damaged or edited file may contain, and moves on what older versions wrote.
    pub fn repair(&mut self) {
        fill(&mut self.tray_font_family, "Segoe UI");
        fill(&mut self.theme_mode, "Auto");
        // The benchmark program gets these on its command line.
        shorten(&mut self.benchmark_display_name, 64);
        shorten(&mut self.benchmark_upload_url, 2048);
        self.log_format = sensor_log::Format::parse(&self.log_format).name().into();
        if is_blank(&self.log_path) {
            self.log_path = default_log_path();
        }
        self.refresh_interval_ms = self.refresh_interval_ms.clamp(250, 60_000);
        self.log_interval_seconds = self.log_interval_seconds.clamp(1, 86_400);
        self.font_size = self.font_size.clamp(6, 72);

        for spots in self.widget_positions.values_mut() {
            for spot in spots.values_mut() {
                // Far beyond any monitor setup; keeps the arithmetic safe.
                const LIMIT: i32 = 100_000;
                spot.x = spot.x.clamp(-LIMIT, LIMIT);
                spot.y = spot.y.clamp(-LIMIT, LIMIT);
                spot.width = spot.width.clamp(0, LIMIT);
                spot.height = spot.height.clamp(0, LIMIT);
            }
        }
        self.move_old_positions();

        if !self.widget_opacity.is_finite() {
            self.widget_opacity = 0.94;
        }
        self.widget_opacity = self.widget_opacity.clamp(0.5, 1.0);
        self.widget_hotkey = Hotkey::parse(&self.widget_hotkey).map(|h| h.to_string()).unwrap_or_default();
        self.widget_scale_percent = self.widget_scale_percent.clamp(WIDGET_SCALE.0, WIDGET_SCALE.1);
        fill(&mut self.widget_style, "Bento");

        self.currency_symbol = self.currency_symbol.trim().into();
        fill(&mut self.currency_symbol, "$");
        shorten(&mut self.currency_symbol, 4);
        if !self.electricity_rate_per_kwh.is_finite() || self.electricity_rate_per_kwh <= 0.0 {
            self.electricity_rate_per_kwh = currency::ALL[currency::chosen(self).unwrap_or(0)].rate;
        }
        self.electricity_rate_per_kwh = self.electricity_rate_per_kwh.clamp(RATE.0, RATE.1);
        self.psu_efficiency_percent = self.psu_efficiency_percent.clamp(60, 100);
        self.base_system_overhead_watts = self.base_system_overhead_watts.clamp(0, 300);
        self.repair_monitors();

        self.temperature_alert_seconds = self.temperature_alert_seconds.clamp(ALERT_SECONDS.0, ALERT_SECONDS.1);
        self.set_gpu_limits(self.gpu_limits().repaired());
        self.set_cpu_limits(self.cpu_limits().repaired());
    }

    /// Nothing says in which style an old position was chosen. The current one keeps the widgets where
    /// they are when HotCPU is updated.
    fn move_old_positions(&mut self) {
        let old = [
            (Slot::Cpu, self.cpu_widget_x.take(), self.cpu_widget_y.take()),
            (Slot::Gpu, self.gpu_widget_x.take(), self.gpu_widget_y.take()),
            (Slot::Cost, self.cost_widget_x.take(), self.cost_widget_y.take()),
            (Slot::Ram, self.ram_widget_x.take(), self.ram_widget_y.take()),
            (Slot::Network, self.network_widget_x.take(), self.network_widget_y.take()),
            (Slot::Disk, self.disk_widget_x.take(), self.disk_widget_y.take()),
        ];
        for (slot, x, y) in old {
            let (Some(x), Some(y)) = (x, y) else { continue };
            // The first versions, which had only these widgets, wrote this for "no position".
            let none = matches!(slot, Slot::Cpu | Slot::Gpu | Slot::Cost) && (x, y) == (-1, -1);
            if !none && self.spot(slot).is_none() {
                self.set_spot(slot, Some(Spot { x, y, ..Spot::default() }));
            }
        }
    }

    fn repair_monitors(&mut self) {
        let mut seen = HashSet::new();
        self.monitors.retain_mut(|monitor| {
            monitor.id = monitor.id.trim().into();
            monitor.name = monitor.name.trim().into();
            monitor.watts = monitor.watts.clamp(0, 300);
            !monitor.id.is_empty() && seen.insert(fold(&monitor.id))
        });
    }
}

fn default_log_path() -> String {
    folders::documents().join("hotcpu").join("HotCPU_Log.csv").to_string_lossy().into_owned()
}

fn fill(text: &mut String, default: &str) {
    if is_blank(text) {
        *text = default.into();
    }
}

fn shorten(text: &mut String, max: usize) {
    text.truncate(cut(text, max).len());
}

/// The text of a file that may start with a byte order mark: some editors write one.
pub(crate) fn decode(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        String::from_utf16_lossy(&rest.as_chunks().0.iter().map(|b| unit(*b)).collect::<Vec<_>>())
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// `null` counts as empty.
fn or_empty<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

fn without_nulls<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    let list: Vec<Option<T>> = or_empty(d)?;
    Ok(list.into_iter().flatten().collect())
}

fn positions<'de, D: Deserializer<'de>>(d: D) -> Result<Positions, D::Error> {
    let styles: BTreeMap<String, Option<BTreeMap<String, Option<Spot>>>> = or_empty(d)?;
    let spots =
        |spots: BTreeMap<String, Option<Spot>>| spots.into_iter().filter_map(|(slot, s)| Some((slot, s?))).collect();
    Ok(styles.into_iter().filter_map(|(style, s)| Some((style, spots(s?)))).collect())
}

/// A time that cannot be read only means that the Store is asked again.
fn time_or_none<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Utc>, D::Error> {
    let text: Option<String> = Option::deserialize(d)?;
    Ok(text.and_then(|t| Utc::parse(&t)))
}

/// The user's region as Windows knows it, such as "TR".
#[cfg(windows)]
pub fn region() -> String {
    let mut name = [0u16; 16];
    // SAFETY: the buffer is as long as said.
    let length = unsafe { windows::Win32::Globalization::GetUserDefaultGeoName(&mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(length - 1).unwrap_or(0)])
}

/// Unknown on the systems that only run the tests.
#[cfg(not(windows))]
pub fn region() -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temperature::Level;
    use crate::testing::TempFolder;

    fn parse(json: &str) -> Settings {
        let folder = TempFolder::new();
        let path = folder.file("settings.json");
        std::fs::write(&path, json).unwrap();
        Settings::load(&path, "TR")
    }

    fn spot(x: i32, y: i32) -> Option<Spot> {
        Some(Spot { x, y, width: 100, height: 50 })
    }

    #[test]
    fn missing_empty_or_damaged_files_give_a_first_start() {
        let mut first = Settings::for_first_start("TR");
        first.repair();
        assert_eq!(Settings::load(&TempFolder::new().file("missing.json"), "TR"), first);
        for json in
            ["", "  \r\n", "null", "{ this is not valid json ", "[1]", r#"{"FontSize":"big"}"#, r#"{"FontSize":null}"#]
        {
            assert_eq!(parse(json), first, "{json}");
        }
        assert_eq!(first.gpu_limits(), Limits::new(60.0, 75.0, 85.0));
        assert!(Settings::for_first_start("US").use_fahrenheit);
    }

    #[test]
    fn values_are_kept_and_unknown_names_ignored() {
        let settings = parse(
            r#"{"RefreshIntervalMs":2000,"FromTheFuture":{"a":[1]},"TraySensorIds":["a","b"],"Language":"fr-FR","FontSize":9,"FontSize":20}"#,
        );
        assert_eq!((settings.refresh_interval_ms, settings.font_size), (2000, 20));
        assert_eq!((settings.tray_sensor_ids.len(), settings.language.as_deref()), (2, Some("fr-FR")));
        assert_eq!(parse("\u{feff}{\"FontSize\":20}").font_size, 20);
    }

    #[test]
    fn nulls_in_the_file_are_repaired() {
        let settings = parse(
            r#"{"TraySensorIds":null,"LogSensorIds":["a",null],"ThemeMode":"  ","TrayFontFamily":null,"Monitors":null,
                "WidgetPositions":{"Bento":null,"Gauge":{"Cpu":null,"Gpu":{"X":900000,"Width":-3}}},"LastUpdateCheckUtc":"soon"}"#,
        );
        assert!(settings.tray_sensor_ids.is_empty() && settings.monitors.is_empty());
        assert_eq!(settings.log_sensor_ids, ["a"]);
        assert_eq!((settings.theme_mode.as_str(), settings.tray_font_family.as_str()), ("Auto", "Segoe UI"));
        assert_eq!(settings.widget_positions["Gauge"].len(), 1);
        assert_eq!(settings.widget_positions["Gauge"]["Gpu"], Spot { x: 100_000, y: 0, width: 0, height: 0 });
        assert!(!settings.widget_positions.contains_key("Bento"));
        assert_eq!(settings.last_update_check_utc, None);
    }

    #[test]
    fn numbers_and_names_are_kept_in_range() {
        let settings = parse(
            r#"{"RefreshIntervalMs":0,"LogIntervalSeconds":-5,"LogFormat":" json ","ElectricityRatePerKwh":-5,"CurrencySymbol":"  ",
                "PsuEfficiencyPercent":25,"BaseSystemOverheadWatts":999,"WidgetHotkey":"ctrl+alt+h","WidgetScalePercent":900,
                "Monitors":[{"Id":"AOC-2402","Name":" CU34 ","Watts":999},{"Id":"  "},null,{"Id":"aoc-2402"},{"Id":"PHL","Enabled":false,"Watts":-5}]}"#,
        );
        assert_eq!((settings.refresh_interval_ms, settings.log_interval_seconds), (250, 1));
        assert_eq!((settings.log_format.as_str(), settings.widget_hotkey.as_str()), ("JSON", "Ctrl+Alt+H"));
        assert_eq!((settings.electricity_rate_per_kwh, settings.currency_symbol.as_str()), (0.18, "$"));
        assert_eq!((settings.psu_efficiency_percent, settings.base_system_overhead_watts), (60, 300));
        assert_eq!(settings.widget_scale_percent, 200);
        let monitors: Vec<_> =
            settings.monitors.iter().map(|m| (m.id.as_str(), m.name.as_str(), m.enabled, m.watts)).collect();
        assert_eq!(monitors, [("AOC-2402", "CU34", true, 300), ("PHL", "", false, 0)]);
    }

    #[test]
    fn old_file_keeps_its_limits_for_both_and_stays_in_celsius() {
        let folder = TempFolder::new();
        let path = folder.file("settings.json");
        std::fs::write(&path, r#"{"WarmThreshold":60,"HotThreshold":72,"CriticalThreshold":80}"#).unwrap();
        let mut settings = Settings::load(&path, "US");
        assert_eq!(settings.cpu_limits(), Limits::new(60.0, 72.0, 80.0));
        assert_eq!(settings.gpu_limits(), settings.cpu_limits());
        assert!(!settings.use_fahrenheit && !settings.temperature_alert_enabled);

        settings.set_cpu_limits(Limits::new(50.0, 60.0, 70.0));
        settings.save(&path);
        let settings = Settings::load(&path, "US");
        assert_eq!(settings.cpu_limits(), Limits::new(50.0, 60.0, 70.0));
        assert_eq!(settings.gpu_limits(), Limits::new(60.0, 72.0, 80.0));
        assert_eq!(settings.limits_for("GpuAmd").level(75.0), Level::Hot);
        assert_eq!(settings.limits_for("Storage").level(75.0), Level::Critical);
    }

    #[test]
    fn settings_from_1_15_survive_the_first_save_in_rust() {
        let folder = TempFolder::new();
        let path = folder.file("settings.json");
        let previous = r#"{
            "Language":"tr-TR", "ThemeMode":"Dark", "RefreshIntervalMs":2500,
            "CurrencySymbol":"₺", "ElectricityRatePerKwh":3.75,
            "WidgetStyle":"Gauge", "ArrangedWidgetStyle":"Gauge",
            "WidgetPositions":{"Gauge":{"Cpu":{"X":-400,"Y":60,"Width":200,"Height":100}}},
            "SendErrorReports":false, "ErrorReportsOffered":true
        }"#;
        std::fs::write(&path, previous).unwrap();
        let (file, mut settings) = SettingsFile::open(path.clone(), "US");
        file.save(&mut settings);
        let loaded = Settings::load(&path, "US");
        assert_eq!(loaded.language.as_deref(), Some("tr-TR"));
        assert_eq!(loaded.theme_mode, "Dark");
        assert_eq!(loaded.refresh_interval_ms, 2500);
        assert_eq!(loaded.currency_symbol, "₺");
        assert_eq!(loaded.electricity_rate_per_kwh, 3.75);
        assert_eq!(loaded.widget_style, "Gauge");
        let cpu = loaded.spot(Slot::Cpu).unwrap();
        assert_eq!((cpu.x, cpu.y, cpu.width, cpu.height), (-400, 60, 200, 100));
        assert!(!loaded.send_error_reports && loaded.error_reports_offered);
    }

    #[test]
    fn saving_leaves_no_second_file_and_loses_nothing() {
        let folder = TempFolder::new();
        let path = folder.file("new folder/settings.json");
        let mut settings = Settings::for_first_start("US");
        settings.last_update_check_utc = Some(Utc::now());
        settings.set_spot(Slot::Disk, spot(-5, 7));
        settings.save(&path);
        settings.save(&path);
        assert_eq!(Settings::load(&path, "TR"), settings);
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn settings_that_could_not_be_read_are_not_written_over() {
        let folder = TempFolder::new();
        // A folder in place of the file: it is there and cannot be read, on every system.
        let path = folder.file("settings.json");
        std::fs::create_dir(&path).unwrap();
        let (file, mut settings) = SettingsFile::open_within(Duration::ZERO, path.clone(), "TR");
        assert_eq!(settings.widget_style, "Bento");
        file.save(&mut settings);
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 1);

        // A damaged file has nothing left to keep.
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, "{ damaged").unwrap();
        let (file, mut settings) = SettingsFile::open(path.clone(), "TR");
        settings.widget_style = "Gauge".into();
        file.save(&mut settings);
        assert_eq!(Settings::load(&path, "TR").widget_style, "Gauge");
    }

    #[cfg(windows)]
    #[test]
    fn settings_survive_a_start_while_another_program_uses_the_file() {
        let folder = TempFolder::new();
        let path = folder.file("settings.json");
        std::fs::write(&path, r#"{"WidgetStyle":"Gauge"}"#).unwrap();
        let held = files::hold(&path);
        let (file, mut settings) = SettingsFile::open_within(Duration::from_millis(100), path.clone(), "TR");
        assert_eq!(settings.widget_style, "Bento");
        drop(held);
        file.save(&mut settings);
        assert_eq!(Settings::load(&path, "TR").widget_style, "Gauge");
    }

    #[test]
    fn old_positions_move_to_the_current_style() {
        let settings = parse(
            r#"{"WidgetStyle":"gauge","CpuWidgetX":-1,"CpuWidgetY":-1,"GpuWidgetX":-1,"GpuWidgetY":5,"RamWidgetX":-1,"RamWidgetY":-1,
                "DiskWidgetX":3,"CostWidgetX":8,"CostWidgetY":9,"WidgetPositions":{"Gauge":{"Cost":{"X":1,"Y":2}}}}"#,
        );
        let spots: Vec<_> = settings.arranged_spots().into_iter().map(|(slot, s)| (slot, s.x, s.y)).collect();
        assert_eq!(spots, [(Slot::Gpu, -1, 5), (Slot::Cost, 1, 2), (Slot::Ram, -1, -1)]);
        assert_eq!((settings.gpu_widget_x, settings.disk_widget_x), (None, None));
        assert_eq!(settings.arranged_widget_style.as_deref(), Some("Gauge"));
    }

    #[test]
    fn every_style_has_its_own_positions() {
        let mut settings = Settings::default();
        settings.set_spot(Slot::Cpu, spot(1, 1));
        settings.widget_style = "Pillar".into();
        assert_eq!(settings.spot(Slot::Cpu), None);
        assert_eq!(settings.arranged_spots(), [(Slot::Cpu, spot(1, 1).unwrap())]);
        settings.set_spot(Slot::Cpu, spot(2, 2));
        settings.reset_spots();
        assert!(settings.spot(Slot::Cpu).is_none() && settings.arranged_spots().is_empty());
        settings.widget_style = "Bento".into();
        assert_eq!(settings.spot(Slot::Cpu), spot(1, 1));
        settings.set_spot(Slot::Cpu, None);
        assert_eq!(settings.spot(Slot::Cpu), None);
    }
}
