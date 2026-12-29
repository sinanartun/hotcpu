// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Gpu/NvidiaGpu.cs and NvidiaGroup.cs).

//! NVIDIA cards. Their fans are only read, never controlled.

use std::rc::Rc;

use super::d3d::{self, Engines};
use super::nvapi::{Display, Gpu, NvApi, ThermalSensors};
use super::nvml::{self, Direction, Nvml};
use super::{ICON, Reader};
use crate::Hardware;
use crate::sensors::{Key, Kind, SensorList};

pub struct Nvidia {
    api: Rc<NvApi>,
    gpu: Gpu,
    display: Option<Display>,
    sensors: SensorList,
    temperatures: Vec<Key>,
    /// The first is replaced by a more exact reading on RTX 50.
    series: Series,
    hot_spot: Key,
    memory_junction: Key,
    thermal_mask: u32,
    clock_version: u32,
    /// With the place of the clock in the driver's list.
    clocks: Vec<(usize, Key)>,
    fans: Fans,
    /// With the number of the cooler.
    controls: Vec<(u32, Key)>,
    loads: Vec<(usize, Key)>,
    powers: Vec<(usize, Key)>,
    voltage: Option<Key>,
    memory: Memory,
    management: Option<Management>,
    windows: Option<Windows>,
    connector: Option<Connector>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Series {
    Rtx50,
    Rtx40,
    Other,
}

enum Fans {
    Coolers(Vec<Key>),
    Tachometer(Key),
    None,
}

struct Memory {
    free: Key,
    used: Key,
    total: Key,
    load: Key,
}

struct Management {
    nvml: Rc<Nvml>,
    device: nvml::Device,
    power: Key,
    received: Key,
    sent: Key,
}

struct Windows {
    device: String,
    dedicated: Key,
    shared: Key,
    engines: Engines,
}

/// The pins of the power connector, which the ASUS Astral cards measure one by one.
struct Connector {
    volts: [Key; 6],
    amperes: [Key; 6],
    watts: [Key; 6],
    total_watts: Key,
    total_amperes: Key,
}

pub fn find() -> Vec<Box<dyn Reader>> {
    let Some(api) = NvApi::open().map(Rc::new) else { return Vec::new() };
    let nvml = Nvml::open().map(Rc::new);
    let cards = api.gpus().into_iter().enumerate();
    cards.map(|(i, gpu)| Box::new(Nvidia::new(&api, nvml.as_ref(), i, gpu)) as Box<dyn Reader>).collect()
}

/// "GPU Fan", or "GPU Fan 2" when there are several.
fn fan_name(count: usize, number: impl std::fmt::Display) -> String {
    if count > 1 { format!("GPU Fan {number}") } else { "GPU Fan".into() }
}

/// Use the same GPU utilization counter as nvidia-smi. NVAPI supplies
/// the other engines and backs up cards where NVML has no reading.
fn loads(nvapi: Option<[Option<f32>; 4]>, nvml: Option<f32>) -> [Option<f32>; 4] {
    let mut values = nvapi.unwrap_or_default();
    values[0] = nvml.or(values[0]);
    values
}

impl Nvidia {
    fn new(api: &Rc<NvApi>, nvml: Option<&Rc<Nvml>>, index: usize, gpu: Gpu) -> Self {
        let name = match api.full_name(gpu) {
            Some(name) if name.to_ascii_uppercase().starts_with("NVIDIA") => name,
            Some(name) => format!("NVIDIA {name}"),
            None => "NVIDIA".into(),
        };
        let mut sensors = SensorList::new(&name, format!("/gpu-nvidia/{index}"));

        let mut temperatures = Vec::new();
        let settings = api.thermal_settings(gpu);
        for (i, sensor) in settings.iter().flat_map(|s| s.sensors.iter().take(s.count as usize)).enumerate() {
            let name = match sensor.target {
                1 => "GPU Core",
                2 => "GPU Memory",
                4 => "GPU Power Supply",
                8 => "GPU Board",
                9 => "GPU Visual Computing Board",
                10 => "GPU Visual Computing Inlet",
                11 => "GPU Visual Computing Outlet",
                _ => "GPU",
            };
            temperatures.push(sensors.add(name, i, Kind::Temperature));
            sensors.show(temperatures[i]);
        }
        let hot_spot = sensors.add("GPU Hot Spot", temperatures.len() + 1, Kind::Temperature);
        let memory_junction = sensors.add("GPU Memory Junction", temperatures.len() + 2, Kind::Temperature);
        // The driver refuses a mask with a sensor that the card does not have.
        let thermal_bits = (0..32).take_while(|bit| api.thermal_sensors(gpu, 1 << bit).is_some()).count();
        let thermal_mask = ((1u64 << thermal_bits) - 1) as u32;

        let mut clocks = Vec::new();
        let mut clock_version = 1;
        for version in 1..=3 {
            clock_version = version;
            let Some(data) = api.clocks(gpu, version) else { continue };
            for (i, name) in [(0, "GPU Core"), (4, "GPU Memory"), (7, "GPU Shader"), (8, "GPU Video")] {
                if data.clocks[i].present & 1 != 0 {
                    let key = sensors.add(name, i, Kind::Clock);
                    sensors.show(key);
                    clocks.push((i, key));
                }
            }
            if !clocks.is_empty() {
                break;
            }
        }

        let status = api.fan_status(gpu).filter(|s| s.count > 0);
        let coolers = status.map(|s| s.fans.into_iter().take(s.count as usize).collect::<Vec<_>>()).unwrap_or_default();
        let fans = if !coolers.is_empty() {
            let add = |(i, fan): (usize, &super::nvapi::Fan)| {
                let key = sensors.add(&fan_name(coolers.len(), i + 1), fan.cooler_id as usize, Kind::Fan);
                sensors.show(key);
                key
            };
            Fans::Coolers(coolers.iter().enumerate().map(add).collect())
        } else if api.tachometer(gpu).is_some() {
            let key = sensors.add("GPU", 1, Kind::Fan);
            sensors.show(key);
            Fans::Tachometer(key)
        } else {
            Fans::None
        };

        let mut controls = Vec::new();
        match api.fan_control(gpu).filter(|c| c.count > 0 && !coolers.is_empty()) {
            Some(control) => {
                let count = (control.count as usize).min(control.items.len());
                for (i, item) in control.items[..count].iter().enumerate() {
                    if coolers.iter().any(|fan| fan.cooler_id == item.cooler_id) {
                        let key = sensors.add(&fan_name(count, i + 1), item.cooler_id as usize, Kind::Control);
                        controls.push((item.cooler_id, key));
                    }
                }
            }
            None => {
                if let Some(settings) = api.cooler_settings(gpu) {
                    let count = (settings.count as usize).min(settings.coolers.len());
                    for (i, cooler) in settings.coolers[..count].iter().enumerate() {
                        let key = sensors.add(&fan_name(count, cooler.controller), i, Kind::Control);
                        controls.push((i as u32, key));
                    }
                }
            }
        }
        controls.iter().for_each(|&(_, key)| sensors.show(key));

        let managed = nvml.and_then(|n| Some((n, n.device(api.bus_id(gpu), index)?)));
        let initial = loads(api.loads(gpu), managed.and_then(|(n, device)| n.gpu_load(device)));
        let mut loads = Vec::new();
        let names = ["GPU Core", "GPU Memory Controller", "GPU Video Engine", "GPU Bus"];
        for (i, load) in initial.into_iter().enumerate() {
            if load.is_some() {
                loads.push((i, sensors.add(names[i], i, Kind::Load)));
            }
        }
        loads.iter().for_each(|&(_, key)| sensors.show(key));

        let mut powers = Vec::new();
        let topology = api.power_topology(gpu);
        let power_count = topology.map_or(0, |t| (t.count as usize).min(t.entries.len()));
        for (i, entry) in topology.iter().flat_map(|t| t.entries[..power_count].iter()).enumerate() {
            let name = match entry.domain {
                0 => "GPU Power",
                1 => "GPU Board Power",
                _ => continue,
            };
            let key = sensors.add(name, i + loads.len(), Kind::Load); // A share of the limit, in percent.
            sensors.show(key);
            powers.push((i, key));
        }

        let voltage = api.core_voltage(gpu).map(|_| sensors.add("GPU Core Voltage", 0, Kind::Voltage));
        voltage.iter().for_each(|&key| sensors.show(key));

        let mut management = None;
        let mut windows = None;
        if let Some((nvml, device)) = managed {
            management = Some(Management {
                nvml: nvml.clone(),
                device,
                power: sensors.add("GPU Package", 0, Kind::Power),
                received: sensors.add("GPU PCIe Rx", 0, Kind::Throughput),
                sent: sensors.add("GPU PCIe Tx", 1, Kind::Throughput),
            });
            let found = nvml.pci_info(device).and_then(|pci| windows_device(&pci, index));
            if let Some((device, info)) = found {
                let others = loads.len() + power_count;
                windows = Some(Windows {
                    device,
                    dedicated: sensors.add("D3D Dedicated Memory Used", 3, Kind::SmallData),
                    shared: sensors.add("D3D Shared Memory Used", 4, Kind::SmallData),
                    engines: Engines::new(&mut sensors, if others > 0 { others + 1 } else { 0 }, &info),
                });
            }
        }

        let memory = Memory {
            free: sensors.add("GPU Memory Free", 0, Kind::SmallData),
            used: sensors.add("GPU Memory Used", 1, Kind::SmallData),
            total: sensors.add("GPU Memory Total", 2, Kind::SmallData),
            load: sensors.add("GPU Memory", 3, Kind::Load),
        };
        let has_pins = api.has_i2c() && api.subsystem_id(gpu).is_some_and(|id| ASTRAL.contains(&id));
        let connector = has_pins.then(|| Connector::new(&mut sensors));

        let mut card = Self {
            api: api.clone(),
            gpu,
            display: api.display_of(gpu),
            series: Series::of(&name),
            sensors,
            temperatures,
            hot_spot,
            memory_junction,
            thermal_mask,
            clock_version,
            clocks,
            fans,
            controls,
            loads,
            powers,
            voltage,
            memory,
            management,
            windows,
            connector,
        };
        card.update();
        card
    }

