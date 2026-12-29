//! Memory and network for the widgets, and speeds and sizes as text.

use std::collections::VecDeque;

use crate::number::Culture;
use crate::reading::{Device, Reading, Sensor};
use crate::text;
use crate::time::{SampleClock, Utc};

const HISTORY: usize = 40;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    pub used_gb: f64,
    pub available_gb: f64,
    pub total_gb: f64,
    pub percent: f64,
}

/// Speeds are in bytes per second.
#[derive(Clone, Debug, PartialEq)]
pub struct Traffic {
    pub adapter: String,
    pub download: f64,
    pub upload: f64,
}

/// What the network did since the start or the last reset.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub now: Traffic,
    pub peak_download: f64,
    pub downloaded_bytes: f64,
    pub uploaded_bytes: f64,
    pub download_history: Vec<f32>,
    pub upload_history: Vec<f32>,
}

/// Follows memory and network from reading to reading.
#[derive(Default)]
pub struct MetricsTracker {
    memory: Memory,
    memory_history: VecDeque<f32>,
    traffic: Traffic,
    peak_download: f64,
    downloaded_bytes: f64,
    uploaded_bytes: f64,
    clock: SampleClock,
    download_history: VecDeque<f32>,
    upload_history: VecDeque<f32>,
}

impl MetricsTracker {
    pub fn record(&mut self, reading: &Reading, now: Utc, interval_ms: i32) {
        self.memory = Memory::of(reading);
        if self.memory.total_gb > 0.0 {
            push(&mut self.memory_history, self.memory.percent, HISTORY);
        } else {
            self.memory_history.clear();
        }

        self.traffic = Traffic::of(reading);
        self.peak_download = self.peak_download.max(self.traffic.download);
        if let Some(elapsed) = self.clock.tick(now, interval_ms) {
            let passed = elapsed.as_secs_f64();
            self.downloaded_bytes += self.traffic.download * passed;
            self.uploaded_bytes += self.traffic.upload * passed;
        }
        push(&mut self.download_history, self.traffic.download, HISTORY);
        push(&mut self.upload_history, self.traffic.upload, HISTORY);
    }

    /// The memory and its last percentages, oldest first.
    pub fn memory(&self) -> (&Memory, Vec<f32>) {
        (&self.memory, self.memory_history.iter().copied().collect())
    }

    pub fn session(&self) -> Session {
        Session {
            now: self.traffic.clone(),
            peak_download: self.peak_download,
            downloaded_bytes: self.downloaded_bytes,
            uploaded_bytes: self.uploaded_bytes,
            download_history: self.download_history.iter().copied().collect(),
            upload_history: self.upload_history.iter().copied().collect(),
        }
    }

    pub fn reset_session(&mut self, now: Utc) {
        self.downloaded_bytes = 0.0;
        self.uploaded_bytes = 0.0;
        self.peak_download = self.traffic.download;
        self.clock.restart(Some(now));
        self.download_history.clear();
        self.upload_history.clear();
    }

    pub fn pause(&mut self) {
        self.clock.restart(None);
    }
}

/// Adds a value and forgets the oldest ones.
pub(crate) fn push(values: &mut VecDeque<f32>, value: f64, max: usize) {
    values.push_back(value as f32);
    while values.len() > max {
        values.pop_front();
    }
}

impl Memory {
    /// The memory modules, not the virtual memory.
    pub fn of(reading: &Reading) -> Self {
        let is_virtual = |name: &str| text::contains(name, "Virtual");
        let all = || reading.devices.iter().filter(|d| text::same(&d.kind, "Memory"));
        let Some(memory) =
            all().find(|d| !is_virtual(&d.name) && d.sensors.iter().any(|s| text::same(&s.kind, "Data")))
        else {
            return Self::default();
        };
        let of_kind =
            |kind: &'static str| memory.sensors.iter().filter(move |s| text::same(&s.kind, kind) && is_valid(s.value));
        let find = |kind, name: &str, part: &str| -> Option<&Sensor> {
            of_kind(kind)
                .find(|s| text::same(&s.name, name))
                .or_else(|| of_kind(kind).find(|s| text::contains(&s.name, part) && !is_virtual(&s.name)))
        };
        let (Some(used), Some(available)) =
            (find("Data", "Memory Used", "Used"), find("Data", "Memory Available", "Available"))
        else {
            return Self::default();
        };
        let (used_gb, available_gb) = (f64::from(used.value), f64::from(available.value));
        let total_gb = used_gb + available_gb;
        let percent = match find("Load", "Memory", "") {
            Some(load) => load.value.into(),
            None if total_gb > 0.01 => used_gb / total_gb * 100.0,
            None => 0.0,
        };
        Self { used_gb, available_gb, total_gb, percent: percent.min(100.0) }
    }
}

