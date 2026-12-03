#!/usr/bin/env python3
"""20-case RDI External Adversarial Benchmark: Python (SciPy Sparse Radau/BDF/DOP853 + JAX/Diffrax x64 KenCarp4/Kvaerno5)."""
from __future__ import annotations

import os

os.environ.setdefault("XLA_FLAGS", "--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1")
os.environ.setdefault("OMP_NUM_THREADS", "1")
os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
os.environ.setdefault("MKL_NUM_THREADS", "1")
os.environ.setdefault("NUMEXPR_NUM_THREADS", "1")

import argparse
import hashlib
import json
import math
import pathlib
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import tracemalloc
from typing import Any, Callable

import jax

jax.config.update("jax_enable_x64", True)

import diffrax
import equinox as eqx
import jax.numpy as jnp
import numpy as np
import optimistix as optx
import scipy.integrate
import scipy.sparse

ROOT = pathlib.Path(__file__).resolve().parents[4]
V2_DIR = ROOT / "research/vigilode_rdi/V2"
FIX_DIR = V2_DIR / "fixtures"

CASES_NEW = [f"H{i:02d}" for i in range(1, 11)]
CASES_HIST = [f"IMEX-{i}" for i in range(1, 7)] + [f"ADV-{i}" for i in range(1, 5)]
ALL_CASES = CASES_NEW + CASES_HIST
RTOLS = [1e-2, 3e-3, 1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9]
MAX_STEPS = 10_000
DEFAULT_RTOLS = list(RTOLS)
SELECTED_ARMS: set[str] = set()
REPEATS = 3
WARMUP_CAP = 60.0
ALLOC_AUDIT = False
WATCHDOG_STATE: pathlib.Path | None = None
MEASUREMENT_SCHEMA = "RDI-external-measurement-v2"
TIMING_SCOPE = "solver_setup_integration_requested_output"
SCIPY_ARMS = {"scipy_radau_sparse": "Radau", "scipy_bdf_sparse": "BDF", "scipy_dop853": "DOP853"}
DIFFRAX_ARMS = {"diffrax_kencarp4_jit", "diffrax_kvaerno5_jit", "diffrax_kencarp4_fft_jit"}


def phase_begin(phase: str, cap: float, c: dict[str, Any], arm: str, rtol=None):
    if WATCHDOG_STATE is not None:
        now = time.time()
        record = {"phase": phase, "started_epoch": now, "deadline_epoch": now + cap,
                  "case": c["case"], "arm": arm, "rtol": rtol, "pid": os.getpid()}
        WATCHDOG_STATE.parent.mkdir(parents=True, exist_ok=True)
        tmp = WATCHDOG_STATE.with_suffix(WATCHDOG_STATE.suffix + ".tmp")
        tmp.write_text(json.dumps(record))
        tmp.replace(WATCHDOG_STATE)


def phase_end():
    if WATCHDOG_STATE is not None:
        tmp = WATCHDOG_STATE.with_suffix(WATCHDOG_STATE.suffix + ".tmp")
        tmp.write_text(json.dumps({"phase": "idle", "pid": os.getpid()}))
        tmp.replace(WATCHDOG_STATE)


def level_id(rtol: float) -> int:
    return DEFAULT_RTOLS.index(rtol) if rtol in DEFAULT_RTOLS else -1


def base_record(c, arm, family, permission, rtol):
    return {
        "measurement_schema": MEASUREMENT_SCHEMA, "ecosystem": "python",
        "arm": arm, "family": family, "permission": permission,
        "observer_policy": "dense_interpolant_no_step_clip",
        "case": c["case"], "cohort": c["cohort"], "n": c["n"],
        "level": level_id(rtol), "rtol": rtol, "steps": 0,
        "reference_proxy": c["reference_proxy"],
        "timing_scope": TIMING_SCOPE,
        "timing_excludes": ["process_startup", "imports", "case_and_callback_construction",
                           "compile_warmup", "validation", "allocation_audit", "serialization"],
        "cold_wall_seconds": None, "first_solve_wall_seconds": None,
        "warmup_wall_seconds": None, "warm_wall_seconds": None,
        "timed_samples": [], "repeat_validation": [], "timed_repeats_validated": False,
        "alloc_calls": None, "alloc_bytes": None, "peak_traced_bytes": None,
        "allocation_scope": None, "trajectory_variants": [],
        "error_aggregation": "max_over_primary_and_validated_timed_repeats",
    }


def validate_sample(c, times, states, solver_success, wall_seconds, phase, primary_hash=None):
    times = np.asarray(times, dtype=np.float64)
    states = np.asarray(states, dtype=np.float64)
    clock_ok = times.shape == c["times"].shape and np.array_equal(times, c["times"])
    shape_ok = states.shape == c["ref_y"].shape
    ok, de, ie, ee, h = compute_errors(states, c["ref_y"]) if shape_ok else (False, None, None, None, None)
    initial_error = float(np.max(np.abs(states[0] - c["y0"]) / (1.0 + np.abs(c["y0"])))) if ok and shape_ok else None
    initial_ok = bool(initial_error is not None and initial_error <= 128 * np.finfo(np.float64).eps)
    complete = bool(solver_success and clock_ok and ok and initial_ok)
    same = primary_hash is None or h == primary_hash
    return {
        "phase": phase, "status": "success" if complete else "failed",
        "complete": complete, "clock_matches_requested": bool(clock_ok),
        "initial_state_valid": initial_ok, "initial_state_error": initial_error,
        "initial_state_tolerance": float(128 * np.finfo(np.float64).eps),
        "dense_error": de if ok else None, "interior_dense_error": ie if ok else None,
        "endpoint_error": ee if ok else None, "trajectory_sha256": h if ok else None,
        "trajectory_matches_primary": bool(same) if primary_hash is not None and ok else None,
        "wall_seconds": float(wall_seconds),
    }


def add_primary(rec, c, times, states, check):
    rec.update({k: check[k] for k in ("dense_error", "interior_dense_error", "endpoint_error", "trajectory_sha256")})
    rec["requested_times"] = np.asarray(times, dtype=np.float64).tolist()
    rec["requested_states"] = np.asarray(states, dtype=np.float64).tolist()
    rec["canonical_run"] = "first_solve"
    for key in ("dense_error", "interior_dense_error", "endpoint_error"):
        rec["primary_" + key] = check[key]


def observe_timed_repeat(rec, times, states, check):
    for key in ("dense_error", "interior_dense_error", "endpoint_error"):
        rec[key] = max(rec[key], check[key])
    h = check["trajectory_sha256"]
    if h != rec["trajectory_sha256"] and not any(v["trajectory_sha256"] == h for v in rec["trajectory_variants"]):
        rec["trajectory_variants"].append({
            "trajectory_sha256": h, "requested_times": np.asarray(times, dtype=np.float64).tolist(),
            "requested_states": np.asarray(states, dtype=np.float64).tolist()})


