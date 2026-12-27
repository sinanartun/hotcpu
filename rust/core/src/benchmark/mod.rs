//! The results of the benchmark, which is a program of its own: `benchmark/` in this repository.

pub mod hardware;
pub mod identity;
mod input;
pub mod leaderboard;
pub mod run;
#[cfg(windows)]
mod wmi;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::files;
use crate::log::{self, Problem};
use crate::number::Culture;
use crate::reading::Reading;
use crate::temperature::Unit;
use crate::text;
use crate::texts::Texts;
use crate::time::Utc;

/// The only kind that the leaderboard ranks.
const RANKED_KIND: &str = "cpu-raytrace-mt-v5";
const MAX_RUNS: usize = 20;
/// The window of the benchmark can stay open for hours; one run takes 30 seconds.
const KEEP: Duration = Duration::from_secs(5 * 60);

/// What the benchmark writes after a run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Score {
    pub schema_version: i32,
    pub benchmark_kind: String,
    pub app_version: String,
    /// In thousands of Apollo Moon Computers.
    pub score: f64,
    pub score_unit: String,
    pub baseline_device: String,
    pub baseline_samples: i64,
    pub duration_ms: i64,
    pub duration_secs: f64,
    pub target_duration_secs: i64,
    pub pixels: i64,
    pub samples: i64,
    pub samples_per_pixel: i32,
    pub logical_processors: i32,
    pub physical_cores: i32,
    pub total_memory_mb: i64,
    pub cpu_name: String,
    pub cpu_vendor: String,
    pub cpu_frequency_mhz: i64,
    pub os_name: String,
    pub os_version: String,
    pub arch: String,
    pub display_name: Option<String>,
    pub machine_id_hash: String,
    pub started_at_utc: String,
    pub finished_at_utc: String,
    pub sub_scores: Option<SubScores>,
}

impl Default for Score {
    fn default() -> Self {
        Self {
            schema_version: 0,
            benchmark_kind: String::new(),
            app_version: String::new(),
            score: 0.0,
            score_unit: "kApollo".into(),
            baseline_device: BASELINE.into(),
            baseline_samples: 0,
            duration_ms: 0,
            duration_secs: 0.0,
            target_duration_secs: 0,
            pixels: 0,
            samples: 0,
            samples_per_pixel: 0,
            logical_processors: 0,
            physical_cores: 0,
            total_memory_mb: 0,
            cpu_name: String::new(),
            cpu_vendor: String::new(),
            cpu_frequency_mhz: 0,
            os_name: String::new(),
            os_version: String::new(),
            arch: String::new(),
            display_name: None,
            machine_id_hash: String::new(),
            started_at_utc: String::new(),
            finished_at_utc: String::new(),
            sub_scores: None,
        }
    }
}

const BASELINE: &str = "Apollo Moon Computer";

/// Of the older benchmark with four stages, whose results stay in the history.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SubScores {
    pub raytrace: f64,
    pub single_core: f64,
    pub ai_matrix: f64,
    pub integer_cache: f64,
}

/// What HotCPU measured during a run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Thermals {
    pub peak_cpu_temp_c: f64,
    pub avg_cpu_temp_c: f64,
    pub peak_cpu_power_w: f64,
    pub avg_cpu_power_w: f64,
    pub sample_count: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Run {
    pub result: Score,
    #[serde(default)]
    pub thermals: Option<Thermals>,
}

impl Score {
    pub fn is_ranked(&self) -> bool {
        self.benchmark_kind == RANKED_KIND
    }

    pub fn text(&self, texts: &Texts) -> String {
        score_text(self.score, &texts.culture)
    }

    pub fn tier<'a>(&self, texts: &'a Texts) -> &'a str {
        texts.get(match self.score {
            s if s < 1.5 => "Bench_Tier1",
            s if s < 8.0 => "Bench_Tier2",
            s if s < 25.0 => "Bench_Tier3",
            s if s < 60.0 => "Bench_Tier4",
            s if s < 150.0 => "Bench_Tier5",
            _ => "Bench_Tier6",
        })
    }

    pub fn finished_at(&self) -> Option<Utc> {
        Utc::parse(&self.finished_at_utc)
    }
}

/// A score as the whole number of Apollo Moon Computers: 178.11 is "178,110". The signs are the same
/// as in the benchmark, see `whole_number` in benchmark/src/i18n.rs.
pub fn score_text(score: f64, culture: &Culture) -> String {
    let separator = match culture.language() {
        "de" | "es" | "id" | "it" | "nl" | "pt" | "tr" | "vi" => ".",
        "cs" | "fr" | "pl" | "ru" | "sv" | "uk" => "\u{A0}",
        _ => ",",
    };
    let number = (score.max(0.0) * 1000.0).round_ties_even() as i64;
    Culture::invariant().grouped(number).replace(',', separator)
}

