// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Interop/NvApi.cs).

//! NVIDIA's driver interface. Many of these functions are not documented; their numbers and
//! structures are the ones LibreHardwareMonitor uses.

use std::ffi::c_void;

use crate::dll::{self, Dll};

const OK: i32 = 0;
const MAX_GPUS: usize = 64;

pub type Gpu = *mut c_void;
pub type Display = *mut c_void;

type Read<T> = unsafe extern "C" fn(*mut c_void, *mut T) -> i32;
type ReadTarget<T> = unsafe extern "C" fn(*mut c_void, i32, *mut T) -> i32;

/// A structure that starts with its version. All of them are plain numbers.
///
/// # Safety
/// The type must be `repr(C)`, start with a `u32` and be valid when all its bytes are zero.
pub unsafe trait Versioned: Copy {}

macro_rules! versioned {
    ($($name:ident: $size:literal),* $(,)?) => {
        $(
            // SAFETY: repr(C) with only integers and raw pointers, and `version` first.
            unsafe impl Versioned for $name {}
            // NVIDIA refuses a structure of another size.
            const _: () = assert!(size_of::<$name>() == $size);
        )*
    };
}

versioned! {
    ThermalSettings: 68, ThermalSensors: 168, ClockFrequencies: 264, FanStatus: 1704, FanControl: 1452,
    CoolerSettings: 968, PStates: 72, Usages: 136, PowerTopology: 72, VoltRails: 76, MemoryInfo: 24, I2c: 64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ThermalSensor {
    pub controller: i32,
    pub default_min: u32,
    pub default_max: u32,
    pub current: u32,
    pub target: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ThermalSettings {
    pub version: u32,
    pub count: u32,
    pub sensors: [ThermalSensor; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ThermalSensors {
    pub version: u32,
    pub mask: u32,
    pub reserved: [i32; 8],
    pub temperatures: [i32; 32],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Clock {
    pub present: u32,
    pub frequency: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClockFrequencies {
    pub version: u32,
    pub reserved: u32,
    pub clocks: [Clock; 32],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Fan {
    pub cooler_id: u32,
    pub rpm: u32,
    pub min_level: u32,
    pub max_level: u32,
    pub level: u32,
    pub reserved: [u32; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FanStatus {
    pub version: u32,
    pub count: u32,
    pub reserved: [u64; 4],
    pub fans: [Fan; 32],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FanControlItem {
    pub cooler_id: u32,
    pub level: u32,
    pub mode: u32,
    pub reserved: [u32; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FanControl {
    pub version: u32,
    pub reserved: u32,
    pub count: u32,
    pub reserved2: [u32; 8],
    pub items: [FanControlItem; 32],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Cooler {
    pub kind: i32,
    pub controller: i32,
    pub default_min: i32,
    pub default_max: i32,
    pub current_min: i32,
    pub current_max: i32,
    pub current_level: i32,
    pub default_policy: i32,
    pub current_policy: i32,
    pub target: i32,
    pub control_type: i32,
    pub active: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CoolerSettings {
    pub version: u32,
    pub count: u32,
    pub coolers: [Cooler; 20],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PState {
    pub present: u32,
    pub percentage: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PStates {
    pub version: u32,
    pub flags: u32,
    pub utilizations: [PState; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Usage {
    pub present: u32,
    pub percentage: u32,
    pub reserved: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Usages {
    pub version: u32,
    pub reserved: u32,
    pub entries: [Usage; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PowerEntry {
    pub domain: u32,
    pub reserved: u32,
    pub usage: u32,
    pub reserved2: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PowerTopology {
    pub version: u32,
    pub count: u32,
    pub entries: [PowerEntry; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VoltRails {
    pub version: u32,
    pub unknown: [u32; 9],
    pub core_microvolts: u32,
    pub core_microvolts_high: u32,
    pub unknown2: [u32; 7],
}

/// In KB.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryInfo {
    pub version: u32,
    pub dedicated: u32,
    pub available_dedicated: u32,
    pub system: u32,
    pub shared: u32,
    pub current_available_dedicated: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct I2c {
    version: u32,
    display_mask: u32,
    is_ddc_port: u8,
    device_address: u8,
    register: *const u8,
    register_size: u32,
    data: *mut u8,
    size: u32,
    speed: u32,
    speed_khz: u32,
    port: u8,
    is_port_set: u32,
}

/// Functions this driver does not have are None.
pub struct NvApi {
    enum_gpus: Option<unsafe extern "C" fn(*mut Gpu, *mut i32) -> i32>,
    enum_displays: Option<unsafe extern "C" fn(i32, *mut Display) -> i32>,
    gpus_of_display: Option<unsafe extern "C" fn(Display, *mut Gpu, *mut u32) -> i32>,
    full_name: Option<unsafe extern "C" fn(Gpu, *mut u8) -> i32>,
    bus_id: Option<Read<u32>>,
    pci_identifiers: Option<unsafe extern "C" fn(Gpu, *mut u32, *mut u32, *mut u32, *mut u32) -> i32>,
    tachometer: Option<Read<i32>>,
    i2c_read: Option<unsafe extern "C" fn(Gpu, *mut I2c, *mut u32) -> i32>,
    thermal_settings: Option<ReadTarget<ThermalSettings>>,
    cooler_settings: Option<ReadTarget<CoolerSettings>>,
    thermal_sensors: Option<Read<ThermalSensors>>,
    clocks: Option<Read<ClockFrequencies>>,
    fan_status: Option<Read<FanStatus>>,
    fan_control: Option<Read<FanControl>>,
    p_states: Option<Read<PStates>>,
    usages: Option<Read<Usages>>,
    power_topology: Option<Read<PowerTopology>>,
    volt_rails: Option<Read<VoltRails>>,
    memory_info: Option<Read<MemoryInfo>>,
}

impl NvApi {
    /// None when there is no NVIDIA driver, or one that does not start.
    pub fn open() -> Option<Self> {
        type Query = unsafe extern "C" fn(u32) -> *const c_void;

        /// Safety: `F` has to be the type of the function with this number.
        unsafe fn function<F: Copy>(query: Query, id: u32) -> Option<F> {
            const { assert!(size_of::<F>() == size_of::<usize>()) };
            // SAFETY: a function pointer has the size of F.
            unsafe {
                let address = query(id);
                (!address.is_null()).then(|| std::mem::transmute_copy(&address))
            }
        }

        // SAFETY: the numbers and types belong together, as in LibreHardwareMonitor.
        unsafe {
            let query: Query = Dll::system("nvapi64.dll")?.function(c"nvapi_QueryInterface")?;
            let initialize: unsafe extern "C" fn() -> i32 = function(query, 0x0150_E828)?;
            if initialize() != OK {
                return None;
            }
            Some(Self {
                enum_gpus: function(query, 0xE5AC_921F),
                enum_displays: function(query, 0x9ABD_D40D),
                gpus_of_display: function(query, 0x34EF_9506),
                full_name: function(query, 0xCEEE_8E9F),
                bus_id: function(query, 0x1BE0_B8E5),
                pci_identifiers: function(query, 0x2DDF_B66E),
                tachometer: function(query, 0x5F60_8315),
                i2c_read: function(query, 0x4D7B_0709),
                thermal_settings: function(query, 0xE364_0A56),
                cooler_settings: function(query, 0xDA14_1340),
                thermal_sensors: function(query, 0x65FE_3AAD),
                clocks: function(query, 0xDCB6_16C3),
                fan_status: function(query, 0x35AE_D5E8),
                fan_control: function(query, 0x814B_209F),
                p_states: function(query, 0x60DE_D2ED),
                usages: function(query, 0x189A_1FDF),
                power_topology: function(query, 0xEDCF_624E),
                volt_rails: function(query, 0x465F_9BCF),
                memory_info: function(query, 0x774A_A982),
            })
        }
    }

    pub fn gpus(&self) -> Vec<Gpu> {
        let mut gpus = [std::ptr::null_mut(); MAX_GPUS];
        let mut count = 0;
        // SAFETY: the driver writes at most 64 handles.
        let found = self.enum_gpus.is_some_and(|f| unsafe { f(gpus.as_mut_ptr(), &mut count) } == OK);
        if found { gpus[..count.clamp(0, MAX_GPUS as i32) as usize].to_vec() } else { Vec::new() }
    }

    /// The first display of a card. The memory can only be asked for through one.
    pub fn display_of(&self, gpu: Gpu) -> Option<Display> {
        let (next, gpus_of) = (self.enum_displays?, self.gpus_of_display?);
        for i in 0.. {
            let mut display = std::ptr::null_mut();
            let mut gpus = [std::ptr::null_mut(); MAX_GPUS];
            let mut count = 0;
            // SAFETY: the driver writes one display and at most 64 cards.
            unsafe {
                if next(i, &mut display) != OK {
                    break;
                }
                if gpus_of(display, gpus.as_mut_ptr(), &mut count) != OK {
                    continue;
                }
            }
            if gpus.iter().take(count as usize).any(|&g| g == gpu) {
                return Some(display);
            }
        }
        None
    }

    pub fn full_name(&self, gpu: Gpu) -> Option<String> {
        let mut name = [0u8; 64];
        // SAFETY: NvAPI_ShortString has 64 bytes.
        (unsafe { self.full_name?(gpu, name.as_mut_ptr()) } == OK).then(|| dll::text(&name))
    }

    pub fn bus_id(&self, gpu: Gpu) -> Option<u32> {
        let mut bus = 0;
        // SAFETY: writes one number.
        (unsafe { self.bus_id?(gpu, &mut bus) } == OK).then_some(bus)
    }

    pub fn subsystem_id(&self, gpu: Gpu) -> Option<u32> {
        let (mut device, mut subsystem, mut revision, mut ext_device) = (0, 0, 0, 0);
        // SAFETY: writes four numbers.
        let status = unsafe { self.pci_identifiers?(gpu, &mut device, &mut subsystem, &mut revision, &mut ext_device) };
        (status == OK).then_some(subsystem)
    }

    pub fn tachometer(&self, gpu: Gpu) -> Option<i32> {
        let mut rpm = 0;
        // SAFETY: writes one number.
        (unsafe { self.tachometer?(gpu, &mut rpm) } == OK).then_some(rpm)
    }

    pub fn thermal_settings(&self, gpu: Gpu) -> Option<ThermalSettings> {
        const ALL: i32 = 15;
        let mut data = versioned::<ThermalSettings>(2);
        data.count = data.sensors.len() as u32;
        // SAFETY: the version holds the size of the structure.
        (unsafe { self.thermal_settings?(gpu, ALL, &mut data) } == OK).then_some(data)
    }

    pub fn cooler_settings(&self, gpu: Gpu) -> Option<CoolerSettings> {
        const ALL: i32 = 7;
        let mut data = versioned::<CoolerSettings>(2);
        // SAFETY: the version holds the size of the structure.
        (unsafe { self.cooler_settings?(gpu, ALL, &mut data) } == OK).then_some(data)
    }

    pub fn thermal_sensors(&self, gpu: Gpu, mask: u32) -> Option<ThermalSensors> {
        read(self.thermal_sensors, gpu, ThermalSensors { mask, ..versioned(2) })
    }

    pub fn clocks(&self, gpu: Gpu, version: u32) -> Option<ClockFrequencies> {
        read(self.clocks, gpu, versioned(version))
    }

    pub fn fan_status(&self, gpu: Gpu) -> Option<FanStatus> {
        read(self.fan_status, gpu, versioned(1))
    }

    pub fn fan_control(&self, gpu: Gpu) -> Option<FanControl> {
        read(self.fan_control, gpu, versioned(1))
    }

    /// How busy the parts of the card are, in percent: core, memory controller, video engine
    /// and bus. None for a part that this card does not report.
    pub fn loads(&self, gpu: Gpu) -> Option<[Option<f32>; 4]> {
        if let Some(data) = read(self.p_states, gpu, versioned(1)) {
            let load = data.utilizations;
            return Some(std::array::from_fn(|i| (load[i].present != 0).then_some(load[i].percentage as f32)));
        }
        let load = read(self.usages, gpu, versioned(1))?.entries;
        Some(std::array::from_fn(|i| (load[i].present != 0).then_some(load[i].percentage as f32)))
    }

    pub fn power_topology(&self, gpu: Gpu) -> Option<PowerTopology> {
        read(self.power_topology, gpu, versioned(1))
    }

    pub fn core_voltage(&self, gpu: Gpu) -> Option<f32> {
        let rails = read(self.volt_rails, gpu, versioned(1))?;
        let microvolts = u64::from(rails.core_microvolts_high) << 32 | u64::from(rails.core_microvolts);
        Some(microvolts as f32 / 1_000_000.0)
    }

    pub fn memory_info(&self, display: Display) -> Option<MemoryInfo> {
        read(self.memory_info, display, versioned(2))
    }

    pub fn has_i2c(&self) -> bool {
        self.i2c_read.is_some()
    }

    /// Reads from a chip on the card.
    pub fn i2c<const N: usize>(&self, gpu: Gpu, address: u8, register: u8) -> Option<[u8; N]> {
        const DEPRECATED: u32 = 0xFFFF;
        const KHZ_100: u32 = 4;
        let mut data = [0u8; N];
        let mut request = I2c {
            device_address: address << 1,
            register: &register,
            register_size: 1,
            data: data.as_mut_ptr(),
            size: N as u32,
            speed: DEPRECATED,
            speed_khz: KHZ_100,
            port: 1,
            is_port_set: 1,
            ..versioned(3)
        };
        let mut read = 0;
        // SAFETY: both buffers outlive the call and `size` is the size of `data`.
        (unsafe { self.i2c_read?(gpu, &mut request, &mut read) } == OK).then_some(data)
    }
}

fn versioned<T: Versioned>(version: u32) -> T {
    // SAFETY: Versioned types may be all zeros and start with the version.
    unsafe {
        let mut data: T = std::mem::zeroed();
        (&raw mut data).cast::<u32>().write(size_of::<T>() as u32 | version << 16);
        data
    }
}

fn read<T: Versioned>(function: Option<Read<T>>, handle: *mut c_void, mut data: T) -> Option<T> {
    // SAFETY: the version holds the size of the structure, and the driver checks it.
    (unsafe { function?(handle, &mut data) } == OK).then_some(data)
}
