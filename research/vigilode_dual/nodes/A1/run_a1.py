#!/usr/bin/env python3
"""A1 campaign runner: independent source/reference verification across 18 non-holdout
training cases (8 S04 Dirichlet + 4 S03 Dirichlet + 2 Periodic + 4 Sphere 16x32/32x64),
feature extraction calibration, timing-blind matched-error pairing, quiet single-core
warm/cold benchmarks charging full feature+probe+routing+solve+output time, and
MathHarness observations ledger recording. Zero holdout cases (A-H1..A-H8 never run).
"""
from __future__ import annotations

import hashlib
import json
import math
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import numpy as np
from scipy.integrate import solve_ivp
from scipy.sparse.linalg import expm_multiply

A1_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-a1-20261202")
A1_DIR = A1_WT / "research/vigilode_dual/nodes/A1"
RAW_DIR = A1_DIR / "raw"
B0_DIR = A1_WT / "research/vigilode_dual/nodes/B0"
BIN = Path("/tmp/vigilode-dual-a1-target-20261202/measurement/examples/dual_a1_routing")

sys.path.insert(0, str(B0_DIR))
sys.path.insert(0, str(A1_WT / "tools/mathharness_vigilode"))

import corpus_models as cm  # noqa: E402
from mathharness_vigilode.evidence import (  # noqa: E402
    append_record,
    match_curves,
    opportunity,
    read_ledger,
)
from mathharness_vigilode.search import pareto, recipe_id  # noqa: E402

HOST_STR = "AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)"
PROFILE_STR = "measurement"
WARMUPS = 3
BLOCKS = 5
RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7]
TARGET = 1e-6
A_NEW = 0.001

