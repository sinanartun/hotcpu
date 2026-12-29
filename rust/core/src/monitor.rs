//! Puts the answers of the sensor processes together to one [`Reading`], again and again.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::driver::DriverState;
use crate::log;
use crate::reading::{CpuStatus, Device, Reading, Sensor};
use crate::text;
use crate::worker::{Answer, Part, SensorProcess};

/// How long a reading waits for a process. A later answer is used by the next one.
const WAIT: Duration = Duration::from_millis(500);
/// The first answer includes opening the drivers, and without it there is no CPU temperature at all.
const OPEN_WAIT: Duration = Duration::from_secs(10);
/// The last values stay visible this long while the process is replaced.
const VALUES_VALID: Duration = Duration::from_secs(10);

/// PawnIO's state, and whether HotCPU is Administrator.
type Driver = Box<dyn Fn() -> (DriverState, bool) + Send>;

pub struct Monitor {
    gpus: SensorProcess,
    system: SensorProcess,
    zones: Box<dyn FnMut() -> Vec<Sensor> + Send>,
    driver: Driver,
    assembly: Assembly,
}

impl Monitor {
    /// `sensors` is hotcpu-sensors.exe.
    #[cfg(windows)]
    pub fn new(sensors: &Path) -> Self {
        let mut zones = crate::zones::ThermalZones::open();
        Self {
            gpus: SensorProcess::new(Part::Gpus, sensors),
            system: SensorProcess::new(Part::System, sensors),
            zones: Box::new(move || zones.read()),
            driver: Box::new(|| (crate::driver::state(), crate::driver::is_administrator())),
            assembly: Assembly::default(),
        }
    }

    #[cfg(not(windows))]
    pub fn new(sensors: &Path) -> Self {
        Self {
            gpus: SensorProcess::new(Part::Gpus, sensors),
            system: SensorProcess::new(Part::System, sensors),
            zones: Box::new(Vec::new),
            driver: Box::new(|| (DriverState::NotInstalled, false)),
            assembly: Assembly::default(),
        }
    }

    /// Reads everything once. The first time this can take ten seconds.
    pub fn read(&mut self) -> Reading {
        let wait = if self.assembly.is_open { WAIT } else { OPEN_WAIT };
        let system = self.system.read(wait);
        let gpus = self.gpus.read(WAIT);
        let (reading, reopen) = self.assembly.put_together(system, gpus, (self.zones)(), &self.driver, Instant::now());
        if reopen {
            self.reopen();
        }
        reading
    }

    /// Opens the drivers again, for example after PawnIO was installed: the process looks only once.
    pub fn reload(&mut self) {
        self.assembly.reopened = false;
        self.reopen();
    }

    fn reopen(&mut self) {
        self.system.restart();
        self.assembly.is_open = false;
    }

    /// Gives hardware that kept failing another chance.
    pub fn retry(&mut self) {
        log::info("Sensors", "Trying skipped hardware again");
        self.gpus.retry();
        self.system.retry();
        self.reload();
    }

    pub fn has_skipped_hardware(&self) -> bool {
        self.gpus.is_off() || self.system.is_off()
    }

    pub fn history(&self) -> Arc<Mutex<History>> {
        self.assembly.history.clone()
    }
}

#[derive(Default)]
struct Assembly {
    is_open: bool,
    /// What the system process said last, and when.
    system: Vec<Device>,
    system_at: Option<Instant>,
    history: Arc<Mutex<History>>,
    cpu_name: Option<String>,
    /// Whether the drivers were already opened again because the temperature was missing.
    reopened: bool,
    said_missing: bool,
}

