//! The sensors are read by `hotcpu-sensors.exe`, once for the graphics cards and once for everything
//! else. A driver library that crashes or hangs only ends that process, which is then started again.
//!
//! One line on its standard input asks for new values, one line of JSON answers. It ends when its
//! input closes, so it never outlives HotCPU.

use std::collections::{BTreeSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::time::{Duration, Instant};

use crate::driver::NO_ELEVATE;
use crate::folders::trial_arguments;
use crate::log::{self, Problem};
use crate::reading::Device;

/// In the order in which the process answers.
const SYSTEM_PARTS: [&str; 8] = ["motherboard", "cpu", "memory", "controllers", "storage", "network", "psu", "battery"];

/// This many failures within [`FAILURE_WINDOW`] turn the readings off.
const MAX_FAILURES: usize = 5;
const FAILURE_WINDOW: Duration = Duration::from_secs(600);
const RESTART_DELAYS: [Duration; 4] =
    [Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(15), Duration::from_secs(45)];

/// Loading the libraries of the drivers can take several seconds.
const FIRST_ANSWER_TIMEOUT: Duration = Duration::from_secs(60);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);

/// A process that started in the middle of a driver update may not find the card at all. It is
/// replaced after this time, which doubles up to the maximum.
const MISSING_RECYCLE: Duration = Duration::from_secs(60);
const MISSING_RECYCLE_MAX: Duration = Duration::from_secs(600);

/// What happens when a device is gone, and when the process keeps failing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// A card that is gone is looked for again. After too many failures the readings stay off until
    /// the user asks for them: a broken graphics driver would crash every time.
    Gpus,
    /// Disks and network connections come and go by themselves. After too many failures there is a
    /// longer pause, because nothing else reads the temperature of the processor.
    System,
}

pub struct SensorProcess {
    part: Part,
    command: Box<dyn Fn() -> Command + Send>,
    now: Box<dyn Fn() -> Instant + Send>,
    worker: Option<Worker>,
    next_start: Option<Instant>,
    failures: VecDeque<Instant>,
    is_off: bool,
    /// Names of all devices since the start.
    seen: BTreeSet<String>,
    recycle_after: Duration,
}

struct Worker {
    process: Child,
    answers: Receiver<Vec<Device>>,
    started: Instant,
    /// When the question was asked that has no answer yet.
    asked: Option<Instant>,
    has_answered: bool,
    latest: Vec<Device>,
}

/// The newest known devices.
#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub devices: Vec<Device>,
    /// False when they were returned before.
    pub is_new: bool,
}

impl SensorProcess {
    /// `program` is hotcpu-sensors.exe.
    pub fn new(part: Part, program: &Path) -> Self {
        let program = program.to_owned();
        let command = move || {
            let mut command = Command::new(&program);
            // It starts HotCPU again when HotCPU crashes.
            command.args(["--revive", &std::process::id().to_string()]);
            command.arg(format!("{NO_ELEVATE}{}", trial_arguments()));
            match part {
                Part::Gpus => command.arg("gpu"),
                Part::System => command.args(SYSTEM_PARTS),
            };
            command
        };
        Self::with(part, Box::new(command), Box::new(Instant::now))
    }

    fn with(part: Part, command: Box<dyn Fn() -> Command + Send>, now: Box<dyn Fn() -> Instant + Send>) -> Self {
        Self {
            part,
            command,
            now,
            worker: None,
            next_start: None,
            failures: VecDeque::new(),
            is_off: false,
            seen: BTreeSet::new(),
            recycle_after: MISSING_RECYCLE,
        }
    }

    /// Whether it kept failing. The user can then be offered [`Self::retry`].
    pub fn is_off(&self) -> bool {
        self.is_off
    }

