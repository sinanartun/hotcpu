// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/GenericCpu.cs, CpuGroup.cs and ThreadAffinity.cs).

//! Load, clocks, temperatures, voltages and power of the processors. The load needs nothing;
//! everything else needs the PawnIO driver and Administrator rights.

mod amd0f;
mod amd17;
mod intel;
mod load;
mod smu;

use std::arch::x86_64::_rdtsc;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use windows::Win32::System::SystemInformation::GROUP_AFFINITY;
use windows::Win32::System::Threading::{GetActiveProcessorGroupCount, GetCurrentThread, SetThreadGroupAffinity};
use windows::core::Result;

use crate::Hardware;
use crate::cpuid::{CpuInfo, Vendor};
use crate::sensors::{Key, Kind, SensorList};
use load::Loads;

const ICON: &str = "🔲";

/// One logical processor.
struct Thread {
    info: CpuInfo,
    group: u16,
    /// Its number in the group.
    number: usize,
}

impl Thread {
    /// Moves this program's thread to that processor until the result is dropped.
    #[must_use]
    fn pin(&self) -> Option<Pinned> {
        Pinned::to(self.group, self.number)
    }
}

struct Pinned(GROUP_AFFINITY);

impl Pinned {
    fn to(group: u16, number: usize) -> Option<Self> {
        let affinity = GROUP_AFFINITY { Mask: 1 << number, Group: group, ..Default::default() };
        let mut previous = GROUP_AFFINITY::default();
        // SAFETY: only changes where this thread runs.
        unsafe { SetThreadGroupAffinity(GetCurrentThread(), &affinity, Some(&mut previous)) }
            .as_bool()
            .then_some(Self(previous))
    }
}

impl Drop for Pinned {
    fn drop(&mut self) {
        // SAFETY: as above, with what it was before.
        _ = unsafe { SetThreadGroupAffinity(GetCurrentThread(), &self.0, None) };
    }
}

/// The part of a CPU that is read through PawnIO.
trait Registers {
    fn update(&mut self, package: &Package, sensors: &mut SensorList);
}

/// What the readers of all makes need.
struct Package {
    /// The threads of each core, sorted by core.
    cores: Vec<Vec<Thread>>,
    /// Which processor of the computer this is.
    index: usize,
    clock: TimeStampCounter,
}

impl Package {
    fn first(&self) -> &CpuInfo {
        &self.cores[0][0].info
    }

    fn core_name(&self, core: usize) -> String {
        if self.cores.len() == 1 { "CPU Core".into() } else { format!("CPU Core #{}", core + 1) }
    }
}

struct Cpu {
    package: Package,
    sensors: SensorList,
    loads: Option<(Loads, LoadKeys)>,
    registers: Option<Box<dyn Registers>>,
}

struct LoadKeys {
    /// By thread number.
    threads: Vec<Option<Key>>,
    total_and_max: Option<(Key, Key)>,
}

pub struct Cpus(Vec<Cpu>);

impl Cpus {
    pub fn open() -> Self {
        let packages = threads().into_iter().enumerate();
        Self(packages.filter_map(|(index, cores)| Cpu::new(index, cores)).collect())
    }

    pub fn read(&mut self) -> Vec<Hardware> {
        self.0.iter_mut().map(Cpu::read).collect()
    }
}

/// The threads of the computer: first by package, then by core.
fn threads() -> Vec<Vec<Vec<Thread>>> {
    let mut packages: BTreeMap<u32, BTreeMap<u32, Vec<Thread>>> = BTreeMap::new();
    // SAFETY: takes nothing and returns a number.
    let groups = unsafe { GetActiveProcessorGroupCount() }.max(1);
    for group in 0..groups {
        for number in 0..64 {
            let Some(_pinned) = Pinned::to(group, number) else { continue };
            let info = CpuInfo::read();
            packages.entry(info.package).or_default().entry(info.core).or_default().push(Thread {
                info,
                group,
                number,
            });
        }
    }
    packages.into_values().map(|cores| cores.into_values().collect()).collect()
}

impl Cpu {
    fn new(index: usize, cores: Vec<Vec<Thread>>) -> Option<Self> {
        let info = &cores[0][0].info;
        // PawnIO has no module for these yet, so LibreHardwareMonitor leaves them out completely.
        if info.vendor == Vendor::Amd && matches!(info.family, 0x10..=0x12 | 0x14..=0x16) {
            return None;
        }
        let make = match info.vendor {
            Vendor::Amd => "amdcpu",
            Vendor::Intel => "intelcpu",
            Vendor::Other => "genericcpu",
        };
        let mut sensors = SensorList::new(&info.name, format!("/{make}/{index}"));
        let clock = TimeStampCounter::new(&cores[0][0]);
        let package = Package { cores, index, clock };
        let loads = Loads::new().map(|loads| (loads, LoadKeys::add(&package, &mut sensors)));
        Some(Self { package, sensors, loads, registers: None })
    }

