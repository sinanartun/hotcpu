// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from DiskInfoToolkit 1.1.2 (Identifiers/DeviceIdentifier.cs, NVMe/NVMeSmartIdentifier.cs,
// NVMe/NVMeSmartAttributes.cs, Smart/SmartAttributeHandler.cs, ATA/ATAMethods.cs),
// Copyright (c) 2025 Florian K., which follows CrystalDiskInfo.

//! The ways to ask a disk about itself. Nothing here writes to a disk; the only thing that is
//! ever changed is that a disk which does not keep health data is told to do so.

use windows::Win32::Storage::IscsiDisc::{
    IOCTL_ATA_PASS_THROUGH, IOCTL_SCSI_GET_ADDRESS, IOCTL_SCSI_MINIPORT, IOCTL_SCSI_PASS_THROUGH, SCSI_ADDRESS,
};
use windows::Win32::System::Ioctl::{IOCTL_STORAGE_QUERY_PROPERTY, SMART_RCV_DRIVE_DATA};

use crate::device::Device;

const SECTOR: usize = 512;
const NVME_IDENTITY: usize = 4096;

/// How to reach an NVMe disk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NvmeRoute {
    /// Windows' own driver.
    Windows,
    /// Intel's drivers: disks behind the processor (VROC), behind the chipset (RST), and the
    /// first one for single disks.
    IntelVroc,
    IntelRst,
    IntelMini,
    /// USB adapters, by the maker of their chip.
    JMicron,
    ASMedia,
    Realtek,
}

impl NvmeRoute {
    pub const DRIVERS: [Self; 4] = [Self::Windows, Self::IntelVroc, Self::IntelRst, Self::IntelMini];
    pub const USB: [Self; 3] = [Self::JMicron, Self::ASMedia, Self::Realtek];

    /// The answer to Identify Controller, 4096 bytes.
    pub fn identity(self, disk: &Device) -> Option<Vec<u8>> {
        self.ask(disk, NvmeQuestion::Identity)
    }

    /// The SMART / Health Information log page, at least 512 bytes.
    pub fn health(self, disk: &Device) -> Option<Vec<u8>> {
        self.ask(disk, NvmeQuestion::Health)
    }

