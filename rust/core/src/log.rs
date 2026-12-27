//! HotCPU's own log, `%LOCALAPPDATA%\HotCPU\hotcpu-debug.log`, for finding out what went wrong.
//! Errors also go to [`crate::errors`], which sends them only when the user allowed it.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use crate::errors;
use crate::sensor_log::NEW_LINE;
use crate::time::DateTime;

const MAX_BYTES: u64 = 1 << 20;
/// The user refused the approval that Windows asked for.
pub const CANCELLED: i32 = 1223;

/// An error of any kind, as the log and the error reports need it.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// Such as "io::Error NotFound".
    pub kind: String,
    pub message: String,
    /// The number Windows gives to the error.
    pub code: Option<i32>,
    /// Nothing to fix in HotCPU: no network, a timeout, or an approval that the user refused.
    pub is_expected: bool,
}

impl Problem {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self { kind: kind.into(), message: message.into(), code: None, is_expected: false }
    }

    pub fn expected(kind: &str, message: impl Into<String>) -> Self {
        Self { is_expected: true, ..Self::new(kind, message) }
    }
}

impl From<io::Error> for Problem {
    fn from(e: io::Error) -> Self {
        use io::ErrorKind::*;
        let offline = [TimedOut, ConnectionRefused, ConnectionReset, ConnectionAborted, NotConnected, HostUnreachable];
        Self {
            kind: format!("io::Error {:?}", e.kind()),
            message: e.to_string(),
            code: e.raw_os_error(),
            is_expected: offline.contains(&e.kind()) || (cfg!(windows) && e.raw_os_error() == Some(CANCELLED)),
        }
    }
}

impl From<serde_json::Error> for Problem {
    fn from(e: serde_json::Error) -> Self {
        Self::new("serde_json::Error", e.to_string())
    }
}

#[cfg(windows)]
impl From<windows::core::Error> for Problem {
    fn from(e: windows::core::Error) -> Self {
        // Win32 errors come as 0x8007xxxx. 12001 to 12175 are WinHTTP's: no network, a timeout and so on.
        let code = e.code().0 as u32;
        let win32 = (code >> 16 == 0x8007).then_some(code as i32 & 0xFFFF);
        Self {
            kind: "windows::Error".into(),
            message: Some(e.message()).filter(|text| !text.is_empty()).unwrap_or_else(|| network_message(e.code())),
            code: Some(e.code().0),
            is_expected: win32.is_some_and(|c| c == CANCELLED || (12_001..=12_175).contains(&c)),
        }
    }
}

/// What WinHTTP says about an error of its own, which `message` does not find, or the plain code.
#[cfg(windows)]
fn network_message(code: windows::core::HRESULT) -> String {
    use windows::Win32::System::Diagnostics::Debug::{
        FORMAT_MESSAGE_FROM_HMODULE, FORMAT_MESSAGE_IGNORE_INSERTS, FormatMessageW,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::core::{PWSTR, w};

    let mut text = [0u16; 512];
    // SAFETY: the buffer is as long as said, and the library stays loaded.
    let length = unsafe {
        let library = GetModuleHandleW(w!("winhttp.dll")).ok();
        let flags = FORMAT_MESSAGE_FROM_HMODULE | FORMAT_MESSAGE_IGNORE_INSERTS;
        let number = code.0 as u32 & 0xFFFF;
        library.map_or(0, |library| {
            let source = Some(library.0.cast_const());
            FormatMessageW(flags, source, number, 0, PWSTR(text.as_mut_ptr()), text.len() as u32, None)
        })
    };
    let message = String::from_utf16_lossy(&text[..length as usize]);
    let message = message.trim();
    if message.is_empty() { format!("0x{:08X}", code.0) } else { message.into() }
}

pub fn info(area: &str, message: &str) {
    write("INFO", area, message);
}

pub fn warn(area: &str, message: &str) {
    write("WARN", area, message);
}

/// `message` says what HotCPU was doing.
#[track_caller]
pub fn error(area: &str, message: &str, problem: &Problem) {
    write("ERROR", area, &format!("{message} :: {}: {}", problem.kind, problem.message));
    if let Some(reporter) = errors::reporter() {
        let place = Location::caller();
        reporter.add(area, message, problem, &format!("{}:{}", place.file(), place.line()));
    }
}

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Call once at the start. Before that, and in tests, nothing is written.
pub fn start(path: PathBuf) {
    if let Some(folder) = path.parent() {
        let _ = fs::create_dir_all(folder);
    }
    let _ = PATH.set(path);
}

fn write(level: &str, area: &str, message: &str) {
    if let Some(path) = PATH.get() {
        // Logging must never end the program.
        let _ = append(path, &line(level, area, message));
    }
}

fn line(level: &str, area: &str, message: &str) -> String {
    let now = DateTime::local();
    let thread = std::thread::current();
    let thread = thread.name().unwrap_or("-");
    format!("[{now}.{:03}] [{level:<5}] [{thread}] [{area}] {message}{NEW_LINE}", now.fraction / 10_000)
}

/// Starts a new file at 1 MB and keeps one old one.
fn append(path: &Path, line: &str) -> io::Result<()> {
    static WRITING: Mutex<()> = Mutex::new(());
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    if fs::metadata(path).is_ok_and(|file| file.len() > MAX_BYTES) {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        let _ = fs::rename(path, old);
    }
    OpenOptions::new().append(true).create(true).open(path)?.write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempFolder;

    #[test]
    fn a_full_log_is_put_aside() {
        let folder = TempFolder::new();
        let path = folder.file("hotcpu-debug.log");
        fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        append(&path, &line("WARN", "Tray", "one")).unwrap();
        append(&path, &line("INFO", "Tray", "two")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().next().unwrap().ends_with("[Tray] one") && text.contains("] [WARN ] ["));
        assert_eq!(fs::metadata(folder.file("hotcpu-debug.log.1")).unwrap().len(), MAX_BYTES + 1);
    }

    #[test]
    fn a_missing_network_is_no_error_of_hotcpu() {
        assert!(Problem::from(io::Error::from(io::ErrorKind::TimedOut)).is_expected);
        assert!(!Problem::from(io::Error::from(io::ErrorKind::StorageFull)).is_expected);
    }
}
