// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Motherboard.cs and SuperIOHardware.cs).

//! Voltages, temperatures and fans that the motherboard measures. Needs the PawnIO driver and
//! Administrator rights. Fans are only read, never controlled.

pub mod boards;
pub mod chip;
pub mod controller;
pub mod detect;
mod fintek;
pub mod ipmi;
mod ite;
mod nuvoton;
pub mod port;
mod winbond;

use crate::sensors::{Key, Kind, SensorList};
use boards::{Board, Input, wiring};
use chip::Chip;

/// The inputs of a monitoring chip by their number. None: nothing is connected.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Readings {
    pub voltages: Vec<Option<f32>>,
    pub temperatures: Vec<Option<f32>>,
    pub fans: Vec<Option<f32>>,
    pub controls: Vec<Option<f32>>,
}

fn empty(length: usize) -> Vec<Option<f32>> {
    vec![None; length]
}

/// A monitoring chip. Hold the ISA bus lock while calling anything but `chip` and `readings`.
pub trait Monitor {
    fn chip(&self) -> Chip;
    fn update(&mut self);
    fn readings(&self) -> &Readings;

    /// Eight pins of the chip that a motherboard can use as it likes.
    fn gpio(&self, _index: u16) -> Option<u8> {
        None
    }

    fn set_gpio(&self, _index: u16, _value: u8) {}
}

/// A monitoring chip with the names that its inputs have on this motherboard.
pub struct Monitored {
    chip: Box<dyn Monitor>,
    controls: Vec<(Input, Key)>,
    voltages: Vec<(Input, Key)>,
    temperatures: Vec<(Input, Key)>,
    fans: Vec<(Input, Key)>,
    sensors: SensorList,
    msi_x570: bool,
    shared_fan: Option<SharedFan>,
}

impl Monitored {
    /// `number` counts the chips of the same kind.
    pub fn new(chip: Box<dyn Monitor>, board: &Board, number: usize) -> Self {
        let kind = chip.chip();
        let wiring = wiring(kind, board, number > 0);
        let mut sensors = SensorList::new(kind.name(), format!("/lpc/{}/{number}", kind.id()));
        let mut add = |inputs: Vec<Input>, kind, count| -> Vec<_> {
            let inputs = inputs.into_iter().filter(|input| input.index < count);
            inputs.map(|input| (sensors.add(&input.name, input.index, kind), input)).map(|(k, i)| (i, k)).collect()
        };
        let readings = chip.readings();
        let shared_fan = (board.model == "P55_Deluxe").then(SharedFan::reserve).flatten();
        let mut fans = wiring.fans;
        if board.model == "P55_Deluxe" && shared_fan.is_none() {
            fans.truncate(SharedFan::FIRST);
        }
        let controls = add(wiring.controls, Kind::Control, readings.controls.len());
        let voltages = add(wiring.voltages, Kind::Voltage, readings.voltages.len());
        let temperatures = add(wiring.temperatures, Kind::Temperature, readings.temperatures.len());
        let fans = add(fans, Kind::Fan, readings.fans.len());
        controls.iter().for_each(|&(_, key)| sensors.show(key));
        let msi_x570 = board.model == "X570_MS7C35";
        Self { chip, controls, voltages, temperatures, fans, sensors, msi_x570, shared_fan }
    }

    pub fn update(&mut self) {
        self.chip.update();
        let readings = self.chip.readings();
        for (input, key) in &self.voltages {
            if let Some(value) = readings.voltages[input.index] {
                self.sensors.set(*key, input.volts(value));
            }
        }
        for (input, key) in &self.temperatures {
            let mut value = readings.temperatures[input.index];
            if self.msi_x570 && value.is_none() {
                value = match input.index {
                    24 => readings.voltages[6].map(thermistor),
                    25 => readings.voltages[11].map(thermistor),
                    _ => None,
                };
            }
            if let Some(value) = value {
                self.sensors.set(*key, value);
            }
        }
        for (input, key) in &self.fans {
            let speed = match &self.shared_fan {
                Some(shared) => shared.speed(self.chip.as_ref(), input.index),
                None => readings.fans[input.index],
            };
            if let Some(speed) = speed {
                self.sensors.set(*key, speed);
            }
        }
        for (input, key) in &self.controls {
            self.sensors.set_or_clear(*key, readings.controls[input.index]);
        }
        if let Some(shared) = &mut self.shared_fan {
            shared.next(self.chip.as_ref());
        }
    }

