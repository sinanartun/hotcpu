// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from LibreHardwareMonitor 0.9.6 (Hardware/Cpu/CpuLoad.cs).

//! How busy each logical processor was since the last reading.

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessorPerformanceInformation};
use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION;

/// In units of 100 ns.
#[derive(Debug, Clone, Copy)]
struct Times {
    idle: i64,
    total: i64,
}

pub struct Loads {
    last: Vec<Times>,
    /// 0 to 1.
    idle: Vec<f64>,
}

impl Loads {
    pub fn new() -> Option<Self> {
        let last = times()?;
        Some(Self { idle: vec![1.0; last.len()], last })
    }

    pub fn update(&mut self) {
        if let Some(now) = times()
            && let Some(idle) = idle_shares(&self.last, &now)
        {
            self.idle = idle;
            self.last = now;
        }
    }

    /// The load of the first `count` processors together, and of each.
    pub fn percent(&self, count: usize) -> (f32, impl Iterator<Item = f32>) {
        let count = count.min(self.idle.len());
        let load = |idle: f64| ((1.0 - idle) * 10_000.0).round() as f32 / 100.0;
        let average = self.idle[..count].iter().sum::<f64>() / count.max(1) as f64;
        (load(average), self.idle[..count].iter().map(move |&idle| load(idle)))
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

/// Of the processors in this thread's group.
fn times() -> Option<Vec<Times>> {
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
        let loads = Loads { last: now.into(), idle: idle_shares(&last, &now).unwrap() };
        let (total, threads) = loads.percent(8);
        assert_eq!(total, 62.5);
        assert_eq!(threads.collect::<Vec<_>>(), [25.0, 100.0]);

        assert!(idle_shares(&now, &now).is_none());
    }
}
