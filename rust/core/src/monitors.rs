//! The monitors that are connected now, for the cost of their power.

/// What Windows says about a monitor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawMonitor {
    pub name: String,
    /// The maker's code and the model's number, when the monitor gives them.
    pub model: Option<(u16, u16)>,
    /// Such as `\\?\DISPLAY#AOC2402#5&2b3f…`.
    pub device_path: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: f64,
    pub is_virtual: bool,
    /// Whether the name comes from Windows and not from the monitor.
    pub is_name_forced: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// The same after a restart and at another port, such as "AOC-2402". The settings refer to it.
    /// Equal models also get a part of their path.
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
}

impl Monitor {
    /// What a monitor of this size usually draws.
    pub fn default_watts(&self) -> i32 {
        let is_wide = self.width >= 2 * self.height && self.height > 0;
        if self.height >= 2160 || is_wide { 45 } else { 30 }
    }
}

pub fn describe(raw: &[RawMonitor]) -> Vec<Monitor> {
    let ids: Vec<String> = raw.iter().map(base_id).collect();
    let describe = |(i, m): (usize, &RawMonitor)| {
        let is_twin = ids.iter().filter(|id| **id == ids[i]).count() > 1;
        let place = m.device_path.split('#').nth(2).unwrap_or(&m.device_path);
        let name = m.name.trim();
        Monitor {
            id: if is_twin { format!("{}-{:08X}", ids[i], hash(place)) } else { ids[i].clone() },
            name: if name.is_empty() { format!("Monitor {}", i + 1) } else { name.into() },
            width: m.width,
            height: m.height,
        }
    };
    raw.iter().enumerate().map(describe).collect()
}

fn base_id(monitor: &RawMonitor) -> String {
    if let Some((maker, product)) = monitor.model
        && maker != 0
    {
        return format!("{}-{product:04X}", maker_code(maker));
    }
    match monitor.device_path.split('#').nth(1) {
        Some(part) if !part.is_empty() => crate::text::fold(part),
        _ => format!("MON-{:08X}", hash(&monitor.device_path)),
    }
}

/// Three letters of five bits each; Windows gives the two bytes in the wrong order.
pub fn maker_code(maker: u16) -> String {
    let bits = maker.swap_bytes();
    let letters = [10, 5, 0].map(|shift| (bits >> shift & 0x1F) as u8);
    if letters.iter().all(|l| (1..=26).contains(l)) {
        letters.iter().map(|l| char::from(b'A' - 1 + l)).collect()
    } else {
        format!("{maker:04X}")
    }
}

/// FNV-1a over UTF-16 units in capitals. It is saved in the settings, so it has to stay.
fn hash(text: &str) -> u32 {
    let units = crate::text::fold(text);
    units.encode_utf16().fold(2_166_136_261, |hash, unit| (hash ^ u32::from(unit)).wrapping_mul(16_777_619))
}

/// The monitors of the desktop. Empty when Windows does not say.
#[cfg(windows)]
pub fn connected() -> Vec<Monitor> {
    describe(&read())
}

