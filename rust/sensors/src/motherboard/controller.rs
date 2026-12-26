// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Lpc/EC).

//! The embedded controller, a small computer on the motherboard. ASUS connects some sensors of
//! its better boards to it, and Framework all sensors of its laptops.

use crate::sensors::Kind;

const CONTROLLERS: &str = include_str!("controllers.txt");

/// What `offset` is in the memory of a Framework laptop's controller, in °C.
const FRAMEWORK_OFFSET: f32 = 200.0 - 273.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub name: String,
    pub kind: Kind,
    /// The upper byte is the bank.
    pub register: u16,
    pub bytes: usize,
    /// What it shows when nothing is connected.
    blank: Option<i32>,
    little_endian: bool,
    offset: f32,
}

impl Source {
    pub fn value(&self, data: &[u8]) -> Option<f32> {
        let raw = match *data {
            // Framework's count from -73 °C, without a sign.
            [byte] if self.kind == Kind::Temperature && self.offset == 0.0 => i32::from(byte as i8),
            [byte] => byte.into(),
            [low, high] if self.little_endian => u16::from_le_bytes([low, high]).into(),
            [high, low] => i16::from_be_bytes([high, low]).into(),
            _ => return None,
        };
        if Some(raw) == self.blank {
            return None;
        }
        let factor = match self.kind {
            Kind::Voltage => 0.001,
            Kind::Flow => 60.0 / 42.0,
            _ => 1.0,
        };
        Some(raw as f32 * factor + self.offset)
    }
}

/// The sensors behind the controller of an ASUS motherboard, sorted by register.
pub fn asus(model: &str) -> Vec<Source> {
    let mut family = Vec::new();
    for line in CONTROLLERS.lines() {
        if line.starts_with('[') {
            family.clear();
        } else if let Some(board) = line.strip_prefix("= ") {
            let mut words = board.split(' ');
            if words.next() == Some(model) {
                let mut sources: Vec<Source> = words
                    .filter_map(|key| family.iter().find(|(name, _)| *name == key))
                    .map(|(_, source): &(&str, Source)| source.clone())
                    .collect();
                sources.sort_by_key(|source| source.register);
                return sources;
            }
        } else if !line.starts_with('#') {
            family.extend(parse(line));
        }
    }
    Vec::new()
}

