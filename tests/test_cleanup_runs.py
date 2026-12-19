import unittest
from datetime import datetime

from cleanup_runs import obsolete


class HistoryTest(unittest.TestCase):
    def test_retention_and_scope(self):
        now = datetime.fromisoformat("2026-12-19T12:00:00+00:00").timestamp()
        runs = [dict(id=i, path=".github/workflows/cafe.yml", head_branch="main",
                     status="completed", created_at=f"2026-12-18T10:{i:02}:00Z",
                     updated_at="2026-12-18T11:00:00Z") for i in range(17)]
        runs[0]["path"] = ".github/workflows/spots.yml"
        runs[1]["status"] = "in_progress"
        runs[2]["status"] = "queued"
        runs[3]["head_branch"] = "feature"
        runs[4]["path"] = ".github/workflows/build.yml"
        runs[5]["updated_at"] = "2026-12-19T11:00:00Z"
        self.assertEqual(obsolete(runs + [runs[-1]], now), [0, 6])
        self.assertEqual(obsolete(runs[-10:], now), [])