impl Default for Traffic {
    fn default() -> Self {
        Self { adapter: "Network".into(), download: 0.0, upload: 0.0 }
    }
}

impl Traffic {
    /// All real adapters together, with the name of the busiest. Virtual ones repeat the traffic of
    /// the real ones, so they only count when there is nothing else.
    pub fn of(reading: &Reading) -> Self {
        let adapters = || reading.devices.iter().filter(|d| text::same(&d.kind, "Network"));
        let has_real = adapters().any(|d| !is_virtual_adapter(&d.name));
        let (mut download, mut upload) = (0.0, 0.0);
        let mut busiest: Option<(&Device, f64)> = None;
        for adapter in adapters().filter(|d| !has_real || !is_virtual_adapter(&d.name)) {
            let (mut down, mut up) = (0.0, 0.0);
            for sensor in adapter.sensors.iter().filter(|s| text::same(&s.kind, "Throughput") && is_valid(s.value)) {
                let speed = bytes_per_second(sensor.value, &sensor.unit);
                if text::contains(&sensor.name, "Download") {
                    down += speed;
                } else if text::contains(&sensor.name, "Upload") {
                    up += speed;
                }
            }
            download += down;
            upload += up;
            if busiest.is_none_or(|(_, traffic)| down + up > traffic) {
                busiest = Some((adapter, down + up));
            }
        }
        match busiest {
            Some((device, _)) => Self { adapter: short_name(&device.name), download, upload },
            None => Self::default(),
        }
    }
}

fn is_virtual_adapter(name: &str) -> bool {
    ["vEthernet", "Loopback", "Virtual", "Bluetooth"].iter().any(|part| text::contains(name, part))
}

fn short_name(name: &str) -> String {
    let name = name.trim();
    match name {
        "" => "Network".into(),
        _ if text::cut(name, 26).len() < name.len() => format!("{}…", text::cut(name, 25)),
        _ => name.into(),
    }
}

fn is_valid(value: f32) -> bool {
    value.is_finite() && value >= 0.0
}

/// Without a known unit the value already is in bytes per second.
pub fn bytes_per_second(value: f32, unit: &str) -> f64 {
    if !is_valid(value) {
        return 0.0;
    }
    let value = f64::from(value);
    let factors = [("GB/s", 1e9), ("MB/s", 1e6), ("KB/s", 1e3)];
    match factors.iter().find(|(name, _)| text::contains(unit, name)) {
        Some((_, factor)) => value * factor,
        None if text::contains(unit, "bps") => value / 8.0,
        None => value,
    }
}

/// A network speed in bits per second, the unit internet connections are sold in.
pub fn format_speed(bytes_per_second: f64) -> String {
    let bits = bits(bytes_per_second);
    let number = |value: f64, decimals| Culture::invariant().custom(value, decimals, decimals);
    let three_digits = |value: f64| {
        number(
            value,
            if value >= 99.95 {
                0
            } else if value >= 9.995 {
                1
            } else {
                2
            },
        )
    };
    // The limits lie just below each unit, so that rounding never gives "1000 Mbps".
    if bits >= 999_500_000.0 {
        format!("{} Gbps", number(bits / 1e9, 2))
    } else if bits >= 999_500.0 {
        format!("{} Mbps", three_digits(bits / 1e6))
    } else if bits >= 999.5 {
        format!("{} Kbps", three_digits(bits / 1e3))
    } else {
        format!("{} bps", bits.round_ties_even())
    }
}

/// The same for a tray icon of 16x16 pixels: "40K", ".4M", "05M", "2G". Four characters can't be read
/// there, so from 100 Mbps on the unit goes to a second line.
pub fn format_speed_compact(bytes_per_second: f64) -> String {
    let bits = bits(bytes_per_second);
    let round = |unit: f64| (bits / unit).round_ties_even();
    if bits >= 999_500_000.0 {
        format!("{}G", round(1e9).min(999.0))
    } else if bits >= 99_500_000.0 {
        format!("{}\nM", round(1e6))
    } else if bits >= 950_000.0 {
        format!("{:02}M", round(1e6))
    } else if bits >= 99_500.0 {
        format!(".{}M", round(1e5))
    } else {
        format!("{:02}K", round(1e3))
    }
}

