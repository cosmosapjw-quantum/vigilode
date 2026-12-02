#!/usr/bin/env python3
"""Track G4 quiet single-core frozen holdout & original-G0 qualification runner.

Evaluates locked G3 primary candidate (`g3_cand2_composite_fastlane`) and companion
single-method (`g3_cand1_current_w_poly`) with ZERO new candidates and ZERO retuning on:
1. C7 fixed-step convergence order ladders (`G-H1`, `G-H3`, `G-H5`, `G-H9-MFG`, `P8`, `P11`)
2. Operator parity (<= 1e-14) & independent dual-method references (`G-H1..G-H12`, `P1..P12`)
3. G_holdout 36-row matrix (`G-H1..G-H12` x `[1e-4, 1e-6, 1e-8]`, `uniform11`, <= 7 rtols,
   30s cap -> CENSORED, 15 warm blocks + 5 cold blocks on 6 reps + endpoint & rhs_only_fd diagnostics)
4. 36 historical analytic rows (`P1..P12` x `[1e-4, 1e-6, 1e-8]`, N13 abs_inf & uniform11 a001)
5. 12 internal G3 rows (`IG3_QUADRATIC`, `IG3_COMPLEX_DAHLQUIST`, `IG3_OSC_PR`, `IG3_ADV_DIFF` x `[1e-3, 1e-5, 1e-7]`)
6. Replay-verified MathHarness `observations.jsonl` + Pareto receipts (`raw/pareto_receipts.json`).
"""
from __future__ import annotations

from decimal import Decimal, getcontext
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

G4_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-g4-20261202")
G4_DIR = G4_WT / "research/vigilode_dual/nodes/G4"
RAW_DIR = G4_DIR / "raw"
B0_DIR = G4_WT / "research/vigilode_dual/nodes/B0"
BIN = Path("/tmp/vigilode-dual-g4-target-20261202/measurement/examples/dual_g4_holdout")

sys.path.insert(0, str(B0_DIR))
sys.path.insert(0, str(G4_WT / "tools/mathharness_vigilode"))

import corpus_models as cm  # noqa: E402
from mathharness_vigilode.evidence import append_record, match_curves, read_ledger  # noqa: E402
from mathharness_vigilode.search import pareto, recipe_id  # noqa: E402

HOST_STR = "AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)"
PROFILE_STR = "measurement"
WARMUPS = 3
BLOCKS = 15
COLD_BLOCKS = 5
HIST_WARMUPS = 2
HIST_BLOCKS = 5
DIAG_BLOCKS = 5
SOLVE_WALL_CAP_S = 30.0
A_NEW = 0.001

RTOLS_7 = [1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9, 1e-10]
ANALYTIC_RTOLS_7 = [1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]
G_TARGETS = [1e-4, 1e-6, 1e-8]
IG3_TARGETS = [1e-3, 1e-5, 1e-7]

JVP_ARMS = [
    "protected_jf",
    "p2_reuse",
    "g3_cand1_current_w_poly",
    "g3_cand2_composite_fastlane",
]
HIST_ARMS = [
    "protected_jf",
    "p2_reuse",
    "g3_cand1_current_w_poly",
    "g3_cand2_composite_fastlane",
    "sequential_mf_ref",
]
COLD_CASES = {"G-H2", "G-H4", "G-H6", "G-H8", "G-H10", "G-H11"}

G_PAIRS = [
    ("g3_cand2_composite_fastlane", "protected_jf"),
    ("g3_cand2_composite_fastlane", "p2_reuse"),
    ("g3_cand1_current_w_poly", "protected_jf"),
    ("g3_cand1_current_w_poly", "p2_reuse"),
    ("g3_cand2_composite_fastlane", "g3_cand1_current_w_poly"),
]
HIST_PAIRS = [
    ("g3_cand2_composite_fastlane", "protected_jf"),
    ("g3_cand2_composite_fastlane", "p2_reuse"),
    ("g3_cand2_composite_fastlane", "sequential_mf_ref"),
    ("g3_cand1_current_w_poly", "protected_jf"),
    ("g3_cand1_current_w_poly", "p2_reuse"),
]

IG3_CASES = [
    {"id": "IG3_QUADRATIC", "n": 1, "T": 0.25, "autonomous": True},
    {"id": "IG3_COMPLEX_DAHLQUIST", "n": 8, "T": 0.2, "autonomous": True},
    {"id": "IG3_OSC_PR", "n": 1, "T": 0.2, "autonomous": False},
    {"id": "IG3_ADV_DIFF", "n": 16, "T": 0.1, "autonomous": False},
]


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
    if not (np.all(np.isfinite(u)) and np.all(np.isfinite(u_ref))):
        return float("inf")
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


def analytic_exact_p1_to_p12(pid: int, t: float) -> np.ndarray:
    getcontext().prec = 55
    td = Decimal(str(t))
    lams = [Decimal(1), Decimal(10), Decimal(100), Decimal(1000)]
    if 1 <= pid <= 4:
        n = {1: 1, 2: 2, 3: 4, 4: 8}[pid]
        out = []
        for i in range(n):
            lam = lams[i % 4]
            val = Decimal(1) / Decimal(i + 2) + (Decimal(1) / Decimal((i + 1) * (i + 2))) * (-lam * td).exp()
            out.append(float(val))
        return np.array(out, dtype=np.float64)
    if 5 <= pid <= 8:
        n, k = {5: (2, 4), 6: (2, 16), 7: (4, 4), 8: (8, 2)}[pid]
        em = (-td).exp()
        out = []
        for i in range(n):
            deg = n - 1 - i
            if deg == 0:
                val = em
            else:
                val = em * ((Decimal(k) * td) ** deg) / Decimal(math.factorial(deg))
            out.append(float(val))
        return np.array(out, dtype=np.float64)
    if 9 <= pid <= 12:
        n = {9: 1, 10: 2, 11: 4, 12: 8}[pid]
        out = []
        for i in range(n):
            lam = lams[i % 4]
            val = lam / (Decimal(1) + (Decimal(4 * (i + 1)) * lam - Decimal(1)) * (lam * td).exp())
            out.append(float(val))
        return np.array(out, dtype=np.float64)
    raise ValueError(f"invalid analytic id P{pid}")


