// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from DiskInfoToolkit 1.1.2 (StorageDetector.cs), Copyright (c) 2025 Florian K.

//! The order in which disks are listed: first those of the storage controllers, one controller
//! after the other, then the rest, such as SATA disks on the chipset.

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Child, CM_Get_Device_IDW, CM_Get_Device_Interface_PropertyW, CM_Get_Sibling, CR_SUCCESS, DIGCF_PRESENT,
    GUID_DEVCLASS_SCSIADAPTER, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiGetClassDevsW,
};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROPTYPE};
use windows::core::{HSTRING, PCWSTR};

/// Long enough for the instance identifier of any device (MAX_DEVICE_ID_LEN is 200).
const ID_LENGTH: usize = 256;

/// Sorts the interface names of disks.
pub fn in_order(interfaces: &[String]) -> Vec<String> {
    let mut rest: Vec<(&String, Option<String>)> = interfaces.iter().map(|path| (path, instance_id(path))).collect();
    let mut sorted = Vec::new();
    for id in below_controllers() {
        let found = rest.iter().position(|(_, disk)| disk.as_ref().is_some_and(|disk| disk.eq_ignore_ascii_case(&id)));
        sorted.extend(found.map(|index| rest.remove(index).0.clone()));
    }
    sorted.extend(rest.into_iter().map(|(path, _)| path.clone()));
    sorted
}

/// The identifier of the device that an interface belongs to.
fn instance_id(interface: &str) -> Option<String> {
    let mut id = [0u16; ID_LENGTH];
    let mut size = size_of_val(&id) as u32;
    let mut kind = DEVPROPTYPE::default();
    // SAFETY: the buffer is as large as `size` says.
    let result = unsafe {
        CM_Get_Device_Interface_PropertyW(
            &HSTRING::from(interface),
            &DEVPKEY_Device_InstanceId,
            &mut kind,
            Some(id.as_mut_ptr().cast()),
            &mut size,
            0,
        )
    };
    (result == CR_SUCCESS).then(|| text(&id))
}

/// The identifiers of everything that hangs on a storage controller.
fn below_controllers() -> Vec<String> {
    let mut found = Vec::new();
    // SAFETY: the list is freed below and not used after that.
    unsafe {
        let class = Some(&GUID_DEVCLASS_SCSIADAPTER as *const _);
        let Ok(controllers) = SetupDiGetClassDevsW(class, PCWSTR::null(), None, DIGCF_PRESENT) else {
            return found;
        };
        let mut controller = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        for index in 0.. {
            if SetupDiEnumDeviceInfo(controllers, index, &mut controller).is_err() {
                break;
            }
            add_children(controller.DevInst, &mut found);
        }
        _ = SetupDiDestroyDeviceInfoList(controllers);
    }
    found
}

fn add_children(parent: u32, found: &mut Vec<String>) {
    let mut child = 0;
    // SAFETY: plain numbers and a buffer whose length is known.
    let mut result = unsafe { CM_Get_Child(&mut child, parent, 0) };
    while result == CR_SUCCESS {
        let mut id = [0u16; ID_LENGTH];
        // SAFETY: as above.
        if unsafe { CM_Get_Device_IDW(child, &mut id, 0) } == CR_SUCCESS {
            found.push(text(&id));
        }
        add_children(child, found);
        let mut next = 0;
        // SAFETY: as above.
        result = unsafe { CM_Get_Sibling(&mut next, child, 0) };
        child = next;
    }
}

fn text(id: &[u16]) -> String {
    String::from_utf16_lossy(id.split(|&c| c == 0).next().unwrap_or_default())
}
