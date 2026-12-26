// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/Amd17Cpu.cs).

//! AMD Ryzen, Threadripper and Epyc.

use std::time::Instant;

use windows::core::Result;

use super::smu::Smu;
use super::{Package, Registers};
use crate::decode;
use crate::lock::Lock;
use crate::pawnio::Module;
use crate::sensors::{Key, Kind, SensorList};

const SMN_TEMPERATURE: u32 = 0x0005_9800;
const SMN_VOLTAGE: u32 = 0x0005_A000;

const MSR_MPERF: u32 = 0xC000_00E7;
const MSR_APERF: u32 = 0xC000_00E8;
const MSR_PSTATE_0: u32 = 0xC001_0064;
const MSR_PSTATE_NOW: u32 = 0xC001_0293;
const MSR_POWER_UNIT: u32 = 0xC001_0299;
const MSR_CORE_ENERGY: u32 = 0xC001_029A;
const MSR_PACKAGE_ENERGY: u32 = 0xC001_029B;

/// Numbers the sensors of each kind in the order in which they are added.
#[derive(Default)]
struct Numbers(Vec<(Kind, usize)>);

impl Numbers {
    fn add(&mut self, sensors: &mut SensorList, name: &str, kind: Kind) -> Key {
        let place = self.0.iter().position(|(k, _)| *k == kind).unwrap_or_else(|| {
            self.0.push((kind, 0));
            self.0.len() - 1
        });
        let number = &mut self.0[place].1;
        *number += 1;
        sensors.add(name, *number - 1, kind)
    }
}

pub struct Amd17 {
    module: Module,
    pci: Lock,
    smu: Option<(Smu, Vec<Key>)>,
    numbers: Numbers,
    nodes: Vec<Node>,
    energy: Option<(u32, Instant)>,

    package_power: Key,
    tctl: Key,
    tdie: Key,
    tctl_tdie: Key,
    core_voltage: Key,
    soc_voltage: Key,
    bus_clock: Key,
    average_clock: Key,
    average_effective_clock: Key,
    ccds: [Option<Key>; 8],
    ccds_max: Option<Key>,
    ccds_average: Option<Key>,
}

struct Node {
    id: u32,
    cores: Vec<Core>,
}

struct Core {
    id: usize,
    /// Places in [`Package::cores`].
    threads: Vec<(usize, usize)>,
    counters: Vec<Counters>,
    energy: Option<(u32, Instant)>,
    megahertz: f64,
    clock: Key,
    effective_clock: Key,
    multiplier: Key,
    power: Key,
    voltage: Key,
}

/// The two counters that say how fast and how much of the time a thread ran.
#[derive(Default)]
struct Counters {
    last: Option<(u64, u64, Instant)>,
    /// Since the last reading, when both moved.
    moved: Option<(u64, u64)>,
    effective_megahertz: f64,
}

impl Counters {
    fn update(&mut self, mperf: u64, aperf: u64, at: Instant) {
        const TOO_MANY: u64 = 20_000_000_000;
        let last = self.last.replace((mperf, aperf, at));
        self.moved = None;
        let Some((last_mperf, last_aperf, last_at)) = last else { return };
        let (Some(mperf), Some(aperf)) = (mperf.checked_sub(last_mperf), aperf.checked_sub(last_aperf)) else { return };
        if !(1..=TOO_MANY).contains(&mperf) || !(1..=TOO_MANY).contains(&aperf) {
            self.last = None;
            return;
        }
        self.moved = Some((mperf, aperf));
        self.effective_megahertz = (aperf as f64 / (at - last_at).as_secs_f64() / 1e6).round();
    }
}

