// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Gpu/AmdGpu.cs and AmdGpuGroup.cs).

//! AMD cards and the graphics inside AMD processors. Their fans are only read, never controlled.

use std::cmp::Reverse;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use super::adl::{AdapterInfo, Adl, FanUnit, Frames, Log, LogData, QueryData, sensor};
use super::d3d::{self, Engines};
use super::{ICON, Reader};
use crate::sensors::{Key, Kind, SensorList};
use crate::{Hardware, dll};

const AMD: i32 = 0x1002;
/// Navi 3x: from here on the driver reports the power of the whole board.
const FAMILY_NAVI3: i32 = 145;

struct Keys {
    core: Key,
    memory: Key,
    vddc: Key,
    mvdd: Key,
    soc: Key,
    liquid: Key,
    plx: Key,
    hot_spot: Key,
    core_clock: Key,
    soc_clock: Key,
    memory_clock: Key,
    fan: Key,
    fan_percent: Key,
    core_voltage: Key,
    memory_voltage: Key,
    soc_voltage: Key,
    core_load: Key,
    memory_load: Key,
    core_power: Key,
    ppt: Key,
    soc_power: Key,
    package: Key,
    fps: Key,
    memory_used: Key,
    memory_free: Key,
    memory_total: Key,
}

struct Windows {
    device: String,
    dedicated: [Key; 3],
    shared: [Key; 3],
    engines: Engines,
}

pub struct Amd {
    adl: Rc<Adl>,
    adapter: i32,
    slot: (i32, i32),
    family: i32,
    overdrive: i32,
    overdrive_supported: bool,
    log: Option<Log>,
    frames: Option<Frames>,
    windows: Option<Windows>,
    keys: Keys,
    sensors: SensorList,
}

pub fn find() -> Vec<Box<dyn Reader>> {
    let Some(adl) = Adl::open().map(Rc::new) else { return Vec::new() };
    let mut cards: Vec<Amd> = Vec::new();
    let mut others: Vec<Amd> = Vec::new();
    // The driver lists a card once per display output.
    for info in adl.adapters() {
        let udid = dll::text(&info.udid);
        let slot = (info.bus, info.device);
        if udid.is_empty() || vendor(&udid).unwrap_or(info.vendor) != AMD || cards.iter().any(|c| c.slot == slot) {
            continue;
        }
        let card = Amd::new(&adl, &info);
        if card.log.as_ref().is_some_and(|log| !log.sensors.is_empty()) { &mut cards } else { &mut others }.push(card);
    }
    // Of the outputs without a log, the one that knows the most. The sort keeps their order.
    others.sort_by_key(|card| Reverse(card.sensors.shown()));
    let mut found: Vec<Amd> = Vec::new();
    for card in others {
        if !cards.iter().chain(&found).any(|c| c.slot == card.slot) {
            found.push(card);
        }
    }
    found.sort_by_key(|card| card.adapter);
    cards.into_iter().chain(found).map(|card| Box::new(card) as Box<dyn Reader>).collect()
}

/// The driver's own vendor field is wrong on Windows; the number is in `PCI_VEN_1002&DEV_...`.
fn vendor(udid: &str) -> Option<i32> {
    i32::from_str_radix(udid.split_once("PCI_VEN_")?.1.split_once('&')?.0, 16).ok()
}

