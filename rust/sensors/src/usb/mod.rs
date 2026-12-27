// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Controller/*/*Group.cs).

//! Fan controllers, liquid coolers and power supplies that are connected over USB. They are only
//! read: no fan or pump changes its speed because HotCPU runs.
//!
//! Every device has a [`Layout`]: how its reports are obtained, and what the bytes in them mean.

mod aquacomputer;
mod coolers;
mod heatmaster;
#[cfg(windows)]
mod hid;
mod psu;
#[cfg(windows)]
mod serial;

use crate::sensors::{Key, Kind, SensorList};

/// A USB device that Windows has no special driver for (HID). Reports start with their number.
pub trait Talk {
    /// Waits for the next report that the device sends.
    fn read(&self) -> Option<Vec<u8>>;

    /// Fills the report up with zeros to the length that the device wants.
    fn write(&self, report: &[u8]) -> Option<()>;

    /// Asks for the report whose number is in the first byte.
    fn feature(&self, report: &mut [u8]) -> Option<()>;

    fn set_feature(&self, report: &[u8]) -> Option<()>;
}

/// The reports that belong together. One that has not been received yet is empty.
type Reports = Vec<Vec<u8>>;

/// How the reports are obtained.
#[derive(Clone, Copy)]
enum Source {
    /// The device sends them by itself.
    Sent {
        /// Written first, for devices that otherwise stay silent.
        start: &'static [&'static [u8]],
        count: usize,
        /// Which one it is. None: not one with values.
        place: fn(&[u8]) -> Option<usize>,
    },
    /// The device has to be asked every time.
    Asked(fn(&dyn Talk) -> Option<Reports>),
}

/// The value of one sensor. None: nothing is connected.
type Value = Box<dyn Fn(&[Vec<u8>]) -> Option<f32>>;

struct Layout {
    source: Source,
    icon: &'static str,
    kind: &'static str,
    sensors: SensorList,
    values: Vec<(Key, Value)>,
}

impl Layout {
    fn new(name: &str, id: String, source: Source) -> Self {
        Self { source, icon: "❄️", kind: "Cooler", sensors: SensorList::new(name, id), values: Vec::new() }
    }

    fn add(&mut self, name: &str, index: usize, kind: Kind, value: impl Fn(&[Vec<u8>]) -> Option<f32> + 'static) {
        let key = self.sensors.add(name, index, kind);
        self.sensors.show(key);
        self.values.push((key, Box::new(value)));
    }

    fn update(&mut self, reports: &[Vec<u8>]) {
        for (key, value) in &self.values {
            self.sensors.set_or_clear(*key, value(reports));
        }
    }
}

/// Two bytes of the first report, the upper one first.
fn big(reports: &[Vec<u8>], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*reports.first()?.get(at..)?.first_chunk()?))
}

/// Two bytes of the first report, the lower one first.
fn little(reports: &[Vec<u8>], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*reports.first()?.get(at..)?.first_chunk()?))
}

fn byte(reports: &[Vec<u8>], at: usize) -> Option<u8> {
    reports.first()?.get(at).copied()
}

/// The number format of power supplies: five bits exponent, eleven bits value, both signed.
fn linear11(value: u16) -> f32 {
    let exponent = (value as i16) >> 11;
    let mantissa = ((value << 5) as i16) >> 5;
    f32::from(mantissa) * f32::from(exponent).exp2()
}

/// For devices that send only one kind of report with values, number 1.
fn first(report: &[u8]) -> Option<usize> {
    (report.first() == Some(&1)).then_some(0)
}

/// Where the vendor's fan controllers are in LibreHardwareMonitor's list.
fn place(vendor: u16, product: u16) -> Option<usize> {
    Some(match (vendor, product) {
        (aquacomputer::VENDOR, _) => 0,
        (coolers::AEROCOOL, _) => 1,
        (coolers::NZXT, _) => 2,
        (coolers::RAZER, coolers::RAZER_FANS) => 3,
        (coolers::ARCTIC, coolers::ARCTIC_FANS) => 4,
        _ if coolers::msi_name(vendor, product).is_some() => 5,
        _ => return None,
    })
}

/// None for a product of the vendor that has no sensors.
fn controller(vendor: u16, product: u16, path: &str, id: String, device: &dyn Talk) -> Option<Layout> {
    match vendor {
        aquacomputer::VENDOR => aquacomputer::layout(product, id, device),
        coolers::AEROCOOL => coolers::aerocool(product, path, id),
        coolers::NZXT => coolers::nzxt(product, id),
        coolers::RAZER => Some(coolers::razer(id)),
        coolers::ARCTIC => Some(coolers::arctic(id)),
        _ => coolers::msi_name(vendor, product).map(|name| coolers::msi(name, id)),
    }
}

