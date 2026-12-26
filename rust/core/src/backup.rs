//! Settings in a file that can be loaded on another PC. What belongs to one PC is neither written
//! nor read: it would point at hardware, monitors or folders that do not exist there.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use serde::Deserialize;
use serde::de::{Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, json};

use crate::log::{self, Problem};
use crate::settings::{Settings, decode};
use crate::texts;

const MAX_FILE_BYTES: u64 = 1_000_000;
const APP: &str = "HotCPU";

#[rustfmt::skip]
const PC_BOUND: &[&str] = &[
    "TraySensorIds", "LogSensorIds", "LogEnabled", "LogPath", "CpuTdp", "CpuBaseClock", "CpuBoostClock",
    "CpuWidgetX", "CpuWidgetY", "GpuWidgetX", "GpuWidgetY", "CostWidgetX", "CostWidgetY", "RamWidgetX", "RamWidgetY",
    "NetworkWidgetX", "NetworkWidgetY", "DiskWidgetX", "DiskWidgetY", "WidgetPositions", "ArrangedWidgetStyle",
    "DiskWidgetDiskId", "Monitors",
    // Startup also needs a change in Windows, which a file must not make.
    "StartWithWindows", "AutoElevateAtStartup", "DriverSetupOffered", "LastUpdateCheckUtc", "OfferedUpdate",
    // A permission counts only on the PC where the user gave it.
    "SendErrorReports", "ErrorReportsOffered",
    // A file from someone else must not redirect the benchmark results.
    "BenchmarkUploadUrl",
];

const GPU_LIMITS: [&str; 3] = ["GpuWarmThreshold", "GpuHotThreshold", "GpuCriticalThreshold"];

pub fn export(settings: &Settings) -> String {
    let mut values = settings.to_value();
    values.retain(|name, _| !PC_BOUND.contains(&name.as_str()));
    format!("{:#}", json!({ "App": APP, "Settings": values }))
}

/// The current settings with the values from a file. Settings that the file does not have, because
/// it is older, stay as they are. Also reads a copy of settings.json. None when it is not a settings
/// file or is damaged.
pub fn import(text: &str, current: &Settings) -> Option<Settings> {
    read(text, current).unwrap_or_else(|problem| {
        log::error("Settings", "The settings file could not be read", &problem);
        None
    })
}

fn read(text: &str, current: &Settings) -> Result<Option<Settings>, Problem> {
    let Value::Object(mut root) = serde_json::from_str::<Strict>(text)?.0 else { return Ok(None) };
    let values = match root.get("App") {
        Some(Value::String(app)) if app == APP => match root.remove("Settings") {
            Some(Value::Object(values)) => values,
            _ => return Ok(None),
        },
        None | Some(Value::Null | Value::String(_)) => root,
        Some(_) => return Ok(None),
    };
    if !values.contains_key("WarmThreshold") {
        return Ok(None);
    }

    let mut merged = current.to_value();
    // Files from before the GPU had limits of its own: one set was meant for both.
    if !GPU_LIMITS.iter().any(|name| values.contains_key(*name)) {
        GPU_LIMITS.iter().for_each(|name| drop(merged.insert((*name).into(), Value::Null)));
    }
    for (name, value) in values {
        if merged.contains_key(&name) && !PC_BOUND.contains(&name.as_str()) {
            merged.insert(name, value);
        }
    }

    let mut result: Settings = serde_json::from_value(Value::Object(merged))?;
    result.language = result.language.filter(|l| texts::LANGUAGES_IN_ORDER.contains(&l.as_str()));
    result.repair();
    Ok(Some(result))
}

pub fn import_file(path: &Path, current: &Settings) -> Option<Settings> {
    let read = std::fs::metadata(path)
        .and_then(|file| if file.len() <= MAX_FILE_BYTES { std::fs::read(path).map(Some) } else { Ok(None) });
    match read {
        Ok(bytes) => import(&decode(&bytes?), current),
        Err(e) => {
            log::error("Settings", "The settings file could not be opened", &e.into());
            None
        }
    }
}

/// JSON in which no name comes twice: such a file was put together by hand, and it is not clear
/// which value is meant.
struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(StrictVisitor).map(Strict)
    }
}

struct StrictVisitor;

