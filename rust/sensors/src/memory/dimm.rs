// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Memory/DimmMemory.cs, MemoryGroup.cs) and
// RAMSPDToolkit 1.4.2 (SPD/DDR4Accessor.cs, DDR5Accessor.cs), Copyright (c) 2025 Florian K.

//! The memory modules: temperature, size and timings of DDR4 and DDR5.
//!
//! The only thing ever written to a module is which page of its chip to show.

use std::rc::Rc;
use std::time::{Duration, Instant};

use super::smbus::Bus;
use crate::Hardware;
use crate::sensors::{Key, Kind, SensorList};
use crate::spd::{Details, Generation, celsius, ddr5_write_recovery};

/// The first of the eight addresses where modules can be.
const FIRST_SLOT: u8 = 0x50;

/// Every DDR4 module on the bus listens to this one for page 0, and to the next for page 1.
const DDR4_PAGE: u8 = 0x36;
const DDR4_TEMPERATURE: u8 = 5;

const DDR5_PAGE: u8 = 0x0B;
const DDR5_TEMPERATURE: u8 = 0x31;

/// For what is only read once.
const PATIENT: u32 = 50;

/// The SPD chip of one module.
struct Chip {
    bus: Rc<Bus>,
    slot: u8,
    generation: Generation,
    /// After a page was selected.
    pause: Duration,
}

impl Chip {
    fn find(bus: &Rc<Bus>, slot: u8) -> Option<Self> {
        let _reserved = bus.reserve()?;
        let chip = |generation, pause| Self {
            bus: bus.clone(),
            slot,
            generation,
            pause: Duration::from_secs_f32(pause / 1000.0),
        };
        let address = FIRST_SLOT + slot;

        if bus.answers(DDR4_PAGE) {
            let ddr4 = chip(Generation::Ddr4, 1.0);
            ddr4.select_page(0);
            if matches!(bus.byte(address, 2, 5), Ok(12 | 14 | 16 | 17)) {
                return Some(ddr4);
            }
        }

        let ddr5 = chip(Generation::Ddr5, 1.0);
        // Nothing in this slot.
        bus.byte(address, DDR5_PAGE, 5).ok()?;
        if !ddr5.select_page(0) || bus.byte(address, 0, 5).ok()? != 0x51 || bus.byte(address, 1, 5).ok()? != 0x18 {
            return None;
        }
        let pause = bus.byte(address, 6, PATIENT).map_or(0.0, ddr5_write_recovery);
        Some(chip(Generation::Ddr5, if pause > 0.0 { pause } else { 1.0 }))
    }

    fn address(&self) -> u8 {
        FIRST_SLOT + self.slot
    }

    /// Reserve the bus before this, and until what is on the page was read.
    fn select_page(&self, page: u8) -> bool {
        let written = match self.generation {
            Generation::Ddr4 => self.bus.write(DDR4_PAGE + page, 0, 0xFF),
            Generation::Ddr5 => {
                let selected = self.bus.byte(self.address(), DDR5_PAGE, 5);
                if selected.is_ok_and(|selected| selected & 7 == page) {
                    return true;
                }
                if self.bus.write_protected {
                    self.bus.process_call(self.address(), DDR5_PAGE, page)
                } else {
                    self.bus.write(self.address(), DDR5_PAGE, page)
                }
            }
        };
        std::thread::sleep(self.pause);
        written.is_ok()
    }

    /// One byte of what the maker stored. Zero when it cannot be read.
    fn at(&self, address: u16) -> u8 {
        let (page, offset) = match self.generation {
            Generation::Ddr4 => ((address >> 8) as u8, address as u8),
            // The lower half always shows the registers.
            Generation::Ddr5 => ((address >> 7) as u8, address as u8 | 0x80),
        };
        let Some(_reserved) = self.bus.reserve() else { return 0 };
        self.select_page(page);
        self.bus.byte(self.address(), offset, 5).unwrap_or(0)
    }

    /// A register of the thermometer, which is a chip of its own in DDR4 modules.
    fn thermometer(&self, register: u8, retries: u32) -> Option<u16> {
        let _reserved = self.bus.reserve()?;
        match self.generation {
            Generation::Ddr4 => self.bus.word(0x18 | self.slot, register, retries).ok().map(u16::swap_bytes),
            Generation::Ddr5 => {
                self.select_page(0);
                self.bus.word(self.address(), register, retries).ok()
            }
        }
    }

    fn celsius(&self, register: u8, retries: u32) -> Option<f32> {
        let raw = self.thermometer(register, retries)?;
        // DDR4 has alarm flags above the number.
        Some(celsius(if self.generation == Generation::Ddr4 { raw & 0x0FFF } else { raw }))
    }

