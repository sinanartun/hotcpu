// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Controller/AeroCool, Arctic, MSI, Nzxt and Razer).

//! Fan controllers and liquid coolers of several vendors.

use std::time::Duration;

use super::{Layout, Reports, Source, Talk, big, byte, first};
use crate::sensors::Kind;

pub const AEROCOOL: u16 = 0x2E97;
pub const NZXT: u16 = 0x1E71;
pub const RAZER: u16 = 0x1532;
pub const RAZER_FANS: u16 = 0x0F3C;
pub const ARCTIC: u16 = 0x3904;
pub const ARCTIC_FANS: u16 = 0xF001;

pub fn aerocool(product: u16, path: &str, id: String) -> Option<Layout> {
    let hub = product.checked_sub(0x1000).filter(|hub| (1..=8).contains(hub))?;
    if !path.contains("mi_02") {
        return None;
    }
    let place = |report: &[u8]| (report.len() == 16 && report[0] == 0).then_some(0);
    let source = Source::Sent { start: &[], count: 1, place };
    let mut layout = Layout::new(&format!("AeroCool P7-H1 #{hub}"), id, source);
    for i in 0..5 {
        layout.add(&format!("Fan #{}", i + 1), i, Kind::Fan, move |reports| big(reports, 3 * i + 2).map(f32::from));
    }
    Some(layout)
}

pub fn nzxt(product: u16, id: String) -> Option<Layout> {
    Some(match product {
        0x170E => kraken_x(id),
        0x2007 | 0x2014 => kraken("NZXT Kraken X3", false, id),
        0x3008 => kraken("NZXT Kraken Z3", true, id),
        0x300C => kraken("NZXT Kraken Elite", true, id),
        0x300E => kraken("NZXT Kraken", true, id),
        0x3012 => kraken("NZXT Kraken Elite v2", true, id),
        0x1711 => grid(id),
        _ => return None,
    })
}

/// X42, X52, X62 and X72.
fn kraken_x(id: String) -> Layout {
    let place = |report: &[u8]| (report.len() > 6 && report[0] == 4 && report[1] != 0).then_some(0);
    let source = Source::Sent { start: &[&[0x10, 0x01]], count: 1, place };
    let mut layout = Layout::new("NZXT Kraken X", id, source);
    layout.add("Liquid", 0, Kind::Temperature, |reports| liquid(reports, 1));
    layout.add("Pump", 0, Kind::Fan, |reports| big(reports, 5).map(f32::from));
    layout.add("Fans", 1, Kind::Fan, |reports| big(reports, 3).map(f32::from));
    layout
}

/// Whole degrees, then tenths.
fn liquid(reports: &[Vec<u8>], at: usize) -> Option<f32> {
    Some(f32::from(byte(reports, at)?) + f32::from(byte(reports, at + 1)?) / 10.0)
}

fn kraken(name: &str, fans: bool, id: String) -> Layout {
    fn ask(device: &dyn Talk) -> Option<Reports> {
        device.write(&[0x74, 0x01])?;
        // Answers to other programs can come first.
        (0..20).map_while(|_| device.read()).find(|report| report.starts_with(&[0x75, 0x01])).map(|report| vec![report])
    }
    let mut layout = Layout::new(name, id, Source::Asked(ask));
    let speed = |reports: &[Vec<u8>], at| super::little(reports, at).map(f32::from);
    layout.add("Liquid", 0, Kind::Temperature, |reports| liquid(reports, 15));
    layout.add("Pump Control", 0, Kind::Control, |reports| byte(reports, 19).map(f32::from));
    layout.add("Pump", 0, Kind::Fan, move |reports| speed(reports, 17));
    if fans {
        layout.add("Fans Control", 1, Kind::Control, |reports| byte(reports, 25).map(f32::from));
        layout.add("Fans", 1, Kind::Fan, move |reports| speed(reports, 23));
    }
    layout
}