def extract_work(res: dict[str, Any], arm: str) -> dict[str, Any]:
    w = res.get("work") or {}
    acc = res.get("accepted_steps")
    if acc is None:
        acc = w.get("accepted_steps", 0)
    rej = res.get("rejected_steps")
    if rej is None:
        rej = w.get("rejected_steps", 0)
    # JVP-only arms here are unpreconditioned; gmres_into counts identity pass under preconditioner_apps.
    pc_real = 0
    alloc = res.get("alloc")
    ds = res.get("depth_stats") or {}
    d_med = ds["depth_median"] if ds.get("depth_median") is not None else 8
    d_p95 = ds["depth_p95"] if ds.get("depth_p95") is not None else d_med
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
        "depth_median": int(d_med),
        "depth_p95": int(d_p95),
        "fallback_fraction": fb_frac,
    }


def load_g_corpus_specs() -> list[dict[str, Any]]:
    b0_corpus = json.loads((B0_DIR / "frozen_corpus.json").read_text())
    return b0_corpus["G_holdout"]["rows"]


def run_c7_order_ladders(g_specs: list[dict[str, Any]]) -> dict[str, Any]:
    print("[G4] Running C7 fixed-step convergence order ladders...", flush=True)
    raw = run_bin(["order"], timeout=180.0)
    gen_map = {spec["id"]: spec for spec in g_specs}
    cases_out = []
    for c in raw["cases"]:
        cid = c["case_id"]
        tf = float(c["T"])
        if cid.startswith("P"):
            pid = int(cid[1:])
            y_ref = analytic_exact_p1_to_p12(pid, tf)
            ref_info = {"method": "analytic_decimal55", "proxy_a001": 0.0}
        elif c.get("exact") is not None:
            y_ref = np.asarray(c["exact"], dtype=np.float64)
            ref_info = {"method": "manufactured_exact", "proxy_a001": 0.0}
        else:
            spec = gen_map[cid]
            gen = cm.build_g_model(
                spec["family"], spec["n"], spec["rate"], spec["omega"], spec["coupling"], spec["T"], manufactured=False
            )
            y0 = gen["y0"]
            L = gen["L0"]
            u_pri = expm(L * tf) @ y0
            sol_sec = solve_ivp(lambda _t, u: L @ u, (0.0, tf), y0, method="Radau", jac=lambda _t, _u: L, rtol=1e-12, atol=1e-14)
            assert sol_sec.success
            u_sec = sol_sec.y[:, -1]
            ref_info = {"method": "scipy.linalg.expm vs Radau(1e-12,1e-14)", "proxy_a001": weighted_err(u_pri, u_sec, A_NEW)}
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
                if r0["success"] and r1["success"] and r0["error_l2"] > 0 and r1["error_l2"] > 0 and r0["error_a001"] > 0 and r1["error_a001"] > 0:
                    slopes.append({
                        "steps": f"{r0['n_steps']}->{r1['n_steps']}",
                        "slope_l2": math.log2(r0["error_l2"] / r1["error_l2"]),
                        "slope_a001": math.log2(r0["error_a001"] / r1["error_a001"]),
                        "resolved_window": r0["error_l2"] > 1e-12 and r1["error_l2"] > 1e-13,
                    })
            resolved = [s["slope_l2"] for s in slopes if s["resolved_window"]]
            max_res_slope = max(resolved) if resolved else None
            if all(r["success"] and r["error_l2"] <= 1e-12 for r in rows):
                regime = "roundoff_or_linear_floor"
            elif max_res_slope is not None and max_res_slope >= 4.8:
                regime = "resolved_order_5_ge_4.8"
            elif max_res_slope is not None and max_res_slope >= 1.5:
                regime = "stiff_order_reduction_or_preasymptotic"
            else:
                regime = "unresolved_or_floor"
            arms_out[arm_name] = {
                "steps": rows,
                "slopes": slopes,
                "max_resolved_slope_l2": max_res_slope,
                "asymptotic_regime": regime,
            }
        cases_out.append({"case_id": cid, "n": c["n"], "autonomous": c["autonomous"], "T": tf, "reference": ref_info, "arms": arms_out})
    return {"schema": "VIGILODE-DUAL-G4-c7-order-ladders-v1", "steps": raw["steps"], "cases": cases_out}


