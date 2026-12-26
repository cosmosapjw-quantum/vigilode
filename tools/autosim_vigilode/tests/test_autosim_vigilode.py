"""Unit and adversarial self-tests for `autosim_vigilode`."""

from __future__ import annotations

import copy
import json
from pathlib import Path
import tempfile
import unittest

from autosim_vigilode.canonicalize import candidate_id, canonical_json, canonical_rational_str
from autosim_vigilode.candidate import validate_candidate_dict
from autosim_vigilode.cli import build_parser
from autosim_vigilode.crossover import crossover_candidates
from autosim_vigilode.exact_screen import screen_historical_rdi_blindspots, screen_w_method_exact
from autosim_vigilode.grammar import (
    BROKEN_SCALAR_SPLIT_EXACT,
    DOPRI5_EXACT,
    KUTTA38_ROSW43L_EXACT,
    MUTATION_OPERATORS,
    seed_candidates,
)
from autosim_vigilode.mutation import mutate_candidate
from autosim_vigilode.pareto import compute_pareto_front
from autosim_vigilode.provenance import ProvenanceStore
from autosim_vigilode.replay import run_negative_controls
from autosim_vigilode.residual_oracle import autosim_stiff_coupled_trajectory, build_independent_oracle_bundle
from autosim_vigilode.stability import certify_rational_stability


