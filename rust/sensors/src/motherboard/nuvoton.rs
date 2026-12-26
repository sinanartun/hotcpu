// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Lpc/Nct677X.cs).

//! Monitoring chips from Nuvoton. There are two kinds: most have banks of registers, the
//! NCT668x is a small computer of its own ("EC").

use std::time::{Duration, Instant};

use super::chip::Chip::{self, *};
use super::port::Port;
use super::{Monitor, Readings, empty};

/// One temperature register. The chip can be told what to show there, and says what it shows.
struct Source {
    /// The sensor that belongs in this place of the list.
    sensor: u8,
    register: u16,
    /// Register and bit of the half degree. Bit 0: there is none.
    half: (u16, u8),
    /// The register that says which sensor is shown. 0: always the one above.
    selected: u16,
    /// Shows the same sensor without half degrees. 0: there is none.
    alternate: u16,
}

const fn source(sensor: u8, register: u16, half: (u16, u8), selected: u16, alternate: u16) -> Source {
    Source { sensor, register, half, selected, alternate }
}

/// NCT6791D, NCT6792D, NCT6793D, NCT6795D and NCT6701D.
const SOURCES_6791: &[Source] = &[
    source(16, 0x073, (0x074, 7), 0x100, 0x000), // PECI_0
    source(2, 0x075, (0x076, 7), 0x200, 0x491),  // CPUTIN
    source(1, 0x077, (0x078, 7), 0x300, 0x490),  // SYSTIN
    source(3, 0x079, (0x07A, 7), 0x800, 0x492),  // AUXTIN0
    source(4, 0x07B, (0x07C, 7), 0x900, 0x493),  // AUXTIN1
    source(5, 0x07D, (0x07E, 7), 0xA00, 0x494),  // AUXTIN2
    source(6, 0x4A0, (0x49E, 6), 0xB00, 0x495),  // AUXTIN3
    source(7, 0x027, (0x000, 0), 0x621, 0x000),  // AUXTIN4
    source(17, 0x672, (0x000, 0), 0xC27, 0x000), // PECI_1
    source(18, 0x674, (0x000, 0), 0xC28, 0x400), // PCH_CHIP_CPU_MAX_TEMP
    source(19, 0x676, (0x000, 0), 0xC29, 0x401), // PCH_CHIP_TEMP
    source(20, 0x678, (0x000, 0), 0xC2A, 0x402), // PCH_CPU_TEMP
    source(21, 0x67A, (0x000, 0), 0xC2B, 0x404), // PCH_MCH_TEMP
    source(22, 0x405, (0x000, 0), 0x000, 0x000), // AGENT0_DIMM0
    source(23, 0x406, (0x000, 0), 0x000, 0x000), // AGENT0_DIMM1
    source(24, 0x407, (0x000, 0), 0x000, 0x000), // AGENT1_DIMM0
    source(25, 0x408, (0x000, 0), 0x000, 0x000), // AGENT1_DIMM1
    source(8, 0x150, (0x151, 7), 0x622, 0x000),  // SMBUSMASTER0
    source(9, 0x670, (0x000, 0), 0xC26, 0x000),  // SMBUSMASTER1
    source(26, 0x419, (0x000, 0), 0x000, 0x000), // BYTE_TEMP0
    source(27, 0x41A, (0x000, 0), 0x000, 0x000), // BYTE_TEMP1
    source(28, 0x4F4, (0x000, 0), 0x000, 0x000), // PECI_0_CAL
    source(29, 0x4F5, (0x000, 0), 0x000, 0x000), // PECI_1_CAL
    source(31, 0x000, (0x000, 0), 0x000, 0x000), // VIRTUAL_TEMP
    source(32, 0x000, (0x000, 0), 0x000, 0x000), // SPARE_TEMP
    source(33, 0x000, (0x000, 0), 0x000, 0x000), // SPARE_TEMP2
];

