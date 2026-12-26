//! Shows whether the settings that the C# version saved are still there after the package was
//! updated to a Rust program.

use std::path::PathBuf;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::core::{PWSTR, Result};

/// Not HotCPU's own folder, so the trial never touches real settings.
const FOLDER: &str = "HotCPU.RustTrial";

pub fn check() -> Result<bool> {
    let settings = folder("APPDATA").join("settings.json");
    let (found, error) = match std::fs::read_to_string(&settings) {
        Ok(text) => match serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) {
            Ok(json) => (json, None),
            Err(e) => (serde_json::Value::Null, Some(e.to_string())),
        },
        Err(e) => (serde_json::Value::Null, Some(e.to_string())),
    };
    let report = serde_json::json!({ "package": package_name(), "error": error, "settings": found });

    // A packaged program has no console, so the script reads this file.
    let target = folder("LOCALAPPDATA");
    std::fs::create_dir_all(&target)?;
    std::fs::write(target.join("result.json"), serde_json::to_string_pretty(&report).expect("plain data"))?;
    Ok(error.is_none())
}

fn folder(variable: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(variable).unwrap_or_default()).join(FOLDER)
}

fn package_name() -> Option<String> {
    let mut buffer = [0u16; 256];
    let mut length = buffer.len() as u32;
    // SAFETY: the buffer is as long as stated.
    let result = unsafe { GetCurrentPackageFullName(&mut length, Some(PWSTR(buffer.as_mut_ptr()))) };
    (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..length as usize - 1]))
}
