use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sysinfo::{MemoryRefreshKind, RefreshKind, System};

/// Schema version for remote leaderboard compatibility.
pub const SCHEMA_VERSION: u32 = 3;

/// Timed multi-threaded ray-trace. Score is relative to a Raspberry Pi 5.
pub const BENCHMARK_KIND: &str = "cpu-raytrace-mt-v3";
pub const BENCHMARK_DURATION_SECS: u64 = 15;
pub const IMAGE_WIDTH: u32 = 800;
pub const IMAGE_HEIGHT: u32 = 600;
pub const SAMPLES_PER_PIXEL: i32 = 10;

/// Human label for the baseline device.
pub const BASELINE_DEVICE: &str = "Raspberry Pi 5";

/// Ray samples a Raspberry Pi 5 (4× Cortex-A76 @ ~2.4 GHz) is expected to
/// complete in [`BENCHMARK_DURATION_SECS`] seconds of this exact workload.
///
/// **Score definition:** `1.0` = one Raspberry Pi 5 of compute power.
/// Example: score `42.5` means “about 42.5× a Raspberry Pi 5”.
///
/// Calibration note: estimate from multi-core throughput of this ray-tracer
/// (FP-heavy, scales with logical CPUs). Re-measure on real Pi 5 hardware when
/// available and bump [`SCHEMA_VERSION`] if the constant changes.
pub const RASPBERRY_PI5_SAMPLES_15S: u64 = 2_500_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkResult {
    pub schema_version: u32,
    pub benchmark_kind: String,
    pub app_version: String,
    /// Relative power vs one Raspberry Pi 5 (`1.0` = one Pi 5).
    pub score: f64,
    /// Always `"RPi5"` so clients know the unit without hardcoding.
    pub score_unit: String,
    pub baseline_device: String,
    /// Samples the baseline device would complete in the timed window.
    pub baseline_samples: u64,
    pub duration_ms: u64,
    pub duration_secs: f64,
    /// Target timed window (seconds). Actual duration is also recorded.
    pub target_duration_secs: u64,
    pub pixels: u64,
    pub samples: u64,
    pub samples_per_pixel: i32,
    pub logical_processors: usize,
    pub physical_cores: usize,
    pub total_memory_mb: u64,
    pub cpu_name: String,
    pub cpu_vendor: String,
    pub cpu_frequency_mhz: u64,
    pub os_name: String,
    pub os_version: String,
    pub arch: String,
    pub display_name: Option<String>,
    /// Random per-install identifier (see `machine_id_hash`); not derived from hardware or user data.
    pub machine_id_hash: String,
    pub started_at_utc: String,
    pub finished_at_utc: String,
}

impl BenchmarkResult {
    pub fn from_run(
        duration: Duration,
        pixels_rendered: u64,
        samples_rendered: u64,
        display_name: Option<String>,
        app_version: &str,
        started_at_utc: String,
    ) -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::new()
                .with_cpu(sysinfo::CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        sys.refresh_cpu();
        sys.refresh_memory();

        let logical = sys.cpus().len().max(1);
        let physical = sys.physical_core_count().unwrap_or(logical);
        let cpu_name = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown CPU".into());
        let cpu_vendor = sys
            .cpus()
            .first()
            .map(|c| c.vendor_id().trim().to_string())
            .unwrap_or_default();
        let cpu_frequency_mhz = sys.cpus().first().map(|c| c.frequency()).unwrap_or(0);

        let duration_ms = duration.as_millis() as u64;
        let duration_secs = duration.as_secs_f64();
        let score = compute_score(samples_rendered);

        let finished_at_utc = utc_now_rfc3339();
        let machine_id_hash = machine_id_hash();

        Self {
            schema_version: SCHEMA_VERSION,
            benchmark_kind: BENCHMARK_KIND.to_string(),
            app_version: app_version.to_string(),
            score,
            score_unit: "RPi5".into(),
            baseline_device: BASELINE_DEVICE.into(),
            baseline_samples: RASPBERRY_PI5_SAMPLES_15S,
            duration_ms,
            duration_secs,
            target_duration_secs: BENCHMARK_DURATION_SECS,
            pixels: pixels_rendered,
            samples: samples_rendered,
            samples_per_pixel: SAMPLES_PER_PIXEL,
            logical_processors: logical,
            physical_cores: physical,
            total_memory_mb: sys.total_memory() / (1024 * 1024),
            cpu_name,
            cpu_vendor,
            cpu_frequency_mhz,
            os_name: System::name().unwrap_or_else(|| "Windows".into()),
            os_version: System::os_version().unwrap_or_default(),
            arch: std::env::consts::ARCH.to_string(),
            display_name: display_name.filter(|s| !s.trim().is_empty()),
            machine_id_hash,
            started_at_utc,
            finished_at_utc,
        }
    }

    /// e.g. `76.5 × Raspberry Pi 5`
    pub fn score_label(&self) -> String {
        format_raspberry_score(self.score)
    }

    /// Plain-language sentence for the results screen.
    pub fn power_summary(&self) -> String {
        format_power_summary(self.score)
    }

    /// Short tier badge, e.g. "High-end desktop".
    pub fn power_tier(&self) -> &'static str {
        power_tier(self.score)
    }

    /// Score number only, trimmed for display (76.5 not 76.50).
    pub fn score_display(&self) -> String {
        format_score_number(self.score)
    }

    pub fn to_pretty_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| format!("create dir: {e}"))?;
            }
        }
        let json = self
            .to_pretty_json()
            .map_err(|e| format!("serialize: {e}"))?;
        fs::write(path, json).map_err(|e| format!("write: {e}"))
    }
}