/// NCT6796D, NCT6796D-R and NCT6797D.
const SOURCES_6796: &[Source] = &[
    source(16, 0x073, (0x074, 7), 0x100, 0x000), // PECI_0
    source(2, 0x075, (0x076, 7), 0x200, 0x491),  // CPUTIN
    source(1, 0x077, (0x078, 7), 0x300, 0x490),  // SYSTIN
    source(3, 0x079, (0x07A, 7), 0x800, 0x492),  // AUXTIN0
    source(4, 0x07B, (0x07C, 7), 0x900, 0x493),  // AUXTIN1
    source(5, 0x07D, (0x07E, 7), 0xA00, 0x494),  // AUXTIN2
    source(6, 0x4A0, (0x49E, 6), 0xB00, 0x495),  // AUXTIN3
    source(7, 0x027, (0x000, 0), 0x621, 0x000),  // AUXTIN4
    source(8, 0x150, (0x151, 7), 0x622, 0x000),  // SMBUSMASTER0
    source(9, 0x670, (0x000, 0), 0xC26, 0x000),  // SMBUSMASTER1
    source(17, 0x672, (0x000, 0), 0xC27, 0x000), // PECI_1
    source(18, 0x674, (0x000, 0), 0xC28, 0x400), // PCH_CHIP_CPU_MAX_TEMP
    source(19, 0x676, (0x000, 0), 0xC29, 0x401), // PCH_CHIP_TEMP
    source(20, 0x678, (0x000, 0), 0xC2A, 0x402), // PCH_CPU_TEMP
    source(21, 0x67A, (0x000, 0), 0xC2B, 0x404), // PCH_MCH_TEMP
    source(22, 0x405, (0x000, 0), 0x000, 0x000), // AGENT0_DIMM0
    source(23, 0x406, (0x000, 0), 0x000, 0x000), // AGENT0_DIMM1
    source(24, 0x407, (0x000, 0), 0x000, 0x000), // AGENT1_DIMM0
    source(25, 0x408, (0x000, 0), 0x000, 0x000), // AGENT1_DIMM1
    source(26, 0x419, (0x000, 0), 0x000, 0x000), // BYTE_TEMP0
    source(27, 0x41A, (0x000, 0), 0x000, 0x000), // BYTE_TEMP1
    source(28, 0x4F4, (0x000, 0), 0x000, 0x000), // PECI_0_CAL
    source(29, 0x4F5, (0x000, 0), 0x000, 0x000), // PECI_1_CAL
    source(31, 0x000, (0x000, 0), 0x000, 0x000), // VIRTUAL_TEMP
    source(32, 0x000, (0x000, 0), 0x000, 0x000), // SPARE_TEMP
    source(33, 0x000, (0x000, 0), 0x000, 0x000), // SPARE_TEMP2
];

/// NCT6798D and NCT6799D.
const SOURCES_6798: &[Source] = &[
    source(16, 0x073, (0x074, 7), 0x100, 0x000), // PECI_0
    source(2, 0x075, (0x076, 7), 0x200, 0x491),  // CPUTIN
    source(1, 0x077, (0x078, 7), 0x300, 0x490),  // SYSTIN
    source(3, 0x079, (0x07A, 7), 0x800, 0x492),  // AUXTIN0
    source(4, 0x07B, (0x07C, 7), 0x900, 0x493),  // AUXTIN1
    source(5, 0x07D, (0x07E, 7), 0xA00, 0x494),  // AUXTIN2
    source(6, 0x4A0, (0x49E, 6), 0xB00, 0x495),  // AUXTIN3
    source(7, 0x027, (0x000, 0), 0x621, 0x000),  // AUXTIN4
    source(10, 0x4A2, (0x4A1, 7), 0xC00, 0x496), // TSENSOR
    source(8, 0x150, (0x151, 7), 0x622, 0x000),  // SMBUSMASTER0
    source(9, 0x670, (0x000, 0), 0xC26, 0x000),  // SMBUSMASTER1
    source(17, 0x672, (0x000, 0), 0xC27, 0x000), // PECI_1
    source(18, 0x674, (0x000, 0), 0xC28, 0x400), // PCH_CHIP_CPU_MAX_TEMP
    source(19, 0x676, (0x000, 0), 0xC29, 0x401), // PCH_CHIP_TEMP
    source(20, 0x678, (0x000, 0), 0xC2A, 0x402), // PCH_CPU_TEMP
    source(21, 0x67A, (0x000, 0), 0xC2B, 0x404), // PCH_MCH_TEMP
    source(22, 0x405, (0x000, 0), 0x000, 0x000), // AGENT0_DIMM0
    source(23, 0x406, (0x000, 0), 0x000, 0x000), // AGENT0_DIMM1
    source(24, 0x407, (0x000, 0), 0x000, 0x000), // AGENT1_DIMM0
    source(25, 0x408, (0x000, 0), 0x000, 0x000), // AGENT1_DIMM1
    source(26, 0x419, (0x000, 0), 0x000, 0x000), // BYTE_TEMP0
    source(27, 0x41A, (0x000, 0), 0x000, 0x000), // BYTE_TEMP1
    source(28, 0x4F4, (0x000, 0), 0x000, 0x000), // PECI_0_CAL
    source(29, 0x4F5, (0x000, 0), 0x000, 0x000), // PECI_1_CAL
    source(31, 0x000, (0x000, 0), 0x000, 0x000), // VIRTUAL_TEMP
    source(32, 0x000, (0x000, 0), 0x000, 0x000), // SPARE_TEMP
    source(33, 0x000, (0x000, 0), 0x000, 0x000), // SPARE_TEMP2
];

