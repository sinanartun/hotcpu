// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Gpu/IntelDiscreteGpu.cs, IntelIntegratedGpu.cs
// and IntelGpuGroup.cs).

//! Intel Arc cards, and the graphics inside Intel processors.

use std::rc::Rc;
use std::time::Instant;

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_Address, DEVPKEY_Device_BusNumber, DEVPROP_TYPE_UINT32, DEVPROPTYPE,
};
use windows::Win32::Foundation::DEVPROPKEY;
use windows::core::HSTRING;

use super::d3d::{self, Engines};
use super::igcl::{Handle, Igcl, Item, Properties, Slot, Telemetry};
use super::{ICON, Reader};
use crate::cpuid::{CpuInfo, Vendor};
use crate::pawnio::Module;
use crate::sensors::{Key, Kind, SensorList, escape};
use crate::{Hardware, decode};

pub fn find() -> Vec<Box<dyn Reader>> {
    let igcl = Igcl::open().map(Rc::new);
    let mut found: Vec<Box<dyn Reader>> = Vec::new();
    let mut integrated = None;
    if let Some(igcl) = &igcl {
        for handle in igcl.devices() {
            let Some(properties) = igcl.properties(handle).filter(Properties::is_graphics) else { continue };
            if properties.is_integrated() {
                integrated = integrated.or(Some(handle));
            } else {
                found.push(Box::new(Card::new(igcl.clone(), handle, &properties)));
            }
        }
    }

    let cpu = CpuInfo::read();
    if cpu.vendor == Vendor::Intel {
        for device in d3d::devices().into_iter().filter(|d| d.contains("VEN_8086")) {
            if let Some(info) = d3d::read(&device).filter(|info| info.integrated) {
                let telemetry = igcl.clone().zip(integrated);
                found.push(Box::new(Integrated::new(&cpu, telemetry, device, &info)));
            }
        }
    }
    found
}

/// An Arc card.
struct Card {
    igcl: Rc<Igcl>,
    handle: Handle,
    windows: Option<String>,
    fans: Vec<Key>,
    keys: Keys,
    last: Option<Counters>,
    started: Instant,
    sensors: SensorList,
}

struct Keys {
    core: Key,
    memory: Key,
    core_clock: Key,
    memory_clock: Key,
    core_voltage: Key,
    memory_voltage: Key,
    package: Key,
    total: Key,
    load: Key,
    render: Key,
    media: Key,
    memory_free: Key,
    memory_used: Key,
    memory_total: Key,
    memory_load: Key,
    read: Key,
    write: Key,
}

/// Values that only grow. What is shown is how fast they do.
#[derive(Clone, Copy)]
struct Counters {
    seconds: f64,
    energy: [Option<f64>; 2],
    activity: [Option<f64>; 3],
}

impl Counters {
    fn new(telemetry: &Telemetry, clock: f64) -> Self {
        let activity = [&telemetry.global_activity, &telemetry.render_activity, &telemetry.media_activity];
        Self {
            seconds: telemetry.time.value().unwrap_or(clock),
            energy: [telemetry.gpu_energy.value(), telemetry.card_energy.value()],
            activity: activity.map(Item::value),
        }
    }

    fn rate(now: Option<f64>, last: Option<f64>, seconds: f64) -> Option<f64> {
        (seconds > 0.0).then_some((now? - last?) / seconds)
    }

    fn watts(&self, last: &Self) -> [Option<f32>; 2] {
        std::array::from_fn(|i| {
            Self::rate(self.energy[i], last.energy[i], self.seconds - last.seconds).map(|w| w.max(0.0) as f32)
        })
    }

    fn percent(&self, last: &Self) -> [Option<f32>; 3] {
        std::array::from_fn(|i| {
            Self::rate(self.activity[i], last.activity[i], self.seconds - last.seconds)
                .filter(|&rate| rate >= 0.0)
                .map(|rate| (rate * 100.0).min(100.0) as f32)
        })
    }
}

