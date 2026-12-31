import csv
import json
import unittest
from pathlib import Path

STEP_DIR = Path(__file__).resolve().parent


class TestG1(unittest.TestCase):
    def test_result_and_soundness(self):
        data = json.loads((STEP_DIR / "result.json").read_text(encoding="utf-8"))
        self.assertEqual(data["step_id"], "G1")
        self.assertEqual(data["verdict"], "PASS_SCOPED")
        self.assertTrue(data["all_sound"])
        with (STEP_DIR / "g1_damped_closure_compare.csv").open(encoding="utf-8") as f:
            rows = list(csv.DictReader(f))
        self.assertEqual(len(rows), 6)
        for r in rows:
            self.assertEqual(r["sound"], "True")
            self.assertLessEqual(float(r["true_err_expm_L40"]), float(r["tier2_damped_adjoint_certified"]))
            self.assertLess(float(r["tier1_damped_metzler"]), float(r["undamped_tier1_ref"]))


if __name__ == "__main__":
    unittest.main()
