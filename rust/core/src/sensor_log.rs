//! Writes the sensors that the user chose into a file, as CSV, JSON or text.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;

use crate::log;
use crate::number::Culture;
use crate::reading::{Reading, Sensor};
use crate::settings::Settings;
use crate::text::same;
use crate::time::DateTime;

pub(crate) const NEW_LINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Csv,
    Json,
    Txt,
}

impl Format {
    pub fn parse(name: &str) -> Self {
        let name = name.trim();
        [Format::Json, Format::Txt].into_iter().find(|f| same(name, f.name())).unwrap_or(Format::Csv)
    }

    pub fn name(self) -> &'static str {
        match self {
            Format::Csv => "CSV",
            Format::Json => "JSON",
            Format::Txt => "TXT",
        }
    }
}

/// One row: the columns with their values, empty for a sensor that is missing at the moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub time: String,
    pub columns: Vec<(String, Option<f32>)>,
}

#[derive(Default)]
pub struct SensorLog {
    /// The last column name of each sensor. One that is missing for a moment keeps its column, so
    /// that a new file is not started for it.
    names: HashMap<String, String>,
    /// The file that was written last, and its first line.
    header: Option<(String, String)>,
}

impl SensorLog {
    /// None when there is nothing to write.
    pub fn entry(&mut self, reading: &Reading, settings: &Settings, now: DateTime) -> Option<Entry> {
        let chosen = &settings.log_sensor_ids;
        let find = |id: &String| -> Option<&Sensor> { reading.sensors().find(|s| s.identifier == *id) };
        let values: Vec<f32> = chosen.iter().filter_map(find).map(|s| s.value).collect();
        if values.is_empty() {
            return None;
        }

        let mut columns: Vec<(String, Option<f32>)> = Vec::new();
        for id in chosen {
            let sensor = find(id);
            if let Some(s) = sensor {
                self.names.insert(id.clone(), format!("{} ({})", s.name, s.unit));
            }
            // Never seen yet: no name to give the column.
            let Some(name) = self.names.get(id) else { continue };
            // Two sensors can have the same name, such as two "Core (°C)".
            let mut column = name.clone();
            let mut number = 2;
            while column == "Timestamp" || columns.iter().any(|(c, _)| *c == column) {
                column = format!("{name} #{number}");
                number += 1;
            }
            columns.push((column, sensor.map(|s| s.value)));
        }

        let mut add = |wanted: bool, name: &str, value: f32| {
            if wanted {
                match columns.iter_mut().find(|(c, _)| c == name) {
                    Some(column) => column.1 = Some(value),
                    None => columns.push((name.into(), Some(value))),
                }
            }
        };
        let sum: f64 = values.iter().map(|v| f64::from(*v)).sum();
        add(settings.log_average, "Average", (sum / values.len() as f64) as f32);
        add(settings.log_min, "Min", values.iter().copied().fold(f32::NAN, f32::min));
        add(settings.log_max, "Max", values.iter().copied().fold(f32::NAN, f32::max));
        Some(Entry { time: now.to_string(), columns })
    }

    /// Never fails, but leaves a trace.
    pub fn write(&mut self, entry: &Entry, settings: &Settings, now: DateTime) {
        if settings.log_path.is_empty() {
            return;
        }
        if let Err(e) = self.try_write(entry, settings, now) {
            log::error("Logger", &format!("Cannot write sensor log to {}", settings.log_path), &e.into());
        }
    }

    fn try_write(&mut self, entry: &Entry, settings: &Settings, now: DateTime) -> io::Result<()> {
        let path = Path::new(&settings.log_path);
        if let Some(folder) = path.parent().filter(|f| !f.as_os_str().is_empty()) {
            fs::create_dir_all(folder)?;
        }
        match Format::parse(&settings.log_format) {
            Format::Json => append(path, &json(entry)),
            Format::Txt => append(path, &txt(entry)),
            Format::Csv => {
                let header = csv_row("Timestamp", entry.columns.iter().map(|(name, _)| csv(name)));
                self.start_file(&settings.log_path, header, now)?;
                append(path, &csv_row(&csv(&entry.time), entry.columns.iter().map(|(_, v)| csv(&number(*v)))))
            }
        }
    }

