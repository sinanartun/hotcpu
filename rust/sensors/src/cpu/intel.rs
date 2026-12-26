// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/IntelCpu.cs).

//! Intel processors.

use std::time::{Duration, Instant};

use windows::core::Result;

use super::{Package, Registers, Thread};
use crate::cpuid::{CoreType, CpuInfo};
use crate::decode;
use crate::pawnio::Module;
use crate::sensors::{Key, Kind, SensorList};

const MSR_PLATFORM_INFO: u32 = 0xCE;
const MSR_PERF_STATUS: u32 = 0x198;
const MSR_CORE_TEMPERATURE: u32 = 0x19C;
const MSR_TEMPERATURE_TARGET: u32 = 0x1A2;
const MSR_PACKAGE_TEMPERATURE: u32 = 0x1B1;
const MSR_POWER_UNIT: u32 = 0x606;

/// Number of the sensor, its name and its energy counter. Number 2 would be the graphics,
/// which are shown with the graphics card.
const POWERS: [(usize, &str, u32); 4] =
    [(0, "CPU Package", 0x611), (1, "CPU Cores", 0x639), (3, "CPU Memory", 0x619), (4, "CPU Platform", 0x64D)];

/// How to read a processor. The models in between share everything that matters here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Generation {
    /// Newer than this list, or not a Core or Atom: only what every processor says.
    Unknown,
    /// Pentium 4, Core 2 and the first Atoms.
    Early,
    /// The first Core i.
    Nehalem,
    /// Sandy Bridge and everything after it.
    Modern,
}

fn generation(family: u32, model: u32) -> Generation {
    match (family, model) {
        (0x0F, 0x00..=0x04 | 0x06) | (6, 0x0F | 0x17 | 0x1C | 0x36) => Generation::Early,
        (6, 0x1A | 0x1E | 0x1F | 0x25 | 0x2C | 0x2E | 0x2F) => Generation::Nehalem,
        #[rustfmt::skip]
        (6, 0x2A | 0x2D | 0x3A | 0x3E | 0x3C | 0x3F | 0x45 | 0x46 | 0x3D | 0x47 | 0x4F | 0x56 | 0x37 | 0x4A | 0x4D
            | 0x5A | 0x5D | 0x4E | 0x5E | 0x55 | 0x4C | 0x8E | 0x9E | 0x5C | 0x5F | 0x7A | 0x66 | 0x7D | 0x7E | 0x6A
            | 0x6C | 0xA5 | 0xA6 | 0x86 | 0x8C | 0x8D | 0x97 | 0x9A | 0xBE | 0xB7 | 0xBA | 0xBF | 0xAC | 0xAA | 0x9C
            | 0xA7 | 0xC5 | 0xC6 | 0xBD | 0x8F | 0x96) => Generation::Modern,
        _ => Generation::Unknown,
    }
}

/// The temperature at which the processor slows down, where it does not say so itself.
fn fixed_limit(info: &CpuInfo, cores: usize) -> Option<f32> {
    match (info.family, info.model, info.stepping) {
        (6, 0x0F, 0x06) if cores == 2 => Some(90.0),
        (6, 0x0F, 0x06) if cores == 4 => Some(100.0),
        (6, 0x0F, 0x0B) => Some(100.0),
        (6, 0x0F, _) => Some(95.0),
        (6, 0x17, _) => Some(100.0),
        (6, 0x1C, 0x0A) => Some(100.0),
        (6, 0x1C, _) => Some(90.0),
        (6, ..) => None,
        _ => Some(100.0),
    }
}

/// Times the bus clock, from MSR_PERF_STATUS.
fn multiplier(generation: Generation, status: u32) -> f64 {
    match generation {
        Generation::Nehalem => f64::from(status & 0xFF),
        Generation::Modern => f64::from((status >> 8) & 0xFF),
        _ => half_steps(status),
    }
}

/// The bus clock times this is the speed of the time stamp counter.
fn tsc_multiplier(generation: Generation, status: u64, platform: u64) -> f64 {
    match generation {
        Generation::Unknown => 0.0,
        Generation::Early => half_steps((status >> 32) as u32),
        _ => ((platform >> 8) & 0xFF) as f64,
    }
}

fn half_steps(raw: u32) -> f64 {
    f64::from((raw >> 8) & 0x1F) + 0.5 * f64::from((raw >> 14) & 1)
}

