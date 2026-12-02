#!/usr/bin/env python3
"""Track A4 frozen holdout qualification & historical regression campaign runner.

Executes locked A3 candidates (`a3_cand1_static_tx`, `a3_cand2_stage0probe_tx`)
and comparators on:
- 16 A_holdout rows (`A-H1..A-H8` x `[1e-5, 1e-7]`)
- 24 MOL historical rows (`8 cases` x `[1e-5, 1e-7, 1e-9]`)
- 4 UC-S1 historical rows (`UC_S1_64x128`, `UC_S1_96x192` x `[1e-4, 1e-6]`)
- 6 general_original + 21 fine_supplement_diagnostic + 6 oregonator_disputed_diagnostic
  loaded from source-locked R2 commit d9748b44256e0dcec771be988e2e56c15b333c0c.

Pinned single-core execution: taskset -c 0, RAYON_NUM_THREADS=1.
Zero retuning of A3 candidates (`max_native_new_candidates = 0`, `max_theory_recipes = 0`).
"""
from __future__ import annotations

import hashlib
import json
import math
import os
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import numpy as np
import scipy.integrate
import scipy.sparse as sp
from scipy.sparse.linalg import expm_multiply

A4_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-a4-20261202")
A4_DIR = A4_WT / "research/vigilode_dual/nodes/A4"
RAW_DIR = A4_DIR / "raw"
B0_DIR = A4_WT / "research/vigilode_dual/nodes/B0"
BIN = Path("/tmp/vigilode-dual-a4-target-20261202/measurement/examples/dual_a4_holdout")
MOL_JSON = A4_WT / "docs/vigilode_vr5a_release_switcher_20261129/MOL_REFERENCES.json"

R2_HIST_COMMIT = "d9748b44256e0dcec771be988e2e56c15b333c0c"

sys.path.insert(0, str(B0_DIR))
sys.path.insert(0, str(A4_WT / "tools/mathharness_vigilode"))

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

A_NEW = 0.001
A_MOL = 1.0

# Exact 7-point calibration ladders (<= 7 cap strictly enforced)
A_RTOLS_7 = [1e-4, 3e-5, 1e-5, 1e-6, 3e-7, 1e-7, 3e-8]
MOL_RTOLS_7 = [1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]
UC_RTOLS_7 = [1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6]

A_HOLDOUT_CASES = [
    {"id": "A-H1", "geom": "dirichlet", "shape": [36, 44], "K": 1.0, "D": 0.025, "T": 0.25, "q_scale": 0.0, "group": "dirichlet_2d"},
    {"id": "A-H2", "geom": "dirichlet", "shape": [36, 44], "K": 1.12, "D": 0.04, "T": 0.15, "q_scale": 2.0, "group": "dirichlet_2d"},
    {"id": "A-H3", "geom": "periodic", "shape": [40, 48], "K": 2.5, "D": 0.02, "T": 0.3, "q_scale": 1.0, "group": "periodic_2d"},
    {"id": "A-H4", "geom": "dirichlet", "shape": [18, 14, 10], "K": 1.15, "D": 0.025, "T": 0.2, "q_scale": 4.0, "group": "dirichlet_3d"},
    {"id": "A-H5", "geom": "dirichlet", "shape": [64, 10, 6], "K": 2.0, "D": 0.035, "T": 0.15, "q_scale": 2.0, "group": "dirichlet_3d_thin"},
    {"id": "A-H6", "geom": "periodic", "shape": [20, 16, 12], "K": 4.0, "D": 0.02, "T": 0.2, "q_scale": 1.0, "group": "periodic_3d"},
    {"id": "A-H7", "geom": "sphere", "shape": [48, 96], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "sphere"},
    {"id": "A-H8", "geom": "sphere", "shape": [80, 160], "K": 2.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "sphere"},
]

UC_CASES = [
    {"id": "UC_S1_64x128", "nt": 64, "np": 128, "n": 64 * 128, "T": 0.2, "group": "uc_sphere"},
    {"id": "UC_S1_96x192", "nt": 96, "np": 192, "n": 96 * 192, "T": 0.2, "group": "uc_sphere"},
]

FIXED_ARMS = [
    "rc2_banded",
    "fixed_simple_rule",
    "sparse_lu_cold_flop",
    "sparse_lu_sym_reuse",
    "p2",
    "pc_reuse",
    "s04_dc1",
    "separable_verified_paired",
    "longitude_pc_reuse",
]
POLICY_ARMS = ["a3_cand1_static_tx", "a3_cand2_stage0probe_tx"]
ALL_ARMS = FIXED_ARMS + POLICY_ARMS

MOL_ARMS = [
    "rc2_banded",
    "fixed_simple_rule",
    "sparse_lu_sym_reuse",
    "p2",
    "a3_cand1_static_tx",
    "a3_cand2_stage0probe_tx",
]
UC_ARMS = [
    "rc2_banded",
    "fixed_simple_rule",
    "sparse_lu_sym_reuse",
    "p2",
    "pc_reuse",
    "longitude_pc_reuse",
    "a3_cand1_static_tx",
    "a3_cand2_stage0probe_tx",
]

COLD_BASE_ARMS = ["rc2_banded", "fixed_simple_rule", "sparse_lu_cold_flop"]
LEDGER_BASE_ARMS = [
    "rc2_banded",
    "fixed_simple_rule",
    "sparse_lu_cold_flop",
    "sparse_lu_sym_reuse",
    "p2",
    "pc_reuse",
    "s04_dc1",
]

RECIPE_IDS = {
    "a3_cand1_static_tx": "82048ea0b4d93d42eb0221b03c50d1e1f77b8b06036de075233bf455a0b6c4a7",
    "a3_cand2_stage0probe_tx": "469fb8b0ae4c1d90e0d28fba235d9bd20625591b209f54809a6e6a7107053dd1",
}

VALID_STATUSES = {
    "success", "typed_failure", "unsupported", "timeout", "oom",
    "reference_unavailable", "not_run", "implementation_failure",
    "numerical_failure", "permission_denied",
}


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def sha256_arr(a: np.ndarray) -> str:
    return hashlib.sha256(np.ascontiguousarray(a, dtype=np.float64).tobytes()).hexdigest()


def git_blob(commit: str, rel_path: str) -> bytes:
    return subprocess.check_output(["git", "-C", str(A4_WT), "show", f"{commit}:{rel_path}"])


def run_bin(args: list[str], timeout: float = 180.0) -> dict[str, Any]:
    env = dict(os.environ)
    env["RAYON_NUM_THREADS"] = "1"
    cmd = ["taskset", "-c", "0", str(BIN), *args]
    out = subprocess.check_output(cmd, env=env, timeout=timeout, text=True)
    return json.loads(out)


def run_bin_safe(args: list[str], timeout: float) -> dict[str, Any]:
    try:
        return run_bin(args, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "success": False, "y": None, "typed_failure": {"kind": "timeout", "message": f"timeout>{timeout}s"}}
    except subprocess.CalledProcessError as e:
        return {"status": "implementation_failure", "success": False, "y": None, "typed_failure": {"kind": "exit", "message": str(e)}}


