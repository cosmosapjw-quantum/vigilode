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

ROOT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203")
V2_DIR = ROOT / "research/vigilode_rdi/V2"
FIX_DIR = V2_DIR / "fixtures"

CASES_NEW = [f"H{i:02d}" for i in range(1, 11)]
CASES_HIST = [f"IMEX-{i}" for i in range(1, 7)] + [f"ADV-{i}" for i in range(1, 5)]
ALL_CASES = CASES_NEW + CASES_HIST
RTOLS = [1e-2, 3e-3, 1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9]
MAX_STEPS = 10_000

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

    for lvl, rtol in enumerate(RTOLS):
        atol = 0.01 * rtol
        def _solve_once(cap: float):
            t0 = time.perf_counter()
            calls = [0]
            def fun(t, y):
                calls[0] += 1
                if (calls[0] & 15) == 0 and (time.perf_counter() - t0) > cap:
                    raise WallCapExceeded()
                return nl(t, y) + st(t, y)
            kwargs: dict[str, Any] = dict(method=method, t_eval=c["times"], rtol=rtol, atol=atol)
            if is_stiff:
                def jac(t, y):
                    if (time.perf_counter() - t0) > cap:
                        raise WallCapExceeded()
                    return (dnj(t, y) + stj(t, y)).tocsc()
                kwargs["jac"] = jac
            sol = scipy.integrate.solve_ivp(fun, (0.0, c["T"]), c["y0"], **kwargs)
            dt = time.perf_counter() - t0
            return sol, dt

        status = "success"
        msg = "ok"
        sol = None
        cold_dt = 0.0
        try:
            tracemalloc.start()
            sol, cold_dt = _solve_once(wall_cap)
            _, peak_bytes = tracemalloc.get_traced_memory()
            tracemalloc.stop()
        except WallCapExceeded:
            tracemalloc.stop()
            status, msg, cold_dt, peak_bytes = "timeout", f"wall_cap_{wall_cap}s", wall_cap, 0
        except Exception as e:
            if tracemalloc.is_tracing():
                tracemalloc.stop()
            status, msg, peak_bytes = "failed", str(e)[:200], 0

        if status == "success" and (sol is None or not sol.success):
            status = "incomplete"
            msg = str(getattr(sol, "message", "solver_failed"))[:200]

        if status != "success":
            rows.append({
                "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                "observer_policy": "dense_interpolant_no_step_clip",
                "case": c["case"], "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": rtol, "steps": 0,
                "status": status, "message": msg, "reference_proxy": c["reference_proxy"],
                "cold_wall_seconds": cold_dt, "warm_wall_seconds": None, "timed_samples": [],
            })
            continue

        states = sol.y.T
        ok, de, ie, ee, h = compute_errors(states, c["ref_y"])
        if not ok:
            rows.append({
                "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                "observer_policy": "dense_interpolant_no_step_clip",
                "case": c["case"], "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": rtol, "steps": 0,
                "status": "failed", "message": "nonfinite_or_shape", "reference_proxy": c["reference_proxy"],
                "cold_wall_seconds": cold_dt, "warm_wall_seconds": None, "timed_samples": [],
            })
            continue

        # Multi-repeat warm timing for fast/moderate solves
        samples = [cold_dt]
        n_rep = 5 if cold_dt < 0.25 else (3 if cold_dt < 1.0 else 0)
        if n_rep > 0:
            try:
                _solve_once(wall_cap)  # 1 warmup
                samples = []
                for _ in range(n_rep):
                    _, dti = _solve_once(wall_cap)
                    samples.append(dti)
            except Exception:
                pass
        warm_dt = float(statistics.median(samples))
        rows.append({
            "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
            "observer_policy": "dense_interpolant_no_step_clip",
            "case": c["case"], "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": rtol, "steps": 0,
            "status": "success", "message": "ok",
            "dense_error": de, "interior_dense_error": ie, "endpoint_error": ee,
            "reference_proxy": c["reference_proxy"],
            "cold_wall_seconds": cold_dt, "warm_wall_seconds": warm_dt, "timed_samples": samples,
            "alloc_calls": None, "alloc_bytes": int(peak_bytes),
            "work": {
                "accepted_steps": None, "rejected_steps": None,
                "rhs_evals": int(getattr(sol, "nfev", 0)),
                "linear_rhs_evals": 0,
                "jac_evals": int(getattr(sol, "njev", 0)),
                "linear_setups": int(getattr(sol, "nlu", 0)),
                "linear_iters": 0,
            },
            "trajectory_sha256": h,
        })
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
            return sol.ys, sol.result, sol.stats["num_accepted_steps"], sol.stats["num_rejected_steps"]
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
            return ys_phys, sol.result, sol.stats["num_accepted_steps"], sol.stats["num_rejected_steps"]
    else:
        raise ValueError(f"Unknown diffrax arm: {arm_name}")

    def emit(fh, rec: dict[str, Any]) -> None:
        fh.write(json.dumps(rec, separators=(",", ":"), allow_nan=False) + "\n")
        fh.flush()

    with tmp_out.open("w", encoding="utf-8") as fh:
        # 1-step JIT compilation warmup (t1 = min(1e-6, T)) guarded by 60s timer
        jit_timer = threading.Timer(60.0, lambda: os._exit(124))
        jit_timer.daemon = True
        jit_timer.start()
        t_jit0 = time.perf_counter()
        try:
            ys0, _, _, _ = _run_jit(
                jnp.asarray(1e-2, dtype=jnp.float64),
                jnp.asarray(1e-4, dtype=jnp.float64),
                t1_warm_j,
                ts_warm,
            )
            jax.block_until_ready(ys0)
            jit_compile_s = time.perf_counter() - t_jit0
        except Exception as e:
            jit_timer.cancel()
            for lvl, rtol in enumerate(RTOLS):
                emit(fh, {
                    "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                    "observer_policy": "dense_interpolant_no_step_clip",
                    "case": cid, "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": rtol, "steps": 0,
                    "status": "failed", "message": f"jit_failed: {str(e)[:160]}",
                    "reference_proxy": c["reference_proxy"],
                })
            return 0
        finally:
            jit_timer.cancel()

        for lvl, rtol in enumerate(RTOLS):
            atol = 0.01 * rtol
            rt_j = jnp.asarray(rtol, dtype=jnp.float64)
            at_j = jnp.asarray(atol, dtype=jnp.float64)

            lvl_timer = threading.Timer(wall_cap, lambda: os._exit(124))
            lvl_timer.daemon = True
            lvl_timer.start()
            t0 = time.perf_counter()
            ys, res_code, nacc, nrej = _run_jit(rt_j, at_j, t1_full_j, ts_j)
            jax.block_until_ready(ys)
            dt = time.perf_counter() - t0
            lvl_timer.cancel()

            if dt > wall_cap:
                emit(fh, {
                    "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                    "observer_policy": "dense_interpolant_no_step_clip",
                    "case": cid, "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": rtol, "steps": 0,
                    "status": "timeout", "message": f"wall_cap_{wall_cap}s_exceeded_{dt:.2f}s",
                    "reference_proxy": c["reference_proxy"],
                    "cold_wall_seconds": jit_compile_s + dt, "warm_wall_seconds": None,
                    "jit_compile_seconds": jit_compile_s, "timed_samples": [],
                })
                for rem_lvl in range(lvl + 1, len(RTOLS)):
                    emit(fh, {
                        "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                        "observer_policy": "dense_interpolant_no_step_clip",
                        "case": cid, "cohort": c["cohort"], "n": c["n"], "level": rem_lvl, "rtol": RTOLS[rem_lvl], "steps": 0,
                        "status": "timeout", "message": "censored_after_coarser_rtol_wall_cap",
                        "reference_proxy": c["reference_proxy"],
                        "cold_wall_seconds": jit_compile_s + wall_cap, "warm_wall_seconds": None,
                        "jit_compile_seconds": jit_compile_s, "timed_samples": [],
                    })
                return 0

            if not bool(res_code == diffrax.RESULTS.successful):
                emit(fh, {
                    "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                    "observer_policy": "dense_interpolant_no_step_clip",
                    "case": cid, "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": rtol, "steps": 0,
                    "status": "incomplete", "message": f"diffrax_result_{res_code}",
                    "reference_proxy": c["reference_proxy"],
                    "cold_wall_seconds": jit_compile_s + dt, "warm_wall_seconds": None,
                    "jit_compile_seconds": jit_compile_s, "timed_samples": [],
                })
                continue

            states = np.asarray(ys, dtype=np.float64)
            ok, de, ie, ee, h = compute_errors(states, c["ref_y"])
            if not ok:
                emit(fh, {
                    "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                    "observer_policy": "dense_interpolant_no_step_clip",
                    "case": cid, "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": rtol, "steps": 0,
                    "status": "failed", "message": "nonfinite_or_shape", "reference_proxy": c["reference_proxy"],
                })
                continue

            samples = [dt]
            n_rep = 5 if dt < 0.25 else (3 if dt < 1.0 else 0)
            if n_rep > 0:
                ys_w, _, _, _ = _run_jit(rt_j, at_j, t1_full_j, ts_j)
                jax.block_until_ready(ys_w)
                samples = []
                for _ in range(n_rep):
                    t1 = time.perf_counter()
                    ys_r, _, _, _ = _run_jit(rt_j, at_j, t1_full_j, ts_j)
                    jax.block_until_ready(ys_r)
                    samples.append(time.perf_counter() - t1)
            warm_dt = float(statistics.median(samples))
            emit(fh, {
                "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                "observer_policy": "dense_interpolant_no_step_clip",
                "case": cid, "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": rtol, "steps": 0,
                "status": "success", "message": "ok",
                "dense_error": de, "interior_dense_error": ie, "endpoint_error": ee,
                "reference_proxy": c["reference_proxy"],
                "cold_wall_seconds": jit_compile_s + warm_dt, "warm_wall_seconds": warm_dt,
                "jit_compile_seconds": jit_compile_s, "timed_samples": samples,
                "alloc_calls": None, "alloc_bytes": None,
                "work": {
                    "accepted_steps": int(nacc), "rejected_steps": int(nrej),
                    "rhs_evals": None, "linear_rhs_evals": None, "jac_evals": None, "linear_setups": None, "linear_iters": 0,
                },
                "trajectory_sha256": h,
            })
    return 0