/// Sends one report for each fan.
fn grid(id: String) -> Layout {
    const FANS: usize = 6;
    let place = |report: &[u8]| (report.len() > 15 && report[0] == 4).then(|| usize::from(report[15] >> 4));
    let source = Source::Sent { start: &[&[0x01, 0x5C], &[0x01, 0x5D], &[0x01, 0x59]], count: FANS, place };
    // Whole volts or amperes, then hundredths.
    let hundredths =
        |reports: &[Vec<u8>], at| Some(f32::from(byte(reports, at)?) + f32::from(byte(reports, at + 1)?) / 100.0);
    let mut layout = Layout::new("NZXT GRID+ V3", id, source);
    for i in 0..FANS {
        let name = format!("GRID Fan #{}", i + 1);
        let own = move |reports: &[Vec<u8>]| reports.get(i).map(|report| vec![report.clone()]).unwrap_or_default();
        layout.add(&name, i, Kind::Fan, move |reports| big(&own(reports), 3).map(f32::from));
        layout.add(&name, i, Kind::Voltage, move |reports| hundredths(&own(reports), 7));
        layout.add(&name, i, Kind::Current, move |reports| hundredths(&own(reports), 9));
        layout.add(&name, i, Kind::Power, move |reports| {
            Some(hundredths(&own(reports), 7)? * hundredths(&own(reports), 9)?)
        });
    }
    layout.add("GRID Noise", 0, Kind::Noise, |reports| reports.get(2)?.get(1).copied().map(f32::from));
    layout
}

pub fn arctic(id: String) -> Layout {
    let mut layout = Layout::new("ARCTIC Fan Controller", id, Source::Sent { start: &[], count: 1, place: first });
    for i in 1..=10 {
        let value = move |reports: &[Vec<u8>]| super::little(reports, 9 + 2 * i).map(f32::from);
        layout.add(&format!("Fan #{i}"), i, Kind::Fan, value);
    }
    for i in 1..=10 {
        layout.add(&format!("Control #{i}"), i, Kind::Control, move |reports| byte(reports, i).map(f32::from));
    }
    layout
}

pub fn razer(id: String) -> Layout {
    let mut layout = Layout::new("Razer PWM PC Fan Controller", id, Source::Asked(razer_speeds));
    for i in 0..RAZER_CHANNELS {
        let speed =
            move |reports: &[Vec<u8>]| Some(f32::from(u16::from_be_bytes(*reports.get(i)?.get(13..)?.first_chunk()?)));
        layout.add(&format!("Fan #{}", i + 1), i, Kind::Fan, speed);
    }
    layout
}

const RAZER_CHANNELS: usize = 8;

fn razer_speeds(device: &dyn Talk) -> Option<Reports> {
    #[cfg(windows)]
    let _lock = crate::lock::Lock::razer().own(250)?;
    (0..RAZER_CHANNELS).map(|channel| razer_speed(device, channel as u8)).collect()
}

fn razer_speed(device: &dyn Talk, channel: u8) -> Option<Vec<u8>> {
    const BUSY: u8 = 1;
    let mut question = [0; 91];
    // Sequence number, length of the data, class (fans), command (speed), data.
    question[2] = 8;
    question[6..11].copy_from_slice(&[6, 0x0D, 0x81, 1, 5 + channel]);
    question[89] = question[3..89].iter().fold(0, |sum, byte| sum ^ byte);
    device.set_feature(&question)?;
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(5));
        let mut answer = vec![0; 91];
        device.feature(&mut answer)?;
        if answer[1] != BUSY {
            return Some(answer);
        }
    }
    None
}

pub fn msi_name(vendor: u16, product: u16) -> Option<&'static str> {
    Some(match (vendor, product) {
        (0x0DB0, 0x6A04) => "MSI CoreLiquid S280",
        (0x0DB0, 0x6A05) => "MSI CoreLiquid S360",
        (0x1462, 0x6A05) => "MSI CoreLiquid S360 MEG",
        (0x0DB0, 0x6A11) => "MSI CoreLiquid X360",
        (0x0DB0, 0x6A10) => "MSI CoreLiquid X240",
        (0x0DB0, 0x6A15) => "MSI CoreLiquid D360",
        (0x0DB0, 0x6A16) => "MSI CoreLiquid D240",
        _ => return None,
    })
}

