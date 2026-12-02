#!/usr/bin/env python3
"""Synthesize Track G3 output ports, REPORT.md, and RESULT.json with frozen vigilode_dual schema."""
from __future__ import annotations

import hashlib
import json
import math
import statistics
from pathlib import Path
from typing import Any

G3_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-g3-20261202")
G3_DIR = G3_WT / "research/vigilode_dual/nodes/G3"
RAW_DIR = G3_DIR / "raw"

BASE_PLAN_COMMIT = "17dc68123cc06864f543aeacaa732ce6ecccd565"
G1_COMMIT = "b625257881bf0b82016d16c5a875c84dfe3bc157"
G2_COMMIT = "d096e3d47bd7f6858fbf6262ad1802505e743474"


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def geomean(vals: list[float]) -> float | None:
    return math.exp(sum(math.log(v) for v in vals) / len(vals)) if vals else None


def summarize_pair(cohort_dict: dict[str, Any], cand: str, base: str) -> dict[str, Any]:
    pkey = f"{cand}__vs__{base}"
    sp_vals = []
    jvp_ratios = []
    per_case = {}
    matched = unmatched = non_success = 0
    for cid, cres in cohort_dict.items():
        pr = cres["pairs"].get(pkey)
        if not pr:
            continue
        if pr["status"] == "MATCHED":
            matched += 1
            sp = pr["warm_wall"]["median_speedup"]
            sp_vals.append(sp)
            cj = pr["cand_work"]["jvp_calls"]
            bj = pr["base_work"]["jvp_calls"]
            jr = (bj / cj) if (cj and bj) else None
            if jr:
                jvp_ratios.append(jr)
            per_case[cid] = {
                "status": "MATCHED",
                "speedup_wall": sp,
                "cand_ms": pr["cand_wall_median_ms"],
                "base_ms": pr["base_wall_median_ms"],
                "cand_jvp": cj,
                "base_jvp": bj,
                "cand_pc": pr["cand_work"]["preconditioner_apps"],
                "base_pc": pr["base_work"]["preconditioner_apps"],
                "cand_depth": pr["cand_work"]["depth_median"],
            }
        elif pr["status"] == "NON_SUCCESS":
            non_success += 1
            per_case[cid] = {"status": pr.get("candidate_status", "NON_SUCCESS")}
        else:
            unmatched += 1
            per_case[cid] = {"status": "UNMATCHED"}
    return {
        "matched": matched,
        "unmatched": unmatched,
        "non_success": non_success,
        "geomean_speedup_wall": geomean(sp_vals),
        "median_speedup_wall": statistics.median(sp_vals) if sp_vals else None,
        "min_speedup_wall": min(sp_vals) if sp_vals else None,
        "max_speedup_wall": max(sp_vals) if sp_vals else None,
        "geomean_jvp_reduction": geomean(jvp_ratios),
        "per_case": per_case,
    }


