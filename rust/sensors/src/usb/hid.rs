// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! USB devices that Windows opens for every program (HID).

use std::time::Duration;

use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature,
    HidD_GetHidGuid, HidD_GetPreparsedData, HidD_GetSerialNumberString, HidD_SetFeature, HidD_SetNumInputBuffers,
    HidP_GetCaps, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::HSTRING;

use super::Talk;
use crate::device::interfaces;
use crate::sensors::escape;

const TIMEOUT: Duration = Duration::from_secs(3);

/// One that is connected, not opened yet.
pub struct Found {
    pub path: String,
    pub vendor: u16,
    pub product: u16,
}

impl Found {
    pub fn all() -> Vec<Self> {
        // SAFETY: only returns a constant.
        let class = unsafe { HidD_GetHidGuid() };
        // LibreHardwareMonitor gets the same names in lowercase, and they can be in an identifier.
        interfaces(&class).into_iter().filter_map(|path| Self::ask(path.to_ascii_lowercase())).collect()
    }

    fn ask(path: String) -> Option<Self> {
        let handle = Handle::open(&path, 0)?;
        let mut attributes = HIDD_ATTRIBUTES { Size: size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
        // SAFETY: the structure has its size in it and outlives the call.
        let known = unsafe { HidD_GetAttributes(handle.0, &mut attributes) } != 0;
        known.then_some(Self { path, vendor: attributes.VendorID, product: attributes.ProductID })
    }

    /// `/usbhid/0C70/F00E/12345-67890`, with the serial number.
    pub fn id(&self) -> String {
        match self.serial_number() {
            Some(serial) => format!("/usbhid/{:04X}/{:04X}/{}", self.vendor, self.product, escape(&serial)),
            None => format!("/usbhid/{}", escape(&self.path)),
        }
    }

    fn serial_number(&self) -> Option<String> {
        let handle = Handle::open(&self.path, 0)?;
        let mut text = [0u16; 128];
        // SAFETY: the buffer and its size in bytes belong together.
        let known =
            unsafe { HidD_GetSerialNumberString(handle.0, text.as_mut_ptr().cast(), size_of_val(&text) as u32) } != 0;
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        known.then(|| String::from_utf16_lossy(&text[..end]))
    }

    pub fn open(&self) -> Option<Hid> {
        Hid::open(&self.path)
    }
}

pub struct Hid {
    device: Handle,
    event: Handle,
    input: usize,
    output: usize,
}

impl Hid {
    fn open(path: &str) -> Option<Self> {
        let device = Handle::open(path, (GENERIC_READ | GENERIC_WRITE).0)?;
        let mut data = PHIDP_PREPARSED_DATA::default();
        let mut sizes = HIDP_CAPS::default();
        // SAFETY: the data is freed after its only use.
        unsafe {
            _ = HidD_SetNumInputBuffers(device.0, 512);
            if HidD_GetPreparsedData(device.0, &mut data) == 0 {
                return None;
            }
            let result = HidP_GetCaps(data, &mut sizes);
            _ = HidD_FreePreparsedData(data);
            if result != HIDP_STATUS_SUCCESS {
                return None;
            }
        }
        // SAFETY: an event without a name; the handle is closed by Drop.
        let event = Handle(unsafe { CreateEventW(None, true, false, None) }.ok()?);
        Some(Self {
            device,
            event,
            input: sizes.InputReportByteLength.into(),
            output: sizes.OutputReportByteLength.into(),
        })
    }

    /// Waits for what `start` began. `start` must use the buffer until this returns.
    fn finish(&self, start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>) -> Option<usize> {
        let mut operation = OVERLAPPED { hEvent: self.event.0, ..Default::default() };
        let mut length = 0;
        if let Err(error) = start(&mut operation)
            && error.code() != ERROR_IO_PENDING.to_hresult()
        {
            return None;
        }
        // SAFETY: the operation stays in place until Windows is done with it: after a timeout it
        // is cancelled, and GetOverlappedResult waits for the end of that.
        unsafe {
            if WaitForSingleObject(self.event.0, TIMEOUT.as_millis() as u32) != WAIT_OBJECT_0 {
                _ = CancelIoEx(self.device.0, Some(&operation));
            }
            GetOverlappedResult(self.device.0, &operation, &mut length, true).ok()?;
        }
        Some(length as usize)
    }
}

impl Talk for Hid {
    fn read(&self) -> Option<Vec<u8>> {
        if self.input == 0 {
            return None;
        }
        let mut report = vec![0; self.input];
        // SAFETY: finish keeps the report alive until the operation has ended.
        let length =
            self.finish(|operation| unsafe { ReadFile(self.device.0, Some(&mut report), None, Some(operation)) })?;
        report.truncate(length);
        Some(report)
    }

    fn write(&self, report: &[u8]) -> Option<()> {
        if self.output == 0 {
            return None;
        }
        let mut report = report.to_vec();
        report.resize(self.output, 0);
        // SAFETY: finish keeps the report alive until the operation has ended.
        self.finish(|operation| unsafe { WriteFile(self.device.0, Some(&report), None, Some(operation)) }).map(|_| ())
    }

    fn feature(&self, report: &mut [u8]) -> Option<()> {
        // SAFETY: the slice carries its own length.
        let done = unsafe { HidD_GetFeature(self.device.0, report.as_mut_ptr().cast(), report.len() as u32) };
        (done != 0).then_some(())
    }

    fn set_feature(&self, report: &[u8]) -> Option<()> {
        // SAFETY: the slice carries its own length.
        let done = unsafe { HidD_SetFeature(self.device.0, report.as_ptr().cast(), report.len() as u32) };
        (done != 0).then_some(())
    }
}

struct Handle(HANDLE);

impl Handle {
    fn open(path: &str, access: u32) -> Option<Self> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        // SAFETY: the path lives until after the call; the handle is closed by Drop.
        unsafe { CreateFileW(&HSTRING::from(path), access, share, None, OPEN_EXISTING, FILE_FLAG_OVERLAPPED, None) }
            .ok()
            .map(Self)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: owned by this value.
        unsafe { _ = CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::Found;

    /// For a comparison with `HotCPU.RustCompare.exe usb`, which prints LibreHardwareMonitor's.
    #[test]
    #[ignore = "prints what is connected to this computer"]
    fn identifiers_of_this_computer() {
        Found::all().iter().for_each(|device| println!("{}", device.id()));
    }
}
