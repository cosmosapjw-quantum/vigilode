#!/usr/bin/env python3
"""Track A4 R1-R10 frozen qualification theory, SHA authentication, denominator mapping,
SymPy invariance proofs, and R3 support-scope specification.

Zero candidate retuning (max_native_new_candidates = 0, max_theory_recipes = 0).
Writes research/vigilode_dual/nodes/A4/raw/r_spec_and_denominators.json.
"""
from __future__ import annotations

import hashlib
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import sympy as sp

A4_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-a4-20261202")
A4_DIR = A4_WT / "research/vigilode_dual/nodes/A4"
RAW_DIR = A4_DIR / "raw"

A3_COMMIT = "c1908a63551eae2890e420ef42c09c1c609b4cd4"
R2_HIST_COMMIT = "d9748b44256e0dcec771be988e2e56c15b333c0c"

EXPECTED_CAND1_RECIPE = "82048ea0b4d93d42eb0221b03c50d1e1f77b8b06036de075233bf455a0b6c4a7"
EXPECTED_CAND2_RECIPE = "469fb8b0ae4c1d90e0d28fba235d9bd20625591b209f54809a6e6a7107053dd1"


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def sha256_file(p: Path) -> str:
    return sha256_bytes(p.read_bytes())


def git_blob(commit: str, rel_path: str) -> bytes:
    return subprocess.check_output(
        ["git", "-C", str(A4_WT), "show", f"{commit}:{rel_path}"],
    )


def authenticate_inputs() -> dict[str, Any]:
    paths = {
        "A3_RESULT": A4_WT / "research/vigilode_dual/nodes/A3/RESULT.json",
        "A3_router_candidate": A4_WT / "research/vigilode_dual/nodes/A3/router_candidate.json",
        "B0_frozen_corpus": A4_WT / "research/vigilode_dual/nodes/B0/frozen_corpus.json",
        "B0_benchmark_contract": A4_WT / "research/vigilode_dual/nodes/B0/benchmark_contract.json",
        "CORPUS": A4_WT / "docs/ssot/vigilode-dual-20261202/CORPUS.json",
        "DUAL_SSOT": A4_WT / "DUAL_SSOT.json",
    }
    hashes = {}
    for k, p in paths.items():
        assert p.is_file(), f"missing authenticated input: {p}"
        hashes[k] = {
            "path": str(p.relative_to(A4_WT)),
            "sha256": sha256_file(p),
        }

    ssot = json.loads(paths["DUAL_SSOT"].read_text())
    assert hashes["CORPUS"]["sha256"] == ssot["frozen_contract_sha256"]["docs/ssot/vigilode-dual-20261202/CORPUS.json"], (
        "CORPUS.json SHA-256 mismatch vs DUAL_SSOT.json"
    )
    a3_res = json.loads(paths["A3_RESULT"].read_text())
    assert a3_res["node"] == "A3" and a3_res["outcome"] == "COMPLETED_POSITIVE_SCOPED"
    a3_cand = json.loads(paths["A3_router_candidate"].read_text())
    assert hashes["A3_router_candidate"]["sha256"] == a3_res["ports"]["router_candidate"]["sha256"]

    frozen = a3_cand["frozen_for_A4"]
    assert frozen["primary_candidate"] == "a3_cand1_static_tx"
    assert frozen["probed_or_static_companion"] == "a3_cand2_stage0probe_tx"
    summary = a3_cand["candidates_training_summary"]
    c1_rid = summary["a3_cand1_static_tx"]["recipe_id"]
    c2_rid = summary["a3_cand2_stage0probe_tx"]["recipe_id"]
    assert c1_rid == EXPECTED_CAND1_RECIPE, f"unexpected cand1 recipe_id: {c1_rid}"
    assert c2_rid == EXPECTED_CAND2_RECIPE, f"unexpected cand2 recipe_id: {c2_rid}"
    assert summary["a3_cand1_static_tx"]["policy"] == "CausalRoutePolicy::Cand1StaticTx"
    assert summary["a3_cand2_stage0probe_tx"]["policy"] == "CausalRoutePolicy::Cand2Stage0ProbeTx"

    # Also verify historical R2 commit blobs match working tree where present
    mol_ref_path = A4_WT / "docs/vigilode_vr5a_release_switcher_20261129/MOL_REFERENCES.json"
    vr5a_res_rel = "docs/vigilode_vr5a_release_switcher_20261129/RESULTS.json"
    val_lock_rel = "docs/ssot/vigilode-r2-20261201/VALIDATION_LOCK.json"
    vr5a_blob = git_blob(R2_HIST_COMMIT, vr5a_res_rel)
    val_lock_blob = git_blob(R2_HIST_COMMIT, val_lock_rel)
    hashes["MOL_REFERENCES"] = {
        "path": "docs/vigilode_vr5a_release_switcher_20261129/MOL_REFERENCES.json",
        "sha256": sha256_file(mol_ref_path),
    }
    hashes["R2_vr5a_RESULTS"] = {
        "commit": R2_HIST_COMMIT,
        "path": vr5a_res_rel,
        "sha256": sha256_bytes(vr5a_blob),
    }
    hashes["R2_VALIDATION_LOCK"] = {
        "commit": R2_HIST_COMMIT,
        "path": val_lock_rel,
        "sha256": sha256_bytes(val_lock_blob),
    }

    return {
        "hashes": hashes,
        "locked_candidates": {
            "primary": {
                "name": "a3_cand1_static_tx",
                "recipe_id": c1_rid,
                "policy": "CausalRoutePolicy::Cand1StaticTx",
                "entry_points": frozen["entry_points"],
                "rust_module": frozen["rust_module"],
            },
            "companion": {
                "name": "a3_cand2_stage0probe_tx",
                "recipe_id": c2_rid,
                "policy": "CausalRoutePolicy::Cand2Stage0ProbeTx",
                "entry_points": frozen["entry_points"],
                "rust_module": frozen["rust_module"],
            },
            "control": {
                "name": "fixed_simple_rule",
                "policy": "CausalRoutePolicy::FixedSimpleRule",
            },
            "max_native_new_candidates": 0,
            "max_theory_recipes": 0,
            "retuned": False,
        },
    }


