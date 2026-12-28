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

-- Errors that HotCPU sends when the user allowed it. One row for each distinct error and version.
CREATE TABLE IF NOT EXISTS error_reports (
  id TEXT PRIMARY KEY,
  app_version TEXT NOT NULL,
  area TEXT NOT NULL,
  context TEXT NOT NULL,
  error_type TEXT NOT NULL,
  message TEXT NOT NULL,
  stack TEXT NOT NULL,
  -- Of the latest report.
  windows_version TEXT NOT NULL,
  runtime_version TEXT NOT NULL,
  report_count INTEGER NOT NULL,
  first_seen TEXT NOT NULL,
  last_seen TEXT NOT NULL,
  review_status TEXT NOT NULL DEFAULT 'new'
  CHECK (review_status IN ('new', 'reviewed', 'mitigated', 'resolved')),
  reviewed_at TEXT,
  reviewed_count INTEGER NOT NULL DEFAULT 0 CHECK (reviewed_count >= 0),
  review_notes TEXT NOT NULL DEFAULT '',
  change_notes TEXT NOT NULL DEFAULT '',
  fix_commit TEXT
);
CREATE INDEX IF NOT EXISTS idx_error_reports_last_seen ON error_reports(last_seen);
CREATE INDEX IF NOT EXISTS idx_error_review_queue ON error_reports(review_status, last_seen DESC);
CREATE VIEW IF NOT EXISTS pending_error_reports AS
  SELECT * FROM error_reports WHERE review_status = 'new';
CREATE VIEW IF NOT EXISTS recurring_error_reports AS
  SELECT *, report_count - reviewed_count AS reports_since_review
  FROM error_reports WHERE review_status <> 'new' AND report_count > reviewed_count;
