// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Controller/AquaComputer).

//! Pumps, fan controllers and flow meters of Aqua Computer.

use super::{Layout, Source, Talk, big, byte, first, little};
use crate::sensors::Kind;

pub const VENDOR: u16 = 0x0C70;

const SENT: Source = Source::Sent { start: &[], count: 1, place: first };

pub fn layout(product: u16, id: String, device: &dyn Talk) -> Option<Layout> {
    Some(match product {
        0xF00E => d5_next(id),
        0xF0B6 => aquastream_xt(id, device),
        0xF003 => mps(id),
        0xF00D => quadro(id),
        0xF00B => aquastream_ultimate(id),
        0xF011 => octo(id),
        0xF00A => farbwerk("Farbwerk", id, 47, 67),
        0xF010 => farbwerk("Farbwerk 360", id, 50, 73),
        0xF012 => high_flow_next(id),
        _ => return None,
    })
}

impl Layout {
    /// A value of two bytes. When nothing is connected, the upper one is 0x7F.
    fn word(&mut self, name: &str, index: usize, kind: Kind, at: usize, divisor: f32) {
        self.add(name, index, kind, move |reports| {
            big(reports, at).filter(|value| value >> 8 != 0x7F).map(|value| f32::from(value) / divisor)
        });
    }

    /// The same value for several inputs. `place` says where the one with that number is.
    fn words(
        &mut self,
        name: &str,
        numbers: std::ops::Range<usize>,
        kind: Kind,
        place: fn(usize) -> usize,
        divisor: f32,
    ) {
        // Voltage 0 is the input of the device, so those of the fans start with 1.
        let first = usize::from(kind == Kind::Voltage);
        for number in numbers {
            self.word(&format!("{name} #{}", number + 1), number + first, kind, place(number), divisor);
        }
    }
}

fn d5_next(id: String) -> Layout {
    let mut layout = Layout::new("D5Next", id, SENT);
    layout.word("Water Temperature", 0, Kind::Temperature, 87, 100.0);
    layout.word("Pump", 0, Kind::Fan, 116, 1.0);
    layout.word("Fan", 1, Kind::Fan, 103, 1.0);
    layout.word("Fan Voltage", 0, Kind::Voltage, 97, 100.0);
    layout.word("Pump Voltage", 1, Kind::Voltage, 110, 100.0);
    layout.word("+5V Voltage", 2, Kind::Voltage, 57, 100.0);
    layout.word("+12V Voltage", 3, Kind::Voltage, 55, 100.0);
    layout.word("Fan Power", 0, Kind::Power, 101, 100.0);
    layout.word("Pump Power", 1, Kind::Power, 114, 100.0);
    layout.word("Viritual Flow", 0, Kind::Flow, 89, 10.0);
    layout.word("Fan Control", 0, Kind::Control, 95, 100.0);
    layout.word("Pump Control", 1, Kind::Control, 108, 100.0);
    layout
}

fn quadro(id: String) -> Layout {
    let mut layout = Layout::new("QUADRO", id, SENT);
    layout.words("Temperature", 0..4, Kind::Temperature, |i| 52 + 2 * i, 100.0);
    layout.word("Input", 0, Kind::Voltage, 108, 100.0);
    layout.word("Flow", 0, Kind::Flow, 110, 10.0);
    layout.words("Fan", 0..4, Kind::Voltage, |i| 114 + 13 * i, 100.0);
    layout.words("Fan", 0..4, Kind::Current, |i| 116 + 13 * i, 1000.0);
    layout.words("Fan", 0..4, Kind::Power, |i| 118 + 13 * i, 100.0);
    layout.words("Fan", 0..4, Kind::Fan, |i| 120 + 13 * i, 1.0);
    layout
}

fn octo(id: String) -> Layout {
    let mut layout = Layout::new("OCTO", id, SENT);
    layout.words("Temperature", 0..4, Kind::Temperature, |i| 61 + 2 * i, 100.0);
    layout.words("Fan", 0..8, Kind::Fan, |i| 133 + 13 * i, 1.0);
    layout.word("Input", 0, Kind::Voltage, 117, 100.0);
    layout.words("Fan", 0..8, Kind::Voltage, |i| 127 + 13 * i, 100.0);
    layout.words("Fan", 0..8, Kind::Current, |i| 129 + 13 * i, 1000.0);
    layout.words("Fan", 0..8, Kind::Power, |i| 131 + 13 * i, 100.0);
    layout
}

