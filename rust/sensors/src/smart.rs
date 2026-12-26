// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from DiskInfoToolkit 1.1.2 (SSD/SSDChecker.cs, Smart/SmartAttributeHandler.cs, Disk/DiskHandler.cs,
// Utilities/UtilityMethods.cs), Copyright (c) 2025 Florian K., which follows CrystalDiskInfo.

//! What the health data of a disk means. NVMe has a standard for it. Each maker of SATA disks
//! numbers its attributes and counts in units of its own.

/// What HotCPU shows of a disk's health.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Health {
    pub temperature: Option<f32>,
    /// NVMe only: up to eight more sensors, in °C.
    pub temperatures: [Option<f32>; 8],
    /// Percent that is left.
    pub life: Option<f32>,
    /// In gigabytes.
    pub read: Option<u64>,
    pub written: Option<u64>,
    pub power_on_count: u64,
    pub power_on_hours: u64,
    /// NVMe only: available spare, its threshold and how much is used, in percent.
    pub spare: Option<[f32; 3]>,
    /// Samsung's SATA disks: the raw number of the attribute "NAND writes".
    pub nand_written: Option<u64>,
}

/// What an NVMe disk says about itself.
#[derive(Debug, PartialEq)]
pub struct NvmeIdentity {
    pub model: String,
    pub warning_temperature: f32,
    pub critical_temperature: f32,
}

impl NvmeIdentity {
    /// The answer to the Identify Controller command.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let celsius = |at: usize, default: u16| {
            let kelvin = u16::from_le_bytes([data[at], data[at + 1]]);
            // Whole degrees, cut off like in DiskInfoToolkit.
            (f32::from(if kelvin == 0 { default } else { kelvin }) - 273.15).trunc()
        };
        let model = text(&data[24..64]);
        (!model.is_empty()).then(|| Self {
            model,
            warning_temperature: celsius(266, 343),
            critical_temperature: celsius(268, 348),
        })
    }
}

impl Health {
    /// The SMART / Health Information log page.
    pub fn from_nvme(log: &[u8]) -> Self {
        let kelvin = |at: usize| u16::from_le_bytes([log[at], log[at + 1]]);
        let count = |at: usize| u64::from_le_bytes(log[at..at + 8].try_into().expect("eight bytes"));
        // Counted in thousands of 512 bytes.
        let gigabytes = |at| ((u128::from(count(at)) * 1000) >> 21) as u64;
        Self {
            temperature: Some(f32::from(kelvin(1)) - 273.0).filter(|&t| t > -273.0 && t <= 100.0),
            temperatures: std::array::from_fn(|i| {
                Some(kelvin(200 + 2 * i)).filter(|&k| k > 0).map(|k| f32::from(k) - 273.15)
            }),
            life: Some(f32::from(100u8.saturating_sub(log[5]))),
            read: Some(gigabytes(32)),
            written: Some(gigabytes(48)),
            power_on_count: count(112),
            power_on_hours: count(128),
            spare: Some([log[3].into(), log[4].into(), log[5].into()]),
            nand_written: None,
        }
    }
}

/// One line of a SATA disk's table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attribute {
    id: u8,
    current: u8,
    worst: u8,
    raw: [u8; 6],
}

impl Attribute {
    /// The answer to the SMART READ DATA command: two bytes, then up to 30 lines of twelve.
    pub fn table(data: &[u8]) -> Vec<Self> {
        let lines = data[2..362].as_chunks::<12>().0.iter().filter(|line| line[0] != 0);
        lines
            .map(|line| Self {
                id: line[0],
                current: line[3],
                worst: line[4],
                raw: line[5..11].try_into().expect("six bytes"),
            })
            .collect()
    }

    pub fn same_ids(one: &[Self], other: &[Self]) -> bool {
        one.iter().map(|a| a.id).eq(other.iter().map(|a| a.id))
    }

    fn raw32(&self) -> u32 {
        u32::from_le_bytes([self.raw[0], self.raw[1], self.raw[2], self.raw[3]])
    }

    fn raw48(&self) -> u64 {
        let [a, b, c, d, e, f] = self.raw;
        u64::from_le_bytes([a, b, c, d, e, f, 0, 0])
    }
}

/// What a SATA disk says about itself.
#[derive(Debug, PartialEq)]
pub struct AtaIdentity {
    pub model: String,
    pub firmware: String,
    /// The disk says that it does not rotate, or its name does.
    pub ssd: bool,
    hours: HoursUnit,
}

