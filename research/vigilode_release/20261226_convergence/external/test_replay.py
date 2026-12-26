"""Local controls. Neither correction of original data nor release authorization."""
import json
import math
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import replay as r


class TestExternal(unittest.TestCase):
    def setUp(self):
        self.protocol = json.loads(r.pinned("PROTOCOL_MANIFEST.json"))
        self.refs = json.loads(r.pinned("REF_DISPUTE_LEDGER.json"))

    def test_missing_and_stale_sources(self):
        with TemporaryDirectory() as d:
            path = Path(d)
            key = "ENVIRONMENT.json"
            with self.assertRaises(FileNotFoundError):
                r.pinned(key, path)
            (path / key).write_bytes(r.pinned(key) + b"\n")
            with self.assertRaises(ValueError):
                r.pinned(key, path)

    def test_missing_wall_cap(self):
        del self.protocol["cases"][0]["wall_cap_s"]
        with self.assertRaises(KeyError):
            r.check_refs(self.protocol, self.refs)

    def test_repeated_or_missing_reference(self):
        self.refs["cases"][-1] = self.refs["cases"][0]
        with self.assertRaises(ValueError):
            r.check_refs(self.protocol, self.refs)

    def test_dispute_erase(self):
        row = next(x for x in self.refs["cases"] if x["quarantined_targets"])
        row["quarantined_targets"] = []
        with self.assertRaises(ValueError):
            r.check_refs(self.protocol, self.refs)

    def test_grid_is_not_endpoint(self):
        row = {"terminal_state": "COMPLETE_OK", r.T: .25, "rel_error": .0}
        row["grid_compliance"] = "GRID_COMPLIANT"
        self.assertEqual(r.check_grid(row, 1), "COMPLETE_OK")
        self.assertEqual(r.check_grid(row, .2), "WALL_CAP_EXCEEDED")
        row["grid_compliance"] = "ENDPOINT_ONLY_NONCOMPLIANT"
        self.assertEqual(r.check_grid(row, 1), "OUTPUT_GRID_UNSUPPORTED")

    def test_block_pairing(self):
        with self.assertRaises(ValueError):
            r.block_map({"block_schedule": [{"block": 0, "wall_s": 1}] * 7})

    def test_eligibility(self):
        row = {"valid": (True, False), "arm": "vigilode_replica", r.T: 1, "rel_error": 1e-6}
        self.assertTrue(r.eligible([row], 0, 1e-6, False))
        self.assertFalse(r.eligible([row], 0, 1e-6, True))
        self.assertFalse(r.eligible([row], 1e-12, 1e-6, False))

    def test_e4_half_periods(self):
        roots = r.e4_truth()
        self.assertEqual(len(roots), 9)
        self.assertTrue(all(0 < t < 20 for t in roots))

    def test_e5_analytic_roots(self):
        a, b = r.e5_truth()
        self.assertTrue(all(abs(math.cos(t)) < 1e-14 for t in a))
        self.assertTrue(all(abs(math.sin(t) - .9999) < 1e-14 for t in b))
        for t in a:
            self.assertLess(math.sin(t-.01)-1, 0)
            self.assertLess(math.sin(t+.01)-1, 0)
        row = {"case_id": r.E5, "events": {"event_a_tangent_times": a, "event_b_double_times": b}}
        self.assertEqual(r.events(row)[:2], (True, True))
        row["events"]["event_a_tangent_times"] = []
        self.assertEqual(r.events(row)[:2], (True, False))

    def test_e5_duplicate_on_wrong_side(self):
        a, b = r.e5_truth()
        b[1] = b[0]
        row = {"case_id": r.E5, "events": {"event_a_tangent_times": a, "event_b_double_times": b}}
        # A 50 ms sorted-window test alone accepts the duplicate. Half-window rejects it.
        self.assertEqual(r.events(row)[:2], (True, False))

    def test_coverage_and_sensitivity(self):
        out = r.audit()
        self.assertFalse(out["promotion"])
        self.assertEqual(set(out["stale_labels"]["result"]), {"baseline_commit", "baseline_tree"})
        self.assertEqual(out["unrepresented_groups"], [("B1_midpoint_bubble_prothero", r.L2)])
        self.assertEqual(sum(out["vig_failures"].values()), 33)
        b = out["lens_b_recomputed"]
        expect = {"published": (52, 99, 25, 33), "joint_events": (50, 96, 25, 33),
                  "raw_labels": (65, 93, 0, 42), "raw_labels_joint": (63, 90, 0, 42)}
        for policy, counts in expect.items():
            self.assertEqual(tuple(b[policy][g][k] for g in (r.L1, r.L2)
                                   for k in ("vig_faster", "both")), counts)
            self.assertEqual(sum(b[policy]["total"][k] for k in
                                 ("REFERENCE_DISPUTED", "NO_ARM_PASSED", "EVALUATED")), 212)
        self.assertEqual(b["published"]["1e-10"]["REFERENCE_DISPUTED"], 39)
        self.assertEqual(b["published"]["1e-10"]["EVALUATED"], 10)
        self.assertEqual(out["lens_a_replayed_selected_pairs"][r.L1]["joint_events_wins"], 413)


if __name__ == "__main__":
    unittest.main()
