import csv
import json
import unittest
from pathlib import Path

STEP_DIR = Path(__file__).resolve().parent


class TestG3(unittest.TestCase):
    def test_result_and_oracle_soundness(self):
        data = json.loads((STEP_DIR / "result.json").read_text(encoding="utf-8"))
        self.assertEqual(data["step_id"], "G3")
        self.assertEqual(data["verdict"], "PASS_SCOPED")
        self.assertTrue(data["all_sound"])
        self.assertEqual(data["rec_v2_knots"], 126)
        self.assertTrue(all(oc["sound"] for oc in data["oracle_checks"]))
        with (STEP_DIR / "g3_rec_v2_damping_profile.csv").open(encoding="utf-8") as f:
            self.assertEqual(len(list(csv.DictReader(f))), 126)
        with (STEP_DIR / "g3_brr_regimes.csv").open(encoding="utf-8") as f:
            rows = list(csv.DictReader(f))
        self.assertGreaterEqual(len(rows), 18)


if __name__ == "__main__":
    unittest.main()