impl Run {
    /// For the clipboard.
    pub fn summary(&self, texts: &Texts, unit: Unit) -> String {
        let (score, text) = (&self.result, |key| texts.get(key));
        let precise = |celsius| unit.precise(celsius, &texts.culture);
        let mut lines = vec![
            format!("HotCPU Benchmark — {} {} ({})", score.text(texts), text("Bench_Apollo"), score.tier(texts)),
            format!("CPU: {} ({}C/{}T)", score.cpu_name, score.physical_cores, score.logical_processors),
            format!(
                "{}: {}s · {}: {}",
                text("Bench_Duration"),
                Culture::invariant().custom(score.duration_secs, 1, 1),
                text("Bench_SampleCount"),
                texts.culture.grouped(score.samples)
            ),
        ];
        if let Some(thermals) = self.thermals.as_ref().filter(|t| t.sample_count > 0) {
            let values = [precise(thermals.peak_cpu_temp_c), precise(thermals.avg_cpu_temp_c)];
            let temperatures = texts.format("Bench_PeakAvg", &[&values[0], &values[1]]);
            let mut line = format!("{}: {temperatures}", text("Widget_Temperature"));
            if thermals.peak_cpu_power_w > 0.0 {
                line += &format!(" · {}: {}", text("Bench_CpuPower"), thermals.peak_power(texts));
            }
            lines.push(line);
        }
        if !text::is_blank(&score.finished_at_utc) {
            lines.push(format!("{}: {}", text("Bench_Finished"), score.finished_at_utc));
        }
        lines.join("\r\n")
    }
}

impl Thermals {
    /// "Peak 140.0 W"
    pub fn peak_power(&self, texts: &Texts) -> String {
        texts.format("Widget_Peak", &[&format!("{} W", texts.culture.custom(self.peak_cpu_power_w, 1, 1))])
    }
}

/// Keeps the temperatures and the power of the last minutes.
#[derive(Default)]
struct Recorder(VecDeque<Sample>);

struct Sample {
    at: Utc,
    celsius: Option<f64>,
    watts: Option<f64>,
}

impl Recorder {
    fn record(&mut self, reading: &Reading, now: Utc) {
        let is_temperature = reading.has_cpu_temperature() && reading.temperature > 0.0 && reading.temperature < 150.0;
        let celsius = is_temperature.then(|| reading.temperature.into());
        let watts = cpu_power(reading);
        if celsius.is_none() && watts.is_none() {
            return;
        }
        self.0.push_back(Sample { at: now, celsius, watts });
        while self.0.front().is_some_and(|first| now.since(first.at).is_some_and(|age| age > KEEP)) {
            self.0.pop_front();
        }
    }

    /// Of one run. The benchmark writes its times in whole seconds, so the end is moved to the end of
    /// that second.
    fn during(&self, score: &Score) -> Option<Thermals> {
        let (from, to) = (Utc::parse(&score.started_at_utc)?, score.finished_at()? + Duration::from_secs(1));
        self.between(from, to)
    }

    fn between(&self, from: Utc, to: Utc) -> Option<Thermals> {
        let run = || self.0.iter().filter(|sample| (from..=to).contains(&sample.at));
        let temperatures: Vec<f64> = run().filter_map(|sample| sample.celsius).collect();
        let powers: Vec<f64> = run().filter_map(|sample| sample.watts).collect();
        let sample_count = temperatures.len().max(powers.len());
        let tenths = |value: f64| (value * 10.0).round_ties_even() / 10.0;
        let peak = |values: &[f64]| tenths(values.iter().copied().fold(0.0, f64::max));
        let average = |values: &[f64]| tenths(values.iter().sum::<f64>() / values.len().max(1) as f64);
        (sample_count > 0).then(|| Thermals {
            peak_cpu_temp_c: peak(&temperatures),
            avg_cpu_temp_c: average(&temperatures),
            peak_cpu_power_w: peak(&powers),
            avg_cpu_power_w: average(&powers),
            sample_count: sample_count as i32,
        })
    }
}

/// Of the whole processor when it says that, or else the highest one.
fn cpu_power(reading: &Reading) -> Option<f64> {
    let cpu = reading.devices.iter().find(|device| text::same(&device.kind, "Cpu"))?;
    let is_power = |value: f32| value > 0.0 && value < 2000.0;
    let powers = || cpu.sensors.iter().filter(|s| text::same(&s.kind, "Power") && is_power(s.value));
    let is_whole = |name: &str| ["Package", "Total", "PPT"].iter().any(|part| text::contains(name, part));
    let whole = powers().find(|sensor| is_whole(&sensor.name)).map(|sensor| sensor.value);
    whole.or_else(|| powers().map(|sensor| sensor.value).reduce(f32::max)).map(f64::from)
}