def run_diffrax_arms(c: dict[str, Any], wall_cap: float) -> list[dict[str, Any]]:
    cid = c["case"]
    rows: list[dict[str, Any]] = []
    specs = [
        ("diffrax_kencarp4_jit", "ark_dense_jit", "fixed_linear_G_dense_jit",
         cid in DIFFRAX_DENSE_CASES and c["supported_fixed_l"], "non_fixed_L_or_n_exceeds_dense_xla_limit"),
        ("diffrax_kvaerno5_jit", "esdirk_dense_jit", "full_rhs_ad_jit",
         cid in DIFFRAX_DENSE_CASES, "n_exceeds_dense_xla_limit"),
        ("diffrax_kencarp4_fft_jit", "ark_fft", "fixed_linear_G_fft",
         cid in FFT_META, "non_periodic_separable"),
    ]
    for arm_name, family, perm, eligible, unsup_msg in specs:
        if not eligible:
            for lvl, rtol in enumerate(RTOLS):
                rows.append({
                    "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                    "observer_policy": "dense_interpolant_no_step_clip",
                    "case": cid, "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": rtol, "steps": 0,
                    "status": "unsupported", "message": unsup_msg,
                    "reference_proxy": c["reference_proxy"],
                })
            continue

        fd, tmp_name = tempfile.mkstemp(prefix=f"dfx_{cid}_{arm_name}_", suffix=".jsonl", dir="/tmp")
        os.close(fd)
        tmp_path = pathlib.Path(tmp_name)
        timed_out = False
        try:
            cmd = [
                sys.executable, "-B", str(pathlib.Path(__file__).resolve()),
                "--diffrax-worker", cid, arm_name, str(wall_cap), str(tmp_path),
            ]
            proc = subprocess.run(cmd, timeout=90.0, capture_output=True, text=True)
            if proc.returncode == 124:
                timed_out = True
            elif proc.returncode != 0:
                timed_out = False
        except subprocess.TimeoutExpired:
            timed_out = True

        done_rows: list[dict[str, Any]] = []
        if tmp_path.exists():
            for line in tmp_path.read_text(encoding="utf-8").splitlines():
                line = line.strip()
                if line:
                    try:
                        done_rows.append(json.loads(line))
                    except json.JSONDecodeError:
                        pass
            tmp_path.unlink(missing_ok=True)

        rows.extend(done_rows)
        start_lvl = len(done_rows)
        for lvl in range(start_lvl, len(RTOLS)):
            msg = f"wall_cap_{wall_cap}s" if (timed_out and lvl == start_lvl) else (
                "censored_after_coarser_rtol_wall_cap" if timed_out else "worker_aborted"
            )
            rows.append({
                "ecosystem": "python", "arm": arm_name, "family": family, "permission": perm,
                "observer_policy": "dense_interpolant_no_step_clip",
                "case": cid, "cohort": c["cohort"], "n": c["n"], "level": lvl, "rtol": RTOLS[lvl], "steps": 0,
                "status": "timeout" if timed_out else "failed",
                "message": msg,
                "reference_proxy": c["reference_proxy"],
                "cold_wall_seconds": wall_cap, "warm_wall_seconds": None, "timed_samples": [],
            })
    return rows


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="")
    ap.add_argument("--self-verify", action="store_true")
    ap.add_argument("--wall-cap", type=float, default=8.0)
    ap.add_argument("--resume", action="store_true")
    ap.add_argument("--diffrax-worker", nargs=4, metavar=("CASE", "ARM", "WALL_CAP", "TMP_OUT"))
    args = ap.parse_args()

    refs = json.loads((V2_DIR / "REFERENCES.json").read_text())["cases"]

    if args.diffrax_worker:
        cid, arm_name, wcap_s, tmp_s = args.diffrax_worker
        c = load_case(cid, refs)
        return run_diffrax_worker(c, arm_name, float(wcap_s), pathlib.Path(tmp_s))

    if not args.out:
        raise SystemExit("--out is required")

    cases = [load_case(cid, refs) for cid in ALL_CASES]
    out_path = pathlib.Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)

    if args.self_verify:
        return self_verify(cases, out_path)

    existing_by_case: dict[str, list[dict[str, Any]]] = {}
    if args.resume and out_path.exists():
        for line in out_path.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            r = json.loads(line)
            existing_by_case.setdefault(r["case"], []).append(r)

    completed_cases = {cid for cid, rs in existing_by_case.items() if len(rs) == 90}
    total = 0
    mode_rows = []
    for c in cases:
        if c["case"] in completed_cases:
            mode_rows.extend(existing_by_case[c["case"]])

    with out_path.open("w", encoding="utf-8") as fh:
        for r in mode_rows:
            fh.write(json.dumps(r, separators=(",", ":"), allow_nan=False) + "\n")
            total += 1
        fh.flush()
        if completed_cases:
            print(json.dumps({"ecosystem": "python", "resumed_cases": sorted(completed_cases), "rows_preserved": total}), flush=True)

        for c in cases:
            if c["case"] in completed_cases:
                continue
            batch = []
            batch.extend(run_scipy_arm(c, "Radau", "scipy_radau_sparse", args.wall_cap))
            batch.extend(run_scipy_arm(c, "BDF", "scipy_bdf_sparse", args.wall_cap))
            batch.extend(run_scipy_arm(c, "DOP853", "scipy_dop853", args.wall_cap))
            batch.extend(run_diffrax_arms(c, args.wall_cap))
            for r in batch:
                fh.write(json.dumps(r, separators=(",", ":"), allow_nan=False) + "\n")
                total += 1
            fh.flush()
            print(json.dumps({"ecosystem": "python", "case": c["case"], "rows_written": total}), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
