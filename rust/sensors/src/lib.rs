// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sensor reading for HotCPU. The register layouts and calculations come from
//! LibreHardwareMonitor 0.9.6 (MPL-2.0), so this crate is under the same license.
//!
//! Names and identifiers must stay the ones LibreHardwareMonitor uses: users' choices in
//! settings.json are saved with them.

#[cfg(windows)]
pub mod battery;
#[cfg(windows)]
pub mod cpu;
pub mod cpuid;
pub mod decode;
#[cfg(windows)]
mod device;
#[cfg(windows)]
mod dll;
#[cfg(windows)]
pub mod gpu;
#[cfg(windows)]
mod lock;
#[cfg(windows)]
pub mod memory;
pub mod motherboard;
pub mod names;
#[cfg(windows)]
pub mod network;
pub mod partitions;
#[cfg(windows)]
pub mod pawnio;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod revive;
pub mod sensors;
pub mod smart;
pub mod spd;
#[cfg(windows)]
pub mod storage;
pub mod usb;

use serde::Serialize;

/// One device, in the form HotCPU's worker protocol uses (WorkerHardware in SensorProcess.cs).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Hardware {
    pub name: String,
    pub icon: String,
    #[serde(rename = "Type")]
    pub kind: String,
    pub sensors: Vec<Sensor>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Sensor {
    pub name: String,
    pub value: f32,
    #[serde(rename = "Type")]
    pub kind: &'static str,
    pub unit: &'static str,
    pub id: String,
}
