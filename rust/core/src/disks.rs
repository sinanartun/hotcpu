//! The disks as the widget shows them. Windows itself says how busy they are, without Administrator
//! rights.

use std::collections::{HashMap, VecDeque};

use crate::metrics::push;
use crate::reading::Reading;
use crate::text;
use crate::time::{SampleClock, Utc};

const HISTORY: usize = 40;

/// One look at a disk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    /// Stays the same between starts; the settings refer to it.
    pub id: String,
    pub name: String,
    /// "C: D:"
    pub volumes: String,
    pub is_system: bool,
    pub celsius: Option<f64>,
    pub used_bytes: u64,
    pub total_bytes: u64,
    /// Since Windows started.
    pub read_bytes: i64,
    pub written_bytes: i64,
}

/// A disk that stays in the computer, for the hardware details of the benchmark.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub name: String,
    pub serial: String,
    /// STORAGE_BUS_TYPE
    pub bus: u32,
    pub bytes: u64,
    pub is_system: bool,
}

impl Model {
    pub const RAID: u32 = 8;
    pub const STORAGE_SPACES: u32 = 16;

    /// Not FireWire (4), USB (7), iSCSI (9), an SD card (12) or a virtual disk (14, 15).
    pub fn is_internal(&self) -> bool {
        !matches!(self.bus, 4 | 7 | 9 | 12 | 14 | 15)
    }
}

/// Speeds are in bytes per second.
#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub sample: Sample,
    pub read_speed: f64,
    pub write_speed: f64,
    pub peak_speed: f64,
    pub read_history: Vec<f32>,
    pub write_history: Vec<f32>,
}

impl Disk {
    /// Nothing when Windows sees no volume on the disk.
    pub fn used_percent(&self) -> Option<f64> {
        let s = &self.sample;
        (s.total_bytes > 0).then(|| 100.0 * s.used_bytes as f64 / s.total_bytes as f64)
    }

    pub fn free_bytes(&self) -> u64 {
        self.sample.total_bytes.saturating_sub(self.sample.used_bytes)
    }

    pub fn label(&self) -> String {
        let Sample { name, volumes, .. } = &self.sample;
        if volumes.is_empty() { name.clone() } else { format!("{name} ({volumes})") }
    }
}

/// Turns the counters into speeds.
#[derive(Default)]
pub struct DiskTracker {
    known: HashMap<String, Known>,
    clock: SampleClock,
}

#[derive(Default)]
struct Known {
    read: i64,
    written: i64,
    peak: f64,
    reads: VecDeque<f32>,
    writes: VecDeque<f32>,
}

impl DiskTracker {
    pub fn record(&mut self, samples: Vec<Sample>, now: Utc, interval_ms: i32) -> Vec<Disk> {
        let seconds = self.clock.tick(now, interval_ms).map_or(0.0, |d| d.as_secs_f64());
        self.known.retain(|id, _| samples.iter().any(|s| s.id == *id));

        let mut record = |sample: Sample| {
            let is_known = self.known.contains_key(&sample.id);
            let known = self.known.entry(sample.id.clone()).or_default();
            let (mut read_speed, mut write_speed) = (0.0, 0.0);
            if is_known && seconds > 0.0 {
                read_speed = (sample.read_bytes - known.read).max(0) as f64 / seconds;
                write_speed = (sample.written_bytes - known.written).max(0) as f64 / seconds;
                push(&mut known.reads, read_speed, HISTORY);
                push(&mut known.writes, write_speed, HISTORY);
            }
            known.read = sample.read_bytes;
            known.written = sample.written_bytes;
            known.peak = known.peak.max(read_speed + write_speed);
            Disk {
                sample,
                read_speed,
                write_speed,
                peak_speed: known.peak,
                read_history: known.reads.iter().copied().collect(),
                write_history: known.writes.iter().copied().collect(),
            }
        };
        samples.into_iter().map(&mut record).collect()
    }
}

/// The chosen disk, or the one with Windows when none is chosen or it is not connected.
pub fn select<'a>(disks: &'a [Disk], chosen: Option<&str>) -> Option<&'a Disk> {
    disks
        .iter()
        .find(|d| Some(d.sample.id.as_str()) == chosen)
        .or_else(|| disks.iter().find(|d| d.sample.is_system))
        .or_else(|| disks.first())
}

/// Many SATA disks only tell their temperature to the sensor process. Two disks of one model can't
/// be told apart there, so those get none.
pub fn find_temperature(reading: &Reading, disk: &str) -> Option<f64> {
    let mut same = reading.devices.iter().filter(|d| d.kind == "Storage" && text::same(d.name.trim(), disk));
    let (Some(device), None) = (same.next(), same.next()) else { return None };
    device.sensors.iter().find(|s| s.kind == "Temperature" && s.value > 0.0).map(|s| s.value.into())
}

