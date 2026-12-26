//! What Windows knows about PawnIO and about the rights of HotCPU.

use windows::Win32::Foundation::{ERROR_SUCCESS, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION_TYPE, TokenElevationType, TokenElevationTypeLimited,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::IsUserAnAdmin;
use windows::core::{Owned, PCWSTR, w};

use super::DriverState;
use crate::folders;

pub fn state() -> DriverState {
    DriverState::classify(is_installed(), has_service() || has_file(), open_error())
}

/// Whether PawnIO is in the list of installed programs. A service alone does not count: it can be a
/// leftover, and then installing has to be offered.
pub(super) fn is_installed() -> bool {
    [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY].into_iter().any(|view| {
        let mut version = [0u16; 64];
        let mut bytes = size_of_val(&version) as u32;
        // SAFETY: the buffer is as long as said.
        let result = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO"),
                w!("DisplayVersion"),
                RRF_RT_REG_SZ | view,
                None,
                Some(version.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        let text = String::from_utf16_lossy(&version);
        result == ERROR_SUCCESS && !text.trim_matches('\0').trim().is_empty()
    })
}

fn has_service() -> bool {
    let mut key = HKEY::default();
    let path: PCWSTR = w!(r"SYSTEM\CurrentControlSet\Services\PawnIO");
    // SAFETY: an opened key is closed.
    unsafe {
        let result = RegOpenKeyExW(HKEY_LOCAL_MACHINE, path, None, KEY_READ, &mut key);
        if result == ERROR_SUCCESS {
            let _ = RegCloseKey(key);
        }
        result == ERROR_SUCCESS
    }
}

fn has_file() -> bool {
    folders::program_files().join("PawnIO").join("PawnIO.sys").exists()
}

/// 0 when HotCPU can use the driver.
fn open_error() -> u32 {
    let access = (GENERIC_READ | GENERIC_WRITE).0;
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    // SAFETY: the handle is closed right away.
    unsafe {
        match CreateFileW(w!(r"\\.\PawnIO"), access, share, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None) {
            Ok(handle) => {
                drop(Owned::new(handle));
                0
            }
            Err(e) => e.code().0 as u32 & 0xFFFF,
        }
    }
}

/// Whether HotCPU runs with Administrator rights now.
pub fn is_administrator() -> bool {
    // SAFETY: the call has no conditions.
    unsafe { IsUserAnAdmin() }.as_bool()
}

/// Whether an approval in Windows would run HotCPU as another user: the account is not an
/// administrator, so Windows asks for the password of one that is.
pub fn needs_other_account() -> bool {
    /// Stands for the token of this process, and need not be closed.
    const THIS_PROCESS: HANDLE = HANDLE(-4isize as *mut _);
    let mut kind = TOKEN_ELEVATION_TYPE::default();
    let mut length = 0;
    // SAFETY: the result has the size that is given.
    let result = unsafe {
        GetTokenInformation(
            THIS_PROCESS,
            TokenElevationType,
            Some((&raw mut kind).cast()),
            size_of_val(&kind) as u32,
            &mut length,
        )
    };
    // "Limited": an administrator without the rights switched on.
    !is_administrator() && result.is_ok() && kind != TokenElevationTypeLimited
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows what this PC says, to hold against `HotCPU.RustCompare windows`.
    #[test]
    #[ignore = "shows the state of this computer"]
    fn state_of_this_computer() {
        println!("driver {:?}", state());
        println!("administrator {} other account {}", is_administrator(), needs_other_account());
        println!("region {}", crate::settings::region());
        println!("startup {}", crate::startup::is_enabled());
        println!("log path {}", crate::settings::Settings::default().log_path);
        println!("local folder {}", folders::local().display());
        println!("settings folder {}", folders::settings().display());
    }
}
