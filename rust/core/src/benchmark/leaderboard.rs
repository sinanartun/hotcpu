//! Publishing a score at https://hotcpu.github.rocks.

use serde::{Deserialize, Serialize};

use super::hardware::Hardware;
use super::{BASELINE, Run, SubScores};
use crate::log::Problem;

pub const SITE: &str = "hotcpu.github.rocks";
pub const PAGE: &str = "https://hotcpu.github.rocks/leaderboard";
pub const UPLOAD: &str = "https://hotcpu.github.rocks/api/benchmarks";
#[cfg(windows)]
const MACHINES: &str = "https://hotcpu.github.rocks/api/machines/";

/// What the leaderboard knows about this computer.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Machine {
    ok: bool,
    pub registered: bool,
    pub display_name: Option<String>,
}

/// The place of a published score.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Place {
    ok: bool,
    /// The computer was there before.
    pub updated: bool,
    pub display_name: Option<String>,
    pub best_score: f64,
    pub rank: i32,
    error: Option<String>,
}

/// Everything that is sent.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Upload<'a> {
    machine_id: &'a str,
    display_name: Option<&'a str>,
    score: f64,
    score_unit: &'a str,
    baseline_device: &'a str,
    cpu_name: &'a str,
    cpu_vendor: &'a str,
    physical_cores: i32,
    logical_processors: i32,
    total_memory_mb: i64,
    duration_secs: f64,
    samples: i64,
    peak_temp_c: Option<f64>,
    peak_power_w: Option<f64>,
    app_version: &'a str,
    benchmark_kind: &'a str,
    sub_scores: Option<&'a SubScores>,
    /// Without it the server also forgets details from an earlier upload.
    hardware: Option<&'a Hardware>,
}

impl<'a> Upload<'a> {
    fn new(run: &'a Run, machine_id: &'a str, name: &'a str, hardware: Option<&'a Hardware>) -> Self {
        let (score, name) = (&run.result, name.trim());
        let peak = |value: fn(&super::Thermals) -> f64| run.thermals.as_ref().map(value).filter(|&value| value > 0.0);
        Self {
            machine_id,
            display_name: (!name.is_empty()).then_some(name),
            score: score.score,
            score_unit: &score.score_unit,
            baseline_device: BASELINE,
            cpu_name: &score.cpu_name,
            cpu_vendor: &score.cpu_vendor,
            physical_cores: score.physical_cores,
            logical_processors: score.logical_processors,
            total_memory_mb: score.total_memory_mb,
            duration_secs: score.duration_secs,
            samples: score.samples,
            peak_temp_c: peak(|thermals| thermals.peak_cpu_temp_c),
            peak_power_w: peak(|thermals| thermals.peak_cpu_power_w),
            app_version: &score.app_version,
            benchmark_kind: &score.benchmark_kind,
            sub_scores: score.sub_scores.as_ref(),
            hardware,
        }
    }
}

/// What the answer of the server to an upload means.
fn place(status: u32, body: &[u8]) -> Result<Place, Problem> {
    let place: Place = serde_json::from_slice(body).map_err(|_| Problem::new("HTTP", format!("HTTP {status}")))?;
    if place.ok && (200..300).contains(&status) {
        return Ok(place);
    }
    Err(Problem::new("HTTP", place.error.unwrap_or_else(|| format!("HTTP {status}"))))
}

/// Nothing when there is no answer.
#[cfg(windows)]
pub fn find(machine_id: &str) -> Option<Machine> {
    let ask = || {
        let answer = crate::http::get(&format!("{MACHINES}{machine_id}"))?.read_all(MAX_ANSWER)?;
        Ok::<Machine, Problem>(serde_json::from_slice(&answer)?)
    };
    match ask() {
        Ok(machine) => Some(machine).filter(|machine| machine.ok),
        Err(problem) => {
            crate::log::error("Benchmark", "Asking the leaderboard for this computer failed", &problem);
            None
        }
    }
}

#[cfg(windows)]
const MAX_ANSWER: usize = 1 << 20;

#[cfg(windows)]
pub fn publish(run: &Run, machine_id: &str, name: &str, hardware: Option<&Hardware>) -> Result<Place, Problem> {
    let send = || {
        let json = serde_json::to_string(&Upload::new(run, machine_id, name, hardware))?;
        let answer = crate::http::post_json(UPLOAD, &json)?;
        let status = answer.status;
        place(status, &answer.read_all(MAX_ANSWER)?)
    };
    send().inspect_err(|problem| crate::log::error("Benchmark", "Publishing the score failed", problem))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::benchmark::{Score, Thermals};

    #[test]
    fn the_hardware_is_sent_only_when_the_user_agrees() {
        let result = Score { score: 5.0, cpu_name: "CPU".into(), ..Score::default() };
        let run = Run { result, thermals: Some(Thermals { peak_cpu_temp_c: 81.5, ..Thermals::default() }) };
        let hardware = Hardware { motherboard: "Board".into(), disk: "Disk".into(), ..Hardware::default() };
        let sent = |hardware| serde_json::to_value(Upload::new(&run, "machine-1", " synan ", hardware)).unwrap();

        let with = sent(Some(&hardware));
        let details = json!({"motherboard": "Board", "memory": "", "disks": "Disk", "gpu": "", "monitors": "",
            "mouse": "", "keyboard": ""});
        assert_eq!((&with["hardware"], &with["displayName"], &with["score"]), (&details, &json!("synan"), &json!(5.0)));
        assert_eq!((&with["peakTempC"], &with["peakPowerW"]), (&json!(81.5), &Value::Null));
        assert_eq!((&with["totalMemoryMb"], &with["baselineDevice"]), (&json!(0), &json!("Apollo Moon Computer")));
        assert_eq!(sent(None).get("hardware"), Some(&Value::Null));
    }

    #[test]
    fn the_answer_says_the_place_or_the_reason() {
        let answer = br#"{"ok":true,"updated":true,"displayName":"synan","bestScore":189.5,"rank":3,"more":1}"#;
        let found = place(200, answer).unwrap();
        assert_eq!((found.updated, found.rank, found.best_score), (true, 3, 189.5));
        let error = |status, body: &str| place(status, body.as_bytes()).unwrap_err().message;
        assert_eq!(error(428, r#"{"ok":false,"needsDisplayName":true,"error":"Name needed"}"#), "Name needed");
        assert_eq!(error(500, r#"{"ok":true}"#), "HTTP 500");
        assert_eq!(error(502, "<html>"), "HTTP 502");
    }
}
