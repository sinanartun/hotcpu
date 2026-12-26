// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (PawnIo/PawnIo.cs).

//! Talks to the PawnIO driver, which the user installs separately. It only runs modules that
//! PawnIO's author has signed; the ones used here are in `modules/`.

use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{Result, w};

const DEVICE_TYPE: u32 = 41394 << 16;
const LOAD_BINARY: u32 = DEVICE_TYPE | (0x821 << 2);
const EXECUTE: u32 = DEVICE_TYPE | (0x841 << 2);
const NAME_LENGTH: usize = 32;
const GENERIC_READ_WRITE: u32 = 0xC000_0000;

pub struct Module(HANDLE);

impl Module {
    /// Opens the driver and loads a signed module into it. Access denied means that HotCPU
    /// has to run as Administrator.
    pub fn load(module: &[u8]) -> Result<Self> {
        // SAFETY: plain calls with valid buffers; the handle is closed by Drop, also on failure.
        unsafe {
            let handle = CreateFileW(
                w!(r"\\?\GLOBALROOT\Device\PawnIO"),
                GENERIC_READ_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )?;
            let opened = Self(handle);
            DeviceIoControl(
                handle,
                LOAD_BINARY,
                Some(module.as_ptr().cast()),
                module.len() as u32,
                None,
                0,
                None,
                None,
            )?;
            Ok(opened)
        }
    }

    /// Runs a function of the module that takes one number and returns one.
    fn call(&self, function: &str, input: u64) -> Result<u64> {
        let mut request = [0u8; NAME_LENGTH + 8];
        request[..function.len()].copy_from_slice(function.as_bytes());
        request[NAME_LENGTH..].copy_from_slice(&input.to_le_bytes());
        let mut output = 0u64;
        let mut read = 0u32;
        // SAFETY: both buffers outlive the call and their sizes are the ones passed.
        unsafe {
            DeviceIoControl(
                self.0,
                EXECUTE,
                Some(request.as_ptr().cast::<c_void>()),
                request.len() as u32,
                Some((&raw mut output).cast()),
                8,
                Some(&mut read),
                None,
            )?;
        }
        Ok(output)
    }

    pub fn msr(&self, register: u32) -> Result<u64> {
        self.call("ioctl_read_msr", register.into())
    }

    /// System management network register of a Ryzen. Hold the PCI lock while calling this.
    pub fn smn(&self, address: u32) -> Result<u32> {
        self.call("ioctl_read_smn", address.into()).map(|v| v as u32)
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value.
        unsafe { _ = CloseHandle(self.0) };
    }
}