    fn ask(self, disk: &Device, question: NvmeQuestion) -> Option<Vec<u8>> {
        let answer = match self {
            Self::Windows => windows_driver(disk, question),
            Self::IntelVroc | Self::IntelMini => intel_miniport(disk, question, self == Self::IntelVroc),
            Self::IntelRst => intel_rst(disk, question),
            Self::JMicron => jmicron(disk, question),
            Self::ASMedia => {
                let cdb: &[u8] = match question {
                    NvmeQuestion::Identity => &[0xE6, 0x06, 0, 0x01],
                    NvmeQuestion::Health => &[0xE6, 0x02, 0, 0x02, 0, 0, 0, 0x7F],
                };
                scsi_read(disk, &padded::<16>(cdb), question.size())
            }
            Self::Realtek => {
                let cdb: &[u8] = match question {
                    NvmeQuestion::Identity => &[0xE4, 0x00, 0x10, 0x06, 0x01],
                    NvmeQuestion::Health => &[0xE4, 0x00, 0x02, 0x02],
                };
                scsi_read(disk, &padded::<16>(cdb), question.size())
            }
        }?;
        // Some drivers report success without having asked anybody.
        answer.iter().any(|&b| b != 0).then_some(answer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum NvmeQuestion {
    Identity,
    Health,
}

impl NvmeQuestion {
    fn size(self) -> usize {
        match self {
            Self::Identity => NVME_IDENTITY,
            Self::Health => SECTOR,
        }
    }

    /// The first, second and eleventh number of the NVMe command.
    fn command(self) -> [u32; 3] {
        match self {
            Self::Identity => [0x06, 0, 1],
            Self::Health => [0x02, 0xFFFF_FFFF, 0x007F_0002],
        }
    }
}

fn windows_driver(disk: &Device, question: NvmeQuestion) -> Option<Vec<u8>> {
    const HEADER: usize = 48;
    const ADAPTER_PROTOCOL_SPECIFIC_PROPERTY: u32 = 49;
    const PROTOCOL_NVME: u32 = 3;
    let ask = |kind: u32, value: u32, sub_value: u32| {
        let mut query = vec![0; HEADER + NVME_IDENTITY];
        // What is asked, as a standard query. The offset counts from the third number.
        let header = [ADAPTER_PROTOCOL_SPECIFIC_PROPERTY, 0, PROTOCOL_NVME, kind, value, sub_value, 40];
        header.iter().enumerate().for_each(|(i, &number)| put(&mut query, 4 * i, number));
        put(&mut query, 28, NVME_IDENTITY as u32);
        let mut answer = vec![0; query.len()];
        disk.exchange(IOCTL_STORAGE_QUERY_PROPERTY, &query, &mut answer)?;
        Some(answer.split_off(HEADER))
    };
    match question {
        NvmeQuestion::Identity => ask(1, 1, 0),
        NvmeQuestion::Health => ask(2, 2, 0).or_else(|| ask(2, 2, 0xFFFF_FFFF)),
    }
}

/// The start of every message to a storage driver.
fn miniport_message(size: usize, signature: &[u8; 8], timeout: u32, code: u32) -> Vec<u8> {
    const HEADER: usize = 28;
    let mut message = vec![0; size];
    put(&mut message, 0, HEADER as u32);
    message[4..12].copy_from_slice(signature);
    put(&mut message, 12, timeout);
    put(&mut message, 16, code);
    put(&mut message, 24, (size - HEADER) as u32);
    message
}

fn intel_miniport(disk: &Device, question: NvmeQuestion, vroc: bool) -> Option<Vec<u8>> {
    const BUFFER: usize = 152;
    let size = BUFFER + NVME_IDENTITY;
    let mut message = miniport_message(size, if vroc { b"NvmeRAID" } else { b"NvmeMini" }, 40, 0xE000_2000);
    if vroc {
        let address = scsi_address(disk)?;
        let [path, target, lun] = [address.PathId, address.TargetId, address.Lun].map(u32::from);
        put(&mut message, 20, 0x8600_0000 + (path << 16) + (target << 8) + lun);
    }
    const COMMAND: usize = 52;
    let [first, namespace, eleventh] = question.command();
    put(&mut message, COMMAND, first);
    put(&mut message, COMMAND + 4, namespace);
    put(&mut message, COMMAND + 40, eleventh);
    put(&mut message, 132, 2); // From the disk to the computer.
    put(&mut message, 140, NVME_IDENTITY as u32);
    put(&mut message, 148, size as u32);
    let mut answer = vec![0; size];
    disk.exchange(IOCTL_SCSI_MINIPORT, &message, &mut answer)?;
    Some(answer.split_off(BUFFER))
}

fn intel_rst(disk: &Device, question: NvmeQuestion) -> Option<Vec<u8>> {
    const BUFFER: usize = 0xA4;
    let size = BUFFER + NVME_IDENTITY;
    let mut message = miniport_message(size, b"IntelNvm", 10, 0xF000_2808);
    message[0x1C] = 1; // Version.
    message[0x1D] = scsi_address(disk)?.PathId;
    const COMMAND: usize = 0x20;
    let [first, namespace, eleventh] = question.command();
    put(&mut message, COMMAND, first);
    put(&mut message, COMMAND + 4, namespace);
    put(&mut message, COMMAND + 40, eleventh);
    put(&mut message, 0x74, BUFFER as u32);
    put(&mut message, 0x78, NVME_IDENTITY as u32);
    let mut answer = vec![0; size];
    disk.exchange(IOCTL_SCSI_MINIPORT, &message, &mut answer)?;
    Some(answer.split_off(BUFFER))
}

/// The command goes to the adapter as data, and the answer is fetched after that.
fn jmicron(disk: &Device, question: NvmeQuestion) -> Option<Vec<u8>> {
    let mut command = vec![0; SECTOR];
    command[..4].copy_from_slice(b"NVME");
    match question {
        NvmeQuestion::Identity => {
            command[0x08] = 0x06;
            command[0x30] = 0x01;
        }
        NvmeQuestion::Health => {
            command[0x08] = 0x02;
            command[0x0A] = 0x56;
            command[0x0C..0x10].fill(0xFF);
            command[0x21] = 0x40;
            command[0x22] = 0x7A;
            command[0x30] = 0x02;
            command[0x32] = 0x7F;
        }
    }
    let size = question.size();
    scsi(disk, &padded::<12>(&[0xA1, 0x80, 0, 0, 0x02]), Transfer::ToAdapter, command)?;
    scsi_read(disk, &padded::<12>(&[0xA1, 0x82, 0, 0, (size >> 8) as u8]), size)
}

/// How to reach a SATA disk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtaRoute {
    pub through: Through,
    /// 0xA0 for the first disk on a cable, 0xB0 for the second.
    pub target: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Through {
    /// The disk is on a SATA connector of the computer.
    Windows,
    /// The standard for USB adapters (SAT), and what some makers had before it.
    Standard,
    JMicron,
    Sunplus,
    Cypress,
    Logitec,
    Prolific,
}

impl Through {
    pub const USB: [Self; 6] =
        [Self::Standard, Self::JMicron, Self::Sunplus, Self::Cypress, Self::Logitec, Self::Prolific];
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AtaQuestion {
    Identity,
    Attributes,
    Limits,
}

impl AtaRoute {
    /// 512 bytes.
    pub fn ask(self, disk: &Device, question: AtaQuestion) -> Option<Vec<u8>> {
        let registers = self.registers(question);
        match self.through {
            Through::Windows => {
                ata(disk, registers, SECTOR).or_else(|| ata_the_old_way(disk, registers)).map(|mut answer| {
                    answer.truncate(SECTOR);
                    answer
                })
            }
            through => scsi_read(disk, &through.cdb(registers), SECTOR),
        }
    }

    /// Tells the disk to keep health data.
    pub fn enable_health(self, disk: &Device) -> bool {
        let registers = Registers { feature: 0xD8, reads: false, ..self.registers(AtaQuestion::Attributes) };
        match self.through {
            Through::Windows => ata(disk, registers, 0).is_some(),
            through => scsi(disk, &through.cdb(registers), Transfer::FromAdapter, Vec::new()).is_some(),
        }
    }

    fn registers(self, question: AtaQuestion) -> Registers {
        const IDENTIFY: u8 = 0xEC;
        const SMART: u8 = 0xB0;
        let smart =
            |feature| Registers { feature, cylinder: [0x4F, 0xC2], target: self.target, command: SMART, reads: true };
        match question {
            AtaQuestion::Identity => {
                Registers { feature: 0, cylinder: [0, 0], target: self.target, command: IDENTIFY, reads: true }
            }
            AtaQuestion::Attributes => smart(0xD0),
            AtaQuestion::Limits => smart(0xD1),
        }
    }
}

#[derive(Clone, Copy)]
struct Registers {
    feature: u8,
    cylinder: [u8; 2],
    target: u8,
    command: u8,
    /// The answer is a sector.
    reads: bool,
}

impl Through {
    fn cdb(self, registers: Registers) -> Vec<u8> {
        let Registers { feature, cylinder: [low, high], target, command, reads } = registers;
        let count = u8::from(reads);
        let smart = u8::from(low != 0);
        match self {
            Self::Windows | Self::Standard => {
                vec![0xA1, 0x08, 0x0E, feature, count, smart, low, high, target, command, 0, 0]
            }
            Self::JMicron => vec![0xDF, 0x10, 0, 0x02, 0, feature, 1, smart, low, high, target, command],
            Self::Sunplus => vec![0xF8, 0, 0x22, 0x10, 0x01, feature, 1, 0, low, high, target, command],
            Self::Cypress => {
                let identify = 1 - smart;
                vec![0x24, 0x24, 0, 0xBE, count, 0, feature, identify, 0, low, high, target, command, 0, 0, 0]
            }
            Self::Logitec => vec![0xE0, 0, feature, 0, 0, low, high, target, command, 0x4C],
            Self::Prolific => {
                vec![0xD8, 0x15, 0, feature, 0x06, 0x7B, 0, 0, 0x02, 0, 0x01, 0, low, high, target, command]
            }
        }
    }
}

/// IOCTL_ATA_PASS_THROUGH with ATA_PASS_THROUGH_EX before the data.
fn ata(disk: &Device, registers: Registers, size: usize) -> Option<Vec<u8>> {
    const HEADER: usize = 48;
    const DATA_IN: u8 = 2;
    let mut message = vec![0; HEADER + size];
    message[0] = HEADER as u8;
    message[2] = if size > 0 { DATA_IN } else { 0 };
    put(&mut message, 8, size as u32);
    put(&mut message, 12, 2); // Seconds.
    put(&mut message, 24, HEADER as u32);
    let [low, high] = registers.cylinder;
    let smart = u8::from(low != 0);
    message[40..47].copy_from_slice(&[registers.feature, smart, smart, low, high, registers.target, registers.command]);
    let mut answer = vec![0; message.len()];
    disk.exchange(IOCTL_ATA_PASS_THROUGH, &message, &mut answer)?;
    let data = answer.split_off(HEADER);
    (size == 0 || data.iter().any(|&b| b != 0)).then_some(data)
}

/// SMART_RCV_DRIVE_DATA, for drivers that do not know the other one.
fn ata_the_old_way(disk: &Device, registers: Registers) -> Option<Vec<u8>> {
    const HEADER: usize = 16;
    let mut message = vec![0; 33];
    put(&mut message, 0, SECTOR as u32);
    let [low, high] = registers.cylinder;
    message[4..11].copy_from_slice(&[registers.feature, 1, 1, low, high, registers.target, registers.command]);
    let mut answer = vec![0; HEADER + SECTOR];
    let returned = disk.exchange(SMART_RCV_DRIVE_DATA, &message, &mut answer)?;
    (returned == answer.len()).then(|| answer.split_off(HEADER))
}

#[derive(Clone, Copy, PartialEq)]
enum Transfer {
    ToAdapter = 0,
    FromAdapter = 1,
}

fn scsi_read(disk: &Device, cdb: &[u8], size: usize) -> Option<Vec<u8>> {
    let data = scsi(disk, cdb, Transfer::FromAdapter, vec![0; size])?;
    data.iter().any(|&b| b != 0).then_some(data)
}

/// IOCTL_SCSI_PASS_THROUGH with SCSI_PASS_THROUGH and room for an error message before the data.
fn scsi(disk: &Device, cdb: &[u8], transfer: Transfer, data: Vec<u8>) -> Option<Vec<u8>> {
    const HEADER: usize = 56;
    const SENSE: usize = 32;
    const BUFFER: usize = HEADER + SENSE + 8;
    let mut message = vec![0; BUFFER];
    message[0] = HEADER as u8;
    message[6] = cdb.len() as u8;
    message[7] = SENSE as u8;
    message[8] = transfer as u8;
    put(&mut message, 12, data.len() as u32);
    put(&mut message, 16, 2); // Seconds.
    put(&mut message, 24, BUFFER as u32);
    put(&mut message, 32, HEADER as u32);
    message[36..36 + cdb.len()].copy_from_slice(cdb);
    message.extend(data);
    let mut answer = vec![0; message.len()];
    let returned = disk.exchange(IOCTL_SCSI_PASS_THROUGH, &message, &mut answer)?;
    let complete = transfer == Transfer::ToAdapter || returned == answer.len();
    complete.then(|| answer.split_off(BUFFER))
}

fn scsi_address(disk: &Device) -> Option<SCSI_ADDRESS> {
    disk.ask(IOCTL_SCSI_GET_ADDRESS, &())
}

fn put(message: &mut [u8], at: usize, number: u32) {
    message[at..at + 4].copy_from_slice(&number.to_le_bytes());
}

fn padded<const N: usize>(bytes: &[u8]) -> [u8; N] {
    std::array::from_fn(|i| bytes.get(i).copied().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_commands() {
        let route = AtaRoute { through: Through::Standard, target: 0xA0 };
        let attributes = route.registers(AtaQuestion::Attributes);
        let identity = route.registers(AtaQuestion::Identity);
        assert_eq!(Through::Standard.cdb(attributes), [0xA1, 0x08, 0x0E, 0xD0, 1, 1, 0x4F, 0xC2, 0xA0, 0xB0, 0, 0]);
        assert_eq!(Through::Standard.cdb(identity), [0xA1, 0x08, 0x0E, 0, 1, 0, 0, 0, 0xA0, 0xEC, 0, 0]);
        assert_eq!(Through::USB.map(|t| t.cdb(attributes).len()), [12, 12, 12, 16, 10, 16]);
    }
}