#[cfg(windows)]
pub fn read() -> Vec<RawMonitor> {
    use windows::Win32::Devices::Display::*;
    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};

    let (mut paths, mut modes) = (Vec::new(), Vec::new());
    // The number can change between the two calls.
    for attempt in 0.. {
        let (mut path_count, mut mode_count) = (0, 0);
        // SAFETY: the lists are as long as the counts say.
        let result = unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) != ERROR_SUCCESS {
                return Vec::new();
            }
            paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
            modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if result == ERROR_SUCCESS {
            paths.truncate(path_count as usize);
            modes.truncate(mode_count as usize);
            break;
        }
        if result != ERROR_INSUFFICIENT_BUFFER || attempt == 3 {
            return Vec::new();
        }
    }

    let mut monitors: Vec<RawMonitor> = Vec::new();
    for path in &paths {
        let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        name.header.size = size_of_val(&name) as u32;
        name.header.adapterId = path.targetInfo.adapterId;
        name.header.id = path.targetInfo.id;
        // SAFETY: the header gives the size and the kind of the question.
        if unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } != 0 {
            continue;
        }
        let text = |units: &[u16]| {
            let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
            String::from_utf16_lossy(&units[..end])
        };
        let device_path = text(&name.monitorDevicePath);
        // Mirrored screens come once for every source.
        if !device_path.is_empty() && monitors.iter().any(|m| crate::text::same(&m.device_path, &device_path)) {
            continue;
        }
        // SAFETY: every bit pattern is a valid number, and the kind says which mode it is.
        let (flags, (width, height)) = unsafe {
            let mode = modes.get(path.sourceInfo.Anonymous.modeInfoIdx as usize);
            let source = mode.filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE);
            let size = source.map_or((0, 0), |m| (m.Anonymous.sourceMode.width, m.Anonymous.sourceMode.height));
            (name.flags.Anonymous.value, size)
        };
        let refresh = path.targetInfo.refreshRate;
        monitors.push(RawMonitor {
            name: text(&name.monitorFriendlyDeviceName),
            model: (flags & 4 != 0).then_some((name.edidManufactureId, name.edidProductCodeId)),
            device_path,
            width,
            height,
            refresh_hz: match refresh.Denominator {
                0 => 0.0,
                denominator => f64::from(refresh.Numerator) / f64::from(denominator),
            },
            is_virtual: name.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL,
            is_name_forced: flags & 2 != 0,
        });
    }
    monitors
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "AOC" as Windows gives it.
    const AOC: u16 = 0xE305;

    fn monitor(name: &str, model: Option<(u16, u16)>, path: &str) -> RawMonitor {
        RawMonitor {
            name: name.into(),
            model,
            device_path: path.into(),
            width: 1920,
            height: 1080,
            ..Default::default()
        }
    }

    #[test]
    fn the_id_comes_from_the_model() {
        assert_eq!((maker_code(AOC).as_str(), maker_code(0xFFFF).as_str()), ("AOC", "FFFF"));
        let all = describe(&[
            monitor("CU34G2XP", Some((AOC, 0x2402)), "a"),
            monitor(" ", None, r"\\?\DISPLAY#Dela1b2#5&1&0"),
            monitor("", None, "odd"),
        ]);
        assert_eq!((all[0].id.as_str(), all[0].name.as_str()), ("AOC-2402", "CU34G2XP"));
        assert_eq!((all[1].id.as_str(), all[1].name.as_str()), ("DELA1B2", "Monitor 2"));
        assert!(all[2].id.starts_with("MON-") && all[2].id.len() == 12);
    }

    #[test]
    fn equal_models_differ_by_their_place() {
        let twin = |place: &str| monitor("U2720Q", Some((AOC, 1)), &format!(r"\\?\DISPLAY#AOC0001#{place}#{{guid}}"));
        let (a, b) = (twin("5&1&0&UID1"), twin("5&1&0&UID2"));
        let both = describe(&[a.clone(), b.clone()]);
        assert!(both[0].id.starts_with("AOC-0001-") && both[0].id != both[1].id);
        assert_eq!(describe(&[b, a])[1].id, both[0].id);
    }

    #[test]
    fn wide_and_large_monitors_draw_more() {
        for (width, height, watts) in
            [(1920, 1080, 30), (3440, 1440, 45), (3840, 2160, 45), (2560, 1440, 30), (0, 0, 30)]
        {
            let monitor = Monitor { id: String::new(), name: String::new(), width, height };
            assert_eq!(monitor.default_watts(), watts, "{width}x{height}");
        }
    }

    /// The monitors of this PC, to hold against `HotCPU.RustCompare windows`.
    #[cfg(windows)]
    #[test]
    #[ignore = "shows the state of this computer"]
    fn monitors_of_this_computer() {
        for m in connected() {
            println!("monitor {} {} {}x{}", m.id, m.name, m.width, m.height);
        }
    }
}
