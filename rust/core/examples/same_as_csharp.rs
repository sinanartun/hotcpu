//! Answers the questions that `HotCPU.RustCompare core` asks the C# program too.
//! Usage: same_as_csharp <questions.json> <answers.json>

use std::path::Path;
use std::time::Duration;

use hotcpu_core::alerts::AlertMonitor;
use hotcpu_core::backup;
use hotcpu_core::disks::{self, DiskTracker, Sample};
use hotcpu_core::layout::{self, Area, Item, Point, Size};
use hotcpu_core::metrics::{self, MetricsTracker};
use hotcpu_core::monitor;
use hotcpu_core::monitors::{self, RawMonitor};
use hotcpu_core::number::Culture;
use hotcpu_core::power::{self, PowerTracker};
use hotcpu_core::reading::{CpuStatus, Device, Reading, Sensor};
use hotcpu_core::sensor_log::SensorLog;
use hotcpu_core::settings::{Settings, Spot};
use hotcpu_core::temperature::Unit;
use hotcpu_core::texts::Texts;
use hotcpu_core::theme::{self, Color};
use hotcpu_core::time::Utc;
use hotcpu_core::tray::{self, TrayStatus};
use hotcpu_core::widgets::{DeviceMetrics, Slot, Style};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Questions {
    folder: String,
    settings_files: Vec<String>,
    cultures: Vec<String>,
    full_cultures: Vec<String>,
    keys: Vec<String>,
    numbers: Vec<f64>,
    readings: Vec<Moment>,
    runs: Vec<Run>,
    computers: Vec<Moment>,
    disks: Vec<Vec<DiskInput>>,
    monitors: Vec<Vec<MonitorInput>>,
    desktops: Vec<Desktop>,
    colors: Vec<[u8; 3]>,
}

/// Slot, widget scale, saved position and pinned bounds.
type WidgetInput = (usize, f32, Option<[i32; 2]>, Option<[i32; 4]>);

/// `areas` are the monitors: bounds, working area and scale.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Desktop {
    style: usize,
    areas: Vec<([i32; 4], [i32; 4], f32)>,
    widgets: Vec<WidgetInput>,
    arrangement: Vec<(usize, [i32; 4])>,
}

/// Name, maker, product and path.
type MonitorInput = (String, Option<(u16, u16)>, String, u32, u32);
/// ID, bytes read and bytes written.
type DiskInput = (String, i64, i64);

