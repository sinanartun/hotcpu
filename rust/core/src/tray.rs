//! What the tray icon stands for, and what it says when the mouse is on it.

use crate::metrics::{format_bytes_per_second, format_speed};
use crate::reading::{CpuStatus, Device, Reading, Sensor};
use crate::settings::Settings;
use crate::temperature::{CELSIUS, Level, Limits};
use crate::text;
use crate::texts::Texts;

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
        if let Some((level, device, sensor, limits)) = worst {
            return Self {
                celsius: Some(sensor.value),
                level,
                limits,
                needs_administrator: false,
                hover_text: hover_text(&device.name, sensor, false, settings, texts),
            };
        }
        let limits = settings.cpu_limits();
        Self {
            celsius: reading.has_cpu_temperature().then_some(reading.temperature),
            level: reading.level(&limits),
            limits,
            needs_administrator: reading.cpu_status == CpuStatus::ElevationRequired,
            hover_text: main_hover_text(reading, settings, texts),
        }
    }
}

/// The main icon: the CPU and every graphics card, one per line.
pub fn main_hover_text(reading: &Reading, settings: &Settings, texts: &Texts) -> String {
    let unit = settings.unit();
    let mut all = reading.cpu_tooltip(unit, texts);
    for gpu in reading.devices.iter().filter(|d| d.kind.contains("Gpu")) {
        let Some(celsius) = gpu.max_temperature() else { continue };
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
    fn without_a_cpu_temperature_it_may_ask_for_rights() {
        let missing = status(0.0, CpuStatus::DriverMissing, &[]);
        assert!(missing.celsius.is_none() && !missing.needs_administrator);
        assert!(status(0.0, CpuStatus::ElevationRequired, &[]).needs_administrator);
    }

    #[test]
    fn long_names_are_shortened_but_not_the_value() {
        let (name, texts, settings) = ("x".repeat(200), Texts::new("en-US"), Settings::default());
        let sensor = degrees(&name, 83.0, "/gpu");
        let text = hover_text(&name, &sensor, false, &settings, &texts);
        assert!(text.ends_with("…: 83°C") && length(&text) <= MAX_LENGTH, "{text}");

        let mut reading = reading(61.0, CpuStatus::Available);
        reading.devices = vec![device(&name, "GpuNvidia", vec![sensor]); 3];
        let text = main_hover_text(&reading, &settings, &texts);
        assert!(text.ends_with("…: 83°C") && length(&text) == MAX_LENGTH && text.lines().count() == 2, "{text}");
    }
}