impl AtaIdentity {
    /// The answer to the IDENTIFY DEVICE command.
    pub fn parse(data: &[u8], through_usb: bool) -> Option<Self> {
        let word = |number: usize| u16::from_le_bytes([data[2 * number], data[2 * number + 1]]);
        // Two characters in each word, the first one in the upper half.
        let swapped = |words: std::ops::Range<usize>| {
            let bytes: Vec<u8> = words.flat_map(|number| word(number).to_be_bytes()).collect();
            text(&bytes)
        };
        let model = swapped(27..47);
        let firmware = swapped(23..27);
        // An NVMe adapter (RTL9210) that only pretends to be a SATA disk.
        let empty = word(1) == 0 || word(3) == 0 || word(6) == 0;
        if model.is_empty() || firmware.is_empty() || through_usb && empty && word(49) == 0 && word(50) == 0 {
            return None;
        }
        let version = match word(80) {
            0 | 0xFFFF => 0,
            supported => (1..=14).rev().find(|bit| supported >> bit & 1 != 0).unwrap_or(0),
        };
        let sata_speeds = if word(76) == 0xFFFF { 0 } else { word(76) };
        // 3 or 6 Gbit/s.
        let fast = sata_speeds & 0x10 == 0 && sata_speeds & 0x0C != 0;
        let name = Name(&model);
        let ssd = version >= 7 && word(217) == 1
            || name.starts(&["OCZ", "SPCC", "PATRIOT", "PHOTOFAST", "STT_FTM", "Super Talent"])
            || name.has(&["Solid", "SSD", "SiliconHardDisk"]);
        let hours = HoursUnit::of(name, &firmware, version, fast);
        Some(Self { model, firmware, ssd, hours })
    }

    /// Asking these two for their health can damage data, says smartmontools.
    pub fn must_not_be_asked(&self) -> bool {
        let name = Name(&self.model);
        name.has(&["SAMSUNG HD155UI"]) || name.has(&["SAMSUNG HD204UI"]) && Name(&self.firmware).has(&["1AQ10003"])
    }
}

/// Text of fixed length, filled up with spaces.
fn text(bytes: &[u8]) -> String {
    let text: String = bytes.iter().map(|&b| if b.is_ascii() { b.into() } else { '?' }).collect();
    text.trim_matches(|c: char| c == '\0' || c.is_whitespace()).into()
}

/// Model names are compared without regard to upper and lower case.
#[derive(Clone, Copy)]
struct Name<'a>(&'a str);

impl Name<'_> {
    fn starts(self, beginnings: &[&str]) -> bool {
        beginnings.iter().any(|b| self.0.get(..b.len()).is_some_and(|start| start.eq_ignore_ascii_case(b)))
    }

    fn has(self, parts: &[&str]) -> bool {
        let name = self.0.to_ascii_lowercase();
        parts.iter().any(|part| name.contains(&part.to_ascii_lowercase()))
    }
}

/// How a disk counts its power-on time.
#[derive(Debug, Clone, Copy, PartialEq)]
enum HoursUnit {
    Hours,
    Minutes,
    HalfMinutes,
    Seconds,
    TenMinutes,
    /// Intel's own way: hours in the lower three bytes, with an offset.
    Offset,
}

impl HoursUnit {
    fn of(name: Name, firmware: &str, ata_version: u16, fast: bool) -> Self {
        let old_plextor = || firmware.parse::<f32>().is_ok_and(|version| version < 1.059);
        if name.has(&["FUJITSU"]) {
            if ata_version >= 8 { Self::Hours } else { Self::Seconds }
        } else if name.has(&["HITACHI_DK"]) {
            Self::Minutes
        } else if name.has(&["MAXTOR"]) {
            let hours = fast || name.has(&["MAXTOR 6H", "MAXTOR 7H500", "MAXTOR 6L0", "MAXTOR 4K"]);
            if hours { Self::Hours } else { Self::Minutes }
        } else if name.has(&["SAMSUNG SV", "SAMSUNG SP", "SAMSUNG HM", "SAMSUNG MP"]) && !fast {
            Self::HalfMinutes
        } else if name.has(&["CFD_CSSD-S6TM128NMPQ", "CFD_CSSD-S6TM256NMPQ"]) && Name(firmware).has(&["VM21", "VN21"])
            || name.has(&["PX-128M2P", "PX-256M2P", "Corsair Performance Pro"]) && old_plextor()
        {
            Self::TenMinutes
        } else if name.has(&["INTEL SSDSC2CW", "INTEL SSDSC2BW", "INTEL SSDSC2CT"]) && name.has(&["A3"]) {
            Self::Offset
        } else {
            Self::Hours
        }
    }

