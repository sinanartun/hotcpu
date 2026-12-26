// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Lpc/IT87XX.cs).

//! Monitoring chips from ITE.

use super::chip::Chip::{self, *};
use super::port::Port;
use super::{Monitor, Readings, empty};

const VOLTAGES: [u8; 13] = [0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2F, 0x2C, 0x2D, 0x2E];
/// The lower and the upper half of each fan's counter.
const FANS: [(u8, u8); 6] = [(0x0D, 0x18), (0x0E, 0x19), (0x0F, 0x1A), (0x80, 0x81), (0x82, 0x83), (0x4C, 0x4D)];
const CONTROLS: [u8; 6] = [0x15, 0x16, 0x17, 0x7F, 0xA7, 0xAF];
const CONTROLS_OF_IT8625E: [u8; 6] = [0x15, 0x16, 0x17, 0x1E, 0x1F, 0x92];
const CONTROL_VALUES: [u8; 6] = [0x63, 0x6B, 0x73, 0x7B, 0xA3, 0xAB];

pub struct Ite {
    port: Box<dyn Port>,
    chip: Chip,
    address: u16,
    gpio: u16,
    /// Newer revisions count the fans with 16 bits.
    wide_counters: bool,
    fan_off: [bool; 6],
    readings: Readings,
}

impl Ite {
    pub fn new(port: Box<dyn Port>, chip: Chip, address: u16, gpio: u16, version: u8) -> Self {
        let mut this = Self {
            port,
            chip,
            address,
            gpio,
            wide_counters: false,
            fan_off: [false; 6],
            readings: Readings::default(),
        };
        if !matches!(this.read(0x58), Some(0x90 | 0x7F)) {
            return this;
        }
        // This bit of the configuration is always set, except on two chips.
        if !this.read(0x00).is_some_and(|c| c & 0x10 != 0 || matches!(chip, IT8655E | IT8665E)) {
            return this;
        }

        let (voltages, temperatures, fans, controls) = match chip {
            IT8613E => (10, 4, 5, 4),
            IT8625E => (7, 3, 6, 6),
            IT8628E | IT8689E | IT8696E => (10, 6, 6, 6),
            IT8631E | IT8638E => (9, 2, 2, 2),
            IT8665E => (9, 6, 6, 6),
            IT8686E => (10, 6, 6, 5),
            IT8688E => (11, 6, 6, 5),
            IT8655E => (9, 6, 3, 3),
            IT87952E | IT8792E | IT8705F => (9, 3, 3, 3),
            IT8620E => (9, 3, 5, 5),
            _ => (9, 3, 5, 3),
        };
        this.readings = Readings {
            voltages: empty(voltages),
            temperatures: empty(temperatures),
            fans: empty(fans),
            controls: empty(controls),
        };

        this.wide_counters = (chip != IT8705F || version >= 3) && (chip != IT8712F || version >= 8);
        if this.wide_counters
            && let Some(modes) = this.read(0x0C)
        {
            if fans >= 5 {
                this.fan_off[3] = modes & 1 << 4 == 0;
                this.fan_off[4] = modes & 1 << 5 == 0;
            }
            if fans >= 6 {
                this.fan_off[5] = match chip {
                    IT8665E => this.read(0x0B).is_some_and(|modes| modes & 1 << 3 == 0),
                    _ => modes & 1 << 2 == 0,
                };
            }
        }
        this
    }

    /// None when another program changed the register's number in between.
    fn read(&self, register: u8) -> Option<u8> {
        self.port.write(self.address + 5, register);
        let value = self.port.read(self.address + 6);
        // The IT8688E does not say which register is selected.
        (self.port.read(self.address + 5) == register || self.chip == IT8688E).then_some(value)
    }

    /// Two chips forget during sleep which bank of registers HotCPU reads.
    fn select_first_bank(&self) {
        const BANK: u8 = 0x06;
        if matches!(self.chip, IT8655E | IT8665E)
            && let Some(value) = self.read(BANK)
        {
            self.port.write(self.address + 5, BANK);
            self.port.write(self.address + 6, value & 0x9F);
            self.port.read(self.address + 5);
        }
    }