/// Relative Raspberry Power: `samples / Pi5_baseline_samples`.
/// `1.0` = one Raspberry Pi 5. Rounded to 2 decimal places.
pub fn compute_score(samples_rendered: u64) -> f64 {
    if samples_rendered == 0 || RASPBERRY_PI5_SAMPLES_15S == 0 {
        return 0.0;
    }
    let raw = samples_rendered as f64 / RASPBERRY_PI5_SAMPLES_15S as f64;
    // Keep two decimals for a stable, human-readable leaderboard value.
    (raw * 100.0).round() / 100.0
}

pub fn format_score_number(score: f64) -> String {
    if score <= 0.0 {
        return "0".into();
    }
    // Drop trailing zeros: 12.00 → 12, 12.50 → 12.5, 12.34 → 12.34
    if (score - score.round()).abs() < 0.001 {
        format!("{:.0}", score)
    } else if (score * 10.0 - (score * 10.0).round()).abs() < 0.001 {
        format!("{:.1}", score)
    } else {
        format!("{:.2}", score)
    }
}

pub fn format_raspberry_score(score: f64) -> String {
    format!("{} × {BASELINE_DEVICE}", format_score_number(score))
}

/// Everyday language: what the number means for a non-technical user.
pub fn format_power_summary(score: f64) -> String {
    let n = format_score_number(score);
    if score <= 0.0 {
        return "No measurable work was completed in this run.".into();
    }
    if score < 0.85 {
        format!(
            "Your computer is a bit slower than one {BASELINE_DEVICE} on this test (about {n}×)."
        )
    } else if (score - 1.0).abs() < 0.15 {
        format!("Your computer is about as powerful as one {BASELINE_DEVICE}.")
    } else if score < 2.0 {
        format!(
            "Your computer is roughly as powerful as {n} {BASELINE_DEVICE} boards working together."
        )
    } else {
        format!(
            "Your computer has the power of about {n} Raspberry Pi 5 boards working together on this test."
        )
    }
}

pub fn power_tier(score: f64) -> &'static str {
    if score < 0.5 {
        "Light device"
    } else if score < 1.5 {
        "About 1× Raspberry Pi 5"
    } else if score < 5.0 {
        "A few Pi 5s"
    } else if score < 15.0 {
        "Mini-cluster of Pi 5s"
    } else if score < 40.0 {
        "Typical desktop PC"
    } else if score < 80.0 {
        "High-end desktop"
    } else if score < 150.0 {
        "Workstation class"
    } else {
        "Extreme multi-core"
    }
}

pub fn default_results_path() -> PathBuf {
    let base = dirs_next_local_data().unwrap_or_else(|| PathBuf::from("."));
    base.join("HotCPU").join("benchmark-last-result.json")
}

fn dirs_next_local_data() -> Option<PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.is_empty() {
            return Some(PathBuf::from(local));
        }
    }
    std::env::var_os("HOME").map(PathBuf::from)
}

pub fn utc_now_rfc3339() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_utc(secs)
}

fn format_unix_utc(secs: u64) -> String {
    let z = (secs / 86400) as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let time = secs % 86400;
    let h = time / 3600;
    let min = (time % 3600) / 60;
    let s = time % 60;
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}Z")
}

/// Random per-install identifier, created once and stored next to the results
/// file. Unlike a hash of CPU name / core counts / username it reveals nothing
/// about the machine or user, and it does not change when the Rust toolchain
/// (and with it `DefaultHasher`) changes.
fn machine_id_hash() -> String {
    let path = dirs_next_local_data()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("HotCPU")
        .join("benchmark-install-id");

    if let Ok(existing) = fs::read_to_string(&path) {
        let id = existing.trim();
        if id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit()) {
            return id.to_ascii_lowercase();
        }
    }

    let id = format!("{:032x}", rand::random::<u128>());
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(&path, &id);
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_pi_equals_score_one() {
        assert!((compute_score(RASPBERRY_PI5_SAMPLES_15S) - 1.0).abs() < 0.001);
    }

    #[test]
    fn score_scales_linearly_with_work() {
        let half = compute_score(RASPBERRY_PI5_SAMPLES_15S / 2);
        let double = compute_score(RASPBERRY_PI5_SAMPLES_15S * 2);
        assert!((half - 0.5).abs() < 0.02);
        assert!((double - 2.0).abs() < 0.02);
    }

    #[test]
    fn high_end_desktop_is_many_pis() {
        // ~191M samples ≈ previous 9950X3D 15s run → ~76 × RPi5
        let score = compute_score(191_000_000);
        assert!(score > 50.0 && score < 120.0, "score was {score}");
    }

    #[test]
    fn label_is_human_readable() {
        assert_eq!(format_raspberry_score(1.0), "1 × Raspberry Pi 5");
        assert_eq!(format_raspberry_score(12.5), "12.5 × Raspberry Pi 5");
        assert_eq!(format_raspberry_score(76.54), "76.54 × Raspberry Pi 5");
    }

    #[test]
    fn power_summary_mentions_raspberry() {
        let s = format_power_summary(42.0);
        assert!(s.contains("42"));
        assert!(s.to_lowercase().contains("raspberry") || s.contains("Pi 5"));
    }
}
