// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Devices that are asked through their driver.

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{GUID, HSTRING, PCWSTR};

/// Interface names of the devices of one class that are present, such as
/// `\\?\PCI#VEN_1002&DEV_731F&SUBSYS_57051682&REV_C4#6&e539058&0&00000019#{1ca05180-...}`.
pub fn interfaces(class: &GUID) -> Vec<String> {
    let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    let mut size = 0;
    // SAFETY: the buffer has the size that Windows asked for.
    let list = unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut size, class, PCWSTR::null(), present) != CR_SUCCESS {
            return Vec::new();
        }
        let mut list = vec![0u16; size as usize];
        if CM_Get_Device_Interface_ListW(class, PCWSTR::null(), &mut list, present) != CR_SUCCESS {
            return Vec::new();
        }
        list
    };
    list.split(|&c| c == 0).filter(|name| !name.is_empty()).map(String::from_utf16_lossy).collect()
}

pub struct Device(HANDLE);

impl Device {
    /// `access` 0 is enough for many questions, and any user may ask them.
    pub fn open(path: &str, access: u32) -> Option<Self> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        // SAFETY: the path lives until after the call; the handle is closed by Drop.
        unsafe { CreateFileW(&HSTRING::from(path), access, share, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None) }
            .ok()
            .map(Self)
    }

    /// Sends one structure and gets another one back. Both have to be plain numbers, and the
    /// ones that belong to `code`. The answer may be shorter; the rest is then zero.
    pub fn ask<Q, A: Copy>(&self, code: u32, question: &Q) -> Option<A> {
        // SAFETY: plain numbers may be zero.
        let mut answer: A = unsafe { std::mem::zeroed() };
        let mut returned = 0;
        // SAFETY: the pointers and sizes describe the two structures, which outlive the call.
        unsafe {
            DeviceIoControl(
                self.0,
                code,
                Some((&raw const *question).cast()),
                size_of::<Q>() as u32,
                Some((&raw mut answer).cast()),
                size_of::<A>() as u32,
                Some(&mut returned),
                None,
            )
        }
        .ok()?;
        Some(answer)
    }

    /// Like [`ask`](Self::ask), for structures with data behind them. Returns how many bytes
    /// of the answer were filled in.
    pub fn exchange(&self, code: u32, question: &[u8], answer: &mut [u8]) -> Option<usize> {
        let mut returned = 0;
        // SAFETY: the pointers and sizes describe the two buffers, which outlive the call.
        unsafe {
            DeviceIoControl(
                self.0,
                code,
                Some(question.as_ptr().cast()),
                question.len() as u32,
                Some(answer.as_mut_ptr().cast()),
                answer.len() as u32,
                Some(&mut returned),
                None,
            )
        }
        .ok()?;
        Some(returned as usize)
    }

    /// Reads the first bytes of a disk, which wakes it up.
    pub fn wake_up(&self) {
        // The largest sector size there is: disks only read whole sectors.
        let mut sector = [0; 4096];
        // SAFETY: the buffer outlives the call.
        unsafe { _ = ReadFile(self.0, Some(&mut sector), None, None) };
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: owned by this value.
        unsafe { _ = CloseHandle(self.0) };
    }
}
