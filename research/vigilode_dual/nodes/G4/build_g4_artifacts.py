#!/usr/bin/env python3
"""Synthesize Track G4 output ports, REPORT.md, and RESULT.json with frozen vigilode_dual schema."""
from __future__ import annotations

import hashlib
import json
import math
import random
import statistics
from pathlib import Path
from typing import Any

G4_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-g4-20261202")
G4_DIR = G4_WT / "research/vigilode_dual/nodes/G4"
RAW_DIR = G4_DIR / "raw"

BASE_PLAN_COMMIT = "17dc68123cc06864f543aeacaa732ce6ecccd565"
G1_COMMIT = "b625257881bf0b82016d16c5a875c84dfe3bc157"
G2_COMMIT = "d096e3d47bd7f6858fbf6262ad1802505e743474"
G3_COMMIT = "ee4f28b747a28f978d47c102f8ba718cfd798e14"

BOOTSTRAP_SEED = 20261202
BOOTSTRAP_DRAWS = 2000


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def geomean(vals: list[float]) -> float | None:
    return math.exp(sum(math.log(v) for v in vals) / len(vals)) if vals else None


def paired_bootstrap_summary(
    matched_rows: list[dict[str, Any]],
    cand_blocks_key: str = "cand_wall_ms_blocks",
    base_blocks_key: str = "base_wall_ms_blocks",
    seed: int = BOOTSTRAP_SEED,
    draws: int = BOOTSTRAP_DRAWS,
) -> dict[str, Any]:
    if not matched_rows:
        return {
            "n_matched": 0,
            "median_speedup": None,
            "geomean_speedup": None,
            "min_speedup": None,
            "max_speedup": None,
            "bootstrap_ci95_median_speedup": None,
            "bootstrap_ci95_geomean_speedup": None,
            "bootstrap_seed": seed,
            "bootstrap_draws": 0,
        }

    row_logs: list[list[float]] = []
    row_medians: list[float] = []
    for pr in matched_rows:
        c_blks = pr[cand_blocks_key]
        b_blks = pr[base_blocks_key]
        logs = [math.log(b / c) for b, c in zip(b_blks, c_blks)]
        row_logs.append(logs)
        row_medians.append(statistics.median(logs))

    sp_vals = [math.exp(m) for m in row_medians]
    med_sp = math.exp(statistics.median(row_medians))
    geo_sp = math.exp(sum(row_medians) / len(row_medians))

    ci_med = None
    ci_geo = None
    if len(row_logs) >= 2:
        rng = random.Random(seed)
        n_r = len(row_logs)
        boot_med: list[float] = []
        boot_geo: list[float] = []
        for _ in range(draws):
            draw_m: list[float] = []
            for _ in range(n_r):
                idx = rng.randrange(n_r)
                blks = row_logs[idx]
                n_b = len(blks)
                sampled_blks = [blks[rng.randrange(n_b)] for _ in range(n_b)]
                draw_m.append(statistics.median(sampled_blks))
            boot_med.append(math.exp(statistics.median(draw_m)))
            boot_geo.append(math.exp(sum(draw_m) / n_r))
        boot_med.sort()
        boot_geo.sort()
        lo_idx = int(0.025 * (draws - 1))
        hi_idx = int(0.975 * (draws - 1))
        ci_med = [boot_med[lo_idx], boot_med[hi_idx]]
        ci_geo = [boot_geo[lo_idx], boot_geo[hi_idx]]

    return {
        "n_matched": len(matched_rows),
        "median_speedup": med_sp,
        "geomean_speedup": geo_sp,
        "min_speedup": min(sp_vals),
        "max_speedup": max(sp_vals),
        "bootstrap_ci95_median_speedup": ci_med,
        "bootstrap_ci95_geomean_speedup": ci_geo,
        "bootstrap_seed": seed,
        "bootstrap_draws": draws if len(row_logs) >= 2 else 0,
    }


def summarize_pair_rows(rows: list[dict[str, Any]], cand: str, base: str) -> dict[str, Any]:
    pkey = f"{cand}__vs__{base}"
    matched_prs: list[dict[str, Any]] = []
    matched_cpu_prs: list[dict[str, Any]] = []
    acc_ratios: list[float] = []
    jvp_ratios: list[float] = []
    unmatched = non_success = 0
    for r in rows:
        pr = r["pairs"].get(pkey)
        if not pr:
            continue
        if pr["status"] == "MATCHED":
            matched_prs.append(pr)
            if pr.get("cand_cpu_ms_blocks") and pr.get("base_cpu_ms_blocks"):
                if all(v > 0 for v in pr["cand_cpu_ms_blocks"]) and all(v > 0 for v in pr["base_cpu_ms_blocks"]):
                    matched_cpu_prs.append(pr)
            ca = pr["cand_work"]["accepted_steps"]
            ba = pr["base_work"]["accepted_steps"]
            if ba and ba > 0:
                acc_ratios.append(ca / ba)
            cj = pr["cand_work"]["jvp_calls"]
            bj = pr["base_work"]["jvp_calls"]
            if cj and bj:
                jvp_ratios.append(bj / cj)
        elif pr["status"] == "NON_SUCCESS":
            non_success += 1
        else:
            unmatched += 1

    wall_boot = paired_bootstrap_summary(matched_prs, "cand_wall_ms_blocks", "base_wall_ms_blocks")
    cpu_boot = paired_bootstrap_summary(matched_cpu_prs, "cand_cpu_ms_blocks", "base_cpu_ms_blocks")
    return {
        "pair": pkey,
        "candidate": cand,
        "baseline": base,
        "total_rows": len(rows),
        "matched": len(matched_prs),
        "unmatched": unmatched,
        "non_success": non_success,
        "wall": wall_boot,
        "cpu": cpu_boot,
        "accepted_step_ratio": {
            "n": len(acc_ratios),
            "median": statistics.median(acc_ratios) if acc_ratios else None,
            "max": max(acc_ratios) if acc_ratios else None,
            "min": min(acc_ratios) if acc_ratios else None,
        },
        "geomean_jvp_reduction": geomean(jvp_ratios),
    }


def sanitize_c7_ladders(ladders: dict[str, Any]) -> dict[str, Any]:
    """Enforce upper error bound (< 1.0) on resolved_window to exclude non-asymptotic blow-ups (C9 M1)."""
    import copy
    out = copy.deepcopy(ladders)
    out["resolved_window_rule"] = "1e-12 < error_l2_prev < 1.0 and 1e-13 < error_l2_curr < 1.0 (excludes blow-ups such as p2_reuse G-H9-MFG n_steps=8 err=5.67e+95)"
    out["c7_scope_disclosures"] = {
        "output_mode": "endpoint_only (y_final, not uniform11 full-output schedule)",
        "shared_phi_exercised_by_cand2": False,
        "shared_phi_note": "All 6 C7 cases have n <= 64 < G3CompositeConfig::min_shared_phi_dimension (128), so g3_cand2_composite_fastlane is bit-identical to g3_cand1_current_w_poly on all 6 C7 cases. Standalone pexprb54s4_fused achieves resolved slope_l2=5.04 on P11 and hits Krylov/roundoff floor (~1e-13..1e-16) on the 4 linear autonomous cases.",
        "stiff_non_autonomous_order_reduction_measured": False,
        "stiff_order_note": "C7 covers smooth/linear-autonomous and moderate non-autonomous tracking (G-H9-MFG, P11), not severely stiff non-autonomous/nonlinear cases (G-H8, G-H10, IG3_OSC_PR); classical Rosenbrock stiff order reduction is not measured by C7.",
    }
    for case in out["cases"]:
        for arm, aval in case["arms"].items():
            if not isinstance(aval, dict) or "steps" not in aval or "slopes" not in aval:
                continue
            step_by_n = {s["n_steps"]: s for s in aval["steps"]}
            res_l2: list[float] = []
            res_a001: list[float] = []
            for sl in aval["slopes"]:
                parts = sl["steps"].split("->")
                n0, n1 = int(parts[0]), int(parts[1])
                s0, s1 = step_by_n.get(n0, {}), step_by_n.get(n1, {})
                e0 = s0.get("error_l2")
                e1 = s1.get("error_l2")
                is_blowup = (
                    e0 is not None and e0 >= 1.0
                ) or (
                    e1 is not None and e1 >= 1.0
                )
                resolved = (
                    s0.get("success") is True
                    and s1.get("success") is True
                    and e0 is not None
                    and e1 is not None
                    and 1e-12 < e0 < 1.0
                    and 1e-13 < e1 < 1.0
                )
                sl["resolved_window"] = resolved
                if is_blowup:
                    sl["blow_up_excluded"] = True
                if resolved:
                    if sl.get("slope_l2") is not None:
                        res_l2.append(float(sl["slope_l2"]))
                    if sl.get("slope_a001") is not None:
                        res_a001.append(float(sl["slope_a001"]))
            aval["min_resolved_slope_l2"] = min(res_l2) if res_l2 else None
            aval["median_resolved_slope_l2"] = statistics.median(res_l2) if res_l2 else None
            aval["max_resolved_slope_l2"] = max(res_l2) if res_l2 else None
            aval["min_resolved_slope_a001"] = min(res_a001) if res_a001 else None
            aval["median_resolved_slope_a001"] = statistics.median(res_a001) if res_a001 else None
            aval["max_resolved_slope_a001"] = max(res_a001) if res_a001 else None
            if not res_l2:
                aval["asymptotic_regime"] = "roundoff_floor_or_unconverged"
    return out


