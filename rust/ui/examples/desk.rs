//! The desktop widgets as real windows, with made-up values and settings of their own.
//! Usage: desk [settings.json] [language] [seconds]
//! Changed settings go back to the file. The program ends after the seconds, or with Ctrl+C.

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    live::run()
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod live {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use hotcpu_core::disks::{Disk, Sample as DiskSample};
    use hotcpu_core::metrics::{Memory, Session, Traffic};
    use hotcpu_core::power::{Sample, Snapshot};
    use hotcpu_core::settings::Settings;
    use hotcpu_core::texts::Texts;
    use hotcpu_core::widgets::{DeviceMetrics, Slot};
    use hotcpu_ui::desk::{Desk, DeviceValues, Event, Values};
    use hotcpu_ui::painter::Painter;
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    use windows::Win32::UI::WindowsAndMessaging::*;

    fn wave(step: u32, middle: f32, height: f32, speed: f32) -> Vec<f32> {
        (step..step + 40).map(|i| middle + height * (i as f32 * speed).sin()).collect()
    }

    fn values(step: u32) -> Values {
        let device = |model: &str, load_history: Vec<f32>| {
            let load = load_history[39];
            let metrics = DeviceMetrics {
                model: model.into(),
                celsius: Some(40.0 + load / 2.0),
                load: Some(load),
                megahertz: Some(3000.0 + load * 20.0),
                watts: Some(30.0 + load * 1.5),
                load_identifier: None,
            };
            DeviceValues { metrics: Some(metrics), load_history }
        };
        let power = wave(step, 260.0, 90.0, 0.35);
        let wall = f64::from(power[39]);
        let memory = wave(step, 55.0, 20.0, 0.45);
        let used = 0.637 * f64::from(memory[39]);
        let (download, upload) = (wave(step, 6e6, 5e6, 0.4), wave(step, 2e6, 1.5e6, 0.7));
        let (reads, writes) = (wave(step, 2e8, 1.5e8, 0.5), wave(step, 9e7, 6e7, 0.8));
        let disk = |id: &str, name: &str, volumes: &str| Disk {
            sample: DiskSample {
                id: id.into(),
                name: name.into(),
                volumes: volumes.into(),
                celsius: Some(47.0),
                used_bytes: 1_273_000_000_000,
                total_bytes: 2_000_398_934_016,
                ..Default::default()
            },
            read_speed: reads[39].into(),
            write_speed: writes[39].into(),
            peak_speed: 900e6,
            read_history: reads.clone(),
            write_history: writes.clone(),
        };
        Values {
            cpu: device("AMD Ryzen 9 9950X3D 16-Core Processor", wave(step, 45.0, 30.0, 0.45)),
            gpu: device("NVIDIA GeForce RTX 5080", wave(step, 70.0, 28.0, 0.3)),
            gpu_scale: hotcpu_core::widgets::GpuScale { peak_mhz: 5000.0, peak_watts: 180.0, board_percent: None },
            needs_driver: false,
            power: Snapshot {
                now: Sample {
                    wall,
                    cpu: 118.4,
                    gpu: 96.2,
                    overhead: 41.0,
                    monitors: 32.0,
                    is_estimated: true,
                    ..Sample::default()
                },
                peak_watts: 412.6,
                average_watts: 251.3,
                kwh: 1.2345,
                cost: 0.4321,
                hourly_cost: 0.1006,
                daily_cost: 2.1109,
                duration: Duration::from_secs(5025 + u64::from(step)),
                psu_efficiency_percent: 90,
                currency: "₺".into(),
                rate_per_kwh: 0.35,
                history: power,
            },
            power_devices: "AMD Ryzen 9 9950X3D 16-Core Processor\nNVIDIA GeForce RTX 5080".into(),
            memory: Memory { used_gb: used, available_gb: 63.7 - used, total_gb: 63.7, percent: f64::from(memory[39]) },
            memory_history: memory,
            session: Session {
                now: Traffic {
                    adapter: "Intel(R) Wi-Fi 7 BE200 320MHz".into(),
                    download: download[39].into(),
                    upload: upload[39].into(),
                },
                peak_download: 12_300_000.0,
                downloaded_bytes: 4.2e9,
                uploaded_bytes: 3.1e8,
                download_history: download,
                upload_history: upload,
            },
            disks: vec![disk("1", "Samsung SSD 990 PRO 2TB", "C: D:"), disk("2", "WDC WD40EFPX & Söhne", "E:")],
        }
    }

    pub fn run() -> windows::core::Result<()> {
        // SAFETY: before the first window.
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let mut args = std::env::args().skip(1);
        let file = args.next().map(PathBuf::from);
        let texts = Rc::new(Texts::new(&args.next().unwrap_or("en-US".into())));
        let seconds: Option<u64> = args.next().map(|s| s.parse().expect("a number"));

        let mut settings = match &file {
            Some(file) if file.exists() => Settings::load(file, "US"),
            _ => Settings::for_first_start("US"),
        };
        if file.as_ref().is_none_or(|file| !file.exists()) {
            Slot::ALL.iter().for_each(|slot| settings.set_shown(*slot, true));
        }
        let settings = Rc::new(RefCell::new(settings));
        let to_save = Rc::clone(&settings);
        let on_event = move |event| {
            println!("{event:?}");
            if let (Event::Save, Some(file)) = (event, &file) {
                to_save.borrow_mut().save(file);
            }
        };
        let desk = Desk::new(settings, texts, Rc::new(Painter::default()), values(0), on_event)?;

        let step = Cell::new(0);
        let start = Instant::now();
        // SAFETY: an ordinary message loop with a timer that belongs to no window.
        unsafe {
            let timer = SetTimer(None, 0, 1000, None);
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if message.message == WM_TIMER && message.hwnd.is_invalid() && message.wParam.0 == timer {
                    step.set(step.get() + 1);
                    desk.update(|all| *all = values(step.get()));
                    if seconds.is_some_and(|seconds| start.elapsed().as_secs() >= seconds) {
                        break;
                    }
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        Ok(())
    }
}
