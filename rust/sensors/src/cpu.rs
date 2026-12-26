// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/Amd17Cpu.cs and IntelCpu.cs).

//! CPU package temperature and power. Load, clocks, voltages and the temperature of each
//! Intel core come later.

use std::time::Instant;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentThread, ReleaseMutex, SetThreadAffinityMask, WaitForSingleObject,
};
use windows::core::{Result, w};

use crate::cpuid::{CpuInfo, Vendor};
use crate::pawnio::Module;
use crate::{Hardware, Sensor, decode};

const AMD_CUR_TMP: u32 = 0x0005_9800;
const AMD_PWR_UNIT: u32 = 0xC001_0299;
const AMD_PKG_ENERGY: u32 = 0xC001_029B;

const INTEL_TEMPERATURE_TARGET: u32 = 0x1A2;
const INTEL_PACKAGE_THERM: u32 = 0x1B1;
const INTEL_PWR_UNIT: u32 = 0x606;
const INTEL_PKG_ENERGY: u32 = 0x611;

pub struct Cpu {
    pub info: CpuInfo,
    module: Option<Module>,
    pci: PciLock,
    last_energy: Option<(u32, Instant)>,
}

impl Cpu {
    /// Fails when PawnIO is missing or needs Administrator rights.
    pub fn open() -> Result<Self> {
        let info = CpuInfo::read();
        let module = match (info.vendor, info.family) {
            (Vendor::Intel, _) => Some(Module::load(include_bytes!("../modules/IntelMSR.bin"))?),
            (Vendor::Amd, 0x17 | 0x19 | 0x1A) => Some(Module::load(include_bytes!("../modules/AMDFamily17.bin"))?),
            _ => None,
        };
        Ok(Self { info, module, pci: PciLock::new(), last_energy: None })
    }

    pub fn read(&mut self) -> Hardware {
        // The package registers have to be read on a core of that package. One package is
        // assumed until the threads are grouped like in LibreHardwareMonitor.
        let previous = pin_to_first_core();
        let sensors = match self.info.vendor {
            Vendor::Amd => self.read_amd(),
            Vendor::Intel => self.read_intel(),
            Vendor::Other => Ok(Vec::new()),
        };
        restore_affinity(previous);
        Hardware {
            name: self.info.name.clone(),
            icon: "🔲".into(),
            kind: "Cpu".into(),
            sensors: sensors.unwrap_or_default(),
        }
    }

    fn read_amd(&mut self) -> Result<Vec<Sensor>> {
        const ID: &str = "/amdcpu/0";
        let Some(module) = &self.module else { return Ok(Vec::new()) };
        let mut sensors = Vec::new();

        if let Some(_held) = self.pci.lock() {
            let tctl = decode::amd_tctl(module.smn(AMD_CUR_TMP)?);
            let offset = decode::amd_tctl_offset(&self.info.name);
            if offset < 0.0 {
                sensors.push(Sensor::temperature(ID, 0, "Core (Tctl)", tctl));
                sensors.push(Sensor::temperature(ID, 1, "Core (Tdie)", tctl + offset));
            } else {
                sensors.push(Sensor::temperature(ID, 2, "Core (Tctl/Tdie)", tctl));
            }

            // LibreHardwareMonitor numbers these after the SMU table's temperatures. Models
            // with such a table need that table first; the others start at 3.
            if let Some(base) = decode::amd_ccd_base(self.info.model) {
                let mut ccds = Vec::new();
                for i in 0..8 {
                    if let Some(t) = decode::amd_ccd(module.smn(base + i * 4)?) {
                        sensors.push(Sensor::temperature(ID, 3 + ccds.len(), format!("CCD{} (Tdie)", i + 1), t));
                        ccds.push(t);
                    }
                }
                if ccds.len() > 1 {
                    let next = 3 + ccds.len();
                    let max = ccds.iter().copied().fold(f32::MIN, f32::max);
                    let average = ccds.iter().sum::<f32>() / ccds.len() as f32;
                    sensors.push(Sensor::temperature(ID, next, "CCDs Max (Tdie)", max));
                    sensors.push(Sensor::temperature(ID, next + 1, "CCDs Average (Tdie)", average));
                }
            }
        }

        let unit = decode::energy_unit(module.msr(AMD_PWR_UNIT)? as u32);
        let energy = module.msr(AMD_PKG_ENERGY)? as u32;
        if let Some(power) = self.power(energy, unit) {
            sensors.push(Sensor::power(ID, 0, "Package", power));
        }
        Ok(sensors)
    }

