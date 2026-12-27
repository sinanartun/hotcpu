//! The hardware details that a user can publish with a score. The texts are shown before the upload
//! and sent exactly as shown: model names and sizes, never serial numbers, names of volumes, or
//! names of computers and users. Keep the list in step with website/privacy.html.

use regex_lite::Regex;
use serde::Serialize;

use crate::disks::Model;
use crate::monitors::{RawMonitor, maker_code};
use crate::number::Culture;
use crate::text;

const MAX_MONITORS: usize = 4;
#[cfg(windows)]
const MAX_INPUT_DEVICES: usize = 2;
const MAX_NAME: usize = 80;

/// The names are the ones in the file for the benchmark and in the upload.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Hardware {
    pub motherboard: String,
    pub memory: String,
    #[serde(rename = "disks")]
    pub disk: String,
    pub gpu: String,
    pub monitors: String,
    pub mouse: String,
    pub keyboard: String,
}

impl Hardware {
    /// What was found, in the order in which it is shown, with the key of each label.
    pub fn rows(&self) -> impl Iterator<Item = (&'static str, &str)> {
        [
            ("Bench_Motherboard", &self.motherboard),
            ("Widget_Memory", &self.memory),
            ("Widget_DiskShort", &self.disk),
            ("Bench_Graphics", &self.gpu),
            ("Bench_Monitor", &self.monitors),
            ("Bench_Mouse", &self.mouse),
            ("Bench_Keyboard", &self.keyboard),
        ]
        .into_iter()
        .map(|(label, value)| (label, value.as_str()))
        .filter(|(_, value)| !value.is_empty())
    }

    pub fn is_empty(&self) -> bool {
        self.rows().next().is_none()
    }
}

/// Asks Windows, which takes a moment.
#[cfg(windows)]
pub fn read() -> Hardware {
    use super::input;
    use super::wmi::Wmi;
    use crate::{disks, log, monitors};

    let failed = |what: &str, e: windows::core::Error| {
        log::error("Benchmark", &format!("Reading the {what} failed"), &e.into());
    };
    let wmi = Wmi::connect().map_err(|e| failed("hardware", e)).ok();
    let query = |class: &str, properties: &[&str]| {
        let found = wmi.as_ref().map_or(Ok(Vec::new()), |wmi| wmi.query(class, properties));
        found.map_err(|e| failed(class, e)).unwrap_or_default()
    };
    let boards = query("Win32_BaseBoard", &["Manufacturer", "Product"]);
    let modules: Vec<_> = query(
        "Win32_PhysicalMemory",
        &["Capacity", "SMBIOSMemoryType", "ConfiguredClockSpeed", "Speed", "Manufacturer", "PartNumber"],
    )
    .iter()
    .map(|m| {
        let number = |at: usize| m[at].parse::<u64>().unwrap_or(0);
        let speed = if number(2) > 0 { number(2) } else { number(3) };
        Module { bytes: number(0), kind: number(1), speed, maker: m[4].clone(), part: m[5].clone() }
    })
    .collect();
    let adapters = query("Win32_VideoController", &["Name", "PNPDeviceID"]);
    let adapters: Vec<_> = adapters.iter().map(|a| (a[0].as_str(), a[1].as_str())).collect();
    let devices = input::read();
    let input = |keyboards| {
        let models = input::models(&devices, keyboards);
        let names: Vec<_> = models.iter().map(|name| clean(name)).filter(|name| !name.is_empty()).collect();
        names.into_iter().take(MAX_INPUT_DEVICES).collect::<Vec<_>>().join(", ")
    };
    Hardware {
        motherboard: boards.first().map(|board| motherboard(&board[0], &board[1])).unwrap_or_default(),
        memory: memory(&modules),
        disk: disk(&disks::read_models()),
        gpu: gpus(&adapters),
        monitors: describe_monitors(&monitors::read()),
        mouse: input(false),
        keyboard: input(true),
    }
}

fn motherboard(maker: &str, model: &str) -> String {
    let (maker, model) = (clean(maker), clean(model));
    let short = [("ASUSTeK", "ASUS"), ("Micro-Star", "MSI"), ("Gigabyte", "Gigabyte")];
    let short = short.iter().find(|(long, _)| text::starts_with(&maker, long));
    with_maker(short.map_or(&maker, |(_, short)| short), &model)
}

fn with_maker(maker: &str, model: &str) -> String {
    if text::starts_with(model, maker) { model.into() } else { format!("{maker} {model}").trim().into() }
}

