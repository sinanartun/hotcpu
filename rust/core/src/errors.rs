//! Sends errors that HotCPU caught to hotcpu.github.rocks, but only when the user allowed it. The
//! same error is sent at most once a day, and there is a limit for all of them together.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use regex_lite::Regex;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::log::{self, Problem};
use crate::settings::Settings;
use crate::text::{cut, upper};
use crate::time::Utc;

pub const URL: &str = "https://hotcpu.github.rocks/api/errors";
pub const DETAILS_PAGE: &str = "https://hotcpu.github.rocks/privacy.html#error-reports";

const MAX_PER_DAY: usize = 10;
const MAX_WAITING: usize = 5;
const REPEAT_AFTER: Duration = Duration::from_secs(24 * 3600);
/// After a report that did not arrive, for example without a network.
const RETRY_AFTER: Duration = Duration::from_secs(3600);

/// What leaves the PC for one error. The privacy page (website/privacy.html) lists every field, and
/// leaderboard-worker reads them; change all together.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub app_version: String,
    pub windows_version: String,
    pub runtime_version: String,
    pub area: String,
    pub context: String,
    pub error_type: String,
    pub message: String,
    pub stack: String,
}

impl Report {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The same error at the same place, whatever its text says.
    fn key(&self) -> String {
        let place = if self.stack.is_empty() { &self.context } else { &self.stack };
        let text = format!("{}\n{}\n{}\n{place}", self.app_version, self.area, self.error_type);
        Sha256::digest(text).iter().take(16).map(|b| format!("{b:02X}")).collect()
    }
}

/// Whether it arrived.
#[cfg(windows)]
pub fn send(report: &Report) -> Result<bool, Problem> {
    let status = crate::http::post_json(URL, &report.to_json())?.status;
    let arrived = (200..300).contains(&status);
    if !arrived {
        log::info("Report", &format!("The server refused an error report: HTTP {status}"));
    }
    Ok(arrived)
}

/// What a report says about the PC, and the names that must not be in it.
#[derive(Clone, Debug, Default)]
pub struct About {
    pub app_version: String,
    pub windows_version: String,
    /// The names of the user, the domain and the PC.
    pub names: Vec<String>,
}

type Send = dyn Fn(&Report) -> Result<bool, Problem> + std::marker::Send + Sync;
type Clock = dyn Fn() -> Utc + std::marker::Send + Sync;

#[derive(Clone)]
pub struct Reporter(Arc<Shared>);

struct Shared {
    about: About,
    history_path: PathBuf,
    send: Box<Send>,
    now: Box<Clock>,
    state: Mutex<State>,
    finished: Condvar,
}

struct State {
    allowed: bool,
    asked: bool,
    waiting: Vec<(String, Report)>,
    /// When each error may be sent again.
    next_allowed: BTreeMap<String, Utc>,
    running: usize,
}

static REPORTER: OnceLock<Reporter> = OnceLock::new();

/// None in tests and tools: nothing is ever sent from there.
pub fn reporter() -> Option<&'static Reporter> {
    REPORTER.get()
}

/// Makes this the one that gets every logged error.
pub fn start(reporter: Reporter) {
    let _ = REPORTER.set(reporter);
}

