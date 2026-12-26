// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from RAMSPDToolkit 1.4.2 (SPD), Copyright (c) 2025 Florian K.

//! What a memory module says about itself in its SPD chip: maker, part number, size, timings.

/// Bank, code and name of every maker, from JEDEC's list.
const MANUFACTURERS: &str = include_str!("manufacturers.txt");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generation {
    Ddr4,
    Ddr5,
}

#[derive(Debug, PartialEq)]
pub struct Timing {
    pub name: &'static str,
    /// Its number in the sensor's identifier.
    pub index: usize,
    pub nanoseconds: f32,
}

#[derive(Debug)]
pub struct Details {
    pub manufacturer: Option<&'static str>,
    pub part_number: String,
    pub gigabytes: f32,
    pub timings: Vec<Timing>,
}

impl Details {
    /// `at` reads one byte of the chip.
    pub fn read(generation: Generation, at: &mut dyn FnMut(u16) -> u8) -> Self {
        // The start of the maker's number, and the bytes of the part number.
        let (maker, part) = match generation {
            Generation::Ddr4 => (0x140, 0x149..0x15C),
            Generation::Ddr5 => (0x200, 0x209..0x226),
        };
        Self {
            manufacturer: manufacturer(at(maker), at(maker + 1)),
            part_number: part_number(part.map(&mut *at)),
            gigabytes: match generation {
                Generation::Ddr4 => ddr4_gigabytes(at),
                Generation::Ddr5 => ddr5_gigabytes(at),
            },
            timings: match generation {
                Generation::Ddr4 => ddr4_timings(at),
                Generation::Ddr5 => ddr5_timings(at),
            },
        }
    }
}

/// The highest bit of `continuation` is only a parity bit. Banks count from 1.
fn manufacturer(continuation: u8, code: u8) -> Option<&'static str> {
    let wanted = format!("{:02} {code:02X} ", (continuation & 0x7F) + 1);
    MANUFACTURERS.lines().find_map(|line| line.strip_prefix(&wanted))
}

/// Unused characters are spaces, and some makers also write zeros.
fn part_number(bytes: impl Iterator<Item = u8>) -> String {
    let text: String = bytes.filter(|&b| b != b' ').map(|b| if b.is_ascii() { b.into() } else { '?' }).collect();
    text.trim_matches('\0').into()
}

/// Bits `low..=high`.
fn bits(value: u8, low: u8, high: u8) -> u8 {
    (value >> low) & (0xFF >> (7 - (high - low)))
}

fn ddr4_gigabytes(at: &mut dyn FnMut(u16) -> u8) -> f32 {
    let per_die = match bits(at(0x004), 0, 3) {
        0 => 0.256,
        1 => 0.512,
        2 => 1.0,
        3 => 2.0,
        4 => 4.0,
        5 => 8.0,
        6 => 16.0,
        7 => 32.0,
        8 => 12.0,
        9 => 24.0,
        _ => 0.0,
    };
    let organization = at(0x00C);
    let mut dies = bits(at(0x006), 4, 6) + 1;
    if bits(organization, 6, 6) == 1 {
        dies += bits(at(0x00A), 4, 6) + 1;
    }
    f32::from(dies) * per_die * f32::from(bits(organization, 3, 5) + 1)
}

fn ddr5_gigabytes(at: &mut dyn FnMut(u16) -> u8) -> f32 {
    fn package(density_and_dies: u8) -> f32 {
        let dies = match bits(density_and_dies, 5, 7) {
            1 | 2 => 2.0,
            3 => 4.0,
            4 => 8.0,
            5 => 16.0,
            _ => 1.0,
        };
        let per_die = match bits(density_and_dies, 0, 4) {
            1 => 4.0,
            2 => 8.0,
            3 => 12.0,
            4 => 16.0,
            5 => 24.0,
            6 => 32.0,
            7 => 48.0,
            8 => 64.0,
            _ => 0.0,
        };
        dies * per_die
    }

    let organization = at(0x0EA);
    let mut packages = package(at(0x004));
    if bits(organization, 6, 6) == 1 {
        packages += package(at(0x008));
    }
    let attributes = at(0x0E9);
    // Bits 0, 1 and 3 together, as RAMSPDToolkit reads them.
    let rows = match bits(attributes, 0, 1) | bits(attributes, 3, 3) << 2 {
        2 => 2.0,
        3 => 4.0,
        4 => 3.0,
        _ => 1.0,
    };
    packages * rows * f32::from(bits(organization, 3, 5) + 1)
}