def weighted_err(u: np.ndarray, u_ref: np.ndarray, a_k: float) -> float:
    if not (np.all(np.isfinite(u)) and np.all(np.isfinite(u_ref))):
        return float("inf")
    return float(np.max(np.abs(u - u_ref) / (a_k + np.abs(u_ref))))


def bwd_scaled_diff(a: np.ndarray, b: np.ndarray, op_scale: float = 1.0) -> float:
    return float(np.max(np.abs(a - b)) / max(1.0, float(np.max(np.abs(b))), float(op_scale)))


def normalize_status(raw_status: str | None) -> str:
    if raw_status in VALID_STATUSES:
        return str(raw_status)
    if raw_status in ("refused", "invalid_input"):
        return "typed_failure"
    if raw_status == "failed":
        return "numerical_failure"
    return "typed_failure"


def extract_work(res: dict[str, Any]) -> dict[str, Any]:
    w = res.get("work") or {}
    return {
        "jvp_calls": int(w.get("actual_jvp_calls", w.get("jvp_calls", 0))),
        "rhs_calls": int(w.get("actual_rhs_calls", w.get("rhs_calls", 0))),
        "preconditioner_apps": int(w.get("preconditioner_apps", 0)),
        "linear_iterations": int(w.get("linear_iterations", 0)),
        "accepted_steps": int(w.get("accepted_steps", 0)),
        "rejected_steps": int(w.get("rejected_steps", 0)),
        "jacobian_builds": int(w.get("jacobian_builds", 0)),
        "newton_iterations": 0,
        "peak_bytes": int(w["peak_bytes"]) if w.get("peak_bytes") is not None else None,
        "allocation_count": int(w["allocation_count"]) if w.get("allocation_count") is not None else None,
        "depth_median": float(w.get("depth_median", 0.0)),
        "depth_p95": float(w.get("depth_p95", 0.0)),
        "fallback_fraction": float(w.get("fallback_fraction", 0.0)),
    }


def arm_recipe_id(arm: str) -> str:
    if arm in RECIPE_IDS:
        return RECIPE_IDS[arm]
    return recipe_id({"family": "a4_comparator", "arm": arm})


def build_uc_sphere_py(nt: int, np_lon: int, wind: float = 0.0, rho: float = 1.5) -> dict[str, Any]:
    """Exact Python replica of crates/vigilode/tests/uc_sphere_problems/mod.rs."""
    n = nt * np_lon
    dt = math.pi / nt
    dp = 2.0 * math.pi / np_lon

    area = np.empty(n, dtype=np.float64)
    a_cell = np.empty(n, dtype=np.float64)
    y0 = np.empty(n, dtype=np.float64)
    wind_flux = np.empty(n, dtype=np.float64)
    for i in range(n):
        r = i // np_lon
        x = i % np_lon
        theta = (r + 0.5) * dt
        phi = x * dp
        sin_mid = math.sin(theta)
        area[i] = math.sin(0.5 * dt) * dp * (2.0 * sin_mid)
        a_cell[i] = 1.0 + 0.8 * math.sin(2.0 * phi + 1.0) * math.sin(theta) + 0.15 * math.cos(3.0 * theta)
        y0[i] = (
            1.0
            + 0.4 * math.cos(theta)
            + 0.3 * math.sin(theta) * math.cos(phi + 0.3)
            - 0.1 * math.sin(2.0 * phi) * (math.sin(theta) ** 2)
        )
        wind_flux[i] = wind * (r + 0.5 - 0.5 * nt) / nt * dt

    rows: list[int] = []
    cols: list[int] = []
    vals: list[float] = []
    for i in range(n):
        r = i // np_lon
        x = i % np_lon
        nxt = r * np_lon + (x + 1) % np_lon
        theta_mid = (r + 0.5) * dt
        east = 0.5 * (a_cell[i] + a_cell[nxt]) * dt / (math.sin(theta_mid) * dp)
        # east * (v_i - v_next) + wind_i * upwind
        e_i = east + (wind_flux[i] if wind_flux[i] > 0.0 else 0.0)
        e_nxt = -east + (0.0 if wind_flux[i] > 0.0 else wind_flux[i])
        rows.extend([i, i, nxt, nxt])
        cols.extend([i, nxt, i, nxt])
        vals.extend([-e_i / area[i], -e_nxt / area[i], e_i / area[nxt], e_nxt / area[nxt]])
        if r + 1 < nt:
            s = i + np_lon
            south = 0.5 * (a_cell[i] + a_cell[s]) * (math.sin((r + 1) * dt) * dp / dt)
            rows.extend([i, i, s, s])
            cols.extend([i, s, i, s])
            vals.extend([-south / area[i], south / area[i], south / area[s], -south / area[s]])

    L = sp.csc_matrix((vals, (rows, cols)), shape=(n, n), dtype=np.float64)
    L.sum_duplicates()

    def rhs(_t: float, u: np.ndarray) -> np.ndarray:
        return L @ u + rho * u * (1.0 - u)

    def jvp(_t: float, u: np.ndarray, v: np.ndarray) -> np.ndarray:
        return L @ v + rho * (1.0 - 2.0 * u) * v

    def jac(_t: float, u: np.ndarray) -> sp.csc_matrix:
        return (L + sp.diags(rho * (1.0 - 2.0 * u), format="csc")).tocsc()

    return {
        "n": n,
        "area": area,
        "L": L,
        "y0": y0,
        "rhs": rhs,
        "jvp": jvp,
        "jac": jac,
        "mass_conservation_defect": float(abs(area @ (L @ y0)) / float(np.sum(area))),
    }