    /// Asks for new values and waits up to `wait` for them. A later answer is returned next time.
    pub fn read(&mut self, wait: Duration) -> Answer {
        let mut is_new = self.collect(None);
        self.keep_running();
        if self.worker.as_ref().is_some_and(|w| w.asked.is_none()) {
            self.ask();
        }
        if self.worker.as_ref().is_some_and(|w| w.asked.is_some()) {
            is_new |= self.collect(Some(wait));
        }
        let devices = self.worker.as_ref().map(|w| w.latest.clone()).unwrap_or_default();
        Answer { is_new: is_new && !devices.is_empty(), devices }
    }

    /// Forgets earlier failures and starts again with the next read.
    pub fn retry(&mut self) {
        self.failures.clear();
        self.is_off = false;
        self.next_start = None;
    }

    /// Starts anew with the next read, so that the drivers are opened again.
    pub fn restart(&mut self) {
        self.stop(false);
        self.next_start = None;
    }

    /// Takes over an answer. Without `wait` only one that is already there.
    fn collect(&mut self, wait: Option<Duration>) -> bool {
        let Some(worker) = &mut self.worker else { return false };
        let answer = match wait {
            Some(wait) => worker.answers.recv_timeout(wait),
            None => worker.answers.try_recv().map_err(|e| match e {
                TryRecvError::Empty => RecvTimeoutError::Timeout,
                TryRecvError::Disconnected => RecvTimeoutError::Disconnected,
            }),
        };
        match answer {
            Ok(devices) => {
                self.seen.extend(devices.iter().map(|d| d.name.clone()));
                worker.asked = None;
                worker.has_answered = true;
                worker.latest = devices;
                if !self.is_device_missing() {
                    self.recycle_after = MISSING_RECYCLE;
                }
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => {
                worker.latest.clear();
                false
            }
        }
    }

    fn keep_running(&mut self) {
        let now = (self.now)();
        if let Some(worker) = &mut self.worker {
            let timeout = if worker.has_answered { ANSWER_TIMEOUT } else { FIRST_ANSWER_TIMEOUT };
            if let Ok(Some(status)) = worker.process.try_wait() {
                self.fail(&format!("process ended unexpectedly ({status})"));
            } else if worker.asked.is_some_and(|asked| now.duration_since(asked) > timeout) {
                self.fail("process stopped answering");
            } else if worker.asked.is_none()
                && worker.has_answered
                && now.duration_since(worker.started) > self.recycle_after
                && self.is_device_missing()
            {
                log::info("Sensors", &format!("A device is missing; the {:?} process looks for it again", self.part));
                self.recycle_after = (self.recycle_after * 2).min(MISSING_RECYCLE_MAX);
                self.stop(false);
            }
        }

        let is_due = self.next_start.is_none_or(|next| now >= next);
        if self.is_off && self.part == Part::System && is_due {
            self.retry();
        }
        if self.worker.is_none() && !self.is_off && is_due {
            self.start(now);
        }
    }

    fn is_device_missing(&self) -> bool {
        let latest = self.worker.as_ref().map_or(&[][..], |w| &w.latest);
        self.part == Part::Gpus && self.seen.iter().any(|name| latest.iter().all(|d| d.name != *name))
    }

    fn start(&mut self, now: Instant) {
        let mut command = (self.command)();
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
        }
        match command.spawn() {
            Ok(mut process) => {
                let (answer, answers) = channel();
                if let Some(output) = process.stdout.take() {
                    std::thread::spawn(move || {
                        for line in BufReader::new(output).lines() {
                            let Ok(line) = line else { break };
                            // Anything else is not one of our answers.
                            if let Ok(devices) = serde_json::from_str(&line)
                                && answer.send(devices).is_err()
                            {
                                break;
                            }
                        }
                    });
                }
                self.worker = Some(Worker {
                    process,
                    answers,
                    started: now,
                    asked: None,
                    has_answered: false,
                    latest: Vec::new(),
                });
            }
            Err(e) => {
                log::error("Sensors", &format!("Could not start the {:?} process", self.part), &Problem::from(e));
                self.fail("process did not start");
            }
        }
    }

    fn ask(&mut self) {
        let now = (self.now)();
        let Some(worker) = &mut self.worker else { return };
        let Some(input) = &mut worker.process.stdin else { return };
        // When this fails the process just ended, which the next read notices.
        if input.write_all(b"read\n").and_then(|()| input.flush()).is_ok() {
            worker.asked = Some(now);
        }
    }

