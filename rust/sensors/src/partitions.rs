// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from DiskInfoToolkit 1.1.2 (Partition.cs, Storage.cs), Copyright (c) 2025 Florian K.

//! What Windows says about how a disk is divided.

/// The answer to IOCTL_DISK_GET_DRIVE_LAYOUT_EX.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// Where each partition starts and how long it is, in bytes.
    pub partitions: Vec<(u64, u64)>,
    /// Windows can only tell the free space when it knows every partition, and each is a
    /// volume of its own. That is not so with dynamic disks and with those of other systems.
    pub free_space_known: bool,
}

const HEADER: usize = 48;
const ENTRY: usize = 144;
/// Large enough for the 128 partitions a disk can have.
pub const LAYOUT_SIZE: usize = HEADER + 128 * ENTRY;

/// The type of dynamic disks, then those of Linux and the BSDs.
const FOREIGN_MBR: [u8; 9] = [0x42, 0x82, 0x83, 0x8E, 0xA5, 0xA6, 0xA8, 0xAB, 0xAF];
const FOREIGN_GPT: [u128; 5] = [
    0x5808c8aa_7e8f_42e0_85d2_e1e90434cfb3,
    0xaf9b60a0_1431_4f62_bc68_3311714a69ad,
    0x0fc63daf_8483_4772_8e79_3d69d8477de4,
    0x0657fd6d_a4ab_43c4_84e5_0933c84b4f4f,
    0xe6d6d379_f507_44c2_a23c_238f2a3df928,
];

impl Layout {
    pub fn parse(answer: &[u8]) -> Self {
        let number = |at: usize| u64::from_le_bytes(answer[at..at + 8].try_into().expect("eight bytes"));
        let count = u32::from_le_bytes(answer[4..8].try_into().expect("four bytes")) as usize;
        let mut layout = Self { partitions: Vec::new(), free_space_known: true };
        for at in (HEADER..answer.len().saturating_sub(ENTRY - 1)).step_by(ENTRY).take(count) {
            layout.partitions.push((number(at + 8), number(at + 16)));
            let foreign = match answer[at] {
                0 => FOREIGN_MBR.contains(&answer[at + 32]),
                1 => FOREIGN_GPT.contains(&guid(&answer[at + 32..at + 48])),
                _ => false,
            };
            layout.free_space_known &= !foreign;
        }
        layout
    }

    /// `free_in_volumes` is what is free inside the partitions. What belongs to no partition is
    /// free as well.
    pub fn free(&self, disk_size: u64, free_in_volumes: u64) -> u64 {
        let used_up: u64 = self.partitions.iter().map(|&(_, length)| length).sum();
        (disk_size.saturating_sub(used_up) + free_in_volumes).min(disk_size)
    }
}

/// The first three parts are numbers, with the lowest byte first.
fn guid(bytes: &[u8]) -> u128 {
    let mut b: [u8; 16] = bytes.try_into().expect("sixteen bytes");
    b[..4].reverse();
    b[4..6].reverse();
    b[6..8].reverse();
    u128::from_be_bytes(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(style: u8, partitions: &[(u64, u64, &[u8])]) -> Vec<u8> {
        let mut data = vec![0; LAYOUT_SIZE];
        data[4] = partitions.len() as u8;
        for (entry, &(start, length, kind)) in data[HEADER..].as_chunks_mut::<ENTRY>().0.iter_mut().zip(partitions) {
            entry[0] = style;
            entry[8..16].copy_from_slice(&start.to_le_bytes());
            entry[16..24].copy_from_slice(&length.to_le_bytes());
            entry[32..32 + kind.len()].copy_from_slice(kind);
        }
        data
    }

    const BASIC_DATA: [u8; 16] =
        [0xA2, 0xA0, 0xD0, 0xEB, 0xE5, 0xB9, 0x33, 0x44, 0x87, 0xC0, 0x68, 0xB6, 0xB7, 0x26, 0x99, 0xC7];
    const LINUX: [u8; 16] =
        [0xAF, 0x3D, 0xC6, 0x0F, 0x83, 0x84, 0x72, 0x47, 0x8E, 0x79, 0x3D, 0x69, 0xD8, 0x47, 0x7D, 0xE4];

    #[test]
    fn free_space() {
        let layout = Layout::parse(&answer(1, &[(1, 100, &BASIC_DATA), (101, 700, &BASIC_DATA)]));
        assert_eq!(layout, Layout { partitions: vec![(1, 100), (101, 700)], free_space_known: true });
        assert_eq!(layout.free(1000, 300), 500);
        assert_eq!(Layout::default().free(1000, 0), 1000);
        // Never more than the disk has, whatever the drivers say.
        assert_eq!(layout.free(500, 600), 500);
    }

    #[test]
    fn other_systems() {
        assert!(!Layout::parse(&answer(1, &[(1, 100, &BASIC_DATA), (101, 700, &LINUX)])).free_space_known);
        assert!(!Layout::parse(&answer(0, &[(1, 100, &[0x42])])).free_space_known);
        assert!(Layout::parse(&answer(0, &[(1, 100, &[0x07])])).free_space_known);
    }

    #[test]
    fn a_count_that_is_too_high() {
        let mut data = answer(0, &[]);
        data[4..8].fill(0xFF);
        assert_eq!(Layout::parse(&data).partitions.len(), 128);
    }
}
