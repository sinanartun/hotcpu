// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Controller/Heatmaster).

//! The Heatmaster fan controller. It speaks in lines of text over a serial port.

use std::time::{Duration, Instant};

use crate::sensors::{Key, Kind, SensorList};

pub trait Serial {
    /// None when nothing has arrived.
    fn read(&self) -> Option<u8>;
    fn write(&self, data: &[u8]) -> Option<()>;
}

/// Why a port cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOpen {
    /// By another program, or by the sensor process of the HotCPU before this one, which can take
    /// some seconds to end.
    InUse,
    /// Such as one that is not connected.
    Unusable,
}

/// Ports that were in use at the start. They are only tried again for a short time: whoever keeps one
/// for longer is another program, whose device should not get our questions later.
pub struct Waiting {
    ports: Vec<String>,
    next: Instant,
    end: Instant,
}

impl Waiting {
    const PAUSE: Duration = Duration::from_secs(5);
    const LONGEST: Duration = Duration::from_secs(30);

    pub fn new(ports: Vec<String>, now: Instant) -> Self {
        Self { ports, next: now, end: now + Self::LONGEST }
    }

    /// Opens the ports that are free now.
    pub fn open<S>(&mut self, now: Instant, open: impl Fn(&str) -> Result<S, NotOpen>) -> Vec<(String, S)> {
        if self.ports.is_empty() || now < self.next {
            return Vec::new();
        }
        self.next = now + Self::PAUSE;
        let mut opened = Vec::new();
        for name in std::mem::take(&mut self.ports) {
            match open(&name) {
                Ok(port) => opened.push((name, port)),
                Err(NotOpen::InUse) if self.next <= self.end => self.ports.push(name),
                Err(_) => {}
            }
        }
        opened
    }
}

pub struct Heatmaster<S> {
    port: S,
    sensors: SensorList,
    fans: Vec<(Key, Key)>,
    /// None: no sensor was connected at the start.
    temperatures: Vec<Option<Key>>,
    flows: Vec<Key>,
    relays: Vec<Key>,
    line: Vec<u8>,
}

const START: u8 = 0xAA;
const END: u8 = b'\r';
const REVISION: i32 = 770;
const NO_TEMPERATURE: i32 = -32768;

impl<S: Serial> Heatmaster<S> {
    /// Its USB chip is a common one, so first this makes sure that it is a Heatmaster.
    pub fn open(port: S, name: &str) -> Option<Self> {
        while port.read().is_some() {}
        port.write(&[START])?;
        let until = Instant::now() + Duration::from_millis(200);
        while wait(&port, until)? != START {}
        if number(&port, 0, 'H')? != REVISION {
            return None;
        }

        let count = |group, most| Some(number(&port, group, '?')?.clamp(0, most) as usize);
        let (fans, temperatures, flows, relays) = (count(32, 4)?, count(48, 6)?, count(64, 1)?, count(80, 1)?);
        let mut sensors = SensorList::new("Heatmaster", format!("/heatmaster/{}", name.to_lowercase()));
        let mut add = |device, kind, value: f32| {
            let name = field(&port, device, 'C')?;
            let name = name.strip_prefix('"').and_then(|name| name.strip_suffix('"')).unwrap_or_default();
            let key = sensors.add(name, device, kind);
            sensors.set(key, value);
            Some(key)
        };
        let fans = (33..33 + fans).map(|device| {
            let speed = add(device, Kind::Fan, number(&port, device, 'R')? as f32)?;
            Some((speed, add(device, Kind::Control, percent(number(&port, device, 'P')?))?))
        });
        let fans = fans.collect::<Option<_>>()?;
        let temperatures = (49..49 + temperatures).map(|device| {
            let value = number(&port, device, 'T')?;
            let connected = value != NO_TEMPERATURE;
            Some(if connected { Some(add(device, Kind::Temperature, 0.1 * value as f32)?) } else { None })
        });
        let temperatures = temperatures.collect::<Option<_>>()?;
        let flows = (65..65 + flows).map(|device| add(device, Kind::Flow, 0.1 * number(&port, device, 'L')? as f32));
        let flows = flows.collect::<Option<_>>()?;
        let relays =
            (81..81 + relays).map(|device| add(device, Kind::Control, 100.0 * number(&port, device, 'S')? as f32));
        let relays = relays.collect::<Option<_>>()?;

        // From now on it sends its values by itself.
        port.write(b"[0:0]WL:2\r")?;
        answer(&port, "-[0:0]WL:2")?;
        Some(Self { port, sensors, fans, temperatures, flows, relays, line: Vec::new() })
    }