impl Card {
    fn new(igcl: Rc<Igcl>, handle: Handle, properties: &Properties) -> Self {
        let mut list = SensorList::new(&properties.name(), format!("/gpu-intel/0x{:04X}", properties.device));
        let mut add = |name, index, kind| list.add(name, index, kind);
        let keys = Keys {
            core: add("GPU Core", 0, Kind::Temperature),
            memory: add("GPU Memory", 1, Kind::Temperature),
            core_clock: add("GPU Core", 0, Kind::Clock),
            memory_clock: add("GPU Memory", 1, Kind::Clock),
            core_voltage: add("GPU Core", 0, Kind::Voltage),
            memory_voltage: add("GPU Memory", 1, Kind::Voltage),
            package: add("GPU Package", 0, Kind::Power),
            total: add("GPU Total", 1, Kind::Power),
            load: add("GPU Core", 0, Kind::Load),
            render: add("GPU Render/Compute", 1, Kind::Load),
            media: add("GPU Media", 2, Kind::Load),
            memory_free: add("GPU Memory Free", 0, Kind::SmallData),
            memory_used: add("GPU Memory Used", 1, Kind::SmallData),
            memory_total: add("GPU Memory Total", 2, Kind::SmallData),
            memory_load: add("GPU Memory", 3, Kind::Load),
            read: add("GPU Memory Read", 0, Kind::Throughput),
            write: add("GPU Memory Write", 1, Kind::Throughput),
        };
        let fan_count = igcl.fans(handle).len();
        let fans = (0..fan_count)
            .map(|i| {
                let name = if fan_count == 1 { "GPU Fan".into() } else { format!("GPU Fan {}", i + 1) };
                list.add(&name, i, Kind::Fan)
            })
            .collect();

        let mut card = Self {
            windows: windows_device(properties),
            igcl,
            handle,
            fans,
            keys,
            last: None,
            started: Instant::now(),
            sensors: list,
        };
        card.update();
        card
    }

    fn update(&mut self) {
        let Self { igcl, keys, sensors, .. } = self;
        let Some(telemetry) = igcl.telemetry(self.handle) else { return };

        let now = Counters::new(&telemetry, self.started.elapsed().as_secs_f64());
        let watts = self.last.map_or([None; 2], |last| now.watts(&last));
        let percent = self.last.map_or([None; 3], |last| now.percent(&last));
        self.last = Some(now);

        let value = |item: &Item| item.value().map(|v| v as f32);
        let clock = igcl.memory_clock(self.handle).or_else(|| telemetry.memory_clock.value());
        for (key, value) in [
            (keys.package, watts[0]),
            (keys.total, watts[1]),
            (keys.core, value(&telemetry.gpu_temperature)),
            (keys.memory, value(&telemetry.memory_temperature)),
            (keys.core_clock, value(&telemetry.gpu_clock)),
            (keys.memory_clock, clock.map(|c| c as f32)),
            (keys.core_voltage, value(&telemetry.gpu_voltage)),
            (keys.memory_voltage, value(&telemetry.memory_voltage)),
            (keys.load, percent[0]),
            (keys.render, percent[1]),
            (keys.media, percent[2]),
        ] {
            sensors.set_or_clear(key, value);
        }

        if let Some(info) = self.windows.as_deref().and_then(d3d::read).filter(|info| info.video_memory_limit > 0) {
            let (used, total) = (info.dedicated_used, info.video_memory_limit);
            sensors.set(keys.memory_total, total as f32 / d3d::MEGABYTE);
            sensors.set(keys.memory_used, used as f32 / d3d::MEGABYTE);
            sensors.set(keys.memory_free, total.saturating_sub(used) as f32 / d3d::MEGABYTE);
            sensors.set(keys.memory_load, (used as f64 / total as f64 * 100.0) as f32);
        }

        sensors.set_or_clear(keys.read, bytes_per_second(&telemetry.memory_read));
        sensors.set_or_clear(keys.write, bytes_per_second(&telemetry.memory_write));

        let fans = igcl.fans(self.handle);
        for (i, &key) in self.fans.iter().enumerate() {
            sensors.set_or_clear(key, fans.get(i).and_then(|&fan| igcl.fan_rpm(fan)));
        }
    }
}

