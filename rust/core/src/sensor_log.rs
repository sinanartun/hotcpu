//! Writes the sensors that the user chose into a file, as CSV, JSON or text.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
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
    /// One warning per outage, even with a one-second logging interval.
    failed_path: Option<String>,
}

type LogResult<T> = Result<T, (&'static str, io::Error)>;

/// Used by Settings and again at write time, since the target may have changed.
pub fn check_path(name: &str) -> io::Result<()> {
    let path = Path::new(name);
    if path.file_name().is_none() || matches!(name.rsplit(['/', '\\']).next().unwrap_or("").trim(), "" | "." | "..") {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "A log file name is required"));
    }
    match fs::symlink_metadata(path) {
        Ok(info) if !info.is_file() => Err(io::Error::new(io::ErrorKind::InvalidInput, "Not a regular log file")),
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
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

    /// The translation key for a tray warning, once until logging succeeds or the path changes.
    pub fn write(&mut self, entry: &Entry, settings: &Settings, now: DateTime) -> Option<&'static str> {
        if let Err((stage, error)) = self.try_write(entry, settings, now) {
            if self.failed_path.as_ref() != Some(&settings.log_path) {
                self.failed_path = Some(settings.log_path.clone());
                log::error("Logger", stage, &error.into());
                return Some("SettingsForm_Logging_WriteFailed");
            }
        } else {
            self.failed_path = None;
        }
        None
    }

    fn try_write(&self, entry: &Entry, settings: &Settings, now: DateTime) -> LogResult<()> {
        let (header, row) = match Format::parse(&settings.log_format) {
            Format::Json => (None, json(entry)),
            Format::Txt => (None, txt(entry)),
            Format::Csv => (
                Some(csv_row("Timestamp", entry.columns.iter().map(|(name, _)| csv(name)))),
                csv_row(&csv(&entry.time), entry.columns.iter().map(|(_, v)| csv(&number(*v)))),
            ),
        };
        append(&row, || open_log(&settings.log_path, header.as_deref(), now))
    }
}

/// Retry preparation once if the destination disappeared. Never replay a possibly partial write.
fn append<'a>(row: &str, mut open: impl FnMut() -> LogResult<(File, Option<&'a str>)>) -> LogResult<()> {
    let (mut file, header) = match open() {
        Err((_, e)) if e.kind() == io::ErrorKind::NotFound => open()?,
        result => result?,
    };
    let text = match header {
        Some(header) => format!("{header}{NEW_LINE}{row}{NEW_LINE}"),
        None => format!("{row}{NEW_LINE}"),
    };
    file.write_all(text.as_bytes()).map_err(|e| ("Writing sensor log", e))
}

/// Return the open file and the header it still needs. Only rotate a readable, regular CSV.
fn open_log<'a>(name: &str, header: Option<&'a str>, now: DateTime) -> LogResult<(File, Option<&'a str>)> {
    check_path(name).map_err(|e| ("Checking sensor log path", e))?;
    let path = Path::new(name);
    if let Some(folder) = path.parent().filter(|f| !f.as_os_str().is_empty()) {
        fs::create_dir_all(folder).map_err(|e| ("Creating sensor log folder", e))?;
    }
    let file = OpenOptions::new()
        .append(true)
        .read(header.is_some())
        .create(true)
        .open(path)
        .map_err(|e| ("Opening sensor log", e))?;
    let Some(header) = header else { return Ok((file, None)) };
    let line = read_header(&file).map_err(|e| ("Reading sensor log header", e))?;
    if line.is_empty() {
        return Ok((file, Some(header)));
    }
    if line.trim_start_matches('\u{feff}').trim_end_matches(['\r', '\n']) == header {
        return Ok((file, None));
    }

    let day = format!("{:04}{:02}{:02}", now.year, now.month, now.day);
    let old = format!("{name}.{day}_{:02}{:02}{:02}.bak", now.hour, now.minute, now.second);
    if Path::new(&old).try_exists().map_err(|e| ("Checking sensor log backup", e))? {
        return Err(("Backing up sensor log", io::ErrorKind::AlreadyExists.into()));
    }
    check_path(name).map_err(|e| ("Checking sensor log before backup", e))?;
    fs::rename(path, old).map_err(|e| ("Backing up sensor log", e))?;
    let new = File::create_new(path).map_err(|e| ("Creating new sensor log", e))?;
    Ok((new, Some(header)))
}