pub fn msi(name: &str, id: String) -> Layout {
    fn ask(device: &dyn Talk) -> Option<Reports> {
        const STATUS: [u8; 2] = [0xD0, 0x31];
        #[cfg(windows)]
        let _lock = crate::lock::Lock::usb().own(500)?;
        let mut question = [0; 64];
        question[..2].copy_from_slice(&STATUS);
        device.write(&question)?;
        // MSI's own program waits that long, too.
        std::thread::sleep(Duration::from_millis(10));
        device.read().filter(|answer| answer.get(1) == Some(&STATUS[1])).map(|answer| vec![answer])
    }
    let word = |reports: &[Vec<u8>], at| super::little(reports, at).map(f32::from);
    let fans: &[(usize, &str)] = match name {
        "MSI CoreLiquid S360" => &[(0, "Radiator Fan"), (3, "Pump Fan"), (4, "Pump")],
        _ => &[(0, "Fan 1"), (1, "Fan 2"), (2, "Fan 3"), (3, "Fan 4"), (4, "Fan 5")],
    };
    let mut layout = Layout::new(name, id, Source::Asked(ask));
    for &(i, name) in fans {
        layout.add(name, 10 + i, Kind::Fan, move |reports| word(reports, 2 + 2 * i));
    }
    layout.add("Inlet Temperature", 0, Kind::Temperature, |reports| byte(reports, 12).map(f32::from));
    layout.add("Liquid Temperature", 1, Kind::Temperature, |reports| byte(reports, 14).map(f32::from));
    for i in 0..2 {
        // 125: no sensor is connected.
        let value = move |reports: &[Vec<u8>]| word(reports, 16 + 2 * i).filter(|&value| value != 125.0);
        layout.add(&format!("Temperature Sensor {}", i + 1), 2 + i, Kind::Temperature, value);
    }
    layout
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Fake, report, shown};
    use super::*;

    fn asked(layout: &mut Layout, device: &Fake) -> Vec<String> {
        let Source::Asked(ask) = layout.source else { panic!() };
        shown(layout, &ask(device).unwrap())
    }

    #[test]
    fn only_one_interface_of_the_aerocool_hub_has_the_fans() {
        assert!(aerocool(0x1001, r"\\?\hid#vid_2e97&pid_1001&mi_00#7", String::new()).is_none());
        assert!(aerocool(0x1009, r"\\?\hid#vid_2e97&pid_1009&mi_02#7", String::new()).is_none());
        let mut hub = aerocool(0x1001, r"\\?\hid#vid_2e97&pid_1001&mi_02#7", "/a".into()).unwrap();
        let lines = shown(&mut hub, &[report(16, &[(2, &[0x04, 0xB0]), (14, &[0x03, 0x20])])]);
        assert_eq!((&*lines[0], &*lines[4]), ("/a/fan/0 Fan #1 = 1200.00", "/a/fan/4 Fan #5 = 800.00"));
    }

    #[test]
    fn a_kraken_with_fans() {
        let other = report(64, &[(0, &[0x11, 0x01])]);
        let status = report(64, &[(0, &[0x75, 0x01]), (15, &[31, 5, 0xF0, 0x0A, 80]), (23, &[0xE8, 0x03, 40])]);
        let device = Fake::new([other, status]);
        let lines = asked(&mut nzxt(0x3008, "/k".into()).unwrap(), &device);
        assert_eq!(
            lines,
            [
                "/k/temperature/0 Liquid = 31.50",
                "/k/control/0 Pump Control = 80.00",
                "/k/fan/0 Pump = 2800.00",
                "/k/control/1 Fans Control = 40.00",
                "/k/fan/1 Fans = 1000.00"
            ]
        );
        assert_eq!(*device.written.borrow(), [[0x74, 0x01]]);
        assert_eq!(nzxt(0x2007, String::new()).unwrap().values.len(), 3);
    }

    #[test]
    fn an_older_kraken() {
        let mut kraken = nzxt(0x170E, "/k".into()).unwrap();
        let data = report(17, &[(0, &[4, 29, 7, 0x03, 0xE8, 0x0A, 0xF0])]);
        let lines = shown(&mut kraken, &[data]);
        assert_eq!(lines, ["/k/temperature/0 Liquid = 29.70", "/k/fan/0 Pump = 2800.00", "/k/fan/1 Fans = 1000.00"]);
    }

    #[test]
    fn the_reports_of_a_grid_are_told_apart() {
        let mut grid = nzxt(0x1711, "/g".into()).unwrap();
        let Source::Sent { place, count, .. } = grid.source else { panic!() };
        let third = report(21, &[(0, &[4, 33]), (3, &[0x03, 0x84]), (7, &[12, 10, 0, 50]), (15, &[0x20])]);
        assert_eq!(place(&third), Some(2));
        let mut reports = vec![Vec::new(); count];
        reports[2] = third;
        assert_eq!(
            shown(&mut grid, &reports),
            [
                "/g/fan/2 GRID Fan #3 = 900.00",
                "/g/voltage/2 GRID Fan #3 = 12.10",
                "/g/current/2 GRID Fan #3 = 0.50",
                "/g/power/2 GRID Fan #3 = 6.05",
                "/g/noise/0 GRID Noise = 33.00"
            ]
        );
    }

    #[test]
    fn arctic_sends_all_ten_fans_at_once() {
        let mut arctic = arctic("/a".into());
        let lines = shown(&mut arctic, &[report(32, &[(0, &[1, 55]), (10, &[77, 0xDC, 0x05]), (29, &[0x20, 0x03])])]);
        assert_eq!(lines[0], "/a/fan/1 Fan #1 = 1500.00");
        assert_eq!(lines[9], "/a/fan/10 Fan #10 = 800.00");
        assert_eq!(lines[10], "/a/control/1 Control #1 = 55.00");
        assert_eq!(lines[19], "/a/control/10 Control #10 = 77.00");
    }

    #[test]
    fn razer_is_asked_for_every_channel() {
        let busy = report(91, &[(1, &[1])]);
        let answers = (0..8).map(|i| report(91, &[(1, &[2]), (13, &[4, i])]));
        let device = Fake::new([busy].into_iter().chain(answers));
        let lines = asked(&mut razer("/r".into()), &device);
        assert_eq!((lines.len(), &*lines[7]), (8, "/r/fan/7 Fan #8 = 1031.00"));
        let written = device.written.borrow();
        assert_eq!((written.len(), &written[1][6..11]), (8, &[6, 0x0D, 0x81, 1, 6][..]));
        assert_eq!(written[1][89], 6 ^ 0x0D ^ 0x81 ^ 1 ^ 6);
    }

    #[test]
    fn an_msi_cooler() {
        let status = report(
            64,
            &[(0, &[0xD0, 0x31, 0xE8, 0x03]), (8, &[0x20, 0x03, 0xF0, 0x0A, 28, 0, 33]), (16, &[125, 0, 30, 0])],
        );
        let lines = asked(&mut msi("MSI CoreLiquid S360", "/m".into()), &Fake::new([status]));
        assert_eq!(
            lines,
            [
                "/m/fan/10 Radiator Fan = 1000.00",
                "/m/fan/13 Pump Fan = 800.00",
                "/m/fan/14 Pump = 2800.00",
                "/m/temperature/0 Inlet Temperature = 28.00",
                "/m/temperature/1 Liquid Temperature = 33.00",
                "/m/temperature/3 Temperature Sensor 2 = 30.00"
            ]
        );
    }
}
