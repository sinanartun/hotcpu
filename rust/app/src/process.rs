//! Only one HotCPU at a time, and starting it again with other rights.

use std::time::{Duration, Instant};

use hotcpu_core::driver::setup::Relaunch;
use hotcpu_core::log::{self, Problem};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

/// The new copy waits for the old one to close.
pub const RESTARTED: &str = "--restarted";
/// Followed by a folder: everything is kept there, and HotCPU can run next to the installed one.
pub const TRIAL: &str = "--trial";

/// While it lives, no other HotCPU starts.
pub struct OnlyOne(HANDLE);

impl OnlyOne {
    /// Nothing when another copy still runs after `wait`. When Windows cannot tell, HotCPU starts.
    pub fn claim(name: &str, wait: Duration) -> Option<Self> {
        let end = Instant::now() + wait;
        loop {
            // SAFETY: the name lives for the length of the call.
            match unsafe { CreateMutexW(None, false, &HSTRING::from(name)) } {
                Ok(mutex) => {
                    let left = end.saturating_duration_since(Instant::now()).as_millis() as u32;
                    // A copy that ended without letting go counts as gone.
                    // SAFETY: the mutex was opened above.
                    let answer = unsafe { WaitForSingleObject(mutex, left) };
                    let this = Self(mutex);
                    return (answer != WAIT_TIMEOUT).then_some(this);
                }
                // It belongs to a copy with other rights, for example one that runs as
                // Administrator. It can't be waited on, so look again until it is gone.
                Err(e) if e.code() == E_ACCESSDENIED => {
                    if Instant::now() >= end {
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => {
                    log::error("App", "Looking for another HotCPU failed", &Problem::from(e));
                    return Some(Self(HANDLE::default()));
                }
            }
        }
    }
}

impl Drop for OnlyOne {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: opened by `claim`. Letting go fails when this copy never had it.
            unsafe {
                let _ = ReleaseMutex(self.0);
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Starts HotCPU again with these arguments. With `as_administrator` Windows asks the user first, so
/// this can take long.
pub fn relaunch(arguments: &str, as_administrator: bool) -> Relaunch {
    let started = std::env::current_exe().map_err(Problem::from).and_then(|exe| {
        let (exe, arguments) = (HSTRING::from(exe.as_path()), HSTRING::from(arguments));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: if as_administrator { w!("runas") } else { w!("open") },
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(arguments.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: the texts live for the length of the call.
        unsafe { ShellExecuteExW(&mut info) }.map_err(Problem::from)?;
        Ok(info.hProcess)
    });
    match started {
        Ok(process) if process.is_invalid() => Relaunch::Started,
        Ok(process) => {
            // The new copy now waits for this one to close. If it is already gone, it could not run,
            // for example as another user, and closing this one would leave nothing.
            // SAFETY: the process was opened for us.
            let is_gone = unsafe {
                let answer = WaitForSingleObject(process, 1500);
                let _ = CloseHandle(process);
                answer == WAIT_OBJECT_0
            };
            if is_gone {
                log::error("App", "Starting again failed", &Problem::new("Relaunch", "The new copy closed right away"));
                Relaunch::Failed
            } else {
                Relaunch::Started
            }
        }
        Err(problem) if problem.is_expected => {
            log::info("App", "The approval was refused");
            Relaunch::Refused
        }
        Err(problem) => {
            log::error("App", "Starting again failed", &problem);
            Relaunch::Failed
        }
    }
}

/// Opens a page in the browser, or the Store.
pub fn open(address: &str) {
    let address = HSTRING::from(address);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(address.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the text lives for the length of the call.
    if let Err(e) = unsafe { ShellExecuteExW(&mut info) } {
        log::error("App", "Opening a page failed", &Problem::from(e));
    }
}

/// For starting again with the same files: see `--trial`.
pub fn trial_arguments() -> String {
    let args: Vec<String> = std::env::args().collect();
    let folder = args.iter().position(|a| a == TRIAL).and_then(|i| args.get(i + 1));
    folder.map(|folder| format!(" {TRIAL} \"{folder}\"")).unwrap_or_default()
}
