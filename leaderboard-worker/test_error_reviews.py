"""Run with python test_error_reviews.py. No Cloudflare connection required."""
import sqlite3
import unittest
from pathlib import Path

ROOT = Path(__file__).parent


def sql(name):
    return (ROOT / name).read_text(encoding="utf-8")


class ErrorReviews(unittest.TestCase):
    def test_existing_and_new_databases(self):
        for upgrade in (True, False):
            with self.subTest(upgrade=upgrade):
                db = sqlite3.connect(":memory:")
                self.addCleanup(db.close)
                db.executescript(sql("migrations/0003_error_reports.sql" if upgrade else "schema.sql"))
                worker = sql("src/worker.js")
                insert = worker.split('prepare("INSERT INTO error_reports')[1].split('")')[0]
                update = worker.split('prepare("UPDATE error_reports SET report_count')[1].split('")')[0]

                def report(key, version):
                    db.execute("INSERT INTO error_reports" + insert,
                               (key, version, "App", "context", "type", "msg", "stack", "Windows", "Rust", "t1", "t1"))

                report("a", "1.16")
                if upgrade:
                    db.executescript(sql("migrations/0004_error_reviews.sql"))
                self.assertEqual(db.execute("SELECT id, reviewed_at FROM pending_error_reports").fetchall(), [("a", None)])
                with self.assertRaises(sqlite3.IntegrityError):
                    db.execute("UPDATE error_reports SET review_status='typo'")
                for status in ("reviewed", "mitigated", "resolved"):
                    db.execute("""UPDATE error_reports SET review_status=?, reviewed_at='t2', reviewed_count=report_count,
                                 review_notes='why', change_notes='what', fix_commit='abc' WHERE id='a'""", (status,))
                    self.assertIsNone(db.execute("SELECT id FROM recurring_error_reports").fetchone())
                    db.execute("UPDATE error_reports SET report_count" + update, ("t3", "new", "msg", "Win", "Rust", "a"))
                    report("a", "1.16")
                    self.assertIsNone(db.execute("SELECT id FROM pending_error_reports").fetchone())
                    self.assertEqual(db.execute("""SELECT review_status, reviewed_at, review_notes, change_notes,
                                      fix_commit, reports_since_review FROM recurring_error_reports""").fetchall(),
                                     [(status, "t2", "why", "what", "abc", 2)])
                report("b", "1.17")
                self.assertEqual(db.execute("SELECT id FROM pending_error_reports").fetchall(), [("b",)])


if __name__ == "__main__":
    unittest.main()