impl Amd {
    fn new(adl: &Rc<Adl>, info: &AdapterInfo) -> Self {
        let adapter = info.index;
        let mut list = SensorList::new(&dll::text(&info.name), format!("/gpu-amd/{adapter}"));
        let mut add = |name, index, kind| list.add(name, index, kind);
        let keys = Keys {
            core: add("GPU Core", 0, Kind::Temperature),
            memory: add("GPU Memory", 1, Kind::Temperature),
            vddc: add("GPU VR VDDC", 2, Kind::Temperature),
            mvdd: add("GPU VR MVDD", 3, Kind::Temperature),
            soc: add("GPU VR SoC", 4, Kind::Temperature),
            liquid: add("GPU Liquid", 5, Kind::Temperature),
            plx: add("GPU PLX", 6, Kind::Temperature),
            hot_spot: add("GPU Hot Spot", 7, Kind::Temperature),
            core_clock: add("GPU Core", 0, Kind::Clock),
            soc_clock: add("GPU SoC", 1, Kind::Clock),
            memory_clock: add("GPU Memory", 2, Kind::Clock),
            fan: add("GPU Fan", 0, Kind::Fan),
            fan_percent: add("GPU Fan", 0, Kind::Control),
            core_voltage: add("GPU Core", 0, Kind::Voltage),
            memory_voltage: add("GPU Memory", 1, Kind::Voltage),
            soc_voltage: add("GPU SoC", 2, Kind::Voltage),
            core_load: add("GPU Core", 0, Kind::Load),
            memory_load: add("GPU Memory", 1, Kind::Load),
            core_power: add("GPU Core", 0, Kind::Power),
            ppt: add("GPU PPT", 1, Kind::Power),
            soc_power: add("GPU SoC", 2, Kind::Power),
            package: add("GPU Package", 3, Kind::Power),
            fps: add("Fullscreen FPS", 0, Kind::Factor),
            memory_used: add("GPU Memory Used", 0, Kind::SmallData),
            memory_free: add("GPU Memory Free", 1, Kind::SmallData),
            memory_total: add("GPU Memory Total", 2, Kind::SmallData),
        };
        let windows = Windows::find(&mut list, &dll::text(&info.pnp));

        if let Some(bytes) = adl.memory_bytes(adapter) {
            list.set(keys.memory_total, (bytes / 1024 / 1024) as f32);
        }
        let frames = Frames::start(adl, adapter);
        if frames.is_some() {
            list.set(keys.fps, -1.0);
        }
        let family = adl.family(adapter);
        let (overdrive, overdrive_supported) = adl.overdrive(adapter);

        let mut card = Self {
            adl: adl.clone(),
            adapter,
            slot: (info.bus, info.device),
            family,
            overdrive,
            overdrive_supported,
            log: Log::start(adl, adapter, family),
            frames,
            windows,
            keys,
            sensors: list,
        };
        card.update();
        card
    }

