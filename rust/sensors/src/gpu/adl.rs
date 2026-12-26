// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Interop/AtiAdlxx.cs).

//! AMD's driver interface, ADL.

use std::ffi::{c_int, c_void};
use std::rc::Rc;

use windows::Win32::System::Memory::{LMEM_FIXED, LocalAlloc};

use crate::dll::Dll;

const OK: c_int = 0;
pub const MAX_SENSORS: usize = 256;

/// ADL_PMLOG_... numbers of the sensors HotCPU shows.
pub mod sensor {
    pub const CORE_CLOCK: u16 = 1;
    pub const MEMORY_CLOCK: u16 = 2;
    pub const SOC_CLOCK: u16 = 3;
    pub const EDGE: u16 = 8;
    pub const MEMORY: u16 = 9;
    pub const VR_VDDC: u16 = 10;
    pub const VR_MVDD: u16 = 11;
    pub const LIQUID: u16 = 12;
    pub const PLX: u16 = 13;
    pub const FAN_RPM: u16 = 14;
    pub const FAN_PERCENT: u16 = 15;
    pub const SOC_VOLTAGE: u16 = 16;
    pub const SOC_POWER: u16 = 17;
    pub const CORE_LOAD: u16 = 19;
    pub const MEMORY_LOAD: u16 = 20;
    pub const CORE_VOLTAGE: u16 = 21;
    pub const MEMORY_VOLTAGE: u16 = 22;
    pub const ASIC_POWER: u16 = 23;
    pub const HOT_SPOT: u16 = 27;
    pub const SOC: u16 = 29;
    pub const CORE_POWER: u16 = 30;
    pub const BOARD_POWER: u16 = 73;
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AdapterInfo {
    pub size: c_int,
    pub index: c_int,
    pub udid: [u8; 256],
    pub bus: c_int,
    pub device: c_int,
    pub function: c_int,
    pub vendor: c_int,
    pub name: [u8; 256],
    pub display_name: [u8; 256],
    pub present: c_int,
    pub exist: c_int,
    pub driver_path: [u8; 256],
    pub driver_path_ext: [u8; 256],
    pub pnp: [u8; 256],
    pub display_index: c_int,
}
const _: () = assert!(size_of::<AdapterInfo>() == 1572);

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GcnInfo {
    compute_units: c_int,
    texture_units: c_int,
    render_units: c_int,
    family: c_int,
    revision: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MemoryInfo {
    size: i64,
    kind: [u8; 256],
    others: [i64; 7],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Range {
    min: c_int,
    max: c_int,
    step: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Overdrive5Parameters {
    size: c_int,
    levels: c_int,
    activity_supported: c_int,
    discrete_levels: c_int,
    reserved: c_int,
    engine: Range,
    memory: Range,
    vddc: Range,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Overdrive6Capabilities {
    capabilities: c_int,
    states: c_int,
    levels: c_int,
    engine: Range,
    memory: Range,
    ext_value: c_int,
    ext_mask: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Activity {
    size: c_int,
    pub engine_clock: c_int,
    pub memory_clock: c_int,
    pub vddc: c_int,
    pub percent: c_int,
    level: c_int,
    bus_speed: c_int,
    bus_lanes: c_int,
    max_bus_lanes: c_int,
    reserved: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Temperature {
    size: c_int,
    millidegrees: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FanSpeed {
    size: c_int,
    kind: c_int,
    speed: c_int,
    flags: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SupportInfo {
    sensors: [u16; MAX_SENSORS],
    reserved: [c_int; 16],
}

#[repr(C)]
struct StartInput {
    sensors: [u16; MAX_SENSORS],
    sample_rate: u32,
    reserved: [c_int; 15],
}

/// Memory that the driver keeps writing to.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LogData {
    pub version: u32,
    pub sample_rate: u32,
    pub last_updated: u64,
    /// Pairs of sensor number and value, up to the number 0.
    pub values: [u32; MAX_SENSORS * 2],
    pub reserved: [u32; 256],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SensorData {
    pub supported: c_int,
    pub value: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct QueryData {
    size: c_int,
    pub sensors: [SensorData; MAX_SENSORS],
}

type Context = *mut c_void;
type Get<T> = unsafe extern "C" fn(Context, c_int, *mut T) -> c_int;
type GetOf<T> = unsafe extern "C" fn(Context, c_int, c_int, *mut T) -> c_int;

/// Functions this driver does not have are None.
pub struct Adl {
    context: Context,
    destroy: Option<unsafe extern "C" fn(Context) -> c_int>,
    adapter_count: Option<unsafe extern "C" fn(Context, *mut c_int) -> c_int>,
    adapter_info: Option<unsafe extern "C" fn(Context, *mut AdapterInfo, c_int) -> c_int>,
    gcn_info: Option<Get<GcnInfo>>,
    memory_info: Option<Get<MemoryInfo>>,
    vram_usage: Option<Get<c_int>>,
    metrics_caps: Option<Get<c_int>>,
    metrics_start: Option<unsafe extern "C" fn(Context, c_int, c_int) -> c_int>,
    metrics_stop: Option<unsafe extern "C" fn(Context, c_int, c_int) -> c_int>,
    metrics: Option<GetOf<f32>>,
    log_support: Option<Get<SupportInfo>>,
    log_device: Option<Get<u32>>,
    log_device_destroy: Option<unsafe extern "C" fn(Context, u32) -> c_int>,
    log_start: Option<unsafe extern "C" fn(Context, c_int, *mut StartInput, *mut *const LogData, u32) -> c_int>,
    log_stop: Option<unsafe extern "C" fn(Context, c_int, u32) -> c_int>,
    query: Option<Get<QueryData>>,
    overdrive: Option<unsafe extern "C" fn(Context, c_int, *mut c_int, *mut c_int, *mut c_int) -> c_int>,
    overdrive5: Option<Get<Overdrive5Parameters>>,
    overdrive6: Option<Get<Overdrive6Capabilities>>,
    activity: Option<Get<Activity>>,
    temperature: Option<GetOf<Temperature>>,
    temperature_n: Option<GetOf<c_int>>,
    fan_speed: Option<GetOf<FanSpeed>>,
    power: Option<GetOf<c_int>>,
}

unsafe extern "system" fn allocate(size: c_int) -> *mut c_void {
    // SAFETY: plain allocation; ADL asks its caller for memory that way.
    unsafe { LocalAlloc(LMEM_FIXED, size.max(0) as usize) }.map_or(std::ptr::null_mut(), |memory| memory.0)
}

impl Adl {
    /// None when there is no AMD driver, or one that does not start.
    pub fn open() -> Option<Self> {
        type Create =
            unsafe extern "C" fn(unsafe extern "system" fn(c_int) -> *mut c_void, c_int, *mut Context) -> c_int;

        let dll = Dll::system("atiadlxx.dll")?;
        // SAFETY: the types are the ones in AMD's adl_sdk.h.
        unsafe {
            let create: Create = dll.function(c"ADL2_Main_Control_Create")?;
            let mut context = std::ptr::null_mut();
            if create(allocate, 1, &mut context) != OK {
                return None;
            }
            Some(Self {
                context,
                destroy: dll.function(c"ADL2_Main_Control_Destroy"),
                adapter_count: dll.function(c"ADL2_Adapter_NumberOfAdapters_Get"),
                adapter_info: dll.function(c"ADL2_Adapter_AdapterInfo_Get"),
                gcn_info: dll.function(c"ADL2_GcnAsicInfo_Get"),
                memory_info: dll.function(c"ADL2_Adapter_MemoryInfoX4_Get"),
                vram_usage: dll.function(c"ADL2_Adapter_DedicatedVRAMUsage_Get"),
                metrics_caps: dll.function(c"ADL2_Adapter_FrameMetrics_Caps"),
                metrics_start: dll.function(c"ADL2_Adapter_FrameMetrics_Start"),
                metrics_stop: dll.function(c"ADL2_Adapter_FrameMetrics_Stop"),
                metrics: dll.function(c"ADL2_Adapter_FrameMetrics_Get"),
                log_support: dll.function(c"ADL2_Adapter_PMLog_Support_Get"),
                log_device: dll.function(c"ADL2_Device_PMLog_Device_Create"),
                log_device_destroy: dll.function(c"ADL2_Device_PMLog_Device_Destroy"),
                log_start: dll.function(c"ADL2_Adapter_PMLog_Start"),
                log_stop: dll.function(c"ADL2_Adapter_PMLog_Stop"),
                query: dll.function(c"ADL2_New_QueryPMLogData_Get"),
                overdrive: dll.function(c"ADL2_Overdrive_Caps"),
                overdrive5: dll.function(c"ADL2_Overdrive5_ODParameters_Get"),
                overdrive6: dll.function(c"ADL2_Overdrive6_Capabilities_Get"),
                activity: dll.function(c"ADL2_Overdrive5_CurrentActivity_Get"),
                temperature: dll.function(c"ADL2_Overdrive5_Temperature_Get"),
                temperature_n: dll.function(c"ADL2_OverdriveN_Temperature_Get"),
                fan_speed: dll.function(c"ADL2_Overdrive5_FanSpeed_Get"),
                power: dll.function(c"ADL2_Overdrive6_CurrentPower_Get"),
            })
        }
    }

    pub fn adapters(&self) -> Vec<AdapterInfo> {
        let (Some(count_of), Some(info)) = (self.adapter_count, self.adapter_info) else { return Vec::new() };
        let mut count = 0;
        // SAFETY: writes one number.
        if unsafe { count_of(self.context, &mut count) } != OK || count <= 0 {
            return Vec::new();
        }
        // SAFETY: AdapterInfo is integers and bytes, which may be zero.
        let mut adapters = vec![unsafe { std::mem::zeroed::<AdapterInfo>() }; count as usize];
        let size = size_of_val(adapters.as_slice()) as c_int;
        // SAFETY: the size is the one of the buffer.
        if unsafe { info(self.context, adapters.as_mut_ptr(), size) } == OK { adapters } else { Vec::new() }
    }

    /// Asks for a structure of numbers.
    fn get<T: Copy>(&self, function: Option<Get<T>>, adapter: c_int) -> Option<T> {
        // SAFETY: every T in this file is made of numbers, and the driver writes one T.
        unsafe {
            let mut data = std::mem::zeroed();
            (function?(self.context, adapter, &mut data) == OK).then_some(data)
        }
    }

    fn get_of<T: Copy>(&self, function: Option<GetOf<T>>, adapter: c_int, which: c_int, mut data: T) -> Option<T> {
        // SAFETY: the driver writes one T.
        (unsafe { function?(self.context, adapter, which, &mut data) } == OK).then_some(data)
    }

    /// The generation of the chip; 0 when it is not known.
    pub fn family(&self, adapter: c_int) -> c_int {
        self.get(self.gcn_info, adapter).map_or(0, |info| info.family)
    }

    pub fn memory_bytes(&self, adapter: c_int) -> Option<i64> {
        self.get(self.memory_info, adapter).map(|info| info.size)
    }

    pub fn memory_used_megabytes(&self, adapter: c_int) -> Option<c_int> {
        self.get(self.vram_usage, adapter)
    }

    /// The Overdrive version, and whether the card supports it.
    pub fn overdrive(&self, adapter: c_int) -> (c_int, bool) {
        let (mut supported, mut enabled, mut version) = (0, 0, 0);
        if let Some(caps) = self.overdrive
            // SAFETY: writes three numbers.
            && unsafe { caps(self.context, adapter, &mut supported, &mut enabled, &mut version) } == OK
        {
            return (version, supported == 1);
        }
        if self.get(self.overdrive6, adapter).is_some_and(|c| c.capabilities > 0) {
            (6, true)
        } else if self.get(self.overdrive5, adapter).is_some_and(|p| p.activity_supported > 0) {
            (5, true)
        } else {
            (-1, false)
        }
    }

    pub fn activity(&self, adapter: c_int) -> Option<Activity> {
        self.get(self.activity, adapter)
    }

    pub fn temperature(&self, adapter: c_int) -> Option<f32> {
        self.get_of(self.temperature, adapter, 0, Temperature::default()).map(|t| 0.001 * t.millidegrees as f32)
    }

    /// OverdriveN's temperatures, as the driver reports them.
    pub fn temperature_n(&self, adapter: c_int, which: c_int) -> Option<c_int> {
        self.get_of(self.temperature_n, adapter, which, 0)
    }

    pub fn fan_speed(&self, adapter: c_int, unit: FanUnit) -> Option<f32> {
        let ask = FanSpeed { kind: unit as c_int, ..Default::default() };
        self.get_of(self.fan_speed, adapter, 0, ask).map(|fan| fan.speed as f32)
    }

    pub fn power(&self, adapter: c_int, which: c_int) -> Option<f32> {
        self.get_of(self.power, adapter, which, 0).map(|watts| (watts >> 8) as f32)
    }

    pub fn query(&self, adapter: c_int) -> Option<QueryData> {
        self.get(self.query, adapter)
    }
}

impl Drop for Adl {
    fn drop(&mut self) {
        if let Some(destroy) = self.destroy {
            // SAFETY: nothing uses the context after this; Log and Frames hold an Rc<Adl>.
            unsafe { destroy(self.context) };
        }
    }
}

#[derive(Clone, Copy)]
pub enum FanUnit {
    Percent = 1,
    Rpm = 2,
}

/// The driver measures the frame rate of fullscreen programs while this exists.
pub struct Frames(Rc<Adl>, c_int);

impl Frames {
    pub fn start(adl: &Rc<Adl>, adapter: c_int) -> Option<Self> {
        let start = adl.metrics_start?;
        let supported = adl.get(adl.metrics_caps, adapter)? == 1;
        // SAFETY: plain call.
        (supported && unsafe { start(adl.context, adapter, 0) } == OK).then(|| Self(adl.clone(), adapter))
    }

    pub fn per_second(&self) -> Option<f32> {
        self.0.get_of(self.0.metrics, self.1, 0, 0.0)
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        if let Some(stop) = self.0.metrics_stop {
            // SAFETY: plain call that ends what start() began.
            unsafe { stop(self.0.context, self.1, 0) };
        }
    }
}

/// The driver writes the sensors of newer cards into shared memory while this exists.
pub struct Log {
    adl: Rc<Adl>,
    adapter: c_int,
    device: u32,
    /// Numbers of the sensors this card has.
    pub sensors: Vec<u16>,
    data: Option<*const LogData>,
}

impl Log {
    /// Vega is the first generation with it.
    const FIRST_FAMILY: c_int = 141;
    const SAMPLE_RATE_MS: u32 = 1000;

    pub fn start(adl: &Rc<Adl>, adapter: c_int, family: c_int) -> Option<Self> {
        if family < Self::FIRST_FAMILY {
            return None;
        }
        let begin = adl.log_start?;
        let device = adl.get(adl.log_device, adapter)?;
        // From here on Drop gives the device back.
        let mut log = Self { adl: adl.clone(), adapter, device, sensors: Vec::new(), data: None };
        let support = adl.get(adl.log_support, adapter)?;
        log.sensors = support.sensors.into_iter().take_while(|&s| s != 0).collect();

        let mut input = StartInput { sensors: [0; MAX_SENSORS], sample_rate: Self::SAMPLE_RATE_MS, reserved: [0; 15] };
        input.sensors[..log.sensors.len()].copy_from_slice(&log.sensors);
        let mut data = std::ptr::null();
        // SAFETY: the driver reads one structure and writes one address.
        let status = unsafe { begin(adl.context, adapter, &mut input, &mut data, device) };
        if status != OK || data.is_null() {
            return None;
        }
        log.data = Some(data);
        Some(log)
    }

    pub fn read(&self) -> Option<LogData> {
        // SAFETY: the driver keeps this address valid until the log is stopped. It breaks that
        // promise while it is being updated, which ends this process; HotCPU starts it again.
        self.data.map(|data| unsafe { data.read_volatile() })
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        // SAFETY: ends what start() began, once.
        unsafe {
            if let (Some(_), Some(stop)) = (self.data, self.adl.log_stop) {
                stop(self.adl.context, self.adapter, self.device);
            }
            if let (true, Some(destroy)) = (self.device != 0, self.adl.log_device_destroy) {
                destroy(self.adl.context, self.device);
            }
        }
    }
}
