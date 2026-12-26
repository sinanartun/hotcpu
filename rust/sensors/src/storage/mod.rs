// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Storage) and DiskInfoToolkit 1.1.2
// (Storage.cs, Partition.cs, Disk/DiskHandler.cs), Copyright (c) 2025 Florian K.

//! Disks: health, free space and how busy they are.

mod commands;
mod find;

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::{
    BusTypeAta, BusTypeNvme, BusTypeSata, BusTypeUnknown, BusTypeUsb, GetDiskFreeSpaceExW,
    IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, STORAGE_BUS_TYPE,
};
use windows::Win32::System::Ioctl::*;
use windows::core::HSTRING;

use self::commands::{AtaQuestion, AtaRoute, NvmeRoute, Through};
use crate::Hardware;
use crate::device::{Device, interfaces};
use crate::partitions::{LAYOUT_SIZE, Layout};
use crate::sensors::{Key, Kind, SensorList};
use crate::smart::{AtaIdentity, Attribute, Health, Interpreter, NvmeIdentity};

const ICON: &str = "💾";
const GENERIC_READ_WRITE: u32 = 0xC000_0000;
/// Disk makers count in thousands.
const GIGABYTE: f64 = 1e9;

/// Reads the disks on a thread of their own: one that is asleep needs many seconds to answer,
/// and the temperature of the processor must not wait for it.
pub struct Disks {
    requests: Sender<()>,
    answers: Receiver<Vec<Hardware>>,
    asked: Option<Instant>,
    latest: Option<Vec<Hardware>>,
}

impl Disks {
    pub fn open() -> Self {
        let (requests, requested) = channel();
        let (answer, answers) = channel();
        std::thread::spawn(move || {
            let mut disks = DiskList::open();
            while requested.recv().is_ok() && answer.send(disks.read()).is_ok() {}
        });
        Self { requests, answers, asked: None, latest: None }
    }

    /// The newest values there are. They are from an earlier reading while a disk takes long.
    pub fn read(&mut self) -> Vec<Hardware> {
        const NO_LONGER_TRUE: Duration = Duration::from_secs(20);
        let asked = *self.asked.get_or_insert_with(|| {
            _ = self.requests.send(());
            Instant::now()
        });
        let wait = Duration::from_millis(if self.latest.is_some() { 250 } else { 5000 });
        match self.answers.recv_timeout(wait) {
            Ok(hardware) => {
                self.latest = Some(hardware);
                self.asked = None;
            }
            Err(RecvTimeoutError::Timeout) if asked.elapsed() > NO_LONGER_TRUE => self.latest = Some(Vec::new()),
            Err(RecvTimeoutError::Timeout) => {}
            // HotCPU starts this process again when it ends.
            Err(RecvTimeoutError::Disconnected) => panic!("the thread that reads the disks ended"),
        }
        self.latest.clone().unwrap_or_default()
    }
}

struct DiskList {
    /// What Windows listed the last time.
    listed: Vec<String>,
    disks: Vec<Disk>,
    volumes: Volumes,
}

impl DiskList {
    fn open() -> Self {
        let mut disks = Self { listed: Vec::new(), disks: Vec::new(), volumes: Volumes::list() };
        disks.look_for_changes();
        disks
    }

    fn read(&mut self) -> Vec<Hardware> {
        self.look_for_changes();
        for disk in &mut self.disks {
            disk.update(&mut self.volumes);
        }
        self.disks.iter().map(|disk| disk.sensors.hardware(ICON, "Storage")).collect()
    }

    /// Disks come and go, above all those on USB.
    fn look_for_changes(&mut self) {
        let listed = interfaces(&GUID_DEVINTERFACE_DISK);
        if listed == self.listed {
            return;
        }
        let mut known = std::mem::take(&mut self.disks);
        for path in find::in_order(&listed) {
            let disk = match known.iter().position(|disk| disk.path == path) {
                Some(index) => Some(known.swap_remove(index)),
                // One that was there before and could not be read is not asked again.
                None if self.listed.contains(&path) => None,
                None => Disk::open(path),
            };
            self.disks.extend(disk);
        }
        self.listed = listed;
    }
}