    /// A file with other columns is put aside, and a new one started.
    fn start_file(&mut self, path: &str, header: String, now: DateTime) -> io::Result<()> {
        let mut exists = Path::new(path).exists();
        if exists {
            let known = self.header.take().filter(|(p, _)| same(p, path)).map(|(_, header)| header);
            if known.or_else(|| first_line(path)).as_ref() != Some(&header) {
                let t = now;
                let day = format!("{:04}{:02}{:02}", t.year, t.month, t.day);
                let old = format!("{path}.{day}_{:02}{:02}{:02}.bak", t.hour, t.minute, t.second);
                // When it cannot be moved, the rows go on in the old file.
                exists = Path::new(&old).exists() || fs::rename(path, old).is_err();
            }
        }
        if !exists {
            append(Path::new(path), &header)?;
        }
        self.header = Some((path.into(), header));
        Ok(())
    }
}

fn append(path: &Path, line: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().append(true).create(true).open(path)?;
    file.write_all(format!("{line}{NEW_LINE}").as_bytes())
}

fn first_line(path: &str) -> Option<String> {
    let mut line = String::new();
    BufReader::new(File::open(path).ok()?).read_line(&mut line).ok()?;
    Some(line.trim_start_matches('\u{feff}').trim_end_matches(['\r', '\n']).into())
}

/// With a decimal point in every language: a comma would start the next column.
fn number(value: Option<f32>) -> String {
    value.map(|v| Culture::invariant().fixed(v, 1)).unwrap_or_default()
}

fn csv(value: &str) -> String {
    if value.contains([',', '"', '\n']) { format!("\"{}\"", value.replace('"', "\"\"")) } else { value.into() }
}

fn csv_row(first: &str, rest: impl Iterator<Item = String>) -> String {
    rest.fold(first.into(), |row, value| row + "," + &value)
}

fn json(entry: &Entry) -> String {
    let text = |t: &str| serde_json::Value::from(t).to_string();
    let mut line = format!("{{\"Timestamp\":{}", text(&entry.time));
    for (name, value) in &entry.columns {
        let value = match value {
            None => "\"\"".into(),
            Some(v) if v.is_finite() => v.to_string(),
            Some(_) => "null".into(), // JSON knows no "not a number".
        };
        line += &format!(",{}:{value}", text(name));
    }
    line + "}"
}

