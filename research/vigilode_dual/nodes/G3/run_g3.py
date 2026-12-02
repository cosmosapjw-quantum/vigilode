#!/usr/bin/env python3
"""Track G3 quiet single-core campaign runner (C4, C7, C8).

Executes strictly on the 17 non-holdout Track G training cases (zero G-H1..G-H12):
- C7 empirical convergence order ladders (`order`)
- Operator parity verification (`source <CASE>`, <= 1e-14) & independent references
- Timing-blind matched-error calibration (target 1e-6, a_k=0.001, 1.25x ratio gate)
- Quiet single-core (`taskset -c 0`, `RAYON_NUM_THREADS=1`) rotated interleaved warm blocks
  (warmups=3, blocks=5, 15s per-solve cap -> CENSORED) across comparators, module ablations,
  and budgeted native candidates (`g3_cand1_current_w_poly`, `g3_cand2_composite_fastlane`).
- Replay-verified MathHarness `observations.jsonl` (`split="train"`, `"timing_authority": "diagnostic_only"`).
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
from scipy.linalg import expm
from scipy.sparse.linalg import expm_multiply

G3_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-g3-20261202")
G3_DIR = G3_WT / "research/vigilode_dual/nodes/G3"
RAW_DIR = G3_DIR / "raw"
B0_DIR = G3_WT / "research/vigilode_dual/nodes/B0"
BIN = Path("/tmp/vigilode-dual-g3-target-20261202/measurement/examples/dual_g3_consumer")

sys.path.insert(0, str(B0_DIR))
sys.path.insert(0, str(G3_WT / "tools/mathharness_vigilode"))

import corpus_models as cm  # noqa: E402
from mathharness_vigilode.evidence import append_record, match_curves, read_ledger  # noqa: E402
from mathharness_vigilode.search import pareto, recipe_id  # noqa: E402

HOST_STR = "AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)"
PROFILE_STR = "measurement"
WARMUPS = 3
BLOCKS = 5
SOLVE_WALL_CAP_S = 15.0
TARGET = 1e-6
A_NEW = 0.001

S04_RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8]
GEN_RTOLS = [1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8]

S04_CASES = [
    {"id": "E2", "shape": [28, 36], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "cohort": "exact"},
    {"id": "E3", "shape": [10, 12, 14], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "cohort": "exact"},
    {"id": "W2", "shape": [28, 36], "K": 1.05, "D": 0.03, "T": 0.2, "q_scale": 1.0, "cohort": "weak"},
    {"id": "W3", "shape": [10, 12, 14], "K": 1.05, "D": 0.03, "T": 0.2, "q_scale": 1.0, "cohort": "weak"},
    {"id": "N2", "shape": [28, 36], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "cohort": "weak"},
    {"id": "N3", "shape": [10, 12, 14], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "cohort": "weak"},
    {"id": "X2", "shape": [28, 36], "K": 1.5, "D": 0.03, "T": 0.2, "q_scale": 1.0, "cohort": "contrast_control"},
    {"id": "R3", "shape": [10, 12, 14], "K": 1.0, "D": 0.015, "T": 0.1, "q_scale": 32.0, "cohort": "reaction_control"},
]

GENERIC_CASES = [
    {"id": "G_TR_DIAG_48", "family": "linear_diagonal", "n": 48, "rate": 1000.0, "omega": 0.0, "coupling": 0.0, "T": 0.5, "autonomous": True},
    {"id": "G_TR_ROT_48", "family": "damped_rotation", "n": 48, "rate": 2.0, "omega": 60.0, "coupling": 0.0, "T": 0.5, "autonomous": True},
    {"id": "G_TR_NONNORMAL_48", "family": "nonnormal_chain", "n": 48, "rate": 80.0, "omega": 0.0, "coupling": 60.0, "T": 0.4, "autonomous": True},
    {"id": "G_TR_REENTRANT_48", "family": "reentrant_tracking", "n": 48, "rate": 150.0, "omega": 10.0, "coupling": 0.1, "T": 0.6, "autonomous": False},
    {"id": "G_TR_MIXED_48", "family": "mixed_blocks", "n": 48, "rate": 120.0, "omega": 50.0, "coupling": 12.0, "T": 0.4, "autonomous": True},
]

ANALYTIC_CASES = ["P1", "P3", "P8", "P9"]

S04_ARMS = [
    "protected_jf",
    "p2_reuse",
    "g1_cand1_phys_exit_r40",
    "pexprb54s4_fused",
    "g3_ablate_cw_dim2",
    "g3_ablate_cw_dim4",
    "g3_ablate_cw_dim8_poly1",
    "g3_ablate_cw_dim8_poly1_pc",
    "g3_ablate_secant_pc",
    "g3_cand1_current_w_poly",
    "g3_cand1_current_w_poly_pc",
    "g3_cand2_composite_fastlane",
    "g3_cand2_composite_fastlane_pc",
]

GENERIC_ARMS = [
    "protected_jf",
    "p2_reuse",
    "g1_cand1_phys_exit_r40",
    "pexprb54s4_fused",
    "g3_ablate_cw_dim2",
    "g3_ablate_cw_dim4",
    "g3_ablate_cw_dim8_poly1",
    "g3_ablate_secant_pc",
    "g3_cand1_current_w_poly",
    "g3_cand1_current_w_poly_pc",
    "g3_cand2_composite_fastlane",
    "g3_cand2_composite_fastlane_pc",
]

ANALYTIC_ARMS = [
    "protected_jf",
    "p2_reuse",
    "pexprb54s4_fused",
    "g3_ablate_cw_dim4",
    "g3_ablate_secant_pc",
    "g3_cand1_current_w_poly",
    "g3_cand2_composite_fastlane",
]

UNPRECOND_ARMS = {
    "protected_jf", "p2_reuse", "pexprb54s4_fused",
    "g3_ablate_cw_dim2", "g3_ablate_cw_dim4", "g3_ablate_cw_dim8_poly1",
    "g3_ablate_secant_pc", "g3_cand1_current_w_poly", "g3_cand2_composite_fastlane",
}


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def run_bin(args: list[str], timeout: float = 180.0) -> dict[str, Any]:
    env = dict(os.environ)
    env["RAYON_NUM_THREADS"] = "1"
    cmd = ["taskset", "-c", "0", str(BIN), *args]
    out = subprocess.check_output(cmd, env=env, timeout=timeout, text=True)
    return json.loads(out)


def run_bin_capped(args: list[str], timeout: float = SOLVE_WALL_CAP_S) -> dict[str, Any]:
    try:
        return run_bin(args, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {
            "status": "timeout",
            "success": False,
            "error": f"wall cap exceeded ({timeout:.1f}s)",
            "work": None,
            "depth_stats": None,
            "wall_ns": int(timeout * 1e9),
            "cpu_ns": None,
        }


def weighted_err(u: np.ndarray, u_ref: np.ndarray, a_k: float = A_NEW) -> float:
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


def extract_work(res: dict[str, Any], arm: str) -> dict[str, Any]:
    w = res.get("work") or {}
    acc = res.get("accepted_steps")
    if acc is None:
        acc = w.get("accepted_steps", 0)
    rej = res.get("rejected_steps")
    if rej is None:
        rej = w.get("rejected_steps", 0)
    pc_raw = int(w.get("preconditioner_apps", 0))
    pc_real = 0 if arm in UNPRECOND_ARMS else pc_raw
    alloc = res.get("alloc")
    ds = res.get("depth_stats") or {}
    d_med = int(ds.get("depth_median", ds.get("theoretical_critical_depth", 8)) or 8)
    d_p95 = int(ds.get("depth_p95", d_med) or d_med)
    fb_frac = float(ds.get("fallback_fraction", 0.0) or 0.0)
    return {
        "jvp_calls": int(w.get("jvp_calls", 0)),
        "rhs_calls": int(w.get("rhs_calls", 0)),
        "preconditioner_apps": pc_real,
        "linear_iterations": int(w.get("linear_iterations", 0)),
        "accepted_steps": int(acc or 0),
        "rejected_steps": int(rej or 0),
        "jacobian_builds": int(w.get("jacobian_builds", 0)),
        "newton_iterations": int(w.get("nonlinear_iterations", 0)),
        "peak_bytes": res.get("peak_rss_bytes"),
        "allocation_count": int(alloc["allocation_count"]) if isinstance(alloc, dict) and alloc.get("allocation_count") is not None else None,
        "depth_median": d_med,
        "depth_p95": d_p95,
        "fallback_fraction": fb_frac,
    }


def run_c7_order_ladders() -> dict[str, Any]:
    print("[G3] Running C7 convergence order ladders...", flush=True)
    raw = run_bin(["order"], timeout=180.0)
    gen_map = {spec["id"]: spec for spec in GENERIC_CASES}
    cases_out = []
    for c in raw["cases"]:
        cid = c["case_id"]
        tf = float(c["T"])
        if c["exact"] is not None:
            y_ref = np.asarray(c["exact"], dtype=np.float64)
            ref_info = {"method": "analytic_exact", "proxy_a001": 0.0}
        else:
            spec = gen_map[cid]
            gen = cm.build_g_model(
                spec["family"], spec["n"], spec["rate"], spec["omega"], spec["coupling"], spec["T"], manufactured=False
            )
            y0 = gen["y0"]
            if spec["autonomous"]:
                L = gen["L0"]
                u_pri = expm(L * tf) @ y0
                sol_sec = solve_ivp(lambda _t, u: L @ u, (0.0, tf), y0, method="Radau", jac=lambda _t, _u: L, rtol=1e-12, atol=1e-14)
                assert sol_sec.success
                u_sec = sol_sec.y[:, -1]
                ref_info = {"method": "scipy.linalg.expm vs Radau(1e-12,1e-14)", "proxy_a001": weighted_err(u_pri, u_sec, A_NEW)}
                y_ref = u_pri
            else:
                sol_pri = solve_ivp(gen["rhs"], (0.0, tf), y0, method="DOP853", rtol=1e-13, atol=1e-15)
                sol_sec = solve_ivp(gen["rhs"], (0.0, tf), y0, method="Radau", jac=gen["jac"], rtol=1e-12, atol=1e-14)
                assert sol_pri.success and sol_sec.success
                u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
                ref_info = {"method": "DOP853(1e-13,1e-15) vs Radau(1e-12,1e-14)", "proxy_a001": weighted_err(u_pri, u_sec, A_NEW)}
                y_ref = u_pri

        arms_out = {}
        for arm_name, val in c["arms"].items():
            if isinstance(val, dict):
                arms_out[arm_name] = val
                continue
            rows = []
            for row in val:
                if row["success"] and row.get("y_final") is not None:
                    ym = np.asarray(row["y_final"], dtype=np.float64)
                    el2 = float(np.linalg.norm(ym - y_ref))
                    ea001 = weighted_err(ym, y_ref, A_NEW)
                    rows.append({
                        "n_steps": row["n_steps"],
                        "h": row["h"],
                        "success": True,
                        "error_l2": el2,
                        "error_a001": ea001,
                    })
                else:
                    rows.append({"n_steps": row["n_steps"], "h": row["h"], "success": False, "error": row.get("error")})
            slopes = []
            for r0, r1 in zip(rows, rows[1:]):
                if r0["success"] and r1["success"] and r0["error_l2"] > 0 and r1["error_l2"] > 0:
                    slopes.append({
                        "steps": f"{r0['n_steps']}->{r1['n_steps']}",
                        "slope_l2": math.log2(r0["error_l2"] / r1["error_l2"]),
                    })
            arms_out[arm_name] = {"steps": rows, "slopes_l2": slopes}
        cases_out.append({"case_id": cid, "n": c["n"], "autonomous": c["autonomous"], "T": tf, "reference": ref_info, "arms": arms_out})
    return {"schema": "VIGILODE-DUAL-G3-c7-order-ladders-v1", "steps": raw["steps"], "cases": cases_out}


def compute_s04_references() -> dict[str, Any]:
    from scipy import sparse
    refs = {}
    for spec in S04_CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        m_cart = cm.build_cartesian_model(spec["shape"], spec["K"], spec["D"], spec["q_scale"], geometry="dirichlet")
        A, q_vec, y0 = m_cart["A"], m_cart["q"], m_cart["y0"]
        op_inf = float(np.max(np.abs(A).sum(axis=1)))
        q_max = float(np.max(np.abs(q_vec)))
        max_rhs_d = 0.0
        max_jvp_d = 0.0
        for p in src["probes"]:
            y = np.asarray(p["y"], dtype=np.float64)
            y_inf = max(1.0, float(np.max(np.abs(y))))
            rhs_py = A @ y + q_vec * y * (1.0 - y)
            max_rhs_d = max(max_rhs_d, bwd_scaled_diff(np.asarray(p["rhs"]), rhs_py, (op_inf + q_max * (1.0 + y_inf)) * y_inf))
            for d_vec, j_rust in zip(src["directions"], p["jvps"]):
                v = np.asarray(d_vec, dtype=np.float64)
                v_inf = max(1.0, float(np.max(np.abs(v))))
                j_py = A @ v + q_vec * (1.0 - 2.0 * y) * v
                max_jvp_d = max(max_jvp_d, bwd_scaled_diff(np.asarray(j_rust), j_py, (op_inf + q_max * (1.0 + 2.0 * y_inf)) * v_inf))
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14, f"S04 operator mismatch {cid}: {max_rhs_d}, {max_jvp_d}"

        T = spec["T"]
        if spec["q_scale"] == 0.0:
            u_pri = expm_multiply(A * T, y0)
            sol_sec = solve_ivp(lambda _t, u: A @ u, (0.0, T), y0, method="Radau", jac=lambda _t, _u: A, rtol=1e-11, atol=1e-13)
            assert sol_sec.success
            u_sec = sol_sec.y[:, -1]
            pri_name, sec_name = "expm_multiply", "Radau(1e-11,1e-13)"
        else:
            def f(_t, u):
                return A @ u + q_vec * u * (1.0 - u)
            def jac(_t, u):
                return A + sparse.diags(q_vec * (1.0 - 2.0 * u), format="csc")
            sol_pri = solve_ivp(f, (0.0, T), y0, method="DOP853", rtol=1e-12, atol=1e-14)
            sol_sec = solve_ivp(f, (0.0, T), y0, method="Radau", jac=jac, rtol=1e-11, atol=1e-13)
            assert sol_pri.success and sol_sec.success
            u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
            pri_name, sec_name = "DOP853(1e-12,1e-14)", "Radau(1e-11,1e-13)"
        proxy = weighted_err(u_pri, u_sec, A_NEW)
        assert proxy <= TARGET / 100.0
        refs[cid] = {
            "primary_method": pri_name, "secondary_method": sec_name,
            "u_ref": u_pri, "proxy_a001": proxy,
            "max_rhs_discrepancy": max_rhs_d, "max_jvp_discrepancy": max_jvp_d,
        }
    return refs


def compute_generic_references() -> dict[str, Any]:
    refs = {}
    for spec in GENERIC_CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        gen = cm.build_g_model(spec["family"], spec["n"], spec["rate"], spec["omega"], spec["coupling"], spec["T"], manufactured=False)
        op_inf = float(np.max(np.abs(gen["L0"]).sum(axis=1))) if "L0" in gen else 1.0
        max_rhs_d = max_jvp_d = max_dt_d = 0.0
        for p in src["probes"]:
            t = float(p["t"])
            y = np.asarray(p["y"], dtype=np.float64)
            y_inf = max(1.0, float(np.max(np.abs(y))))
            max_rhs_d = max(max_rhs_d, bwd_scaled_diff(np.asarray(p["rhs"]), gen["rhs"](t, y), op_inf * y_inf))
            max_dt_d = max(max_dt_d, bwd_scaled_diff(np.asarray(p["df_dt"]), gen["df_dt"](t, y), op_inf * y_inf))
            for d_vec, j_rust in zip(src["directions"], p["jvps"]):
                v = np.asarray(d_vec, dtype=np.float64)
                v_inf = max(1.0, float(np.max(np.abs(v))))
                max_jvp_d = max(max_jvp_d, bwd_scaled_diff(np.asarray(j_rust), gen["jvp"](t, y, v), op_inf * v_inf))
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14 and max_dt_d <= 1e-14

        T = spec["T"]
        times = np.array([T * k / 10.0 for k in range(11)], dtype=np.float64)
        y0 = gen["y0"]
        if spec["autonomous"]:
            L = gen["L0"]
            u_pri = np.vstack([expm(L * ti) @ y0 for ti in times])
            sol_sec = solve_ivp(lambda _t, u: L @ u, (0.0, T), y0, method="Radau", jac=lambda _t, _u: L, t_eval=times, rtol=1e-11, atol=1e-13)
            assert sol_sec.success
            u_sec = sol_sec.y.T
            pri_name, sec_name = "scipy.linalg.expm", "Radau(1e-11,1e-13)"
        else:
            sol_pri = solve_ivp(gen["rhs"], (0.0, T), y0, method="DOP853", t_eval=times, rtol=1e-12, atol=1e-14)
            sol_sec = solve_ivp(gen["rhs"], (0.0, T), y0, method="Radau", jac=gen["jac"], t_eval=times, rtol=1e-11, atol=1e-13)
            assert sol_pri.success and sol_sec.success
            u_pri, u_sec = sol_pri.y.T, sol_sec.y.T
            pri_name, sec_name = "DOP853(1e-12,1e-14)", "Radau(1e-11,1e-13)"
        proxy = weighted_err(u_pri, u_sec, A_NEW)
        assert proxy <= TARGET / 100.0
        refs[cid] = {
            "primary_method": pri_name, "secondary_method": sec_name,
            "u_ref": u_pri, "proxy_a001": proxy,
            "max_rhs_discrepancy": max_rhs_d, "max_jvp_discrepancy": max_jvp_d, "max_df_dt_discrepancy": max_dt_d,
        }
    return refs


def eval_arm_rtol(cid: str, arm: str, rtol: float, u_ref: np.ndarray, proxy: float, endpoint_only: bool) -> dict[str, Any]:
    atol = 1e-3 * rtol
    r = run_bin_capped(["run", "--case", cid, "--arm", arm, "--rtol", str(rtol), "--atol", str(atol)])
    if r.get("success"):
        y_raw = r["endpoint"] if endpoint_only else r["y_out"]
        if y_raw is not None:
            u = np.asarray(y_raw, dtype=np.float64)
            if u.shape == u_ref.shape:
                err = weighted_err(u, u_ref, A_NEW)
                return {
                    "id": f"{rtol:.6g}", "rtol": rtol, "status": "success",
                    "error": err, "proxy": proxy, "calib_wall_ns": r["wall_ns"],
                    "work": extract_work(r, arm),
                }
    st = str(r.get("status") or "typed_failure")
    return {
        "id": f"{rtol:.6g}", "rtol": rtol, "status": st,
        "error": None, "proxy": proxy, "error_message": r.get("error"),
    }


def run_case_suite(
    cid: str,
    arms: list[str],
    anchor_arm: str,
    rtols: list[float],
    u_ref: np.ndarray,
    proxy: float,
    endpoint_only: bool,
    comparison_pairs: list[tuple[str, str]],
) -> dict[str, Any]:
    calib: dict[str, list[dict[str, Any]]] = {}
    for arm in arms:
        rows = []
        refused = False
        for rt in rtols:
            if refused:
                rows.append({"id": f"{rt:.6g}", "rtol": rt, "status": "typed_failure", "error": None, "proxy": proxy, "error_message": rows[0].get("error_message")})
                continue
            row = eval_arm_rtol(cid, arm, rt, u_ref, proxy, endpoint_only)
            rows.append(row)
            if row["status"] == "typed_failure":
                refused = True
        calib[arm] = rows

    # Fine bracket refinement around anchor error for any arm that succeeded under TARGET but didn't yet land within 1.25x
    anchor_m = match_curves(calib[anchor_arm], calib[anchor_arm], TARGET)
    assert anchor_m["status"] == "MATCHED", f"anchor {anchor_arm} unmatched on {cid}"
    anchor_row = next(x for x in calib[anchor_arm] if x["id"] == anchor_m["baseline"])
    target_err = anchor_row["error"]

    for arm in arms:
        if arm == anchor_arm:
            continue
        succ = [r for r in calib[arm] if r["status"] == "success" and r["error"] is not None]
        if not succ:
            continue
        m = match_curves(calib[arm], [anchor_row], TARGET)
        if m["status"] == "MATCHED":
            continue
        # Try 2 geometric bracket bisection probes if target_err sits between two calibrated errors
        succ_sorted = sorted(succ, key=lambda x: x["rtol"], reverse=True)
        for lo_r, hi_r in zip(succ_sorted, succ_sorted[1:]):
            if (lo_r["error"] >= target_err >= hi_r["error"]) or (hi_r["error"] >= target_err >= lo_r["error"]):
                for frac in (0.33, 0.67):
                    mid_rt = math.exp(math.log(lo_r["rtol"]) * (1.0 - frac) + math.log(hi_r["rtol"]) * frac)
                    mid_row = eval_arm_rtol(cid, arm, mid_rt, u_ref, proxy, endpoint_only)
                    calib[arm].append(mid_row)
                break

    # Primary multi-arm rotated interleaved warm bench across all arms matched to anchor
    anchor_matched: dict[str, dict[str, Any]] = {anchor_arm: anchor_row}
    for arm in arms:
        if arm == anchor_arm:
            continue
        m = match_curves(calib[arm], [anchor_row], TARGET)
        if m["status"] == "MATCHED":
            anchor_matched[arm] = next(x for x in calib[arm] if x["id"] == m["candidate"])

    bench_arms = list(anchor_matched.keys())
    rtols_csv = ",".join(str(anchor_matched[a]["rtol"]) for a in bench_arms)
    atols_csv = ",".join(str(1e-3 * anchor_matched[a]["rtol"]) for a in bench_arms)
    warm_bench = run_bin(
        [
            "bench",
            "--case", cid,
            "--arms", ",".join(bench_arms),
            "--rtols", rtols_csv,
            "--atols", atols_csv,
            "--warmups", str(WARMUPS),
            "--blocks", str(BLOCKS),
        ],
        timeout=300.0,
    )

    alloc_cache: dict[tuple[str, str], dict[str, Any]] = {}
    def get_meta(arm: str, row: dict[str, Any]) -> dict[str, Any]:
        key = (arm, row["id"])
        if key not in alloc_cache:
            rt = row["rtol"]
            r = run_bin(["run", "--case", cid, "--arm", arm, "--rtol", str(rt), "--atol", str(1e-3 * rt), "--track-alloc"], timeout=60.0)
            alloc_cache[key] = {
                "work": extract_work(r, arm),
                "depth_stats": r.get("depth_stats"),
                "current_w_stats": r.get("current_w_stats"),
                "composite_diagnostics": r.get("composite_diagnostics"),
                "driver": r.get("driver"),
            }
        return alloc_cache[key]

    pair_results: dict[str, dict[str, Any]] = {}
    for cand, base in comparison_pairs:
        pkey = f"{cand}__vs__{base}"
        c_rows = calib[cand]
        b_rows = calib[base]
        c_succ = [r for r in c_rows if r["status"] == "success"]
        b_succ = [r for r in b_rows if r["status"] == "success"]
        if not c_succ or not b_succ:
            pair_results[pkey] = {
                "candidate": cand, "baseline": base, "status": "NON_SUCCESS",
                "candidate_status": c_rows[0]["status"] if not c_succ else "success",
                "baseline_status": b_rows[0]["status"] if not b_succ else "success",
                "candidate_error_msg": c_rows[0].get("error_message") if not c_succ else None,
                "baseline_error_msg": b_rows[0].get("error_message") if not b_succ else None,
            }
            continue

        use_anchor = False
        if cand in anchor_matched and base in anchor_matched:
            mc = match_curves([anchor_matched[cand]], [anchor_matched[base]], TARGET)
            if mc["status"] == "MATCHED":
                use_anchor = True

        if use_anchor:
            c_row = anchor_matched[cand]
            b_row = anchor_matched[base]
            c_ms = [blk["arms"][cand]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            b_ms = [blk["arms"][base]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            c_cpu = [blk["arms"][cand]["cpu_ns"] / 1e6 for blk in warm_bench["blocks"]]
            b_cpu = [blk["arms"][base]["cpu_ns"] / 1e6 for blk in warm_bench["blocks"]]
            c_meta = get_meta(cand, c_row)
            b_meta = get_meta(base, b_row)
            pair_results[pkey] = {
                "candidate": cand, "baseline": base, "status": "MATCHED",
                "source_bench": "multi_arm_anchor",
                "candidate_rtol": c_row["rtol"], "baseline_rtol": b_row["rtol"],
                "candidate_error_a001": c_row["error"], "baseline_error_a001": b_row["error"],
                "warm_wall": paired_stats(b_ms, c_ms), "warm_cpu": paired_stats(b_cpu, c_cpu),
                "cand_wall_median_ms": statistics.median(c_ms), "base_wall_median_ms": statistics.median(b_ms),
                "cand_wall_ms_blocks": c_ms, "base_wall_ms_blocks": b_ms,
                "cand_cpu_ms_blocks": c_cpu, "base_cpu_ms_blocks": b_cpu,
                "cand_work": c_meta["work"], "base_work": b_meta["work"],
                "cand_current_w_stats": c_meta["current_w_stats"],
                "cand_composite_diagnostics": c_meta["composite_diagnostics"],
            }
        else:
            mf = match_curves(c_rows, b_rows, TARGET)
            if mf["status"] == "MATCHED":
                c_row = next(x for x in c_rows if x["id"] == mf["candidate"])
                b_row = next(x for x in b_rows if x["id"] == mf["baseline"])
                ded = run_bin(
                    [
                        "bench", "--case", cid,
                        "--arms", f"{cand},{base}",
                        "--rtols", f"{c_row['rtol']},{b_row['rtol']}",
                        "--atols", f"{1e-3*c_row['rtol']},{1e-3*b_row['rtol']}",
                        "--warmups", str(WARMUPS), "--blocks", str(BLOCKS),
                    ],
                    timeout=180.0,
                )
                c_ms = [blk["arms"][cand]["wall_ns"] / 1e6 for blk in ded["blocks"]]
                b_ms = [blk["arms"][base]["wall_ns"] / 1e6 for blk in ded["blocks"]]
                c_cpu = [blk["arms"][cand]["cpu_ns"] / 1e6 for blk in ded["blocks"]]
                b_cpu = [blk["arms"][base]["cpu_ns"] / 1e6 for blk in ded["blocks"]]
                c_meta = get_meta(cand, c_row)
                b_meta = get_meta(base, b_row)
                pair_results[pkey] = {
                    "candidate": cand, "baseline": base, "status": "MATCHED",
                    "source_bench": "dedicated_pair",
                    "candidate_rtol": c_row["rtol"], "baseline_rtol": b_row["rtol"],
                    "candidate_error_a001": c_row["error"], "baseline_error_a001": b_row["error"],
                    "warm_wall": paired_stats(b_ms, c_ms), "warm_cpu": paired_stats(b_cpu, c_cpu),
                    "cand_wall_median_ms": statistics.median(c_ms), "base_wall_median_ms": statistics.median(b_ms),
                    "cand_wall_ms_blocks": c_ms, "base_wall_ms_blocks": b_ms,
                    "cand_cpu_ms_blocks": c_cpu, "base_cpu_ms_blocks": b_cpu,
                    "cand_work": c_meta["work"], "base_work": b_meta["work"],
                    "cand_current_w_stats": c_meta["current_w_stats"],
                    "cand_composite_diagnostics": c_meta["composite_diagnostics"],
                }
            else:
                pair_results[pkey] = {
                    "candidate": cand, "baseline": base, "status": "UNMATCHED",
                    "reason": mf.get("reason", "no_pair_within_1.25x"),
                }

    return {
        "case_id": cid, "anchor_arm": anchor_arm, "target": TARGET, "proxy_a001": proxy,
        "anchor_matched_arms": {k: {"rtol": v["rtol"], "error_a001": v["error"]} for k, v in anchor_matched.items()},
        "pairs": pair_results,
    }


def run_campaign(source_commit: str, binary_sha256: str) -> None:
    t_start = time.perf_counter()
    c7_ladders = run_c7_order_ladders()
    (RAW_DIR / "c7_order_ladders.json").write_text(json.dumps(c7_ladders, indent=2) + "\n")

    print("[G3] Computing independent references (8 S04 + 5 Generic + 4 Analytic)...", flush=True)
    s04_refs = compute_s04_references()
    gen_refs = compute_generic_references()

    s04_pairs = [
        ("g3_cand1_current_w_poly", "protected_jf"),
        ("g3_cand1_current_w_poly", "p2_reuse"),
        ("g3_cand1_current_w_poly_pc", "protected_jf"),
        ("g3_cand1_current_w_poly_pc", "p2_reuse"),
        ("g3_cand1_current_w_poly_pc", "g1_cand1_phys_exit_r40"),
        ("g3_cand2_composite_fastlane", "protected_jf"),
        ("g3_cand2_composite_fastlane", "p2_reuse"),
        ("g3_cand2_composite_fastlane_pc", "protected_jf"),
        ("g3_cand2_composite_fastlane_pc", "g1_cand1_phys_exit_r40"),
        ("g3_ablate_cw_dim2", "p2_reuse"),
        ("g3_ablate_cw_dim4", "p2_reuse"),
        ("g3_ablate_cw_dim8_poly1", "p2_reuse"),
        ("g3_ablate_cw_dim8_poly1_pc", "g1_cand1_phys_exit_r40"),
        ("g3_ablate_secant_pc", "p2_reuse"),
        ("pexprb54s4_fused", "p2_reuse"),
        ("g1_cand1_phys_exit_r40", "protected_jf"),
    ]
    s04_results = {}
    for spec in S04_CASES:
        cid = spec["id"]
        print(f"[G3] Calibrating & benchmarking S04 {cid}...", flush=True)
        res = run_case_suite(cid, S04_ARMS, "p2_reuse", S04_RTOLS, s04_refs[cid]["u_ref"], s04_refs[cid]["proxy_a001"], True, s04_pairs)
        res["spec"] = spec
        s04_results[cid] = res

    gen_pairs = [
        ("g3_cand1_current_w_poly", "protected_jf"),
        ("g3_cand1_current_w_poly", "p2_reuse"),
        ("g3_cand1_current_w_poly_pc", "protected_jf"),
        ("g3_cand1_current_w_poly_pc", "g1_cand1_phys_exit_r40"),
        ("g3_cand2_composite_fastlane", "protected_jf"),
        ("g3_cand2_composite_fastlane", "p2_reuse"),
        ("g3_cand2_composite_fastlane_pc", "g1_cand1_phys_exit_r40"),
        ("g3_ablate_cw_dim2", "p2_reuse"),
        ("g3_ablate_cw_dim4", "p2_reuse"),
        ("g3_ablate_cw_dim8_poly1", "p2_reuse"),
        ("g3_ablate_secant_pc", "p2_reuse"),
        ("pexprb54s4_fused", "p2_reuse"),
    ]
    gen_results = {}
    for spec in GENERIC_CASES:
        cid = spec["id"]
        print(f"[G3] Calibrating & benchmarking Generic {cid}...", flush=True)
        res = run_case_suite(cid, GENERIC_ARMS, "p2_reuse", GEN_RTOLS, gen_refs[cid]["u_ref"], gen_refs[cid]["proxy_a001"], False, gen_pairs)
        res["spec"] = spec
        gen_results[cid] = res

    ana_pairs = [
        ("g3_cand1_current_w_poly", "protected_jf"),
        ("g3_cand1_current_w_poly", "p2_reuse"),
        ("g3_cand2_composite_fastlane", "protected_jf"),
        ("g3_cand2_composite_fastlane", "p2_reuse"),
        ("g3_ablate_cw_dim4", "p2_reuse"),
        ("g3_ablate_secant_pc", "p2_reuse"),
        ("pexprb54s4_fused", "p2_reuse"),
    ]
    ana_results = {}
    for pid in ANALYTIC_CASES:
        print(f"[G3] Calibrating & benchmarking Analytic {pid}...", flush=True)
        times = np.array([k / 10.0 for k in range(11)], dtype=np.float64)
        u_ref = np.vstack([cm.analytic_exact(int(pid[1:]), float(t)) for t in times])
        res = run_case_suite(pid, ANALYTIC_ARMS, "p2_reuse", GEN_RTOLS, u_ref, 0.0, False, ana_pairs)
        ana_results[pid] = res

    campaign_data = {
        "schema": "VIGILODE-DUAL-G3-campaign-raw-v1",
        "timing_authority": "diagnostic_only",
        "source_commit": source_commit,
        "binary_sha256": binary_sha256,
        "host": HOST_STR,
        "profile": PROFILE_STR,
        "warmups": WARMUPS,
        "blocks": BLOCKS,
        "solve_wall_cap_s": SOLVE_WALL_CAP_S,
        "wall_seconds": time.perf_counter() - t_start,
        "references": {
            "s04": {k: {kk: vv for kk, vv in v.items() if kk != "u_ref"} for k, v in s04_refs.items()},
            "generic_train_48": {k: {kk: vv for kk, vv in v.items() if kk != "u_ref"} for k, v in gen_refs.items()},
        },
        "s04": s04_results,
        "generic_train_48": gen_results,
        "analytic_b0_pilot": ana_results,
    }
    raw_path = RAW_DIR / "c8_g3_campaign.json"
    raw_path.write_text(json.dumps(campaign_data, indent=2) + "\n")
    raw_sha = sha256_file(raw_path)

    # Record replay-verified MathHarness observations.jsonl (train split only; zero holdout)
    ledger_path = G3_DIR / "observations.jsonl"
    if ledger_path.exists():
        ledger_path.unlink()

    choose = json.loads((RAW_DIR / "choose_receipt.json").read_text())
    sel_map = {s["implementation"]: s["recipe_id"] for s in choose["selected"]}
    recipe_cache: dict[str, str] = {
        "g3_cand1_current_w_poly": sel_map["g3_cand1_current_w_poly"],
        "g3_cand2_composite_fastlane": sel_map["g3_cand2_composite_fastlane"],
    }
    def get_rid(arm: str) -> str:
        if arm not in recipe_cache:
            recipe_cache[arm] = recipe_id({"family": "g3_ablation_or_pc", "arm": arm})
        return recipe_cache[arm]

    work_keys = [
        "jvp_calls", "rhs_calls", "preconditioner_apps", "linear_iterations",
        "accepted_steps", "rejected_steps", "jacobian_builds", "newton_iterations",
        "peak_bytes", "allocation_count", "depth_median", "depth_p95", "fallback_fraction",
    ]
    obs_count = 0
    for cohort_name, res_dict, ref_dict, out_mode in [
        ("S04", s04_results, s04_refs, "endpoint"),
        ("Generic48", gen_results, gen_refs, "uniform11"),
        ("Analytic", ana_results, None, "uniform11"),
    ]:
        for cid, cres in res_dict.items():
            ref_str = (
                f"{ref_dict[cid]['primary_method']} vs {ref_dict[cid]['secondary_method']}"
                if ref_dict is not None
                else "analytic_exact"
            )
            for pkey, pr in cres["pairs"].items():
                cand = pr["candidate"]
                base = pr["baseline"]
                st = pr["status"]
                ctx = {
                    "scope": f"G3/{cohort_name}/{cid}/warm",
                    "case": cid, "target": TARGET, "reference": ref_str,
                    "host": HOST_STR, "profile": PROFILE_STR, "threads": 1,
                    "output": out_mode, "baseline_id": base, "metric": "wall",
                }
                if st == "MATCHED":
                    paired_t = [{"candidate": c, "baseline": b} for c, b in zip(pr["cand_wall_ms_blocks"], pr["base_wall_ms_blocks"])]
                    c_obj = {
                        "status": "success", "output_complete": True, "permission_ok": True, "semantics_ok": True,
                        "error": pr["candidate_error_a001"], "proxy": cres["proxy_a001"],
                        "comparison_context": ctx, "work": {k: pr["cand_work"].get(k) for k in work_keys},
                    }
                    b_obj = {
                        "status": "success", "output_complete": True, "permission_ok": True, "semantics_ok": True,
                        "error": pr["baseline_error_a001"], "proxy": cres["proxy_a001"],
                        "comparison_context": ctx, "work": {k: pr["base_work"].get(k) for k in work_keys},
                    }
                elif st == "NON_SUCCESS":
                    paired_t = []
                    c_st_raw = pr.get("candidate_status", "typed_failure")
                    b_st_raw = pr.get("baseline_status", "success")
                    def norm_st(raw_s: str) -> str:
                        if raw_s in ("success", "typed_failure", "timeout", "numerical_failure", "implementation_failure", "oom"):
                            return raw_s
                        return "typed_failure"
                    c_st = norm_st(str(c_st_raw))
                    b_st = norm_st(str(b_st_raw))
                    c_obj = {
                        "status": c_st, "output_complete": c_st == "success", "permission_ok": True,
                        "semantics_ok": True, "error": None, "proxy": cres["proxy_a001"],
                        "comparison_context": ctx, "work": {k: None for k in work_keys},
                    }
                    b_obj = {
                        "status": b_st, "output_complete": b_st == "success", "permission_ok": True,
                        "semantics_ok": True, "error": None, "proxy": cres["proxy_a001"],
                        "comparison_context": ctx, "work": {k: None for k in work_keys},
                    }
                else:
                    paired_t = []
                    c_obj = {
                        "status": "success", "output_complete": True, "permission_ok": True, "semantics_ok": True,
                        "error": 1.0, "proxy": cres["proxy_a001"], "comparison_context": ctx, "work": {k: None for k in work_keys},
                    }
                    b_obj = {
                        "status": "success", "output_complete": True, "permission_ok": True, "semantics_ok": True,
                        "error": 1.0, "proxy": cres["proxy_a001"], "comparison_context": ctx, "work": {k: None for k in work_keys},
                    }
                rec = {
                    "context": ctx, "split": "train", "recipe_id": get_rid(cand),
                    "implementation": f"vigilode_g3:{cand}@{source_commit[:12]}",
                    "baseline_implementation": f"vigilode_g3:{base}@{source_commit[:12]}",
                    "source_commit": source_commit, "binary_sha256": binary_sha256,
                    "evidence_path": "research/vigilode_dual/nodes/G3/raw/c8_g3_campaign.json",
                    "evidence_sha256": raw_sha,
                    "candidate": c_obj, "baseline": b_obj, "paired_times": paired_t,
                }
                append_record(ledger_path, rec, G3_WT)
                obs_count += 1

    verified_rows = read_ledger(ledger_path)
    assert len(verified_rows) == obs_count
    for tag, cid_p, b_arm in [("e2_p2", "E2", "p2_reuse"), ("r3_p2", "R3", "p2_reuse"), ("rot48_p2", "G_TR_ROT_48", "p2_reuse")]:
        ctx_p = next(
            (r["evaluation"]["context"] for r in verified_rows
             if r["evaluation"]["context"]["case"] == cid_p and r["evaluation"]["context"]["baseline_id"] == b_arm),
            None,
        )
        if ctx_p is not None:
            (RAW_DIR / f"pareto_{tag}.json").write_text(json.dumps(pareto(verified_rows, ctx_p), indent=2) + "\n")

    print(json.dumps({
        "status": "G3_CAMPAIGN_COMPLETE",
        "s04_cases": len(s04_results), "generic_cases": len(gen_results), "analytic_cases": len(ana_results),
        "observations_recorded": obs_count, "campaign_wall_s": round(campaign_data["wall_seconds"], 2),
    }, indent=2), flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: run_g3.py <source_commit> <binary_sha256>")
    run_campaign(sys.argv[1], sys.argv[2])
