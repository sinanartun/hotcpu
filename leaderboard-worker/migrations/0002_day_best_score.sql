-- Best score of each system on the day (UTC) of its last score, for "Today's winners".
-- Run once, before deploying the worker that uses this column:
--   npx wrangler d1 execute hotcpu-benchmarks --remote --file migrations/0002_day_best_score.sql
ALTER TABLE benchmarks_raytrace_v5 ADD COLUMN day_best_score REAL NOT NULL DEFAULT 0;
-- For a system that already published on an earlier day, only the last score is known to be from that day.
UPDATE benchmarks_raytrace_v5 SET day_best_score =
  CASE WHEN substr(created_at, 1, 10) = substr(updated_at, 1, 10) THEN best_score ELSE score END;