/// The files that HotCPU and the benchmark share.
#[derive(Clone, Debug)]
pub struct Files(pub PathBuf);

/// The history is changed by the window and by the thread that waits for results.
static HISTORY: Mutex<()> = Mutex::new(());

/// How long to wait for a file that another program is using. Settings shows the history, so not long.
const PATIENCE: Duration = Duration::from_secs(1);

impl Files {
    /// Written by the benchmark after each run.
    pub fn result(&self) -> PathBuf {
        self.0.join("benchmark-last-result.json")
    }

    /// Written after each run, for the upload from the window of the benchmark.
    pub fn thermals(&self) -> PathBuf {
        self.0.join("benchmark-last-thermals.json")
    }

    pub fn hardware(&self) -> PathBuf {
        self.0.join("benchmark-hardware.json")
    }

    fn history_file(&self) -> PathBuf {
        self.0.join("benchmark-history.json")
    }

    /// An empty file that the benchmark looks for too, so that a choice in one also counts in the other.
    fn keeps_hardware_private(&self) -> PathBuf {
        self.0.join("benchmark-hardware-private")
    }

    /// Whether the hardware details are ticked when the user is asked.
    pub fn shares_hardware(&self) -> bool {
        !self.keeps_hardware_private().exists()
    }

    pub fn share_hardware(&self, is_on: bool) {
        let file = self.keeps_hardware_private();
        let done = match is_on {
            true if !file.exists() => Ok(()),
            true => std::fs::remove_file(file),
            false => std::fs::create_dir_all(&self.0).and_then(|()| std::fs::write(file, "")),
        };
        if let Err(e) = done {
            log::error("Benchmark", "Saving the choice about the hardware details failed", &e.into());
        }
    }

    /// The last runs, newest first. With the last result, also when the benchmark was started without
    /// HotCPU.
    pub fn history(&self) -> Vec<Run> {
        match load::<Score>(&self.result()).ok().flatten() {
            Some(result) => self.add(Run { result, thermals: None }),
            None => self.saved().unwrap_or_default(),
        }
    }

    /// Fails when there may be runs that cannot be read now.
    fn saved(&self) -> Result<Vec<Run>, Problem> {
        let mut runs: Vec<Run> = load(&self.history_file())?.unwrap_or_default();
        runs.truncate(MAX_RUNS);
        Ok(runs)
    }

    fn add(&self, run: Run) -> Vec<Run> {
        let _one_at_a_time = HISTORY.lock().unwrap_or_else(PoisonError::into_inner);
        // Without the earlier runs nothing is written: they would be lost. The last result is added
        // with the next look.
        let Ok(mut runs) = self.saved() else { return vec![run] };
        let before = runs.clone();
        let is_same = |other: &Run| {
            text::same(&other.result.finished_at_utc, &run.result.finished_at_utc)
                && other.result.samples == run.result.samples
        };
        match runs.iter().position(is_same) {
            Some(at) => {
                let thermals = run.thermals.or_else(|| runs[at].thermals.take());
                runs[at] = Run { result: run.result, thermals };
            }
            None => runs.insert(0, run),
        }
        runs.truncate(MAX_RUNS);
        if runs != before
            && let Err(problem) = replace(&self.history_file(), &runs, true)
        {
            log::error("Benchmark", "Saving the history failed", &problem);
        }
        runs
    }

    pub fn clear(&self) {
        let _one_at_a_time = HISTORY.lock().unwrap_or_else(PoisonError::into_inner);
        // The last result would come back with the next look.
        for file in [self.history_file(), self.result()] {
            if file.exists()
                && let Err(e) = std::fs::remove_file(file)
            {
                log::error("Benchmark", "Clearing the history failed", &e.into());
            }
        }
    }
}

/// The best run of the same kind as the latest one: other kinds have other scores.
pub fn best(history: &[Run]) -> Option<&Run> {
    let kind = &history.first()?.result.benchmark_kind;
    let same = history.iter().filter(|run| run.result.benchmark_kind == *kind);
    same.reduce(|best, run| if run.result.score > best.result.score { run } else { best })
}