impl Amd17 {
    pub fn open(package: &Package, sensors: &mut SensorList) -> Result<Self> {
        let module = Module::load(include_bytes!("../../modules/AMDFamily17.bin"))?;
        let mut numbers = Numbers::default();
        // Loads of the SMU follow those of the threads.
        numbers.0.push((Kind::Load, sensors.shown()));
        let mut add = |sensors: &mut SensorList, name: &str, kind| numbers.add(sensors, name, kind);

        let package_power = add(sensors, "Package", Kind::Power);
        let tctl = add(sensors, "Core (Tctl)", Kind::Temperature);
        let tdie = add(sensors, "Core (Tdie)", Kind::Temperature);
        let tctl_tdie = add(sensors, "Core (Tctl/Tdie)", Kind::Temperature);
        let core_voltage = add(sensors, "Core (SVI2 TFN)", Kind::Voltage);
        let soc_voltage = add(sensors, "SoC (SVI2 TFN)", Kind::Voltage);
        let bus_clock = add(sensors, "Bus Speed", Kind::Clock);
        let average_clock = add(sensors, "Cores (Average)", Kind::Clock);
        let average_effective_clock = add(sensors, "Cores (Average Effective)", Kind::Clock);
        [package_power, average_clock, average_effective_clock].into_iter().for_each(|key| sensors.show(key));

        let pci = Lock::pci();
        let smu = Smu::open(&pci).map(|smu| {
            let keys = smu.values().iter().map(|v| add(sensors, v.name, v.kind)).collect();
            (smu, keys)
        });

        let mut nodes: Vec<Node> = Vec::new();
        let mut order: Vec<usize> = (0..package.cores.len()).collect();
        order.sort_by_key(|&core| package.cores[core][0].info.amd_core);
        // Some Ryzens skip core numbers, so they are counted instead.
        let (mut id, mut last) = (0, None);
        for place in order {
            let info = &package.cores[place][0].info;
            if last.replace(info.amd_core) != Some(info.amd_core) {
                id += 1;
            }
            let node = nodes.iter().position(|n| n.id == info.amd_node).unwrap_or_else(|| {
                nodes.push(Node { id: info.amd_node, cores: Vec::new() });
                nodes.len() - 1
            });
            let cores = &mut nodes[node].cores;
            let core = cores.iter().position(|c| c.id == id).unwrap_or_else(|| {
                let name = format!("Core #{id}");
                let clock = add(sensors, &name, Kind::Clock);
                let effective_clock = add(sensors, &format!("{name} (Effective)"), Kind::Clock);
                let multiplier = add(sensors, &name, Kind::Factor);
                let power = add(sensors, &format!("{name} (SMU)"), Kind::Power);
                let voltage = add(sensors, &format!("{name} VID"), Kind::Voltage);
                [clock, effective_clock, multiplier, power, voltage].into_iter().for_each(|key| sensors.show(key));
                cores.push(Core {
                    id,
                    threads: Vec::new(),
                    counters: Vec::new(),
                    energy: None,
                    megahertz: 0.0,
                    clock,
                    effective_clock,
                    multiplier,
                    power,
                    voltage,
                });
                cores.len() - 1
            });
            cores[core].threads.push((place, 0));
            cores[core].counters.push(Counters::default());
        }

        Ok(Self {
            module,
            pci,
            smu,
            numbers,
            nodes,
            energy: None,
            package_power,
            tctl,
            tdie,
            tctl_tdie,
            core_voltage,
            soc_voltage,
            bus_clock,
            average_clock,
            average_effective_clock,
            ccds: [None; 8],
            ccds_max: None,
            ccds_average: None,
        })
    }