impl Reader for Card {
    fn read(&mut self) -> Hardware {
        self.update();
        self.sensors.hardware(ICON, "GpuIntel")
    }
}

fn bytes_per_second(item: &Item) -> Option<f32> {
    const GIGABYTES: i32 = 12;
    const MEGABYTES: i32 = 14;
    let factor = match item.units {
        GIGABYTES => 1024.0 * 1024.0 * 1024.0,
        MEGABYTES => 1024.0 * 1024.0,
        _ => 1.0,
    };
    item.value().filter(|&v| v >= 0.0).map(|v| (v * factor) as f32)
}

/// Finds the card among the ones Windows lists.
fn windows_device(card: &Properties) -> Option<String> {
    let ids = [format!("VEN_{:04X}", card.vendor), format!("DEV_{:04X}", card.device)];
    d3d::devices().into_iter().find(|device| {
        let upper = device.to_ascii_uppercase();
        ids.iter().all(|id| upper.contains(id))
            && slot(device).is_none_or(|slot| slot == card.slot)
            && d3d::read(device).is_some()
    })
}

/// Where Windows says that a card is plugged in.
fn slot(device: &str) -> Option<Slot> {
    let mut node = 0;
    let path = HSTRING::from(d3d::instance_path(device));
    // SAFETY: the path is a valid string and one number is written.
    if unsafe { CM_Locate_DevNodeW(&mut node, &path, CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
        return None;
    }
    let number = |key: &DEVPROPKEY| {
        let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
        let mut kind = DEVPROPTYPE::default();
        // SAFETY: the size is the one of `value`.
        let status =
            unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some((&raw mut value).cast()), &mut size, 0) };
        (status == CR_SUCCESS && kind == DEVPROP_TYPE_UINT32).then_some(value)
    };
    let (bus, address) = (number(&DEVPKEY_Device_BusNumber)?, number(&DEVPKEY_Device_Address)?);
    Some(Slot { bus: bus as u8, device: (address >> 16) as u8, function: address as u8 })
}

/// The graphics inside a processor.
struct Integrated {
    igcl: Option<(Rc<Igcl>, Handle)>,
    device: String,
    /// Temperature, clock and voltage, for the drivers that have them.
    telemetry: [Option<Key>; 3],
    dedicated: Option<Key>,
    shared: Key,
    shared_free_total: Option<(Key, Key)>,
    power: Option<Power>,
    engines: Engines,
    sensors: SensorList,
}

struct Power {
    module: Module,
    key: Key,
    joules: f64,
    last: (u32, Instant),
}

const PP1_ENERGY_STATUS: u32 = 0x641;
const POWER_UNIT: u32 = 0x606;

impl Integrated {
    fn new(cpu: &CpuInfo, igcl: Option<(Rc<Igcl>, Handle)>, device: String, info: &d3d::Info) -> Self {
        let key = format!(r"SYSTEM\CurrentControlSet\Enum\{}", d3d::instance_path(&device));
        let name = d3d::registry_text(&key, "DeviceDesc")
            .and_then(|text| text.rsplit(';').next().map(str::to_owned))
            .unwrap_or_else(|| "Intel Integrated Graphics".into());
        let mut sensors = SensorList::new(&name, format!("/gpu-intel-integrated/{}", escape(&device)));

        let mut telemetry = [None; 3];
        if let Some(data) = igcl.as_ref().and_then(|(igcl, handle)| igcl.telemetry(*handle)) {
            let items = [data.gpu_temperature, data.gpu_clock, data.gpu_voltage];
            for (i, kind) in [Kind::Temperature, Kind::Clock, Kind::Voltage].into_iter().enumerate() {
                telemetry[i] = items[i].value().map(|_| sensors.add("GPU Core", 0, kind));
                telemetry[i].iter().for_each(|&key| sensors.show(key));
            }
        }

        let mut index = 0..;
        let mut memory = |name| sensors.add(name, index.next().unwrap_or(0), Kind::SmallData);
        let dedicated = (info.dedicated_limit > 0).then(|| memory("D3D Dedicated Memory Used"));
        let shared = memory("D3D Shared Memory Used");
        let shared_free_total =
            (info.shared_limit > 0).then(|| (memory("D3D Shared Memory Free"), memory("D3D Shared Memory Total")));

        let power = Power::open(cpu, &mut sensors);
        let engines = Engines::new(&mut sensors, 0, info);
        Self { igcl, device, telemetry, dedicated, shared, shared_free_total, power, engines, sensors }
    }
}

