//! What the PC draws from the wall and what that costs. A power supply that measures it is asked
//! first. Otherwise the draw is estimated: CPU package, graphics cards and a fixed part for the rest,
//! divided by the efficiency of the power supply. Monitors are added on top, since they plug into the
//! wall directly.

use std::collections::{HashSet, VecDeque};
use std::sync::LazyLock;
use std::time::Duration;

use regex_lite::{Regex, RegexBuilder};

use crate::number::Culture;
use crate::reading::{Device, Reading};
use crate::settings::{RATE, Settings};
use crate::text::{contains, fold, is_blank, same, starts_with};
use crate::time::{SampleClock, Utc};

const MAX_HISTORY: usize = 40;

/// The draw at one moment, in watts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub wall: f64,
    pub cpu: f64,
    pub gpu: f64,
    pub overhead: f64,
    pub monitors: f64,
    pub is_estimated: bool,
    /// A PSU can still tell us the total when package power is unavailable.
    pub cpu_missing: bool,
    pub measured_efficiency_percent: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub now: Sample,
    pub peak_watts: f64,
    pub average_watts: f64,
    pub kwh: f64,
    pub cost: f64,
    pub hourly_cost: f64,
    /// For 24 hours with the average draw of this session.
    pub daily_cost: f64,
    pub duration: Duration,
    pub psu_efficiency_percent: i32,
    pub currency: String,
    pub rate_per_kwh: f64,
    pub history: Vec<f32>,
}

pub struct PowerTracker {
    clock: SampleClock,
    kwh: f64,
    duration: Duration,
    now: Sample,
    peak: f64,
    history: VecDeque<f32>,
}

impl Default for PowerTracker {
    fn default() -> Self {
        Self {
            clock: SampleClock::default(),
            kwh: 0.0,
            duration: Duration::ZERO,
            now: Sample { is_estimated: true, cpu_missing: true, ..Sample::default() },
            peak: 0.0,
            history: VecDeque::new(),
        }
    }
}

impl PowerTracker {
    /// `connected` are the ids of the monitors that are connected right now.
    pub fn record(
        &mut self,
        reading: Option<&Reading>,
        settings: &Settings,
        connected: &[String],
        now: Utc,
    ) -> Snapshot {
        self.now = sample(reading, settings, connected);
        if self.now.wall <= 0.0 {
            self.pause();
            return self.snapshot(settings);
        }
        self.peak = self.peak.max(self.now.wall);
        if let Some(passed) = self.clock.tick(now, settings.refresh_interval_ms) {
            self.duration += passed;
            self.kwh += self.now.wall * passed.as_secs_f64() / 3_600_000.0;
        }
        self.history.push_back(self.now.wall as f32);
        if self.history.len() > MAX_HISTORY {
            self.history.pop_front();
        }
        self.snapshot(settings)
    }

    pub fn pause(&mut self) {
        self.clock.restart(None);
    }

    pub fn reset(&mut self, now: Utc) {
        self.kwh = 0.0;
        self.duration = Duration::ZERO;
        self.peak = self.now.wall;
        self.clock.restart((self.now.wall > 0.0).then_some(now));
        self.history.clear();
        if self.now.wall > 0.0 {
            self.history.push_back(self.now.wall as f32);
        }
    }

    pub fn snapshot(&self, settings: &Settings) -> Snapshot {
        let rate = settings.electricity_rate_per_kwh.clamp(RATE.0, RATE.1);
        let hours = self.duration.as_secs_f64() / 3600.0;
        let average = if hours > 0.0001 { self.kwh * 1000.0 / hours } else { self.now.wall };
        Snapshot {
            now: self.now,
            peak_watts: self.peak,
            average_watts: average,
            kwh: self.kwh,
            cost: self.kwh * rate,
            hourly_cost: self.now.wall / 1000.0 * rate,
            daily_cost: average / 1000.0 * 24.0 * rate,
            duration: self.duration,
            psu_efficiency_percent: self
                .now
                .measured_efficiency_percent
                .unwrap_or(settings.psu_efficiency_percent.clamp(60, 100)),
            currency: symbol(&settings.currency_symbol).into(),
            rate_per_kwh: rate,
            history: self.history.iter().copied().collect(),
        }
    }
}

