// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Lpc/LpcPort.cs and PawnIo/LpcIO.cs).

//! The way to a monitoring chip: two ports for its configuration, and the ports of its registers.
//! What cannot be read counts as zero, like in LibreHardwareMonitor.

pub trait Port {
    /// The configuration port: 0x2E for the first chip on a motherboard, 0x4E for the second.
    fn number(&self) -> u16;

    fn read(&self, port: u16) -> u8;
    fn write(&self, port: u16, value: u8);

    fn config(&self, register: u8) -> u8;
    fn config_word(&self, register: u8) -> u16;
    fn set_config(&self, register: u8, value: u8);

    /// Lets the driver find out which ports belong to the chip. It refuses all others.
    fn find_registers(&self);

    fn select(&self, device: u8) {
        self.set_config(0x07, device);
    }

    /// Opens the configuration of a Winbond, Nuvoton or Fintek chip.
    fn enter_winbond(&self) {
        self.write(self.number(), 0x87);
        self.write(self.number(), 0x87);
    }

    fn exit_winbond(&self) {
        self.write(self.number(), 0xAA);
    }

    /// Newer Nuvoton chips can hide their sensor registers.
    fn unlock_nuvoton(&self) {
        const IO_SPACE_LOCK: u8 = 0x28;
        let options = self.config(IO_SPACE_LOCK);
        if options & 0x10 != 0 {
            self.set_config(IO_SPACE_LOCK, options & !0x10);
        }
    }

    fn enter_ite(&self) {
        let last = if self.number() == 0x4E { 0xAA } else { 0x55 };
        for value in [0x87, 0x01, 0x55, last] {
            self.write(self.number(), value);
        }
    }

    fn exit_ite(&self) {
        // The second chip has to stay open.
        if self.number() != 0x4E {
            self.write(self.number(), 0x02);
            self.write(self.number() + 1, 0x02);
        }
    }
}

#[cfg(windows)]
pub struct LpcPort {
    module: crate::pawnio::Module,
    number: u16,
}

#[cfg(windows)]
impl LpcPort {
    /// None without PawnIO or Administrator rights.
    pub fn open(number: u16) -> Option<Self> {
        let module = crate::pawnio::Module::load(include_bytes!("../../modules/LpcIO.bin")).ok()?;
        _ = module.run("ioctl_select_slot", &[u64::from(number != 0x2E)], &mut []);
        Some(Self { module, number })
    }

    fn get(&self, function: &str, input: u64) -> u64 {
        let mut output = [0];
        // A refused read must not return what a half-finished call left behind.
        if self.module.run(function, &[input], &mut output).is_ok() { output[0] } else { 0 }
    }
}

#[cfg(windows)]
impl Port for LpcPort {
    fn number(&self) -> u16 {
        self.number
    }

    fn read(&self, port: u16) -> u8 {
        self.get("ioctl_pio_inb", port.into()) as u8
    }

    fn write(&self, port: u16, value: u8) {
        _ = self.module.run("ioctl_pio_outb", &[port.into(), value.into()], &mut []);
    }

    fn config(&self, register: u8) -> u8 {
        self.get("ioctl_superio_inb", register.into()) as u8
    }

    fn config_word(&self, register: u8) -> u16 {
        self.get("ioctl_superio_inw", register.into()) as u16
    }

    fn set_config(&self, register: u8, value: u8) {
        _ = self.module.run("ioctl_superio_outb", &[register.into(), value.into()], &mut []);
    }

    fn find_registers(&self) {
        _ = self.module.run("ioctl_find_bars", &[], &mut []);
    }
}
