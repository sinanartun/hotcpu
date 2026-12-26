// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Libraries that come with a graphics driver. They are looked for only where drivers put
//! them, so a file of the same name next to HotCPU is never loaded.

use std::ffi::CStr;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_FLAGS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{HSTRING, PCSTR};

/// Stays loaded until the process ends: the vendor libraries have threads of their own.
#[derive(Clone, Copy)]
pub struct Dll(HMODULE);

impl Dll {
    pub fn system(name: &str) -> Option<Self> {
        Self::load(name, LOAD_LIBRARY_SEARCH_SYSTEM32)
    }

    pub fn at(full_path: &str) -> Option<Self> {
        Self::load(full_path, LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR)
    }

    fn load(name: &str, flags: LOAD_LIBRARY_FLAGS) -> Option<Self> {
        // SAFETY: the name is a valid string for the call.
        unsafe { LoadLibraryExW(&HSTRING::from(name), None, flags) }.ok().map(Self)
    }

    /// # Safety
    /// `F` must be the type of that function, as an `unsafe extern "C" fn`.
    pub unsafe fn function<F: Copy>(self, name: &CStr) -> Option<F> {
        const { assert!(size_of::<F>() == size_of::<usize>()) };
        // SAFETY: the name ends with a zero. A function pointer is as large as F, which the
        // caller promises to be its type.
        unsafe { GetProcAddress(self.0, PCSTR(name.as_ptr().cast())).map(|address| std::mem::transmute_copy(&address)) }
    }
}

/// Text in a fixed-size field, up to its first zero.
pub fn text(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).trim().into()
}
