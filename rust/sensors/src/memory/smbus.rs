// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from RAMSPDToolkit 1.4.2 (I2CSMBus/SMBusPawnIO.cs), Copyright (c) 2025 Florian K.

//! The bus on the motherboard that the memory modules' SPD chips are on, through PawnIO.

use std::time::Duration;

use windows::core::Result;

use crate::lock::{Guard, Lock};
use crate::pawnio::Module;

const I801: &[u8] = include_bytes!("../../modules/SmbusI801.bin");
const PIIX4: &[u8] = include_bytes!("../../modules/SmbusPIIX4.bin");
const NCT6793: &[u8] = include_bytes!("../../modules/SmbusNCT6793.bin");

const WRITE: u64 = 0;
const READ: u64 = 1;

/// The kinds of transfer, with Linux's numbers.
const QUICK: u64 = 0;
const BYTE_DATA: u64 = 2;
const WORD_DATA: u64 = 3;
const PROCESS_CALL: u64 = 4;

pub struct Bus {
    module: Module,
    lock: Lock,
    /// Intel boards can forbid writes to the SPD chips. Then a page is selected with a process
    /// call, which counts as a read.
    pub write_protected: bool,
}

impl Bus {
    /// Each module only loads on a computer that has its bus.
    pub fn find() -> Vec<Self> {
        let (smbus, pci) = (Lock::smbus(), Lock::pci());
        let (Some(_smbus), Some(_pci)) = (smbus.wait(1000), pci.wait(1000)) else { return Vec::new() };
        let bus = |module, write_protected| Self { module, lock: Lock::smbus(), write_protected };

        if let Ok(module) = Module::load(I801) {
            let mut protected = [0];
            _ = module.run("ioctl_write_protection", &[0], &mut protected);
            return vec![bus(module, protected[0] == 1)];
        }
        if let Ok(first) = Module::load(PIIX4) {
            // AMD boards have two, and a loaded module remembers which one it is for.
            let modules = [Some(first), Module::load(PIIX4).ok()];
            let select = |(port, module): (u64, Option<Module>)| {
                let module = module?;
                module.run("ioctl_piix4_port_sel", &[port], &mut [0]).ok()?;
                Some(bus(module, false))
            };
            return (0..).zip(modules).filter_map(select).collect();
        }
        Module::load(NCT6793).map(|module| bus(module, false)).into_iter().collect()
    }

    /// Keeps other monitoring programs off the bus, so that they do not change the page of a
    /// chip between two transfers. None when one of them keeps it for too long.
    pub fn reserve(&self) -> Option<Guard> {
        self.lock.wait(1000)
    }

    fn transfer(
        &self,
        address: u8,
        direction: u64,
        command: u8,
        kind: u64,
        data: u16,
        output: &mut [u64],
    ) -> Result<()> {
        let input = [address.into(), direction, command.into(), kind, data.into(), 0, 0, 0, 0];
        self.module.run("ioctl_smbus_xfer", &input, output)
    }

    /// Whether a device answers at that address.
    pub fn answers(&self, address: u8) -> bool {
        retry(5, || self.transfer(address, WRITE, 0, QUICK, 0, &mut [0; 5])).is_ok()
    }

    pub fn write(&self, address: u8, command: u8, value: u8) -> Result<()> {
        self.transfer(address, WRITE, command, BYTE_DATA, value.into(), &mut [0])
    }

    pub fn process_call(&self, address: u8, command: u8, value: u8) -> Result<()> {
        self.transfer(address, READ, command, PROCESS_CALL, value.into(), &mut [0; 2])
    }

    pub fn byte(&self, address: u8, command: u8, retries: u32) -> Result<u8> {
        let mut output = [0];
        retry(retries, || self.transfer(address, READ, command, BYTE_DATA, 0, &mut output))?;
        Ok(output[0] as u8)
    }

    /// The first byte is the lower one.
    pub fn word(&self, address: u8, command: u8, retries: u32) -> Result<u16> {
        let mut output = [0; 2];
        retry(retries, || self.transfer(address, READ, command, WORD_DATA, 0, &mut output))?;
        Ok(output[0] as u16)
    }
}

/// The bus may be busy for a moment.
fn retry(times: u32, mut transfer: impl FnMut() -> Result<()>) -> Result<()> {
    let mut result = transfer();
    for _ in 0..times {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
        result = transfer();
    }
    result
}