/// How to get the health data.
enum Source {
    Nvme(NvmeRoute),
    Ata(AtaRoute, Interpreter),
    /// The disk has none, or none that can be trusted.
    Nothing,
}

struct Disk {
    path: String,
    number: u32,
    size: u64,
    source: Source,
    /// How many times in a row the health data could not be read.
    failures: u32,
    layout: Layout,
    activity: Option<Activity>,
    sensors: SensorList,
    keys: Keys,
}

struct Keys {
    temperature: Key,
    temperatures: Vec<Key>,
    life: Key,
    read: Key,
    written: Key,
    power_on_count: Key,
    power_on_hours: Key,
    used_space: Key,
    free_space: Key,
    read_activity: Key,
    write_activity: Key,
    total_activity: Key,
    read_rate: Key,
    write_rate: Key,
    spare: Vec<Key>,
    nand_written: Key,
}

impl Disk {
    /// None for a disk that says nothing about itself, such as a card reader without a card.
    /// The disk is only held open while it is asked, so that it can be ejected.
    fn open(path: String) -> Option<Self> {
        let device = Device::open(&path, GENERIC_READ_WRITE)?;
        let number: STORAGE_DEVICE_NUMBER = device.ask(IOCTL_STORAGE_GET_DEVICE_NUMBER, &())?;
        let size = size(&device)?;
        let description = Description::of(&device);
        if description.is_card_reader() || description.is_tiered() {
            return None;
        }
        // A USB disk whose name says so counts as NVMe even when its adapter hides that.
        let named_nvme = description.bus == BusTypeUsb
            && [&description.model, &path].iter().any(|text| has(text, &["nvme", "optane"]));
        let found = Found::identify(&device, description.bus, named_nvme)?;

        let nvme = named_nvme || matches!(found.source, Source::Nvme(_));
        let kind = if nvme {
            "nvme"
        } else if found.ssd {
            "ssd"
        } else {
            "hdd"
        };
        let mut sensors = SensorList::new(&found.model, format!("/{kind}/{}", number.DeviceNumber));
        let keys = Keys::add(&mut sensors, nvme, found.limits, size);
        Some(Self {
            path,
            number: number.DeviceNumber,
            size,
            source: found.source,
            failures: 0,
            layout: Layout::default(),
            activity: None,
            sensors,
            keys,
        })
    }

    fn update(&mut self, volumes: &mut Volumes) {
        let Some(device) = Device::open(&self.path, GENERIC_READ_WRITE) else {
            self.health_failed();
            return;
        };
        // First, because reading the health data is activity as well.
        self.update_activity(&device);
        match self.source.health(&device) {
            Some(health) => {
                self.failures = 0;
                self.show_health(&health);
            }
            None => self.health_failed(),
        }
        self.update_space(&device, volumes);
    }

    fn show_health(&mut self, health: &Health) {
        let Self { sensors, keys, .. } = self;
        sensors.set_or_clear(keys.temperature, health.temperature);
        for (&key, value) in keys.temperatures.iter().zip(health.temperatures) {
            sensors.set_or_clear(key, value);
        }
        sensors.set_or_clear(keys.life, health.life);
        sensors.set_or_clear(keys.read, health.read.map(|gigabytes| gigabytes as f32));
        sensors.set_or_clear(keys.written, health.written.map(|gigabytes| gigabytes as f32));
        sensors.set(keys.power_on_count, health.power_on_count as f32);
        sensors.set(keys.power_on_hours, health.power_on_hours as f32);
        for (i, &key) in keys.spare.iter().enumerate() {
            sensors.set_or_clear(key, health.spare.map(|spare| spare[i]));
        }
        sensors.set_or_clear(keys.nand_written, health.nand_written.map(|raw| raw as f32));
    }

    /// A single failure is not worth a gap. After that, no temperature is better than an old one.
    fn health_failed(&mut self) {
        self.failures += 1;
        if self.failures >= 3 {
            self.sensors.clear(self.keys.temperature);
            self.keys.temperatures.iter().for_each(|&key| self.sensors.clear(key));
        }
    }