/// The voltage in the upper half of MSR_PERF_STATUS, in steps of 1/8192 V.
fn voltage(status: u64) -> Option<f32> {
    let raw = (status >> 32) & 0xFFFF;
    (raw > 0).then_some(raw as f32 / 8192.0)
}

/// Performance and efficiency cores are counted apart.
fn core_names(package: &Package) -> Vec<String> {
    let (mut performance, mut efficient) = (0, 0);
    let name = |(i, core): (usize, &Vec<Thread>)| match core[0].info.core_type {
        CoreType::Performance => {
            performance += 1;
            format!("P-Core #{performance}")
        }
        CoreType::Efficient => {
            efficient += 1;
            format!("E-Core #{efficient}")
        }
        CoreType::Unknown => package.core_name(i),
    };
    package.cores.iter().enumerate().map(name).collect()
}

struct CoreKeys {
    /// Its limit, the temperature and how far that is from the limit.
    temperature: Option<(f32, Key, Key)>,
    clock: Key,
    voltage: Key,
}

struct Power {
    key: Key,
    counter: u32,
    last: Option<(u32, Instant)>,
}

pub struct Intel {
    module: Module,
    generation: Generation,
    tsc_multiplier: f64,
    joules: f64,
    cores: Vec<CoreKeys>,
    max_and_average: Option<(Key, Key)>,
    /// With its limit.
    package_temperature: Option<(f32, Key)>,
    powers: Vec<Power>,
    voltage: Option<Key>,
    bus_clock: Key,
}

impl Intel {
    pub fn open(package: &Package, sensors: &mut SensorList) -> Result<Self> {
        let module = Module::load(include_bytes!("../../modules/IntelMSR.bin"))?;
        let info = package.first();
        let count = package.cores.len();
        let generation = generation(info.family, info.model);
        let known = generation != Generation::Unknown;
        let has_core_sensors = known && info.thermal & 1 != 0;
        let has_package_sensor = known && info.thermal & 0x40 != 0;

        let names = core_names(package);
        let limits: Vec<f32> = package
            .cores
            .iter()
            .map(|core| {
                fixed_limit(info, count).filter(|_| known).unwrap_or_else(|| {
                    let _pinned = core[0].pin();
                    ((module.msr_or_zero(MSR_TEMPERATURE_TARGET) >> 16) & 0xFF) as f32
                })
            })
            .collect();

        // The numbers depend on which of these the processor has, so the order matters.
        let mut number = 0;
        let mut temperature = |sensors: &mut SensorList, name: &str| {
            let key = sensors.add(name, number, Kind::Temperature);
            sensors.show(key);
            number += 1;
            key
        };
        let max_and_average = (has_package_sensor && count > 1)
            .then(|| (temperature(sensors, "Core Max"), temperature(sensors, "Core Average")));
        let mut temperatures: Vec<Key> = Vec::new();
        if has_core_sensors {
            temperatures = names.iter().map(|name| temperature(sensors, name)).collect();
        }
        let package_temperature = has_package_sensor.then(|| (limits[0], temperature(sensors, "CPU Package")));
        let distances: Vec<Key> = names[..temperatures.len()]
            .iter()
            .map(|name| temperature(sensors, &format!("{name} Distance to TjMax")))
            .collect();

        let bus_clock = sensors.add("Bus Speed", 0, Kind::Clock);
        let clocks: Vec<Key> = (1..).zip(&names).map(|(i, name)| sensors.add(name, i, Kind::Clock)).collect();
        if info.has_tsc && known {
            clocks.iter().for_each(|&key| sensors.show(key));
        }

        let _pinned = package.cores[0][0].pin();
        let joules = decode::intel_energy_unit(info.family, info.model, module.msr_or_zero(MSR_POWER_UNIT) as u32);
        let joules = joules.filter(|_| generation == Generation::Modern);
        let mut powers = Vec::new();
        if joules.is_some() {
            for (i, name, counter) in POWERS {
                let key = sensors.add(name, i, Kind::Power);
                sensors.show(key);
                powers.push(Power { key, counter, last: None });
            }
        }

        let status = module.msr_or_zero(MSR_PERF_STATUS);
        let voltage = (status & 0xFFFF != 0).then(|| {
            let key = sensors.add("CPU Core", 0, Kind::Voltage);
            sensors.show(key);
            key
        });
        let voltages: Vec<Key> = (1..).zip(&names).map(|(i, name)| sensors.add(name, i, Kind::Voltage)).collect();
        voltages.iter().for_each(|&key| sensors.show(key));

        let cores = (0..count)
            .map(|i| CoreKeys {
                temperature: temperatures.get(i).map(|&key| (limits[i], key, distances[i])),
                clock: clocks[i],
                voltage: voltages[i],
            })
            .collect();
        let tsc_multiplier = tsc_multiplier(generation, status, module.msr_or_zero(MSR_PLATFORM_INFO));
        Ok(Self {
            module,
            generation,
            tsc_multiplier,
            joules: joules.unwrap_or_default(),
            cores,
            max_and_average,
            package_temperature,
            powers,
            voltage,
            bus_clock,
        })
    }

