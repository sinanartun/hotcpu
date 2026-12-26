// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Motherboard/Identification.cs and Hardware/SMBios.cs).

//! Which motherboard this is, and what the inputs of its monitoring chips are wired to.

use super::chip::Chip;

const MODELS: &str = include_str!("models.txt");
const WIRING: &str = include_str!("boards.txt");

#[derive(Clone, Copy)]
enum Match {
    Is,
    Starts,
    Contains,
}
use Match::*;

/// The first one that fits counts.
const MAKERS: &[(Match, &str, &str)] = &[
    (Contains, "abit.com.tw", "Acer"),
    (Starts, "Acer", "Acer"),
    (Starts, "AMD", "AMD"),
    (Is, "Alienware", "Alienware"),
    (Starts, "AOpen", "AOpen"),
    (Starts, "Apple", "Apple"),
    (Is, "ASRock", "ASRock"),
    (Starts, "ASUSTeK", "ASUS"),
    (Starts, "ASUS ", "ASUS"),
    (Starts, "Biostar", "Biostar"),
    (Starts, "Clevo", "Clevo"),
    (Starts, "Dell", "Dell"),
    (Is, "DFI", "DFI"),
    (Starts, "DFI Inc", "DFI"),
    (Is, "ECS", "ECS"),
    (Starts, "ELITEGROUP", "ECS"),
    (Is, "EPoX COMPUTER CO., LTD", "EPoX"),
    (Starts, "EVGA", "EVGA"),
    (Is, "FIC", "FIC"),
    (Starts, "First International Computer", "FIC"),
    (Is, "Foxconn", "Foxconn"),
    (Starts, "Framework", "Framework"),
    (Starts, "Fujitsu", "Fujitsu"),
    (Starts, "Gigabyte", "Gigabyte"),
    (Starts, "Hewlett-Packard", "HP"),
    (Is, "HP", "HP"),
    (Is, "IBM", "IBM"),
    (Is, "Intel", "Intel"),
    (Starts, "Intel Corp", "Intel"),
    (Starts, "Jetway", "Jetway"),
    (Starts, "Lenovo", "Lenovo"),
    (Is, "LattePanda", "LattePanda"),
    (Starts, "Medion", "Medion"),
    (Starts, "Microsoft", "Microsoft"),
    (Starts, "Micro-Star International", "MSI"),
    (Is, "MSI", "MSI"),
    (Starts, "NEC ", "NEC"),
    (Is, "NEC", "NEC"),
    (Starts, "Pegatron", "Pegatron"),
    (Starts, "Samsung", "Samsung"),
    (Starts, "Sapphire", "Sapphire"),
    (Starts, "Shuttle", "Shuttle"),
    (Starts, "Sony", "Sony"),
    (Starts, "Supermicro", "Supermicro"),
    (Starts, "Toshiba", "Toshiba"),
    (Is, "XFX", "XFX"),
    (Starts, "Zotac", "Zotac"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// "Unknown" when LibreHardwareMonitor does not know it.
    pub maker: &'static str,
    /// The name in models.txt, or "Unknown".
    pub model: &'static str,
    /// The name the motherboard reports.
    pub product: String,
}

impl Board {
    pub fn new(maker: &str, product: &str) -> Self {
        let name = maker.to_ascii_lowercase();
        let maker = MAKERS.iter().find(|(how, text, _)| {
            let text = text.to_ascii_lowercase();
            match how {
                Is => name == text,
                Starts => name.starts_with(&text),
                Contains => name.contains(&text),
            }
        });
        let models = MODELS.lines().filter(|line| !line.starts_with('#')).filter_map(|line| line.split_once(' '));
        let model = models.into_iter().find(|(_, name)| name.eq_ignore_ascii_case(product));
        Self {
            maker: maker.map_or("Unknown", |m| m.2),
            model: model.map_or("Unknown", |m| m.0),
            product: product.into(),
        }
    }

    /// Finds the motherboard in the tables that the BIOS gives to Windows.
    pub fn from_bios(tables: &[u8]) -> Self {
        const HEADER: usize = 8;
        const BASE_BOARD: u8 = 2;
        const END: u8 = 127;
        let mut board = Self::new("", "");
        let mut rest = tables.get(HEADER..).unwrap_or_default();
        while let [kind, length, ..] = *rest
            && kind != END
            && length >= 4
            && let Some((data, after)) = rest.split_at_checked(length.into())
        {
            // The texts follow, each with a zero at its end, and one more zero after the last.
            let end = after.windows(2).position(|pair| pair == [0, 0]).unwrap_or(after.len());
            let texts: Vec<_> = after[..end].split(|&b| b == 0).collect();
            let text = |place: usize| -> String {
                let number = data.get(place).copied().unwrap_or(0);
                let text = usize::from(number).checked_sub(1).and_then(|i| texts.get(i)).copied().unwrap_or_default();
                text.iter().map(|&b| char::from(b)).collect::<String>().trim().into()
            };
            if kind == BASE_BOARD {
                board = Self::new(&text(4), &text(5));
            }
            rest = after.get(end + 2..).unwrap_or_default();
        }
        board
    }

    pub fn name(&self) -> String {
        match (self.maker, self.product.as_str()) {
            (maker, "") => maker.into(),
            ("Unknown", product) => product.into(),
            (maker, product) => format!("{maker} {product}"),
        }
    }
}

/// One input of a monitoring chip that something is connected to.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub name: String,
    pub index: usize,
    /// The resistors in front of a voltage input, and the voltage they refer to.
    divider: Option<[f32; 3]>,
}

