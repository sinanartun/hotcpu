// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Sensor.cs and Hardware.cs).

//! The sensors of one device, with the identifiers LibreHardwareMonitor gives them.

use crate::{Hardware, Sensor, names};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Voltage,
    Current,
    Power,
    Clock,
    Temperature,
    Load,
    Fan,
    Flow,
    Control,
    Factor,
    SmallData,
    Throughput,
    Data,
    Energy,
    Level,
    TimeSpan,
    Timing,
    Noise,
    Conductivity,
    Frequency,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Voltage => "Voltage",
            Self::Current => "Current",
            Self::Power => "Power",
            Self::Clock => "Clock",
            Self::Temperature => "Temperature",
            Self::Load => "Load",
            Self::Fan => "Fan",
            Self::Flow => "Flow",
            Self::Control => "Control",
            Self::Factor => "Factor",
            Self::SmallData => "SmallData",
            Self::Throughput => "Throughput",
            Self::Data => "Data",
            Self::Energy => "Energy",
            Self::Level => "Level",
            Self::TimeSpan => "TimeSpan",
            Self::Timing => "Timing",
            Self::Noise => "Noise",
            Self::Conductivity => "Conductivity",
            Self::Frequency => "Frequency",
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Self::Voltage => "V",
            Self::Current => "A",
            Self::Power => "W",
            Self::Clock => "MHz",
            Self::Temperature => "°C",
            Self::Load | Self::Control | Self::Level => "%",
            Self::Fan => "RPM",
            Self::Flow => "L/h",
            Self::Factor => "x",
            Self::SmallData => "MB",
            Self::Throughput => "B/s",
            Self::Data => "GB",
            Self::Energy => "mWh",
            Self::TimeSpan => "s",
            Self::Timing | Self::Noise | Self::Conductivity | Self::Frequency => "",
        }
    }

    /// Drivers sometimes report nonsense for a sensor the device does not have.
    fn believes(self, value: f32) -> bool {
        value.is_finite()
            && match self {
                Self::Temperature => value > 0.0 && value < 200.0,
                Self::Voltage => (-50.0..=100.0).contains(&value),
                Self::Power => (-100.0..=10_000.0).contains(&value),
                Self::Fan => value <= 50_000.0,
                Self::Load => (-10.0..=200.0).contains(&value),
                Self::Clock => (-100.0..=50_000.0).contains(&value),
                _ => true,
            }
    }
}

/// One sensor of a [`SensorList`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key(usize);

struct Entry {
    name: String,
    kind: Kind,
    id: String,
    value: Option<f32>,
}

pub struct SensorList {
    device: String,
    device_id: String,
    entries: Vec<Entry>,
    /// In the order in which they first had something to show.
    shown: Vec<Key>,
}

impl SensorList {
    /// `id` is the device's identifier, such as `/gpu-nvidia/0`.
    pub fn new(device: &str, id: String) -> Self {
        Self { device: names::simplify_hardware(device), device_id: id, entries: Vec::new(), shown: Vec::new() }
    }

    /// Adds a sensor that stays hidden until [`show`](Self::show) or [`set`](Self::set).
    pub fn add(&mut self, name: &str, index: usize, kind: Kind) -> Key {
        self.entries.push(Entry {
            name: names::clean_sensor(name, &self.device),
            kind,
            id: format!("{}/{}/{index}", self.device_id, kind.name().to_ascii_lowercase()),
            value: None,
        });
        Key(self.entries.len() - 1)
    }

    /// For a sensor whose name says what is happening now. Its identifier stays.
    pub fn rename(&mut self, key: Key, name: &str) {
        self.entries[key.0].name = names::clean_sensor(name, &self.device);
    }

    pub fn show(&mut self, key: Key) {
        if !self.shown.contains(&key) {
            self.shown.push(key);
        }
    }

    pub fn set(&mut self, key: Key, value: f32) {
        self.entries[key.0].value = Some(value);
        self.show(key);
    }

    pub fn clear(&mut self, key: Key) {
        self.entries[key.0].value = None;
    }

    pub fn set_or_clear(&mut self, key: Key, value: Option<f32>) {
        match value {
            Some(value) => self.set(key, value),
            None => self.clear(key),
        }
    }

    pub fn value(&self, key: Key) -> Option<f32> {
        self.entries[key.0].value
    }

    /// How many sensors have been shown so far.
    pub fn shown(&self) -> usize {
        self.shown.len()
    }

    /// The values that make sense, for the answer to HotCPU.
    pub fn hardware(&self, icon: &str, kind: &str) -> Hardware {
        let sensors = self.shown.iter().filter_map(|key| {
            let entry = &self.entries[key.0];
            let value = entry.value.filter(|&v| entry.kind.believes(v))?;
            Some(Sensor {
                name: entry.name.clone(),
                value,
                kind: entry.kind.name(),
                unit: entry.kind.unit(),
                id: entry.id.clone(),
            })
        });
        Hardware { name: self.device.clone(), icon: icon.into(), kind: kind.into(), sensors: sensors.collect() }
    }
}

/// Makes a text usable as one part of an identifier: `PCI#VEN_8086` becomes `PCI%23VEN_8086`.
pub fn escape(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_escaped() {
        assert_eq!(escape(r"\\?\PCI#VEN_8086&DEV_46A6"), "%5C%5C%3F%5CPCI%23VEN_8086%26DEV_46A6");
    }

    #[test]
    fn only_believable_values_are_sent() {
        let mut list = SensorList::new("NVIDIA GeForce RTX 5080", "/gpu-nvidia/0".into());
        let core = list.add("GPU Core", 0, Kind::Temperature);
        let hot_spot = list.add("GPU Hot Spot", 2, Kind::Temperature);
        let memory = list.add("GPU Memory Used", 1, Kind::SmallData);
        let load = list.add("GPU Core", 0, Kind::Load);
        list.set(memory, 512.0);
        list.set(core, 45.5);
        list.set(hot_spot, 0.0);
        list.set(load, f32::INFINITY);

        let hardware = list.hardware("🎮", "GpuNvidia");
        let sent: Vec<_> = hardware.sensors.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.unit)).collect();
        assert_eq!(
            sent,
            [("/gpu-nvidia/0/smalldata/1", "Memory Used", "MB"), ("/gpu-nvidia/0/temperature/0", "Core", "°C")]
        );

        list.clear(core);
        assert_eq!(list.hardware("", "").sensors.len(), 1);
    }
}
