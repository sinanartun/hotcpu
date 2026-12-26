// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Lpc/W836XX.cs).

//! Older monitoring chips from Winbond.

use super::chip::Chip;
use super::port::Port;
use super::{Monitor, Readings, empty};

const VOLTAGES: [(u8, u8); 10] =
    [(0, 0x20), (0, 0x21), (0, 0x22), (0, 0x23), (0, 0x24), (0, 0x25), (0, 0x26), (5, 0x50), (5, 0x51), (5, 0x52)];
const VOLTAGES_OF_W83627HF: [(u8, u8); 7] =
    [(0, 0x20), (0, 0x21), (0, 0x22), (0, 0x23), (0, 0x24), (5, 0x50), (5, 0x51)];
const BATTERY: u8 = 0x51;

const TEMPERATURES: [(u8, u8); 3] = [(1, 0x50), (2, 0x50), (0, 0x27)];

/// Bank and register of each fan's counter, and where the three bits of its divisor are among
/// the five registers in `DIVISORS`, lowest first.
const FANS: [(u8, u8, [u32; 3]); 5] = [
    (0, 0x28, [36, 37, 5]),
    (0, 0x29, [38, 39, 6]),
    (0, 0x2A, [30, 31, 7]),
    (0, 0x3F, [8, 9, 23]),
    (5, 0x53, [10, 11, 15]),
];
const DIVISORS: [u8; 5] = [0x47, 0x4B, 0x4C, 0x59, 0x5D];

pub struct Winbond {
    port: Box<dyn Port>,
    chip: Chip,
    address: u16,
    voltages: &'static [(u8, u8)],
    controls: &'static [u8],
    /// Which temperatures come from the processor and not from a sensor. They are left out.
    from_processor: [bool; 3],
    readings: Readings,
}

impl Winbond {
    pub fn new(port: Box<dyn Port>, chip: Chip, address: u16) -> Self {
        let mut this = Self {
            port,
            chip,
            address,
            voltages: &[],
            controls: &[],
            from_processor: [false; 3],
            readings: Readings::default(),
        };
        if u16::from_be_bytes([this.read(0x80, 0x4F), this.read(0, 0x4F)]) != 0x5CA3 {
            return this;
        }

        let source = this.read(0, 0x49);
        this.from_processor = match chip {
            Chip::W83667HG | Chip::W83667HGB => [source & 0x04 != 0, source & 0x40 != 0, false],
            Chip::W83627DHG | Chip::W83627DHGP => [source & 0x07 != 0, source & 0x70 != 0, false],
            _ => [false; 3],
        };
        let fans;
        (this.voltages, this.controls, fans) = match chip {
            Chip::W83627EHF => (&VOLTAGES[..], &[0x01, 0x03, 0x11][..], 5),
            Chip::W83627HF => (&VOLTAGES_OF_W83627HF[..], &[0x5A, 0x5B][..], 3),
            Chip::W83627THF => (&VOLTAGES_OF_W83627HF[..], &[0x01, 0x03, 0x11][..], 3),
            Chip::W83687THF => (&VOLTAGES_OF_W83627HF[..], &[][..], 3),
            _ => (&VOLTAGES[..9], &[0x01, 0x03, 0x11][..], 5),
        };
        this.readings = Readings {
            voltages: empty(this.voltages.len()),
            temperatures: empty(3),
            fans: empty(fans),
            controls: empty(this.controls.len()),
        };
        this
    }

    fn read(&self, bank: u8, register: u8) -> u8 {
        self.port.write(self.address + 5, 0x4E);
        self.port.write(self.address + 6, bank);
        self.port.write(self.address + 5, register);
        self.port.read(self.address + 6)
    }

    fn voltage(&self, index: usize) -> Option<f32> {
        let (bank, register) = self.voltages[index];
        let old = matches!(self.chip, Chip::W83627HF | Chip::W83627THF | Chip::W83687THF);
        let gain = if old { 0.016 } else { 0.008 };
        if register == BATTERY {
            // Only measured when that is turned on.
            return (self.read(0, 0x5D) & 1 != 0).then(|| gain * f32::from(self.read(bank, register)));
        }
        let vrm9 = old && index == 0 && self.read(0, 0x18) & 1 != 0;
        let value = f32::from(self.read(bank, register));
        Some(if vrm9 { 0.00488 * value + 0.69 } else { gain * value }).filter(|&volts| volts > 0.0)
    }

    fn temperature(&self, index: usize) -> Option<f32> {
        let (bank, register) = TEMPERATURES[index];
        let mut halves = i16::from(self.read(bank, register) as i8) << 1;
        if bank > 0 {
            halves |= i16::from(self.read(bank, register + 1) >> 7);
        }
        let value = f32::from(halves) / 2.0;
        ((-55.0..=125.0).contains(&value) && !self.from_processor[index]).then_some(value)
    }
}

impl Monitor for Winbond {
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
        for i in 0..self.voltages.len() {
            self.readings.voltages[i] = self.voltage(i);
        }
        for i in 0..3 {
            self.readings.temperatures[i] = self.temperature(i);
        }
        let divisors = DIVISORS.iter().fold(0u64, |bits, &register| bits << 8 | u64::from(self.read(0, register)));
        for (i, (bank, register, places)) in (0..self.readings.fans.len()).zip(FANS) {
            let count = u32::from(self.read(bank, register));
            let exponent = (0..).zip(places).fold(0, |sum, (bit, place)| sum | (divisors >> place & 1) << bit);
            self.readings.fans[i] = Some(if count < 0xFF { 1.35e6 / (count << exponent) as f32 } else { 0.0 });
        }
        for (i, &register) in self.controls.iter().enumerate() {
            self.readings.controls[i] = Some((f32::from(self.read(0, register)) * 100.0 / 255.0).round_ties_even());
        }
    }
}
