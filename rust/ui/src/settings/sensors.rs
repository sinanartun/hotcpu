//! The lists of all sensors, to choose some of them.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use hotcpu_core::metrics::{format_bytes_per_second, format_speed};
use hotcpu_core::reading::{Device, Reading, Sensor};
use hotcpu_core::settings::Settings;
use hotcpu_core::temperature::{CELSIUS, Unit};
use hotcpu_core::texts::Texts;
use hotcpu_core::tray::MAIN;
use windows::core::Result;

use super::{Builder, tray_scene};
use crate::canvas::Rect;
use crate::controls::{Control, FONT, Page, Stretch, Tone};

pub(super) struct SensorList {
    pub list: Rc<Control>,
    is_filled: Cell<bool>,
    /// The CPU temperature comes first, and one row always stays checked.
    is_tray: bool,
}

impl SensorList {
    pub fn for_tray(builder: &Builder, page: &Page) -> Result<Self> {
        // Below the animation.
        let top = 10.0 + tray_scene::HEIGHT + 12.0;
        let text = |key| builder.look.text(key).to_owned();
        let (title, note) = (text("SettingsForm_Tray_Title"), text("SettingsForm_Tray_KeepOne"));
        let line = page.paragraph(&title, FONT, Tone::Normal, Rect::new(10.0, top, 540.0, 20.0))?;
        let list = Self::new(page, Rect::new(10.0, top + 25.0, 540.0, 180.0))?;
        // The title gives way to the reason until the next click.
        list.list.keep_one_checked(move |is_refused| {
            line.set_text(if is_refused { &note } else { &title });
            line.set_tone(if is_refused { Tone::Warning } else { Tone::Normal });
        });
        Ok(Self { is_tray: true, ..list })
    }

    /// Fills the rest of the page.
    pub fn new(page: &Page, place: Rect) -> Result<Self> {
        Ok(Self { list: page.list(place, Stretch::Both)?, is_filled: Cell::new(false), is_tray: false })
    }

    /// The first time the list is filled, and after that only the values change.
    pub fn show(&self, reading: &Reading, settings: &Settings, texts: &Texts, chosen: &[String]) {
        let sensors = reading.devices.iter().flat_map(|device| device.sensors.iter().map(move |s| (device, s)));
        let text = |(device, sensor): (&Device, &Sensor)| describe(device, sensor, settings.unit(), texts);
        let cpu = || describe_cpu(reading, settings.unit(), texts);
        if !self.is_filled.replace(true) {
            // Without a choice the icon shows the CPU.
            let is_cpu_chosen = chosen.is_empty() || chosen.iter().any(|id| id == MAIN);
            let first = self.is_tray.then(|| (MAIN.to_owned(), cpu(), is_cpu_chosen));
            let row = |(device, sensor): (&Device, &Sensor)| {
                let is_chosen = chosen.contains(&sensor.identifier);
                (sensor.identifier.clone(), text((device, sensor)), is_chosen)
            };
            let known: HashSet<&str> = sensors.clone().map(|(_, s)| s.identifier.as_str()).collect();
            // Without a row nobody could uncheck them. They get their names when they are read again.
            let is_missing = |id: &&String| *id != MAIN && !known.contains(id.as_str());
            let missing = chosen.iter().filter(is_missing).map(|id| (id.clone(), format!("{id} (--)"), true));
            return self.list.set_rows(first.into_iter().chain(missing).chain(sensors.map(row)));
        }
        let known: HashMap<&str, (&Device, &Sensor)> = sensors.map(|(d, s)| (s.identifier.as_str(), (d, s))).collect();
        self.list.update_rows(|id| if id == MAIN { Some(cpu()) } else { known.get(id).copied().map(text) });
    }

    /// Fills it again with the next reading, after the settings came from a file.
    pub fn forget(&self) {
        self.is_filled.set(false);
    }

    /// What was chosen elsewhere since the list was filled stays chosen.
    pub fn store(&self, chosen: &mut Vec<String>) {
        if self.is_filled.get() {
            let listed = self.list.rows();
            chosen.retain(|id| !listed.contains(id));
            chosen.splice(0..0, self.list.checked_rows());
        }
    }
}

/// The temperature that the main icon shows.
fn describe_cpu(reading: &Reading, unit: Unit, texts: &Texts) -> String {
    let value =
        if reading.has_cpu_temperature() { unit.text(reading.temperature.into(), &texts.culture) } else { "--".into() };
    format!("{} - {} ({value})", reading.cpu_name, texts.get("Widget_Temperature"))
}

fn describe(device: &Device, sensor: &Sensor, unit: Unit, texts: &Texts) -> String {
    let culture = &texts.culture;
    let value = match sensor.unit.as_str() {
        // Network speeds are shown in bits, disk speeds in bytes.
        "B/s" if device.kind.eq_ignore_ascii_case("Network") => format_speed(sensor.value.into()),
        "B/s" => format_bytes_per_second(sensor.value, culture),
        CELSIUS => unit.text(sensor.value.into(), culture),
        unit @ ("RPM" | "%") => format!("{}{unit}", sensor.rounded()),
        unit => format!("{}{unit}", culture.fixed(sensor.value, 1)),
    };
    format!("{} - {} ({value})", device.name, sensor.name)
}