#[cfg(windows)]
pub use windows::{Controllers, PowerSupplies};

#[cfg(windows)]
mod windows {
    use std::sync::{Arc, Condvar, Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use super::heatmaster::{Heatmaster, Waiting};
    use super::hid::{Found, Hid};
    use super::serial::{self, Port};
    use super::*;
    use crate::Hardware;

    /// Devices send their reports about once a second.
    const FIRST_REPORT: Duration = Duration::from_secs(3);
    const ANSWER: Duration = Duration::from_millis(500);
    /// Older values are not shown: the device is gone or busy.
    const VALID: Duration = Duration::from_secs(10);
    const RETRY: Duration = Duration::from_secs(5);

    pub struct Controllers {
        heatmasters: Vec<Heatmaster<Port>>,
        waiting: Waiting,
        devices: Devices,
    }

    impl Controllers {
        pub fn open() -> Self {
            let mut found: Vec<_> = Found::all();
            found.retain(|device| place(device.vendor, device.product).is_some());
            found.sort_by_key(|device| place(device.vendor, device.product));
            // LibreHardwareMonitor also opens one Arctic controller at most.
            found.dedup_by_key(
                |device| {
                    if device.vendor == coolers::ARCTIC { String::new() } else { device.path.clone() }
                },
            );
            let layout = |device: Found| {
                let id = device.id();
                let layout = controller(device.vendor, device.product, &device.path, id, &device.open()?)?;
                Some((device, layout))
            };
            let mut this = Self {
                heatmasters: Vec::new(),
                waiting: Waiting::new(serial::ports(), Instant::now()),
                devices: Devices::start(found.into_iter().filter_map(layout)),
            };
            this.find_heatmasters();
            this
        }

        fn find_heatmasters(&mut self) {
            let opened = self.waiting.open(Instant::now(), Port::open);
            self.heatmasters.extend(opened.into_iter().filter_map(|(name, port)| Heatmaster::open(port, &name)));
        }

        pub fn read(&mut self) -> Vec<Hardware> {
            self.find_heatmasters();
            self.heatmasters.iter_mut().for_each(Heatmaster::update);
            let old = self.heatmasters.iter().map(|device| device.sensors().hardware("❄️", "Cooler"));
            old.chain(self.devices.read()).filter(|hardware| !hardware.sensors.is_empty()).collect()
        }
    }

    pub struct PowerSupplies(Devices);

    impl PowerSupplies {
        pub fn open() -> Self {
            let mut layouts = Vec::new();
            for open in [psu::corsair, psu::msi] {
                let mut number = 0;
                for device in Found::all() {
                    if let Some(layout) =
                        open(device.vendor, device.product, number, &|| device.open().map(|d| Box::new(d) as _))
                    {
                        layouts.push((device, layout));
                        number += 1;
                    }
                }
            }
            Self(Devices::start(layouts.into_iter()))
        }

        pub fn read(&mut self) -> Vec<Hardware> {
            self.0.read().filter(|hardware| !hardware.sensors.is_empty()).collect()
        }
    }

    #[derive(Default)]
    struct State {
        reports: Reports,
        received: Option<Instant>,
        wanted: bool,
    }

    /// What the thread of a device and the reader share.
    #[derive(Default)]
    struct Shared {
        state: Mutex<State>,
        changed: Condvar,
    }

    impl Shared {
        fn lock(&self) -> MutexGuard<'_, State> {
            self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
        }

        fn wait<'a>(
            &self,
            state: MutexGuard<'a, State>,
            time: Duration,
            again: fn(&mut State) -> bool,
        ) -> MutexGuard<'a, State> {
            self.changed.wait_timeout_while(state, time, again).unwrap_or_else(|poisoned| poisoned.into_inner()).0
        }
    }

    /// Every device has its own thread, so a slow or stuck one does not delay the other sensors.
    struct Devices(Vec<(Layout, Arc<Shared>)>);

    impl Devices {
        fn start(found: impl Iterator<Item = (Found, Layout)>) -> Self {
            let start = |(device, layout): (Found, Layout)| {
                let shared = Arc::new(Shared::default());
                let (source, theirs) = (layout.source, shared.clone());
                std::thread::spawn(move || match source {
                    Source::Sent { start, count, place } => listen(&device, &theirs, start, count, place),
                    Source::Asked(ask) => answer(&device, &theirs, ask),
                });
                (layout, shared)
            };
            let devices = Self(found.map(start).collect());
            let deadline = Instant::now() + FIRST_REPORT;
            for (layout, shared) in &devices.0 {
                if matches!(layout.source, Source::Sent { .. }) {
                    let left = deadline.saturating_duration_since(Instant::now());
                    drop(shared.wait(shared.lock(), left, |state| state.received.is_none()));
                }
            }
            devices
        }

        fn read(&mut self) -> impl Iterator<Item = Hardware> {
            for (layout, shared) in &self.0 {
                if matches!(layout.source, Source::Asked(_)) {
                    shared.lock().wanted = true;
                    shared.changed.notify_all();
                }
            }
            let deadline = Instant::now() + ANSWER;
            self.0.iter_mut().map(move |(layout, shared)| {
                let left = deadline.saturating_duration_since(Instant::now());
                let state = shared.wait(shared.lock(), left, |state| state.wanted);
                let valid = state.received.is_some_and(|time| time.elapsed() < VALID);
                layout.update(if valid { &state.reports } else { &[] });
                layout.sensors.hardware(layout.icon, layout.kind)
            })
        }
    }

    /// Keeps the newest reports. When the device is unplugged, this waits for it to come back.
    fn listen(device: &Found, shared: &Shared, start: &[&[u8]], count: usize, place: fn(&[u8]) -> Option<usize>) {
        loop {
            if let Some(hid) = device.open() {
                start.iter().for_each(|report| _ = hid.write(report));
                while let Some(report) = hid.read() {
                    if let Some(place) = place(&report).filter(|&place| place < count) {
                        let mut state = shared.lock();
                        state.reports.resize(count, Vec::new());
                        state.reports[place] = report;
                        state.received = Some(Instant::now());
                        shared.changed.notify_all();
                    }
                }
            }
            std::thread::sleep(RETRY);
        }
    }

    /// Asks the device when somebody wants to know.
    fn answer(device: &Found, shared: &Shared, ask: fn(&dyn Talk) -> Option<Reports>) {
        loop {
            {
                let mut state = shared.lock();
                while !state.wanted {
                    state = shared.changed.wait(state).unwrap_or_else(|poisoned| poisoned.into_inner());
                }
            }
            let reports = device.open().and_then(|hid: Hid| ask(&hid));
            let failed = reports.is_none();
            {
                let mut state = shared.lock();
                if let Some(reports) = reports {
                    state.reports = reports;
                    state.received = Some(Instant::now());
                }
                state.wanted = false;
                shared.changed.notify_all();
            }
            if failed {
                std::thread::sleep(RETRY);
                shared.lock().wanted = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;

    use super::*;

    /// A device that answers what a test tells it, and remembers what it was told.
    #[derive(Default)]
    pub struct Fake {
        pub answers: RefCell<VecDeque<Vec<u8>>>,
        pub written: RefCell<Vec<Vec<u8>>>,
    }

    impl Fake {
        pub fn new(answers: impl IntoIterator<Item = Vec<u8>>) -> Self {
            Self { answers: RefCell::new(answers.into_iter().collect()), written: RefCell::default() }
        }
    }

    impl Talk for Fake {
        fn read(&self) -> Option<Vec<u8>> {
            self.answers.borrow_mut().pop_front()
        }

        fn write(&self, report: &[u8]) -> Option<()> {
            self.written.borrow_mut().push(report.to_vec());
            Some(())
        }

        fn feature(&self, report: &mut [u8]) -> Option<()> {
            let answer = self.read()?;
            report[..answer.len()].copy_from_slice(&answer);
            Some(())
        }

        fn set_feature(&self, report: &[u8]) -> Option<()> {
            self.write(report)
        }
    }

    /// A report with some bytes in it.
    pub fn report(length: usize, parts: &[(usize, &[u8])]) -> Vec<u8> {
        let mut report = vec![0; length];
        parts.iter().for_each(|(at, bytes)| report[*at..at + bytes.len()].copy_from_slice(bytes));
        report
    }

    /// "identifier name = value", as HotCPU gets them.
    pub fn shown(layout: &mut Layout, reports: &[Vec<u8>]) -> Vec<String> {
        layout.update(reports);
        lines(&layout.sensors)
    }

    pub fn lines(sensors: &SensorList) -> Vec<String> {
        let sensors = sensors.hardware("", "").sensors;
        sensors.iter().map(|s| format!("{} {} = {:.2}", s.id, s.name, s.value)).collect()
    }

    #[test]
    fn the_number_format_of_power_supplies() {
        assert_eq!(linear11(0xD300), 12.0);
        assert_eq!(linear11(0x0258), 600.0);
        assert_eq!(linear11(0xF7FF), -0.25);
    }

    #[test]
    fn the_order_of_the_vendors() {
        assert_eq!(place(0x0C70, 0xF00E), Some(0));
        assert_eq!(place(0x0DB0, 0x6A05), Some(5));
        assert_eq!(place(0x1532, 0x0084), None);
        assert_eq!(place(0x046D, 0xC52B), None);
    }
}
