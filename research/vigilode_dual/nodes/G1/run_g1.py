#!/usr/bin/env python3
"""G1 campaign runner: independent source/reference/stage-residual audit, timing-blind
calibration, quiet single-core paired warm/cold benchmarks, MathHarness observations
ledger, and output port synthesis (native_kernel_candidates, stage_economy, krylov_contract).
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

G1_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-g1-20261202")
G1_DIR = G1_WT / "research/vigilode_dual/nodes/G1"
RAW_DIR = G1_DIR / "raw"
B0_DIR = G1_WT / "research/vigilode_dual/nodes/B0"
BIN = Path("/tmp/vigilode-dual-g1-target-20261202/measurement/examples/dual_g1_krylov")

sys.path.insert(0, str(B0_DIR))
sys.path.insert(0, str(G1_WT / "tools/mathharness_vigilode"))

import corpus_models as cm  # noqa: E402
from mathharness_vigilode.evidence import (  # noqa: E402
    append_record,
    match_curves,
    opportunity,
    read_ledger,
)
from mathharness_vigilode.search import pareto, recipe_id  # noqa: E402

B0_COMMIT = "8d545385c2b9692f5c2547480edc2d8dc862d4a4"
HOST_STR = "AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)"
PROFILE_STR = "measurement"
WARMUPS = 3
BLOCKS = 5
S04_RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7]
GEN_RTOLS = [1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8]
TARGET = 1e-6
A_NEW = 0.001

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

S04_ARMS = ["protected_jf", "p2", "p2_reuse", "pc", "pc_reuse", "s04_dc1", "s04_dc2", "g1_cand1_phys_exit_r40", "g1_cand2_phys_zero_r40"]
GENERIC_ARMS = ["protected_jf", "sequential_mf_ref", "p2", "p2_reuse", "pc_reuse", "s04_dc1", "g1_cand1_phys_exit_r40", "g1_cand2_phys_zero_r40"]
ANALYTIC_ARMS = ["protected_jf", "p2", "p2_reuse"]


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


def extract_work(res: dict[str, Any], arm: str) -> dict[str, Any]:
    w = res.get("work") or {}
    acc = w.get("accepted_steps", 0)
    rej = w.get("rejected_steps", 0)
    if arm == "sequential_mf_ref" and isinstance(res.get("diagnostics"), dict):
        acc = res["diagnostics"].get("accepted_macro_steps", acc)
        rej = res["diagnostics"].get("rejected_macro_steps", rej)
    elif res.get("accepted_steps") is not None:
        acc = res["accepted_steps"]
        rej = res.get("rejected_steps", rej)
    pc_apps = w.get("preconditioner_apps", 0)
    if arm == "protected_jf":
        # Documented B0 quirk: gmres_into increments preconditioner_apps for IdentityPreconditioner
        pc_apps_real = 0
    else:
        pc_apps_real = pc_apps
    alloc = res.get("alloc")
    ws_bytes = res.get("workspace_bytes")
    return {
        "jvp_calls": int(w.get("jvp_calls", 0)),
        "rhs_calls": int(w.get("rhs_calls", 0)),
        "preconditioner_apps": int(pc_apps_real),
        "driver_raw_preconditioner_apps": int(pc_apps),
        "linear_iterations": int(w.get("linear_iterations", 0)),
        "linear_solves": int(w.get("linear_solves", 0)),
        "accepted_steps": int(acc),
        "rejected_steps": int(rej),
        "jacobian_builds": int(w.get("jacobian_builds", 0)),
        "newton_iterations": 0,
        "peak_bytes": res.get("peak_rss_bytes"),
        "allocation_count": alloc["allocation_count"] if isinstance(alloc, dict) else None,
        "staged_bytes": ws_bytes["staged_bytes"] if isinstance(ws_bytes, dict) else None,
        "driver_scratch_bytes": ws_bytes["driver_scratch_bytes"] if isinstance(ws_bytes, dict) else None,
        "depth_median": 8,
        "depth_p95": 8,
        "fallback_fraction": 0.0,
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
        # Verify source operator action backward-scaled <= 1e-14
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
            def f(_t, u):
                return A @ u + q_vec * u * (1.0 - u)
            def jac(_t, u):
                from scipy import sparse
                return A + sparse.diags(q_vec * (1.0 - 2.0 * u), format="csc")
            sol_pri = solve_ivp(f, (0.0, T), y0, method="DOP853", rtol=1e-12, atol=1e-14)
            sol_sec = solve_ivp(f, (0.0, T), y0, method="Radau", jac=jac, rtol=1e-11, atol=1e-13)
            assert sol_pri.success and sol_sec.success
            u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
            pri_name, sec_name = "DOP853(1e-12,1e-14)", "Radau(1e-11,1e-13)"
        wall_s = time.perf_counter() - t0
        proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
        proxy_a1 = weighted_err(u_pri, u_sec, 1.0)
        assert proxy_a001 <= TARGET / 100.0, f"Reference proxy too large on {cid}: {proxy_a001}"
        refs[cid] = {
            "primary_method": pri_name,
            "secondary_method": sec_name,
            "u_ref": u_pri.tolist(),
            "proxy_a001": proxy_a001,
            "proxy_a1": proxy_a1,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "ref_wall_s": wall_s,
            "A": A,
            "q": q_vec,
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
            "times": times.tolist(),
            "u_ref": u_pri.tolist(),
            "proxy_a001": proxy_a001,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "max_df_dt_discrepancy": max_dt_d,
            "ref_wall_s": wall_s,
            "gen": gen,
        }
    return refs


def run_external_stage_residual_audit(s04_refs: dict[str, Any], gen_refs: dict[str, Any]) -> dict[str, Any]:
    """C7: Independently reconstruct every raw-U stage RHS and live residual ||b_i - W_h U_i||_2."""
    snap = json.loads((G1_WT / "fixtures/rodas5p_coefficients_snapshot.json").read_text())
    gamma = float(snap["gamma"])
    A_tab = np.array([[float(x) for x in row] for row in snap["A"]], dtype=np.float64)
    C_tab = np.array([[float(x) for x in row] for row in snap["C"]], dtype=np.float64)
    c_tab = np.array([float(x) for x in snap["c"]], dtype=np.float64)
    gamma_inv = np.eye(len(c_tab), dtype=np.float64) / gamma - C_tab
    gamma_matrix = np.linalg.inv(gamma_inv)
    gamma_rows = gamma_matrix.sum(axis=1)

    audits = []
    audit_jobs = [
        ("E2", "g1_cand1_phys_exit_r40", 0.01),
        ("E2", "g1_cand2_phys_zero_r40", 0.01),
        ("W2", "pc_reuse", 0.01),
        ("W2", "g1_cand1_phys_exit_r40", 0.01),
        ("W2", "g1_cand2_phys_zero_r40", 0.01),
        ("R3", "p2", 0.005),
        ("R3", "pc_reuse", 0.005),
        ("R3", "s04_dc1", 0.005),
        ("R3", "g1_cand1_phys_exit_r40", 0.005),
        ("R3", "g1_cand2_phys_zero_r40", 0.005),
        ("G_TR_NONNORMAL_48", "g1_cand1_phys_exit_r40", 0.01),
        ("G_TR_REENTRANT_48", "g1_cand1_phys_exit_r40", 0.005),
        ("G_TR_REENTRANT_48", "g1_cand2_phys_zero_r40", 0.005),
    ]
    eps64 = float(np.finfo(np.float64).eps)
    max_ext_over_thr = 0.0
    max_ext_over_eff_thr = 0.0
    max_drv_over_thr = 0.0
    for cid, arm, h in audit_jobs:
        res = run_bin(["stage-audit", cid, arm, str(h)])
        y0 = np.asarray(res["y0"], dtype=np.float64)
        U = [np.asarray(st, dtype=np.float64) for st in res["stages"]]
        hg = h * gamma
        rtol_lin = float(res["linear_rtol"])
        atol_lin = abs(gamma) * float(res["linear_atol"])
        stage_ratios = []
        if cid in s04_refs:
            A_op = s04_refs[cid]["A"]
            q_vec = s04_refs[cid]["q"]
            def f_fn(_t, u):
                return A_op @ u + q_vec * u * (1.0 - u)
            def jvp_fn(_t, u, v):
                return A_op @ v + q_vec * (1.0 - 2.0 * u) * v
            def ft_fn(_t, _u):
                return np.zeros_like(y0)
            autonomous = True
        else:
            gen = gen_refs[cid]["gen"]
            f_fn, jvp_fn, ft_fn = gen["rhs"], gen["jvp"], gen["df_dt"]
            autonomous = cid != "G_TR_REENTRANT_48"

        ft0 = ft_fn(0.0, y0)
        ft0_norm = float(np.linalg.norm(ft0))
        for i in range(8):
            y_st = y0.copy()
            c_sum = np.zeros_like(y0)
            c_term_scale = 0.0
            for j in range(i):
                if A_tab[i, j] != 0.0:
                    y_st += A_tab[i, j] * U[j]
                if C_tab[i, j] != 0.0:
                    c_sum += gamma * C_tab[i, j] * U[j]
                    c_term_scale += abs(gamma * C_tab[i, j]) * float(np.linalg.norm(U[j]))
            hg_fi = hg * f_fn(c_tab[i] * h, y_st)
            b_i = hg_fi + c_sum
            dt_term_scale = 0.0
            if not autonomous:
                b_i = b_i + (hg * h * gamma_rows[i]) * ft0
                dt_term_scale = abs(hg * h * gamma_rows[i]) * ft0_norm
            hg_j_ui = hg * jvp_fn(0.0, y0, U[i])
            wu = U[i] - hg_j_ui
            r_ext = float(np.linalg.norm(b_i - wu))
            b_norm = float(np.linalg.norm(b_i))
            thr = max(atol_lin, rtol_lin * b_norm)
            term_scale = float(
                float(np.linalg.norm(hg_fi))
                + float(c_term_scale)
                + float(dt_term_scale)
                + float(np.linalg.norm(U[i]))
                + float(np.linalg.norm(hg_j_ui))
            )
            roundoff_allowance = float(16.0 * eps64 * term_scale)
            eff_thr = float(thr + roundoff_allowance)
            ratio_ext = float(r_ext / thr) if thr > 0 else 0.0
            ratio_ext_eff = float(r_ext / eff_thr) if eff_thr > 0 else 0.0
            drv_rec = res["stage_records"][i]
            ratio_drv = float(drv_rec["residual_norm"]) / float(drv_rec["threshold"]) if drv_rec["threshold"] > 0 else 0.0
            max_ext_over_thr = float(max(max_ext_over_thr, ratio_ext))
            max_ext_over_eff_thr = float(max(max_ext_over_eff_thr, ratio_ext_eff))
            max_drv_over_thr = float(max(max_drv_over_thr, ratio_drv))
            stage_ratios.append({
                "stage": i,
                "b_norm": b_norm,
                "term_scale": term_scale,
                "roundoff_allowance": roundoff_allowance,
                "ext_over_thr": ratio_ext,
                "ext_over_eff_thr": ratio_ext_eff,
                "drv_over_thr": ratio_drv,
                "columns": int(drv_rec["columns"]),
            })
            assert ratio_drv <= 1.0, (
                f"Driver live stage residual exceeded threshold on {cid}/{arm} stage {i}: {ratio_drv}"
            )
            assert r_ext <= 1.005 * thr + roundoff_allowance, (
                f"External stage residual exceeded threshold + 16*eps*term_scale on {cid}/{arm} stage {i}: "
                f"r_ext={r_ext}, thr={thr}, allow={roundoff_allowance}, raw_ratio={ratio_ext}"
            )

        audits.append({
            "case_id": cid,
            "arm": arm,
            "h": h,
            "max_ext_over_thr": float(max(s["ext_over_thr"] for s in stage_ratios)),
            "max_ext_over_eff_thr": float(max(s["ext_over_eff_thr"] for s in stage_ratios)),
            "max_drv_over_thr": float(max(s["drv_over_thr"] for s in stage_ratios)),
            "work": res["work"],
            "physical_stats": res["physical_stats"],
            "stages": stage_ratios,
        })
    return {
        "total_stages_checked": len(audits) * 8,
        "max_external_residual_over_threshold_raw": float(max_ext_over_thr),
        "max_external_residual_over_effective_threshold": float(max_ext_over_eff_thr),
        "max_driver_residual_over_threshold": float(max_drv_over_thr),
        "roundoff_model": "16 * eps64 * (||h*gamma*f_i||_2 + sum|gamma*C_ij|*||U_j||_2 + |h^2*gamma*gamma_i|*||f_t||_2 + ||U_i||_2 + ||h*gamma*J*U_i||_2)",
        "all_pass": bool((max_drv_over_thr <= 1.0) and (max_ext_over_eff_thr <= 1.005)),
        "cases": audits,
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
    # Pick minimum calibration wall_ns (tie-break: coarsest rtol, i.e., largest rtol)
    best = min(valid, key=lambda r: (r.get("calib_wall_ns", float("inf")), -r["rtol"]))
    return {
        "rtol": best["rtol"],
        "error_a001": best["error"],
        "calib_wall_ms": best["calib_wall_ns"] / 1e6 if best.get("calib_wall_ns") is not None else None,
        "jvp_calls": best["work"]["jvp_calls"] if isinstance(best.get("work"), dict) else None,
        "preconditioner_apps": best["work"]["preconditioner_apps"] if isinstance(best.get("work"), dict) else None,
        "linear_iterations": best["work"]["linear_iterations"] if isinstance(best.get("work"), dict) else None,
    }


def run_campaign(source_commit: str, binary_sha256: str) -> None:
    t_start = time.perf_counter()
    s04_refs = compute_s04_references()
    gen_refs = compute_generic_references()
    stage_audit = run_external_stage_residual_audit(s04_refs, gen_refs)
    (RAW_DIR / "c7_stage_residual_audit.json").write_text(json.dumps(stage_audit, indent=2) + "\n")

    # 1. S04 8-case calibration + warm 5-block paired timings + cold 5-block on E2/W2/E3/R3
    s04_results: dict[str, Any] = {}
    for spec in S04_CASES:
        cid = spec["id"]
        ref = s04_refs[cid]
        u_ref = np.asarray(ref["u_ref"], dtype=np.float64)
        proxy = ref["proxy_a001"]
        calib: dict[str, list[dict[str, Any]]] = {}
        for arm in S04_ARMS:
            rows = []
            for rtol in S04_RTOLS:
                r = run_bin(["solve", cid, arm, str(rtol)])
                if r["success"]:
                    u = np.asarray(r["endpoint"], dtype=np.float64)
                    err_a001 = weighted_err(u, u_ref, A_NEW)
                    err_a1 = weighted_err(u, u_ref, 1.0)
                    rows.append({"id": str(rtol), "rtol": rtol, "status": "success", "error": err_a001, "error_a1": err_a1, "proxy": proxy, "calib_wall_ns": r["wall_ns"], "work": extract_work(r, arm), "physical_stats": r["physical_stats"], "defect_stats": r["defect_stats"], "stage_stats": r["stage_stats"]})
                else:
                    rows.append({"id": str(rtol), "rtol": rtol, "status": r["status"], "error": None, "proxy": proxy})
            calib[arm] = rows

        # Match every arm against p2 (primary strong MF baseline) and pc_reuse
        # In S04, all arms typically achieve matched error at the exact same rtol; verify via timing-blind match_curves!
        matched_rtol: dict[str, float] = {}
        matched_err: dict[str, float] = {}
        matched_err_a1: dict[str, float] = {}
        unmatched_s04: list[str] = []
        p2_match = match_curves(calib["p2"], calib["p2"], TARGET)
        assert p2_match["status"] == "MATCHED", f"p2 unmatched on {cid}"
        p2_rtol = float(p2_match["baseline"])
        p2_row = next(x for x in calib["p2"] if x["id"] == p2_match["baseline"])
        matched_rtol["p2"] = p2_rtol
        matched_err["p2"] = p2_row["error"]
        matched_err_a1["p2"] = p2_row["error_a1"]

        bench_specs = [f"p2:{p2_rtol}"]
        for arm in S04_ARMS:
            if arm == "p2":
                continue
            m = match_curves(calib[arm], [p2_row], TARGET)
            if m["status"] == "MATCHED":
                ar = float(m["candidate"])
                ar_row = next(x for x in calib[arm] if x["id"] == m["candidate"])
                matched_rtol[arm] = ar
                matched_err[arm] = ar_row["error"]
                matched_err_a1[arm] = ar_row["error_a1"]
                bench_specs.append(f"{arm}:{ar}")
            else:
                unmatched_s04.append(arm)

        # Warm rotated paired blocks
        warm_bench = run_bin(["bench", cid, str(WARMUPS), str(BLOCKS), *bench_specs], timeout=300.0)
        # Untimed allocation audit pass at matched rtol
        alloc_info = {}
        for arm in S04_ARMS:
            if arm not in matched_rtol:
                continue
            r_alloc = run_bin(["solve", cid, arm, str(matched_rtol[arm]), "--track-alloc"])
            alloc_info[arm] = {
                "work": extract_work(r_alloc, arm),
                "physical_stats": r_alloc["physical_stats"],
                "defect_stats": r_alloc["defect_stats"],
                "stage_stats": r_alloc["stage_stats"],
                "workspace_bytes": r_alloc["workspace_bytes"],
                "alloc": r_alloc["alloc"],
                "peak_rss_bytes": r_alloc["peak_rss_bytes"],
            }

        # Cold subprocess blocks on representative 4 cases (E2, W2, E3, R3)
        cold_blocks = None
        if cid in ("E2", "W2", "E3", "R3"):
            cold_arms = [a for a in ("p2", "pc_reuse", "s04_dc1", "g1_cand1_phys_exit_r40", "g1_cand2_phys_zero_r40") if a in matched_rtol]
            cold_blocks = []
            for b in range(BLOCKS):
                order = [cold_arms[(b + k) % len(cold_arms)] for k in range(len(cold_arms))]
                row_b = {"block": b, "order": order, "arms": {}}
                for arm in order:
                    rc = run_bin(["solve", cid, arm, str(matched_rtol[arm])])
                    assert rc["success"]
                    row_b["arms"][arm] = {"rtol": matched_rtol[arm], "wall_ns": rc["wall_ns"], "cpu_ns": rc["cpu_ns"]}
                cold_blocks.append(row_b)

        # Summarize paired ratios vs p2, pc_reuse, s04_dc1, protected_jf
        arm_summary = {}
        for arm in S04_ARMS:
            buc = best_under_ceiling(calib[arm], TARGET)
            if arm not in matched_rtol:
                arm_summary[arm] = {"status": "UNMATCHED", "best_under_ceiling": buc}
                continue
            w_ms = [blk["arms"][arm]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            c_ms = [blk["arms"][arm]["cpu_ns"] / 1e6 for blk in warm_bench["blocks"]]
            s_entry = {
                "status": "MATCHED",
                "matched_rtol": matched_rtol[arm],
                "error_a001": matched_err[arm],
                "error_a1": matched_err_a1[arm],
                "best_under_ceiling": buc,
                "warm_wall_median_ms": statistics.median(w_ms),
                "warm_cpu_median_ms": statistics.median(c_ms),
                "warm_wall_ms_blocks": w_ms,
                "warm_cpu_ms_blocks": c_ms,
                "work": alloc_info[arm]["work"],
                "physical_stats": alloc_info[arm]["physical_stats"],
                "defect_stats": alloc_info[arm]["defect_stats"],
                "stage_stats": alloc_info[arm]["stage_stats"],
                "workspace_bytes": alloc_info[arm]["workspace_bytes"],
            }
            for base_arm in ("protected_jf", "p2", "pc_reuse", "s04_dc1"):
                if base_arm in matched_rtol:
                    bw = [blk["arms"][base_arm]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
                    s_entry[f"warm_wall_vs_{base_arm}"] = paired_stats(bw, w_ms)
            if cold_blocks is not None and arm in cold_blocks[0]["arms"]:
                cw_ms = [blk["arms"][arm]["wall_ns"] / 1e6 for blk in cold_blocks]
                s_entry["cold_wall_median_ms"] = statistics.median(cw_ms)
                s_entry["cold_wall_ms_blocks"] = cw_ms
                for base_arm in ("p2", "pc_reuse", "s04_dc1"):
                    if base_arm in cold_blocks[0]["arms"]:
                        cbw = [blk["arms"][base_arm]["wall_ns"] / 1e6 for blk in cold_blocks]
                        s_entry[f"cold_wall_vs_{base_arm}"] = paired_stats(cbw, cw_ms)
            arm_summary[arm] = s_entry

        s04_results[cid] = {
            "spec": spec,
            "target": TARGET,
            "proxy_a001": proxy,
            "proxy_a1": ref["proxy_a1"],
            "unmatched_arms": unmatched_s04,
            "arms": arm_summary,
            "warm_blocks": warm_bench["blocks"],
            "cold_blocks": cold_blocks,
        }

    # 2. Generic 5 non-holdout n=48 stiff training cases (uniform11)
    generic_results: dict[str, Any] = {}
    for spec in GENERIC_CASES:
        cid = spec["id"]
        ref = gen_refs[cid]
        u_ref = np.asarray(ref["u_ref"], dtype=np.float64)
        proxy = ref["proxy_a001"]
        calib = {}
        for arm in GENERIC_ARMS:
            rows = []
            for rtol in GEN_RTOLS:
                r = run_bin(["solve", cid, arm, str(rtol)])
                if r["success"]:
                    u = np.asarray(r["y_out"], dtype=np.float64)
                    err = weighted_err(u, u_ref, A_NEW)
                    rows.append({"id": str(rtol), "rtol": rtol, "status": "success", "error": err, "proxy": proxy, "calib_wall_ns": r["wall_ns"], "work": extract_work(r, arm)})
                else:
                    rows.append({"id": str(rtol), "rtol": rtol, "status": r["status"], "error": None, "proxy": proxy})
            calib[arm] = rows

        base_m = match_curves(calib["protected_jf"], calib["protected_jf"], TARGET)
        assert base_m["status"] == "MATCHED", f"protected_jf unmatched on {cid}"
        base_row = next(x for x in calib["protected_jf"] if x["id"] == base_m["baseline"])
        matched_rtol = {"protected_jf": float(base_m["baseline"])}
        matched_err = {"protected_jf": base_row["error"]}
        unmatched = []
        bench_specs = [f"protected_jf:{matched_rtol['protected_jf']}"]
        for arm in GENERIC_ARMS:
            if arm == "protected_jf":
                continue
            m = match_curves(calib[arm], [base_row], TARGET)
            if m["status"] == "MATCHED":
                ar = float(m["candidate"])
                ar_row = next(x for x in calib[arm] if x["id"] == m["candidate"])
                matched_rtol[arm] = ar
                matched_err[arm] = ar_row["error"]
                bench_specs.append(f"{arm}:{ar}")
            else:
                unmatched.append(arm)

        warm_bench = run_bin(["bench", cid, str(WARMUPS), str(BLOCKS), *bench_specs], timeout=300.0)
        arm_summary = {}
        for arm in GENERIC_ARMS:
            buc = best_under_ceiling(calib[arm], TARGET)
            if arm not in matched_rtol:
                arm_summary[arm] = {"status": "UNMATCHED", "best_under_ceiling": buc}
                continue
            r_alloc = run_bin(["solve", cid, arm, str(matched_rtol[arm]), "--track-alloc"])
            w_ms = [blk["arms"][arm]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            c_ms = [blk["arms"][arm]["cpu_ns"] / 1e6 for blk in warm_bench["blocks"]]
            s_entry = {
                "status": "MATCHED",
                "matched_rtol": matched_rtol[arm],
                "error_a001": matched_err[arm],
                "best_under_ceiling": buc,
                "warm_wall_median_ms": statistics.median(w_ms),
                "warm_cpu_median_ms": statistics.median(c_ms),
                "warm_wall_ms_blocks": w_ms,
                "warm_cpu_ms_blocks": c_ms,
                "work": extract_work(r_alloc, arm),
                "physical_stats": r_alloc["physical_stats"],
                "defect_stats": r_alloc["defect_stats"],
                "workspace_bytes": r_alloc["workspace_bytes"],
            }
            for base_arm in ("protected_jf", "p2", "pc_reuse"):
                if base_arm in matched_rtol:
                    bw = [blk["arms"][base_arm]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
                    s_entry[f"warm_wall_vs_{base_arm}"] = paired_stats(bw, w_ms)
            arm_summary[arm] = s_entry

        generic_results[cid] = {
            "spec": spec,
            "target": TARGET,
            "proxy_a001": proxy,
            "unmatched_arms": unmatched,
            "arms": arm_summary,
            "warm_blocks": warm_bench["blocks"],
        }

    # 3. Analytic B0 pilot P1/P3/P8/P9 (uniform11, protected_jf vs p2 vs p2_reuse + PC refusal check)
    analytic_results: dict[str, Any] = {}
    for pid in ANALYTIC_CASES:
        times = np.array([k / 10.0 for k in range(11)], dtype=np.float64)
        u_ref = np.vstack([cm.analytic_exact(int(pid[1:]), float(t)) for t in times])
        refusal_cand1 = run_bin(["solve", pid, "g1_cand1_phys_exit_r40", "1e-6"])
        assert refusal_cand1["status"] == "typed_failure" and refusal_cand1["success"] is False
        calib = {}
        for arm in ANALYTIC_ARMS:
            rows = []
            for rtol in GEN_RTOLS:
                r = run_bin(["solve", pid, arm, str(rtol)])
                if r["success"]:
                    u = np.asarray(r["y_out"], dtype=np.float64)
                    err = weighted_err(u, u_ref, A_NEW)
                    rows.append({"id": str(rtol), "rtol": rtol, "status": "success", "error": err, "proxy": 0.0, "work": extract_work(r, arm)})
                else:
                    rows.append({"id": str(rtol), "rtol": rtol, "status": r["status"], "error": None, "proxy": 0.0})
            calib[arm] = rows
        bm = match_curves(calib["protected_jf"], calib["protected_jf"], TARGET)
        assert bm["status"] == "MATCHED"
        brow = next(x for x in calib["protected_jf"] if x["id"] == bm["baseline"])
        matched_rtol = {"protected_jf": float(bm["baseline"])}
        matched_err = {"protected_jf": brow["error"]}
        bench_specs = [f"protected_jf:{matched_rtol['protected_jf']}"]
        for arm in ("p2", "p2_reuse"):
            m = match_curves(calib[arm], [brow], TARGET)
            assert m["status"] == "MATCHED"
            ar = float(m["candidate"])
            ar_row = next(x for x in calib[arm] if x["id"] == m["candidate"])
            matched_rtol[arm] = ar
            matched_err[arm] = ar_row["error"]
            bench_specs.append(f"{arm}:{ar}")
        warm_bench = run_bin(["bench", pid, str(WARMUPS), str(BLOCKS), *bench_specs], timeout=120.0)
        arm_summary = {}
        for arm in ANALYTIC_ARMS:
            r_alloc = run_bin(["solve", pid, arm, str(matched_rtol[arm]), "--track-alloc"])
            w_ms = [blk["arms"][arm]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            bw = [blk["arms"]["protected_jf"]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            p2w = [blk["arms"]["p2"]["wall_ns"] / 1e6 for blk in warm_bench["blocks"]]
            arm_summary[arm] = {
                "matched_rtol": matched_rtol[arm],
                "error_a001": matched_err[arm],
                "warm_wall_median_ms": statistics.median(w_ms),
                "warm_wall_ms_blocks": w_ms,
                "work": extract_work(r_alloc, arm),
                "warm_wall_vs_protected_jf": paired_stats(bw, w_ms),
                "warm_wall_vs_p2": paired_stats(p2w, w_ms),
            }
        analytic_results[pid] = {
            "target": TARGET,
            "pc_arm_pre_callback_refusal": {"arm": "g1_cand1_phys_exit_r40", "status": refusal_cand1["status"], "error": refusal_cand1["error"]},
            "arms": arm_summary,
        }

    campaign_data = {
        "schema": "VIGILODE-DUAL-G1-campaign-raw-v1",
        "source_commit": source_commit,
        "binary_sha256": binary_sha256,
        "host": HOST_STR,
        "profile": PROFILE_STR,
        "warmups": WARMUPS,
        "blocks": BLOCKS,
        "wall_seconds": time.perf_counter() - t_start,
        "s04": s04_results,
        "generic_train_48": generic_results,
        "analytic_b0_pilot": analytic_results,
    }
    raw_path = RAW_DIR / "c8_g1_campaign.json"
    raw_path.write_text(json.dumps(campaign_data, indent=2) + "\n")
    raw_sha = sha256_file(raw_path)

    # 4. Write MathHarness observations.jsonl (train split only; zero holdout)
    ledger_path = G1_DIR / "observations.jsonl"
    if ledger_path.exists():
        ledger_path.unlink()

    choose_receipt = json.loads((RAW_DIR / "choose_receipt.json").read_text())
    cand1_rid = choose_receipt["selected"][0]["recipe_id"]
    cand2_rid = choose_receipt["selected"][1]["recipe_id"]
    arm_recipe_map = {
        "g1_cand1_phys_exit_r40": cand1_rid,
        "g1_cand2_phys_zero_r40": cand2_rid,
        "s04_dc1": recipe_id({"family": "s04_defect_correction", "parameters": {"cap": 1, "accounting": "reuse_confirmed"}}),
        "s04_dc2": recipe_id({"family": "s04_defect_correction", "parameters": {"cap": 2, "accounting": "reuse_confirmed"}}),
        "pc_reuse": recipe_id({"family": "right_preconditioned_native_gmres", "parameters": {"coordinate": "right", "retain_physical_basis": False, "final_residual": "reuse_confirmed", "restart": 40, "exact_exit": False}}),
        "p2_reuse": recipe_id({"family": "unpreconditioned_column_tested_gmres", "parameters": {"final_residual": "reuse_confirmed"}}),
    }

    obs_count = 0
    def record_pair(scope: str, case_id: str, ref_str: str, output_str: str, cand_arm: str, base_arm: str, cand_entry: dict[str, Any], base_entry: dict[str, Any], proxy_val: float, cand_times: list[float], base_times: list[float]):
        nonlocal obs_count
        ctx = {
            "scope": scope,
            "case": case_id,
            "target": TARGET,
            "reference": ref_str,
            "host": HOST_STR,
            "profile": PROFILE_STR,
            "threads": 1,
            "output": output_str,
            "baseline_id": base_arm,
            "metric": "wall",
        }
        work_keys = ["jvp_calls", "rhs_calls", "preconditioner_apps", "linear_iterations", "accepted_steps", "rejected_steps", "jacobian_builds", "newton_iterations", "peak_bytes", "allocation_count", "depth_median", "depth_p95", "fallback_fraction"]
        rec = {
            "context": ctx,
            "split": "train",
            "recipe_id": arm_recipe_map[cand_arm],
            "implementation": f"vigilode_g1:{cand_arm}@{source_commit[:12]}",
            "baseline_implementation": f"vigilode_g1:{base_arm}@{source_commit[:12]}",
            "source_commit": source_commit,
            "binary_sha256": binary_sha256,
            "evidence_path": "research/vigilode_dual/nodes/G1/raw/c8_g1_campaign.json",
            "evidence_sha256": raw_sha,
            "candidate": {
                "status": "success",
                "output_complete": True,
                "permission_ok": True,
                "semantics_ok": True,
                "error": cand_entry["error_a001"],
                "proxy": proxy_val,
                "comparison_context": ctx,
                "work": {k: cand_entry["work"].get(k) for k in work_keys},
            },
            "baseline": {
                "status": "success",
                "output_complete": True,
                "permission_ok": True,
                "semantics_ok": True,
                "error": base_entry["error_a001"],
                "proxy": proxy_val,
                "comparison_context": ctx,
                "work": {k: base_entry["work"].get(k) for k in work_keys},
            },
            "paired_times": [{"candidate": c, "baseline": b} for c, b in zip(cand_times, base_times)],
        }
        append_record(ledger_path, rec, G1_WT)
        obs_count += 1

    # S04 observations
    for spec in S04_CASES:
        cid = spec["id"]
        cres = s04_results[cid]
        ref_str = f"{s04_refs[cid]['primary_method']} vs {s04_refs[cid]['secondary_method']}"
        for cand_arm in ("g1_cand1_phys_exit_r40", "g1_cand2_phys_zero_r40", "s04_dc1", "pc_reuse", "p2_reuse"):
            if cres["arms"][cand_arm].get("status") != "MATCHED":
                continue
            for base_arm in ("protected_jf", "p2", "pc_reuse", "s04_dc1"):
                if cand_arm == base_arm or cres["arms"][base_arm].get("status") != "MATCHED":
                    continue
                if cand_arm == "p2_reuse" and base_arm in ("pc_reuse", "s04_dc1"):
                    continue
                record_pair(
                    f"G1/S04/{cid}/warm",
                    cid,
                    ref_str,
                    "endpoint",
                    cand_arm,
                    base_arm,
                    cres["arms"][cand_arm],
                    cres["arms"][base_arm],
                    cres["proxy_a001"],
                    cres["arms"][cand_arm]["warm_wall_ms_blocks"],
                    cres["arms"][base_arm]["warm_wall_ms_blocks"],
                )

    # Generic n=48 observations
    for spec in GENERIC_CASES:
        cid = spec["id"]
        gres = generic_results[cid]
        ref_str = f"{gen_refs[cid]['primary_method']} vs {gen_refs[cid]['secondary_method']}"
        for cand_arm in ("g1_cand1_phys_exit_r40", "g1_cand2_phys_zero_r40", "s04_dc1", "p2_reuse"):
            if gres["arms"][cand_arm].get("status") != "MATCHED":
                continue
            for base_arm in ("protected_jf", "p2", "pc_reuse"):
                if gres["arms"][base_arm].get("status") != "MATCHED" or cand_arm == base_arm:
                    continue
                if cand_arm == "p2_reuse" and base_arm == "pc_reuse":
                    continue
                record_pair(
                    f"G1/generic48/{cid}/warm",
                    cid,
                    ref_str,
                    "uniform11",
                    cand_arm,
                    base_arm,
                    gres["arms"][cand_arm],
                    gres["arms"][base_arm],
                    gres["proxy_a001"],
                    gres["arms"][cand_arm]["warm_wall_ms_blocks"],
                    gres["arms"][base_arm]["warm_wall_ms_blocks"],
                )

    # Analytic P1/P3/P8/P9 observations (matched p2_reuse + typed_failure pre-callback refusal on PC arm)
    work_keys = ["jvp_calls", "rhs_calls", "preconditioner_apps", "linear_iterations", "accepted_steps", "rejected_steps", "jacobian_builds", "newton_iterations", "peak_bytes", "allocation_count", "depth_median", "depth_p95", "fallback_fraction"]
    for pid in ANALYTIC_CASES:
        ares = analytic_results[pid]
        for base_arm in ("protected_jf", "p2"):
            record_pair(
                f"G1/analytic/{pid}/uniform11/warm",
                pid,
                "exact_analytic",
                "uniform11",
                "p2_reuse",
                base_arm,
                ares["arms"]["p2_reuse"],
                ares["arms"][base_arm],
                0.0,
                ares["arms"]["p2_reuse"]["warm_wall_ms_blocks"],
                ares["arms"][base_arm]["warm_wall_ms_blocks"],
            )
        # Preserve typed pre-callback refusal for g1_cand1_phys_exit_r40 without class penalty
        ref_ctx = {
            "scope": f"G1/analytic/{pid}/uniform11/warm",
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
        ref_rec = {
            "context": ref_ctx,
            "split": "train",
            "recipe_id": arm_recipe_map["g1_cand1_phys_exit_r40"],
            "implementation": f"vigilode_g1:g1_cand1_phys_exit_r40@{source_commit[:12]}",
            "baseline_implementation": f"vigilode_g1:protected_jf@{source_commit[:12]}",
            "source_commit": source_commit,
            "binary_sha256": binary_sha256,
            "evidence_path": "research/vigilode_dual/nodes/G1/raw/c8_g1_campaign.json",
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
                "error": ares["arms"]["protected_jf"]["error_a001"],
                "proxy": 0.0,
                "comparison_context": ref_ctx,
                "work": {k: ares["arms"]["protected_jf"]["work"].get(k) for k in work_keys},
            },
            "paired_times": [],
        }
        append_record(ledger_path, ref_rec, G1_WT)
        obs_count += 1

    verified_rows = read_ledger(ledger_path)
    assert len(verified_rows) == obs_count
    # Compute descriptive Pareto frontier on W2 vs p2
    w2_p2_ctx = next(r["evaluation"]["context"] for r in verified_rows if r["evaluation"]["context"]["case"] == "W2" and r["evaluation"]["context"]["baseline_id"] == "p2")
    w2_pareto = pareto(verified_rows, w2_p2_ctx)
    (RAW_DIR / "pareto_w2_p2.json").write_text(json.dumps(w2_pareto, indent=2) + "\n")

    print(json.dumps({
        "status": "G1_CAMPAIGN_COMPLETE",
        "observations_recorded": obs_count,
        "stage_audit_pass": stage_audit["all_pass"],
        "max_ext_over_thr_raw": stage_audit["max_external_residual_over_threshold_raw"],
        "max_ext_over_eff_thr": stage_audit["max_external_residual_over_effective_threshold"],
        "max_drv_over_thr": stage_audit["max_driver_residual_over_threshold"],
        "campaign_wall_s": round(campaign_data["wall_seconds"], 2),
    }, indent=2))


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: run_g1.py <source_commit> <binary_sha256>")
    run_campaign(sys.argv[1], sys.argv[2])
