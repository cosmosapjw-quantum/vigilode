#!/usr/bin/env python3
"""G4 R1-R10 specification lock, SHA-256 authentication, SymPy N13 verification, and exact denominators."""
from __future__ import annotations

import hashlib
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import sympy as sp

G4_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-g4-20261202")
G4_RAW = G4_WT / "research/vigilode_dual/nodes/G4/raw"
G4_RAW.mkdir(parents=True, exist_ok=True)

sys.path.insert(0, str(G4_WT / "tools/mathharness_vigilode"))
from mathharness_vigilode.search import recipe_id  # noqa: E402

SCOPE_LOCK_COMMIT = "8985ad6299ef34ca155b693302e801f69112b8ec"
SCOPE_LOCK_PATH = "research/generic_vectorized_jf_v1/00_SCOPE_LOCK_KO.md"

EXPECTED_CAND2_ID = "b8d5271f960d61cbb9591f0a18b9844b3d4891985bb81fef062c4b448820dbfb"
EXPECTED_CAND1_ID = "f23f983f77bf79b2105a7fdc32da5b97ee1a1e54027c47f82b9cc533b9935df5"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(p: Path) -> str:
    return sha256_bytes(p.read_bytes())


def authenticate_inputs() -> dict[str, str]:
    rel_paths = [
        "research/vigilode_dual/nodes/G3/RESULT.json",
        "research/vigilode_dual/nodes/G3/g0_candidate.json",
        "research/vigilode_dual/nodes/B0/frozen_corpus.json",
        "research/vigilode_dual/nodes/B0/benchmark_contract.json",
        "docs/ssot/vigilode-dual-20261202/CORPUS.json",
        "DUAL_SSOT.json",
    ]
    hashes: dict[str, str] = {}
    for rel in rel_paths:
        p = G4_WT / rel
        if not p.is_file():
            raise FileNotFoundError(f"required frozen input missing: {p}")
        hashes[rel] = sha256_file(p)

    ssot = json.loads((G4_WT / "DUAL_SSOT.json").read_text())
    corpus_rel = "docs/ssot/vigilode-dual-20261202/CORPUS.json"
    assert ssot["frozen_contract_sha256"][corpus_rel] == hashes[corpus_rel], "CORPUS.json sha256 mismatch vs DUAL_SSOT.json"

    b0_corpus = json.loads((G4_WT / "research/vigilode_dual/nodes/B0/frozen_corpus.json").read_text())
    assert b0_corpus["ssot_corpus_sha256"] == hashes[corpus_rel], "B0 frozen_corpus ssot_corpus_sha256 mismatch"

    g3_res = json.loads((G4_WT / "research/vigilode_dual/nodes/G3/RESULT.json").read_text())
    assert g3_res["ports"]["g0_candidate"]["sha256"] == hashes["research/vigilode_dual/nodes/G3/g0_candidate.json"], (
        "G3 RESULT.json g0_candidate sha256 mismatch"
    )
    return hashes


def recover_original_g0_spec() -> dict[str, Any]:
    blob = subprocess.check_output(
        ["git", "-C", str(G4_WT), "show", f"{SCOPE_LOCK_COMMIT}:{SCOPE_LOCK_PATH}"],
        text=False,
    )
    text = blob.decode("utf-8")
    # Verify key numeric clauses exist in original 2026-08-11 scope lock
    for needle in ["2026-08-11", "explicit Jacobian builds", "Newton iterations", "<= 8", "<= 6", "<= 0.10", ">= 4.8", ">= 1.15", "<= 1.2"]:
        assert needle in text, f"missing expected clause {needle!r} in 00_SCOPE_LOCK_KO.md"

    return {
        "source_commit": SCOPE_LOCK_COMMIT,
        "source_path": SCOPE_LOCK_PATH,
        "blob_sha256": sha256_bytes(blob),
        "date": "2026-08-11",
        "baseline_arm": "protected_jf",
        "criteria": [
            {"id": "G0-1", "metric": "explicit_jacobian", "op": "==", "threshold": 0, "tier": "mandatory"},
            {"id": "G0-2", "metric": "newton_iterations", "op": "==", "threshold": 0, "tier": "mandatory"},
            {"id": "G0-3", "metric": "depth_median", "op": "<=", "threshold": 8, "preferred": "< 8", "tier": "mandatory"},
            {"id": "G0-4", "metric": "depth_p95", "op": "<=", "threshold": 6, "tier": "target"},
            {"id": "G0-5", "metric": "fallback_fraction", "op": "<=", "threshold": 0.10, "tier": "mandatory"},
            {"id": "G0-6", "metric": "observed_global_order", "op": ">=", "threshold": 4.8, "tier": "mandatory"},
            {"id": "G0-7", "metric": "median_wall_speedup_vs_protected_jf", "op": ">=", "threshold": 1.15, "tier": "mandatory"},
            {"id": "G0-8", "metric": "accepted_steps_ratio_vs_protected_jf", "op": "<=", "threshold": 1.20, "tier": "mandatory"},
        ],
    }