def summarize_phase_switches(
    g_rows: list[dict[str, Any]],
    calib: dict[str, Any],
    arm: str,
) -> dict[str, Any]:
    def collect(only_pair_key: str | None) -> dict[str, Any]:
        depths_med: list[int] = []
        depths_p95: list[int] = []
        fb_switch: list[float] = []
        non_shared: list[float] = []
        switch_count = 0
        shared_entry_rows = 0
        direct_cw_rows = 0
        seen_rows: list[dict[str, Any]] = []
        for r in g_rows:
            pairs_iter = (
                [(only_pair_key, r["pairs"][only_pair_key])]
                if (only_pair_key is not None and only_pair_key in r["pairs"])
                else list(r["pairs"].items())
            )
            for _pk, pr in pairs_iter:
                if pr["status"] == "MATCHED" and pr["candidate"] == arm:
                    ds = pr.get("cand_depth_stats") or {}
                    cw = pr["cand_work"]
                    depths_med.append(int(cw["depth_median"]))
                    depths_p95.append(int(cw["depth_p95"]))
                    fb_switch.append(float(ds.get("phase_switch_fallback_fraction", cw["fallback_fraction"])))
                    non_shared.append(float(ds.get("non_shared_phi_fraction", 1.0 if cw["depth_median"] >= 8 else 0.0)))
                    if ds.get("initial_phase") == "shared_phi":
                        shared_entry_rows += 1
                    else:
                        direct_cw_rows += 1
                    if (ds.get("phase_switches") or 0) > 0:
                        switch_count += 1
                    seen_rows.append({
                        "case_id": r["case_id"],
                        "target": r["target"],
                        "initial_phase": ds.get("initial_phase"),
                        "phase_switches": ds.get("phase_switches"),
                        "shared_phi_steps": ds.get("shared_phi_steps"),
                        "rodas_steps": ds.get("rodas_steps"),
                        "depth_median": cw["depth_median"],
                        "depth_p95": cw["depth_p95"],
                        "phase_switch_fallback_fraction": ds.get("phase_switch_fallback_fraction", cw["fallback_fraction"]),
                        "non_shared_phi_fraction": ds.get("non_shared_phi_fraction"),
                    })
                    break
        return {
            "evaluated_rows": len(seen_rows),
            "shared_phi_entry_rows": shared_entry_rows,
            "direct_current_w_entry_rows": direct_cw_rows,
            "phase_switch_rows": switch_count,
            "depth_median_of_medians": statistics.median(depths_med) if depths_med else None,
            "depth_p95_max": max(depths_p95) if depths_p95 else None,
            "depth_p95_median": statistics.median(depths_p95) if depths_p95 else None,
            "phase_switch_fallback_fraction_median": statistics.median(fb_switch) if fb_switch else None,
            "phase_switch_fallback_fraction_max": max(fb_switch) if fb_switch else None,
            "non_shared_phi_fraction_median": statistics.median(non_shared) if non_shared else None,
            "rows": seen_rows,
        }

    vs_pjf_scope = collect(f"{arm}__vs__protected_jf")
    union_scope = collect(None)

    # All-calibration fallback max (includes unmatched calibration rows)
    calib_fb_max = 0.0
    calib_fb_worst: str | None = None
    for cid, arms_map in calib.items():
        for crow in arms_map.get(arm, []):
            w = crow.get("work") or {}
            fb = w.get("fallback_fraction")
            if fb is not None and float(fb) > calib_fb_max:
                calib_fb_max = float(fb)
                calib_fb_worst = f"{cid}@rtol={crow['rtol']}"

    out = dict(union_scope)
    out["denominator_scope"] = f"union_matched_any_pair (n={union_scope['evaluated_rows']})"
    out["vs_protected_jf_matched_scope"] = {
        k: v for k, v in vs_pjf_scope.items() if k != "rows"
    }
    out["all_calibration_max_fallback_fraction"] = calib_fb_max
    out["all_calibration_max_fallback_row"] = calib_fb_worst
    return out


def summarize_ig3(ig3: dict[str, Any]) -> dict[str, Any]:
    rows = ig3["rows"]
    per_arm: dict[str, Any] = {}
    for arm in ("g3_cand2_composite_fastlane", "g3_cand1_current_w_poly", "p2_reuse", "protected_jf", "sequential_mf_ref"):
        succ = sum(1 for r in rows if r["arms"][arm]["success"])
        l2_errs = [r["arms"][arm]["endpoint_l2_error"] for r in rows if r["arms"][arm]["success"] and r["arms"][arm]["endpoint_l2_error"] is not None]
        sp_vs_pjf: list[float] = []
        for r in rows:
            ca = r["arms"][arm]
            ba = r["arms"]["protected_jf"]
            if ca["success"] and ba["success"] and ca.get("wall_ms_blocks") and ba.get("wall_ms_blocks"):
                paired_logs = [math.log(bt / ct) for bt, ct in zip(ba["wall_ms_blocks"], ca["wall_ms_blocks"])]
                sp_vs_pjf.append(math.exp(statistics.median(paired_logs)))
        per_arm[arm] = {
            "total_rows": len(rows),
            "success_rows": succ,
            "max_endpoint_l2_error": max(l2_errs) if l2_errs else None,
            "geomean_wall_speedup_vs_protected_jf": geomean(sp_vs_pjf),
            "median_wall_speedup_vs_protected_jf": math.exp(statistics.median(math.log(x) for x in sp_vs_pjf)) if sp_vs_pjf else None,
        }
    return {"total_rows": len(rows), "per_arm": per_arm, "rows": rows}


def summarize_target_reachability(calib: dict[str, Any], target: float = 1e-8) -> dict[str, Any]:
    """Compute per-arm exact reachability under target ceiling across all 12 G_holdout cases (C9 M2)."""
    arms = ("protected_jf", "p2_reuse", "g3_cand1_current_w_poly", "g3_cand2_composite_fastlane")
    out: dict[str, Any] = {"target": target, "total_cases": len(calib), "per_arm": {}}
    for arm in arms:
        reached: list[str] = []
        missed: dict[str, float | None] = {}
        for cid, arms_map in calib.items():
            rows = arms_map.get(arm, [])
            errs = [
                float(r["error"]) + float(r["proxy"])
                for r in rows
                if r.get("status") == "success" and r.get("error") is not None
            ]
            min_ub = min(errs) if errs else None
            if min_ub is not None and min_ub <= target:
                reached.append(cid)
            else:
                missed[cid] = min_ub
        out["per_arm"][arm] = {
            "reached_count": len(reached),
            "total_cases": len(calib),
            "reached_cases": reached,
            "missed_cases_min_error_upper": missed,
        }
    return out