    fn update_package(&mut self, package: &Package, sensors: &mut SensorList) {
        let place = self.nodes[0].cores[0].threads[0];
        let thread = &package.cores[place.0][place.1];
        let info = &thread.info;
        let _pinned = thread.pin();

        let unit = decode::energy_unit(self.module.msr_or_zero(MSR_POWER_UNIT) as u32);
        let energy = self.module.msr_or_zero(MSR_PACKAGE_ENERGY) as u32;
        if let Some(watts) = power(&mut self.energy, energy, unit) {
            sensors.set(self.package_power, watts);
        }

        // Zen 4 and 5 say nothing useful here.
        let silent = matches!(info.model, 0x61 | 0x44);
        if let Some(_held) = self.pci.wait(10) {
            let smn = |address| self.module.smn(address).unwrap_or(0);
            let tctl = decode::amd_tctl(smn(SMN_TEMPERATURE));
            let offset = decode::amd_tctl_offset(&info.name);
            if offset < 0.0 {
                sensors.set(self.tctl, tctl);
                sensors.set(self.tdie, tctl + offset);
            } else {
                sensors.set(self.tctl_tdie, tctl);
            }

            if let Some(base) = decode::amd_ccd_base(info.model) {
                let raw = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| smn(base + i * 4));
                Self::update_ccds(&mut self.ccds, &mut self.numbers, raw, sensors);
                let values: Vec<f32> = self.ccds.iter().flatten().filter_map(|&key| sensors.value(key)).collect();
                if values.len() > 1 {
                    let numbers = &mut self.numbers;
                    let mut key = |place: &mut Option<Key>, sensors: &mut SensorList, name| {
                        *place.get_or_insert_with(|| numbers.add(sensors, name, Kind::Temperature))
                    };
                    let max = key(&mut self.ccds_max, sensors, "CCDs Max (Tdie)");
                    let average = key(&mut self.ccds_average, sensors, "CCDs Average (Tdie)");
                    sensors.set(max, values.iter().copied().fold(f32::MIN, f32::max));
                    sensors.set(average, values.iter().sum::<f32>() / values.len() as f32);
                }
            }

            if !silent {
                let (core, soc) = decode::amd_voltage_planes(info.model);
                let missing = smn(SMN_VOLTAGE + 0x8);
                let (core, soc) = (smn(SMN_VOLTAGE + core), smn(SMN_VOLTAGE + soc));
                if missing & 1 == 0 {
                    sensors.set(self.core_voltage, decode::amd_voltage(core >> 16));
                }
                if missing & 2 == 0 || matches!(info.model, 0x11 | 0x21 | 0x71 | 0x31) {
                    sensors.set(self.soc_voltage, decode::amd_voltage(soc >> 16));
                }
            }
        }

        let multiplier = decode::amd_multiplier(info.family, self.module.msr_or_zero(MSR_PSTATE_0) as u32);
        if multiplier > 0.0 {
            sensors.set(self.bus_clock, (package.clock.megahertz / multiplier) as f32);
        }

        if let Some((smu, keys)) = &self.smu {
            let table = smu.read(&self.pci);
            for (value, &key) in smu.values().iter().zip(keys) {
                if let Some(&reading) = table.get(value.place)
                    && (reading != 0.0 || sensors.value(key).is_some())
                {
                    sensors.set(key, reading);
                }
            }
        }
    }

    /// A chiplet is added when it first says something, so the empty places get no number.
    fn update_ccds(ccds: &mut [Option<Key>; 8], numbers: &mut Numbers, raw: [u32; 8], sensors: &mut SensorList) {
        for (i, (ccd, raw)) in ccds.iter_mut().zip(raw).enumerate() {
            if let Some(temperature) = decode::amd_ccd(raw) {
                let key = *ccd
                    .get_or_insert_with(|| numbers.add(sensors, &format!("CCD{} (Tdie)", i + 1), Kind::Temperature));
                sensors.set(key, temperature);
            }
        }
    }
}

