#!/usr/bin/env python3
"""G2 campaign runner: C7 order-ladder verification, independent source/reference audit,
two-stage timing-blind matched-error calibration, quiet single-core warm/cold paired
benchmarks, MathHarness observations ledger, and descriptive Pareto frontier.
Zero holdout cases (G-H1..G-H12 never run).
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

G2_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-g2-20261202")
G2_DIR = G2_WT / "research/vigilode_dual/nodes/G2"
RAW_DIR = G2_DIR / "raw"
B0_DIR = G2_WT / "research/vigilode_dual/nodes/B0"
BIN = Path("/tmp/vigilode-dual-g2-target-20261202/measurement/examples/dual_g2_lowdepth")

sys.path.insert(0, str(B0_DIR))
sys.path.insert(0, str(G2_WT / "tools/mathharness_vigilode"))

import corpus_models as cm  # noqa: E402
from mathharness_vigilode.evidence import (  # noqa: E402
    append_record,
    match_curves,
    read_ledger,
)
from mathharness_vigilode.search import pareto, recipe_id  # noqa: E402

G1_COMMIT = "b625257881bf0b82016d16c5a875c84dfe3bc157"
HOST_STR = "AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)"
PROFILE_STR = "measurement"
WARMUPS = 3
BLOCKS = 5
SOLVE_WALL_CAP_S = 15.0
TARGET = 1e-6
A_NEW = 0.001

S04_COARSE_RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8]
GEN_COARSE_RTOLS = [1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8]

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
    "g2_cand1_row54s6_d5",
    "g2_cand1_row54s6_d5_pc",
    "g2_cand2_row43s5_d4",
    "g2_cand2_row43s5_d4_pc",
]

GENERIC_ARMS = [
    "protected_jf",
    "p2_reuse",
    "g1_cand1_phys_exit_r40",
    "pexprb54s4_fused",
    "w5_frozen",
    "g2_cand1_row54s6_d5",
    "g2_cand1_row54s6_d5_pc",
    "g2_cand2_row43s5_d4",
    "g2_cand2_row43s5_d4_pc",
]

ANALYTIC_ARMS = [
    "protected_jf",
    "p2_reuse",
    "pexprb54s4_fused",
    "w5_frozen",
    "g2_cand1_row54s6_d5",
    "g2_cand2_row43s5_d4",
]


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def run_bin(args: list[str], timeout: float = 120.0) -> dict[str, Any]:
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
            "workspace_bytes": None,
            "wall_ns": int(timeout * 1e9),
            "cpu_ns": None,
        }


def weighted_err(u: np.ndarray, u_ref: np.ndarray, a_k: float = A_NEW) -> float:
    return float(np.max(np.abs(u - u_ref) / (a_k + np.abs(u_ref))))


def bwd_scaled_diff(a: np.ndarray, b: np.ndarray, op_scale: float = 1.0) -> float:
    return float(np.max(np.abs(a - b)) / max(1.0, float(np.max(np.abs(b))), float(op_scale)))


def extract_work(res: dict[str, Any], arm: str) -> dict[str, Any]:
    w = res.get("work") or {}
    acc = res.get("accepted_steps")
    if acc is None:
        acc = w.get("accepted_steps", 0)
    rej = res.get("rejected_steps")
    if rej is None:
        rej = w.get("rejected_steps", 0)
    pc_apps = w.get("preconditioner_apps", 0)
    pc_apps_real = 0 if arm in ("protected_jf", "p2_reuse", "pexprb54s4_fused", "w5_frozen", "g2_cand1_row54s6_d5", "g2_cand2_row43s5_d4") else pc_apps
    alloc = res.get("alloc")
    ds = res.get("depth_stats") or {}
    attempts_exec = int(ds.get("attempts_executed", 0) or 0)
    fb_attempts = int(ds.get("fallback_attempts", 0) or 0)
    exec_depth = ds.get("executed_depth_per_attempt")
    if exec_depth is None:
        exec_depth = ds.get("theoretical_critical_depth", 8)
    fb_frac = float(fb_attempts) / float(attempts_exec) if attempts_exec > 0 else 0.0
    return {
        "jvp_calls": int(w.get("jvp_calls", 0)),
        "rhs_calls": int(w.get("rhs_calls", 0)),
        "preconditioner_apps": int(pc_apps_real),
        "driver_raw_preconditioner_apps": int(pc_apps),
        "linear_iterations": int(w.get("linear_iterations", 0)),
        "linear_solves": int(w.get("linear_solves", 0)),
        "accepted_steps": int(acc or 0),
        "rejected_steps": int(rej or 0),
        "jacobian_builds": int(w.get("jacobian_builds", 0)),
        "newton_iterations": 0,
        "peak_bytes": res.get("peak_rss_bytes"),
        "allocation_count": alloc["allocation_count"] if isinstance(alloc, dict) else None,
        "depth_median": int(exec_depth),
        "depth_p95": int(exec_depth),
        "fallback_fraction": fb_frac,
        "theoretical_critical_depth": ds.get("theoretical_critical_depth"),
        "stages_per_attempt": ds.get("stages_per_attempt"),
        "attempts_executed": attempts_exec,
        "total_executed_levels": ds.get("total_executed_levels"),
        "exact_exit_stages": ds.get("exact_exit_stages"),
        "krylov_columns_total": ds.get("krylov_columns_total"),
    }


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
        "jvp_calls": best["work"]["jvp_calls"] if isinstance(best.get("work"), dict) else None,
        "preconditioner_apps": best["work"]["preconditioner_apps"] if isinstance(best.get("work"), dict) else None,
        "linear_iterations": best["work"]["linear_iterations"] if isinstance(best.get("work"), dict) else None,
        "total_executed_levels": best["work"].get("total_executed_levels") if isinstance(best.get("work"), dict) else None,
    }


def run_c7_order_ladders() -> dict[str, Any]:
    """C7: Run dual_g2_lowdepth order-ladder and supply independent references where exact is null."""
    print("[G2] Running C7 order-ladder verification...", flush=True)
    raw = run_bin(["order-ladder"], timeout=180.0)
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
                        "work": row["work"],
                        "depth_stats": row["depth_stats"],
                    })
                else:
                    rows.append({
                        "n_steps": row["n_steps"],
                        "h": row["h"],
                        "success": False,
                        "error": row.get("error"),
                        "error_l2": None,
                        "error_a001": None,
                    })
            slopes_l2 = []
            slopes_a001 = []
            for r_prev, r_curr in zip(rows, rows[1:]):
                if r_prev["success"] and r_curr["success"] and r_prev["error_l2"] > 0 and r_curr["error_l2"] > 0:
                    slopes_l2.append({
                        "steps": f"{r_prev['n_steps']}->{r_curr['n_steps']}",
                        "h_range": [r_prev["h"], r_curr["h"]],
                        "slope_l2": math.log2(r_prev["error_l2"] / r_curr["error_l2"]),
                        "e_prev": r_prev["error_l2"],
                        "e_curr": r_curr["error_l2"],
                    })
                if r_prev["success"] and r_curr["success"] and r_prev["error_a001"] > 0 and r_curr["error_a001"] > 0:
                    slopes_a001.append({
                        "steps": f"{r_prev['n_steps']}->{r_curr['n_steps']}",
                        "slope_a001": math.log2(r_prev["error_a001"] / r_curr["error_a001"]),
                    })
            arms_out[arm_name] = {
                "steps": rows,
                "slopes_l2": slopes_l2,
                "slopes_a001": slopes_a001,
            }
        cases_out.append({
            "case_id": cid,
            "n": c["n"],
            "autonomous": c["autonomous"],
            "T": tf,
            "reference": ref_info,
            "arms": arms_out,
        })
    return {
        "schema": "VIGILODE-DUAL-G2-c7-order-ladders-v1",
        "steps": raw["steps"],
        "cases": cases_out,
    }


def compute_s04_references() -> dict[str, Any]:
    refs = {}
    for spec in S04_CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        m_cart = cm.build_cartesian_model(
            spec["shape"], spec["K"], spec["D"], spec["q_scale"], geometry="dirichlet"
        )
        A, q_vec, y0 = m_cart["A"], m_cart["q"], m_cart["y0"]
        op_inf = float(np.max(np.abs(A).sum(axis=1)))
        q_max = float(np.max(np.abs(q_vec)))
        max_rhs_d = 0.0
        max_jvp_d = 0.0
        for p in src["probes"]:
            y = np.asarray(p["y"], dtype=np.float64)
            y_inf = max(1.0, float(np.max(np.abs(y))))
            rhs_py = A @ y + q_vec * y * (1.0 - y)
            max_rhs_d = max(
                max_rhs_d,
                bwd_scaled_diff(np.asarray(p["rhs"]), rhs_py, (op_inf + q_max * (1.0 + y_inf)) * y_inf),
            )
            for d_vec, j_rust in zip(src["directions"], p["jvps"]):
                v = np.asarray(d_vec, dtype=np.float64)
                v_inf = max(1.0, float(np.max(np.abs(v))))
                j_py = A @ v + q_vec * (1.0 - 2.0 * y) * v
                max_jvp_d = max(
                    max_jvp_d,
                    bwd_scaled_diff(np.asarray(j_rust), j_py, (op_inf + q_max * (1.0 + 2.0 * y_inf)) * v_inf),
                )
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14, f"S04 operator mismatch on {cid}: {max_rhs_d}, {max_jvp_d}"

        T = spec["T"]
        t0 = time.perf_counter()
        if spec["q_scale"] == 0.0:
            u_pri = expm_multiply(A * T, y0)
            sol_sec = solve_ivp(lambda _t, u: A @ u, (0.0, T), y0, method="Radau", jac=lambda _t, _u: A, rtol=1e-11, atol=1e-13)
            assert sol_sec.success
            u_sec = sol_sec.y[:, -1]
            pri_name, sec_name = "expm_multiply", "Radau(1e-11,1e-13)"
        else:
            from scipy import sparse

            def f(_t, u):
                return A @ u + q_vec * u * (1.0 - u)

            def jac(_t, u):
                return A + sparse.diags(q_vec * (1.0 - 2.0 * u), format="csc")

            sol_pri = solve_ivp(f, (0.0, T), y0, method="DOP853", rtol=1e-12, atol=1e-14)
            sol_sec = solve_ivp(f, (0.0, T), y0, method="Radau", jac=jac, rtol=1e-11, atol=1e-13)
            assert sol_pri.success and sol_sec.success
            u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
            pri_name, sec_name = "DOP853(1e-12,1e-14)", "Radau(1e-11,1e-13)"
        wall_s = time.perf_counter() - t0
        proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
        assert proxy_a001 <= TARGET / 100.0, f"Reference proxy too large on {cid}: {proxy_a001}"
        refs[cid] = {
            "primary_method": pri_name,
            "secondary_method": sec_name,
            "u_ref": u_pri,
            "proxy_a001": proxy_a001,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "ref_wall_s": wall_s,
        }
    return refs


def compute_generic_references() -> dict[str, Any]:
    refs = {}
    for spec in GENERIC_CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        gen = cm.build_g_model(
            spec["family"], spec["n"], spec["rate"], spec["omega"], spec["coupling"], spec["T"], manufactured=False
        )
        op_inf = float(np.max(np.abs(gen["L0"]).sum(axis=1))) if "L0" in gen else 1.0
        max_rhs_d = 0.0
        max_jvp_d = 0.0
        max_dt_d = 0.0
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
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14 and max_dt_d <= 1e-14, (
            f"Generic operator mismatch on {cid}: {max_rhs_d}, {max_jvp_d}, {max_dt_d}"
        )

        T = spec["T"]
        times = np.array([T * k / 10.0 for k in range(11)], dtype=np.float64)
        y0 = gen["y0"]
        t0 = time.perf_counter()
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
        wall_s = time.perf_counter() - t0
        proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
        assert proxy_a001 <= TARGET / 100.0, f"Generic ref proxy too large on {cid}: {proxy_a001}"
        refs[cid] = {
            "primary_method": pri_name,
            "secondary_method": sec_name,
            "u_ref": u_pri,
            "proxy_a001": proxy_a001,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "max_df_dt_discrepancy": max_dt_d,
            "ref_wall_s": wall_s,
        }
    return refs


def calibrate_arm_timing_blind(
    cid: str,
    arm: str,
    coarse_rtols: list[float],
    u_ref: np.ndarray,
    proxy: float,
    endpoint_only: bool,
) -> list[dict[str, Any]]:
    """Two-stage timing-blind tolerance calibration (never reads wall_ns/cpu_ns to select points)."""
    seen: dict[str, dict[str, Any]] = {}

    def eval_rtol(rtol: float) -> dict[str, Any]:
        rid = f"{rtol:.6g}"
        if rid in seen:
            return seen[rid]
        r = run_bin_capped(["solve", cid, arm, rid], timeout=SOLVE_WALL_CAP_S)
        if r.get("success"):
            u = np.asarray(r["endpoint"] if endpoint_only else r["y_out"], dtype=np.float64)
            err = weighted_err(u, u_ref, A_NEW)
            row = {
                "id": rid,
                "rtol": float(rid),
                "status": "success",
                "error": err,
                "proxy": proxy,
                "calib_wall_ns": r["wall_ns"],
                "work": extract_work(r, arm),
                "depth_stats": r["depth_stats"],
                "driver": r.get("driver"),
                "comparator_class": r.get("comparator_class"),
            }
        else:
            row = {
                "id": rid,
                "rtol": float(rid),
                "status": r.get("status", "numerical_failure"),
                "error": None,
                "proxy": proxy,
                "error_message": r.get("error"),
                "calib_wall_ns": r.get("wall_ns"),
                "work": extract_work(r, arm) if r.get("work") is not None else None,
            }
        seen[rid] = row
        return row

    coarse_rows: list[dict[str, Any]] = []
    first_under_idx: int | None = None
    for idx, rtol in enumerate(coarse_rtols):
        row = eval_rtol(rtol)
        coarse_rows.append(row)
        st = row["status"]
        if st in ("typed_failure", "timeout"):
            break
        if st == "success" and row["error"] is not None:
            if first_under_idx is None and (row["error"] + proxy) <= TARGET:
                first_under_idx = idx
            if (row["error"] + proxy) <= TARGET / 3.0:
                break

    # Phase B: deterministic local logarithmic refinement around the TARGET crossing (timing-blind)
    if first_under_idx is not None:
        r_lo = coarse_rows[first_under_idx]["rtol"]
        r_hi = coarse_rows[first_under_idx - 1]["rtol"] if first_under_idx > 0 else r_lo * 3.0
        refine_rtols = [r_lo * ((r_hi / r_lo) ** (j / 8.0)) for j in range(1, 8)]
        refine_rtols.extend([r_lo * ((1.0 / 3.0) ** (j / 3.0)) for j in range(1, 4)])
        for rr in refine_rtols:
            res = eval_rtol(rr)
            if res["status"] == "timeout":
                break

    return sorted(seen.values(), key=lambda x: -x["rtol"])


def run_case_suite(
    cid: str,
    arms: list[str],
    anchor_arm: str,
    coarse_rtols: list[float],
    u_ref: np.ndarray,
    proxy: float,
    endpoint_only: bool,
    comparison_pairs: list[tuple[str, str]],
    cold_arms: list[str] | None,
) -> dict[str, Any]:
    calib: dict[str, list[dict[str, Any]]] = {}
    for arm in arms:
        calib[arm] = calibrate_arm_timing_blind(cid, arm, coarse_rtols, u_ref, proxy, endpoint_only)

    # 1. Anchor matching against anchor_arm's coarsest under-ceiling point
    anchor_m = match_curves(calib[anchor_arm], calib[anchor_arm], TARGET)
    assert anchor_m["status"] == "MATCHED", f"anchor {anchor_arm} unmatched on {cid}"
    anchor_row = next(x for x in calib[anchor_arm] if x["id"] == anchor_m["baseline"])

    anchor_matched_rows: dict[str, dict[str, Any]] = {anchor_arm: anchor_row}
    bench_specs = [f"{anchor_arm}:{anchor_row['id']}"]
    for arm in arms:
        if arm == anchor_arm:
            continue
        m = match_curves(calib[arm], [anchor_row], TARGET)
        if m["status"] == "MATCHED":
            row = next(x for x in calib[arm] if x["id"] == m["candidate"])
            anchor_matched_rows[arm] = row
            bench_specs.append(f"{arm}:{row['id']}")

    warm_bench = run_bin(["bench", cid, str(WARMUPS), str(BLOCKS), *bench_specs], timeout=300.0)

    # Cache untimed --track-alloc metadata by (arm, rtol_id)
    alloc_cache: dict[tuple[str, str], dict[str, Any]] = {}

    def get_alloc_meta(arm: str, rtol_id: str) -> dict[str, Any]:
        key = (arm, rtol_id)
        if key not in alloc_cache:
            r = run_bin(["solve", cid, arm, rtol_id, "--track-alloc"], timeout=60.0)
            alloc_cache[key] = {
                "work": extract_work(r, arm),
                "depth_stats": r["depth_stats"],
                "pc_work": r.get("pc_work"),
                "workspace_bytes": r.get("workspace_bytes"),
                "alloc": r.get("alloc"),
                "peak_rss_bytes": r.get("peak_rss_bytes"),
                "driver": r.get("driver"),
                "comparator_class": r.get("comparator_class"),
            }
        return alloc_cache[key]

    for arm, row in anchor_matched_rows.items():
        get_alloc_meta(arm, row["id"])

    # 2. Pairwise matched-error resolution (reuses primary multi-arm bench if both anchor-matched and within 1.25x,
    #    otherwise checks full timing-blind curves and runs dedicated 2-arm paired bench)
    pair_results: dict[str, dict[str, Any]] = {}
    for cand, base in comparison_pairs:
        pkey = f"{cand}__vs__{base}"
        # First check terminal non-success statuses on candidate or baseline
        cand_rows = calib[cand]
        base_rows = calib[base]
        cand_succ = [r for r in cand_rows if r["status"] == "success"]
        base_succ = [r for r in base_rows if r["status"] == "success"]
        if not cand_succ or not base_succ:
            c_st = cand_rows[0]["status"] if not cand_succ else "success"
            b_st = base_rows[0]["status"] if not base_succ else "success"
            pair_results[pkey] = {
                "candidate": cand,
                "baseline": base,
                "status": "NON_SUCCESS",
                "candidate_status": c_st,
                "baseline_status": b_st,
                "candidate_error_msg": cand_rows[0].get("error_message") if not cand_succ else None,
                "baseline_error_msg": base_rows[0].get("error_message") if not base_succ else None,
                "candidate_row": cand_rows[0],
                "baseline_row": base_rows[0],
            }
            continue

        use_anchor = False
        if cand in anchor_matched_rows and base in anchor_matched_rows:
            mc = match_curves([anchor_matched_rows[cand]], [anchor_matched_rows[base]], TARGET)
            if mc["status"] == "MATCHED":
                use_anchor = True

        if use_anchor:
            c_row = anchor_matched_rows[cand]
            b_row = anchor_matched_rows[base]
            c_ms = [blk["arms"][cand]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            b_ms = [blk["arms"][base]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            c_cpu = [blk["arms"][cand]["cpu_ns"] / 1e6 for blk in warm_bench["blocks"]]
            b_cpu = [blk["arms"][base]["cpu_ns"] / 1e6 for blk in warm_bench["blocks"]]
            c_meta = get_alloc_meta(cand, c_row["id"])
            b_meta = get_alloc_meta(base, b_row["id"])
            pair_results[pkey] = {
                "candidate": cand,
                "baseline": base,
                "status": "MATCHED",
                "source_bench": "multi_arm_anchor",
                "candidate_rtol": c_row["rtol"],
                "baseline_rtol": b_row["rtol"],
                "candidate_error_a001": c_row["error"],
                "baseline_error_a001": b_row["error"],
                "error_ratio_upper": match_curves([c_row], [b_row], TARGET)["error_ratio_upper"],
                "warm_wall": paired_stats(b_ms, c_ms),
                "warm_cpu": paired_stats(b_cpu, c_cpu),
                "cand_wall_median_ms": statistics.median(c_ms),
                "base_wall_median_ms": statistics.median(b_ms),
                "cand_wall_ms_blocks": c_ms,
                "base_wall_ms_blocks": b_ms,
                "cand_work": c_meta["work"],
                "base_work": b_meta["work"],
                "cand_depth_stats": c_meta["depth_stats"],
                "base_depth_stats": b_meta["depth_stats"],
            }
        else:
            mf = match_curves(cand_rows, base_rows, TARGET)
            if mf["status"] == "MATCHED":
                c_row = next(x for x in cand_rows if x["id"] == mf["candidate"])
                b_row = next(x for x in base_rows if x["id"] == mf["baseline"])
                ded = run_bin(["bench", cid, str(WARMUPS), str(BLOCKS), f"{cand}:{c_row['id']}", f"{base}:{b_row['id']}"], timeout=180.0)
                c_ms = [blk["arms"][cand]["wall_ns"] / 1e6 for blk in ded["blocks"]]
                b_ms = [blk["arms"][base]["wall_ns"] / 1e6 for blk in ded["blocks"]]
                c_cpu = [blk["arms"][cand]["cpu_ns"] / 1e6 for blk in ded["blocks"]]
                b_cpu = [blk["arms"][base]["cpu_ns"] / 1e6 for blk in ded["blocks"]]
                c_meta = get_alloc_meta(cand, c_row["id"])
                b_meta = get_alloc_meta(base, b_row["id"])
                pair_results[pkey] = {
                    "candidate": cand,
                    "baseline": base,
                    "status": "MATCHED",
                    "source_bench": "dedicated_pair_bench",
                    "candidate_rtol": c_row["rtol"],
                    "baseline_rtol": b_row["rtol"],
                    "candidate_error_a001": c_row["error"],
                    "baseline_error_a001": b_row["error"],
                    "error_ratio_upper": mf["error_ratio_upper"],
                    "warm_wall": paired_stats(b_ms, c_ms),
                    "warm_cpu": paired_stats(b_cpu, c_cpu),
                    "cand_wall_median_ms": statistics.median(c_ms),
                    "base_wall_median_ms": statistics.median(b_ms),
                    "cand_wall_ms_blocks": c_ms,
                    "base_wall_ms_blocks": b_ms,
                    "cand_work": c_meta["work"],
                    "base_work": b_meta["work"],
                    "cand_depth_stats": c_meta["depth_stats"],
                    "base_depth_stats": b_meta["depth_stats"],
                }
            else:
                # Honestly preserve UNMATCHED with best_under_ceiling rows if available
                c_rep = min(cand_succ, key=lambda x: x["error"])
                b_rep = anchor_row if base == anchor_arm else min(base_succ, key=lambda x: x["error"])
                pair_results[pkey] = {
                    "candidate": cand,
                    "baseline": base,
                    "status": "UNMATCHED",
                    "candidate_min_error": c_rep["error"],
                    "baseline_min_error": b_rep["error"],
                    "candidate_row": c_rep,
                    "baseline_row": b_rep,
                }

    # 3. Cold subprocess 5-block interleaved timing on representative cases
    cold_blocks = None
    cold_summary = None
    if cold_arms is not None:
        elig = [a for a in cold_arms if a in anchor_matched_rows]
        if len(elig) >= 2:
            cold_blocks = []
            for b in range(BLOCKS):
                order = [elig[(b + k) % len(elig)] for k in range(len(elig))]
                row_b = {"block": b, "order": order, "arms": {}}
                for arm in order:
                    rc = run_bin(["solve", cid, arm, anchor_matched_rows[arm]["id"]], timeout=60.0)
                    assert rc["success"]
                    row_b["arms"][arm] = {
                        "rtol": anchor_matched_rows[arm]["rtol"],
                        "wall_ns": rc["wall_ns"],
                        "cpu_ns": rc["cpu_ns"],
                    }
                cold_blocks.append(row_b)
            cold_summary = {}
            for arm in elig:
                cw = [blk["arms"][arm]["wall_ns"] / 1e6 for blk in cold_blocks]
                cold_summary[arm] = {
                    "cold_wall_median_ms": statistics.median(cw),
                    "cold_wall_ms_blocks": cw,
                }

    # 4. Arm summary
    arm_summary: dict[str, Any] = {}
    for arm in arms:
        buc = best_under_ceiling(calib[arm], TARGET)
        if arm in anchor_matched_rows:
            row = anchor_matched_rows[arm]
            meta = get_alloc_meta(arm, row["id"])
            w_ms = [blk["arms"][arm]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            c_ms = [blk["arms"][arm]["cpu_ns"] / 1e6 for blk in warm_bench["blocks"]]
            entry = {
                "status": "MATCHED_ANCHOR",
                "matched_rtol": row["rtol"],
                "error_a001": row["error"],
                "best_under_ceiling": buc,
                "warm_wall_median_ms": statistics.median(w_ms),
                "warm_cpu_median_ms": statistics.median(c_ms),
                "warm_wall_ms_blocks": w_ms,
                "warm_cpu_ms_blocks": c_ms,
                "work": meta["work"],
                "depth_stats": meta["depth_stats"],
                "pc_work": meta["pc_work"],
                "workspace_bytes": meta["workspace_bytes"],
                "driver": meta["driver"],
                "comparator_class": meta["comparator_class"],
            }
            if cold_summary and arm in cold_summary:
                entry["cold_wall_median_ms"] = cold_summary[arm]["cold_wall_median_ms"]
            arm_summary[arm] = entry
        else:
            st_set = sorted({r["status"] for r in calib[arm]})
            arm_summary[arm] = {
                "status": "NON_ANCHOR",
                "calibration_statuses": st_set,
                "best_under_ceiling": buc,
                "first_error_msg": next((r.get("error_message") for r in calib[arm] if r.get("error_message")), None),
            }

    return {
        "anchor_arm": anchor_arm,
        "anchor_rtol": anchor_row["rtol"],
        "anchor_error_a001": anchor_row["error"],
        "target": TARGET,
        "proxy_a001": proxy,
        "arms": arm_summary,
        "pairs": pair_results,
        "warm_blocks": warm_bench["blocks"],
        "cold_blocks": cold_blocks,
        "cold_summary": cold_summary,
    }


def run_campaign(source_commit: str, binary_sha256: str) -> None:
    t_start = time.perf_counter()
    c7_ladders = run_c7_order_ladders()
    (RAW_DIR / "c7_order_ladders.json").write_text(json.dumps(c7_ladders, indent=2) + "\n")

    print("[G2] Computing & verifying independent references across 17 cases...", flush=True)
    s04_refs = compute_s04_references()
    gen_refs = compute_generic_references()

    # 1. S04 (8 cases)
    s04_pairs = [
        ("g2_cand1_row54s6_d5", "protected_jf"),
        ("g2_cand1_row54s6_d5", "p2_reuse"),
        ("g2_cand1_row54s6_d5_pc", "protected_jf"),
        ("g2_cand1_row54s6_d5_pc", "p2_reuse"),
        ("g2_cand1_row54s6_d5_pc", "g1_cand1_phys_exit_r40"),
        ("g2_cand2_row43s5_d4", "protected_jf"),
        ("g2_cand2_row43s5_d4", "p2_reuse"),
        ("g2_cand2_row43s5_d4_pc", "protected_jf"),
        ("g2_cand2_row43s5_d4_pc", "p2_reuse"),
        ("g2_cand2_row43s5_d4_pc", "g1_cand1_phys_exit_r40"),
        ("pexprb54s4_fused", "protected_jf"),
        ("pexprb54s4_fused", "p2_reuse"),
        ("pexprb54s4_fused", "g1_cand1_phys_exit_r40"),
        ("g1_cand1_phys_exit_r40", "protected_jf"),
        ("g1_cand1_phys_exit_r40", "p2_reuse"),
    ]
    s04_results: dict[str, Any] = {}
    for spec in S04_CASES:
        cid = spec["id"]
        print(f"[G2] Calibrating & benchmarking S04 {cid}...", flush=True)
        cold_arms = (
            ["p2_reuse", "g1_cand1_phys_exit_r40", "g2_cand1_row54s6_d5", "g2_cand1_row54s6_d5_pc", "g2_cand2_row43s5_d4", "g2_cand2_row43s5_d4_pc"]
            if cid in ("E2", "W2", "E3", "R3")
            else None
        )
        res = run_case_suite(
            cid, S04_ARMS, "p2_reuse", S04_COARSE_RTOLS,
            s04_refs[cid]["u_ref"], s04_refs[cid]["proxy_a001"],
            endpoint_only=True, comparison_pairs=s04_pairs, cold_arms=cold_arms,
        )
        res["spec"] = spec
        s04_results[cid] = res

    # 2. Generic n=48 (5 cases)
    gen_pairs = [
        ("g2_cand1_row54s6_d5", "protected_jf"),
        ("g2_cand1_row54s6_d5", "p2_reuse"),
        ("g2_cand1_row54s6_d5_pc", "protected_jf"),
        ("g2_cand1_row54s6_d5_pc", "g1_cand1_phys_exit_r40"),
        ("g2_cand2_row43s5_d4", "protected_jf"),
        ("g2_cand2_row43s5_d4", "p2_reuse"),
        ("g2_cand2_row43s5_d4_pc", "protected_jf"),
        ("g2_cand2_row43s5_d4_pc", "g1_cand1_phys_exit_r40"),
        ("pexprb54s4_fused", "protected_jf"),
        ("pexprb54s4_fused", "p2_reuse"),
        ("w5_frozen", "protected_jf"),
        ("w5_frozen", "p2_reuse"),
        ("g1_cand1_phys_exit_r40", "protected_jf"),
    ]
    generic_results: dict[str, Any] = {}
    for spec in GENERIC_CASES:
        cid = spec["id"]
        print(f"[G2] Calibrating & benchmarking Generic {cid}...", flush=True)
        cold_arms = (
            ["protected_jf", "p2_reuse", "g2_cand1_row54s6_d5", "g2_cand2_row43s5_d4", "pexprb54s4_fused"]
            if cid in ("G_TR_ROT_48", "G_TR_NONNORMAL_48")
            else None
        )
        res = run_case_suite(
            cid, GENERIC_ARMS, "protected_jf", GEN_COARSE_RTOLS,
            gen_refs[cid]["u_ref"], gen_refs[cid]["proxy_a001"],
            endpoint_only=False, comparison_pairs=gen_pairs, cold_arms=cold_arms,
        )
        res["spec"] = spec
        generic_results[cid] = res

    # 3. Analytic B0 pilot (P1, P3, P8, P9)
    ana_pairs = [
        ("g2_cand1_row54s6_d5", "protected_jf"),
        ("g2_cand1_row54s6_d5", "p2_reuse"),
        ("g2_cand2_row43s5_d4", "protected_jf"),
        ("g2_cand2_row43s5_d4", "p2_reuse"),
        ("pexprb54s4_fused", "protected_jf"),
        ("w5_frozen", "protected_jf"),
    ]
    analytic_results: dict[str, Any] = {}
    for pid in ANALYTIC_CASES:
        print(f"[G2] Calibrating & benchmarking Analytic {pid}...", flush=True)
        times = np.array([k / 10.0 for k in range(11)], dtype=np.float64)
        u_ref = np.vstack([cm.analytic_exact(int(pid[1:]), float(t)) for t in times])
        refusal_c1 = run_bin(["solve", pid, "g2_cand1_row54s6_d5_pc", "1e-6"])
        refusal_c2 = run_bin(["solve", pid, "g2_cand2_row43s5_d4_pc", "1e-6"])
        assert refusal_c1["status"] == "typed_failure" and not refusal_c1["success"]
        assert refusal_c2["status"] == "typed_failure" and not refusal_c2["success"]
        res = run_case_suite(
            pid, ANALYTIC_ARMS, "protected_jf", GEN_COARSE_RTOLS,
            u_ref, 0.0,
            endpoint_only=False, comparison_pairs=ana_pairs, cold_arms=None,
        )
        res["pc_arm_pre_callback_refusals"] = {
            "g2_cand1_row54s6_d5_pc": {"status": refusal_c1["status"], "error": refusal_c1["error"]},
            "g2_cand2_row43s5_d4_pc": {"status": refusal_c2["status"], "error": refusal_c2["error"]},
        }
        analytic_results[pid] = res

    campaign_data = {
        "schema": "VIGILODE-DUAL-G2-campaign-raw-v1",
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
        "generic_train_48": generic_results,
        "analytic_b0_pilot": analytic_results,
    }
    raw_path = RAW_DIR / "c8_g2_campaign.json"
    raw_path.write_text(json.dumps(campaign_data, indent=2) + "\n")
    raw_sha = sha256_file(raw_path)

    # 4. Write replay-verified MathHarness observations.jsonl (train split only; zero holdout)
    ledger_path = G2_DIR / "observations.jsonl"
    if ledger_path.exists():
        ledger_path.unlink()

    choose_receipt = json.loads((RAW_DIR / "choose_receipt.json").read_text())
    cand1_rid = choose_receipt["selected"][0]["recipe_id"]
    cand2_rid = choose_receipt["selected"][1]["recipe_id"]
    arm_recipe_map = {
        "g2_cand1_row54s6_d5": cand1_rid,
        "g2_cand1_row54s6_d5_pc": recipe_id({"base_recipe_id": cand1_rid, "stage_preconditioner": "g1_physical_exact_exit_r40"}),
        "g2_cand2_row43s5_d4": cand2_rid,
        "g2_cand2_row43s5_d4_pc": recipe_id({"base_recipe_id": cand2_rid, "stage_preconditioner": "g1_physical_exact_exit_r40"}),
        "pexprb54s4_fused": recipe_id({"family": "exponential_pexprb54s4_fused", "depth": 3, "stages": 4, "order": [5, 4]}),
        "w5_frozen": recipe_id({"family": "w5_frozen_d6_direct_lu_comparator", "depth": 6, "stages": 16, "order": [5, 4], "jvp_only": False}),
        "g1_cand1_phys_exit_r40": recipe_id({"family": "rodas5p_g1_physical_krylov", "depth": 8, "stages": 8, "exact_exit": True, "restart": 40}),
    }
    work_keys = [
        "jvp_calls", "rhs_calls", "preconditioner_apps", "linear_iterations",
        "accepted_steps", "rejected_steps", "jacobian_builds", "newton_iterations",
        "peak_bytes", "allocation_count", "depth_median", "depth_p95", "fallback_fraction",
    ]
    obs_count = 0

    def append_pair_obs(scope: str, cid: str, ref_str: str, output_str: str, proxy_val: float, pinfo: dict[str, Any]):
        nonlocal obs_count
        cand = pinfo["candidate"]
        base = pinfo["baseline"]
        ctx = {
            "scope": scope,
            "case": cid,
            "target": TARGET,
            "reference": ref_str,
            "host": HOST_STR,
            "profile": PROFILE_STR,
            "threads": 1,
            "output": output_str,
            "baseline_id": base,
            "metric": "wall",
        }
        st = pinfo["status"]
        if st == "MATCHED":
            rec = {
                "context": ctx,
                "split": "train",
                "recipe_id": arm_recipe_map[cand],
                "implementation": f"vigilode_g2:{cand}@{source_commit[:12]}",
                "baseline_implementation": f"vigilode_g2:{base}@{source_commit[:12]}",
                "source_commit": source_commit,
                "binary_sha256": binary_sha256,
                "evidence_path": "research/vigilode_dual/nodes/G2/raw/c8_g2_campaign.json",
                "evidence_sha256": raw_sha,
                "candidate": {
                    "status": "success",
                    "output_complete": True,
                    "permission_ok": True,
                    "semantics_ok": True,
                    "error": pinfo["candidate_error_a001"],
                    "proxy": proxy_val,
                    "comparison_context": ctx,
                    "work": {k: pinfo["cand_work"].get(k) for k in work_keys},
                },
                "baseline": {
                    "status": "success",
                    "output_complete": True,
                    "permission_ok": True,
                    "semantics_ok": True,
                    "error": pinfo["baseline_error_a001"],
                    "proxy": proxy_val,
                    "comparison_context": ctx,
                    "work": {k: pinfo["base_work"].get(k) for k in work_keys},
                },
                "paired_times": [
                    {"candidate": c, "baseline": b}
                    for c, b in zip(pinfo["cand_wall_ms_blocks"], pinfo["base_wall_ms_blocks"])
                ],
            }
        elif st == "UNMATCHED":
            cr = pinfo["candidate_row"]
            br = pinfo["baseline_row"]
            rec = {
                "context": ctx,
                "split": "train",
                "recipe_id": arm_recipe_map[cand],
                "implementation": f"vigilode_g2:{cand}@{source_commit[:12]}",
                "baseline_implementation": f"vigilode_g2:{base}@{source_commit[:12]}",
                "source_commit": source_commit,
                "binary_sha256": binary_sha256,
                "evidence_path": "research/vigilode_dual/nodes/G2/raw/c8_g2_campaign.json",
                "evidence_sha256": raw_sha,
                "candidate": {
                    "status": "success",
                    "output_complete": True,
                    "permission_ok": True,
                    "semantics_ok": True,
                    "error": cr["error"],
                    "proxy": proxy_val,
                    "comparison_context": ctx,
                    "work": {k: (cr.get("work") or {}).get(k) for k in work_keys},
                },
                "baseline": {
                    "status": "success",
                    "output_complete": True,
                    "permission_ok": True,
                    "semantics_ok": True,
                    "error": br["error"],
                    "proxy": proxy_val,
                    "comparison_context": ctx,
                    "work": {k: (br.get("work") or {}).get(k) for k in work_keys},
                },
                "paired_times": [],
            }
        else:
            cr = pinfo["candidate_row"]
            br = pinfo["baseline_row"]
            c_st = pinfo["candidate_status"]
            b_st = pinfo["baseline_status"]
            rec = {
                "context": ctx,
                "split": "train",
                "recipe_id": arm_recipe_map[cand],
                "implementation": f"vigilode_g2:{cand}@{source_commit[:12]}",
                "baseline_implementation": f"vigilode_g2:{base}@{source_commit[:12]}",
                "source_commit": source_commit,
                "binary_sha256": binary_sha256,
                "evidence_path": "research/vigilode_dual/nodes/G2/raw/c8_g2_campaign.json",
                "evidence_sha256": raw_sha,
                "candidate": {
                    "status": c_st,
                    "output_complete": c_st == "success",
                    "permission_ok": True,
                    "semantics_ok": True,
                    "error": cr.get("error"),
                    "proxy": proxy_val,
                    "comparison_context": ctx,
                    "work": {k: (cr.get("work") or {}).get(k) for k in work_keys} if cr.get("work") else {},
                },
                "baseline": {
                    "status": b_st,
                    "output_complete": b_st == "success",
                    "permission_ok": True,
                    "semantics_ok": True,
                    "error": br.get("error"),
                    "proxy": proxy_val,
                    "comparison_context": ctx,
                    "work": {k: (br.get("work") or {}).get(k) for k in work_keys} if br.get("work") else {},
                },
                "paired_times": [],
            }
        append_record(ledger_path, rec, G2_WT)
        obs_count += 1

    for spec in S04_CASES:
        cid = spec["id"]
        cres = s04_results[cid]
        ref_str = f"{s04_refs[cid]['primary_method']} vs {s04_refs[cid]['secondary_method']}"
        for pinfo in cres["pairs"].values():
            append_pair_obs(f"G2/S04/{cid}/warm", cid, ref_str, "endpoint", cres["proxy_a001"], pinfo)

    for spec in GENERIC_CASES:
        cid = spec["id"]
        gres = generic_results[cid]
        ref_str = f"{gen_refs[cid]['primary_method']} vs {gen_refs[cid]['secondary_method']}"
        for pinfo in gres["pairs"].values():
            append_pair_obs(f"G2/generic48/{cid}/warm", cid, ref_str, "uniform11", gres["proxy_a001"], pinfo)

    for pid in ANALYTIC_CASES:
        ares = analytic_results[pid]
        for pinfo in ares["pairs"].values():
            append_pair_obs(f"G2/analytic/{pid}/uniform11/warm", pid, "exact_analytic", "uniform11", 0.0, pinfo)
        # Preserve pre-callback typed_failure refusal for both PC arms on analytic problems without PC
        for pc_arm in ("g2_cand1_row54s6_d5_pc", "g2_cand2_row43s5_d4_pc"):
            ref_ctx = {
                "scope": f"G2/analytic/{pid}/uniform11/warm",
                "case": pid,
                "target": TARGET,
                "reference": "exact_analytic",
                "host": HOST_STR,
                "profile": PROFILE_STR,
                "threads": 1,
                "output": "uniform11",
                "baseline_id": "protected_jf",
                "metric": "wall",
            }
            prot_arm = ares["arms"]["protected_jf"]
            rec = {
                "context": ref_ctx,
                "split": "train",
                "recipe_id": arm_recipe_map[pc_arm],
                "implementation": f"vigilode_g2:{pc_arm}@{source_commit[:12]}",
                "baseline_implementation": f"vigilode_g2:protected_jf@{source_commit[:12]}",
                "source_commit": source_commit,
                "binary_sha256": binary_sha256,
                "evidence_path": "research/vigilode_dual/nodes/G2/raw/c8_g2_campaign.json",
                "evidence_sha256": raw_sha,
                "candidate": {
                    "status": "typed_failure",
                    "output_complete": False,
                    "permission_ok": True,
                    "semantics_ok": True,
                    "error": None,
                    "proxy": 0.0,
                    "comparison_context": ref_ctx,
                    "work": {"jvp_calls": 0, "rhs_calls": 0, "preconditioner_apps": 0, "linear_iterations": 0, "accepted_steps": 0, "rejected_steps": 0, "jacobian_builds": 0, "newton_iterations": 0},
                },
                "baseline": {
                    "status": "success",
                    "output_complete": True,
                    "permission_ok": True,
                    "semantics_ok": True,
                    "error": prot_arm["error_a001"],
                    "proxy": 0.0,
                    "comparison_context": ref_ctx,
                    "work": {k: prot_arm["work"].get(k) for k in work_keys},
                },
                "paired_times": [],
            }
            append_record(ledger_path, rec, G2_WT)
            obs_count += 1

    verified_rows = read_ledger(ledger_path)
    assert len(verified_rows) == obs_count
    status_counts: dict[str, int] = {}
    for r in verified_rows:
        st = r["evaluation"]["status"]
        status_counts[st] = status_counts.get(st, 0) + 1

    w2_ctxs = [r["evaluation"]["context"] for r in verified_rows if r["evaluation"]["context"]["case"] == "W2" and r["evaluation"]["context"]["baseline_id"] == "p2_reuse"]
    w2_pareto = pareto(verified_rows, w2_ctxs[0]) if w2_ctxs else []
    (RAW_DIR / "pareto_w2_g2.json").write_text(json.dumps(w2_pareto, indent=2) + "\n")

    print(json.dumps({
        "status": "G2_CAMPAIGN_COMPLETE",
        "observations_recorded": obs_count,
        "status_counts": status_counts,
        "campaign_wall_s": round(campaign_data["wall_seconds"], 2),
    }, indent=2))


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: run_g2.py <source_commit> <binary_sha256>")
    run_campaign(sys.argv[1], sys.argv[2])