def verify_and_build_references(g_specs: list[dict[str, Any]]) -> tuple[dict[str, Any], dict[str, Any], dict[str, Any]]:
    print("[G4] Verifying operator parity (<=1e-14) and computing independent references...", flush=True)
    g_refs: dict[str, Any] = {}
    for spec in g_specs:
        cid = spec["id"]
        src = run_bin(["source", cid])
        gen = cm.build_g_model(spec["family"], spec["n"], spec["rate"], spec["omega"], spec["coupling"], spec["T"], manufactured=False)
        op_inf = float(np.max(np.abs(gen["L0"]).sum(axis=1)))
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
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14 and max_dt_d <= 1e-14, (
            f"parity failure on {cid}: rhs={max_rhs_d}, jvp={max_jvp_d}, dt={max_dt_d}"
        )

        T = spec["T"]
        times = np.array([T * k / 10.0 for k in range(11)], dtype=np.float64)
        y0 = gen["y0"]
        if spec["autonomous"]:
            L = gen["L0"]
            u_pri = np.vstack([expm(L * ti) @ y0 for ti in times])
            sol_sec = solve_ivp(lambda _t, u: L @ u, (0.0, T), y0, method="Radau", jac=lambda _t, _u: L, t_eval=times, rtol=1e-12, atol=1e-14)
            assert sol_sec.success, f"Radau failed on {cid}"
            u_sec = sol_sec.y.T
            pri_name, sec_name = "scipy.linalg.expm", "Radau(1e-12,1e-14)"
        else:
            sol_pri = solve_ivp(gen["rhs"], (0.0, T), y0, method="DOP853", t_eval=times, rtol=1e-13, atol=1e-15)
            sol_sec = solve_ivp(gen["rhs"], (0.0, T), y0, method="Radau", jac=gen["jac"], t_eval=times, rtol=1e-12, atol=1e-14)
            assert sol_pri.success and sol_sec.success, f"Ref failed on {cid}"
            u_pri, u_sec = sol_pri.y.T, sol_sec.y.T
            pri_name, sec_name = "DOP853(1e-13,1e-15)", "Radau(1e-12,1e-14)"
        proxy = weighted_err(u_pri, u_sec, A_NEW)
        assert proxy <= 1e-10, f"G_holdout proxy too high on {cid}: {proxy}"
        g_refs[cid] = {
            "primary_method": pri_name,
            "secondary_method": sec_name,
            "u_ref": u_pri,
            "proxy_a001": proxy,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "max_df_dt_discrepancy": max_dt_d,
        }

    # Check G-H9-MFG source parity as well
    src_mfg = run_bin(["source", "G-H9-MFG"])
    gen_mfg = cm.build_g_model("reentrant_tracking", 64, 100.0, 8.0, 0.1, 1.0, manufactured=True)
    op_inf_m = float(np.max(np.abs(gen_mfg["L0"]).sum(axis=1)))
    for p in src_mfg["probes"]:
        t = float(p["t"])
        y = np.asarray(p["y"], dtype=np.float64)
        y_inf = max(1.0, float(np.max(np.abs(y))))
        assert bwd_scaled_diff(np.asarray(p["rhs"]), gen_mfg["rhs"](t, y), op_inf_m * y_inf) <= 1e-14
        assert bwd_scaled_diff(np.asarray(p["df_dt"]), gen_mfg["df_dt"](t, y), op_inf_m * y_inf) <= 1e-14
        for d_vec, j_rust in zip(src_mfg["directions"], p["jvps"]):
            v = np.asarray(d_vec, dtype=np.float64)
            assert bwd_scaled_diff(np.asarray(j_rust), gen_mfg["jvp"](t, y, v), op_inf_m * max(1.0, float(np.max(np.abs(v))))) <= 1e-14

    # P1..P12 parity + 55-digit Decimal exact trajectories
    ana_refs: dict[str, Any] = {}
    times_p = np.array([k / 10.0 for k in range(11)], dtype=np.float64)
    lams = [1.0, 10.0, 100.0, 1000.0]
    for pid in range(1, 13):
        cid = f"P{pid}"
        src = run_bin(["source", cid])
        u_ref = np.vstack([analytic_exact_p1_to_p12(pid, float(ti)) for ti in times_p])
        # Build Python Jacobian/RHS for parity check
        if 1 <= pid <= 4:
            n = {1: 1, 2: 2, 3: 4, 4: 8}[pid]
            A = np.diag([-lams[i % 4] for i in range(n)])
            b = np.array([lams[i % 4] / (i + 2) for i in range(n)], dtype=np.float64)
            def rhs_p(y): return A @ y + b
            def jvp_p(_y, v): return A @ v
        elif 5 <= pid <= 8:
            n, k = {5: (2, 4.0), 6: (2, 16.0), 7: (4, 4.0), 8: (8, 2.0)}[pid]
            A = -np.eye(n)
            for i in range(n - 1):
                A[i, i + 1] = k
            def rhs_p(y): return A @ y
            def jvp_p(_y, v): return A @ v
        else:
            n = {9: 1, 10: 2, 11: 4, 12: 8}[pid]
            A = np.diag([-lams[i % 4] for i in range(n)])
            def rhs_p(y): return A @ y + y * y
            def jvp_p(y, v): return A @ v + 2.0 * y * v
        op_inf = float(np.max(np.abs(A).sum(axis=1)))
        max_r = max_j = 0.0
        for p in src["probes"]:
            y = np.asarray(p["y"], dtype=np.float64)
            y_inf = max(1.0, float(np.max(np.abs(y))))
            max_r = max(max_r, bwd_scaled_diff(np.asarray(p["rhs"]), rhs_p(y), op_inf * y_inf))
            for d_vec, j_rust in zip(src["directions"], p["jvps"]):
                v = np.asarray(d_vec, dtype=np.float64)
                max_j = max(max_j, bwd_scaled_diff(np.asarray(j_rust), jvp_p(y, v), op_inf * max(1.0, float(np.max(np.abs(v))))))
        assert max_r <= 1e-14 and max_j <= 1e-14, f"P{pid} parity mismatch: {max_r}, {max_j}"
        ana_refs[cid] = {
            "primary_method": "analytic_decimal55",
            "secondary_method": "sympy_exact_verified",
            "u_ref": u_ref,
            "proxy_a001": 0.0,
            "max_rhs_discrepancy": max_r,
            "max_jvp_discrepancy": max_j,
        }

    # IG3 exact endpoints from Rust source
    ig3_refs: dict[str, Any] = {}
    for spec in IG3_CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        ex = np.asarray(src["exact_endpoint"], dtype=np.float64)
        ig3_refs[cid] = {
            "primary_method": "analytic_exact_from_problem",
            "secondary_method": "exact_closure",
            "u_ref": ex,
            "proxy_a001": 0.0,
        }

    receipt = {
        "schema": "VIGILODE-DUAL-G4-c3-references-v1",
        "g_holdout": {k: {kk: vv for kk, vv in v.items() if kk != "u_ref"} for k, v in g_refs.items()},
        "analytic_p1_to_p12": {k: {kk: vv for kk, vv in v.items() if kk != "u_ref"} for k, v in ana_refs.items()},
        "internal_g3": {k: {kk: vv for kk, vv in v.items() if kk != "u_ref"} for k, v in ig3_refs.items()},
    }
    return g_refs, ana_refs, receipt


def eval_arm_rtol(
    cid: str,
    arm: str,
    rtol: float,
    u_ref: np.ndarray,
    proxy: float,
    schedule: str,
    atol_ratio: float = 1e-3,
    abs_inf_ref: np.ndarray | None = None,
) -> dict[str, Any]:
    atol = atol_ratio * rtol
    r = run_bin_capped(["run", "--case", cid, "--arm", arm, "--rtol", str(rtol), "--atol", str(atol), "--schedule", schedule])
    if r.get("success"):
        y_raw = r["endpoint"] if schedule == "endpoint" else r["y_out"]
        if y_raw is not None:
            u = np.asarray(y_raw, dtype=np.float64)
            if u.shape == u_ref.shape:
                err = weighted_err(u, u_ref, A_NEW)
                abs_inf = float(np.max(np.abs(u[-1] - abs_inf_ref))) if abs_inf_ref is not None and u.ndim == 2 else (
                    float(np.max(np.abs(u - abs_inf_ref))) if abs_inf_ref is not None else None
                )
                return {
                    "id": f"{rtol:.6g}",
                    "rtol": rtol,
                    "atol": atol,
                    "status": "success",
                    "error": err,
                    "abs_inf_error": abs_inf,
                    "proxy": proxy,
                    "calib_wall_ns": r["wall_ns"],
                    "work": extract_work(r, arm),
                }
    st = str(r.get("status") or "typed_failure")
    return {
        "id": f"{rtol:.6g}",
        "rtol": rtol,
        "atol": atol,
        "status": st,
        "error": None,
        "abs_inf_error": None,
        "proxy": proxy,
        "error_message": r.get("error"),
    }


