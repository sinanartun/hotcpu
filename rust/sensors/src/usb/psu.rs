// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Psu/Corsair and Hardware/Psu/Msi).

//! Power supplies with a USB connection.

use super::{Layout, Reports, Source, Talk, Value, linear11};
use crate::sensors::Kind;

fn text(field: &[u8]) -> String {
    let end = field.iter().position(|&byte| byte == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into()
}

/// Opens the device when it turns out to be the right one.
type Open<'a> = &'a dyn Fn() -> Option<Box<dyn Talk>>;

fn layout(name: &str, id: String, ask: fn(&dyn Talk) -> Option<Reports>) -> Layout {
    let mut layout = Layout::new(name, id, Source::Asked(ask));
    (layout.icon, layout.kind) = ("⚡", "Psu");
    layout
}

/// HX550i to HX1500i and RM550i to RM1000i.
pub fn corsair(vendor: u16, product: u16, number: usize, open: Open) -> Option<Layout> {
    if vendor != 0x1B1C || !matches!(product, 0x1C03..=0x1C0D | 0x1C1E | 0x1C1F) {
        return None;
    }
    let device = &*open()?;
    // Here the command and the length are swapped. The answer does not matter.
    corsair_ask(device, 0xFE, 3, 0)?;
    let vendor = text(&corsair_ask(device, 3, 0x99, 0)??).to_lowercase();
    let product = text(&corsair_ask(device, 3, 0x9A, 0)??);
    let mut letters = vendor.chars();
    let vendor: String = letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect();
    let has_input_current = corsair_ask(device, 3, CURRENT_IN, 0)?.is_some();

    let mut layout = layout(&format!("{vendor} {product}"), format!("/psu/corsair/{number}"), corsair_values);
    let mut index = 0;
    let mut add = |name: &str, kind, value: Value| {
        layout.add(name, index, kind, value);
        index += 1;
    };
    let number = |rail, command| Box::new(move |reports: &[Vec<u8>]| corsair_number(reports, rail, command)) as _;
    let seconds = |command| {
        Box::new(move |reports: &[Vec<u8>]| {
            Some(i32::from_le_bytes(*answer(reports, 0, command)?.first_chunk()?) as f32)
        }) as _
    };
    add("VRM", Kind::Temperature, number(0, 0x8D));
    add("Case", Kind::Temperature, number(0, 0x8E));
    add("Case", Kind::Fan, number(0, 0x90));
    add("Input", Kind::Voltage, number(0, 0x88));
    for (rail, name) in RAILS.into_iter().enumerate() {
        add(name, Kind::Voltage, number(rail, VOLTAGE));
    }
    // The number of every sensor after it depends on this.
    if has_input_current {
        add("Input", Kind::Current, number(0, CURRENT_IN));
    }
    for (rail, name) in RAILS.into_iter().enumerate() {
        add(name, Kind::Current, number(rail, CURRENT));
    }
    for (rail, name) in RAILS.into_iter().enumerate() {
        add(name, Kind::Power, number(rail, POWER));
    }
    add("Total watts", Kind::Power, number(0, 0xEE));
    let output = |reports: &[Vec<u8>]| (0..RAILS.len()).map(|rail| corsair_number(reports, rail, POWER)).sum();
    add("Total Output", Kind::Power, Box::new(output));
    add("Uptime", Kind::TimeSpan, seconds(0xD2));
    add("Total uptime", Kind::TimeSpan, seconds(0xD1));
    Some(layout)
}

const RAILS: [&str; 3] = ["+12V", "+5V", "+3.3V"];
const VOLTAGE: u8 = 0x8B;
const CURRENT: u8 = 0x8C;
const POWER: u8 = 0x96;
const CURRENT_IN: u8 = 0x89;

/// What is asked: the rail, and the command. Those that do not belong to a rail have the first.
const QUESTIONS: [(usize, u8); 18] = [
    (0, 0x8D),
    (0, 0x8E),
    (0, 0x90),
    (0, 0x88),
    (0, CURRENT_IN),
    (0, 0xEE),
    (0, 0xD2),
    (0, 0xD1),
    (0, VOLTAGE),
    (0, CURRENT),
    (0, POWER),
    (1, VOLTAGE),
    (1, CURRENT),
    (1, POWER),
    (2, VOLTAGE),
    (2, CURRENT),
    (2, POWER),
    // Leaves the first rail selected, as the power supply starts.
    (0, 0x88),
];

fn corsair_values(device: &dyn Talk) -> Option<Reports> {
    let mut selected = None;
    let mut answers = Vec::new();
    for (rail, command) in QUESTIONS {
        if selected != Some(rail) {
            selected = corsair_ask(device, 2, 0, rail as u8)?.map(|_| rail);
        }
        let answer = if selected.is_some() { corsair_ask(device, 3, command, 0)? } else { None };
        answers.push(answer.unwrap_or_default());
    }
    Some(answers)
}

fn answer(reports: &[Vec<u8>], rail: usize, command: u8) -> Option<&[u8]> {
    let place = QUESTIONS.iter().position(|&question| question == (rail, command))?;
    reports.get(place).filter(|answer| !answer.is_empty()).map(Vec::as_slice)
}

fn corsair_number(reports: &[Vec<u8>], rail: usize, command: u8) -> Option<f32> {
    Some(linear11(u16::from_le_bytes(*answer(reports, rail, command)?.first_chunk()?)))
}

/// The outer None: the device does not answer. The inner: it does not know the command.
/// Only commands that are known to be harmless: wrong ones can lock up the power supply.
fn corsair_ask(device: &dyn Talk, length: u8, command: u8, argument: u8) -> Option<Option<Vec<u8>>> {
    let mut question = [0; 65];
    question[1..4].copy_from_slice(&[length, command, argument]);
    device.write(&question)?;
    let answer = device.read()?;
    Some((answer.len() >= 19 && answer[1..3] == question[1..3]).then(|| answer[3..19].to_vec()))
}

/// MEG Ai1300P.
pub fn msi(vendor: u16, product: u16, number: usize, open: Open) -> Option<Layout> {
    if (vendor, product) != (0x0DB0, 0x56D4) {
        return None;
    }
    let name = msi_ask(&*open()?, [0xFA, 0x51])?;
    let mut layout = layout(&format!("MSI {}", text(name.get(1..)?)), format!("/psu/msi/{number}"), |device| {
        Some(vec![msi_ask(device, [0x51, 0xE0])?, msi_ask(device, [0x51, 0xD1])?])
    });
    let sensors = [
        ("Case", Kind::Fan, 19),
        ("Case", Kind::Temperature, 18),
        ("+12V", Kind::Voltage, 10),
        ("+12V", Kind::Current, 11),
        ("+5V", Kind::Voltage, 12),
        ("+5V", Kind::Current, 13),
        ("+3.3V", Kind::Voltage, 14),
        ("+3.3V", Kind::Current, 15),
        ("PSU Efficiency", Kind::Level, 17),
        ("PSU Out", Kind::Power, 16),
    ];
    for (index, (name, kind, place)) in sensors.into_iter().enumerate() {
        let value = move |reports: &[Vec<u8>]| super::little(reports, 2 * place + 1).map(linear11);
        layout.add(name, index, kind, value);
    }
    layout.add("Total Runtime", sensors.len(), Kind::TimeSpan, |reports| {
        Some((i32::from_le_bytes(*reports.get(1)?.first_chunk()?) / 100) as f32)
    });
    Some(layout)
}

fn msi_ask(device: &dyn Talk, command: [u8; 2]) -> Option<Vec<u8>> {
    let mut question = [0; 64];
    question[1..3].copy_from_slice(&command);
    device.write(&question)?;
    let answer = device.read()?;
    (answer.get(..2)? == &question[..2]).then(|| answer[2..].to_vec())
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::super::tests::{Fake, report, shown};
    use super::*;

    /// A power supply that answers like Corsair's.
    #[derive(Default)]
    struct Corsair {
        rail: Cell<usize>,
        next: RefCell<Vec<u8>>,
        input_current: bool,
    }

    impl Talk for Corsair {
        fn read(&self) -> Option<Vec<u8>> {
            Some(self.next.take())
        }

        fn write(&self, question: &[u8]) -> Option<()> {
            let &[0, length, command, argument, ..] = question else { panic!() };
            let rail = self.rail.get();
            let word = |value: u16| value.to_le_bytes().to_vec();
            let data = match (length, command) {
                (0xFE, 3) => vec![],
                (2, 0) => {
                    self.rail.set(argument.into());
                    vec![]
                }
                (3, 0x99) => b"CORSAIR".to_vec(),
                (3, 0x9A) => b"HX1000i".to_vec(),
                (3, 0x8D) => word(45),
                (3, 0x8E) => word(38),
                (3, 0x90) => word(600),
                (3, 0x88) => word(230),
                (3, 0x89) if self.input_current => word(2),
                (3, 0x8B) => word([12, 5, 3][rail]),
                (3, 0x8C) => word([20, 4, 2][rail]),
                (3, 0x96) => word([240, 20, 6][rail]),
                (3, 0xEE) => word(300),
                (3, 0xD2) => 90_000_i32.to_le_bytes().to_vec(),
                (3, 0xD1) => 9_000_000_i32.to_le_bytes().to_vec(),
                _ => {
                    self.next.replace(vec![0; 65]);
                    return Some(());
                }
            };
            self.next.replace(report(65, &[(1, &[length, command]), (3, &data)]));
            Some(())
        }

        fn feature(&self, _report: &mut [u8]) -> Option<()> {
            None
        }

        fn set_feature(&self, _report: &[u8]) -> Option<()> {
            None
        }
    }

    fn corsair_lines(input_current: bool) -> Vec<String> {
        let device = || Some(Box::new(Corsair { input_current, ..Default::default() }) as Box<dyn Talk>);
        let mut supply = corsair(0x1B1C, 0x1C07, 0, &device).unwrap();
        assert_eq!(supply.sensors.hardware("", "").name, "Corsair HX1000i");
        shown(&mut supply, &corsair_values(&*device().unwrap()).unwrap())
    }

    #[test]
    fn a_corsair_power_supply() {
        assert_eq!(
            corsair_lines(true),
            [
                "/psu/corsair/0/temperature/0 VRM = 45.00",
                "/psu/corsair/0/temperature/1 Case = 38.00",
                "/psu/corsair/0/fan/2 Case = 600.00",
                // HotCPU leaves out voltages above 100, so "voltage/3 Input" is missing.
                "/psu/corsair/0/voltage/4 +12V = 12.00",
                "/psu/corsair/0/voltage/5 +5V = 5.00",
                "/psu/corsair/0/voltage/6 +3.3V = 3.00",
                "/psu/corsair/0/current/7 Input = 2.00",
                "/psu/corsair/0/current/8 +12V = 20.00",
                "/psu/corsair/0/current/9 +5V = 4.00",
                "/psu/corsair/0/current/10 +3.3V = 2.00",
                "/psu/corsair/0/power/11 +12V = 240.00",
                "/psu/corsair/0/power/12 +5V = 20.00",
                "/psu/corsair/0/power/13 +3.3V = 6.00",
                "/psu/corsair/0/power/14 Total watts = 300.00",
                "/psu/corsair/0/power/15 Total Output = 266.00",
                "/psu/corsair/0/timespan/16 Uptime = 90000.00",
                "/psu/corsair/0/timespan/17 Total uptime = 9000000.00"
            ]
        );
    }

    #[test]
    fn a_corsair_power_supply_without_the_input_current() {
        let lines = corsair_lines(false);
        assert_eq!((lines.len(), &*lines[6]), (16, "/psu/corsair/0/current/7 +12V = 20.00"));
    }

    #[test]
    fn an_msi_power_supply() {
        // The answer has the report number and the command in front.
        let name = report(64, &[(1, &[0xFA, 0x51]), (3, b"MEG Ai1300P")]);
        assert_eq!(msi_ask(&Fake::new([name.clone()]), [0x51, 0xE0]), None);
        let open = || Some(Box::new(Fake::new([name.clone()])) as Box<dyn Talk>);
        let mut supply = msi(0x0DB0, 0x56D4, 0, &open).unwrap();
        assert_eq!(supply.sensors.hardware("", "").name, "MSI MEG Ai1300P");
        let Source::Asked(ask) = supply.source else { panic!() };
        let values =
            report(64, &[(1, &[0x51]), (3 + 20, &[12, 0, 30, 0]), (3 + 32, &[0x90, 1, 91, 0, 40, 0, 0x58, 2])]);
        let time = report(64, &[(1, &[0x51]), (2, &360_050_i32.to_le_bytes())]);
        let lines = shown(&mut supply, &ask(&Fake::new([values, time])).unwrap());
        for line in [
            "/psu/msi/0/fan/0 Case = 600.00",
            "/psu/msi/0/temperature/1 Case = 40.00",
            "/psu/msi/0/voltage/2 +12V = 12.00",
            "/psu/msi/0/current/3 +12V = 30.00",
            "/psu/msi/0/level/8 PSU Efficiency = 91.00",
            "/psu/msi/0/power/9 PSU Out = 400.00",
            "/psu/msi/0/timespan/10 Total Runtime = 3600.00",
        ] {
            assert!(lines.contains(&line.into()), "{line} is not in {lines:?}");
        }
    }
}