    fn volts_per_step(&self) -> f32 {
        match self.chip {
            IT8613E | IT8620E | IT8628E | IT8631E | IT8638E | IT8721F | IT8728F | IT8771E | IT8772E | IT8686E
            | IT8688E | IT8689E | IT8696E => 0.012,
            IT8625E | IT8792E | IT87952E => 0.011,
            IT8655E | IT8665E => 0.0109,
            _ => 0.016,
        }
    }

    /// The outer None means that it could not be read this time.
    fn fan(&self, index: usize) -> Option<Option<f32>> {
        let (low, high) = match self.chip {
            IT8665E | IT8625E if index == 5 => (0x93, 0x94),
            _ => FANS[index],
        };
        let low = u32::from(self.read(low)?);
        if self.wide_counters {
            let count = low | u32::from(self.read(high)?) << 8;
            let speed = if count < 0xFFFF { 1.35e6 / (count * 2) as f32 } else { 0.0 };
            return Some((count > 0x3F).then_some(speed));
        }
        let divisor = if index < 2 { 1 << (self.read(0x0B)? >> (3 * index) & 7) } else { 2 };
        let speed = if low < 0xFF { 1.35e6 / (low * divisor) as f32 } else { 0.0 };
        Some((low > 0).then_some(speed))
    }

    fn control(&self, index: usize) -> Option<Option<f32>> {
        let registers = if matches!(self.chip, IT8665E | IT8625E) { CONTROLS_OF_IT8625E } else { CONTROLS };
        let value = self.read(registers[index])?;
        if value & 0x80 != 0 {
            // The chip controls the fan itself and does not say how.
            return Some(None);
        }
        let old = matches!(
            self.chip,
            IT8705F | IT8712F | IT8716F | IT8718F | IT8720F | IT8726F | IT8771E | IT8772E | IT8790E
        );
        let percent = if old {
            f32::from(value) * 100.0 / 127.0
        } else {
            f32::from(self.read(CONTROL_VALUES[index])?) * 100.0 / 255.0
        };
        Some(Some(percent.round_ties_even()))
    }
}

impl Monitor for Ite {
    fn chip(&self) -> Chip {
        self.chip
    }

    fn readings(&self) -> &Readings {
        &self.readings
    }

    fn update(&mut self) {
        if self.readings.voltages.is_empty() {
            return;
        }
        self.select_first_bank();
        for (i, register) in (0..self.readings.voltages.len()).zip(VOLTAGES) {
            if let Some(value) = self.read(register) {
                self.readings.voltages[i] = (value > 0).then(|| self.volts_per_step() * f32::from(value));
            }
        }
        for i in 0..self.readings.temperatures.len() {
            if let Some(value) = self.read(0x29 + i as u8) {
                let value = value as i8;
                self.readings.temperatures[i] = (value > 0 && value < i8::MAX).then_some(value.into());
            }
        }
        for i in 0..self.readings.fans.len() {
            if !(self.wide_counters && self.fan_off[i])
                && let Some(speed) = self.fan(i)
            {
                self.readings.fans[i] = speed;
            }
        }
        for i in 0..self.readings.controls.len() {
            if let Some(percent) = self.control(i) {
                self.readings.controls[i] = percent;
            }
        }
    }

    fn gpio(&self, index: u16) -> Option<u8> {
        (index < self.gpio_count()).then(|| self.port.read(self.gpio + index))
    }

    fn set_gpio(&self, index: u16, value: u8) {
        if index < self.gpio_count() {
            self.port.write(self.gpio + index, value);
        }
    }
}

impl Ite {
    fn gpio_count(&self) -> u16 {
        match self.chip {
            IT8712F | IT8716F | IT8718F | IT8726F => 5,
            IT8720F | IT8721F => 8,
            _ => 0,
        }
    }
}
