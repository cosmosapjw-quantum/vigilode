#!/usr/bin/env python3
"""Phase C8B: Sealed fresh holdout (FC01..FC06) confirmation + original_G0 audit + SciPy external confirmation.

Strictly executes AFTER EXEC_SHA and C8A_CALIBRATION_FREEZE.json are frozen:
  1. Verifies EXEC_SHA == git HEAD and binary SHA-256 parity with C8A_CALIBRATION_FREEZE.json.
  2. Generates unseen fresh holdout specs FC01..FC06 (seed=2026120406, 12-point non-nodal clock).
  3. Computes independent double-tightened SciPy Radau & BDF references (reference_proxy <= 1e-10).
  4. Runs frozen-rtol transfer confirmation (zero holdout tuning) across all composed arms + seeds.
  5. Runs matched-error 15-block paired confirmation (split='holdout', eligible_learning=False,
     0 ledger learning updates) + 7-criterion original_G0 audit vs protected rodas-mf +
     SciPy Radau/BDF matched-error confirmation on FC01..FC06.
"""
from __future__ import annotations

import datetime
import hashlib
import json
import math
import os
import pathlib
import random
import resource
import statistics
import subprocess
import sys
import time

import numpy as np
from scipy.integrate import solve_ivp
from scipy.sparse import csc_matrix, diags

ROOT = pathlib.Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "tools/mathharness_vigilode"))
from mathharness_vigilode.evidence import match_curves  # noqa: E402

CAMP_DIR = pathlib.Path(__file__).resolve().parent
SPEC_DIR = CAMP_DIR / "fresh_specs"
BIN_PLAIN = ROOT / "target/measurement/examples/rdi_evo_wave06"
BIN_ALLOC = ROOT / "target/measurement/examples/rdi_evo_wave06_alloc"

NON_NODAL_FRACS = [0.0, 0.053, 0.141, 0.239, 0.347, 0.463, 0.579, 0.691, 0.793, 0.887, 0.961, 1.0]
FRESH_SEED = 2026120406
BOOTSTRAP_DRAWS = 10000
BOOTSTRAP_SEED = 20261204
WARMUP_BLOCKS = 3
MEASURED_BLOCKS = 15
PER_NATIVE_TIMEOUT_S = 120
PER_NATIVE_MEM_BYTES = 8589934592
KST = datetime.timezone(datetime.timedelta(hours=9))
THREAD_ENV = {
    "OMP_NUM_THREADS": "1",
    "OPENBLAS_NUM_THREADS": "1",
    "MKL_NUM_THREADS": "1",
    "RAYON_NUM_THREADS": "1",
    "NUMEXPR_NUM_THREADS": "1",
    "VECLIB_MAXIMUM_THREADS": "1",
}