    fn update_activity(&mut self, device: &Device) {
        let Some(now) = Activity::of(device) else { return };
        if let Some(last) = self.activity.replace(now) {
            let Self { sensors, keys, .. } = self;
            let [read, write, idle] = now.percent_since(&last);
            sensors.set_or_clear(keys.read_activity, read);
            sensors.set_or_clear(keys.write_activity, write);
            sensors.set_or_clear(keys.total_activity, idle.map(|idle| 100.0 - idle));
            let [read, written] = now.bytes_per_second_since(&last);
            sensors.set(keys.read_rate, read);
            sensors.set(keys.write_rate, written);
        }
    }

    fn update_space(&mut self, device: &Device, volumes: &mut Volumes) {
        let mut answer = vec![0; LAYOUT_SIZE];
        let layout = device
            .exchange(IOCTL_DISK_GET_DRIVE_LAYOUT_EX, &[], &mut answer)
            .map(|_| Layout::parse(&answer))
            .filter(|layout| layout.free_space_known && self.size > 0);
        let Some(layout) = layout else {
            self.sensors.clear(self.keys.used_space);
            self.sensors.clear(self.keys.free_space);
            return;
        };
        volumes.refresh(layout != self.layout);
        let free_in_volumes = layout.partitions.iter().filter_map(|&(start, _)| volumes.free(self.number, start)).sum();
        let free = layout.free(self.size, free_in_volumes) as f64;
        self.sensors.set(self.keys.used_space, (100.0 - 100.0 * free / self.size as f64) as f32);
        self.sensors.set(self.keys.free_space, (free / GIGABYTE) as f32);
        self.layout = layout;
    }
}

impl Keys {
    /// Adds all sensors in LibreHardwareMonitor's order. Those without a value are not sent.
    /// `limits` are the warning and the critical temperature.
    fn add(sensors: &mut SensorList, nvme: bool, limits: Option<[f32; 2]>, size: u64) -> Self {
        let mut add = |name: &str, index, kind| {
            let key = sensors.add(name, index, kind);
            sensors.show(key);
            key
        };
        let temperature = add(if nvme { "Composite Temperature" } else { "Temperature" }, 0, Kind::Temperature);
        let temperatures = (1..=8).map(|n| add(&format!("Temperature #{n}"), n, Kind::Temperature)).collect();
        let warning = add("Warning Temperature", 10, Kind::Temperature);
        let critical = add("Critical Temperature", 11, Kind::Temperature);
        let life = add("Life", 20, Kind::Level);
        let read = add("Data Read", 21, Kind::Data);
        let written = add("Data Written", 22, Kind::Data);
        let power_on_count = add("Power On Count", 23, Kind::Factor);
        let power_on_hours = add("Power On Hours", 24, Kind::Factor);
        let used_space = add("Used Space", 30, Kind::Load);
        let free_space = add("Free Space", 31, Kind::Data);
        let total_space = add("Total Space", 32, Kind::Data);
        let read_activity = add("Read Activity", 51, Kind::Load);
        let write_activity = add("Write Activity", 52, Kind::Load);
        let total_activity = add("Total Activity", 53, Kind::Load);
        let read_rate = add("Read Rate", 54, Kind::Throughput);
        let write_rate = add("Write Rate", 55, Kind::Throughput);
        let spare = ["Available Spare", "Available Spare Threshold", "Percentage Used"];
        let spare = spare.iter().zip(100..).map(|(name, index)| add(name, index, Kind::Level)).collect();
        let nand_written = add("NAND writes", 100, Kind::Data);

        if let Some([warning_at, critical_at]) = limits {
            sensors.set(warning, warning_at);
            sensors.set(critical, critical_at);
        }
        sensors.set(power_on_count, 0.0);
        sensors.set(power_on_hours, 0.0);
        sensors.set(total_space, (size as f64 / GIGABYTE) as f32);
        Self {
            temperature,
            temperatures,
            life,
            read,
            written,
            power_on_count,
            power_on_hours,
            used_space,
            free_space,
            read_activity,
            write_activity,
            total_activity,
            read_rate,
            write_rate,
            spare,
            nand_written,
        }
    }
}

