// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Memory).

//! How much memory is in use, physical and with the page file, and the memory modules.
//! The modules need the PawnIO driver and Administrator rights.

mod dimm;
mod smbus;

use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use crate::Hardware;
use crate::sensors::{Key, Kind, SensorList};
use dimm::Dimms;

const ICON: &str = "📊";

struct Pool {
    sensors: SensorList,
    used: Key,
    available: Key,
    load: Key,
}

impl Pool {
    /// The physical and the virtual pool number their sensors as if they were one device.
    fn new(name: &str, id: &str, first_data: usize, load: usize) -> Self {
        let mut sensors = SensorList::new(name, id.into());
        let used = sensors.add("Memory Used", first_data, Kind::Data);
        let available = sensors.add("Memory Available", first_data + 1, Kind::Data);
        let load = sensors.add("Memory", load, Kind::Load);
        Self { sensors, used, available, load }
    }

    fn set(&mut self, total: u64, free: u64) {
        const GIGABYTE: f32 = (1024 * 1024 * 1024) as f32;
        self.sensors.set(self.used, total.saturating_sub(free) as f32 / GIGABYTE);
        self.sensors.set(self.available, free as f32 / GIGABYTE);
        self.sensors.set(self.load, 100.0 - 100.0 * free as f32 / total as f32);
    }
}

pub struct Memory {
    page_file: Pool,
    physical: Pool,
    dimms: Dimms,
}

impl Memory {
    pub fn open() -> Self {
        Self {
            page_file: Pool::new("Virtual Memory", "/vram", 2, 1),
            physical: Pool::new("Total Memory", "/ram", 0, 0),
            dimms: Dimms::open(),
        }
    }

    pub fn read(&mut self) -> Vec<Hardware> {
        let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: the structure says its own size.
        if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
            return self.dimms.read(ICON);
        }
        self.page_file.set(status.ullTotalPageFile, status.ullAvailPageFile);
        self.physical.set(status.ullTotalPhys, status.ullAvailPhys);
        let mut hardware =
            Vec::from([&self.page_file, &self.physical].map(|pool| pool.sensors.hardware(ICON, "Memory")));
        hardware.extend(self.dimms.read(ICON));
        hardware
    }
}