impl Assembly {
    /// Also says whether the drivers should be opened again.
    fn put_together(
        &mut self,
        system: Answer,
        gpus: Answer,
        zones: Vec<Sensor>,
        driver: &dyn Fn() -> (DriverState, bool),
        now: Instant,
    ) -> (Reading, bool) {
        self.is_open = true;
        let mut history = self.history.lock().unwrap_or_else(PoisonError::into_inner);
        for (devices, is_new) in [(&system.devices, system.is_new), (&gpus.devices, gpus.is_new)] {
            if is_new {
                devices.iter().flat_map(|d| &d.sensors).for_each(|s| history.add(&s.identifier, s.value, now));
            }
        }
        zones.iter().for_each(|s| history.add(&s.identifier, s.value, now));
        drop(history);

        if system.is_new && !system.devices.is_empty() {
            self.system = system.devices;
            self.system_at = Some(now);
        } else if self.system_at.is_none_or(|at| now.duration_since(at) > VALUES_VALID) {
            self.system.clear();
        }

        let mut devices: Vec<Device> = self.system.iter().filter(|d| !d.sensors.is_empty()).cloned().collect();
        sort(&mut devices);
        let cpu = primary_cpu(&devices);
        let temperature = cpu.and_then(main_cpu_temperature).filter(|&t| t > 0.0);
        if let Some(cpu) = cpu {
            self.cpu_name = Some(cpu.name.clone());
        }
        let has_cpu = cpu.is_some();
        devices.extend(gpus.devices.into_iter().filter(|d| !d.sensors.is_empty()));
        if !zones.is_empty() {
            devices.push(Device { name: "Thermal Zones (Perf)".into(), kind: "ThermalZone".into(), sensors: zones });
        }

        let mut reopen = false;
        let cpu_status = if temperature.is_some() {
            // The driver may be removed and installed again later.
            self.reopened = false;
            self.said_missing = false;
            CpuStatus::Available
        } else if has_cpu {
            // The processor is there but gives no temperature: PawnIO is missing, stopped or closed.
            let (state, is_administrator) = driver();
            if !self.said_missing {
                self.said_missing = true;
                let name = self.cpu_name.as_deref().unwrap_or_default();
                let message =
                    format!("CPU temperature unavailable ({name}); PawnIO {state:?}, administrator {is_administrator}");
                log::warn("Sensors", &message);
            }
            // Started before the driver was: opening it again once is enough.
            if state == DriverState::Ready && !self.reopened {
                self.reopened = true;
                reopen = true;
            }
            if state == DriverState::AccessDenied && !is_administrator {
                CpuStatus::ElevationRequired
            } else {
                CpuStatus::DriverMissing
            }
        } else {
            CpuStatus::NotDetected
        };
        let reading = Reading {
            temperature: temperature.unwrap_or(0.0),
            cpu_name: self.cpu_name.clone().unwrap_or_else(|| "CPU".into()),
            cpu_status,
            devices,
        };
        (reading, reopen)
    }
}

/// The order that users know from the lists in the settings.
fn sort(devices: &mut [Device]) {
    devices.sort_by_key(|d| match d.kind.as_str() {
        "Motherboard" => 0,
        "Cpu" => 1,
        "Memory" => 2,
        "Storage" => 4,
        "Network" => 5,
        "Psu" => 6,
        "Battery" => 7,
        _ => 3, // fan controllers
    });
}

/// Use the same package for the name, temperature, widget values and history.
pub(crate) fn primary_cpu(devices: &[Device]) -> Option<&Device> {
    devices.iter().rfind(|d| d.kind.eq_ignore_ascii_case("Cpu"))
}

/// The one temperature that stands for the processor.
pub fn main_cpu_temperature(cpu: &Device) -> Option<f32> {
    let temperatures = || cpu.sensors.iter().filter(|s| s.kind == "Temperature");
    ["Package", "Tctl", "Tdie", "CPU", "CCD"]
        .iter()
        .find_map(|part| temperatures().find(|s| text::contains(&s.name, part)))
        .map(|s| s.value)
        .or_else(|| temperatures().filter(|s| text::contains(&s.name, "Core")).map(|s| s.value).reduce(f32::max))
        .or_else(|| temperatures().next().map(|s| s.value))
}

/// The last values of every sensor, for the small curves.
#[derive(Default)]
pub struct History {
    sensors: HashMap<String, (VecDeque<f32>, Instant)>,
    cleaned: Option<Instant>,
}

impl History {
    pub const LENGTH: usize = 60;
    /// Sensors without a value for this long are forgotten.
    const STALE: Duration = Duration::from_secs(300);
    const CLEAN_EVERY: Duration = Duration::from_secs(60);

