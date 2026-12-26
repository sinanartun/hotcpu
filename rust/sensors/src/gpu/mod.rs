// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Gpu).

//! Graphics cards, read through the libraries that come with their drivers. These libraries
//! can crash, for example while a driver is being updated. That is why HotCPU reads the cards
//! in a process of their own and starts it again.

mod adl;
mod amd;
mod d3d;
mod igcl;
mod intel;
mod nvapi;
mod nvidia;
mod nvml;

use crate::Hardware;

const ICON: &str = "🎮";

trait Reader {
    fn read(&mut self) -> Hardware;
}

pub struct Gpus(Vec<Box<dyn Reader>>);

impl Gpus {
    /// Loading the vendor libraries can take seconds.
    pub fn open() -> Self {
        Self([amd::find(), nvidia::find(), intel::find()].into_iter().flatten().collect())
    }

    pub fn read(&mut self) -> Vec<Hardware> {
        self.0.iter_mut().map(|gpu| gpu.read()).collect()
    }
}