    fn has_thermometer(&self) -> bool {
        let Some(_reserved) = self.bus.reserve() else { return false };
        self.select_page(0);
        match self.generation {
            // Some modules have one without saying so.
            Generation::Ddr4 => {
                self.bus.byte(self.address(), 0x0E, 5).is_ok_and(|b| b & 0x80 != 0)
                    || self.bus.answers(0x18 | self.slot)
            }
            // There is one, and it is not switched off.
            Generation::Ddr5 => {
                let register = |register| self.bus.byte(self.address(), register, PATIENT);
                register(5).is_ok_and(|b| b & 2 != 0) && register(0x1A).is_ok_and(|b| b == 0)
            }
        }
    }

    /// Name, number in the identifier and value of what the thermometer says about itself.
    fn limits(&self) -> Vec<(&'static str, usize, Option<f32>)> {
        let limit = |register| self.celsius(register, PATIENT);
        match self.generation {
            Generation::Ddr4 => {
                let resolution = self.thermometer(0, PATIENT).map(|b| 0.5 / f32::from(1u16 << ((b & 0x18) >> 3)));
                vec![
                    ("Temperature Sensor Resolution", 1, resolution),
                    ("Thermal Sensor Low Limit", 2, limit(3)),
                    ("Thermal Sensor High Limit", 3, limit(2)),
                    ("Thermal Sensor Critical Limit", 4, limit(4)),
                ]
            }
            Generation::Ddr5 => vec![
                ("Temperature Sensor Resolution", 1, Some(0.25)),
                ("Thermal Sensor Low Limit", 2, limit(0x1E)),
                ("Thermal Sensor High Limit", 3, limit(0x1C)),
                ("Thermal Sensor Critical Low Limit", 4, limit(0x22)),
                ("Thermal Sensor Critical High Limit", 5, limit(0x20)),
            ],
        }
    }
}

struct Dimm {
    chip: Chip,
    sensors: SensorList,
    temperature: Option<Key>,
    /// In a row.
    failures: u32,
}

impl Dimm {
    fn new(chip: Chip) -> Self {
        let details = Details::read(chip.generation, &mut |address| chip.at(address));
        let slot = chip.slot;
        let name = format!("{} - {} (#{slot})", details.manufacturer.unwrap_or_default(), details.part_number);
        let mut sensors = SensorList::new(&name, format!("/memory/dimm/{slot}"));

        let temperature = chip.has_thermometer().then(|| {
            let key = sensors.add(&format!("DIMM #{slot}"), 0, Kind::Temperature);
            sensors.show(key);
            for (name, index, value) in chip.limits() {
                let key = sensors.add(name, index, Kind::Temperature);
                sensors.set_or_clear(key, value);
            }
            key
        });
        for timing in details.timings {
            let key = sensors.add(timing.name, timing.index, Kind::Timing);
            sensors.set(key, timing.nanoseconds);
        }
        let capacity = sensors.add("Capacity", 50, Kind::Data);
        sensors.set(capacity, details.gigabytes);

        // Other programs expect to find the first page.
        if let Some(_reserved) = chip.bus.reserve() {
            chip.select_page(0);
        }
        Self { chip, sensors, temperature, failures: 0 }
    }

    fn update(&mut self) {
        let Some(key) = self.temperature else { return };
        let register = match self.chip.generation {
            Generation::Ddr4 => DDR4_TEMPERATURE,
            Generation::Ddr5 => DDR5_TEMPERATURE,
        };
        if let Some(value) = self.chip.celsius(register, 12) {
            self.sensors.set(key, value);
            self.failures = 0;
        } else {
            // A busy bus is no reason for a gap, but an old temperature must not stay.
            self.failures += 1;
            if self.failures >= 3 {
                self.sensors.clear(key);
            }
        }
    }
}

pub struct Dimms {
    modules: Vec<Dimm>,
    /// The bus can be busy while Windows starts, so an empty list is tried again a few times.
    tries_left: u32,
    tried: Instant,
}

impl Dimms {
    pub fn open() -> Self {
        Self { modules: find(), tries_left: 4, tried: Instant::now() }
    }

    pub fn read(&mut self, icon: &str) -> Vec<Hardware> {
        if self.modules.is_empty() && self.tries_left > 0 && self.tried.elapsed() >= Duration::from_millis(2500) {
            self.modules = find();
            self.tries_left -= 1;
            self.tried = Instant::now();
        }
        self.modules.iter_mut().for_each(Dimm::update);
        self.modules.iter().map(|module| module.sensors.hardware(icon, "Memory")).collect()
    }
}

fn find() -> Vec<Dimm> {
    let buses = Bus::find().into_iter().map(Rc::new);
    let chips = buses.flat_map(|bus| (0..8).filter_map(move |slot| Chip::find(&bus, slot)));
    chips.map(Dimm::new).collect()
}