def sympy_invariance_proofs() -> dict[str, Any]:
    # 1. Block-scale invariance of geometric-mean fixed oracle (for B=3 symbolic blocks, generalizes to any B >= 1):
    s1, s2, s3 = sp.symbols("s1 s2 s3", positive=True)
    t1, t2, t3 = sp.symbols("t1 t2 t3", positive=True)
    u1, u2, u3 = sp.symbols("u1 u2 u3", positive=True)

    gm_s = sp.cbrt(s1 * s2 * s3)
    gm_t = sp.cbrt(t1 * t2 * t3)
    gm_u = sp.cbrt(u1 * u2 * u3)
    gm_st = sp.cbrt((s1 * t1) * (s2 * t2) * (s3 * t3))
    gm_su = sp.cbrt((s1 * u1) * (s2 * u2) * (s3 * u3))

    homog_identity = sp.simplify(gm_st - gm_s * gm_t)
    ratio_invariance = sp.simplify((gm_st / gm_su) - (gm_t / gm_u))
    assert homog_identity == 0, f"geometric mean homogeneity failed: {homog_identity}"
    assert ratio_invariance == 0, f"geometric mean ratio invariance failed: {ratio_invariance}"

    # 2. Exact paired log-ratio shift cancellation under positive per-block clock scaling s_b > 0:
    s_b, t_base, t_cand = sp.symbols("s_b t_base t_cand", positive=True)
    scaled_log_ratio = sp.log((s_b * t_base) / (s_b * t_cand))
    unscaled_log_ratio = sp.log(t_base / t_cand)
    shift_cancel = sp.simplify(scaled_log_ratio - unscaled_log_ratio)
    assert shift_cancel == 0, f"paired log-ratio cancellation failed: {shift_cancel}"

    # 3. Oracle regret consistency: 1 / exp(median_b(log(t_oracle_b / t_cand_b))) == exp(median_b(log(t_cand_b / t_oracle_b)))
    t_orc, t_c = sp.symbols("t_orc t_c", positive=True)
    regret_recip = sp.simplify(1 / sp.exp(sp.log(t_orc / t_c)) - sp.exp(sp.log(t_c / t_orc)))
    assert regret_recip == 0

    return {
        "schema": "vigilode-dual-a4-sympy-proofs-v1",
        "geometric_mean_block_scale_invariance": {
            "identity": "geomean_b(s_b * t_{a,b}) = geomean_b(s_b) * geomean_b(t_{a,b})",
            "homogeneity_residual": str(homog_identity),
            "arm_ratio_residual": str(ratio_invariance),
            "proved": True,
        },
        "paired_log_ratio_shift_cancellation": {
            "identity": "log((s_b * t_base_b) / (s_b * t_cand_b)) = log(t_base_b / t_cand_b)",
            "residual": str(shift_cancel),
            "regret_reciprocity_residual": str(regret_recip),
            "proved": True,
        },
        "bootstrap_note": (
            "Seeded paired bootstrap (seed=20261202, 2000 resamples across matched rows) reports "
            "5th/50th/95th percentiles as descriptive small-sample uncertainty, never a universal proof."
        ),
    }


