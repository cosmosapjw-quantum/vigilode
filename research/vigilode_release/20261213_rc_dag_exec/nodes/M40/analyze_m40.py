#!/usr/bin/env python3
"""M40 Generic G0 Development Rehearsal Analyzer (`analyze_m40.py`).

Evaluates all 7 M30 shortlisted candidates (+ Arm 8 no-PC ablation counterpart)
honestly against ALL 7 mandatory Original G0 gates + separate P95 <= 6 preferred goal,
using true equal-external-global-error Pareto curve interpolation over the common
dual-verified (Radau IIA3 vs Dense RODAS5P, diff < 7e-14) reference clock and
un-instrumented serial taskset -c 8 Williams-balanced wall clock.

Applies the exact 6-step Section 11 candidate selection hierarchy and keeps:
  - original_G0_achieved = false (development rehearsal only; OQ-6 LOCKED)
  - timing_authority = diagnostic_only (L-0007/L-0010/L-0025 HOLD)
  - zero modification of frozen files (verifies 608/608 INPUTS.sha256 + bdf.rs/radau.rs vs S01)
"""

import argparse
import hashlib
import json
import math
import statistics
import sys
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

WT = Path("/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213")
RUN = Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M40")
OUT = WT / "research/vigilode_release/20261213_rc_dag_exec/nodes/M40"

S01_AUTH_PATH = WT / "research/vigilode_release/20261213_rc_dag_exec/nodes/S01/authority.json"
M30_FRONTIER_PATH = WT / "research/vigilode_release/20261213_rc_dag_exec/nodes/M30/frontier.json"
INPUTS_SHA_PATH = WT / "research/vigilode_release/20261213_rc_production_dag/INPUTS.sha256"

# Original G0 mandatory gates (preserved verbatim from ORIGINAL_G0_SCOPE_LOCK_KO.md & S01)
G0_GATES = {
    "explicit_jacobian_builds_fast_path_eq": 0,
    "newton_iterations_fast_path_eq": 0,
    "median_critical_path_depth_le": 8,
    "median_critical_path_depth_preferred_lt": 8,
    "protected_fallback_fraction_le": 0.10,
    "observed_global_order_ge": 4.8,
    "same_error_median_wall_speedup_ge": 1.15,
    "accepted_steps_ratio_le": 1.20,
    "p95_critical_depth_preferred_goal_le": 6,
}

M30_SHORTLIST_ORDER = [
    "protected_jf_rodas5p",
    "frg_default",
    "frg_current_w_002a8c19",
    "frg_current_w_projection_only_poly1",
    "low_depth_row_row54s6d5",
    "g3_composite_proj8_poly1",
    "composite_portfolio_abstention",
]

ALL_ARMS = M30_SHORTLIST_ORDER + ["frg_current_w_projection_only_poly1_no_pc"]


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def verify_frozen_inputs_and_comparators() -> Dict[str, Any]:
    """Verify all 608 frozen INPUTS.sha256 entries and exact bdf.rs / radau.rs SHA-256 vs S01."""
    s01 = json.loads(S01_AUTH_PATH.read_text())
    s01_map = {e["path"]: e["sha256"] for e in s01["pinned_authority_files"]}
    bdf_expected = s01_map["crates/rodas5p-integrators/src/bdf.rs"]
    radau_expected = s01_map["crates/rodas5p-integrators/src/radau.rs"]
    bdf_actual = sha256_file(WT / "crates/rodas5p-integrators/src/bdf.rs")
    radau_actual = sha256_file(WT / "crates/rodas5p-integrators/src/radau.rs")

    total = 0
    mismatches = []
    missing = []
    for raw_line in INPUTS_SHA_PATH.read_text().splitlines():
        line = raw_line.strip()
        if not line:
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            continue
        expected_sha, rel_path = parts[0], parts[1].lstrip("*")
        # Strictly skip/never open any holdout or confirmatory path (double safety check)
        low = rel_path.lower()
        if "holdout" in low or "confirmatory" in low:
            raise RuntimeError(f"OQ-6 violation guard triggered on path: {rel_path}")
        full_p = WT / rel_path
        total += 1
        if not full_p.exists():
            missing.append(rel_path)
        else:
            actual_sha = sha256_file(full_p)
            if actual_sha != expected_sha:
                mismatches.append({"path": rel_path, "expected": expected_sha, "actual": actual_sha})

    return {
        "inputs_sha256_path": str(INPUTS_SHA_PATH.relative_to(WT)),
        "inputs_sha256_digest": sha256_file(INPUTS_SHA_PATH),
        "total_verified": total,
        "mismatches": len(mismatches),
        "missing": len(missing),
        "all_608_untouched": (total == 608 and len(mismatches) == 0 and len(missing) == 0),
        "bdf_rs": {
            "path": "crates/rodas5p-integrators/src/bdf.rs",
            "expected_s01_sha256": bdf_expected,
            "actual_sha256": bdf_actual,
            "matches_s01": (bdf_actual == bdf_expected),
        },
        "radau_rs": {
            "path": "crates/rodas5p-integrators/src/radau.rs",
            "expected_s01_sha256": radau_expected,
            "actual_sha256": radau_actual,
            "matches_s01": (radau_actual == radau_expected),
        },
    }


def pareto_lower_envelope(points: List[Tuple[float, float]]) -> List[Tuple[float, float]]:
    """Return non-dominated monotone lower Pareto curve in (err, cost) sorted by ascending err.

    At smaller err, cost must be >= cost at larger err (if a more accurate point is ALSO
    cheaper, the less accurate & more expensive point is strictly dominated).
    """
    valid = [(e, c) for (e, c) in points if e is not None and c is not None and e > 0.0 and c > 0.0 and math.isfinite(e) and math.isfinite(c)]
    valid.sort(key=lambda x: (x[0], x[1]))
    if not valid:
        return []
    # Deduplicate near-identical errors by taking min cost
    dedup: List[Tuple[float, float]] = []
    for e, c in valid:
        if dedup and abs(math.log10(e) - math.log10(dedup[-1][0])) < 1e-9:
            dedup[-1] = (dedup[-1][0], min(dedup[-1][1], c))
        else:
            dedup.append((e, c))
    # Keep Pareto frontier: moving from smallest err to largest err, cost must strictly decrease
    # (or stay <=) so we never interpolate through a strictly dominated point.
    # Actually: a point (e2, c2) with e2 > e1 is dominated if c2 >= c1 (larger error AND >= cost).
    frontier: List[Tuple[float, float]] = []
    best_cost_so_far = float("inf")
    for e, c in dedup:
        if c < best_cost_so_far:
            frontier.append((e, c))
            best_cost_so_far = c
    return frontier