pub fn sample(reading: Option<&Reading>, settings: &Settings, connected: &[String]) -> Sample {
    let overhead = f64::from(settings.base_system_overhead_watts.clamp(0, 300));
    let efficiency = f64::from(settings.psu_efficiency_percent.clamp(60, 100)) / 100.0;
    let nothing = Sample { overhead, is_estimated: true, cpu_missing: true, ..Sample::default() };
    let Some(reading) = reading.filter(|r| !r.devices.is_empty()) else { return nothing };

    let monitors = monitor_watts(settings, connected);
    let mut cpus = reading.devices.iter().filter(|d| same(&d.kind, "Cpu")).peekable();
    let mut cpu_missing = cpus.peek().is_none();
    let mut cpu = 0.0;
    for package in cpus {
        if let Some(w) = cpu_watts(package) {
            cpu += w;
        } else {
            cpu_missing = true;
        }
    }
    let gpu: f64 = reading
        .devices
        .iter()
        .filter(|d| starts_with(&d.kind, "Gpu"))
        // An integrated GPU is part of the CPU package; it would count twice.
        .filter(|d| cpu <= 0.0 || !is_integrated(d))
        .filter_map(gpu_watts)
        .fold(0.0, |sum, w| sum + w); // An empty `sum()` is -0, which would be written as "-0 W".

    let mut sample = Sample { cpu, gpu, monitors, cpu_missing, ..nothing };
    let supplies = || reading.devices.iter().filter(|d| same(&d.kind, "Psu"));
    // Only an explicit AC input is a wall reading. Neither a rail nor the
    // biggest power sensor is necessarily the input of the supply.
    if let Some(input) =
        supplies().find_map(|d| named_watts(d, &["Input", "Input Power", "AC Input", "AC Power", "PSU In"]))
    {
        sample.wall = input + monitors;
        sample.overhead = (input - cpu - gpu).max(0.0);
        sample.is_estimated = false;
        return sample;
    }
    for psu in supplies() {
        let Some(output) = named_watts(psu, &["PSU Out", "Total watts", "Total Output", "Output Power", "DC Output"])
        else {
            continue;
        };
        let measured = psu
            .sensors
            .iter()
            .find(|s| same(&s.kind, "Level") && contains(&s.name, "Efficiency") && (1.0..=100.0).contains(&s.value))
            .map(|s| f64::from(s.value));
        sample.measured_efficiency_percent = measured.map(|p| p.round() as i32);
        sample.wall = output / measured.map_or(efficiency, |percent| percent / 100.0) + monitors;
        sample.overhead = (output - cpu - gpu).max(0.0);
        return sample;
    }
    // Without package power or a PSU total we would bill only part of the PC.
    if !cpu_missing {
        sample.wall = (cpu + gpu + overhead) / efficiency + monitors;
    }
    sample
}

fn named_watts(device: &Device, names: &[&str]) -> Option<f64> {
    names.iter().find_map(|name| {
        device
            .sensors
            .iter()
            .find(|s| same(&s.kind, "Power") && same(&s.name, name) && s.value > 0.0 && s.value < 5000.0)
            .map(|s| f64::from(s.value))
    })
}

/// Monitors without an entry in the settings are not counted.
fn monitor_watts(settings: &Settings, connected: &[String]) -> f64 {
    let connected: HashSet<_> = connected.iter().map(|id| fold(id)).collect();
    let mut counted = HashSet::new();
    let entries = settings.monitors.iter().filter(|m| m.enabled && !m.id.is_empty());
    entries
        .filter(|m| connected.contains(&fold(&m.id)) && counted.insert(fold(&m.id)))
        .map(|m| f64::from(m.watts.clamp(0, 300)))
        .fold(0.0, |sum, w| sum + w)
}

/// Keep widget and cost estimates on the same sensor. A single core or
/// connector can still report readings when the package sensor is absent.
pub(crate) fn cpu_watts(device: &Device) -> Option<f64> {
    named_watts(device, &["Package", "CPU Package", "Total", "CPU Total", "Total Power", "PPT", "CPU PPT"])
}

pub(crate) fn gpu_watts(device: &Device) -> Option<f64> {
    named_watts(
        device,
        &[
            "Board",
            "Board Power",
            "GPU Board Power",
            "Total",
            "GPU Total",
            "Package",
            "GPU Package",
            "PPT",
            "GPU PPT",
            "Power",
            "GPU Power",
        ],
    )
}

fn pattern(text: &str) -> Regex {
    RegexBuilder::new(text).case_insensitive(true).build().expect("valid pattern")
}

