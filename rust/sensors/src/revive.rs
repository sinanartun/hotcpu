// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Starts HotCPU again after it crashed, for example because Windows ran out of memory. This process
//! notices the end of HotCPU anyway, has the same rights, and keeps running when HotCPU crashes.

use std::time::Duration;

/// A program that crashes right after its start would only do it again.
const MIN_RUN: Duration = Duration::from_secs(60);

/// Whether HotCPU ended by itself with this code. The user or Windows can also end it: 0 is the usual
/// end, 1 the Task Manager, and the others come when the user signs out.
fn is_crash(code: u32, ran: Duration) -> bool {
    const SIGN_OUT: [u32; 3] = [0x4001_0004, 0xC000_013A, 0xC000_026B];
    code > 1 && !SIGN_OUT.contains(&code) && ran >= MIN_RUN
}

#[cfg(windows)]
pub use watch::HotCpu;

#[cfg(windows)]
mod watch {
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::*;
    use windows::core::PWSTR;

    use super::is_crash;

    /// Time for Windows to get memory back, before each attempt.
    const PAUSE: Duration = Duration::from_secs(10);
    const ATTEMPTS: usize = 6;

    pub struct HotCpu {
        process: HANDLE,
        program: PathBuf,
        /// To start it again with.
        arguments: String,
    }

    // SAFETY: the handle of a process can be used on every thread.
    unsafe impl Send for HotCpu {}

    impl HotCpu {
        /// Opened while HotCPU runs: later its id could belong to another program.
        pub fn open(id: u32, arguments: String) -> Option<Self> {
            // SAFETY: the buffer is as long as said; the handle is closed on drop.
            unsafe {
                let access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
                let process = OpenProcess(access, false, id).ok()?;
                let mut this = Self { process, program: PathBuf::new(), arguments };
                let mut path = vec![0; 32_768];
                let mut length = path.len() as u32;
                QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length).ok()?;
                this.program = String::from_utf16_lossy(&path[..length as usize]).into();
                Some(this)
            }
        }

        /// Called when HotCPU closed the connection. Returns at once unless it crashed.
        pub fn revive_after_crash(&self) {
            let Some(code) = self.crash_code() else { return };
            for _ in 0..ATTEMPTS {
                std::thread::sleep(PAUSE);
                let mut command = Command::new(&self.program);
                command.args(["--after-crash", &format!("0x{code:08X}")]).raw_arg(&self.arguments);
                command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                if command.spawn().is_ok_and(|mut new| stays(&mut new)) {
                    return;
                }
            }
        }

        /// Nothing when HotCPU still runs, as after it asked for new sensor processes.
        fn crash_code(&self) -> Option<u32> {
            // SAFETY: the process is open, and everything is written to variables of ours.
            unsafe {
                if WaitForSingleObject(self.process, 2000) != WAIT_OBJECT_0 {
                    return None;
                }
                let mut code = 0;
                GetExitCodeProcess(self.process, &mut code).ok()?;
                let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
                GetProcessTimes(self.process, &mut start, &mut end, &mut kernel, &mut user).ok()?;
                let ticks = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
                let ran = Duration::from_nanos(ticks(end).saturating_sub(ticks(start)).saturating_mul(100));
                is_crash(code, ran).then_some(code)
            }
        }
    }

    impl Drop for HotCpu {
        fn drop(&mut self) {
            // SAFETY: opened by `open`.
            let _ = unsafe { CloseHandle(self.process) };
        }
    }

    /// Whether the new copy got over its start. One that finds another copy ends without an error.
    fn stays(new: &mut Child) -> bool {
        for _ in 0..20 {
            std::thread::sleep(Duration::from_secs(1));
            if let Ok(Some(status)) = new.try_wait() {
                return status.success();
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_crash_starts_hotcpu_again() {
        let hour = Duration::from_secs(3600);
        assert!(is_crash(0xC000_0409, hour));
        assert!(is_crash(0xC000_0005, hour));
        assert!(is_crash(0xE000_0008, hour));
        // Exit in the menu, the Task Manager, signing out.
        assert!(!is_crash(0, hour) && !is_crash(1, hour) && !is_crash(0x4001_0004, hour));
        assert!(!is_crash(0xC000_0409, Duration::from_secs(5)));
    }
}