/// Settings with a sequence of readings.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Run {
    settings: String,
    connected: Vec<String>,
    readings: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Moment {
    seconds: u64,
    temperature: f32,
    status: usize,
    devices: Vec<DeviceInput>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DeviceInput {
    name: String,
    kind: String,
    sensors: Vec<(String, f32, String, String, String)>,
}

impl Moment {
    fn reading(&self) -> Reading {
        let sensor = |(name, value, kind, unit, identifier): &(String, f32, String, String, String)| Sensor {
            name: name.clone(),
            value: *value,
            kind: kind.clone(),
            unit: unit.clone(),
            identifier: identifier.clone(),
        };
        let device = |d: &DeviceInput| Device {
            name: d.name.clone(),
            kind: d.kind.clone(),
            sensors: d.sensors.iter().map(sensor).collect(),
        };
        const STATUS: [CpuStatus; 4] =
            [CpuStatus::Available, CpuStatus::DriverMissing, CpuStatus::ElevationRequired, CpuStatus::NotDetected];
        Reading {
            temperature: self.temperature,
            cpu_name: "Ryzen".into(),
            cpu_status: STATUS[self.status],
            devices: self.devices.iter().map(device).collect(),
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let questions = std::fs::read(&args[1]).expect("the questions");
    let questions: Questions = serde_json::from_slice(&questions).expect("questions as the C# program writes them");
    let mut answers = Vec::new();
    settings(&questions, &mut answers);
    texts(&questions, &mut answers);
    numbers(&questions, &mut answers);
    questions.runs.iter().enumerate().for_each(|(i, run)| follow(i, run, &questions, &mut answers));
    computers(&questions, &mut answers);
    disks_and_monitors(&questions, &mut answers);
    questions.colors.iter().for_each(|colors| paint(colors, &mut answers));
    questions.desktops.iter().for_each(|desktop| answers.push(places(desktop)));
    std::fs::write(&args[2], serde_json::to_string(&answers).expect("JSON")).expect("a place for the answers");
}

fn settings(questions: &Questions, answers: &mut Vec<String>) {
    let folder = Path::new(&questions.folder);
    for name in &questions.settings_files {
        let mut settings = Settings::load(&folder.join(name), "TR");
        settings.save(&folder.join(format!("{name}.rust")));
        answers.push(settings.log_path.clone());

        let file = backup::import_file(&folder.join(name), &Settings::default());
        answers.push(if file.is_some() { "read" } else { "refused" }.into());
        if let Some(mut file) = file {
            file.save(&folder.join(format!("{name}.imported.rust")));
        }
        std::fs::write(folder.join(format!("{name}.exported.rust")), backup::export(&settings)).expect("a file");
    }
}

fn texts(questions: &Questions, answers: &mut Vec<String>) {
    for culture in &questions.cultures {
        let texts = Texts::new(culture);
        answers.push(format!("{culture} {} {}", texts.get("Common_Save"), texts.is_right_to_left()));
        answers.push(
            [1234.5, -0.5].map(|v| texts.culture.fixed(v, 1)).join(" ") + " " + &texts.culture.grouped(-1_234_567_890),
        );
    }
    for culture in &questions.full_cultures {
        let texts = Texts::new(culture);
        for key in &questions.keys {
            answers.push(texts.get(key).into());
            answers.push(texts.upper(key));
            answers.push(texts.culture.lower(texts.get(key)));
            answers.push(texts.format(key, &["12 GB", "Core", "-5", "x"]));
        }
    }
}

fn numbers(questions: &Questions, answers: &mut Vec<String>) {
    for culture in ["", "tr-TR", "fa-IR", "sv-SE", "hi-IN"] {
        let c = Culture::new(culture);
        for &v in &questions.numbers {
            let small = v as f32;
            for decimals in 0..4 {
                answers.push(c.fixed(v, decimals));
                answers.push(c.fixed(small, decimals));
            }
            for (min, max) in [(0, 0), (1, 1), (0, 1), (0, 3)] {
                answers.push(c.custom(v, min, max));
                answers.push(c.custom(small, min, max));
            }
            answers.push(metrics::format_speed(v * 1000.0));
            answers.push(metrics::format_speed_compact(v * 1000.0));
            answers.push(metrics::format_data(v * 1000.0));
            answers.push(metrics::format_bytes_per_second(small * 1000.0, &c));
            answers.push(metrics::format_disk_size((v.abs() * 1e8) as u64, &c));
            answers.push(Unit::Fahrenheit.text(v, &c));
            answers.push(Unit::Celsius.precise(v, &c));
            for currency in ["₺", "kr", "CHF"] {
                answers.push(power::format_cost(v, currency));
            }
            answers.push(power::format_duration(Duration::from_secs_f64(v.clamp(0.0, 1e7))));
        }
    }
}

fn follow(number: usize, run: &Run, questions: &Questions, answers: &mut Vec<String>) {
    let mut settings = Settings::load(&Path::new(&questions.folder).join(&run.settings), "TR");
    let log_path = Path::new(&questions.folder).join(format!("log{number}.rust"));
    settings.log_path = log_path.to_string_lossy().into();
    let texts = Texts::new("de-AT");
    let start = Utc::parse("2026-01-01T00:00:00Z").expect("a time");
    let (mut log, mut alerts, mut tracker) = (SensorLog::default(), AlertMonitor::default(), PowerTracker::default());
    for &place in &run.readings {
        let moment = &questions.readings[place];
        let (reading, now) = (moment.reading(), start + Duration::from_secs(moment.seconds));
        answers.push(reading.tooltip(settings.unit(), &texts));
        answers.push(format!("{} {:?}", reading.display_text(), reading.level(&settings.cpu_limits())));
        for alert in alerts.update(&reading, &settings, now) {
            answers.push(format!("{} {}", alert.device, alert.celsius));
        }
        if let Some(entry) = log.entry(&reading, &settings, now.parts()) {
            log.write(&entry, &settings, now.parts());
            collect_old(&questions.folder, number);
        }
        let s = tracker.record(Some(&reading), &settings, &run.connected, now);
        for v in [s.now.wall, s.now.cpu, s.now.gpu, s.now.overhead, s.now.monitors, s.peak_watts, s.average_watts] {
            answers.push(format!("{v:.6}"));
        }
        for v in [s.kwh, s.cost, s.hourly_cost, s.daily_cost] {
            answers.push(format!("{v:.9}"));
        }
        answers.push(format!("{} {} {}", s.duration.as_secs(), s.now.is_estimated, s.history.len()));
    }
}

/// The texts of the tray, and memory and network for the widgets.
/// One accent color in every theme.
fn paint(&[r, g, b]: &[u8; 3], answers: &mut Vec<String>) {
    let text = |c: Color| format!("{:02x}{:02x}{:02x}{:02x}", c.a, c.r, c.g, c.b);
    for theme in &theme::THEMES {
        let accent = Color::rgb(r, g, b);
        let badge = theme.badge(accent, theme.surface);
        let colors = [badge.fill, badge.border, badge.text, accent.readable_on(theme.surface, 4.5)];
        answers.push(format!("{} {}", theme.name, colors.map(text).join(" ")));
    }
}

fn computers(questions: &Questions, answers: &mut Vec<String>) {
    let start = Utc::parse("2026-01-01T00:00:00Z").expect("a time");
    let mut tracker = MetricsTracker::default();
    for (i, moment) in questions.computers.iter().enumerate() {
        let file = &questions.settings_files[questions.runs.len() + i % 500];
        let settings = Settings::load(&Path::new(&questions.folder).join(file), "TR");
        let texts = Texts::new(["de-AT", "ar-SA", "en-US"][i % 3]);
        let (reading, now) = (moment.reading(), start + Duration::from_secs(moment.seconds));

        let status = TrayStatus::of(&reading, &settings, &texts);
        answers.push(format!("{:?} {:?} {}", status.celsius, status.level, status.needs_administrator));
        answers.push(status.hover_text);
        for metrics in [DeviceMetrics::cpu(&reading), DeviceMetrics::gpu(&reading)] {
            let DeviceMetrics { model, celsius, load, megahertz, watts, .. } = metrics;
            answers.push(format!("{model} {celsius:?} {load:?} {megahertz:?} {watts:?}"));
        }
        for device in &reading.devices {
            answers.push(format!("{:?}", monitor::main_cpu_temperature(device)));
            answers.push(format!("{:?}", disks::find_temperature(&reading, &device.name)));
            for sensor in &device.sensors {
                answers.push(tray::hover_text(&device.name, sensor, i % 2 == 0, &settings, &texts));
            }
        }

        tracker.record(&reading, now);
        if i % 50 == 49 {
            tracker.reset_session(now);
        }
        let ((memory, percents), session) = (tracker.memory(), tracker.session());
        answers.push(session.now.adapter);
        for v in [memory.used_gb, memory.available_gb, memory.total_gb, memory.percent] {
            answers.push(format!("{v:.6}"));
        }
        for v in [session.now.download, session.now.upload, session.peak_download] {
            answers.push(format!("{v:.3}"));
        }
        for v in [session.downloaded_bytes, session.uploaded_bytes] {
            answers.push(format!("{v:.0}"));
        }
        let lengths = [&percents, &session.download_history, &session.upload_history].map(|h| h.len());
        answers.push(format!("{lengths:?}"));
    }
}

fn disks_and_monitors(questions: &Questions, answers: &mut Vec<String>) {
    let start = Utc::parse("2026-01-01T00:00:00Z").expect("a time");
    let mut tracker = DiskTracker::default();
    for (i, disks) in questions.disks.iter().enumerate() {
        let sample = |(id, read_bytes, written_bytes): &DiskInput| Sample {
            id: id.clone(),
            read_bytes: *read_bytes,
            written_bytes: *written_bytes,
            ..Sample::default()
        };
        // Every tenth pause is too long for a speed.
        let now = start + Duration::from_secs(i as u64 * 2 + i as u64 / 10 * 40);
        for d in tracker.record(disks.iter().map(sample).collect(), now) {
            let speeds = [d.read_speed, d.write_speed, d.peak_speed].map(|v| format!("{v:.3}")).join(" ");
            answers.push(format!("{} {speeds} {}", d.sample.id, d.read_history.len()));
        }
    }
    for list in &questions.monitors {
        let raw = |(name, model, device_path, width, height): &MonitorInput| RawMonitor {
            name: name.clone(),
            model: *model,
            device_path: device_path.clone(),
            width: *width,
            height: *height,
            ..RawMonitor::default()
        };
        for m in monitors::describe(&list.iter().map(raw).collect::<Vec<_>>()) {
            answers.push(format!("{} {} {}", m.id, m.name, m.default_watts()));
        }
    }
}

fn places(desktop: &Desktop) -> String {
    let rect = |[x, y, width, height]: [i32; 4]| Spot { x, y, width, height };
    let area = |&(bounds, working, scale): &([i32; 4], [i32; 4], f32)| Area {
        bounds: rect(bounds),
        working: rect(working),
        scale,
    };
    let style = Style::ALL[desktop.style];
    let items = desktop.widgets.iter().map(|&(slot, scale, saved, pinned)| {
        let slot = Slot::ALL[slot];
        let base_size: Size = style.base_size(slot).scaled(scale);
        Item { slot, base_size, saved: saved.map(|[x, y]| Point { x, y }), pinned: pinned.map(rect) }
    });
    let arrangement: Vec<_> = desktop.arrangement.iter().map(|&(slot, r)| (Slot::ALL[slot], rect(r))).collect();
    let areas: Vec<_> = desktop.areas.iter().map(area).collect();
    let mut spots = layout::arrange(&items.collect::<Vec<_>>(), &areas, &arrangement);
    spots.sort_by_key(|(slot, _)| *slot);
    let text = |(slot, r): &(Slot, Spot)| format!("{slot:?} {} {} {} {}", r.x, r.y, r.width, r.height);
    spots.iter().map(text).collect::<Vec<_>>().join(", ")
}

/// Files that were put aside get their time as a name. Collected, they can be compared.
fn collect_old(folder: &str, number: usize) {
    let start = format!("log{number}.rust.");
    for file in std::fs::read_dir(folder).expect("the folder").flatten() {
        if file.file_name().to_string_lossy().starts_with(&start) {
            let all = Path::new(folder).join(format!("log{number}.old.rust"));
            let text = std::fs::read_to_string(&all).unwrap_or_default();
            let more = std::fs::read_to_string(file.path()).expect("the old file");
            std::fs::write(all, text + &more).expect("a file");
            std::fs::remove_file(file.path()).expect("the old file goes away");
        }
    }
}