    fn update(&mut self) {
        let Self { api, gpu, sensors, .. } = self;
        let gpu = *gpu;

        if let Some(windows) = &mut self.windows
            && let Some(info) = d3d::read(&windows.device)
        {
            sensors.set(windows.dedicated, info.dedicated_used as f32 / d3d::MEGABYTE);
            sensors.set(windows.shared, info.shared_used as f32 / d3d::MEGABYTE);
            windows.engines.update(sensors, &info);
        }

        // The fine-grained reading can override this tick's coarse value,
        // but a driver failure must not leave the previous temperature on screen.
        let settings = api.thermal_settings(gpu);
        for (i, &key) in self.temperatures.iter().enumerate() {
            let sensor = settings.as_ref().filter(|t| i < t.count as usize).and_then(|t| t.sensors.get(i));
            sensors.set_or_clear(key, sensor.map(|s| s.current as f32));
        }
        if self.thermal_mask != 0
            && let Some(data) = api.thermal_sensors(gpu, self.thermal_mask)
        {
            let exact = self.series.temperatures(&data);
            if let (Some(core), Some(&key)) = (exact.core, self.temperatures.first()) {
                sensors.set(key, core);
            }
            // Zero means that the card does not have the sensor.
            sensors.set_or_clear(self.hot_spot, exact.hot_spot.filter(|&t| t != 0.0));
            sensors.set_or_clear(self.memory_junction, exact.memory_junction.filter(|&t| t != 0.0));
        } else {
            sensors.clear(self.hot_spot);
            sensors.clear(self.memory_junction);
        }

        let clocks = api.clocks(gpu, self.clock_version);
        for &(i, key) in &self.clocks {
            let clock = clocks.as_ref().map(|data| &data.clocks[i]).filter(|c| c.present & 1 != 0);
            sensors.set_or_clear(key, clock.map(|c| c.frequency as f32 / 1000.0));
        }

        let status = api.fan_status(gpu).filter(|s| s.count > 0);
        let coolers = status.iter().flat_map(|s| s.fans.iter().take(s.count as usize));
        match &self.fans {
            Fans::Coolers(keys) => {
                keys.iter().zip(coolers.clone()).for_each(|(&key, fan)| sensors.set(key, fan.rpm as f32))
            }
            Fans::Tachometer(key) => {
                if let Some(rpm) = api.tachometer(gpu) {
                    sensors.set(*key, rpm as f32);
                }
            }
            Fans::None => {}
        }
        if status.is_some() {
            for fan in coolers {
                if let Some(&(_, key)) = self.controls.iter().find(|&&(id, _)| id == fan.cooler_id) {
                    sensors.set(key, fan.level as f32);
                }
            }
        } else if !self.controls.is_empty()
            && let Some(settings) = api.cooler_settings(gpu)
        {
            for (&(_, key), cooler) in self.controls.iter().zip(settings.coolers.iter().take(settings.count as usize)) {
                sensors.set(key, cooler.current_level as f32);
            }
        }

        let loads = loads(api.loads(gpu), self.management.as_ref().and_then(|m| m.nvml.gpu_load(m.device)));
        for &(i, key) in &self.loads {
            sensors.set_or_clear(key, loads[i]);
        }
        let topology = api.power_topology(gpu);
        for &(i, key) in &self.powers {
            let entry = topology.as_ref().filter(|t| i < t.count as usize).map(|t| &t.entries[i]);
            sensors.set_or_clear(key, entry.map(|e| e.usage as f32 / 1000.0));
        }
        if let Some(key) = self.voltage
            && let Some(volts) = api.core_voltage(gpu)
        {
            sensors.set(key, volts);
        }

        if let Some(info) = self.display.and_then(|display| api.memory_info(display)).filter(|i| i.dedicated > 0) {
            let used = info.dedicated.saturating_sub(info.current_available_dedicated);
            sensors.set(self.memory.total, (info.dedicated / 1024) as f32);
            sensors.set(self.memory.free, (info.current_available_dedicated / 1024) as f32);
            sensors.set(self.memory.used, (used / 1024) as f32);
            sensors.set(self.memory.load, used as f32 / info.dedicated as f32 * 100.0);
        }

        if let Some(Management { nvml, device, power, received, sent }) = &self.management {
            let values = [
                (*power, nvml.watts(*device)),
                (*received, nvml.bytes_per_second(*device, Direction::Received)),
                (*sent, nvml.bytes_per_second(*device, Direction::Sent)),
            ];
            for (key, value) in values {
                sensors.set_or_clear(key, value);
            }
        }

        if let Some(connector) = &self.connector
            && let Some(data) = api.i2c(gpu, 0x2B, 0x80)
        {
            connector.set(sensors, &pins(&data));
        }
    }
}

impl Reader for Nvidia {
    fn read(&mut self) -> Hardware {
        self.update();
        self.sensors.hardware(ICON, "GpuNvidia")
    }
}

struct Exact {
    core: Option<f32>,
    hot_spot: Option<f32>,
    memory_junction: Option<f32>,
}

impl Series {
    fn of(name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        if name.starts_with("nvidia geforce rtx 50") {
            Self::Rtx50
        } else if name.starts_with("nvidia geforce rtx 40") {
            Self::Rtx40
        } else {
            Self::Other
        }
    }