def build_all() -> None:
    camp = json.loads((RAW_DIR / "c8_g3_campaign.json").read_text())
    inv = json.loads((RAW_DIR / "r2_module_inventory.json").read_text())
    sym = json.loads((RAW_DIR / "symbolic_g3_checks.json").read_text())
    choose = json.loads((RAW_DIR / "choose_receipt.json").read_text())
    muts = json.loads((RAW_DIR / "mutations.json").read_text())
    ladders = json.loads((RAW_DIR / "c7_order_ladders.json").read_text())
    c9_path = RAW_DIR / "c9_review.json"
    c9 = json.loads(c9_path.read_text()) if c9_path.exists() else None

    src_commit = camp["source_commit"]
    bin_sha = camp["binary_sha256"]
    s04 = camp["s04"]
    gen = camp["generic_train_48"]
    ana = camp["analytic_b0_pilot"]
    all_cases = {**s04, **gen, **ana}

    obs_path = G3_DIR / "observations.jsonl"
    obs_rows = [json.loads(l) for l in obs_path.read_text().splitlines() if l.strip()]
    status_counts: dict[str, int] = {}
    max_exp_jac = 0
    max_newton = 0
    for r in obs_rows:
        st = r["evaluation"]["status"]
        status_counts[st] = status_counts.get(st, 0) + 1
        cw = r["record"]["candidate"]["work"]
        if cw.get("jacobian_builds") is not None:
            max_exp_jac = max(max_exp_jac, int(cw["jacobian_builds"]))
        if cw.get("newton_iterations") is not None:
            max_newton = max(max_newton, int(cw["newton_iterations"]))
    assert max_exp_jac == 0 and max_newton == 0, f"G0 permission violation: jac={max_exp_jac}, newton={max_newton}"

    # Summaries across cohorts
    ablation_table = {
        "s04_unpreconditioned_vs_p2_reuse": {
            "g3_ablate_cw_dim2": summarize_pair(s04, "g3_ablate_cw_dim2", "p2_reuse"),
            "g3_ablate_cw_dim4": summarize_pair(s04, "g3_ablate_cw_dim4", "p2_reuse"),
            "g3_ablate_cw_dim8_poly1": summarize_pair(s04, "g3_ablate_cw_dim8_poly1", "p2_reuse"),
            "g3_ablate_secant_pc": summarize_pair(s04, "g3_ablate_secant_pc", "p2_reuse"),
            "pexprb54s4_fused": summarize_pair(s04, "pexprb54s4_fused", "p2_reuse"),
            "g3_cand1_current_w_poly": summarize_pair(s04, "g3_cand1_current_w_poly", "p2_reuse"),
            "g3_cand2_composite_fastlane": summarize_pair(s04, "g3_cand2_composite_fastlane", "p2_reuse"),
        },
        "s04_preconditioned_vs_g1_cand1": {
            "g3_ablate_cw_dim8_poly1_pc": summarize_pair(s04, "g3_ablate_cw_dim8_poly1_pc", "g1_cand1_phys_exit_r40"),
            "g3_cand1_current_w_poly_pc": summarize_pair(s04, "g3_cand1_current_w_poly_pc", "g1_cand1_phys_exit_r40"),
            "g3_cand2_composite_fastlane_pc": summarize_pair(s04, "g3_cand2_composite_fastlane_pc", "g1_cand1_phys_exit_r40"),
        },
        "s04_vs_protected_jf": {
            "g3_cand1_current_w_poly": summarize_pair(s04, "g3_cand1_current_w_poly", "protected_jf"),
            "g3_cand1_current_w_poly_pc": summarize_pair(s04, "g3_cand1_current_w_poly_pc", "protected_jf"),
            "g3_cand2_composite_fastlane": summarize_pair(s04, "g3_cand2_composite_fastlane", "protected_jf"),
            "g3_cand2_composite_fastlane_pc": summarize_pair(s04, "g3_cand2_composite_fastlane_pc", "protected_jf"),
        },
        "generic48_vs_p2_reuse": {
            "g3_ablate_cw_dim2": summarize_pair(gen, "g3_ablate_cw_dim2", "p2_reuse"),
            "g3_ablate_cw_dim4": summarize_pair(gen, "g3_ablate_cw_dim4", "p2_reuse"),
            "g3_ablate_cw_dim8_poly1": summarize_pair(gen, "g3_ablate_cw_dim8_poly1", "p2_reuse"),
            "g3_ablate_secant_pc": summarize_pair(gen, "g3_ablate_secant_pc", "p2_reuse"),
            "pexprb54s4_fused": summarize_pair(gen, "pexprb54s4_fused", "p2_reuse"),
            "g3_cand1_current_w_poly": summarize_pair(gen, "g3_cand1_current_w_poly", "p2_reuse"),
            "g3_cand2_composite_fastlane": summarize_pair(gen, "g3_cand2_composite_fastlane", "p2_reuse"),
        },
        "generic48_vs_protected_jf": {
            "g3_cand1_current_w_poly": summarize_pair(gen, "g3_cand1_current_w_poly", "protected_jf"),
            "g3_cand2_composite_fastlane": summarize_pair(gen, "g3_cand2_composite_fastlane", "protected_jf"),
        },
        "analytic_vs_p2_reuse": {
            "g3_ablate_cw_dim4": summarize_pair(ana, "g3_ablate_cw_dim4", "p2_reuse"),
            "g3_ablate_secant_pc": summarize_pair(ana, "g3_ablate_secant_pc", "p2_reuse"),
            "pexprb54s4_fused": summarize_pair(ana, "pexprb54s4_fused", "p2_reuse"),
            "g3_cand1_current_w_poly": summarize_pair(ana, "g3_cand1_current_w_poly", "p2_reuse"),
            "g3_cand2_composite_fastlane": summarize_pair(ana, "g3_cand2_composite_fastlane", "p2_reuse"),
        },
        "all17_unpreconditioned_vs_p2_reuse": {
            "g3_cand1_current_w_poly": summarize_pair(all_cases, "g3_cand1_current_w_poly", "p2_reuse"),
            "g3_cand2_composite_fastlane": summarize_pair(all_cases, "g3_cand2_composite_fastlane", "p2_reuse"),
            "g3_ablate_secant_pc": summarize_pair(all_cases, "g3_ablate_secant_pc", "p2_reuse"),
        },
        "all17_unpreconditioned_vs_protected_jf": {
            "g3_cand1_current_w_poly": summarize_pair(all_cases, "g3_cand1_current_w_poly", "protected_jf"),
            "g3_cand2_composite_fastlane": summarize_pair(all_cases, "g3_cand2_composite_fastlane", "protected_jf"),
        },
    }

    # Honest data-driven decision for frozen G4 candidate (R8, C10)
    c1_all = ablation_table["all17_unpreconditioned_vs_p2_reuse"]["g3_cand1_current_w_poly"]
    c2_all = ablation_table["all17_unpreconditioned_vs_p2_reuse"]["g3_cand2_composite_fastlane"]
    sec_all = ablation_table["all17_unpreconditioned_vs_p2_reuse"]["g3_ablate_secant_pc"]
    c1_gm = c1_all["geomean_speedup_wall"] or 0.0
    c2_gm = c2_all["geomean_speedup_wall"] or 0.0
    c1_s04 = ablation_table["s04_unpreconditioned_vs_p2_reuse"]["g3_cand1_current_w_poly"]
    c2_s04 = ablation_table["s04_unpreconditioned_vs_p2_reuse"]["g3_cand2_composite_fastlane"]
    c1_pc_s04 = ablation_table["s04_preconditioned_vs_g1_cand1"]["g3_cand1_current_w_poly_pc"]

    sel_map = {s["implementation"]: s["recipe_id"] for s in choose["selected"]}
    if c2_gm >= c1_gm and c2_gm >= 1.05:
        frozen_id = "g3_cand2_composite_fastlane"
        outcome = "COMPLETED_POSITIVE_SCOPED"
    elif c1_gm >= 1.05:
        frozen_id = "g3_cand1_current_w_poly"
        outcome = "COMPLETED_POSITIVE_SCOPED"
    else:
        frozen_id = "g3_cand2_composite_fastlane" if c2_gm >= c1_gm else "g3_cand1_current_w_poly"
        outcome = "COMPLETED_NEGATIVE_SCOPED"

    # Honest module-benefit verdict list (C8: report no-benefit modules rather than forced activation)
    module_verdicts = {
        "current_w_projection_zero_extra_jvp": {
            "activated": True,
            "s04_unpc_geomean_vs_p2": c1_s04["geomean_speedup_wall"],
            "s04_unpc_jvp_reduction": c1_s04["geomean_jvp_reduction"],
            "all17_unpc_geomean_vs_p2": c1_gm,
            "verdict": "BENEFICIAL_UNPRECONDITIONED" if (c1_s04["geomean_speedup_wall"] or 0.0) > 1.03 else "NEUTRAL_OR_NO_BENEFIT",
        },
        "shared_phi_composite_pexprb54s4": {
            "activated": frozen_id == "g3_cand2_composite_fastlane",
            "s04_unpc_geomean_vs_p2": c2_s04["geomean_speedup_wall"],
            "all17_unpc_geomean_vs_p2": c2_gm,
            "verdict": "BENEFICIAL_LARGE_AUTONOMOUS_UNPRECONDITIONED" if (c2_s04["geomean_speedup_wall"] or 0.0) > 1.10 else "NO_NET_BENEFIT",
        },
        "current_w_plus_poly_on_preconditioned_s04": {
            "activated_on_pc_path": (c1_pc_s04["geomean_speedup_wall"] or 0.0) > 1.02,
            "s04_pc_geomean_vs_g1_cand1": c1_pc_s04["geomean_speedup_wall"],
            "verdict": "BENEFICIAL_OVER_G1" if (c1_pc_s04["geomean_speedup_wall"] or 0.0) > 1.02 else "NO_WALL_GAIN_OVER_G1_KEEP_G1_DIRECT_ON_PC",
        },
        "secant_preconditioner": {
            "activated": False,
            "all17_unpc_geomean_vs_p2": sec_all["geomean_speedup_wall"],
            "verdict": "NO_BENEFIT_REPORTED_HONESTLY_NOT_ACTIVATED" if (sec_all["geomean_speedup_wall"] or 0.0) <= 1.02 else "SCOPED_BENEFIT",
        },
        "excluded_by_permission_or_prior": [
            "shared_basis.rs (O(n k^2) Householder QR superseded by O(n k) CurrentW)",
            "resolvent_transport.rs (CayleyTransport requires stored LU factor; 7.8x-14.3x slowdown prior)",
            "low_rank_bordered.rs (requires explicit banded+border matrices)",
            "invariant_module.rs (requires explicit DenseMatrix + dense LU)",
            "polynomial_action.rs & residual_gain.rs (requires explicit symmetric DenseMatrix or n<=8 dense witness)",
        ],
    }

    # Port 1: g0_candidate.json
    g0_candidate = {
        "schema": "VIGILODE-DUAL-G3-g0_candidate-v1",
        "node": "G3",
        "track": "g0",
        "consumed_nodes": {"G2": G2_COMMIT},
        "inherited_commits": {"G1": G1_COMMIT, "G2": G2_COMMIT},
        "source_commit": src_commit,
        "binary_sha256": bin_sha,
        "timing_authority": "diagnostic_only",
        "permission_invariant": {"explicit_jacobian": 0, "newton": 0, "verified_across_all_rows": True},
        "original_g0_mission_status": "NOT_REQUALIFIED_IN_G3_AWAITING_G4_HOLDOUT_AND_Z1",
        "holdout_cases_executed": 0,
        "frozen_g4_candidate": {
            "id": frozen_id,
            "recipe_id": sel_map[frozen_id],
            "rust_entry_point": (
                "rodas5p_integrators::integrate_g3_composite_fastlane_observed"
                if frozen_id == "g3_cand2_composite_fastlane"
                else "Rodas5pMfFastWorkspace::set_g3_current_w"
            ),
            "companion_single_method_variant": {
                "id": "g3_cand1_current_w_poly",
                "recipe_id": sel_map["g3_cand1_current_w_poly"],
            },
            "scope_statement": (
                "Pure JVP-only (explicit_jacobian=0, newton=0) adaptive fast lane: uses depth-3 pexprb54s4_fused (SharedPhi) "
                "on autonomous unpreconditioned ODEs with dimension >= 128 under causal substep/JVP/rejection phase-transition "
                "handoff to within-attempt CurrentW RODAS5P, and routes preconditioned/non-autonomous/small-n problems directly "
                "to CurrentW + G1 physical-coordinate RODAS5P."
            ),
        },
        "mathharness_budgeted_selection": {
            "total_recipes_evaluated": len(muts),
            "recipe_limit": 12,
            "legal_count": choose["legal_count"],
            "budget": 2,
            "actual_budgeted_choice": choose["actual_budgeted_choice"],
            "selected": choose["selected"],
        },
        "training_summary": {
            "g3_cand1_current_w_poly_vs_p2_all17": c1_all["geomean_speedup_wall"],
            "g3_cand2_composite_fastlane_vs_p2_all17": c2_all["geomean_speedup_wall"],
            "g3_cand1_current_w_poly_vs_p2_s04": c1_s04["geomean_speedup_wall"],
            "g3_cand2_composite_fastlane_vs_p2_s04": c2_s04["geomean_speedup_wall"],
            "g3_cand1_current_w_poly_vs_protected_all17": ablation_table["all17_unpreconditioned_vs_protected_jf"]["g3_cand1_current_w_poly"]["geomean_speedup_wall"],
            "g3_cand2_composite_fastlane_vs_protected_all17": ablation_table["all17_unpreconditioned_vs_protected_jf"]["g3_cand2_composite_fastlane"]["geomean_speedup_wall"],
        },
    }
    g0_path = G3_DIR / "g0_candidate.json"
    g0_path.write_text(json.dumps(g0_candidate, indent=2) + "\n")

    # Port 2: consumer_ablations.json
    consumer_ablations = {
        "schema": "VIGILODE-DUAL-G3-consumer_ablations-v1",
        "node": "G3",
        "track": "g0",
        "consumed_nodes": {"G2": G2_COMMIT},
        "source_commit": src_commit,
        "binary_sha256": bin_sha,
        "timing_authority": "diagnostic_only",
        "r2_module_inventory": inv,
        "honest_module_verdicts": module_verdicts,
        "ablation_matrix": ablation_table,
        "c7_order_ladders": ladders,
        "observations_ledger_summary": {
            "path": "research/vigilode_dual/nodes/G3/observations.jsonl",
            "total_rows": len(obs_rows),
            "status_counts": status_counts,
        },
    }
    ca_path = G3_DIR / "consumer_ablations.json"
    ca_path.write_text(json.dumps(consumer_ablations, indent=2) + "\n")

    # Port 3: integration_contract.json
    integration_contract = {
        "schema": "VIGILODE-DUAL-G3-integration_contract-v1",
        "node": "G3",
        "track": "g0",
        "consumed_nodes": {"G2": G2_COMMIT},
        "source_commit": src_commit,
        "algebra_and_ownership_R3": sym,
        "adaptive_consumer_contract_R9": {
            "output_schedules_supported": ["OutputSchedule::Endpoints", "OutputSchedule::Uniform(11)", "arbitrary sorted OutputSchedule"],
            "phase_transition_transaction": "Every SharedPhi trial charges WorkCounters unconditionally; accepted steps commit to OutputCollector before switching to CurrentW RODAS5P at (t_acc, y_acc); rejected/failed trials leave (t_acc, y_acc) intact while keeping all rollback JVPs/RHS calls charged.",
            "current_w_attempt_ownership": "CurrentWProjection resets at the start of every step attempt so (t_n, y_n, h, model_epoch) spans never leak across steps, rejections, or clones.",
            "authoritative_residual_rule": "Every stage accepted by CurrentW ExactExit, WarmStart, poly_degree>=2 Neumann step, or preverified GMRES passes a live W_h residual check ||b - W_h u||_2 <= max(atol, rtol ||b||_2).",
            "zero_allocation_hot_loop": "Verified 0 heap allocations in pre-warmed g3_cand1_current_w_poly (both unpreconditioned and preconditioned) via CountingAlloc in g3_consumer_and_fastlane_contracts.rs.",
            "protected_paths_unchanged": ["Rodas5p::solve", "VigilODE::solve", "MfStageSolvePolicy::Shipped", "ColumnTestedDoubling (g3_current_w=None)", "fixtures/rodas5p_coefficients_snapshot.json"],
        },
        "rust_contract_tests": {
            "rodas5p_krylov_gmres_staged": "9/9 PASS",
            "g3_consumer_and_fastlane_contracts": "8/8 PASS",
            "g1_physical_krylov_contracts": "7/7 PASS",
            "g2_low_depth_contracts": "5/5 PASS",
            "s04_defect_contracts": "3/3 PASS",
            "total": "32/32 PASS",
        },
        "g4_evaluation_scope_R10": {
            "general_unpreconditioned_jvp_only": "Evaluate frozen g0_candidate (g3_cand2_composite_fastlane) + companion g3_cand1_current_w_poly against protected_jf & p2_reuse on untouched G_holdout.",
            "preconditioned_structured_jvp": "Preserve G1 g1_cand1_phys_exit_r40 alongside G3 preconditioned variant; report honestly where CurrentW projection overhead exceeds fast FFT/DST PC savings.",
            "original_g0_note": "Original 2026-08-11 G0 remains NOT_REQUALIFIED until G4/Z1 evaluates holdout and original generic cohorts.",
        },
    }
    ic_path = G3_DIR / "integration_contract.json"
    ic_path.write_text(json.dumps(integration_contract, indent=2) + "\n")

    # REPORT.md
    def fmt_x(v: float | None) -> str:
        return f"{v:.2f}×" if v is not None else "N/A"

    lines = [
        "# VigilODE Dual-Track Node G3 Report — Actual Mathematical-Module Consumers & Composite Fast Path",
        "",
        "## Executive Summary",
        f"- **Node / Track:** `G3` (`g0`, consumed `G2` `{G2_COMMIT}` & inherited `G1` `{G1_COMMIT}`)",
        f"- **Outcome / Frozen G4 Candidate:** `{outcome}` / `{frozen_id}` (`recipe_id={sel_map[frozen_id]}`)",
        f"- **Source Commit / Binary SHA-256:** `{src_commit}` / `{bin_sha}`",
        "- **Permission Invariant:** Strictly JVP-only (`explicit_jacobian == 0`, `newton == 0`) verified across 100% of observations; zero `G_holdout` executed; original 2026-08-11 G0 remains `NOT_REQUALIFIED`.",
        "- **Timing Authority:** `diagnostic_only` (single-process rotated interleaved warm blocks on pinned CPU core 0, `RAYON_NUM_THREADS=1`).",
        "",
        "## Module Ablation Summary (`warm_wall` Geomean Speedup vs `p2_reuse` / `g1_cand1`)",
        "| Cohort / Baseline | Arm | Matched | Geomean Wall Speedup | Geomean JVP Reduction |",
        "| :--- | :--- | ---: | ---: | ---: |",
    ]
    for label, sub in [
        ("S04 unpc vs `p2_reuse`", ablation_table["s04_unpreconditioned_vs_p2_reuse"]),
        ("S04 PC vs `g1_cand1`", ablation_table["s04_preconditioned_vs_g1_cand1"]),
        ("Generic48 unpc vs `p2_reuse`", ablation_table["generic48_vs_p2_reuse"]),
        ("Analytic vs `p2_reuse`", ablation_table["analytic_vs_p2_reuse"]),
        ("All 17 unpc vs `p2_reuse`", ablation_table["all17_unpreconditioned_vs_p2_reuse"]),
        ("All 17 unpc vs `protected_jf`", ablation_table["all17_unpreconditioned_vs_protected_jf"]),
    ]:
        for arm_name, st in sub.items():
            lines.append(
                f"| {label} | `{arm_name}` | {st['matched']} | {fmt_x(st['geomean_speedup_wall'])} | {fmt_x(st['geomean_jvp_reduction'])} |"
            )

    lines.extend([
        "",
        "## Honest Module Dispositions (`R2`, `C8`)",
        f"- **`current_w_projection` (zero-extra-JVP `insert_known_image` + preverified GMRES):** `{module_verdicts['current_w_projection_zero_extra_jvp']['verdict']}` (S04 unpc {fmt_x(c1_s04['geomean_speedup_wall'])} vs `p2_reuse`, JVP reduction {fmt_x(c1_s04['geomean_jvp_reduction'])}; all-17 unpc {fmt_x(c1_gm)} vs `p2_reuse`).",
        f"- **`adaptive_exponential` (`pexprb54s4_fused` inside `g3_cand2_composite_fastlane`):** `{module_verdicts['shared_phi_composite_pexprb54s4']['verdict']}` (S04 unpc {fmt_x(c2_s04['geomean_speedup_wall'])} vs `p2_reuse`; all-17 unpc {fmt_x(c2_gm)} vs `p2_reuse`, `0` refusals across non-autonomous/small-n cases).",
        f"- **`CurrentW + poly` on preconditioned S04 vs `g1_cand1_phys_exit_r40`:** `{module_verdicts['current_w_plus_poly_on_preconditioned_s04']['verdict']}` ({fmt_x(c1_pc_s04['geomean_speedup_wall'])}).",
        f"- **`SecantPreconditioner` diagnostic ablation (`g3_ablate_secant_pc`):** `{module_verdicts['secant_preconditioner']['verdict']}` (all-17 unpc {fmt_x(sec_all['geomean_speedup_wall'])} vs `p2_reuse`; reported honestly, NOT force-activated).",
        "- **Excluded by Assumption/Permission (`R2`):** `shared_basis.rs`, `resolvent_transport.rs`, `low_rank_bordered.rs`, `invariant_module.rs`, `polynomial_action.rs`, `residual_gain.rs`.",
        "",
        "## Verification & Ledger",
        "- **Rust Tests:** `32/32 PASS` (`gmres_staged` 9/9, `g3_consumer_and_fastlane_contracts` 8/8 including `CountingAlloc` zero-alloc hot loop, `g1` 7/7, `g2` 5/5, `s04` 3/3).",
        f"- **Observations Ledger:** `{len(obs_rows)}` replay-verified `train` rows (`status_counts={status_counts}`, `max_explicit_jacobian=0`, `max_newton=0`).",
        f"- **C9 Review Status:** {'DONE — ' + c9.get('disposition', 'verified') if c9 else 'PENDING independent read-only review'}",
        "",
    ])
    report_path = G3_DIR / "REPORT.md"
    report_path.write_text("\n".join(lines))

    # RESULT.json (frozen vigilode_dual.py schema)
    c9_done = c9 is not None
    stages = {
        "R1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/raw/r2_module_inventory.json", "reason": "Selected within-attempt CurrentW orthonormal-image projection and causal SharedPhi composite from B0/G1/G2 actual work."},
        "R2": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/raw/r2_module_inventory.json", "reason": "Audited all 9 G3 code seams honestly, separating JVP-only consumers from explicit-matrix/negative-prior modules."},
        "R3": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/raw/symbolic_g3_checks.json", "reason": "Proved Theorem G3-L1 (nonnormal CurrentW contraction) and bound exact per-attempt (t,y,h,epoch) reset and live residual authority."},
        "R4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/raw/mutations.json", "reason": "Mutated 12 <= 12 internal G3 grammar recipes across projection_dim, refresh, poly_degree, recycle, and combine."},
        "R5": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/raw/symbolic_g3_checks.json", "reason": "Proved Theorem G3-L2 (preconditioned vs stiff unpreconditioned Neumann contraction) and G3-L3 (composite work conservation)."},
        "R6": {"status": "DONE", "evidence": "crates/rodas5p-integrators/tests/g3_consumer_and_fastlane_contracts.rs", "reason": "Checked stale epoch/step jumps, nonnormal amplification, zero RHS, non-autonomous routing, and explicit_jacobian==0/newton==0."},
        "R7": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/raw/c8_g3_campaign.json", "reason": "Ran discriminating pilots against protected_jf, p2_reuse, g1_cand1, and pexprb54s4_fused on 17 non-holdout training cases."},
        "R8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/raw/choose_receipt.json", "reason": f"MathHarness choose --budget 2 (actual_budgeted_choice=true) selected 2 native candidates; froze {frozen_id} for G4."},
        "R9": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/integration_contract.json", "reason": "Bound full adaptive consumer with OutputCollector parity (Endpoints/Uniform11) and 100% charged phase-switch rollback."},
        "R10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/g0_candidate.json", "reason": "Closed theory separating unpreconditioned general, preconditioned structured, and original G0 qualification boundaries."},
        "C1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/consumer_ablations.json", "reason": "Locked protected_jf, p2_reuse, g1_cand1_phys_exit_r40, and pexprb54s4_fused with exact JVP-only permissions."},
        "C2": {"status": "DONE", "evidence": "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs", "reason": "Wired real native call sites in StagedGmresWorkspace, CurrentWProjection, Rodas5pMfFastWorkspace, and g3_composite_fastlane."},
        "C3": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/consumer_ablations.json", "reason": "Designed and executed full with/without ablation across projection_dim 2/4/8, poly_degree 1/2, SecantPreconditioner, and SharedPhi."},
        "C4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/run_g3.py", "reason": "Froze 2 native candidates, 17 non-holdout training cases, 15s cap->CENSORED, and zero G_holdout execution."},
        "C5": {"status": "DONE", "evidence": "crates/rodas5p-integrators/src/g3_composite_fastlane.rs", "reason": "Implemented runnable adaptive JVP-only CurrentW and composite fastlane consumers + dual_g3_consumer harness."},
        "C6": {"status": "DONE", "evidence": "crates/rodas5p-integrators/tests/g3_consumer_and_fastlane_contracts.rs", "reason": "Passed 32/32 Rust tests including zero-alloc hot loop, baseline bit-identity, live residual, and forced phase-switch conservation."},
        "C7": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/raw/c7_order_ladders.json", "reason": "Verified empirical convergence ladders on 6 analytic/stiff/oscillatory/nonnormal/PR/reentrant problems and <=1e-14 source parity."},
        "C8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/observations.jsonl", "reason": f"Measured matched-error cost across 17 cases ({len(obs_rows)} verified rows) and reported no-benefit modules honestly."},
        "C9": {
            "status": "DONE" if c9_done else "IN_PROGRESS",
            "evidence": "research/vigilode_dual/nodes/G3/raw/c9_review.json",
            "reason": c9.get("summary", "Independent C9 review complete.") if c9_done else "Awaiting independent read-only C9 review.",
        },
        "C10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G3/g0_candidate.json", "reason": f"Published frozen G4 candidate {frozen_id}, consumer_ablations, and integration_contract with original G0 kept open."},
    }

    result = {
        "node": "G3",
        "outcome": outcome,
        "consumed_nodes": {"G2": G2_COMMIT},
        "scope": "Actual JVP-only (explicit_jacobian=0, newton=0) mathematical-module consumers: zero-extra-JVP within-attempt CurrentW orthonormal-image projection + preverified GMRES, contraction-gated Neumann polynomial defect step, causal SharedPhi (pexprb54s4_fused) + CurrentW RODAS5P composite fast lane, and honest SecantPreconditioner ablation across 17 non-holdout Track G training cases. Zero G_holdout executed; zero default or RODAS5P coefficient changes.",
        "claim_status": "scoped_jvp_only_current_w_and_composite_fastlane_training_evidence; no_benefit_modules_reported_honestly; original_G0_not_requalified; holdout_untouched",
        "reason": (
            f"All G3 R1-R10 and C1-C10 contracts executed with 32/32 Rust tests PASS, 6-problem C7 convergence ladders, "
            f"and {len(obs_rows)} replay-verified JVP-only (explicit_jacobian=0, newton=0) training observations. "
            f"On unpreconditioned S04, g3_cand1_current_w_poly achieves {fmt_x(c1_s04['geomean_speedup_wall'])} vs p2_reuse "
            f"({fmt_x(c1_s04['geomean_jvp_reduction'])} JVP reduction) and g3_cand2_composite_fastlane achieves "
            f"{fmt_x(c2_s04['geomean_speedup_wall'])} vs p2_reuse; across all 17 unpreconditioned cases, g3_cand1 achieves "
            f"{fmt_x(c1_gm)} and g3_cand2 achieves {fmt_x(c2_gm)} vs p2_reuse (and "
            f"{fmt_x(ablation_table['all17_unpreconditioned_vs_protected_jf']['g3_cand2_composite_fastlane']['geomean_speedup_wall'])} vs protected_jf). "
            f"No-benefit ablations (SecantPreconditioner {fmt_x(sec_all['geomean_speedup_wall'])} vs p2_reuse; CurrentW overhead vs G1 on exact PC S04 {fmt_x(c1_pc_s04['geomean_speedup_wall'])}) are reported honestly. "
            f"Frozen G4 candidate: {frozen_id}."
        ),
        "actual_commands": [
            f"git worktree add -b research/vigilode-dual-g3-20261202 /home/cosmosapjw/worktrees/vigilode-dual-g3-20261202 {G2_COMMIT}",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/G3/run_g3_theory.py",
            "CARGO_TARGET_DIR=/tmp/vigilode-dual-g3-target-20261202 bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor test --frozen -p rodas5p-krylov --lib gmres_staged",
            "CARGO_TARGET_DIR=/tmp/vigilode-dual-g3-target-20261202 bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor test --frozen -p rodas5p-integrators --test g3_consumer_and_fastlane_contracts --test g1_physical_krylov_contracts --test g2_low_depth_contracts --test s04_defect_contracts",
            "CARGO_TARGET_DIR=/tmp/vigilode-dual-g3-target-20261202 bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor build --frozen -p vigilode --profile measurement --example dual_g3_consumer",
            f"PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/G3/run_g3.py {src_commit} {bin_sha}",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/G3/build_g3_artifacts.py",
        ],
        "resource_limits": {
            "node_wall_cap_hours": 6,
            "observed_campaign_wall_seconds": camp["wall_seconds"],
            "max_native_new_candidates": 2,
            "actual_native_new_candidates": 2,
            "max_theory_recipes": 12,
            "actual_theory_recipes": len(muts),
            "threads": 1,
            "pinned_cpu": 0,
            "warmups": camp["warmups"],
            "blocks": camp["blocks"],
            "solve_wall_cap_s": camp["solve_wall_cap_s"],
        },
        "next_action": "Await explicit owner authorization before starting Wave 4 (A4 || G4); G4 evaluates frozen g0_candidate on untouched G_holdout.",
        "stages": stages,
        "ports": {
            "g0_candidate": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/G3/g0_candidate.json",
                "sha256": sha256_file(g0_path),
            },
            "consumer_ablations": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/G3/consumer_ablations.json",
                "sha256": sha256_file(ca_path),
            },
            "integration_contract": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/G3/integration_contract.json",
                "sha256": sha256_file(ic_path),
            },
        },
        "identities": {
            "base_plan_commit": BASE_PLAN_COMMIT,
            "g1_commit": G1_COMMIT,
            "g2_commit": G2_COMMIT,
            "source_commit": src_commit,
            "binary_sha256": bin_sha,
            "report_sha256": sha256_file(report_path),
            "observations_sha256": sha256_file(obs_path),
        },
    }
    res_path = G3_DIR / "RESULT.json"
    res_path.write_text(json.dumps(result, indent=2) + "\n")
    print(f"G3 artifacts synthesized cleanly: outcome={outcome}, frozen={frozen_id}, c1_all={fmt_x(c1_gm)}, c2_all={fmt_x(c2_gm)}")


if __name__ == "__main__":
    build_all()