/// NCT6796D-S.
const SOURCES_6796DS: &[Source] = &[
    source(2, 0x073, (0x074, 7), 0x100, 0x491),  // CPUTIN
    source(1, 0x075, (0x076, 7), 0x200, 0x490),  // SYSTIN
    source(3, 0x077, (0x078, 7), 0x300, 0x492),  // AUXTIN0
    source(4, 0x079, (0x07A, 7), 0x800, 0x493),  // AUXTIN1
    source(5, 0x07B, (0x07C, 7), 0x900, 0x494),  // AUXTIN2
    source(6, 0x07D, (0x07E, 7), 0xA00, 0x495),  // AUXTIN3
    source(7, 0x027, (0x000, 4), 0xC16, 0x496),  // AUXTIN4
    source(34, 0x449, (0x000, 4), 0x100, 0x4A2), // AUXTIN5
    source(8, 0x150, (0x151, 7), 0x622, 0x000),  // SMBUSMASTER0
    source(16, 0x720, (0x000, 0), 0x000, 0x000), // PECI_0
    source(31, 0x000, (0x000, 0), 0x000, 0x000), // VIRTUAL_TEMP
];

/// NCT5585D.
const SOURCES_5585: &[Source] = &[
    source(16, 0x720, (0x000, 0), 0x100, 0x000), // PECI_0
    source(2, 0x075, (0x076, 7), 0x000, 0x073),  // CPUTIN
    source(4, 0x07B, (0x07C, 7), 0x900, 0x493),  // AUXTIN1
    source(6, 0x4A0, (0x49E, 6), 0xB00, 0x495),  // AUXTIN3
];

/// NCT6779D and NCT6792D-A.
const SOURCES_6779: &[Source] = &[
    source(16, 0x027, (0x000, 0), 0x621, 0x000), // PECI_0
    source(2, 0x073, (0x074, 7), 0x100, 0x491),  // CPUTIN
    source(1, 0x075, (0x076, 7), 0x200, 0x490),  // SYSTIN
    source(3, 0x077, (0x078, 7), 0x300, 0x492),  // AUXTIN0
    source(4, 0x079, (0x07A, 7), 0x800, 0x493),  // AUXTIN1
    source(5, 0x07B, (0x07C, 7), 0x900, 0x494),  // AUXTIN2
    source(6, 0x150, (0x151, 7), 0x622, 0x495),  // AUXTIN3
];

/// NCT6771F. Only the first four are sensors, the others can show one of them too.
const SOURCES_6771: &[Source] = &[
    source(5, 0x027, (0, 0), 0x621, 0),
    source(2, 0x073, (0x074, 7), 0x100, 0),
    source(3, 0x075, (0x076, 7), 0x200, 0),
    source(1, 0x077, (0x078, 7), 0x300, 0),
    source(0, 0x150, (0x151, 7), 0x622, 0),
    source(0, 0x250, (0x251, 7), 0x623, 0),
    source(0, 0x62B, (0, 0), 0x624, 0),
    source(0, 0x62C, (0x62E, 1), 0x625, 0),
    source(0, 0x62D, (0x62E, 2), 0x626, 0),
];

/// NCT6776F.
const SOURCES_6776: &[Source] = &[
    source(12, 0x027, (0, 0), 0x621, 0),
    source(2, 0x073, (0x074, 7), 0x100, 0),
    source(3, 0x075, (0x076, 7), 0x200, 0),
    source(1, 0x077, (0x078, 7), 0x300, 0),
    source(0, 0x150, (0x151, 7), 0x622, 0),
    source(0, 0x250, (0x251, 7), 0x623, 0),
    source(0, 0x62B, (0, 0), 0x624, 0),
    source(0, 0x62C, (0x62E, 1), 0x625, 0),
    source(0, 0x62D, (0x62E, 2), 0x626, 0),
];

