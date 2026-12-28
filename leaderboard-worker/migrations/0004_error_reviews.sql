-- Existing D1 databases only. Apply once after 0003_error_reports.sql.
-- The Worker supplies none of these fields, including on duplicate reports.
ALTER TABLE error_reports ADD COLUMN review_status TEXT NOT NULL DEFAULT 'new'
  CHECK (review_status IN ('new', 'reviewed', 'mitigated', 'resolved'));
ALTER TABLE error_reports ADD COLUMN reviewed_at TEXT;
ALTER TABLE error_reports ADD COLUMN reviewed_count INTEGER NOT NULL DEFAULT 0 CHECK (reviewed_count >= 0);
ALTER TABLE error_reports ADD COLUMN review_notes TEXT NOT NULL DEFAULT '';
ALTER TABLE error_reports ADD COLUMN change_notes TEXT NOT NULL DEFAULT '';
ALTER TABLE error_reports ADD COLUMN fix_commit TEXT;

CREATE INDEX IF NOT EXISTS idx_error_review_queue ON error_reports(review_status, last_seen DESC);
CREATE VIEW IF NOT EXISTS pending_error_reports AS
  SELECT * FROM error_reports WHERE review_status = 'new';
CREATE VIEW IF NOT EXISTS recurring_error_reports AS
  SELECT *, report_count - reviewed_count AS reports_since_review
  FROM error_reports WHERE review_status <> 'new' AND report_count > reviewed_count;