    /// Where each series has its sensors in the undocumented list.
    fn temperatures(self, data: &ThermalSensors) -> Exact {
        let at = |i: usize| Some(data.temperatures[i] as f32 / 256.0);
        match self {
            Self::Rtx50 => Exact { core: at(1), hot_spot: None, memory_junction: at(2) },
            Self::Rtx40 => Exact { core: None, hot_spot: at(1), memory_junction: at(7) },
            Self::Other => Exact { core: None, hot_spot: at(1), memory_junction: at(9) },
        }
    }
}

/// Finds the card among the ones Windows lists.
fn windows_device(pci: &nvml::PciInfo, index: usize) -> Option<(String, d3d::Info)> {
    let ids = [
        format!("VEN_{:04X}", pci.vendor_id),
        format!("DEV_{:04X}", pci.device_id),
        format!("SUBSYS_{:08X}", pci.subsystem_id),
    ];
    let driver_path = d3d::registry_text(r"SYSTEM\CurrentControlSet\Services\nvlddmkm\Enum", &index.to_string())
        .map(|path| path.to_ascii_uppercase())
        .filter(|path| !path.is_empty());

    d3d::devices().into_iter().find_map(|device| {
        let upper = device.to_ascii_uppercase();
        if !ids.iter().all(|id| upper.contains(id)) {
            return None;
        }
        let path = d3d::instance_path(&device);
        let same_path = driver_path.as_ref().is_some_and(|driver| {
            let path = path.to_ascii_uppercase();
            path.contains(driver) || driver.contains(&path)
        });
        // Two equal cards differ only in the slot they are in.
        let same_bus = || {
            let key = format!(r"SYSTEM\CurrentControlSet\Enum\{path}");
            d3d::registry_text(&key, "LocationInformation").and_then(|text| bus(&text)) == Some(pci.bus)
        };
        if same_path || same_bus() { d3d::read(&device).map(|info| (device, info)) } else { None }
    })
}

/// The bus in `@System32\drivers\pci.sys,#65536;PCI bus %1, device %2, function %3;(38,0,0)`.
fn bus(location: &str) -> Option<u32> {
    location.split_once('(')?.1.split_once(',')?.0.parse().ok()
}

/// Subsystem numbers of the ASUS Astral cards that measure each pin.
const ASTRAL: [u32; 5] = [
    0x89EA_1043, // 5090D OC
    0x8A61_1043, // 5090 Matrix
    0x89EC_1043, // 5090 LC
    0x89E3_1043, // 5090 OC
    0x89DE_1043, // 5080 OC
];

/// Amperes and volts of each pin. The chip sends them from the last to the first, volts first.
fn pins(data: &[u8; 24]) -> [(f32, f32); 6] {
    let value = |i: usize| f32::from(u16::from_be_bytes([data[i * 2], data[i * 2 + 1]])) / 1000.0;
    std::array::from_fn(|pin| (value(11 - pin * 2), value(10 - pin * 2)))
}

impl Connector {
    fn new(sensors: &mut SensorList) -> Self {
        let mut six = |first: usize, kind| -> [Key; 6] {
            std::array::from_fn(|i| sensors.add(&format!("12VHPWR Pin {}", i + 1), first + i, kind))
        };
        Self {
            volts: six(0, Kind::Voltage),
            amperes: six(1, Kind::Current),
            watts: six(2, Kind::Power),
            total_watts: sensors.add("12VHPWR Connector", 1, Kind::Power),
            total_amperes: sensors.add("12VHPWR Connector", 0, Kind::Current),
        }
    }

