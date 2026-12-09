//! Legacy ranking stub kept for module stability.
//! Leaderboard submission is handled by `upload` + `result::BenchmarkResult`.

use serde::{Deserialize, Serialize};

#[allow(dead_code)]
#[derive(Serialize, Deserialize)]
pub struct Ranking {
    pub name: String,
    pub score: f64,
}
