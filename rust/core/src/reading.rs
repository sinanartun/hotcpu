//! What the sensors say at one moment.

use serde::Deserialize;

use crate::power::is_integrated;
use crate::temperature::{Level, Limits, Unit};
use crate::text;
use crate::texts::Texts;

/// In the JSON of the sensor processes the fields have the names of the C# program.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct Sensor {
    pub name: String,
    pub value: f32,
    /// "Temperature", "Load", "Power" and so on.
    #[serde(rename = "Type")]
    pub kind: String,
    pub unit: String,
    /// Stays the same between starts; the settings refer to it.
    #[serde(rename = "Id")]
    pub identifier: String,
}

impl Sensor {
    pub fn rounded(&self) -> i32 {
        rounded(self.value)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct Device {
    pub name: String,
    /// "Cpu", "GpuNvidia", "Storage" and so on.
    #[serde(rename = "Type")]
    pub kind: String,
    pub sensors: Vec<Sensor>,
}

impl Device {
    pub fn is_gpu(&self) -> bool {
        text::contains(&self.kind, "Gpu")
    }

    fn temperatures(&self) -> impl Iterator<Item = &Sensor> {
        self.sensors.iter().filter(|s| s.kind == "Temperature")
    }

    pub fn max_temperature(&self) -> Option<f32> {
        // "Not a number" only counts when there is nothing else.
        self.temperatures().map(|s| s.value).reduce(f32::max)
    }

    /// Display only a core reading. Memory and hot spot stay available separately.
    pub fn gpu_core_temperature(&self) -> Option<f32> {
        let valid = || self.temperatures().filter(|s| s.value.is_finite() && s.value > 0.0);
        valid()
            .find(|s| text::starts_with(&s.name, "Core") || text::same(&s.name, "GPU Core"))
            .or_else(|| valid().find(|s| text::same(&s.name, "GPU") || text::same(&s.name, "Edge")))
            .map(|s| s.value)
    }

    /// Keep a fallback for alerts on cards without a core sensor.
    pub fn gpu_temperature(&self) -> Option<f32> {
        self.gpu_core_temperature().or_else(|| self.max_temperature())
    }
}

/// Why there is or is not a CPU temperature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuStatus {
    Available,
    /// There is a processor, but it gave no temperature: most often PawnIO is not installed or running.
    DriverMissing,
    /// PawnIO runs, but only lets administrators in, and HotCPU is not one now.
    ElevationRequired,
    NotDetected,
}

#[derive(Clone, Debug)]
pub struct Reading {
    /// The CPU temperature in °C.
    pub temperature: f32,
    pub cpu_name: String,
    pub cpu_status: CpuStatus,
    pub devices: Vec<Device>,
}

impl Reading {
    pub fn has_cpu_temperature(&self) -> bool {
        self.cpu_status == CpuStatus::Available && self.temperature > 0.0
    }

    /// Cool without a real CPU temperature, so that the tray icon stays in its neutral color.
    pub fn level(&self, limits: &Limits) -> Level {
        if self.has_cpu_temperature() && self.temperature.is_finite() {
            limits.level(self.temperature.into())
        } else {
            Level::Cool
        }
    }

    /// The number in the tray icon.
    pub fn display_text(&self) -> String {
        if self.has_cpu_temperature() { rounded(self.temperature).to_string() } else { "--".into() }
    }

    /// The CPU's name and temperature, or why there is none.
    pub fn cpu_tooltip(&self, unit: Unit, texts: &Texts) -> String {
        let name = &self.cpu_name;
        if self.has_cpu_temperature() {
            return format!("{name}: {}", unit.text(rounded(self.temperature).into(), &texts.culture));
        }
        match self.cpu_status {
            CpuStatus::DriverMissing => format!("{name}: no sensor (PawnIO required)"),
            CpuStatus::ElevationRequired => format!("{name}: requires Administrator (PawnIO)"),
            CpuStatus::NotDetected => "CPU not detected".into(),
            CpuStatus::Available => format!("{name}: --"),
        }
    }

    /// The graphics card to show where there is room for one: a card of its own before the graphics
    /// inside the processor, which many computers with a card have too.
    pub fn graphics_card(&self) -> Option<&Device> {
        let mut cards = self.devices.iter().filter(|d| d.is_gpu());
        cards.clone().find(|d| !is_integrated(d)).or_else(|| cards.next())
    }

