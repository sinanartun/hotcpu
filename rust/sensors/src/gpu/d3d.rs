// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/D3DDisplayDevice.cs), which comes from
// Process Hacker's gpumon.c.

//! What Windows itself knows about a graphics card: how busy each engine is and how much
//! memory is used. The same numbers as in Task Manager.

use std::ffi::c_void;
use std::time::Instant;

use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows::Win32::Devices::Display::GUID_DISPLAY_DEVICE_ARRIVAL;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{HSTRING, PCWSTR};

use crate::names;
use crate::sensors::{Key, Kind, SensorList};

pub const MEGABYTE: f32 = 1024.0 * 1024.0;

/// Interface names of the graphics cards that are present, such as
/// `\\?\PCI#VEN_1002&DEV_731F&SUBSYS_57051682&REV_C4#6&e539058&0&00000019#{1ca05180-...}`.
pub fn devices() -> Vec<String> {
    let mut size = 0;
    // SAFETY: the buffer has the size that Windows asked for.
    let list = unsafe {
        let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        if CM_Get_Device_Interface_List_SizeW(&mut size, &GUID_DISPLAY_DEVICE_ARRIVAL, PCWSTR::null(), present)
            != CR_SUCCESS
        {
            return Vec::new();
        }
        let mut list = vec![0u16; size as usize];
        if CM_Get_Device_Interface_ListW(&GUID_DISPLAY_DEVICE_ARRIVAL, PCWSTR::null(), &mut list, present) != CR_SUCCESS
        {
            return Vec::new();
        }
        list
    };
    list.split(|&c| c == 0).filter(|name| !name.is_empty()).map(String::from_utf16_lossy).collect()
}

/// The device instance path in an interface name: `PCI\VEN_1002&DEV_731F&...\6&e539058&0&00000019`.
pub fn instance_path(device: &str) -> String {
    let path = device.strip_prefix(r"\\?\").unwrap_or(device);
    let path = match path.rfind("#{") {
        Some(end) if path.ends_with('}') => &path[..end],
        _ => path,
    };
    path.replace('#', "\\")
}

/// A text value of the registry, below HKEY_LOCAL_MACHINE.
pub fn registry_text(key: &str, value: &str) -> Option<String> {
    let mut buffer = [0u16; 512];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the size passed is the size of the buffer.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let length = buffer.iter().position(|&c| c == 0)?;
    result.is_ok().then(|| String::from_utf16_lossy(&buffer[..length]))
}

pub struct Node {
    pub name: String,
    /// In units of 100 ns.
    running_time: i64,
}

/// Sizes are in bytes.
pub struct Info {
    pub shared_limit: u64,
    pub dedicated_limit: u64,
    pub video_memory_limit: u64,
    pub shared_used: u64,
    pub dedicated_used: u64,
    pub nodes: Vec<Node>,
    pub integrated: bool,
    read_at: Instant,
}

struct Adapter(D3DKMT_OPENADAPTERFROMDEVICENAME);

impl Drop for Adapter {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by Adapter::open and is closed once.
        let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.0.hAdapter }) };
    }
}

impl Adapter {
    fn open(device: &str) -> Option<Self> {
        let name = HSTRING::from(device);
        let mut open = D3DKMT_OPENADAPTERFROMDEVICENAME { pDeviceName: PCWSTR(name.as_ptr()), ..Default::default() };
        // SAFETY: the name lives until after the call.
        unsafe { D3DKMTOpenAdapterFromDeviceName(&mut open) }.is_ok().then(|| Self(open))
    }

    /// `T` has to be the structure that belongs to `kind`.
    fn info<T>(&self, kind: KMTQUERYADAPTERINFOTYPE, mut data: T) -> Option<T> {
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.0.hAdapter,
            Type: kind,
            pPrivateDriverData: (&raw mut data).cast::<c_void>(),
            PrivateDriverDataSize: size_of::<T>() as u32,
        };
        // SAFETY: the pointer and size describe `data`, which outlives the call.
        unsafe { D3DKMTQueryAdapterInfo(&mut query) }.is_ok().then_some(data)
    }

    fn statistics(
        &self,
        kind: D3DKMT_QUERYSTATISTICS_TYPE,
        which: D3DKMT_QUERYSTATISTICS_0,
    ) -> Option<D3DKMT_QUERYSTATISTICS_RESULT> {
        let mut query = D3DKMT_QUERYSTATISTICS {
            Type: kind,
            AdapterLuid: self.0.AdapterLuid,
            Anonymous: which,
            ..Default::default()
        };
        // SAFETY: Windows writes the result into the structure, so the pointer comes from a
        // mutable one although the function is declared with a constant one.
        unsafe { D3DKMTQueryStatistics(&raw mut query) }.is_ok().then_some(query.QueryResult)
    }
}