class TestAutosimVigilode(unittest.TestCase):
    def test_canonicalization_invariance_and_dead_param_collapse(self) -> None:
        s = seed_candidates()[3].to_dict()  # F01_G3FrgHybrid (poly_degree=1)
        s_alt = copy.deepcopy(s)
        s_alt["projection"]["contraction_gate"] = 0.85  # dead under E_EQ_01 when poly_degree == 1
        s_alt["seed"] = 9999
        s_alt["parent_ids"] = ["deadbeef"]
        self.assertEqual(candidate_id(s), candidate_id(s_alt))
        self.assertEqual(canonical_rational_str("2/4"), "1/2")
        with self.assertRaises(ValueError):
            canonical_json({"bad": float("nan")})

    def test_all_seeds_validate_and_negative_schema_rejects(self) -> None:
        for s in seed_candidates():
            ok, errs = validate_candidate_dict(s.to_dict())
            self.assertTrue(ok, f"seed {s.stage_family} failed schema: {errs}")
        bad = seed_candidates()[4].to_dict()  # Discovery
        bad["fallback"]["quarantined"] = False
        ok, _ = validate_candidate_dict(bad)
        self.assertFalse(ok)

    def test_exact_screen_kutta38_dopri5_and_broken_imex(self) -> None:
        r_w = screen_w_method_exact(KUTTA38_ROSW43L_EXACT)
        self.assertTrue(r_w["passed"])
        self.assertEqual(r_w["main_order_proved"], 3)
        self.assertEqual(r_w["embedded_order_proved"], 2)
        self.assertTrue(r_w["noncommuting_matrix_order3_passed"])

        r_d = screen_w_method_exact(DOPRI5_EXACT)
        self.assertTrue(r_d["passed"])
        self.assertEqual(r_d["main_order_proved"], 5)
        self.assertEqual(r_d["embedded_order_proved"], 4)

        r_bad = screen_w_method_exact(BROKEN_SCALAR_SPLIT_EXACT)
        self.assertFalse(r_bad["passed"])
        self.assertFalse(r_bad["noncommuting_matrix_order3_passed"])

        bs = screen_historical_rdi_blindspots()
        self.assertTrue(all(not x["passed_screen"] for x in bs))

    def test_exact_algebraic_stability_certificates(self) -> None:
        st_w = certify_rational_stability(KUTTA38_ROSW43L_EXACT)
        self.assertTrue(st_w["a_stable_proved"])
        self.assertTrue(st_w["l_stable_proved"])
        self.assertEqual(st_w["r_infinity"], "0")
        self.assertTrue(st_w["E_all_coeffs_nonneg"])
        self.assertEqual(st_w["E_sturm_distinct_positive_roots"], 0)

        st_d = certify_rational_stability(DOPRI5_EXACT)
        self.assertFalse(st_d["a_stable_proved"])
        self.assertEqual(st_d["r_infinity"], "unbounded")

    def test_50_digit_decimal_oracle(self) -> None:
        bundle = build_independent_oracle_bundle()
        self.assertEqual(bundle["precision_digits"], 50)
        traj = autosim_stiff_coupled_trajectory((1.0, -0.5), 0.25, 0.02, 5)
        self.assertEqual(len(traj), 6)
        self.assertAlmostEqual(traj[0][0], 1.0, places=15)

    def test_all_15_mutation_and_crossover_operators(self) -> None:
        seeds = [s.to_dict() for s in seed_candidates()]
        self.assertEqual(len(MUTATION_OPERATORS), 15)
        for idx, op in enumerate(MUTATION_OPERATORS):
            op_id = op["id"]
            if op_id == "M13_algebraic_convex_crossover":
                child = crossover_candidates(seeds[3], seeds[1], 100 + idx)
            else:
                parent = seeds[5] if op_id in ("M05_stage_add_remove", "M07_constraint_preserving_tableau_perturb", "M08_imex_partition_shift") else seeds[3]
                child = mutate_candidate(parent, op_id, 100 + idx)
            ok, errs = validate_candidate_dict(child)
            self.assertTrue(ok, f"operator {op_id} produced invalid child: {errs}")
            self.assertEqual(child["mutation_operator"], op_id)

    def test_provenance_dedup_evaluator_isolation_and_negative_controls(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            db_path = Path(td) / "prov.sqlite"
            store = ProvenanceStore(db_path)
            s = seed_candidates()[3].to_dict()
            self.assertTrue(store.register_candidate(s, s, generation=0))
            self.assertFalse(store.register_candidate(s, s, generation=1))
            store.record_evaluation(
                job_id_str="j1",
                candidate_id=s["candidate_id"],
                evaluator_version="v1",
                execution_route="test",
                source_sha="a",
                binary_sha="b",
                suite_sha="c",
                rustc_version="1.100.1",
                cpu_id="cpu8",
                disposition="ADMITTED",
                false_success=False,
                passed_hard_gates=True,
                exact_screen=None,
                stability=None,
                metrics={"matched_error_wall_seconds": 0.2},
                raw={},
            )
            self.assertIsNotNone(store.has_evaluation(s["candidate_id"], "v1", "test"))
            self.assertIsNone(store.has_evaluation(s["candidate_id"], "v2", "test"))
            self.assertTrue(store.integrity_check())
            store.close()

        nc = run_negative_controls()
        self.assertEqual(nc["total_controls"], 10)
        self.assertTrue(nc["all_controls_caught"])

    def test_cli_registers_all_11_subcommands(self) -> None:
        parser = build_parser()
        expected = {
            "inventory", "validate", "enumerate", "propose", "evaluate",
            "evolve", "ablate", "replay", "verify", "report", "resume",
        }
        subparsers_action = next(a for a in parser._actions if a.dest == "command")
        self.assertEqual(set(subparsers_action.choices.keys()), expected)

    def test_as43_repairs_stratified_pareto_and_unique_exact_sweep(self) -> None:
        from autosim_vigilode.scheduler import run_exact_screening_sweep

        # 1. Stratified Pareto never lets F06 microkernel dominate F01 stiff ODE solver,
        #    and deduplicates identical kernel clones cleanly!
        recs = [
            {
                "candidate_id": "f06_a", "mode": "Numerical", "stage_family": "F06_BandDenseZeroAlloc",
                "mutation_operator": "seed", "generation": 0, "execution_route": "t",
                "disposition": "ADMITTED", "false_success": False, "passed_hard_gates": True,
                "metrics": {"matched_error_wall_seconds": 0.0005, "endpoint_error": 0.0},
            },
            {
                "candidate_id": "f06_clone", "mode": "Numerical", "stage_family": "F06_BandDenseZeroAlloc",
                "mutation_operator": "M01", "generation": 1, "execution_route": "t",
                "disposition": "ADMITTED", "false_success": False, "passed_hard_gates": True,
                "metrics": {"matched_error_wall_seconds": 0.0005, "endpoint_error": 0.0},
            },
            {
                "candidate_id": "f01_a", "mode": "Closure", "stage_family": "F01_G3FrgHybrid",
                "mutation_operator": "seed", "generation": 0, "execution_route": "t",
                "disposition": "ADMITTED", "false_success": False, "passed_hard_gates": True,
                "metrics": {"matched_error_wall_seconds": 0.06, "endpoint_error": 1e-7, "jvp_calls": 80000},
            },
        ]
        from autosim_vigilode.pareto import PARETO_OBJECTIVES_13
        self.assertEqual(compute_pareto_front(recs)["ranking_eligible_count"], 0)
        for record in recs:
            record["metrics"] = {
                **dict.fromkeys(PARETO_OBJECTIVES_13, 0), **record["metrics"],
                "steady_alloc_measured": True, "steady_alloc_bytes_measured": 0,
                "worst_block_ratio": 1., "cost_basis": "matched_achieved_error",
                "comparison_sha": "f" * 64, "native_request_sha": "a" * 64,
            }
        p = compute_pareto_front(recs)
        self.assertIn(("matrix_free_stiff_18cell/" + "f" * 64), p["suite_pareto_fronts"])
        self.assertIn(("numerical_f06_band/" + "f" * 64), p["suite_pareto_fronts"])
        self.assertEqual(p["suite_pareto_fronts"][("numerical_f06_band/" + "f" * 64)]["distinct_pareto_front_size"], 1)
        self.assertEqual(p["suite_pareto_fronts"][("numerical_f06_band/" + "f" * 64)]["total_admitted_variants_on_front"], 2)
        self.assertEqual(p["suite_pareto_fronts"][("matrix_free_stiff_18cell/" + "f" * 64)]["distinct_pareto_front_size"], 1)

        # 2. Exact sweep has 100% unique canonical tableaux and non-zero stability rejections
        sw = run_exact_screening_sweep(n_proposals=64)
        self.assertEqual(sw["unique_canonical_tableaux"], 64)
        self.assertEqual(sw["proved_exact_order3_and_l_stable"], 16)
        self.assertEqual(sw["rejected_stability"], 8)
        self.assertEqual(sw["rejected_exact_algebra"], 40)


if __name__ == "__main__":
    unittest.main()