    pub fn tooltip(&self, unit: Unit, texts: &Texts) -> String {
        let cpu = self.cpu_tooltip(unit, texts);
        match self.graphics_card().and_then(Device::gpu_core_temperature) {
            Some(gpu) => format!("{cpu} | GPU: {}", unit.text(gpu.into(), &texts.culture)),
            None => cpu,
        }
    }

    pub fn sensors(&self) -> impl Iterator<Item = &Sensor> {
        self.devices.iter().flat_map(|d| &d.sensors)
    }
}

fn rounded(value: f32) -> i32 {
    if value.is_finite() { value.round_ties_even() as i32 } else { 0 }
}

/// A temperature sensor, for tests.
#[cfg(test)]
pub(crate) fn sensor(name: &str, value: f32, kind: &str, unit: &str, identifier: &str) -> Sensor {
    let owned = String::from;
    Sensor { name: owned(name), value, kind: owned(kind), unit: owned(unit), identifier: owned(identifier) }
}

#[cfg(test)]
pub(crate) fn cpu_reading(temperature: f32, devices: Vec<Device>) -> Reading {
    Reading { temperature, cpu_name: "AMD Ryzen 9 9950X3D".into(), cpu_status: CpuStatus::Available, devices }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temperature::CELSIUS;

    const LIMITS: Limits = Limits::new(60.0, 80.0, 90.0);

    #[test]
    fn level_follows_the_limits_and_ignores_bad_values() {
        for (temperature, level) in [
            (40.0, Level::Cool),
            (65.0, Level::Warm),
            (85.0, Level::Hot),
            (95.0, Level::Critical),
            (0.0, Level::Cool),
            (f32::NAN, Level::Cool),
            (f32::INFINITY, Level::Cool),
        ] {
            assert_eq!(cpu_reading(temperature, Vec::new()).level(&LIMITS), level, "{temperature}");
        }
        assert_eq!(cpu_reading(45.6, Vec::new()).display_text(), "46");
    }

    #[test]
    fn without_a_temperature_the_reason_is_shown() {
        let texts = Texts::new("en-US");
        for (status, part) in [
            (CpuStatus::DriverMissing, "PawnIO"),
            (CpuStatus::ElevationRequired, "Administrator"),
            (CpuStatus::NotDetected, "not detected"),
        ] {
            let reading = Reading { cpu_status: status, ..cpu_reading(99.0, Vec::new()) };
            let tooltip = reading.tooltip(Unit::Celsius, &texts);
            assert!(tooltip.contains(part) && !tooltip.contains(CELSIUS) && tooltip.len() <= 63, "{tooltip}");
            assert_eq!((reading.display_text().as_str(), reading.level(&LIMITS)), ("--", Level::Cool));
        }
    }

    #[test]
    fn tooltip_names_cpu_and_gpu() {
        let gpu = Device {
            name: "RTX".into(),
            kind: "GpuNvidia".into(),
            sensors: vec![
                sensor("Hot Spot", 70.4, "Temperature", CELSIUS, "h"),
                sensor("Core", 60.0, "Temperature", CELSIUS, "c"),
                sensor("Load", 99.0, "Load", "%", "l"),
            ],
        };
        assert_eq!(gpu.gpu_temperature(), Some(60.0));
        let reading = cpu_reading(50.0, vec![gpu]);
        let tooltip = reading.tooltip(Unit::Celsius, &Texts::new("en-US"));
        assert_eq!(tooltip, "AMD Ryzen 9 9950X3D: 50°C | GPU: 60°C");
    }

    #[test]
    fn a_card_comes_before_the_graphics_of_the_processor() {
        let card = |name: &str, kind: &str| Device { name: name.into(), kind: kind.into(), sensors: Vec::new() };
        let inside = card("AMD Radeon(TM) Graphics", "GpuAmd");
        let shown = |devices| cpu_reading(50.0, devices).graphics_card().map(|d| d.name.clone());
        let both = vec![inside.clone(), card("NVIDIA GeForce RTX 5080", "GpuNvidia")];
        assert_eq!(shown(both).as_deref(), Some("NVIDIA GeForce RTX 5080"));
        assert_eq!(shown(vec![inside]).as_deref(), Some("AMD Radeon(TM) Graphics"));
        assert_eq!(shown(Vec::new()), None);
    }
}