    fn read(&mut self) -> Hardware {
        self.package.clock.update(&self.package.cores[0][0]);
        if let Some((loads, keys)) = &mut self.loads {
            loads.update();
            keys.set(loads, &mut self.sensors);
        }
        // Tried again every time, so that installing PawnIO is enough.
        if self.registers.is_none() {
            self.registers = open_registers(&self.package, &mut self.sensors).unwrap_or_default();
        }
        if let Some(registers) = &mut self.registers {
            registers.update(&self.package, &mut self.sensors);
        }
        self.sensors.hardware(ICON, "Cpu")
    }
}

/// Adds the sensors only when the driver answers. Without it there would be nothing but zeros.
fn open_registers(package: &Package, sensors: &mut SensorList) -> Result<Option<Box<dyn Registers>>> {
    Ok(match (package.first().vendor, package.first().family) {
        (Vendor::Intel, _) => Some(Box::new(intel::Intel::open(package, sensors)?)),
        (Vendor::Amd, 0x0F) => Some(Box::new(amd0f::Amd0F::open(package, sensors)?)),
        (Vendor::Amd, 0x17 | 0x19 | 0x1A) => Some(Box::new(amd17::Amd17::open(package, sensors)?)),
        _ => None,
    })
}

impl LoadKeys {
    fn add(package: &Package, sensors: &mut SensorList) -> Self {
        let count = package.cores.iter().map(Vec::len).sum();
        let mut threads = vec![None; count];
        for (i, core) in package.cores.iter().enumerate() {
            for (j, thread) in core.iter().enumerate() {
                let Some(place) = threads.get_mut(thread.number) else { continue };
                let suffix = if core.len() > 1 { format!(" Thread #{}", j + 1) } else { String::new() };
                let name = package.core_name(i) + &suffix;
                let key = sensors.add(&name, thread.number + 2, Kind::Load);
                sensors.show(key);
                *place = Some(key);
            }
        }
        let total_and_max = (package.cores.len() > 1).then(|| {
            let total = sensors.add("CPU Total", 0, Kind::Load);
            let max = sensors.add("CPU Core Max", 1, Kind::Load);
            sensors.show(total);
            sensors.show(max);
            (total, max)
        });
        Self { threads, total_and_max }
    }

    fn set(&self, loads: &Loads, sensors: &mut SensorList) {
        let (total, threads) = loads.percent(self.threads.len());
        let mut max = 0f32;
        for (key, load) in self.threads.iter().zip(threads) {
            if let Some(key) = key {
                sensors.set(*key, load);
                max = max.max(load);
            }
        }
        if let Some((total_key, max_key)) = self.total_and_max {
            sensors.set(total_key, total);
            sensors.set(max_key, max);
        }
    }
}

/// How fast the CPU's time stamp counter runs. The bus clock is calculated from it.
struct TimeStampCounter {
    megahertz: f64,
    invariant: bool,
    last: Option<(Instant, u64)>,
}

impl TimeStampCounter {
    fn new(thread: &Thread) -> Self {
        let _pinned = thread.pin();
        let megahertz = if thread.info.has_tsc { Self::estimate() } else { 0.0 };
        Self { megahertz, invariant: thread.info.has_tsc && thread.info.invariant_tsc, last: None }
    }

    fn update(&mut self, thread: &Thread) {
        if !self.invariant {
            return;
        }
        let pinned = thread.pin();
        let Some((at, count)) = Self::now() else { return };
        drop(pinned);
        if let Some((last_at, last_count)) = self.last {
            let seconds = (at - last_at).as_secs_f64();
            if seconds > 0.5 && seconds < 2.0 {
                self.megahertz = count.wrapping_sub(last_count) as f64 / (1e6 * seconds);
            }
        }
        self.last = Some((at, count));
    }

    /// None when something came between reading the clock and the counter.
    fn now() -> Option<(Instant, u64)> {
        let before = Instant::now();
        // SAFETY: every x86-64 processor has this instruction.
        let count = unsafe { _rdtsc() };
        let after = Instant::now();
        (after - before < Duration::from_micros(100)).then_some((after, count))
    }

    /// Good enough until the first two readings a second apart.
    fn estimate() -> f64 {
        for _ in 0..5 {
            let Some((start, first)) = Self::now() else { continue };
            while start.elapsed() < Duration::from_millis(25) {
                std::hint::spin_loop();
            }
            let Some((end, last)) = Self::now() else { continue };
            return last.wrapping_sub(first) as f64 / (1e6 * (end - start).as_secs_f64());
        }
        0.0
    }
}
