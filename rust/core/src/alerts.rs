//! Decides when to warn that the CPU or a graphics card stays critical. Each device gives one alert,
//! and the next one only after it has really cooled down.

use std::collections::HashMap;
use std::time::Duration;

use crate::reading::Reading;
use crate::settings::Settings;
use crate::text::fold;
use crate::time::Utc;

/// A device has cooled down when it stays this far below its limit...
const COOL_DOWN_MARGIN: f64 = 3.0;
/// ...for this long. Stops a temperature around the limit from alerting again and again.
const COOL_DOWN_TIME: Duration = Duration::from_secs(60);
/// The slowest refresh is 60 s. A longer gap means that the PC slept.
const MAX_GAP: Duration = Duration::from_secs(90);

#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub device: String,
    pub celsius: f32,
}

struct State {
    last_seen: Utc,
    hot_since: Option<Utc>,
    cool_since: Option<Utc>,
    alerted: bool,
}

#[derive(Default)]
pub struct AlertMonitor {
    devices: HashMap<String, State>,
}

impl AlertMonitor {
    /// The devices to warn about now; usually none.
    pub fn update(&mut self, reading: &Reading, settings: &Settings, now: Utc) -> Vec<Alert> {
        if !settings.temperature_alert_enabled {
            self.devices.clear();
            return Vec::new();
        }
        let hold = Duration::from_secs(settings.temperature_alert_seconds.max(0) as u64);
        let mut alerts = Vec::new();
        if reading.has_cpu_temperature()
            && self.is_due("cpu", reading.temperature, settings.cpu_limits().critical, hold, now)
        {
            alerts.push(Alert { device: reading.cpu_name.clone(), celsius: reading.temperature });
        }
        for gpu in reading.devices.iter().filter(|d| d.is_gpu()) {
            let Some(celsius) = gpu.gpu_temperature() else { continue };
            if self.is_due(&gpu.name, celsius, settings.gpu_limits().critical, hold, now) {
                alerts.push(Alert { device: gpu.name.clone(), celsius });
            }
        }
        alerts
    }

    fn is_due(&mut self, device: &str, celsius: f32, critical: f64, hold: Duration, now: Utc) -> bool {
        let state = self.devices.entry(fold(device)).or_insert(State {
            last_seen: now,
            hot_since: None,
            cool_since: None,
            alerted: false,
        });
        if now.since(state.last_seen).is_none_or(|gap| gap > MAX_GAP) {
            state.hot_since = None;
            state.cool_since = None;
        }
        state.last_seen = now;

        let lasted = |since: &mut Option<Utc>, time: Duration| {
            now.since(*since.get_or_insert(now)).is_some_and(|passed| passed >= time)
        };
        let celsius = f64::from(celsius);
        if celsius >= critical {
            state.cool_since = None;
            if !lasted(&mut state.hot_since, hold) || state.alerted {
                return false;
            }
            state.alerted = true;
            return true;
        }
        state.hot_since = None;
        if celsius >= critical - COOL_DOWN_MARGIN {
            state.cool_since = None;
        } else if lasted(&mut state.cool_since, COOL_DOWN_TIME) {
            state.alerted = false;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::{Device, cpu_reading, sensor};
    use crate::temperature::Limits;

    struct Run {
        monitor: AlertMonitor,
        settings: Settings,
        now: Utc,
    }

    fn start() -> Run {
        let mut settings =
            Settings { temperature_alert_enabled: true, temperature_alert_seconds: 10, ..Settings::default() };
        settings.set_cpu_limits(Limits::new(60.0, 70.0, 80.0));
        settings.set_gpu_limits(Limits::new(60.0, 75.0, 85.0));
        Run { monitor: AlertMonitor::default(), settings, now: Utc::parse("2026-01-01T12:00:00Z").unwrap() }
    }

    fn gpu(name: &str, core: f32, hot_spot: f32) -> Device {
        let sensors = vec![
            sensor("Hot Spot", hot_spot, "Temperature", "°C", "hot"),
            sensor("Core", core, "Temperature", "°C", "core"),
        ];
        Device { name: name.into(), kind: "GpuNvidia".into(), sensors }
    }

    impl Run {
        /// Feeds one reading per second and counts the alerts.
        fn run(&mut self, seconds: u32, cpu: f32, gpus: &[Device]) -> usize {
            let reading = cpu_reading(cpu, gpus.to_vec());
            (0..seconds)
                .map(|_| {
                    self.now = self.now + Duration::from_secs(1);
                    self.monitor.update(&reading, &self.settings, self.now).len()
                })
                .sum()
        }
    }

    #[test]
    fn alerts_once_after_the_chosen_time() {
        let mut t = start();
        assert_eq!(t.run(10, 82.0, &[]), 0);
        assert_eq!(t.run(1, 82.0, &[]), 1);
        assert_eq!(t.run(3600, 82.0, &[]), 0); // stays hot: no repeats
    }

    #[test]
    fn short_peaks_do_not_alert() {
        let mut t = start();
        for _ in 0..20 {
            assert_eq!(t.run(8, 85.0, &[]) + t.run(2, 75.0, &[]), 0);
        }
    }

    #[test]
    fn a_temperature_around_the_limit_does_not_repeat_but_cooling_down_does() {
        let mut t = start();
        assert_eq!(t.run(11, 82.0, &[]), 1);
        for _ in 0..20 {
            assert_eq!(t.run(120, 78.0, &[]) + t.run(30, 82.0, &[]), 0); // 78 is within the margin
        }
        assert_eq!(t.run(30, 60.0, &[]) + t.run(20, 82.0, &[]), 0); // cooled down too briefly
        assert_eq!(t.run(62, 60.0, &[]), 0);
        assert_eq!(t.run(11, 82.0, &[]), 1);
    }

    #[test]
    fn turned_off_or_without_a_sensor_it_never_alerts() {
        let mut t = start();
        assert_eq!(t.run(60, 0.0, &[]), 0);
        t.settings.temperature_alert_enabled = false;
        assert_eq!(t.run(60, 95.0, &[]), 0);
    }

    #[test]
    fn sleep_does_not_count_as_time_spent_hot() {
        let mut t = start();
        assert_eq!(t.run(5, 82.0, &[]), 0);
        t.now = t.now + Duration::from_secs(8 * 3600);
        assert_eq!(t.run(5, 82.0, &[]), 0);
    }

    #[test]
    fn graphics_cards_use_their_own_limit_and_the_core_sensor() {
        let mut t = start();
        assert_eq!(t.run(60, 50.0, &[gpu("A", 83.0, 97.0), gpu("B", 40.0, 45.0)]), 0);
        assert_eq!(t.run(60, 50.0, &[gpu("A", 86.0, 97.0), gpu("B", 40.0, 45.0)]), 1);
        assert_eq!(t.run(60, 50.0, &[gpu("A", 86.0, 97.0), gpu("B", 90.0, 95.0)]), 1);
    }
}
