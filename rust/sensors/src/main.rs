// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The sensor process. Same protocol as HotCPU's GPU worker: every line on stdin is answered
//! with one line of JSON on stdout, and the process ends when stdin closes.
//!
//! The arguments say what to read, in the order of the answer: `hotcpu-sensors cpu memory`. Before them
//! can stand `--revive` with the id of HotCPU's process and the arguments to start it again with.
//! The motherboard, the processor and the memory modules need PawnIO and Administrator rights, the disks just the
//! latter. Without them, the processor is just its load and there are no disks or motherboard.

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use std::io::{BufRead, Write};
    use std::process::ExitCode;
    use std::sync::mpsc;
    use std::time::Duration;

    use hotcpu_sensors::battery::Batteries;
    use hotcpu_sensors::revive::HotCpu;
    use hotcpu_sensors::usb::{Controllers, PowerSupplies};
    use hotcpu_sensors::{
        Hardware, cpu::Cpus, gpu::Gpus, memory::Memory, motherboard::Motherboard, network::Network, storage::Disks,
    };
    use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};

    // HotCPU starts this process again after a crash, so Windows must not show a dialog.
    // SAFETY: only changes a flag of this process.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };

    let mut parts: Vec<String> = std::env::args().skip(1).collect();
    let mut hotcpu = None;
    if parts.len() >= 3 && parts[0] == "--revive" {
        hotcpu = parts[1].parse().ok().and_then(|id| HotCpu::open(id, parts[2].clone()));
        parts.drain(..3);
    }

    // stdin is read on its own thread, so the end of HotCPU is noticed even while a driver
    // call hangs.
    let (request, requests) = mpsc::channel();
    let (done, is_done) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            if line.is_err() || request.send(()).is_err() {
                break;
            }
        }
        drop(request);
        if let Some(hotcpu) = hotcpu {
            hotcpu.revive_after_crash();
        }
        drop(done);
        std::thread::sleep(Duration::from_secs(3));
        std::process::exit(0);
    });

    // Opened with the first request, not before: until then nobody waits for an answer.
    if requests.recv().is_err() {
        let _ = is_done.recv();
        return ExitCode::SUCCESS;
    }
    let mut readers: Vec<Box<dyn FnMut() -> Vec<Hardware>>> = Vec::new();
    for part in parts {
        readers.push(match part.as_str() {
            "motherboard" => {
                let mut motherboard = Motherboard::open();
                Box::new(move || motherboard.read())
            }
            "cpu" => {
                let mut cpus = Cpus::open();
                Box::new(move || cpus.read())
            }
            "memory" => {
                let mut memory = Memory::open();
                Box::new(move || memory.read())
            }
            "controllers" => {
                let mut controllers = Controllers::open();
                Box::new(move || controllers.read())
            }
            "gpu" => {
                let mut gpus = Gpus::open();
                Box::new(move || gpus.read())
            }
            "storage" => {
                let mut disks = Disks::open();
                Box::new(move || disks.read())
            }
            "network" => {
                let mut network = Network::open();
                Box::new(move || network.read())
            }
            "psu" => {
                let mut supplies = PowerSupplies::open();
                Box::new(move || supplies.read())
            }
            "battery" => {
                let mut batteries = Batteries::open();
                Box::new(move || batteries.read())
            }
            _ => {
                eprintln!(
                    "hotcpu-sensors [motherboard] [cpu] [memory] [gpu] [controllers] [storage] [network] [psu] [battery]"
                );
                return ExitCode::FAILURE;
            }
        });
    }

    let mut stdout = std::io::stdout().lock();
    loop {
        let mut hardware: Vec<Hardware> = readers.iter_mut().flat_map(|read| read()).collect();
        // JSON has no NaN or infinity, and they mean "no value".
        hardware.iter_mut().for_each(|h| h.sensors.retain(|s| s.value.is_finite()));
        let json = serde_json::to_string(&hardware).expect("plain data");
        if writeln!(stdout, "{json}").and_then(|()| stdout.flush()).is_err() || requests.recv().is_err() {
            // The devices are released before the other thread looks after HotCPU.
            drop(readers);
            let _ = is_done.recv();
            return ExitCode::SUCCESS;
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The sensors can only be read on Windows.");
}