impl Power {
    /// None without PawnIO, without the rights for it, or on a CPU without the counter.
    fn open(cpu: &CpuInfo, sensors: &mut SensorList) -> Option<Self> {
        let module = Module::load(include_bytes!("../../modules/IntelMSR.bin")).ok()?;
        let energy = module.msr(PP1_ENERGY_STATUS).ok()? as u32;
        let joules = decode::intel_energy_unit(cpu.family, cpu.model, module.msr(POWER_UNIT).ok()? as u32)?;
        let key = sensors.add("GPU Power", 0, Kind::Power);
        sensors.show(key);
        Some(Self { module, key, joules, last: (energy, Instant::now()) })
    }

    fn update(&mut self, sensors: &mut SensorList) {
        let Ok(energy) = self.module.msr(PP1_ENERGY_STATUS) else { return };
        let (energy, now) = (energy as u32, Instant::now());
        let seconds = (now - self.last.1).as_secs_f64();
        if seconds >= 0.01 {
            sensors.set_or_clear(self.key, decode::watts(self.last.0, energy, self.joules, seconds));
            self.last = (energy, now);
        }
    }
}

impl Reader for Integrated {
    fn read(&mut self) -> Hardware {
        let Self { sensors, .. } = self;
        if let Some((igcl, handle)) = &self.igcl
            && self.telemetry.iter().any(Option::is_some)
        {
            let data = igcl.telemetry(*handle);
            let values =
                data.map_or([None; 3], |d| [d.gpu_temperature.value(), d.gpu_clock.value(), d.gpu_voltage.value()]);
            for (key, value) in self.telemetry.iter().zip(values) {
                if let Some(key) = key {
                    sensors.set_or_clear(*key, value.map(|v| v as f32));
                }
            }
        }

        if let Some(info) = d3d::read(&self.device) {
            let used = info.shared_used as f32 / d3d::MEGABYTE;
            if let Some(key) = self.dedicated {
                sensors.set(key, info.dedicated_used as f32 / d3d::MEGABYTE);
            }
            if let Some((free, total)) = self.shared_free_total {
                let limit = info.shared_limit as f32 / d3d::MEGABYTE;
                sensors.set(total, limit);
                sensors.set(free, limit - used);
            }
            sensors.set(self.shared, used);
            if let Some(power) = &mut self.power {
                power.update(sensors);
            }
            self.engines.update(sensors, &info);
        }
        self.sensors.hardware(ICON, "GpuIntel")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_come_from_two_readings() {
        let first =
            Counters { seconds: 10.0, energy: [Some(500.0), None], activity: [Some(1.0), Some(4.0), Some(2.0)] };
        let second =
            Counters { seconds: 12.0, energy: [Some(560.0), None], activity: [Some(2.0), Some(3.0), Some(9.0)] };
        assert_eq!(second.watts(&first), [Some(30.0), None]);
        assert_eq!(second.percent(&first), [Some(50.0), None, Some(100.0)]);
        assert_eq!(first.percent(&first), [None; 3]);
    }
}