fn aquastream_ultimate(id: String) -> Layout {
    let mut layout = Layout::new("Aquastream ULTIMATE", id, SENT);
    layout.word("Coolant", 0, Kind::Temperature, 0x2D, 100.0);
    layout.word("External Sensor", 1, Kind::Temperature, 0x2F, 100.0);
    layout.word("Pump", 0, Kind::Fan, 0x51, 1.0);
    layout.word("Pump", 0, Kind::Voltage, 0x3D, 100.0);
    layout.word("Pump", 0, Kind::Current, 0x53, 1000.0);
    layout.word("Pump", 0, Kind::Power, 0x55, 100.0);
    layout.word("Pump", 0, Kind::Flow, 0x37, 1.0);
    layout.word("Pressure (mBar)", 1, Kind::Factor, 0x57, 1000.0);
    layout.word("Fan", 1, Kind::Fan, 0x47, 1.0);
    layout.word("Fan", 1, Kind::Voltage, 0x43, 100.0);
    layout.word("Fan", 1, Kind::Current, 0x41, 1000.0);
    layout.word("Fan", 1, Kind::Power, 0x45, 100.0);
    layout
}

fn high_flow_next(id: String) -> Layout {
    const EXTERNAL: usize = 87;
    let mut layout = Layout::new("high flow NEXT", id, SENT);
    layout.word("Water Temperature", 0, Kind::Temperature, 85, 100.0);
    layout.word("External Temperature", 1, Kind::Temperature, EXTERNAL, 100.0);
    layout.word("Flow", 0, Kind::Flow, 81, 10.0);
    layout.word("Water Quality", 0, Kind::Level, 89, 100.0);
    // Calculated from the difference between both temperatures.
    layout.add("Dissipated Power", 0, Kind::Power, |reports| {
        big(reports, EXTERNAL).filter(|&value| value != 0x7FFF)?;
        big(reports, 91).map(f32::from)
    });
    layout.word("Conductivity", 0, Kind::Conductivity, 95, 10.0);
    layout.word("VCC", 0, Kind::Voltage, 97, 100.0);
    layout.word("VCC USB", 1, Kind::Voltage, 99, 100.0);
    layout.add("Flow Alarm", 0, Kind::Factor, |reports| byte(reports, 116).map(|bits| f32::from(bits >> 1 & 1)));
    layout
}

/// A light controller with temperature inputs.
fn farbwerk(name: &str, id: String, temperatures: usize, colors: usize) -> Layout {
    let mut layout = Layout::new(name, id, SENT);
    (layout.icon, layout.kind) = ("📟", "EmbeddedController");
    for i in 0..4 {
        layout.word(&format!("Temperature #{}", i + 1), i, Kind::Temperature, temperatures + 2 * i, 100.0);
    }
    for i in 0..12 {
        let name = format!("Controller {} {}", i / 3 + 1, ["Red", "Green", "Blue"][i % 3]);
        layout.word(&name, 4 + i, Kind::Level, colors + 2 * i, 81.9);
    }
    layout
}

/// Asks for one report. The device can answer with another one.
fn feature<const NUMBER: u8>(device: &dyn Talk) -> Option<Vec<Vec<u8>>> {
    let mut report = vec![0; 64];
    report[0] = NUMBER;
    device.feature(&mut report)?;
    (report[0] == NUMBER).then(|| vec![report])
}

fn mps(id: String) -> Layout {
    let mut layout = Layout::new("MPS", id, Source::Asked(feature::<2>));
    layout.add("External", 0, Kind::Temperature, |reports| {
        little(reports, 43).filter(|&value| value != 0x7FFF).map(|value| f32::from(value) / 100.0)
    });
    layout.add("Internal Water", 1, Kind::Temperature, |reports| little(reports, 45).map(|v| f32::from(v) / 100.0));
    layout.add("Pump", 0, Kind::Flow, |reports| little(reports, 35).map(|v| f32::from(v) / 10.0));
    layout
}