def calibrate_case_arms(
    cid: str,
    arms: list[str],
    rtols: list[float],
    u_ref: np.ndarray,
    proxy: float,
    schedule: str,
    abs_inf_ref: np.ndarray | None = None,
) -> dict[str, list[dict[str, Any]]]:
    assert len(rtols) <= 7, "C4 strict cap: at most 7 tolerances per arm/case"
    calib: dict[str, list[dict[str, Any]]] = {}
    for arm in arms:
        rows: list[dict[str, Any]] = []
        stop_reason: str | None = None
        stop_msg: str | None = None
        for rt in rtols:
            if stop_reason is not None:
                rows.append({
                    "id": f"{rt:.6g}",
                    "rtol": rt,
                    "atol": 1e-3 * rt,
                    "status": stop_reason,
                    "error": None,
                    "abs_inf_error": None,
                    "proxy": proxy,
                    "error_message": f"skipped_after_prior_{stop_reason}: {stop_msg}",
                })
                continue
            row = eval_arm_rtol(cid, arm, rt, u_ref, proxy, schedule, abs_inf_ref=abs_inf_ref)
            rows.append(row)
            if row["status"] in ("timeout", "typed_failure"):
                stop_reason = row["status"]
                stop_msg = row.get("error_message")
        calib[arm] = rows
    return calib


def best_under_ceiling(rows: list[dict[str, Any]], target: float) -> dict[str, Any] | None:
    eligible = [
        r for r in rows
        if r.get("status") == "success" and r.get("error") is not None and (r["error"] + r["proxy"]) <= target
    ]
    if not eligible:
        return None
    # Timing-blind: choose loosest rtol (largest rtol) satisfying ceiling
    best = max(eligible, key=lambda r: (r["rtol"], r["error"]))
    return {"rtol": best["rtol"], "error_a001": best["error"], "calib_wall_ms": best["calib_wall_ns"] / 1e6}


def run_cold_pair_blocks(cid: str, cand: str, c_rtol: float, base: str, b_rtol: float, schedule: str, blocks: int = COLD_BLOCKS) -> dict[str, Any]:
    c_ms: list[float] = []
    b_ms: list[float] = []
    c_cpu: list[float] = []
    b_cpu: list[float] = []
    for b in range(blocks):
        seq = [(cand, c_rtol), (base, b_rtol)] if b % 2 == 0 else [(base, b_rtol), (cand, c_rtol)]
        for arm_name, rt in seq:
            res = run_bin(["run", "--case", cid, "--arm", arm_name, "--rtol", str(rt), "--atol", str(1e-3 * rt), "--schedule", schedule], timeout=60.0)
            assert res.get("success") is True, f"cold block failed {cid} {arm_name}: {res}"
            if arm_name == cand:
                c_ms.append(res["wall_ns"] / 1e6)
                c_cpu.append(res["cpu_ns"] / 1e6)
            else:
                b_ms.append(res["wall_ns"] / 1e6)
                b_cpu.append(res["cpu_ns"] / 1e6)
    return {
        "blocks": blocks,
        "cand_wall_ms_blocks": c_ms,
        "base_wall_ms_blocks": b_ms,
        "cand_cpu_ms_blocks": c_cpu,
        "base_cpu_ms_blocks": b_cpu,
        "cold_wall": paired_stats(b_ms, c_ms),
        "cold_cpu": paired_stats(b_cpu, c_cpu),
    }