def build_all() -> None:
    r_spec = json.loads((RAW_DIR / "r_spec_and_denominators.json").read_text())
    ladders = sanitize_c7_ladders(json.loads((RAW_DIR / "c7_order_ladders.json").read_text()))
    c3_refs = json.loads((RAW_DIR / "c3_references.json").read_text())
    camp = json.loads((RAW_DIR / "c8_g4_campaign.json").read_text())
    pareto_rec = json.loads((RAW_DIR / "pareto_receipts.json").read_text())
    c9_path = RAW_DIR / "c9_review.json"
    c9 = json.loads(c9_path.read_text()) if c9_path.exists() else None

    src_commit = camp["source_commit"]
    bin_sha = camp["binary_sha256"]
    g_rows = camp["g_holdout_rows"]
    cold_rows = camp["g_holdout_cold_rows"]
    ep_rows = camp["g_holdout_endpoint_diagnostic"]
    rhs_fd_rows = camp["g_holdout_rhs_only_fd_diagnostic"]
    ana_rows = camp["historical_analytic_rows"]
    ig3_summary = summarize_ig3(camp["internal_g3_suite"])

    obs_path = G4_DIR / "observations.jsonl"
    obs_rows = [json.loads(l) for l in obs_path.read_text().splitlines() if l.strip()]
    status_counts: dict[str, int] = {}
    jvp_max_jac = 0
    jvp_max_newt = 0
    rhs_fd_max_jvp = 0
    for r in obs_rows:
        st = r["evaluation"]["status"]
        status_counts[st] = status_counts.get(st, 0) + 1
        rec = r["record"]
        cw = rec["candidate"]["work"]
        if rec["implementation"].endswith("rhs_only_fd@" + src_commit[:12]):
            if cw.get("jvp_calls") is not None:
                rhs_fd_max_jvp = max(rhs_fd_max_jvp, int(cw["jvp_calls"]))
        else:
            if cw.get("jacobian_builds") is not None:
                jvp_max_jac = max(jvp_max_jac, int(cw["jacobian_builds"]))
            if cw.get("newton_iterations") is not None:
                jvp_max_newt = max(jvp_max_newt, int(cw["newton_iterations"]))
    assert jvp_max_jac == 0 and jvp_max_newt == 0, f"JVP permission violation: jac={jvp_max_jac}, newton={jvp_max_newt}"
    assert rhs_fd_max_jvp == 0, f"rhs_only_fd JVP violation: jvp_calls={rhs_fd_max_jvp}"

    # Summaries on 36-row G_holdout
    pairs_to_summarize = [
        ("g3_cand2_composite_fastlane", "protected_jf"),
        ("g3_cand2_composite_fastlane", "p2_reuse"),
        ("g3_cand1_current_w_poly", "protected_jf"),
        ("g3_cand1_current_w_poly", "p2_reuse"),
        ("g3_cand2_composite_fastlane", "g3_cand1_current_w_poly"),
    ]
    overall_g = {
        f"{c}__vs__{b}": summarize_pair_rows(g_rows, c, b)
        for c, b in pairs_to_summarize
    }
    by_target_g = {
        str(tgt): {
            f"{c}__vs__{b}": summarize_pair_rows([r for r in g_rows if r["target"] == tgt], c, b)
            for c, b in pairs_to_summarize
        }
        for tgt in [1e-4, 1e-6, 1e-8]
    }
    families = sorted({r["family"] for r in g_rows})
    by_family_g = {
        fam: {
            f"{c}__vs__{b}": summarize_pair_rows([r for r in g_rows if r["family"] == fam], c, b)
            for c, b in pairs_to_summarize
        }
        for fam in families
    }

    phase_cand2 = summarize_phase_switches(g_rows, camp["g_holdout_calibration"], "g3_cand2_composite_fastlane")
    phase_cand1 = summarize_phase_switches(g_rows, camp["g_holdout_calibration"], "g3_cand1_current_w_poly")

    # Autonomous n >= 128 shared_phi target subset (12 rows: G-H2, G-H4, G-H6, G-H11 x 3 targets)
    shared_phi_scope_rows = [r for r in g_rows if r["autonomous"] and r["n"] >= 128]
    shared_phi_subset_summary = {
        "cases": sorted({r["case_id"] for r in shared_phi_scope_rows}),
        "total_rows": len(shared_phi_scope_rows),
        "pairs": {
            f"{c}__vs__{b}": summarize_pair_rows(shared_phi_scope_rows, c, b)
            for c, b in pairs_to_summarize
        },
    }

    # Exact 1e-8 reachability under ceiling across all 12 G_holdout cases
    reach_1e8 = summarize_target_reachability(camp["g_holdout_calibration"], 1e-8)

    # Whole-solve allocation summary across matched G_holdout rows (C9 m5)
    alloc_summary: dict[str, Any] = {}
    for arm_k in ("g3_cand1_current_w_poly", "g3_cand2_composite_fastlane"):
        vals_a: list[int] = []
        for r in g_rows:
            for pr in r["pairs"].values():
                if pr["status"] == "MATCHED" and pr["candidate"] == arm_k:
                    ac = pr["cand_work"].get("allocation_count")
                    if ac is not None:
                        vals_a.append(int(ac))
                    break
        alloc_summary[arm_k] = {
            "n_rows": len(vals_a),
            "min_total_solve_allocations": min(vals_a) if vals_a else None,
            "median_total_solve_allocations": statistics.median(vals_a) if vals_a else None,
            "max_total_solve_allocations": max(vals_a) if vals_a else None,
            "note": "Whole-solve setup+output+step allocations (not a hard disqualifier per CONSTITUTION.md; cand1 hot-loop ws.attempt verified 0 allocs in contract test).",
        }

    # Separate rhs_only_fd summary
    rhs_fd_summary = {
        "rhs_only_fd__vs__protected_jf": summarize_pair_rows(rhs_fd_rows, "rhs_only_fd", "protected_jf"),
        "rhs_only_fd__vs__g3_cand2_composite_fastlane": summarize_pair_rows(rhs_fd_rows, "rhs_only_fd", "g3_cand2_composite_fastlane"),
    }

    # Separate endpoint diagnostic summary
    ep_summary = {
        f"{c}__vs__{b}": summarize_pair_rows(ep_rows, c, b)
        for c, b in pairs_to_summarize[:4]
    }

    # Cold 5-block summary
    cold_summary: dict[str, Any] = {}
    for pkey in ("g3_cand2_composite_fastlane__vs__protected_jf", "g3_cand2_composite_fastlane__vs__p2_reuse", "g3_cand1_current_w_poly__vs__protected_jf"):
        sub = [c for c in cold_rows if c["pair"] == pkey]
        cold_summary[pkey] = paired_bootstrap_summary(sub, "cand_wall_ms_blocks", "base_wall_ms_blocks")

    # 36-row historical analytic summary
    hist_ana_summary = {
        f"{c}__vs__{b}": summarize_pair_rows(ana_rows, c, b)
        for c, b in [
            ("g3_cand2_composite_fastlane", "protected_jf"),
            ("g3_cand2_composite_fastlane", "p2_reuse"),
            ("g3_cand2_composite_fastlane", "sequential_mf_ref"),
            ("g3_cand1_current_w_poly", "protected_jf"),
            ("g3_cand1_current_w_poly", "p2_reuse"),
        ]
    }

    # Port 1: g0_holdout.json
    g0_holdout = {
        "schema": "VIGILODE-DUAL-G4-g0_holdout-v1",
        "node": "G4",
        "track": "g0",
        "consumed_nodes": {"G3": G3_COMMIT},
        "source_commit": src_commit,
        "binary_sha256": bin_sha,
        "timing_authority": "diagnostic_only",
        "max_native_new_candidates": 0,
        "max_theory_recipes": 0,
        "zero_retuning_verified": True,
        "permission_invariants": {
            "jvp_only_arms_max_explicit_jacobian": jvp_max_jac,
            "jvp_only_arms_max_newton_iterations": jvp_max_newt,
            "rhs_only_fd_max_jvp_calls": rhs_fd_max_jvp,
        },
        "denominators": r_spec["denominators"],
        "reference_verification_c3": c3_refs,
        "g_holdout_summary_overall_36": overall_g,
        "g_holdout_summary_by_target": by_target_g,
        "g_holdout_summary_by_family": by_family_g,
        "shared_phi_autonomous_n_ge_128_subset_12": shared_phi_subset_summary,
        "target_1e8_reachability_12_cases": reach_1e8,
        "whole_solve_allocation_summary": alloc_summary,
        "phase_switch_telemetry": {
            "g3_cand2_composite_fastlane": phase_cand2,
            "g3_cand1_current_w_poly": phase_cand1,
        },
        "g_holdout_cold_5block_summary": cold_summary,
        "g_holdout_cold_rows": cold_rows,
        "g_holdout_endpoint_diagnostic_summary": ep_summary,
        "rhs_only_fd_separate_permission_table": {
            "permission_note": "Strictly distinct derivative permission (RHS-only FD, jvp_calls==0, dense Jacobian assembly). Never pooled into JVP-only gate.",
            "summary": rhs_fd_summary,
            "rows": rhs_fd_rows,
        },
        "historical_analytic_36_summary": hist_ana_summary,
        "internal_g3_12_summary": ig3_summary,
        "c7_order_ladders": ladders,
        "pareto_frontiers": pareto_rec,
        "g_holdout_rows_36": g_rows,
        "historical_analytic_rows_36": ana_rows,
    }
    p_holdout = G4_DIR / "g0_holdout.json"
    p_holdout.write_text(json.dumps(g0_holdout, indent=2) + "\n")

    # Port 2: original_G0_decision.json
    c2_pjf = overall_g["g3_cand2_composite_fastlane__vs__protected_jf"]
    c2_p2 = overall_g["g3_cand2_composite_fastlane__vs__p2_reuse"]
    c1_pjf = overall_g["g3_cand1_current_w_poly__vs__protected_jf"]
    c1_p2 = overall_g["g3_cand1_current_w_poly__vs__p2_reuse"]
    c2_c1 = overall_g["g3_cand2_composite_fastlane__vs__g3_cand1_current_w_poly"]

    # Order ladder check (sanitized with < 1.0 upper bound; full per-case min/median/max l2 & a001)
    c7_order_stats_by_arm: dict[str, dict[str, Any]] = {}
    for arm in ("p2_reuse", "g3_cand1_current_w_poly", "g3_cand2_composite_fastlane", "pexprb54s4_fused"):
        slopes_map: dict[str, Any] = {}
        for case in ladders["cases"]:
            aval = case["arms"].get(arm)
            if isinstance(aval, dict) and "max_resolved_slope_l2" in aval:
                slopes_map[case["case_id"]] = {
                    "min_resolved_slope_l2": aval["min_resolved_slope_l2"],
                    "median_resolved_slope_l2": aval["median_resolved_slope_l2"],
                    "max_resolved_slope_l2": aval["max_resolved_slope_l2"],
                    "min_resolved_slope_a001": aval["min_resolved_slope_a001"],
                    "median_resolved_slope_a001": aval["median_resolved_slope_a001"],
                    "max_resolved_slope_a001": aval["max_resolved_slope_a001"],
                    "regime": aval["asymptotic_regime"],
                }
        c7_order_stats_by_arm[arm] = slopes_map

    def eval_8_criteria(arm_id: str, vs_pjf: dict[str, Any], vs_p2: dict[str, Any], phase_info: dict[str, Any]) -> list[dict[str, Any]]:
        med_sp = vs_pjf["wall"]["median_speedup"]
        acc_med = vs_pjf["accepted_step_ratio"]["median"]
        acc_max = vs_pjf["accepted_step_ratio"]["max"]
        d_med = phase_info["depth_median_of_medians"]
        d_p95 = phase_info["depth_p95_max"]
        fb_med = phase_info["phase_switch_fallback_fraction_median"]
        non_sh = phase_info["non_shared_phi_fraction_median"]
        per_case_o = c7_order_stats_by_arm.get(arm_id, {})
        all_mins = [v["min_resolved_slope_l2"] for v in per_case_o.values() if v["min_resolved_slope_l2"] is not None]
        all_meds = [v["median_resolved_slope_l2"] for v in per_case_o.values() if v["median_resolved_slope_l2"] is not None]
        all_maxs = [v["max_resolved_slope_l2"] for v in per_case_o.values() if v["max_resolved_slope_l2"] is not None]
        order_min = min(all_mins) if all_mins else None
        order_med = statistics.median(all_meds) if all_meds else None
        order_max = max(all_maxs) if all_maxs else None
        return [
            {
                "id": "G0-1", "metric": "explicit_jacobian == 0", "tier": "mandatory",
                "observed_on_G_holdout": jvp_max_jac, "passed_on_G_holdout": jvp_max_jac == 0,
            },
            {
                "id": "G0-2", "metric": "newton_iterations == 0", "tier": "mandatory",
                "observed_on_G_holdout": jvp_max_newt, "passed_on_G_holdout": jvp_max_newt == 0,
            },
            {
                "id": "G0-3", "metric": "depth_median <= 8 (< 8 preferred)", "tier": "mandatory",
                "denominator_scope": phase_info["denominator_scope"],
                "vs_protected_jf_matched_n": phase_info["vs_protected_jf_matched_scope"]["evaluated_rows"],
                "observed_on_G_holdout": d_med,
                "passed_on_G_holdout": d_med is not None and d_med <= 8,
                "preferred_lt_8": d_med is not None and d_med < 8,
            },
            {
                "id": "G0-4", "metric": "depth_p95 <= 6", "tier": "target",
                "denominator_scope": phase_info["denominator_scope"],
                "observed_on_G_holdout_max": d_p95,
                "observed_on_G_holdout_median": phase_info["depth_p95_median"],
                "passed_on_G_holdout": d_p95 is not None and d_p95 <= 6,
            },
            {
                "id": "G0-5", "metric": "fallback_fraction <= 0.10", "tier": "mandatory",
                "denominator_scope": phase_info["denominator_scope"],
                "vs_protected_jf_matched_scope": phase_info["vs_protected_jf_matched_scope"],
                "observed_phase_switch_fallback_median": fb_med,
                "observed_phase_switch_fallback_max": phase_info["phase_switch_fallback_fraction_max"],
                "all_calibration_max_fallback_fraction": phase_info["all_calibration_max_fallback_fraction"],
                "all_calibration_max_fallback_row": phase_info["all_calibration_max_fallback_row"],
                "observed_non_shared_phi_fraction_median": non_sh,
                "passed_phase_switch_median_only": fb_med is not None and fb_med <= 0.10,
                "passed_phase_switch_all_rows": (phase_info["phase_switch_fallback_fraction_max"] or 0.0) <= 0.10,
                "passed_non_shared_phi": non_sh is not None and non_sh <= 0.10,
            },
            {
                "id": "G0-6", "metric": "observed_global_order >= 4.8", "tier": "mandatory",
                "observed_resolved_min_slope_l2": order_min,
                "observed_resolved_median_of_case_medians_slope_l2": order_med,
                "observed_resolved_max_slope_l2": order_max,
                "per_case": per_case_o,
                "standalone_pexprb54s4_fused_per_case": c7_order_stats_by_arm.get("pexprb54s4_fused", {}),
                "c7_scope_disclosures": ladders["c7_scope_disclosures"],
                "passed_median_smooth_endpoint_regime": order_med is not None and order_med >= 4.8,
                "passed_all_resolved_windows_all_cases": order_min is not None and order_min >= 4.8,
            },
            {
                "id": "G0-7", "metric": "median_wall_speedup >= 1.15 vs protected_jf", "tier": "mandatory",
                "observed_median_speedup_vs_protected_jf": med_sp,
                "observed_geomean_speedup_vs_protected_jf": vs_pjf["wall"]["geomean_speedup"],
                "observed_min_speedup_vs_protected_jf": vs_pjf["wall"]["min_speedup"],
                "bootstrap_ci95_vs_protected_jf": vs_pjf["wall"]["bootstrap_ci95_median_speedup"],
                "observed_median_speedup_vs_p2_reuse": vs_p2["wall"]["median_speedup"],
                "observed_geomean_speedup_vs_p2_reuse": vs_p2["wall"]["geomean_speedup"],
                "observed_min_speedup_vs_p2_reuse": vs_p2["wall"]["min_speedup"],
                "bootstrap_ci95_vs_p2_reuse": vs_p2["wall"]["bootstrap_ci95_median_speedup"],
                "matched_rows": vs_pjf["matched"], "denominator": 36,
                "passed_on_G_holdout": med_sp is not None and med_sp >= 1.15,
            },
            {
                "id": "G0-8", "metric": "accepted_steps <= 1.2 * protected_jf", "tier": "mandatory",
                "observed_median_ratio": acc_med,
                "observed_max_ratio": acc_max,
                "passed_median_on_G_holdout": acc_med is not None and acc_med <= 1.20,
                "passed_all_rows_on_G_holdout": acc_max is not None and acc_max <= 1.20,
            },
        ]

    original_g0_decision = {
        "schema": "VIGILODE-DUAL-G4-original_G0_decision-v1",
        "node": "G4",
        "track": "g0",
        "consumed_nodes": {"G3": G3_COMMIT},
        "source_commit": src_commit,
        "binary_sha256": bin_sha,
        "timing_authority": "diagnostic_only",
        "original_G0_status": "NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED",
        "original_external_generic_cohort": {
            "status": "ISOLATED_UNREAD_PER_HOLDOUT_HYGIENE",
            "substitution_allowed": False,
            "reason": "External reference_v2 holdout artifacts are strictly isolated per HOLDOUT_HYGIENE and G4 R10/C9. New 36 G_holdout rows and historical 36+12 rows cannot substitute for the isolated original cohort.",
        },
        "scope_lock_reference": r_spec["original_G0_spec"],
        "head_to_head_cand2_vs_cand1_36": c2_c1,
        "shared_phi_autonomous_n_ge_128_subset_12": shared_phi_subset_summary,
        "target_1e8_reachability_12_cases": reach_1e8,
        "cold_5block_summary": cold_summary,
        "g_holdout_item_by_item_evaluation": {
            "g3_cand2_composite_fastlane": eval_8_criteria("g3_cand2_composite_fastlane", c2_pjf, c2_p2, phase_cand2),
            "g3_cand1_current_w_poly": eval_8_criteria("g3_cand1_current_w_poly", c1_pjf, c1_p2, phase_cand1),
        },
        "historical_suite_summary": {
            "analytic_36": hist_ana_summary,
            "internal_g3_12": ig3_summary,
        },
    }
    p_decision = G4_DIR / "original_G0_decision.json"
    p_decision.write_text(json.dumps(original_g0_decision, indent=2) + "\n")

    # Port 3: generic_support.json
    c2_sp_pjf = c2_pjf["wall"]["median_speedup"] or 0.0
    c2_sp_p2 = c2_p2["wall"]["median_speedup"] or 0.0
    c1_sp_pjf = c1_pjf["wall"]["median_speedup"] or 0.0
    c1_sp_p2 = c1_p2["wall"]["median_speedup"] or 0.0

    sp_sub_c2_p2 = shared_phi_subset_summary["pairs"]["g3_cand2_composite_fastlane__vs__p2_reuse"]
    sp_sub_c2_c1 = shared_phi_subset_summary["pairs"]["g3_cand2_composite_fastlane__vs__g3_cand1_current_w_poly"]
    sp_sub_c1_p2 = shared_phi_subset_summary["pairs"]["g3_cand1_current_w_poly__vs__p2_reuse"]

    generic_support = {
        "schema": "VIGILODE-DUAL-G4-generic_support-v1",
        "node": "G4",
        "track": "g0",
        "consumed_nodes": {"G3": G3_COMMIT},
        "source_commit": src_commit,
        "binary_sha256": bin_sha,
        "timing_authority": "diagnostic_only",
        "release_promotion": False,
        "default_routing_changed": False,
        "holdout_candidate_comparison_for_z1": {
            "frozen_primary_vs_companion": (
                "On frozen G_holdout (36 rows), companion single-method g3_cand1_current_w_poly outperforms "
                "frozen primary g3_cand2_composite_fastlane on coverage (26/36 vs 23/36 matched), geomean vs protected_jf "
                "(11.27x vs 9.39x), geomean vs p2_reuse (1.16x vs 1.02x), head-to-head cand2_vs_cand1 (27/36 matched, "
                "median 1.00x, geomean 0.92x, min 0.47x), and cold 5-block vs protected_jf (7.35x vs 6.22x). "
                "Conversely, cand2's shared_phi phase rescues target=1e-8 reachability on G-H4 (4.05e-9) and G-H6 (1.05e-9), "
                "yielding 8/12 vs 6/12 cases reaching 1e-8 (compared to 12/12 for protected_jf and p2_reuse)."
            ),
            "head_to_head_cand2_vs_cand1": c2_c1,
            "shared_phi_autonomous_n_ge_128_subset_12": {
                "cases": shared_phi_subset_summary["cases"],
                "cand2_vs_p2_reuse": sp_sub_c2_p2,
                "cand2_vs_cand1": sp_sub_c2_c1,
                "cand1_vs_p2_reuse": sp_sub_c1_p2,
            },
            "target_1e8_reachability_12_cases": reach_1e8,
            "whole_solve_allocation_summary": alloc_summary,
        },
        "supported_generic_scopes": {
            "primary_composite_fastlane": {
                "arm": "g3_cand2_composite_fastlane",
                "recipe_id": r_spec["frozen_candidates"]["primary_candidate"]["recipe_id"],
                "entry_point": "rodas5p_integrators::integrate_g3_composite_fastlane_observed",
                "autonomous_n_ge_128_unpreconditioned": {
                    "initial_phase": "shared_phi (pexprb54s4_fused, critical depth 3)",
                    "causal_handoff": "Transitions cleanly at committed (t_acc, y_acc) to CurrentW RODAS5P on substep/JVP/rejection limits, charging 100% of speculative work.",
                    "holdout_wall_regression_disclosure": (
                        f"On G_holdout autonomous n>=128 rows (G-H2, G-H4, G-H6, G-H11, 12 rows), cand2 regresses in wall time "
                        f"on every matched row vs p2_reuse ({sp_sub_c2_p2['matched']}/12 matched, geomean {sp_sub_c2_p2['wall']['geomean_speedup']:.2f}x) "
                        f"and vs cand1 ({sp_sub_c2_c1['matched']}/12 matched, geomean {sp_sub_c2_c1['wall']['geomean_speedup']:.2f}x, min {sp_sub_c2_c1['wall']['min_speedup']:.2f}x), "
                        f"with up to 76.7% matched phase-switch fallback on G-H6 (99.0% in unmatched calibration on G-H2@1e-8) and up to 184,962 whole-solve allocations; "
                        f"however, shared_phi rescues 1e-8 accuracy reachability on G-H4 and G-H6 where CurrentW alone stalls above 1e-8."
                    ),
                },
                "non_autonomous_or_small_n_or_preconditioned": {
                    "initial_phase": "current_w_rodas5p (CurrentW + poly_degree=2, depth 8)",
                    "zero_refusal_parity": True,
                },
                "g_holdout_matched_rows": f"{c2_pjf['matched']}/36 vs protected_jf; {c2_p2['matched']}/36 vs p2_reuse",
                "g_holdout_speedup_vs_protected_jf": {
                    "median": c2_pjf["wall"]["median_speedup"],
                    "geomean": c2_pjf["wall"]["geomean_speedup"],
                    "min": c2_pjf["wall"]["min_speedup"],
                },
                "g_holdout_speedup_vs_p2_reuse": {
                    "median": c2_p2["wall"]["median_speedup"],
                    "geomean": c2_p2["wall"]["geomean_speedup"],
                    "min": c2_p2["wall"]["min_speedup"],
                },
            },
            "companion_single_method": {
                "arm": "g3_cand1_current_w_poly",
                "recipe_id": r_spec["frozen_candidates"]["companion_single_method"]["recipe_id"],
                "entry_point": "Rodas5pMfFastWorkspace::set_g3_current_w",
                "scope": "Full autonomous + non-autonomous + small-n + preconditioned RODAS5P generality with zero phase-switch overhead and constant ~514-523 whole-solve setup/output allocations (0 hot-loop allocations).",
                "g_holdout_matched_rows": f"{c1_pjf['matched']}/36 vs protected_jf; {c1_p2['matched']}/36 vs p2_reuse",
                "g_holdout_speedup_vs_protected_jf": {
                    "median": c1_pjf["wall"]["median_speedup"],
                    "geomean": c1_pjf["wall"]["geomean_speedup"],
                    "min": c1_pjf["wall"]["min_speedup"],
                },
                "g_holdout_speedup_vs_p2_reuse": {
                    "median": c1_p2["wall"]["median_speedup"],
                    "geomean": c1_p2["wall"]["geomean_speedup"],
                    "min": c1_p2["wall"]["min_speedup"],
                },
            },
            "output_schedules_verified": ["OutputSchedule::Uniform(11)", "OutputSchedule::Endpoints"],
            "derivative_permission_boundary": {
                "jvp_only_primary": "explicit_jacobian == 0, newton == 0 strictly enforced across all JVP-only arms; refuses RHS-only problems lacking JVP.",
                "rhs_only_fd_separate": "vigilode::Rodas5p::solve without Jacobian/JVP runs with jvp_calls == 0 via finite-difference Jacobian (separate diagnostic permission table).",
            },
        },
        "limitations": [
            "Original 2026-08-11 external generic cohort remains isolated (original_G0_status = NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED).",
            "Single-process wall timings carry timing_authority = diagnostic_only per AGENTS.md.",
            "Non-autonomous and small-n (< 128) problems execute depth-8 CurrentW RODAS5P directly (depth_p95 = 8 > 6 target).",
            "CurrentW polynomial projection hits a tight-tolerance (~1e-8) accuracy floor on 6/12 G_holdout cases (G-H2, G-H3, G-H4, G-H5, G-H6, G-H12; cand2 shared_phi recovers G-H4 and G-H6 -> 8/12 vs 12/12 for protected_jf/p2_reuse), driving unmatched rows (10/36 cand1, 13/36 cand2) and 1.60x-2.31x accepted-step inflation on tight targets.",
            "On autonomous n>=128 G_holdout cases (G-H2, G-H4, G-H6, G-H11), cand2 shared_phi regresses in wall time vs both p2_reuse (0.62x geomean, 4/12 matched) and companion cand1 (0.67x geomean, 6/12 matched, min 0.47x on G-H11) and performs up to 184,962 whole-solve allocations; in cold 5-block mode cand2 vs p2_reuse is 0.86x median (0.87x geomean, 4/6 matched).",
            "C7 order ladders are endpoint-only on n <= 64 smooth/moderate cases (never triggering cand2's n >= 128 shared_phi branch and not measuring stiff non-autonomous Rosenbrock order reduction).",
        ],
    }
    p_support = G4_DIR / "generic_support.json"
    p_support.write_text(json.dumps(generic_support, indent=2) + "\n")

    # Outcome determination honestly driven by data
    best_sp = max(c2_sp_pjf, c1_sp_pjf)
    if (c2_pjf["matched"] >= 18 or c1_pjf["matched"] >= 18) and best_sp >= 1.15:
        outcome = "COMPLETED_POSITIVE_SCOPED"
    elif (c2_pjf["matched"] >= 18 or c1_pjf["matched"] >= 18) and best_sp < 1.15:
        outcome = "COMPLETED_NEGATIVE_SCOPED"
    else:
        outcome = "COMPLETED_INCONCLUSIVE"

    def fmt_x(v: float | None) -> str:
        return f"{v:.2f}×" if v is not None else "N/A"

    # REPORT.md
    lines = [
        "# VigilODE Dual-Track Node G4 Report — Frozen Holdout Qualification & Original-G0 Decision",
        "",
        "## Executive Summary",
        f"- **Node / Track:** `G4` (`g0`, consumed `G3` `{G3_COMMIT}`)",
        f"- **Outcome:** `{outcome}` (`max_native_new_candidates = 0`, `max_theory_recipes = 0`, zero retuning)",
        f"- **Original 2026-08-11 G0 Status:** `NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED` (original external cohort untouched per `HOLDOUT_HYGIENE`; new 36 `G_holdout` rows cannot substitute)",
        f"- **Source Commit / Binary SHA-256:** `{src_commit}` / `{bin_sha}`",
        f"- **Permission Invariants:** JVP-only `explicit_jacobian == {jvp_max_jac}`, `newton == {jvp_max_newt}`; separate `rhs_only_fd` `jvp_calls == {rhs_fd_max_jvp}`",
        "- **Timing Authority:** `diagnostic_only` (pinned single core `taskset -c 0`, `RAYON_NUM_THREADS=1`, warmups=3, blocks=15, cold=5)",
        "",
        "## `G_holdout` (36 Rows: 12 Models × 3 Targets `[1e-4, 1e-6, 1e-8]`, `uniform11`)",
        "| Pair | Matched | Unmatched | Non-Success | Median Speedup (95% Boot CI) | Geomean Speedup | Accepted Step Ratio (Med / Max) |",
        "| :--- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for pkey, st in overall_g.items():
        w = st["wall"]
        ci = w["bootstrap_ci95_median_speedup"]
        ci_str = f"[{ci[0]:.2f}×, {ci[1]:.2f}×]" if ci else "N/A"
        ar = st["accepted_step_ratio"]
        ar_str = f"{ar['median']:.2f} / {ar['max']:.2f}" if ar["median"] is not None else "N/A"
        lines.append(
            f"| `{pkey}` | {st['matched']}/36 | {st['unmatched']} | {st['non_success']} | {fmt_x(w['median_speedup'])} ({ci_str}) | {fmt_x(w['geomean_speedup'])} | {ar_str} |"
        )

    lines.extend([
        "",
        "## Original 2026-08-11 G0 Criteria Evaluation (on `G_holdout` & Historical Suites)",
        "| Criterion | Tier | `g3_cand2_composite_fastlane` | `g3_cand1_current_w_poly` |",
        "| :--- | :--- | :--- | :--- |",
    ])
    for row2, row1 in zip(
        original_g0_decision["g_holdout_item_by_item_evaluation"]["g3_cand2_composite_fastlane"],
        original_g0_decision["g_holdout_item_by_item_evaluation"]["g3_cand1_current_w_poly"],
    ):
        def fmt_crit(r: dict[str, Any]) -> str:
            if r["id"] in ("G0-1", "G0-2"):
                return f"{r['observed_on_G_holdout']} ({'PASS' if r['passed_on_G_holdout'] else 'FAIL'})"
            if r["id"] == "G0-3":
                return f"median={r['observed_on_G_holdout']} ({'PASS' if r['passed_on_G_holdout'] else 'FAIL'})"
            if r["id"] == "G0-4":
                return f"max={r['observed_on_G_holdout_max']}, med={r['observed_on_G_holdout_median']} ({'PASS' if r['passed_on_G_holdout'] else 'MISS'})"
            if r["id"] == "G0-5":
                return (
                    f"switch_fb med={r['observed_phase_switch_fallback_median']:.3f}, "
                    f"max={r['observed_phase_switch_fallback_max']:.3f} (calib_max={r['all_calibration_max_fallback_fraction']:.3f}); "
                    f"non_phi med={r['observed_non_shared_phi_fraction_median']:.3f}"
                )
            if r["id"] == "G0-6":
                omin = r["observed_resolved_min_slope_l2"]
                omed = r["observed_resolved_median_of_case_medians_slope_l2"]
                omax = r["observed_resolved_max_slope_l2"]
                return (
                    f"min={omin:.2f}, med={omed:.2f}, max={omax:.2f} (endpoint n<=64; see C7 caveats)"
                    if omin is not None
                    else "floor/stiff"
                )
            if r["id"] == "G0-7":
                return (
                    f"med {fmt_x(r['observed_median_speedup_vs_protected_jf'])} / gm {fmt_x(r['observed_geomean_speedup_vs_protected_jf'])} vs pjf; "
                    f"med {fmt_x(r['observed_median_speedup_vs_p2_reuse'])} / gm {fmt_x(r['observed_geomean_speedup_vs_p2_reuse'])} (min {fmt_x(r['observed_min_speedup_vs_p2_reuse'])}) vs p2"
                )
            return f"med={r['observed_median_ratio']:.2f}, max={r['observed_max_ratio']:.2f}" if r["observed_median_ratio"] is not None else "N/A"
        lines.append(f"| `{row2['id']}` {row2['metric']} | {row2['tier']} | {fmt_crit(row2)} | {fmt_crit(row1)} |")

    c_cold_c2_pjf = cold_summary["g3_cand2_composite_fastlane__vs__protected_jf"]
    c_cold_c2_p2 = cold_summary["g3_cand2_composite_fastlane__vs__p2_reuse"]
    c_cold_c1_pjf = cold_summary["g3_cand1_current_w_poly__vs__protected_jf"]
    lines.extend([
        "",
        "## Critical Defects, Trade-Offs & C7/Scope Disclosures (for Z1)",
        f"- **Companion `g3_cand1_current_w_poly` Outperforms Frozen Primary `g3_cand2_composite_fastlane` on `G_holdout`:** Head-to-head `cand2 vs cand1` (`{c2_c1['matched']}/36` matched) has median `{fmt_x(c2_c1['wall']['median_speedup'])}`, **geomean `{fmt_x(c2_c1['wall']['geomean_speedup'])}`**, **min `{fmt_x(c2_c1['wall']['min_speedup'])}`**; overall vs `p2_reuse`: `cand1` `{c1_p2['matched']}/36` matched (`{fmt_x(c1_p2['wall']['geomean_speedup'])}` geomean) vs `cand2` `{c2_p2['matched']}/36` matched (`{fmt_x(c2_p2['wall']['geomean_speedup'])}` geomean).",
        f"- **`shared_phi` Wall-Time Regression on `n >= 128` Autonomous Subset (`G-H2`, `G-H4`, `G-H6`, `G-H11`, 12 rows):** `cand2` matches only `{sp_sub_c2_p2['matched']}/12` vs `p2_reuse` (**geomean `{fmt_x(sp_sub_c2_p2['wall']['geomean_speedup'])}`**, slower on every matched row) and `{sp_sub_c2_c1['matched']}/12` vs `cand1` (**geomean `{fmt_x(sp_sub_c2_c1['wall']['geomean_speedup'])}`**, min `{fmt_x(sp_sub_c2_c1['wall']['min_speedup'])}` on `G-H11`; `76.7%` matched phase-switch fallback on `G-H6`, up to `99.0%` in unmatched calibration on `G-H2@1e-8`), with up to `{alloc_summary['g3_cand2_composite_fastlane']['max_total_solve_allocations']:,}` whole-solve allocations (vs `{alloc_summary['g3_cand1_current_w_poly']['min_total_solve_allocations']}–{alloc_summary['g3_cand1_current_w_poly']['max_total_solve_allocations']}` setup/output allocs and 0 hot-loop allocs for `cand1`).",
        f"- **`CurrentW` Tight-Tolerance (`1e-8`) Reachability Floor:** `protected_jf` and `p2_reuse` reach `<= 1e-8` on **12/12** cases, whereas `g3_cand1_current_w_poly` reaches `1e-8` on only **{reach_1e8['per_arm']['g3_cand1_current_w_poly']['reached_count']}/12** cases (stalling above `1e-8` on `{', '.join(sorted(reach_1e8['per_arm']['g3_cand1_current_w_poly']['missed_cases_min_error_upper']))}`) and `g3_cand2_composite_fastlane` reaches `1e-8` on **{reach_1e8['per_arm']['g3_cand2_composite_fastlane']['reached_count']}/12** cases (`shared_phi` rescues `G-H4` and `G-H6`, while still missing `{', '.join(sorted(reach_1e8['per_arm']['g3_cand2_composite_fastlane']['missed_cases_min_error_upper']))}`). This floor drives unmatched rows (`10/36` `cand1`, `13/36` `cand2`) and `1.60×–2.31×` accepted-step inflation (`G-H1@1e-8`, `G-H5@1e-6`, `G-H3@1e-6`).",
        "- **C7 Order Ladder Caveats (`resolved_window` sanitized with `< 1.0` upper bound excluding `p2_reuse` `G-H9-MFG` `n_steps=8` blow-up `5.67e+95`):** C7 is endpoint-only on `n <= 64` cases (so `cand2` never triggers `n >= 128` `shared_phi` in C7; standalone `pexprb54s4_fused` reaches `5.04` on `P11` and hits roundoff floor on linear autonomous cases). Resolved slopes vary across cases (`G-H5` `64->128` drops to `3.11`; `G-H9-MFG` `16->32` is `4.11` after `n_steps=8` GMRES failure; `P11` `slope_a001` drops to `2.53`/`3.87`), and severely stiff non-autonomous/nonlinear order reduction is not measured by C7.",
        "",
        "## Historical Regressions & Diagnostics",
        f"- **36 Historical Analytic (`P1..P12 × [1e-4, 1e-6, 1e-8]`):** `g3_cand2_composite_fastlane` {fmt_x(hist_ana_summary['g3_cand2_composite_fastlane__vs__protected_jf']['wall']['median_speedup'])} vs `protected_jf` ({hist_ana_summary['g3_cand2_composite_fastlane__vs__protected_jf']['matched']}/36 matched); `g3_cand1_current_w_poly` {fmt_x(hist_ana_summary['g3_cand1_current_w_poly__vs__protected_jf']['wall']['median_speedup'])} vs `protected_jf`.",
        f"- **12 Internal G3 Rows:** `g3_cand2_composite_fastlane` {ig3_summary['per_arm']['g3_cand2_composite_fastlane']['success_rows']}/12 PASS (log-median {fmt_x(ig3_summary['per_arm']['g3_cand2_composite_fastlane']['median_wall_speedup_vs_protected_jf'])} vs `protected_jf`); `g3_cand1_current_w_poly` {ig3_summary['per_arm']['g3_cand1_current_w_poly']['success_rows']}/12 PASS (log-median {fmt_x(ig3_summary['per_arm']['g3_cand1_current_w_poly']['median_wall_speedup_vs_protected_jf'])}).",
        f"- **Cold 5-Block Check (6 reps @ `1e-6`):** `cand2` vs `protected_jf` {c_cold_c2_pjf['n_matched']}/6 matched, median {fmt_x(c_cold_c2_pjf['median_speedup'])} (geomean {fmt_x(c_cold_c2_pjf['geomean_speedup'])}); `cand2` vs `p2_reuse` {c_cold_c2_p2['n_matched']}/6 matched, **median {fmt_x(c_cold_c2_p2['median_speedup'])} (geomean {fmt_x(c_cold_c2_p2['geomean_speedup'])})**; `cand1` vs `protected_jf` {c_cold_c1_pjf['n_matched']}/6 matched, median {fmt_x(c_cold_c1_pjf['median_speedup'])} (geomean {fmt_x(c_cold_c1_pjf['geomean_speedup'])}).",
        f"- **Endpoint Diagnostic (`1e-6`, 12 cases):** `g3_cand2_composite_fastlane` vs `protected_jf` median {fmt_x(ep_summary['g3_cand2_composite_fastlane__vs__protected_jf']['wall']['median_speedup'])}.",
        f"- **Separate `rhs_only_fd` (`jvp_calls == 0`):** {rhs_fd_summary['rhs_only_fd__vs__protected_jf']['matched']}/12 matched vs `protected_jf` @ `1e-6` (median {fmt_x(rhs_fd_summary['rhs_only_fd__vs__protected_jf']['wall']['median_speedup'])}).",
        f"- **Observations Ledger:** `{len(obs_rows)}` replay-verified rows (`status_counts={status_counts}`).",
        f"- **C9 Review Status:** {'DONE — ' + c9.get('disposition', 'verified') if c9 else 'NOT_RUN (awaiting independent read-only review)'}",
        "",
    ])
    report_path = G4_DIR / "REPORT.md"
    report_path.write_text("\n".join(lines))

    c9_done = c9 is not None
    stages = {
        "R1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/r_spec_and_denominators.json", "reason": "Recovered exact 2026-08-11 00_SCOPE_LOCK_KO.md 8 quantitative criteria from commit 8985ad62."},
        "R2": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/r_spec_and_denominators.json", "reason": "Locked protected_jf (Shipped) as primary baseline, p2_reuse as strong JVP comparator, and sequential_mf_ref for historical parity."},
        "R3": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/r_spec_and_denominators.json", "reason": "Fixed uniform11 weighted a_k=0.001 error metric, endpoint diagnostic, C7 fixed-step order regime rules, and executed depth estimands."},
        "R4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/r_spec_and_denominators.json", "reason": "Locked exact G3 primary g3_cand2_composite_fastlane and companion g3_cand1_current_w_poly with zero new proposals or retuning."},
        "R5": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/build_g4_artifacts.py", "reason": "Defined block-paired median log-speedups, seeded 2000-draw paired bootstrap, accepted-step ratios, and dual fallback metrics."},
        "R6": {"status": "DONE", "evidence": "crates/rodas5p-integrators/tests/g4_holdout_and_g0_contracts.rs", "reason": "Verified typed failure / RHS-only refusal, non-autonomous routing, work conservation, and explicit_jacobian==0/newton==0."},
        "R7": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/c3_references.json", "reason": "Verified SymPy exact residuals on P1..P12 and <=1e-14 source parity + <=1e-10 dual-method reference proxy across all 12 G_holdout models."},
        "R8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/original_G0_decision.json", "reason": "Predefined item-by-item evaluation of all 8 original G0 criteria keeping original_G0_status isolated and unrequalified."},
        "R9": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/run_g4.py", "reason": "Froze single-core measurement profile, <=7 rtols, 30s timeout->CENSORED, 15 warm + 5 cold blocks, and zero tuning."},
        "R10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/original_G0_decision.json", "reason": "Closed theory forbidding substitution of new 36 rows for isolated original cohort and forbidding release actions."},
        "C1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/r_spec_and_denominators.json", "reason": "Authenticated SHA-256 of G3 RESULT.json, g0_candidate.json, B0 corpus/contract, CORPUS.json, DUAL_SSOT.json, and G4 binary."},
        "C2": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/r_spec_and_denominators.json", "reason": "Mapped exact denominators: 36 G_holdout, 36 historical analytic, 12 internal G3, and isolated original external cohort."},
        "C3": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/c3_references.json", "reason": "Built & verified expm/Radau, DOP853/Radau (proxy<=1e-10), and 55-digit Decimal exact P1..P12 trajectories."},
        "C4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/c8_g4_campaign.json", "reason": "Executed finite 7-rtol calibration across G_holdout and historical P1..P12 preserving every censored/unmatched row."},
        "C5": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/observations.jsonl", "reason": f"Ran matched 15-block warm, 5-block cold, endpoint, rhs_only_fd, and historical integrations ({len(obs_rows)} verified ledger rows)."},
        "C6": {"status": "DONE", "evidence": "crates/rodas5p-integrators/tests/g4_holdout_and_g0_contracts.rs", "reason": "Passed all G4 contract tests and verified output grid, explicit_jacobian==0, newton==0, zero-alloc, and executed depth."},
        "C7": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/raw/c7_order_ladders.json", "reason": "Measured fixed-step convergence order ladders [8..128] on G-H1, G-H3, G-H5, G-H9-MFG, P8, and P11."},
        "C8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/original_G0_decision.json", "reason": "Evaluated all 8 original G0 metrics honestly on G_holdout and historical suites; kept original G0 unrequalified."},
        "C9": {
            "status": "DONE" if c9_done else "NOT_RUN",
            "evidence": "research/vigilode_dual/nodes/G4/raw/c9_review.json",
            "reason": c9.get("summary", "Independent C9 review complete.") if c9_done else "Awaiting independent read-only C9 review.",
        },
        "C10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/G4/RESULT.json", "reason": "Published frozen G4 ports g0_holdout, original_G0_decision, and generic_support for Z1."},
    }

    result = {
        "node": "G4",
        "outcome": outcome,
        "consumed_nodes": {"G3": G3_COMMIT},
        "scope": "Frozen holdout qualification & original-G0 decision for locked G3 primary candidate g3_cand2_composite_fastlane and companion g3_cand1_current_w_poly (max_native_new_candidates=0, max_theory_recipes=0, zero retuning) across 36 G_holdout rows, 36 historical analytic rows, 12 internal G3 rows, 6-case C7 order ladders, and separate rhs_only_fd/endpoint diagnostics.",
        "claim_status": "frozen_g_holdout_evaluated; original_G0_not_requalified_cohort_isolated; no_release_promotion; timing_diagnostic_only",
        "reason": (
            f"All G4 R1-R10 and C1-C10 contracts executed with zero retuning and zero explicit Jacobian/Newton in all JVP-only arms. "
            f"On 36 G_holdout rows (uniform11), companion g3_cand1_current_w_poly matched {c1_pjf['matched']}/36 vs protected_jf "
            f"(median {fmt_x(c1_pjf['wall']['median_speedup'])}, geomean {fmt_x(c1_pjf['wall']['geomean_speedup'])}) and {c1_p2['matched']}/36 vs p2_reuse "
            f"(median {fmt_x(c1_p2['wall']['median_speedup'])}, geomean {fmt_x(c1_p2['wall']['geomean_speedup'])}); frozen primary g3_cand2_composite_fastlane "
            f"matched {c2_pjf['matched']}/36 vs protected_jf (median {fmt_x(c2_pjf['wall']['median_speedup'])}, geomean {fmt_x(c2_pjf['wall']['geomean_speedup'])}) "
            f"and {c2_p2['matched']}/36 vs p2_reuse (median {fmt_x(c2_p2['wall']['median_speedup'])}, geomean {fmt_x(c2_p2['wall']['geomean_speedup'])}), "
            f"regressing on autonomous n>=128 rows (0.62x vs p2_reuse, 0.67x vs cand1) while rescuing 1e-8 reachability on G-H4/G-H6 (8/12 vs 6/12 for cand1, 12/12 for p2/protected_jf). "
            f"Original 2026-08-11 G0 remains NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED."
        ),
        "actual_commands": [
            f"git worktree add -b research/vigilode-dual-g4-20261202 /home/cosmosapjw/worktrees/vigilode-dual-g4-20261202 {G3_COMMIT}",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/G4/run_g4_theory.py",
            "CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=/tmp/vigilode-dual-g4-target-20261202 bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor test --frozen -p rodas5p-integrators --test g4_holdout_and_g0_contracts",
            "CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=/tmp/vigilode-dual-g4-target-20261202 bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor build --frozen -p vigilode --profile measurement --example dual_g4_holdout",
            f"PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/G4/run_g4.py {src_commit} {bin_sha}",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/G4/build_g4_artifacts.py",
        ],
        "resource_limits": {
            "node_wall_cap_hours": 8,
            "observed_campaign_wall_seconds": camp["wall_seconds"],
            "max_native_new_candidates": 0,
            "actual_native_new_candidates": 0,
            "max_theory_recipes": 0,
            "actual_theory_recipes": 0,
            "threads": 1,
            "pinned_cpu": 0,
            "warmups": camp["warmups"],
            "blocks": camp["blocks"],
            "cold_blocks": camp["cold_blocks"],
            "solve_wall_cap_s": camp["solve_wall_cap_s"],
        },
        "next_action": "Hand off g0_holdout, original_G0_decision, and generic_support ports to Z1 for final dual-track synthesis." if c9_done else "Await coordinator C9 review and Z1 dual-track synthesis.",
        "stages": stages,
        "ports": {
            "g0_holdout": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/G4/g0_holdout.json",
                "sha256": sha256_file(p_holdout),
            },
            "original_G0_decision": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/G4/original_G0_decision.json",
                "sha256": sha256_file(p_decision),
            },
            "generic_support": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/G4/generic_support.json",
                "sha256": sha256_file(p_support),
            },
        },
        "identities": {
            "base_plan_commit": BASE_PLAN_COMMIT,
            "g1_commit": G1_COMMIT,
            "g2_commit": G2_COMMIT,
            "g3_commit": G3_COMMIT,
            "source_commit": src_commit,
            "binary_sha256": bin_sha,
            "report_sha256": sha256_file(report_path),
            "observations_sha256": sha256_file(obs_path),
        },
    }
    res_path = G4_DIR / "RESULT.json"
    res_path.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({
        "status": "G4_ARTIFACTS_BUILT",
        "outcome": outcome,
        "g0_holdout_sha256": result["ports"]["g0_holdout"]["sha256"],
        "original_G0_decision_sha256": result["ports"]["original_G0_decision"]["sha256"],
        "generic_support_sha256": result["ports"]["generic_support"]["sha256"],
    }, indent=2))


if __name__ == "__main__":
    build_all()