/// The first sensor of a STORAGE_TEMPERATURE_DATA_DESCRIPTOR, in °C.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_temperature(descriptor: &[u8]) -> Option<f64> {
    let number = |at: usize| Some(i16::from_le_bytes(descriptor.get(at..at + 2)?.try_into().ok()?));
    // 0 and 0x8000 mean that the disk does not say.
    number(26).filter(|&celsius| number(12) >= Some(1) && celsius > 0 && celsius < 150).map(f64::from)
}

#[cfg(windows)]
pub use self::windows::{DiskMonitor, read, read_models};

#[cfg(windows)]
mod windows {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};

    use ::windows::Win32::Foundation::HANDLE;
    use ::windows::Win32::Storage::FileSystem::*;
    use ::windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode};
    use ::windows::Win32::System::IO::DeviceIoControl;
    use ::windows::Win32::System::Ioctl::*;
    use ::windows::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};
    use ::windows::core::{HSTRING, Owned};

    use super::{Disk, DiskTracker, Model, Reading, Sample, Utc, find_temperature, parse_temperature};
    use crate::{folders, text};

    const MAX_DISKS: usize = 32;

    /// Reads the disks in the background, since one that is asleep can take seconds to answer.
    #[derive(Clone, Default)]
    pub struct DiskMonitor {
        tracker: Arc<Mutex<DiskTracker>>,
        is_busy: Arc<AtomicBool>,
    }

    impl DiskMonitor {
        pub fn pause(&self) {
            self.tracker.lock().unwrap_or_else(PoisonError::into_inner).clock.restart(None);
        }

        /// Hands the disks to `done` on another thread. Skipped while the last look is not finished.
        pub fn poll(&self, reading: Arc<Reading>, interval_ms: i32, done: impl FnOnce(Vec<Disk>) + Send + 'static) {
            if self.is_busy.swap(true, Ordering::AcqRel) {
                return;
            }
            let monitor = self.clone();
            std::thread::spawn(move || {
                let mut samples = read();
                for sample in &mut samples {
                    sample.celsius = sample.celsius.or_else(|| find_temperature(&reading, &sample.name));
                }
                let disks = monitor.tracker.lock().unwrap_or_else(PoisonError::into_inner).record(
                    samples,
                    Utc::now(),
                    interval_ms,
                );
                done(disks);
                monitor.is_busy.store(false, Ordering::Release);
            });
        }
    }

    pub fn read() -> Vec<Sample> {
        let volumes = volumes();
        let system = system_root();
        let mut samples: Vec<Sample> = Vec::new();
        for number in 0..MAX_DISKS {
            let Some(disk) = open(&format!(r"\\.\PhysicalDrive{number}")) else { continue };
            let Some(counters) = ask(&disk, IOCTL_DISK_PERFORMANCE, &[], 88) else { continue };
            let mine: Vec<&Volume> = volumes.iter().filter(|v| v.disk == number as u32).collect();
            let identity = Identity::read(&disk);
            if identity.is_removable && mine.is_empty() {
                continue; // An empty card reader.
            }
            let name = if identity.name.is_empty() { format!("Disk {number}") } else { identity.name };
            let mut id = format!("{name}|{}", identity.serial);
            if samples.iter().any(|s| s.id == id) {
                id += &format!("|{number}");
            }
            let counter = |at: usize| i64::from_le_bytes(counters[at..at + 8].try_into().expect("eight bytes"));
            samples.push(Sample {
                id,
                name,
                volumes: mine.iter().map(|v| v.root.trim_end_matches('\\')).collect::<Vec<_>>().join(" "),
                is_system: mine.iter().any(|v| text::same(&v.root, &system)),
                celsius: temperature(&disk),
                used_bytes: mine.iter().map(|v| v.used).sum(),
                total_bytes: mine.iter().map(|v| v.total).sum(),
                read_bytes: counter(0),
                written_bytes: counter(8),
            });
        }
        samples
    }

    /// Such as `C:\`.
    fn system_root() -> String {
        folders::windows_folder().to_string_lossy().chars().take(3).collect()
    }

    pub fn read_models() -> Vec<Model> {
        let system = system_root();
        let volumes = volumes();
        let model = |number: usize| {
            let disk = open(&format!(r"\\.\PhysicalDrive{number}"))?;
            let identity = Identity::read(&disk);
            if identity.is_removable || identity.name.is_empty() {
                return None;
            }
            // DISK_GEOMETRY_EX: the size follows the 24 bytes of DISK_GEOMETRY.
            let geometry = ask(&disk, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &[], 256);
            let bytes = geometry.map_or(0, |g| u64::from_le_bytes(g[24..32].try_into().expect("eight bytes")));
            let is_system = volumes.iter().any(|v| v.disk == number as u32 && text::same(&v.root, &system));
            Some(Model { name: identity.name, serial: identity.serial, bus: identity.bus, bytes, is_system })
        };
        (0..MAX_DISKS).filter_map(model).collect()
    }

    struct Volume {
        /// `C:\`
        root: String,
        disk: u32,
        used: u64,
        total: u64,
    }

    fn volumes() -> Vec<Volume> {
        // SAFETY: only for this thread, so that an empty drive opens no message of Windows.
        let letters = unsafe {
            let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, None);
            GetLogicalDrives()
        };
        let volume = |letter: u8| {
            let root = format!(r"{}:\", char::from(b'A' + letter));
            let path = HSTRING::from(&root);
            let (mut total, mut free) = (0, 0);
            // SAFETY: the path ends with a zero and the results outlive the call.
            unsafe {
                if !matches!(GetDriveTypeW(&path), DRIVE_FIXED | DRIVE_REMOVABLE) {
                    return None;
                }
                GetDiskFreeSpaceExW(&path, None, Some(&mut total), Some(&mut free)).ok()?;
            }
            let device = open(&format!(r"\\.\{}", &root[..2]))?;
            // STORAGE_DEVICE_NUMBER: kind, number of the disk, number of the partition.
            let number = ask(&device, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], 12)?;
            let disk = u32::from_le_bytes(number[4..8].try_into().ok()?);
            Some(Volume { root, disk, used: total.saturating_sub(free), total })
        };
        (0..26).filter(|letter| letters & 1 << letter != 0).filter_map(volume).collect()
    }

    #[derive(Default)]
    struct Identity {
        name: String,
        serial: String,
        is_removable: bool,
        bus: u32,
    }

    impl Identity {
        fn read(disk: &Owned<HANDLE>) -> Self {
            let Some(d) = ask_property(disk, StorageDeviceProperty) else { return Self::default() };
            // STORAGE_DEVICE_DESCRIPTOR gives the place of every text.
            let text = |at: usize| {
                let start = u32::from_le_bytes(d[at..at + 4].try_into().expect("four bytes")) as usize;
                let bytes = if start == 0 { &[][..] } else { d.get(start..).unwrap_or_default() };
                let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                // .NET's ASCII has a question mark for everything else.
                let char = |&b: &u8| if b.is_ascii() { char::from(b) } else { '?' };
                bytes[..end].iter().map(char).collect::<String>().trim().to_owned()
            };
            let name = format!("{} {}", text(12), text(16)).trim().to_owned();
            let bus = u32::from_le_bytes(d[28..32].try_into().expect("four bytes"));
            Self { name, serial: text(24), is_removable: d[10] != 0, bus }
        }
    }

    fn temperature(disk: &Owned<HANDLE>) -> Option<f64> {
        [StorageDeviceTemperatureProperty, StorageAdapterTemperatureProperty]
            .into_iter()
            .find_map(|property| parse_temperature(&ask_property(disk, property)?))
    }

    fn ask_property(disk: &Owned<HANDLE>, property: STORAGE_PROPERTY_ID) -> Option<Vec<u8>> {
        let mut query = [0; 12];
        query[..4].copy_from_slice(&property.0.to_le_bytes());
        ask(disk, IOCTL_STORAGE_QUERY_PROPERTY, &query, 1024)
    }

    /// Opens a device for questions only, which every user may.
    fn open(path: &str) -> Option<Owned<HANDLE>> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        // SAFETY: the handle is closed by `Owned`.
        unsafe {
            let handle =
                CreateFileW(&HSTRING::from(path), 0, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None);
            Some(Owned::new(handle.ok()?))
        }
    }

    fn ask(device: &Owned<HANDLE>, question: u32, input: &[u8], length: usize) -> Option<Vec<u8>> {
        let mut output = vec![0; length];
        let mut returned = 0;
        let input_pointer = (!input.is_empty()).then_some(input.as_ptr().cast());
        // SAFETY: both buffers are as long as said.
        unsafe {
            DeviceIoControl(
                **device,
                question,
                input_pointer,
                input.len() as u32,
                Some(output.as_mut_ptr().cast()),
                length as u32,
                Some(&mut returned),
                None,
            )
            .ok()?;
        }
        (returned > 0).then_some(output)
    }

    /// The disks of this PC, to hold against `HotCPU.RustCompare windows`. The serial number in the
    /// ID is left out.
    #[cfg(test)]
    #[test]
    #[ignore = "shows the state of this computer"]
    fn disks_of_this_computer() {
        for d in read() {
            println!(
                "disk {} [{}] system {} {:?} total {} id length {}",
                d.name,
                d.volumes,
                d.is_system,
                d.celsius,
                d.total_bytes,
                d.id.len()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::reading::{Device, cpu_reading, sensor};
    use crate::temperature::CELSIUS;

    fn sample(id: &str, read_bytes: i64, written_bytes: i64) -> Sample {
        let is_system = id == "system";
        let (used_bytes, total_bytes) = (600, 1000);
        Sample { id: id.into(), is_system, used_bytes, total_bytes, read_bytes, written_bytes, ..Sample::default() }
    }

    fn at(seconds: u64) -> Utc {
        Utc::parse("2026-01-01T00:00:00Z").unwrap() + Duration::from_secs(seconds)
    }

    #[test]
    fn the_speed_is_the_change_over_time() {
        let mut tracker = DiskTracker::default();
        assert_eq!(tracker.record(vec![sample("a", 5_000_000, 0)], at(0), 1000)[0].read_speed, 0.0);
        let disk = tracker.record(vec![sample("a", 9_000_000, 1_000_000)], at(2), 1000).remove(0);
        assert_eq!((disk.read_speed, disk.write_speed, disk.peak_speed), (2e6, 5e5, 2.5e6));
        assert_eq!(
            (disk.read_history.as_slice(), disk.used_percent(), disk.free_bytes()),
            (&[2e6f32][..], Some(60.0), 400)
        );
        // After a long pause or when the counter starts again there is no speed.
        assert_eq!(tracker.record(vec![sample("a", 9_000_000_000, 0)], at(3600), 1000)[0].read_speed, 0.0);
        assert_eq!(tracker.record(vec![sample("a", 5, 0)], at(3601), 1000)[0].read_speed, 0.0);
    }

    #[test]
    fn long_intervals_preserve_disk_rates_and_resume_restarts_the_baseline() {
        for ms in [30_000, 45_000, 60_000] {
            let mut tracker = DiskTracker::default();
            tracker.record(vec![sample("a", 0, 0)], at(0), ms);
            let gap = Duration::from_millis(ms as u64 + 100);
            let bytes = i64::from(ms + 100) * 10_000;
            let disk = tracker.record(vec![sample("a", bytes, bytes / 2)], at(0) + gap, ms).remove(0);
            assert_eq!((disk.read_speed, disk.write_speed), (10e6, 5e6));
            tracker.clock.restart(None);
            let wake = tracker.record(vec![sample("a", bytes * 2, bytes)], at(0) + gap + gap, ms).remove(0);
            assert_eq!((wake.read_speed, wake.write_speed), (0.0, 0.0));
        }
    }

    #[test]
    fn the_chosen_disk_comes_first_then_the_one_with_windows() {
        let disks = DiskTracker::default().record(vec![sample("a", 0, 0), sample("system", 0, 0)], at(0), 1000);
        for (chosen, id) in [(Some("a"), "a"), (None, "system"), (Some("unplugged"), "system")] {
            assert_eq!(select(&disks, chosen).unwrap().sample.id, id);
        }
        assert_eq!(select(&[], None), None);
    }

    #[test]
    fn a_temperature_can_be_missing() {
        let mut data = [0; 1024];
        assert_eq!(parse_temperature(&data), None);
        data[12] = 1;
        data[26] = 43;
        assert_eq!(parse_temperature(&data), Some(43.0));
        (data[26], data[27]) = (0, 0x80);
        assert_eq!((parse_temperature(&data), parse_temperature(&[1; 20])), (None, None));
    }

    #[test]
    fn a_model_that_is_there_twice_has_no_temperature() {
        let disk = |t| Device {
            name: "WDC WD40 ".into(),
            kind: "Storage".into(),
            sensors: vec![sensor("Temperature", t, "Temperature", CELSIUS, "t")],
        };
        assert_eq!(find_temperature(&cpu_reading(50.0, vec![disk(36.0)]), "wdc wd40"), Some(36.0));
        assert_eq!(find_temperature(&cpu_reading(50.0, vec![disk(36.0), disk(50.0)]), "WDC WD40"), None);
        assert_eq!(find_temperature(&cpu_reading(50.0, Vec::new()), "WDC WD40"), None);
    }
}
