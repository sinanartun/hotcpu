// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Sensor reading for HotCPU. The register layouts and calculations come from
//! LibreHardwareMonitor 0.9.6 (MPL-2.0), so this crate is under the same license.
//!
//! Names and identifiers must stay the ones LibreHardwareMonitor uses: users' choices in
//! settings.json are saved with them.

#[cfg(windows)]
pub mod cpu;
pub mod cpuid;
pub mod decode;
#[cfg(windows)]
mod dll;
#[cfg(windows)]
pub mod gpu;
pub mod names;
#[cfg(windows)]
pub mod pawnio;
pub mod sensors;

use serde::Serialize;

/// One device, in the form HotCPU's worker protocol uses (GpuHardwareData in GpuSensorProcess.cs).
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

impl Sensor {
    pub fn temperature(cpu_id: &str, index: usize, name: impl Into<String>, value: f32) -> Self {
        Self { name: name.into(), value, kind: "Temperature", unit: "°C", id: format!("{cpu_id}/temperature/{index}") }
    }

    pub fn power(cpu_id: &str, index: usize, name: impl Into<String>, value: f32) -> Self {
        Self { name: name.into(), value, kind: "Power", unit: "W", id: format!("{cpu_id}/power/{index}") }
    }
}