/// NCT610xD: whole degrees, and register and bit of the half degree.
const TEMPERATURES_610X: [(u16, Option<(u16, u8)>); 7] = [
    (0x06B, None),
    (0x010, Some((0x016, 0))),
    (0x011, Some((0x01B, 1))),
    (0x012, Some((0x01B, 2))),
    (0x013, Some((0x016, 3))),
    (0x014, Some((0x01B, 4))),
    (0x015, Some((0x01B, 5))),
];

const VOLTAGES: [u16; 16] =
    [0x480, 0x481, 0x482, 0x483, 0x484, 0x485, 0x486, 0x487, 0x488, 0x489, 0x48A, 0x48B, 0x48C, 0x48D, 0x48E, 0x48F];
const VOLTAGES_6771: [u16; 9] = [0x020, 0x021, 0x022, 0x023, 0x024, 0x025, 0x026, 0x550, 0x551];
const VOLTAGES_610X: [u16; 9] = [0x300, 0x301, 0x302, 0x303, 0x304, 0x305, 0x307, 0x308, 0x309];
const VOLTAGES_668X: [u16; 14] =
    [0x120, 0x122, 0x124, 0x126, 0x128, 0x12A, 0x12C, 0x12E, 0x130, 0x13A, 0x13E, 0x136, 0x138, 0x13C];

/// Registers with the time between two signals of a fan.
const FAN_TIMES: [u16; 7] = [0x4B0, 0x4B2, 0x4B4, 0x4B6, 0x4B8, 0x4BA, 0x4CC];
/// Registers with the speed.
const FANS_6771: [u16; 5] = [0x656, 0x658, 0x65A, 0x65C, 0x65E];
const FANS_610X: [u16; 3] = [0x030, 0x032, 0x034];
const FANS_668X: [u16; 17] = [
    0x140,
    0x142,
    0x144,
    0x146,
    0x148,
    0x14A,
    0x14C,
    0x14E,
    0x150,
    0x152,
    0x154,
    0x156,
    0x158,
    0x15A,
    0x15C,
    0x15E,
    FAN_TIME_668X,
];
/// The only one of them that has a time.
const FAN_TIME_668X: u16 = 0x852;
const FANS_6687R: [u16; 16] =
    [0x140, 0x142, 0x144, 0x146, 0x148, 0x14A, 0x14C, 0x14E, 0x150, 0x152, 0x15E, 0x15C, 0x15A, 0x158, 0x156, 0x154];

const CONTROLS: [u16; 7] = [0x001, 0x003, 0x011, 0x013, 0x015, 0x017, 0x029];
const CONTROLS_6797: [u16; 7] = [0x001, 0x003, 0x011, 0x013, 0x015, 0xA09, 0xB09];
const CONTROLS_610X: [u16; 3] = [0x04A, 0x04B, 0x04C];
const CONTROLS_668X: [u16; 8] = [0x160, 0x161, 0x162, 0x163, 0x164, 0x165, 0x166, 0x167];
const CONTROLS_6687R: [u16; 16] =
    [0x160, 0x161, 0x162, 0x163, 0x164, 0x165, 0x166, 0x167, 0xFFF, 0xC93, 0xE05, 0xE04, 0xE03, 0xE02, 0xE01, 0xE00];

/// Where a chip has its registers.
#[derive(Default)]
struct Layout {
    voltages: &'static [u16],
    sources: &'static [Source],
    fans: &'static [u16],
    controls: &'static [u16],
}

pub struct Nuvoton {
    port: Box<dyn Port>,
    chip: Chip,
    address: u16,
    layout: Layout,
    readings: Readings,
}

