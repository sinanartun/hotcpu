//! The desktop widgets and their looks, by the names that the settings use.

use crate::layout::Size;
use crate::reading::{Reading, Sensor};
use crate::text::contains;

macro_rules! names {
    ($(#[$doc:meta])* $kind:ident { $($name:ident),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum $kind { $($name),+ }

        impl $kind {
            pub const ALL: &[$kind] = &[$($kind::$name),+];

            pub fn name(self) -> &'static str {
                match self { $($kind::$name => stringify!($name)),+ }
            }
        }
    };
}

names! {
    /// What a widget shows.
    Slot { Cpu, Gpu, Cost, Ram, Network, Disk }
}

names! {
    Style {
        Bento, Compact, Gauge, Minimal, Terminal, Editorial, Nothing, IStat, Cockpit, Pillar, SciFi, AnalogVu,
        Histogram, WideBanner, RingMatrix,
    }
}

impl Style {
    /// In the order of the menus and Settings.
    pub const CATALOG: [Style; 15] = [
        Style::Bento,
        Style::Gauge,
        Style::Cockpit,
        Style::RingMatrix,
        Style::AnalogVu,
        Style::Histogram,
        Style::IStat,
        Style::Nothing,
        Style::Editorial,
        Style::SciFi,
        Style::Terminal,
        Style::WideBanner,
        Style::Pillar,
        Style::Compact,
        Style::Minimal,
    ];

    /// The size of a widget at 96 DPI and a widget scale of 100%.
    pub fn base_size(self, slot: Slot) -> Size {
        let (width, height) = match self {
            Style::Compact => (288, 102),
            Style::Gauge => (242, 266),
            Style::Minimal => (194, 74),
            Style::Terminal => (276, 232),
            Style::Editorial => (286, 224),
            Style::Nothing => (262, 236),
            Style::IStat => (276, 226),
            Style::Cockpit => (308, 184),
            Style::Pillar => (118, 294),
            Style::SciFi => (292, 218),
            Style::AnalogVu => (296, 198),
            Style::Histogram => (298, 210),
            Style::WideBanner => (408, 92),
            Style::RingMatrix => (264, 246),
            Style::Bento => match slot {
                Slot::Cpu | Slot::Gpu => (272, 326),
                Slot::Cost => (276, 268),
                Slot::Ram => (276, 236),
                Slot::Network => (276, 248),
                Slot::Disk => (276, 262),
            },
        };
        Size::new(width, height)
    }

    pub fn parse(name: &str) -> Self {
        let name = name.trim();
        Self::ALL.iter().copied().find(|s| s.name().eq_ignore_ascii_case(name)).unwrap_or(Style::Bento)
    }
}

/// A value that a bar or dial moves to smoothly.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glide {
    target: Option<f32>,
    shown: Option<f32>,
}

impl Glide {
    /// The part of the way that one step takes.
    const PACE: f32 = 0.16;

    pub fn shown(&self) -> Option<f32> {
        self.shown
    }

    /// The first value is shown at once, so that nothing starts from zero.
    pub fn set(&mut self, value: Option<f32>) {
        self.target = value;
        if value.is_none() || self.shown.is_none() {
            self.shown = value;
        }
    }

    pub fn finish(&mut self) {
        self.shown = self.target;
    }

    /// Says whether there is still some way to go. Closer than `close` counts as there.
    pub fn step(&mut self, close: f32) -> bool {
        match (self.shown, self.target) {
            (Some(shown), Some(target)) if (target - shown).abs() > close => {
                self.shown = Some(shown + (target - shown) * Self::PACE);
                true
            }
            _ => {
                self.finish();
                false
            }
        }
    }
}

/// What the widget of a processor or graphics card shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceMetrics {
    pub model: String,
    pub celsius: Option<f32>,
    pub load: Option<f32>,
    pub megahertz: Option<f32>,
    pub watts: Option<f32>,
    /// The sensor behind `load`, for its history.
    pub load_identifier: Option<String>,
}

impl DeviceMetrics {
    pub fn cpu(reading: &Reading) -> Self {
        let device = crate::monitor::primary_cpu(&reading.devices);
        let sensors = Sensors(device.map_or(&[], |d| &d.sensors));
        let name = Some(reading.cpu_name.as_str()).filter(|n| !n.trim().is_empty());
        let load = sensors
            .first("Load", |s| contains(&s.name, "Total"))
            .or_else(|| sensors.first("Load", |s| contains(&s.name, "Core Max")))
            .or_else(|| sensors.first("Load", |_| true));
        let clock = |s: &Sensor| contains(&s.name, "Average") && !contains(&s.name, "Effective") && s.value > 0.0;
        let clock = sensors.first("Clock", clock).or_else(|| sensors.highest("Clock"));
        Self {
            model: name.or(device.map(|d| d.name.as_str())).unwrap_or("CPU").into(),
            celsius: reading.has_cpu_temperature().then_some(reading.temperature),
            load: load.map(|s| s.value),
            megahertz: clock.map(|s| s.value),
            watts: device.and_then(crate::power::cpu_watts).map(|w| w as f32),
            load_identifier: load.map(|s| s.identifier.clone()),
        }
    }

    pub fn gpu(reading: &Reading) -> Self {
        let device = reading.graphics_card();
        let sensors = Sensors(device.map_or(&[], |d| &d.sensors));
        let core = |s: &Sensor| ["Core", "GPU Core", "GPU"].iter().any(|name| s.name.eq_ignore_ascii_case(name));
        let load = sensors.first("Load", |s| core(s) && (0.0..=100.0).contains(&s.value));
        let clock = sensors.first("Clock", |s| core(s) && s.value.is_finite() && s.value > 0.0);
        Self {
            model: device.map_or("GPU", |d| &d.name).into(),
            celsius: device.and_then(|d| d.gpu_core_temperature()),
            load: load.map(|s| s.value),
            megahertz: clock.map(|s| s.value),
            watts: device.and_then(crate::power::gpu_watts).map(|w| w as f32),
            load_identifier: load.map(|s| s.identifier.clone()),
        }
    }
}

