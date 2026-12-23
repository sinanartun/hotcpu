use crate::hardware::Hardware;
use crate::result::BenchmarkResult;
use crate::i18n::{t, tf};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum UploadOutcome {
    Success { status: u16, #[allow(dead_code)] body: String },
    Skipped { reason: String },
    Failed { message: String },
}

/// Exactly what is sent to the leaderboard. Keep this in step with the list in
/// `website/privacy.html`. Without `hardware` the server also clears earlier details.
fn upload_body(result: &BenchmarkResult, thermals: Option<&Value>, hardware: Option<&Hardware>) -> Value {
    let peak = |key: &str| thermals.and_then(|t| t.get(key)).cloned().unwrap_or(Value::Null);
    json!({
        "machineId": result.machine_id_hash,
        "displayName": result.display_name,
        "score": result.score,
        "scoreUnit": result.score_unit,
        "baselineDevice": result.baseline_device,
        "cpuName": result.cpu_name,
        "cpuVendor": result.cpu_vendor,
        "physicalCores": result.physical_cores,
        "logicalProcessors": result.logical_processors,
        "totalMemoryMb": result.total_memory_mb,
        "durationSecs": result.duration_secs,
        "samples": result.samples,
        "peakTempC": peak("peakTempC"),
        "peakPowerW": peak("peakPowerW"),
        "appVersion": result.app_version,
        "benchmarkKind": result.benchmark_kind,
        "hardware": hardware.map(Hardware::to_json),
    })
}

/// Reads the peaks HotCPU measured during this run. HotCPU writes them about half a second after
/// the race, so an upload right after it waits up to `max_wait`.
fn read_thermals(path: &Path, result: &BenchmarkResult, max_wait: Duration) -> Option<Value> {
    let start = Instant::now();
    loop {
        let found = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .filter(|v| v["finishedAtUtc"] == result.finished_at_utc.as_str());
        if found.is_some() || start.elapsed() >= max_wait {
            return found;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// POST the benchmark result to the remote leaderboard.
/// When `upload_url` is empty, returns `Skipped` so the UI can explain that
/// the remote site is not configured yet.
pub fn upload_result(
    upload_url: &str,
    result: &BenchmarkResult,
    thermals_path: Option<&Path>,
    hardware: Option<&Hardware>,
) -> UploadOutcome {
    let url = upload_url.trim();
    if url.is_empty() {
        return UploadOutcome::Skipped {
            reason: t("BenchWin_NotConfigured").into(),
        };
    }

    let client = match reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent(format!("HotCPU-Benchmark/{}", result.app_version))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return UploadOutcome::Failed {
                message: tf("Bench_UploadFailed", &[&e.to_string()]),
            }
        }
    };

    let thermals = thermals_path.and_then(|p| read_thermals(p, result, Duration::from_secs(3)));
    let body = upload_body(result, thermals.as_ref(), hardware).to_string();

    match client
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body)
        .send()
    {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let text = resp.text().unwrap_or_default();
            if (200..300).contains(&status) {
                UploadOutcome::Success {
                    status,
                    body: text,
                }
            } else if status == 428 {
                UploadOutcome::Failed {
                    message: t("BenchWin_FirstUpload").into(),
                }
            } else {
                UploadOutcome::Failed {
                    message: tf("BenchWin_ServerError", &[&status.to_string(), &text]),
                }
            }
        }
        Err(e) => UploadOutcome::Failed {
            message: tf("Bench_UploadFailed", &[&e.to_string()]),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result() -> BenchmarkResult {
        BenchmarkResult::from_run(
            Duration::from_secs(30),
            1,
            10,
            Some("tester".into()),
            "1.0",
            crate::result::utc_now_rfc3339(),
        )
    }

    #[test]
    fn upload_carries_the_peaks_of_the_same_run_only() {
        let res = result();
        let path = std::env::temp_dir().join(format!("hotcpu-thermals-{}.json", std::process::id()));
        let write = |finished: &str| {
            let text = json!({"finishedAtUtc": finished, "peakTempC": 81.5, "peakPowerW": null});
            std::fs::write(&path, text.to_string()).unwrap();
        };

        write(&res.finished_at_utc);
        let body = upload_body(&res, read_thermals(&path, &res, Duration::ZERO).as_ref(), None);
        assert_eq!(body["peakTempC"], 81.5);
        assert!(body["peakPowerW"].is_null());

        write("2020-01-01T00:00:00Z");
        let body = upload_body(&res, read_thermals(&path, &res, Duration::ZERO).as_ref(), None);
        assert!(body["peakTempC"].is_null());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn upload_leaves_out_the_windows_version() {
        let body = upload_body(&result(), None, None);
        for key in ["osName", "osVersion", "arch", "cpuFrequencyMhz"] {
            assert!(body.get(key).is_none(), "{key} must not be uploaded");
        }
        assert_eq!(body["displayName"], "tester");
    }

    #[test]
    fn upload_carries_only_the_known_hardware_details() {
        let file = json!({"motherboard": "ASRock X870E Taichi", "keyboard": " ", "mouse": 5, "serial": "SECRET"});
        let hardware = Hardware::parse(&file).unwrap();
        let body = upload_body(&result(), None, Some(&hardware));
        assert_eq!(body["hardware"], json!({"motherboard": "ASRock X870E Taichi"}));
        assert!(upload_body(&result(), None, None)["hardware"].is_null());
        assert!(Hardware::parse(&json!({"serial": "SECRET"})).is_none());
    }
}