    fn hours(self, raw: u32) -> u32 {
        match self {
            Self::Hours | Self::Offset => raw,
            Self::Minutes => raw / 60,
            Self::HalfMinutes => raw / 120,
            Self::Seconds => raw / 3600,
            Self::TenMinutes => raw / 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Maker {
    /// Also every disk that rotates.
    Unknown,
    OtherSsd,
    AdataIndustrial,
    Apacer,
    Corsair,
    Indilinx,
    Intel,
    IntelDc,
    JMicron,
    Kingston,
    Kioxia,
    Marvell,
    Maxiotek,
    Micron,
    MicronMu03,
    Mtron,
    Ocz,
    OczVector,
    Phison,
    Plextor,
    Realtek,
    Recadata,
    Samsung,
    SanDisk,
    SanDiskCloud,
    SanDiskDell,
    SanDiskHp,
    SanDiskLenovo,
    SanDiskLenovoHelenVenus,
    SandForce,
    Scy,
    Seagate,
    SiliconMotion,
    SiliconMotionCvc,
    SkHynix,
    Ssstc,
    Toshiba,
    Wdc,
    Ymtc,
}

/// What a disk counts the read and written data in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Unit {
    Unknown,
    Sectors,
    Mb1,
    Mb16,
    Mb32,
    Gb,
}

impl Unit {
    fn gigabytes(self, raw: u64) -> u64 {
        match self {
            Self::Unknown | Self::Gb => raw,
            Self::Sectors => raw / 2 / 1024 / 1024,
            Self::Mb1 => raw / 1024,
            Self::Mb16 => raw / 64,
            Self::Mb32 => raw / 32,
        }
    }
}

/// Where in its attribute a disk has the life that is left.
#[derive(Debug, Clone, Copy, PartialEq)]
enum LifeIn {
    Current,
    Raw,
    /// The raw number is what is used up.
    RawUsed,
    /// SanDisk's ways. All but one have what is used up, in percent or in hundredths of that.
    SanDiskPercent,
    SanDiskHundredths,
    SanDiskCurrent,
    Nowhere,
}

/// How to read the attributes of one disk.
#[derive(Debug, PartialEq)]
pub struct Interpreter {
    maker: Maker,
    unit: Unit,
    life: LifeIn,
    hours: HoursUnit,
    intel: bool,
    old_samsung: bool,
    half_degrees: bool,
}

impl Interpreter {
    /// `data` is the answer that `attributes` come from.
    pub fn new(disk: &AtaIdentity, attributes: &[Attribute], data: &[u8]) -> Self {
        let (maker, unit, life) =
            if disk.ssd { recognize(disk, attributes, data) } else { (Maker::Unknown, Unit::Unknown, LifeIn::Current) };
        let name = Name(&disk.model);
        Self {
            maker,
            unit,
            life,
            hours: disk.hours,
            intel: name.has(&["Intel"]),
            old_samsung: name.has(&["SAMSUNG SV"]),
            half_degrees: name.starts(&["ADATA SSD"]) && disk.firmware.parse() == Ok(346),
        }
    }

    /// Only Indilinx answers with the same bytes when asked for the attributes' limits. From
    /// others that means that the answers are worth nothing.
    pub fn limits_equal_values(&self) -> bool {
        self.maker == Maker::Indilinx
    }

    pub fn health(&self, attributes: &[Attribute]) -> Health {
        let mut health = Health::default();
        for attribute in attributes {
            self.apply(attribute, &mut health);
        }
        health
    }

    fn apply(&self, attribute: &Attribute, health: &mut Health) {
        use Maker::*;
        let maker = self.maker;
        let raw = attribute.raw;
        // Indilinx keeps numbers where others have the current and the worst value.
        let number = if maker == Indilinx {
            u32::from(attribute.worst) * 256 + u32::from(attribute.current)
        } else {
            attribute.raw32()
        };
        let current = percent(attribute.current.into());
        match attribute.id {
            0x09 => health.power_on_hours = self.power_on_hours(attribute, number).into(),
            0x0C => health.power_on_count = number.into(),
            0xBF if maker == SanDiskCloud => health.power_on_count = u64::from(number) + 1,
            0xC0 if maker == SanDiskCloud => health.power_on_count += u64::from(number),

            0xBE if (1..100).contains(&raw[0]) => health.temperature = Some(raw[0].into()),
            0xC2 if self.old_samsung && (raw[1] != 0 || raw[0] > 70) => {
                health.temperature = Some((number / 10) as f32).filter(|&t| t < 100.0);
            }
            0xC2 if raw[0] > 0 => {
                let degrees = f32::from(raw[0]);
                let degrees = if self.half_degrees { (degrees * 0.5).round_ties_even() } else { degrees };
                health.temperature = Some(degrees).filter(|&t| t < 100.0);
            }
            0xF3 if maker == Ymtc && raw[0] > 0 => {
                health.temperature = Some(f32::from(raw[0])).filter(|&t| t < 100.0);
            }

            0xA9 if matches!(maker, Realtek | SiliconMotion) || maker == Kingston && self.unit == Unit::Mb32 => {
                health.life = self.life_left(attribute);
            }
            0xAD if matches!(maker, Toshiba | Kioxia) => health.life = percent(i32::from(attribute.current) - 100),
            0xB1 if maker == Samsung => health.life = current,
            0xBB if maker == Mtron => health.life = current,
            0xC9 if maker == SanDiskHp => health.life = current,
            0xCA if matches!(maker, Micron | MicronMu03 | IntelDc | SiliconMotionCvc) => health.life = current,
            0xD1 if maker == Indilinx => health.life = current,
            0xE6 if matches!(maker, Wdc | SanDisk) => {
                health.life = match self.life {
                    LifeIn::Nowhere => None,
                    LifeIn::SanDiskCurrent => current,
                    LifeIn::SanDiskHundredths => percent(100 - i32::from(u16::from_le_bytes([raw[0], raw[1]])) / 100),
                    _ => percent(100 - i32::from(raw[1])),
                }
            }
            0xE6 if matches!(maker, SanDiskLenovo | SanDiskDell) => health.life = current,
            0xE7 if matches!(
                maker,
                SandForce
                    | Corsair
                    | Kingston
                    | SkHynix
                    | Realtek
                    | SanDisk
                    | Ssstc
                    | Apacer
                    | JMicron
                    | Phison
                    | Seagate
                    | Maxiotek
                    | Ymtc
                    | Scy
                    | Recadata
                    | AdataIndustrial
            ) =>
            {
                health.life = self.life_left(attribute);
            }
            0xE8 if maker == Plextor => health.life = current,
            0xE9 if matches!(maker, Intel | Ocz | OczVector | SkHynix) => {
                health.life = if self.life == LifeIn::Raw { percent(raw[0].into()) } else { current };
            }
            0xE9 if maker == SanDiskLenovoHelenVenus => health.life = current,
            0xE9 if maker == Samsung => health.nand_written = Some(attribute.raw48()),
            0xF5 if maker == SanDiskCloud => health.life = current,

            0xC6 if maker == OczVector => health.read = Some(number.into()),
            0xC7 if maker == OczVector => health.written = Some(number.into()),
            0xE1 if maker == Intel => health.written = Some(Unit::Mb32.gigabytes(attribute.raw48())),
            0xE8 if maker == Ocz => health.written = Some(Unit::Sectors.gigabytes(attribute.raw48())),
            0xEB if maker == IntelDc => health.written = Some(Unit::Mb32.gigabytes(attribute.raw48())),
            0xF1 => {
                if let Some(gigabytes) = self.transferred(attribute) {
                    health.written = Some(gigabytes);
                }
            }
            0xF2 if !matches!(maker, Kioxia | Apacer | Phison) => {
                if let Some(gigabytes) = self.transferred(attribute) {
                    health.read = Some(gigabytes);
                }
            }
            0xF6 if matches!(maker, Micron | MicronMu03) => {
                health.written = Some(Unit::Sectors.gigabytes(attribute.raw48()));
            }
            _ => {}
        }
    }

    fn power_on_hours(&self, attribute: &Attribute, number: u32) -> u32 {
        const OFFSET: u32 = 0x0D_A000;
        let offset = self.hours == HoursUnit::Offset
            || number >= OFFSET && (self.hours == HoursUnit::Hours || self.intel) && self.maker != Maker::Indilinx;
        if offset {
            let [a, b, c, ..] = attribute.raw;
            u32::from_le_bytes([a, b, c, 0]).saturating_sub(0x0D_A753)
        } else {
            self.hours.hours(number)
        }
    }

    fn life_left(&self, attribute: &Attribute) -> Option<f32> {
        percent(match self.life {
            LifeIn::RawUsed => 100 - i32::from(attribute.raw[0]),
            LifeIn::Raw => attribute.raw[0].into(),
            _ => attribute.current.into(),
        })
    }

    /// Attributes 0xF1 and 0xF2, for the makers that have them.
    fn transferred(&self, attribute: &Attribute) -> Option<u64> {
        use Maker::*;
        let raw = attribute.raw48();
        match self.maker {
            Unknown | IntelDc | Micron | Ocz | Mtron | Indilinx => None,
            OtherSsd if self.unit == Unit::Unknown => None,
            Toshiba | SiliconMotionCvc | Samsung | SanDisk | SanDiskCloud if self.unit == Unit::Gb => {
                Some(attribute.raw32().into())
            }
            Intel | Toshiba | Kioxia | SiliconMotion | Plextor => Some(Unit::Mb32.gigabytes(raw)),
            Samsung | Apacer | JMicron | SanDisk => Some(Unit::Sectors.gigabytes(raw)),
            SiliconMotionCvc | SanDiskCloud => None,
            _ => Some(self.unit.gigabytes(raw)),
        }
    }
}

fn percent(value: i32) -> Option<f32> {
    (0..=100).contains(&value).then_some(value as f32)
}

/// Tells whose controller an SSD has, by its name or by which attributes it lists first.
fn recognize(disk: &AtaIdentity, attributes: &[Attribute], data: &[u8]) -> (Maker, Unit, LifeIn) {
    use LifeIn::{Current, Raw, RawUsed};
    use Unit::{Gb, Mb1, Mb16, Mb32, Sectors};

    let name = Name(&disk.model);
    let firmware = Name(&disk.firmware);
    let ids: Vec<u8> = attributes.iter().map(|a| a.id).collect();
    let lists = |tables: &[&[u8]]| tables.iter().any(|table| ids.starts_with(table));

    if name.starts(&["ADATA_IM2S", "ADATA_IMSS", "ADATA_ISSS", "IM2S", "IMSS", "ISSS"]) {
        return (Maker::AdataIndustrial, Sectors, Current);
    }
    if name.has(&["SanDisk", "SD Ultra", "SDLF1"]) {
        return recognize_sandisk(name);
    }
    if name.starts(&["WDC ", "WD "]) {
        return (Maker::Wdc, if name.has(&["SA530"]) { Mb16 } else { Gb }, Current);
    }

    if lists(&[&[1, 5, 9, 0x0C, 0x64, 0x66, 0x67, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xB1, 0xB7, 0xBB]]) {
        return (Maker::Seagate, Gb, Current);
    }
    let seagate: &[u8] =
        &[1, 9, 0x0C, 0x10, 0x11, 0xA8, 0xAA, 0xAD, 0xAE, 0xB1, 0xC0, 0xC2, 0xDA, 0xE7, 0xE8, 0xE9, 0xEB, 0xF1, 0xF2];
    if lists(&[seagate])
        || name.starts(&["Seagate"])
        || name.starts(&["ST"]) && !name.starts(&["STT"])
        || name.has(&["ZA"])
    {
        return (Maker::Seagate, Gb, Raw);
    }

    if ids == [0xBB] || name.starts(&["MTRON"]) {
        return (Maker::Mtron, Unit::Unknown, Current);
    }
    if name.has(&["TOSHIBA"]) {
        let old = name.has(&["THNSNC", "THNSNJ", "THNSNK", "KSG60", "TL100", "TR150", "TR200"]);
        return (Maker::Toshiba, if old { Mb32 } else { Gb }, Current);
    }
    if name.starts(&["ADATA SU700"])
        || lists(&[
            &[1, 2, 3, 5, 7, 8, 9, 0x0A, 0x0C, 0xA7, 0xA8, 0xA9, 0xAA, 0xAD, 0xAF],
            &[1, 2, 3, 5, 7, 8, 9, 0x0A, 0x0C, 0xA8, 0xAF, 0xC0, 0xC2],
            &[0x0C, 9, 0xC2, 0xE5, 0xE8, 0xE9],
        ])
    {
        return (Maker::JMicron, Unit::Unknown, Current);
    }
    if lists(&[&[1, 9, 0x0C, 0xB8, 0xC3, 0xC4]]) {
        return (Maker::Indilinx, Unit::Unknown, Current);
    }
    if name.has(&["INTEL SSDSCKHB"]) {
        return (Maker::IntelDc, Unit::Unknown, Current);
    }
    if name.has(&["INTEL", "SOLIDIGM"])
        || lists(&[
            &[3, 4, 5, 9, 0x0C, 0xC0, 0xE8, 0xE9],
            &[3, 4, 5, 9, 0x0C, 0xC0, 0xE1],
            &[3, 4, 5, 9, 0x0C, 0xAA, 0xAB, 0xAC],
        ])
    {
        return (Maker::Intel, Unit::Unknown, Current);
    }
    if lists(&[&[5, 9, 0x0C, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xB2, 0xB4]]) {
        return (Maker::Samsung, Gb, Current);
    }
    if name.has(&["SAMSUNG", "MZ-"])
        || lists(&[
            &[9, 0x0C, 0xB2, 0xB3, 0xB4],
            &[9, 0x0C, 0xB1, 0xB2, 0xB3, 0xB4, 0xB7],
            &[9, 0x0C, 0xAF, 0xB0, 0xB1, 0xB2, 0xB3, 0xB4],
            &[5, 9, 0x0C, 0xB1, 0xB3, 0xB5, 0xB6],
        ])
    {
        return (Maker::Samsung, Unit::Unknown, Current);
    }

    let micron = ["M600", "M550", "M510", "M500", "1300", "1100"];
    let after_micron = name.starts(&["MICRON_", "MICRON "]) && Name(&disk.model[7..]).starts(&micron);
    if after_micron || name.starts(&["MTFDDA"]) {
        return (Maker::MicronMu03, Sectors, Current);
    }
    let crucial =
        ["M500SSD", "MX500SSD", "MX300SSD", "MX200SSD", "MX100SSD", "BX500SSD", "BX300SSD", "BX200SSD", "BX100SSD"];
    if name.has(&crucial) || name.starts(&["MTFD"]) && !firmware.has(&["MU01"]) {
        return (Maker::MicronMu03, Mb32, Current);
    }
    let old_crucial = [
        "P600", "C600", "M6-", "M600", "P500", "M5-", "M500", "P400", "C400", "M4-", "M400", "P300", "C300", "M3-",
        "M300", "CRUCIAL", "MICRON", "MTFD",
    ];
    if name.starts(&old_crucial)
        || name.starts(&["C500"]) && !firmware.starts(&["H"])
        || name.starts(&["CT"]) && name.has(&["SSD"])
        || lists(&[&[1, 5, 9, 0x0C, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xB5, 0xB7]])
    {
        return (Maker::Micron, Unit::Unknown, Current);
    }

    if name.has(&["SandForce"]) || lists(&[&[1, 5, 9, 0x0C, 0x0D, 0x64, 0xAA], &[1, 5, 9, 0x0C, 0xAB, 0xAC]]) {
        return (Maker::SandForce, Unit::Unknown, Current);
    }
    if name.starts(&["OCZ"]) || lists(&[&[1, 3, 4, 5, 9, 0x0C, 0xE8, 0xE9]]) {
        return (Maker::Ocz, Unit::Unknown, Current);
    }
    if name.starts(&["RADEON R7", "PANASONIC RP-SSB"]) || lists(&[&[5, 9, 0x0C, 0xAB, 0xAE, 0xC3, 0xC4, 0xC5, 0xC6]]) {
        return (Maker::OczVector, Unit::Unknown, Current);
    }
    if name.has(&["CV8-", "CVB-", "ER2-"]) {
        return (Maker::Ssstc, Unit::Unknown, Current);
    }
    if name.starts(&["PLEXTOR", "LITEON", "CV6-CQ", "CSSD-S6T128NM3PQ", "CSSD-S6T256NM3PQ"])
        || lists(&[&[1, 5, 9, 0x0C, 0xB1, 0xB2, 0xB5, 0xB6]])
    {
        return (Maker::Plextor, Unit::Unknown, Current);
    }
    if name.has(&["KINGSTON"]) {
        if name.has(&["SA400"]) {
            return (Maker::Kingston, Gb, Raw);
        }
        if name.has(&["KC600"]) {
            return (Maker::Kingston, Mb32, Current);
        }
        if name.has(&["SM2280", "SEDC400", "SKC310", "SHSS", "SUV300", "SKC400", "DC500", "SUV400", "SUV500"]) {
            return (Maker::Kingston, Gb, Current);
        }
    }
    if name.starts(&["Corsair"]) {
        return (Maker::Corsair, if name.has(&["Voyager GTX"]) { Mb1 } else { Unit::Unknown }, Current);
    }
    if lists(&[&[1, 5, 9, 0x0C, 0xA1, 0xA2, 0xA3, 0xA4, 0xA6, 0xA7]]) {
        return (Maker::Realtek, Gb, Current);
    }
    if name.has(&["SK hynix"]) || name.starts(&["HFS", "SHG"]) {
        return if name.has(&["HFS"]) && name.has(&["TND", "MND"]) {
            (Maker::SkHynix, Gb, RawUsed)
        } else if name.has(&["HFS"]) && name.has(&["TNF"]) {
            (Maker::SkHynix, Gb, Raw)
        } else if name.has(&["SC311", "SC401"]) {
            (Maker::SkHynix, Sectors, Raw)
        } else {
            (Maker::SkHynix, Gb, Current)
        };
    }
    if name.has(&["KIOXIA"]) {
        return (Maker::Kioxia, Mb32, Current);
    }
    if name.has(&["CVC-"]) {
        return (Maker::SiliconMotionCvc, Gb, Current);
    }

    let transcend = name.starts(&["TS"]) && matches!(&data[400..402], b"TS" | b"SM");
    if transcend
        || name.starts(&["ADATA SX950"])
        || lists(&[
            &[1, 5, 9, 0x0C, 0xA0, 0xA1, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7],
            &[1, 5, 9, 0x0C, 0x94, 0x95, 0x96, 0x97, 0x9F, 0xA0, 0xA1],
            &[1, 5, 9, 0x0C, 0xA0, 0xA1, 0xA3, 0x94, 0x95, 0x96, 0x97],
        ])
    {
        let current = name.starts(&["WT200", "WT100", "WT ", "tecmiyo", "ADATA SU650", "XD0R3C0A"])
            || name.starts(&["SSD"]) && firmware.starts(&["FW"]);
        return (Maker::SiliconMotion, Unit::Unknown, if current { Current } else { Raw });
    }
    if lists(&[
        &[1, 9, 0x0C, 0xA8, 0xAA, 0xAD, 0xC0, 0xC2, 0xDA, 0xE7, 0xF1],
        &[1, 9, 0x0C, 0xA8, 0xAA, 0xAD, 0xC0, 0xDA, 0xE7, 0xF1],
    ]) {
        return (Maker::Phison, if firmware.starts(&["S9"]) { Mb1 } else { Gb }, Raw);
    }
    if lists(&[&[5, 9, 0x0C, 0xA1, 0xA4, 0xA5, 0xA6, 0xA7], &[5, 9, 0x0C, 0xA4, 0xA5, 0xA6, 0xA7]]) {
        if name.starts(&["HANYE-Q55"]) {
            return (Maker::Maxiotek, Gb, Current);
        }
        let lexar = name.starts(&["LEXAR"]) && firmware.starts(&["SN0", "V6"]);
        return (Maker::Marvell, if lexar { Mb32 } else { Gb }, Current);
    }
    if name.starts(&["MAXIO"]) || lists(&[&[5, 9, 0x0C, 0xA7, 0xA8, 0xA9]]) {
        return (Maker::Maxiotek, Gb, Current);
    }
    if name.starts(&["Apacer", "ZADAK"]) || firmware.starts(&["AP", "SF", "PN"]) {
        return (Maker::Apacer, Sectors, Raw);
    }
    if name.has(&["ZHITAI"]) {
        return (Maker::Ymtc, Sectors, Current);
    }
    if name.starts(&["SCY"]) {
        return (Maker::Scy, Mb32, Current);
    }
    if name.starts(&["RECADATA"]) {
        return (Maker::Recadata, Gb, Current);
    }
    (Maker::OtherSsd, if name.starts(&["ADATA SP580"]) { Sectors } else { Unit::Unknown }, Current)
}

/// SanDisk made disks for several computer makers, each with attributes of its own.
fn recognize_sandisk(name: Name) -> (Maker, Unit, LifeIn) {
    use LifeIn::{Current, Nowhere, SanDiskCurrent, SanDiskHundredths, SanDiskPercent};
    use Unit::{Gb, Mb16, Sectors};

    if name.has(&["X600"]) && name.has(&["2280"]) || name.has(&["X400", "X300", "X110", "SD5"]) {
        (Maker::SanDisk, Sectors, SanDiskPercent)
    } else if name.has(&["Z400"]) {
        (Maker::SanDisk, Gb, SanDiskPercent)
    } else if name.has(&["1006"]) {
        (Maker::SanDiskHp, Mb16, Current)
    } else if name.has(&["G1001"]) {
        if name.has(&["6S", "7S", "8U"]) {
            (Maker::SanDiskLenovoHelenVenus, Gb, Current)
        } else if name.has(&["SD9SB"]) {
            (Maker::SanDisk, Gb, SanDiskCurrent)
        } else {
            (Maker::SanDiskLenovo, Gb, Current)
        }
    } else if name.has(&["G1012"]) {
        (Maker::SanDiskDell, Gb, Current)
    } else if name.has(&["SSD P4"]) {
        (Maker::SanDisk, Sectors, Nowhere)
    } else if name.has(&["SDSSDP", "SDSSDRC"]) {
        (Maker::SanDisk, Sectors, SanDiskHundredths)
    } else if name.has(&["SSD U100", "SSD U110", "SSD i100", "SSD i110", "pSSD"]) {
        (Maker::SanDisk, Sectors, Nowhere)
    } else if name.has(&["SDLF1CRR-", "SDLF1DAR-", "SDLF1CRM-", "SDLF1DAM-"]) {
        (Maker::SanDiskCloud, Gb, Current)
    } else {
        (Maker::SanDisk, Gb, SanDiskPercent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attributes as (id, current value, raw number), in the answer of a disk.
    fn answer(lines: &[(u8, u8, u64)]) -> Vec<u8> {
        let mut data = vec![0; 512];
        for (line, &(id, current, raw)) in data[2..].as_chunks_mut::<12>().0.iter_mut().zip(lines) {
            line[0] = id;
            line[3] = current;
            line[5..11].copy_from_slice(&raw.to_le_bytes()[..6]);
        }
        data
    }

    fn identity(model: &str, firmware: &str, rotation: u16) -> AtaIdentity {
        let mut words = [0u16; 256];
        let mut put = |start: usize, length: usize, text: &str| {
            for (word, pair) in words[start..].iter_mut().zip(format!("{text:length$}").as_bytes().chunks(2)) {
                *word = u16::from_be_bytes([pair[0], pair[1]]);
            }
        };
        put(27, 40, model);
        put(23, 8, firmware);
        words[49] = 0x0F00;
        words[76] = 0x000E;
        words[80] = 0x01F0;
        words[217] = rotation;
        let data: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        AtaIdentity::parse(&data, false).unwrap()
    }

    fn health(disk: &AtaIdentity, lines: &[(u8, u8, u64)]) -> Health {
        let data = answer(lines);
        let attributes = Attribute::table(&data);
        Interpreter::new(disk, &attributes, &data).health(&attributes)
    }

    #[test]
    fn nvme() {
        let mut log = vec![0; 512];
        log[1..3].copy_from_slice(&315u16.to_le_bytes());
        (log[3], log[4], log[5]) = (100, 10, 3);
        log[32..40].copy_from_slice(&20_971_520u64.to_le_bytes());
        log[112] = 200;
        log[128..130].copy_from_slice(&5000u16.to_le_bytes());
        log[200..202].copy_from_slice(&318u16.to_le_bytes());
        let health = Health::from_nvme(&log);
        assert_eq!(health.temperature, Some(42.0));
        assert_eq!(health.temperatures[0], Some(318.0 - 273.15));
        assert_eq!(health.temperatures[1], None);
        assert_eq!((health.life, health.read, health.written), (Some(97.0), Some(10_000), Some(0)));
        assert_eq!((health.power_on_count, health.power_on_hours), (200, 5000));
        assert_eq!(health.spare, Some([100.0, 10.0, 3.0]));

        // Worn out, and without a thermometer.
        log[1..3].fill(0);
        log[5] = 130;
        let health = Health::from_nvme(&log);
        assert_eq!((health.temperature, health.life), (None, Some(0.0)));
    }

    #[test]
    fn nvme_identity() {
        let mut data = vec![0; 4096];
        assert_eq!(NvmeIdentity::parse(&data), None);
        data[24..64].copy_from_slice(format!("{:40}", "Samsung SSD 990 PRO 2TB").as_bytes());
        data[266..268].copy_from_slice(&355u16.to_le_bytes());
        let expected = NvmeIdentity {
            model: "Samsung SSD 990 PRO 2TB".into(),
            warning_temperature: 81.0,
            critical_temperature: 74.0,
        };
        assert_eq!(NvmeIdentity::parse(&data), Some(expected));
    }

    #[test]
    fn samsung_ssd() {
        let disk = identity("Samsung SSD 870 EVO 1TB", "SVT02B6Q", 1);
        assert_eq!(
            (disk.model.as_str(), disk.firmware.as_str(), disk.ssd),
            ("Samsung SSD 870 EVO 1TB", "SVT02B6Q", true)
        );
        let lines = [(9, 95, 21_000), (0x0C, 99, 812), (0xB1, 97, 40), (0xBE, 66, 34), (0xF1, 99, 41_943_040_000)];
        let health = health(&disk, &lines);
        assert_eq!((health.temperature, health.life), (Some(34.0), Some(97.0)));
        assert_eq!((health.read, health.written), (None, Some(20_000)));
        assert_eq!((health.power_on_hours, health.power_on_count), (21_000, 812));
    }

    #[test]
    fn hard_disk() {
        let disk = identity("WDC WD40EFRX-68N32N0", "82.00A82", 5400);
        assert!(!disk.ssd);
        // The upper bytes of the temperature are its lowest and highest one.
        let health = health(&disk, &[(9, 40, 44_000), (0xC2, 118, 0x002D_0011_0020), (0xF1, 200, 5)]);
        assert_eq!((health.temperature, health.life, health.written), (Some(32.0), None, None));
        assert_eq!(health.power_on_hours, 44_000);
    }

    #[test]
    fn makers_count_differently() {
        let crucial = health(&identity("CT1000MX500SSD1", "M3CR023", 1), &[(0xCA, 88, 12), (0xF6, 100, 4_194_304)]);
        assert_eq!((crucial.life, crucial.written), (Some(88.0), Some(2)));
        let kingston = health(&identity("KINGSTON SA400S37240G", "SBFKB1D1", 1), &[(0xE7, 100, 91), (0xF1, 100, 700)]);
        assert_eq!((kingston.life, kingston.written), (Some(91.0), Some(700)));
        let wd = health(&identity("WDC WDS500G2B0A", "401000WD", 1), &[(0xE6, 100, 0x0204), (0xF2, 100, 77)]);
        assert_eq!((wd.life, wd.read), (Some(98.0), Some(77)));
        let toshiba = health(&identity("TOSHIBA THNSNJ128GCSU", "JURA0101", 1), &[(0xAD, 190, 0), (0xF1, 100, 64)]);
        assert_eq!((toshiba.life, toshiba.written), (Some(90.0), Some(2)));
        // Known only by the attributes it lists.
        let ids = [1, 5, 9, 0x0C, 0xA0, 0xA1, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA9, 0xF1];
        let no_name = health(&identity("Netac SSD 512GB", "U0510A0", 1), &ids.map(|id| (id, 100, 96)));
        assert_eq!((no_name.life, no_name.written), (Some(96.0), Some(3)));
    }

    #[test]
    fn power_on_time_with_an_offset() {
        let disk = identity("INTEL SSDSC2BW120A3L", "LLKi", 1);
        assert_eq!(health(&disk, &[(9, 100, 0x0D_A753 + 1234)]).power_on_hours, 1234);
    }

    #[test]
    fn disks_that_are_left_alone() {
        assert!(identity("SAMSUNG HD204UI", "1AQ10003", 5400).must_not_be_asked());
        assert!(!identity("SAMSUNG HD204UI", "1AQ10001", 5400).must_not_be_asked());
    }
}