def verify_and_compute_references() -> tuple[dict[str, Any], dict[str, Any]]:
    refs_arrays: dict[str, np.ndarray] = {}
    refs_meta: dict[str, Any] = {}

    for spec in A_HOLDOUT_CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        if spec["geom"] == "sphere":
            m = cm.build_sphere_model(spec["shape"][0], spec["shape"][1], spec["K"], spec["D"], spec["q_scale"])
        else:
            m = cm.build_cartesian_model(spec["shape"], spec["K"], spec["D"], spec["q_scale"], geometry=spec["geom"])
        A, y0 = m["A"], m["y0"]
        y0_diff = bwd_scaled_diff(np.asarray(src["y0"], dtype=np.float64), y0)
        assert y0_diff <= 1e-14, f"y0 mismatch on {cid}: {y0_diff}"

        op_inf = float(np.max(np.abs(A).sum(axis=1)))
        max_rhs_d = 0.0
        max_jvp_d = 0.0
        for p in src["probes"]:
            y = np.asarray(p["y"], dtype=np.float64)
            y_inf = max(1.0, float(np.max(np.abs(y))))
            max_rhs_d = max(max_rhs_d, bwd_scaled_diff(np.asarray(p["rhs"]), m["rhs"](0.0, y), op_inf * y_inf))
            for d_vec, j_rust in zip(src["directions"], p["jvps"]):
                v = np.asarray(d_vec, dtype=np.float64)
                v_inf = max(1.0, float(np.max(np.abs(v))))
                max_jvp_d = max(max_jvp_d, bwd_scaled_diff(np.asarray(j_rust), m["jvp"](0.0, y, v), op_inf * v_inf))
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14, f"A4 operator mismatch on {cid}: {max_rhs_d}, {max_jvp_d}"

        const_defect = None
        if spec["geom"] == "periodic":
            ones = np.ones(m["n"], dtype=np.float64)
            const_defect = float(np.max(np.abs((A @ ones) + cm.DECAY * ones))) / max(1.0, op_inf)
            assert const_defect <= 1e-14, f"periodic constant defect on {cid}: {const_defect}"
        mass_defect = m.get("mass_conservation_defect")
        if mass_defect is not None:
            assert mass_defect <= 1e-14, f"sphere mass defect on {cid}: {mass_defect}"

        T = spec["T"]
        t0 = time.perf_counter()
        if spec["q_scale"] == 0.0:
            u_pri = expm_multiply(A * T, y0)
            sol_sec = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), y0, method="Radau", jac=m["jac"], rtol=1e-11, atol=1e-13)
            assert sol_sec.success
            u_sec = sol_sec.y[:, -1]
            pri_name, sec_name = "expm_multiply", "Radau(1e-11,1e-13)"
            proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
            if proxy_a001 > 1e-9:
                sol_sec = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), y0, method="Radau", jac=m["jac"], rtol=1e-12, atol=1e-14)
                assert sol_sec.success
                u_sec = sol_sec.y[:, -1]
                sec_name = "Radau(1e-12,1e-14)"
                proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
        else:
            sol_pri = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), y0, method="Radau", jac=m["jac"], rtol=1e-11, atol=1e-13)
            sol_sec = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), y0, method="BDF", jac=m["jac"], rtol=1e-11, atol=1e-13)
            assert sol_pri.success and sol_sec.success
            u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
            pri_name, sec_name = "Radau(1e-11,1e-13)", "BDF(1e-11,1e-13)"
            proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
            if proxy_a001 > 1e-9:
                sol_pri = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), y0, method="Radau", jac=m["jac"], rtol=1e-12, atol=1e-14)
                sol_sec = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), y0, method="BDF", jac=m["jac"], rtol=1e-12, atol=1e-14)
                assert sol_pri.success and sol_sec.success
                u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
                pri_name, sec_name = "Radau(1e-12,1e-14)", "BDF(1e-12,1e-14)"
                proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
        wall_s = time.perf_counter() - t0
        print(f"[A4]   ref {cid} (n={m['n']}): {pri_name} vs {sec_name}, proxy={proxy_a001:.3e}, {wall_s:.2f}s", flush=True)
        assert proxy_a001 <= 1e-7 / 100.0, f"A4 ref proxy too large on {cid}: {proxy_a001}"
        refs_arrays[cid] = u_pri
        refs_meta[cid] = {
            "cohort": "A_holdout",
            "n": m["n"],
            "nnz": int(src["nnz"]),
            "bandwidth": src["bandwidth"],
            "is_banded": bool(src["is_banded"]),
            "primary_method": pri_name,
            "secondary_method": sec_name,
            "u_ref_sha256": sha256_arr(u_pri),
            "proxy_a001": proxy_a001,
            "y0_discrepancy": y0_diff,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "symmetry_defect": m.get("symmetry_defect"),
            "periodic_const_defect": const_defect,
            "sphere_mass_conservation_defect": mass_defect,
            "ref_wall_s": wall_s,
        }

    for spec in UC_CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        m = build_uc_sphere_py(spec["nt"], spec["np"])
        y0_diff = bwd_scaled_diff(np.asarray(src["y0"], dtype=np.float64), m["y0"])
        assert y0_diff <= 1e-14, f"y0 mismatch on {cid}: {y0_diff}"
        op_inf = float(np.max(np.abs(m["L"]).sum(axis=1)))
        max_rhs_d = 0.0
        max_jvp_d = 0.0
        for p in src["probes"]:
            y = np.asarray(p["y"], dtype=np.float64)
            y_inf = max(1.0, float(np.max(np.abs(y))))
            max_rhs_d = max(max_rhs_d, bwd_scaled_diff(np.asarray(p["rhs"]), m["rhs"](0.0, y), op_inf * y_inf))
            for d_vec, j_rust in zip(src["directions"], p["jvps"]):
                v = np.asarray(d_vec, dtype=np.float64)
                v_inf = max(1.0, float(np.max(np.abs(v))))
                max_jvp_d = max(max_jvp_d, bwd_scaled_diff(np.asarray(j_rust), m["jvp"](0.0, y, v), op_inf * v_inf))
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14, f"UC operator mismatch on {cid}: {max_rhs_d}, {max_jvp_d}"
        assert m["mass_conservation_defect"] <= 1e-14

        T = spec["T"]
        t0 = time.perf_counter()
        sol_pri = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), m["y0"], method="Radau", jac=m["jac"], rtol=1e-11, atol=1e-13)
        sol_sec = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), m["y0"], method="BDF", jac=m["jac"], rtol=1e-11, atol=1e-13)
        assert sol_pri.success and sol_sec.success
        u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
        pri_name, sec_name = "Radau(1e-11,1e-13)", "BDF(1e-11,1e-13)"
        proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
        if proxy_a001 > 1e-8:
            sol_pri = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), m["y0"], method="Radau", jac=m["jac"], rtol=1e-12, atol=1e-14)
            sol_sec = scipy.integrate.solve_ivp(m["rhs"], (0.0, T), m["y0"], method="BDF", jac=m["jac"], rtol=1e-12, atol=1e-14)
            assert sol_pri.success and sol_sec.success
            u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
            pri_name, sec_name = "Radau(1e-12,1e-14)", "BDF(1e-12,1e-14)"
            proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
        wall_s = time.perf_counter() - t0
        print(f"[A4]   ref {cid} (n={m['n']}): {pri_name} vs {sec_name}, proxy={proxy_a001:.3e}, {wall_s:.2f}s", flush=True)
        assert proxy_a001 <= 1e-6 / 100.0, f"UC ref proxy too large on {cid}: {proxy_a001}"
        refs_arrays[cid] = u_pri
        refs_meta[cid] = {
            "cohort": "historical_uc_sphere",
            "n": m["n"],
            "nnz": int(src["nnz"]),
            "bandwidth": src["bandwidth"],
            "is_banded": bool(src["is_banded"]),
            "primary_method": pri_name,
            "secondary_method": sec_name,
            "u_ref_sha256": sha256_arr(u_pri),
            "proxy_a001": proxy_a001,
            "y0_discrepancy": y0_diff,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "sphere_mass_conservation_defect": m["mass_conservation_defect"],
            "ref_wall_s": wall_s,
        }

    return refs_arrays, refs_meta