fn parse(line: &str) -> Option<(&str, Source)> {
    let mut parts = line.splitn(5, ' ');
    let (key, register, bytes, kind, name) =
        (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let (name, blank) = name.split_once(" blank ").unwrap_or((name, ""));
    let source = Source {
        name: name.into(),
        kind: match kind {
            "temperature" => Kind::Temperature,
            "voltage" => Kind::Voltage,
            "current" => Kind::Current,
            "flow" => Kind::Flow,
            _ => Kind::Fan,
        },
        register: u16::from_str_radix(register.strip_prefix("0x")?, 16).ok()?,
        bytes: bytes.parse().ok()?,
        blank: blank.parse().ok(),
        little_endian: false,
        offset: 0.0,
    };
    Some((key, source))
}

/// Framework's laptops with this kind of controller.
pub fn is_framework(model: &str) -> bool {
    const MODELS: [&str; 14] = [
        "FRANMDCP05",
        "FRANMDCP07",
        "FRANMECP02",
        "FRANMECP05",
        "FRANMECP06",
        "FRANMZCP07",
        "FRANMZCP09",
        "FRANMFCP02",
        "FRANMFCP06",
        "FRAPMACP03",
        "FRAPMACP05",
        "FRANMGCP05",
        "FRANMGCP07",
        "FRANMGCP09",
    ];
    MODELS.contains(&model)
}

/// The sensors that the controller's memory says it has. `memory` is its first 32 bytes, `name`
/// asks the controller for the name of a temperature sensor.
pub fn framework(memory: &[u8; 32], name: impl Fn(u8) -> String) -> Vec<Source> {
    const FANS: usize = 0x10;
    const SECOND_TEMPERATURES: usize = 0x18;
    const NONE: u8 = 0xFF;
    let temperatures = |first: usize, count: usize, number: usize| {
        let present = memory[first..first + count].iter().take_while(|&&value| value != NONE).count();
        (0..present).map(move |i| (first + i, number + i))
    };
    let temperature = |(register, number): (usize, usize)| Source {
        name: name(number as u8),
        kind: Kind::Temperature,
        register: register as u16,
        bytes: 1,
        blank: Some(NONE.into()),
        little_endian: false,
        offset: FRAMEWORK_OFFSET,
    };
    let fans = memory[FANS..SECOND_TEMPERATURES].as_chunks::<2>().0.iter().take_while(|&&fan| fan != [NONE; 2]);
    let fans = (0..fans.count()).map(|i| Source {
        name: format!("Fan {}", i + 1),
        kind: Kind::Fan,
        register: (FANS + 2 * i) as u16,
        bytes: 2,
        blank: Some(0xFFFF),
        little_endian: true,
        offset: 0.0,
    });
    let mut sources: Vec<_> = temperatures(0, FANS, 0).map(temperature).collect();
    sources.extend(fans);
    sources.extend(temperatures(SECOND_TEMPERATURES, 8, FANS).map(temperature));
    sources
}

#[cfg(windows)]
pub use access::Controller;

#[cfg(windows)]
mod access {
    use std::cell::Cell;
    use std::time::Duration;

    use super::{Source, asus, framework, is_framework};
    use crate::lock::Lock;
    use crate::motherboard::boards::Board;
    use crate::pawnio::Module;
    use crate::sensors::{Key, SensorList};

    enum Way {
        /// The ports that the ACPI standard describes.
        Acpi,
        /// The memory window of controllers with Chrome OS' firmware.
        ChromeOs,
    }

    pub struct Controller {
        module: Module,
        way: Way,
        lock: Lock,
        sources: Vec<(Source, Key)>,
        sensors: SensorList,
    }

    impl Controller {
        /// None for a motherboard without such sensors, and without PawnIO or Administrator rights.
        pub fn open(board: &Board) -> Option<Self> {
            let lock = Lock::controller();
            let (module, way, found);
            if is_framework(board.model) {
                module = Module::load(include_bytes!("../../modules/LpcCrOSEC.bin")).ok()?;
                let _guard = lock.wait(1000)?;
                let mut memory = [0; 4];
                module.run("ioctl_ec_readmem", &[0, 32], &mut memory).ok()?;
                let mut bytes = [0; 32];
                bytes
                    .iter_mut()
                    .zip(memory.iter().flat_map(|part| part.to_le_bytes()))
                    .for_each(|(to, from)| *to = from);
                way = Way::ChromeOs;
                found = framework(&bytes, |number| {
                    sensor_name(&module, number).unwrap_or_else(|| format!("Temp {number}"))
                });
            } else {
                found = asus(board.model);
                if found.is_empty() {
                    return None;
                }
                module = Module::load(include_bytes!("../../modules/LpcACPIEC.bin")).ok()?;
                way = Way::Acpi;
            }

            let mut sensors = SensorList::new("Embedded Controller", "/lpc/ec".into());
            let mut sources: Vec<(Source, Key)> = Vec::new();
            for source in found {
                let index = sources.iter().filter(|(other, _)| other.kind == source.kind).count();
                let key = sensors.add(&source.name, index, source.kind);
                sensors.show(key);
                sources.push((source, key));
            }
            Some(Self { module, way, lock, sources, sensors })
        }

        pub fn read(&mut self) -> &SensorList {
            let Some(_guard) = self.lock.wait(10) else { return &self.sensors };
            let bytes = |source: &Source| source.register..source.register + source.bytes as u16;
            let registers: Vec<u16> = self.sources.iter().flat_map(|(source, _)| bytes(source)).collect();
            let data = match self.way {
                Way::Acpi => Acpi { module: &self.module, failures: Cell::new(0) }.read(&registers),
                Way::ChromeOs => registers
                    .iter()
                    .map(|&register| {
                        let mut output = [0];
                        _ = self.module.run("ioctl_ec_readmem", &[register.into(), 1], &mut output);
                        output[0] as u8
                    })
                    .collect(),
            };
            let mut rest = &data[..];
            for (source, key) in &self.sources {
                let (own, after) = rest.split_at(source.bytes);
                self.sensors.set_or_clear(*key, source.value(own));
                rest = after;
            }
            &self.sensors
        }
    }

    fn sensor_name(module: &Module, number: u8) -> Option<String> {
        const GET_TEMPERATURE_SENSOR: u64 = 0x0070;
        const ANSWER: u64 = 33;
        let mut input = [0; 38];
        input[..5].copy_from_slice(&[0, GET_TEMPERATURE_SENSOR, 1, ANSWER, number.into()]);
        let mut output = [0; 6];
        module.run("ioctl_ec_command", &input, &mut output).ok()?;
        if (output[0] as i64) < 0 {
            return None;
        }
        let name: Vec<u8> = output[1..5].iter().flat_map(|part| part.to_le_bytes()).take_while(|&b| b != 0).collect();
        Some(name.into_iter().map(char::from).collect())
    }

    /// Chapter 12 of the ACPI specification.
    struct Acpi<'a> {
        module: &'a Module,
        failures: Cell<u32>,
    }

    impl Acpi<'_> {
        const COMMAND: u8 = 0x66;
        const DATA: u8 = 0x62;
        const READ: u8 = 0x80;
        const WRITE: u8 = 0x81;
        const ANSWER_READY: u8 = 0x01;
        const BUSY: u8 = 0x02;
        const BANK: u8 = 0xFF;
        const TRIES: u32 = 5;
        const LONG_WAIT: u32 = 50;

        /// The registers have to be sorted by bank.
        fn read(&self, registers: &[u16]) -> Vec<u8> {
            let previous = self.switch_bank(0);
            let mut bank = 0;
            let mut values = Vec::new();
            for register in registers {
                let [wanted, register] = register.to_be_bytes();
                if wanted > bank {
                    self.switch_bank(wanted);
                    bank = wanted;
                }
                values.push(self.get(register));
            }
            self.switch_bank(previous);
            values
        }

        fn switch_bank(&self, bank: u8) -> u8 {
            let previous = self.get(Self::BANK);
            _ = (0..Self::TRIES).find(|_| self.try_set(Self::BANK, bank).is_some());
            previous
        }

        fn get(&self, register: u8) -> u8 {
            (0..Self::TRIES).find_map(|_| self.try_get(register)).unwrap_or(0)
        }

        fn try_get(&self, register: u8) -> Option<u8> {
            self.send(Self::COMMAND, Self::READ)?;
            self.send(Self::DATA, register)?;
            self.wait_until_free()?;
            self.wait_for_answer()?;
            Some(self.port(Self::DATA))
        }

        fn try_set(&self, register: u8, value: u8) -> Option<()> {
            self.send(Self::COMMAND, Self::WRITE)?;
            self.send(Self::DATA, register)?;
            self.send(Self::DATA, value)
        }

        fn send(&self, port: u8, value: u8) -> Option<()> {
            self.wait_until_free()?;
            _ = self.module.run("ioctl_pio_write", &[port.into(), value.into()], &mut []);
            Some(())
        }

        fn port(&self, port: u8) -> u8 {
            let mut output = [0];
            _ = self.module.run("ioctl_pio_read", &[port.into()], &mut output);
            output[0] as u8
        }

        fn wait_for(&self, tries: u32, ready: impl Fn(u8) -> bool) -> Option<()> {
            for _ in 0..tries {
                if ready(self.port(Self::COMMAND)) {
                    return Some(());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            None
        }

        fn wait_until_free(&self) -> Option<()> {
            self.wait_for(Self::LONG_WAIT, |status| status & Self::BUSY == 0)
        }

        /// Some ASUS boards never say that the answer is ready. There it counts that the
        /// controller is no longer busy, and after enough failures it is not waited for at all.
        fn wait_for_answer(&self) -> Option<()> {
            const ENOUGH_FAILURES: u32 = 20;
            if self.failures.get() > ENOUGH_FAILURES {
                return Some(());
            }
            let answer = self
                .wait_for(Self::TRIES, |status| status & Self::ANSWER_READY != 0)
                .or_else(|| self.wait_until_free());
            self.failures.set(if answer.is_some() { 0 } else { self.failures.get() + 1 });
            answer
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asus_sensors_are_sorted_by_register() {
        let sources = asus("ROG_MAXIMUS_Z790_HERO");
        let list: Vec<_> = sources.iter().map(|s| (s.name.as_str(), s.register, s.bytes)).collect();
        assert_eq!(
            list,
            [
                ("VRM", 0x033, 1),
                ("CPU Optional Fan", 0x0B0, 2),
                ("Water Flow", 0x0BE, 2),
                ("Water In", 0x100, 1),
                ("Water Out", 0x101, 1),
                ("T Sensor", 0x109, 1),
            ]
        );
        assert_eq!(sources[0].value(&[45]), Some(45.0));
        assert_eq!(sources[1].value(&[0x04, 0xB0]), Some(1200.0));
        assert_eq!(sources[2].value(&[0, 42]), Some(60.0));
        assert_eq!(sources[5].value(&[(-40i8) as u8]), None);
        assert!(asus("Unknown").is_empty());
    }

    #[test]
    fn framework_laptops_describe_their_sensors() {
        let mut memory = [0xFF; 32];
        memory[..2].copy_from_slice(&[113, 118]);
        memory[0x10..0x12].copy_from_slice(&2400u16.to_le_bytes());
        memory[0x18] = 120;
        let sources = framework(&memory, |number| format!("sensor {number}"));
        let names: Vec<_> = sources.iter().map(|s| (s.name.as_str(), s.register)).collect();
        assert_eq!(names, [("sensor 0", 0), ("sensor 1", 1), ("Fan 1", 0x10), ("sensor 16", 0x18)]);
        assert_eq!(sources[0].value(&[113]), Some(40.0));
        assert_eq!(sources[0].value(&[0xFF]), None);
        assert_eq!(sources[2].value(&memory[0x10..0x12]), Some(2400.0));
        assert_eq!(sources[2].value(&[0xFF, 0xFF]), None);
    }

    #[test]
    fn every_motherboard_in_the_list_is_complete() {
        for line in CONTROLLERS.lines().filter_map(|line| line.strip_prefix("= ")) {
            let (model, keys) = line.split_once(' ').unwrap();
            assert_eq!(asus(model).len(), keys.split(' ').count(), "{model}");
            assert!(include_str!("models.txt").lines().any(|l| l.split(' ').next() == Some(model)), "{model}");
        }
    }
}
