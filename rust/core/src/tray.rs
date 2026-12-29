//! What the tray icon stands for, and what it says when the mouse is on it.

use crate::metrics::{bytes_per_second, format_bytes_per_second, format_speed, format_speed_compact};
use crate::reading::{CpuStatus, Device, Reading, Sensor};
use crate::settings::Settings;
use crate::temperature::{CELSIUS, Level, Limits};
use crate::text;
use crate::texts::Texts;
use crate::theme::Color;

/// The most that Windows shows for a tray icon.
pub const MAX_LENGTH: usize = 127;

/// The single icon while "Show temperature on tray icon" is off.
#[derive(Clone, Debug, PartialEq)]
pub struct TrayStatus {
    /// Nothing without a reading.
    pub celsius: Option<f32>,
    pub level: Level,
    pub limits: Limits,
    pub needs_administrator: bool,
    pub hover_text: String,
}

impl TrayStatus {
    /// The temperature closest to trouble among those chosen for the tray, or the CPU when none is.
    /// A chosen CPU that needs administrator rights comes first, because it asks for something.
    pub fn of(reading: &Reading, settings: &Settings, texts: &Texts) -> Self {
        // The level comes first: 78 °C can be hot for a CPU while 80 °C is only warm for a GPU.
        let mut worst: Option<(Level, &Device, &Sensor, Limits)> = None;
        for device in &reading.devices {
            let limits = settings.limits_for(&device.kind);
            for sensor in &device.sensors {
                let is_temperature =
                    text::same(&sensor.kind, "Temperature") && sensor.value.is_finite() && sensor.value > 0.0;
                if !is_temperature || !settings.tray_sensor_ids.contains(&sensor.identifier) {
                    continue;
                }
                let level = limits.level(sensor.value.into());
                if worst.as_ref().is_none_or(|(l, _, s, _)| (level, sensor.value) > (*l, s.value)) {
                    worst = Some((level, device, sensor, limits));
                }
            }
        }
        let cpu_limits = settings.cpu_limits();
        let cpu_level = reading.level(&cpu_limits);
        let is_cpu_chosen = settings.tray_sensor_ids.iter().any(|id| id == MAIN);
        let is_cpu_first = |level: Level, celsius: f32| {
            is_cpu_chosen
                && (reading.cpu_status == CpuStatus::ElevationRequired
                    || reading.has_cpu_temperature() && (cpu_level, reading.temperature) >= (level, celsius))
        };
        if let Some((level, device, sensor, limits)) = worst.filter(|(l, _, s, _)| !is_cpu_first(*l, s.value)) {
            return Self {
                celsius: Some(sensor.value),
                level,
                limits,
                needs_administrator: false,
                hover_text: hover_text(&device.name, sensor, false, settings, texts),
            };
        }
        Self {
            celsius: reading.has_cpu_temperature().then_some(reading.temperature),
            level: cpu_level,
            limits: cpu_limits,
            needs_administrator: reading.cpu_status == CpuStatus::ElevationRequired,
            hover_text: main_hover_text(reading, settings, texts),
        }
    }
}

/// The identifier of the icon for the CPU, shown when it or no sensor is chosen.
pub const MAIN: &str = "DEFAULT_CPU";

/// One icon next to the clock.
#[derive(Clone, Debug, PartialEq)]
pub struct TrayIcon {
    /// Of the sensor, or `MAIN`.
    pub id: String,
    pub hover_text: String,
    pub face: Face,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    /// Up to two lines. Speeds are written a little larger.
    Text { text: String, color: Color, is_speed: bool },
    /// HotCPU's pepper with a dot in this color.
    Pepper(Color),
    /// HotCPU needs administrator rights.
    Warning,
}

/// What the settings ask for. `is_dark` is about the theme.
pub fn icons(reading: &Reading, settings: &Settings, texts: &Texts, is_dark: bool) -> Vec<TrayIcon> {
    // Without numbers, several icons would all look the same: show one.
    if !settings.show_tray_icon_temperature {
        let status = TrayStatus::of(reading, settings, texts);
        let face = if status.needs_administrator {
            Face::Warning
        } else {
            // Grey without a temperature.
            Face::Pepper(status.celsius.map_or(Color::rgb(145, 145, 145), |_| level_color(status.level, settings)))
        };
        return vec![TrayIcon { id: MAIN.into(), hover_text: status.hover_text, face }];
    }
    let mut chosen: Vec<&str> = Vec::new();
    for id in &settings.tray_sensor_ids {
        if !chosen.contains(&id.as_str()) {
            chosen.push(id);
        }
    }
    if chosen.is_empty() {
        chosen.push(MAIN);
    }
    let icon = |id: &str| {
        if id == MAIN {
            main_icon(reading, settings, texts, is_dark)
        } else {
            icon(id, reading, settings, texts, is_dark)
        }
    };
    chosen.into_iter().map(icon).collect()
}

