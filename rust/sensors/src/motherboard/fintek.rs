// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Lpc/F718XX.cs).

//! Monitoring chips from Fintek.

use super::chip::Chip;
use super::port::Port;
use super::{Monitor, Readings, empty};

const FAN_SPEED: [u8; 4] = [0xA0, 0xB0, 0xC0, 0xD0];
const FAN_CONTROL: [u8; 4] = [0xA3, 0xB3, 0xC3, 0xD3];

pub struct Fintek {
    port: Box<dyn Port>,
    chip: Chip,
    address: u16,
    readings: Readings,
}

impl Fintek {
    pub fn new(port: Box<dyn Port>, chip: Chip, address: u16) -> Self {
        let readings = Readings {
            voltages: empty(if chip == Chip::F71858 { 3 } else { 9 }),
            temperatures: empty(if chip == Chip::F71808E { 2 } else { 3 }),
            fans: empty(if matches!(chip, Chip::F71882 | Chip::F71858) { 4 } else { 3 }),
            controls: empty(match chip {
                Chip::F71878AD | Chip::F71889AD => 3,
                Chip::F71882 => 4,
                _ => 0,
            }),
        };
        Self { port, chip, address, readings }
    }

    fn read(&self, register: u8) -> u8 {
        self.port.write(self.address + 5, register);
        self.port.read(self.address + 6)
    }

    fn temperature(&self, index: u8) -> Option<f32> {
        const FIRST: u8 = 0x70;
        const MODE: u8 = 0x69;
        if self.chip != Chip::F71858 {
            let value = self.read(FIRST + 2 * (index + 1)) as i8;
            return (value > 0 && value < i8::MAX).then_some(value.into());
        }
        let mode = self.read(MODE) & 3;
        let high = u16::from(self.read(FIRST + 2 * index));
        let low = u16::from(self.read(FIRST + 2 * index + 1));
        if matches!(high, 0xBB | 0xCC) {
            return None;
        }
        let sign = match mode {
            2 => (high & 0x80) << 8,
            3 => (low & 0x01) << 15,
            _ => 0,
        };
        let bits = sign | high << 7 | (low & 0xE0) >> 1;
        Some(f32::from((bits & 0xFFF0) as i16) / 128.0)
    }
}

impl Monitor for Fintek {
    fn chip(&self) -> Chip {
        self.chip
    }

    fn readings(&self) -> &Readings {
        &self.readings
    }

    fn update(&mut self) {
        for i in 0..self.readings.voltages.len() {
            // This one does not exist on the F71808E.
            let missing = self.chip == Chip::F71808E && i == 6;
            self.readings.voltages[i] = (!missing).then(|| 0.008 * f32::from(self.read(0x20 + i as u8)));
        }
        for i in 0..self.readings.temperatures.len() {
            self.readings.temperatures[i] = self.temperature(i as u8);
        }
        for (i, register) in (0..self.readings.fans.len()).zip(FAN_SPEED) {
            let value = u16::from_be_bytes([self.read(register), self.read(register + 1)]);
            self.readings.fans[i] = match value {
                0 => None,
                1..0x0FFF => Some(1.5e6 / f32::from(value)),
                _ => Some(0.0),
            };
        }
        for i in 0..self.readings.controls.len() {
            let own_register = matches!(self.chip, Chip::F71882 | Chip::F71889AD);
            let register = if own_register { FAN_CONTROL[i] } else { 0x2D + i as u8 };
            self.readings.controls[i] = Some(f32::from(self.read(register)) * 100.0 / 255.0);
        }
    }
}