impl Source {
    fn health(&self, disk: &Device) -> Option<Health> {
        match self {
            Self::Nvme(route) => Some(Health::from_nvme(&route.health(disk)?)),
            Self::Ata(route, interpreter) => {
                let data = route.ask(disk, AtaQuestion::Attributes).or_else(|| {
                    disk.wake_up();
                    route.ask(disk, AtaQuestion::Attributes)
                })?;
                let attributes = Attribute::table(&data);
                (!attributes.is_empty()).then(|| interpreter.health(&attributes))
            }
            // Nothing to be read is not a failure.
            Self::Nothing => Some(Health::default()),
        }
    }
}

/// A disk that has said what it is.
struct Found {
    model: String,
    ssd: bool,
    limits: Option<[f32; 2]>,
    source: Source,
}

impl Found {
    fn identify(disk: &Device, bus: STORAGE_BUS_TYPE, named_nvme: bool) -> Option<Self> {
        if [BusTypeUnknown, BusTypeAta, BusTypeSata].contains(&bus) {
            let ask = |target| Self::ata(disk, AtaRoute { through: Through::Windows, target });
            return ask(0xA0).or_else(|| {
                disk.wake_up();
                ask(0xB0)
            });
        }
        if bus == BusTypeNvme
            && let Some(found) = Self::nvme(disk, &NvmeRoute::DRIVERS)
        {
            return Some(found);
        }
        disk.wake_up();
        if named_nvme && let Some(found) = Self::nvme(disk, &NvmeRoute::USB) {
            return Some(found);
        }
        let found = [0xA0, 0xB0]
            .iter()
            .find_map(|&target| Through::USB.iter().find_map(|&through| Self::ata(disk, AtaRoute { through, target })));
        match found {
            // Buffalo's adapter describes an NVMe disk as a SATA one.
            Some(found) if has(&found.model, &["ssd-sctu3a"]) => {
                Self::nvme(disk, &[NvmeRoute::ASMedia]).or(Some(found))
            }
            Some(found) => Some(found),
            None => Self::nvme(disk, &NvmeRoute::USB),
        }
    }

    fn nvme(disk: &Device, routes: &[NvmeRoute]) -> Option<Self> {
        routes.iter().find_map(|&route| {
            let identity = NvmeIdentity::parse(&route.identity(disk)?)?;
            Some(Self {
                model: identity.model,
                ssd: true,
                limits: Some([identity.warning_temperature, identity.critical_temperature]),
                source: Source::Nvme(route),
            })
        })
    }

    fn ata(disk: &Device, route: AtaRoute) -> Option<Self> {
        let standard_adapter = route.through == Through::Standard;
        let identity = AtaIdentity::parse(&route.ask(disk, AtaQuestion::Identity)?, standard_adapter)?;
        if identity.must_not_be_asked() {
            return None;
        }
        let trusted = || {
            let data = route.ask(disk, AtaQuestion::Attributes)?;
            let attributes = Attribute::table(&data);
            // Nonsense is a different nonsense every time.
            let again = Attribute::table(&route.ask(disk, AtaQuestion::Attributes)?);
            if attributes.is_empty() || !Attribute::same_ids(&attributes, &again) {
                return None;
            }
            let interpreter = Interpreter::new(&identity, &attributes, &data);
            let limits = route.ask(disk, AtaQuestion::Limits);
            (limits.as_ref() != Some(&data) || interpreter.limits_equal_values()).then_some(interpreter)
        };
        let interpreter = trusted().or_else(|| if route.enable_health(disk) { trusted() } else { None });
        let source = interpreter.map_or(Source::Nothing, |interpreter| Source::Ata(route, interpreter));
        Some(Self { model: identity.model, ssd: identity.ssd, limits: None, source })
    }
}

/// What Windows knows about a disk without asking it.
struct Description {
    model: String,
    bus: STORAGE_BUS_TYPE,
    removable: bool,
}

impl Description {
    fn of(disk: &Device) -> Self {
        let mut answer = vec![0; 4096];
        // A standard query for the first property, all zeros. Without an answer it stays that way.
        _ = disk.exchange(IOCTL_STORAGE_QUERY_PROPERTY, &[0; 12], &mut answer);
        let number = |at: usize| u32::from_le_bytes([answer[at], answer[at + 1], answer[at + 2], answer[at + 3]]);
        let model = match number(12) as usize {
            0 => &[],
            at => answer.get(at..).unwrap_or_default(),
        };
        let model = model.split(|&b| b == 0).next().unwrap_or_default();
        Self {
            model: String::from_utf8_lossy(model).into_owned(),
            bus: STORAGE_BUS_TYPE(number(28) as _),
            removable: answer[10] != 0,
        }
    }