def lock_frozen_g3_candidates() -> dict[str, Any]:
    g0_cand = json.loads((G4_WT / "research/vigilode_dual/nodes/G3/g0_candidate.json").read_text())
    frozen = g0_cand["frozen_g4_candidate"]
    assert frozen["id"] == "g3_cand2_composite_fastlane"
    assert frozen["recipe_id"] == EXPECTED_CAND2_ID
    comp = frozen["companion_single_method_variant"]
    assert comp["id"] == "g3_cand1_current_w_poly"
    assert comp["recipe_id"] == EXPECTED_CAND1_ID

    selected = {s["implementation"]: s for s in g0_cand["mathharness_budgeted_selection"]["selected"]}
    assert recipe_id(selected["g3_cand2_composite_fastlane"]["recipe"]) == EXPECTED_CAND2_ID
    assert recipe_id(selected["g3_cand1_current_w_poly"]["recipe"]) == EXPECTED_CAND1_ID

    return {
        "max_native_new_candidates": 0,
        "max_theory_recipes": 0,
        "zero_retuning_verified": True,
        "primary_candidate": {
            "id": "g3_cand2_composite_fastlane",
            "recipe_id": EXPECTED_CAND2_ID,
            "recipe": selected["g3_cand2_composite_fastlane"]["recipe"],
            "rust_entry_point": frozen["rust_entry_point"],
        },
        "companion_single_method": {
            "id": "g3_cand1_current_w_poly",
            "recipe_id": EXPECTED_CAND1_ID,
            "recipe": selected["g3_cand1_current_w_poly"]["recipe"],
            "rust_entry_point": "Rodas5pMfFastWorkspace::set_g3_current_w",
        },
    }


def verify_n13_analytic_sympy() -> list[dict[str, Any]]:
    t = sp.Symbol("t", real=True)
    lams = [sp.Integer(1), sp.Integer(10), sp.Integer(100), sp.Integer(1000)]
    results: list[dict[str, Any]] = []

    for pid in range(1, 13):
        if pid in (1, 2, 3, 4):
            n = {1: 1, 2: 2, 3: 4, 4: 8}[pid]
            family = "diagonal_linear"
            y0_exact = [sp.Rational(1, i + 1) for i in range(n)]
            y_exact = [
                sp.Rational(1, i + 2)
                + sp.Rational(1, (i + 1) * (i + 2)) * sp.exp(-lams[i % 4] * t)
                for i in range(n)
            ]
            rhs = [
                -lams[i % 4] * y_exact[i] + sp.Rational(lams[i % 4], i + 2)
                for i in range(n)
            ]
        elif pid in (5, 6, 7, 8):
            n, k = {5: (2, 4), 6: (2, 16), 7: (4, 4), 8: (8, 2)}[pid]
            family = "jordan_nonnormal"
            y0_exact = [sp.Integer(0)] * (n - 1) + [sp.Integer(1)]
            y_exact = [
                sp.exp(-t) * ((sp.Integer(k) * t) ** (n - 1 - i)) / sp.factorial(n - 1 - i)
                for i in range(n)
            ]
            rhs = [
                -y_exact[i] + (sp.Integer(k) * y_exact[i + 1] if i + 1 < n else sp.Integer(0))
                for i in range(n)
            ]
        else:
            n = {9: 1, 10: 2, 11: 4, 12: 8}[pid]
            family = "riccati_quadratic"
            y0_exact = [sp.Rational(1, 4 * (i + 1)) for i in range(n)]
            y_exact = [
                lams[i % 4] / (sp.Integer(1) + (4 * (i + 1) * lams[i % 4] - 1) * sp.exp(lams[i % 4] * t))
                for i in range(n)
            ]
            rhs = [-lams[i % 4] * y_exact[i] + y_exact[i] ** 2 for i in range(n)]

        ode_residuals = [sp.simplify(sp.diff(y_exact[i], t) - rhs[i]) for i in range(n)]
        ic_residuals = [sp.simplify(y_exact[i].subs(t, 0) - y0_exact[i]) for i in range(n)]
        assert all(r == 0 for r in ode_residuals), f"P{pid} ODE residual nonzero: {ode_residuals}"
        assert all(r == 0 for r in ic_residuals), f"P{pid} IC residual nonzero: {ic_residuals}"

        results.append({
            "case_id": f"P{pid}",
            "n": n,
            "family": family,
            "ode_residual_zero": True,
            "initial_condition_zero": True,
            "exact_t_expr": [str(expr) for expr in y_exact],
        })
    return results