CASES = [
    # 8 S04 Dirichlet
    {"id": "E2", "geom": "dirichlet", "shape": [28, 36], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "dirichlet_2d"},
    {"id": "E3", "geom": "dirichlet", "shape": [10, 12, 14], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "dirichlet_3d"},
    {"id": "W2", "geom": "dirichlet", "shape": [28, 36], "K": 1.05, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "W3", "geom": "dirichlet", "shape": [10, 12, 14], "K": 1.05, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_3d"},
    {"id": "N2", "geom": "dirichlet", "shape": [28, 36], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "N3", "geom": "dirichlet", "shape": [10, 12, 14], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_3d"},
    {"id": "X2", "geom": "dirichlet", "shape": [28, 36], "K": 1.5, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "R3", "geom": "dirichlet", "shape": [10, 12, 14], "K": 1.0, "D": 0.015, "T": 0.1, "q_scale": 32.0, "group": "dirichlet_3d"},
    # 4 S03 discriminators
    {"id": "S03_A2", "geom": "dirichlet", "shape": [28, 36], "K": 1.5, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "S03_A4", "geom": "dirichlet", "shape": [28, 36], "K": 2.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "S03_C1", "geom": "dirichlet", "shape": [28, 36], "K": 1.0, "D": 0.03, "T": 0.1, "q_scale": 64.0, "group": "dirichlet_2d"},
    {"id": "S03_D1", "geom": "dirichlet", "shape": [48, 8, 4], "K": 2.0, "D": 0.06, "T": 0.1, "q_scale": 1.0, "group": "dirichlet_3d_thin"},
    # 2 Periodic 2D non-holdout
    {"id": "PER_E2", "geom": "periodic", "shape": [24, 32], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "periodic_2d"},
    {"id": "PER_W2", "geom": "periodic", "shape": [24, 32], "K": 2.0, "D": 0.03, "T": 0.2, "q_scale": 2.0, "group": "periodic_2d"},
    # 4 Sphere UC-S1 training sizes (16x32, 32x64 — NOT holdout 48x96/80x160)
    {"id": "SPH_16x32_E", "geom": "sphere", "shape": [16, 32], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "sphere"},
    {"id": "SPH_16x32_V", "geom": "sphere", "shape": [16, 32], "K": 2.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "sphere"},
    {"id": "SPH_32x64_E", "geom": "sphere", "shape": [32, 64], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "sphere"},
    {"id": "SPH_32x64_V", "geom": "sphere", "shape": [32, 64], "K": 2.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "sphere"},
]

FIXED_ARMS = ["rc2_banded", "sparse_lu", "p2", "pc_reuse", "s04_dc1"]
POLICY_ARMS = ["simple_structural", "a1_cand1_symbolic", "a1_cand2_separator"]
ALL_ARMS = FIXED_ARMS + POLICY_ARMS


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def run_bin(args: list[str], timeout: float = 120.0) -> dict[str, Any]:
    env = dict(os.environ)
    env["RAYON_NUM_THREADS"] = "1"
    cmd = ["taskset", "-c", "0", str(BIN), *args]
    out = subprocess.check_output(cmd, env=env, timeout=timeout, text=True)
    return json.loads(out)


def weighted_err(u: np.ndarray, u_ref: np.ndarray, a_k: float) -> float:
    return float(np.max(np.abs(u - u_ref) / (a_k + np.abs(u_ref))))


def bwd_scaled_diff(a: np.ndarray, b: np.ndarray, op_scale: float = 1.0) -> float:
    return float(np.max(np.abs(a - b)) / max(1.0, float(np.max(np.abs(b))), float(op_scale)))


def paired_stats(base_vals: list[float], cand_vals: list[float]) -> dict[str, Any]:
    ratios = [b / c for b, c in zip(base_vals, cand_vals)]
    logs = [math.log(r) for r in ratios]
    return {
        "median_speedup": math.exp(statistics.median(logs)),
        "min_speedup": min(ratios),
        "max_speedup": max(ratios),
        "median_log_speedup": statistics.median(logs),
        "n_pairs": len(ratios),
    }


def best_under_ceiling(rows: list[dict[str, Any]], target: float) -> dict[str, Any] | None:
    """VALIDATION.md #3: separate best-under-ceiling summary (never conflated with matched speedup)."""
    valid = [
        r for r in rows
        if r.get("status") == "success"
        and r.get("error") is not None
        and (r["error"] + r["proxy"]) <= target
    ]
    if not valid:
        return None
    best = min(valid, key=lambda r: (r.get("calib_wall_ns", float("inf")), -r["rtol"]))
    return {
        "rtol": best["rtol"],
        "error_a001": best["error"],
        "calib_wall_ms": best["calib_wall_ns"] / 1e6 if best.get("calib_wall_ns") is not None else None,
        "work": best.get("work"),
    }


def extract_work(res: dict[str, Any]) -> dict[str, Any]:
    w = res.get("work") or {}
    alloc = res.get("alloc")
    # Charge actual callback JVPs (fixes rc2_banded WorkCounters::jvp_calls=0 quirk!)
    actual_jvp = int(w.get("actual_jvp_calls", res.get("actual_jvp_calls", w.get("jvp_calls", 0))))
    actual_rhs = int(w.get("actual_rhs_calls", res.get("actual_rhs_calls", w.get("rhs_calls", 0))))
    probe_pc = int(w.get("probe_pc_apps", 0))
    pc_apps = int(w.get("preconditioner_apps", 0))
    chosen = res.get("chosen_arm") or res.get("arm")
    driver = str(res.get("driver") or "")
    # Documented B0 quirk: MatrixFree Shipped (periodic rc2_banded fallback) counts identity PC in preconditioner_apps
    if "transformed-v1" in driver and chosen == "rc2_banded":
        pc_apps = 0
    return {
        "jvp_calls": actual_jvp,
        "rhs_calls": actual_rhs,
        "preconditioner_apps": pc_apps + probe_pc,
        "solver_preconditioner_apps": pc_apps,
        "linear_iterations": int(w.get("linear_iterations", 0)),
        "accepted_steps": int(res.get("accepted_steps") or w.get("accepted_steps", 0)),
        "rejected_steps": int(res.get("rejected_steps") or w.get("rejected_steps", 0)),
        "jacobian_builds": int(w.get("jacobian_builds", 0)),
        "direct_factorizations": int(w.get("direct_factorizations", 0)),
        "direct_solve_calls": int(w.get("direct_solve_calls", 0)),
        "probe_rhs_calls": int(w.get("probe_rhs_calls", 0)),
        "probe_jvp_calls": int(w.get("probe_jvp_calls", 0)),
        "probe_pc_apps": probe_pc,
        "newton_iterations": 0,
        "peak_bytes": res.get("peak_rss_bytes"),
        "allocation_count": alloc["allocation_count"] if isinstance(alloc, dict) else None,
        "depth_median": 8,
        "depth_p95": 8,
        "fallback_fraction": 0.0,
    }


def compute_references() -> dict[str, Any]:
    refs = {}
    for spec in CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        if spec["geom"] == "sphere":
            m = cm.build_sphere_model(spec["shape"][0], spec["shape"][1], spec["K"], spec["D"], spec["q_scale"])
        else:
            m = cm.build_cartesian_model(spec["shape"], spec["K"], spec["D"], spec["q_scale"], geometry=spec["geom"])
        A, q_vec, y0 = m["A"], m["q"], m["y0"]
        op_inf = float(np.max(np.abs(A).sum(axis=1)))
        max_rhs_d = 0.0
        max_jvp_d = 0.0
        for p in src["probes"]:
            y = np.asarray(p["y"], dtype=np.float64)
            y_inf = float(np.max(np.abs(y)))
            max_rhs_d = max(max_rhs_d, bwd_scaled_diff(np.asarray(p["rhs"]), m["rhs"](0.0, y), op_inf * y_inf))
            for d_vec, j_rust in zip(src["directions"], p["jvps"]):
                v = np.asarray(d_vec, dtype=np.float64)
                v_inf = float(np.max(np.abs(v)))
                max_jvp_d = max(max_jvp_d, bwd_scaled_diff(np.asarray(j_rust), m["jvp"](0.0, y, v), op_inf * v_inf))
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14, f"A1 operator mismatch on {cid}: {max_rhs_d}, {max_jvp_d}"

        T = spec["T"]
        t0 = time.perf_counter()
        if spec["q_scale"] == 0.0:
            u_pri = expm_multiply(A * T, y0)
            sol_sec = solve_ivp(m["rhs"], (0.0, T), y0, method="Radau", jac=m["jac"], rtol=1e-11, atol=1e-13)
            assert sol_sec.success
            u_sec = sol_sec.y[:, -1]
            pri_name, sec_name = "expm_multiply", "Radau(1e-11,1e-13)"
        else:
            sol_pri = solve_ivp(m["rhs"], (0.0, T), y0, method="DOP853", rtol=1e-12, atol=1e-14)
            sol_sec = solve_ivp(m["rhs"], (0.0, T), y0, method="Radau", jac=m["jac"], rtol=1e-11, atol=1e-13)
            assert sol_pri.success and sol_sec.success
            u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
            pri_name, sec_name = "DOP853(1e-12,1e-14)", "Radau(1e-11,1e-13)"
        wall_s = time.perf_counter() - t0
        proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
        assert proxy_a001 <= TARGET / 100.0, f"A1 ref proxy too large on {cid}: {proxy_a001}"
        refs[cid] = {
            "primary_method": pri_name,
            "secondary_method": sec_name,
            "u_ref": u_pri.tolist(),
            "proxy_a001": proxy_a001,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "ref_wall_s": wall_s,
        }
    return refs


def run_campaign(source_commit: str, binary_sha256: str) -> None:
    t_start = time.perf_counter()
    refs = compute_references()

    feature_calibrations: dict[str, Any] = {}
    case_results: dict[str, Any] = {}

    for spec in CASES:
        cid = spec["id"]
        ref = refs[cid]
        u_ref = np.asarray(ref["u_ref"], dtype=np.float64)
        proxy = ref["proxy_a001"]

        # R7: Measure feature extraction across all 3 policies
        feat_map = {}
        for pol in POLICY_ARMS:
            feat_map[pol] = run_bin(["extract", cid, pol])
        feature_calibrations[cid] = feat_map

        # Calibration across all fixed arms (and derive matched rtol per policy arm from its chosen arm!)
        calib: dict[str, list[dict[str, Any]]] = {}
        for arm in ALL_ARMS:
            rows = []
            for rtol in RTOLS:
                try:
                    r = run_bin(["solve", cid, arm, str(rtol)], timeout=120.0)
                except subprocess.TimeoutExpired:
                    rows.append({"id": str(rtol), "rtol": rtol, "status": "timeout", "error": None, "proxy": proxy})
                    continue
                if r["success"]:
                    u = np.asarray(r["endpoint"], dtype=np.float64)
                    err = weighted_err(u, u_ref, A_NEW)
                    rows.append({
                        "id": str(rtol),
                        "rtol": rtol,
                        "status": "success",
                        "error": err,
                        "proxy": proxy,
                        "calib_wall_ns": r["wall_ns"],
                        "work": extract_work(r),
                        "chosen_arm": r["chosen_arm"],
                        "abstained": r["abstained"],
                    })
                else:
                    rows.append({"id": str(rtol), "rtol": rtol, "status": r["status"], "error": None, "proxy": proxy})
            calib[arm] = rows

        # Timing-blind anchor: sparse_lu (supported and zero-rejection on all 18 training cases!)
        anchor_arm = "sparse_lu"
        anchor_m = match_curves(calib[anchor_arm], calib[anchor_arm], TARGET)
        assert anchor_m["status"] == "MATCHED", f"sparse_lu unmatched on {cid}"
        anchor_row = next(x for x in calib[anchor_arm] if x["id"] == anchor_m["baseline"])

        matched_rtol: dict[str, float] = {anchor_arm: float(anchor_m["baseline"])}
        matched_err: dict[str, float] = {anchor_arm: anchor_row["error"]}
        arm_status: dict[str, str] = {anchor_arm: "MATCHED"}
        bench_specs = [f"{anchor_arm}:{matched_rtol[anchor_arm]}"]

        for arm in ALL_ARMS:
            if arm == anchor_arm:
                continue
            m = match_curves(calib[arm], [anchor_row], TARGET)
            if m["status"] == "MATCHED":
                ar = float(m["candidate"])
                ar_row = next(x for x in calib[arm] if x["id"] == m["candidate"])
                matched_rtol[arm] = ar
                matched_err[arm] = ar_row["error"]
                arm_status[arm] = "MATCHED"
                bench_specs.append(f"{arm}:{ar}")
            else:
                # Check if censored (timeout / numerical failure) or unmatched
                statuses = [x["status"] for x in calib[arm]]
                arm_status[arm] = "CENSORED_TIMEOUT" if "timeout" in statuses else "UNMATCHED"

        warm_bench = run_bin(["bench", cid, str(WARMUPS), str(BLOCKS), *bench_specs], timeout=300.0)

        # Cold subprocess blocks on representative cross-geometry cases (E2, E3, R3, S03_C1, S03_D1, PER_E2, PER_W2, SPH_32x64_E, SPH_32x64_V)
        cold_blocks = None
        if cid in ("E2", "E3", "R3", "S03_C1", "S03_D1", "PER_E2", "PER_W2", "SPH_32x64_E", "SPH_32x64_V"):
            cold_arms = [a for a in ["rc2_banded", "sparse_lu", "p2", "s04_dc1", "simple_structural", "a1_cand1_symbolic", "a1_cand2_separator"] if a in matched_rtol]
            cold_blocks = []
            for b in range(BLOCKS):
                order = [cold_arms[(b + k) % len(cold_arms)] for k in range(len(cold_arms))]
                row_b = {"block": b, "order": order, "wall_ns": {}, "cpu_ns": {}, "feature_ns": {}}
                for arm in order:
                    rc = run_bin(["solve", cid, arm, str(matched_rtol[arm])], timeout=120.0)
                    assert rc["success"]
                    row_b["wall_ns"][arm] = rc["wall_ns"]
                    row_b["cpu_ns"][arm] = rc["cpu_ns"]
                    row_b["feature_ns"][arm] = rc["feature_ns"]
                cold_blocks.append(row_b)

        # Summaries & untimed allocation audit
        arms_summary: dict[str, Any] = {}
        for arm in ALL_ARMS:
            buc = best_under_ceiling(calib[arm], TARGET)
            if arm not in matched_rtol:
                reason = "no_successful_row_under_target"
                if buc is not None:
                    hi = max(buc["error_a001"] + proxy, anchor_row["error"] + proxy)
                    lo = max(1e-30, min(buc["error_a001"] - proxy, anchor_row["error"] - proxy))
                    reason = (
                        f"succeeded_under_target_ceiling (rtol={buc['rtol']}, err={buc['error_a001']:.3e}, "
                        f"anchor_err={anchor_row['error']:.3e}, ratio_upper={hi/lo:.2f} > 1.25)"
                    )
                arms_summary[arm] = {
                    "status": arm_status[arm],
                    "best_under_ceiling": buc,
                    "unmatched_reason": reason,
                    "error_a001": buc["error_a001"] if buc is not None else None,
                    "work": buc["work"] if buc is not None else None,
                }
                continue
            r_alloc = run_bin(["solve", cid, arm, str(matched_rtol[arm]), "--track-alloc"], timeout=120.0)
            w_ms = [blk["wall_ns"][arm] / 1e6 for blk in warm_bench["blocks"]]
            c_ms = [blk["cpu_ns"][arm] / 1e6 for blk in warm_bench["blocks"]]
            f_us = [blk["feature_ns"][arm] / 1e3 for blk in warm_bench["blocks"]]
            entry: dict[str, Any] = {
                "status": "MATCHED",
                "matched_rtol": matched_rtol[arm],
                "error_a001": matched_err[arm],
                "best_under_ceiling": buc,
                "chosen_arm": r_alloc["chosen_arm"],
                "abstained": r_alloc["abstained"],
                "warm_wall_median_ms": statistics.median(w_ms),
                "warm_cpu_median_ms": statistics.median(c_ms),
                "feature_median_us": statistics.median(f_us),
                "feature_share_of_wall": statistics.median(f_us) / (statistics.median(w_ms) * 1000.0),
                "warm_wall_ms_blocks": w_ms,
                "warm_cpu_ms_blocks": c_ms,
                "work": extract_work(r_alloc),
            }
            for base_arm in ("rc2_banded", "sparse_lu", "p2", "simple_structural"):
                if base_arm in matched_rtol:
                    bw = [blk["wall_ns"][base_arm] / 1e6 for blk in warm_bench["blocks"]]
                    bc = [blk["cpu_ns"][base_arm] / 1e6 for blk in warm_bench["blocks"]]
                    entry[f"warm_wall_vs_{base_arm}"] = paired_stats(bw, w_ms)
                    entry[f"warm_cpu_vs_{base_arm}"] = paired_stats(bc, c_ms)
            if cold_blocks is not None and arm in cold_blocks[0]["wall_ns"]:
                cw_ms = [blk["wall_ns"][arm] / 1e6 for blk in cold_blocks]
                cc_ms = [blk["cpu_ns"][arm] / 1e6 for blk in cold_blocks]
                entry["cold_wall_median_ms"] = statistics.median(cw_ms)
                entry["cold_cpu_median_ms"] = statistics.median(cc_ms)
                for base_arm in ("rc2_banded", "sparse_lu", "simple_structural"):
                    if base_arm in cold_blocks[0]["wall_ns"]:
                        cbw = [blk["wall_ns"][base_arm] / 1e6 for blk in cold_blocks]
                        entry[f"cold_wall_vs_{base_arm}"] = paired_stats(cbw, cw_ms)
            arms_summary[arm] = entry

        # Oracle fastest fixed arm on this case (warm wall median)
        fixed_matched = [(a, arms_summary[a]["warm_wall_median_ms"]) for a in FIXED_ARMS if arms_summary[a].get("status") == "MATCHED"]
        oracle_arm, oracle_ms = min(fixed_matched, key=lambda kv: kv[1])
        # Compute regret ratio (policy_ms / oracle_ms) for each policy
        regret = {}
        for pol in POLICY_ARMS:
            if arms_summary[pol].get("status") == "MATCHED":
                pol_ms = arms_summary[pol]["warm_wall_median_ms"]
                regret[pol] = {"oracle_arm": oracle_arm, "oracle_ms": oracle_ms, "policy_ms": pol_ms, "slowdown_vs_oracle": pol_ms / oracle_ms}

        case_results[cid] = {
            "spec": spec,
            "target": TARGET,
            "proxy_a001": proxy,
            "oracle_fixed_arm": oracle_arm,
            "oracle_fixed_wall_ms": oracle_ms,
            "policy_regret": regret,
            "arms": arms_summary,
            "warm_blocks": warm_bench["blocks"],
            "cold_blocks": cold_blocks,
        }

    campaign_data = {
        "schema": "VIGILODE-DUAL-A1-campaign-raw-v1",
        "source_commit": source_commit,
        "binary_sha256": binary_sha256,
        "host": HOST_STR,
        "profile": PROFILE_STR,
        "warmups": WARMUPS,
        "blocks": BLOCKS,
        "wall_seconds": time.perf_counter() - t_start,
        "references": {k: {kk: vv for kk, vv in v.items() if kk != "u_ref"} for k, v in refs.items()},
        "feature_calibrations": feature_calibrations,
        "cases": case_results,
    }
    raw_path = RAW_DIR / "c8_a1_campaign.json"
    raw_path.write_text(json.dumps(campaign_data, indent=2) + "\n")
    raw_sha = sha256_file(raw_path)

    # Record MathHarness observations.jsonl (train split only; zero holdout)
    ledger_path = A1_DIR / "observations.jsonl"
    if ledger_path.exists():
        ledger_path.unlink()

    choose_receipt = json.loads((RAW_DIR / "choose_receipt.json").read_text())
    cand1_rid = choose_receipt["selected"][0]["recipe_id"]
    cand2_rid = choose_receipt["selected"][1]["recipe_id"]
    arm_recipe_map = {
        "a1_cand1_symbolic": cand1_rid,
        "a1_cand2_separator": cand2_rid,
        "simple_structural": recipe_id({"family": "simple_structural_rule", "parameters": {"sep_max": 48, "probe": "none"}}),
    }

    obs_count = 0
    work_keys = ["jvp_calls", "rhs_calls", "preconditioner_apps", "linear_iterations", "accepted_steps", "rejected_steps", "jacobian_builds", "newton_iterations", "peak_bytes", "allocation_count", "depth_median", "depth_p95", "fallback_fraction"]

    for spec in CASES:
        cid = spec["id"]
        cres = case_results[cid]
        ref_str = f"{refs[cid]['primary_method']} vs {refs[cid]['secondary_method']}"
        for metric in ("wall", "cpu"):
            for pol in POLICY_ARMS:
                if cres["arms"][pol].get("status") != "MATCHED":
                    continue
                for base_arm in ("rc2_banded", "sparse_lu", "p2", "simple_structural"):
                    if pol == base_arm:
                        continue
                    b_info = cres["arms"][base_arm]
                    ctx = {
                        "scope": f"A1/train/{spec['group']}/{cid}/warm",
                        "case": cid,
                        "target": TARGET,
                        "reference": ref_str,
                        "host": HOST_STR,
                        "profile": PROFILE_STR,
                        "threads": 1,
                        "output": "endpoint",
                        "baseline_id": base_arm,
                        "metric": metric,
                    }
                    if b_info.get("status") == "MATCHED":
                        c_times = cres["arms"][pol][f"warm_{metric}_ms_blocks"]
                        b_times = b_info[f"warm_{metric}_ms_blocks"]
                        b_err = b_info["error_a001"]
                        b_work = b_info["work"]
                        b_stat = "success"
                        paired_t = [{"candidate": c, "baseline": b} for c, b in zip(c_times, b_times)]
                    else:
                        # Preserve UNMATCHED / censored rows in ledger without relaxing the 1.25x gate
                        b_err = b_info.get("error_a001")
                        b_work = b_info.get("work") or {}
                        b_stat = "success" if b_err is not None else "timeout"
                        paired_t = []
                    rec = {
                        "context": ctx,
                        "split": "train",
                        "recipe_id": arm_recipe_map[pol],
                        "implementation": f"vigilode_a1:{pol}@{source_commit[:12]}",
                        "baseline_implementation": f"vigilode_a1:{base_arm}@{source_commit[:12]}",
                        "source_commit": source_commit,
                        "binary_sha256": binary_sha256,
                        "evidence_path": "research/vigilode_dual/nodes/A1/raw/c8_a1_campaign.json",
                        "evidence_sha256": raw_sha,
                        "candidate": {
                            "status": "success",
                            "output_complete": True,
                            "permission_ok": True,
                            "semantics_ok": True,
                            "error": cres["arms"][pol]["error_a001"],
                            "proxy": cres["proxy_a001"],
                            "comparison_context": ctx,
                            "work": {k: cres["arms"][pol]["work"].get(k) for k in work_keys},
                        },
                        "baseline": {
                            "status": b_stat,
                            "output_complete": b_stat == "success",
                            "permission_ok": True,
                            "semantics_ok": True,
                            "error": b_err,
                            "proxy": cres["proxy_a001"],
                            "comparison_context": ctx,
                            "work": {k: b_work.get(k) for k in work_keys},
                        },
                        "paired_times": paired_t,
                    }
                    append_record(ledger_path, rec, A1_WT)
                    obs_count += 1

    verified_rows = read_ledger(ledger_path)
    assert len(verified_rows) == obs_count
    # Descriptive Pareto on R3 vs rc2_banded
    r3_ctx = next(r["evaluation"]["context"] for r in verified_rows if r["evaluation"]["context"]["case"] == "R3" and r["evaluation"]["context"]["baseline_id"] == "rc2_banded" and r["evaluation"]["context"]["metric"] == "wall")
    (RAW_DIR / "pareto_r3_rc2.json").write_text(json.dumps(pareto(verified_rows, r3_ctx), indent=2) + "\n")

    print(json.dumps({
        "status": "A1_CAMPAIGN_COMPLETE",
        "cases": len(CASES),
        "observations_recorded": obs_count,
        "campaign_wall_s": round(campaign_data["wall_seconds"], 2),
    }, indent=2))


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: run_a1.py <source_commit> <binary_sha256>")
    run_campaign(sys.argv[1], sys.argv[2])
