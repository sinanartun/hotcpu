// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Lpc/LpcIO.cs).

//! Finds out which monitoring chip is behind a configuration port.

use std::time::Duration;

use super::Monitor;
use super::boards::Board;
use super::chip::Chip::{self, *};
use super::fintek::Fintek;
use super::ite::Ite;
use super::nuvoton::Nuvoton;
use super::port::Port;
use super::winbond::Winbond;

const CHIP_ID: u8 = 0x20;
const ADDRESS: u8 = 0x60;

/// Hold the ISA bus lock while calling this.
pub fn detect(port: Box<dyn Port>, board: &Board) -> Option<Box<dyn Monitor>> {
    port.enter_winbond();
    let id = port.config_word(CHIP_ID);
    if let Some((chip, device)) = winbond_nuvoton_fintek(id, board) {
        return open_winbond_nuvoton_fintek(port, chip, device);
    }
    if !matches!(id >> 8, 0 | 0xFF) {
        port.exit_winbond();
    }
    detect_ite(port)
}

/// The chip, and the number of the part of it that measures.
fn winbond_nuvoton_fintek(id: u16, board: &Board) -> Option<(Chip, u8)> {
    let nova = board.model == "X870E_NOVA_WIFI";
    let msi_800 = || {
        let product = board.product.to_ascii_uppercase();
        board.maker == "MSI" && ["B840", "B850", "X870", "Z890"].iter().any(|chipset| product.contains(chipset))
    };
    let fintek = match id {
        0x0507 => return Some((F71858, 0x02)),
        0x0541 => Some(F71882),
        0x0601 => Some(F71862),
        0x0723 => Some(F71889F),
        0x0814 => Some(F71869),
        0x0901 => Some(F71808E),
        0x0909 => Some(F71889ED),
        0x1005 => Some(F71889AD),
        // The second one is the F71811, which LibreHardwareMonitor treats as the same chip.
        0x1007 | 0x1118 => Some(F71869A),
        0x1106 => Some(F71878AD),
        _ => None,
    };
    if let Some(chip) = fintek {
        return Some((chip, 0x04));
    }
    let chip = match id {
        0x5217 | 0x523A | 0x5241 => W83627HF,
        0x8280..=0x828F => W83627THF,
        0x8541 => W83687THF,
        0x8850..=0x886F => W83627EHF,
        0xA020..=0xA02F => W83627DHG,
        0xA510..=0xA51F => W83667HG,
        0xB070..=0xB07F => W83627DHGP,
        0xB350..=0xB35F => W83667HGB,
        0xB470..=0xB47F => NCT6771F,
        0xC330..=0xC33F => NCT6776F,
        0xC450..=0xC45F => NCT610XD,
        0xC560..=0xC56F => NCT6779D,
        0xC732 => NCT6683D,
        0xC803 => NCT6791D,
        0xC911 => NCT6792D,
        0xC913 => NCT6792DA,
        0xD121 => NCT6793D,
        0xD352 => NCT6795D,
        0xD423 => NCT6796D,
        0xD42A if nova => NCT5585D,
        0xD42A => NCT6796DR,
        0xD42B => NCT6798D,
        0xD440 | 0xD441 => NCT6686D,
        0xD451 => NCT6797D,
        0xD592 if msi_800() => NCT6687DR,
        0xD592 => NCT6687D,
        0xD802 if nova => NCT6796DS,
        0xD802 => NCT6799D,
        0xD806 => NCT6701D,
        _ => return None,
    };
    Some((chip, 0x0B))
}

fn open_winbond_nuvoton_fintek(port: Box<dyn Port>, chip: Chip, device: u8) -> Option<Box<dyn Monitor>> {
    port.find_registers();
    port.select(device);
    let address = read_address(port.as_ref(), ADDRESS);
    let vendor = port.config_word(0x23);
    let can_lock = matches!(
        chip,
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
            | NCT6701D
    );
    if can_lock && address.is_some() {
        port.unlock_nuvoton();
    }
    port.exit_winbond();

    // Some Fintek chips give the address of the first register instead.
    let address = address.map(|a| if a & 7 == 5 { a & 0xFFF8 } else { a }).filter(|&a| usable(a))?;
    Some(match chip {
        W83627DHG | W83627DHGP | W83627EHF | W83627HF | W83627THF | W83667HG | W83667HGB | W83687THF => {
            Box::new(Winbond::new(port, chip, address))
        }
        F71858 | F71862 | F71869 | F71878AD | F71869A | F71882 | F71889AD | F71889ED | F71889F | F71808E => {
            if vendor != 0x1934 {
                return None;
            }
            Box::new(Fintek::new(port, chip, address))
        }
        _ => Box::new(Nuvoton::new(port, chip, address)),
    })
}

fn detect_ite(port: Box<dyn Port>) -> Option<Box<dyn Monitor>> {
    // An IT8792 that is already open must be left that way: opened twice, it calls itself 0x8883.
    let mut id = if port.number() == 0x4E { port.config_word(CHIP_ID) } else { 0xFFFF };
    if id == 0xFFFF {
        port.enter_ite();
        id = port.config_word(CHIP_ID);
    }
    let chip = match id {
        0x8613 => IT8613E,
        0x8620 => IT8620E,
        0x8625 => IT8625E,
        0x8628 => IT8628E,
        0x8631 => IT8631E,
        0x8638 => IT8638E,
        0x8655 => IT8655E,
        0x8665 => IT8665E,
        0x8686 => IT8686E,
        0x8688 => IT8688E,
        0x8689 => IT8689E,
        0x8695 => IT87952E,
        0x8696 => IT8696E,
        0x8705 => IT8705F,
        0x8712 => IT8712F,
        0x8716 => IT8716F,
        0x8718 => IT8718F,
        0x8720 => IT8720F,
        0x8721 => IT8721F,
        0x8726 => IT8726F,
        0x8728 => IT8728F,
        0x8733 => IT8792E,
        0x8771 => IT8771E,
        0x8772 => IT8772E,
        0x8790 => IT8790E,
        0 | 0xFFFF => return None,
        _ => {
            port.exit_ite();
            return None;
        }
    };
    port.find_registers();
    port.select(0x04);
    let address = read_address(port.as_ref(), ADDRESS);
    let version = port.config(0x22) & 0x0F;
    let (gpio_device, gpio_register) = if chip == IT8705F { (0x05, ADDRESS) } else { (0x07, ADDRESS + 2) };
    port.select(gpio_device);
    let gpio = read_address(port.as_ref(), gpio_register);
    port.exit_ite();

    let (address, gpio) = (address.filter(|&a| usable(a))?, gpio.filter(|&a| usable(a))?);
    Some(Box::new(Ite::new(port, chip, address, gpio, version)))
}

/// None when it is not the same twice, because another program is using the port.
fn read_address(port: &dyn Port, register: u8) -> Option<u16> {
    let address = port.config_word(register);
    std::thread::sleep(Duration::from_millis(1));
    (port.config_word(register) == address).then_some(address)
}

fn usable(address: u16) -> bool {
    address >= 0x100 && address & 0xF007 == 0
}