def check_output_path(path: pathlib.Path):
    original = pathlib.Path(__file__).resolve().parents[1] / "results"
    resolved = path.resolve()
    if resolved == original or original in resolved.parents:
        raise SystemExit("Historical results are immutable; choose a new repair output path.")
    if path.exists():
        raise SystemExit(f"Refusing to overwrite an existing output: {path}")


DIFFRAX_DENSE_CASES = set(CASES_NEW) | {"IMEX-5", "IMEX-6", "ADV-1", "ADV-4"}
FFT_META = {
    "H07": (192, 1, 1),
    "H08": (28, 36, 1),
    "IMEX-1": (64, 64, 2),
    "IMEX-2": (64, 64, 2),
    "IMEX-3": (64, 64, 1),
    "ADV-2": (48, 48, 1),
    "ADV-3": (48, 48, 1),
}


class WallCapExceeded(Exception):
    pass


def load_case(cid: str, refs: dict[str, Any]) -> dict[str, Any]:
    d = json.loads((FIX_DIR / f"{cid}.json").read_text())
    r = refs[cid]
    n = int(d["n"])
    lc = d["L_csc"]
    L_csc = scipy.sparse.csc_matrix(
        (
            np.asarray(lc["values"], dtype=np.float64),
            np.asarray(lc["row_idx"], dtype=np.int64),
            np.asarray(lc["col_ptr"], dtype=np.int64),
        ),
        shape=(n, n),
    )
    L_csc.sort_indices()
    return {
        "case": cid,
        "cohort": "new" if cid.startswith("H") else "historical",
        "n": n,
        "T": float(d["T"]),
        "times": np.asarray(d["times"], dtype=np.float64),
        "y0": np.asarray(d["y0"], dtype=np.float64),
        "F0": np.asarray(d["F0"], dtype=np.float64),
        "G0": np.asarray(d["G0"], dtype=np.float64),
        "extra": np.asarray(d.get("extra_f64") or [], dtype=np.float64),
        "L_csc": L_csc,
        "supported_fixed_l": bool(d["supported"]),
        "diag_t": float(d["diagnostic"]["t"]),
        "diag_y": np.asarray(d["diagnostic"]["y"], dtype=np.float64),
        "diag_F": np.asarray(d["diagnostic"]["F"], dtype=np.float64),
        "diag_G": np.asarray(d["diagnostic"]["G"], dtype=np.float64),
        "ref_y": np.asarray(r["states"], dtype=np.float64),
        "reference_proxy": float(r["reference_proxy"]),
    }