    fn update(&mut self) {
        let Self { adl, adapter, keys, sensors, .. } = self;
        let adapter = *adapter;
        if let Some(windows) = &mut self.windows {
            windows.update(sensors);
        }

        if let Some(used) = adl.memory_used_megabytes(adapter) {
            sensors.set(keys.memory_used, used as f32);
        }
        if let (Some(total), Some(used)) = (sensors.value(keys.memory_total), sensors.value(keys.memory_used)) {
            sensors.set(keys.memory_free, total - used);
        }
        if let Some(fps) = self.frames.as_ref().and_then(Frames::per_second) {
            sensors.set(keys.fps, fps);
        }

        if self.overdrive_supported {
            sensors.set_or_clear(keys.core, adl.temperature(adapter));
            sensors.set_or_clear(keys.fan, adl.fan_speed(adapter, FanUnit::Rpm));
            sensors.set_or_clear(keys.fan_percent, adl.fan_speed(adapter, FanUnit::Percent));

            let activity = adl.activity(adapter);
            let positive = |value: i32, scale: f32| (value > 0).then_some(scale * value as f32);
            sensors.set_or_clear(keys.core_clock, activity.and_then(|a| positive(a.engine_clock, 0.01)));
            sensors.set_or_clear(keys.memory_clock, activity.and_then(|a| positive(a.memory_clock, 0.01)));
            sensors.set_or_clear(keys.core_voltage, activity.and_then(|a| positive(a.vddc, 0.001)));
            sensors.set_or_clear(keys.core_load, activity.map(|a| a.percent.min(100) as f32));

            if self.overdrive >= 6 {
                for (which, key) in [(0, keys.package), (1, keys.ppt), (2, keys.soc_power), (3, keys.core_power)] {
                    sensors.set_or_clear(key, adl.power(adapter, which));
                }
            }
            if self.overdrive >= 7 {
                // The first one is in thousandths of a degree.
                if let Some(t) = adl.temperature_n(adapter, 1).filter(|t| (-256_000..=256_000).contains(t)) {
                    sensors.set(keys.core, (0.001 * f64::from(t)) as f32);
                }
                let others = [keys.memory, keys.vddc, keys.mvdd, keys.liquid, keys.plx, keys.hot_spot];
                for (which, key) in (2..).zip(others) {
                    // Some cards report 54000 °C for a sensor they do not have.
                    let t = adl.temperature_n(adapter, which).filter(|t| (-256..=256).contains(t));
                    sensors.set_or_clear(key, t.map(|t| t as f32));
                }
            }
        }

        if self.overdrive >= 8 || !self.overdrive_supported {
            let newest = Newest {
                query: adl.query(adapter),
                log: self.log.as_ref().and_then(Log::read).filter(|data| is_current(data, file_time_now())),
                in_log: self.log.as_ref().map(|log| log.sensors.as_slice()).unwrap_or_default(),
            };
            // The order is the one HotCPU lists the sensors in. The ones that `clear` when there
            // is no value come from this interface alone; the others may have an older answer.
            let mut show = |id, key, scale, clear: bool| {
                match newest.value(id) {
                    Some(value) => sensors.set(key, value * scale),
                    None if clear => sensors.clear(key),
                    None => {}
                }
                newest.supports(id)
            };
            show(sensor::CORE_CLOCK, keys.core_clock, 1.0, false);
            show(sensor::SOC_CLOCK, keys.soc_clock, 1.0, true);
            show(sensor::MEMORY_CLOCK, keys.memory_clock, 1.0, false);
            show(sensor::EDGE, keys.core, 1.0, false);
            show(sensor::MEMORY, keys.memory, 1.0, false);
            show(sensor::VR_VDDC, keys.vddc, 1.0, false);
            show(sensor::VR_MVDD, keys.mvdd, 1.0, false);
            show(sensor::LIQUID, keys.liquid, 1.0, false);
            show(sensor::PLX, keys.plx, 1.0, false);
            show(sensor::HOT_SPOT, keys.hot_spot, 1.0, false);
            show(sensor::SOC, keys.soc, 1.0, true);
            show(sensor::FAN_RPM, keys.fan, 1.0, false);
            show(sensor::FAN_PERCENT, keys.fan_percent, 1.0, false);
            show(sensor::CORE_VOLTAGE, keys.core_voltage, 0.001, false);
            show(sensor::SOC_VOLTAGE, keys.soc_voltage, 0.001, true);
            show(sensor::MEMORY_VOLTAGE, keys.memory_voltage, 0.001, true);
            show(sensor::CORE_LOAD, keys.core_load, 1.0, false);
            show(sensor::MEMORY_LOAD, keys.memory_load, 1.0, true);
            if self.family >= FAMILY_NAVI3 || !show(sensor::ASIC_POWER, keys.package, 1.0, false) {
                show(sensor::BOARD_POWER, keys.package, 1.0, false);
            }
            show(sensor::CORE_POWER, keys.core_power, 1.0, false);
            show(sensor::SOC_POWER, keys.soc_power, 1.0, false);
        }
    }
}

impl Reader for Amd {
    fn read(&mut self) -> Hardware {
        self.update();
        self.sensors.hardware(ICON, "GpuAmd")
    }
}

/// The two newer ways to ask for a sensor. The log is preferred while it is current.
struct Newest<'a> {
    log: Option<LogData>,
    in_log: &'a [u16],
    query: Option<QueryData>,
}

impl Newest<'_> {
    fn queried(&self, id: u16) -> Option<f32> {
        let data = self.query.as_ref()?.sensors[usize::from(id)];
        (data.supported != 0).then_some(data.value as f32)
    }

    fn supports(&self, id: u16) -> bool {
        self.in_log.contains(&id) || self.queried(id).is_some()
    }

    fn value(&self, id: u16) -> Option<f32> {
        match &self.log {
            Some(log) if self.in_log.contains(&id) => logged(&log.values, id),
            _ => self.queried(id),
        }
    }
}