fn main_icon(reading: &Reading, settings: &Settings, texts: &Texts, is_dark: bool) -> TrayIcon {
    let face = if reading.cpu_status == CpuStatus::ElevationRequired {
        Face::Warning
    } else if reading.has_cpu_temperature() {
        let celsius = f64::from(reading.temperature);
        let color = temperature_color(reading.level(&settings.cpu_limits()), settings, is_dark);
        Face::Text { text: settings.unit().number(celsius, &texts.culture), color, is_speed: false }
    } else {
        missing(settings, is_dark)
    };
    TrayIcon { id: MAIN.into(), hover_text: main_hover_text(reading, settings, texts), face }
}

fn icon(id: &str, reading: &Reading, settings: &Settings, texts: &Texts, is_dark: bool) -> TrayIcon {
    let find = |device: &'_ Device| device.sensors.iter().position(|s| s.identifier == id);
    let Some((device, sensor)) = reading.devices.iter().find_map(|d| Some((d, &d.sensors[find(d)?]))) else {
        // Unplugged, or not read this time.
        return TrayIcon { id: id.into(), hover_text: "HotCPU".into(), face: missing(settings, is_dark) };
    };
    let is_network =
        text::same(&device.kind, "Network") || is_network_name(&device.name) || is_network_name(&sensor.name);
    let is_speed = text::same(&sensor.kind, "Throughput")
        || text::contains(&sensor.unit, "/s")
        || text::contains(&sensor.unit, "bps");
    let is_upload = text::contains(&sensor.name, "upload");
    let culture = &texts.culture;
    let celsius = f64::from(sensor.value);

    let number = if is_speed {
        let speed = bytes_per_second(sensor.value, &sensor.unit);
        if is_network { format_speed_compact(speed) } else { compact_bytes(speed) }
    } else if sensor.unit == CELSIUS {
        settings.unit().number(celsius, culture)
    } else {
        match sensor.value {
            v if v > -10.0 && v < 10.0 => culture.fixed(v, 1),
            v if (1000.0..10_000.0).contains(&v) => format!("{}k", culture.fixed(v / 1000.0, 1)),
            v if v >= 10_000.0 => format!("{}k", culture.fixed(v / 1000.0, 0)),
            v => v.round_ties_even().to_string(),
        }
    };
    // Limits only make sense for temperatures: a fan at 1200 RPM is not critical.
    let color = if text::same(&sensor.kind, "Temperature") && !is_upload {
        temperature_color(settings.limits_for(&device.kind).level(celsius), settings, is_dark)
    } else {
        text_color(settings, is_dark)
    };
    TrayIcon {
        id: id.into(),
        hover_text: hover_text(&device.name, sensor, is_network, settings, texts),
        face: Face::Text {
            text: if is_upload { format!("↑{number}") } else { number },
            color,
            is_speed: is_network || is_speed,
        },
    }
}

fn is_network_name(name: &str) -> bool {
    ["network", "ethernet", "wi-fi", "wifi"].iter().any(|part| text::contains(name, part))
}

/// Dashes rather than a number that someone could believe.
fn missing(settings: &Settings, is_dark: bool) -> Face {
    Face::Text { text: "--".into(), color: text_color(settings, is_dark), is_speed: false }
}

/// Two digits and a letter: "12M".
fn compact_bytes(speed: f64) -> String {
    let speed = if speed.is_finite() { speed.max(0.0) } else { 0.0 };
    let (unit, name) = match speed {
        s if s >= 1e9 => (1e9, 'G'),
        s if s >= 1e6 => (1e6, 'M'),
        _ => (1e3, 'K'),
    };
    format!("{:02}{name}", (speed / unit).round_ties_even().min(99.0))
}

/// The user's color for a level. The C# program was meant to blend from one color to the next, but
/// never did: it already had the full color at each limit.
fn level_color(level: Level, settings: &Settings) -> Color {
    Color::from_argb(match level {
        Level::Cool => settings.cool_color,
        Level::Warm => settings.warm_color,
        Level::Hot => settings.hot_color,
        Level::Critical => settings.critical_color,
    })
}

/// For numbers that say nothing about heat, or for all when the user wants no colors.
fn text_color(settings: &Settings, is_dark: bool) -> Color {
    Color::from_argb(if is_dark { settings.dark_text_color } else { settings.light_text_color })
}

fn temperature_color(level: Level, settings: &Settings, is_dark: bool) -> Color {
    if settings.use_gradient_colors { level_color(level, settings) } else { text_color(settings, is_dark) }
}