fn ddr4_timings(at: &mut dyn FnMut(u16) -> u8) -> Vec<Timing> {
    // Steps of 0.125 ns; the upper four bits of a long time are in a byte shared with others.
    // Where there is one, a correction in steps of 0.001 ns is added.
    enum Upper {
        None,
        Low(u16),
        High(u16),
        Byte(u16),
    }
    use Upper::{Byte, High, Low};
    let table: [(&str, u16, Upper, Option<u16>); 17] = [
        ("tCKAVGmin (Minimum Cycle Time)", 0x12, Upper::None, Some(0x7D)),
        ("tCKAVGmax (Maximum Cycle Time)", 0x13, Upper::None, Some(0x7C)),
        ("tAA (CAS Latency Time)", 0x18, Upper::None, Some(0x7B)),
        ("tRCD (RAS to CAS Delay Time)", 0x19, Upper::None, Some(0x7A)),
        ("tRP (Row Precharge Delay Time)", 0x1A, Upper::None, Some(0x79)),
        ("tRAS (Active to Precharge Delay Time)", 0x1C, Low(0x1B), None),
        ("tRC (Active to Active/Refresh Delay Time)", 0x1D, High(0x1B), Some(0x78)),
        ("tRFC1 (Refresh Recovery Delay Time)", 0x1E, Byte(0x1F), None),
        ("tRFC2 (Refresh Recovery Delay Time)", 0x20, Byte(0x21), None),
        ("tRFC4 (Refresh Recovery Delay Time)", 0x22, Byte(0x23), None),
        ("tFAW (Four Activate Window Time)", 0x25, Low(0x24), None),
        ("tRRD_S (Activate to Activate Delay Time)", 0x26, Upper::None, Some(0x77)),
        ("tRRD_L (Activate to Activate Delay Time)", 0x27, Upper::None, Some(0x76)),
        ("tCCD_L (CAS to CAS Delay Time)", 0x28, Upper::None, Some(0x75)),
        ("tWR (Write Recovery Time)", 0x2A, Low(0x29), None),
        ("tWTR_S (Write to Read Time)", 0x2C, Low(0x2B), None),
        ("tWTR_L (Write to Read Time)", 0x2D, High(0x2B), None),
    ];
    let timing = |(position, (name, address, upper, correction)): (usize, (_, _, _, Option<u16>))| {
        let upper = match upper {
            Upper::None => 0,
            Low(address) => bits(at(address), 0, 3),
            High(address) => bits(at(address), 4, 7),
            Byte(address) => at(address),
        };
        let steps = i32::from(u16::from_be_bytes([upper, at(address)]));
        let correction = correction.map_or(0, |address| i32::from(at(address) as i8));
        Timing { name, index: 20 + position, nanoseconds: thousandths(steps * 125 + correction) }
    };
    table.into_iter().enumerate().map(timing).collect()
}

fn ddr5_timings(at: &mut dyn FnMut(u16) -> u8) -> Vec<Timing> {
    // Two bytes each. The refresh times are whole nanoseconds, the others thousandths.
    const TABLE: [(&str, u16, i32); 14] = [
        ("tCKAVGmin (Minimum Cycle Time)", 0x14, 1),
        ("tCKAVGmax (Maximum Cycle Time)", 0x16, 1),
        ("tAA (CAS Latency Time)", 0x1E, 1),
        ("tRCD (RAS to CAS Delay Time)", 0x20, 1),
        ("tRP (Row Precharge Delay Time)", 0x22, 1),
        ("tRAS (Active to Precharge Delay Time)", 0x24, 1),
        ("tRC (Active to Active/Refresh Delay Time)", 0x26, 1),
        ("tWR (Write Recovery Time)", 0x28, 1),
        ("tRFC1 (Normal Refresh Recovery Time)", 0x2A, 1000),
        ("tRFC2 (Fine Granularity Refresh Recovery Time)", 0x2C, 1000),
        ("tRFCsb (Same Bank Refresh Recovery Time)", 0x2E, 1000),
        ("tRFC1_dlr (Normal Refresh Recovery Time 3DS)", 0x30, 1000),
        ("tRFC2_dlr (Fine Granularity Refresh Recovery Time 3DS)", 0x32, 1000),
        ("tRFCsb_dlr (Same Bank Refresh Recovery Time 3DS)", 0x34, 1000),
    ];
    let timing = |(position, (name, address, unit)): (usize, (_, u16, _))| {
        let value = i32::from(u16::from_le_bytes([at(address), at(address + 1)]));
        Timing { name, index: 20 + position, nanoseconds: thousandths(value * unit) }
    };
    TABLE.into_iter().enumerate().map(timing).collect()
}