    fn fail(&mut self, reason: &str) {
        self.stop(true);
        let now = (self.now)();
        self.failures.push_back(now);
        while self.failures.front().is_some_and(|&first| now.duration_since(first) > FAILURE_WINDOW) {
            self.failures.pop_front();
        }

        let count = self.failures.len();
        let part = self.part;
        if count >= MAX_FAILURES {
            self.is_off = true;
            self.next_start = Some(now + FAILURE_WINDOW);
            log::warn("Sensors", &format!("{part:?} {reason}; {count} failures in a short time, turned off"));
            return;
        }
        let delay = RESTART_DELAYS[count.clamp(1, RESTART_DELAYS.len()) - 1];
        self.next_start = Some(now + delay);
        log::warn("Sensors", &format!("{part:?} {reason}; starting it again in {} s", delay.as_secs()));
    }

    fn stop(&mut self, kill: bool) {
        let Some(mut worker) = self.worker.take() else { return };
        // The closed input lets the process release the drivers and end.
        drop(worker.process.stdin.take());
        if kill {
            let _ = worker.process.kill();
            let _ = worker.process.try_wait();
        }
    }
}

/// These run against small shell scripts, so that no driver is involved.
#[cfg(all(test, unix))]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    use super::*;

    const ANSWER: &str = r#"[{"Name":"Test GPU","Icon":"","Type":"GpuAmd","Sensors":[{"Name":"Core","Value":50,"Type":"Temperature","Unit":"°C","Id":"/gpu/0"}]}]"#;
    const WAIT: Duration = Duration::from_secs(20);

    struct Trial {
        process: SensorProcess,
        clock: Arc<AtomicU64>,
        starts: Arc<AtomicUsize>,
    }

    impl Trial {
        /// `script` gets the number of the start.
        fn new(part: Part, script: impl Fn(usize) -> String + Send + 'static) -> Self {
            let (clock, starts) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicUsize::new(0)));
            let (time, count, begin) = (clock.clone(), starts.clone(), Instant::now());
            let command = move || {
                let mut command = Command::new("sh");
                command.args(["-c", &script(count.fetch_add(1, Ordering::Relaxed) + 1)]);
                command
            };
            let now = move || begin + Duration::from_secs(time.load(Ordering::Relaxed));
            Self { process: SensorProcess::with(part, Box::new(command), Box::new(now)), clock, starts }
        }

        fn read(&mut self) -> Vec<Device> {
            self.process.read(WAIT).devices
        }

        fn pass(&self, seconds: u64) {
            self.clock.fetch_add(seconds, Ordering::Relaxed);
        }

        fn starts(&self) -> usize {
            self.starts.load(Ordering::Relaxed)
        }

        fn read_until(&mut self, done: impl Fn(&Self) -> bool) {
            let begin = Instant::now();
            while !done(self) {
                assert!(begin.elapsed() < WAIT, "it never happened");
                self.process.read(Duration::from_millis(100));
                std::thread::sleep(Duration::from_millis(5));
                self.pass(1);
            }
        }
    }

    fn healthy() -> String {
        format!("while read -r q; do echo '{ANSWER}'; done")
    }

    fn crash() -> String {
        "read -r q; exit 5".into()
    }

    /// One good answer and then none with a device.
    fn device_goes_away() -> String {
        format!("read -r q; echo '{ANSWER}'; while read -r q; do echo '[]'; done")
    }

    #[test]
    fn answers_are_returned_and_other_output_is_ignored() {
        let script = format!("echo Hello; while read -r q; do echo '{{'; echo '{ANSWER}'; done");
        let mut trial = Trial::new(Part::Gpus, move |_| script.clone());
        let answer = trial.process.read(WAIT);
        assert!(answer.is_new);
        let gpu = &answer.devices[0];
        assert_eq!((gpu.name.as_str(), gpu.kind.as_str(), gpu.sensors[0].value), ("Test GPU", "GpuAmd", 50.0));
        assert_eq!((gpu.sensors[0].identifier.as_str(), gpu.sensors[0].unit.as_str()), ("/gpu/0", "°C"));
    }

    #[test]
    fn a_late_answer_is_not_lost() {
        let script = format!("read -r q; sleep 0.3; echo '{ANSWER}'; sleep 60");
        let mut trial = Trial::new(Part::System, move |_| script.clone());
        assert_eq!(trial.process.read(Duration::from_millis(20)), Answer::default());
        std::thread::sleep(Duration::from_millis(600));
        let late = trial.process.read(Duration::from_millis(20));
        assert!(late.is_new && late.devices.len() == 1);
        let same = trial.process.read(Duration::from_millis(20));
        assert!(!same.is_new && same.devices.len() == 1);
    }

    #[test]
    fn a_crashed_process_is_replaced() {
        let mut trial = Trial::new(Part::Gpus, |start| if start == 1 { crash() } else { healthy() });
        trial.read_until(|t| t.starts() == 2);
        assert_eq!(trial.read().len(), 1);
        assert!(!trial.process.is_off());
    }

    #[test]
    fn graphics_cards_that_keep_crashing_are_off_until_retry() {
        let mut trial = Trial::new(Part::Gpus, |start| if start <= MAX_FAILURES { crash() } else { healthy() });
        trial.read_until(|t| t.process.is_off());
        trial.pass(3600);
        assert!(trial.read().is_empty() && trial.starts() == MAX_FAILURES);

        trial.process.retry();
        assert_eq!(trial.read().len(), 1);
        assert!(!trial.process.is_off());
    }

    #[test]
    fn the_system_is_tried_again_after_a_long_pause() {
        let mut trial = Trial::new(Part::System, |start| if start <= MAX_FAILURES { crash() } else { healthy() });
        trial.read_until(|t| t.process.is_off());
        assert!(trial.read().is_empty() && trial.starts() == MAX_FAILURES);
        trial.pass(FAILURE_WINDOW.as_secs() + 1);
        assert_eq!(trial.read().len(), 1);
        assert!(!trial.process.is_off());
    }

    #[test]
    fn a_process_that_stops_answering_is_replaced() {
        let mut trial =
            Trial::new(Part::Gpus, |start| if start == 1 { "read -r q; exec sleep 60".into() } else { healthy() });
        trial.process.read(Duration::from_millis(100));
        trial.pass(120);
        trial.read_until(|t| t.starts() == 2);
        assert_eq!(trial.read().len(), 1);
    }

    #[test]
    fn a_program_that_is_missing_counts_as_a_failure() {
        let mut process = SensorProcess::new(Part::System, Path::new("/no/such/hotcpu-sensors.exe"));
        assert_eq!(process.read(WAIT), Answer::default());
        assert_eq!(process.failures.len(), 1);
    }

    #[test]
    fn a_graphics_card_that_disappears_is_looked_for_again() {
        // As in a driver update: the card is gone for a while, without a crash.
        let mut trial = Trial::new(Part::Gpus, |start| if start == 1 { device_goes_away() } else { healthy() });
        assert_eq!(trial.read().len(), 1);
        assert!(trial.read().is_empty());
        trial.pass(120);
        assert_eq!(trial.read().len(), 1);
        assert!(trial.starts() == 2 && !trial.process.is_off());
    }

    #[test]
    fn a_disk_that_disappears_is_not_looked_for() {
        let mut trial = Trial::new(Part::System, |_| device_goes_away());
        assert_eq!(trial.read().len(), 1);
        assert!(trial.read().is_empty());
        trial.pass(120);
        assert!(trial.read().is_empty() && trial.starts() == 1);
    }

    #[test]
    fn a_restart_is_no_failure() {
        let mut trial = Trial::new(Part::System, |_| healthy());
        trial.read();
        trial.process.restart();
        assert_eq!(trial.read().len(), 1);
        assert!(trial.starts() == 2 && trial.process.failures.is_empty());
    }
}
