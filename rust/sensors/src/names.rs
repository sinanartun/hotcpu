// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The names HotCPU shows, made from the ones the hardware reports. Same rules as
//! `Helpers/StringHelper.cs` in the C# program.

use std::cmp::Ordering;

use regex_lite::{Regex, RegexBuilder};

fn pattern(text: &str) -> Regex {
    RegexBuilder::new(text).case_insensitive(true).build().expect("valid pattern")
}

/// "AMD Ryzen(TM) 9 9950X 16-Core Processor" becomes "AMD Ryzen 9 9950X".
pub fn simplify_hardware(name: &str) -> String {
    if name.trim().is_empty() {
        return name.into();
    }
    let mut name = name.to_owned();
    for clutter in [
        r"\s*(\((TM|R|C)\)|\[(TM|R|C)\]|®|™|©)",
        r"\s+Processor",
        r"\s+\d+-(Core|Thread|Way)",
        r"\s*@?\s*\d+(\.\d+)?\s*GHz",
        r"\s+Disk Device",
    ] {
        name = pattern(clutter).replace_all(&name, "").into_owned();
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");

    // "KINGSTON SA400" becomes "Kingston Sa400".
    let upper = name.chars().filter(|c| c.is_uppercase()).count();
    if upper as f64 / name.chars().count() as f64 > 0.7 { title_case(&name) } else { name }
}

fn title_case(name: &str) -> String {
    let mut in_word = false;
    name.chars()
        .flat_map(|c| {
            let first = c.is_alphabetic() && !in_word;
            in_word = c.is_alphabetic() || (in_word && c.is_numeric());
            if first { c.to_uppercase().collect::<Vec<_>>() } else { c.to_lowercase().collect() }
        })
        .collect()
}

/// Takes the parts out of a sensor's name that its device already says: "GPU Core" becomes "Core".
pub fn clean_sensor(name: &str, hardware: &str) -> String {
    if name.trim().is_empty() {
        return "Sensor".into();
    }
    let own_device = format!(r"^{}\s*[-_]?\s*", regex_lite::escape(hardware));
    let name = pattern(&own_device).replace(name, "");
    let name = pattern(r"^(CPU|GPU|Memory|Disk)\s+").replace(&name, "");
    match name.to_ascii_lowercase().as_str() {
        "temperature" | "gpu core" => return "Core".into(),
        "package" => return "Package".into(),
        "tctl/tdie" => return "Core (Tctl/Tdie)".into(),
        _ => {}
    }
    if name.trim().is_empty() {
        return "Core".into();
    }
    name.trim().trim_start_matches('-').trim().into()
}

/// The order .NET sorts names in. Sensor numbers are given out in this order, so they are only
/// the same as LibreHardwareMonitor's when the order is.
pub fn compare(a: &str, b: &str) -> Ordering {
    const BEFORE_DIGITS: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    let key = |c: char| match BEFORE_DIGITS.find(c) {
        Some(place) => (0, place as u32),
        None if c.is_numeric() => (1, c as u32),
        None => (2, c.to_lowercase().next().unwrap_or(c) as u32),
    };
    // Lowercase goes first when nothing else differs.
    let case = |s: &str| s.chars().map(char::is_uppercase).collect::<Vec<_>>();
    a.chars().map(key).cmp(b.chars().map(key)).then_with(|| case(a).cmp(&case(b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_names_lose_their_clutter() {
        assert_eq!(simplify_hardware("AMD Radeon(TM) Graphics"), "AMD Radeon Graphics");
        assert_eq!(simplify_hardware("AMD Ryzen 9 9950X3D 16-Core Processor"), "AMD Ryzen 9 9950X3D");
        assert_eq!(simplify_hardware("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz"), "Intel Core i7-8700K CPU");
        assert_eq!(simplify_hardware("NVIDIA GeForce RTX 5080"), "NVIDIA GeForce RTX 5080");
        assert_eq!(simplify_hardware("NVIDIA TITAN RTX"), "Nvidia Titan Rtx");
    }

    #[test]
    fn sensor_names_do_not_repeat_the_device() {
        let clean = |name| clean_sensor(name, "NVIDIA GeForce RTX 5080");
        assert_eq!(clean("GPU Core"), "Core");
        assert_eq!(clean("GPU Memory Junction"), "Memory Junction");
        assert_eq!(clean("D3D 3D"), "D3D 3D");
        assert_eq!(clean("GPU"), "GPU");
        assert_eq!(clean("GPU Package"), "Package");
        assert_eq!(clean("NVIDIA GeForce RTX 5080 - Hot Spot"), "Hot Spot");
        assert_eq!(clean(" "), "Sensor");
    }

    #[test]
    fn names_sort_like_in_dotnet() {
        let mut names =
            ["D3D VR", "D3D Copy", "D3D Compute_1", "D3D 3D", "D3D Compute 0", "D3D copy", "D3D Video Decode"];
        names.sort_by(|a, b| compare(a, b));
        assert_eq!(
            names,
            ["D3D 3D", "D3D Compute 0", "D3D Compute_1", "D3D copy", "D3D Copy", "D3D Video Decode", "D3D VR"]
        );
    }
}