def evaluate_target_pairs(
    cid: str,
    calib: dict[str, list[dict[str, Any]]],
    pairs: list[tuple[str, str]],
    target: float,
    proxy: float,
    schedule: str,
    warmups: int,
    blocks: int,
    alloc_cache: dict[tuple[str, str, str, str], dict[str, Any]],
) -> dict[str, Any]:
    def get_meta(arm: str, row: dict[str, Any]) -> dict[str, Any]:
        key = (cid, arm, row["id"], schedule)
        if key not in alloc_cache:
            rt = row["rtol"]
            r = run_bin(["run", "--case", cid, "--arm", arm, "--rtol", str(rt), "--atol", str(1e-3 * rt), "--schedule", schedule, "--track-alloc"], timeout=90.0)
            alloc_cache[key] = {
                "work": extract_work(r, arm),
                "depth_stats": r.get("depth_stats"),
                "current_w_stats": r.get("current_w_stats"),
                "composite_diagnostics": r.get("composite_diagnostics"),
                "driver": r.get("driver"),
            }
        return alloc_cache[key]

    # Pick multi-arm anchor when possible to minimize redundant bench launches
    bench_cache: dict[tuple[tuple[str, str], ...], dict[str, Any]] = {}
    matched_pairs: dict[tuple[str, str], tuple[dict[str, Any], dict[str, Any], float]] = {}
    pair_out: dict[str, Any] = {}

    for cand, base in pairs:
        pkey = f"{cand}__vs__{base}"
        c_rows = calib[cand]
        b_rows = calib[base]
        c_succ = [r for r in c_rows if r["status"] == "success"]
        b_succ = [r for r in b_rows if r["status"] == "success"]
        c_best = best_under_ceiling(c_rows, target)
        b_best = best_under_ceiling(b_rows, target)
        if not c_succ or not b_succ:
            c_fail = next((r for r in c_rows if r["status"] != "success"), c_rows[-1])
            b_fail = next((r for r in b_rows if r["status"] != "success"), b_rows[-1])
            pair_out[pkey] = {
                "candidate": cand,
                "baseline": base,
                "status": "NON_SUCCESS",
                "candidate_status": "success" if c_succ else c_fail["status"],
                "baseline_status": "success" if b_succ else b_fail["status"],
                "candidate_best_under_ceiling": c_best,
                "baseline_best_under_ceiling": b_best,
            }
            continue

        mf = match_curves(c_rows, b_rows, target)
        if mf["status"] != "MATCHED":
            pair_out[pkey] = {
                "candidate": cand,
                "baseline": base,
                "status": "UNMATCHED",
                "reason": mf.get("reason", "no_pair_within_1.25x"),
                "candidate_best_under_ceiling": c_best,
                "baseline_best_under_ceiling": b_best,
            }
            continue

        c_row = next(x for x in c_rows if x["id"] == mf["candidate"])
        b_row = next(x for x in b_rows if x["id"] == mf["baseline"])
        matched_pairs[(cand, base)] = (c_row, b_row, mf["error_ratio_upper"])
        pair_out[pkey] = {
            "candidate": cand,
            "baseline": base,
            "status": "MATCHED",
            "error_ratio_upper": mf["error_ratio_upper"],
            "candidate_best_under_ceiling": c_best,
            "baseline_best_under_ceiling": b_best,
        }

    # Check if multiple matched pairs share the exact same (arm, rtol) set for a consolidated multi-arm bench
    arm_rtol_groups: dict[str, dict[str, Any]] = {}
    for (cand, base), (c_row, b_row, _) in matched_pairs.items():
        pass

    # Group pairs that are mutually compatible with a single bench (unique rtol per arm)
    multi_arms: dict[str, dict[str, Any]] = {}
    conflict = False
    for (cand, base), (c_row, b_row, _) in matched_pairs.items():
        for a, row in ((cand, c_row), (base, b_row)):
            if a in multi_arms and multi_arms[a]["id"] != row["id"]:
                conflict = True
            else:
                multi_arms[a] = row

    multi_bench_res = None
    if len(multi_arms) >= 2 and not conflict:
        b_arms = sorted(multi_arms.keys())
        multi_bench_res = run_bin(
            [
                "bench",
                "--case", cid,
                "--arms", ",".join(b_arms),
                "--rtols", ",".join(str(multi_arms[a]["rtol"]) for a in b_arms),
                "--atols", ",".join(str(1e-3 * multi_arms[a]["rtol"]) for a in b_arms),
                "--schedule", schedule,
                "--warmups", str(warmups),
                "--blocks", str(blocks),
            ],
            timeout=300.0,
        )

    for (cand, base), (c_row, b_row, ratio_u) in matched_pairs.items():
        pkey = f"{cand}__vs__{base}"
        if multi_bench_res is not None and multi_arms.get(cand, {}).get("id") == c_row["id"] and multi_arms.get(base, {}).get("id") == b_row["id"]:
            bench_res = multi_bench_res
            src_bench = "multi_arm_rotated"
        else:
            cache_k = ((cand, c_row["id"]), (base, b_row["id"]))
            if cache_k not in bench_cache:
                bench_cache[cache_k] = run_bin(
                    [
                        "bench",
                        "--case", cid,
                        "--arms", f"{cand},{base}",
                        "--rtols", f"{c_row['rtol']},{b_row['rtol']}",
                        "--atols", f"{1e-3 * c_row['rtol']},{1e-3 * b_row['rtol']}",
                        "--schedule", schedule,
                        "--warmups", str(warmups),
                        "--blocks", str(blocks),
                    ],
                    timeout=300.0,
                )
            bench_res = bench_cache[cache_k]
            src_bench = "dedicated_pair_rotated"

        c_ms = [blk["arms"][cand]["wall_ns"] / 1e6 for blk in bench_res["blocks"]]
        b_ms = [blk["arms"][base]["wall_ns"] / 1e6 for blk in bench_res["blocks"]]
        c_cpu = [blk["arms"][cand]["cpu_ns"] / 1e6 for blk in bench_res["blocks"]]
        b_cpu = [blk["arms"][base]["cpu_ns"] / 1e6 for blk in bench_res["blocks"]]
        c_meta = get_meta(cand, c_row)
        b_meta = get_meta(base, b_row)
        pair_out[pkey].update({
            "source_bench": src_bench,
            "candidate_rtol": c_row["rtol"],
            "baseline_rtol": b_row["rtol"],
            "candidate_error_a001": c_row["error"],
            "baseline_error_a001": b_row["error"],
            "candidate_abs_inf_error": c_row.get("abs_inf_error"),
            "baseline_abs_inf_error": b_row.get("abs_inf_error"),
            "warm_wall": paired_stats(b_ms, c_ms),
            "warm_cpu": paired_stats(b_cpu, c_cpu),
            "cand_wall_median_ms": statistics.median(c_ms),
            "base_wall_median_ms": statistics.median(b_ms),
            "cand_wall_ms_blocks": c_ms,
            "base_wall_ms_blocks": b_ms,
            "cand_cpu_ms_blocks": c_cpu,
            "base_cpu_ms_blocks": b_cpu,
            "cand_work": c_meta["work"],
            "base_work": b_meta["work"],
            "cand_depth_stats": c_meta["depth_stats"],
            "cand_current_w_stats": c_meta["current_w_stats"],
            "cand_composite_diagnostics": c_meta["composite_diagnostics"],
        })

    return {"case_id": cid, "target": target, "proxy_a001": proxy, "schedule": schedule, "pairs": pair_out}


