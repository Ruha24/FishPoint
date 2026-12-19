import unittest
from datetime import datetime
from unittest.mock import Mock, call, patch

from cleanup_runs import API, cleanup, obsolete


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

    @patch.dict("os.environ", GH_TOKEN="test")
    @patch("cleanup_runs.candidates", return_value=[12, 14])
    @patch("cleanup_runs.time.sleep")
    @patch("cleanup_runs.http.client.HTTPSConnection")
    def test_retry_same_run_after_timeout(self, connect, sleep, candidates):
        conn = connect.return_value
        conn.getresponse.side_effect = [TimeoutError(), Mock(status=404), Mock(status=204)]
        cleanup()
        headers = {"Authorization": "Bearer test", "User-Agent": "FishPoint"}
        self.assertEqual(conn.request.call_args_list, [
            call("DELETE", f"/{API}/{run_id}", headers=headers) for run_id in (12, 12, 14)])
