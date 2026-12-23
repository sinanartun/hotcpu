use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use sysinfo::{MemoryRefreshKind, RefreshKind, System};

/// Schema version for remote leaderboard compatibility.
pub const SCHEMA_VERSION: u32 = 4;

/// Unified 4-stage CPU benchmark suite (Ray-Trace + Single-Core + AI Matrix + Integer/Cache).
pub const BENCHMARK_KIND: &str = "cpu-unified-v4";
pub const BENCHMARK_DURATION_SECS: u64 = crate::workloads::TOTAL_SUITE_SECS;
pub const IMAGE_WIDTH: u32 = 800;
pub const IMAGE_HEIGHT: u32 = 600;
pub const SAMPLES_PER_PIXEL: i32 = 10;

/// Sub-scores for each stage of the unified benchmark suite (all in kApollo).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubScores {
    pub raytrace: f64,
    pub single_core: f64,
    pub ai_matrix: f64,
    pub integer_cache: f64,
}

/// Human label for the baseline device (1969 NASA Apollo Guidance Computer, public domain).
pub const BASELINE_DEVICE: &str = "Apollo Moon Computer";

/// Ray samples equivalent to 1,000 Apollo Moon Computers (1969 AGC) working
/// together for [`BENCHMARK_DURATION_SECS`] seconds of this workload.
///
/// **Score definition:** `1.0` = `1,000` Apollo Moon Computers (`1k Apollo`).
/// Example: score `316.2` means "about 316.2k (316,200) Apollo Moon Computers".
pub const APOLLO_KILO_SAMPLES_15S: u64 = 2_500_000;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_scores: Option<SubScores>,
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
        Self::from_suite_run(
            duration,
            pixels_rendered,
            samples_rendered,
            None,
            display_name,
            app_version,
            started_at_utc,
        )
    }

    pub fn from_suite_run(
        duration: Duration,
        pixels_rendered: u64,
        samples_rendered: u64,
        sub_scores: Option<SubScores>,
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
        let score = match &sub_scores {
            Some(sub) => compute_unified_score(sub),
            None => compute_score(samples_rendered),
        };

        let finished_at_utc = utc_now_rfc3339();
        let machine_id_hash = machine_id_hash();

        Self {
            schema_version: SCHEMA_VERSION,
            benchmark_kind: BENCHMARK_KIND.to_string(),
            app_version: app_version.to_string(),
            score,
            score_unit: "kApollo".into(),
            baseline_device: BASELINE_DEVICE.into(),
            baseline_samples: APOLLO_KILO_SAMPLES_15S,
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
            sub_scores,
        }
    }

    /// e.g. `316.2k × Apollo Moon Computers`
    pub fn score_label(&self) -> String {
        format_apollo_score(self.score)
    }

    /// Plain-language sentence for the results screen.
    pub fn power_summary(&self) -> String {
        format_power_summary(self.score)
    }

    /// Short tier badge, e.g. "High-end desktop".
    pub fn power_tier(&self) -> &'static str {
        power_tier(self.score)
    }

    /// Score display with unit suffix, e.g. `316.2k`.
    pub fn score_display(&self) -> String {
        format!("{}k", format_score_number(self.score))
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

/// Weighted geometric mean across all 4 benchmark stages (SPEC / Geekbench style)
/// so no single workload can artificially dominate the unified score.
pub fn compute_unified_score(sub: &SubScores) -> f64 {
    let r = sub.raytrace.max(0.01);
    let s = sub.single_core.max(0.01);
    let a = sub.ai_matrix.max(0.01);
    let i = sub.integer_cache.max(0.01);
    let geom = r.powf(0.35) * s.powf(0.25) * a.powf(0.20) * i.powf(0.20);
    (geom * 100.0).round() / 100.0
}

pub fn round_score(raw: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 0.0;
    }
    (raw * 100.0).round() / 100.0
}

/// Relative Apollo Power: `samples / APOLLO_KILO_SAMPLES_15S`.
/// `1.0` = 1,000 Apollo Moon Computers (1969 AGC). Rounded to 2 decimal places.
pub fn compute_score(samples_rendered: u64) -> f64 {
    if samples_rendered == 0 || APOLLO_KILO_SAMPLES_15S == 0 {
        return 0.0;
    }
    let raw = samples_rendered as f64 / APOLLO_KILO_SAMPLES_15S as f64;
    (raw * 100.0).round() / 100.0
}

pub fn format_score_number(score: f64) -> String {
    if score <= 0.0 {
        return "0".into();
    }
    if (score - score.round()).abs() < 0.001 {
        format!("{:.0}", score)
    } else if (score * 10.0 - (score * 10.0).round()).abs() < 0.001 {
        format!("{:.1}", score)
    } else {
        format!("{:.2}", score)
    }
}

pub fn format_apollo_score(score: f64) -> String {
    format!("{}k × {BASELINE_DEVICE}s", format_score_number(score))
}

/// Everyday language: what the number means for a non-technical user.
pub fn format_power_summary(score: f64) -> String {
    let n = format_score_number(score);
    if score <= 0.0 {
        return "No measurable work was completed in this run.".into();
    }
    format!(
        "Your computer has the power of about {n}k {BASELINE_DEVICE}s (1969 Apollo Guidance Computers) working together."
    )
}

pub fn power_tier(score: f64) -> &'static str {
    if score < 1.5 {
        "Compact device"
    } else if score < 8.0 {
        "Everyday laptop"
    } else if score < 25.0 {
        "Mainstream desktop"
    } else if score < 60.0 {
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

fn saved_name_path() -> Option<PathBuf> {
    dirs_next_local_data().map(|d| d.join("HotCPU").join("benchmark-username"))
}

/// Username of the last successful upload, if any.
pub fn load_saved_name() -> Option<String> {
    let name = fs::read_to_string(saved_name_path()?).ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Remembers the username for the next run. Best effort: failing only means retyping it.
pub fn save_name(name: &str) {
    if let Some(path) = saved_name_path() {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(path, name);
    }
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
    fn one_kilo_apollo_equals_score_one() {
        assert!((compute_score(APOLLO_KILO_SAMPLES_15S) - 1.0).abs() < 0.001);
    }

    #[test]
    fn score_scales_linearly_with_work() {
        let half = compute_score(APOLLO_KILO_SAMPLES_15S / 2);
        let double = compute_score(APOLLO_KILO_SAMPLES_15S * 2);
        assert!((half - 0.5).abs() < 0.02);
        assert!((double - 2.0).abs() < 0.02);
    }

    #[test]
    fn high_end_desktop_is_many_apollos() {
        let score = compute_score(191_000_000);
        assert!(score > 50.0 && score < 120.0, "score was {score}");
    }

    #[test]
    fn label_is_human_readable() {
        assert_eq!(format_apollo_score(1.0), "1k × Apollo Moon Computers");
        assert_eq!(format_apollo_score(12.5), "12.5k × Apollo Moon Computers");
        assert_eq!(format_apollo_score(76.54), "76.54k × Apollo Moon Computers");
    }

    #[test]
    fn power_summary_mentions_apollo() {
        let s = format_power_summary(42.0);
        assert!(s.contains("42k"));
        assert!(s.to_lowercase().contains("apollo"));
    }
}