def make_numpy_callbacks(c: dict[str, Any]):
    cid = c["case"]
    n = c["n"]
    L = c["L_csc"]
    ext = c["extra"]
    idx = np.arange(n, dtype=np.float64)

    def stiff_fn(t: float, y: np.ndarray) -> np.ndarray:
        if cid == "H06":
            fac = 1.0 + 99.0 * (math.sin(math.pi * t) ** 2)
            return fac * (L @ y)
        if cid == "H10":
            return -40.0 * (1.0 + idx / float(n)) * (y - (y * y * y) / 3.0)
        return L @ y

    def stiff_jac_fn(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
        if cid == "H06":
            fac = 1.0 + 99.0 * (math.sin(math.pi * t) ** 2)
            return fac * L
        if cid == "H10":
            d = -40.0 * (1.0 + idx / float(n)) * (1.0 - y * y)
            return scipy.sparse.diags(d, offsets=0, shape=(n, n), format="csc")
        return L

    if cid == "H01":
        def nl(t, y):
            return -0.4 * y + 0.2 * np.sin(t + 0.1 * idx) - 0.05 * (y ** 3)
        def dnj(t, y):
            return scipy.sparse.diags(-0.4 - 0.15 * (y * y), 0, shape=(n, n), format="csc")
    elif cid == "H02":
        Jconst = scipy.sparse.diags(np.full(n, -0.2), 0, shape=(n, n), format="csc")
        def nl(t, y):
            return -0.2 * y
        def dnj(t, y):
            return Jconst
    elif cid == "H03":
        Jconst = scipy.sparse.diags(np.full(n - 1, 70.0), 1, shape=(n, n), format="csc")
        def nl(t, y):
            out = np.zeros(n, dtype=np.float64)
            out[:-1] = 70.0 * y[1:]
            return out
        def dnj(t, y):
            return Jconst
    elif cid == "H04":
        rows = np.concatenate([2 * np.arange(n // 2), 2 * np.arange(n // 2) + 1])
        cols = np.concatenate([2 * np.arange(n // 2) + 1, 2 * np.arange(n // 2)])
        w = 15.0 + 2.0 * np.arange(n // 2, dtype=np.float64)
        Jconst = scipy.sparse.coo_matrix((np.concatenate([-w, w]), (rows, cols)), shape=(n, n)).tocsc()
        def nl(t, y):
            out = np.empty(n, dtype=np.float64)
            out[0::2] = -w * y[1::2]
            out[1::2] = w * y[0::2]
            return out
        def dnj(t, y):
            return Jconst
    elif cid == "H05":
        q = 1.0 + 0.3 * np.sin(0.19 * idx)
        ldiag = -(10.0 + 100000.0 * idx / float(n - 1))
        def nl(t, y):
            g = 1.0 + 0.2 * np.sin(3.0 * t + 0.11 * idx)
            gp = 0.6 * np.cos(3.0 * t + 0.11 * idx)
            lg = ldiag * g
            lg[:-1] += 20.0 * g[1:]
            return gp - lg - q * (y ** 3 - g ** 3)
        def dnj(t, y):
            return scipy.sparse.diags(-3.0 * q * (y * y), 0, shape=(n, n), format="csc")
    elif cid == "H06":
        q = 1.0 + 0.3 * np.sin(0.19 * idx)
        a = 1.0 + 9.0 * idx / float(n - 1)
        def nl(t, y):
            g = 1.0 + 0.2 * np.sin(4.0 * t + 0.11 * idx)
            gp = 0.8 * np.cos(4.0 * t + 0.11 * idx)
            fac = 1.0 + 99.0 * (math.sin(math.pi * t) ** 2)
            return gp + fac * a * g - q * (y ** 3 - g ** 3)
        def dnj(t, y):
            return scipy.sparse.diags(-3.0 * q * (y * y), 0, shape=(n, n), format="csc")
    elif cid == "H07":
        def nl(t, y):
            return 2.0 * y * (1.0 - y)
        def dnj(t, y):
            return scipy.sparse.diags(2.0 * (1.0 - 2.0 * y), 0, shape=(n, n), format="csc")
    elif cid == "H08":
        nx, nz = 28, 36
        i_all = np.arange(n)
        rr = i_all // nz
        cc = i_all % nz
        p_idx = rr * nz + (cc + 1) % nz
        m_idx = rr * nz + (cc - 1) % nz
        adv_mat = scipy.sparse.coo_matrix(
            (np.concatenate([np.full(n, -5.4), np.full(n, 5.4)]), (np.concatenate([i_all, i_all]), np.concatenate([p_idx, m_idx]))),
            shape=(n, n),
        ).tocsc()
        def nl(t, y):
            y2 = y.reshape((nx, nz))
            adv = -5.4 * (np.roll(y2, -1, axis=1) - np.roll(y2, 1, axis=1)).ravel()
            return adv + 1.2 * y * (1.0 - y)
        def dnj(t, y):
            return adv_mat + scipy.sparse.diags(1.2 * (1.0 - 2.0 * y), 0, shape=(n, n), format="csc")
    elif cid == "H09":
        def nl(t, y):
            return 0.8 * y * (1.0 - y)
        def dnj(t, y):
            return scipy.sparse.diags(0.8 * (1.0 - 2.0 * y), 0, shape=(n, n), format="csc")
    elif cid == "H10":
        Jconst = scipy.sparse.diags(np.full(n - 1, 0.3), 1, shape=(n, n), format="csc")
        def nl(t, y):
            out = 0.1 * np.cos(t + 0.1 * idx)
            out[:-1] += 0.3 * y[1:]
            return out
        def dnj(t, y):
            return Jconst
    elif cid == "IMEX-1":
        ncell = 4096
        rows = np.concatenate([np.arange(ncell), np.arange(ncell), np.arange(ncell, n), np.arange(ncell, n)])
        cols = np.concatenate([np.arange(ncell), np.arange(ncell, n), np.arange(ncell), np.arange(ncell, n)])
        def nl(t, y):
            u, v = y[:ncell], y[ncell:]
            uv2 = u * v * v
            out = np.empty(n, dtype=np.float64)
            out[:ncell] = -uv2 + 0.04
            out[ncell:] = uv2
            return out
        def dnj(t, y):
            u, v = y[:ncell], y[ncell:]
            v2, two_uv = v * v, 2.0 * u * v
            return scipy.sparse.coo_matrix((np.concatenate([-v2, -two_uv, v2, two_uv]), (rows, cols)), shape=(n, n)).tocsc()
    elif cid == "IMEX-2":
        ncell = 4096
        rows = np.concatenate([np.arange(ncell), np.arange(ncell), np.arange(ncell, n), np.arange(ncell, n)])
        cols = np.concatenate([np.arange(ncell), np.arange(ncell, n), np.arange(ncell), np.arange(ncell, n)])
        def nl(t, y):
            u, v = y[:ncell], y[ncell:]
            u2v = u * u * v
            out = np.empty(n, dtype=np.float64)
            out[:ncell] = 1.0 + u2v
            out[ncell:] = 2.5 * u - u2v
            return out
        def dnj(t, y):
            u, v = y[:ncell], y[ncell:]
            u2, two_uv = u * u, 2.0 * u * v
            return scipy.sparse.coo_matrix((np.concatenate([two_uv, u2, 2.5 - two_uv, -u2]), (rows, cols)), shape=(n, n)).tocsc()
    elif cid == "IMEX-3":
        def nl(t, y):
            return 5.0 * (y - y * y * y)
        def dnj(t, y):
            return scipy.sparse.diags(5.0 * (1.0 - 3.0 * y * y), 0, shape=(n, n), format="csc")
    elif cid == "IMEX-4":
        nt, np_ = 48, 96
        adv_coeff = 0.5 / (2.0 * (2.0 * math.pi / 96.0))
        q = ext[:4608]
        r_idx = np.arange(nt)[:, None]
        x_idx = np.arange(np_)[None, :]
        i_all = (r_idx * np_ + x_idx).ravel()
        prev_all = (r_idx * np_ + (x_idx - 1) % np_).ravel()
        next_all = (r_idx * np_ + (x_idx + 1) % np_).ravel()
        adv_mat = scipy.sparse.coo_matrix(
            (np.concatenate([np.full(n, -adv_coeff), np.full(n, adv_coeff)]), (np.concatenate([i_all, i_all]), np.concatenate([next_all, prev_all]))),
            shape=(n, n),
        ).tocsc()
        def nl(t, y):
            y2d = y.reshape((nt, np_))
            adv = -adv_coeff * (np.roll(y2d, -1, axis=1) - np.roll(y2d, 1, axis=1)).ravel()
            return adv + q * y * (1.0 - y)
        def dnj(t, y):
            return adv_mat + scipy.sparse.diags(q * (1.0 - 2.0 * y), 0, shape=(n, n), format="csc")
    elif cid == "IMEX-5":
        burg_scale = 0.5 / (2.0 / 512.0)
        i_all = np.arange(n)
        rows = np.concatenate([i_all, i_all, i_all])
        cols = np.concatenate([i_all, (i_all + 1) % n, (i_all - 1) % n])
        def nl(t, y):
            yn, yp = np.roll(y, -1), np.roll(y, 1)
            return -burg_scale * (yn * yn - yp * yp) + y * (1.0 - y)
        def dnj(t, y):
            yn, yp = np.roll(y, -1), np.roll(y, 1)
            data = np.concatenate([1.0 - 2.0 * y, -2.0 * burg_scale * yn, 2.0 * burg_scale * yp])
            return scipy.sparse.coo_matrix((data, (rows, cols)), shape=(n, n)).tocsc()
    elif cid == "IMEX-6":
        q, diag, s_off = ext[:256], ext[256:512], ext[512:767]
        def nl(t, y):
            phase = 2.0 * t + 0.1 * idx
            ys = 1.0 + 0.2 * np.sin(phase)
            dys = 0.4 * np.cos(phase)
            l_ys = diag * ys
            l_ys[1:] += s_off * ys[:-1]
            l_ys[:-1] += s_off * ys[1:]
            return dys - l_ys - q * (y ** 3 - ys ** 3)
        def dnj(t, y):
            return scipy.sparse.diags(-3.0 * q * (y * y), 0, shape=(n, n), format="csc")
    elif cid == "ADV-1":
        ncell = 256
        rows = np.concatenate([np.arange(ncell), np.arange(ncell), np.arange(ncell, n), np.arange(ncell, n)])
        cols = np.concatenate([np.arange(ncell), np.arange(ncell, n), np.arange(ncell), np.arange(ncell, n)])
        def nl(t, y):
            u, v = y[:ncell], y[ncell:]
            u2v = u * u * v
            out = np.empty(n, dtype=np.float64)
            out[:ncell] = 60.0 * (1.0 + u2v - 4.4 * u)
            out[ncell:] = 60.0 * (3.4 * u - u2v)
            return out
        def dnj(t, y):
            u, v = y[:ncell], y[ncell:]
            u2, two_uv = u * u, 2.0 * u * v
            data = np.concatenate([60.0 * (two_uv - 4.4), 60.0 * u2, 60.0 * (3.4 - two_uv), -60.0 * u2])
            return scipy.sparse.coo_matrix((data, (rows, cols)), shape=(n, n)).tocsc()
    elif cid == "ADV-2":
        nx, ny = 48, 48
        cx, cy = 2.5 * 24.0, -1.75 * 24.0
        iy, ix = np.arange(ny)[:, None], np.arange(nx)[None, :]
        i_all = (iy * nx + ix).ravel()
        adv_mat = scipy.sparse.coo_matrix(
            (
                np.concatenate([np.full(n, -cx), np.full(n, cx), np.full(n, -cy), np.full(n, cy)]),
                (
                    np.concatenate([i_all, i_all, i_all, i_all]),
                    np.concatenate([
                        (iy * nx + (ix + 1) % nx).ravel(),
                        (iy * nx + (ix - 1) % nx).ravel(),
                        (((iy + 1) % ny) * nx + ix).ravel(),
                        (((iy - 1) % ny) * nx + ix).ravel(),
                    ]),
                ),
            ),
            shape=(n, n),
        ).tocsc()
        def nl(t, y):
            u2d = y.reshape((ny, nx))
            adv = -cx * (np.roll(u2d, -1, axis=1) - np.roll(u2d, 1, axis=1)) - cy * (np.roll(u2d, -1, axis=0) - np.roll(u2d, 1, axis=0))
            return adv.ravel() + y * (1.0 - y)
        def dnj(t, y):
            return adv_mat + scipy.sparse.diags(1.0 - 2.0 * y, 0, shape=(n, n), format="csc")
    elif cid == "ADV-3":
        def nl(t, y):
            return 0.5 * np.sin(y)
        def dnj(t, y):
            return scipy.sparse.diags(0.5 * np.cos(y), 0, shape=(n, n), format="csc")
    elif cid == "ADV-4":
        x = idx / 512.0
        env = np.exp(-80.0 * (x - 0.5) ** 2)
        def nl(t, y):
            f = 18.0 * math.exp(-400.0 * (t - 0.15) ** 2) * env
            return y * (1.0 - y) * (y - 0.25) + f * (1.2 - y)
        def dnj(t, y):
            f = 18.0 * math.exp(-400.0 * (t - 0.15) ** 2) * env
            return scipy.sparse.diags(-3.0 * y * y + 2.5 * y - 0.25 - f, 0, shape=(n, n), format="csc")
    else:
        raise ValueError(cid)

    return nl, stiff_fn, dnj, stiff_jac_fn


def make_jax_callbacks(c: dict[str, Any]):
    cid = c["case"]
    n = c["n"]
    ext = c["extra"]
    idx = jnp.arange(n, dtype=jnp.float64)
    L_dense = jnp.asarray(c["L_csc"].toarray(), dtype=jnp.float64) if n <= 1024 else None

    def g_imp(t, y, args):
        if cid == "H06":
            fac = 1.0 + 99.0 * (jnp.sin(jnp.pi * t) ** 2)
            return fac * (L_dense @ y)
        if cid == "H10":
            return -40.0 * (1.0 + idx / float(n)) * (y - (y * y * y) / 3.0)
        return L_dense @ y

    if cid == "H01":
        def f_exp(t, y, args):
            return -0.4 * y + 0.2 * jnp.sin(t + 0.1 * idx) - 0.05 * (y ** 3)
    elif cid == "H02":
        def f_exp(t, y, args):
            return -0.2 * y
    elif cid == "H03":
        def f_exp(t, y, args):
            return jnp.concatenate([70.0 * y[1:], jnp.zeros(1, dtype=jnp.float64)])
    elif cid == "H04":
        w = 15.0 + 2.0 * jnp.arange(n // 2, dtype=jnp.float64)
        def f_exp(t, y, args):
            pairs = y.reshape((-1, 2))
            return jnp.stack([-w * pairs[:, 1], w * pairs[:, 0]], axis=1).ravel()
    elif cid == "H05":
        q = 1.0 + 0.3 * jnp.sin(0.19 * idx)
        ldiag = -(10.0 + 100000.0 * idx / float(n - 1))
        def f_exp(t, y, args):
            g = 1.0 + 0.2 * jnp.sin(3.0 * t + 0.11 * idx)
            gp = 0.6 * jnp.cos(3.0 * t + 0.11 * idx)
            lg = ldiag * g + jnp.concatenate([20.0 * g[1:], jnp.zeros(1, dtype=jnp.float64)])
            return gp - lg - q * (y ** 3 - g ** 3)
    elif cid == "H06":
        q = 1.0 + 0.3 * jnp.sin(0.19 * idx)
        a = 1.0 + 9.0 * idx / float(n - 1)
        def f_exp(t, y, args):
            g = 1.0 + 0.2 * jnp.sin(4.0 * t + 0.11 * idx)
            gp = 0.8 * jnp.cos(4.0 * t + 0.11 * idx)
            fac = 1.0 + 99.0 * (jnp.sin(jnp.pi * t) ** 2)
            return gp + fac * a * g - q * (y ** 3 - g ** 3)
    elif cid == "H07":
        def f_exp(t, y, args):
            return 2.0 * y * (1.0 - y)
    elif cid == "H08":
        def f_exp(t, y, args):
            y2 = y.reshape((28, 36))
            adv = -5.4 * (jnp.roll(y2, -1, axis=1) - jnp.roll(y2, 1, axis=1)).ravel()
            return adv + 1.2 * y * (1.0 - y)
    elif cid == "H09":
        def f_exp(t, y, args):
            return 0.8 * y * (1.0 - y)
    elif cid == "H10":
        def f_exp(t, y, args):
            return 0.1 * jnp.cos(t + 0.1 * idx) + jnp.concatenate([0.3 * y[1:], jnp.zeros(1, dtype=jnp.float64)])
    elif cid == "IMEX-1":
        def f_exp(t, y, args):
            u, v = y[:4096], y[4096:]
            uv2 = u * v * v
            return jnp.concatenate([-uv2 + 0.04, uv2])
    elif cid == "IMEX-2":
        def f_exp(t, y, args):
            u, v = y[:4096], y[4096:]
            u2v = u * u * v
            return jnp.concatenate([1.0 + u2v, 2.5 * u - u2v])
    elif cid == "IMEX-3":
        def f_exp(t, y, args):
            return 5.0 * (y - y * y * y)
    elif cid == "IMEX-5":
        burg_scale = 0.5 / (2.0 / 512.0)
        def f_exp(t, y, args):
            return -burg_scale * (jnp.roll(y, -1) ** 2 - jnp.roll(y, 1) ** 2) + y * (1.0 - y)
    elif cid == "IMEX-6":
        q, diag, s_off = jnp.asarray(ext[:256]), jnp.asarray(ext[256:512]), jnp.asarray(ext[512:767])
        def f_exp(t, y, args):
            phase = 2.0 * t + 0.1 * idx
            ys = 1.0 + 0.2 * jnp.sin(phase)
            dys = 0.4 * jnp.cos(phase)
            l_ys = diag * ys
            l_ys = l_ys.at[1:].add(s_off * ys[:-1])
            l_ys = l_ys.at[:-1].add(s_off * ys[1:])
            return dys - l_ys - q * (y ** 3 - ys ** 3)
    elif cid == "ADV-1":
        def f_exp(t, y, args):
            u, v = y[:256], y[256:]
            u2v = u * u * v
            return jnp.concatenate([60.0 * (1.0 + u2v - 4.4 * u), 60.0 * (3.4 * u - u2v)])
    elif cid == "ADV-2":
        cx, cy = 2.5 * 24.0, -1.75 * 24.0
        def f_exp(t, y, args):
            u2d = y.reshape((48, 48))
            adv = -cx * (jnp.roll(u2d, -1, axis=1) - jnp.roll(u2d, 1, axis=1)) - cy * (jnp.roll(u2d, -1, axis=0) - jnp.roll(u2d, 1, axis=0))
            return adv.ravel() + y * (1.0 - y)
    elif cid == "ADV-3":
        def f_exp(t, y, args):
            return 0.5 * jnp.sin(y)
    elif cid == "ADV-4":
        x = idx / 512.0
        env = jnp.exp(-80.0 * (x - 0.5) ** 2)
        def f_exp(t, y, args):
            f = 18.0 * jnp.exp(-400.0 * (t - 0.15) ** 2) * env
            return y * (1.0 - y) * (y - 0.25) + f * (1.2 - y)
    else:
        def f_exp(t, y, args):
            return jnp.zeros_like(y)
    return f_exp, g_imp


def compute_errors(states: np.ndarray, ref_y: np.ndarray) -> tuple[bool, float, float, float, str]:
    if states.shape != ref_y.shape or not np.isfinite(states).all():
        return False, float("inf"), float("inf"), float("inf"), ""
    denom = np.maximum(np.linalg.norm(ref_y, axis=1), 1e-30)
    per_t = np.linalg.norm(states - ref_y, axis=1) / denom
    de = float(np.max(per_t))
    ie = float(np.max(per_t[1:-1])) if len(per_t) > 2 else de
    ee = float(per_t[-1])
    h = hashlib.sha256(np.ascontiguousarray(states, dtype="<f8").tobytes()).hexdigest()
    return True, de, ie, ee, h


def self_verify(cases: list[dict[str, Any]], out_path: pathlib.Path) -> int:
    results = []
    worst = 0.0
    for c in cases:
        nl, st, _, _ = make_numpy_callbacks(c)
        f0 = nl(0.0, c["y0"])
        g0 = st(0.0, c["y0"])
        fd = nl(c["diag_t"], c["diag_y"])
        gd = st(c["diag_t"], c["diag_y"])
        e_f0 = float(np.max(np.abs(f0 - c["F0"]) / (1.0 + np.abs(c["F0"]))))
        e_g0 = float(np.max(np.abs(g0 - c["G0"]) / (1.0 + np.abs(c["G0"]))))
        e_fd = float(np.max(np.abs(fd - c["diag_F"]) / (1.0 + np.abs(c["diag_F"]))))
        e_gd = float(np.max(np.abs(gd - c["diag_G"]) / (1.0 + np.abs(c["diag_G"]))))
        err_max = max(e_f0, e_g0, e_fd, e_gd)

        jax_err = 0.0
        if c["case"] in DIFFRAX_DENSE_CASES or c["case"] in FFT_META:
            f_jax, g_jax = make_jax_callbacks(c)
            jfd = np.asarray(f_jax(c["diag_t"], jnp.asarray(c["diag_y"]), None))
            jax_err = float(np.max(np.abs(jfd - c["diag_F"]) / (1.0 + np.abs(c["diag_F"]))))
            if c["n"] <= 1024:
                jgd = np.asarray(g_jax(c["diag_t"], jnp.asarray(c["diag_y"]), None))
                jax_err = max(jax_err, float(np.max(np.abs(jgd - c["diag_G"]) / (1.0 + np.abs(c["diag_G"])))))
            err_max = max(err_max, jax_err)

        worst = max(worst, err_max)
        results.append({"case": c["case"], "e_f0": e_f0, "e_g0": e_g0, "e_fd": e_fd, "e_gd": e_gd, "jax_err": jax_err, "pass": err_max <= 1e-10})
    doc = {"ecosystem": "python", "cases_checked": len(results), "max_rel_error": worst, "all_pass": worst <= 1e-10, "cases": results}
    out_path.write_text(json.dumps(doc, indent=2) + "\n")
    print(json.dumps({"ecosystem": "python", "all_pass": doc["all_pass"], "max_rel_error": worst}))
    return 0 if doc["all_pass"] else 2


class LinearDiagRootFinder(optx.AbstractRootFinder):
    """Exact O(N) diagonal linear solve for Diffrax IMEX spectral problems."""
    lam_real: jax.Array
    rtol: float = 1e-12
    atol: float = 1e-12
    norm: Callable = optx.max_norm

    def init(self, fn, y, args, options, f_struct, aux_struct, tags):
        return jnp.asarray(False)

    def step(self, fn, y, args, options, state, tags):
        f_val, aux = fn(y, args)
        # In Diffrax implicit stage equation fn(y) = y - gamma * g(y) - rhs = 0; since g(y)=lam*y, df/dy = 1 - gamma*lam.
        # Estimate diagonal Jacobian via finite-difference-free two-point exact linearity: f(y+1)-f(y) = 1 - gamma*lam
        ones = jnp.ones_like(y)
        f_plus, _ = fn(y + ones, args)
        diag_j = f_plus - f_val
        y_new = y - f_val / diag_j
        return y_new, jnp.asarray(True), aux

    def terminate(self, fn, y, args, options, state, tags):
        return state, optx.RESULTS.successful

    def postprocess(self, fn, y, aux, args, options, state, tags, result):
        return y, aux, {}


def run_scipy_arm(c: dict[str, Any], method: str, arm_name: str, wall_cap: float) -> list[dict[str, Any]]:
    nl, st, dnj, stj = make_numpy_callbacks(c)
    is_stiff = method in ("Radau", "BDF")
    family = "bdf_sparse" if method == "BDF" else ("irk_sparse" if method == "Radau" else "erk")
    perm = "full_rhs_sparse_jac" if is_stiff else "full_rhs_only"
    rows = []
    for rtol in RTOLS:
        rec = base_record(c, arm_name, family, perm, rtol)
        atol = 0.01 * rtol
        attempt_phase = ["none"]

        def solve_once(phase):
            attempt_phase[0] = phase
            phase_begin(phase, wall_cap, c, arm_name, rtol)
            timer = threading.Timer(wall_cap, lambda: os._exit(124))
            timer.daemon = True
            timer.start()
            t0 = time.perf_counter()
            try:
                def check_cap():
                    if time.perf_counter() - t0 > wall_cap:
                        raise WallCapExceeded(f"wall_cap_{wall_cap}s")
                def fun(t, y):
                    check_cap()
                    return nl(t, y) + st(t, y)
                kwargs = dict(method=method, t_eval=c["times"], rtol=rtol, atol=atol)
                if is_stiff:
                    def jac(t, y):
                        check_cap()
                        return (dnj(t, y) + stj(t, y)).tocsc()
                    kwargs["jac"] = jac
                sol = scipy.integrate.solve_ivp(fun, (0.0, c["T"]), c["y0"], **kwargs)
                # Materialize physical requested output before stopping the solve timer.
                states = np.ascontiguousarray(sol.y.T, dtype=np.float64)
                times = np.asarray(sol.t, dtype=np.float64).copy()
                dt = time.perf_counter() - t0
                if dt > wall_cap:
                    raise WallCapExceeded(f"wall_cap_{wall_cap}s")
                return sol, times, states, dt
            finally:
                timer.cancel()
                phase_end()

        try:
            sol, times, states, dt = solve_once("first_solve")
            rec["first_solve_wall_seconds"] = dt
            primary = validate_sample(c, times, states, sol.success, dt, "first_solve")
            rec["repeat_validation"].append(primary)
            if primary["status"] != "success":
                rec.update(status="incomplete", message="primary_status_clock_or_trajectory_failed")
                rows.append(rec)
                continue
            add_primary(rec, c, times, states, primary)
            samples = []
            for k in range(REPEATS):
                sr, tr, yr, dr = solve_once(f"timed_repeat_{k}")
                vr = validate_sample(c, tr, yr, sr.success, dr, f"timed_repeat_{k}", primary["trajectory_sha256"])
                rec["repeat_validation"].append(vr)
                if vr["status"] != "success":
                    raise RuntimeError(f"repeat_{k}_status_clock_or_trajectory_failed")
                observe_timed_repeat(rec, tr, yr, vr)
                samples.append(dr)
            if not samples:
                samples = [dt]
            rec.update(status="success", message="ok", timed_samples=samples,
                       warm_wall_seconds=float(statistics.median(samples)), timed_repeats_validated=True)
            rec["work"] = {
                "accepted_steps": None, "rejected_steps": None,
                "rhs_evals": int(sol.nfev) if hasattr(sol, "nfev") else None,
                "linear_rhs_evals": None,
                "jac_evals": int(sol.njev) if hasattr(sol, "njev") else None,
                "linear_setups": int(sol.nlu) if hasattr(sol, "nlu") else None,
                "linear_solves": None, "linear_iters": None,
            }
            if ALLOC_AUDIT:
                # Separate invocation: never mix tracing overhead into timing samples.
                try:
                    tracemalloc.start()
                    sa, ta, ya, da = solve_once("allocation_audit")
                    _, peak = tracemalloc.get_traced_memory()
                    va = validate_sample(c, ta, ya, sa.success, da, "allocation_audit", primary["trajectory_sha256"])
                    rec["allocation_validation"] = va
                    if va["status"] == "success":
                        rec["peak_traced_bytes"] = int(peak)
                        rec["allocation_scope"] = "measurement_wrapper_including_" + TIMING_SCOPE
                        rec["allocation_metric"] = "python_tracemalloc_peak_bytes"
                    rec["allocation_status"] = va["status"]
                except Exception as exc:
                    rec["allocation_status"] = "failed"
                    rec["allocation_message"] = str(exc)[:200]
                finally:
                    tracemalloc.stop()
        except WallCapExceeded as exc:
            if not rec["repeat_validation"] or rec["repeat_validation"][-1]["phase"] != attempt_phase[0]:
                rec["repeat_validation"].append({"phase": attempt_phase[0], "status": "timeout",
                    "complete": False, "clock_matches_requested": None, "trajectory_sha256": None,
                    "dense_error": None, "wall_seconds": None, "message": str(exc)[:200]})
            rec.update(status="timeout", message=str(exc), timed_samples=[], warm_wall_seconds=None,
                       timed_repeats_validated=False)
        except Exception as exc:
            if not rec["repeat_validation"] or rec["repeat_validation"][-1]["phase"] != attempt_phase[0]:
                rec["repeat_validation"].append({"phase": attempt_phase[0], "status": "failed",
                    "complete": False, "clock_matches_requested": None, "trajectory_sha256": None,
                    "dense_error": None, "wall_seconds": None, "message": str(exc)[:200]})
            rec.update(status="failed", message=str(exc)[:200], timed_samples=[], warm_wall_seconds=None,
                       timed_repeats_validated=False)
        rows.append(rec)
    return rows


def run_diffrax_worker(c: dict[str, Any], arm_name: str, wall_cap: float, tmp_out: pathlib.Path) -> int:
    """Run a single (case, diffrax_arm) inside an isolated subprocess with hard wall_cap timers."""
    cid = c["case"]
    f_jax, g_jax = make_jax_callbacks(c)
    ts_j = jnp.asarray(c["times"], dtype=jnp.float64)
    t_full = float(c["T"])
    t_warm = min(1e-6, t_full)
    ts_warm = ts_j * (t_warm / t_full)
    t1_warm_j = jnp.asarray(t_warm, dtype=jnp.float64)
    t1_full_j = jnp.asarray(t_full, dtype=jnp.float64)

    if arm_name in ("diffrax_kencarp4_jit", "diffrax_kvaerno5_jit"):
        is_imex = arm_name == "diffrax_kencarp4_jit"
        solver_cls = diffrax.KenCarp4 if is_imex else diffrax.Kvaerno5
        family = "ark_dense_jit" if is_imex else "esdirk_dense_jit"
        perm = "fixed_linear_G_dense_jit" if is_imex else "full_rhs_ad_jit"
        y0_j = jnp.asarray(c["y0"], dtype=jnp.float64)
        if is_imex:
            terms = diffrax.MultiTerm(diffrax.ODETerm(f_jax), diffrax.ODETerm(g_jax))
        else:
            terms = diffrax.ODETerm(lambda t, y, args: f_jax(t, y, args) + g_jax(t, y, args))

        @eqx.filter_jit
        def _run_jit(rtol_val, atol_val, t1_val, ts_val):
            sol = diffrax.diffeqsolve(
                terms,
                solver_cls(),
                t0=0.0,
                t1=t1_val,
                dt0=1e-4,
                y0=y0_j,
                saveat=diffrax.SaveAt(ts=ts_val),
                stepsize_controller=diffrax.PIDController(rtol=rtol_val, atol=atol_val),
                max_steps=MAX_STEPS,
                throw=False,
            )
            return sol.ts, sol.ys, sol.result, sol.stats["num_accepted_steps"], sol.stats["num_rejected_steps"]
    elif arm_name == "diffrax_kencarp4_fft_jit":
        family, perm = "ark_fft", "fixed_linear_G_fft"
        nx, ny, nspec = FFT_META[cid]
        ncell = nx * ny
        lams, y0_hats = [], []
        for s in range(nspec):
            off = s * ncell
            col = c["L_csc"][off:off + ncell, off].toarray().ravel()
            y0s = c["y0"][off:off + ncell]
            if ny == 1:
                lam_c = np.fft.rfft(col)
                y0_h = np.fft.rfft(y0s)
            else:
                lam_c = np.fft.rfft2(col.reshape((nx, ny)))
                y0_h = np.fft.rfft2(y0s.reshape((nx, ny)))
            lams.append(np.real(lam_c).ravel())
            y0_hats.append(y0_h.ravel())
        lam_vec = np.concatenate(lams)
        y0_hat_c = np.concatenate(y0_hats)
        n_modes = y0_hats[0].size
        y0_pack = jnp.asarray(np.concatenate([y0_hat_c.real, y0_hat_c.imag]), dtype=jnp.float64)
        lam_pack = jnp.asarray(np.concatenate([lam_vec, lam_vec]), dtype=jnp.float64)
        m_tot = y0_hat_c.size
        shape2 = (nx,) if ny == 1 else (nx, ny)
        hat_shape = (nx // 2 + 1,) if ny == 1 else (nx, ny // 2 + 1)

        def to_phys(yp):
            zc = yp[:m_tot] + 1j * yp[m_tot:]
            parts = []
            for s in range(nspec):
                zs = zc[s * n_modes:(s + 1) * n_modes].reshape(hat_shape)
                p = jnp.fft.irfft(zs, n=nx) if ny == 1 else jnp.fft.irfft2(zs, s=shape2)
                parts.append(p.ravel())
            return jnp.concatenate(parts)

        def from_phys(yp):
            parts = []
            for s in range(nspec):
                ps = yp[s * ncell:(s + 1) * ncell].reshape(shape2)
                h = jnp.fft.rfft(ps) if ny == 1 else jnp.fft.rfft2(ps)
                parts.append(h.ravel())
            zc = jnp.concatenate(parts)
            return jnp.concatenate([zc.real, zc.imag])

        terms_fft = diffrax.MultiTerm(
            diffrax.ODETerm(lambda t, y, args: from_phys(f_jax(t, to_phys(y), args))),
            diffrax.ODETerm(lambda t, y, args: lam_pack * y),
        )
        solver_fft = diffrax.KenCarp4(root_finder=LinearDiagRootFinder(lam_real=lam_pack))

        @eqx.filter_jit
        def _run_jit(rtol_val, atol_val, t1_val, ts_val):
            sol = diffrax.diffeqsolve(
                terms_fft,
                solver_fft,
                t0=0.0,
                t1=t1_val,
                dt0=1e-4,
                y0=y0_pack,
                saveat=diffrax.SaveAt(ts=ts_val),
                stepsize_controller=diffrax.PIDController(rtol=rtol_val, atol=atol_val),
                max_steps=MAX_STEPS,
                throw=False,
            )
            ys_phys = jax.vmap(to_phys)(sol.ys)
            return sol.ts, ys_phys, sol.result, sol.stats["num_accepted_steps"], sol.stats["num_rejected_steps"]
    else:
        raise ValueError(f"Unknown diffrax arm: {arm_name}")

    def emit(fh, rec):
        fh.write(json.dumps(rec, separators=(",", ":"), allow_nan=False) + "\n")
        fh.flush()

    def invoke(rtol, atol, t1, times, phase, cap):
        phase_begin(phase, cap, c, arm_name, rtol)
        timer = threading.Timer(cap, lambda: os._exit(124))
        timer.daemon = True
        timer.start()
        t0 = time.perf_counter()
        try:
            ts, ys, result, nacc, nrej = _run_jit(
                jnp.asarray(rtol, dtype=jnp.float64), jnp.asarray(atol, dtype=jnp.float64), t1, times)
            jax.block_until_ready(ys)
            ts_host = np.asarray(ts, dtype=np.float64)
            ys_host = np.asarray(ys, dtype=np.float64)
            dt = time.perf_counter() - t0
            if dt > cap:
                raise WallCapExceeded(f"wall_cap_{cap}s")
            return ts_host, ys_host, bool(result == diffrax.RESULTS.successful), int(nacc), int(nrej), dt
        finally:
            timer.cancel()
            phase_end()

    with tmp_out.open("w", encoding="utf-8") as fh:
        try:
            _, _, _, _, _, warmup_s = invoke(1e-2, 1e-4, t1_warm_j, ts_warm, "compile_warmup", WARMUP_CAP)
        except Exception as exc:
            for rtol in RTOLS:
                rec = base_record(c, arm_name, family, perm, rtol)
                rec.update(status="failed", message=f"warmup_failed: {str(exc)[:160]}")
                emit(fh, rec)
            return 0
        for rtol in RTOLS:
            rec = base_record(c, arm_name, family, perm, rtol)
            rec["warmup_wall_seconds"] = warmup_s
            rec["warmup_scope"] = "short_solve_including_possible_compilation"
            try:
                ts, ys, ok, nacc, nrej, dt = invoke(rtol, 0.01 * rtol, t1_full_j, ts_j, "first_solve", wall_cap)
                rec["first_solve_wall_seconds"] = dt
                primary = validate_sample(c, ts, ys, ok, dt, "first_solve")
                rec["repeat_validation"].append(primary)
                if primary["status"] != "success":
                    rec.update(status="incomplete", message="primary_status_clock_or_trajectory_failed")
                    emit(fh, rec)
                    continue
                add_primary(rec, c, ts, ys, primary)
                samples = []
                for k in range(REPEATS):
                    tr, yr, okr, _, _, dr = invoke(rtol, 0.01 * rtol, t1_full_j, ts_j, f"timed_repeat_{k}", wall_cap)
                    vr = validate_sample(c, tr, yr, okr, dr, f"timed_repeat_{k}", primary["trajectory_sha256"])
                    rec["repeat_validation"].append(vr)
                    if vr["status"] != "success":
                        raise RuntimeError(f"repeat_{k}_status_clock_or_trajectory_failed")
                    observe_timed_repeat(rec, tr, yr, vr)
                    samples.append(dr)
                if not samples:
                    samples = [dt]
                rec.update(status="success", message="ok", timed_samples=samples,
                           warm_wall_seconds=float(statistics.median(samples)), timed_repeats_validated=True)
                rec["work"] = {"accepted_steps": nacc, "rejected_steps": nrej,
                               "rhs_evals": None, "linear_rhs_evals": None, "jac_evals": None,
                               "linear_setups": None, "linear_solves": None, "linear_iters": None}
                if arm_name.endswith("_fft_jit"):
                    rec["linear_backend"] = "custom_LinearDiagRootFinder_spectral_diagonal"
            except WallCapExceeded as exc:
                rec.update(status="timeout", message=str(exc), timed_samples=[], warm_wall_seconds=None)
            except Exception as exc:
                rec.update(status="failed", message=str(exc)[:200], timed_samples=[], warm_wall_seconds=None)
            emit(fh, rec)
    return 0


def run_diffrax_arms(c: dict[str, Any], wall_cap: float) -> list[dict[str, Any]]:
    cid = c["case"]
    rows = []
    specs = [
        ("diffrax_kencarp4_jit", "ark_dense_jit", "fixed_linear_G_dense_jit",
         cid in DIFFRAX_DENSE_CASES and c["supported_fixed_l"], "non_fixed_L_or_n_exceeds_dense_xla_limit"),
        ("diffrax_kvaerno5_jit", "esdirk_dense_jit", "full_rhs_ad_jit",
         cid in DIFFRAX_DENSE_CASES, "n_exceeds_dense_xla_limit"),
        ("diffrax_kencarp4_fft_jit", "ark_fft", "fixed_linear_G_fft",
         cid in FFT_META, "non_periodic_separable"),
    ]
    for arm, family, permission, eligible, reason in specs:
        if SELECTED_ARMS and arm not in SELECTED_ARMS:
            continue
        if not eligible:
            for rtol in RTOLS:
                rec = base_record(c, arm, family, permission, rtol)
                rec.update(status="unsupported", message=reason)
                rows.append(rec)
            continue
        fd, name = tempfile.mkstemp(prefix=f"rdi_repair_{cid}_{arm}_", suffix=".jsonl")
        os.close(fd)
        tmp_path = pathlib.Path(name)
        cmd = [sys.executable, "-B", str(pathlib.Path(__file__).resolve()),
               "--diffrax-worker", cid, arm, str(wall_cap), str(tmp_path),
               "--repo-root", str(ROOT), "--reference-dir", str(V2_DIR), "--fixtures", str(FIX_DIR),
               "--repeats", str(REPEATS), "--warmup-cap", str(WARMUP_CAP)]
        for rtol in RTOLS:
            cmd.extend(["--rtol", repr(rtol)])
        if WATCHDOG_STATE is not None:
            cmd.extend(["--watchdog-state", str(WATCHDOG_STATE)])
        timed_out = False
        stderr = ""
        try:
            proc = subprocess.run(cmd, timeout=WARMUP_CAP + len(RTOLS) * (REPEATS + 1) * wall_cap + 30,
                                  capture_output=True, text=True)
            timed_out = proc.returncode == 124
            stderr = proc.stderr[-600:] if proc.returncode else ""
        except subprocess.TimeoutExpired:
            timed_out = True
        done = []
        try:
            for line in tmp_path.read_text().splitlines():
                try:
                    done.append(json.loads(line))
                except json.JSONDecodeError:
                    break
        finally:
            tmp_path.unlink(missing_ok=True)
            phase_end()
        rows.extend(done)
        completed = {r["rtol"] for r in done}
        for rtol in RTOLS:
            if rtol in completed:
                continue
            rec = base_record(c, arm, family, permission, rtol)
            rec.update(status="timeout" if timed_out else "failed",
                       message="worker_deadline_or_censored" if timed_out else "worker_aborted",
                       worker_stderr=stderr)
            rows.append(rec)
    return rows


def main() -> int:
    global ROOT, V2_DIR, FIX_DIR, RTOLS, SELECTED_ARMS, REPEATS, WARMUP_CAP, ALLOC_AUDIT, WATCHDOG_STATE
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="")
    ap.add_argument("--self-verify", action="store_true")
    ap.add_argument("--wall-cap", type=float, default=8.0)
    ap.add_argument("--warmup-cap", type=float, default=60.0)
    ap.add_argument("--repeats", type=int, default=3)
    ap.add_argument("--alloc-audit", action="store_true")
    ap.add_argument("--repo-root", type=pathlib.Path, default=ROOT)
    ap.add_argument("--reference-dir", type=pathlib.Path)
    ap.add_argument("--fixtures", type=pathlib.Path)
    ap.add_argument("--watchdog-state", type=pathlib.Path)
    ap.add_argument("--case", action="append", choices=ALL_CASES)
    ap.add_argument("--arm", action="append", choices=sorted(set(SCIPY_ARMS) | DIFFRAX_ARMS))
    ap.add_argument("--rtol", type=float, action="append")
    ap.add_argument("--diffrax-worker", nargs=4, metavar=("CASE", "ARM", "WALL_CAP", "TMP_OUT"))
    args = ap.parse_args()
    if not 0 < args.wall_cap <= 8 or not 0 < args.warmup_cap <= 60 or not 0 <= args.repeats <= 10:
        ap.error("Require 0 < wall-cap <= 8, 0 < warmup-cap <= 60, 0 <= repeats <= 10")
    if args.rtol and any(not math.isfinite(x) or x <= 0 for x in args.rtol):
        ap.error("rtol must be finite and positive")
    ROOT = args.repo_root.resolve()
    V2_DIR = args.reference_dir or ROOT / "research/vigilode_rdi/V2"
    FIX_DIR = args.fixtures or V2_DIR / "fixtures"
    RTOLS = list(dict.fromkeys(args.rtol or DEFAULT_RTOLS))
    SELECTED_ARMS = set(args.arm or [])
    REPEATS, WARMUP_CAP, ALLOC_AUDIT, WATCHDOG_STATE = args.repeats, args.warmup_cap, args.alloc_audit, args.watchdog_state
    refs = json.loads((V2_DIR / "REFERENCES.json").read_text())["cases"]
    if args.diffrax_worker:
        cid, arm, cap, output = args.diffrax_worker
        return run_diffrax_worker(load_case(cid, refs), arm, float(cap), pathlib.Path(output))
    if not args.out:
        ap.error("--out is required")
    out = pathlib.Path(args.out)
    check_output_path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    cases = [load_case(cid, refs) for cid in (args.case or ALL_CASES)]
    if args.self_verify:
        return self_verify(cases, out)
    with out.open("x", encoding="utf-8") as fh:
        for c in cases:
            for arm, method in SCIPY_ARMS.items():
                if SELECTED_ARMS and arm not in SELECTED_ARMS:
                    continue
                for rec in run_scipy_arm(c, method, arm, args.wall_cap):
                    fh.write(json.dumps(rec, separators=(",", ":"), allow_nan=False) + "\n")
                    fh.flush()
            for rec in run_diffrax_arms(c, args.wall_cap):
                fh.write(json.dumps(rec, separators=(",", ":"), allow_nan=False) + "\n")
                fh.flush()
            print(json.dumps({"ecosystem": "python", "case": c["case"], "done": True}), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