fn thousandths(value: i32) -> f32 {
    (f64::from(value) / 1000.0) as f32
}

/// A temperature register, in steps of 1/16 °C with a sign bit.
pub fn celsius(raw: u16) -> f32 {
    if raw & 0x1000 != 0 { f32::from(raw & !0x1000) * 0.0625 - 256.0 } else { f32::from(raw) * 0.0625 }
}

/// How long a DDR5 module needs after a write, in milliseconds.
pub fn ddr5_write_recovery(raw: u8) -> f32 {
    let time = match bits(raw, 4, 7) {
        time @ 0..=10 => f32::from(time),
        11 => 50.0,
        12 => 100.0,
        13 => 200.0,
        14 => 500.0,
        _ => 0.0,
    };
    match bits(raw, 0, 1) {
        0 => time / 1_000_000.0,
        1 => time / 1000.0,
        _ => time,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip(bytes: &[(u16, &[u8])]) -> impl FnMut(u16) -> u8 {
        let mut memory = vec![0; 0x400];
        for (address, values) in bytes {
            let start = usize::from(*address);
            memory[start..start + values.len()].copy_from_slice(values);
        }
        move |address| memory[usize::from(address)]
    }

    fn timing(details: &Details, index: usize) -> f32 {
        details.timings.iter().find(|t| t.index == index).unwrap().nanoseconds
    }

    #[test]
    fn makers_are_found_by_bank_and_code() {
        assert_eq!(MANUFACTURERS.lines().count(), 2073);
        assert_eq!(manufacturer(0x80, 0xCE), Some("Samsung"));
        assert_eq!(manufacturer(0x04, 0xCD), Some("G Skill Intl"));
        assert_eq!(manufacturer(0x04, 0x00), None);
        assert_eq!(manufacturer(0x7F, 0xCD), None);
    }

    #[test]
    fn ddr5_module() {
        let mut at = chip(&[
            (0x004, &[0x04]),             // 16 Gbit, one die
            (0x014, &[0xA0, 0x01]),       // 416 ps
            (0x02A, &[0x27, 0x01]),       // 295 ns
            (0x0E9, &[0x01]),             // one row
            (0x0EA, &[0x08]),             // two ranks
            (0x200, &[0x04, 0xCD]),       // the maker
            (0x209, b"F5-6000J3038F16G"), // the rest is spaces and zeros
            (0x219, b"  \0\0"),
        ]);
        let details = Details::read(Generation::Ddr5, &mut at);
        assert_eq!(details.manufacturer, Some("G Skill Intl"));
        assert_eq!(details.part_number, "F5-6000J3038F16G");
        assert_eq!(details.gigabytes, 32.0);
        assert_eq!(timing(&details, 20), 0.416);
        assert_eq!(timing(&details, 28), 295.0);
        assert_eq!(details.timings.len(), 14);
    }

    #[test]
    fn ddr4_module() {
        let mut at = chip(&[
            (0x004, &[0x85]),       // 8 Gbit
            (0x00C, &[0x08]),       // two ranks
            (0x012, &[0x05]),       // 0.625 ns
            (0x018, &[0x6E]),       // 13.75 ns
            (0x01B, &[0x11, 0x00]), // upper bits of the next two
            (0x01D, &[0x6E]),
            (0x01E, &[0xF0, 0x0A]), // 350 ns
            (0x02B, &[0x00, 0x14, 0x3C]),
            (0x078, &[0x00, 0x00, 0x00, 0x00, 0x00, 0xFF]),
        ]);
        let details = Details::read(Generation::Ddr4, &mut at);
        assert_eq!(details.gigabytes, 16.0);
        assert_eq!(timing(&details, 20), 0.624); // corrected by -1 ps
        assert_eq!(timing(&details, 22), 13.75);
        assert_eq!(timing(&details, 25), 32.0);
        assert_eq!(timing(&details, 26), 45.75);
        assert_eq!(timing(&details, 27), 350.0);
        assert_eq!(timing(&details, 36), 7.5);
        assert_eq!(details.timings.len(), 17);
    }

    #[test]
    fn temperatures_and_waits() {
        assert_eq!(celsius(0x02A4), 42.25);
        assert_eq!(celsius(0x1FF0), -1.0);
        assert_eq!(ddr5_write_recovery(0b1011_0001), 0.05);
        assert_eq!(ddr5_write_recovery(0b0101_0010), 5.0);
        assert_eq!(ddr5_write_recovery(0xF2), 0.0);
    }
}
