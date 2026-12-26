// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/Amd0FCpu.cs).

//! The first 64-bit AMD processors: Athlon 64, Opteron, Sempron.

use std::time::Duration;

use windows::core::Result;

use super::{Package, Registers};
use crate::lock::Lock;
use crate::pawnio::Module;
use crate::sensors::{Key, Kind, SensorList};

const MSR_CLOCK_STATE: u32 = 0xC001_0042;

pub struct Amd0F {
    module: Module,
    pci: Lock,
    offset: f32,
    temperatures: Vec<Key>,
    bus_clock: Key,
    clocks: Vec<Key>,
}

impl Amd0F {
    pub fn open(package: &Package, sensors: &mut SensorList) -> Result<Self> {
        let module = Module::load(include_bytes!("../../modules/AMDFamily0F.bin"))?;
        let info = package.first();
        // The 65 nm models of socket AM2+ count from another point.
        let am2_plus = info.model >= 0x69 && !matches!(info.model, 0xC1 | 0x6C | 0x7C);
        let cores = 0..package.cores.len();
        let mut temperatures = Vec::new();
        if info.amd_thermal_sensor {
            let add = |i| sensors.add(&format!("Core #{}", i + 1), i, Kind::Temperature);
            temperatures = cores.clone().map(add).collect();
        }
        let bus_clock = sensors.add("Bus Speed", 0, Kind::Clock);
        let clocks: Vec<Key> = cores.map(|i| sensors.add(&package.core_name(i), i + 1, Kind::Clock)).collect();
        if info.has_tsc {
            clocks.iter().for_each(|&key| sensors.show(key));
        }
        let offset = if am2_plus { -28.0 } else { -49.0 };
        Ok(Self { module, pci: Lock::pci(), offset, temperatures, bus_clock, clocks })
    }
}

impl Registers for Amd0F {
    fn update(&mut self, package: &Package, sensors: &mut SensorList) {
        if let Some(_held) = self.pci.wait(10) {
            for (core, &key) in self.temperatures.iter().enumerate() {
                let mut raw = [0];
                let ask = [package.index as u64, core as u64];
                let answered = self.module.run("ioctl_get_thermtrip", &ask, &mut raw).is_ok();
                let temperature = ((raw[0] >> 16) & 0xFF) as f32 + self.offset;
                sensors.set_or_clear(key, answered.then_some(temperature));
            }
        }

        if package.first().has_tsc {
            for (core, &key) in package.cores.iter().zip(&self.clocks) {
                std::thread::sleep(Duration::from_millis(1));
                let _pinned = core[0].pin();
                let (multiplier, highest) = multipliers(self.module.msr_or_zero(MSR_CLOCK_STATE) as u32);
                let bus_clock = package.clock.megahertz / highest;
                sensors.set(key, (multiplier * bus_clock) as f32);
                sensors.set(self.bus_clock, bus_clock as f32);
            }
        }
    }
}

/// The multiplier now and the highest one. The time stamp counter runs at the highest.
fn multipliers(raw: u32) -> (f64, f64) {
    let multiplier = |bits: u32| 0.5 * f64::from((bits & 0x3F) + 8);
    (multiplier(raw), multiplier(raw >> 16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipliers_go_in_half_steps_from_four() {
        assert_eq!(multipliers((12 << 16) | 2), (5.0, 10.0));
    }
}