    pub fn update(&mut self) {
        while let Some(byte) = self.port.read() {
            if byte == END {
                let line = std::mem::take(&mut self.line);
                self.values(&String::from_utf8_lossy(&line));
            } else {
                self.line.push(byte);
            }
        }
    }

    /// Such as `>[0:32]1:1200:255|2:900:128`: the group, then the values of each of its sensors.
    fn values(&mut self, line: &str) -> Option<()> {
        let (group, values) = line.split_once(">[0:")?.1.split_once(']')?;
        for values in values.split('|') {
            let numbers: Result<Vec<i32>, _> = values.split(':').map(str::parse).collect();
            let Ok(numbers) = numbers else { continue };
            let place = numbers[0].checked_sub(1).and_then(|place| usize::try_from(place).ok())?;
            match (group, &numbers[1..]) {
                ("32", &[speed, power]) => {
                    if let Some(&(fan, control)) = self.fans.get(place) {
                        self.sensors.set(fan, speed as f32);
                        self.sensors.set(control, percent(power));
                    }
                }
                ("48", &[value]) => {
                    if let Some(&Some(key)) = self.temperatures.get(place) {
                        self.sensors.set(key, 0.1 * value as f32);
                    }
                }
                ("64", &[value, _]) => {
                    if let Some(&key) = self.flows.get(place) {
                        self.sensors.set(key, 0.1 * value as f32);
                    }
                }
                ("80", &[value]) => {
                    if let Some(&key) = self.relays.get(place) {
                        self.sensors.set(key, 100.0 * value as f32);
                    }
                }
                _ => {}
            }
        }
        Some(())
    }

    pub fn sensors(&self) -> &SensorList {
        &self.sensors
    }
}

fn percent(value: i32) -> f32 {
    100.0 / 255.0 * value as f32
}