struct Module {
    bytes: u64,
    /// As in SMBIOS.
    kind: u64,
    speed: u64,
    maker: String,
    part: String,
}

/// For example "96 GB DDR5-5600 · 2 × 48 GB F5-6000J2836F48G".
fn memory(installed: &[Module]) -> String {
    let modules: Vec<_> = installed.iter().filter(|module| module.bytes > 0).collect();
    let Some(first) = modules.first() else { return String::new() };
    let kind = if modules.iter().all(|m| memory_kind(m.kind) == memory_kind(first.kind)) {
        memory_kind(first.kind)
    } else {
        ""
    };
    let speed = if modules.iter().all(|m| m.speed == first.speed) { first.speed } else { 0 };
    let kind = match (kind, speed) {
        (kind, 0) => kind.into(),
        ("", speed) => format!("{speed} MT/s"),
        (kind, speed) => format!("{kind}-{speed}"),
    };
    // Some boards give the maker as a bare number.
    let number = Regex::new("^(0x)?[0-9A-Fa-f]{4,}$").expect("a valid pattern");
    let maker = |maker: &str| if number.is_match(maker.trim()) { String::new() } else { clean(maker) };
    let kits =
        modules.iter().map(|m| squeeze(&format!("{} {} {}", memory_size(m.bytes), maker(&m.maker), clean(&m.part))));
    let total = memory_size(modules.iter().map(|m| m.bytes).sum());
    format!("{} · {}", format!("{total} {kind}").trim(), counted(kits))
}

fn memory_kind(smbios: u64) -> &'static str {
    match smbios {
        20 => "DDR",
        21 | 22 => "DDR2",
        24 => "DDR3",
        26 => "DDR4",
        27 => "LPDDR",
        28 => "LPDDR2",
        29 => "LPDDR3",
        30 => "LPDDR4",
        34 => "DDR5",
        35 => "LPDDR5",
        _ => "",
    }
}

fn memory_size(bytes: u64) -> String {
    const GIB: u64 = 1 << 30;
    if bytes >= GIB { format!("{} GB", short(bytes as f64 / GIB as f64)) } else { format!("{} MB", bytes >> 20) }
}

fn short(number: f64) -> String {
    Culture::invariant().custom(number, 0, 1)
}

/// Only the disk with Windows, for example "Samsung SSD 990 PRO 2TB (2 TB)".
fn disk(disks: &[Model]) -> String {
    let Some(disk) = disks.iter().find(|disk| disk.is_system && disk.is_internal()) else { return String::new() };
    let name = disk_name(disk);
    if name.is_empty() || disk.bytes == 0 { name } else { format!("{name} ({})", disk_size(disk.bytes)) }
}

fn disk_name(disk: &Model) -> String {
    // Users name Intel RAID volumes and Storage Spaces themselves.
    if disk.bus == Model::RAID && text::starts_with(&disk.name, "Intel") {
        return "Intel RAID".into();
    }
    if disk.bus == Model::STORAGE_SPACES {
        return "Storage Space".into();
    }
    let mut name = disk.name.clone();
    // Some controllers put the serial number behind the model.
    if disk.serial.encode_utf16().count() >= 6 {
        let serial = Regex::new(&format!("(?i){}", regex_lite::escape(&disk.serial))).expect("a valid pattern");
        name = serial.replace_all(&name, "").into_owned();
    }
    clean(&Regex::new(r"(?i)^(NVMe|ATA)\s+").expect("a valid pattern").replace(&name, ""))
}

/// In steps of a thousand, as on the label of the disk.
fn disk_size(bytes: u64) -> String {
    let gb = (bytes as f64 / 1e9).round_ties_even();
    if gb >= 995.0 { format!("{} TB", short(gb / 1000.0)) } else { format!("{gb} GB") }
}