fn bits(bytes_per_second: f64) -> f64 {
    if bytes_per_second.is_finite() && bytes_per_second > 0.0 { bytes_per_second * 8.0 } else { 0.0 }
}

/// An amount of transferred data: "15.0 MB".
pub fn format_data(bytes: f64) -> String {
    let bytes = if bytes.is_finite() && bytes > 0.0 { bytes } else { 0.0 };
    let number = |unit: f64, decimals| Culture::invariant().custom(bytes / unit, decimals, decimals);
    if bytes >= 1e9 {
        format!("{} GB", number(1e9, 2))
    } else if bytes >= 1e6 {
        format!("{} MB", number(1e6, 1))
    } else if bytes >= 1e3 {
        format!("{} KB", number(1e3, 1))
    } else {
        format!("{} B", bytes.round_ties_even())
    }
}

/// The speed of a disk or another device: "1.5 GB/s".
pub fn format_bytes_per_second(speed: f32, culture: &Culture) -> String {
    let speed = if speed.is_finite() && speed > 0.0 { speed } else { 0.0 };
    for (unit, name) in [(1e9, "GB/s"), (1e6, "MB/s"), (1e3, "KB/s")] {
        if speed >= unit {
            return format!("{} {name}", culture.fixed(speed / unit, 1));
        }
    }
    format!("{} B/s", culture.fixed(speed, 0))
}

