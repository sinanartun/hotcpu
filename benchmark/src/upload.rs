use crate::result::BenchmarkResult;

#[derive(Debug, Clone)]
pub enum UploadOutcome {
    Success { status: u16, #[allow(dead_code)] body: String },
    Skipped { reason: String },
    Failed { message: String },
}

/// POST the benchmark result JSON to the remote leaderboard.
/// When `upload_url` is empty, returns `Skipped` so the UI can explain that
/// the remote site is not configured yet.
pub fn upload_result(upload_url: &str, result: &BenchmarkResult) -> UploadOutcome {
    let url = upload_url.trim();
    if url.is_empty() {
        return UploadOutcome::Skipped {
            reason: "Upload URL is not configured yet. It will be provided in a future HotCPU update."
                .into(),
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
                message: format!("HTTP client error: {e}"),
            }
        }
    };

    let body = match result.to_pretty_json() {
        Ok(j) => j,
        Err(e) => {
            return UploadOutcome::Failed {
                message: format!("JSON error: {e}"),
            }
        }
    };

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
                    message: "First upload from this PC — please enter a Leaderboard Name above."
                        .into(),
                }
            } else {
                UploadOutcome::Failed {
                    message: format!("Server returned HTTP {status}: {text}"),
                }
            }
        }
        Err(e) => UploadOutcome::Failed {
            message: format!("Upload failed: {e}"),
        },
    }
}