/// Name and device ID. Real cards only, not virtual displays. Graphics built into the processor come
/// last.
fn gpus(adapters: &[(&str, &str)]) -> String {
    let real = adapters.iter().filter(|(_, id)| text::starts_with(id, r"PCI\"));
    let mut names: Vec<_> = real
        .map(|(name, _)| clean(name))
        .filter(|name| !name.is_empty() && !text::starts_with(name, "Microsoft Basic"))
        .collect();
    let built_in = r"(?i)(UHD|HD|Iris).* Graphics|Radeon(\(TM\))?( RX)?( Vega)?( [0-9]+)? Graphics$";
    let built_in = Regex::new(built_in).expect("a valid pattern");
    names.sort_by_key(|name| built_in.is_match(name));
    counted(names)
}

/// For example "AOC CU34G2XP 3440×1440 180 Hz". Built-in screens have no name, only a size.
fn describe_monitors(monitors: &[RawMonitor]) -> String {
    let describe = |m: &RawMonitor| {
        let (long, short) = (m.width.max(m.height), m.width.min(m.height));
        let size = if m.width > 0 { format!("{long}×{short}") } else { String::new() };
        let rate = if m.refresh_hz >= 1.0 { format!("{} Hz", m.refresh_hz.round_ties_even()) } else { String::new() };
        squeeze(&format!("{} {size} {rate}", monitor_name(m)))
    };
    let real = monitors.iter().filter(|monitor| !monitor.is_virtual).take(MAX_MONITORS);
    counted(real.map(describe).filter(|text| !text.is_empty()))
}

fn monitor_name(monitor: &RawMonitor) -> String {
    // A forced name was given by the user or a driver.
    let name = if monitor.is_name_forced { String::new() } else { clean(&monitor.name) };
    let (false, Some((maker, _))) = (name.is_empty(), monitor.model) else { return name };
    let code = maker_code(maker);
    let maker = match code.as_str() {
        "ACR" => "Acer",
        "AOC" => "AOC",
        "AUS" => "ASUS",
        "BNQ" => "BenQ",
        "DEL" => "Dell",
        "GBT" => "Gigabyte",
        "GSM" => "LG",
        "HPN" | "HWP" => "HP",
        "IVM" => "iiyama",
        "LEN" => "Lenovo",
        "MSI" => "MSI",
        "PHL" => "Philips",
        "SAM" => "Samsung",
        "VSC" => "ViewSonic",
        _ => "",
    };
    with_maker(maker, name.strip_prefix(&format!("{code} ")).unwrap_or(&name))
}

/// Equal texts once, with their number: "2 × …".
fn counted(texts: impl IntoIterator<Item = String>) -> String {
    let mut groups: Vec<(String, usize)> = Vec::new();
    for text in texts {
        match groups.iter_mut().find(|(other, _)| *other == text) {
            Some((_, count)) => *count += 1,
            None => groups.push((text, 1)),
        }
    }
    let written = groups.into_iter().map(|(text, count)| if count > 1 { format!("{count} × {text}") } else { text });
    written.collect::<Vec<_>>().join(", ")
}

/// Texts that boards have instead of a name.
const PLACEHOLDERS: [&str; 13] = [
    "Default string",
    "To be filled by O.E.M.",
    "None",
    "Unknown",
    "Undefined",
    "N/A",
    "Not Applicable",
    "Not Specified",
    "System manufacturer",
    "System Product Name",
    "Base Board",
    "INVALID",
    "O.E.M.",
];

fn clean(name: &str) -> String {
    let is_visible = |c: &char| {
        let is_mark =
            matches!(c, '\u{AD}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}');
        !(c.is_control() || is_mark || matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{FEFF}' | '\u{FFF0}'..='\u{FFFF}'))
    };
    let clean = squeeze(&name.chars().filter(is_visible).collect::<String>());
    if PLACEHOLDERS.iter().any(|placeholder| text::same(placeholder, &clean)) {
        return String::new();
    }
    text::cut(&clean, MAX_NAME).trim_end().into()
}

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    #[test]
    fn a_motherboard_is_maker_and_model() {
        for (maker, model, expected) in [
            ("ASRock", "X870E Taichi", "ASRock X870E Taichi"),
            ("ASUSTeK COMPUTER INC.", "ROG STRIX X670E-E GAMING WIFI", "ASUS ROG STRIX X670E-E GAMING WIFI"),
            (
                "Micro-Star International Co., Ltd.",
                "MAG B650 TOMAHAWK WIFI (MS-7D75)",
                "MSI MAG B650 TOMAHAWK WIFI (MS-7D75)",
            ),
            ("To be filled by O.E.M.", "Default string", ""),
        ] {
            assert_eq!(motherboard(maker, model), expected);
        }
    }

    #[test]
    fn memory_shows_total_kind_speed_and_kits() {
        let module = |gib: u64, kind, speed, maker: &str, part: &str| Module {
            bytes: gib * GIB,
            kind,
            speed,
            maker: maker.into(),
            part: part.into(),
        };
        let stick = || module(48, 34, 5600, "Unknown", "F5-6000J2836F48G      ");
        assert_eq!(memory(&[stick(), stick()]), "96 GB DDR5-5600 · 2 × 48 GB F5-6000J2836F48G");
        let mixed = [module(16, 26, 3200, "Kingston", "KF432"), module(8, 26, 3200, "04CB", "")];
        assert_eq!(memory(&mixed), "24 GB DDR4-3200 · 16 GB Kingston KF432, 8 GB");
        assert_eq!(memory(&[module(8, 0, 2400, "", "")]), "8 GB 2400 MT/s · 8 GB");
        assert_eq!(memory(&[]), "");
    }

    #[test]
    fn the_disk_is_the_one_with_windows_without_serial_number_or_given_name() {
        let other =
            Model { name: "KINGSTON SA2000M81000G".into(), bus: 17, bytes: 1_000_204_886_016, ..Model::default() };
        for (name, serial, bus, bytes, expected) in [
            ("NVMe Samsung SSD 990 PRO 2TB", "S6Z1NJ0", 17, 2_000_398_934_016, "Samsung SSD 990 PRO 2TB (2 TB)"),
            ("ATA WDC WD40-WCC4E1234567", "wcc4e1234567", 11, 4_000_787_030_016, "WDC WD40- (4 TB)"),
            ("AMD-RAID Array 1", "", Model::RAID, 3_999_667_322_880, "AMD-RAID Array 1 (4 TB)"),
            ("Intel Family Photos", "", Model::RAID, 1_000_204_886_016, "Intel RAID (1 TB)"),
            ("Our Pool", "", Model::STORAGE_SPACES, 480_000_000_000, "Storage Space (480 GB)"),
            ("SanDisk Ultra", "123456", 7, 64_000_000_000, ""),
        ] {
            let system = Model { name: name.into(), serial: serial.into(), bus, bytes, is_system: true };
            assert_eq!(disk(&[other.clone(), system]), expected);
        }
        assert_eq!(disk(&[other]), "");
    }

    #[test]
    fn virtual_displays_are_left_out_and_built_in_graphics_come_last() {
        let found = gpus(&[
            ("Meta Virtual Monitor", r"ROOT\DISPLAY\0000"),
            ("AMD Radeon(TM) Graphics", r"PCI\VEN_1002"),
            ("NVIDIA GeForce RTX 5080", r"PCI\VEN_10DE"),
        ]);
        assert_eq!(found, "NVIDIA GeForce RTX 5080, AMD Radeon(TM) Graphics");
        let found = gpus(&[
            ("Intel(R) UHD Graphics 770", r"PCI\VEN_8086"),
            ("Intel(R) Arc(TM) A770 Graphics", r"PCI\VEN_8086"),
        ]);
        assert_eq!(found, "Intel(R) Arc(TM) A770 Graphics, Intel(R) UHD Graphics 770");
    }

    #[test]
    fn monitors_show_model_size_and_rate() {
        let aoc = Some((0xE305, 0x2402));
        let monitor = |name: &str, model, (width, height), refresh_hz| RawMonitor {
            name: name.into(),
            model,
            width,
            height,
            refresh_hz,
            ..RawMonitor::default()
        };
        let found = describe_monitors(&[
            monitor("CU34G2XP", aoc, (1440, 3440), 179.98),
            monitor("", aoc, (2560, 1600), 59.94),
            RawMonitor { is_virtual: true, ..monitor("Meta Virtual Monitor", None, (1920, 1080), 60.0) },
        ]);
        assert_eq!(found, "AOC CU34G2XP 3440×1440 180 Hz, 2560×1600 60 Hz");
        let forced = RawMonitor { is_name_forced: true, ..monitor("Anna's screen", aoc, (1920, 1080), 60.0) };
        assert_eq!(describe_monitors(&[forced]), "1920×1080 60 Hz");
        assert_eq!(describe_monitors(&[monitor("AOC 24G2", aoc, (0, 0), 0.0)]), "AOC 24G2");
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean(" A\u{200B}  B\u{7} "), "A B");
        assert_eq!(clean("o.e.m."), "");
        assert_eq!(clean(&"x".repeat(100)).len(), MAX_NAME);
    }

    /// The details of this PC, to hold against `HotCPU.RustCompare windows`.
    #[cfg(windows)]
    #[test]
    #[ignore = "shows the state of this computer"]
    fn hardware_of_this_computer() {
        let hardware = read();
        let all = hardware.rows().map(|(_, value)| text::fold(value)).collect::<Vec<_>>().join("\n");
        for model in crate::disks::read_models() {
            assert!(model.serial.len() < 6 || !all.contains(&text::fold(&model.serial)), "a serial number");
        }
        hardware.rows().for_each(|(label, value)| println!("{label}: {value}"));
    }
}