impl Input {
    pub fn volts(&self, value: f32) -> f32 {
        self.divider.map_or(value, |[ri, rf, vf]| value + (value - vf) * ri / rf)
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Wiring {
    pub controls: Vec<Input>,
    pub voltages: Vec<Input>,
    pub temperatures: Vec<Input>,
    pub fans: Vec<Input>,
}

/// `second`: another chip of the same kind came first.
pub fn wiring(chip: Chip, board: &Board, second: bool) -> Wiring {
    let family = format!("[{}]", chip.family());
    let section = |maker: &str, model: &str, second: bool| {
        let mut lines = WIRING.lines();
        lines
            .by_ref()
            .find(|line| {
                let mut words = line.split(' ');
                words.next() == Some(&family)
                    && words.next() == Some(maker)
                    && (maker == "*" || words.any(|word| word == model))
                    && line.ends_with(" second") == second
            })
            .map(|_| lines.take_while(|line| !line.is_empty()))
    };
    let section = (second.then(|| section(board.maker, board.model, true)).flatten())
        .or_else(|| section(board.maker, board.model, false))
        .or_else(|| section(board.maker, "*", false))
        .or_else(|| section("*", "", false));

    let mut wiring = Wiring::default();
    for line in section.into_iter().flatten() {
        let mut parts = line.splitn(3, ' ');
        let (Some(kind), Some(index), Some(rest)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let list = match kind {
            "c" => &mut wiring.controls,
            "v" => &mut wiring.voltages,
            "t" => &mut wiring.temperatures,
            _ => &mut wiring.fans,
        };
        let (name, divider) = rest.split_once(" = ").unwrap_or((rest, ""));
        let mut numbers = divider.split('/').filter_map(|number| number.parse().ok());
        let divider = numbers.next().map(|ri| [ri, numbers.next().unwrap_or(1.0), numbers.next().unwrap_or(0.0)]);

        /// No chip has more inputs of one kind.
        const MOST: usize = 32;
        let input = |name: String, index| Input { name, index, divider };
        if let Some(first) = index.strip_suffix('+') {
            let (name, number) = name.rsplit_once('#').unwrap_or((name, ""));
            let (first, number): (usize, usize) = (first.parse().unwrap_or(0), number.parse().unwrap_or(0));
            list.extend((0..MOST - first).map(|i| input(format!("{name}#{}", number + i), first + i)));
        } else {
            list.push(input(name.into(), index.parse().unwrap_or(usize::MAX)));
        }
    }
    wiring
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(inputs: &[Input]) -> Vec<(usize, &str)> {
        inputs.iter().map(|input| (input.index, input.name.as_str())).collect()
    }

    #[test]
    fn the_bios_says_which_motherboard_it_is() {
        let mut tables = vec![0, 3, 5, 0, 0, 0, 0, 0];
        tables.extend(b"\x00\x05\0\0\x01American Megatrends\0\0");
        tables.extend(b"\x20\x04\0\0\0\0");
        tables.extend(b"\x02\x06\0\0\x01\x02ASRock\0X870E Taichi \0\0");
        tables.extend(b"\x7F\x04\0\0\0\0");
        let board = Board::from_bios(&tables);
        assert_eq!(board, Board { maker: "ASRock", model: "X870E_TAICHI", product: "X870E Taichi".into() });
        assert_eq!(board.name(), "ASRock X870E Taichi");
        assert_eq!(Board::from_bios(&[]).name(), "Unknown");
        assert_eq!(Board::new("To be filled by O.E.M.", "Board").name(), "Board");
        assert_eq!(Board::new("Micro-Star International Co., Ltd.", "").name(), "MSI");
    }

    #[test]
    fn the_most_exact_section_counts() {
        let taichi = wiring(Chip::NCT6686D, &Board::new("ASRock", "X870E Taichi"), false);
        assert_eq!(texts(&taichi.fans), [(0, "Water Pump"), (1, "Chassis Fan #3"), (2, "Chassis Fan #4")]);
        assert!(taichi.voltages.is_empty());

        let nova = Board::new("ASRock", "Z790 Nova WiFi");
        assert_eq!(texts(&wiring(Chip::NCT6796D, &nova, true).fans), [(0, "VRM"), (1, "MOS")]);
        assert!(wiring(Chip::NCT6796D, &nova, false).fans.len() > 2);

        let unknown = wiring(Chip::F71878AD, &Board::new("", ""), false);
        assert_eq!(texts(&unknown.fans)[..3], [(0, "Fan #1"), (1, "Fan #2"), (2, "Fan #3")]);
    }

    #[test]
    fn every_line_of_the_lists_is_understood() {
        for line in WIRING.lines().filter(|line| !line.is_empty() && !line.starts_with(['#', '['])) {
            let mut parts = line.splitn(3, ' ');
            assert!(["c", "v", "t", "f"].contains(&parts.next().unwrap()), "{line}");
            let index = parts.next().unwrap();
            assert!(index.trim_end_matches('+').parse::<u8>().is_ok(), "{line}");
            let name = parts.next().unwrap();
            assert!(!index.ends_with('+') || name.rsplit_once('#').is_some_and(|(_, n)| n.parse::<u8>().is_ok()));
            if let Some((_, divider)) = name.split_once(" = ") {
                assert!(divider.split('/').all(|number| number.parse::<f32>().is_ok()), "{line}");
            }
        }
        for header in WIRING.lines().filter(|line| line.starts_with('[')) {
            let mut words = header.split(' ');
            let family = words.next().unwrap();
            assert!(Chip::ALL.iter().any(|chip| format!("[{}]", chip.family()) == family), "{header}");
            for model in words.skip(1).filter(|word| !["*", "second"].contains(word)) {
                let known = MODELS.lines().any(|line| line.split(' ').next() == Some(model));
                assert!(known, "{model}");
            }
        }
    }
}