/// Nothing when the file is missing or damaged. Fails when it is there but cannot be read.
fn load<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, Problem> {
    let bytes = files::read(path, PATIENCE).map_err(|e| {
        let problem = Problem::from(e);
        log::error("Benchmark", &format!("Opening {} failed", path.display()), &problem);
        problem
    })?;
    let bytes = bytes.unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{FEFF}');
    if text::is_blank(text) {
        return Ok(None);
    }
    let problem = |e: serde_json::Error| {
        log::error("Benchmark", &format!("Reading {} failed", path.display()), &e.into());
    };
    Ok(serde_json::from_str(text).map_err(problem).ok())
}

/// Puts the finished file in place of the old one, so that nobody reads half a file.
fn replace(path: &Path, value: &impl Serialize, for_people: bool) -> Result<(), Problem> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let json = if for_people { serde_json::to_string_pretty(value)? } else { serde_json::to_string(value)? };
    let mut new = path.as_os_str().to_owned();
    new.push(".tmp");
    std::fs::write(&new, json)?;
    if std::fs::rename(&new, path).is_err() {
        std::fs::copy(&new, path)?;
        let _ = std::fs::remove_file(&new);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::{Device, cpu_reading, sensor};
    use crate::testing::TempFolder;

    fn at(seconds: u64) -> Utc {
        Utc::parse("2026-12-23T12:00:00Z").unwrap() + Duration::from_secs(seconds)
    }

    fn run(kind: &str, score: f64, finished: &str) -> Run {
        let (benchmark_kind, finished_at_utc) = (kind.into(), finished.into());
        Run { result: Score { benchmark_kind, score, finished_at_utc, ..Score::default() }, thermals: None }
    }

    #[test]
    fn scores_are_whole_numbers_of_apollo_computers() {
        for (score, culture, expected) in [
            (178.11, "en-US", "178,110"),
            (189.553, "tr-TR", "189.553"),
            (189.553, "de-AT", "189.553"),
            (189.553, "fr-FR", "189\u{A0}553"),
            (12345.67, "ja-JP", "12,345,670"),
            (0.85, "en-US", "850"),
            (0.0, "", "0"),
        ] {
            assert_eq!(score_text(score, &Culture::new(culture)), expected, "{culture}");
        }
    }

    #[test]
    fn the_result_of_the_benchmark_is_read() {
        let folder = TempFolder::new();
        let json = r#"{"schemaVersion": 5, "benchmarkKind": "cpu-raytrace-mt-v5", "score": 145.92,
            "durationSecs": 30.0, "samples": 364800000, "physicalCores": 16, "logicalProcessors": 32,
            "cpuName": "AMD Ryzen 9 9950X3D", "displayName": null, "fromTheFuture": 1}"#;
        std::fs::write(folder.file("benchmark-last-result.json"), json).unwrap();
        let score = load::<Score>(&folder.file("benchmark-last-result.json")).unwrap().unwrap();
        assert_eq!((score.score, score.physical_cores, score.samples), (145.92, 16, 364_800_000));
        assert_eq!(score.tier(&Texts::new("en-US")), "Workstation Class");
        assert!(score.is_ranked());
        std::fs::write(folder.file("bad.json"), "{").unwrap();
        assert_eq!(load::<Score>(&folder.file("bad.json")).unwrap(), None);
    }

    #[test]
    fn the_file_of_the_csharp_program_keeps_its_form() {
        let folder = TempFolder::new();
        let files = Files(folder.file("HotCPU"));
        std::fs::create_dir_all(&files.0).unwrap();
        let old = r#"[{"Result": {"score": 5, "samples": 7, "subScores": {"raytrace": 1.5}},
            "Thermals": {"PeakCpuTempC": 79.5, "AvgCpuTempC": 75, "PeakCpuPowerW": 138, "AvgCpuPowerW": 130, "SampleCount": 15}},
            {"Result": {"score": 4}, "Thermals": null}]"#;
        std::fs::write(files.history_file(), old).unwrap();
        let runs = files.add(run("k", 6.0, "2026-12-10T10:00:00Z"));
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1].thermals.as_ref().unwrap().peak_cpu_temp_c, 79.5);
        assert_eq!(runs[1].result.sub_scores.as_ref().unwrap().raytrace, 1.5);
        let saved = std::fs::read_to_string(files.history_file()).unwrap();
        for name in
            ["\"Result\"", "\"Thermals\": null", "\"PeakCpuTempC\": 79.5", "\"cpuFrequencyMhz\"", "\"singleCore\""]
        {
            assert!(saved.contains(name), "{name}");
        }
    }

    #[test]
    fn a_history_that_cannot_be_read_is_not_written_over() {
        let folder = TempFolder::new();
        let files = Files(folder.file("HotCPU"));
        // A folder in place of the file: it is there and cannot be read, on every system.
        std::fs::create_dir_all(files.history_file()).unwrap();
        let new = run(RANKED_KIND, 140.0, "2026-12-10T10:00:00Z");
        assert_eq!(files.add(new.clone()), [new]);
        assert_eq!(std::fs::read_dir(&files.0).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn earlier_runs_survive_while_another_program_uses_the_history() {
        let folder = TempFolder::new();
        let files = Files(folder.file("HotCPU"));
        let [first, second] = ["2026-12-10T10:00:00Z", "2026-12-11T10:00:00Z"].map(|at| run(RANKED_KIND, 140.0, at));
        files.add(first.clone());
        let held = crate::files::hold(&files.history_file());
        assert_eq!(files.add(second.clone()).len(), 1);
        drop(held);
        assert_eq!(files.add(second.clone()), [second, first]);
    }

    #[test]
    fn a_run_is_in_the_history_once_and_keeps_its_temperatures() {
        let folder = TempFolder::new();
        let files = Files(folder.file("HotCPU"));
        let mut first = run(RANKED_KIND, 140.0, "2026-12-10T10:00:00Z");
        first.thermals = Some(Thermals { peak_cpu_temp_c: 79.5, sample_count: 15, ..Thermals::default() });
        files.add(first.clone());
        let again = files.add(Run { thermals: None, ..first.clone() });
        assert_eq!(again, [first]);
        assert_eq!(files.add(run(RANKED_KIND, 147.0, "2026-12-10T11:00:00Z")).len(), 2);
        for i in 0..30 {
            files.add(run(RANKED_KIND, 1.0, &format!("2026-12-11T11:00:{i:02}Z")));
        }
        assert_eq!(files.history().len(), MAX_RUNS);
        files.clear();
        assert_eq!(files.history(), []);
    }

    #[test]
    fn the_best_run_is_of_the_same_kind() {
        let history = [run(RANKED_KIND, 178.0, "a"), run(RANKED_KIND, 181.5, "b"), run("cpu-unified-v4", 745.7, "c")];
        assert_eq!(best(&history).unwrap().result.score, 181.5);
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn only_the_time_of_the_run_counts() {
        let mut recorder = Recorder::default();
        let cpu = |watts| Device {
            name: "AMD Ryzen 9 9950X3D".into(),
            kind: "Cpu".into(),
            sensors: vec![sensor("Core #1", 500.0, "Power", "W", "/c"), sensor("Package", watts, "Power", "W", "/p")],
        };
        for (second, celsius, watts) in [(0, 40.0, 30.0), (20, 90.0, 120.0), (40, 94.0, 140.0), (70, 45.0, 35.0)] {
            recorder.record(&cpu_reading(celsius, vec![cpu(watts)]), at(second));
        }
        let score = Score {
            started_at_utc: "2026-12-23T12:00:15Z".into(),
            finished_at_utc: "2026-12-23T12:00:45Z".into(),
            ..Score::default()
        };
        let expected = Thermals {
            peak_cpu_temp_c: 94.0,
            avg_cpu_temp_c: 92.0,
            peak_cpu_power_w: 140.0,
            avg_cpu_power_w: 130.0,
            sample_count: 2,
        };
        assert_eq!(recorder.during(&score), Some(expected));
        assert_eq!(recorder.during(&Score::default()), None);
        recorder.record(&cpu_reading(50.0, Vec::new()), at(1000));
        assert_eq!(recorder.0.len(), 1);
    }

    #[test]
    fn the_summary_has_everything() {
        let texts = Texts::new("en-US");
        let mut run = run(RANKED_KIND, 178.11, "2026-12-23T12:00:45Z");
        run.result.cpu_name = "AMD Ryzen 9 9950X3D".into();
        (run.result.physical_cores, run.result.logical_processors) = (16, 32);
        (run.result.duration_secs, run.result.samples) = (30.04, 901_681_250);
        run.thermals = Some(Thermals {
            peak_cpu_temp_c: 94.0,
            avg_cpu_temp_c: 92.0,
            peak_cpu_power_w: 140.0,
            avg_cpu_power_w: 130.0,
            sample_count: 2,
        });
        let expected = "HotCPU Benchmark — 178,110 Apollo Moon Computers (Extreme Multi-Core)\r\n\
            CPU: AMD Ryzen 9 9950X3D (16C/32T)\r\n\
            Duration: 30.0s · Samples: 901,681,250\r\n\
            Temperature: Peak 94.0°C  (Avg 92.0°C) · CPU Power: Peak 140.0 W\r\n\
            Finished: 2026-12-23T12:00:45Z";
        assert_eq!(run.summary(&texts, Unit::Celsius), expected);
    }
}