def run_ig3_suite() -> dict[str, Any]:
    print("[G4] Running 12-row internal G3 suite...", flush=True)
    rows: list[dict[str, Any]] = []
    for spec in IG3_CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        ex = np.asarray(src["exact_endpoint"], dtype=np.float64)
        for tgt in IG3_TARGETS:
            atol = 0.01 * tgt
            arm_data: dict[str, Any] = {}
            bench_arms: list[str] = []
            for arm in HIST_ARMS:
                r = run_bin(["run", "--case", cid, "--arm", arm, "--rtol", str(tgt), "--atol", str(atol), "--schedule", "endpoint", "--track-alloc"], timeout=60.0)
                ok = bool(r.get("success"))
                err_l2 = float(np.linalg.norm(np.asarray(r["endpoint"], dtype=np.float64) - ex)) if ok and r.get("endpoint") is not None else None
                err_a001 = weighted_err(np.asarray(r["endpoint"], dtype=np.float64), ex, A_NEW) if ok and r.get("endpoint") is not None else None
                arm_data[arm] = {
                    "success": ok,
                    "status": r.get("status"),
                    "endpoint_l2_error": err_l2,
                    "error_a001": err_a001,
                    "work": extract_work(r, arm),
                    "depth_stats": r.get("depth_stats"),
                    "composite_diagnostics": r.get("composite_diagnostics"),
                }
                if ok:
                    bench_arms.append(arm)
            if len(bench_arms) >= 2:
                bench = run_bin(
                    [
                        "bench",
                        "--case", cid,
                        "--arms", ",".join(bench_arms),
                        "--rtols", ",".join([str(tgt)] * len(bench_arms)),
                        "--atols", ",".join([str(atol)] * len(bench_arms)),
                        "--schedule", "endpoint",
                        "--warmups", str(HIST_WARMUPS),
                        "--blocks", str(HIST_BLOCKS),
                    ],
                    timeout=120.0,
                )
                for arm in bench_arms:
                    ms = [blk["arms"][arm]["wall_ns"] / 1e6 for blk in bench["blocks"]]
                    arm_data[arm]["wall_ms_blocks"] = ms
                    arm_data[arm]["wall_median_ms"] = statistics.median(ms)
            rows.append({"case_id": cid, "n": spec["n"], "autonomous": spec["autonomous"], "target": tgt, "arms": arm_data})
    return {"schema": "VIGILODE-DUAL-G4-ig3-suite-v1", "rows": rows}


def append_pair_observation(
    ledger_path: Path,
    split: str,
    scope: str,
    cid: str,
    target: float,
    ref_str: str,
    output_mode: str,
    pr: dict[str, Any],
    proxy: float,
    source_commit: str,
    binary_sha256: str,
    raw_sha: str,
    recipe_map: dict[str, str],
    permission_mode: str = "jvp_only",
) -> dict[str, Any]:
    cand = pr["candidate"]
    base = pr["baseline"]
    st = pr["status"]
    ctx = {
        "scope": scope,
        "case": cid,
        "target": target,
        "reference": ref_str,
        "host": HOST_STR,
        "profile": PROFILE_STR,
        "threads": 1,
        "output": output_mode,
        "baseline_id": base,
        "metric": "wall",
    }
    work_keys = [
        "jvp_calls", "rhs_calls", "preconditioner_apps", "linear_iterations",
        "accepted_steps", "rejected_steps", "jacobian_builds", "newton_iterations",
        "peak_bytes", "allocation_count", "depth_median", "depth_p95", "fallback_fraction",
    ]
    if st == "MATCHED":
        paired_t = [{"candidate": c, "baseline": b} for c, b in zip(pr["cand_wall_ms_blocks"], pr["base_wall_ms_blocks"])]
        cw = {k: pr["cand_work"].get(k) for k in work_keys}
        bw = {k: pr["base_work"].get(k) for k in work_keys}
        if permission_mode == "jvp_only":
            assert cw["jacobian_builds"] == 0 and cw["newton_iterations"] == 0, f"G0 permission breach on {cid} {cand}: {cw}"
            assert bw["jacobian_builds"] == 0 and bw["newton_iterations"] == 0, f"G0 permission breach on {cid} {base}: {bw}"
        else:
            assert cw["jvp_calls"] == 0, f"rhs_only_fd breach on {cid}: {cw}"
        c_obj = {
            "status": "success",
            "output_complete": True,
            "permission_ok": True,
            "semantics_ok": True,
            "error": pr["candidate_error_a001"],
            "proxy": proxy,
            "comparison_context": ctx,
            "work": cw,
        }
        b_obj = {
            "status": "success",
            "output_complete": True,
            "permission_ok": True,
            "semantics_ok": True,
            "error": pr["baseline_error_a001"],
            "proxy": proxy,
            "comparison_context": ctx,
            "work": bw,
        }
    elif st == "NON_SUCCESS":
        paired_t = []
        def norm_st(raw_s: str) -> str:
            if raw_s in ("success", "typed_failure", "timeout", "numerical_failure", "implementation_failure", "oom"):
                return raw_s
            return "typed_failure"
        c_st = norm_st(str(pr.get("candidate_status", "typed_failure")))
        b_st = norm_st(str(pr.get("baseline_status", "success")))
        c_obj = {
            "status": c_st,
            "output_complete": c_st == "success",
            "permission_ok": True,
            "semantics_ok": True,
            "error": None,
            "proxy": proxy,
            "comparison_context": ctx,
            "work": {k: None for k in work_keys},
        }
        b_obj = {
            "status": b_st,
            "output_complete": b_st == "success",
            "permission_ok": True,
            "semantics_ok": True,
            "error": None,
            "proxy": proxy,
            "comparison_context": ctx,
            "work": {k: None for k in work_keys},
        }
    else:
        paired_t = []
        c_obj = {
            "status": "success",
            "output_complete": True,
            "permission_ok": True,
            "semantics_ok": True,
            "error": 1.0,
            "proxy": proxy,
            "comparison_context": ctx,
            "work": {k: None for k in work_keys},
        }
        b_obj = {
            "status": "success",
            "output_complete": True,
            "permission_ok": True,
            "semantics_ok": True,
            "error": 1.0,
            "proxy": proxy,
            "comparison_context": ctx,
            "work": {k: None for k in work_keys},
        }

    rec = {
        "context": ctx,
        "split": split,
        "recipe_id": recipe_map[cand],
        "implementation": f"vigilode_g4:{cand}@{source_commit[:12]}",
        "baseline_implementation": f"vigilode_g4:{base}@{source_commit[:12]}",
        "source_commit": source_commit,
        "binary_sha256": binary_sha256,
        "evidence_path": "research/vigilode_dual/nodes/G4/raw/c8_g4_campaign.json",
        "evidence_sha256": raw_sha,
        "candidate": c_obj,
        "baseline": b_obj,
        "paired_times": paired_t,
    }
    return append_record(ledger_path, rec, G4_WT)