    fn read_intel(&mut self) -> Result<Vec<Sensor>> {
        const ID: &str = "/intelcpu/0";
        const PACKAGE_SENSOR: u32 = 0x40;
        let Some(module) = &self.module else { return Ok(Vec::new()) };
        let mut sensors = Vec::new();

        if self.info.thermal & PACKAGE_SENSOR != 0 {
            let tj_max = ((module.msr(INTEL_TEMPERATURE_TARGET)? >> 16) & 0xFF) as f32;
            if let Some(t) = decode::intel_temperature(module.msr(INTEL_PACKAGE_THERM)? as u32, tj_max) {
                // Its index follows the core sensors, which are not read yet, so the
                // identifier is not the final one.
                sensors.push(Sensor {
                    id: format!("{ID}/temperature/package"),
                    ..Sensor::temperature(ID, 0, "CPU Package", t)
                });
            }
        }

        let unit = decode::energy_unit(module.msr(INTEL_PWR_UNIT)? as u32);
        let energy = module.msr(INTEL_PKG_ENERGY)? as u32;
        if let Some(power) = self.power(energy, unit) {
            sensors.push(Sensor::power(ID, 0, "CPU Package", power));
        }
        Ok(sensors)
    }

    fn power(&mut self, energy: u32, unit: f64) -> Option<f32> {
        let now = Instant::now();
        let last = self.last_energy.replace((energy, now));
        let (last_energy, at) = last?;
        decode::watts(last_energy, energy, unit, (now - at).as_secs_f64())
    }
}

fn pin_to_first_core() -> usize {
    // SAFETY: only changes the affinity of this thread.
    unsafe { SetThreadAffinityMask(GetCurrentThread(), 1) }
}

fn restore_affinity(mask: usize) {
    if mask != 0 {
        // SAFETY: as above, with the mask this thread had before.
        unsafe { SetThreadAffinityMask(GetCurrentThread(), mask) };
    }
}

/// The lock that hardware monitoring programs share for PCI access.
struct PciLock(Option<HANDLE>);

impl PciLock {
    fn new() -> Self {
        // SAFETY: creates or opens a named mutex; the handle is closed by Drop.
        Self(unsafe { CreateMutexW(None, false, w!(r"Global\Access_PCI")) }.ok())
    }

    /// None when another program keeps it for longer than 10 ms.
    fn lock(&self) -> Option<PciGuard> {
        let Some(mutex) = self.0 else { return Some(PciGuard(None)) };
        // SAFETY: the handle is valid as long as self.
        let result = unsafe { WaitForSingleObject(mutex, 10) };
        (result == WAIT_OBJECT_0 || result == WAIT_ABANDONED).then_some(PciGuard(Some(mutex)))
    }
}

impl Drop for PciLock {
    fn drop(&mut self) {
        if let Some(mutex) = self.0 {
            // SAFETY: owned by this value.
            unsafe { _ = CloseHandle(mutex) };
        }
    }
}

struct PciGuard(Option<HANDLE>);

impl Drop for PciGuard {
    fn drop(&mut self) {
        if let Some(mutex) = self.0 {
            // SAFETY: this thread got the mutex in PciLock::lock.
            unsafe { _ = ReleaseMutex(mutex) };
        }
    }
}