    /// A register as that thread sees it.
    fn at(&self, thread: &Thread, register: u32) -> u64 {
        let _pinned = thread.pin();
        self.module.msr_or_zero(register)
    }
}

impl Registers for Intel {
    fn update(&mut self, package: &Package, sensors: &mut SensorList) {
        let first = &package.cores[0][0];

        let mut all = Vec::new();
        for (keys, core) in self.cores.iter().zip(&package.cores) {
            let Some((limit, key, distance)) = keys.temperature else { continue };
            let reading = decode::intel_temperature(self.at(&core[0], MSR_CORE_TEMPERATURE) as u32, limit);
            sensors.set_or_clear(key, reading);
            sensors.set_or_clear(distance, reading.map(|t| limit - t));
            all.extend(reading);
        }
        if let Some((max, average)) = self.max_and_average.filter(|_| !all.is_empty()) {
            sensors.set(max, all.iter().copied().fold(f32::MIN, f32::max));
            sensors.set(average, all.iter().sum::<f32>() / all.len() as f32);
        }
        if let Some((limit, key)) = self.package_temperature {
            let raw = self.at(first, MSR_PACKAGE_TEMPERATURE) as u32;
            sensors.set_or_clear(key, decode::intel_temperature(raw, limit));
        }

        if package.first().has_tsc && self.tsc_multiplier > 0.0 {
            let bus_clock = package.clock.megahertz / self.tsc_multiplier;
            for (keys, core) in self.cores.iter().zip(&package.cores) {
                // Otherwise it is the speed that this program itself caused.
                std::thread::sleep(Duration::from_millis(1));
                let status = self.at(&core[0], MSR_PERF_STATUS) as u32;
                sensors.set(keys.clock, (multiplier(self.generation, status) * bus_clock) as f32);
            }
            if bus_clock > 0.0 {
                sensors.set(self.bus_clock, bus_clock as f32);
            }
        }

        let pinned = first.pin();
        for power in &mut self.powers {
            let energy = self.module.msr_or_zero(power.counter) as u32;
            let now = Instant::now();
            if let Some((last, at)) = power.last.replace((energy, now))
                && let Some(watts) = decode::watts(last, energy, self.joules, (now - at).as_secs_f64())
            {
                sensors.set(power.key, watts);
            }
        }
        if let Some(key) = self.voltage {
            sensors.set(key, voltage(self.module.msr_or_zero(MSR_PERF_STATUS)).unwrap_or_default());
        }
        drop(pinned);
        for (keys, core) in self.cores.iter().zip(&package.cores) {
            sensors.set_or_clear(keys.voltage, voltage(self.at(&core[0], MSR_PERF_STATUS)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipliers_depend_on_the_generation() {
        assert_eq!(generation(6, 0xB7), Generation::Modern);
        assert_eq!(generation(6, 0x1E), Generation::Nehalem);
        assert_eq!(generation(6, 0xFF), Generation::Unknown);

        assert_eq!(multiplier(Generation::Modern, 0x3700), 55.0);
        assert_eq!(multiplier(Generation::Nehalem, 0x0016), 22.0);
        assert_eq!(multiplier(Generation::Early, 0x4900), 9.5);
        assert_eq!(tsc_multiplier(Generation::Modern, 0, 0x2200), 34.0);
        assert_eq!(tsc_multiplier(Generation::Early, 0x4900 << 32, 0), 9.5);
    }

    #[test]
    fn voltage_is_in_the_upper_half() {
        assert_eq!(voltage(0x2000 << 32), Some(1.0));
        assert_eq!(voltage(0x3700), None);
    }
}