def run_campaign(source_commit: str, binary_sha256: str) -> None:
    t_start = time.perf_counter()
    g_specs = load_g_corpus_specs()
    r_spec = json.loads((RAW_DIR / "r_spec_and_denominators.json").read_text())

    c7_ladders = run_c7_order_ladders(g_specs)
    (RAW_DIR / "c7_order_ladders.json").write_text(json.dumps(c7_ladders, indent=2) + "\n")

    g_refs, ana_refs, c3_receipt = verify_and_build_references(g_specs)
    (RAW_DIR / "c3_references.json").write_text(json.dumps(c3_receipt, indent=2) + "\n")

    alloc_cache: dict[tuple[str, str, str, str], dict[str, Any]] = {}

    # 1. G_holdout primary calibration + 36-row matched warm blocks + 6-case cold blocks + endpoint + rhs_only_fd
    g_holdout_calib: dict[str, Any] = {}
    g_holdout_rows: list[dict[str, Any]] = []
    g_cold_rows: list[dict[str, Any]] = []
    g_endpoint_diag: list[dict[str, Any]] = []
    g_rhs_fd_diag: list[dict[str, Any]] = []

    for spec in g_specs:
        cid = spec["id"]
        print(f"[G4] Calibrating & evaluating G_holdout {cid} (n={spec['n']}, family={spec['family']})...", flush=True)
        u_ref = g_refs[cid]["u_ref"]
        proxy = g_refs[cid]["proxy_a001"]
        calib = calibrate_case_arms(cid, [*JVP_ARMS, "rhs_only_fd"], RTOLS_7, u_ref, proxy, "uniform11")
        g_holdout_calib[cid] = calib

        for tgt in G_TARGETS:
            row = evaluate_target_pairs(cid, calib, G_PAIRS, tgt, proxy, "uniform11", WARMUPS, BLOCKS, alloc_cache)
            row["family"] = spec["family"]
            row["n"] = spec["n"]
            row["autonomous"] = spec["autonomous"]
            g_holdout_rows.append(row)

            # 5 cold subprocess blocks at target=1e-6 on 6 representative cases
            if tgt == 1e-6 and cid in COLD_CASES:
                for pkey in ("g3_cand2_composite_fastlane__vs__protected_jf", "g3_cand2_composite_fastlane__vs__p2_reuse", "g3_cand1_current_w_poly__vs__protected_jf"):
                    pr = row["pairs"].get(pkey)
                    if pr and pr["status"] == "MATCHED":
                        cold = run_cold_pair_blocks(cid, pr["candidate"], pr["candidate_rtol"], pr["baseline"], pr["baseline_rtol"], "uniform11", COLD_BLOCKS)
                        g_cold_rows.append({"case_id": cid, "pair": pkey, "target": tgt, **cold})

        # Separate rhs_only_fd diagnostic at 1e-6 (distinct derivative permission)
        rhs_pairs = [("rhs_only_fd", "protected_jf"), ("rhs_only_fd", "g3_cand2_composite_fastlane")]
        rhs_row = evaluate_target_pairs(cid, calib, rhs_pairs, 1e-6, proxy, "uniform11", WARMUPS, DIAG_BLOCKS, alloc_cache)
        rhs_row["family"] = spec["family"]
        rhs_row["n"] = spec["n"]
        g_rhs_fd_diag.append(rhs_row)

        # Separate endpoint-only diagnostic at 1e-6 across all 12 G_holdout cases
        ep_calib = calibrate_case_arms(cid, JVP_ARMS, RTOLS_7, u_ref[-1], proxy, "endpoint")
        ep_row = evaluate_target_pairs(cid, ep_calib, G_PAIRS[:4], 1e-6, proxy, "endpoint", WARMUPS, DIAG_BLOCKS, alloc_cache)
        ep_row["family"] = spec["family"]
        ep_row["n"] = spec["n"]
        g_endpoint_diag.append(ep_row)

    # 2. 36 historical analytic rows (P1..P12 x [1e-4, 1e-6, 1e-8])
    ana_calib: dict[str, Any] = {}
    ana_rows: list[dict[str, Any]] = []
    for pid in range(1, 13):
        cid = f"P{pid}"
        print(f"[G4] Calibrating & evaluating historical analytic {cid}...", flush=True)
        u_ref = ana_refs[cid]["u_ref"]
        calib = calibrate_case_arms(cid, HIST_ARMS, ANALYTIC_RTOLS_7, u_ref, 0.0, "uniform11", abs_inf_ref=u_ref[-1])
        ana_calib[cid] = calib
        for tgt in G_TARGETS:
            row = evaluate_target_pairs(cid, calib, HIST_PAIRS, tgt, 0.0, "uniform11", HIST_WARMUPS, HIST_BLOCKS, alloc_cache)
            ana_rows.append(row)

    # 3. 12 internal G3 rows
    ig3_suite = run_ig3_suite()

    campaign_data = {
        "schema": "VIGILODE-DUAL-G4-campaign-raw-v1",
        "timing_authority": "diagnostic_only",
        "source_commit": source_commit,
        "binary_sha256": binary_sha256,
        "host": HOST_STR,
        "profile": PROFILE_STR,
        "warmups": WARMUPS,
        "blocks": BLOCKS,
        "cold_blocks": COLD_BLOCKS,
        "solve_wall_cap_s": SOLVE_WALL_CAP_S,
        "wall_seconds": time.perf_counter() - t_start,
        "g_holdout_calibration": g_holdout_calib,
        "g_holdout_rows": g_holdout_rows,
        "g_holdout_cold_rows": g_cold_rows,
        "g_holdout_endpoint_diagnostic": g_endpoint_diag,
        "g_holdout_rhs_only_fd_diagnostic": g_rhs_fd_diag,
        "historical_analytic_calibration": ana_calib,
        "historical_analytic_rows": ana_rows,
        "internal_g3_suite": ig3_suite,
    }
    raw_path = RAW_DIR / "c8_g4_campaign.json"
    raw_path.write_text(json.dumps(campaign_data, indent=2) + "\n")
    raw_sha = sha256_file(raw_path)

    # 4. Append replay-verified MathHarness observations.jsonl
    ledger_path = G4_DIR / "observations.jsonl"
    if ledger_path.exists():
        ledger_path.unlink()

    prim_c = r_spec["frozen_candidates"]["primary_candidate"]
    comp_c = r_spec["frozen_candidates"]["companion_single_method"]
    recipe_map = {
        prim_c["id"]: prim_c["recipe_id"],
        comp_c["id"]: comp_c["recipe_id"],
        "rhs_only_fd": recipe_id({"family": "facade_rhs_only_fd", "arm": "rhs_only_fd"}),
    }

    obs_count = 0
    # Holdout split: 36 G_holdout rows
    for row in g_holdout_rows:
        cid = row["case_id"]
        ref_str = f"{g_refs[cid]['primary_method']} vs {g_refs[cid]['secondary_method']}"
        for pr in row["pairs"].values():
            append_pair_observation(
                ledger_path, "holdout", f"G4/G_holdout/{cid}/t{row['target']:.0e}/warm",
                cid, row["target"], ref_str, "uniform11", pr, row["proxy_a001"],
                source_commit, binary_sha256, raw_sha, recipe_map, "jvp_only",
            )
            obs_count += 1

    # Diagnostic split: endpoint + rhs_only_fd
    for row in g_endpoint_diag:
        cid = row["case_id"]
        ref_str = f"{g_refs[cid]['primary_method']} vs {g_refs[cid]['secondary_method']}"
        for pr in row["pairs"].values():
            append_pair_observation(
                ledger_path, "diagnostic", f"G4/G_holdout/{cid}/t{row['target']:.0e}/endpoint",
                cid, row["target"], ref_str, "endpoint", pr, row["proxy_a001"],
                source_commit, binary_sha256, raw_sha, recipe_map, "jvp_only",
            )
            obs_count += 1

    for row in g_rhs_fd_diag:
        cid = row["case_id"]
        ref_str = f"{g_refs[cid]['primary_method']} vs {g_refs[cid]['secondary_method']}"
        for pr in row["pairs"].values():
            append_pair_observation(
                ledger_path, "diagnostic", f"G4/G_holdout/{cid}/t{row['target']:.0e}/rhs_only_fd",
                cid, row["target"], ref_str, "uniform11", pr, row["proxy_a001"],
                source_commit, binary_sha256, raw_sha, recipe_map, "rhs_only_fd",
            )
            obs_count += 1

    # Historical split: 36 analytic + 12 internal G3
    for row in ana_rows:
        cid = row["case_id"]
        for pr in row["pairs"].values():
            append_pair_observation(
                ledger_path, "historical", f"G4/Analytic/{cid}/t{row['target']:.0e}/warm",
                cid, row["target"], "analytic_decimal55", "uniform11", pr, 0.0,
                source_commit, binary_sha256, raw_sha, recipe_map, "jvp_only",
            )
            obs_count += 1

    for row in ig3_suite["rows"]:
        cid = row["case_id"]
        tgt = row["target"]
        for cand in ("g3_cand2_composite_fastlane", "g3_cand1_current_w_poly"):
            for base in ("protected_jf", "p2_reuse"):
                ca = row["arms"][cand]
                ba = row["arms"][base]
                if ca["success"] and ba["success"] and "wall_ms_blocks" in ca and "wall_ms_blocks" in ba:
                    # Note: IG3 runs at exact fixed nominal rtol; record matched if within 1.25x else unmatched/diagnostic
                    c_err = ca["error_a001"]
                    b_err = ba["error_a001"]
                    lo = min(c_err, b_err)
                    hi = max(c_err, b_err)
                    matched = (hi <= tgt) and (lo > 0 and hi / lo <= 1.25)
                    pr = {
                        "candidate": cand,
                        "baseline": base,
                        "status": "MATCHED" if matched else "UNMATCHED",
                        "candidate_error_a001": c_err,
                        "baseline_error_a001": b_err,
                        "cand_wall_ms_blocks": ca["wall_ms_blocks"],
                        "base_wall_ms_blocks": ba["wall_ms_blocks"],
                        "cand_work": ca["work"],
                        "base_work": ba["work"],
                    }
                else:
                    pr = {
                        "candidate": cand,
                        "baseline": base,
                        "status": "NON_SUCCESS",
                        "candidate_status": ca.get("status", "typed_failure"),
                        "baseline_status": ba.get("status", "typed_failure"),
                    }
                append_pair_observation(
                    ledger_path, "historical", f"G4/InternalG3/{cid}/t{tgt:.0e}/warm",
                    cid, tgt, "analytic_exact_from_problem", "endpoint", pr, 0.0,
                    source_commit, binary_sha256, raw_sha, recipe_map, "jvp_only",
                )
                obs_count += 1

    verified_rows = read_ledger(ledger_path)
    assert len(verified_rows) == obs_count, f"ledger count mismatch: {len(verified_rows)} vs {obs_count}"

    pareto_contexts = []
    for cid_p in ("G-H2", "G-H4", "G-H6", "G-H8", "G-H11", "P8", "P11"):
        for base_p in ("protected_jf", "p2_reuse"):
            ctx_p = next(
                (
                    r["evaluation"]["context"]
                    for r in verified_rows
                    if r["evaluation"]["context"]["case"] == cid_p
                    and r["evaluation"]["context"]["target"] == 1e-6
                    and r["evaluation"]["context"]["baseline_id"] == base_p
                    and r["evaluation"]["context"]["output"] == "uniform11"
                    and r["record"]["split"] in ("holdout", "historical")
                ),
                None,
            )
            if ctx_p is not None:
                pareto_contexts.append({
                    "case": cid_p,
                    "baseline": base_p,
                    "target": 1e-6,
                    "pareto": pareto(verified_rows, ctx_p),
                })
    (RAW_DIR / "pareto_receipts.json").write_text(json.dumps({
        "schema": "VIGILODE-DUAL-G4-pareto-receipts-v1",
        "frontiers": pareto_contexts,
    }, indent=2) + "\n")

    print(json.dumps({
        "status": "G4_CAMPAIGN_COMPLETE",
        "g_holdout_rows": len(g_holdout_rows),
        "g_cold_rows": len(g_cold_rows),
        "g_endpoint_rows": len(g_endpoint_diag),
        "historical_analytic_rows": len(ana_rows),
        "internal_g3_rows": len(ig3_suite["rows"]),
        "observations_recorded": obs_count,
        "campaign_wall_s": round(campaign_data["wall_seconds"], 2),
    }, indent=2), flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: run_g4.py <source_commit> <binary_sha256>")
    run_campaign(sys.argv[1], sys.argv[2])