impl Core {
    fn update(&mut self, package: &Package, module: &Module, bus_clock: f64, sensors: &mut SensorList) {
        let thread = |place: (usize, usize)| &package.cores[place.0][place.1];
        let first = thread(self.threads[0]);

        let pinned = first.pin();
        let unit = decode::energy_unit(module.msr_or_zero(MSR_POWER_UNIT) as u32);
        let energy = module.msr_or_zero(MSR_CORE_ENERGY) as u32;
        let watts = power(&mut self.energy, energy, unit);
        let state = module.msr_or_zero(MSR_PSTATE_NOW) as u32;
        drop(pinned);
        for (&place, counters) in self.threads.iter().zip(&mut self.counters) {
            let _pinned = thread(place).pin();
            let at = Instant::now();
            counters.update(module.msr_or_zero(MSR_MPERF), module.msr_or_zero(MSR_APERF), at);
        }

        sensors.set(self.effective_clock, self.effective_megahertz() as f32);
        if let Some((mperf, aperf)) = self.counters[0].moved {
            let multiplier = decode::amd_multiplier(first.info.family, state);
            // Zen 5 gives the clock in steps of 5 MHz, the ones before as a multiple of the bus clock.
            let (clock, multiplier) = if first.info.family == 0x1A {
                (multiplier * 100.0, multiplier * 100.0 / bus_clock)
            } else {
                (multiplier * bus_clock, multiplier)
            };
            self.megahertz = (clock * (aperf as f64 / mperf as f64).min(1.0)).round();
            sensors.set(self.clock, self.megahertz as f32);
            sensors.set(self.multiplier, multiplier as f32);
        }
        sensors.set(self.voltage, decode::amd_voltage(state >> 14));
        if let Some(watts) = watts {
            sensors.set(self.power, watts);
        }
    }

    fn effective_megahertz(&self) -> f64 {
        average(self.counters.iter().map(|c| c.effective_megahertz))
    }
}

impl Registers for Amd17 {
    fn update(&mut self, package: &Package, sensors: &mut SensorList) {
        self.update_package(package, sensors);
        let bus_clock = sensors.value(self.bus_clock).filter(|&mhz| mhz > 0.0).map_or(100.0, f64::from);
        for core in self.nodes.iter_mut().flat_map(|node| &mut node.cores) {
            core.update(package, &self.module, bus_clock, sensors);
        }
        let of_nodes = |value: fn(&Core) -> f64| average(self.nodes.iter().map(|n| average(n.cores.iter().map(value))));
        sensors.set(self.average_clock, of_nodes(|core| core.megahertz).round() as f32);
        sensors.set(self.average_effective_clock, of_nodes(Core::effective_megahertz).round() as f32);
    }
}

fn average(values: impl ExactSizeIterator<Item = f64>) -> f64 {
    let count = values.len().max(1);
    values.sum::<f64>() / count as f64
}

/// Watts since the last reading of an energy counter.
fn power(last: &mut Option<(u32, Instant)>, energy: u32, unit: f64) -> Option<f32> {
    let now = Instant::now();
    let (last_energy, at) = last.replace((energy, now))?;
    decode::watts(last_energy, energy, unit, (now - at).as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn effective_clock_counts_only_the_time_a_core_ran() {
        let start = Instant::now();
        let later = |seconds| start + Duration::from_secs(seconds);
        let mut counters = Counters::default();
        counters.update(1_000, 1_000, start);
        assert_eq!(counters.moved, None);

        counters.update(1_000 + 4_000_000_000, 1_000 + 5_000_000_000, later(1));
        assert_eq!(counters.moved, Some((4_000_000_000, 5_000_000_000)));
        assert_eq!(counters.effective_megahertz, 5000.0);

        // Started again: this reading says nothing, the next one does.
        counters.update(0, 0, later(2));
        assert_eq!(counters.moved, None);
        counters.update(1_000_000, 1_000_000, later(3));
        assert_eq!(counters.effective_megahertz, 1.0);
    }

    #[test]
    fn sensors_are_numbered_by_kind() {
        let mut sensors = SensorList::new("AMD Ryzen", "/amdcpu/0".into());
        let mut numbers = Numbers::default();
        for kind in [Kind::Clock, Kind::Power, Kind::Clock] {
            let key = numbers.add(&mut sensors, "x", kind);
            sensors.set(key, 1.0);
        }
        let ids: Vec<_> = sensors.hardware("", "Cpu").sensors.into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["/amdcpu/0/clock/0", "/amdcpu/0/power/0", "/amdcpu/0/clock/1"]);
    }
}
