// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The sensor process. Same protocol as HotCPU's GPU worker: every line on stdin is answered
//! with one line of JSON on stdout, and the process ends when stdin closes.

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use std::io::{BufRead, Write};

    use hotcpu_sensors::cpu::Cpu;
    use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};

    // HotCPU starts this process again after a crash, so Windows must not show a dialog.
    // SAFETY: only changes a flag of this process.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };

    let mut cpu = match Cpu::open() {
        Ok(cpu) => cpu,
        Err(e) => {
            eprintln!("PawnIO: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let mut stdout = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        if line.is_err() {
            break;
        }
        let mut hardware = [cpu.read()];
        // JSON has no NaN or infinity, and they mean "no value".
        hardware.iter_mut().for_each(|h| h.sensors.retain(|s| s.value.is_finite()));
        let json = serde_json::to_string(&hardware).expect("plain data");
        if writeln!(stdout, "{json}").and_then(|()| stdout.flush()).is_err() {
            break;
        }
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The sensors can only be read on Windows.");
}