impl Nuvoton {
    pub fn new(port: Box<dyn Port>, chip: Chip, address: u16) -> Self {
        let mut this = Self { port, chip, address, layout: Layout::default(), readings: Readings::default() };
        if !this.answers() {
            return this;
        }
        this.layout = match chip {
            NCT6771F => Layout {
                voltages: &VOLTAGES_6771,
                sources: SOURCES_6771,
                fans: &FANS_6771[..4],
                controls: &CONTROLS[..3],
            },
            NCT6776F => {
                Layout { voltages: &VOLTAGES_6771, sources: SOURCES_6776, fans: &FANS_6771, controls: &CONTROLS[..3] }
            }
            NCT610XD => Layout { voltages: &VOLTAGES_610X, sources: &[], fans: &FANS_610X, controls: &CONTROLS_610X },
            NCT6687DR => {
                Layout { voltages: &VOLTAGES_668X, sources: &[], fans: &FANS_6687R, controls: &CONTROLS_6687R }
            }
            _ if this.is_668x() => {
                Layout { voltages: &VOLTAGES_668X, sources: &[], fans: &FANS_668X, controls: &CONTROLS_668X }
            }
            _ => {
                let (sources, fans) = match chip {
                    NCT6779D => (SOURCES_6779, 5),
                    NCT6792DA => (SOURCES_6779, 6),
                    NCT6791D | NCT6792D | NCT6793D | NCT6795D => (SOURCES_6791, 6),
                    NCT6701D => (SOURCES_6791, 7),
                    NCT6796D => (SOURCES_6796, 6),
                    NCT6796DR | NCT6797D => (SOURCES_6796, 7),
                    NCT6796DS => (SOURCES_6796DS, 7),
                    NCT5585D => (SOURCES_5585, 7),
                    _ => (SOURCES_6798, 7),
                };
                let controls = match chip {
                    NCT6797D | NCT6798D | NCT6799D | NCT6796DS | NCT5585D => &CONTROLS_6797,
                    _ => &CONTROLS,
                };
                Layout { voltages: &VOLTAGES, sources, fans: &FAN_TIMES[..fans], controls: &controls[..fans] }
            }
        };
        if this.is_668x() {
            this.start_measuring();
        }
        this.readings = Readings {
            voltages: empty(this.layout.voltages.len()),
            temperatures: empty(match chip {
                NCT6771F | NCT6776F => 4,
                NCT610XD | NCT6687DR => 7,
                _ if this.is_668x() => 11,
                _ => this.layout.sources.len(),
            }),
            fans: empty(this.layout.fans.len()),
            controls: empty(this.layout.controls.len()),
        };
        this
    }

    fn is_668x(&self) -> bool {
        matches!(self.chip, NCT6683D | NCT6686D | NCT6687D | NCT6687DR)
    }

    /// Whether the chip says it is from Nuvoton. It cannot while its registers are locked.
    fn answers(&self) -> bool {
        if self.is_668x() || self.chip == NCT6701D {
            return true;
        }
        let (high, low) = if self.chip == NCT610XD { (0x80FE, 0x00FE) } else { (0x804F, 0x004F) };
        u16::from_be_bytes([self.read(high), self.read(low)]) == 0x5CA3
    }

    /// Some boards leave the measuring of voltages off.
    fn start_measuring(&self) {
        let options = self.read(0x180);
        if options & 0x80 == 0 {
            self.write(0x180, options | 0x80);
        }
        for (register, value) in (0x1BB..).zip(0x61..=0x65) {
            self.write(register, value);
        }
    }

    fn unlock(&self) {
        let can_lock = matches!(
            self.chip,
            NCT6791D
                | NCT6792D
                | NCT6792DA
                | NCT6793D
                | NCT6795D
                | NCT6796D
                | NCT6796DR
                | NCT6796DS
                | NCT6797D
                | NCT6798D
                | NCT6799D
                | NCT5585D
        );
        if can_lock && !self.answers() {
            self.port.enter_winbond();
            self.port.unlock_nuvoton();
            self.port.exit_winbond();
        }
    }

    fn read(&self, register: u16) -> u8 {
        self.at(register, |data| self.port.read(data))
    }

    fn write(&self, register: u16, value: u8) {
        self.at(register, |data| self.port.write(data, value));
    }