    pub fn sensors(&self) -> &SensorList {
        &self.sensors
    }
}

/// One MSI board has thermistors on voltage inputs, with 10 kΩ at 25 °C.
fn thermistor(volts: f32) -> f32 {
    let resistance = 10_000.0 * f64::from(volts) / (2.048 - 1.0);
    let kelvin = 298.15 * 3435.0 / (298.15 * (resistance / 10_000.0).ln() + 3435.0);
    (kelvin - 273.15) as f32
}

/// ASRock's P55 Deluxe has three fans on one input. Pins of the chip select which one it is.
struct SharedFan {
    next: usize,
    /// ASRock's own program uses the same lock.
    #[cfg(windows)]
    _reserved: crate::lock::Owned,
}

impl SharedFan {
    /// The input, and the number of the first of its fans.
    const FIRST: usize = 2;
    const PINS: u16 = 7;
    const SELECT: [u8; 3] = [0x05, 0x03, 0x06];

    #[cfg(windows)]
    fn reserve() -> Option<Self> {
        Some(Self { next: 0, _reserved: crate::lock::Lock::asrock().own(10)? })
    }

    #[cfg(not(windows))]
    fn reserve() -> Option<Self> {
        Some(Self { next: 0 })
    }

    fn speed(&self, chip: &dyn Monitor, index: usize) -> Option<f32> {
        if index < Self::FIRST {
            return chip.readings().fans[index];
        }
        let selected = chip.gpio(Self::PINS)? >> 3 & 7;
        (selected == Self::SELECT[index - Self::FIRST]).then(|| chip.readings().fans[Self::FIRST]).flatten()
    }

    fn next(&mut self, chip: &dyn Monitor) {
        if let Some(pins) = chip.gpio(Self::PINS) {
            chip.set_gpio(Self::PINS, pins & 0xC7 | Self::SELECT[self.next] << 3);
            self.next = (self.next + 1) % Self::SELECT.len();
        }
    }
}

#[cfg(windows)]
pub use windows::Motherboard;