/// Scale GPU dials against the selected card's own peaks. Prefer the
/// board power percentage when the driver reports it directly.
#[derive(Clone, Copy, Debug, Default)]
pub struct GpuScale {
    pub peak_mhz: f32,
    pub peak_watts: f32,
    pub board_percent: Option<f32>,
}

impl GpuScale {
    pub fn record(&mut self, metrics: &DeviceMetrics, reading: &Reading) {
        self.peak_mhz = self.peak_mhz.max(metrics.megahertz.unwrap_or_default());
        self.peak_watts = self.peak_watts.max(metrics.watts.unwrap_or_default());
        self.board_percent = reading.graphics_card().and_then(|gpu| {
            gpu.sensors
                .iter()
                .find(|s| {
                    s.kind == "Load"
                        && (s.name.eq_ignore_ascii_case("Board Power")
                            || s.name.eq_ignore_ascii_case("GPU Board Power"))
                        && s.value.is_finite()
                        && s.value >= 0.0
                })
                .map(|s| s.value)
        });
    }
}

struct Sensors<'a>(&'a [Sensor]);

impl<'a> Sensors<'a> {
    fn first(&self, kind: &str, fits: impl Fn(&Sensor) -> bool) -> Option<&'a Sensor> {
        self.0.iter().find(|s| s.kind == kind && fits(s))
    }

    /// The first of the highest values above zero.
    fn highest(&self, kind: &str) -> Option<&'a Sensor> {
        let sensors = self.0.iter().filter(|s| s.kind == kind && s.value > 0.0);
        sensors.reduce(|best, s| if s.value > best.value { s } else { best })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::{Device, cpu_reading, sensor};

    #[test]
    fn individual_cores_and_power_connectors_are_not_device_totals() {
        let device = |kind: &str, name: &str| Device {
            name: kind.into(),
            kind: kind.into(),
            sensors: vec![sensor(name, 10.0, "Power", "W", "partial")],
        };
        let reading = cpu_reading(50.0, vec![device("Cpu", "Core #1"), device("GpuNvidia", "12VHPWR Connector")]);
        assert_eq!(DeviceMetrics::cpu(&reading).watts, None);
        assert_eq!(DeviceMetrics::gpu(&reading).watts, None);
    }

    #[test]
    fn gpu_never_reports_memory_in_place_of_the_core() {
        let mut gpu = Device {
            name: "RTX".into(),
            kind: "GpuNvidia".into(),
            sensors: vec![
                sensor("Memory Junction", 73.0, "Temperature", "°C", "mem-temp"),
                sensor("Memory", 80.0, "Load", "%", "mem-load"),
                sensor("Memory", 14801.0, "Clock", "MHz", "mem-clock"),
                sensor("Board Power", 52.0, "Load", "%", "board"),
            ],
        };
        let missing = DeviceMetrics::gpu(&cpu_reading(50.0, vec![gpu.clone()]));
        assert_eq!(
            (missing.celsius, missing.megahertz, missing.load, missing.load_identifier),
            (None, None, None, None)
        );
        gpu.sensors.extend([
            sensor("Core", 41.0, "Temperature", "°C", "core-temp"),
            sensor("Core", 0.0, "Load", "%", "core-load"),
            sensor("Core", 2500.0, "Clock", "MHz", "core-clock"),
            sensor("Package", 185.0, "Power", "W", "package"),
        ]);
        let reading = cpu_reading(50.0, vec![gpu]);
        let mut metrics = DeviceMetrics::gpu(&reading);
        assert_eq!((metrics.celsius, metrics.megahertz, metrics.load), (Some(41.0), Some(2500.0), Some(0.0)));
        assert_eq!(metrics.load_identifier.as_deref(), Some("core-load"));
        let mut scale = GpuScale::default();
        scale.record(&metrics, &reading);
        assert_eq!(scale.board_percent, Some(52.0));
        metrics.megahertz = Some(800.0);
        metrics.watts = Some(30.0);
        scale.record(&metrics, &reading);
        assert_eq!((scale.peak_mhz, scale.peak_watts), (2500.0, 185.0));
    }

    #[test]
    fn unknown_styles_become_the_default() {
        assert_eq!(Style::parse(" ringMATRIX "), Style::RingMatrix);
        assert_eq!(Style::parse("IStat"), Style::IStat);
        assert_eq!(Style::parse(""), Style::Bento);
        assert_eq!(Style::parse("Neon"), Style::Bento);
        assert_eq!(Style::ALL.len(), 15);
        assert!(Style::ALL.iter().all(|s| Style::CATALOG.contains(s)));
    }

    #[test]
    fn bars_glide_to_a_new_value() {
        let mut bar = Glide::default();
        bar.set(Some(40.0));
        assert_eq!(bar.shown(), Some(40.0));
        bar.set(Some(80.0));
        assert_eq!(bar.shown(), Some(40.0));
        let mut before = 40.0;
        let mut steps = 1;
        while bar.step(0.15) {
            let shown = bar.shown().unwrap();
            assert!(shown > before && shown < 80.0);
            before = shown;
            steps += 1;
        }
        assert_eq!(bar.shown(), Some(80.0));
        assert!((20..60).contains(&steps), "{steps}");
        bar.set(None);
        assert_eq!(bar.shown(), None);
        assert!(!bar.step(0.15));
    }
}
