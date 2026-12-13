#!/usr/bin/env python3
"""Unit tests for VIGILODE-RC-SAFE-MASS evidence verifier and negative controls (C9)."""
import json
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent


class TestVerifySafeMass(unittest.TestCase):
    def test_verify_bundle_succeeds_and_matches_acceptance(self):
        proc = subprocess.run(
            [sys.executable, "-B", str(ROOT / "verify_safe_mass.py")],
            capture_output=True,
            text=True,
            check=True,
        )
        res = json.loads(proc.stdout)
        self.assertEqual(res["official_release"], "HOLD")
        self.assertFalse(res["production_default_changed"])
        self.assertEqual(
            res["primary_matrix"]["counts_by_arm"]["guard"],
            {"accurate_unscaled": 51, "safe_refusal": 170, "wrong_endpoint": 34},
        )
        self.assertEqual(
            res["primary_matrix"]["counts_by_arm"]["candidate_a"],
            {"accurate_unscaled": 51, "safe_refusal": 204},
        )
        self.assertEqual(
            res["primary_matrix"]["counts_by_arm"]["candidate_b"],
            {"accurate_recovery": 255},
        )
        self.assertEqual(res["primary_matrix"]["candidate_b_unit_bit_equal"], 243)
        self.assertEqual(res["primary_matrix"]["candidate_b_tiny3_bit_distinct"], 12)
        self.assertEqual(res["adversarial_suite"]["candidate_false_successes"], 0)

    def test_all_legacy_and_new_negative_controls_reject(self):
        proc = subprocess.run(
            [sys.executable, "-B", str(ROOT / "evidence_controls_safe_mass.py")],
            capture_output=True,
            text=True,
            check=True,
        )
        rep = json.loads(proc.stdout)
        self.assertIn("5 legacy acceptances rejected", rep["legacy_5_controls"])
        self.assertGreaterEqual(rep["new_controls_count"], 9)
        self.assertTrue(rep["all_new_controls_rejected"])
        self.assertTrue(rep["same_max_error_different_trajectory_demo"]["max_errors_equal"])
        self.assertFalse(rep["same_max_error_different_trajectory_demo"]["bits_equal"])


if __name__ == "__main__":
    unittest.main()
