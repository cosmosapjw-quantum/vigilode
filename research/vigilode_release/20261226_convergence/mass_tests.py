"""Negative controls for independent mass accounting."""
import gzip
import json
import unittest

import mass_summary as m


class Evidence(unittest.TestCase):
    def setUp(self):
        self.rows = list(map(json.loads, m.FILES["trial3"].read_bytes().splitlines()))

    def test_alignment(self):
        a = m.survey(self.rows)
        b = m.survey(reversed(self.rows))
        self.assertEqual(m.compare(a, b)["err"]["ratios_gt"]["1.001"], 0)
        self.rows[1]["mass"] = "changed"
        with self.assertRaises(ValueError):
            m.compare(a, m.survey(self.rows))

    def test_duplicate_or_missing(self):
        with self.assertRaises(ValueError):
            m.survey(self.rows[:-1])
        self.rows[0] = self.rows[1]
        with self.assertRaises(ValueError):
            m.survey(self.rows)

    def test_nan(self):
        self.rows[0]["err"] = float("nan")
        with self.assertRaises(ValueError):
            m.survey(self.rows)

    def test_reference_failure(self):
        self.rows[0]["ref_ok"] = False
        with self.assertRaises(ValueError):
            m.survey(self.rows)

    def test_failed_probe_disguised(self):
        p = list(map(json.loads, gzip.decompress(m.FILES["probe"].read_bytes()).splitlines()))
        next(x for x in p if x["success"])["max_scaled_err"] = 1e8
        with self.assertRaises(ValueError):
            m.probe(p)

    def test_tail(self):
        out = m.report()
        self.assertEqual(out["stats"]["trial3"]["finished"], 246)
        self.assertEqual(out["stats"]["trial3"]["attempt_gt_plain"]["10"], 3)
        self.assertEqual(len(out["trial3_scaled_error_gt_one"]), 24)
        self.assertEqual(out["probe_transitions"], {"accurate->accurate": 774, "stopped->stopped": 540})


if __name__ == "__main__":
    unittest.main()