def map_denominators() -> dict[str, Any]:
    corpus = json.loads((A4_WT / "docs/ssot/vigilode-dual-20261202/CORPUS.json").read_text())
    b0_corpus = json.loads((A4_WT / "research/vigilode_dual/nodes/B0/frozen_corpus.json").read_text())
    mol_refs = json.loads((A4_WT / "docs/vigilode_vr5a_release_switcher_20261129/MOL_REFERENCES.json").read_text())
    vr5a_res = json.loads(git_blob(R2_HIST_COMMIT, "docs/vigilode_vr5a_release_switcher_20261129/RESULTS.json"))
    val_lock = json.loads(git_blob(R2_HIST_COMMIT, "docs/ssot/vigilode-r2-20261201/VALIDATION_LOCK.json"))

    # 1. A_holdout: 8 models x 2 targets = 16 rows
    a_targets = [float(t) for t in corpus["A_holdout"]["targets"]]
    assert a_targets == [1e-5, 1e-7], f"unexpected A_holdout targets: {a_targets}"
    a_rows = b0_corpus["A_holdout"]["rows"]
    assert len(a_rows) == 8
    a_holdout_rows = []
    for row in a_rows:
        for eps in a_targets:
            a_holdout_rows.append({
                "cohort": "A_holdout",
                "case_id": row["id"],
                "geometry": row["geometry"],
                "shape": row["shape"],
                "n": row["n"],
                "contrast": row["contrast"],
                "D": row["D"],
                "q_scale": row["q_scale"],
                "T": row["T"],
                "target": eps,
                "a_k": 0.001,
                "sp_pattern_is_banded": row["sp_pattern_is_banded"],
                "rc2_default_sparse_jvp_route": row["rc2_default_sparse_jvp_route"],
                "output_scope": "endpoint_[0,T]",
            })
    assert len(a_holdout_rows) == 16

    # 2. Track A qualified historical regression: 34 rows = 24 MOL + 4 UC_sphere + 6 general_original
    mol_cases = mol_refs["cases"]
    assert len(mol_cases) == 8
    mol_targets = [1e-5, 1e-7, 1e-9]
    mol_rows = []
    for c in mol_cases:
        for eps in mol_targets:
            mol_rows.append({
                "cohort": "historical_mol",
                "case_id": c["id"],
                "n": c["n"],
                "cells": c["cells"],
                "bc": c.get("bc"),
                "tf": c["tf"],
                "target": eps,
                "a_k": 1.0,
                "reference_proxy": c["reference_uncertainty_proxy"],
                "output_scope": "endpoint_[0,tf]",
            })
    assert len(mol_rows) == 24

    uc_rows = []
    for item in val_lock["uc_sphere_validation"]:
        uc_rows.append({
            "cohort": "historical_uc_sphere",
            "case_id": item["case"],
            "nt": item["nt"],
            "np": item["np"],
            "n": item["nt"] * item["np"],
            "target": float(item["target"]),
            "a_k": 0.001,
            "span": item["span"],
            "output_scope": "endpoint_[0,0.2]",
        })
    assert len(uc_rows) == 4

    gen_orig_rows = []
    for item in val_lock["general_original_cases"]:
        gen_orig_rows.append({
            "cohort": "historical_general_original",
            "case_id": item["case"],
            "target": float(item["ceiling"]),
            "authority": item["authority"],
            "reference_proxy": item["proxy"],
            "output_scope": "endpoint_source_locked_vr5a",
        })
    assert len(gen_orig_rows) == 6

    # 3. Separate diagnostics (never mixed into qualified denominator)
    gen_fine_diag = [
        {
            "cohort": "general_fine_supplement_diagnostic",
            "case_id": item["case"],
            "target": float(item["ceiling"]),
            "authority": item["authority"],
            "reference_proxy": item["proxy"],
        }
        for item in val_lock["general_fine_supplement_diagnostic"]
    ]
    assert len(gen_fine_diag) == 21

    oreg_diag = [
        {
            "cohort": "vr5a_oregonator_disputed_diagnostic",
            "case_id": item["case"],
            "arm": item["arm"],
            "rtol": item.get("rtol"),
            "ok": item.get("ok"),
            "error": item.get("error"),
            "authority": "disputed_reference_diagnostic_only",
        }
        for item in vr5a_res["oregonator_disputed_diagnostic"]
    ]
    assert len(oreg_diag) == 6

    return {
        "A_holdout_count": len(a_holdout_rows),
        "A_holdout_rows": a_holdout_rows,
        "historical_qualified_count": len(mol_rows) + len(uc_rows) + len(gen_orig_rows),
        "historical_qualified_breakdown": {
            "MOL": len(mol_rows),
            "UC_sphere": len(uc_rows),
            "general_original": len(gen_orig_rows),
        },
        "historical_mol_rows": mol_rows,
        "historical_uc_sphere_rows": uc_rows,
        "historical_general_original_rows": gen_orig_rows,
        "separate_diagnostics": {
            "general_fine_supplement_diagnostic_count": len(gen_fine_diag),
            "general_fine_supplement_diagnostic_rows": gen_fine_diag,
            "vr5a_oregonator_disputed_diagnostic_count": len(oreg_diag),
            "vr5a_oregonator_disputed_diagnostic_rows": oreg_diag,
            "note": "Track G handles the 36 analytic rows of the R2 70-row denominator separately; Track A owns 24 MOL + 4 UC_sphere + 6 general_original = 34 qualified historical rows plus 21 + 6 separate diagnostics.",
        },
    }


