# Reviewing HotCPU errors

Start with the unreviewed queue. The Worker groups reports by app version, area, error type and stack (or context). A different version gets a fresh review.

```sh
npx wrangler d1 execute hotcpu-benchmarks --remote --command "SELECT id,app_version,area,context,error_type,report_count,last_seen FROM pending_error_reports ORDER BY last_seen DESC"
```

Check repeats separately when investigating regressions. A repeat on an older build does not by itself mean the fix failed.

```sql
SELECT id, app_version, area, review_status, reports_since_review, last_seen,
       reviewed_at, review_notes, change_notes, fix_commit
FROM recurring_error_reports ORDER BY last_seen DESC;
```

Use `reviewed` for investigated issues, `mitigated` for workarounds or fixes awaiting confirmation and `resolved` for addressed issues. Use `new` to explicitly reopen a row. The columns hold the latest review. Keep earlier context in the notes if needed. Do not copy identifying details from reports.

Bind the ID and count you inspected. If zero rows change, check for new reports or a concurrent review before retrying.

```sql
UPDATE error_reports
SET review_status = :status, reviewed_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'),
    reviewed_count = report_count, review_notes = :findings,
    change_notes = :changes, fix_commit = :commit_or_null
WHERE id = :id AND report_count = :observed_count AND reviewed_at IS :previous_review_or_null;
```

The existing 180-day retention policy applies to the whole row, including notes, from the last report. The Worker never accepts review fields from clients. For existing databases apply `migrations/0004_error_reviews.sql` once after 0003. New databases use `schema.sql`. Run `python test_error_reviews.py` to check both paths locally.
