#!/usr/bin/env python3
"""
Adversarial External Comparison: Python Diffrax (JAX x64) + SciPy Sparse Stiff
against VigilODE IMEX-FRG across IMEX-1..6 and ADV-1..4.

CLI:
  /tmp/imex_adversarial_ext/py_venv/bin/python python_diffrax_imex_bench.py \
      --fixtures /tmp/imex_adversarial_ext/fixtures \
      --out /tmp/imex_adversarial_ext/python_results.json \
      [--self-verify] [--cases IMEX-5,IMEX-6,...] [--warmups 2] [--blocks 7]
"""

import os

# Enforce single-threaded CPU execution before importing JAX/NumPy/SciPy
os.environ.setdefault("XLA_FLAGS", "--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1")
os.environ.setdefault("OMP_NUM_THREADS", "1")
os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
os.environ.setdefault("MKL_NUM_THREADS", "1")
os.environ.setdefault("NUMEXPR_NUM_THREADS", "1")

import argparse
import json
import math
import statistics
import subprocess
import sys
import time
import tracemalloc
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Tuple

import jax

jax.config.update("jax_enable_x64", True)

import diffrax
import equinox as eqx
import jax.numpy as jnp
from jax.experimental.sparse import BCOO
import numpy as np
import optimistix as optx
import scipy.integrate
import scipy.sparse

TARGETS = [1e-4, 1e-6, 1e-8]
ADAPTIVE_RTOLS = [1e-2, 3e-3, 1e-3, 3e-4, 1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9]
MAX_STEPS = 50_000

DIFFRAX_STANDARD_CASES = {"IMEX-5", "IMEX-6", "ADV-1", "ADV-4"}
SEPARABLE_2D_META = {
    "IMEX-1": (64, 64, 2),
    "IMEX-2": (64, 64, 2),
    "IMEX-3": (64, 64, 1),
    "ADV-2": (48, 48, 1),
    "ADV-3": (48, 48, 1),
}


class WallCapError(Exception):
    pass


@dataclass
class CaseFixture:
    case_id: str
    n: int
    tf: float
    autonomous: bool
    t_eval: np.ndarray
    y0: np.ndarray
    l_y0: np.ndarray
    n_y0: np.ndarray
    ref_y: np.ndarray  # shape (nt, n)
    L_csc: scipy.sparse.csc_matrix
    extra_f64: np.ndarray


def _resolve_path(entry: Dict[str, Any], fixtures_dir: Path, case_id: str, keys: List[str], suffixes: List[str]) -> Optional[Path]:
    for k in keys:
        v = entry.get(k)
        if v is not None:
            p = Path(str(v))
            return p if p.is_absolute() else (fixtures_dir / p)
    files = entry.get("files")
    if isinstance(files, dict):
        for k in keys:
            v = files.get(k)
            if v is not None:
                p = Path(str(v))
                return p if p.is_absolute() else (fixtures_dir / p)
    for suf in suffixes:
        c1 = fixtures_dir / f"{case_id}_{suf}"
        if c1.is_file():
            return c1
        c2 = fixtures_dir / case_id / suf
        if c2.is_file():
            return c2
    return None


def load_fixtures(fixtures_dir: Path) -> List[CaseFixture]:
    manifest_path = fixtures_dir / "manifest.json"
    if not manifest_path.is_file():
        raise FileNotFoundError(f"Missing manifest.json at {manifest_path}")
    raw = json.loads(manifest_path.read_text(encoding="utf-8"))

    entries: List[Tuple[str, Dict[str, Any]]] = []
    if isinstance(raw, dict):
        if "cases" in raw:
            c = raw["cases"]
            if isinstance(c, list):
                for item in c:
                    cid = str(item.get("case_id", item.get("id", "")))
                    entries.append((cid, item))
            elif isinstance(c, dict):
                for k, item in c.items():
                    cid = str(item.get("case_id", item.get("id", k)))
                    entries.append((cid, item))
        elif "problems" in raw:
            for item in raw["problems"]:
                cid = str(item.get("case_id", item.get("id", "")))
                entries.append((cid, item))
        else:
            for k, item in raw.items():
                if isinstance(item, dict):
                    cid = str(item.get("case_id", item.get("id", k)))
                    entries.append((cid, item))
    elif isinstance(raw, list):
        for item in raw:
            cid = str(item.get("case_id", item.get("id", "")))
            entries.append((cid, item))

    fixtures: List[CaseFixture] = []
    for cid, entry in entries:
        n = int(entry["n"])
        tf = float(entry["tf"])
        autonomous = bool(entry.get("autonomous", cid not in ("IMEX-6", "ADV-4")))

        if isinstance(entry.get("t_eval"), list):
            t_eval = np.asarray(entry["t_eval"], dtype=np.float64)
        else:
            tp = _resolve_path(entry, fixtures_dir, cid, ["t_eval_file", "t_eval_path", "t_eval"], ["t_eval.f64"])
            t_eval = np.fromfile(tp, dtype="<f8") if tp is not None else np.linspace(0.0, tf, 11, dtype=np.float64)

        y0_p = _resolve_path(entry, fixtures_dir, cid, ["y0_file", "y0_path", "y0"], ["y0.f64"])
        ly0_p = _resolve_path(entry, fixtures_dir, cid, ["l_y0_file", "l_y0_path", "l_y0"], ["l_y0.f64"])
        ny0_p = _resolve_path(entry, fixtures_dir, cid, ["n_y0_file", "n_y0_path", "n_y0"], ["n_y0.f64"])
        ref_p = _resolve_path(entry, fixtures_dir, cid, ["ref_y_file", "y_ref_file", "ref_y_path", "ref_y", "y_ref"], ["ref_y.f64", "y_ref.f64"])
        cp_p = _resolve_path(entry, fixtures_dir, cid, ["col_ptr_file", "l_col_ptr_file", "col_ptr"], ["col_ptr.i64", "l_col_ptr.i64"])
        ri_p = _resolve_path(entry, fixtures_dir, cid, ["row_idx_file", "l_row_idx_file", "row_idx"], ["row_idx.i64", "l_row_idx.i64"])
        val_p = _resolve_path(entry, fixtures_dir, cid, ["values_file", "l_values_file", "values"], ["values.f64", "l_values.f64"])
        ext_p = _resolve_path(entry, fixtures_dir, cid, ["extra_f64_file", "extra_file", "extra_f64", "extra"], ["extra_f64.f64", "extra.f64"])

        for lbl, p in [("y0", y0_p), ("l_y0", ly0_p), ("n_y0", ny0_p), ("ref_y", ref_p), ("col_ptr", cp_p), ("row_idx", ri_p), ("values", val_p)]:
            if p is None:
                raise FileNotFoundError(f"Case {cid} missing fixture file for {lbl}")

        y0 = np.fromfile(y0_p, dtype="<f8").astype(np.float64, copy=False)
        l_y0 = np.fromfile(ly0_p, dtype="<f8").astype(np.float64, copy=False)
        n_y0 = np.fromfile(ny0_p, dtype="<f8").astype(np.float64, copy=False)
        ref_flat = np.fromfile(ref_p, dtype="<f8").astype(np.float64, copy=False)
        col_ptr = np.fromfile(cp_p, dtype="<i8").astype(np.int64, copy=False)
        row_idx = np.fromfile(ri_p, dtype="<i8").astype(np.int64, copy=False)
        values = np.fromfile(val_p, dtype="<f8").astype(np.float64, copy=False)
        extra_f64 = np.fromfile(ext_p, dtype="<f8").astype(np.float64, copy=False) if ext_p is not None else np.empty(0, dtype=np.float64)

        assert y0.shape == (n,), f"{cid}: y0 shape {y0.shape} != ({n},)"
        assert l_y0.shape == (n,), f"{cid}: l_y0 shape {l_y0.shape} != ({n},)"
        assert n_y0.shape == (n,), f"{cid}: n_y0 shape {n_y0.shape} != ({n},)"
        assert ref_flat.size == len(t_eval) * n, f"{cid}: ref_y size mismatch"
        assert col_ptr.size == n + 1, f"{cid}: col_ptr size mismatch"
        assert row_idx.size == values.size, f"{cid}: row_idx/values size mismatch"

        ref_y = ref_flat.reshape((len(t_eval), n))
        L_csc = scipy.sparse.csc_matrix((values, row_idx, col_ptr), shape=(n, n))
        L_csc.sort_indices()
        fixtures.append(CaseFixture(cid, n, tf, autonomous, t_eval, y0, l_y0, n_y0, ref_y, L_csc, extra_f64))
    return fixtures