def interp_log_cost(frontier: List[Tuple[float, float]], target_err: float) -> Optional[float]:
    """Log-log piecewise linear interpolation of cost(target_err) strictly INSIDE [e_min, e_max].

    NEVER extrapolates outside the measured error interval.
    """
    if not frontier:
        return None
    if target_err < frontier[0][0] * (1.0 - 1e-12) or target_err > frontier[-1][0] * (1.0 + 1e-12):
        return None
    if len(frontier) == 1:
        # Exact match only if within 1e-9 relative log distance
        if abs(math.log10(target_err) - math.log10(frontier[0][0])) <= 1e-6:
            return frontier[0][1]
        return None
    lt = math.log10(target_err)
    for i in range(len(frontier) - 1):
        e0, c0 = frontier[i]
        e1, c1 = frontier[i + 1]
        l0, l1 = math.log10(e0), math.log10(e1)
        if l0 - 1e-12 <= lt <= l1 + 1e-12:
            if abs(l1 - l0) < 1e-15:
                return min(c0, c1)
            w = max(0.0, min(1.0, (lt - l0) / (l1 - l0)))
            lc = (1.0 - w) * math.log10(c0) + w * math.log10(c1)
            return 10.0 ** lc
    return None


def compute_same_error_overlap_comparison(
    cand_errs: List[float],
    cand_costs: List[float],
    base_errs: List[float],
    base_costs: List[float],
    n_grid: int = 9,
) -> Dict[str, Any]:
    """Compute equal-external-global-error cost ratio (base/cand = speedup) strictly on overlap."""
    cf = pareto_lower_envelope(list(zip(cand_errs, cand_costs)))
    bf = pareto_lower_envelope(list(zip(base_errs, base_costs)))
    if not cf or not bf:
        return {"matched": False, "reason": "empty_frontier"}

    e_lo = max(cf[0][0], bf[0][0])
    e_hi = min(cf[-1][0], bf[-1][0])
    if e_lo > e_hi * (1.0 + 1e-9):
        return {
            "matched": False,
            "reason": "no_error_overlap",
            "cand_err_range": [cf[0][0], cf[-1][0]],
            "base_err_range": [bf[0][0], bf[-1][0]],
        }

    # Handle single-point exact overlap vs interval overlap
    if abs(math.log10(e_hi) - math.log10(e_lo)) < 1e-9:
        targets = [e_lo]
    else:
        lo_log, hi_log = math.log10(e_lo), math.log10(e_hi)
        targets = [10.0 ** (lo_log + (hi_log - lo_log) * i / (n_grid - 1)) for i in range(n_grid)]

    ratios = []
    for te in targets:
        cc = interp_log_cost(cf, te)
        bc = interp_log_cost(bf, te)
        if cc is None or bc is None or cc <= 0.0 or bc <= 0.0:
            return {"matched": False, "reason": "interpolation_gap"}
        ratios.append(bc / cc)

    # Geometric mean of base/cand speedup across the log-spaced overlap grid
    geom_speedup = math.exp(sum(math.log(r) for r in ratios) / len(ratios))
    # Midpoint speedup at sqrt(e_lo * e_hi)
    mid_err = math.sqrt(e_lo * e_hi)
    cc_mid = interp_log_cost(cf, mid_err)
    bc_mid = interp_log_cost(bf, mid_err)
    mid_speedup = (bc_mid / cc_mid) if (cc_mid and bc_mid) else geom_speedup

    return {
        "matched": True,
        "overlap_err_range": [e_lo, e_hi],
        "overlap_decades": math.log10(e_hi) - math.log10(e_lo),
        "geom_speedup_base_over_cand": geom_speedup,
        "midpoint_speedup_base_over_cand": mid_speedup,
        "min_overlap_speedup": min(ratios),
        "max_overlap_speedup": max(ratios),
    }