    fn add(&mut self, identifier: &str, value: f32, now: Instant) {
        let (values, last) = match self.sensors.get_mut(identifier) {
            Some(known) => known,
            None => self.sensors.entry(identifier.into()).or_insert((VecDeque::new(), now)),
        };
        *last = now;
        values.push_back(value);
        if values.len() > Self::LENGTH {
            values.pop_front();
        }
        if now.duration_since(*self.cleaned.get_or_insert(now)) >= Self::CLEAN_EVERY {
            self.cleaned = Some(now);
            self.sensors.retain(|_, (_, last)| now.duration_since(*last) <= Self::STALE);
        }
    }

    /// Oldest first.
    pub fn of(&self, identifier: &str) -> Vec<f32> {
        self.sensors.get(identifier).map(|(values, _)| values.iter().copied().collect()).unwrap_or_default()
    }
}

enum Wish {
    Reload,
    Retry,
    Interval(Duration),
}

/// Reads on a thread of its own until it is dropped.
pub struct Service {
    wishes: Sender<Wish>,
    history: Arc<Mutex<History>>,
}

impl Service {
    /// `on_reading` runs on the thread of the service. It is also told whether hardware is skipped
    /// because it kept failing.
    pub fn start(
        mut monitor: Monitor,
        interval: Duration,
        on_reading: impl Fn(Arc<Reading>, bool) + Send + 'static,
    ) -> Self {
        let (wishes, wish) = channel();
        let history = monitor.history();
        let mut interval = shortest(interval);
        std::thread::spawn(move || {
            loop {
                let reading = Arc::new(monitor.read());
                on_reading(reading, monitor.has_skipped_hardware());
                let next = Instant::now() + interval;
                loop {
                    match wish.recv_timeout(next.saturating_duration_since(Instant::now())) {
                        Ok(Wish::Reload) => monitor.reload(),
                        Ok(Wish::Retry) => monitor.retry(),
                        Ok(Wish::Interval(new)) => {
                            interval = shortest(new);
                            continue;
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    break;
                }
            }
        });
        Self { wishes, history }
    }

    /// See [`Monitor::reload`].
    pub fn reload(&self) {
        let _ = self.wishes.send(Wish::Reload);
    }

    /// See [`Monitor::retry`].
    pub fn retry(&self) {
        let _ = self.wishes.send(Wish::Retry);
    }

    /// Counts from the next reading on.
    pub fn set_interval(&self, interval: Duration) {
        let _ = self.wishes.send(Wish::Interval(interval));
    }

    /// The last values of a sensor, oldest first.
    pub fn history(&self, identifier: &str) -> Vec<f32> {
        self.history.lock().unwrap_or_else(PoisonError::into_inner).of(identifier)
    }
}

fn shortest(interval: Duration) -> Duration {
    interval.max(Duration::from_millis(250))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::sensor;
    use crate::temperature::CELSIUS;

    fn device(kind: &str, sensors: &[(&str, f32, &str)]) -> Device {
        let sensors = sensors.iter().map(|(name, value, kind)| sensor(name, *value, kind, CELSIUS, name)).collect();
        Device { name: format!("Test {kind}"), kind: kind.into(), sensors }
    }

    fn cpu(temperature: Option<f32>) -> Device {
        let load = ("Total", 10.0, "Load");
        match temperature {
            Some(t) => device("Cpu", &[load, ("Package", t, "Temperature")]),
            None => device("Cpu", &[load]),
        }
    }

    fn new(devices: Vec<Device>) -> Answer {
        Answer { devices, is_new: true }
    }

    const READY: fn() -> (DriverState, bool) = || (DriverState::Ready, true);

    #[test]
    fn the_main_temperature_is_never_another_value() {
        let t = "Temperature";
        for (sensors, expected) in [
            (&[("Core #0", 55.0, t), ("Core #1", 58.0, t), ("Package", 65.0, t)][..], Some(65.0)),
            (&[("Core #0", 40.0, t), ("Tctl", 52.0, t), ("Tdie", 50.0, t)], Some(52.0)),
            (&[("Core #0", 40.0, t), ("Core #1", 70.0, t), ("Core #2", 50.0, t)], Some(70.0)),
            (&[("VCore", 1.25, "Voltage"), ("CPU Load", 33.0, "Load")], None),
            (&[("VRM Load", 40.0, "Load"), ("SoC", 48.0, t)], Some(48.0)),
            (&[], None),
        ] {
            assert_eq!(main_cpu_temperature(&device("Cpu", sensors)), expected, "{sensors:?}");
        }
    }

    #[test]
    fn devices_keep_their_usual_order() {
        let kinds = ["Motherboard", "Cooler", "Psu", "Cpu", "Memory", "Storage", "Network", "Battery"];
        let mut devices: Vec<Device> = kinds.iter().map(|kind| device(kind, &[])).collect();
        sort(&mut devices);
        let sorted: Vec<&str> = devices.iter().map(|d| d.kind.as_str()).collect();
        assert_eq!(sorted, ["Motherboard", "Cpu", "Memory", "Cooler", "Storage", "Network", "Psu", "Battery"]);
    }

    #[test]
    fn a_reading_holds_all_devices_that_say_something() {
        let mut assembly = Assembly::default();
        let system =
            new(vec![device("Network", &[]), cpu(Some(61.0)), device("Motherboard", &[("Fan", 900.0, "Fan")])]);
        let gpus = new(vec![device("GpuNvidia", &[("Core", 70.0, "Temperature")])]);
        let zones = vec![sensor("TZ00", 30.0, "Temperature", CELSIUS, "Perf_TZ_TZ00")];
        let (reading, reopen) = assembly.put_together(system, gpus, zones, &READY, Instant::now());
        let kinds: Vec<&str> = reading.devices.iter().map(|d| d.kind.as_str()).collect();
        assert_eq!(kinds, ["Motherboard", "Cpu", "GpuNvidia", "ThermalZone"]);
        assert_eq!((reading.temperature, reading.cpu_name.as_str()), (61.0, "Test Cpu"));
        assert!(reading.cpu_status == CpuStatus::Available && !reopen);
        assert_eq!(assembly.history.lock().unwrap().of("Package"), [61.0]);
    }

    #[test]
    fn a_widget_never_combines_two_cpu_packages() {
        let mut second = device(
            "Cpu",
            &[
                ("Total", 90.0, "Load"),
                ("Package", 85.0, "Temperature"),
                ("Package", 150.0, "Power"),
                ("Cores (Average)", 4500.0, "Clock"),
            ],
        );
        second.name = "Socket 2".into();
        second.sensors[0].identifier = "/cpu/1/load/0".into();
        let mut assembly = Assembly::default();
        let system = new(vec![cpu(Some(50.0)), second]);
        let (reading, _) = assembly.put_together(system, Answer::default(), vec![], &READY, Instant::now());
        let result = crate::widgets::DeviceMetrics::cpu(&reading);
        assert_eq!(result.model, "Socket 2");
        assert_eq!(
            (result.celsius, result.load, result.megahertz, result.watts),
            (Some(85.0), Some(90.0), Some(4500.0), Some(150.0))
        );
        assert_eq!(result.load_identifier.as_deref(), Some("/cpu/1/load/0"));
    }

    #[test]
    fn a_cached_worker_response_also_expires() {
        let mut assembly = Assembly::default();
        let now = Instant::now();
        let ram = device("Memory", &[("Used", 16.0, "Data"), ("Available", 16.0, "Data")]);
        assembly.put_together(new(vec![ram.clone()]), Answer::default(), vec![], &READY, now);
        let old = Answer { devices: vec![ram], is_new: false };
        let (reading, _) = assembly.put_together(old, Answer::default(), vec![], &READY, now + Duration::from_secs(11));
        assert!(reading.devices.is_empty());
    }

    #[test]
    fn old_values_stay_for_a_moment() {
        let mut assembly = Assembly::default();
        let start = Instant::now();
        let mut temperature = |answer, seconds| {
            let now = start + Duration::from_secs(seconds);
            let (reading, _) = assembly.put_together(answer, Answer::default(), Vec::new(), &READY, now);
            (reading.temperature, reading.cpu_status)
        };
        assert_eq!(temperature(Answer::default(), 0), (0.0, CpuStatus::NotDetected));
        assert_eq!(temperature(new(vec![cpu(Some(61.0))]), 1), (61.0, CpuStatus::Available));
        assert_eq!(temperature(Answer::default(), 11), (61.0, CpuStatus::Available));
        assert_eq!(temperature(Answer::default(), 12), (0.0, CpuStatus::NotDetected));
        // Only new values count for the curves.
        assert_eq!(assembly.history.lock().unwrap().of("Package"), [61.0]);
    }

    #[test]
    fn a_missing_temperature_is_explained() {
        let mut assembly = Assembly::default();
        let mut status = |temperature, driver: (DriverState, bool)| {
            let (reading, reopen) = assembly.put_together(
                new(vec![cpu(temperature)]),
                Answer::default(),
                Vec::new(),
                &|| driver,
                Instant::now(),
            );
            assert_eq!(reading.cpu_name, "Test Cpu");
            (reading.cpu_status, reopen)
        };
        assert_eq!(status(None, (DriverState::NotInstalled, true)), (CpuStatus::DriverMissing, false));
        assert_eq!(status(None, (DriverState::AccessDenied, false)), (CpuStatus::ElevationRequired, false));
        // The driver is ready but was not when it was opened. That is tried once.
        assert_eq!(status(None, (DriverState::Ready, true)), (CpuStatus::DriverMissing, true));
        assert_eq!(status(None, (DriverState::Ready, true)), (CpuStatus::DriverMissing, false));
        assert_eq!(status(Some(50.0), (DriverState::Ready, true)), (CpuStatus::Available, false));
        assert_eq!(status(None, (DriverState::Ready, true)), (CpuStatus::DriverMissing, true));
    }

    #[test]
    fn histories_are_short_and_forget_old_sensors() {
        let mut history = History::default();
        let start = Instant::now();
        history.add("gone", 1.0, start);
        for i in 0..70 {
            history.add("a", i as f32, start + Duration::from_secs(i));
        }
        let values = history.of("a");
        assert_eq!((values.len(), values[0], values[59]), (60, 10.0, 69.0));
        assert_eq!(history.of("gone"), [1.0]);
        history.add("a", 0.0, start + Duration::from_secs(400));
        assert!(history.of("gone").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn the_service_reads_until_it_is_dropped() {
        // Without the program there are no devices, but there is a reading.
        let (send, readings) = channel();
        let service = Service::start(Monitor::new(Path::new("/no/such/program")), Duration::ZERO, move |reading, _| {
            let _ = send.send(reading.cpu_status);
        });
        let wait = Duration::from_secs(5);
        assert_eq!(readings.recv_timeout(wait), Ok(CpuStatus::NotDetected));
        service.set_interval(Duration::from_secs(3600));
        assert!(readings.recv_timeout(wait).is_ok());
        service.reload();
        assert!(readings.recv_timeout(Duration::from_secs(1)).is_ok());
        drop(service);
        assert_eq!(readings.recv_timeout(wait), Err(RecvTimeoutError::Disconnected));
    }

    /// What the sensor processes say about this PC, through the same code as in HotCPU.
    #[cfg(windows)]
    #[test]
    #[ignore = "shows the state of this computer"]
    fn reading_of_this_computer() {
        let program = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\target\release\hotcpu-sensors.exe");
        let mut monitor = Monitor::new(&program);
        let begin = Instant::now();
        monitor.read();
        println!("first reading after {} ms", begin.elapsed().as_millis());
        std::thread::sleep(Duration::from_secs(1));
        let begin = Instant::now();
        let reading = monitor.read();
        println!("second reading after {} ms", begin.elapsed().as_millis());
        println!("cpu {} {:.1} {:?}", reading.cpu_name, reading.temperature, reading.cpu_status);
        for device in &reading.devices {
            println!("device {} {} {}", device.kind, device.name, device.sensors.len());
        }
        println!("{:?}", crate::metrics::Memory::of(&reading));
        println!("{:?}", crate::metrics::Traffic::of(&reading));
        assert!(!reading.devices.is_empty() && !monitor.has_skipped_hardware());
    }
}