# ---------------------------------------------------------------------------
# Nonlinear Callbacks & Analytical Sparse Jacobians (NumPy + JAX)
# ---------------------------------------------------------------------------

def make_numpy_nonlinear_and_jac(cf: CaseFixture) -> Tuple[Callable[[float, np.ndarray], np.ndarray], Callable[[float, np.ndarray], scipy.sparse.csc_matrix]]:
    cid = cf.case_id
    n = cf.n
    ext = cf.extra_f64

    if cid == "IMEX-1":
        ncell = 4096
        rows = np.concatenate([np.arange(ncell), np.arange(ncell), np.arange(ncell, 2 * ncell), np.arange(ncell, 2 * ncell)])
        cols = np.concatenate([np.arange(ncell), np.arange(ncell, 2 * ncell), np.arange(ncell), np.arange(ncell, 2 * ncell)])

        def nl(t: float, y: np.ndarray) -> np.ndarray:
            u = y[:ncell]
            v = y[ncell:]
            uv2 = u * v * v
            out = np.empty(n, dtype=np.float64)
            out[:ncell] = -uv2 + 0.04
            out[ncell:] = uv2
            return out

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            u = y[:ncell]
            v = y[ncell:]
            v2 = v * v
            two_uv = 2.0 * u * v
            data = np.concatenate([-v2, -two_uv, v2, two_uv])
            return scipy.sparse.coo_matrix((data, (rows, cols)), shape=(n, n)).tocsc()

        return nl, dnj

    if cid == "IMEX-2":
        ncell = 4096
        rows = np.concatenate([np.arange(ncell), np.arange(ncell), np.arange(ncell, 2 * ncell), np.arange(ncell, 2 * ncell)])
        cols = np.concatenate([np.arange(ncell), np.arange(ncell, 2 * ncell), np.arange(ncell), np.arange(ncell, 2 * ncell)])

        def nl(t: float, y: np.ndarray) -> np.ndarray:
            u = y[:ncell]
            v = y[ncell:]
            u2v = u * u * v
            out = np.empty(n, dtype=np.float64)
            out[:ncell] = 1.0 + u2v
            out[ncell:] = 2.5 * u - u2v
            return out

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            u = y[:ncell]
            v = y[ncell:]
            u2 = u * u
            two_uv = 2.0 * u * v
            data = np.concatenate([two_uv, u2, 2.5 - two_uv, -u2])
            return scipy.sparse.coo_matrix((data, (rows, cols)), shape=(n, n)).tocsc()

        return nl, dnj

    if cid == "IMEX-3":
        idx = np.arange(n)

        def nl(t: float, y: np.ndarray) -> np.ndarray:
            return 5.0 * (y - y * y * y)

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            diag = 5.0 * (1.0 - 3.0 * y * y)
            return scipy.sparse.diags(diag, offsets=0, shape=(n, n), format="csc")

        return nl, dnj

    if cid == "IMEX-4":
        nt, np_ = 48, 96
        adv_coeff = 0.5 / (2.0 * (2.0 * math.pi / 96.0))
        q = ext[:4608]
        r_idx = np.arange(nt)[:, None]
        x_idx = np.arange(np_)[None, :]
        i_all = (r_idx * np_ + x_idx).ravel()
        prev_all = (r_idx * np_ + (x_idx - 1) % np_).ravel()
        next_all = (r_idx * np_ + (x_idx + 1) % np_).ravel()
        rows = np.concatenate([i_all, i_all, i_all])
        cols = np.concatenate([i_all, next_all, prev_all])
        off_next = np.full(n, -adv_coeff, dtype=np.float64)
        off_prev = np.full(n, adv_coeff, dtype=np.float64)

        def nl(t: float, y: np.ndarray) -> np.ndarray:
            y2d = y.reshape((nt, np_))
            adv = -adv_coeff * (np.roll(y2d, -1, axis=1) - np.roll(y2d, 1, axis=1)).ravel()
            return adv + q * y * (1.0 - y)

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            diag = q * (1.0 - 2.0 * y)
            data = np.concatenate([diag, off_next, off_prev])
            return scipy.sparse.coo_matrix((data, (rows, cols)), shape=(n, n)).tocsc()

        return nl, dnj

    if cid == "IMEX-5":
        dx = 1.0 / 512.0
        burg_scale = 0.5 / (2.0 * dx)
        i_all = np.arange(n)
        prev_all = (i_all - 1) % n
        next_all = (i_all + 1) % n
        rows = np.concatenate([i_all, i_all, i_all])
        cols = np.concatenate([i_all, next_all, prev_all])

        def nl(t: float, y: np.ndarray) -> np.ndarray:
            y_next = np.roll(y, -1)
            y_prev = np.roll(y, 1)
            return -burg_scale * (y_next * y_next - y_prev * y_prev) + y * (1.0 - y)

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            y_next = np.roll(y, -1)
            y_prev = np.roll(y, 1)
            diag = 1.0 - 2.0 * y
            data = np.concatenate([diag, -2.0 * burg_scale * y_next, 2.0 * burg_scale * y_prev])
            return scipy.sparse.coo_matrix((data, (rows, cols)), shape=(n, n)).tocsc()

        return nl, dnj

    if cid == "IMEX-6":
        q = ext[:256]
        diag = ext[256:512]
        s_off = ext[512:767]
        k_arr = np.arange(256, dtype=np.float64)

        def nl(t: float, y: np.ndarray) -> np.ndarray:
            phase = 2.0 * t + 0.1 * k_arr
            ys = 1.0 + 0.2 * np.sin(phase)
            dys = 0.4 * np.cos(phase)
            l_ys = diag * ys
            l_ys[1:] += s_off * ys[:-1]
            l_ys[:-1] += s_off * ys[1:]
            return dys - l_ys - q * (y * y * y - ys * ys * ys)

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            d = -3.0 * q * (y * y)
            return scipy.sparse.diags(d, offsets=0, shape=(n, n), format="csc")

        return nl, dnj

    if cid == "ADV-1":
        ncell = 256
        rows = np.concatenate([np.arange(ncell), np.arange(ncell), np.arange(ncell, 2 * ncell), np.arange(ncell, 2 * ncell)])
        cols = np.concatenate([np.arange(ncell), np.arange(ncell, 2 * ncell), np.arange(ncell), np.arange(ncell, 2 * ncell)])

        def nl(t: float, y: np.ndarray) -> np.ndarray:
            u = y[:ncell]
            v = y[ncell:]
            u2v = u * u * v
            out = np.empty(n, dtype=np.float64)
            out[:ncell] = 60.0 * (1.0 + u2v - 4.4 * u)
            out[ncell:] = 60.0 * (3.4 * u - u2v)
            return out

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            u = y[:ncell]
            v = y[ncell:]
            u2 = u * u
            two_uv = 2.0 * u * v
            data = np.concatenate([60.0 * (two_uv - 4.4), 60.0 * u2, 60.0 * (3.4 - two_uv), -60.0 * u2])
            return scipy.sparse.coo_matrix((data, (rows, cols)), shape=(n, n)).tocsc()

        return nl, dnj

    if cid == "ADV-2":
        nx, ny = 48, 48
        dx = dy = 1.0 / 48.0
        cx = 2.5 / (2.0 * dx)
        cy = -1.75 / (2.0 * dy)
        iy = np.arange(ny)[:, None]
        ix = np.arange(nx)[None, :]
        i_all = (iy * nx + ix).ravel()
        left = (iy * nx + (ix - 1) % nx).ravel()
        right = (iy * nx + (ix + 1) % nx).ravel()
        down = (((iy - 1) % ny) * nx + ix).ravel()
        up = (((iy + 1) % ny) * nx + ix).ravel()
        rows = np.concatenate([i_all, i_all, i_all, i_all, i_all])
        cols = np.concatenate([i_all, right, left, up, down])
        c_right = np.full(n, -cx, dtype=np.float64)
        c_left = np.full(n, cx, dtype=np.float64)
        c_up = np.full(n, -cy, dtype=np.float64)
        c_down = np.full(n, cy, dtype=np.float64)

        def nl(t: float, y: np.ndarray) -> np.ndarray:
            u2d = y.reshape((ny, nx))
            adv_x = -cx * (np.roll(u2d, -1, axis=1) - np.roll(u2d, 1, axis=1))
            adv_y = -cy * (np.roll(u2d, -1, axis=0) - np.roll(u2d, 1, axis=0))
            return (adv_x + adv_y).ravel() + y * (1.0 - y)

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            diag = 1.0 - 2.0 * y
            data = np.concatenate([diag, c_right, c_left, c_up, c_down])
            return scipy.sparse.coo_matrix((data, (rows, cols)), shape=(n, n)).tocsc()

        return nl, dnj

    if cid == "ADV-3":
        def nl(t: float, y: np.ndarray) -> np.ndarray:
            return 0.5 * np.sin(y)

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            return scipy.sparse.diags(0.5 * np.cos(y), offsets=0, shape=(n, n), format="csc")

        return nl, dnj

    if cid == "ADV-4":
        x = np.arange(512, dtype=np.float64) / 512.0
        spatial_env = np.exp(-80.0 * (x - 0.5) ** 2)

        def nl(t: float, y: np.ndarray) -> np.ndarray:
            forcing = 18.0 * math.exp(-400.0 * (t - 0.15) ** 2) * spatial_env
            return y * (1.0 - y) * (y - 0.25) + forcing * (1.2 - y)

        def dnj(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
            forcing = 18.0 * math.exp(-400.0 * (t - 0.15) ** 2) * spatial_env
            diag = -3.0 * y * y + 2.5 * y - 0.25 - forcing
            return scipy.sparse.diags(diag, offsets=0, shape=(n, n), format="csc")

        return nl, dnj

    raise ValueError(f"Unknown case_id: {cid}")


def make_jax_nonlinear(cf: CaseFixture) -> Callable[[Any, jax.Array, Any], jax.Array]:
    cid = cf.case_id
    ext = cf.extra_f64

    if cid == "IMEX-1":
        ncell = 4096
        def f_exp(t, y, args):
            u = y[:ncell]
            v = y[ncell:]
            uv2 = u * v * v
            return jnp.concatenate([-uv2 + 0.04, uv2])
        return f_exp

    if cid == "IMEX-2":
        ncell = 4096
        def f_exp(t, y, args):
            u = y[:ncell]
            v = y[ncell:]
            u2v = u * u * v
            return jnp.concatenate([1.0 + u2v, 2.5 * u - u2v])
        return f_exp

    if cid == "IMEX-3":
        def f_exp(t, y, args):
            return 5.0 * (y - y * y * y)
        return f_exp

    if cid == "IMEX-4":
        nt, np_ = 48, 96
        adv_coeff = 0.5 / (2.0 * (2.0 * math.pi / 96.0))
        q = jnp.asarray(ext[:4608], dtype=jnp.float64)
        def f_exp(t, y, args):
            y2d = y.reshape((nt, np_))
            adv = -adv_coeff * (jnp.roll(y2d, -1, axis=1) - jnp.roll(y2d, 1, axis=1)).ravel()
            return adv + q * y * (1.0 - y)
        return f_exp

    if cid == "IMEX-5":
        dx = 1.0 / 512.0
        burg_scale = 0.5 / (2.0 * dx)
        def f_exp(t, y, args):
            yn = jnp.roll(y, -1)
            yp = jnp.roll(y, 1)
            return -burg_scale * (yn * yn - yp * yp) + y * (1.0 - y)
        return f_exp

    if cid == "IMEX-6":
        q = jnp.asarray(ext[:256], dtype=jnp.float64)
        diag = jnp.asarray(ext[256:512], dtype=jnp.float64)
        s_off = jnp.asarray(ext[512:767], dtype=jnp.float64)
        k_arr = jnp.arange(256, dtype=jnp.float64)
        def f_exp(t, y, args):
            phase = 2.0 * t + 0.1 * k_arr
            ys = 1.0 + 0.2 * jnp.sin(phase)
            dys = 0.4 * jnp.cos(phase)
            l_ys = diag * ys
            l_ys = l_ys.at[1:].add(s_off * ys[:-1])
            l_ys = l_ys.at[:-1].add(s_off * ys[1:])
            return dys - l_ys - q * (y * y * y - ys * ys * ys)
        return f_exp

    if cid == "ADV-1":
        ncell = 256
        def f_exp(t, y, args):
            u = y[:ncell]
            v = y[ncell:]
            u2v = u * u * v
            return jnp.concatenate([60.0 * (1.0 + u2v - 4.4 * u), 60.0 * (3.4 * u - u2v)])
        return f_exp

    if cid == "ADV-2":
        nx, ny = 48, 48
        dx = dy = 1.0 / 48.0
        cx = 2.5 / (2.0 * dx)
        cy = -1.75 / (2.0 * dy)
        def f_exp(t, y, args):
            u2d = y.reshape((ny, nx))
            adv_x = -cx * (jnp.roll(u2d, -1, axis=1) - jnp.roll(u2d, 1, axis=1))
            adv_y = -cy * (jnp.roll(u2d, -1, axis=0) - jnp.roll(u2d, 1, axis=0))
            return (adv_x + adv_y).ravel() + y * (1.0 - y)
        return f_exp

    if cid == "ADV-3":
        def f_exp(t, y, args):
            return 0.5 * jnp.sin(y)
        return f_exp

    if cid == "ADV-4":
        x = jnp.arange(512, dtype=jnp.float64) / 512.0
        spatial_env = jnp.exp(-80.0 * (x - 0.5) ** 2)
        def f_exp(t, y, args):
            forcing = 18.0 * jnp.exp(-400.0 * (t - 0.15) ** 2) * spatial_env
            return y * (1.0 - y) * (y - 0.25) + forcing * (1.2 - y)
        return f_exp

    raise ValueError(f"Unknown case_id: {cid}")


# ---------------------------------------------------------------------------
# Diffrax 2D RFFT Diagonal Solver Infrastructure
# ---------------------------------------------------------------------------

class LinearDiagRootFinder(optx.AbstractRootFinder):
    """Exact 1-step diagonal solver for linear diagonal implicit stage operators."""
    rtol: float = 1e-6
    atol: float = 1e-6
    norm: Any = optx.max_norm

    def init(self, fn, y, args, options, f_struct, aux_struct, tags):
        return jnp.array(0, dtype=jnp.int32)

    def step(self, fn, y, args, options, state, tags):
        f0, aux = fn(jnp.zeros_like(y), args)
        f1, _ = fn(jnp.ones_like(y), args)
        diag = f1 - f0
        y_next = -f0 / diag
        return y_next, state + 1, aux

    def terminate(self, fn, y, args, options, state, tags):
        return state >= 1, optx.RESULTS.successful

    def postprocess(self, fn, y, aux, args, options, state, tags, result):
        return y, aux, {}


def build_diffrax_rfft_problem(cf: CaseFixture):
    nx, ny, nspec = SEPARABLE_2D_META[cf.case_id]
    ncell = nx * ny
    lams = []
    y0_hats = []
    ly0_fft_parts = []
    for s in range(nspec):
        p_off = s * ncell
        col0 = cf.L_csc[p_off:p_off + ncell, p_off].toarray().reshape((ny, nx))
        lam_c = np.fft.rfft2(col0)
        max_im = float(np.max(np.abs(np.imag(lam_c))))
        max_re = float(np.max(np.abs(np.real(lam_c))))
        if max_im > 1e-11 * (1.0 + max_re):
            raise ValueError(f"{cf.case_id}: FFT eigenvalue has non-negligible imaginary part {max_im}")
        lam_r = np.real(lam_c)
        lams.append(lam_r)
        y0_2d = cf.y0[p_off:p_off + ncell].reshape((ny, nx))
        y0_hat = np.fft.rfft2(y0_2d)
        y0_hats.append(y0_hat)
        ly0_fft_parts.append(np.fft.irfft2(lam_r * y0_hat, s=(ny, nx)).ravel())

    ly0_fft = np.concatenate(ly0_fft_parts)
    fft_rel = float(np.max(np.abs(ly0_fft - cf.l_y0)) / (1.0 + np.max(np.abs(cf.l_y0))))
    if fft_rel > 1e-11:
        raise ValueError(f"{cf.case_id}: FFT L*y0 parity failed: {fft_rel}")

    lam_arr = jnp.asarray(np.stack(lams, axis=0), dtype=jnp.float64)  # (nspec, ny, nx//2+1)
    y0_hat_stack = np.stack(y0_hats, axis=0)
    y0_ri = jnp.asarray(np.stack([np.real(y0_hat_stack), np.imag(y0_hat_stack)], axis=0), dtype=jnp.float64)  # (2, nspec, ny, nx//2+1)

    phys_f_exp = make_jax_nonlinear(cf)

    def f_exp_hat(t, y_ri, args):
        y_hat = y_ri[0] + 1j * y_ri[1]  # (nspec, ny, nx//2+1)
        u_phys = jnp.fft.irfft2(y_hat, s=(ny, nx)).reshape((cf.n,))
        du_phys = phys_f_exp(t, u_phys, args).reshape((nspec, ny, nx))
        du_hat = jnp.fft.rfft2(du_phys)
        return jnp.stack([jnp.real(du_hat), jnp.imag(du_hat)], axis=0)

    def f_imp_hat(t, y_ri, args):
        return lam_arr[None, :, :, :] * y_ri

    def to_physical(ys_ri: np.ndarray) -> np.ndarray:
        # ys_ri shape: (nt, 2, nspec, ny, nx//2+1)
        y_hat = ys_ri[:, 0] + 1j * ys_ri[:, 1]
        phys = np.fft.irfft2(y_hat, s=(ny, nx))  # (nt, nspec, ny, nx)
        return phys.reshape((ys_ri.shape[0], cf.n))

    term = diffrax.MultiTerm(diffrax.ODETerm(f_exp_hat), diffrax.ODETerm(f_imp_hat))
    return term, y0_ri, to_physical, fft_rel


# ---------------------------------------------------------------------------
# Error & Telemetry Helpers
# ---------------------------------------------------------------------------

def traj_errors(Y: np.ndarray, ref_y: np.ndarray) -> Tuple[float, float]:
    if Y.shape != ref_y.shape or not np.all(np.isfinite(Y)):
        return float("inf"), float("inf")
    diff = Y - ref_y
    diff_norms = np.linalg.norm(diff, axis=1)
    ref_norms = np.maximum(np.linalg.norm(ref_y, axis=1), 1.0)
    rels = diff_norms / ref_norms
    return float(np.max(rels)), float(rels[-1])


def sanitize_float(x: float) -> Optional[float]:
    return float(x) if math.isfinite(x) else None


def verify_case_parity(cf: CaseFixture) -> Dict[str, Any]:
    ly_calc = cf.L_csc @ cf.y0
    l_rel = float(np.max(np.abs(ly_calc - cf.l_y0)) / (1.0 + np.max(np.abs(cf.l_y0))))
    assert l_rel <= 1e-11, f"{cf.case_id} L_csc*y0 parity FAILED: {l_rel}"

    nl_np, dnj_np = make_numpy_nonlinear_and_jac(cf)
    ny_np = nl_np(0.0, cf.y0)
    n_rel_np = float(np.max(np.abs(ny_np - cf.n_y0)) / (1.0 + np.max(np.abs(cf.n_y0))))
    assert n_rel_np <= 1e-12, f"{cf.case_id} NumPy N(0,y0) parity FAILED: {n_rel_np}"

    nl_jax = make_jax_nonlinear(cf)
    ny_jax = np.asarray(nl_jax(0.0, jnp.asarray(cf.y0, dtype=jnp.float64), None))
    n_rel_jax = float(np.max(np.abs(ny_jax - cf.n_y0)) / (1.0 + np.max(np.abs(cf.n_y0))))
    assert n_rel_jax <= 1e-12, f"{cf.case_id} JAX N(0,y0) parity FAILED: {n_rel_jax}"

    # Verify analytical dN/dy Jacobian against central finite difference along a unit probe
    eps = 1e-7
    rng_dir = np.sin(np.arange(1, cf.n + 1, dtype=np.float64) * 0.37)
    rng_dir /= np.linalg.norm(rng_dir)
    jvp_ana = dnj_np(0.0, cf.y0) @ rng_dir
    jvp_fd = (nl_np(0.0, cf.y0 + eps * rng_dir) - nl_np(0.0, cf.y0 - eps * rng_dir)) / (2.0 * eps)
    jac_rel = float(np.max(np.abs(jvp_ana - jvp_fd)) / (1.0 + np.max(np.abs(jvp_fd))))
    assert jac_rel <= 1e-6, f"{cf.case_id} analytical dN/dy JVP check FAILED: {jac_rel}"

    fft_rel = None
    if cf.case_id in SEPARABLE_2D_META:
        _, _, _, fft_rel = build_diffrax_rfft_problem(cf)

    return {
        "case_id": cf.case_id,
        "n": cf.n,
        "l_y0_rel_inf_err": l_rel,
        "n_y0_numpy_rel_inf_err": n_rel_np,
        "n_y0_jax_rel_inf_err": n_rel_jax,
        "dn_dy_fd_rel_inf_err": jac_rel,
        "l_fft_y0_rel_inf_err": fft_rel,
        "status": "PASS",
    }


def diffrax_result_status(sol) -> str:
    if sol.result == diffrax.RESULTS.successful:
        return "SUCCESS"
    if sol.result == diffrax.RESULTS.max_steps_reached:
        return "MAX_STEPS"
    return "DIVERGED"


def diffrax_stats_dict(sol) -> Dict[str, int]:
    return {
        "num_steps": int(sol.stats["num_steps"]),
        "num_accepted_steps": int(sol.stats["num_accepted_steps"]),
        "num_rejected_steps": int(sol.stats["num_rejected_steps"]),
    }


def measure_tracemalloc_pos_ctrl() -> int:
    tracemalloc.start()
    _arr = [float(i) for i in range(1024)]
    _, peak = tracemalloc.get_traced_memory()
    tracemalloc.stop()
    del _arr
    return int(peak)


def run_diffrax_arm(
    cf: CaseFixture,
    arm_id: str,
    mode: str,
    solver,
    term,
    y0_arg: jax.Array,
    to_physical: Optional[Callable[[np.ndarray], np.ndarray]],
    warmups: int,
    blocks: int,
    frontier_rows: List[Dict[str, Any]],
    arm_runs: List[Dict[str, Any]],
    wall_cap_sec: float = 3.0,
) -> None:
    ts_jax = jnp.asarray(cf.t_eval, dtype=jnp.float64)
    # XLA cannot check Python wall-clock time mid-loop; bound dense O(n^3) VeryChord
    # steps generously above what fits in wall_cap_sec (~190 steps/3s at n=512, ~1500/3s at n=256)
    # so exceeding wall_cap_sec terminates in ~10-16s instead of ~13m.
    if mode == "diffrax_verychord" and cf.n >= 512:
        eff_max_steps = 1000
    elif mode == "diffrax_verychord" and cf.n >= 256:
        eff_max_steps = 4000
    else:
        eff_max_steps = MAX_STEPS

    @jax.jit
    def solve_fn(y0_in, rtol_in, atol_in):
        return diffrax.diffeqsolve(
            term,
            solver,
            t0=0.0,
            t1=cf.tf,
            dt0=1e-4,
            y0=y0_in,
            stepsize_controller=diffrax.PIDController(rtol=rtol_in, atol=atol_in),
            saveat=diffrax.SaveAt(ts=ts_jax),
            max_steps=eff_max_steps,
            throw=False,
        )

    r0 = jnp.asarray(ADAPTIVE_RTOLS[0], dtype=jnp.float64)
    a0 = jnp.asarray(0.01 * ADAPTIVE_RTOLS[0], dtype=jnp.float64)

    tc0 = time.perf_counter()
    compiled = solve_fn.lower(y0_arg, r0, a0).compile()
    xla_compile_sec = time.perf_counter() - tc0

    case_targets = [1e-4, 1e-6, 1e-8, 1e-9] if cf.case_id == "ADV-3" else TARGETS
    min_target = min(case_targets)

    calib = []
    stop_reason = None
    for rtol in ADAPTIVE_RTOLS:
        atol = 0.01 * rtol
        rj = jnp.asarray(rtol, dtype=jnp.float64)
        aj = jnp.asarray(atol, dtype=jnp.float64)
        t0 = time.perf_counter()
        sol = compiled(y0_arg, rj, aj)
        sol.ys.block_until_ready()
        elapsed = time.perf_counter() - t0

        status = diffrax_result_status(sol)
        stats = diffrax_stats_dict(sol)
        if status == "SUCCESS":
            ys_np = np.asarray(sol.ys)
            Y = ys_np if to_physical is None else to_physical(ys_np)
            dense_err, ep_err = traj_errors(Y, cf.ref_y)
            if not math.isfinite(dense_err) or not math.isfinite(ep_err):
                status = "DIVERGED"
        else:
            dense_err, ep_err = float("inf"), float("inf")

        calib.append({
            "rtol": rtol,
            "atol": atol,
            "status": status,
            "elapsed_sec": elapsed,
            "err_dense_l2": sanitize_float(dense_err),
            "err_endpoint_l2": sanitize_float(ep_err),
            "stats": stats,
        })
        if elapsed > wall_cap_sec:
            if status != "SUCCESS":
                status = "WALL_CAP"
                calib[-1]["status"] = "WALL_CAP"
            stop_reason = "WALL_CAP"
            break
        if status in ("MAX_STEPS", "WALL_CAP", "OOM_OR_ERROR"):
            stop_reason = status
            break
        if status != "SUCCESS":
            stop_reason = status
            continue
        stop_reason = None
        if dense_err <= min_target and ep_err <= min_target:
            break

    arm_runs.append({
        "case_id": cf.case_id,
        "arm_id": arm_id,
        "mode": mode,
        "xla_compile_sec": xla_compile_sec,
        "stop_reason": stop_reason,
        "calibration": calib,
    })

    timed_cache: Dict[float, Dict[str, Any]] = {}
    for metric_key in ("err_dense_l2", "err_endpoint_l2"):
        for target in case_targets:
            cands = [c for c in calib if c["status"] == "SUCCESS" and c[metric_key] is not None and c[metric_key] <= target]
            if not cands:
                if stop_reason in ("MAX_STEPS", "DIVERGED", "WALL_CAP", "OOM_OR_ERROR"):
                    fail_status = stop_reason
                elif calib and all(c["status"] == "DIVERGED" for c in calib):
                    fail_status = "DIVERGED"
                else:
                    fail_status = "UNMATCHED"
                frontier_rows.append({
                    "case_id": cf.case_id,
                    "n": cf.n,
                    "arm_id": arm_id,
                    "ecosystem": "python_diffrax",
                    "mode": mode,
                    "metric": metric_key,
                    "target": target,
                    "status": fail_status,
                    "stop_reason": stop_reason,
                    "xla_compile_sec": xla_compile_sec,
                    "timing_authority": "diagnostic_only",
                })
                continue

            winner = max(cands, key=lambda c: c["rtol"])
            w_rtol = winner["rtol"]
            if w_rtol not in timed_cache:
                eff_w = 1 if winner["elapsed_sec"] >= 0.3 else warmups
                eff_b = 3 if winner["elapsed_sec"] >= 0.3 else blocks
                rj = jnp.asarray(w_rtol, dtype=jnp.float64)
                aj = jnp.asarray(winner["atol"], dtype=jnp.float64)
                for _ in range(eff_w):
                    sw = compiled(y0_arg, rj, aj)
                    sw.ys.block_until_ready()

                tracemalloc.start()
                snap1 = tracemalloc.take_snapshot()
                st = compiled(y0_arg, rj, aj)
                st.ys.block_until_ready()
                snap2 = tracemalloc.take_snapshot()
                cur_b, peak_b = tracemalloc.get_traced_memory()
                tracemalloc.stop()
                alloc_cnt = sum(s.count for s in snap2.compare_to(snap1, "lineno") if s.count > 0)
                pos_ctrl_b = measure_tracemalloc_pos_ctrl()

                warm_times = []
                for _ in range(eff_b):
                    tb0 = time.perf_counter()
                    sb = compiled(y0_arg, rj, aj)
                    sb.ys.block_until_ready()
                    warm_times.append(time.perf_counter() - tb0)

                timed_cache[w_rtol] = {
                    "median_warm_solve_sec": float(statistics.median(warm_times)),
                    "warm_times_sec": warm_times,
                    "tracemalloc_current_bytes": int(cur_b),
                    "tracemalloc_peak_bytes": int(peak_b),
                    "tracemalloc_alloc_count": int(alloc_cnt),
                    "pos_ctrl_peak_bytes": int(pos_ctrl_b),
                }

            tinfo = timed_cache[w_rtol]
            frontier_rows.append({
                "case_id": cf.case_id,
                "n": cf.n,
                "arm_id": arm_id,
                "ecosystem": "python_diffrax",
                "mode": mode,
                "metric": metric_key,
                "target": target,
                "status": "MATCHED",
                "rtol": winner["rtol"],
                "atol": winner["atol"],
                "err_dense_l2": winner["err_dense_l2"],
                "err_endpoint_l2": winner["err_endpoint_l2"],
                "xla_compile_sec": xla_compile_sec,
                "median_warm_solve_sec": tinfo["median_warm_solve_sec"],
                "warm_times_sec": tinfo["warm_times_sec"],
                "tracemalloc_current_bytes": tinfo["tracemalloc_current_bytes"],
                "tracemalloc_peak_bytes": tinfo["tracemalloc_peak_bytes"],
                "tracemalloc_alloc_count": tinfo["tracemalloc_alloc_count"],
                "pos_ctrl_peak_bytes": tinfo["pos_ctrl_peak_bytes"],
                "stats": winner["stats"],
                "timing_authority": "diagnostic_only",
            })


def run_imex3_dense_scaling_probe(fixtures_dir: Path, probe_timeout_sec: float) -> Dict[str, Any]:
    cmd = [
        sys.executable,
        str(Path(__file__).resolve()),
        "--fixtures",
        str(fixtures_dir),
        "--internal-probe-imex3-dense",
    ]
    t0 = time.perf_counter()
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=probe_timeout_sec)
        elapsed = time.perf_counter() - t0
        if proc.returncode != 0:
            return {
                "case_id": "IMEX-3",
                "n": 4096,
                "arm_id": "diffrax-kencarp4-dense-probe",
                "status": "OOM_OR_ERROR",
                "elapsed_sec": elapsed,
                "returncode": proc.returncode,
                "stderr_tail": proc.stderr[-800:],
            }
        data = json.loads(proc.stdout.strip().splitlines()[-1])
        data["elapsed_sec"] = elapsed
        return data
    except subprocess.TimeoutExpired:
        elapsed = time.perf_counter() - t0
        return {
            "case_id": "IMEX-3",
            "n": 4096,
            "arm_id": "diffrax-kencarp4-dense-probe",
            "status": "WALL_CAP",
            "elapsed_sec": elapsed,
            "timeout_sec": probe_timeout_sec,
            "note": "Dense Jacobian XLA compilation/solve exceeded subprocess wall cap",
        }