/// A quoted sensor name can span lines. Refuse an incomplete or oversized header before rotation.
fn read_header(file: &File) -> io::Result<String> {
    let mut reader = BufReader::new(file).take(1024 * 1024);
    let mut header = String::new();
    let mut quoted = false;
    loop {
        let start = header.len();
        let count = reader.read_line(&mut header)?;
        if reader.limit() == 0 || (count == 0 && quoted) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid sensor log header"));
        }
        // Escaped quotes always come in pairs.
        quoted ^= header[start..].matches('"').count() % 2 == 1;
        if !quoted {
            return Ok(header);
        }
    }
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
    fn a_missing_target_is_reopened_once_before_writing() {
        let folder = TempFolder::new();
        for (name, header, row) in [
            ("log.csv", Some("Timestamp,CPU"), "t,45.0"),
            ("log.json", None, r#"{"Timestamp":"t","CPU":45}"#),
            ("log.txt", None, "[t] CPU: 45.0"),
        ] {
            let path = folder.file(name);
            let mut attempts = 0;
            append(row, || {
                attempts += 1;
                if attempts == 1 {
                    return Err(("Opening sensor log", io::Error::from_raw_os_error(2)));
                }
                open_log(path.to_str().unwrap(), header, now())
            })
            .unwrap();
            assert_eq!(attempts, 2);
            let content = fs::read_to_string(path).unwrap();
            assert_eq!(content.lines().collect::<Vec<_>>(), header.into_iter().chain([row]).collect::<Vec<_>>());
        }
    }

    #[test]
    fn retry_is_bounded_and_only_for_missing_targets_before_the_write() {
        use io::ErrorKind::{NotFound, PermissionDenied};
        for (kind, expected) in [(NotFound, 2), (PermissionDenied, 1)] {
            let mut attempts = 0;
            let (stage, error) = append("row", || {
                attempts += 1;
                Err(("Opening sensor log", kind.into()))
            })
            .unwrap_err();
            assert_eq!((attempts, stage, error.kind()), (expected, "Opening sensor log", kind));
        }

        let folder = TempFolder::new();
        let path = folder.file("read-only");
        fs::write(&path, "original").unwrap();
        let mut attempts = 0;
        let (stage, _) = append("row", || {
            attempts += 1;
            Ok((File::open(&path).unwrap(), None))
        })
        .unwrap_err();
        assert_eq!((attempts, stage), (1, "Writing sensor log"));
        assert_eq!(fs::read_to_string(path).unwrap(), "original");
    }

    #[test]
    fn a_warning_is_shown_once_and_logging_resumes_when_the_path_works_again() {
        let folder = TempFolder::new();
        let path = folder.file("measurements");
        let settings = Settings { log_path: path.to_string_lossy().into(), ..Settings::default() };
        let entry = Entry { time: "t".into(), columns: vec![("CPU".into(), Some(45.0))] };
        let mut log = SensorLog::default();
        for _ in 0..2 {
            fs::create_dir(&path).unwrap();
            assert_eq!(log.write(&entry, &settings, now()), Some("SettingsForm_Logging_WriteFailed"));
            assert_eq!(log.write(&entry, &settings, now()), None);
            fs::remove_dir(&path).unwrap();
            assert_eq!(log.write(&entry, &settings, now()), None);
            assert_eq!(fs::read_to_string(&path).unwrap().lines().collect::<Vec<_>>(), ["Timestamp,CPU", "t,45.0"]);
            fs::remove_file(&path).unwrap();
        }
    }

    #[test]
    fn a_backup_collision_preserves_both_files_and_does_not_mix_columns() {
        let folder = TempFolder::new();
        let path = folder.file("sensors.csv");
        let backup = folder.file("sensors.csv.20260508_100000.bak");
        fs::write(&path, "Timestamp,CPU\nt,45.0\n").unwrap();
        fs::write(&backup, "previous").unwrap();
        let settings = Settings { log_path: path.to_string_lossy().into(), ..Settings::default() };
        let entry = Entry { time: "t".into(), columns: vec![("GPU".into(), Some(37.0))] };
        let (_, error) = SensorLog::default().try_write(&entry, &settings, now()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "Timestamp,CPU\nt,45.0\n");
        assert_eq!(fs::read_to_string(backup).unwrap(), "previous");
    }

    #[test]
    fn a_directory_is_never_rotated_or_written_as_a_log() {
        let folder = TempFolder::new();
        let directory = folder.file("photos");
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("original"), b"keep").unwrap();
        let mut settings = Settings::default();
        let entry = Entry { time: "t".into(), columns: vec![] };
        for format in ["CSV", "JSON", "TXT"] {
            settings.log_format = format.into();
            for name in ["photos", "photos\\", "photos/", "missing/subfolder/", "missing/subfolder\\"] {
                settings.log_path = folder.file(name).to_string_lossy().into();
                let result = SensorLog::default().try_write(&entry, &settings, now());
                assert!(directory.is_dir(), "{format}: {name} was moved");
                assert_eq!(fs::read(directory.join("original")).unwrap(), b"keep");
                assert!(result.is_err(), "{format}: {name}");
                assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
            }
        }
    }

    #[test]
    fn a_multiline_sensor_name_does_not_rotate_the_csv_on_every_measurement() {
        let folder = TempFolder::new();
        let path = folder.file("sensors.csv");
        let settings = Settings { log_path: path.to_string_lossy().into(), ..Settings::default() };
        let entry = Entry { time: "t".into(), columns: vec![("CPU\n\"Core\"".into(), Some(45.0))] };
        let log = SensorLog::default();
        log.try_write(&entry, &settings, now()).unwrap();
        log.try_write(&entry, &settings, now()).unwrap();
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(path).unwrap().matches("t,45.0").count(), 2);
    }

    #[test]
    fn a_header_that_cannot_be_read_is_not_a_different_header() {
        let folder = TempFolder::new();
        let path = folder.file("sensors.csv");
        let settings = Settings { log_path: path.to_string_lossy().into(), ..Settings::default() };
        let entry = Entry { time: "t".into(), columns: vec![] };
        for contents in [vec![0xff, 0xff], b"Timestamp,\"unfinished\n".to_vec(), vec![b'x'; 1024 * 1024]] {
            fs::write(&path, &contents).unwrap();
            let (stage, _) = SensorLog::default().try_write(&entry, &settings, now()).unwrap_err();
            assert_eq!(stage, "Reading sensor log header");
            assert!(fs::read(&path).unwrap() == contents);
            assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        }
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