fn logged(values: &[u32], id: u16) -> Option<f32> {
    let pairs = values.as_chunks::<2>().0.iter().take_while(|pair| pair[0] != 0);
    pairs.filter(|pair| pair[0] == u32::from(id)).last().map(|pair| pair[1] as f32)
}

/// Now, in the unit of the log's time: 100 ns since 1601.
fn file_time_now() -> u64 {
    const UNIX_EPOCH_IN_FILE_TIME: u64 = 116_444_736_000_000_000;
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    UNIX_EPOCH_IN_FILE_TIME + (since_1970.as_nanos() / 100) as u64
}

/// False when the driver never wrote the log, or stopped. Its clock may be in local time.
fn is_current(data: &LogData, now: u64) -> bool {
    const TWO_DAYS: u64 = 48 * 3600 * 10_000_000;
    const ONE_DAY_MS: u32 = 86_400_000;
    data.last_updated != 0 && data.sample_rate <= ONE_DAY_MS && data.last_updated.abs_diff(now) <= TWO_DAYS
}

impl Windows {
    fn find(sensors: &mut SensorList, pnp: &str) -> Option<Self> {
        let pnp = pnp.to_ascii_uppercase();
        if pnp.is_empty() {
            return None;
        }
        let (device, info) = d3d::devices().into_iter().find_map(|device| {
            let path = d3d::instance_path(&device).to_ascii_uppercase();
            if path.contains(&pnp) || pnp.contains(&path) {
                d3d::read(&device).map(|info| (device, info))
            } else {
                None
            }
        })?;
        let mut three = |what: &str, first: usize| {
            let mut index = first..;
            ["Used", "Free", "Total"]
                .map(|n| sensors.add(&format!("D3D {what} Memory {n}"), index.next().unwrap_or(0), Kind::SmallData))
        };
        let (dedicated, shared) = (three("Dedicated", 3), three("Shared", 6));
        let engines = Engines::new(sensors, 2, &info);
        Some(Self { device, dedicated, shared, engines })
    }

    fn update(&mut self, sensors: &mut SensorList) {
        let Some(info) = d3d::read(&self.device) else { return };
        let values = |used: u64, limit: u64| {
            let (used, limit) = (used as f32 / d3d::MEGABYTE, limit as f32 / d3d::MEGABYTE);
            [used, limit - used, limit]
        };
        let dedicated = values(info.dedicated_used, info.video_memory_limit);
        let shared = values(info.shared_used, info.shared_limit);
        // The dedicated ones from the total to the used memory, which is the order HotCPU lists them in.
        self.dedicated.iter().zip(dedicated).rev().for_each(|(&key, value)| sensors.set(key, value));
        self.shared.iter().zip(shared).for_each(|(&key, value)| sensors.set(key, value));
        self.engines.update(sensors, &info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vendor_is_in_the_udid() {
        assert_eq!(vendor("PCI_VEN_1002&DEV_73BF&SUBSYS_0E3A1002&REV_C1_6&1A2B"), Some(AMD));
        assert_eq!(vendor("something else"), None);
    }

    #[test]
    fn the_log_ends_at_sensor_zero() {
        let values = [8, 45, 19, 7, 0, 0, 27, 99];
        assert_eq!(logged(&values, 19), Some(7.0));
        assert_eq!(logged(&values, 27), None);
    }

    #[test]
    fn an_old_log_is_not_used() {
        let now = 133_000_000_000_000_000;
        let log = |last_updated, sample_rate| LogData {
            version: 1,
            sample_rate,
            last_updated,
            values: [0; 512],
            reserved: [0; 256],
        };
        assert!(is_current(&log(now - 10_000_000, 1000), now));
        assert!(is_current(&log(now + 3 * 3600 * 10_000_000, 1000), now)); // Local time.
        assert!(!is_current(&log(now - 72 * 3600 * 10_000_000, 1000), now));
        assert!(!is_current(&log(0, 1000), now));
        assert!(!is_current(&log(now, u32::MAX), now));
    }
}