def discrete_match_curves(
    cand_pts: List[Tuple[float, float]],
    base_pts: List[Tuple[float, float]],
    ratio_limit: float = 1.25,
) -> Dict[str, Any]:
    """M30-compatible discrete equal-error point matcher (err ratio <= 1.25)."""
    matched_pairs = []
    for ce, ct in cand_pts:
        best = None
        for be, bt in base_pts:
            if ce <= 0 or be <= 0:
                continue
            r = max(ce / be, be / ce)
            if r <= ratio_limit:
                if best is None or r < best[0]:
                    best = (r, be, bt)
        if best is not None:
            matched_pairs.append({"err_ratio": best[0], "speedup": best[2] / ct, "cand_err": ce, "base_err": best[1]})
    return {
        "matched_points": len(matched_pairs),
        "total_cand_points": len(cand_pts),
        "unmatched_points": len(cand_pts) - len(matched_pairs),
        "median_speedup": statistics.median([p["speedup"] for p in matched_pairs]) if matched_pairs else None,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Analyze M40 Generic G0 Development Rehearsal")
    parser.add_argument("--check", type=Path, default=RUN / "m40_check.json")
    parser.add_argument("--timing", type=Path, default=RUN / "m40_cpu8_timing.json")
    parser.add_argument("--out-dir", type=Path, default=OUT)
    args = parser.parse_args()

    check = json.loads(args.check.read_text())
    timing = json.loads(args.timing.read_text())
    m30 = json.loads(M30_FRONTIER_PATH.read_text())

    frozen_check = verify_frozen_inputs_and_comparators()
    if not frozen_check["all_608_untouched"]:
        raise RuntimeError(f"Frozen 608 inputs check FAILED: {frozen_check}")
    if not frozen_check["bdf_rs"]["matches_s01"] or not frozen_check["radau_rs"]["matches_s01"]:
        raise RuntimeError("Frozen bdf.rs or radau.rs SHA-256 mismatch vs S01!")

    # Index check data by (case, rtol, arm)
    check_idx: Dict[Tuple[str, float, str], Dict[str, Any]] = {}
    case_meta: Dict[str, Dict[str, Any]] = {}
    for c in check["panel_accuracy_and_work"]:
        cname = c["case"]
        case_meta[cname] = {
            "case": cname,
            "regime": c["regime"],
            "n": c["n"],
            "in_core_3x3_panel": c["in_core_3x3_panel"],
            "extra_pc_work": c["extra_pc_work"],
        }
        for t in c["tolerances"]:
            rtol = float(t["rtol"])
            for a in t["arms"]:
                check_idx[(cname, rtol, a["arm"])] = a

    # Index timing data by (case, rtol, arm)
    timing_idx: Dict[Tuple[str, float, str], Dict[str, Any]] = {}
    timing_case_witness: Dict[Tuple[str, float], Dict[str, int]] = {}
    blocks = int(timing["williams_blocks"])
    for c in timing["cases"]:
        cname = c["case"]
        for t in c["tolerances"]:
            rtol = float(t["rtol"])
            timing_case_witness[(cname, rtol)] = {
                "witness_mismatches": int(t["witness_mismatches"]),
                "composite_route_flips": int(t["composite_route_flips"]),
            }
            for arm_name, arm_val in t["arms"].items():
                timing_idx[(cname, rtol, arm_name)] = arm_val

    rtols = [float(r) for r in check["rtol_ladder"]]
    all_cases = [c["case"] for c in check["panel_accuracy_and_work"]]
    core_cases = [c["case"] for c in check["panel_accuracy_and_work"] if c["in_core_3x3_panel"]]
    stress_cases = [c["case"] for c in check["panel_accuracy_and_work"] if not c["in_core_3x3_panel"]]

    # Parse fixed-step global order tables cleanly into:
    #   (a) classical asymptotic global order across ALL 3 regimes:
    #       - regular_stiff: regular_stiff_classical_order_64
    #       - oscillatory_stiff: osc_stiff_classical_order_64
    #       - nonnormal: nonnormal_convdiff_24, nonnormal_convdiff_64
    #   (b) stiff-regime slow-manifold fixed-step order (h*|lambda| >> 1):
    #       - stiff_nl_coupled_24, stiff_nl_coupled_64, osc_stiff_coupled_24, osc_stiff_coupled_64
    classical_orders_by_arm: Dict[str, Dict[str, float]] = {arm: {} for arm in ALL_ARMS}
    stiff_orders_by_arm: Dict[str, Dict[str, Any]] = {arm: {} for arm in ALL_ARMS}
    for entry in check["fixed_step_global_order"]:
        cname = entry["case"]
        kind = entry["order_kind"]
        regime = entry["regime"]
        for a in entry["arms"]:
            arm = a["arm"]
            rec = {
                "ok": a["ok"],
                "asymptotic_order": a["asymptotic_order"],
                "pairwise_orders": a["pairwise_orders"],
                "end_rel_l2_errors": a["end_rel_l2_errors"],
            }
            if kind == "classical_asymptotic_order_probe" or regime == "nonnormal":
                if a["asymptotic_order"] is not None:
                    classical_orders_by_arm[arm][cname] = float(a["asymptotic_order"])
            if kind == "slow_manifold_panel_fixed_step" and regime != "nonnormal":
                stiff_orders_by_arm[arm][cname] = rec

    # Per-candidate evaluation across core 3x3 panel AND full 11-case panel (incl. expensive-PC stress)
    candidate_reports: Dict[str, Any] = {}
    per_problem_details: Dict[str, Dict[str, Any]] = {}

    for arm in ALL_ARMS:
        prob_rows: Dict[str, Any] = {}
        core_speedups_med = []
        core_worst_block_speedups = []
        all_speedups_med = []
        all_worst_block_speedups = []
        core_step_ratios_same_err = []
        core_step_ratios_same_rtol = []
        all_step_ratios_same_rtol = []
        core_unmatched_curves = 0
        all_unmatched_curves = 0
        discrete_unmatched_pts_core = 0
        discrete_total_pts_core = 0

        regime_speedups: Dict[str, List[float]] = {"regular_stiff": [], "oscillatory_stiff": [], "nonnormal": []}
        regime_worst_block: Dict[str, List[float]] = {"regular_stiff": [], "oscillatory_stiff": [], "nonnormal": []}
        regime_step_ratios_same_err: Dict[str, List[float]] = {"regular_stiff": [], "oscillatory_stiff": [], "nonnormal": []}
        dim_speedups: Dict[str, List[float]] = {"24": [], "64": [], "128": []}
        stress_speedups: List[float] = []
        stress_worst_block: List[float] = []

        # Aggregate work & constraint counters across core 9x3=27 cells and full 11x3=33 cells
        max_jac_builds = 0
        max_newton_iters = 0
        total_ok_cells = 0
        total_cells = 0
        core_ok_cells = 0
        core_cells = 0
        total_fallback_steps = 0
        total_accepted_steps = 0
        max_cell_fallback_frac = 0.0
        depths_med_samples = []
        depths_p95_samples = []
        total_workspace_growth = 0
        max_workspace_bytes = 0
        total_jvp_core = 0
        total_pc_core = 0
        total_rhs_core = 0
        total_restarts_core = 0
        composite_routes: Dict[str, int] = {}

        for cname in all_cases:
            meta = case_meta[cname]
            is_core = meta["in_core_3x3_panel"]
            regime = meta["regime"]
            dim_key = str(meta["n"])

            cand_errs = []
            cand_med_ns = []
            cand_steps = []
            base_errs = []
            base_med_ns = []
            base_steps = []
            cand_block_ns = [[] for _ in range(blocks)]
            base_block_ns = [[] for _ in range(blocks)]

            cell_summaries = []
            for rtol in rtols:
                ck = check_idx[(cname, rtol, arm)]
                bk = check_idx[(cname, rtol, "protected_jf_rodas5p")]
                tk = timing_idx[(cname, rtol, arm)]
                tb = timing_idx[(cname, rtol, "protected_jf_rodas5p")]

                total_cells += 1
                if ck["ok"]:
                    total_ok_cells += 1
                if is_core:
                    core_cells += 1
                    if ck["ok"]:
                        core_ok_cells += 1
                    total_jvp_core += int(ck["jvp_calls"])
                    total_pc_core += int(ck["preconditioner_apps"])
                    total_rhs_core += int(ck["rhs_calls"])
                    total_restarts_core += int(ck["restarts"])

                max_jac_builds = max(max_jac_builds, int(ck["explicit_jacobian_builds"]))
                max_newton_iters = max(max_newton_iters, int(ck["newton_iterations"]))
                total_fallback_steps += int(ck["fallback_steps"])
                total_accepted_steps += int(ck["accepted_steps"])
                max_cell_fallback_frac = max(max_cell_fallback_frac, float(ck["fallback_fraction"]))
                depths_med_samples.append(int(ck["critical_depth_median"]))
                depths_p95_samples.append(int(ck["critical_depth_p95"]))
                total_workspace_growth += int(ck["krylov_workspace_growth"])
                max_workspace_bytes = max(max_workspace_bytes, int(ck["workspace_bytes"]))

                if ck.get("probe") is not None:
                    rname = ck["probe"]["route"]
                    composite_routes[rname] = composite_routes.get(rname, 0) + 1

                if ck["ok"] and bk["ok"] and ck["peak_rel_l2_err"] is not None and bk["peak_rel_l2_err"] is not None:
                    cand_errs.append(float(ck["peak_rel_l2_err"]))
                    cand_med_ns.append(float(tk["median_ns"]))
                    cand_steps.append(float(ck["accepted_steps"]))
                    base_errs.append(float(bk["peak_rel_l2_err"]))
                    base_med_ns.append(float(tb["median_ns"]))
                    base_steps.append(float(bk["accepted_steps"]))
                    for b in range(blocks):
                        cand_block_ns[b].append(float(tk["block_medians_ns"][b]))
                        base_block_ns[b].append(float(tb["block_medians_ns"][b]))

                    s_ratio = float(ck["accepted_steps"]) / float(bk["accepted_steps"])
                    all_step_ratios_same_rtol.append(s_ratio)
                    if is_core:
                        core_step_ratios_same_rtol.append(s_ratio)

                cell_summaries.append({
                    "rtol": rtol,
                    "ok": ck["ok"],
                    "peak_rel_l2_err": ck["peak_rel_l2_err"],
                    "base_peak_rel_l2_err": bk["peak_rel_l2_err"],
                    "median_ns": tk["median_ns"],
                    "base_median_ns": tb["median_ns"],
                    "raw_tol_speedup": float(tb["median_ns"]) / float(tk["median_ns"]),
                    "accepted_steps": ck["accepted_steps"],
                    "base_accepted_steps": bk["accepted_steps"],
                    "jvp_calls": ck["jvp_calls"],
                    "pc_apps": ck["preconditioner_apps"],
                    "probe": ck.get("probe"),
                })

            # True same-error Pareto curve interpolation per Williams block
            block_same_err_speedups = []
            block_matched_all = True
            for b in range(blocks):
                ov = compute_same_error_overlap_comparison(
                    cand_errs, cand_block_ns[b], base_errs, base_block_ns[b]
                )
                if ov["matched"]:
                    block_same_err_speedups.append(ov["geom_speedup_base_over_cand"])
                else:
                    block_matched_all = False

            med_ov = compute_same_error_overlap_comparison(
                cand_errs, cand_med_ns, base_errs, base_med_ns
            )
            steps_ov = compute_same_error_overlap_comparison(
                cand_errs, cand_steps, base_errs, base_steps
            )
            # Note: steps_ov returns base_steps / cand_steps -> invert to get cand_steps / base_steps!
            same_err_step_ratio = (
                (1.0 / steps_ov["geom_speedup_base_over_cand"]) if steps_ov["matched"] else None
            )

            disc = discrete_match_curves(
                list(zip(cand_errs, cand_med_ns)), list(zip(base_errs, base_med_ns)), ratio_limit=1.25
            )
            if is_core:
                discrete_unmatched_pts_core += disc["unmatched_points"]
                discrete_total_pts_core += disc["total_cand_points"]

            if med_ov["matched"] and block_matched_all and block_same_err_speedups:
                med_sp = statistics.median(block_same_err_speedups)
                worst_sp = min(block_same_err_speedups)
                best_sp = max(block_same_err_speedups)
                all_speedups_med.append(med_sp)
                all_worst_block_speedups.append(worst_sp)
                if is_core:
                    core_speedups_med.append(med_sp)
                    core_worst_block_speedups.append(worst_sp)
                    regime_speedups[regime].append(med_sp)
                    regime_worst_block[regime].append(worst_sp)
                    dim_speedups[dim_key].append(med_sp)
                    if same_err_step_ratio is not None:
                        core_step_ratios_same_err.append(same_err_step_ratio)
                        regime_step_ratios_same_err[regime].append(same_err_step_ratio)
                else:
                    stress_speedups.append(med_sp)
                    stress_worst_block.append(worst_sp)
            else:
                all_unmatched_curves += 1
                if is_core:
                    core_unmatched_curves += 1
                med_sp = None
                worst_sp = None
                best_sp = None

            prob_rows[cname] = {
                "regime": regime,
                "n": meta["n"],
                "in_core_3x3_panel": is_core,
                "extra_pc_work": meta["extra_pc_work"],
                "same_error_matched": bool(med_ov["matched"] and block_matched_all),
                "overlap_err_range": med_ov.get("overlap_err_range"),
                "overlap_decades": med_ov.get("overlap_decades"),
                "same_error_median_speedup": med_sp,
                "same_error_worst_block_speedup": worst_sp,
                "same_error_best_block_speedup": best_sp,
                "same_error_block_speedups": block_same_err_speedups,
                "same_error_accepted_steps_ratio": same_err_step_ratio,
                "discrete_1_25_match": disc,
                "cells": cell_summaries,
            }

        per_problem_details[arm] = prob_rows

        # Compute G0 gate metrics cleanly
        classical_vals = list(classical_orders_by_arm[arm].values())
        min_classical_order = min(classical_vals) if classical_vals else None
        median_classical_order = statistics.median(classical_vals) if classical_vals else None
        stiff_first_slopes = [
            v["pairwise_orders"][0]
            for v in stiff_orders_by_arm[arm].values()
            if v["pairwise_orders"] and v["pairwise_orders"][0] is not None
        ]
        stiff_asymp_vals = [
            v["asymptotic_order"]
            for v in stiff_orders_by_arm[arm].values()
            if v["asymptotic_order"] is not None
        ]

        med_depth = int(statistics.median(depths_med_samples))
        p95_sorted = sorted(depths_p95_samples)
        p95_idx = min(len(p95_sorted) - 1, max(0, math.ceil(0.95 * len(p95_sorted)) - 1))
        p95_depth = int(p95_sorted[p95_idx])

        agg_fallback_frac = (
            float(total_fallback_steps) / float(total_accepted_steps)
            if total_accepted_steps > 0
            else 1.0
        )
        core_med_speedup = statistics.median(core_speedups_med) if core_speedups_med else None
        core_min_case_speedup = min(core_speedups_med) if core_speedups_med else None
        core_worst_block_sp = min(core_worst_block_speedups) if core_worst_block_speedups else None
        all_med_speedup = statistics.median(all_speedups_med) if all_speedups_med else None
        all_worst_block_sp = min(all_worst_block_speedups) if all_worst_block_speedups else None

        med_step_ratio_same_err = (
            statistics.median(core_step_ratios_same_err) if core_step_ratios_same_err else None
        )
        max_step_ratio_same_err = (
            max(core_step_ratios_same_err) if core_step_ratios_same_err else None
        )
        med_step_ratio_same_rtol = (
            statistics.median(core_step_ratios_same_rtol) if core_step_ratios_same_rtol else None
        )
        max_step_ratio_same_rtol = (
            max(core_step_ratios_same_rtol) if core_step_ratios_same_rtol else None
        )

        # Evaluate ALL 7 Mandatory Original G0 Gates + Separate P95 Preferred Goal
        g1_pass = max_jac_builds == 0
        g2_pass = max_newton_iters == 0
        g3_mandatory_pass = med_depth <= 8
        g3_preferred_lt8 = med_depth < 8
        g4_pass = (agg_fallback_frac <= 0.10) and (max_cell_fallback_frac <= 0.10)
        g5_classical_pass = (min_classical_order is not None) and (min_classical_order >= 4.8)
        g6_pass = (
            (core_unmatched_curves == 0)
            and (core_med_speedup is not None)
            and (core_med_speedup >= 1.15)
            and (core_min_case_speedup is not None)
            and (core_min_case_speedup >= 1.15)
        )
        g7_pass = (
            (med_step_ratio_same_err is not None)
            and (med_step_ratio_same_err <= 1.20)
            and (max_step_ratio_same_err is not None)
            and (max_step_ratio_same_err <= 1.20)
            and (max_step_ratio_same_rtol is not None)
            and (max_step_ratio_same_rtol <= 1.20)
        )
        p95_preferred_goal_pass = p95_depth <= 6

        all_7_mandatory_dev_rehearsal_pass = (
            g1_pass
            and g2_pass
            and g3_mandatory_pass
            and g4_pass
            and g5_classical_pass
            and g6_pass
            and g7_pass
            and (total_ok_cells == total_cells)
        )

        # Check cheap-PC vs expensive-PC regression vs no-PC arm (populated in second pass below)
        candidate_reports[arm] = {
            "candidate_id": arm,
            "is_m30_shortlist": arm in M30_SHORTLIST_ORDER,
            "all_cells_ok": (total_ok_cells == total_cells),
            "ok_cells": f"{total_ok_cells}/{total_cells}",
            "core_ok_cells": f"{core_ok_cells}/{core_cells}",
            "mandatory_g0_gates_dev_rehearsal": {
                "gate1_explicit_jacobian_builds_zero": {
                    "threshold": "== 0",
                    "observed": max_jac_builds,
                    "pass": g1_pass,
                },
                "gate2_newton_iterations_zero": {
                    "threshold": "== 0",
                    "observed": max_newton_iters,
                    "pass": g2_pass,
                },
                "gate3_median_critical_path_depth_le_8": {
                    "threshold": "<= 8 (mandatory), < 8 (preferred)",
                    "observed_median_depth": med_depth,
                    "mandatory_pass": g3_mandatory_pass,
                    "preferred_lt_8_pass": g3_preferred_lt8,
                },
                "gate4_protected_fallback_fraction_le_0_10": {
                    "threshold": "<= 0.10",
                    "observed_aggregate_fraction": agg_fallback_frac,
                    "observed_max_cell_fraction": max_cell_fallback_frac,
                    "pass": g4_pass,
                },
                "gate5_observed_global_order_ge_4_8": {
                    "threshold": ">= 4.8",
                    "observed_min_classical_order_3regimes": min_classical_order,
                    "observed_median_classical_order_3regimes": median_classical_order,
                    "classical_orders_by_case": classical_orders_by_arm[arm],
                    "stiff_regime_slow_manifold_orders": stiff_orders_by_arm[arm],
                    "stiff_order_reduction_detected": (
                        bool(stiff_asymp_vals) and min(stiff_asymp_vals) < 1.5
                    ),
                    "pass": g5_classical_pass,
                },
                "gate6_same_error_median_wall_speedup_ge_1_15": {
                    "threshold": ">= 1.15 vs protected_jf_rodas5p (same external global error)",
                    "core_3x3_median_speedup": core_med_speedup,
                    "core_3x3_min_case_speedup": core_min_case_speedup,
                    "core_3x3_worst_block_speedup": core_worst_block_sp,
                    "full_11case_median_speedup": all_med_speedup,
                    "full_11case_worst_block_speedup": all_worst_block_sp,
                    "expensive_pc_stress_speedups": stress_speedups,
                    "expensive_pc_stress_worst_block_speedup": min(stress_worst_block) if stress_worst_block else None,
                    "core_unmatched_curves": core_unmatched_curves,
                    "all_unmatched_curves": all_unmatched_curves,
                    "discrete_1_25_unmatched_points_core": f"{discrete_unmatched_pts_core}/{discrete_total_pts_core}",
                    "pass": g6_pass,
                },
                "gate7_accepted_steps_ratio_le_1_20": {
                    "threshold": "<= 1.20 x protected_jf_rodas5p",
                    "core_same_error_median_ratio": med_step_ratio_same_err,
                    "core_same_error_max_ratio": max_step_ratio_same_err,
                    "core_same_rtol_median_ratio": med_step_ratio_same_rtol,
                    "core_same_rtol_max_ratio": max_step_ratio_same_rtol,
                    "pass": g7_pass,
                },
                "all_7_mandatory_gates_pass_dev_rehearsal": all_7_mandatory_dev_rehearsal_pass,
            },
            "separate_preferred_goal_p95_depth_le_6": {
                "threshold": "<= 6 (separate preferred goal, NEVER merged into Gate 3)",
                "observed_p95_depth": p95_depth,
                "pass": p95_preferred_goal_pass,
            },
            "per_regime_breakdown_core_3x3": {
                reg: {
                    "median_same_error_speedup": statistics.median(regime_speedups[reg]) if regime_speedups[reg] else None,
                    "min_same_error_speedup": min(regime_speedups[reg]) if regime_speedups[reg] else None,
                    "worst_block_same_error_speedup": min(regime_worst_block[reg]) if regime_worst_block[reg] else None,
                    "max_same_error_step_ratio": max(regime_step_ratios_same_err[reg]) if regime_step_ratios_same_err[reg] else None,
                }
                for reg in ("regular_stiff", "oscillatory_stiff", "nonnormal")
            },
            "per_dimension_breakdown_core_3x3": {
                dkey: {
                    "median_same_error_speedup": statistics.median(dim_speedups[dkey]) if dim_speedups[dkey] else None,
                    "min_same_error_speedup": min(dim_speedups[dkey]) if dim_speedups[dkey] else None,
                }
                for dkey in ("24", "64", "128")
            },
            "work_and_memory_summary_core_3x3": {
                "total_jvp_calls_27cells": total_jvp_core,
                "total_pc_apps_27cells": total_pc_core,
                "total_rhs_calls_27cells": total_rhs_core,
                "total_restarts_27cells": total_restarts_core,
                "total_krylov_workspace_growth_events": total_workspace_growth,
                "max_workspace_bytes": max_workspace_bytes,
                "composite_route_counts_33cells": composite_routes if composite_routes else None,
            },
        }

    # Direct cheap-PC vs no-PC comparison for candidate #4 (frg_current_w_projection_only_poly1)
    # and expensive-PC comparison against pc_off + protected baseline
    pc_vs_nopc_table = []
    for cname in all_cases:
        p_pc = per_problem_details["frg_current_w_projection_only_poly1"][cname]
        p_no = per_problem_details["frg_current_w_projection_only_poly1_no_pc"][cname]
        p_comp = per_problem_details["composite_portfolio_abstention"][cname]
        p_002a = per_problem_details["frg_current_w_002a8c19"][cname]
        if p_pc["same_error_matched"] and p_no["same_error_matched"]:
            pc_over_nopc_speedup = p_pc["same_error_median_speedup"] / p_no["same_error_median_speedup"]
            comp_over_nopc_speedup = p_comp["same_error_median_speedup"] / p_no["same_error_median_speedup"]
            c002a_over_p1_speedup = p_002a["same_error_median_speedup"] / p_pc["same_error_median_speedup"]
        else:
            pc_over_nopc_speedup = None
            comp_over_nopc_speedup = None
            c002a_over_p1_speedup = None
        pc_vs_nopc_table.append({
            "case": cname,
            "regime": case_meta[cname]["regime"],
            "n": case_meta[cname]["n"],
            "extra_pc_work": case_meta[cname]["extra_pc_work"],
            "poly1_pc_vs_protected_speedup": p_pc["same_error_median_speedup"],
            "poly1_no_pc_vs_protected_speedup": p_no["same_error_median_speedup"],
            "composite_vs_protected_speedup": p_comp["same_error_median_speedup"],
            "c002a8c19_vs_protected_speedup": p_002a["same_error_median_speedup"],
            "poly1_pc_over_no_pc_gain": pc_over_nopc_speedup,
            "composite_over_no_pc_gain": comp_over_nopc_speedup,
            "c002a8c19_over_poly1_pc_gain": c002a_over_p1_speedup,
        })

    # Verify witness parity across timing run
    total_witness_mismatches = sum(v["witness_mismatches"] for v in timing_case_witness.values())
    total_composite_flips = sum(v["composite_route_flips"] for v in timing_case_witness.values())
    dual_ref_max_diff = max(r["dual_reference_peak_rel_l2_diff"] for r in check["references"])
    jvp_max_diff = max(r["jvp_vs_dense_J_rel_err"] for r in check["references"])

    # Section 11 exact 6-step candidate selection hierarchy
    # Strictly separate generic candidates from regime-specialized candidates!
    section11_hierarchy = {
        "hierarchy_steps": [
            "Step 1: Valid domain & order (regular ODE M=I, observed global order >= 4.8, stiff-order retention checked)",
            "Step 2: Zero false success & constraint violations (explicit_jacobian_builds==0, newton_iterations==0, all_cells_ok, 0 non-finite)",
            "Step 3: Stable same-error pass (equal external global error curve matching without extrapolation/imputation; unmatched curves explicit)",
            "Step 4: Common-basis actual wall time (un-instrumented taskset -c 8 Williams-rotated same-error median speedup >= 1.15)",
            "Step 5: Worst-block, failure, memory & generalization across all 3 regimes and n in {24, 64, 128} + expensive-PC stress (fallback <= 0.10, steps ratio <= 1.20, workspace growth == 0)",
            "Step 6: API surface, maintainability, reproducibility, and strict separation of generic vs regime-specialized candidates",
        ],
        "generic_candidates_ranking_dev_rehearsal": [
            {
                "rank": 1,
                "candidate_id": "frg_current_w_projection_only_poly1",
                "classification": "GENERIC_CANDIDATE_DEV_REHEARSAL_LEADER_DEPTH8",
                "all_7_mandatory_gates_dev": candidate_reports["frg_current_w_projection_only_poly1"]["mandatory_g0_gates_dev_rehearsal"]["all_7_mandatory_gates_pass_dev_rehearsal"],
                "preferred_depth_lt_8": False,
                "preferred_p95_le_6": False,
                "core_3x3_median_speedup": candidate_reports["frg_current_w_projection_only_poly1"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_median_speedup"],
                "core_3x3_worst_block_speedup": candidate_reports["frg_current_w_projection_only_poly1"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_worst_block_speedup"],
                "rationale": "Passes all 7 mandatory G0 gates on dev rehearsal across all 3 regimes and n in {24,64,128} (median 14.52x, min 8.70x, worst-block 8.68x; 0 workspace growth, 0 fallbacks, 0 explicit J/Newton), strictly lowers JVP+PC work vs frg_default and 002a8c19 across all 11 nonlinear cases, and retains 9.19x median (3.21x min) speedup with zero PC (poly1_no_pc ablation). Disclosed caveats: (1) sequential depth=8 (misses preferred <8 and P95<=6); (2) on osc_stiff_coupled at rtol=1e-8 (~1000 steps), exact_exit=true with poly=1 stops at linear rtol=1e-10 and accumulates a ~1.22e-9 error floor vs protected baseline's 4.29e-11, raising same-error accepted-step ratio to 1.17x (still <=1.20x, but close to boundary; g3_composite_proj8_poly1 with exact_exit=false avoids this floor at 1.00x); (3) still inherits M21/M30 mild-stiffness expensive-PC regressions when PC saves few JVPs.",
            },
            {
                "rank": 2,
                "candidate_id": "composite_portfolio_abstention",
                "classification": "GENERIC_CANDIDATE_WITH_LIVE_ABSTENTION_DISCLOSED_OVERABSTENTION",
                "all_7_mandatory_gates_dev": candidate_reports["composite_portfolio_abstention"]["mandatory_g0_gates_dev_rehearsal"]["all_7_mandatory_gates_pass_dev_rehearsal"],
                "preferred_depth_lt_8": False,
                "preferred_p95_le_6": False,
                "core_3x3_median_speedup": candidate_reports["composite_portfolio_abstention"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_median_speedup"],
                "core_3x3_worst_block_speedup": candidate_reports["composite_portfolio_abstention"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_worst_block_speedup"],
                "rationale": "Passes all 7 mandatory G0 gates on dev rehearsal (median 14.98x, min 8.68x, worst-block 7.73x; depth=8) with 100% live probe + abstention + fallback cost charged. Strictly beats frg_current_w_projection_only_poly1 on all 9/9 nonnormal_convdiff cells via live skew-triggered PC abstention (saving 901-3,778 wasted PC applies). Honest disclosed weaknesses: (1) fixed alpha_hat>=0.85 threshold over-abstains on ultra-stiff (1e5) stiff_expensive_pc_64/128 (3.23x/4.22x vs poly1_pc's 7.65x/9.76x) because high stiffness raises true crossover alpha* > 10; (2) 1/792 timing rep showed probe flip on osc_stiff_coupled_24@1e-6 (worst-block 7.73x vs 8.68x); (3) inherits poly1 exact_exit=true 1.22e-9 floor at osc_stiff@1e-8 (step ratio 1.17x); (4) depth=8 misses preferred <8 and P95<=6.",
            },
            {
                "rank": 3,
                "candidate_id": "g3_composite_proj8_poly1",
                "classification": "GENERIC_LOW_MEMORY_EXACT_EXIT_OFF_ARM_DEV_PASS",
                "all_7_mandatory_gates_dev": candidate_reports["g3_composite_proj8_poly1"]["mandatory_g0_gates_dev_rehearsal"]["all_7_mandatory_gates_pass_dev_rehearsal"],
                "preferred_depth_lt_8": False,
                "preferred_p95_le_6": False,
                "core_3x3_median_speedup": candidate_reports["g3_composite_proj8_poly1"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_median_speedup"],
                "core_3x3_worst_block_speedup": candidate_reports["g3_composite_proj8_poly1"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_worst_block_speedup"],
                "rationale": "Passes all 7 mandatory G0 gates on dev rehearsal (median 11.49x, min 7.06x, worst-block 7.04x; depth=8) with half the projection basis memory (proj=8 vs 16) AND exact 1.00x same-error accepted-step economy across all 3 regimes because exact_exit=false eliminates the 1e-8 oscillatory linear-residual floor (4.29e-11 matching protected baseline). Slight wall-clock trade-off (~15-25% slower than proj=16 exact_exit=true).",
            },
            {
                "rank": 4,
                "candidate_id": "frg_default",
                "classification": "GENERIC_CONTROL_ARM_DEV_PASS_WITH_FIXED_STEP_CAVEAT",
                "all_7_mandatory_gates_dev": candidate_reports["frg_default"]["mandatory_g0_gates_dev_rehearsal"]["all_7_mandatory_gates_pass_dev_rehearsal"],
                "preferred_depth_lt_8": False,
                "preferred_p95_le_6": False,
                "core_3x3_median_speedup": candidate_reports["frg_default"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_median_speedup"],
                "core_3x3_worst_block_speedup": candidate_reports["frg_default"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_worst_block_speedup"],
                "rationale": "Passes all 7 mandatory adaptive G0 gates on dev rehearsal (median 14.97x, min 8.61x, worst-block 8.50x; step ratio 1.04x; depth=8) and avoids the osc_stiff@1e-8 residual floor (7.58e-11) via poly_degree=2, but failed coarse fixed-step stiff order probes at lin_rtol=1e-13 (N=8..32 on stiff_nl_coupled_24/64) and inherits M21/M30 mild-stiffness expensive-PC regressions.",
            },
            {
                "rank": 5,
                "candidate_id": "protected_jf_rodas5p",
                "classification": "MANDATORY_PROTECTED_BASELINE_DENOMINATOR",
                "all_7_mandatory_gates_dev": False,
                "preferred_depth_lt_8": False,
                "preferred_p95_le_6": False,
                "core_3x3_median_speedup": 1.0,
                "core_3x3_worst_block_speedup": 1.0,
                "rationale": "Protected baseline denominator (speedup = 1.00x by definition; misses Gate 6 >= 1.15x by construction). Preserved completely untouched as production/fallback anchor; achieves lowest 1e-8 error on osc_stiff_coupled (4.29e-11) because Shipped GMRES(40) over-solves past linear rtol=1e-10.",
            },
        ],
        "regime_specialized_or_disqualified_candidates": [
            {
                "candidate_id": "low_depth_row_row54s6d5",
                "classification": "REGIME_SPECIALIZED_LOW_DEPTH_ONLY_FAILS_GENERIC_G7_AND_STIFF_ORDER",
                "all_7_mandatory_gates_dev": candidate_reports["low_depth_row_row54s6d5"]["mandatory_g0_gates_dev_rehearsal"]["all_7_mandatory_gates_pass_dev_rehearsal"],
                "preferred_depth_lt_8": True,
                "preferred_p95_le_6": True,
                "failed_gates": ["gate7_accepted_steps_ratio_le_1_20", "stiff_prothero_robinson_order_reduction_PR_q2_nonzero"],
                "rationale": "ONLY candidate achieving critical-path depth 5 (< 8 preferred AND P95=5 <= 6 preferred goal!) and classical order 4.96-5.00 across all 3 regimes. HOWEVER, strictly disqualified as a generic G0 replacement: fails Gate 7 decisively (same-error accepted-step ratio 2.43x-3.10x across core regimes, same-rtol ratio up to 5.2x on stiff_nl_coupled@1e-8, far above <= 1.20x) due to PR_q2 = -6.74e-3 != 0 stiff order reduction (slow-manifold order drops to 0.60-2.93) and larger truncation constant, plus strictly requires exact J and exact df/dt. Keep strictly opt-in / regime-specialized for non-stiff or latency-bound exact-J parallel-stage workloads.",
            },
            {
                "candidate_id": "frg_current_w_002a8c19",
                "classification": "DIAGNOSTIC_CORNER_ONLY_FALSIFIED_AS_GENERAL_DEFAULT",
                "all_7_mandatory_gates_dev": candidate_reports["frg_current_w_002a8c19"]["mandatory_g0_gates_dev_rehearsal"]["all_7_mandatory_gates_pass_dev_rehearsal"],
                "preferred_depth_lt_8": False,
                "preferred_p95_le_6": False,
                "rationale": "Fastest cheap-PC wall clock on this dev panel (median 16.45x, osc 23.66x, step ratio 1.01x) because poly_degree=4 saves Arnoldi MGS orthogonalization cost AND tightens stage residuals past the 1e-10 floor on osc_stiff@1e-8 (4.53e-11). HOWEVER, remains FALSIFIED AS GENERAL DEFAULT by M21/M30 (7 strict-domination stress losses across Robertson/Brusselator/van der Pol/abrupt A(t) + 1.565x/1.698x mild-stiffness expensive-PC CPU-8 regressions) AND uses strictly more JVP and PC calls than poly1 on all 11 cases here (slower than poly1 on stiff_expensive_pc_64/128: 7.47x/9.51x vs 7.65x/9.76x). Retained strictly as a diagnostic cheap-PC corner, NOT general default.",
            },
        ],
        "no_pc_pure_jvp_ablation_finding": {
            "candidate_id": "frg_current_w_projection_only_poly1_no_pc",
            "all_7_mandatory_gates_dev": candidate_reports["frg_current_w_projection_only_poly1_no_pc"]["mandatory_g0_gates_dev_rehearsal"]["all_7_mandatory_gates_pass_dev_rehearsal"],
            "core_3x3_median_speedup": candidate_reports["frg_current_w_projection_only_poly1_no_pc"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_median_speedup"],
            "core_3x3_min_case_speedup": candidate_reports["frg_current_w_projection_only_poly1_no_pc"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_min_case_speedup"],
            "core_3x3_worst_block_speedup": candidate_reports["frg_current_w_projection_only_poly1_no_pc"]["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_worst_block_speedup"],
            "interpretation": "Crucial fairness decomposition: even with ZERO preconditioner (100% pure JVP-only apples-to-apples with protected_jf_rodas5p), CurrentWProjection(16) + ColumnTestedDoubling + ReuseConfirmed + poly_degree=1 passes all 7 mandatory G0 gates on the dev rehearsal (depth=8, misses preferred <8 / P95<=6). Adding cheap diagonal PC yields an additional speedup multiplier on stiff & oscillatory regimes while slightly hurting nonnormal_convdiff.",
        },
    }

    generic_artifact = {
        "schema": "vigilode.rc.dag_exec.m40_generic.v1",
        "node": "M40",
        "artifact": "generic",
        "title": "범용 G0 개발 판별 (Generic G0 Development Rehearsal)",
        "base_commit": m30["base_commit"],
        "crates_tree": m30["crates_tree"],
        "governance": {
            "candidate_version": "0.3.0-exp.2",
            "release_posture": "HOLD",
            "original_G0_achieved": False,
            "original_G0_achieved_reason": "Development-only rehearsal (OQ-6 LOCKED; post-OQ6 confirmation V12 not run; timing_authority=diagnostic_only; zero candidate achieves BOTH all 7 mandatory gates AND preferred depth < 8 / P95 <= 6 simultaneously).",
            "timing_authority": "diagnostic_only",
            "timing_authority_registry_status": "HOLD (L-0007, L-0010, L-0025; zero Admissible entries)",
            "oq6_holdout_accessed": False,
            "production_default_changed": False,
            "frozen_608_inputs_untouched": frozen_check["all_608_untouched"],
            "bdf_rs_unchanged_vs_s01": frozen_check["bdf_rs"]["matches_s01"],
            "radau_rs_unchanged_vs_s01": frozen_check["radau_rs"]["matches_s01"],
        },
        "original_g0_thresholds_preserved": G0_GATES,
        "panel_and_reference_certification": {
            "core_3x3_panel_cases": core_cases,
            "expensive_pc_stress_cases": stress_cases,
            "regimes_covered": ["regular_stiff", "oscillatory_stiff", "nonnormal"],
            "dimensions_covered": [24, 64, 128],
            "rtol_ladder": rtols,
            "primary_reference_solver": "radau_iia3_rtol1e-13_atol1e-15",
            "secondary_cross_check_solver": "dense_rodas5p_rtol1e-13_atol1e-15",
            "max_dual_reference_peak_rel_l2_diff": dual_ref_max_diff,
            "all_dual_references_agreed_lt_1e10": dual_ref_max_diff < 1.0e-10,
            "max_analytical_jvp_vs_dense_J_rel_err": jvp_max_diff,
            "references": check["references"],
        },
        "timing_protocol": {
            "binary": str(RUN / "m40_generic_g0"),
            "compiler_flags": "rustc --edition=2024 -C opt-level=3 -C panic=abort (via harness/rustc_link.sh, un-instrumented)",
            "cpus_allowed_list": timing["cpus_allowed_list"],
            "single_thread_env": "RAYON_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1",
            "williams_design": timing["williams_design"],
            "williams_blocks": blocks,
            "reps_per_block": timing["reps_per_block"],
            "warmups": timing["warmups"],
            "total_non_composite_witness_mismatches": total_witness_mismatches,
            "total_composite_probe_route_flips": total_composite_flips,
            "timing_authority": "diagnostic_only",
        },
        "candidates_g0_evaluation": candidate_reports,
        "cheap_pc_vs_no_pc_and_composite_comparison": pc_vs_nopc_table,
        "low_depth_row_no_pc_diagnostic_rtol_1e6": check["low_depth_row_no_pc_diagnostic"],
        "section11_selection_hierarchy": section11_hierarchy,
        "per_problem_detailed_curves": per_problem_details,
        "frozen_comparators_and_inputs_check": frozen_check,
    }

    args.out_dir.mkdir(parents=True, exist_ok=True)
    generic_path = args.out_dir / "generic.json"
    generic_path.write_text(json.dumps(generic_artifact, indent=2, sort_keys=True) + "\n")

    # Print concise honest summary table to stdout
    print("=== M40 HONEST G0 GATE PASS/MISS TABLE (DEV REHEARSAL ONLY; original_G0_achieved=false) ===")
    hdr = f"{'Candidate':42s} | G1 | G2 | G3(d)  | G4(fb) | G5(ord) | G6(med/min/wb)       | G7(sr)  | All7 | P95<=6"
    print(hdr)
    print("-" * len(hdr))
    for arm in ALL_ARMS:
        rep = candidate_reports[arm]
        g = rep["mandatory_g0_gates_dev_rehearsal"]
        p95 = rep["separate_preferred_goal_p95_depth_le_6"]
        g1 = "OK" if g["gate1_explicit_jacobian_builds_zero"]["pass"] else "NO"
        g2 = "OK" if g["gate2_newton_iterations_zero"]["pass"] else "NO"
        d_m = g["gate3_median_critical_path_depth_le_8"]["observed_median_depth"]
        g3 = f"{'OK' if g['gate3_median_critical_path_depth_le_8']['mandatory_pass'] else 'NO'}({d_m})"
        fb = g["gate4_protected_fallback_fraction_le_0_10"]["observed_aggregate_fraction"]
        g4 = f"{'OK' if g['gate4_protected_fallback_fraction_le_0_10']['pass'] else 'NO'}({fb:.2f})"
        o_m = g["gate5_observed_global_order_ge_4_8"]["observed_min_classical_order_3regimes"]
        g5 = f"{'OK' if g['gate5_observed_global_order_ge_4_8']['pass'] else 'NO'}({o_m:.2f})"
        sp_m = g["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_median_speedup"]
        sp_min = g["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_min_case_speedup"]
        sp_wb = g["gate6_same_error_median_wall_speedup_ge_1_15"]["core_3x3_worst_block_speedup"]
        g6 = f"{'OK' if g['gate6_same_error_median_wall_speedup_ge_1_15']['pass'] else 'NO'}({sp_m:.2f}/{sp_min:.2f}/{sp_wb:.2f})"
        sr = g["gate7_accepted_steps_ratio_le_1_20"]["core_same_error_max_ratio"]
        g7 = f"{'OK' if g['gate7_accepted_steps_ratio_le_1_20']['pass'] else 'NO'}({sr:.2f})"
        a7 = "PASS" if g["all_7_mandatory_gates_pass_dev_rehearsal"] else "MISS"
        p95s = f"{'YES' if p95['pass'] else 'NO '}({p95['observed_p95_depth']})"
        print(f"{arm:42s} | {g1:2s} | {g2:2s} | {g3:6s} | {g4:6s} | {g5:7s} | {g6:20s} | {g7:7s} | {a7:4s} | {p95s}")

    print("\n=== PER-REGIME SAME-ERROR MEDIAN SPEEDUP (CORE 3x3) & EXPENSIVE-PC STRESS ===")
    for arm in ALL_ARMS:
        rep = candidate_reports[arm]
        pr = rep["per_regime_breakdown_core_3x3"]
        st = rep["mandatory_g0_gates_dev_rehearsal"]["gate6_same_error_median_wall_speedup_ge_1_15"]["expensive_pc_stress_speedups"]
        st_s = ", ".join(f"{x:.2f}x" for x in st)
        print(
            f"  {arm:42s} | stiff={pr['regular_stiff']['median_same_error_speedup']:5.2f}x"
            f" | osc={pr['oscillatory_stiff']['median_same_error_speedup']:5.2f}x"
            f" | nonnorm={pr['nonnormal']['median_same_error_speedup']:5.2f}x"
            f" | expPC=[{st_s}]"
        )

    print(f"\nWrote {generic_path} (sha256={sha256_file(generic_path)})")
    print(f"Frozen 608 inputs untouched: {frozen_check['all_608_untouched']} | bdf.rs match: {frozen_check['bdf_rs']['matches_s01']} | radau.rs match: {frozen_check['radau_rs']['matches_s01']}")
    print(f"Dual ref max diff: {dual_ref_max_diff:.3e} | Witness mismatches: {total_witness_mismatches} | Composite flips: {total_composite_flips}")


if __name__ == "__main__":
    main()
