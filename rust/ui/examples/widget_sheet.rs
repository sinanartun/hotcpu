//! All widgets in all styles, with the same values and places as rust/compare/WidgetSheet.cs.
//! Usage: widget_sheet <file.png> <theme> <language> <percent> [DPI]
//! Without arguments: how large texts are.

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    sheet::save()
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod sheet {
    use std::time::{Duration, Instant};

    use hotcpu_core::disks::{Disk, Sample as DiskSample};
    use hotcpu_core::metrics::{Memory, Session, Traffic};
    use hotcpu_core::power::{Sample, Snapshot};
    use hotcpu_core::temperature::Unit;
    use hotcpu_core::texts::Texts;
    use hotcpu_core::theme::{Color, Theme};
    use hotcpu_core::widgets::{DeviceMetrics, Slot, Style};
    use hotcpu_ui::canvas::Font;
    use hotcpu_ui::picture::Picture;
    use hotcpu_ui::widgets::{self, Content, Device, Look, MenuButton};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    const GAP: f32 = 16.0;

    fn wave(count: usize, middle: f32, height: f32, speed: f32) -> Vec<f32> {
        (0..count).map(|i| middle + height * (i as f32 * speed).sin()).collect()
    }

    /// In the order of `HotCPU.RustCompare fonts`.
    fn measure_fonts() -> windows::core::Result<()> {
        let picture = Picture::new(10, 10)?;
        for font in [Font::regular, Font::light, Font::semibold, Font::bold, Font::mono, Font::mono_bold] {
            for text in ["1", "118.4 W", "AMD Ryzen 9 9950X3D", "Kullanılabilir"] {
                let (width, height) = picture.canvas.measure(text, font(12.0));
                println!("{text}: {width:.2} x {height:.2}");
            }
        }
        Ok(())
    }

    pub fn save() -> windows::core::Result<()> {
        // SAFETY: nothing else has started COM on this thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        let args: Vec<String> = std::env::args().collect();
        if args.len() < 2 {
            return measure_fonts();
        }
        let [_, file, theme, language, percent, rest @ ..] = &args[..] else {
            panic!("widget_sheet <file.png> <theme> <language> <percent> [DPI]");
        };
        let scale = percent.parse::<f32>().expect("a number") / 100.0;
        let dpi_scale = rest.first().map_or(1.0, |dpi| dpi.parse::<f32>().expect("a number") / 96.0);

        let cpu = DeviceMetrics {
            model: "AMD Ryzen 9 9950X3D 16-Core Processor".into(),
            celsius: Some(68.4),
            load: Some(38.6),
            megahertz: Some(5420.0),
            watts: Some(118.4),
            load_identifier: None,
        };
        let gpu = DeviceMetrics {
            model: "NVIDIA GeForce RTX 5080".into(),
            celsius: Some(72.4),
            load: Some(91.2),
            megahertz: Some(810.0),
            watts: Some(312.7),
            load_identifier: None,
        };
        let device = |slot, metrics, history| {
            let bars = (None, None);
            let (bar_celsius, bar_load) = bars;
            let (max_megahertz, max_watts) = if slot == Slot::Gpu { (2700.0, 360.0) } else { (5500.0, 125.0 * 1.4) };
            Content::Device(Device {
                slot,
                metrics: Some(metrics),
                history,
                bar_celsius,
                bar_load,
                max_megahertz,
                max_watts,
                power_percent: None,
            })
        };
        let (cpu_watts, gpu_watts) = (f64::from(cpu.watts.unwrap()), f64::from(gpu.watts.unwrap()));
        let wall = (cpu_watts + gpu_watts + 41.0) / 0.9 + 32.0;
        let duration = Duration::from_secs(3600 + 23 * 60 + 45);
        let average_watts = 251.3;
        let kwh = average_watts * duration.as_secs_f64() / 3_600_000.0;
        let rate = 0.35;
        let snapshot = Snapshot {
            now: Sample {
                wall,
                cpu: cpu_watts,
                gpu: gpu_watts,
                overhead: 41.0,
                monitors: 32.0,
                is_estimated: true,
                ..Sample::default()
            },
            peak_watts: 582.6,
            average_watts,
            kwh,
            cost: kwh * rate,
            hourly_cost: wall * rate / 1000.0,
            daily_cost: average_watts * 24.0 * rate / 1000.0,
            duration,
            psu_efficiency_percent: 90,
            currency: "₺".into(),
            rate_per_kwh: rate,
            history: wave(40, 260.0, 90.0, 0.35),
        };
        let memory = Memory { used_gb: 45.3, available_gb: 18.4, total_gb: 63.7, percent: 71.1 };
        let session = Session {
            now: Traffic { adapter: "Intel(R) Wi-Fi 7 BE200 320MHz".into(), download: 8_450_000.0, upload: 912_000.0 },
            peak_download: 12_300_000.0,
            downloaded_bytes: 4.2e9,
            uploaded_bytes: 3.1e8,
            download_history: wave(40, 6e6, 5e6, 0.4),
            upload_history: wave(40, 2e6, 1.5e6, 0.7),
        };
        let disk = Disk {
            sample: DiskSample {
                name: "Samsung SSD 990 PRO 2TB".into(),
                volumes: "C: D:".into(),
                celsius: Some(47.0),
                used_bytes: 1_273_000_000_000,
                total_bytes: 2_000_398_934_016,
                ..Default::default()
            },
            read_speed: 184e6,
            write_speed: 52e6,
            peak_speed: 900e6,
            read_history: wave(40, 2e8, 1.5e8, 0.5),
            write_history: wave(40, 9e7, 6e7, 0.8),
        };
        let histories = [wave(60, 45.0, 30.0, 0.45), wave(40, 70.0, 28.0, 0.3), wave(40, 55.0, 20.0, 0.45)];
        let contents = [
            device(Slot::Cpu, &cpu, &histories[0]),
            device(Slot::Gpu, &gpu, &histories[1]),
            Content::Cost { snapshot: &snapshot, bar_watts: wall as f32 },
            Content::Memory { memory: &memory, history: &histories[2], bar_percent: 71.1 },
            Content::Network(&session),
            Content::Disk(Some(&disk)),
        ];

        let gap = (GAP * scale).floor();
        let width = (408.0 * scale).floor() + gap;
        let size = |style: Style, slot| style.base_size(slot).scaled(scale);
        let row =
            |style: &Style| Slot::ALL.iter().map(|slot| size(*style, *slot).height).max().unwrap_or(0) as f32 + gap;
        let height: f32 = Style::ALL.iter().map(row).sum();
        let picture = Picture::new((width * 6.0 + gap) as u32, (height + gap) as u32)?;
        let (theme, texts) = (Theme::find(theme, false), Texts::new(language));

        let start = Instant::now();
        picture.canvas.paint(|c| {
            c.move_to(0.0, 0.0, 1.0, 1.0);
            c.clear(Color::rgb(96, 104, 116));
            let mut y = gap;
            for style in Style::ALL {
                let look = Look { style: *style, theme, texts: &texts, unit: Unit::Celsius };
                for (i, content) in contents.iter().enumerate() {
                    c.move_to(gap + i as f32 * width, y, dpi_scale, scale / dpi_scale);
                    widgets::draw(c, &look, content, MenuButton::Normal);
                }
                y += row(style);
            }
        })?;
        println!("{:.2} ms per widget", start.elapsed().as_secs_f64() * 1000.0 / 90.0);
        picture.save_png(file.as_ref())
    }
}