/// None for software adapters and when the card does not answer.
pub fn read(device: &str) -> Option<Info> {
    const SOFTWARE_DEVICE: u32 = 1 << 2;
    const HYBRID_INTEGRATED: u32 = 1 << 5;

    let adapter = Adapter::open(device)?;
    // SAFETY: every field of the union is a view of the same 32 bits.
    let kind = unsafe { adapter.info(KMTQAITYPE_ADAPTERTYPE, D3DKMT_ADAPTERTYPE::default())?.Anonymous.Value };
    if kind & SOFTWARE_DEVICE != 0 {
        return None;
    }

    // SAFETY (here and below): Windows fills the field that belongs to the kind of query, and
    // all of them are plain numbers.
    let counts = unsafe { adapter.statistics(D3DKMT_QUERYSTATISTICS_ADAPTER, Default::default())?.AdapterInformation };
    let read_at = Instant::now();
    let mut nodes = Vec::new();
    for id in 0..counts.NodeCount {
        let ask = D3DKMT_NODEMETADATA { NodeOrdinalAndAdapterIndex: id, ..Default::default() };
        let meta = adapter.info(KMTQAITYPE_NODEMETADATA, ask)?;
        let ask = D3DKMT_QUERYSTATISTICS_0 { QueryNode: D3DKMT_QUERYSTATISTICS_QUERY_NODE { NodeId: id } };
        let node = unsafe { adapter.statistics(D3DKMT_QUERYSTATISTICS_NODE, ask)?.NodeInformation };
        nodes.push(Node { name: engine_name(&meta.NodeData), running_time: node.GlobalInformation.RunningTime });
    }

    let limits = adapter.info(KMTQAITYPE_GETSEGMENTSIZE, D3DKMT_SEGMENTSIZEINFO::default())?;
    let (mut shared_used, mut dedicated_used) = (0, 0);
    for id in 0..counts.NbSegments {
        let ask = D3DKMT_QUERYSTATISTICS_0 { QuerySegment: D3DKMT_QUERYSTATISTICS_QUERY_SEGMENT { SegmentId: id } };
        let segment = unsafe { adapter.statistics(D3DKMT_QUERYSTATISTICS_SEGMENT, ask)?.SegmentInformation };
        *(if segment.Aperture == 1 { &mut shared_used } else { &mut dedicated_used }) += segment.BytesResident;
    }

    Some(Info {
        shared_limit: limits.SharedSystemMemorySize,
        dedicated_limit: limits.DedicatedSystemMemorySize,
        video_memory_limit: limits.DedicatedVideoMemorySize,
        shared_used,
        dedicated_used,
        nodes,
        integrated: kind & HYBRID_INTEGRATED != 0,
        read_at,
    })
}

fn engine_name(node: &DXGK_NODEMETADATA) -> String {
    let name = match node.EngineType {
        DXGK_ENGINE_TYPE_OTHER => {
            let name = node.FriendlyName; // Copied, because the structure is packed.
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            return other_engine_name(&String::from_utf16_lossy(&name[..end]));
        }
        DXGK_ENGINE_TYPE_3D => "3D",
        DXGK_ENGINE_TYPE_VIDEO_DECODE => "Video Decode",
        DXGK_ENGINE_TYPE_VIDEO_ENCODE => "Video Encode",
        DXGK_ENGINE_TYPE_VIDEO_PROCESSING => "Video Processing",
        DXGK_ENGINE_TYPE_SCENE_ASSEMBLY => "Scene Assembly",
        DXGK_ENGINE_TYPE_COPY => "Copy",
        DXGK_ENGINE_TYPE_OVERLAY => "Overlay",
        DXGK_ENGINE_TYPE_CRYPTO => "Crypto",
        _ => "Unknown",
    };
    format!("D3D {name}")
}

fn other_engine_name(name: &str) -> String {
    if name.is_empty() {
        "D3D Other".into()
    } else if name.starts_with("JPEG_Decode_") {
        format!("D3D {}", name.replace("JPEG_Decode_", "JPEG Decode "))
    } else if name.starts_with("OFA_") {
        format!("D3D {}", name.replace("OFA_", "Optical Flow Accelerator "))
    } else {
        format!("D3D {name}")
    }
}

/// The load sensors of a card's engines.
pub struct Engines {
    keys: Vec<Key>,
    last: Vec<i64>,
    last_read: Instant,
}

impl Engines {
    /// Numbers the sensors from `index` on, in the order of their names.
    pub fn new(sensors: &mut SensorList, index: usize, info: &Info) -> Self {
        let mut order: Vec<usize> = (0..info.nodes.len()).collect();
        order.sort_by(|&a, &b| names::compare(&info.nodes[a].name, &info.nodes[b].name));
        let mut keys: Vec<_> = order
            .iter()
            .enumerate()
            .map(|(place, &node)| (node, sensors.add(&info.nodes[node].name, index + place, Kind::Load)))
            .collect();
        keys.sort_by_key(|&(node, _)| node);
        Self {
            keys: keys.into_iter().map(|(_, key)| key).collect(),
            last: info.nodes.iter().map(|n| n.running_time).collect(),
            last_read: info.read_at,
        }
    }

    pub fn update(&mut self, sensors: &mut SensorList, info: &Info) {
        if info.nodes.len() != self.keys.len() {
            // A new driver with other engines: these sensors no longer exist.
            self.keys.iter().for_each(|&key| sensors.clear(key));
            return;
        }
        let elapsed = (info.read_at - self.last_read).as_nanos() as f32 / 100.0;
        for (i, node) in info.nodes.iter().enumerate() {
            sensors.set(self.keys[i], 100.0 * (node.running_time - self.last[i]) as f32 / elapsed);
            self.last[i] = node.running_time;
        }
        self.last_read = info.read_at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interface_name_holds_the_instance_path() {
        assert_eq!(
            instance_path(
                r"\\?\PCI#VEN_1002&DEV_731F&REV_C4#6&e539058&0&00000019#{1ca05180-a699-450a-9a0c-de4fbe3ddd89}"
            ),
            r"PCI\VEN_1002&DEV_731F&REV_C4\6&e539058&0&00000019"
        );
        assert_eq!(instance_path(r"\\?\ROOT#BasicRender#0000#{1ca05180}"), r"ROOT\BasicRender\0000");
    }

    #[test]
    fn engines_get_readable_names() {
        assert_eq!(other_engine_name("JPEG_Decode_0"), "D3D JPEG Decode 0");
        assert_eq!(other_engine_name("OFA_0"), "D3D Optical Flow Accelerator 0");
        assert_eq!(other_engine_name(""), "D3D Other");
        assert_eq!(other_engine_name("Compute_0"), "D3D Compute_0");
    }
}