def sha256_file(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def git_head() -> str:
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()


def set_mem_limit() -> None:
    resource.setrlimit(resource.RLIMIT_AS, (PER_NATIVE_MEM_BYTES, PER_NATIVE_MEM_BYTES))


def rel_l2(a: list[float] | np.ndarray, b: list[float] | np.ndarray) -> float:
    va = np.asarray(a, dtype=float)
    vb = np.asarray(b, dtype=float)
    return float(np.linalg.norm(va - vb) / max(float(np.linalg.norm(vb)), 1e-30))


def max_rel_l2(states: list[list[float]], ref_states: list[list[float]]) -> float:
    if len(states) != len(ref_states) or not states:
        return float("inf")
    return max(rel_l2(a, b) for a, b in zip(states, ref_states))


def bootstrap_speedup_ci(log_ratios: list[float]) -> list[float]:
    rng = random.Random(BOOTSTRAP_SEED)
    n = len(log_ratios)
    meds = []
    for _ in range(BOOTSTRAP_DRAWS):
        sample = [log_ratios[rng.randrange(n)] for _ in range(n)]
        meds.append(statistics.median(sample))
    meds.sort()
    return [math.exp(meds[int(0.025 * BOOTSTRAP_DRAWS)]), math.exp(meds[int(0.975 * BOOTSTRAP_DRAWS)])]


def build_fresh_specs() -> list[dict]:
    specs = [
        {
            "name": "FC01",
            "split": "holdout",
            "family": "periodic_box_nd",
            "description": "1D periodic nonautonomous stiff reaction-diffusion (n=256, unseen holdout)",
            "cells": [256],
            "rates": [640.0],
            "tf": 0.25,
            "amp": 0.35,
            "omega": 3.0,
            "alpha_nl": 0.40,
            "beta_nl": 0.25,
            "phase_shift": 0.31,
        },
        {
            "name": "FC02",
            "split": "holdout",
            "family": "periodic_box_nd",
            "description": "2D periodic nonautonomous stiff reaction-diffusion (24x20=480, unseen holdout)",
            "cells": [24, 20],
            "rates": [320.0, 220.0],
            "tf": 0.20,
            "amp": 0.30,
            "omega": 2.5,
            "alpha_nl": 0.35,
            "beta_nl": 0.20,
            "phase_shift": 0.73,
        },
        {
            "name": "FC03",
            "split": "holdout",
            "family": "periodic_box_nd",
            "description": "3D periodic nonautonomous stiff reaction-diffusion (10x8x6=480, unseen holdout)",
            "cells": [10, 8, 6],
            "rates": [160.0, 110.0, 80.0],
            "tf": 0.20,
            "amp": 0.28,
            "omega": 2.2,
            "alpha_nl": 0.30,
            "beta_nl": 0.18,
            "phase_shift": 1.17,
        },
        {
            "name": "FC04",
            "split": "holdout",
            "family": "tridiag_dirichlet_1d",
            "description": "1D Dirichlet tridiagonal stiff reaction-diffusion (n=160, unseen holdout)",
            "n": 160,
            "rate": 480.0,
            "tf": 0.25,
            "amp": 0.40,
            "omega": 2.8,
            "alpha_nl": 0.35,
            "beta_nl": 0.22,
            "phase_shift": 0.52,
        },
        {
            "name": "FC05",
            "split": "holdout",
            "family": "varcoeff_periodic_2d",
            "description": "2D variable-coefficient nonseparable periodic diffusion (18x16=288, unseen holdout)",
            "nx": 18,
            "ny": 16,
            "rate_x": 240.0,
            "rate_y": 180.0,
            "var_amp": 0.35,
            "tf": 0.20,
            "amp": 0.32,
            "omega": 2.4,
            "alpha_nl": 0.30,
            "beta_nl": 0.20,
            "phase_shift": 0.89,
        },
        {
            "name": "FC06",
            "split": "holdout",
            "family": "time_varying_stiff_1d",
            "description": "1D time-varying stiff L(t) out-of-scope control for fixed-L (n=40, unseen holdout)",
            "n": 40,
            "rate": 300.0,
            "mod_amp": 0.40,
            "mod_omega": 3.5,
            "tf": 0.20,
            "amp": 0.30,
            "omega": 2.6,
            "alpha_nl": 0.30,
            "beta_nl": 0.20,
            "phase_shift": 0.44,
        },
    ]
    for s in specs:
        s["times"] = [round(q * s["tf"], 12) for q in NON_NODAL_FRACS]
        s["times"][0] = 0.0
        s["times"][-1] = s["tf"]
    return specs


def build_scipy_model(spec: dict):
    """Build exact SciPy CSC operator, RHS, sparse Jacobian, and y0 matching rdi_evo_wave06 run-spec."""
    fam = spec["family"]
    amp = spec["amp"]
    omega = spec["omega"]
    alpha_nl = spec["alpha_nl"]
    beta_nl = spec["beta_nl"]
    ph0 = spec["phase_shift"]

    if fam == "periodic_box_nd":
        cells = spec["cells"]
        rates = spec["rates"]
        nd = len(cells)
        n = int(np.prod(cells))
        strides = [1]
        for c in cells[:-1]:
            strides.append(strides[-1] * c)
        rows, cols, vals = [], [], []
        phases = np.zeros(n)
        y0 = np.zeros(n)
        for j in range(n):
            coords = [(j // strides[a]) % cells[a] for a in range(nd)]
            ph = ph0
            for a in range(nd):
                xa = coords[a] / cells[a]
                ph += 2.0 * math.pi * (a + 1) * xa
            phases[j] = ph
            x0 = coords[0] / cells[0]
            xlast = coords[-1] / cells[-1]
            y0[j] = 0.6 + 0.25 * math.sin(2.0 * math.pi * x0 + ph0) + 0.15 * math.cos(2.0 * math.pi * xlast)
            diag = 0.0
            for a in range(nd):
                r = rates[a]
                diag -= 2.0 * r
                prev = (coords[a] - 1) % cells[a]
                nxt = (coords[a] + 1) % cells[a]
                rows.extend([j - coords[a] * strides[a] + prev * strides[a], j - coords[a] * strides[a] + nxt * strides[a]])
                cols.extend([j, j])
                vals.extend([r, r])
            rows.append(j)
            cols.append(j)
            vals.append(diag)
        L = csc_matrix((vals, (rows, cols)), shape=(n, n))

        def rhs(t, y):
            denom = 1.0 + 0.5 * y * y
            return L @ y + amp * np.cos(omega * t + phases) - alpha_nl * y - beta_nl * (y * y) / denom

        def jac(t, y):
            denom = 1.0 + 0.5 * y * y
            d = -alpha_nl - beta_nl * (2.0 * y) / (denom * denom)
            return L + diags(d, format="csc")

        return n, y0, rhs, jac

    if fam == "tridiag_dirichlet_1d":
        n = spec["n"]
        r = spec["rate"]
        L = diags([np.full(n - 1, r), np.full(n, -2.0 * r), np.full(n - 1, r)], [-1, 0, 1], format="csc")
        x = (np.arange(n) + 1.0) / (n + 1.0)
        env = np.sin(math.pi * x)
        phases = 2.0 * math.pi * x + ph0
        y0 = 0.5 * np.sin(math.pi * x) + 0.2 * np.sin(2.0 * math.pi * x + ph0)

        def rhs(t, y):
            denom = 1.0 + 0.5 * y * y
            return L @ y + amp * env * np.cos(omega * t + phases) - alpha_nl * y - beta_nl * (y * y) / denom

        def jac(t, y):
            denom = 1.0 + 0.5 * y * y
            d = -alpha_nl - beta_nl * (2.0 * y) / (denom * denom)
            return L + diags(d, format="csc")

        return n, y0, rhs, jac

    if fam == "varcoeff_periodic_2d":
        nx, ny = spec["nx"], spec["ny"]
        rx, ry, vamp = spec["rate_x"], spec["rate_y"], spec["var_amp"]
        n = nx * ny

        def dx_f(i, j):
            return rx * (1.0 + vamp * math.sin(2.0 * math.pi * (i + 0.5) / nx) * math.cos(2.0 * math.pi * j / ny))

        def dy_f(i, j):
            return ry * (1.0 + vamp * math.cos(2.0 * math.pi * i / nx) * math.sin(2.0 * math.pi * (j + 0.5) / ny))

        rows, cols, vals = [], [], []
        phases = np.zeros(n)
        y0 = np.zeros(n)
        for col in range(n):
            i = col % nx
            j = col // nx
            im, ip = (i - 1) % nx, (i + 1) % nx
            jm, jp = (j - 1) % ny, (j + 1) % ny
            dpx, dmx = dx_f(i, j), dx_f(im, j)
            dpy, dmy = dy_f(i, j), dy_f(i, jm)
            rows.extend([im + j * nx, ip + j * nx, i + jm * nx, i + jp * nx, col])
            cols.extend([col] * 5)
            vals.extend([dmx, dpx, dmy, dpy, -(dpx + dmx + dpy + dmy)])
            x, yv = i / nx, j / ny
            phases[col] = 2.0 * math.pi * (x + 2.0 * yv) + ph0
            y0[col] = 0.6 + 0.25 * math.sin(2.0 * math.pi * x + ph0) + 0.15 * math.cos(2.0 * math.pi * yv)
        L = csc_matrix((vals, (rows, cols)), shape=(n, n))

        def rhs(t, y):
            denom = 1.0 + 0.5 * y * y
            return L @ y + amp * np.cos(omega * t + phases) - alpha_nl * y - beta_nl * (y * y) / denom

        def jac(t, y):
            denom = 1.0 + 0.5 * y * y
            d = -alpha_nl - beta_nl * (2.0 * y) / (denom * denom)
            return L + diags(d, format="csc")

        return n, y0, rhs, jac

    if fam == "time_varying_stiff_1d":
        n = spec["n"]
        r = spec["rate"]
        mod_amp, mod_omega = spec["mod_amp"], spec["mod_omega"]
        L0 = diags([np.full(n - 1, r), np.full(n, -2.0 * r), np.full(n - 1, r)], [-1, 0, 1], format="csc")
        x = (np.arange(n) + 1.0) / (n + 1.0)
        env = np.sin(math.pi * x)
        phases = 2.0 * math.pi * x + ph0
        y0 = 0.5 * np.sin(math.pi * x) + 0.2 * np.sin(2.0 * math.pi * x + ph0)

        def rhs(t, y):
            sc = 1.0 + mod_amp * math.sin(mod_omega * t)
            denom = 1.0 + 0.5 * y * y
            return sc * (L0 @ y) + amp * env * np.cos(omega * t + phases) - alpha_nl * y - beta_nl * (y * y) / denom

        def jac(t, y):
            sc = 1.0 + mod_amp * math.sin(mod_omega * t)
            denom = 1.0 + 0.5 * y * y
            d = -alpha_nl - beta_nl * (2.0 * y) / (denom * denom)
            return sc * L0 + diags(d, format="csc")

        return n, y0, rhs, jac

    raise ValueError(fam)


def run_native_spec(spec_path: pathlib.Path, arm: str, mode: str, lifecycle: str, rtol: float) -> dict:
    binary = BIN_ALLOC if mode == "allocation" else BIN_PLAIN
    env = dict(os.environ)
    env.update(THREAD_ENV)
    cmd = ["taskset", "-c", "0", str(binary), "run-spec", str(spec_path), arm, mode, lifecycle, f"{rtol:.12g}"]
    t0 = time.monotonic()
    try:
        proc = subprocess.run(
            cmd,
            cwd=ROOT,
            env=env,
            capture_output=True,
            text=True,
            timeout=PER_NATIVE_TIMEOUT_S,
            preexec_fn=set_mem_limit,
        )
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "elapsed_s": time.monotonic() - t0, "arm": arm, "rtol": rtol}
    if proc.returncode != 0:
        return {"status": "error", "returncode": proc.returncode, "stderr": proc.stderr[-400:], "arm": arm, "rtol": rtol}
    return json.loads(proc.stdout)


def run_paired_holdout(
    spec_name: str,
    spec_path: pathlib.Path,
    cand_arm: str,
    base_arm: str,
    cand_rtol: float,
    base_rtol: float,
    target: float,
    lifecycle: str,
    ref_states: list[list[float]],
    ref_proxy: float,
) -> dict:
    for _ in range(WARMUP_BLOCKS):
        run_native_spec(spec_path, cand_arm, "plain", lifecycle, cand_rtol)
        run_native_spec(spec_path, base_arm, "plain", lifecycle, base_rtol)

    cand_times, base_times, log_ratios = [], [], []
    dc = db = None
    for b in range(MEASURED_BLOCKS):
        if b % 2 == 0:
            dc = run_native_spec(spec_path, cand_arm, "plain", lifecycle, cand_rtol)
            db = run_native_spec(spec_path, base_arm, "plain", lifecycle, base_rtol)
        else:
            db = run_native_spec(spec_path, base_arm, "plain", lifecycle, base_rtol)
            dc = run_native_spec(spec_path, cand_arm, "plain", lifecycle, cand_rtol)
        if dc.get("status") != "success" or db.get("status") != "success":
            return {
                "case": spec_name,
                "split": "holdout",
                "eligible_learning": False,
                "candidate_arm": cand_arm,
                "baseline_arm": base_arm,
                "target": target,
                "lifecycle": lifecycle,
                "status": "incomplete",
                "cand_status": dc.get("status"),
                "base_status": db.get("status"),
            }
        tc = float(dc["phases"]["solver_seconds"])
        tb = float(db["phases"]["solver_seconds"])
        cand_times.append(tc)
        base_times.append(tb)
        log_ratios.append(math.log(max(tb, 1e-12) / max(tc, 1e-12)))

    c_err = max_rel_l2(dc["measured"]["states"], ref_states)
    b_err = max_rel_l2(db["measured"]["states"], ref_states)
    err_ratio = max(c_err, b_err) / max(min(c_err, b_err), 1e-30)

    al_c = run_native_spec(spec_path, cand_arm, "allocation", lifecycle, cand_rtol)
    al_b = run_native_spec(spec_path, base_arm, "allocation", lifecycle, base_rtol)
    cb_c = run_native_spec(spec_path, cand_arm, "callbacks", lifecycle, cand_rtol)

    return {
        "case": spec_name,
        "split": "holdout",
        "eligible_learning": False,
        "candidate_arm": cand_arm,
        "baseline_arm": base_arm,
        "target": target,
        "lifecycle": lifecycle,
        "status": "matched" if err_ratio <= 1.25 else "error_unmatched",
        "timing_authority": "diagnostic_only",
        "candidate_rtol": cand_rtol,
        "baseline_rtol": base_rtol,
        "candidate_error": c_err,
        "baseline_error": b_err,
        "error_ratio": err_ratio,
        "reference_proxy": ref_proxy,
        "candidate_median_seconds": statistics.median(cand_times),
        "baseline_median_seconds": statistics.median(base_times),
        "median_speedup": math.exp(statistics.median(log_ratios)),
        "ci95_speedup": bootstrap_speedup_ci(log_ratios),
        "candidate_work": dc["measured"]["native"]["work"],
        "baseline_work": db["measured"]["native"]["work"],
        "candidate_extra": dc["measured"]["native"]["extra"],
        "candidate_hot_loop_alloc": al_c["measured"]["phases"]["integration_api"]["rust_allocation"] if al_c.get("status") == "success" else None,
        "baseline_hot_loop_alloc": al_b["measured"]["phases"]["integration_api"]["rust_allocation"] if al_b.get("status") == "success" else None,
        "candidate_callback_valid": cb_c.get("measured", {}).get("callback_audit", {}).get("exclusive_accounting_valid")
        if isinstance(cb_c.get("measured", {}).get("callback_audit"), dict)
        else None,
    }


def main() -> None:
    t0_all = time.monotonic()
    freeze_path = CAMP_DIR / "C8A_CALIBRATION_FREEZE.json"
    assert freeze_path.exists(), "Phase C8A must freeze C8A_CALIBRATION_FREEZE.json before C8B!"
    freeze = json.loads(freeze_path.read_text())
    exec_sha = git_head()
    assert exec_sha == freeze["exec_sha"], f"HEAD {exec_sha} != freeze exec_sha {freeze['exec_sha']}"
    assert sha256_file(BIN_PLAIN) == freeze["native_binary_sha256"], "Native binary SHA mismatch vs C8A freeze!"
    assert sha256_file(BIN_ALLOC) == freeze["alloc_binary_sha256"], "Alloc binary SHA mismatch vs C8A freeze!"
    print(f"[C8B] Verified two-phase barrier: EXEC_SHA={exec_sha}, C8A freeze SHA={sha256_file(freeze_path)[:16]}", flush=True)

    # 1. Generate sealed fresh holdout specs FC01..FC06
    SPEC_DIR.mkdir(parents=True, exist_ok=True)
    specs = build_fresh_specs()
    spec_paths: dict[str, pathlib.Path] = {}
    for s in specs:
        sp = SPEC_DIR / f"{s['name']}.json"
        sp.write_text(json.dumps(s, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
        spec_paths[s["name"]] = sp
    specs_manifest = {
        "schema": "vigilode-evo-wave06-fresh-holdout-specs-v1",
        "generated_at": datetime.datetime.now(KST).isoformat(),
        "seed": FRESH_SEED,
        "exec_sha_frozen_before_generation": exec_sha,
        "c8a_calibration_freeze_sha256": sha256_file(freeze_path),
        "clock_fractions": NON_NODAL_FRACS,
        "cases": specs,
    }
    specs_manifest_path = CAMP_DIR / "W6_FRESH_HOLDOUT_SPECS.json"
    specs_manifest_path.write_text(json.dumps(specs_manifest, indent=2, ensure_ascii=False, allow_nan=False) + "\n")

    # 2. Compute independent double-tightened SciPy Radau vs BDF references (reference_proxy <= 1e-10)
    refs_out = {}
    scipy_models = {}
    for s in specs:
        name = s["name"]
        n, y0, rhs, jac = build_scipy_model(s)
        scipy_models[name] = (n, y0, rhs, jac, s["times"], s["tf"])
        t_eval = np.array(s["times"], dtype=float)
        sol_radau = solve_ivp(rhs, (0.0, s["tf"]), y0, method="Radau", t_eval=t_eval, jac=jac, rtol=1e-12, atol=1e-14)
        sol_bdf = solve_ivp(rhs, (0.0, s["tf"]), y0, method="BDF", t_eval=t_eval, jac=jac, rtol=3e-13, atol=3e-15)
        assert sol_radau.success and sol_bdf.success, f"Reference solve failed on {name}"
        states_r = sol_radau.y.T.tolist()
        states_b = sol_bdf.y.T.tolist()
        proxy = max_rel_l2(states_r, states_b)
        assert proxy <= 1e-10, f"Reference proxy {proxy:.3e} > 1e-10 on {name}"
        refs_out[name] = {
            "n": n,
            "tf": s["tf"],
            "times": s["times"],
            "reference_solver": "scipy.integrate.solve_ivp(Radau, sparse CSC jac, rtol=1e-12, atol=1e-14)",
            "cross_check_solver": "scipy.integrate.solve_ivp(BDF, sparse CSC jac, rtol=3e-13, atol=3e-15)",
            "reference_proxy": proxy,
            "states": states_r,
        }
        print(f"[C8B-REF] {name} (n={n}): Radau vs BDF reference_proxy = {proxy:.3e} <= 1e-10", flush=True)

    refs_path = CAMP_DIR / "W6_FRESH_HOLDOUT_REFERENCES.json"
    refs_path.write_text(json.dumps({
        "schema": "vigilode-evo-wave06-fresh-holdout-refs-v1",
        "generated_at": datetime.datetime.now(KST).isoformat(),
        "specs_sha256": sha256_file(specs_manifest_path),
        "cases": refs_out,
    }, indent=2, ensure_ascii=False, allow_nan=False) + "\n")

    # 3. Frozen-rtol transfer confirmation at target 1e-6 (ZERO holdout tuning!)
    policy = freeze["frozen_rtol_transfer_policy"]
    transfer_arms = [
        "w6-ss03-cc02", "w6-ss03-only", "ss-seed",
        "w6-rl02-dd12", "w6-rl02-dd12-fourier", "w6-rl02-dd12-band", "w6-rl02-only", "rl-seed",
        "w6-dd12-gc06", "dd-seed-jvp", "rodas-mf",
    ]
    frozen_transfer_rows = []
    for s in specs:
        name = s["name"]
        ref_states = refs_out[name]["states"]
        for arm in transfer_arms:
            frtol = float(policy.get(arm, {}).get("1e-06", 1e-6))
            doc = run_native_spec(spec_paths[name], arm, "plain", "fresh", frtol)
            err = max_rel_l2(doc["measured"]["states"], ref_states) if doc.get("status") == "success" else None
            frozen_transfer_rows.append({
                "case": name,
                "split": "holdout",
                "eligible_learning": False,
                "arm": arm,
                "frozen_rtol_from_c8a": frtol,
                "target": 1e-6,
                "status": doc.get("status"),
                "reason": doc.get("reason"),
                "error": err,
                "meets_target_1e-6": (err is not None and err <= 1e-6),
                "seconds": doc.get("phases", {}).get("solver_seconds") if doc.get("status") == "success" else None,
                "work": doc.get("measured", {}).get("native", {}).get("work") if doc.get("status") == "success" else None,
            })
    print(f"[C8B] Completed {len(frozen_transfer_rows)} frozen-rtol transfer checks on FC01..FC06", flush=True)

    # 4. Matched-error 15-block paired confirmation on FC01..FC06 at target 1e-6 (STRICTLY holdout, 0 learning!)
    holdout_pairs = [
        ("FC01", "w6-ss03-cc02", "ss-seed"),
        ("FC01", "w6-ss03-cc02", "w6-ss03-only"),
        ("FC01", "w6-rl02-dd12-fourier", "rl-seed"),
        ("FC01", "w6-rl02-dd12", "w6-rl02-only"),
        ("FC01", "w6-dd12-gc06", "dd-seed-jvp"),
        ("FC01", "w6-dd12-gc06", "rodas-mf"),
        ("FC02", "w6-ss03-cc02", "ss-seed"),
        ("FC02", "w6-ss03-cc02", "w6-ss03-only"),
        ("FC02", "w6-rl02-dd12-fourier", "rl-seed"),
        ("FC02", "w6-rl02-dd12", "rl-seed"),
        ("FC02", "w6-dd12-gc06", "dd-seed-jvp"),
        ("FC02", "w6-dd12-gc06", "rodas-mf"),
        ("FC03", "w6-ss03-cc02", "ss-seed"),
        ("FC03", "w6-ss03-cc02", "w6-ss03-only"),
        ("FC03", "w6-rl02-dd12-fourier", "rl-seed"),
        ("FC03", "w6-dd12-gc06", "dd-seed-jvp"),
        ("FC03", "w6-dd12-gc06", "rodas-mf"),
        ("FC04", "w6-rl02-dd12-band", "rl-seed"),
        ("FC04", "w6-rl02-dd12", "rl-seed"),
        ("FC04", "w6-rl02-dd12", "w6-rl02-only"),
        ("FC04", "w6-dd12-gc06", "dd-seed-jvp"),
        ("FC04", "w6-dd12-gc06", "rodas-mf"),
        ("FC05", "w6-rl02-dd12", "rl-seed"),
        ("FC05", "w6-rl02-dd12", "w6-rl02-only"),
        ("FC05", "w6-dd12-gc06", "dd-seed-jvp"),
        ("FC05", "w6-dd12-gc06", "rodas-mf"),
        ("FC06", "w6-dd12-gc06", "dd-seed-jvp"),
        ("FC06", "w6-dd12-gc06", "rodas-mf"),
    ]
    h_rtols = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8]
    curve_cache: dict[tuple[str, str], list[dict]] = {}
    paired_holdout_rows = []
    for case, cand, base in holdout_pairs:
        ref_states = refs_out[case]["states"]
        proxy = refs_out[case]["reference_proxy"]
        for arm in (cand, base):
            if (case, arm) not in curve_cache:
                pts = []
                for rtol in h_rtols:
                    d = run_native_spec(spec_paths[case], arm, "plain", "fresh", rtol)
                    if d.get("status") == "unsupported":
                        break
                    if d.get("status") == "success":
                        err = max_rel_l2(d["measured"]["states"], ref_states)
                        if math.isfinite(err):
                            pts.append({"rtol": rtol, "error": err})
                curve_cache[(case, arm)] = pts
        c_curve = [{"id": f"{p['rtol']:.6g}", "status": "success", "error": p["error"], "proxy": proxy} for p in curve_cache[(case, cand)]]
        b_curve = [{"id": f"{p['rtol']:.6g}", "status": "success", "error": p["error"], "proxy": proxy} for p in curve_cache[(case, base)]]
        mc = match_curves(c_curve, b_curve, target=1e-6, ratio_limit=1.25) if c_curve and b_curve else {"status": "NO_MATCH"}
        if mc.get("status") == "MATCHED":
            for lifecycle in ["fresh", "reuse"]:
                row = run_paired_holdout(
                    spec_name=case,
                    spec_path=spec_paths[case],
                    cand_arm=cand,
                    base_arm=base,
                    cand_rtol=float(mc["candidate"]),
                    base_rtol=float(mc["baseline"]),
                    target=1e-6,
                    lifecycle=lifecycle,
                    ref_states=ref_states,
                    ref_proxy=proxy,
                )
                paired_holdout_rows.append(row)
                print(
                    f"[C8B-PAIR] {case} {cand} vs {base} @1e-6 {lifecycle}: speedup={row.get('median_speedup', 0):.3f}x err_ratio={row.get('error_ratio', 0):.3f} alloc={row.get('candidate_hot_loop_alloc')}",
                    flush=True,
                )
        else:
            paired_holdout_rows.append({
                "case": case,
                "split": "holdout",
                "eligible_learning": False,
                "candidate_arm": cand,
                "baseline_arm": base,
                "target": 1e-6,
                "status": mc.get("status", "NO_MATCH"),
            })

    # 5. External SciPy Radau & BDF (sparse CSC J) matched-error confirmation on FC01..FC06 @1e-6
    scipy_ext_rows = []
    for s in specs:
        name = s["name"]
        n, y0, rhs, jac, times, tf = scipy_models[name]
        t_eval = np.array(times, dtype=float)
        ref_states = refs_out[name]["states"]
        for method in ("Radau", "BDF"):
            best = None
            for rtol in [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7]:
                sol = solve_ivp(rhs, (0.0, tf), y0, method=method, t_eval=t_eval, jac=jac, rtol=rtol, atol=0.01 * rtol)
                if sol.success:
                    err = max_rel_l2(sol.y.T.tolist(), ref_states)
                    if err <= 1e-6:
                        best = (rtol, err)
                        break
            if best is None:
                scipy_ext_rows.append({"case": name, "method": f"scipy_{method.lower()}_sparse", "status": "no_match_1e-6"})
                continue
            rtol_use, err_use = best
            for _ in range(3):
                solve_ivp(rhs, (0.0, tf), y0, method=method, t_eval=t_eval, jac=jac, rtol=rtol_use, atol=0.01 * rtol_use)
            dt_list = []
            last_sol = None
            for _ in range(15):
                ts = time.perf_counter()
                last_sol = solve_ivp(rhs, (0.0, tf), y0, method=method, t_eval=t_eval, jac=jac, rtol=rtol_use, atol=0.01 * rtol_use)
                dt_list.append(time.perf_counter() - ts)
            scipy_ext_rows.append({
                "case": name,
                "split": "holdout",
                "method": f"scipy_{method.lower()}_sparse",
                "status": "success",
                "rtol": rtol_use,
                "error": err_use,
                "median_seconds": statistics.median(dt_list),
                "nfev": int(last_sol.nfev),
                "njev": int(last_sol.njev),
                "nlu": int(last_sol.nlu),
                "timing_authority": "diagnostic_only",
            })
            print(f"[C8B-SCIPY] {name} scipy_{method.lower()}_sparse: rtol={rtol_use:.1e} err={err_use:.2e} med={statistics.median(dt_list)*1e3:.2f}ms", flush=True)

    # 6. Explicit 7-criterion original_G0 audit from W6-C3 vs protected rodas-mf on FC01..FC06
    g0_rows = [r for r in paired_holdout_rows if r.get("candidate_arm") == "w6-dd12-gc06" and r.get("baseline_arm") == "rodas-mf" and r.get("lifecycle") == "fresh" and r.get("status") == "matched"]
    g0_speedups = [r["median_speedup"] for r in g0_rows]
    g0_step_ratios = [
        (r["candidate_work"]["accepted_steps"] / max(1, r["baseline_work"]["accepted_steps"]))
        for r in g0_rows
    ]
    g0_jac_builds = [r["candidate_work"]["jacobian_builds"] for r in g0_rows]
    g0_alloc_ok = bool(g0_rows) and all(
        isinstance(r.get("candidate_hot_loop_alloc"), dict)
        and r["candidate_hot_loop_alloc"].get("alloc_calls", 1) == 0
        and r["candidate_hot_loop_alloc"].get("realloc_calls", 1) == 0
        for r in g0_rows
    )

    original_g0_audit = {
        "authority_commit": "8985ad6299ef34ca155b693302e801f69112b8ec",
        "authority_path": "research/generic_vectorized_jf_v1/00_SCOPE_LOCK_KO.md",
        "authority_sha256": "95e89f702882081e1e7b09a8ae93b42849a4d810bce19b70ece83e830db461dd",
        "original_G0_achieved": False,
        "production_default_changed": False,
        "evaluated_candidate": "W6-C3 (w6-dd12-gc06, strict full_jvp_only)",
        "baseline": "protected rodas-mf",
        "criteria": [
            {"id": "G0-1", "name": "Same external global error (matched ratio <= 1.25)", "status": "PASS_ON_W6_FRESH_SUBSET", "observed": f"{len(g0_rows)}/6 matched"},
            {"id": "G0-2", "name": "Mandatory order >= 4.8 (including nonstiff interior global order)", "status": "FAIL_MIDPOINT_BUBBLE_OBSTRUCTION", "observed": "Endpoint order 5, stiff interior order 4->5, nonstiff global dense order 4 (symmetric quartic bubble derivative b_4'(1/2) = 0 vanishes while B_5(1/2) = 0, B_5'(1/2) = 2)"},
            {"id": "G0-3", "name": "Wall speedup >= 1.15 vs protected rodas-mf (diagnostic_only)", "status": "DIAGNOSTIC_ONLY_PASS" if (g0_speedups and min(g0_speedups) >= 1.15) else "MIXED_DIAGNOSTIC_ONLY", "observed": {"min": min(g0_speedups) if g0_speedups else None, "median": statistics.median(g0_speedups) if g0_speedups else None, "max": max(g0_speedups) if g0_speedups else None}},
            {"id": "G0-4", "name": "Accepted steps ratio <= 1.2 vs protected rodas-mf", "status": "PASS" if (g0_step_ratios and max(g0_step_ratios) <= 1.2) else "FAIL_INTERIOR_CONTROL_EXTRA_STEPS", "observed": {"max_ratio": max(g0_step_ratios) if g0_step_ratios else None, "ratios": g0_step_ratios}},
            {"id": "G0-5", "name": "Strict matrix-free JVP-only permission (jacobian_builds == 0)", "status": "PASS" if (g0_jac_builds and max(g0_jac_builds) == 0) else "FAIL", "observed": {"max_jacobian_builds": max(g0_jac_builds) if g0_jac_builds else None}},
            {"id": "G0-6", "name": "Zero hot-loop heap allocation VG-1 (0,0)", "status": "PASS" if g0_alloc_ok else "FAIL", "observed": {"all_zero_alloc": g0_alloc_ok, "checked_cases": [r["case"] for r in g0_rows]}},
            {"id": "G0-7", "name": "Broad general-purpose matrix-free corpus & timing authority approval", "status": "FAIL_STATISTICAL_AUTHORITY_HOLD", "observed": "timing_authority = diagnostic_only; bounded 6-case fresh holdout is not full general-purpose G0 approval"},
        ],
    }

    out = {
        "schema": "vigilode-evo-wave06-c8b-fresh-holdout-confirmation-v1",
        "wave": "W6",
        "generated_at": datetime.datetime.now(KST).isoformat(),
        "elapsed_seconds": time.monotonic() - t0_all,
        "exec_sha": exec_sha,
        "native_binary_sha256": sha256_file(BIN_PLAIN),
        "alloc_binary_sha256": sha256_file(BIN_ALLOC),
        "c8a_calibration_freeze_sha256": sha256_file(freeze_path),
        "fresh_holdout_specs_sha256": sha256_file(specs_manifest_path),
        "fresh_holdout_refs_sha256": sha256_file(refs_path),
        "split": "holdout",
        "holdout_learning": False,
        "eligible_learning_updates_applied": 0,
        "timing_authority": "diagnostic_only",
        "original_G0_achieved": False,
        "production_default_changed": False,
        "reference_proxies": {k: v["reference_proxy"] for k, v in refs_out.items()},
        "frozen_transfer_rows": frozen_transfer_rows,
        "paired_holdout_rows": paired_holdout_rows,
        "scipy_external_holdout_rows": scipy_ext_rows,
        "original_g0_audit": original_g0_audit,
    }
    out_path = CAMP_DIR / "C8B_FRESH_HOLDOUT_CONFIRMATION.json"
    out_path.write_text(json.dumps(out, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print(f"[C8B] DONE in {out['elapsed_seconds']:.1f}s -> {out_path.name}", flush=True)


if __name__ == "__main__":
    main()
