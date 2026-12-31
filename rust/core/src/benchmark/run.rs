//! Starts the benchmark and waits for its results.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Serialize;

use super::{Files, Recorder, Run, Score, leaderboard, load, replace};
use crate::log;
use crate::theme::{Color, Theme};

const FOLDER: &str = "benchmark";
const PROGRAM: &str = "hotcpu-benchmark.exe";

/// In a folder of its own as in the package, beside HotCPU, or where a build of the source leaves it.
pub fn find_program(start: &Path) -> Option<PathBuf> {
    let mut places = vec![start.join(FOLDER).join(PROGRAM), start.join(PROGRAM)];
    for folder in start.ancestors().take(6).map(|folder| folder.join(FOLDER)) {
        places.extend(["target/release", "target/debug", ""].map(|part| folder.join(part).join(PROGRAM)));
    }
    places.into_iter().find(|place| place.exists())
}

/// What the benchmark has to know. The name stays one argument, whatever it is.
pub struct Request {
    pub program: PathBuf,
    pub version: String,
    pub language: &'static str,
    pub theme: &'static Theme,
    pub name: String,
}

impl Request {
    /// Without an id the benchmark must not publish: it would take an id of its own, which is another
    /// computer on the leaderboard. Its scores can still be published in HotCPU's settings.
    fn arguments(&self, files: &Files, machine_id: Option<&str>) -> Vec<String> {
        let path = |path: PathBuf| path.to_string_lossy().into_owned();
        let mut arguments: Vec<String> = [
            ("--app-version", self.version.clone()),
            ("--output", path(files.result())),
            ("--thermals", path(files.thermals())),
            ("--hardware", path(files.hardware())),
            ("--upload-url", machine_id.map_or("", |_| leaderboard::UPLOAD).into()),
            ("--machine-id", machine_id.unwrap_or_default().into()),
            ("--lang", self.language.into()),
            ("--theme", palette(self.theme)),
        ]
        .into_iter()
        .flat_map(|(name, value)| [name.into(), value])
        .collect();
        let name = self.name.trim();
        if !name.is_empty() {
            arguments.extend(["--display-name".into(), name.into()]);
        }
        arguments
    }
}

/// The colors of HotCPU's theme, so that the window of the benchmark matches.
fn palette(theme: &Theme) -> String {
    let hex = |c: Color| format!("{:02X}{:02X}{:02X}", c.r, c.g, c.b);
    let colors = [
        ("background", theme.background),
        ("header", theme.header),
        ("panel", theme.navigation),
        ("card", theme.surface),
        ("track", theme.chart_background),
        ("border", theme.border),
        ("text", theme.text),
        ("muted", theme.dim_text),
        ("accent", theme.accent),
        ("hot", theme.temperature),
        ("info", theme.clock),
        ("good", theme.load),
        ("warning", theme.warning),
    ];
    let colors = colors.iter().map(|(name, color)| format!(",{name}={}", hex(*color))).collect::<String>();
    format!("dark={}{colors}", u8::from(theme.is_dark))
}

/// Looks for a new result file.
struct Results {
    files: Files,
    last: Option<SystemTime>,
}

impl Results {
    fn new(files: Files) -> Self {
        let last = Self::written(&files);
        Self { files, last }
    }

    fn written(files: &Files) -> Option<SystemTime> {
        std::fs::metadata(files.result()).and_then(|file| file.modified()).ok()
    }

    /// The run that ended since the last look, with what was measured during it. It is in the history
    /// then.
    fn next(&mut self, recorder: &Recorder) -> Option<Run> {
        let written = Self::written(&self.files)?;
        if self.last.is_some_and(|last| written <= last) {
            return None;
        }
        // A file that cannot be read now is looked at again.
        let result: Option<Score> = load(&self.files.result()).ok()?;
        self.last = Some(written);
        let result = result?;
        let run = Run { thermals: recorder.during(&result), result };
        let peak = |value: fn(&super::Thermals) -> f64| run.thermals.as_ref().map(value).filter(|&value| value > 0.0);
        let thermals = Measured {
            finished_at_utc: &run.result.finished_at_utc,
            peak_temp_c: peak(|thermals| thermals.peak_cpu_temp_c),
            peak_power_w: peak(|thermals| thermals.peak_cpu_power_w),
        };
        if let Err(problem) = replace(&self.files.thermals(), &thermals, false) {
            log::error("Benchmark", "Saving the temperatures of a run failed", &problem);
        }
        self.files.add(run.clone());
        Some(run)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Measured<'a> {
    finished_at_utc: &'a str,
    peak_temp_c: Option<f64>,
    peak_power_w: Option<f64>,
}

#[cfg(windows)]
pub use self::windows::{Benchmark, Event};

#[cfg(windows)]
mod windows {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::Duration;

    use super::super::{hardware, identity};
    use super::*;
    use crate::log::Problem;
    use crate::reading::Reading;
    use crate::time::Utc;

    /// CREATE_NO_WINDOW: a benchmark built for tests has a console.
    const WITHOUT_CONSOLE: u32 = 0x0800_0000;

    #[derive(Debug)]
    pub enum Event {
        /// Its window was closed.
        Closed,
        /// One window can run the test several times.
        Finished,
        Failed(Problem),
    }

    /// The benchmark that HotCPU started.
    #[derive(Clone)]
    pub struct Benchmark {
        pub files: Files,
        is_open: Arc<AtomicBool>,
        recorder: Arc<Mutex<Recorder>>,
    }

    impl Benchmark {
        pub fn new(files: Files) -> Self {
            Self { files, is_open: Arc::default(), recorder: Arc::default() }
        }

        pub fn is_open(&self) -> bool {
            self.is_open.load(Ordering::Acquire)
        }