fn txt(entry: &Entry) -> String {
    let values: Vec<_> = entry.columns.iter().map(|(name, value)| format!("{name}: {}", number(*value))).collect();
    format!("[{}] {}", entry.time, values.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::{Device, cpu_reading, sensor};
    use crate::testing::TempFolder;
    use crate::time::Utc;

    const TEMPERATURE: &str = "Temperature";

    fn now() -> DateTime {
        Utc::parse("2026-05-08T10:00:00Z").unwrap().parts()
    }

    fn reading(sensors: &[(&str, f32, &str)]) -> Reading {
        let sensors = sensors.iter().map(|(name, value, id)| sensor(name, *value, TEMPERATURE, "°C", id)).collect();
        cpu_reading(65.0, vec![Device { name: "CPU".into(), kind: "Cpu".into(), sensors }])
    }

    fn tracking(ids: &[&str]) -> Settings {
        Settings { log_sensor_ids: ids.iter().map(|i| (*i).into()).collect(), ..Settings::default() }
    }

    fn names(entry: &Entry) -> Vec<&str> {
        entry.columns.iter().map(|(name, _)| name.as_str()).collect()
    }

    #[test]
    fn only_the_chosen_sensors_are_logged() {
        let reading = reading(&[("Package", 65.0, "p"), ("Core", 60.0, "0"), ("Core", 70.0, "1")]);
        let mut log = SensorLog::default();
        assert_eq!(log.entry(&reading, &tracking(&[]), now()), None);
        assert_eq!(log.entry(&reading, &tracking(&["other"]), now()), None);
        let entry = log.entry(&reading, &tracking(&["1", "0", "other"]), now()).unwrap();
        assert_eq!(entry.time, "2026-05-08 10:00:00");
        assert_eq!(entry.columns, [("Core (°C)".into(), Some(70.0)), ("Core (°C) #2".into(), Some(60.0))]);
    }

    #[test]
    fn a_sensor_that_is_missing_for_a_moment_keeps_its_column() {
        let mut log = SensorLog::default();
        let settings = tracking(&["a", "b"]);
        let first = log.entry(&reading(&[("A", 40.0, "a"), ("B", 50.0, "b")]), &settings, now()).unwrap();
        let second = log.entry(&reading(&[("A", 41.0, "a")]), &settings, now()).unwrap();
        assert_eq!(names(&first), names(&second));
        assert_eq!(second.columns[1].1, None);
        assert_eq!(txt(&second), "[2026-05-08 10:00:00] A (°C): 41.0, B (°C): ");
        assert_eq!(json(&second), r#"{"Timestamp":"2026-05-08 10:00:00","A (°C)":41,"B (°C)":""}"#);
    }

    #[test]
    fn average_and_limits_are_added() {
        let settings = Settings { log_average: true, log_min: true, log_max: true, ..tracking(&["a", "b", "c"]) };
        let reading = reading(&[("A", 10.0, "a"), ("B", 20.0, "b"), ("C", 33.0, "c")]);
        let entry = SensorLog::default().entry(&reading, &settings, now()).unwrap();
        assert_eq!(
            entry.columns[3..],
            [("Average".into(), Some(21.0)), ("Min".into(), Some(10.0)), ("Max".into(), Some(33.0))]
        );
    }

    #[test]
    fn csv_values_are_quoted_when_needed() {
        assert_eq!(csv("a,b"), "\"a,b\"");
        assert_eq!(csv("a \"b\""), "\"a \"\"b\"\"\"");
        assert_eq!(csv("line1\nline2"), "\"line1\nline2\"");
        assert_eq!(number(Some(45.5)), "45.5");
    }

    #[test]
    fn a_file_with_other_columns_is_put_aside() {
        let folder = TempFolder::new();
        let path = folder.file("logs/sensors.csv");
        let settings = Settings { log_path: path.to_string_lossy().into(), ..Settings::default() };
        let entry = |names: &[&str]| Entry {
            time: "t".into(),
            columns: names.iter().map(|n| ((*n).into(), Some(65.5))).collect(),
        };
        let lines = || fs::read_to_string(&path).unwrap().lines().map(String::from).collect::<Vec<_>>();
        let files = || fs::read_dir(folder.file("logs")).unwrap().count();

        SensorLog::default().write(&entry(&["Package (°C)"]), &settings, now());
        let mut log = SensorLog::default(); // HotCPU was started again.
        log.write(&entry(&["Package (°C)"]), &settings, now());
        assert_eq!(lines(), ["Timestamp,Package (°C)", "t,65.5", "t,65.5"]);
        assert_eq!(files(), 1);

        log.write(&entry(&["Package (°C)", "Core"]), &settings, now());
        assert_eq!(lines(), ["Timestamp,Package (°C),Core", "t,65.5,65.5"]);
        assert!(folder.file("logs/sensors.csv.20260508_100000.bak").exists());
        assert_eq!(files(), 2);
    }

    #[test]
    fn formats_are_known_by_name() {
        for (name, format) in [("", "CSV"), ("  json ", "JSON"), ("Txt", "TXT"), ("garbage", "CSV")] {
            assert_eq!(Format::parse(name).name(), format);
        }
    }
}