def _execute_internal_imex3_dense_probe(fixtures_dir: Path) -> None:
    fixtures = {cf.case_id: cf for cf in load_fixtures(fixtures_dir)}
    cf = fixtures["IMEX-3"]
    L_bcoo = BCOO.from_scipy_sparse(cf.L_csc.tocoo())
    f_exp = make_jax_nonlinear(cf)
    term = diffrax.MultiTerm(
        diffrax.ODETerm(f_exp),
        diffrax.ODETerm(lambda t, y, args: L_bcoo @ y),
    )
    y0_j = jnp.asarray(cf.y0, dtype=jnp.float64)
    ts_j = jnp.asarray(cf.t_eval, dtype=jnp.float64)
    solver = diffrax.KenCarp4()

    @jax.jit
    def solve_fn(y0_in):
        return diffrax.diffeqsolve(
            term, solver, t0=0.0, t1=cf.tf, dt0=1e-4, y0=y0_in,
            stepsize_controller=diffrax.PIDController(rtol=1e-4, atol=1e-6),
            saveat=diffrax.SaveAt(ts=ts_j),
            max_steps=MAX_STEPS, throw=False,
        )

    tc0 = time.perf_counter()
    compiled = solve_fn.lower(y0_j).compile()
    xla_sec = time.perf_counter() - tc0
    ts0 = time.perf_counter()
    sol = compiled(y0_j)
    sol.ys.block_until_ready()
    solve_sec = time.perf_counter() - ts0
    dense_err, ep_err = traj_errors(np.asarray(sol.ys), cf.ref_y)
    print(json.dumps({
        "case_id": "IMEX-3",
        "n": cf.n,
        "arm_id": "diffrax-kencarp4-dense-probe",
        "status": diffrax_result_status(sol),
        "xla_compile_sec": xla_sec,
        "first_solve_sec": solve_sec,
        "err_dense_l2": sanitize_float(dense_err),
        "err_endpoint_l2": sanitize_float(ep_err),
        "stats": diffrax_stats_dict(sol),
    }))


