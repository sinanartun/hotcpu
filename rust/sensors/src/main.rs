// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The sensor process. Same protocol as HotCPU's GPU worker: every line on stdin is answered
//! with one line of JSON on stdout, and the process ends when stdin closes.
//!
//! `hotcpu-sensors cpu` needs PawnIO and Administrator rights, `hotcpu-sensors gpu` neither.

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use std::io::{BufRead, Write};
    use std::process::ExitCode;
    use std::sync::mpsc;
    use std::time::Duration;

    use hotcpu_sensors::{Hardware, cpu::Cpu, gpu::Gpus};
    use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};

    // HotCPU starts this process again after a crash, so Windows must not show a dialog.
    // SAFETY: only changes a flag of this process.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };

    // stdin is read on its own thread, so the end of HotCPU is noticed even while a driver
    // call hangs.
    let (request, requests) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            if line.is_err() || request.send(()).is_err() {
                break;
            }
        }
        drop(request);
        std::thread::sleep(Duration::from_secs(3));
        std::process::exit(0);
    });

    // Opened with the first request, not before: until then nobody waits for an answer.
    if requests.recv().is_err() {
        return ExitCode::SUCCESS;
    }
    let mut read: Box<dyn FnMut() -> Vec<Hardware>> = match std::env::args().nth(1).as_deref() {
        Some("cpu") => match Cpu::open() {
            Ok(mut cpu) => Box::new(move || vec![cpu.read()]),
            Err(e) => {
                eprintln!("PawnIO: {e}");
                return ExitCode::FAILURE;
            }
        },
        Some("gpu") => {
            let mut gpus = Gpus::open();
            Box::new(move || gpus.read())
        }
        _ => {
            eprintln!("hotcpu-sensors cpu | gpu");
            return ExitCode::FAILURE;
        }
    };

    let mut stdout = std::io::stdout().lock();
    loop {
        let mut hardware = read();
        // JSON has no NaN or infinity, and they mean "no value".
        hardware.iter_mut().for_each(|h| h.sensors.retain(|s| s.value.is_finite()));
        let json = serde_json::to_string(&hardware).expect("plain data");
        if writeln!(stdout, "{json}").and_then(|()| stdout.flush()).is_err() || requests.recv().is_err() {
            return ExitCode::SUCCESS;
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The sensors can only be read on Windows.");
}
