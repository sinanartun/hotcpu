// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Interop/IntelGcl.cs). The structures follow Intel's
// igcl_api.h instead: LibreHardwareMonitor gives its one-byte flags four bytes, which moves
// every field behind them.

//! Intel's driver interface for graphics, the Graphics Control Library.

use std::ffi::c_void;

use crate::dll::{self, Dll};

const SUCCESS: i32 = 0;
const MAX_DEVICES: u32 = 64;

pub type Handle = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Item {
    supported: u8,
    pub units: i32,
    kind: i32,
    /// A union of number types; `kind` says which one.
    value: u64,
}
const _: () = assert!(size_of::<Item>() == 24 && std::mem::offset_of!(Item, value) == 16);

#[repr(C)]
#[derive(Clone, Copy)]
struct Psu {
    supported: u8,
    kind: i32,
    energy: Item,
    voltage: Item,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Telemetry {
    size: u32,
    version: u8,
    pub time: Item,
    pub gpu_energy: Item,
    pub gpu_voltage: Item,
    pub gpu_clock: Item,
    pub gpu_temperature: Item,
    pub global_activity: Item,
    pub render_activity: Item,
    pub media_activity: Item,
    gpu_limited: [u8; 5],
    pub memory_energy: Item,
    pub memory_voltage: Item,
    pub memory_clock: Item,
    pub memory_effective_clock: Item,
    pub memory_read_counter: Item,
    pub memory_write_counter: Item,
    pub memory_temperature: Item,
    memory_limited: [u8; 5],
    pub card_energy: Item,
    psu: [Psu; 5],
    fan_speed: [Item; 5],
    gpu_vr_temperature: Item,
    memory_vr_temperature: Item,
    sa_vr_temperature: Item,
    gpu_effective_clock: Item,
    gpu_over_voltage_percent: Item,
    gpu_power_percent: Item,
    gpu_temperature_percent: Item,
    pub memory_read: Item,
    pub memory_write: Item,
}

const _: () = assert!(size_of::<Telemetry>() == 1024);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Properties {
    size: u32,
    version: u8,
    device_id: *mut c_void,
    device_id_size: u32,
    device_type: i32,
    functions: u32,
    driver_version: u64,
    firmware_version: [u64; 3],
    pub vendor: u32,
    pub device: u32,
    revision: u32,
    units: [u32; 3],
    name: [u8; 100],
    flags: u32,
    frequency: u32,
    subsystem: u16,
    subsystem_vendor: u16,
    pub slot: Slot,
    xe_cores: u32,
    reserved: [u8; 108],
}

const _: () = assert!(size_of::<Properties>() == 320);

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub bus: u8,
    pub device: u8,
    pub function: u8,
}

impl Properties {
    pub fn is_graphics(&self) -> bool {
        self.device_type == 1
    }

    pub fn is_integrated(&self) -> bool {
        self.flags & 1 != 0
    }

