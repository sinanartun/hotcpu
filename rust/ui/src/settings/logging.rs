//! Writing the values to a file.

use std::rc::Rc;

use hotcpu_core::settings::Settings;
use windows::core::Result;

use super::Builder;
use super::sensors::SensorList;
use crate::canvas::Rect;
use crate::controls::{Control, Page, Role};

const X: f32 = 20.0;
const FORMATS: [&str; 3] = ["CSV", "JSON", "TXT"];

pub(super) struct Logging {
    is_on: Rc<Control>,
    pub(super) path: Rc<Control>,
    seconds: Rc<Control>,
    format: Rc<Control>,
    average: Rc<Control>,
    min: Rc<Control>,
    max: Rc<Control>,
    pub sensors: SensorList,
}

impl Logging {
    pub fn build(builder: &Builder, page: &Page) -> Result<Self> {
        let look = builder.look;
        let text = |key| look.text(key);
        let is_on = page.check(text("SettingsForm_Logging_Enable"), X, 20.0)?;

        page.label(text("SettingsForm_Logging_LogPath"), X, 60.0)?;
        let path = page.input(X, 83.0, 440.0)?;
        let browse = page.button("...", Role::Normal, X + 450.0, 83.0, 40.0)?;
        builder.on_change(&browse, |shell, parts| {
            let filter = shell.look.text("SettingsForm_Logging_BrowseFilter");
            if let Some(file) = shell.choose_file(filter, "", true) {
                parts.logging.path.set_text(&file.to_string_lossy());
            }
        });

        let (interval, format) = (text("SettingsForm_Logging_Interval"), text("SettingsForm_Logging_Format"));
        let column = (X + builder.width(interval).max(builder.width(format)) + 8.0).max(150.0);
        page.label(interval, X, 129.0)?;
        let seconds = page.number((column, 122.0, 80.0), (1, 3600), 1)?;
        page.label(format, X, 163.0)?;
        let format = page.combo(column, 156.0, 100.0, None)?;
        format.add_choices(FORMATS);

        page.label(text("SettingsForm_Logging_Stats"), X, 198.0)?;
        let mut left = X;
        let mut statistic = |key| {
            let check = page.check(text(key), left, 218.0)?;
            left += (look.check_width(text(key)) + 8.0).max(60.0);
            Ok::<_, windows::core::Error>(check)
        };
        let average = statistic("SettingsForm_Logging_Stats_Avg")?;
        let min = statistic("SettingsForm_Logging_Stats_Min")?;
        let max = statistic("SettingsForm_Logging_Stats_Max")?;

        page.label(text("SettingsForm_Logging_SelectSensors"), X, 256.0)?;
        let all = text("SettingsForm_SelectAll");
        let all = page.check(all, (X + 400.0).min(560.0 - look.check_width(all)), 253.0)?;
        let sensors = SensorList::new(page, Rect::new(X, 279.0, 520.0, 150.0))?;
        // Not itself: it would never go.
        let (list, choose_all) = (Rc::clone(&sensors.list), Rc::downgrade(&all));
        all.on_change(move || {
            if let Some(all) = choose_all.upgrade() {
                list.check_all(all.is_checked());
            }
        });
        Ok(Self { is_on, path, seconds, format, average, min, max, sensors })
    }

    pub fn load(&self, settings: &Settings) {
        self.is_on.set_checked(settings.log_enabled);
        self.path.set_text(&settings.log_path);
        self.seconds.set_number(settings.log_interval_seconds);
        self.format.choose(FORMATS.iter().position(|f| *f == settings.log_format).unwrap_or(0));
        self.average.set_checked(settings.log_average);
        self.min.set_checked(settings.log_min);
        self.max.set_checked(settings.log_max);
    }

    pub fn store(&self, settings: &mut Settings) {
        settings.log_enabled = self.is_on.is_checked();
        settings.log_path = self.path.text();
        settings.log_interval_seconds = self.seconds.number();
        settings.log_format = FORMATS[self.format.choice().unwrap_or(0)].into();
        settings.log_average = self.average.is_checked();
        settings.log_min = self.min.is_checked();
        settings.log_max = self.max.is_checked();
        self.sensors.store(&mut settings.log_sensor_ids);
    }
}