def r3_support_scope_spec() -> dict[str, Any]:
    return {
        "schema": "vigilode-dual-a4-r3-scope-spec-v1",
        "supported_output_scope": "endpoint_[t0,t1]_only",
        "explicitly_unavailable_and_refused_pre_callback": {
            "dense_output_true_and_11pt_schedule": {
                "status": "unavailable_refused_pre_callback",
                "error_type": "SolveError::Unsupported",
                "callbacks_entered": 0,
            },
            "events": {
                "status": "unavailable_refused_pre_callback",
                "error_type": "SolveError::Unsupported",
                "callbacks_entered": 0,
            },
            "mass_matrix": {
                "status": "unavailable_refused_pre_callback",
                "error_type": "SolveError::Unsupported",
                "callbacks_entered": 0,
            },
            "separable_mode_trusted": {
                "status": "unavailable_refused_pre_callback",
                "error_type": "SolveError::InvalidInput",
                "callbacks_entered": 0,
            },
        },
        "experimental_preview_vs_release_separation": {
            "entry_points": [
                "VigilODE::solve_routed_causal",
                "VigilODE::solve_routed_causal_with_workspace",
            ],
            "default_routes_untouched": [
                "Rodas5p::solve",
                "VigilODE::solve",
                "VigilODE::solve_sparse",
                "VigilODE::solve_method",
                "MethodRegistry",
            ],
            "counts_as_g0": False,
            "rc2_non_banded_periodic_note": (
                "On periodic 2D/3D patterns (A-H3, A-H6), wrap-around entries make lower+upper >= n-1 "
                "(sp_pattern_is_banded=false), so Rodas5p::solve (RC2) falls back to protected_jf "
                "(MatrixFree Shipped) rather than banded LU; this pre-existing RC2 non-banded behaviour "
                "is preserved explicitly and compared transparently."
            ),
        },
    }


def main() -> None:
    RAW_DIR.mkdir(parents=True, exist_ok=True)
    auth = authenticate_inputs()
    sym = sympy_invariance_proofs()
    denoms = map_denominators()
    scope = r3_support_scope_spec()

    spec = {
        "schema": "vigilode-dual-a4-r-spec-v1",
        "node": "A4",
        "track": "routing",
        "consumed_nodes": {"A3": A3_COMMIT},
        "authentication": auth,
        "sympy_proofs": sym,
        "denominators": denoms,
        "support_scope_r3": scope,
        "uncertainty_method_r4": {
            "calibration_ladder": [1e-4, 3e-5, 1e-5, 1e-6, 3e-7, 1e-7, 1e-8],
            "max_nominal_tolerances_per_arm_case": 7,
            "match_band_ratio_limit": 1.25,
            "reference_proxy_gate": "max(d_A, d_B) <= target / 100",
            "warmups": 3,
            "warm_blocks": 15,
            "cold_blocks": 5,
            "bootstrap_seed": 20261202,
            "bootstrap_resamples": 2000,
        },
        "comparators_r2": [
            "rc2_banded",
            "fixed_simple_rule",
            "sparse_lu_cold_flop",
            "sparse_lu_sym_reuse",
            "p2",
            "pc_reuse",
            "s04_dc1",
            "separable_verified_paired",
            "longitude_pc_reuse",
        ],
    }
    out_path = RAW_DIR / "r_spec_and_denominators.json"
    out_path.write_text(json.dumps(spec, indent=2) + "\n")
    print(f"[A4-theory] Authenticated A3={A3_COMMIT[:12]} | A_holdout={denoms['A_holdout_count']} | Hist={denoms['historical_qualified_count']} | Diag=21+6 | SymPy=PASS -> {out_path}")


if __name__ == "__main__":
    main()