    fn is_card_reader(&self) -> bool {
        self.bus == BusTypeUsb && self.removable && has(&self.model, &["sd card"])
    }

    /// AMD StoreMI makes one disk out of several, and asking it for health data can end badly.
    fn is_tiered(&self) -> bool {
        has(&self.model, &["fuzedrive", "storemi"])
    }
}

/// `parts` in lower case.
fn has(text: &str, parts: &[&str]) -> bool {
    let text = text.to_ascii_lowercase();
    parts.iter().any(|part| text.contains(part))
}

/// None for a drive without a disk in it.
fn size(disk: &Device) -> Option<u64> {
    let mut answer = [0; 512];
    disk.exchange(IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &[], &mut answer)?;
    Some(u64::from_le_bytes(answer[24..32].try_into().expect("eight bytes")))
}

/// Windows' counters of a disk, all of them growing.
#[derive(Clone, Copy)]
struct Activity {
    at: Instant,
    counters: DISK_PERFORMANCE,
}

impl Activity {
    fn of(disk: &Device) -> Option<Self> {
        Some(Self { counters: disk.ask(IOCTL_DISK_PERFORMANCE, &())?, at: Instant::now() })
    }

    /// Reading, writing and doing nothing.
    fn percent_since(&self, last: &Self) -> [Option<f32>; 3] {
        let (now, last) = (&self.counters, &last.counters);
        let time = now.QueryTime - last.QueryTime;
        let percent = |spent: i64| (time > 0).then(|| (100.0 / time as f64 * spent as f64).min(100.0) as f32);
        [now.ReadTime - last.ReadTime, now.WriteTime - last.WriteTime, now.IdleTime - last.IdleTime].map(percent)
    }

    /// Read and written.
    fn bytes_per_second_since(&self, last: &Self) -> [f32; 2] {
        let seconds = (self.at - last.at).as_secs_f64();
        let (now, last) = (&self.counters, &last.counters);
        [now.BytesRead - last.BytesRead, now.BytesWritten - last.BytesWritten]
            .map(|bytes| (bytes as f64 / seconds) as f32)
    }
}

/// Which volume is on which part of which disk.
struct Volumes {
    list: Vec<Volume>,
    at: Instant,
}

struct Volume {
    disk: u32,
    start: u64,
    path: HSTRING,
}

impl Volumes {
    fn list() -> Self {
        let mut list = Vec::new();
        for path in interfaces(&GUID_DEVINTERFACE_VOLUME) {
            let mut answer = [0; 8 + 64 * 24];
            let Some(volume) = Device::open(&path, 0) else { continue };
            if volume.exchange(IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, &[], &mut answer).is_none() {
                continue;
            }
            let count = u32::from_le_bytes([answer[0], answer[1], answer[2], answer[3]]) as usize;
            list.extend(answer[8..].as_chunks::<24>().0.iter().take(count).map(|extent| Volume {
                disk: u32::from_le_bytes([extent[0], extent[1], extent[2], extent[3]]),
                start: u64::from_le_bytes(extent[8..16].try_into().expect("eight bytes")),
                path: HSTRING::from(format!("{path}\\")),
            }));
        }
        Self { list, at: Instant::now() }
    }

    /// Volumes can also change without the partitions doing so, but that is rare.
    fn refresh(&mut self, now: bool) {
        if now || self.at.elapsed() > Duration::from_secs(60) {
            *self = Self::list();
        }
    }

    /// The free bytes of the volume that starts there. None when Windows cannot read it.
    fn free(&self, disk: u32, start: u64) -> Option<u64> {
        let volume = self.list.iter().find(|volume| (volume.disk, volume.start) == (disk, start))?;
        let mut free = 0;
        // SAFETY: the path and the number outlive the call.
        unsafe { GetDiskFreeSpaceExW(&volume.path, Some(&mut free), None, None) }.ok()?;
        Some(free)
    }
}
