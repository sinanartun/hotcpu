-- Ranked scores of the 30-second multi-core ray-trace (cpu-raytrace-mt-v5).
-- The retired 4-stage scores stay in the older "benchmarks" table.
CREATE TABLE IF NOT EXISTS benchmarks_raytrace_v5 (
  machine_id TEXT PRIMARY KEY,
  display_name TEXT NOT NULL,
  score REAL NOT NULL,
  best_score REAL NOT NULL,
  score_unit TEXT NOT NULL,
  baseline_device TEXT NOT NULL,
  cpu_name TEXT NOT NULL,
  cpu_vendor TEXT NOT NULL,
  physical_cores INTEGER NOT NULL,
  logical_processors INTEGER NOT NULL,
  total_memory_mb INTEGER NOT NULL,
  duration_secs REAL NOT NULL,
  samples INTEGER NOT NULL,
  peak_temp_c REAL,
  peak_power_w REAL,
  app_version TEXT NOT NULL,
  benchmark_kind TEXT NOT NULL,
  run_count INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  -- Best score on the day (UTC) of updated_at.
  day_best_score REAL NOT NULL DEFAULT 0,
  -- Hardware details, blank when not published (see migrations/0001_hardware_details.sql).
  motherboard TEXT NOT NULL DEFAULT '',
  memory_modules TEXT NOT NULL DEFAULT '',
  disks TEXT NOT NULL DEFAULT '',
  gpu TEXT NOT NULL DEFAULT '',
  monitors TEXT NOT NULL DEFAULT '',
  mouse TEXT NOT NULL DEFAULT '',
  keyboard TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_benchmarks_raytrace_v5_best_score ON benchmarks_raytrace_v5(best_score DESC);