def run_scipy_arm(
    cf: CaseFixture,
    method: str,
    arm_id: str,
    wall_cap_sec: float,
    warmups: int,
    blocks: int,
    frontier_rows: List[Dict[str, Any]],
    arm_runs: List[Dict[str, Any]],
) -> None:
    nl_np, dnj_np = make_numpy_nonlinear_and_jac(cf)
    t_start_ref = [0.0]
    cap_enabled = [False]

    def rhs(t: float, y: np.ndarray) -> np.ndarray:
        if cap_enabled[0] and (time.perf_counter() - t_start_ref[0]) > wall_cap_sec:
            raise WallCapError()
        return cf.L_csc @ y + nl_np(t, y)

    def jac(t: float, y: np.ndarray) -> scipy.sparse.csc_matrix:
        if cap_enabled[0] and (time.perf_counter() - t_start_ref[0]) > wall_cap_sec:
            raise WallCapError()
        return cf.L_csc + dnj_np(t, y)

    calib = []
    stop_reason = None
    for rtol in ADAPTIVE_RTOLS:
        atol = 0.01 * rtol
        t_start_ref[0] = time.perf_counter()
        cap_enabled[0] = True
        try:
            sol = scipy.integrate.solve_ivp(
                rhs, (0.0, cf.tf), cf.y0, method=method, t_eval=cf.t_eval,
                rtol=rtol, atol=atol, jac=jac,
            )
            elapsed = time.perf_counter() - t_start_ref[0]
            cap_enabled[0] = False
            if not sol.success or sol.y.shape != (cf.n, len(cf.t_eval)):
                status = "DIVERGED"
                dense_err, ep_err = float("inf"), float("inf")
            else:
                Y = sol.y.T  # (nt, n)
                dense_err, ep_err = traj_errors(Y, cf.ref_y)
                status = "SUCCESS" if (math.isfinite(dense_err) and math.isfinite(ep_err)) else "DIVERGED"
            stats = {
                "nfev": int(sol.nfev),
                "njev": int(sol.njev),
                "nlu": int(sol.nlu),
                "n_saved": int(len(sol.t)),
            }
        except WallCapError:
            cap_enabled[0] = False
            elapsed = time.perf_counter() - t_start_ref[0]
            status = "WALL_CAP"
            dense_err, ep_err = float("inf"), float("inf")
            stats = None
        except Exception:
            cap_enabled[0] = False
            elapsed = time.perf_counter() - t_start_ref[0]
            status = "DIVERGED"
            dense_err, ep_err = float("inf"), float("inf")
            stats = None

        calib.append({
            "rtol": rtol,
            "atol": atol,
            "status": status,
            "elapsed_sec": elapsed,
            "err_dense_l2": sanitize_float(dense_err),
            "err_endpoint_l2": sanitize_float(ep_err),
            "stats": stats,
        })
        if status == "WALL_CAP":
            stop_reason = status
            break
        if status != "SUCCESS":
            stop_reason = status
            continue
        stop_reason = None
        if dense_err <= (1e-9 if cf.case_id == "ADV-3" else 1e-8) and ep_err <= (1e-9 if cf.case_id == "ADV-3" else 1e-8):
            break

    arm_runs.append({
        "case_id": cf.case_id,
        "arm_id": arm_id,
        "mode": "scipy_sparse",
        "stop_reason": stop_reason,
        "calibration": calib,
    })

    case_targets = [1e-4, 1e-6, 1e-8, 1e-9] if cf.case_id == "ADV-3" else TARGETS
    timed_cache: Dict[float, Dict[str, Any]] = {}
    for metric_key in ("err_dense_l2", "err_endpoint_l2"):
        for target in case_targets:
            cands = [c for c in calib if c["status"] == "SUCCESS" and c[metric_key] is not None and c[metric_key] <= target]
            if not cands:
                if stop_reason in ("WALL_CAP", "DIVERGED"):
                    fail_status = stop_reason
                elif calib and all(c["status"] == "DIVERGED" for c in calib):
                    fail_status = "DIVERGED"
                else:
                    fail_status = "UNMATCHED"
                frontier_rows.append({
                    "case_id": cf.case_id,
                    "n": cf.n,
                    "arm_id": arm_id,
                    "ecosystem": "python_scipy",
                    "mode": "scipy_sparse",
                    "metric": metric_key,
                    "target": target,
                    "status": fail_status,
                    "stop_reason": stop_reason,
                    "timing_authority": "diagnostic_only",
                })
                continue

            winner = max(cands, key=lambda c: c["rtol"])
            w_rtol = winner["rtol"]
            if w_rtol not in timed_cache:
                eff_w = 1 if winner["elapsed_sec"] >= 0.3 else warmups
                eff_b = 3 if winner["elapsed_sec"] >= 0.3 else blocks
                cap_enabled[0] = False
                for _ in range(eff_w):
                    scipy.integrate.solve_ivp(
                        rhs, (0.0, cf.tf), cf.y0, method=method, t_eval=cf.t_eval,
                        rtol=w_rtol, atol=winner["atol"], jac=jac,
                    )
                tracemalloc.start()
                snap1 = tracemalloc.take_snapshot()
                scipy.integrate.solve_ivp(
                    rhs, (0.0, cf.tf), cf.y0, method=method, t_eval=cf.t_eval,
                    rtol=w_rtol, atol=winner["atol"], jac=jac,
                )
                snap2 = tracemalloc.take_snapshot()
                cur_b, peak_b = tracemalloc.get_traced_memory()
                tracemalloc.stop()
                alloc_cnt = sum(s.count for s in snap2.compare_to(snap1, "lineno") if s.count > 0)
                pos_ctrl_b = measure_tracemalloc_pos_ctrl()

                warm_times = []
                for _ in range(eff_b):
                    tb0 = time.perf_counter()
                    scipy.integrate.solve_ivp(
                        rhs, (0.0, cf.tf), cf.y0, method=method, t_eval=cf.t_eval,
                        rtol=w_rtol, atol=winner["atol"], jac=jac,
                    )
                    warm_times.append(time.perf_counter() - tb0)

                timed_cache[w_rtol] = {
                    "median_warm_solve_sec": float(statistics.median(warm_times)),
                    "warm_times_sec": warm_times,
                    "tracemalloc_current_bytes": int(cur_b),
                    "tracemalloc_peak_bytes": int(peak_b),
                    "tracemalloc_alloc_count": int(alloc_cnt),
                    "pos_ctrl_peak_bytes": int(pos_ctrl_b),
                }

            tinfo = timed_cache[w_rtol]
            frontier_rows.append({
                "case_id": cf.case_id,
                "n": cf.n,
                "arm_id": arm_id,
                "ecosystem": "python_scipy",
                "mode": "scipy_sparse",
                "metric": metric_key,
                "target": target,
                "status": "MATCHED",
                "rtol": winner["rtol"],
                "atol": winner["atol"],
                "err_dense_l2": winner["err_dense_l2"],
                "err_endpoint_l2": winner["err_endpoint_l2"],
                "median_warm_solve_sec": tinfo["median_warm_solve_sec"],
                "warm_times_sec": tinfo["warm_times_sec"],
                "tracemalloc_current_bytes": tinfo["tracemalloc_current_bytes"],
                "tracemalloc_peak_bytes": tinfo["tracemalloc_peak_bytes"],
                "tracemalloc_alloc_count": tinfo["tracemalloc_alloc_count"],
                "pos_ctrl_peak_bytes": tinfo["pos_ctrl_peak_bytes"],
                "stats": winner["stats"],
                "timing_authority": "diagnostic_only",
            })