def calibrate_7_timing_blind(
    cid: str,
    arm: str,
    rtol_ladder: list[float],
    stop_target: float,
    u_ref: np.ndarray,
    proxy: float,
    a_k: float,
    timeout_s: float,
    mol_mode: bool = False,
) -> list[dict[str, Any]]:
    """Timing-blind calibration strictly capped at <= 7 nominal tolerances."""
    assert len(rtol_ladder) <= 7
    rows: list[dict[str, Any]] = []
    for rtol in rtol_ladder:
        rid = f"{rtol:.6g}"
        atol = 1e-3 * float(rid)
        if mol_mode:
            r = run_bin_safe(
                ["mol_run", "--json", str(MOL_JSON), "--case", cid, "--arm", arm, "--rtol", rid, "--atol", f"{atol:.6g}"],
                timeout=timeout_s,
            )
            err_val = float(r["error_vr5a"]) if (r.get("success") and r.get("error_vr5a") is not None) else None
        else:
            r = run_bin_safe(
                ["run", "--case", cid, "--arm", arm, "--rtol", rid, "--atol", f"{atol:.6g}"],
                timeout=timeout_s,
            )
            err_val = (
                weighted_err(np.asarray(r["y"], dtype=np.float64), u_ref, a_k)
                if (r.get("success") and r.get("y") is not None)
                else None
            )

        if err_val is not None and math.isfinite(err_val):
            row = {
                "id": rid,
                "rtol": float(rid),
                "atol": atol,
                "status": "success",
                "error": err_val,
                "proxy": proxy,
                "decision": r.get("decision"),
                "fallback_triggered": bool(r.get("fallback_triggered", False)),
            }
        else:
            row = {
                "id": rid,
                "rtol": float(rid),
                "atol": atol,
                "status": normalize_status(r.get("status")),
                "error": None,
                "proxy": proxy,
                "typed_failure": r.get("typed_failure"),
                "decision": r.get("decision"),
            }
        rows.append(row)
        st = row["status"]
        if st in ("typed_failure", "unsupported", "timeout"):
            break
        if st == "success" and row["error"] is not None and (row["error"] + proxy) <= stop_target / 3.0:
            break
    return rows


def best_under_ceiling(rows: list[dict[str, Any]], target: float) -> dict[str, Any] | None:
    legal = [
        r for r in rows
        if r.get("status") == "success" and r.get("error") is not None and (r["error"] + r["proxy"]) <= target
    ]
    if not legal:
        return None
    # Timing-blind: choose loosest rtol (largest rtol) satisfying ceiling
    return max(legal, key=lambda r: (r["rtol"], r["error"]))


def match_pair(cand_rows: list[dict[str, Any]], base_rows: list[dict[str, Any]], target: float) -> tuple[str, dict[str, Any] | None, dict[str, Any] | None]:
    m = match_curves(cand_rows, base_rows, target)
    if m["status"] != "MATCHED":
        return m["status"], None, None
    cr = next(x for x in cand_rows if x["id"] == m["candidate"])
    br = next(x for x in base_rows if x["id"] == m["baseline"])
    return "MATCHED", cr, br


def arm_payload_from_bench(arm_data: dict[str, Any] | None, err_key: str, proxy: float, ctx: dict[str, Any], non_matched_info: dict[str, Any] | None = None) -> dict[str, Any]:
    if arm_data is not None:
        return {
            "status": "success",
            "error": float(arm_data[err_key]),
            "proxy": proxy,
            "output_complete": True,
            "permission_ok": True,
            "semantics_ok": True,
            "comparison_context": ctx,
            "work": extract_work(arm_data),
        }
    info = non_matched_info or {}
    min_err = info.get("min_error")
    if min_err is not None:
        return {
            "status": "success",
            "error": float(min_err),
            "proxy": proxy,
            "output_complete": True,
            "permission_ok": True,
            "semantics_ok": True,
            "comparison_context": ctx,
            "work": {},
        }
    return {
        "status": normalize_status(info.get("status")),
        "error": None,
        "proxy": proxy,
        "output_complete": False,
        "permission_ok": True,
        "semantics_ok": True,
        "comparison_context": ctx,
        "work": {},
    }