/// "Arc(TM) A770", "Arc B580", "Arc Pro A60". Not "Arc(TM) Graphics" and "Arc(TM) 140V GPU", which
/// are part of the processor.
static INTEL_CARD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bArc(\(TM\))?\s+(Pro\s+)?[AB]\d{2,3}"));
/// "Radeon 780M", "Radeon 8060S", "Vega 8 Graphics".
static AMD_INTEGRATED: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b\d{3,4}[MS]\b|\bVega\s+\d{1,2}\s+Graphics"));
/// "RX 7900 XTX", "Pro W7800", "FirePro", "Radeon VII", "Instinct", "R9 290".
static AMD_CARD: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\bRX[\s-]|\bPro\s+W\d|FirePro|Radeon\s+VII|Instinct|\bR[79]\s+\d{3}"));

pub fn is_integrated(gpu: &Device) -> bool {
    let name = &gpu.name;
    if same(&gpu.kind, "GpuNvidia") {
        false
    } else if contains(name, "Intel") {
        !INTEL_CARD.is_match(name)
    } else if contains(name, "AMD") || contains(name, "Radeon") {
        !AMD_CARD.is_match(name)
            && (contains(name, "Radeon(TM) Graphics")
                || contains(name, "Radeon Graphics")
                || AMD_INTEGRATED.is_match(name))
    } else {
        false
    }
}

fn symbol(currency: &str) -> &str {
    if is_blank(currency) { "$" } else { currency.trim() }
}

/// Puts the currency on the side of the number where it is normally written. Names made of letters
/// are kept apart from the digits by a no-break space; signs such as $ and € stay attached.
pub fn with_currency(number: &str, currency: &str) -> String {
    const AFTER: [&str; 7] = ["kr", "zł", "Kč", "Ft", "₽", "₴", "₫"];
    let currency = symbol(currency);
    if AFTER.iter().any(|c| same(c, currency)) {
        format!("{number}\u{A0}{currency}")
    } else if currency.ends_with(char::is_alphabetic) {
        format!("{currency}\u{A0}{number}")
    } else {
        format!("{currency}{number}")
    }
}

/// Small amounts get more decimals.
pub fn format_cost(amount: f64, currency: &str) -> String {
    let amount = if amount.is_finite() && amount > 0.0 { amount } else { 0.0 };
    let decimals = if amount < 0.1 { 4 } else { 2 + usize::from(amount < 10.0) };
    with_currency(&Culture::invariant().fixed(amount, decimals), currency)
}

