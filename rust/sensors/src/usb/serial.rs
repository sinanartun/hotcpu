// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Controller/Heatmaster/HeatmasterGroup.cs).

//! Serial ports, for the Heatmaster.

use windows::Win32::Devices::Communication::{
    COMMTIMEOUTS, DCB, GetCommState, NOPARITY, ONESTOPBIT, SetCommState, SetCommTimeouts,
};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, GENERIC_READ, GENERIC_WRITE, HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{HSTRING, PWSTR, w};

use super::heatmaster::{NotOpen, Serial};

/// The ports of all devices with the USB chip of the Heatmaster, connected or not.
pub fn ports() -> Vec<String> {
    let mut ports = Vec::new();
    for interface in ["", "&MI_00"] {
        let path = format!(r"SYSTEM\CurrentControlSet\Enum\USB\VID_10C4&PID_EA60{interface}");
        for name in port_names(&path) {
            if !ports.contains(&name) {
                ports.push(name);
            }
        }
    }
    ports
}

fn port_names(path: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut key = HKEY::default();
    // SAFETY: all buffers live longer than the calls and carry their sizes. The key is closed.
    unsafe {
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(path), None, KEY_READ, &mut key).is_err() {
            return names;
        }
        for index in 0.. {
            let mut device = [0u16; 256];
            let mut length = device.len() as u32;
            let text = PWSTR(device.as_mut_ptr());
            if RegEnumKeyExW(key, index, Some(text), &mut length, None, None, None, None).is_err() {
                break;
            }
            let parameters = String::from_utf16_lossy(&device[..length as usize]) + r"\Device Parameters";
            let mut name = [0u16; 64];
            let mut size = size_of_val(&name) as u32;
            let read = RegGetValueW(
                key,
                &HSTRING::from(parameters),
                w!("PortName"),
                RRF_RT_REG_SZ,
                None,
                Some(name.as_mut_ptr().cast()),
                Some(&mut size),
            );
            if read.is_ok() {
                let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                names.push(String::from_utf16_lossy(&name[..end]));
            }
        }
        _ = RegCloseKey(key);
    }
    names
}

pub struct Port(HANDLE);

impl Port {
    pub fn open(name: &str) -> Result<Self, NotOpen> {
        let path = HSTRING::from(format!(r"\\.\{name}"));
        let access = (GENERIC_READ | GENERIC_WRITE).0;
        // SAFETY: the path lives until after the call; the handle is closed by Drop.
        let port =
            unsafe { CreateFileW(&path, access, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None) };
        let port = Self(port.map_err(|e| {
            let in_use = [ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION].map(|code| code.to_hresult());
            if in_use.contains(&e.code()) { NotOpen::InUse } else { NotOpen::Unusable }
        })?);
        port.prepare().ok_or(NotOpen::Unusable)?;
        Ok(port)
    }

    fn prepare(&self) -> Option<()> {
        let mut settings = DCB { DCBlength: size_of::<DCB>() as u32, ..Default::default() };
        // Reading returns at once with what is there. Writing gives up after half a second.
        let times =
            COMMTIMEOUTS { ReadIntervalTimeout: u32::MAX, WriteTotalTimeoutConstant: 500, ..Default::default() };
        // SAFETY: the structures outlive the calls.
        unsafe {
            GetCommState(self.0, &mut settings).ok()?;
            settings.BaudRate = 38_400;
            settings.ByteSize = 8;
            settings.Parity = NOPARITY;
            settings.StopBits = ONESTOPBIT;
            // Binary, without any handshake: some boards with this chip restart with the control lines.
            settings._bitfield = 1;
            SetCommState(self.0, &settings).ok()?;
            SetCommTimeouts(self.0, &times).ok()?;
        }
        Some(())
    }
}

impl Serial for Port {
    fn read(&self) -> Option<u8> {
        let mut byte = [0];
        let mut length = 0;
        // SAFETY: the buffer outlives the call, which does not overlap with others.
        unsafe { ReadFile(self.0, Some(&mut byte), Some(&mut length), None) }.ok()?;
        (length == 1).then_some(byte[0])
    }

    fn write(&self, data: &[u8]) -> Option<()> {
        let mut length = 0;
        // SAFETY: as in read.
        unsafe { WriteFile(self.0, Some(data), Some(&mut length), None) }.ok()?;
        (length as usize == data.len()).then_some(())
    }
}

impl Drop for Port {
    fn drop(&mut self) {
        // SAFETY: owned by this value.
        unsafe { _ = CloseHandle(self.0) };
    }
}