def run_campaign(source_commit: str, binary_sha256: str) -> None:
    t_start = time.perf_counter()
    RAW_DIR.mkdir(parents=True, exist_ok=True)

    print("[A4] Running C6 scope_audit (0-callback refusals + permissions on A-H1)...", flush=True)
    scope_audit = run_bin(["scope_audit"], timeout=120.0)
    assert scope_audit["all_passed"] is True, f"scope_audit failed: {scope_audit}"
    (RAW_DIR / "c6_scope_audit.json").write_text(json.dumps(scope_audit, indent=2) + "\n")

    print("[A4] Verifying <=1e-14 operators & computing independent references (A-H1..A-H8, UC_S1)...", flush=True)
    refs_arrays, refs_meta = verify_and_compute_references()
    (RAW_DIR / "c3_references.json").write_text(json.dumps(refs_meta, indent=2) + "\n")

    # 1. A_holdout: 8 models x 2 targets = 16 rows
    a_holdout_results: dict[str, Any] = {}
    for spec in A_HOLDOUT_CASES:
        cid = spec["id"]
        n = math.prod(spec["shape"])
        timeout_s = 120.0 if n <= 4096 else 180.0
        u_ref = refs_arrays[cid]
        proxy = refs_meta[cid]["proxy_a001"]
        print(f"[A4] Calibrating {cid} (n={n}) over 7 tolerances...", flush=True)

        calib: dict[str, list[dict[str, Any]]] = {}
        for arm in ALL_ARMS:
            calib[arm] = calibrate_7_timing_blind(cid, arm, A_RTOLS_7, 1e-7, u_ref, proxy, A_NEW, timeout_s, mol_mode=False)

        target_blocks: dict[str, Any] = {}
        for target in (1e-5, 1e-7):
            tkey = f"{target:.0e}"
            # Anchor matching against rc2_banded if possible
            anchor_m = match_curves(calib["rc2_banded"], calib["rc2_banded"], target)
            matched_rows: dict[str, dict[str, Any]] = {}
            match_status: dict[str, str] = {}
            if anchor_m["status"] == "MATCHED":
                anchor_row = next(x for x in calib["rc2_banded"] if x["id"] == anchor_m["baseline"])
                matched_rows["rc2_banded"] = anchor_row
                match_status["rc2_banded"] = "MATCHED"
                for arm in ALL_ARMS:
                    if arm == "rc2_banded":
                        continue
                    rows = calib[arm]
                    if not any(r["status"] == "success" for r in rows):
                        match_status[arm] = rows[0]["status"]
                        continue
                    m_res = match_curves(rows, [anchor_row], target)
                    match_status[arm] = m_res["status"]
                    if m_res["status"] == "MATCHED":
                        matched_rows[arm] = next(x for x in rows if x["id"] == m_res["candidate"])
            else:
                match_status["rc2_banded"] = calib["rc2_banded"][0]["status"] if not any(r["status"] == "success" for r in calib["rc2_banded"]) else "UNMATCHED"
                for arm in ALL_ARMS:
                    if arm != "rc2_banded":
                        match_status[arm] = "NO_RC2_ANCHOR"

            # Main warm rotated interleaved bench across rc2-anchor-matched arms
            bench_arms = [a for a in ALL_ARMS if a in matched_rows]
            warm_bench = None
            if len(bench_arms) >= 2:
                warm_bench = run_bin(
                    [
                        "bench",
                        "--case", cid,
                        "--arms", ",".join(bench_arms),
                        "--rtols", ",".join(matched_rows[a]["id"] for a in bench_arms),
                        "--atols", ",".join(f"{matched_rows[a]['atol']:.6g}" for a in bench_arms),
                        "--warmups", str(WARMUPS),
                        "--blocks", str(BLOCKS),
                    ],
                    timeout=900.0,
                )
                for a in bench_arms:
                    y_b = np.asarray(warm_bench["arms"][a]["y"], dtype=np.float64)
                    warm_bench["arms"][a]["error_a001"] = weighted_err(y_b, u_ref, A_NEW)
                    warm_bench["arms"][a]["y"] = None

            # Direct pairwise matching fallback for any (cand, base) not co-present in warm_bench
            pairwise_extra: dict[str, Any] = {}
            for cand in (*POLICY_ARMS, "fixed_simple_rule"):
                bases = LEDGER_BASE_ARMS if cand in POLICY_ARMS else ["rc2_banded"]
                for base in bases:
                    if warm_bench is not None and cand in warm_bench["arms"] and base in warm_bench["arms"]:
                        continue
                    st, cr, br = match_pair(calib[cand], calib[base], target)
                    if st == "MATCHED" and cr is not None and br is not None:
                        pb = run_bin(
                            [
                                "bench",
                                "--case", cid,
                                "--arms", f"{base},{cand}",
                                "--rtols", f"{br['id']},{cr['id']}",
                                "--atols", f"{br['atol']:.6g},{cr['atol']:.6g}",
                                "--warmups", str(WARMUPS),
                                "--blocks", str(BLOCKS),
                            ],
                            timeout=600.0,
                        )
                        for a in (base, cand):
                            y_p = np.asarray(pb["arms"][a]["y"], dtype=np.float64)
                            pb["arms"][a]["error_a001"] = weighted_err(y_p, u_ref, A_NEW)
                            pb["arms"][a]["y"] = None
                        pairwise_extra[f"{cand}__vs__{base}"] = pb

            # Cold rotated interleaved bench (5 blocks)
            cold_bench = None
            cold_arms_here = [a for a in (*COLD_BASE_ARMS, *POLICY_ARMS) if a in matched_rows]
            # Keep total runtime safely bounded: run cold on all 8 at 1e-5, and on n <= 4608 (or fast A-H8) at 1e-7
            run_cold = len(cold_arms_here) >= 2 and (target == 1e-5 or n <= 4608 or (
                warm_bench is not None and max(warm_bench["arms"][a]["median_wall_ms"] for a in cold_arms_here) < 2000.0
            ))
            if run_cold:
                cold_bench = run_bin(
                    [
                        "bench",
                        "--case", cid,
                        "--arms", ",".join(cold_arms_here),
                        "--rtols", ",".join(matched_rows[a]["id"] for a in cold_arms_here),
                        "--atols", ",".join(f"{matched_rows[a]['atol']:.6g}" for a in cold_arms_here),
                        "--warmups", "0",
                        "--blocks", str(COLD_BLOCKS),
                        "--cold",
                    ],
                    timeout=900.0,
                )
                for a in cold_arms_here:
                    y_c = np.asarray(cold_bench["arms"][a]["y"], dtype=np.float64)
                    cold_bench["arms"][a]["error_a001"] = weighted_err(y_c, u_ref, A_NEW)
                    cold_bench["arms"][a]["y"] = None

            best_under = {a: best_under_ceiling(calib[a], target) for a in ALL_ARMS}
            target_blocks[tkey] = {
                "target": target,
                "matched_rtols": {a: matched_rows[a]["rtol"] for a in bench_arms},
                "matched_errors": {a: matched_rows[a]["error"] for a in bench_arms},
                "match_status": match_status,
                "best_under_ceiling": {
                    a: ({"rtol": b["rtol"], "error": b["error"], "decision": b.get("decision")} if b else None)
                    for a, b in best_under.items()
                },
                "non_matched_summaries": {
                    a: {
                        "status": calib[a][0]["status"],
                        "typed_failure": calib[a][0].get("typed_failure"),
                        "min_error": min((r["error"] for r in calib[a] if r["error"] is not None), default=None),
                    }
                    for a in ALL_ARMS
                },
                "warm_bench": warm_bench,
                "pairwise_extra_bench": pairwise_extra,
                "cold_bench": cold_bench,
            }

        a_holdout_results[cid] = {
            "spec": spec,
            "reference": refs_meta[cid],
            "calibration": {
                a: [{k: v for k, v in r.items() if k != "decision"} for r in rows]
                for a, rows in calib.items()
            },
            "targets": target_blocks,
        }

    # 2. Historical MOL: 8 cases x 3 ceilings = 24 rows
    mol_data = json.loads(MOL_JSON.read_text())
    mol_results: dict[str, Any] = {}
    for mc in mol_data["cases"]:
        cid = mc["id"]
        src_mol = run_bin(["mol_source", "--json", str(MOL_JSON), "--case", cid])
        assert src_mol["source_parity_ok"] is True, f"MOL source parity failed on {cid}: {src_mol}"
        proxy = float(mc["reference_uncertainty_proxy"])
        print(f"[A4] Calibrating MOL {cid} (n={mc['n']})...", flush=True)

        calib_mol: dict[str, list[dict[str, Any]]] = {}
        for arm in MOL_ARMS:
            calib_mol[arm] = calibrate_7_timing_blind(
                cid, arm, MOL_RTOLS_7, 1e-9, np.empty(0), proxy, A_MOL, 120.0, mol_mode=True
            )

        mol_targets: dict[str, Any] = {}
        for target in (1e-5, 1e-7, 1e-9):
            tkey = f"{target:.0e}"
            anchor_m = match_curves(calib_mol["rc2_banded"], calib_mol["rc2_banded"], target)
            matched_rows = {}
            match_status = {}
            if anchor_m["status"] == "MATCHED":
                anchor_row = next(x for x in calib_mol["rc2_banded"] if x["id"] == anchor_m["baseline"])
                matched_rows["rc2_banded"] = anchor_row
                match_status["rc2_banded"] = "MATCHED"
                for arm in MOL_ARMS:
                    if arm == "rc2_banded":
                        continue
                    rows = calib_mol[arm]
                    if not any(r["status"] == "success" for r in rows):
                        match_status[arm] = rows[0]["status"]
                        continue
                    m_res = match_curves(rows, [anchor_row], target)
                    match_status[arm] = m_res["status"]
                    if m_res["status"] == "MATCHED":
                        matched_rows[arm] = next(x for x in rows if x["id"] == m_res["candidate"])
            bench_arms = [a for a in MOL_ARMS if a in matched_rows]
            warm_bench = None
            if len(bench_arms) >= 2:
                warm_bench = run_bin(
                    [
                        "mol_bench",
                        "--json", str(MOL_JSON),
                        "--case", cid,
                        "--arms", ",".join(bench_arms),
                        "--rtols", ",".join(matched_rows[a]["id"] for a in bench_arms),
                        "--atols", ",".join(f"{matched_rows[a]['atol']:.6g}" for a in bench_arms),
                        "--warmups", str(HIST_WARMUPS),
                        "--blocks", str(HIST_BLOCKS),
                    ],
                    timeout=300.0,
                )
                for a in bench_arms:
                    warm_bench["arms"][a]["y"] = None

            pairwise_extra = {}
            for cand in (*POLICY_ARMS, "fixed_simple_rule"):
                bases = ["rc2_banded", "fixed_simple_rule", "sparse_lu_sym_reuse", "p2"] if cand in POLICY_ARMS else ["rc2_banded"]
                for base in bases:
                    if warm_bench is not None and cand in warm_bench["arms"] and base in warm_bench["arms"]:
                        continue
                    st, cr, br = match_pair(calib_mol[cand], calib_mol[base], target)
                    if st == "MATCHED" and cr is not None and br is not None:
                        pb = run_bin(
                            [
                                "mol_bench",
                                "--json", str(MOL_JSON),
                                "--case", cid,
                                "--arms", f"{base},{cand}",
                                "--rtols", f"{br['id']},{cr['id']}",
                                "--atols", f"{br['atol']:.6g},{cr['atol']:.6g}",
                                "--warmups", str(HIST_WARMUPS),
                                "--blocks", str(HIST_BLOCKS),
                            ],
                            timeout=300.0,
                        )
                        for a in (base, cand):
                            pb["arms"][a]["y"] = None
                        pairwise_extra[f"{cand}__vs__{base}"] = pb

            mol_targets[tkey] = {
                "target": target,
                "matched_rtols": {a: matched_rows[a]["rtol"] for a in bench_arms},
                "match_status": match_status,
                "best_under_ceiling": {
                    a: ({"rtol": b["rtol"], "error": b["error"]} if (b := best_under_ceiling(calib_mol[a], target)) else None)
                    for a in MOL_ARMS
                },
                "non_matched_summaries": {
                    a: {
                        "status": calib_mol[a][0]["status"],
                        "min_error": min((r["error"] for r in calib_mol[a] if r["error"] is not None), default=None),
                    }
                    for a in MOL_ARMS
                },
                "warm_bench": warm_bench,
                "pairwise_extra_bench": pairwise_extra,
            }
        mol_results[cid] = {
            "source_parity": src_mol,
            "proxy": proxy,
            "targets": mol_targets,
        }

    # 3. Historical UC-S1 Sphere: 2 sizes x 2 targets = 4 rows
    uc_results: dict[str, Any] = {}
    for spec in UC_CASES:
        cid = spec["id"]
        u_ref = refs_arrays[cid]
        proxy = refs_meta[cid]["proxy_a001"]
        print(f"[A4] Calibrating {cid} (n={spec['n']})...", flush=True)

        calib_uc: dict[str, list[dict[str, Any]]] = {}
        for arm in UC_ARMS:
            calib_uc[arm] = calibrate_7_timing_blind(cid, arm, UC_RTOLS_7, 1e-6, u_ref, proxy, A_NEW, 180.0, mol_mode=False)

        uc_targets: dict[str, Any] = {}
        for target in (1e-4, 1e-6):
            tkey = f"{target:.0e}"
            anchor_m = match_curves(calib_uc["rc2_banded"], calib_uc["rc2_banded"], target)
            matched_rows = {}
            match_status = {}
            if anchor_m["status"] == "MATCHED":
                anchor_row = next(x for x in calib_uc["rc2_banded"] if x["id"] == anchor_m["baseline"])
                matched_rows["rc2_banded"] = anchor_row
                match_status["rc2_banded"] = "MATCHED"
                for arm in UC_ARMS:
                    if arm == "rc2_banded":
                        continue
                    rows = calib_uc[arm]
                    if not any(r["status"] == "success" for r in rows):
                        match_status[arm] = rows[0]["status"]
                        continue
                    m_res = match_curves(rows, [anchor_row], target)
                    match_status[arm] = m_res["status"]
                    if m_res["status"] == "MATCHED":
                        matched_rows[arm] = next(x for x in rows if x["id"] == m_res["candidate"])
            bench_arms = [a for a in UC_ARMS if a in matched_rows]
            warm_bench = None
            if len(bench_arms) >= 2:
                warm_bench = run_bin(
                    [
                        "bench",
                        "--case", cid,
                        "--arms", ",".join(bench_arms),
                        "--rtols", ",".join(matched_rows[a]["id"] for a in bench_arms),
                        "--atols", ",".join(f"{matched_rows[a]['atol']:.6g}" for a in bench_arms),
                        "--warmups", str(HIST_WARMUPS),
                        "--blocks", str(HIST_BLOCKS),
                    ],
                    timeout=600.0,
                )
                for a in bench_arms:
                    y_u = np.asarray(warm_bench["arms"][a]["y"], dtype=np.float64)
                    warm_bench["arms"][a]["error_a001"] = weighted_err(y_u, u_ref, A_NEW)
                    warm_bench["arms"][a]["y"] = None

            pairwise_extra = {}
            for cand in (*POLICY_ARMS, "fixed_simple_rule"):
                bases = ["rc2_banded", "fixed_simple_rule", "sparse_lu_sym_reuse", "p2", "pc_reuse"] if cand in POLICY_ARMS else ["rc2_banded"]
                for base in bases:
                    if warm_bench is not None and cand in warm_bench["arms"] and base in warm_bench["arms"]:
                        continue
                    st, cr, br = match_pair(calib_uc[cand], calib_uc[base], target)
                    if st == "MATCHED" and cr is not None and br is not None:
                        pb = run_bin(
                            [
                                "bench",
                                "--case", cid,
                                "--arms", f"{base},{cand}",
                                "--rtols", f"{br['id']},{cr['id']}",
                                "--atols", f"{br['atol']:.6g},{cr['atol']:.6g}",
                                "--warmups", str(HIST_WARMUPS),
                                "--blocks", str(HIST_BLOCKS),
                            ],
                            timeout=600.0,
                        )
                        for a in (base, cand):
                            y_p = np.asarray(pb["arms"][a]["y"], dtype=np.float64)
                            pb["arms"][a]["error_a001"] = weighted_err(y_p, u_ref, A_NEW)
                            pb["arms"][a]["y"] = None
                        pairwise_extra[f"{cand}__vs__{base}"] = pb

            uc_targets[tkey] = {
                "target": target,
                "matched_rtols": {a: matched_rows[a]["rtol"] for a in bench_arms},
                "match_status": match_status,
                "best_under_ceiling": {
                    a: ({"rtol": b["rtol"], "error": b["error"]} if (b := best_under_ceiling(calib_uc[a], target)) else None)
                    for a in UC_ARMS
                },
                "non_matched_summaries": {
                    a: {
                        "status": calib_uc[a][0]["status"],
                        "min_error": min((r["error"] for r in calib_uc[a] if r["error"] is not None), default=None),
                    }
                    for a in UC_ARMS
                },
                "warm_bench": warm_bench,
                "pairwise_extra_bench": pairwise_extra,
            }
        uc_results[cid] = {
            "spec": spec,
            "reference": refs_meta[cid],
            "targets": uc_targets,
        }

    # 4. Source-locked general_original (6 rows) + fine_supplement_diagnostic (21 rows) + oregonator_disputed_diagnostic (6 rows)
    vr5a_res = json.loads(git_blob(R2_HIST_COMMIT, "docs/vigilode_vr5a_release_switcher_20261129/RESULTS.json"))
    val_lock = json.loads(git_blob(R2_HIST_COMMIT, "docs/ssot/vigilode-r2-20261201/VALIDATION_LOCK.json"))
    proxy_by_gen = {(r["case"], float(r["ceiling"]), r["authority"]): float(r["proxy"]) for r in val_lock["general_visible_rows"]}

    general_original_rows = []
    general_fine_diag_rows = []
    for m in vr5a_res["general_matches"]:
        auth = m["authority"]
        ceil = float(m["ceiling"])
        case_name = m["case"]
        arms_brief = {
            arm_k: {
                "ok": v.get("ok"),
                "error": v.get("error"),
                "ns": v.get("ns"),
                "rtol": v.get("rtol"),
                "band": v.get("band"),
                "n": v.get("n"),
            }
            for arm_k, v in m.get("best", {}).items()
        }
        entry = {
            "case": case_name,
            "ceiling": ceil,
            "authority": auth,
            "proxy": proxy_by_gen.get((case_name, ceil, auth)),
            "source_locked_arms": arms_brief,
            "causal_router_disposition": "NOT_APPLICABLE_GENERAL_NON_MOL_BASELINE_PRESERVED",
        }
        if auth == "original":
            general_original_rows.append(entry)
        else:
            general_fine_diag_rows.append(entry)
    assert len(general_original_rows) == 6
    assert len(general_fine_diag_rows) == 21

    oregonator_diag_rows = [
        {
            "case": row["case"],
            "arm": row["arm"],
            "rtol": row.get("rtol"),
            "ok": row.get("ok"),
            "error": row.get("error"),
            "ns": row.get("ns"),
            "status": "UNRESOLVED_DISPUTED_REFERENCE_DIAGNOSTIC_ONLY",
        }
        for row in vr5a_res["oregonator_disputed_diagnostic"]
    ]
    assert len(oregonator_diag_rows) == 6

    total_wall_s = time.perf_counter() - t_start
    campaign = {
        "schema": "vigilode-dual-a4-campaign-v1",
        "node": "A4",
        "track": "routing",
        "source_commit": source_commit,
        "binary_sha256": binary_sha256,
        "timing_authority": "diagnostic_only",
        "host": HOST_STR,
        "profile": PROFILE_STR,
        "threads": 1,
        "pinned_cpu": 0,
        "warmups": WARMUPS,
        "blocks": BLOCKS,
        "cold_blocks": COLD_BLOCKS,
        "hist_warmups": HIST_WARMUPS,
        "hist_blocks": HIST_BLOCKS,
        "max_nominal_tolerances": 7,
        "campaign_wall_s": total_wall_s,
        "a_holdout": a_holdout_results,
        "historical_mol": mol_results,
        "historical_uc_sphere": uc_results,
        "historical_general_original": general_original_rows,
        "separate_diagnostics": {
            "general_fine_supplement_diagnostic": general_fine_diag_rows,
            "vr5a_oregonator_disputed_diagnostic": oregonator_diag_rows,
        },
    }
    campaign_path = RAW_DIR / "c8_a4_campaign.json"
    campaign_path.write_text(json.dumps(campaign, indent=2) + "\n")
    ev_sha = sha256_file(campaign_path)
    ev_rel = "research/vigilode_dual/nodes/A4/raw/c8_a4_campaign.json"

    # Write replay-verified observations.jsonl
    ledger_path = A4_DIR / "observations.jsonl"
    if ledger_path.exists():
        ledger_path.unlink()

    # A_holdout observations (split="holdout")
    for spec in A_HOLDOUT_CASES:
        cid = spec["id"]
        cdata = a_holdout_results[cid]
        proxy = cdata["reference"]["proxy_a001"]
        ref_str = f"{cdata['reference']['primary_method']} vs {cdata['reference']['secondary_method']}"
        for target in (1e-5, 1e-7):
            tkey = f"{target:.0e}"
            tb = cdata["targets"][tkey]
            wb_arms = (tb["warm_bench"] or {}).get("arms", {})
            pw = tb["pairwise_extra_bench"]
            nm = tb["non_matched_summaries"]

            for cand in (*POLICY_ARMS, "fixed_simple_rule"):
                bases = LEDGER_BASE_ARMS if cand in POLICY_ARMS else ["rc2_banded"]
                for base in bases:
                    ctx = {
                        "scope": f"A4/holdout/{spec['group']}/{cid}/t{tkey}/warm",
                        "case": cid,
                        "baseline_id": base,
                        "target": target,
                        "reference": ref_str,
                        "output": "endpoint",
                        "metric": "wall",
                        "host": HOST_STR,
                        "profile": PROFILE_STR,
                        "threads": 1,
                    }
                    pair_key = f"{cand}__vs__{base}"
                    if cand in wb_arms and base in wb_arms:
                        c_arm, b_arm = wb_arms[cand], wb_arms[base]
                    elif pair_key in pw:
                        p_arms = pw[pair_key]["arms"]
                        c_arm, b_arm = p_arms.get(cand), p_arms.get(base)
                    else:
                        c_arm, b_arm = wb_arms.get(cand), wb_arms.get(base)

                    paired = (
                        [{"baseline": float(bt), "candidate": float(ct)} for bt, ct in zip(b_arm["wall_ms_samples"], c_arm["wall_ms_samples"])]
                        if (c_arm is not None and b_arm is not None)
                        else []
                    )
                    rec = {
                        "split": "holdout",
                        "context": ctx,
                        "implementation": f"vigilode_a4:{cand}@{source_commit[:12]}",
                        "baseline_implementation": f"vigilode_a4:{base}@{source_commit[:12]}",
                        "recipe_id": arm_recipe_id(cand),
                        "source_commit": source_commit,
                        "binary_sha256": binary_sha256,
                        "evidence_path": ev_rel,
                        "evidence_sha256": ev_sha,
                        "candidate": arm_payload_from_bench(c_arm, "error_a001", proxy, ctx, nm.get(cand)),
                        "baseline": arm_payload_from_bench(b_arm, "error_a001", proxy, ctx, nm.get(base)),
                        "paired_times": paired,
                    }
                    append_record(ledger_path, rec, A4_WT)

            if tb["cold_bench"] is not None:
                cb_arms = tb["cold_bench"]["arms"]
                for cand in POLICY_ARMS:
                    for base in COLD_BASE_ARMS:
                        if cand not in cb_arms or base not in cb_arms:
                            continue
                        ctx = {
                            "scope": f"A4/holdout/{spec['group']}/{cid}/t{tkey}/cold",
                            "case": cid,
                            "baseline_id": base,
                            "target": target,
                            "reference": ref_str,
                            "output": "endpoint",
                            "metric": "wall",
                            "host": HOST_STR,
                            "profile": PROFILE_STR,
                            "threads": 1,
                        }
                        paired = [
                            {"baseline": float(bt), "candidate": float(ct)}
                            for bt, ct in zip(cb_arms[base]["wall_ms_samples"], cb_arms[cand]["wall_ms_samples"])
                        ]
                        rec = {
                            "split": "holdout",
                            "context": ctx,
                            "implementation": f"vigilode_a4:{cand}_cold@{source_commit[:12]}",
                            "baseline_implementation": f"vigilode_a4:{base}_cold@{source_commit[:12]}",
                            "recipe_id": arm_recipe_id(cand),
                            "source_commit": source_commit,
                            "binary_sha256": binary_sha256,
                            "evidence_path": ev_rel,
                            "evidence_sha256": ev_sha,
                            "candidate": arm_payload_from_bench(cb_arms[cand], "error_a001", proxy, ctx),
                            "baseline": arm_payload_from_bench(cb_arms[base], "error_a001", proxy, ctx),
                            "paired_times": paired,
                        }
                        append_record(ledger_path, rec, A4_WT)

    # Historical MOL observations (split="historical")
    for mc in mol_data["cases"]:
        cid = mc["id"]
        mdata = mol_results[cid]
        proxy = mdata["proxy"]
        ref_str = "MOL_REFERENCES.json (" + "+".join(mc.get("reference_methods", [])) + ")"
        for target in (1e-5, 1e-7, 1e-9):
            tkey = f"{target:.0e}"
            tb = mdata["targets"][tkey]
            wb_arms = (tb["warm_bench"] or {}).get("arms", {})
            pw = tb["pairwise_extra_bench"]
            nm = tb["non_matched_summaries"]
            for cand in (*POLICY_ARMS, "fixed_simple_rule"):
                bases = ["rc2_banded", "fixed_simple_rule", "sparse_lu_sym_reuse", "p2"] if cand in POLICY_ARMS else ["rc2_banded"]
                for base in bases:
                    ctx = {
                        "scope": f"A4/historical/mol/{cid}/t{tkey}/warm",
                        "case": cid,
                        "baseline_id": base,
                        "target": target,
                        "reference": ref_str,
                        "output": "endpoint",
                        "metric": "wall",
                        "host": HOST_STR,
                        "profile": PROFILE_STR,
                        "threads": 1,
                    }
                    pair_key = f"{cand}__vs__{base}"
                    if cand in wb_arms and base in wb_arms:
                        c_arm, b_arm = wb_arms[cand], wb_arms[base]
                    elif pair_key in pw:
                        p_arms = pw[pair_key]["arms"]
                        c_arm, b_arm = p_arms.get(cand), p_arms.get(base)
                    else:
                        c_arm, b_arm = wb_arms.get(cand), wb_arms.get(base)
                    paired = (
                        [{"baseline": float(bt), "candidate": float(ct)} for bt, ct in zip(b_arm["wall_ms_samples"], c_arm["wall_ms_samples"])]
                        if (c_arm is not None and b_arm is not None)
                        else []
                    )
                    rec = {
                        "split": "historical",
                        "context": ctx,
                        "implementation": f"vigilode_a4:{cand}@{source_commit[:12]}",
                        "baseline_implementation": f"vigilode_a4:{base}@{source_commit[:12]}",
                        "recipe_id": arm_recipe_id(cand),
                        "source_commit": source_commit,
                        "binary_sha256": binary_sha256,
                        "evidence_path": ev_rel,
                        "evidence_sha256": ev_sha,
                        "candidate": arm_payload_from_bench(c_arm, "error_vr5a", proxy, ctx, nm.get(cand)),
                        "baseline": arm_payload_from_bench(b_arm, "error_vr5a", proxy, ctx, nm.get(base)),
                        "paired_times": paired,
                    }
                    append_record(ledger_path, rec, A4_WT)

    # Historical UC-S1 observations (split="historical")
    for spec in UC_CASES:
        cid = spec["id"]
        udata = uc_results[cid]
        proxy = udata["reference"]["proxy_a001"]
        ref_str = f"{udata['reference']['primary_method']} vs {udata['reference']['secondary_method']}"
        for target in (1e-4, 1e-6):
            tkey = f"{target:.0e}"
            tb = udata["targets"][tkey]
            wb_arms = (tb["warm_bench"] or {}).get("arms", {})
            pw = tb["pairwise_extra_bench"]
            nm = tb["non_matched_summaries"]
            for cand in (*POLICY_ARMS, "fixed_simple_rule"):
                bases = ["rc2_banded", "fixed_simple_rule", "sparse_lu_sym_reuse", "p2", "pc_reuse"] if cand in POLICY_ARMS else ["rc2_banded"]
                for base in bases:
                    ctx = {
                        "scope": f"A4/historical/uc_sphere/{cid}/t{tkey}/warm",
                        "case": cid,
                        "baseline_id": base,
                        "target": target,
                        "reference": ref_str,
                        "output": "endpoint",
                        "metric": "wall",
                        "host": HOST_STR,
                        "profile": PROFILE_STR,
                        "threads": 1,
                    }
                    pair_key = f"{cand}__vs__{base}"
                    if cand in wb_arms and base in wb_arms:
                        c_arm, b_arm = wb_arms[cand], wb_arms[base]
                    elif pair_key in pw:
                        p_arms = pw[pair_key]["arms"]
                        c_arm, b_arm = p_arms.get(cand), p_arms.get(base)
                    else:
                        c_arm, b_arm = wb_arms.get(cand), wb_arms.get(base)
                    paired = (
                        [{"baseline": float(bt), "candidate": float(ct)} for bt, ct in zip(b_arm["wall_ms_samples"], c_arm["wall_ms_samples"])]
                        if (c_arm is not None and b_arm is not None)
                        else []
                    )
                    rec = {
                        "split": "historical",
                        "context": ctx,
                        "implementation": f"vigilode_a4:{cand}@{source_commit[:12]}",
                        "baseline_implementation": f"vigilode_a4:{base}@{source_commit[:12]}",
                        "recipe_id": arm_recipe_id(cand),
                        "source_commit": source_commit,
                        "binary_sha256": binary_sha256,
                        "evidence_path": ev_rel,
                        "evidence_sha256": ev_sha,
                        "candidate": arm_payload_from_bench(c_arm, "error_a001", proxy, ctx, nm.get(cand)),
                        "baseline": arm_payload_from_bench(b_arm, "error_a001", proxy, ctx, nm.get(base)),
                        "paired_times": paired,
                    }
                    append_record(ledger_path, rec, A4_WT)

    rows = read_ledger(ledger_path)
    pareto_receipts: dict[str, Any] = {}
    for cid_p in ("A-H1", "A-H3", "A-H5", "A-H8"):
        for tkey in ("1e-05", "1e-07"):
            ctx_p = next(
                (
                    r["evaluation"]["context"]
                    for r in rows
                    if r["evaluation"]["context"]["case"] == cid_p
                    and r["evaluation"]["context"]["baseline_id"] == "rc2_banded"
                    and r["evaluation"]["context"]["scope"].endswith(f"/t{tkey}/warm")
                ),
                None,
            )
            if ctx_p is not None:
                pareto_receipts[f"{cid_p}_t{tkey}_vs_rc2"] = pareto(rows, ctx_p)
    (RAW_DIR / "pareto_receipts.json").write_text(json.dumps(pareto_receipts, indent=2) + "\n")

    counts: dict[str, int] = {}
    for r in rows:
        st = r["evaluation"]["status"]
        counts[st] = counts.get(st, 0) + 1
    print(f"[A4] Campaign complete in {total_wall_s:.1f}s! Observations: {len(rows)}, statuses: {counts}", flush=True)


if __name__ == "__main__":
    assert len(sys.argv) == 3, "usage: run_a4.py <source_commit> <binary_sha256>"
    run_campaign(sys.argv[1], sys.argv[2])
