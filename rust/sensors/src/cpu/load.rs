// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/CpuLoad.cs).

//! How busy each logical processor was since the last reading.

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessorPerformanceInformation};
use windows::Win32::System::Threading::GetActiveProcessorGroupCount;
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION;

use super::{Package, Pinned};

/// In units of 100 ns.
#[derive(Debug, Clone, Copy)]
struct Times {
    idle: i64,
    total: i64,
}

pub struct Loads {
    processors: Vec<(u16, usize)>,
    last: Vec<Times>,
    /// 0 to 1.
    idle: Vec<f64>,
}

impl Loads {
    pub(super) fn new(package: &Package) -> Option<Self> {
        let mut processors: Vec<_> = package.cores.iter().flatten().map(|t| (t.group, t.number)).collect();
        processors.sort_unstable();
        let last = package_times(&processors, times)?;
        Some(Self { processors, idle: vec![1.0; last.len()], last })
    }

    pub fn update(&mut self) {
        if let Some(now) = package_times(&self.processors, times)
            && let Some(idle) = idle_shares(&self.last, &now)
        {
            self.idle = idle;
            self.last = now;
        }
    }

    /// The load of this package and each of its logical processors.
    pub fn percent(&self) -> (f32, impl Iterator<Item = f32>) {
        let load = |idle: f64| ((1.0 - idle) * 10_000.0).round() as f32 / 100.0;
        let average = self.idle.iter().sum::<f64>() / self.idle.len().max(1) as f64;
        (load(average), self.idle.iter().map(move |&idle| load(idle)))
    }
}

/// None when too little time went by to say anything.
fn idle_shares(last: &[Times], now: &[Times]) -> Option<Vec<f64>> {
    const TEN_MILLISECONDS: i64 = 100_000;
    last.iter()
        .zip(now)
        .map(|(last, now)| {
            let total = now.total - last.total;
            (total >= TEN_MILLISECONDS).then(|| ((now.idle - last.idle) as f64 / total as f64).clamp(0.0, 1.0))
        })
        .collect()
}

/// A socket may start in the middle of a group, or span several groups.
fn package_times(processors: &[(u16, usize)], read: impl Fn(u16, usize) -> Option<Vec<Times>>) -> Option<Vec<Times>> {
    let mut result = Vec::with_capacity(processors.len());
    for group in processors.chunk_by(|a, b| a.0 == b.0) {
        let all = read(group[0].0, group[0].1)?;
        for &(_, number) in group {
            result.push(*all.get(number)?);
        }
    }
    Some(result)
}

fn times(group: u16, number: usize) -> Option<Vec<Times>> {
    // SAFETY: the count takes no arguments. Pinned restores our affinity on return.
    let _pin = if unsafe { GetActiveProcessorGroupCount() } > 1 { Some(Pinned::to(group, number)?) } else { None };
    let mut all = [SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION::default(); 64];
    let mut returned = 0;
    // SAFETY: the size passed is the size of the buffer. A group has at most 64 processors.
    let result = unsafe {
        NtQuerySystemInformation(
            SystemProcessorPerformanceInformation,
            all.as_mut_ptr().cast(),
            size_of_val(&all) as u32,
            &mut returned,
        )
    };
    let count = returned as usize / size_of_val(&all[0]);
    result.is_ok().then(|| {
        // The kernel's time includes the idle time.
        let times =
            |p: &SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION| Times { idle: p.IdleTime, total: p.KernelTime + p.UserTime };
        all.iter().take(count).map(times).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_is_the_time_not_spent_idle() {
        let last = [Times { idle: 0, total: 0 }, Times { idle: 500, total: 1000 }];
        let now = [Times { idle: 750_000, total: 1_000_000 }, Times { idle: 500, total: 1_001_000 }];
        let loads =
            Loads { processors: vec![(0, 0), (0, 1)], last: now.into(), idle: idle_shares(&last, &now).unwrap() };
        let (total, threads) = loads.percent();
        assert_eq!(total, 62.5);
        assert_eq!(threads.collect::<Vec<_>>(), [25.0, 100.0]);

        assert!(idle_shares(&now, &now).is_none());
    }

    #[test]
    fn a_package_uses_only_its_own_threads_in_each_group() {
        let read = |group, _| Some((0..4).map(|i| Times { idle: i64::from(group) * 10 + i, total: 100 }).collect());
        let rows = package_times(&[(0, 2), (0, 3), (1, 0), (1, 2)], read).unwrap();
        assert_eq!(rows.iter().map(|t| t.idle).collect::<Vec<_>>(), [2, 3, 10, 12]);
        assert!(package_times(&[(0, 4)], read).is_none());
    }
}
