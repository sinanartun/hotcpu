// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Interop/NvidiaML.cs).

//! NVIDIA's management library: utilization, power and traffic on the PCIe bus.

use std::ffi::{CString, c_char, c_void};

use crate::dll::Dll;

const SUCCESS: i32 = 0;

pub type Device = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PciInfo {
    pub bus_id: [u8; 16],
    pub domain: u32,
    pub bus: u32,
    pub device: u32,
    pub vendor_id: u16,
    pub device_id: u16,
    pub subsystem_id: u32,
    pub reserved: [u32; 4],
}

#[derive(Clone, Copy)]
pub enum Direction {
    Sent = 0,
    Received = 1,
}

type ByIndex = unsafe extern "C" fn(u32, *mut Device) -> i32;

pub struct Nvml {
    by_index: ByIndex,
    by_bus: unsafe extern "C" fn(*const c_char, *mut Device) -> i32,
    power: unsafe extern "C" fn(Device, *mut u32) -> i32,
    utilization: Option<unsafe extern "C" fn(Device, *mut Utilization) -> i32>,
    throughput: unsafe extern "C" fn(Device, i32, *mut u32) -> i32,
    pci_info: unsafe extern "C" fn(Device, *mut PciInfo) -> i32,
}

impl Nvml {
    pub fn open() -> Option<Self> {
        let dll = Dll::system("nvml.dll").or_else(|| {
            // Where drivers before 2018 put it.
            let programs = std::env::var("ProgramW6432").ok()?;
            Dll::at(&format!(r"{programs}\NVIDIA Corporation\NVSMI\nvml.dll"))
        })?;
        // SAFETY: the types are the ones in NVIDIA's nvml.h.
        unsafe {
            let initialize: unsafe extern "C" fn() -> i32 =
                dll.function(c"nvmlInit_v2").or_else(|| dll.function(c"nvmlInit"))?;
            let nvml = Self {
                by_index: dll
                    .function(c"nvmlDeviceGetHandleByIndex_v2")
                    .or_else(|| dll.function(c"nvmlDeviceGetHandleByIndex"))?,
                by_bus: dll.function(c"nvmlDeviceGetHandleByPciBusId_v2")?,
                power: dll.function(c"nvmlDeviceGetPowerUsage")?,
                utilization: dll.function(c"nvmlDeviceGetUtilizationRates"),
                throughput: dll.function(c"nvmlDeviceGetPcieThroughput")?,
                pci_info: dll.function(c"nvmlDeviceGetPciInfo_v2")?,
            };
            (initialize() == SUCCESS).then_some(nvml)
        }
    }

    pub fn device(&self, bus: Option<u32>, index: usize) -> Option<Device> {
        let mut device = std::ptr::null_mut();
        // SAFETY: each call writes one handle; the text ends with a zero.
        unsafe {
            if let Some(bus) = bus {
                let id = CString::new(format!("0000:{bus:02X}:00.0")).expect("no zero in it");
                if (self.by_bus)(id.as_ptr(), &mut device) == SUCCESS {
                    return Some(device);
                }
            }
            ((self.by_index)(index as u32, &mut device) == SUCCESS).then_some(device)
        }
    }

    pub fn gpu_load(&self, device: Device) -> Option<f32> {
        let query = self.utilization?;
        let mut rates = Utilization::default();
        // SAFETY: the handle comes from this library. The output is nvmlUtilization_t.
        let status = unsafe { query(device, &mut rates) };
        (status == SUCCESS && rates.gpu <= 100).then_some(rates.gpu as f32)
    }

    pub fn watts(&self, device: Device) -> Option<f32> {
        let mut milliwatts = 0;
        // SAFETY: writes one number.
        (unsafe { (self.power)(device, &mut milliwatts) } == SUCCESS).then_some(milliwatts as f32 / 1000.0)
    }

    pub fn bytes_per_second(&self, device: Device, direction: Direction) -> Option<f32> {
        let mut kilobytes = 0;
        // SAFETY: writes one number.
        let status = unsafe { (self.throughput)(device, direction as i32, &mut kilobytes) };
        (status == SUCCESS).then_some(kilobytes as f32 * 1024.0)
    }

    pub fn pci_info(&self, device: Device) -> Option<PciInfo> {
        let mut info = PciInfo::default();
        // SAFETY: writes the structure of this version of the function.
        (unsafe { (self.pci_info)(device, &mut info) } == SUCCESS).then_some(info)
    }
}
