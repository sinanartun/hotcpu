// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Battery).

//! Batteries of the computer itself, not those of a mouse or a UPS.

use windows::Win32::System::Power::*;

use crate::Hardware;
use crate::device::{Device, interfaces};
use crate::sensors::{Key, Kind, SensorList, escape};

const ICON: &str = "🔋";
const GENERIC_READ_WRITE: u32 = 0xC000_0000;

pub struct Batteries(Vec<Battery>);

impl Batteries {
    pub fn open() -> Self {
        Self(interfaces(&GUID_DEVICE_BATTERY).iter().filter_map(|path| Battery::open(path)).collect())
    }

    pub fn read(&mut self) -> Vec<Hardware> {
        if !self.0.iter_mut().all(Battery::update) {
            // Taken out or changed: the number Windows gave it is no longer valid.
            *self = Self::open();
            self.0.iter_mut().for_each(|battery| _ = battery.update());
        }
        self.0.iter().map(|battery| battery.sensors.hardware(ICON, "Battery")).collect()
    }
}

struct Battery {
    device: Device,
    tag: u32,
    full_capacity: Option<f32>,
    sensors: SensorList,
    remaining: Key,
    level: Key,
    voltage: Key,
    current: Key,
    rate: Key,
    time: Key,
    temperature: Key,
}

impl Battery {
    fn open(path: &str) -> Option<Self> {
        let device = Device::open(path, GENERIC_READ_WRITE)?;
        let no_wait = 0u32;
        let tag: u32 = device.ask(IOCTL_BATTERY_QUERY_TAG, &no_wait)?;
        let info: BATTERY_INFORMATION = query(&device, tag, BatteryInformation)?;
        if info.Capabilities & BATTERY_SYSTEM_BATTERY == 0 {
            return None;
        }
        let name = query::<[u16; 100]>(&device, tag, BatteryDeviceName).unwrap_or([0; 100]);
        let name = String::from_utf16_lossy(name.split(|&c| c == 0).next().unwrap_or_default());

        let id = format!("/battery/{}", escape(&format!("{}_{tag}", name.replace(' ', "-"))));
        let mut sensors = SensorList::new(&name, id);
        let designed = sensors.add("Designed Capacity", 0, Kind::Energy);
        let full = sensors.add("Fully-Charged Capacity", 1, Kind::Energy);
        let worn = sensors.add("Degradation Level", 1, Kind::Level);
        let known =
            info.FullChargedCapacity != BATTERY_UNKNOWN_CAPACITY && info.DesignedCapacity != BATTERY_UNKNOWN_CAPACITY;
        if known {
            sensors.set(designed, info.DesignedCapacity as f32);
            sensors.set(full, info.FullChargedCapacity as f32);
            sensors.set(worn, 100.0 - info.FullChargedCapacity as f32 * 100.0 / info.DesignedCapacity as f32);
        }
        Some(Self {
            device,
            tag,
            full_capacity: known.then_some(info.FullChargedCapacity as f32),
            remaining: sensors.add("Remaining Capacity", 2, Kind::Energy),
            level: sensors.add("Charge Level", 0, Kind::Level),
            voltage: sensors.add("Voltage", 0, Kind::Voltage),
            current: sensors.add("Charge/Discharge Current", 0, Kind::Current),
            rate: sensors.add("Charge/Discharge Rate", 0, Kind::Power),
            time: sensors.add("Remaining Time (Estimated)", 0, Kind::TimeSpan),
            temperature: sensors.add("Battery Temperature", 0, Kind::Temperature),
            sensors,
        })
    }

    /// False when the battery does not answer any more.
    fn update(&mut self) -> bool {
        let wait = BATTERY_WAIT_STATUS { BatteryTag: self.tag, ..Default::default() };
        let Some(status) = self.device.ask::<_, BATTERY_STATUS>(IOCTL_BATTERY_QUERY_STATUS, &wait) else {
            return false;
        };

        let remaining = (status.Capacity != BATTERY_UNKNOWN_CAPACITY).then_some(status.Capacity as f32);
        let voltage = (status.Voltage != BATTERY_UNKNOWN_VOLTAGE).then_some(status.Voltage as f32 / 1000.0);
        let watts = (status.Rate as u32 != BATTERY_UNKNOWN_RATE).then_some(status.Rate as f32 / 1000.0);
        let direction = direction(watts.unwrap_or(0.0));
        self.sensors.rename(self.current, &format!("{direction} Current"));
        self.sensors.rename(self.rate, &format!("{direction} Rate"));

        let time = query::<u32>(&self.device, self.tag, BatteryEstimatedTime).filter(|&s| s != BATTERY_UNKNOWN_TIME);
        // In tenths of a kelvin.
        let temperature = query::<u32>(&self.device, self.tag, BatteryTemperature);

        let level = remaining.zip(self.full_capacity).map(|(remaining, full)| remaining * 100.0 / full);
        self.sensors.set_or_clear(self.remaining, remaining);
        self.sensors.set_or_clear(self.level, level);
        self.sensors.set_or_clear(self.voltage, voltage);
        self.sensors.set_or_clear(self.current, watts.zip(voltage).map(|(watts, volts)| (watts / volts).abs()));
        self.sensors.set_or_clear(self.rate, watts.map(f32::abs));
        self.sensors.set_or_clear(self.time, time.map(|seconds| seconds as f32));
        self.sensors.set_or_clear(self.temperature, temperature.map(|t| t as f32 / 10.0 - 273.15));
        true
    }
}

fn direction(watts: f32) -> &'static str {
    if watts > 0.0 {
        "Charge"
    } else if watts < 0.0 {
        "Discharge"
    } else {
        "Charge/Discharge"
    }
}

/// `T` has to be plain numbers, of the kind that belongs to the level.
fn query<T: Copy>(device: &Device, tag: u32, level: BATTERY_QUERY_INFORMATION_LEVEL) -> Option<T> {
    let ask = BATTERY_QUERY_INFORMATION { BatteryTag: tag, InformationLevel: level, AtRate: 0 };
    device.ask(IOCTL_BATTERY_QUERY_INFORMATION, &ask)
}