def main() -> None:
    parser = argparse.ArgumentParser(description="Python Diffrax + SciPy IMEX Adversarial Benchmark")
    parser.add_argument("--fixtures", type=Path, default=Path("/tmp/imex_adversarial_ext/fixtures"))
    parser.add_argument("--out", type=Path, default=Path("/tmp/imex_adversarial_ext/python_results.json"))
    parser.add_argument("--self-verify", action="store_true")
    parser.add_argument("--cases", type=str, default=None)
    parser.add_argument("--warmups", type=int, default=2)
    parser.add_argument("--blocks", type=int, default=7)
    parser.add_argument("--wall-cap", type=float, default=3.0)
    parser.add_argument("--probe-timeout", type=float, default=8.0)
    parser.add_argument("--only-diffrax-fft", action="store_true")
    parser.add_argument("--internal-probe-imex3-dense", action="store_true")
    args = parser.parse_args()

    if args.internal_probe_imex3_dense:
        _execute_internal_imex3_dense_probe(args.fixtures)
        return

    fixtures = load_fixtures(args.fixtures)
    if args.cases:
        keep = set(args.cases.split(","))
        fixtures = [cf for cf in fixtures if cf.case_id in keep]

    print(f"[python_diffrax] Verifying parity on {len(fixtures)} cases...")
    parity_rows = [verify_case_parity(cf) for cf in fixtures]
    for p in parity_rows:
        print(f"  PASS {p['case_id']} (n={p['n']}): L={p['l_y0_rel_inf_err']:.2e}, N_np={p['n_y0_numpy_rel_inf_err']:.2e}, N_jax={p['n_y0_jax_rel_inf_err']:.2e}, FFT={p['l_fft_y0_rel_inf_err']}")

    if args.self_verify:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps({
            "schema": "imex-adversarial-python-self-verify-v1",
            "jax_x64": bool(jax.config.jax_enable_x64),
            "parity": parity_rows,
        }, indent=2), encoding="utf-8")
        return

    frontier_rows: List[Dict[str, Any]] = []
    arm_runs: List[Dict[str, Any]] = []
    scaling_probes: List[Dict[str, Any]] = []

    diffrax_solvers = [
        ("kencarp3", diffrax.KenCarp3()),
        ("kencarp4", diffrax.KenCarp4()),
        ("kencarp5", diffrax.KenCarp5()),
        ("sil3", diffrax.Sil3()),
    ]
    diffrax_fft_solvers = [
        ("kencarp3-fft", diffrax.KenCarp3(root_finder=LinearDiagRootFinder())),
        ("kencarp4-fft", diffrax.KenCarp4(root_finder=LinearDiagRootFinder())),
        ("kencarp5-fft", diffrax.KenCarp5(root_finder=LinearDiagRootFinder())),
        ("sil3-fft", diffrax.Sil3(root_finder=LinearDiagRootFinder())),
    ]

    for cf in fixtures:
        print(f"\n[python_diffrax] Benchmarking {cf.case_id} (n={cf.n}, tf={cf.tf})...")

        # 1. Diffrax standard sparse BCOO + dense-Jacobian VeryChord on <=512-DOF cases
        if not args.only_diffrax_fft and cf.case_id in DIFFRAX_STANDARD_CASES:
            L_bcoo = BCOO.from_scipy_sparse(cf.L_csc.tocoo())
            f_exp = make_jax_nonlinear(cf)
            term = diffrax.MultiTerm(
                diffrax.ODETerm(f_exp),
                diffrax.ODETerm(lambda t, y, args, _L=L_bcoo: _L @ y),
            )
            y0_j = jnp.asarray(cf.y0, dtype=jnp.float64)
            for sname, solver in diffrax_solvers:
                arm_id = f"diffrax-{sname}"
                print(f"  -> {arm_id}...")
                run_diffrax_arm(
                    cf, arm_id, "diffrax_verychord", solver, term, y0_j, None,
                    args.warmups, args.blocks, frontier_rows, arm_runs,
                    wall_cap_sec=args.wall_cap,
                )

        # 2. Diffrax 2D RFFT diagonalized mode on separable periodic cases
        if cf.case_id in SEPARABLE_2D_META:
            term_fft, y0_ri, to_phys, _ = build_diffrax_rfft_problem(cf)
            for sname, solver in diffrax_fft_solvers:
                arm_id = f"diffrax-{sname}"
                print(f"  -> {arm_id}...")
                run_diffrax_arm(
                    cf, arm_id, "diffrax_rfft_diag", solver, term_fft, y0_ri, to_phys,
                    args.warmups, args.blocks, frontier_rows, arm_runs,
                    wall_cap_sec=args.wall_cap,
                )

        # 3. Single IMEX-3 (n=4096) dense-Jacobian XLA scaling probe
        if not args.only_diffrax_fft and cf.case_id == "IMEX-3":
            print(f"  -> diffrax-kencarp4-dense-probe (n=4096, {args.probe_timeout:.0f}s subprocess cap)...")
            probe = run_imex3_dense_scaling_probe(args.fixtures, args.probe_timeout)
            scaling_probes.append(probe)
            print(f"     probe status={probe['status']} elapsed={probe['elapsed_sec']:.2f}s")

        # 4. SciPy sparse stiff comparators (Radau / BDF with exact CSC Jacobian)
        if not args.only_diffrax_fft:
            for method, arm_id in [("Radau", "scipy-radau-sparse"), ("BDF", "scipy-bdf-sparse")]:
                print(f"  -> {arm_id}...")
                run_scipy_arm(
                    cf, method, arm_id, args.wall_cap, args.warmups, args.blocks,
                    frontier_rows, arm_runs,
                )

    out_obj = {
        "schema": "imex-adversarial-python-v1",
        "timing_authority": "diagnostic_only",
        "python_version": sys.version,
        "packages": {
            "jax": jax.__version__,
            "diffrax": diffrax.__version__,
            "equinox": eqx.__version__,
            "optimistix": optx.__version__,
            "scipy": scipy.__version__,
            "numpy": np.__version__,
        },
        "jax_x64": bool(jax.config.jax_enable_x64),
        "warmups": args.warmups,
        "blocks": args.blocks,
        "wall_cap_sec": args.wall_cap,
        "max_steps": MAX_STEPS,
        "parity": parity_rows,
        "scaling_probes": scaling_probes,
        "frontier_rows": frontier_rows,
        "arm_runs": arm_runs,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(out_obj, indent=2), encoding="utf-8")
    print(f"\n[python_diffrax] Wrote {args.out} ({len(frontier_rows)} frontier rows)")


if __name__ == "__main__":
    main()