/// The size of a disk as the Explorer shows it (1 GB = 1024 MB).
pub fn format_disk_size(bytes: u64, culture: &Culture) -> String {
    let gb = bytes as f64 / f64::from(1 << 30);
    if gb >= 1000.0 {
        format!("{} TB", culture.fixed(gb / 1024.0, 2))
    } else {
        format!("{} GB", culture.fixed(gb, if gb >= 10.0 { 0 } else { 1 }))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::reading::{cpu_reading, sensor};

    fn device(name: &str, kind: &str, sensors: &[(&str, f32, &str, &str)]) -> Device {
        let sensors = sensors.iter().map(|(name, value, kind, unit)| sensor(name, *value, kind, unit, name));
        Device { name: name.into(), kind: kind.into(), sensors: sensors.collect() }
    }

    fn adapter(name: &str, download: f32, upload: f32) -> Device {
        let sensors =
            [("Download Speed", download, "Throughput", "B/s"), ("Upload Speed", upload, "Throughput", "B/s")];
        device(name, "Network", &sensors)
    }

    #[test]
    fn memory_is_the_real_one() {
        let paged = [("Virtual Memory Used", 40.0, "Data", "GB"), ("Virtual Memory Available", 60.0, "Data", "GB")];
        let real = [
            ("Memory Used", 24.5, "Data", "GB"),
            ("Memory Available", 39.5, "Data", "GB"),
            ("Memory", 38.25, "Load", "%"),
        ];
        let devices = vec![device("Virtual Memory", "Memory", &paged), device("Generic Memory", "Memory", &real)];
        let memory = Memory::of(&cpu_reading(50.0, devices));
        assert_eq!(memory, Memory { used_gb: 24.5, available_gb: 39.5, total_gb: 64.0, percent: 38.25 });
        assert_eq!(Memory::of(&cpu_reading(50.0, Vec::new())), Memory::default());
        let without_load = cpu_reading(50.0, vec![device("Generic Memory", "Memory", &real[..2])]);
        assert_eq!(Memory::of(&without_load).percent, 24.5 / 64.0 * 100.0);
    }

    #[test]
    fn missing_physical_ram_does_not_leave_old_values_or_substitute_the_page_file() {
        let mut tracker = MetricsTracker::default();
        let data = [("Used", 16.0, "Data", "GB"), ("Available", 16.0, "Data", "GB")];
        let reading = cpu_reading(50.0, vec![device("Total Memory", "Memory", &data)]);
        let start = Utc::now();
        tracker.record(&reading, start, 500);
        assert_eq!(tracker.memory().0.percent, 50.0);
        let missing = cpu_reading(50.0, vec![device("Virtual Memory", "Memory", &data)]);
        tracker.record(&missing, start + Duration::from_secs(90), 500);
        assert_eq!(tracker.memory(), (&Memory::default(), vec![]));
        tracker.record(&reading, start + Duration::from_secs(91), 500);
        assert_eq!(tracker.memory().1, [50.0]);
    }

    #[test]
    fn traffic_at_one_minute_intervals_skips_the_resume_sample() {
        let mut tracker = MetricsTracker::default();
        let reading = cpu_reading(50.0, vec![adapter("Wi-Fi", 1e6, 250e3)]);
        let start = Utc::now();
        tracker.record(&reading, start, 60_000);
        tracker.record(&reading, start + Duration::from_millis(60_100), 60_000);
        tracker.pause();
        tracker.record(&reading, start + Duration::from_secs(120), 60_000);
        let session = tracker.session();
        assert_eq!((session.downloaded_bytes, session.uploaded_bytes), (60_100_000.0, 15_025_000.0));
    }

    #[test]
    fn virtual_adapters_only_count_alone() {
        let ether = adapter("vEthernet (Default Switch)", 9e6, 1e6);
        let real = adapter("Realtek Gaming 2.5GbE Family Controller", 12.5e6, 2.5e6);
        let traffic = Traffic::of(&cpu_reading(50.0, vec![ether.clone(), real]));
        assert_eq!((traffic.download, traffic.upload), (12.5e6, 2.5e6));
        assert_eq!(traffic.adapter, "Realtek Gaming 2.5GbE Fam…");
        assert_eq!(Traffic::of(&cpu_reading(50.0, vec![ether])).download, 9e6);
        assert_eq!(Traffic::of(&cpu_reading(50.0, Vec::new())), Traffic::default());
    }

    #[test]
    fn a_session_adds_up_and_skips_sleep() {
        let mut tracker = MetricsTracker::default();
        let start = Utc::parse("2026-12-14T12:00:00Z").unwrap();
        let reading = cpu_reading(50.0, vec![adapter("Ethernet", 1e6, 250e3)]);
        for seconds in [0, 2, 62, 64] {
            tracker.record(&reading, start + Duration::from_secs(seconds), 1000);
        }
        let session = tracker.session();
        assert_eq!((session.downloaded_bytes, session.uploaded_bytes), (4e6, 1e6));
        assert_eq!((session.peak_download, session.download_history.len()), (1e6, 4));

        tracker.reset_session(start + Duration::from_secs(65));
        let session = tracker.session();
        assert_eq!((session.downloaded_bytes, session.uploaded_bytes), (0.0, 0.0));
        assert!(session.download_history.is_empty());
    }

    #[test]
    fn speeds_are_written_in_bits() {
        for (bytes, text) in [
            (0.0, "0 bps"),
            (-5.0, "0 bps"),
            (100.0, "800 bps"),
            (1_000.0, "8.00 Kbps"),
            (4_560.0, "36.5 Kbps"),
            (124_990.0, "1.00 Mbps"),
            (4_560_000.0, "36.5 Mbps"),
            (12_500_000.0, "100 Mbps"),
            (124_990_000.0, "1.00 Gbps"),
            (312_500_000.0, "2.50 Gbps"),
        ] {
            assert_eq!(format_speed(bytes), text);
        }
        for (bytes, text) in [
            (0.0, "00K"),
            (5_000.0, "40K"),
            (12_450.0, ".1M"),
            (50_000.0, ".4M"),
            (118_700.0, ".9M"),
            (118_750.0, "01M"),
            (625_000.0, "05M"),
            (18_750_000.0, "150\nM"),
            (125_000_000.0, "1G"),
        ] {
            assert_eq!(format_speed_compact(bytes), text);
        }
    }

    #[test]
    fn sizes_are_short() {
        assert_eq!([1e3, 15e6, 2.5e9, 12.0].map(format_data), ["1.0 KB", "15.0 MB", "2.50 GB", "12 B"]);
        let german = Culture::new("de-DE");
        assert_eq!(format_bytes_per_second(1.5e9, &german), "1,5 GB/s");
        assert_eq!(format_disk_size(2 << 40, &german), "2,00 TB");
        assert_eq!(format_disk_size(5 << 30, &german), "5,0 GB");
    }
}