/// The main icon: the CPU and every graphics card, one per line.
pub fn main_hover_text(reading: &Reading, settings: &Settings, texts: &Texts) -> String {
    let unit = settings.unit();
    let mut all = reading.cpu_tooltip(unit, texts);
    for gpu in reading.devices.iter().filter(|d| d.kind.contains("Gpu")) {
        let Some(celsius) = gpu.gpu_core_temperature() else { continue };
        let value = format!(": {}", unit.text(celsius.into(), &texts.culture));
        let room = MAX_LENGTH.saturating_sub(length(&all) + 1);
        if room < length(&value) + 8 {
            break; // No room for a name that anyone could recognise.
        }
        all = format!("{all}\n{}{value}", shorten(&gpu.name, room - length(&value)));
    }
    shorten(&all, MAX_LENGTH)
}

/// An icon for one chosen sensor: the device, then the sensor and its value. A long name is
/// shortened, never the value.
pub fn hover_text(device: &str, sensor: &Sensor, is_network: bool, settings: &Settings, texts: &Texts) -> String {
    let culture = &texts.culture;
    let value = match sensor.unit.as_str() {
        CELSIUS => settings.unit().text(sensor.value.into(), culture),
        "B/s" if is_network => format_speed(sensor.value.into()),
        "B/s" => format_bytes_per_second(sensor.value, culture),
        unit @ ("%" | "RPM") => format!("{} {unit}", culture.custom(sensor.value.round_ties_even(), 0, 0)),
        unit => format!("{} {unit}", culture.custom(sensor.value, 0, 1)).trim_end().into(),
    };
    let line = format!("{}: {}", shorten(&sensor.name, 60), texts.keep_together(&value));
    format!("{}\n{line}", shorten(device, MAX_LENGTH.saturating_sub(length(&line) + 1)))
}

fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