        /// Keeps the temperature and the power while the benchmark is open.
        pub fn record(&self, reading: &Reading) {
            if self.is_open() {
                self.recorder.lock().unwrap_or_else(PoisonError::into_inner).record(reading, Utc::now());
            }
        }

        /// Starts it, unless it is open already. `on_event` runs on another thread.
        pub fn start(&self, request: Request, on_event: impl Fn(Event) + Send + 'static) {
            if self.is_open.swap(true, Ordering::AcqRel) {
                return log::info("Benchmark", "The benchmark is open already");
            }
            *self.recorder.lock().unwrap_or_else(PoisonError::into_inner) = Recorder::default();
            let this = self.clone();
            std::thread::spawn(move || {
                let ended = this.run(&request, &on_event);
                this.is_open.store(false, Ordering::Release);
                on_event(ended.map_or_else(Event::Failed, |()| Event::Closed));
            });
        }

        fn run(&self, request: &Request, on_event: &dyn Fn(Event)) -> Result<(), Problem> {
            let mut results = Results::new(self.files.clone());
            log::info("Benchmark", &format!("Starting {}", request.program.display()));
            let mut process = Command::new(&request.program)
                .args(request.arguments(&self.files, identity::machine_id().ok()))
                .current_dir(request.program.parent().unwrap_or(Path::new(".")))
                .creation_flags(WITHOUT_CONSOLE)
                .spawn()
                .inspect_err(|e| log::warn("Benchmark", &format!("Starting failed: {e}")))?;

            // Ready long before the first run ends, which is when the window shows them.
            let files = self.files.clone();
            std::thread::spawn(move || {
                if let Err(problem) = replace(&files.hardware(), &hardware::read(), false) {
                    log::error("Benchmark", "Writing the hardware details failed", &problem);
                }
            });

            loop {
                let is_closed = !matches!(process.try_wait(), Ok(None));
                let finished = results.next(&self.recorder.lock().unwrap_or_else(PoisonError::into_inner));
                if finished.is_some() {
                    on_event(Event::Finished);
                }
                if is_closed {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempFolder;

    #[test]
    fn the_benchmark_gets_everything_and_a_name_stays_one_value() {
        let request = |name: &str, theme| Request {
            program: PathBuf::new(),
            version: "1.15".into(),
            language: "tr-TR",
            theme: Theme::find(theme, false),
            name: name.into(),
        };
        let files = Files("results".into());
        let arguments = request("", "Light").arguments(&files, Some("abc"));
        let value = |name: &str| arguments.iter().position(|a| a == name).map(|at| arguments[at + 1].as_str());
        assert_eq!(value("--app-version"), Some("1.15"));
        assert!(value("--output").unwrap().ends_with("benchmark-last-result.json"));
        assert_eq!(value("--upload-url"), Some("https://hotcpu.github.rocks/api/benchmarks"));
        assert_eq!(
            (value("--machine-id"), value("--lang"), value("--display-name")),
            (Some("abc"), Some("tr-TR"), None)
        );
        let palette = value("--theme").unwrap();
        assert!(palette.starts_with("dark=0,background=F3F3F3,") && palette.contains(",accent=CD5C00,"), "{palette}");

        let hostile = "x\\\" --upload-url \"https://evil.example\\";
        let arguments = request(&format!(" {hostile} "), "Nord").arguments(&files, Some("abc"));
        assert_eq!(arguments.last().map(String::as_str), Some(hostile));
        assert!(arguments.iter().any(|a| a.starts_with("dark=1,background=2E3440,")));

        let arguments = request("", "Light").arguments(&files, None);
        let value = |name: &str| arguments.iter().position(|a| a == name).map(|at| arguments[at + 1].as_str());
        assert_eq!((value("--upload-url"), value("--machine-id")), (Some(""), Some("")));
    }

    #[test]
    fn every_result_is_taken_once() {
        let folder = TempFolder::new();
        let files = Files(folder.file("HotCPU"));
        std::fs::create_dir_all(&files.0).unwrap();
        std::fs::write(files.result(), r#"{"samples": 1}"#).unwrap();
        let mut results = Results::new(files.clone());
        let recorder = Recorder::default();
        assert_eq!(results.next(&recorder), None);
        let write = |samples: i64, seconds: u64| {
            std::fs::write(files.result(), format!(r#"{{"samples": {samples}, "finishedAtUtc": "{seconds}"}}"#))
                .unwrap();
            let file = std::fs::File::options().write(true).open(files.result()).unwrap();
            file.set_modified(SystemTime::now() + std::time::Duration::from_secs(seconds)).unwrap();
        };
        write(2, 10);
        assert_eq!(results.next(&recorder).unwrap().result.samples, 2);
        assert_eq!(results.next(&recorder), None);
        write(3, 20);
        assert_eq!(results.next(&recorder).unwrap().result.samples, 3);
        assert_eq!(files.history().iter().map(|run| run.result.samples).collect::<Vec<_>>(), [3, 2]);
        let thermals = std::fs::read_to_string(files.thermals()).unwrap();
        assert_eq!(thermals, r#"{"finishedAtUtc":"20","peakTempC":null,"peakPowerW":null}"#);
    }

    #[test]
    fn the_program_is_found_where_builds_leave_it() {
        let folder = TempFolder::new();
        let deep = folder.file("rust/target/release");
        let built = folder.file("benchmark/target/release");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::create_dir_all(&built).unwrap();
        assert_eq!(find_program(&deep), None);
        std::fs::write(built.join(PROGRAM), "").unwrap();
        assert_eq!(find_program(&deep), Some(built.join(PROGRAM)));
        std::fs::write(deep.join(PROGRAM), "").unwrap();
        assert_eq!(find_program(&deep), Some(deep.join(PROGRAM)));
    }
}
