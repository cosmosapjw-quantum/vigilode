"""B0 wrapper correctness, negative controls, operator action, and reference validation (R6, R7, C6, C7)."""

from __future__ import annotations

import gzip
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

import numpy as np

THIS_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(THIS_DIR))
import corpus_models as cm  # noqa: E402

REPO_ROOT = Path(os.environ.get("B0_REPO_ROOT", THIS_DIR.parents[3])).resolve()
BINARY = Path(
    os.environ.get(
        "B0_BINARY",
        "/tmp/vigilode-dual-b0-target-20261202/measurement/examples/dual_b0_baseline",
    )
).resolve()


def run_bin(*args: str, timeout: float = 60.0) -> dict:
    env = dict(os.environ, RAYON_NUM_THREADS="1")
    proc = subprocess.run(
        ["taskset", "-c", "0", str(BINARY), *args],
        cwd=str(REPO_ROOT),
        env=env,
        capture_output=True,
        text=True,
        timeout=timeout,
        check=True,
    )
    return json.loads(proc.stdout)


class B0WrapperAndReferenceTests(unittest.TestCase):
    def test_01_c6_negative_and_contract_controls(self) -> None:
        out = run_bin("self-test-negative")
        self.assertTrue(out["all_pass"], f"self-test-negative failed: {out}")
        self.assertTrue(out["wrong_sparse_pattern"]["pass"])
        self.assertTrue(out["wrong_jvp_fd_probe"]["pass"])
        self.assertTrue(out["rhs_only_mf_pre_callback_refusal"]["pass"])
        self.assertEqual(out["rhs_only_mf_pre_callback_refusal"]["callbacks_invoked"], 0)
        self.assertTrue(out["rhs_only_rodas5p_zero_jvp"]["pass"])
        self.assertEqual(out["rhs_only_rodas5p_zero_jvp"]["jvp_calls"], 0)
        self.assertTrue(out["nonfinite_rhs_guard"]["pass"])
        self.assertTrue(out["uniform11_clock_exact"]["pass"])

    def test_02_r6_cartesian_and_sphere_fixtures(self) -> None:
        for name, builder_args in [
            ("dirichlet_8x10", dict(geometry="dirichlet", shape=[8, 10], contrast=2.5, D=0.025, q_scale=2.0)),
            ("periodic_8x10", dict(geometry="periodic", shape=[8, 10], contrast=2.5, D=0.02, q_scale=1.5)),
        ]:
            rust = run_bin("verify-fixture", name)
            py = cm.build_cartesian_model(**builder_args)
            y0_r = np.asarray(rust["y0"], dtype=np.float64)
            v_r = np.asarray(rust["v"], dtype=np.float64)
            self.assertLessEqual(cm.backward_scaled_discrepancy(y0_r, py["y0"]), 1e-14)
            self.assertLessEqual(
                cm.backward_scaled_discrepancy(rust["rhs"], py["rhs"](0.0, y0_r)), 1e-14
            )
            self.assertLessEqual(
                cm.backward_scaled_discrepancy(rust["jvp"], py["jvp"](0.0, y0_r, v_r)), 1e-14
            )
            self.assertEqual(py["symmetry_defect"], 0.0)
            if name == "periodic_8x10":
                self.assertFalse(rust["is_banded"])
                self.assertLessEqual(rust["periodic_const_defect"], 1e-13)
            else:
                self.assertTrue(rust["is_banded"])

        for name, contrast, q_scale in [
            ("sphere_exact_8x16", 1.0, 0.0),
            ("sphere_8x16", 2.0, 1.0),
        ]:
            rust = run_bin("verify-fixture", name)
            py = cm.build_sphere_model(8, 16, contrast=contrast, D=0.03, q_scale=q_scale)
            y0_r = np.asarray(rust["y0"], dtype=np.float64)
            v_r = np.asarray(rust["v"], dtype=np.float64)
            self.assertTrue(rust["is_banded"])
            self.assertEqual(rust["bandwidth"], [16, 16])
            self.assertLessEqual(cm.backward_scaled_discrepancy(rust["area"], py["area"]), 1e-15)
            self.assertLessEqual(cm.backward_scaled_discrepancy(y0_r, py["y0"]), 1e-14)
            self.assertLessEqual(
                cm.backward_scaled_discrepancy(rust["rhs"], py["rhs"](0.0, y0_r)), 1e-14
            )
            self.assertLessEqual(
                cm.backward_scaled_discrepancy(rust["jvp"], py["jvp"](0.0, y0_r, v_r)), 1e-14
            )
            self.assertLessEqual(rust["sphere_mass_conservation_defect"], 1e-14)
            self.assertLessEqual(py["mass_conservation_defect"], 1e-14)
            if contrast == 1.0:
                self.assertIsNotNone(rust["diffusion_grid_match_rel"])
                self.assertLessEqual(rust["diffusion_grid_match_rel"], 1e-14)

    def test_03_r6_c7_track_g_fixtures_and_manufactured_order(self) -> None:
        fixtures = [
            "g_diag_8",
            "g_rot_8",
            "g_nonnormal_8",
            "g_nltrack_8",
            "g_reentrant_8",
            "g_mixed_8",
            "g_nonstiff_8",
            "g_manufactured_8",
        ]
        for name in fixtures:
            rust = run_bin("verify-fixture", name)
            py = cm.build_g_model(
                family=rust["family"],
                n=rust["n"],
                rate=rust["rate"],
                omega=rust["omega"],
                coupling=rust["coupling"],
                T=rust["T"],
                manufactured=rust["manufactured"],
            )
            tp = rust["t_probe"]
            y0_r = np.asarray(rust["y0"], dtype=np.float64)
            v_r = np.asarray(rust["v"], dtype=np.float64)
            self.assertLessEqual(cm.backward_scaled_discrepancy(y0_r, py["y0"]), 1e-14)
            self.assertLessEqual(
                cm.backward_scaled_discrepancy(rust["rhs"], py["rhs"](tp, y0_r)), 1e-14
            )
            self.assertLessEqual(
                cm.backward_scaled_discrepancy(rust["jvp"], py["jvp"](tp, y0_r, v_r)), 1e-14
            )
            self.assertLessEqual(
                cm.backward_scaled_discrepancy(rust["df_dt"], py["df_dt"](tp, y0_r)), 1e-14
            )
            # Centered finite-difference check on partial_t f for nonautonomous families
            if not py["autonomous"]:
                dt = 1e-7
                fd_t = (py["rhs"](tp + dt, y0_r) - py["rhs"](tp - dt, y0_r)) / (2.0 * dt)
                self.assertLessEqual(
                    cm.backward_scaled_discrepancy(rust["df_dt"], fd_t), 1e-6
                )
            if name == "g_manufactured_8":
                errs = [row["max_weighted_error"] for row in rust["manufactured_convergence"]]
                self.assertEqual([row["output_len"] for row in rust["manufactured_convergence"]], [11, 11, 11])
                self.assertTrue(all(row["success"] for row in rust["manufactured_convergence"]))
                self.assertLess(errs[1], errs[0])
                self.assertLess(errs[2], errs[1])
                # Nominal rtol=1e-8 achieves global weighted error ~2.8e-8 (monotone convergence)
                self.assertLess(errs[2], 1e-7)

        # Independent dual-method reference check on small non-holdout Track G cases
        for name in ("g_diag_8", "g_nonnormal_8", "g_reentrant_8"):
            rust = run_bin("verify-fixture", name)
            py = cm.build_g_model(
                family=rust["family"],
                n=rust["n"],
                rate=rust["rate"],
                omega=rust["omega"],
                coupling=rust["coupling"],
                T=rust["T"],
                manufactured=False,
            )
            t_eval = np.linspace(0.0, rust["T"], 11)
            ref = cm.compute_independent_reference(
                py["rhs"],
                py["jac"],
                py["y0"],
                t_eval,
                linear_A=py["L0"] if py["autonomous"] else None,
            )
            self.assertLessEqual(ref["proxy_a001"], 1e-10)

    def test_04_r7_c7_s04_source_and_archived_references(self) -> None:
        raw_gz = REPO_ROOT / "research/structured_routing/S04/actual01/RAW.jsonl.gz"
        archived_refs = {}
        with gzip.open(raw_gz, "rt", encoding="utf-8") as fh:
            for line in fh:
                rec = json.loads(line)
                if rec.get("kind") == "reference":
                    payload = json.loads(rec["stdout"])
                    eps = payload["endpoints"]
                    # endpoints can be a dict keyed by run or list of 3 runs (DOP853 1e-11, 1e-12, Radau 1e-11)
                    if isinstance(eps, dict):
                        vec = eps.get("DOP853-1e-12") or next(iter(eps.values()))
                    else:
                        vec = eps[1]
                    archived_refs[rec["case"]] = np.asarray(vec, dtype=np.float64)

        for cid in ("E2", "W2", "E3", "R3"):
            rust = run_bin("source-s04", cid)
            py = cm.build_cartesian_model(
                shape=rust["shape"],
                contrast=rust["K"],
                D=rust["D"],
                q_scale=rust["q_scale"],
                geometry="dirichlet",
            )
            self.assertTrue(rust["is_banded"])
            self.assertLessEqual(cm.backward_scaled_discrepancy(rust["y0"], py["y0"]), 1e-14)
            dirs = [np.asarray(d, dtype=np.float64) for d in rust["directions"]]
            for probe in rust["probes"]:
                y = np.asarray(probe["y"], dtype=np.float64)
                self.assertLessEqual(
                    cm.backward_scaled_discrepancy(probe["rhs"], py["rhs"](0.0, y)), 1e-14
                )
                for d_vec, jvp_r in zip(dirs, probe["jvps"]):
                    self.assertLessEqual(
                        cm.backward_scaled_discrepancy(jvp_r, py["jvp"](0.0, y, d_vec)), 1e-14
                    )

            # Independent reference check vs S04 archived reference
            ref = cm.compute_independent_reference(
                py["rhs"],
                py["jac"],
                py["y0"],
                [0.0, rust["T"]],
                linear_A=py["A"] if py["linear"] else None,
            )
            self.assertLessEqual(ref["proxy_a001"], 1e-8)
            archived_ref = archived_refs[cid]
            diff_vs_archive = cm.weighted_error(ref["y_ref"][-1], archived_ref, a_k=0.001)
            self.assertLessEqual(diff_vs_archive, 1e-10)


if __name__ == "__main__":
    unittest.main()