fn aquastream_xt(id: String, device: &dyn Talk) -> Layout {
    let ask = feature::<4>;
    let mode = ask(device).map_or(0, |reports| reports[0][33]);
    let variant = match mode {
        _ if mode & 1 != 0 => "Ultra + Internal Flow Sensor",
        _ if mode & 4 != 0 => "Ultra",
        _ if mode & 2 != 0 => "Advanced",
        _ => "Standard",
    };
    let volts = |reports: &[Vec<u8>], at| little(reports, at).map(|value| f32::from(value) / 61.0);
    let count =
        |reports: &[Vec<u8>], at| Some(f32::from(little(reports, at)?) + 65536.0 * f32::from(little(reports, at + 2)?));
    let frequency = |reports: &[Vec<u8>]| little(reports, 19).map(|time| 750_000.0 / f32::from(time as i16));

    let mut layout = Layout::new(&format!("Aquastream XT {variant}"), id, Source::Asked(ask));
    for (i, name) in ["External Fan VRM", "External", "Internal Water"].into_iter().enumerate() {
        let value = move |reports: &[Vec<u8>]| little(reports, 13 + 2 * i).map(|value| f32::from(value) / 100.0);
        layout.add(name, i, Kind::Temperature, value);
    }
    layout.add("External Fan", 1, Kind::Voltage, move |reports| volts(reports, 7));
    layout.add("Pump", 2, Kind::Voltage, move |reports| volts(reports, 9));
    layout.add("Pump", 0, Kind::Power, move |reports| {
        Some(volts(reports, 9)? * f32::from(little(reports, 11)? as i16) / 625.0)
    });
    layout.add("Pump", 0, Kind::Flow, move |reports| count(reports, 23));
    layout.add("External Fan", 0, Kind::Fan, move |reports| count(reports, 27));
    layout.add("Pump", 1, Kind::Fan, move |reports| frequency(reports).map(|hertz| hertz * 60.0));
    layout.add("External Fan", 0, Kind::Control, |reports| byte(reports, 31).map(|v| f32::from(v) * 100.0 / 255.0));
    layout.add("Pump Frequency", 0, Kind::Frequency, frequency);
    layout.add("Pump MaxFrequency", 1, Kind::Frequency, |reports| {
        little(reports, 21).map(|time| 750_000.0 / f32::from(time))
    });
    layout
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Fake, report, shown};
    use super::*;

    #[test]
    fn a_fan_controller_with_eight_fans() {
        let mut octo = layout(0xF011, "/usbhid/0C70/F011/1".into(), &Fake::default()).unwrap();
        let data = report(
            400,
            &[
                (61, &[0x0B, 0xB8, 0x7F, 0xFF, 0x7F, 0xFF, 0x7F, 0xFF]),
                (117, &[0x04, 0xB0]),
                (127 + 13 * 7, &[0x04, 0x9C, 0x00, 0x64, 0x00, 0x7B, 0x05, 0xDC]),
            ],
        );
        let lines = shown(&mut octo, &[data]);
        assert_eq!(lines[0], "/usbhid/0C70/F011/1/temperature/0 Temperature #1 = 30.00");
        assert_eq!(lines[8], "/usbhid/0C70/F011/1/fan/7 Fan #8 = 1500.00");
        assert_eq!(lines[9], "/usbhid/0C70/F011/1/voltage/0 Input = 12.00");
        assert_eq!(lines[17], "/usbhid/0C70/F011/1/voltage/8 Fan #8 = 11.80");
        assert_eq!(lines[25], "/usbhid/0C70/F011/1/current/7 Fan #8 = 0.10");
        assert_eq!(lines[33], "/usbhid/0C70/F011/1/power/7 Fan #8 = 1.23");
        assert_eq!(lines.len(), 34);
        assert!(shown(&mut octo, &[]).is_empty());
    }

    #[test]
    fn a_flow_meter_knows_the_power_with_a_second_sensor() {
        let mut next = layout(0xF012, "/n".into(), &Fake::default()).unwrap();
        let mut data = report(200, &[(85, &[0x0B, 0xB8, 0x0C, 0x1C]), (91, &[0x01, 0x00]), (116, &[0x02])]);
        assert!(shown(&mut next, &[data.clone()]).contains(&"/n/power/0 Dissipated Power = 256.00".into()));
        assert!(shown(&mut next, &[data.clone()]).contains(&"/n/factor/0 Flow Alarm = 1.00".into()));
        data[87..89].copy_from_slice(&[0x7F, 0xFF]);
        assert!(!shown(&mut next, &[data]).iter().any(|line| line.contains("power") || line.contains("External")));
    }

    #[test]
    fn a_pump_that_has_to_be_asked() {
        let data = report(
            64,
            &[
                (0, &[4]),
                (9, &732u16.to_le_bytes()),
                (11, &625u16.to_le_bytes()),
                (17, &2_950u16.to_le_bytes()),
                (19, &15_000u16.to_le_bytes()),
                (27, &1_200u32.to_le_bytes()),
                (31, &[255]),
                (33, &[4]),
            ],
        );
        let device = Fake::new([data.clone(), data]);
        let mut pump = layout(0xF0B6, "/p".into(), &device).unwrap();
        let Source::Asked(ask) = pump.source else { panic!() };
        let lines = shown(&mut pump, &ask(&device).unwrap());
        assert_eq!(pump.sensors.hardware("", "").name, "Aquastream XT Ultra");
        for line in [
            "/p/temperature/2 Internal Water = 29.50",
            "/p/voltage/2 Pump = 12.00",
            "/p/power/0 Pump = 12.00",
            "/p/fan/0 External Fan = 1200.00",
            "/p/fan/1 Pump = 3000.00",
            "/p/control/0 External Fan = 100.00",
            "/p/frequency/0 Pump Frequency = 50.00",
        ] {
            assert!(lines.contains(&line.into()), "{line} is not in {lines:?}");
        }
        assert_eq!(ask(&Fake::new([report(64, &[(0, &[5])])])), None);
    }

    #[test]
    fn a_light_controller() {
        let mut lights = layout(0xF010, "/f".into(), &Fake::default()).unwrap();
        let data = report(140, &[(0, &[1]), (50, &[0x0B, 0xB8, 0x7F, 0xFF]), (75, &8190u16.to_be_bytes())]);
        let lines = shown(&mut lights, &[data]);
        assert_eq!(lines[0], "/f/temperature/0 Temperature #1 = 30.00");
        assert!(lines.contains(&"/f/level/5 Controller 1 Green = 100.00".into()));
        assert_eq!(lines.iter().filter(|line| line.contains("level")).count(), 12);
    }
}
