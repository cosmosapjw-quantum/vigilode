"""Unit tests for research/vigilode_physics/s25/s25_common.py."""
from __future__ import annotations

import json
import sys
import tempfile
import unittest
from fractions import Fraction
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import s25_common as c  # noqa: E402


class TestS25Common(unittest.TestCase):
    def test_s24_baseline_verification(self) -> None:
        info = c.verify_s24_results()
        self.assertEqual(info["sha256_files_verified"], 12)
        self.assertEqual(info["table_counts"], c.S24_EXPECTED_COUNTS)
        m = info["metrics"]
        self.assertLess(m["polar_max"], 6.94e-15)
        self.assertEqual(m["density"]["count"], 9)
        self.assertEqual(m["density"]["min"], 0.0)
        self.assertLess(m["density"]["gap"], 3.40e-14)
        self.assertLess(m["periodic"]["periodic8"], 3.72e-11)
        self.assertAlmostEqual(m["transport"]["0.0"]["total"], 1.1137165534212201, places=14)
        self.assertAlmostEqual(m["transport"]["1e-07"]["total"], 2.2041139685614062e-9, places=16)

    def test_exact_b_l_and_thomson_terms(self) -> None:
        self.assertEqual(c.exact_b_l(2), Fraction(9, 35))
        self.assertEqual(c.exact_b_l(3), Fraction(9, 35) * Fraction(16, 63))
        p2, d2 = c.exact_thomson_terms(2.0, 0.0, 1.0, 2)
        self.assertIsNone(d2)
        self.assertEqual(p2, Fraction(9, 35) * Fraction(4, 2))
        p2n, d2n = c.exact_thomson_terms(2.0, 10.0, 1.0, 2)
        self.assertEqual(p2n, Fraction(18, 35))
        self.assertEqual(d2n, Fraction(9, 35) * Fraction(2, 10))
        l0, tot0 = c.exact_first_order(0.0, 1.0, 1.0, 0.0, 1e-6)
        self.assertEqual(l0, 2)
        self.assertEqual(tot0, Fraction(0, 1))
        l64, _ = c.exact_first_order(64.0, 0.0, 1.0, 0.0, 1e-13)
        self.assertIsNotNone(l64)
        assert l64 is not None
        self.assertLessEqual(l64, 64)
        l128, _ = c.exact_first_order(128.0, 0.0, 1.0, 0.0, 1e-13)
        self.assertIsNone(l128)

    def test_finite_json_rejects_nan_and_inf(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            p = Path(td) / "bad.json"
            with self.assertRaises(ValueError):
                c.write_json(p, {"x": float("nan")})
            with self.assertRaises(ValueError):
                c.write_json(p, {"x": float("inf")})
            c.write_json(p, {"ok": 1.25})
            self.assertEqual(json.loads(p.read_text(encoding="utf-8")), {"ok": 1.25})

    def test_validate_result_schema(self) -> None:
        dummy = {k: "ok" for k in c.REQUIRED_RESULT_KEYS}
        dummy["verdict"] = "PASS_SCOPED"
        dummy["root_cause_class"] = "none"
        c.validate_result_json(dummy)
        dummy["verdict"] = "BAD"
        with self.assertRaises(ValueError):
            c.validate_result_json(dummy)


if __name__ == "__main__":
    unittest.main()