fn wait(port: &impl Serial, until: Instant) -> Option<u8> {
    loop {
        if let Some(byte) = port.read() {
            return Some(byte);
        }
        if Instant::now() >= until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The rest of the line that starts like that. Other lines can come first.
fn answer(port: &impl Serial, start: &str) -> Option<String> {
    for _ in 0..5 {
        let until = Instant::now() + Duration::from_secs(1);
        let mut line = Vec::new();
        loop {
            match wait(port, until)? {
                END | START => break,
                byte => line.push(byte),
            }
        }
        if let Some((_, rest)) = String::from_utf8_lossy(&line).split_once(start) {
            return Some(rest.into());
        }
    }
    None
}

fn field(port: &impl Serial, device: usize, field: char) -> Option<String> {
    port.write(format!("[0:{device}]R{field}\r").as_bytes())?;
    answer(port, &format!("-[0:{device}]R{field}:"))
}

fn number(port: &impl Serial, device: usize, name: char) -> Option<i32> {
    Some(field(port, device, name)?.trim().parse().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use super::super::tests::lines;
    use super::*;

    #[derive(Default, Clone)]
    struct Fake(Rc<RefCell<VecDeque<u8>>>);

    impl Fake {
        fn send(&self, text: &str) {
            self.0.borrow_mut().extend(text.bytes());
        }
    }

    impl Serial for Fake {
        fn read(&self) -> Option<u8> {
            self.0.borrow_mut().pop_front()
        }

        fn write(&self, data: &[u8]) -> Option<()> {
            if data == [START] {
                self.0.borrow_mut().push_back(START);
                return Some(());
            }
            let question = std::str::from_utf8(data).unwrap().trim_end();
            let value = match question {
                "[0:0]RH" => "770",
                "[0:32]R?" | "[0:48]R?" => "2",
                "[0:64]R?" | "[0:80]R?" => "1",
                "[0:33]RR" => "1200",
                "[0:33]RP" => "255",
                "[0:50]RT" => "-32768",
                "[0:49]RT" => "315",
                "[0:65]RL" => "1200",
                "[0:81]RS" => "1",
                "[0:0]WL:2" => {
                    self.send("-[0:0]WL:2\r");
                    return Some(());
                }
                _ if question.ends_with("RC") => "\"Name\"",
                _ => "0",
            };
            self.send(&format!("-{question}:{value}\r"));
            Some(())
        }
    }

    #[test]
    fn the_values_at_the_start_and_later() {
        let port = Fake::default();
        let mut device = Heatmaster::open(port.clone(), "COM3").unwrap();
        assert_eq!(
            lines(device.sensors()),
            [
                "/heatmaster/com3/fan/33 Name = 1200.00",
                "/heatmaster/com3/control/33 Name = 100.00",
                "/heatmaster/com3/fan/34 Name = 0.00",
                "/heatmaster/com3/control/34 Name = 0.00",
                "/heatmaster/com3/temperature/49 Name = 31.50",
                "/heatmaster/com3/flow/65 Name = 120.00",
                "/heatmaster/com3/control/81 Name = 100.00"
            ]
        );
        port.send(">[0:32]1:900:51|2:x:1|0:1:1\r>[0:48]1:290|2:300\r>[0:80]1:0");
        device.update();
        port.send("\r");
        device.update();
        let lines = lines(device.sensors());
        assert_eq!(lines[0], "/heatmaster/com3/fan/33 Name = 900.00");
        assert_eq!(lines[1], "/heatmaster/com3/control/33 Name = 20.00");
        assert_eq!(lines[4], "/heatmaster/com3/temperature/49 Name = 29.00");
        assert_eq!(lines[6], "/heatmaster/com3/control/81 Name = 0.00");
    }

    #[test]
    fn a_port_in_use_is_tried_again_for_a_short_time() {
        let start = Instant::now();
        let mut waiting = Waiting::new(vec!["COM3".into(), "COM4".into(), "COM5".into()], start);
        let mut at = |seconds, free: &str| {
            let tried = RefCell::new(Vec::new());
            let opened = waiting.open(start + Duration::from_secs(seconds), |name| {
                tried.borrow_mut().push(name.to_owned());
                match name {
                    "COM5" => Err(NotOpen::Unusable),
                    _ if name == free => Ok(()),
                    _ => Err(NotOpen::InUse),
                }
            });
            let opened: Vec<_> = opened.into_iter().map(|(name, ())| name).collect();
            (tried.into_inner().join(" "), opened.join(" "))
        };
        assert_eq!(at(0, ""), ("COM3 COM4 COM5".into(), "".into()));
        assert_eq!(at(2, "COM3"), ("".into(), "".into()));
        assert_eq!(at(5, "COM3"), ("COM3 COM4".into(), "COM3".into()));
        assert_eq!(at(29, ""), ("COM4".into(), "".into()));
        assert_eq!(at(60, "COM4"), ("".into(), "".into()));
    }

    #[test]
    fn other_devices_with_the_same_chip_are_left_alone() {
        struct Silent(RefCell<usize>);
        impl Serial for Silent {
            fn read(&self) -> Option<u8> {
                None
            }
            fn write(&self, _data: &[u8]) -> Option<()> {
                *self.0.borrow_mut() += 1;
                Some(())
            }
        }
        assert!(Heatmaster::open(Silent(RefCell::new(0)), "COM4").is_none());
    }
}