impl Reporter {
    pub fn new(
        settings: &Settings,
        about: About,
        history_path: PathBuf,
        send: impl Fn(&Report) -> Result<bool, Problem> + std::marker::Send + Sync + 'static,
        now: impl Fn() -> Utc + std::marker::Send + Sync + 'static,
    ) -> Self {
        let history = std::fs::read(&history_path).unwrap_or_default();
        let state = State {
            allowed: settings.send_error_reports,
            asked: settings.error_reports_offered,
            waiting: Vec::new(),
            next_allowed: serde_json::from_slice(&history).unwrap_or_default(),
            running: 0,
        };
        let (send, now) = (Box::new(send), Box::new(now));
        Self(Arc::new(Shared { about, history_path, send, now, state: Mutex::new(state), finished: Condvar::new() }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The user changed the settings.
    pub fn follow(&self, settings: &Settings) {
        let mut state = self.state();
        state.allowed = settings.send_error_reports;
        state.asked = settings.error_reports_offered;
    }

    /// An error happened and the user was never asked whether it may be sent.
    pub fn needs_permission(&self) -> bool {
        let state = self.state();
        !state.waiting.is_empty() && !state.allowed && !state.asked
    }

    /// The user's answer to the question. Yes also sends the errors that led to it. Save the settings
    /// after this.
    pub fn answer(&self, allow: bool, settings: &mut Settings) {
        settings.error_reports_offered = true;
        settings.send_error_reports = allow;
        self.follow(settings);
        let waiting = std::mem::take(&mut self.state().waiting);
        if allow {
            waiting.into_iter().for_each(|(key, report)| self.send(key, report));
        }
    }

    /// Called for every logged error, on any thread. `place` is where in HotCPU it was.
    pub fn add(&self, area: &str, context: &str, problem: &Problem, place: &str) {
        if problem.is_expected {
            return;
        }
        let report = report(&self.0.about, area, context, problem, place);
        let key = report.key();
        let mut state = self.state();
        if state.allowed {
            drop(state);
            self.send(key, report);
        } else if !state.asked && state.waiting.len() < MAX_WAITING && !state.waiting.iter().any(|(k, _)| *k == key) {
            state.waiting.push((key, report));
        }
    }

    /// Waits for reports on their way. For errors that end HotCPU.
    pub fn flush(&self, timeout: Duration) {
        let finished = &self.0.finished;
        let _ = finished
            .wait_timeout_while(self.state(), timeout, |s| s.running > 0)
            .unwrap_or_else(PoisonError::into_inner);
    }

    fn send(&self, key: String, report: Report) {
        let now = (self.0.now)();
        let mut state = self.state();
        // A time too far ahead means that the clock was wrong then.
        state.next_allowed.retain(|_, at| at.since(now).is_some_and(|wait| !wait.is_zero() && wait <= REPEAT_AFTER));
        if state.next_allowed.contains_key(&key) || state.next_allowed.len() >= MAX_PER_DAY {
            return;
        }
        state.next_allowed.insert(key.clone(), now + REPEAT_AFTER);
        self.save_history(&state);
        state.running += 1;
        drop(state);

        let this = self.clone();
        std::thread::spawn(move || {
            let sent = (this.0.send)(&report).unwrap_or_else(|problem| {
                // Not as an error: that would be reported again.
                log::info("Report", &format!("An error report could not be sent: {}", problem.message));
                false
            });
            let mut state = this.state();
            if !sent {
                state.next_allowed.insert(key, (this.0.now)() + RETRY_AFTER);
                this.save_history(&state);
            }
            state.running -= 1;
            this.0.finished.notify_all();
        });
    }

    /// When it cannot be written, it is still known until HotCPU ends.
    fn save_history(&self, state: &State) {
        if let Ok(json) = serde_json::to_string(&state.next_allowed) {
            let _ = std::fs::write(&self.0.history_path, json);
        }
    }
}

fn report(about: &About, area: &str, context: &str, problem: &Problem, place: &str) -> Report {
    let limit = |text: &str, max| cut(text, max).to_owned();
    let code = problem.code.map(|c| format!("0x{c:08X} ")).unwrap_or_default();
    Report {
        app_version: about.app_version.clone(),
        windows_version: about.windows_version.clone(),
        runtime_version: "Rust".into(),
        area: limit(area, 40),
        context: limit(&redact(context.lines().next().unwrap_or_default(), &about.names), 300),
        error_type: limit(&problem.kind, 300),
        message: limit(&(code + &redact(&problem.message, &about.names)), 1500),
        stack: limit(&without_paths(place), 6000),
    }
}

/// Takes out what could tell who the user is: file paths, mail addresses, account IDs and the names.
fn redact(text: &str, names: &[String]) -> String {
    let mut text = without_mails(&without_paths(text));
    text = Regex::new(r"S-1-[\d-]+").expect("valid pattern").replace_all(&text, "<account>").into_owned();
    for name in names.iter().filter(|n| !n.trim().is_empty()) {
        text = without_name(&text, name);
    }
    text
}

/// A path may contain spaces, so everything up to a character that no path can have goes with it.
fn without_paths(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let after_letter = i > 0 && at(i - 1).is_ascii_alphabetic();
        let drive = !after_letter && at(i).is_ascii_alphabetic() && at(i + 1) == ':' && matches!(at(i + 2), '\\' | '/');
        let start = match (drive, at(i), at(i + 1)) {
            (true, ..) => 3,
            (_, '\\', '\\') => 2,
            _ => {
                out.push(at(i));
                i += 1;
                continue;
            }
        };
        out += "<path>";
        i += start;
        while i < chars.len() && !"'\"<>|:*?\r\n".contains(at(i)) {
            i += 1;
        }
    }
    out
}

fn without_mails(text: &str) -> String {
    let edge = |c: char| c.is_whitespace() || "'\"<>".contains(c);
    text.split_inclusive(edge)
        .map(|word| {
            let end = word.chars().next_back().filter(|c| edge(*c));
            let word = word.strip_suffix(edge).unwrap_or(word);
            let inner = word.char_indices().skip(1).any(|(i, c)| c == '@' && i + 1 < word.len());
            let word = if inner { "<mail>" } else { word };
            word.chars().chain(end).collect::<String>()
        })
        .collect()
}

/// The name in any case, but not as a part of a longer word.
fn without_name(text: &str, name: &str) -> String {
    let in_word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let chars: Vec<char> = text.chars().collect();
    let name: Vec<char> = name.chars().map(upper).collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let end = i + name.len();
        let found = chars.get(i..end).is_some_and(|part| part.iter().map(|c| upper(*c)).eq(name.iter().copied()));
        if found && !in_word(i.checked_sub(1).and_then(|i| chars.get(i))) && !in_word(chars.get(end)) {
            out += "<name>";
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempFolder;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct Lab {
        folder: TempFolder,
        settings: Settings,
        sent: Arc<Mutex<Vec<Report>>>,
        arrives: Arc<AtomicBool>,
        now: Arc<Mutex<Utc>>,
    }

    impl Lab {
        fn new(allowed: bool) -> Self {
            Self {
                folder: TempFolder::new(),
                settings: Settings { send_error_reports: allowed, ..Settings::default() },
                sent: Arc::default(),
                arrives: Arc::new(true.into()),
                now: Arc::new(Mutex::new(Utc::parse("2026-12-25T08:00:00Z").unwrap())),
            }
        }

        fn reporter(&self) -> Reporter {
            let (sent, arrives, now) = (self.sent.clone(), self.arrives.clone(), self.now.clone());
            let send = move |report: &Report| {
                sent.lock().unwrap().push(report.clone());
                Ok(arrives.load(Ordering::Relaxed))
            };
            let history = self.folder.file("error-reports.json");
            Reporter::new(&self.settings, About::default(), history, send, move || *now.lock().unwrap())
        }

        fn wait(&self, time: Duration) {
            let mut now = self.now.lock().unwrap();
            *now = *now + time;
        }

        fn sent(&self) -> usize {
            self.sent.lock().unwrap().len()
        }
    }

    fn add(reporter: &Reporter, area: &str, message: &str) {
        reporter.add(area, "Drawing failed", &Problem::new("Broken", message), "src/a.rs:1");
        reporter.flush(Duration::from_secs(10));
    }

    #[test]
    fn nothing_is_sent_without_permission() {
        let mut lab = Lab::new(false);
        let reporter = lab.reporter();
        assert!(!reporter.needs_permission());
        add(&reporter, "Widget", "x");
        assert!(reporter.needs_permission());
        reporter.answer(false, &mut lab.settings);
        add(&reporter, "Tray", "x");
        assert!(!reporter.needs_permission() && lab.sent() == 0);
        assert!(!lab.settings.send_error_reports && lab.settings.error_reports_offered);
    }

    #[test]
    fn yes_also_sends_the_errors_that_led_to_the_question() {
        let mut lab = Lab::new(false);
        let reporter = lab.reporter();
        add(&reporter, "Widget", "x");
        add(&reporter, "Widget", "x");
        reporter.answer(true, &mut lab.settings);
        reporter.flush(Duration::from_secs(10));
        assert_eq!(lab.sent(), 1);
        add(&reporter, "Tray", "x");
        assert_eq!(lab.sent(), 2);
        lab.settings.send_error_reports = false;
        reporter.follow(&lab.settings);
        add(&reporter, "Settings", "x");
        assert_eq!(lab.sent(), 2);
    }

    #[test]
    fn the_same_error_is_sent_once_a_day_also_after_a_restart() {
        let lab = Lab::new(true);
        add(&lab.reporter(), "Widget", "first text");
        add(&lab.reporter(), "Widget", "other text");
        assert_eq!(lab.sent(), 1);
        lab.wait(REPEAT_AFTER);
        add(&lab.reporter(), "Widget", "x");
        assert_eq!(lab.sent(), 2);
    }

    #[test]
    fn many_different_errors_stop_at_the_daily_limit() {
        let lab = Lab::new(true);
        let reporter = lab.reporter();
        (0..30).for_each(|i| add(&reporter, &format!("Area{i}"), "x"));
        assert_eq!(lab.sent(), MAX_PER_DAY);
    }

    #[test]
    fn a_report_that_did_not_arrive_is_tried_again_after_an_hour() {
        let lab = Lab::new(true);
        lab.arrives.store(false, Ordering::Relaxed);
        let reporter = lab.reporter();
        add(&reporter, "Widget", "x");
        add(&reporter, "Widget", "x");
        assert_eq!(lab.sent(), 1);
        lab.wait(RETRY_AFTER);
        add(&reporter, "Widget", "x");
        assert_eq!(lab.sent(), 2);
        reporter.add("Net", "", &Problem::expected("Offline", ""), "");
        reporter.flush(Duration::from_secs(10));
        assert_eq!(lab.sent(), 2);
    }

    #[test]
    fn what_tells_who_the_user_is_is_taken_out() {
        let names = ["Ayşe".into(), "DESKTOP-1".into(), String::new()];
        for (text, expected) in [
            (
                r"Access to the path 'C:\Users\Ayşe Kaya\AppData\x.json' is denied.",
                "Access to the path '<path>' is denied.",
            ),
            (r"Loading \\nas\ayse\log.csv failed", "Loading <path>"),
            ("D:/games/a b.txt", "<path>"),
            ("file of ayşe on DESKTOP-1, not ayşegül", "file of <name> on <name>, not ayşegül"),
            ("mail to a.b@example.com now", "mail to <mail> now"),
            ("owner S-1-5-21-1004336348-1177238915-1001", "owner <account>"),
            ("https://hotcpu.github.rocks/api failed @ 5", "https://hotcpu.github.rocks/api failed @ 5"),
        ] {
            assert_eq!(redact(text, &names), expected);
        }
    }

    #[test]
    fn a_report_fits_the_server() {
        let problem = Problem { code: Some(5), ..Problem::new("io::Error Other", "<\"".repeat(50_000)) };
        let place = r"C:\Users\me\.cargo\registry\src\x\lib.rs:7";
        let report = report(&About::default(), "Settings", "Saving to C:\\x failed\nmore", &problem, place);
        assert_eq!((report.context.as_str(), report.stack.as_str()), ("Saving to <path>", "<path>:7"));
        assert!(report.message.starts_with("0x00000005 <"));
        let json = report.to_json();
        assert!(json.len() < 16_384, "{}", json.len());
        let names: Vec<_> =
            json.match_indices("\":\"").map(|(end, _)| json[..end].rsplit('"').next().unwrap()).collect();
        let expected =
            ["appVersion", "windowsVersion", "runtimeVersion", "area", "context", "errorType", "message", "stack"];
        assert_eq!(names, expected);
    }
}