#[cfg(windows)]
mod windows {
    use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};

    use super::boards::Board;
    use super::controller::Controller;
    use super::detect::detect;
    use super::ipmi::Bmc;
    use super::port::LpcPort;
    use super::{Monitor, Monitored};
    use crate::Hardware;
    use crate::lock::Lock;
    use crate::sensors::SensorList;

    pub struct Motherboard {
        sensors: SensorList,
        lock: Lock,
        chips: Vec<Monitored>,
        controller: Option<Controller>,
        bmc: Option<Bmc>,
    }

    impl Motherboard {
        pub fn open() -> Self {
            let board = Board::from_bios(&bios_tables());
            let lock = Lock::isa();
            let mut found: Vec<Box<dyn Monitor>> = Vec::new();
            if let Some(_guard) = lock.wait(1000) {
                for number in [0x2E, 0x4E] {
                    found.extend(LpcPort::open(number).and_then(|port| detect(Box::new(port), &board)));
                }
            }
            // At most two, so chips of the same kind are always next to each other.
            let same = found.len() == 2 && found[0].chip() == found[1].chip();
            let chips = found.into_iter().enumerate();
            let chips = chips.map(|(i, chip)| Monitored::new(chip, &board, if same { i } else { 0 })).collect();
            Self {
                sensors: SensorList::new(&board.name(), "/motherboard".into()),
                lock,
                chips,
                bmc: Bmc::open(board.maker),
                controller: Controller::open(&board),
            }
        }

        pub fn read(&mut self) -> Vec<Hardware> {
            const ICON: &str = "🖥️";
            const TYPE: &str = "Motherboard";
            if let Some(_guard) = self.lock.wait(10) {
                self.chips.iter_mut().for_each(Monitored::update);
            }
            // HotCPU shows the sensors of all chips under the motherboard's name.
            let mut hardware = self.sensors.hardware(ICON, TYPE);
            let bmc = self.bmc.as_mut().map(Bmc::read);
            let controller = self.controller.as_mut().map(Controller::read);
            for sensors in self.chips.iter().map(Monitored::sensors).chain(bmc).chain(controller) {
                hardware.sensors.extend(sensors.hardware(ICON, TYPE).sensors);
            }
            Vec::from_iter((!hardware.sensors.is_empty()).then_some(hardware))
        }
    }

    fn bios_tables() -> Vec<u8> {
        // SAFETY: without a buffer this only returns the size.
        let size = unsafe { GetSystemFirmwareTable(RSMB, 0, None) };
        let mut tables = vec![0; size as usize];
        // SAFETY: the slice carries its own length.
        let written = unsafe { GetSystemFirmwareTable(RSMB, 0, Some(&mut tables)) };
        tables.truncate(written as usize);
        tables
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;

    use super::boards::Board;
    use super::detect::detect;
    use super::port::Port;
    use super::*;

    /// A chip with the registers that a test gives it.
    #[derive(Default)]
    struct Fake {
        config: HashMap<u8, u16>,
        registers: RefCell<HashMap<u16, u8>>,
        /// Whether register 0x4E selects the upper byte of the others.
        banks: bool,
        page: Cell<u8>,
        index: Cell<u8>,
        answer: Cell<u8>,
    }

    const ADDRESS: u16 = 0x290;

    impl Fake {
        fn register(&self) -> u16 {
            u16::from_be_bytes([self.page.get(), self.index.get()])
        }
    }

    impl Port for Rc<Fake> {
        fn number(&self) -> u16 {
            0x2E
        }

        fn read(&self, port: u16) -> u8 {
            match port - ADDRESS {
                4 => self.answer.get(),
                5 => self.index.get(),
                6 => self.registers.borrow().get(&self.register()).copied().unwrap_or(0),
                _ => 0,
            }
        }

        fn write(&self, port: u16, value: u8) {
            match port {
                0x294 if value == 0xFF => self.page.set(0),
                0x294 => self.page.set(value),
                0x295 => self.index.set(value),
                0x296 if self.banks && self.index.get() == 0x4E => self.page.set(value),
                0x296 => _ = self.registers.borrow_mut().insert(self.register(), value),
                _ => {}
            }
        }

        fn config(&self, register: u8) -> u8 {
            self.config_word(register) as u8
        }

        fn config_word(&self, register: u8) -> u16 {
            self.config.get(&register).copied().unwrap_or(0)
        }

        fn set_config(&self, _register: u8, _value: u8) {}

        fn find_registers(&self) {}
    }

    fn read(fake: &Rc<Fake>, board: &Board) -> Vec<(String, f32)> {
        let chip = detect(Box::new(Rc::clone(fake)), board).expect("a known chip");
        let mut chip = Monitored::new(chip, board, 0);
        chip.update();
        let sensors = chip.sensors().hardware("", "").sensors;
        sensors.into_iter().map(|s| (s.id, s.value)).collect()
    }

    fn sent(expected: &[(&str, f32)]) -> Vec<(String, f32)> {
        expected.iter().map(|&(id, value)| (id.into(), value)).collect()
    }

    #[test]
    fn nuvoton_chip_with_banks() {
        let registers = HashMap::from([
            (0x804F, 0x5C),
            (0x004F, 0xA3),
            // 1.2 V, 12.144 V (divided by 56 and 10), 3.296 V (34 and 34)
            (0x480, 150),
            (0x481, 230),
            (0x483, 206),
            // CPUTIN shows SYSTIN at 35.5 °C, which is the motherboard on this board.
            (0x075, 35),
            (0x076, 0x80),
            (0x200, 1),
            // SYSTIN's own register says 90 °C, but the sensor was seen before.
            (0x077, 90),
            (0x300, 1),
            // 1.35 million / 1000 = 1350 RPM on the CPU fan
            (0x4B2, 1000u16.to_be_bytes()[1] >> 5 | (1000u16 >> 5) as u8),
            (0x4B3, 1000u16 as u8 & 0x1F),
            (0x4B0, 0xFF),
            (0x4B1, 0x1F),
            (0x003, 128),
        ]);
        let fake = Rc::new(Fake {
            config: HashMap::from([(0x20, 0xD802), (0x60, ADDRESS)]),
            registers: registers.into(),
            banks: true,
            ..Fake::default()
        });
        let board = Board::new("ASRock", "X870E Taichi");
        let values = read(&fake, &board);
        let value = |id: &str| values.iter().find(|(i, _)| i == id).map(|(_, v)| *v);
        assert_eq!(value("/lpc/nct6799d/0/voltage/0"), Some(1.2));
        assert_eq!(value("/lpc/nct6799d/0/voltage/1"), Some(0.008 * 230.0 + 0.008 * 230.0 * 56.0 / 10.0));
        assert_eq!(value("/lpc/nct6799d/0/voltage/3"), Some(0.008 * 206.0 * 2.0));
        assert_eq!(value("/lpc/nct6799d/0/temperature/2"), Some(35.5));
        assert_eq!(value("/lpc/nct6799d/0/fan/1"), Some(1350.0));
        assert_eq!(value("/lpc/nct6799d/0/fan/0"), Some(0.0));
        assert_eq!(value("/lpc/nct6799d/0/control/1"), Some(128.0 / 2.55));
        // The controls are first, in the order of the motherboard's list.
        assert_eq!(values[0].0, "/lpc/nct6799d/0/control/1");
    }

    #[test]
    fn nuvoton_chip_that_is_a_computer() {
        let fake = Rc::new(Fake {
            config: HashMap::from([(0x20, 0xD441), (0x60, ADDRESS)]),
            registers: HashMap::from([
                (0x100, 52),
                (0x101, 0x80),
                (0x104, 47),
                (0x140, 0x04),
                (0x141, 0xB0),
                (0x160, 102),
            ])
            .into(),
            answer: Cell::new(0xFF),
            ..Fake::default()
        });
        let values = read(&fake, &Board::new("ASRock", "X870E Taichi"));
        let expected = [
            ("/lpc/nct6686d/0/control/0", 40.0),
            ("/lpc/nct6686d/0/control/1", 0.0),
            ("/lpc/nct6686d/0/control/2", 0.0),
            ("/lpc/nct6686d/0/temperature/0", 52.5),
            ("/lpc/nct6686d/0/temperature/2", 47.0),
            ("/lpc/nct6686d/0/fan/0", 1200.0),
            ("/lpc/nct6686d/0/fan/1", 0.0),
            ("/lpc/nct6686d/0/fan/2", 0.0),
        ];
        assert_eq!(values, sent(&expected));
        assert_eq!(fake.registers.borrow()[&0x180], 0x80);
    }

    #[test]
    fn ite_chip() {
        let fake = Rc::new(Fake {
            config: HashMap::from([(0x20, 0x8688), (0x60, ADDRESS), (0x62, 0xA00)]),
            registers: HashMap::from([
                (0x58, 0x90),
                (0x00, 0x10),
                (0x0C, 0xFF),
                (0x20, 100),
                (0x29, 41),
                (0x2A, 0x80),
                (0x0D, 0x32),
                (0x18, 0x02),
                (0x63, 51),
                (0x16, 0x80),
            ])
            .into(),
            ..Fake::default()
        });
        let board = Board::new("Gigabyte Technology Co., Ltd.", "X570 AORUS MASTER");
        assert_eq!((board.maker, board.model), ("Gigabyte", "X570_AORUS_MASTER"));
        let values = read(&fake, &board);
        let value = |id: &str| values.iter().find(|(i, _)| i == id).map(|(_, v)| *v);
        assert_eq!(value("/lpc/it8688e/0/voltage/0"), Some(0.012 * 100.0));
        assert_eq!(value("/lpc/it8688e/0/temperature/0"), Some(41.0));
        assert_eq!(value("/lpc/it8688e/0/temperature/1"), None);
        assert_eq!(value("/lpc/it8688e/0/fan/0"), Some(1.35e6 / (0x232 * 2) as f32));
        assert_eq!(value("/lpc/it8688e/0/control/0"), Some(20.0));
        assert_eq!(value("/lpc/it8688e/0/control/1"), None);
    }

    #[test]
    fn thermistors_have_10_kiloohm_at_25_degrees() {
        assert!((thermistor(1.048) - 25.0).abs() < 0.01);
        assert!(thermistor(0.5) > 40.0);
    }
}
