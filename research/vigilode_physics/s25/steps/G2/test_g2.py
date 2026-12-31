import csv
import json
import unittest
from pathlib import Path

STEP_DIR = Path(__file__).resolve().parent


class TestG2(unittest.TestCase):
    def test_result_and_invariants(self):
        data = json.loads((STEP_DIR / "result.json").read_text(encoding="utf-8"))
        self.assertEqual(data["step_id"], "G2")
        self.assertEqual(data["verdict"], "PASS_SCOPED")
        self.assertTrue(data["all_nonneg"])
        self.assertTrue(data["all_mass_ok"])
        self.assertTrue(data["smooth_zero_limiter"])
        self.assertGreater(data["temporal_orders"]["ssp_rk104"][-1], 3.85)
        self.assertGreater(data["joint_interior_orders"]["rotated_smooth"]["32->64"], 3.9)
        with (STEP_DIR / "g2_joint_suite.csv").open(encoding="utf-8") as f:
            jrows = list(csv.DictReader(f))
        self.assertEqual(len(jrows), 18)


if __name__ == "__main__":
    unittest.main()
