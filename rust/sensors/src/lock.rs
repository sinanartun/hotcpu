// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Mutexes.cs).

//! Locks that hardware monitoring programs share, so that they do not disturb each other.

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject,
};
use windows::core::{PCWSTR, w};

/// Without a mutex (another program created it and allows nobody else), it counts as free.
pub struct Lock(Option<HANDLE>);

impl Lock {
    pub fn pci() -> Self {
        Self::named(w!(r"Global\Access_PCI"))
    }

    pub fn smbus() -> Self {
        Self::named(w!(r"Global\Access_SMBUS.HTP.Method"))
    }

    /// For the ports that motherboard chips are on.
    pub fn isa() -> Self {
        Self::named(w!(r"Global\Access_ISABUS.HTP.Method"))
    }

    /// For the embedded controller of the motherboard.
    pub fn controller() -> Self {
        Self::named(w!(r"Global\Access_EC"))
    }

    pub fn asrock() -> Self {
        Self::named(w!("ASRockOCMark"))
    }

    pub fn razer() -> Self {
        Self::named(w!(r"Global\RazerReadWriteGuardMutex"))
    }

    pub fn usb() -> Self {
        Self::named(w!(r"Global\Access_USB_Sensors"))
    }

    fn named(name: PCWSTR) -> Self {
        // Everyone may use it, because another monitoring program may run without Administrator rights.
        let mut everyone = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the texts are constants. The descriptor is freed after its only use, and the
        // mutex handle is closed by Drop.
        unsafe {
            let rule = w!("D:(A;;GA;;;WD)");
            _ = ConvertStringSecurityDescriptorToSecurityDescriptorW(rule, SDDL_REVISION_1, &mut everyone, None);
            let security = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: everyone.0,
                ..Default::default()
            };
            let created = CreateMutexW(Some(&security), false, name);
            _ = LocalFree(Some(HLOCAL(everyone.0)));
            Self(created.or_else(|_| OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name)).ok())
        }
    }

    /// None when another program keeps it for longer than that.
    pub fn wait(&self, milliseconds: u32) -> Option<Guard> {
        let Some(mutex) = self.0 else { return Some(Guard(None)) };
        // SAFETY: the handle is valid as long as self.
        let result = unsafe { WaitForSingleObject(mutex, milliseconds) };
        (result == WAIT_OBJECT_0 || result == WAIT_ABANDONED).then_some(Guard(Some(mutex)))
    }
}

impl Lock {
    /// Takes the lock for as long as the result lives.
    pub fn own(self, milliseconds: u32) -> Option<Owned> {
        Some(Owned { _guard: self.wait(milliseconds)?, _lock: self })
    }
}

/// The fields are dropped in this order: first released, then closed.
pub struct Owned {
    _guard: Guard,
    _lock: Lock,
}

impl Drop for Lock {
    fn drop(&mut self) {
        if let Some(mutex) = self.0 {
            // SAFETY: owned by this value.
            unsafe { _ = CloseHandle(mutex) };
        }
    }
}

pub struct Guard(Option<HANDLE>);

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(mutex) = self.0 {
            // SAFETY: this thread got the mutex in Lock::wait.
            unsafe { _ = ReleaseMutex(mutex) };
        }
    }
}
