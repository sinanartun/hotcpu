-- Errors that HotCPU sends when the user allowed it. One row for each distinct error and version.
-- Run once, before deploying the worker that uses this table:
--   npx wrangler d1 execute hotcpu-benchmarks --remote --file migrations/0003_error_reports.sql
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
  last_seen TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_error_reports_last_seen ON error_reports(last_seen);
