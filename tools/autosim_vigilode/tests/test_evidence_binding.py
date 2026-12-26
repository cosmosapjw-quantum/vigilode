import json
import math
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from autosim_vigilode.binding import unbound_axes, expected_cells
from autosim_vigilode.canonicalize import candidate_id
from autosim_vigilode.grammar import seed_candidates
from autosim_vigilode.native_runner import evaluate_candidate_full, file_sha256, suite_digest
from autosim_vigilode.pareto import achieved_error_cost, compute_pareto_front, pointwise_regression_audit
from autosim_vigilode.provenance import ProvenanceStore
from autosim_vigilode.scheduler import run_evolution_campaign


def reply(command, **kwargs):
    req = json.loads(command[-1])
    rows = [dict(
        case_id=name, category=kind, rtol=t, success=True, false_success=False, endpoint_error=0.,
        peak_error=0., dense_error=None, constraint_defect=0., invariant_drift=0.,
        positivity_violation=0., wall_seconds=.2, rhs_calls=4, jvp_calls=0, linear_solves=0,
        pc_apps=0, rejected_steps=0,
    ) for name, kind, t in expected_cells(req["family"], req["rtols"])]
    return subprocess.CompletedProcess(command, 0, json.dumps(dict(
        candidate_id=req["candidate_id"], family=req["family"], mode=req["mode"],
        false_success_total=0, cases=rows,
    )))


class EvidenceTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.bin = Path(tmp.name) / "mock"
        self.bin.write_bytes(b"fixture")
        self.seeds = [s.to_dict() for s in seed_candidates()]
        self.store = ProvenanceStore(Path(tmp.name) / "test.sqlite")
        self.addCleanup(self.store.close)

    def evaluate(self, spec):
        return evaluate_candidate_full(
            spec, bench_bin=self.bin, source_sha="src", evaluator_version="v3_fixed_suite",
            execution_route="test", rustc_version="test",
        )

    def test_fixed_bindings(self):
        for s in self.seeds:
            self.assertEqual([], unbound_axes(s))
        c = self.seeds[5]
        c["exact_coefficients"]["b_hat"] = ["1/4"] * 4
        c["candidate_id"] = candidate_id(c)
        with patch("subprocess.run") as proc:
            self.assertEqual(self.evaluate(c)["disposition"], "UNBOUND")
            c = self.seeds[8]
            c["module_mask"].append("M99")
            c["candidate_id"] = candidate_id(c)
            self.assertEqual(self.evaluate(c)["disposition"], "UNBOUND")
            proc.assert_not_called()

    def test_no_placeholder_ranking(self):
        with patch("subprocess.run", side_effect=reply):
            r = self.evaluate(self.seeds[8])
        self.assertTrue(r["passed_hard_gates"])
        self.assertAlmostEqual(r["metrics"]["fixed_suite_wall_seconds"], .4)
        for k in ("worst_block_ratio", "matched_error_wall_seconds", "fallback_fraction", "steady_alloc_bytes"):
            self.assertIsNone(r["metrics"][k])
        self.assertEqual(compute_pareto_front([r])["ranking_eligible_count"], 0)

    def test_response_corruption(self):
        for key in ("missing", "duplicate", "identity", "nan", "false_success"):
            def bad(*args, **kwargs):
                result = reply(*args, **kwargs)
                raw = json.loads(result.stdout)
                if key == "missing":
                    raw["cases"].pop()
                elif key == "duplicate":
                    raw["cases"][1] = raw["cases"][0]
                elif key == "identity":
                    raw["candidate_id"] = "mismatched"
                elif key == "nan":
                    raw["cases"][0]["wall_seconds"] = math.nan
                else:
                    raw["cases"][0]["false_success"] = True
                result.stdout = json.dumps(raw)
                return result
            with patch("subprocess.run", side_effect=bad):
                r = self.evaluate(self.seeds[8])
                self.assertTrue(r["native_launched"])
                self.assertEqual("EXECUTION_FAILURE", r["disposition"])

    def test_count_resume_and_rebuild(self):
        def campaign(budget):
            return run_evolution_campaign(
                self.store, bench_bin=self.bin, source_sha="src", rustc_version="rust",
                generations=1, target_unique_candidates=11, native_kernel_budget=budget,
            )
        with patch("subprocess.run", side_effect=reply) as proc:
            first = campaign(1)
            self.assertEqual(first["native_processes_launched"], 1)
            self.assertEqual(first["dispositions"]["EXACT_ALGEBRA_REJECTED"], 1)
            resumed = campaign(20)
            self.assertEqual(resumed["native_processes_launched"], 9)
            self.assertEqual(proc.call_count, 10)
            self.assertEqual(campaign(20)["native_processes_launched"], 0)
            self.bin.write_bytes(b"new build")
            self.assertEqual(campaign(20)["native_processes_launched"], 10)
            self.assertEqual(proc.call_count, 20)
        row = self.store.all_evaluations()[-1]
        self.assertEqual(row["binary_sha"], file_sha256(self.bin))
        self.assertEqual(row["suite_sha"], suite_digest(row["spec"]))

    def test_precision_and_coverage(self):
        c = self.seeds[3]
        a = candidate_id(c)
        y = c["correction"]["stage_safety"]
        c["correction"]["stage_safety"] = math.nextafter(y, math.inf)
        self.assertNotEqual(a, candidate_id(c))
        r = dict(case_id="x", rtol=.1, wall_seconds=.5, endpoint_error=.2, success=True, false_success=False)
        s = dict(r, rtol=.01, wall_seconds=1., endpoint_error=.02)
        self.assertEqual(achieved_error_cost([r, s], {"x": .1}), 1.)
        self.assertIsNone(achieved_error_cost([r, s], {"x": .01}))
        self.assertIsNone(achieved_error_cost([r, s], {"x": .1, "y": .1}))
        with self.assertRaises(ValueError):
            pointwise_regression_audit([s], [r, s])
