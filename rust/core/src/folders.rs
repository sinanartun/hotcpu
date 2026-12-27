//! The user's folders.

use std::path::PathBuf;

/// Followed by a folder: everything is kept there, and HotCPU can run next to the installed one.
pub const TRIAL: &str = "--trial";

/// For starting HotCPU again with the same files: nothing, or `TRIAL` with its folder.
pub fn trial_arguments() -> String {
    let args: Vec<String> = std::env::args().collect();
    let folder = args.iter().position(|a| a == TRIAL).and_then(|i| args.get(i + 1));
    folder.map(|folder| format!(" {TRIAL} \"{folder}\"")).unwrap_or_default()
}

/// HotCPU's folder for the settings, `%APPDATA%\HotCPU`.
pub fn settings() -> PathBuf {
    known::roaming().join("HotCPU")
}

/// HotCPU's folder for logs, `%LOCALAPPDATA%\HotCPU`.
pub fn local() -> PathBuf {
    known::local().join("HotCPU")
}

pub use known::{documents, program_files, windows as windows_folder};

#[cfg(windows)]
mod known {
    use super::PathBuf;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::*;
    use windows::core::GUID;

    /// Empty when the user has no such folder, as in .NET.
    fn folder(id: GUID) -> PathBuf {
        // SAFETY: the text belongs to us and is freed after the copy.
        unsafe {
            let Ok(path) = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) else { return PathBuf::new() };
            let copy = path.to_string().unwrap_or_default();
            CoTaskMemFree(Some(path.0.cast()));
            copy.into()
        }
    }

    pub fn roaming() -> PathBuf {
        folder(FOLDERID_RoamingAppData)
    }
    pub fn local() -> PathBuf {
        folder(FOLDERID_LocalAppData)
    }
    pub fn documents() -> PathBuf {
        folder(FOLDERID_Documents)
    }
    pub fn program_files() -> PathBuf {
        folder(FOLDERID_ProgramFiles)
    }
    pub fn windows() -> PathBuf {
        folder(FOLDERID_Windows)
    }
}

/// For the tests that run on Linux.
#[cfg(not(windows))]
mod known {
    use super::PathBuf;

    fn home(name: &str) -> PathBuf {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(name)
    }

    pub fn roaming() -> PathBuf {
        home(".config")
    }
    pub fn local() -> PathBuf {
        home(".local/share")
    }
    pub fn documents() -> PathBuf {
        home("Documents")
    }
    pub fn program_files() -> PathBuf {
        PathBuf::new()
    }
    pub fn windows() -> PathBuf {
        PathBuf::new()
    }
}