impl<'de> Visitor<'de> for StrictVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(Strict(value)) = list.next_element()? {
            values.push(value);
        }
        Ok(values.into())
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut values = BTreeMap::new();
        while let Some((name, Strict(value))) = map.next_entry::<String, Strict>()? {
            if values.contains_key(&name) {
                return Err(A::Error::custom(format!("{name} comes twice")));
            }
            values.insert(name, value);
        }
        Ok(Value::Object(Map::from_iter(values)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::MonitorPower;
    use crate::temperature::Limits;
    use crate::widgets::Slot;

    fn old_pc() -> Settings {
        let mut settings = Settings {
            use_fahrenheit: true,
            widget_style: "Pillar".into(),
            show_disk_widget: true,
            widget_hotkey: "Ctrl+Alt+H".into(),
            electricity_rate_per_kwh: 0.31,
            language: Some("tr-TR".into()),
            tray_sensor_ids: vec!["/old/1".into()],
            log_sensor_ids: vec!["/old/2".into()],
            log_path: r"C:\Users\old\log.csv".into(),
            log_enabled: true,
            cpu_widget_x: Some(5000),
            cpu_widget_y: Some(1),
            disk_widget_disk_id: Some("OLD|SERIAL".into()),
            start_with_windows: true,
            benchmark_upload_url: "https://example.com".into(),
            send_error_reports: true,
            error_reports_offered: true,
            monitors: vec![MonitorPower { id: "OLDMON".into(), watts: 30, ..Default::default() }],
            ..Default::default()
        };
        settings.set_cpu_limits(Limits::new(50.0, 60.0, 70.0));
        settings.set_gpu_limits(Limits::new(61.0, 71.0, 81.0));
        settings
    }

    #[test]
    fn portable_settings_travel_and_the_others_stay() {
        let json = export(&old_pc());
        for secret in ["/old/", "log.csv", "SERIAL", "OLDMON", "example.com", "5000"] {
            assert!(!json.contains(secret), "{secret}");
        }

        let here = Settings {
            tray_sensor_ids: vec!["/new/1".into()],
            log_path: r"D:\log.csv".into(),
            cpu_widget_x: Some(10),
            cpu_widget_y: Some(20),
            disk_widget_disk_id: Some("NEW".into()),
            ..Default::default()
        };
        let result = import(&json, &here).unwrap();
        assert_eq!(result.cpu_limits(), Limits::new(50.0, 60.0, 70.0));
        assert_eq!(result.gpu_limits(), Limits::new(61.0, 71.0, 81.0));
        assert!(result.use_fahrenheit && result.show_disk_widget);
        assert_eq!((result.widget_style.as_str(), result.widget_hotkey.as_str()), ("Pillar", "Ctrl+Alt+H"));
        assert_eq!((result.electricity_rate_per_kwh, result.language.as_deref()), (0.31, Some("tr-TR")));

        assert_eq!(result.tray_sensor_ids, ["/new/1"]);
        assert_eq!((result.log_path.as_str(), result.disk_widget_disk_id.as_deref()), (r"D:\log.csv", Some("NEW")));
        let (slot, spot) = result.arranged_spots()[0];
        assert_eq!((slot, spot.x, spot.y), (Slot::Cpu, 10, 20));
        assert!(!result.start_with_windows && !result.log_enabled && result.monitors.is_empty());
        assert_eq!(result.benchmark_upload_url, "");
    }

    #[test]
    fn values_of_another_pc_are_ignored_even_when_a_file_has_them() {
        let raw = serde_json::to_string(&old_pc()).unwrap();
        let result = import(&raw, &Settings::default()).unwrap();
        assert_eq!(result.widget_style, "Pillar");
        assert!(result.tray_sensor_ids.is_empty() && result.widget_positions.is_empty());
        assert_eq!(result.benchmark_upload_url, "");
        assert!(!result.send_error_reports && !result.error_reports_offered);
    }

    #[test]
    fn older_file_keeps_what_it_does_not_have_and_uses_its_limits_for_the_gpu() {
        let mut here = Settings { widget_hotkey: "Ctrl+F9".into(), ..Default::default() };
        here.set_gpu_limits(Limits::new(60.0, 75.0, 85.0));
        let file = r#"{"WarmThreshold":51,"HotThreshold":62,"CriticalThreshold":73,"FromTheFuture":[1]}"#;
        let result = import(file, &here).unwrap();
        assert_eq!(result.cpu_limits(), Limits::new(51.0, 62.0, 73.0));
        assert_eq!(result.gpu_limits(), result.cpu_limits());
        assert_eq!(result.widget_hotkey, "Ctrl+F9");
    }

    #[test]
    fn broken_files_are_refused() {
        for file in [
            "",
            "not json",
            "[1,2]",
            "null",
            "{}",
            r#"{"App":"HotCPU"}"#,
            r#"{"App":7,"WarmThreshold":50}"#,
            r#"{"App":"HotCPU","Settings":{"WarmThreshold":"hot"}}"#,
            r#"{"App":"HotCPU","Settings":{"WarmThreshold":50,"WarmThreshold":51}}"#,
            r#"{"App":"HotCPU","Settings":{"WarmThreshold":50"#,
        ] {
            assert_eq!(import(file, &Settings::default()), None, "{file}");
        }
    }

    #[test]
    fn values_out_of_range_are_repaired() {
        let file = r#"{"WarmThreshold":-5,"HotThreshold":900,"CriticalThreshold":1,"RefreshIntervalMs":0,"Language":"xx-YY","TrayFontFamily":null}"#;
        let result = import(file, &Settings::default()).unwrap();
        assert_eq!((result.refresh_interval_ms, result.warm_threshold), (250, 30.0));
        assert_eq!((result.language, result.tray_font_family.as_str()), (None, "Segoe UI"));
    }
}