    /// Selects a register and runs `transfer` with the port of its data.
    fn at<T>(&self, register: u16, transfer: impl FnOnce(u16) -> T) -> T {
        const FREE: u8 = 0xFF;
        let [bank, register] = register.to_be_bytes();
        let (page, index, data) = (self.address + 4, self.address + 5, self.address + 6);
        if !self.is_668x() {
            self.port.write(index, 0x4E);
            self.port.write(data, bank);
            self.port.write(index, register);
            return transfer(data);
        }
        // Another program may be using it. After half a second it is taken away from it.
        let waiting = Instant::now();
        while self.port.read(page) != FREE {
            if waiting.elapsed() > Duration::from_millis(500) {
                self.port.write(page, FREE);
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        self.port.write(page, bank);
        self.port.write(index, register);
        let result = transfer(data);
        self.port.write(page, FREE);
        result
    }

    fn voltage(&self, index: usize) -> Option<f32> {
        let register = self.layout.voltages[index];
        if self.is_668x() {
            let steps = 16 * u16::from(self.read(register)) + u16::from(self.read(register + 1) >> 4);
            let value = 0.001 * f32::from(steps);
            return Some(match index {
                0 => value * 12.0,
                1 => value * 5.0,
                4 => value * 2.0,
                _ => value,
            });
        }
        // The battery is only measured when that is turned on.
        let (battery, switch) = match self.chip {
            NCT6771F | NCT6776F => (0x551, 0x05D),
            NCT610XD => (0x308, 0x318),
            _ => (0x488, 0x05D),
        };
        let value = 0.008 * f32::from(self.read(register));
        (value > 0.0 && (register != battery || self.read(switch) & 1 != 0)).then_some(value)
    }

    fn update_temperatures(&mut self) {
        if self.is_668x() {
            for i in 0..self.readings.temperatures.len() {
                let register = 0x100 + 2 * i as u16;
                let half = f32::from(self.read(register + 1) >> 7);
                self.readings.temperatures[i] = Some(f32::from(self.read(register) as i8) + 0.5 * half);
            }
            return;
        }
        if self.chip == NCT610XD {
            for (i, (register, half)) in TEMPERATURES_610X.into_iter().enumerate() {
                let half = half.map_or(0, |(register, bit)| self.read(register) >> bit & 1);
                self.readings.temperatures[i] = Some(f32::from(self.read(register) as i8) + 0.5 * f32::from(half));
            }
            return;
        }

        let newer = matches!(self.chip, NCT6796D | NCT6796DR | NCT6796DS | NCT6797D | NCT6798D | NCT6799D | NCT5585D);
        let sources = self.layout.sources;
        let mut seen = 0u64;
        for source in sources {
            if newer && source.register == 0 {
                continue;
            }
            let mut halves = i16::from(self.read(source.register) as i8) << 1;
            if source.half.1 > 0 {
                halves |= i16::from(self.read(source.half.0) >> source.half.1 & 1);
            }
            let sensor = match source.selected {
                0 if newer => source.sensor,
                register if newer => self.read(register) & 0x1F,
                register => self.read(register),
            };
            // The first register that shows a sensor is the one with half degrees.
            if newer && seen & 1 << sensor != 0 {
                continue;
            }
            let value = Some(0.5 * f32::from(halves)).filter(|v| (-55.0..=125.0).contains(v));
            if !newer || value.is_some() {
                seen |= 1u64.wrapping_shl(sensor.into());
            }
            for (place, reading) in sources.iter().zip(&mut self.readings.temperatures) {
                if place.sensor == sensor {
                    *reading = value;
                }
            }
        }
        for (i, source) in sources.iter().enumerate() {
            if source.alternate != 0 && seen & 1 << source.sensor == 0 {
                let value = f32::from(self.read(source.alternate) as i8);
                self.readings.temperatures[i] = (value > 0.0 && value <= 125.0).then_some(value);
            }
        }
    }

    fn fan(&self, register: u16) -> Option<f32> {
        let (high, low) = (self.read(register), self.read(register + 1));
        let speed = u16::from_be_bytes([high, low]);
        match self.chip {
            NCT6771F => return Some(if speed > 20 { speed.into() } else { 0.0 }),
            NCT6776F | NCT610XD => return Some(if speed > 164 { speed.into() } else { 0.0 }),
            _ if self.is_668x() && register != FAN_TIME_668X => return Some(speed.into()),
            NCT6687D if (high, low) == (0xFF, 0xF8) => return Some(0.0),
            _ => {}
        }
        match u16::from(high) << 5 | u16::from(low & 0x1F) {
            0x1FFF.. => Some(0.0),
            time @ 0x15.. => Some(1.35e6 / f32::from(time)),
            _ => None,
        }
    }
}

impl Monitor for Nuvoton {
    fn chip(&self) -> Chip {
        self.chip
    }

    fn readings(&self) -> &Readings {
        &self.readings
    }

    fn update(&mut self) {
        if self.layout.voltages.is_empty() {
            return;
        }
        self.unlock();
        for i in 0..self.layout.voltages.len() {
            self.readings.voltages[i] = self.voltage(i);
        }
        self.update_temperatures();
        for (i, &register) in self.layout.fans.iter().enumerate() {
            self.readings.fans[i] = self.fan(register);
        }
        for (i, &register) in self.layout.controls.iter().enumerate() {
            let percent = f32::from(self.read(register)) / 2.55;
            self.readings.controls[i] = Some(if self.is_668x() { percent.round_ties_even() } else { percent });
        }
    }
}