pub fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours:02}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::{cpu_reading, sensor};
    use crate::settings::MonitorPower;

    fn device(name: &str, kind: &str, sensor_name: &str, value: f32) -> Device {
        Device { name: name.into(), kind: kind.into(), sensors: vec![sensor(sensor_name, value, "Power", "W", "")] }
    }

    fn cpu(watts: f32) -> Device {
        device("AMD Ryzen 9 9950X3D", "Cpu", "Package", watts)
    }

    fn nvidia(watts: f32) -> Device {
        device("NVIDIA GeForce RTX 5080", "GpuNvidia", "GPU Package", watts)
    }

    fn psu(watts: f32) -> Device {
        device("Corsair HX1200i", "Psu", "Input Power", watts)
    }

    fn settings(efficiency: i32, overhead: i32) -> Settings {
        Settings { psu_efficiency_percent: efficiency, base_system_overhead_watts: overhead, ..Settings::default() }
    }

    fn take(devices: Vec<Device>, settings: &Settings, connected: &[String]) -> Sample {
        sample(Some(&cpu_reading(65.0, devices)), settings, connected)
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn at(seconds: u64) -> Utc {
        Utc::parse("2026-12-10T12:00:00Z").unwrap() + Duration::from_secs(seconds)
    }

    #[test]
    fn estimate_divides_by_the_efficiency_and_skips_the_integrated_gpu() {
        let igpu = device("AMD Radeon(TM) Graphics", "GpuAmd", "GPU Package", 25.0);
        let sample = take(vec![cpu(120.0), nvidia(60.0), igpu.clone()], &settings(91, 40), &[]);
        assert!(sample.is_estimated && near(sample.wall, 220.0 / 0.91));
        assert_eq!((sample.cpu, sample.gpu, sample.overhead), (120.0, 60.0, 40.0));
        assert!(take(vec![cpu(120.0)], &settings(91, 40), &[]).gpu.is_sign_positive());
        assert_eq!(take(vec![igpu], &settings(91, 40), &[]).gpu, 25.0);
    }

    #[test]
    fn a_measuring_power_supply_comes_first() {
        let sample = take(vec![cpu(120.0), nvidia(60.0), psu(265.0)], &settings(91, 40), &[]);
        assert_eq!((sample.wall, sample.overhead, sample.is_estimated), (265.0, 85.0, false));
    }

    #[test]
    fn supply_output_is_converted_once_and_rails_are_never_wall_power() {
        let mut msi = device("MSI", "Psu", "PSU Out", 450.0);
        msi.sensors.push(sensor("PSU Efficiency", 90.0, "Level", "%", "efficiency"));
        let settings = settings(80, 40);
        let from_output = take(vec![msi.clone(), cpu(100.0), nvidia(300.0)], &settings, &[]);
        assert_eq!(from_output.wall, 500.0);
        assert_eq!(from_output.measured_efficiency_percent, Some(90));
        assert!(from_output.is_estimated);
        msi.sensors.push(sensor("Input Power", 501.0, "Power", "W", "input"));
        let direct = take(vec![msi], &settings, &[]);
        assert_eq!(direct.wall, 501.0);
        assert!(!direct.is_estimated);
        let mut corsair = device("Corsair", "Psu", "+12V", 250.0);
        assert_eq!(take(vec![cpu(120.0), corsair.clone()], &settings, &[]).wall, 200.0);
        corsair.sensors.push(sensor("Total Output", 320.0, "Power", "W", "total"));
        assert_eq!(take(vec![corsair], &settings, &[]).wall, 400.0);
    }

    #[test]
    fn every_cpu_package_counts_and_missing_power_does_not_bill_a_partial_reading() {
        let settings = settings(100, 0);
        let full = cpu_reading(65.0, vec![cpu(50.0), cpu(150.0), nvidia(50.0)]);
        let missing = cpu_reading(65.0, vec![cpu(50.0), device("CPU2", "Cpu", "Core", 5.0), nvidia(50.0)]);
        let mut tracker = PowerTracker::default();
        let mut record = |reading, time| tracker.record(Some(reading), &settings, &[], at(time));
        assert_eq!(record(&full, 0).now.cpu, 200.0);
        let partial = record(&missing, 4);
        assert!(partial.now.cpu_missing && partial.now.wall == 0.0);
        assert_eq!(record(&full, 8).kwh, 0.0);
        let next = record(&full, 12);
        assert_eq!(next.duration, Duration::from_secs(4));
        assert!(near(next.kwh, 250.0 * 4.0 / 3_600_000.0));
    }

    #[test]
    fn slow_refresh_counts_energy_and_cost_but_never_sleep() {
        let reading = cpu_reading(55.0, vec![cpu(250.0)]);
        for ms in [15_000, 20_000, 30_000, 45_000, 60_000] {
            let settings = Settings { refresh_interval_ms: ms, electricity_rate_per_kwh: 2.0, ..settings(100, 0) };
            let mut tracker = PowerTracker::default();
            let gap = Duration::from_millis(ms as u64 + 100);
            tracker.record(Some(&reading), &settings, &[], at(0));
            let after = tracker.record(Some(&reading), &settings, &[], at(0) + gap);
            assert_eq!(after.duration, gap);
            assert!(near(after.cost, 500.0 * gap.as_secs_f64() / 3_600_000.0));
            tracker.pause();
            let resumed = tracker.record(Some(&reading), &settings, &[], at(0) + gap + gap);
            assert_eq!((resumed.kwh, resumed.duration), (after.kwh, gap));
        }
    }

    #[test]
    fn energy_and_cost_add_up_without_the_time_asleep() {
        let settings = Settings { electricity_rate_per_kwh: 0.2, ..settings(100, 0) };
        let reading = cpu_reading(65.0, vec![cpu(360.0)]);
        let mut tracker = PowerTracker::default();
        tracker.record(Some(&reading), &settings, &[], at(0));
        let after = tracker.record(Some(&reading), &settings, &[], at(10));
        assert_eq!(after.duration, Duration::from_secs(10));
        assert!(near(after.kwh, 0.001) && near(after.cost, 0.0002));
        let slept = tracker.record(Some(&reading), &settings, &[], at(3600));
        assert_eq!((slept.duration, slept.kwh), (after.duration, after.kwh));
        tracker.reset(at(3600));
        let reset = tracker.snapshot(&settings);
        assert_eq!((reset.kwh, reset.duration, reset.history.len()), (0.0, Duration::ZERO, 1));
    }

    #[test]
    fn daily_cost_goes_on_with_the_average() {
        let settings = Settings { electricity_rate_per_kwh: 0.15, ..settings(100, 0) };
        let reading = cpu_reading(65.0, vec![cpu(200.0)]);
        let mut tracker = PowerTracker::default();
        let snapshots = (0..=360).map(|i| tracker.record(Some(&reading), &settings, &[], at(i * 10)));
        let last = snapshots.last().unwrap();
        assert_eq!((last.duration, last.history.len()), (Duration::from_secs(3600), 40));
        assert!(near(last.average_watts, 200.0) && near(last.daily_cost, 0.72) && near(last.hourly_cost * 24.0, 0.72));
    }

    #[test]
    fn only_enabled_and_connected_monitors_count_and_not_through_the_power_supply() {
        let monitor = |id: &str, enabled, watts| MonitorPower { id: id.into(), name: String::new(), enabled, watts };
        let connected = ["aoc-2402".to_string(), "PHL-C18F".to_string()];
        let mut settings = Settings {
            monitors: vec![monitor("AOC-2402", true, 45), monitor("PHL-C18F", true, 30), monitor("DEL-A0B1", true, 60)],
            ..settings(80, 0)
        };
        let sample = take(vec![cpu(100.0)], &settings, &connected);
        assert_eq!((sample.monitors, sample.wall), (75.0, 200.0));
        assert_eq!(take(vec![psu(300.0)], &settings, &connected).wall, 375.0);
        assert_eq!(take(vec![cpu(100.0)], &settings, &[]).monitors, 0.0);
        // Nothing is known about the PC, so nothing is charged.
        assert_eq!(super::sample(None, &settings, &connected).wall, 0.0);
        assert_eq!(take(Vec::new(), &settings, &connected).monitors, 0.0);
        settings.monitors[1].enabled = false;
        assert_eq!(take(vec![cpu(100.0)], &settings, &connected).monitors, 45.0);
    }

    #[test]
    fn costs_are_written_like_in_the_country() {
        for (amount, currency, expected) in [
            (0.0042, "$", "$0.0042"),
            (0.456, "€", "€0.456"),
            (12.345, "₺", "₺12.35"),
            (12.345, "R$", "R$12.35"),
            (0.0, "kr", "0.0000\u{A0}kr"),
            (12.345, "zł", "12.35\u{A0}zł"),
            (12.345, "₫", "12.35\u{A0}₫"),
            (12.345, "CHF", "CHF\u{A0}12.35"),
            (f64::NAN, " ", "$0.0000"),
        ] {
            assert_eq!(format_cost(amount, currency), expected);
        }
        assert_eq!(format_duration(Duration::from_secs(59 * 60 + 5)), "59:05");
        assert_eq!(format_duration(Duration::from_secs(100 * 3600)), "100:00:00");
    }

    #[test]
    fn integrated_graphics_are_known_by_name() {
        for (name, kind, expected) in [
            ("Intel(R) UHD Graphics 770", "GpuIntel", true),
            ("Intel(R) Arc(TM) Graphics", "GpuIntel", true),
            ("Intel(R) Arc(TM) 140V GPU (16GB)", "GpuIntel", true),
            ("Intel(R) Arc(TM) A770 Graphics", "GpuIntel", false),
            ("Intel(R) Arc(TM) B580 Graphics", "GpuIntel", false),
            ("AMD Radeon(TM) Graphics", "GpuAmd", true),
            ("AMD Radeon 780M Graphics", "GpuAmd", true),
            ("AMD Radeon(TM) 890M", "GpuAmd", true),
            ("AMD Radeon(TM) Vega 8 Graphics", "GpuAmd", true),
            ("AMD Radeon RX 7900 XTX", "GpuAmd", false),
            ("AMD Radeon RX 6800M", "GpuAmd", false),
            ("AMD Radeon Pro W7800", "GpuAmd", false),
            ("NVIDIA GeForce RTX 4090", "GpuNvidia", false),
        ] {
            assert_eq!(is_integrated(&device(name, kind, "", 0.0)), expected, "{name}");
        }
    }
}
