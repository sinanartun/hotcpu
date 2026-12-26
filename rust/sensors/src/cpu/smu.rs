// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/RyzenSMU.cs), which comes from
// https://gitlab.com/leogx9r/ryzen_smu and https://github.com/irusanov/SMUDebugTool.

//! The table of measurements that some Ryzens keep for themselves. What is where in it is
//! known for four versions.

use crate::lock::Lock;
use crate::pawnio::Module;
use crate::sensors::Kind;

const WAIT: u32 = 5000;

pub struct Value {
    /// Place in the table.
    pub place: usize,
    pub name: &'static str,
    pub kind: Kind,
}

struct Layout {
    version: u32,
    /// PawnIO's numbers of the processors that have this table.
    processors: &'static [u64],
    bytes: usize,
    values: &'static [Value],
}

const fn value(place: usize, name: &'static str, kind: Kind) -> Value {
    Value { place, name, kind }
}

static LAYOUTS: [Layout; 4] = [
    Layout {
        version: 0x001E_0004, // Picasso and Raven Ridge
        processors: &[2, 6, 7],
        bytes: 0x6AC,
        values: &[
            value(7, "TDC", Kind::Current),
            value(11, "EDC", Kind::Current),
            value(66, "SoC", Kind::Current),
            value(67, "SoC", Kind::Power),
            value(108, "Core #1", Kind::Temperature),
            value(109, "Core #2", Kind::Temperature),
            value(110, "Core #3", Kind::Temperature),
            value(111, "Core #4", Kind::Temperature),
            value(150, "GFX", Kind::Voltage),
            value(151, "GFX", Kind::Temperature),
            value(154, "GFX", Kind::Clock),
            value(156, "GFX", Kind::Load),
            value(166, "Fabric", Kind::Clock),
            value(177, "Uncore", Kind::Clock),
            value(178, "Memory", Kind::Clock),
            value(342, "Displays", Kind::Factor),
        ],
    },
    Layout {
        version: 0x0024_0903, // Ryzen 3000
        processors: &[3],
        bytes: 0x518,
        values: &[
            value(15, "TDC", Kind::Current),
            value(21, "EDC", Kind::Current),
            value(48, "Fabric", Kind::Clock),
            value(50, "Uncore", Kind::Clock),
            value(51, "Memory", Kind::Clock),
            value(115, "SoC", Kind::Temperature),
        ],
    },
    Layout {
        version: 0x0038_0805, // Ryzen 5000
        processors: &[11],
        bytes: 0x8F0,
        values: &[
            value(3, "TDC", Kind::Current),
            value(48, "Fabric", Kind::Clock),
            value(50, "Uncore", Kind::Clock),
            value(51, "Memory", Kind::Clock),
            value(127, "SoC", Kind::Temperature),
        ],
    },
    Layout {
        version: 0x0054_0004, // Ryzen 7000
        processors: &[16, 17],
        bytes: 0x948,
        values: &[
            value(3, "CPU PPT", Kind::Power),
            value(11, "Package", Kind::Temperature),
            value(20, "Core Power", Kind::Power),
            value(21, "SOC Power", Kind::Power),
            value(22, "Misc Power", Kind::Power),
            value(26, "Total Power", Kind::Power),
            value(47, "VDDCR", Kind::Voltage),
            value(48, "TDC", Kind::Current),
            value(49, "EDC", Kind::Current),
            value(52, "VDDCR SoC", Kind::Voltage),
            value(57, "VDD Misc", Kind::Voltage),
            value(70, "Fabric", Kind::Clock),
            value(74, "Uncore", Kind::Clock),
            value(78, "Memory", Kind::Clock),
            value(211, "IOD Hotspot", Kind::Temperature),
            value(539, "L3 (CCD1)", Kind::Temperature),
            value(540, "L3 (CCD2)", Kind::Temperature),
            value(268, "LDO VDD", Kind::Voltage),
        ],
    },
];

pub struct Smu {
    module: Module,
    layout: &'static Layout,
}

impl Smu {
    /// None for processors whose table is not one of the known ones.
    pub fn open(pci: &Lock) -> Option<Self> {
        let module = Module::load(include_bytes!("../../modules/RyzenSMU.bin")).ok()?;
        let _held = pci.wait(WAIT)?;
        let mut processor = [0];
        module.run("ioctl_get_code_name", &[], &mut processor).ok()?;
        let mut version_and_address = [0; 2];
        module.run("ioctl_resolve_pm_table", &[], &mut version_and_address).ok()?;
        let layout = LAYOUTS
            .iter()
            .find(|l| l.version == version_and_address[0] as u32 && l.processors.contains(&processor[0]))?;
        Some(Self { module, layout })
    }

    pub fn values(&self) -> &'static [Value] {
        self.layout.values
    }

    /// Empty when the processor does not answer.
    pub fn read(&self, pci: &Lock) -> Vec<f32> {
        // The first answer after a while can be empty.
        (0..2).find_map(|_| self.table(pci).filter(|table| table[0] != 0.0)).unwrap_or_default()
    }

    fn table(&self, pci: &Lock) -> Option<Vec<f32>> {
        let _held = pci.wait(WAIT)?;
        self.module.run("ioctl_update_pm_table", &[], &mut []).ok()?;
        let mut table = vec![0u64; self.layout.bytes.div_ceil(8)];
        self.module.run("ioctl_read_pm_table", &[], &mut table).ok()?;
        let floats = table.iter().flat_map(|&two| [two as u32, (two >> 32) as u32]).map(f32::from_bits);
        Some(floats.take(self.layout.bytes / 4).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_lies_in_its_table() {
        for layout in &LAYOUTS {
            assert!(layout.values.iter().all(|v| v.place < layout.bytes / 4), "{:X}", layout.version);
        }
    }
}