fn shorten(text: &str, max: usize) -> String {
    if length(text) <= max { text.into() } else { format!("{}…", text::cut(text, max.saturating_sub(1))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::sensor;

    fn device(name: &str, kind: &str, sensors: Vec<Sensor>) -> Device {
        Device { name: name.into(), kind: kind.into(), sensors }
    }

    fn degrees(name: &str, value: f32, identifier: &str) -> Sensor {
        sensor(name, value, "Temperature", CELSIUS, identifier)
    }

    fn reading(cpu: f32, status: CpuStatus) -> Reading {
        let gpu = vec![degrees("Core", 78.0, "/gpu"), sensor("Fan", 1900.0, "Fan", "RPM", "/fan")];
        let up = sensor("Upload Speed", 5000.0, "Throughput", "B/s", "/up");
        Reading {
            temperature: cpu,
            cpu_name: "Test CPU".into(),
            cpu_status: status,
            devices: vec![
                device("Test CPU", "Cpu", vec![degrees("Package", cpu, "/cpu")]),
                device("Test GPU", "GpuNvidia", gpu),
                device("Ethernet", "Network", vec![up]),
            ],
        }
    }

    fn settings(chosen: &[&str]) -> Settings {
        let mut settings = Settings::default();
        settings.set_cpu_limits(Limits::new(60.0, 75.0, 85.0));
        settings.set_gpu_limits(Limits::new(70.0, 85.0, 95.0));
        settings.tray_sensor_ids = chosen.iter().map(|&id| id.into()).collect();
        settings
    }

    fn status(cpu: f32, status: CpuStatus, chosen: &[&str]) -> TrayStatus {
        TrayStatus::of(&reading(cpu, status), &settings(chosen), &Texts::new("en-US"))
    }

    #[test]
    fn without_a_chosen_temperature_it_is_the_cpu() {
        for chosen in [&[][..], &["/up"], &["/unplugged"]] {
            let status = status(50.0, CpuStatus::Available, chosen);
            assert_eq!((status.celsius, status.level), (Some(50.0), Level::Cool));
            assert_eq!(status.hover_text, "Test CPU: 50°C\nTest GPU: 78°C");
        }
    }

    #[test]
    fn of_several_it_is_the_one_closest_to_trouble() {
        let all = ["/cpu", "/gpu", "/fan", "/up"];
        assert_eq!(status(50.0, CpuStatus::Available, &all).celsius, Some(78.0));
        // 76 is hot for this CPU, 78 only warm for this GPU.
        let status = status(76.0, CpuStatus::Available, &all);
        assert_eq!((status.celsius, status.level), (Some(76.0), Level::Hot));
        assert_eq!(status.hover_text, "Test CPU\nPackage: 76°C");
    }

    #[test]
    fn a_chosen_cpu_counts_like_the_sensors() {
        let both = [MAIN, "/gpu"];
        // 76 is hot for this CPU, 78 only warm for this GPU.
        let hot = status(76.0, CpuStatus::Available, &both);
        assert_eq!((hot.celsius, hot.level), (Some(76.0), Level::Hot));
        assert_eq!(hot.hover_text, "Test CPU: 76°C\nTest GPU: 78°C");
        assert_eq!(status(50.0, CpuStatus::Available, &both).celsius, Some(78.0));
        assert_eq!(status(0.0, CpuStatus::DriverMissing, &both).celsius, Some(78.0));
        assert!(status(0.0, CpuStatus::ElevationRequired, &both).needs_administrator);
        assert!(!status(0.0, CpuStatus::ElevationRequired, &["/gpu"]).needs_administrator);

        let choose = |s: &mut Settings| s.tray_sensor_ids = both.map(String::from).into();
        assert_eq!(faces(50.0, CpuStatus::Available, choose).iter().map(text_of).collect::<Vec<_>>(), ["50", "78"]);
    }

    #[test]
    fn without_a_cpu_temperature_it_may_ask_for_rights() {
        let missing = status(0.0, CpuStatus::DriverMissing, &[]);
        assert!(missing.celsius.is_none() && !missing.needs_administrator);
        assert!(status(0.0, CpuStatus::ElevationRequired, &[]).needs_administrator);
    }

    fn faces(cpu: f32, status: CpuStatus, change: impl FnOnce(&mut Settings)) -> Vec<Face> {
        let mut settings = settings(&[]);
        change(&mut settings);
        let icons = icons(&reading(cpu, status), &settings, &Texts::new("en-US"), true);
        icons.into_iter().map(|icon| icon.face).collect()
    }

    fn text_of(face: &Face) -> &str {
        match face {
            Face::Text { text, .. } => text,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn every_chosen_sensor_has_an_icon() {
        let chosen = ["/cpu", "/gpu", "/fan", "/up", "/cpu", "/unplugged"];
        let choose = |s: &mut Settings| s.tray_sensor_ids = chosen.map(String::from).into();
        let faces = faces(50.0, CpuStatus::Available, choose);
        assert_eq!(faces.iter().map(text_of).collect::<Vec<_>>(), ["50", "78", "1.9k", "↑40K", "--"]);
        let colors = Settings::default();
        let is_neutral = |face: &Face| matches!(face, Face::Text { color, .. } if *color == text_color(&colors, true));
        assert_eq!(faces.iter().map(is_neutral).collect::<Vec<_>>(), [false, false, true, true, true]);
    }

    #[test]
    fn the_cpu_icon_shows_what_is_missing() {
        assert_eq!(faces(50.0, CpuStatus::Available, |_| {}).iter().map(text_of).collect::<Vec<_>>(), ["50"]);
        assert_eq!(text_of(&faces(0.0, CpuStatus::DriverMissing, |_| {})[0]), "--");
        for show_number in [true, false] {
            let set = |s: &mut Settings| s.show_tray_icon_temperature = show_number;
            assert_eq!(faces(0.0, CpuStatus::ElevationRequired, set), [Face::Warning]);
        }
        let pepper = faces(0.0, CpuStatus::DriverMissing, |s| s.show_tray_icon_temperature = false);
        assert_eq!(pepper, [Face::Pepper(Color::rgb(145, 145, 145))]);
    }

    #[test]
    fn colors_follow_the_limits() {
        let color = |celsius: f32, colors: bool| match &faces(celsius, CpuStatus::Available, |s| {
            s.use_gradient_colors = colors
        })[0]
        {
            Face::Text { color, .. } => *color,
            other => panic!("{other:?}"),
        };
        let s = Settings::default();
        for (celsius, expected) in
            [(59.0, s.cool_color), (60.0, s.warm_color), (75.0, s.hot_color), (85.0, s.critical_color)]
        {
            assert_eq!(color(celsius, true), Color::from_argb(expected));
            assert_eq!(color(celsius, false), Color::from_argb(s.dark_text_color));
        }
    }

    #[test]
    fn long_names_are_shortened_but_not_the_value() {
        let (name, texts, settings) = ("x".repeat(200), Texts::new("en-US"), Settings::default());
        let sensor = degrees(&name, 83.0, "/gpu");
        let text = hover_text(&name, &sensor, false, &settings, &texts);
        assert!(text.ends_with("…: 83°C") && length(&text) <= MAX_LENGTH, "{text}");

        let mut reading = reading(61.0, CpuStatus::Available);
        reading.devices = vec![device(&name, "GpuNvidia", vec![degrees("Core", 83.0, "/gpu")]); 3];
        let text = main_hover_text(&reading, &settings, &texts);
        assert!(text.ends_with("…: 83°C") && length(&text) == MAX_LENGTH && text.lines().count() == 2, "{text}");
    }
}