    fn set(&self, sensors: &mut SensorList, pins: &[(f32, f32); 6]) {
        for (i, &(_, volts)) in pins.iter().enumerate() {
            sensors.set(self.volts[i], volts);
        }
        for (i, &(amperes, _)) in pins.iter().enumerate() {
            sensors.set(self.amperes[i], amperes);
        }
        for (i, &(amperes, volts)) in pins.iter().enumerate() {
            sensors.set(self.watts[i], amperes * volts);
        }
        sensors.set(self.total_watts, pins.iter().map(|(a, v)| a * v).sum());
        sensors.set(self.total_amperes, pins.iter().map(|(a, _)| a).sum());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvml_overrides_only_the_core_and_zero_is_a_valid_reading() {
        let engines = [Some(89.0), Some(42.0), None, Some(15.0)];
        assert_eq!(loads(Some(engines), Some(0.0)), [Some(0.0), Some(42.0), None, Some(15.0)]);
        assert_eq!(loads(Some(engines), None), engines);
        assert_eq!(loads(None, Some(30.0)), [Some(30.0), None, None, None]);
        assert_eq!(loads(None, None), [None; 4]);
    }

    #[test]
    fn the_series_comes_from_the_name() {
        assert_eq!(Series::of("NVIDIA GeForce RTX 5080"), Series::Rtx50);
        assert_eq!(Series::of("NVIDIA GeForce RTX 4070 Ti"), Series::Rtx40);
        assert_eq!(Series::of("NVIDIA RTX A5000"), Series::Other);
    }

    #[test]
    fn the_bus_is_the_first_number_in_brackets() {
        assert_eq!(bus("@System32\\drivers\\pci.sys,#65536;PCI bus %1, device %2, function %3;(38,0,0)"), Some(38));
        assert_eq!(bus("PCI bus 1"), None);
    }

    #[test]
    fn the_last_two_values_are_the_first_pin() {
        let mut data = [0u8; 24];
        data[20..22].copy_from_slice(&12_000u16.to_be_bytes());
        data[22..24].copy_from_slice(&7_500u16.to_be_bytes());
        assert_eq!(pins(&data)[0], (7.5, 12.0));
        assert_eq!(pins(&data)[1], (0.0, 0.0));
    }
}