    pub fn name(&self) -> String {
        dll::text(&self.name)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct InitArgs {
    size: u32,
    version: u8,
    app_version: u32,
    flags: u32,
    supported_version: u32,
    application: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FrequencyProperties {
    size: u32,
    version: u8,
    domain: i32,
    can_control: u8,
    min: f64,
    max: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FrequencyState {
    size: u32,
    version: u8,
    voltage: f64,
    request: f64,
    tdp: f64,
    efficient: f64,
    actual: f64,
    throttle_reasons: u32,
}

type Enumerate = unsafe extern "C" fn(Handle, *mut u32, *mut Handle) -> i32;
type Get<T> = unsafe extern "C" fn(Handle, *mut T) -> i32;

pub struct Igcl {
    api: Handle,
    close: Option<unsafe extern "C" fn(Handle) -> i32>,
    devices: Enumerate,
    properties: Get<Properties>,
    telemetry: Option<Get<Telemetry>>,
    fans: Option<Enumerate>,
    fan_state: Option<unsafe extern "C" fn(Handle, i32, *mut i32) -> i32>,
    frequencies: Option<Enumerate>,
    frequency_properties: Option<Get<FrequencyProperties>>,
    frequency_state: Option<Get<FrequencyState>>,
}

impl Igcl {
    /// None when there is no Intel graphics driver, or one that does not start.
    pub fn open() -> Option<Self> {
        const VERSION_1_1: u32 = 1 << 16 | 1;
        const USE_LEVEL_ZERO: u32 = 1; // Needed for the telemetry.

        let dll = Dll::system("ControlLib.dll")?;
        // SAFETY: the types are the ones in Intel's igcl_api.h.
        unsafe {
            let initialize: unsafe extern "C" fn(*mut InitArgs, *mut Handle) -> i32 = dll.function(c"ctlInit")?;
            let mut igcl = Self {
                api: std::ptr::null_mut(),
                close: None,
                devices: dll.function(c"ctlEnumerateDevices")?,
                properties: dll.function(c"ctlGetDeviceProperties")?,
                telemetry: dll.function(c"ctlPowerTelemetryGet"),
                fans: dll.function(c"ctlEnumFans"),
                fan_state: dll.function(c"ctlFanGetState"),
                frequencies: dll.function(c"ctlEnumFrequencyDomains"),
                frequency_properties: dll.function(c"ctlFrequencyGetProperties"),
                frequency_state: dll.function(c"ctlFrequencyGetState"),
            };
            let mut args = InitArgs {
                size: size_of::<InitArgs>() as u32,
                version: 0,
                app_version: VERSION_1_1,
                flags: USE_LEVEL_ZERO,
                supported_version: 0,
                application: [0; 4],
            };
            if initialize(&mut args, &mut igcl.api) != SUCCESS {
                return None;
            }
            igcl.close = dll.function(c"ctlClose");
            Some(igcl)
        }
    }

    pub fn devices(&self) -> Vec<Handle> {
        enumerate(self.devices, self.api)
    }

    pub fn properties(&self, device: Handle) -> Option<Properties> {
        get(self.properties, device, 2)
    }

    pub fn telemetry(&self, device: Handle) -> Option<Telemetry> {
        get(self.telemetry?, device, 1)
    }

    pub fn fans(&self, device: Handle) -> Vec<Handle> {
        self.fans.map(|f| enumerate(f, device)).unwrap_or_default()
    }

    pub fn fan_rpm(&self, fan: Handle) -> Option<f32> {
        const RPM: i32 = 0;
        let mut speed = -1;
        // SAFETY: writes one number.
        let status = unsafe { self.fan_state?(fan, RPM, &mut speed) };
        (status == SUCCESS && speed >= 0).then_some(speed as f32)
    }

    /// In MHz.
    pub fn memory_clock(&self, device: Handle) -> Option<f64> {
        const MEMORY: i32 = 1;
        const TRANSFERS_PER_CLOCK: f64 = 8.0;
        let (properties, state) = (self.frequency_properties?, self.frequency_state?);
        enumerate(self.frequencies?, device).into_iter().find_map(|domain| {
            if get(properties, domain, 0)?.domain != MEMORY {
                return None;
            }
            get(state, domain, 0).filter(|s| s.actual >= 0.0).map(|s| s.actual / TRANSFERS_PER_CLOCK)
        })
    }
}

impl Drop for Igcl {
    fn drop(&mut self) {
        if let Some(close) = self.close {
            // SAFETY: the handle comes from ctlInit and is closed once.
            unsafe { close(self.api) };
        }
    }
}

fn enumerate(function: Enumerate, of: Handle) -> Vec<Handle> {
    let mut count = 0;
    // SAFETY: without a list only the number is written; then at most that many handles.
    unsafe {
        if function(of, &mut count, std::ptr::null_mut()) != SUCCESS {
            return Vec::new();
        }
        count = count.min(MAX_DEVICES);
        let mut handles = vec![std::ptr::null_mut(); count as usize];
        if count == 0 || function(of, &mut count, handles.as_mut_ptr()) != SUCCESS {
            return Vec::new();
        }
        handles.truncate(count as usize);
        handles
    }
}

/// Every `T` in this file starts with its size (u32) and its version (u8).
fn get<T: Copy>(function: Get<T>, handle: Handle, version: u8) -> Option<T> {
    // SAFETY: the structures are plain numbers, which may be zero, and hold their size.
    unsafe {
        let mut data: T = std::mem::zeroed();
        let start = (&raw mut data).cast::<u8>();
        start.cast::<u32>().write(size_of::<T>() as u32);
        start.add(4).write(version);
        (function(handle, &mut data) == SUCCESS).then_some(data)
    }
}

impl Item {
    pub fn value(&self) -> Option<f64> {
        let v = self.value.to_le_bytes();
        let four = [v[0], v[1], v[2], v[3]];
        let value = match self.kind {
            0 => f64::from(v[0] as i8),
            1 => f64::from(v[0]),
            2 => f64::from(i16::from_le_bytes([v[0], v[1]])),
            3 => f64::from(u16::from_le_bytes([v[0], v[1]])),
            4 => f64::from(i32::from_le_bytes(four)),
            5 => f64::from(u32::from_le_bytes(four)),
            6 => i64::from_le_bytes(v) as f64,
            7 => u64::from_le_bytes(v) as f64,
            8 => f64::from(f32::from_le_bytes(four)),
            9 => f64::from_le_bytes(v),
            _ => return None,
        };
        (self.supported != 0 && !value.is_nan()).then_some(value)
    }
}