def build_denominators() -> dict[str, Any]:
    b0_corpus = json.loads((G4_WT / "research/vigilode_dual/nodes/B0/frozen_corpus.json").read_text())
    g_rows = b0_corpus["G_holdout"]["rows"]
    g_targets = b0_corpus["G_holdout"]["targets"]
    assert len(g_rows) == 12 and g_targets == [1e-4, 1e-6, 1e-8]

    g_holdout_rows = [
        {
            "case_id": r["id"],
            "family": r["family"],
            "n": r["n"],
            "T": r["T"],
            "autonomous": r["autonomous"],
            "target": tgt,
            "schedule": "uniform11",
        }
        for r in g_rows
        for tgt in g_targets
    ]
    g_endpoint_diag = [
        {"case_id": r["id"], "target": 1e-6, "schedule": "endpoint"}
        for r in g_rows
    ]
    analytic_hist_rows = [
        {
            "case_id": f"P{pid}",
            "target": tgt,
            "metrics": ["n13_endpoint_abs_inf", "uniform11_a001"],
        }
        for pid in range(1, 13)
        for tgt in [1e-4, 1e-6, 1e-8]
    ]
    ig3_rows = [
        {"case_id": cid, "target": tgt, "schedule": "endpoint", "metric": "endpoint_l2_error"}
        for cid in ["IG3_QUADRATIC", "IG3_COMPLEX_DAHLQUIST", "IG3_OSC_PR", "IG3_ADV_DIFF"]
        for tgt in [1e-3, 1e-5, 1e-7]
    ]
    return {
        "G_holdout": {
            "count": len(g_holdout_rows),
            "cases": 12,
            "targets": g_targets,
            "primary_schedule": "uniform11",
            "rows": g_holdout_rows,
            "endpoint_diagnostic_count": len(g_endpoint_diag),
            "endpoint_diagnostic_rows": g_endpoint_diag,
        },
        "historical_analytic_regression": {
            "count": len(analytic_hist_rows),
            "cases": 12,
            "targets": [1e-4, 1e-6, 1e-8],
            "rows": analytic_hist_rows,
        },
        "internal_g3_suite": {
            "count": len(ig3_rows),
            "cases": 4,
            "targets": [1e-3, 1e-5, 1e-7],
            "rows": ig3_rows,
        },
        "original_external_generic_holdout": {
            "status": "ISOLATED_UNREAD_PER_HOLDOUT_HYGIENE",
            "original_G0_status": "NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED",
            "substitution_allowed": False,
            "reason": "G4 R10/C9 and HOLDOUT_HYGIENE forbid reading isolated external reference_v2 holdout artifacts; new 36 G_holdout rows are independent new qualification evidence and cannot substitute for the original cohort.",
        },
    }


def main() -> None:
    hashes = authenticate_inputs()
    g0_spec = recover_original_g0_spec()
    frozen_cands = lock_frozen_g3_candidates()
    sympy_n13 = verify_n13_analytic_sympy()
    denoms = build_denominators()

    out = {
        "schema": "VIGILODE-DUAL-G4-r_spec_and_denominators-v1",
        "node": "G4",
        "track": "g0",
        "authenticated_input_sha256": hashes,
        "original_G0_spec": g0_spec,
        "frozen_candidates": frozen_cands,
        "sympy_n13_verification": {
            "verified_count": len(sympy_n13),
            "all_ode_residuals_zero": all(x["ode_residual_zero"] for x in sympy_n13),
            "all_ic_residuals_zero": all(x["initial_condition_zero"] for x in sympy_n13),
            "cases": sympy_n13,
        },
        "denominators": denoms,
    }
    out_path = G4_RAW / "r_spec_and_denominators.json"
    out_path.write_text(json.dumps(out, indent=2) + "\n")
    print(json.dumps({
        "status": "G4_THEORY_OK",
        "out_path": str(out_path),
        "g_holdout_rows": denoms["G_holdout"]["count"],
        "historical_analytic_rows": denoms["historical_analytic_regression"]["count"],
        "internal_g3_rows": denoms["internal_g3_suite"]["count"],
        "sympy_n13_verified": len(sympy_n13),
        "original_G0_status": denoms["original_external_generic_holdout"]["original_G0_status"],
    }, indent=2))


if __name__ == "__main__":
    main()
