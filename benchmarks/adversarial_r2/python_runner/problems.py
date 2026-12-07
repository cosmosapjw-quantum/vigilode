"""Canonical mathematical problem definitions (NumPy + analytic Jacobians + JAX)
for VIGILODE-ADV-BENCH-20261206.

Matches spec/EQUATIONS.md, spec/MOL_EXPORT_FORMAT.md, and spec_fixtures.json
with <= 1e-12 parity.
"""

from __future__ import annotations

import json
import lzma
import math
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable

import numpy as np
import scipy.sparse as sp

_JAX_INITIALIZED = False


def ensure_jax():
    """Import JAX with x64 strictly enabled before any array creation."""
    global _JAX_INITIALIZED
    import jax

    if not _JAX_INITIALIZED:
        jax.config.update("jax_enable_x64", True)
        _JAX_INITIALIZED = True
    import jax.numpy as jnp

    return jax, jnp


def compute_atol(case: dict[str, Any], rtol: float) -> float:
    atol_floor = float(case.get("atol_floor", 1.0e-12))
    atol_factor = float(case.get("atol_factor", 1.0e-2))
    return max(atol_floor, rtol * atol_factor)


def load_fixtures(fixtures_path: str | Path) -> dict[str, dict[str, Any]]:
    p = Path(fixtures_path)
    if p.suffix == ".xz":
        with lzma.open(p, "rt", encoding="utf-8") as fh:
            data = json.load(fh)
    else:
        data = json.loads(p.read_text(encoding="utf-8"))
    cases_list = data["cases"] if isinstance(data, dict) and "cases" in data else data
    return {c["id"]: c for c in cases_list}


def load_mol_case(mol_dir: str | Path, mol_id: str) -> dict[str, Any]:
    """Load an exported Suite D discrete MOL operator per spec/MOL_EXPORT_FORMAT.md."""
    d = Path(mol_dir)
    meta = json.loads((d / f"{mol_id}.json").read_text(encoding="utf-8"))
    n = int(meta["n"])
    nnz = int(meta["nnz"])

    col_ptrs = np.fromfile(d / f"{mol_id}.col_ptrs.i64", dtype="<i8")
    row_idx = np.fromfile(d / f"{mol_id}.row_idx.i64", dtype="<i8")
    values = np.fromfile(d / f"{mol_id}.values.f64", dtype="<f8")
    y0 = np.fromfile(d / f"{mol_id}.y0.f64", dtype="<f8")
    weights = np.fromfile(d / f"{mol_id}.weights.f64", dtype="<f8")

    assert col_ptrs.size == n + 1, f"{mol_id}: col_ptrs size {col_ptrs.size} != {n + 1}"
    assert row_idx.size == nnz and values.size == nnz, f"{mol_id}: nnz mismatch"
    assert y0.size == n, f"{mol_id}: y0 size mismatch"

    L_csc = sp.csc_matrix(
        (values.astype(np.float64, copy=False), row_idx.astype(np.int64, copy=False), col_ptrs.astype(np.int64, copy=False)),
        shape=(n, n),
    )
    L_csc.sort_indices()
    L_csc.sum_duplicates()

    forcing = None
    if meta.get("has_forcing", False):
        forcing = np.fromfile(d / f"{mol_id}.forcing.f64", dtype="<f8").astype(np.float64, copy=False)
    exact = None
    if meta.get("has_exact", False) and (d / f"{mol_id}.exact.f64").exists():
        exact = np.fromfile(d / f"{mol_id}.exact.f64", dtype="<f8").astype(np.float64, copy=False)

    probe_y_path = d / f"{mol_id}.probe_y.f64"
    probe_v_path = d / f"{mol_id}.probe_v.f64"
    probe_y = (
        np.fromfile(probe_y_path, dtype="<f8").astype(np.float64, copy=False)
        if probe_y_path.exists()
        else y0.copy()
    )
    probe_v = (
        np.fromfile(probe_v_path, dtype="<f8").astype(np.float64, copy=False)
        if probe_v_path.exists()
        else np.ones(n, dtype=np.float64) / math.sqrt(max(n, 1))
    )

    return {
        "id": mol_id,
        "suite": "D",
        "kind": "mol_exported",
        "base_case": meta.get("base_case", ""),
        "radius": int(meta.get("radius", 1)),
        "reaction_kind": str(meta["reaction_kind"]),
        "n": n,
        "nnz": nnz,
        "t0": float(meta["t0"]),
        "t1": float(meta["t1"]),
        "t_eval": [float(x) for x in meta["t_eval"]],
        "y0": y0,
        "weights": weights,
        "forcing": forcing,
        "exact": exact,
        "L_csc": L_csc,
        "params": dict(meta.get("params") or {}),
        "atol_factor": float(meta.get("atol_factor", 1.0e-2)),
        "atol_floor": float(meta.get("atol_floor", 1.0e-12)),
        "probe_t": float(meta.get("probe_t", 0.5 * (float(meta["t0"]) + float(meta["t1"])))),
        "probe_y": probe_y,
        "probe_v": probe_v,
        "wall_cap_s": float(meta.get("wall_cap_s", 60.0)),
        "leagues": ["L2_structured"],
    }


def resolve_case(
    case_id: str,
    fixtures: dict[str, dict[str, Any]],
    mol_dir: str | Path | None = None,
) -> dict[str, Any]:
    if case_id in fixtures:
        c = fixtures[case_id]
        if c.get("kind") == "mol_v2_r2_factorial":
            raise ValueError(
                f"Case '{case_id}' is a Suite D factorial family; pass a concrete exported mol_id "
                f"(e.g., D1_r1_8x8x8) together with --mol-dir."
            )
        return c
    if mol_dir is not None and (Path(mol_dir) / f"{case_id}.json").exists():
        return load_mol_case(mol_dir, case_id)
    raise KeyError(f"Unknown case_id '{case_id}' (not in fixtures and not found in mol_dir={mol_dir})")


@dataclass
class ProblemNumPy:
    case_id: str
    suite: str
    kind: str
    n: int
    t0: float
    t1: float
    t_eval: np.ndarray
    y0: np.ndarray
    rhs: Callable[[float, np.ndarray], np.ndarray]
    jac_dense: Callable[[float, np.ndarray], np.ndarray] | None
    jac_sparse: Callable[[float, np.ndarray], sp.csc_matrix] | None
    jac_banded: Callable[[float, np.ndarray], np.ndarray] | None
    lband: int | None
    uband: int | None
    prefer_sparse_jac: bool
    is_dae: bool
    mass_matrix: np.ndarray | None
    stiff_rhs: Callable[[float, np.ndarray], np.ndarray] | None = None
    nonstiff_rhs: Callable[[float, np.ndarray], np.ndarray] | None = None
    events: list[tuple[str, Callable[[float, np.ndarray], float]]] | None = None
    case_meta: dict[str, Any] | None = None


def _csc_pattern_builder(base_csc: sp.csc_matrix, extra_rows: np.ndarray, extra_cols: np.ndarray):
    """Build a canonical CSC pattern containing base_csc plus (extra_rows, extra_cols),
    returning (indptr, indices, base_data, extra_positions)."""
    n = base_csc.shape[0]
    pattern_coo = sp.coo_matrix(
        (
            np.concatenate([np.ones(base_csc.nnz, dtype=np.float64), np.ones(extra_rows.size, dtype=np.float64)]),
            (
                np.concatenate([base_csc.tocoo().row, extra_rows]),
                np.concatenate([base_csc.tocoo().col, extra_cols]),
            ),
        ),
        shape=(n, n),
    )
    pattern = pattern_coo.tocsc()
    pattern.sum_duplicates()
    pattern.sort_indices()
    indptr = pattern.indptr.astype(np.int32, copy=True)
    indices = pattern.indices.astype(np.int32, copy=True)
    nnz = indices.size

    def locate(rows: np.ndarray, cols: np.ndarray) -> np.ndarray:
        pos = np.empty(rows.size, dtype=np.int64)
        for k in range(rows.size):
            c = int(cols[k])
            r = int(rows[k])
            start = int(indptr[c])
            end = int(indptr[c + 1])
            idx = int(np.searchsorted(indices[start:end], r))
            assert start + idx < end and indices[start + idx] == r
            pos[k] = start + idx
        return pos

    base_coo = base_csc.tocoo()
    base_data = np.zeros(nnz, dtype=np.float64)
    if base_coo.nnz > 0:
        bpos = locate(base_coo.row, base_coo.col)
        np.add.at(base_data, bpos, base_coo.data)

    extra_pos = locate(extra_rows, extra_cols)
    return indptr, indices, base_data, extra_pos


def _build_tridiag_csc_updater(
    n: int,
    sub_vals: np.ndarray,
    diag_base: np.ndarray,
    sup_vals: np.ndarray,
):
    """Prebuild canonical CSC arrays for an n x n tridiagonal matrix whose main diagonal
    is diag_base + delta_diag(y)."""
    rows = []
    cols = []
    data = []
    diag_pos = np.empty(n, dtype=np.int64)
    indptr = np.empty(n + 1, dtype=np.int32)
    pos = 0
    for j in range(n):
        indptr[j] = pos
        if j > 0:
            rows.append(j - 1)
            cols.append(j)
            data.append(float(sup_vals[j - 1]))
            pos += 1
        rows.append(j)
        cols.append(j)
        data.append(float(diag_base[j]))
        diag_pos[j] = pos
        pos += 1
        if j < n - 1:
            rows.append(j + 1)
            cols.append(j)
            data.append(float(sub_vals[j]))
            pos += 1
    indptr[n] = pos
    indices = np.asarray(rows, dtype=np.int32)
    base_data = np.asarray(data, dtype=np.float64)

    def make_csc(delta_diag: np.ndarray) -> sp.csc_matrix:
        d = base_data.copy()
        d[diag_pos] += delta_diag
        mat = sp.csc_matrix((d, indices, indptr), shape=(n, n), copy=False)
        mat.has_sorted_indices = True
        mat.has_canonical_format = True
        return mat

    return make_csc


def build_numpy_problem(
    case: dict[str, Any],
    param_overrides: dict[str, Any] | None = None,
) -> ProblemNumPy:
    cid = case["id"]
    suite = case["suite"]
    kind = case["kind"]
    n = int(case["n"])
    t0 = float(case["t0"])
    t1 = float(case["t1"])
    t_eval = np.asarray(case["t_eval"], dtype=np.float64)
    y0 = np.asarray(case["y0"], dtype=np.float64)
    params = dict(case.get("params") or {})
    if param_overrides:
        params.update(param_overrides)

    jac_dense = None
    jac_sparse = None
    jac_banded = None
    lband = None
    uband = None
    prefer_sparse = False
    is_dae = False
    mass_matrix = None
    stiff_rhs = None
    nonstiff_rhs = None
    events = None

    # ---- Suite A ----
    if cid == "A1_robertson_1e11":
        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_, y2_ = float(y[0]), float(y[1]), float(y[2])
            r1 = 0.04 * y0_
            r2 = 1.0e4 * y1_ * y2_
            r3 = 3.0e7 * y1_ * y1_
            return np.array([-r1 + r2, r1 - r2 - r3, r3], dtype=np.float64)

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            y1_, y2_ = float(y[1]), float(y[2])
            return np.array(
                [
                    [-0.04, 1.0e4 * y2_, 1.0e4 * y1_],
                    [0.04, -1.0e4 * y2_ - 6.0e7 * y1_, -1.0e4 * y1_],
                    [0.0, 6.0e7 * y1_, 0.0],
                ],
                dtype=np.float64,
            )

    elif cid == "A2_hires":
        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_, y2_, y3_, y4_, y5_, y6_, y7_ = (
                float(y[0]), float(y[1]), float(y[2]), float(y[3]),
                float(y[4]), float(y[5]), float(y[6]), float(y[7]),
            )
            p57 = 280.0 * y5_ * y7_
            return np.array(
                [
                    -1.71 * y0_ + 0.43 * y1_ + 8.32 * y2_ + 0.0007,
                    1.71 * y0_ - 8.75 * y1_,
                    -10.03 * y2_ + 0.43 * y3_ + 0.035 * y4_,
                    8.32 * y1_ + 1.71 * y2_ - 1.12 * y3_,
                    -1.745 * y4_ + 0.43 * y5_ + 0.43 * y6_,
                    -p57 + 0.69 * y3_ + 1.71 * y4_ - 0.43 * y5_ + 0.69 * y6_,
                    p57 - 1.81 * y6_,
                    -p57 + 1.81 * y6_,
                ],
                dtype=np.float64,
            )

        J_hires_base = np.zeros((8, 8), dtype=np.float64)
        J_hires_base[0, 0] = -1.71
        J_hires_base[0, 1] = 0.43
        J_hires_base[0, 2] = 8.32
        J_hires_base[1, 0] = 1.71
        J_hires_base[1, 1] = -8.75
        J_hires_base[2, 2] = -10.03
        J_hires_base[2, 3] = 0.43
        J_hires_base[2, 4] = 0.035
        J_hires_base[3, 1] = 8.32
        J_hires_base[3, 2] = 1.71
        J_hires_base[3, 3] = -1.12
        J_hires_base[4, 4] = -1.745
        J_hires_base[4, 5] = 0.43
        J_hires_base[4, 6] = 0.43
        J_hires_base[5, 3] = 0.69
        J_hires_base[5, 4] = 1.71
        J_hires_base[5, 5] = -0.43
        J_hires_base[5, 6] = 0.69
        J_hires_base[6, 6] = -1.81
        J_hires_base[7, 6] = 1.81

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            J = J_hires_base.copy()
            c5 = 280.0 * float(y[5])
            c7 = 280.0 * float(y[7])
            J[5, 5] -= c7
            J[5, 7] = -c5
            J[6, 5] = c7
            J[6, 7] = c5
            J[7, 5] = -c7
            J[7, 7] = -c5
            return J

    elif cid == "A3_oregonator":
        s_val = 77.27
        w_val = 0.161
        q_val = 8.375e-6
        inv_s = 1.0 / s_val

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_, y2_ = float(y[0]), float(y[1]), float(y[2])
            return np.array(
                [
                    s_val * (y1_ - y0_ * y1_ + y0_ - q_val * y0_ * y0_),
                    (-y1_ - y0_ * y1_ + y2_) * inv_s,
                    w_val * (y0_ - y2_),
                ],
                dtype=np.float64,
            )

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_ = float(y[0]), float(y[1])
            return np.array(
                [
                    [s_val * (-y1_ + 1.0 - 2.0 * q_val * y0_), s_val * (1.0 - y0_), 0.0],
                    [-y1_ * inv_s, (-1.0 - y0_) * inv_s, inv_s],
                    [w_val, 0.0, -w_val],
                ],
                dtype=np.float64,
            )

    elif cid in ("A4_vdp_mu10", "A5_vdp_mu1000", "A6_vdp_mu1e6", "B2_midpoint_bubble_vdp50"):
        mu = float(params["mu"])

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_ = float(y[0]), float(y[1])
            return np.array([y1_, mu * (1.0 - y0_ * y0_) * y1_ - y0_], dtype=np.float64)

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_ = float(y[0]), float(y[1])
            return np.array(
                [
                    [0.0, 1.0],
                    [-2.0 * mu * y0_ * y1_ - 1.0, mu * (1.0 - y0_ * y0_)],
                ],
                dtype=np.float64,
            )

    elif cid == "A7_pollution20":
        k1 = 0.350
        k2 = 0.266e2
        k3 = 0.123e5
        k4 = 0.860e-3
        k5 = 0.820e-3
        k6 = 0.150e5
        k7 = 0.130e-3
        k8 = 0.240e5
        k9 = 0.165e5
        k10 = 0.900e4
        k11 = 0.220e-1
        k12 = 0.120e5
        k13 = 0.188e1
        k14 = 0.163e5
        k15 = 0.480e7
        k16 = 0.350e-3
        k17 = 0.175e-1
        k18 = 0.100e9
        k19 = 0.444e12
        k20 = 0.124e4
        k21 = 0.210e1
        k22 = 0.578e1
        k23 = 0.474e-1
        k24 = 0.178e4
        k25 = 0.312e1

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            r1 = k1 * y[0]
            r2 = k2 * y[1] * y[3]
            r3 = k3 * y[4] * y[1]
            r4 = k4 * y[6]
            r5 = k5 * y[6]
            r6 = k6 * y[6] * y[5]
            r7 = k7 * y[8]
            r8 = k8 * y[8] * y[5]
            r9 = k9 * y[10] * y[1]
            r10 = k10 * y[10] * y[0]
            r11 = k11 * y[12]
            r12 = k12 * y[9] * y[1]
            r13 = k13 * y[13]
            r14 = k14 * y[0] * y[5]
            r15 = k15 * y[2]
            r16 = k16 * y[3]
            r17 = k17 * y[3]
            r18 = k18 * y[15]
            r19 = k19 * y[15]
            r20 = k20 * y[16] * y[5]
            r21 = k21 * y[18]
            r22 = k22 * y[18]
            r23 = k23 * y[0] * y[3]
            r24 = k24 * y[18] * y[0]
            r25 = k25 * y[19]

            f = np.empty(20, dtype=np.float64)
            f[0] = -(r1 + r10 + r14 + r23 + r24) + (r2 + r3 + r9 + r11 + r12 + r22 + r25)
            f[1] = -(r2 + r3 + r9 + r12) + (r1 + r21)
            f[2] = -r15 + (r1 + r17 + r19 + r22)
            f[3] = -(r2 + r16 + r17 + r23) + r15
            f[4] = -r3 + 2.0 * r4 + r6 + r7 + r13 + r20
            f[5] = -(r6 + r8 + r14 + r20) + (r3 + 2.0 * r18)
            f[6] = -(r4 + r5 + r6) + r13
            f[7] = r4 + r5 + r6 + r7
            f[8] = -(r7 + r8)
            f[9] = -r12 + r7 + r9
            f[10] = -(r9 + r10) + r8 + r11
            f[11] = r9
            f[12] = -r11 + r10
            f[13] = -r13 + r12
            f[14] = r14
            f[15] = -(r18 + r19) + r16
            f[16] = -r20
            f[17] = r20
            f[18] = -(r21 + r22 + r24) + r23 + r25
            f[19] = -r25 + r24
            return f

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            J = np.zeros((20, 20), dtype=np.float64)
            # Partial derivatives of reactions
            # r1 = k1*y0
            # r2 = k2*y1*y3
            r2_1, r2_3 = k2 * y[3], k2 * y[1]
            # r3 = k3*y4*y1
            r3_1, r3_4 = k3 * y[4], k3 * y[1]
            # r6 = k6*y6*y5
            r6_5, r6_6 = k6 * y[6], k6 * y[5]
            # r8 = k8*y8*y5
            r8_5, r8_8 = k8 * y[8], k8 * y[5]
            # r9 = k9*y10*y1
            r9_1, r9_10 = k9 * y[10], k9 * y[1]
            # r10 = k10*y10*y0
            r10_0, r10_10 = k10 * y[10], k10 * y[0]
            # r12 = k12*y9*y1
            r12_1, r12_9 = k12 * y[9], k12 * y[1]
            # r14 = k14*y0*y5
            r14_0, r14_5 = k14 * y[5], k14 * y[0]
            # r20 = k20*y16*y5
            r20_5, r20_16 = k20 * y[16], k20 * y[5]
            # r23 = k23*y0*y3
            r23_0, r23_3 = k23 * y[3], k23 * y[0]
            # r24 = k24*y18*y0
            r24_0, r24_18 = k24 * y[18], k24 * y[0]

            # Row 0: -(r1+r10+r14+r23+r24) + (r2+r3+r9+r11+r12+r22+r25)
            J[0, 0] = -(k1 + r10_0 + r14_0 + r23_0 + r24_0)
            J[0, 1] = r2_1 + r3_1 + r9_1 + r12_1
            J[0, 3] = r2_3 - r23_3
            J[0, 4] = r3_4
            J[0, 5] = -r14_5
            J[0, 9] = r12_9
            J[0, 10] = r9_10 - r10_10
            J[0, 12] = k11
            J[0, 18] = k22 - r24_18
            J[0, 19] = k25

            # Row 1: -(r2+r3+r9+r12) + (r1+r21)
            J[1, 0] = k1
            J[1, 1] = -(r2_1 + r3_1 + r9_1 + r12_1)
            J[1, 3] = -r2_3
            J[1, 4] = -r3_4
            J[1, 9] = -r12_9
            J[1, 10] = -r9_10
            J[1, 18] = k21

            # Row 2: -r15 + (r1+r17+r19+r22)
            J[2, 0] = k1
            J[2, 2] = -k15
            J[2, 3] = k17
            J[2, 15] = k19
            J[2, 18] = k22

            # Row 3: -(r2+r16+r17+r23) + r15
            J[3, 0] = -r23_0
            J[3, 1] = -r2_1
            J[3, 2] = k15
            J[3, 3] = -(r2_3 + k16 + k17 + r23_3)

            # Row 4: -r3 + 2*r4 + r6 + r7 + r13 + r20
            J[4, 1] = -r3_1
            J[4, 4] = -r3_4
            J[4, 5] = r6_5 + r20_5
            J[4, 6] = 2.0 * k4 + r6_6
            J[4, 8] = k7
            J[4, 13] = k13
            J[4, 16] = r20_16

            # Row 5: -(r6+r8+r14+r20) + (r3+2*r18)
            J[5, 0] = -r14_0
            J[5, 1] = r3_1
            J[5, 4] = r3_4
            J[5, 5] = -(r6_5 + r8_5 + r14_5 + r20_5)
            J[5, 6] = -r6_6
            J[5, 8] = -r8_8
            J[5, 15] = 2.0 * k18
            J[5, 16] = -r20_16

            # Row 6: -(r4+r5+r6) + r13
            J[6, 5] = -r6_5
            J[6, 6] = -(k4 + k5 + r6_6)
            J[6, 13] = k13

            # Row 7: r4 + r5 + r6 + r7
            J[7, 5] = r6_5
            J[7, 6] = k4 + k5 + r6_6
            J[7, 8] = k7

            # Row 8: -(r7+r8)
            J[8, 5] = -r8_5
            J[8, 8] = -(k7 + r8_8)

            # Row 9: -r12 + r7 + r9
            J[9, 1] = r9_1 - r12_1
            J[9, 8] = k7
            J[9, 9] = -r12_9
            J[9, 10] = r9_10

            # Row 10: -(r9+r10) + r8 + r11
            J[10, 0] = -r10_0
            J[10, 1] = -r9_1
            J[10, 5] = r8_5
            J[10, 8] = r8_8
            J[10, 10] = -(r9_10 + r10_10)
            J[10, 12] = k11

            # Row 11: r9
            J[11, 1] = r9_1
            J[11, 10] = r9_10

            # Row 12: -r11 + r10
            J[12, 0] = r10_0
            J[12, 10] = r10_10
            J[12, 12] = -k11

            # Row 13: -r13 + r12
            J[13, 1] = r12_1
            J[13, 9] = r12_9
            J[13, 13] = -k13

            # Row 14: r14
            J[14, 0] = r14_0
            J[14, 5] = r14_5

            # Row 15: -(r18+r19) + r16
            J[15, 3] = k16
            J[15, 15] = -(k18 + k19)

            # Row 16: -r20
            J[16, 5] = -r20_5
            J[16, 16] = -r20_16

            # Row 17: r20
            J[17, 5] = r20_5
            J[17, 16] = r20_16

            # Row 18: -(r21+r22+r24) + r23 + r25
            J[18, 0] = r23_0 - r24_0
            J[18, 3] = r23_3
            J[18, 18] = -(k21 + k22 + r24_18)
            J[18, 19] = k25

            # Row 19: -r25 + r24
            J[19, 0] = r24_0
            J[19, 18] = r24_18
            J[19, 19] = -k25
            return J

    elif cid == "A8_e5_ultrascale":
        A_c = 7.89e-10
        B_c = 1.1e7
        C_c = 1.13e3
        M_c = 1.0e6
        MC_c = M_c * C_c

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_, y2_, y3_ = float(y[0]), float(y[1]), float(y[2]), float(y[3])
            t1_ = A_c * y0_
            t2_ = B_c * y0_ * y2_
            t3_ = MC_c * y1_ * y2_
            t4_ = C_c * y3_
            return np.array(
                [-t1_ - t2_, t1_ - t3_, t1_ - t2_ - t3_ + t4_, t2_ - t4_],
                dtype=np.float64,
            )

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_, y2_ = float(y[0]), float(y[1]), float(y[2])
            return np.array(
                [
                    [-A_c - B_c * y2_, 0.0, -B_c * y0_, 0.0],
                    [A_c, -MC_c * y2_, -MC_c * y1_, 0.0],
                    [A_c - B_c * y2_, -MC_c * y2_, -B_c * y0_ - MC_c * y1_, C_c],
                    [B_c * y2_, 0.0, B_c * y0_, -C_c],
                ],
                dtype=np.float64,
            )

    elif cid == "A9_regime_burst_oscillator":
        amp = float(params.get("amp", 4000.0))
        w = float(params.get("width", 0.45))
        inv_w = 1.0 / w
        inv_w2 = 1.0 / (w * w)
        centers = tuple(float(c) for c in params.get("centers", [5.0, 15.0, 25.0]))
        kick = float(params.get("kick", 0.35))
        omega_kick = float(params.get("omega_kick", 2.3))

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_, z = float(y[0]), float(y[1]), float(y[2])
            g_sum = 0.0
            for cm in centers:
                u = (z - cm) * inv_w
                g_sum += math.exp(-u * u)
            sigma = 1.0 + amp * g_sum
            return np.array(
                [
                    y1_,
                    -y0_ - sigma * (y1_ - math.cos(z)) - math.sin(z) + kick * math.sin(omega_kick * z),
                    1.0,
                ],
                dtype=np.float64,
            )

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            y1_, z = float(y[1]), float(y[2])
            g_sum = 0.0
            gp_sum = 0.0
            for cm in centers:
                dz = z - cm
                u = dz * inv_w
                gm = math.exp(-u * u)
                g_sum += gm
                gp_sum += gm * (-2.0 * dz * inv_w2)
            sigma = 1.0 + amp * g_sum
            sigma_p = amp * gp_sum
            cz = math.cos(z)
            sz = math.sin(z)
            df1_dz = -sigma_p * (y1_ - cz) - sigma * sz - cz + kick * omega_kick * math.cos(omega_kick * z)
            return np.array(
                [
                    [0.0, 1.0, 0.0],
                    [-1.0, -sigma, df1_dz],
                    [0.0, 0.0, 0.0],
                ],
                dtype=np.float64,
            )

    elif cid == "A10_kreiss_nonnormal_zerocross":
        shear = float(params.get("shear", 18.0))
        omega = float(params.get("omega", 6.0))
        cubic = float(params.get("cubic", 0.05))
        d_vec = np.array([-0.5 - 3.0 * (i / 15.0) ** 2 for i in range(n)], dtype=np.float64)
        L_mat = np.diag(d_vec)
        for i in range(n):
            if i < n - 1:
                L_mat[i, i + 1] += shear
            if i % 2 == 0:
                L_mat[i, i + 1] += omega
            else:
                L_mat[i, i - 1] -= omega
        idx_diag = np.arange(n)

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            return L_mat @ y - cubic * (y * y * y)

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            J = L_mat.copy()
            J[idx_diag, idx_diag] -= 3.0 * cubic * (y * y)
            return J

    # ---- Suite B ----
    elif cid == "B1_midpoint_bubble_prothero":
        lam = float(params.get("lambda", -1.0e4))

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            y0_, z = float(y[0]), float(y[1])
            return np.array([lam * (y0_ - math.cos(z)) - math.sin(z), 1.0], dtype=np.float64)

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            z = float(y[1])
            return np.array(
                [
                    [lam, lam * math.sin(z) - math.cos(z)],
                    [0.0, 0.0],
                ],
                dtype=np.float64,
            )

    elif cid.startswith("B3_query_density_") or cid.startswith("B4_query_density_"):
        dx = 1.0 / (n + 1)
        inv = 1.0 / (dx * dx)
        D = float(params.get("diff", 0.05))
        r = float(params.get("react", 2.0))
        c_diff = D * inv
        lband = 1
        uband = 1
        prefer_sparse = True

        sub_vals = np.full(n - 1, c_diff, dtype=np.float64)
        sup_vals = np.full(n - 1, c_diff, dtype=np.float64)
        diag_base = np.full(n, -2.0 * c_diff, dtype=np.float64)
        make_csc = _build_tridiag_csc_updater(n, sub_vals, diag_base, sup_vals)

        def rhs(t: float, u: np.ndarray) -> np.ndarray:
            u_left = np.empty_like(u)
            u_left[0] = 0.0
            u_left[1:] = u[:-1]
            u_right = np.empty_like(u)
            u_right[:-1] = u[1:]
            u_right[-1] = 0.0
            return c_diff * (u_left - 2.0 * u + u_right) + r * u * (1.0 - u)

        def jac_sparse(t: float, u: np.ndarray) -> sp.csc_matrix:
            return make_csc(r * (1.0 - 2.0 * u))

        def jac_banded(t: float, u: np.ndarray) -> np.ndarray:
            jb = np.zeros((3, n), dtype=np.float64)
            jb[0, 1:] = c_diff
            jb[1, :] = -2.0 * c_diff + r * (1.0 - 2.0 * u)
            jb[2, :-1] = c_diff
            return jb

    # ---- Suite C ----
    elif cid in ("C1_imex6_noncommuting_band_n256", "C2_imex6_noncommuting_band_n1024"):
        dx = 1.0 / (n + 1)
        inv_dx2 = 1.0 / (dx * dx)
        inv_2dx = 1.0 / (2.0 * dx)
        d0 = float(params.get("d0", 0.02))
        d1 = float(params.get("d1", 0.08))
        adv_amp = float(params.get("adv", 0.5))
        react_c = float(params.get("react", 25.0))
        thresh = float(params.get("thresh", 0.25))

        x = (np.arange(n, dtype=np.float64) + 1.0) * dx
        d_plus = d0 + d1 * (np.sin(math.pi * (x + 0.5 * dx)) ** 2)
        d_minus = d0 + d1 * (np.sin(math.pi * (x - 0.5 * dx)) ** 2)
        a_vec = adv_amp * np.cos(2.0 * math.pi * x)

        l_sub = d_minus[1:] * inv_dx2
        l_diag = -(d_plus + d_minus) * inv_dx2
        l_sup = d_plus[:-1] * inv_dx2

        j_sub = l_sub + a_vec[1:] * inv_2dx
        j_sup = l_sup - a_vec[:-1] * inv_2dx
        make_csc = _build_tridiag_csc_updater(n, j_sub, l_diag, j_sup)

        lband = 1
        uband = 1
        prefer_sparse = True

        def stiff_rhs(t: float, u: np.ndarray) -> np.ndarray:
            u_left = np.empty_like(u)
            u_left[0] = 0.0
            u_left[1:] = u[:-1]
            u_right = np.empty_like(u)
            u_right[:-1] = u[1:]
            u_right[-1] = 0.0
            return (d_plus * (u_right - u) - d_minus * (u - u_left)) * inv_dx2

        def nonstiff_rhs(t: float, u: np.ndarray) -> np.ndarray:
            u_right = np.empty_like(u)
            u_right[:-1] = u[1:]
            u_right[-1] = 0.0
            u_left = np.empty_like(u)
            u_left[0] = 0.0
            u_left[1:] = u[:-1]
            return -a_vec * (u_right - u_left) * inv_2dx + react_c * u * (1.0 - u) * (u - thresh)

        def rhs(t: float, u: np.ndarray) -> np.ndarray:
            return stiff_rhs(t, u) + nonstiff_rhs(t, u)

        def jac_sparse(t: float, u: np.ndarray) -> sp.csc_matrix:
            d_react = react_c * (-3.0 * u * u + 2.0 * (1.0 + thresh) * u - thresh)
            return make_csc(d_react)

        def jac_banded(t: float, u: np.ndarray) -> np.ndarray:
            d_react = react_c * (-3.0 * u * u + 2.0 * (1.0 + thresh) * u - thresh)
            jb = np.zeros((3, n), dtype=np.float64)
            jb[0, 1:] = j_sup
            jb[1, :] = l_diag + d_react
            jb[2, :-1] = j_sub
            return jb

    elif cid == "C3_periodic_burgers_react_n256":
        length = float(params.get("length", 2.0 * math.pi))
        dx = length / n
        inv_dx2 = 1.0 / (dx * dx)
        inv_2dx = 1.0 / (2.0 * dx)
        nu = float(params.get("nu", 0.05))
        r = float(params.get("react", 4.0))
        c_diff = nu * inv_dx2
        prefer_sparse = True

        i_all = np.arange(n, dtype=np.int64)
        rows = np.concatenate([i_all, i_all, i_all])
        cols = np.concatenate([(i_all - 1) % n, i_all, (i_all + 1) % n])
        # Build fixed canonical CSC pattern for periodic tridiagonal
        empty_base = sp.csc_matrix((n, n), dtype=np.float64)
        indptr, indices, _, pos_all = _csc_pattern_builder(empty_base, rows, cols)
        pos_m = pos_all[:n]
        pos_0 = pos_all[n : 2 * n]
        pos_p = pos_all[2 * n :]
        nnz = indices.size

        def stiff_rhs(t: float, u: np.ndarray) -> np.ndarray:
            return c_diff * (np.roll(u, 1) - 2.0 * u + np.roll(u, -1))

        def nonstiff_rhs(t: float, u: np.ndarray) -> np.ndarray:
            up = np.roll(u, -1)
            um = np.roll(u, 1)
            return -u * (up - um) * inv_2dx + r * u * (1.0 - u)

        def rhs(t: float, u: np.ndarray) -> np.ndarray:
            up = np.roll(u, -1)
            um = np.roll(u, 1)
            return c_diff * (um - 2.0 * u + up) - u * (up - um) * inv_2dx + r * u * (1.0 - u)

        def jac_sparse(t: float, u: np.ndarray) -> sp.csc_matrix:
            up = np.roll(u, -1)
            um = np.roll(u, 1)
            data = np.empty(nnz, dtype=np.float64)
            data[pos_m] = c_diff + u * inv_2dx
            data[pos_0] = -2.0 * c_diff - (up - um) * inv_2dx + r * (1.0 - 2.0 * u)
            data[pos_p] = c_diff - u * inv_2dx
            mat = sp.csc_matrix((data, indices, indptr), shape=(n, n), copy=False)
            mat.has_sorted_indices = True
            mat.has_canonical_format = True
            return mat

    elif cid in (
        "C4_brusselator_2d_sparse_n512",
        "C5_brusselator_2d_sparse_n2048",
        "C6_brusselator_2d_sparse_n4096",
    ):
        nx = int(case["nx"])
        ny = int(case["ny"])
        ncell = nx * ny
        dx = 1.0 / nx
        dy = 1.0 / ny
        inv_dx2 = 1.0 / (dx * dx)
        inv_dy2 = 1.0 / (dy * dy)
        A_c = float(params.get("a", 1.0))
        B_c = float(params.get("b", 3.0))
        alpha = float(params.get("alpha", 0.02))
        prefer_sparse = True

        # Build exact NeumannZero FV Laplacian matrix on cells, then kron with I_2 for interleaved [u, v]
        l_rows = []
        l_cols = []
        l_vals = []
        for iy in range(ny):
            ym = max(iy - 1, 0)
            yp = min(iy + 1, ny - 1)
            for ix in range(nx):
                xm = max(ix - 1, 0)
                xp = min(ix + 1, nx - 1)
                p = iy * nx + ix
                # Contributions: (u(xm,iy) - 2u + u(xp,iy))/dx^2 + (u(ix,ym) - 2u + u(ix,yp))/dy^2
                l_rows.extend([p, p, p, p, p])
                l_cols.extend([iy * nx + xm, p, iy * nx + xp, ym * nx + ix, yp * nx + ix])
                l_vals.extend([alpha * inv_dx2, -2.0 * alpha * (inv_dx2 + inv_dy2), alpha * inv_dx2, alpha * inv_dy2, alpha * inv_dy2])
        L_cell = sp.coo_matrix((l_vals, (l_rows, l_cols)), shape=(ncell, ncell)).tocsc()
        L_cell.sum_duplicates()
        L_full = sp.kron(L_cell, sp.eye(2, format="csc"), format="csc")
        L_full.sort_indices()

        p_idx = np.arange(ncell, dtype=np.int64)
        e_rows = np.concatenate([2 * p_idx, 2 * p_idx, 2 * p_idx + 1, 2 * p_idx + 1])
        e_cols = np.concatenate([2 * p_idx, 2 * p_idx + 1, 2 * p_idx, 2 * p_idx + 1])
        indptr, indices, base_data, extra_pos = _csc_pattern_builder(L_full, e_rows, e_cols)
        pos_uu = extra_pos[0:ncell]
        pos_uv = extra_pos[ncell : 2 * ncell]
        pos_vu = extra_pos[2 * ncell : 3 * ncell]
        pos_vv = extra_pos[3 * ncell : 4 * ncell]

        def _lap2d_np(grid: np.ndarray) -> np.ndarray:
            xm = np.empty_like(grid)
            xm[:, 0] = grid[:, 0]
            xm[:, 1:] = grid[:, :-1]
            xp = np.empty_like(grid)
            xp[:, -1] = grid[:, -1]
            xp[:, :-1] = grid[:, 1:]
            ym = np.empty_like(grid)
            ym[0, :] = grid[0, :]
            ym[1:, :] = grid[:-1, :]
            yp = np.empty_like(grid)
            yp[-1, :] = grid[-1, :]
            yp[:-1, :] = grid[1:, :]
            return (xm - 2.0 * grid + xp) * inv_dx2 + (ym - 2.0 * grid + yp) * inv_dy2

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            uv = y.reshape((ny, nx, 2))
            u = uv[:, :, 0]
            v = uv[:, :, 1]
            u2v = u * u * v
            out = np.empty_like(uv)
            out[:, :, 0] = alpha * _lap2d_np(u) + A_c + u2v - (B_c + 1.0) * u
            out[:, :, 1] = alpha * _lap2d_np(v) + B_c * u - u2v
            return out.ravel()

        def jac_sparse(t: float, y: np.ndarray) -> sp.csc_matrix:
            u = y[0::2]
            v = y[1::2]
            two_uv = 2.0 * u * v
            u2 = u * u
            data = base_data.copy()
            data[pos_uu] += two_uv - (B_c + 1.0)
            data[pos_uv] += u2
            data[pos_vu] += B_c - two_uv
            data[pos_vv] += -u2
            mat = sp.csc_matrix((data, indices, indptr), shape=(n, n), copy=False)
            mat.has_sorted_indices = True
            mat.has_canonical_format = True
            return mat

    # ---- Suite D ----
    elif kind == "mol_exported":
        L_csc: sp.csc_matrix = case["L_csc"]
        rkind = case["reaction_kind"]
        forcing = case.get("forcing")
        prefer_sparse = True

        if rkind == "linear_forced":
            if forcing is not None:
                def rhs(t: float, y: np.ndarray) -> np.ndarray:
                    return L_csc @ y + forcing
            else:
                def rhs(t: float, y: np.ndarray) -> np.ndarray:
                    return L_csc @ y

            def jac_sparse(t: float, y: np.ndarray) -> sp.csc_matrix:
                return L_csc

        elif rkind == "sphere_linear":
            def rhs(t: float, y: np.ndarray) -> np.ndarray:
                return L_csc @ y

            def jac_sparse(t: float, y: np.ndarray) -> sp.csc_matrix:
                return L_csc

        elif rkind == "allen_cahn":
            idx_all = np.arange(n, dtype=np.int64)
            indptr, indices, base_data, diag_pos = _csc_pattern_builder(L_csc, idx_all, idx_all)

            def rhs(t: float, y: np.ndarray) -> np.ndarray:
                return L_csc @ y + y - y * y * y

            def jac_sparse(t: float, y: np.ndarray) -> sp.csc_matrix:
                data = base_data.copy()
                data[diag_pos] += 1.0 - 3.0 * y * y
                mat = sp.csc_matrix((data, indices, indptr), shape=(n, n), copy=False)
                mat.has_sorted_indices = True
                mat.has_canonical_format = True
                return mat

        elif rkind == "gray_scott_interleaved":
            feed = float(params["feed"])
            kill = float(params["kill"])
            fk = feed + kill
            ncell = n // 2
            p_idx = np.arange(ncell, dtype=np.int64)
            e_rows = np.concatenate([2 * p_idx, 2 * p_idx, 2 * p_idx + 1, 2 * p_idx + 1])
            e_cols = np.concatenate([2 * p_idx, 2 * p_idx + 1, 2 * p_idx, 2 * p_idx + 1])
            indptr, indices, base_data, extra_pos = _csc_pattern_builder(L_csc, e_rows, e_cols)
            pos_uu = extra_pos[0:ncell]
            pos_uv = extra_pos[ncell : 2 * ncell]
            pos_vu = extra_pos[2 * ncell : 3 * ncell]
            pos_vv = extra_pos[3 * ncell : 4 * ncell]

            def rhs(t: float, y: np.ndarray) -> np.ndarray:
                out = L_csc @ y
                u = y[0::2]
                v = y[1::2]
                uv2 = u * v * v
                out[0::2] += -uv2 + feed * (1.0 - u)
                out[1::2] += uv2 - fk * v
                return out

            def jac_sparse(t: float, y: np.ndarray) -> sp.csc_matrix:
                u = y[0::2]
                v = y[1::2]
                v2 = v * v
                two_uv = 2.0 * u * v
                data = base_data.copy()
                data[pos_uu] += -v2 - feed
                data[pos_uv] += -two_uv
                data[pos_vu] += v2
                data[pos_vv] += two_uv - fk
                mat = sp.csc_matrix((data, indices, indptr), shape=(n, n), copy=False)
                mat.has_sorted_indices = True
                mat.has_canonical_format = True
                return mat
        else:
            raise ValueError(f"Unsupported MOL reaction_kind '{rkind}' for case '{cid}'")

    elif cid.startswith("D6_c5_fisher_kpp_n"):
        dx = 1.0 / (n + 1)
        inv = 1.0 / (dx * dx)
        lband = 1
        uband = 1
        prefer_sparse = True

        sub_vals = np.full(n - 1, inv, dtype=np.float64)
        sup_vals = np.full(n - 1, inv, dtype=np.float64)
        diag_base = np.full(n, -2.0 * inv, dtype=np.float64)
        make_csc = _build_tridiag_csc_updater(n, sub_vals, diag_base, sup_vals)

        def rhs(t: float, u: np.ndarray) -> np.ndarray:
            u_left = np.empty_like(u)
            u_left[0] = 0.0
            u_left[1:] = u[:-1]
            u_right = np.empty_like(u)
            u_right[:-1] = u[1:]
            u_right[-1] = 0.0
            return (u_left - 2.0 * u + u_right) * inv + u * (1.0 - u)

        def jac_sparse(t: float, u: np.ndarray) -> sp.csc_matrix:
            return make_csc(1.0 - 2.0 * u)

        def jac_banded(t: float, u: np.ndarray) -> np.ndarray:
            jb = np.zeros((3, n), dtype=np.float64)
            jb[0, 1:] = inv
            jb[1, :] = -2.0 * inv + 1.0 - 2.0 * u
            jb[2, :-1] = inv
            return jb

    elif cid == "D7_adr_2d_mf_n4096":
        nx = int(case["nx"])
        ny = int(case["ny"])
        dx = 1.0 / (nx + 1)
        dy = 1.0 / (ny + 1)
        Dx = float(params.get("dx_diff", 0.02))
        Dy = float(params.get("dy_diff", 0.02))
        ax = float(params.get("ax", 0.4))
        ay = float(params.get("ay", -0.3))
        r = float(params.get("react", 4.0))
        cx = Dx / (dx * dx)
        cy = Dy / (dy * dy)
        advx = ax / (2.0 * dx)
        advy = ay / (2.0 * dy)
        c_center = -2.0 * (cx + cy)
        c_L = cx + advx
        c_R = cx - advx
        c_D = cy + advy
        c_U = cy - advy
        prefer_sparse = True

        l_rows = []
        l_cols = []
        l_vals = []
        for iy in range(ny):
            for ix in range(nx):
                p = iy * nx + ix
                l_rows.append(p)
                l_cols.append(p)
                l_vals.append(c_center)
                if ix > 0:
                    l_rows.append(p)
                    l_cols.append(p - 1)
                    l_vals.append(c_L)
                if ix < nx - 1:
                    l_rows.append(p)
                    l_cols.append(p + 1)
                    l_vals.append(c_R)
                if iy > 0:
                    l_rows.append(p)
                    l_cols.append(p - nx)
                    l_vals.append(c_D)
                if iy < ny - 1:
                    l_rows.append(p)
                    l_cols.append(p + nx)
                    l_vals.append(c_U)
        L_adr = sp.coo_matrix((l_vals, (l_rows, l_cols)), shape=(n, n)).tocsc()
        L_adr.sort_indices()
        idx_all = np.arange(n, dtype=np.int64)
        indptr, indices, base_data, diag_pos = _csc_pattern_builder(L_adr, idx_all, idx_all)

        def rhs(t: float, u_flat: np.ndarray) -> np.ndarray:
            u = u_flat.reshape((ny, nx))
            u_pad = np.zeros((ny + 2, nx + 2), dtype=np.float64)
            u_pad[1:-1, 1:-1] = u
            u_L = u_pad[1:-1, :-2]
            u_R = u_pad[1:-1, 2:]
            u_D = u_pad[:-2, 1:-1]
            u_U = u_pad[2:, 1:-1]
            res = (
                cx * (u_L - 2.0 * u + u_R)
                + cy * (u_D - 2.0 * u + u_U)
                - advx * (u_R - u_L)
                - advy * (u_U - u_D)
                + r * u * (1.0 - u)
            )
            return res.ravel()

        def jac_sparse(t: float, u: np.ndarray) -> sp.csc_matrix:
            data = base_data.copy()
            data[diag_pos] += r * (1.0 - 2.0 * u)
            mat = sp.csc_matrix((data, indices, indptr), shape=(n, n), copy=False)
            mat.has_sorted_indices = True
            mat.has_canonical_format = True
            return mat

    # ---- Suite E ----
    elif cid == "E1_robertson_dae":
        is_dae = True
        mass_matrix = np.diag([1.0, 1.0, 0.0])

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_, y2_ = float(y[0]), float(y[1]), float(y[2])
            return np.array(
                [
                    -0.04 * y0_ + 1.0e4 * y1_ * y2_,
                    0.04 * y0_ - 1.0e4 * y1_ * y2_ - 3.0e7 * y1_ * y1_,
                    y0_ + y1_ + y2_ - 1.0,
                ],
                dtype=np.float64,
            )

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            y1_, y2_ = float(y[1]), float(y[2])
            return np.array(
                [
                    [-0.04, 1.0e4 * y2_, 1.0e4 * y1_],
                    [0.04, -1.0e4 * y2_ - 6.0e7 * y1_, -1.0e4 * y1_],
                    [1.0, 1.0, 1.0],
                ],
                dtype=np.float64,
            )

    elif cid == "E2_akzo_nobel_dae":
        is_dae = True
        mass_matrix = np.diag([1.0, 1.0, 1.0, 1.0, 1.0, 0.0])
        k1, k2, k3, k4 = 18.7, 0.58, 0.09, 0.42
        K_c, klA, Ks, pCO2, H_c = 34.4, 3.3, 115.83, 0.9, 737.0
        k2_K = k2 / K_c
        pCO2_H = pCO2 / H_c

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_, y2_, y3_, y4_, y5_ = (
                float(y[0]), float(y[1]), float(y[2]), float(y[3]), float(y[4]), float(y[5])
            )
            sq1 = math.sqrt(max(y1_, 0.0))
            r1 = k1 * (y0_ ** 4) * sq1
            r2 = k2 * y2_ * y3_
            r3 = k2_K * y0_ * y4_
            r4 = k3 * y0_ * y3_ * y3_
            r5 = k4 * y5_ * y5_ * sq1
            Fin = klA * (pCO2_H - y1_)
            return np.array(
                [
                    -2.0 * r1 + r2 - r3 - r4,
                    -0.5 * r1 - r4 - 0.5 * r5 + Fin,
                    r1 - r2 + r3,
                    -r2 + r3 - 2.0 * r4,
                    r2 - r3 + r5,
                    Ks * y0_ * y3_ - y5_,
                ],
                dtype=np.float64,
            )

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            y0_, y1_, y2_, y3_, y4_, y5_ = (
                float(y[0]), float(y[1]), float(y[2]), float(y[3]), float(y[4]), float(y[5])
            )
            y1_safe = max(y1_, 1.0e-30)
            sq1 = math.sqrt(y1_safe)
            dsq1 = 0.5 / sq1 if y1_ > 0.0 else 0.0
            dr1_0 = 4.0 * k1 * (y0_ ** 3) * sq1
            dr1_1 = k1 * (y0_ ** 4) * dsq1
            dr2_2 = k2 * y3_
            dr2_3 = k2 * y2_
            dr3_0 = k2_K * y4_
            dr3_4 = k2_K * y0_
            dr4_0 = k3 * y3_ * y3_
            dr4_3 = 2.0 * k3 * y0_ * y3_
            dr5_1 = k4 * y5_ * y5_ * dsq1
            dr5_5 = 2.0 * k4 * y5_ * sq1
            J = np.zeros((6, 6), dtype=np.float64)
            J[0, 0] = -2.0 * dr1_0 - dr3_0 - dr4_0
            J[0, 1] = -2.0 * dr1_1
            J[0, 2] = dr2_2
            J[0, 3] = dr2_3 - dr4_3
            J[0, 4] = -dr3_4
            J[1, 0] = -0.5 * dr1_0 - dr4_0
            J[1, 1] = -0.5 * dr1_1 - 0.5 * dr5_1 - klA
            J[1, 3] = -dr4_3
            J[1, 5] = -0.5 * dr5_5
            J[2, 0] = dr1_0 + dr3_0
            J[2, 1] = dr1_1
            J[2, 2] = -dr2_2
            J[2, 3] = -dr2_3
            J[2, 4] = dr3_4
            J[3, 0] = dr3_0 - 2.0 * dr4_0
            J[3, 2] = -dr2_2
            J[3, 3] = -dr2_3 - 2.0 * dr4_3
            J[3, 4] = dr3_4
            J[4, 0] = -dr3_0
            J[4, 1] = dr5_1
            J[4, 2] = dr2_2
            J[4, 3] = dr2_3
            J[4, 4] = -dr3_4
            J[4, 5] = dr5_5
            J[5, 0] = Ks * y3_
            J[5, 3] = Ks * y0_
            J[5, 5] = -1.0
            return J

    elif cid == "E3_transistor_amplifier_dae":
        is_dae = True
        Ub = 6.0
        Uf = 0.026
        alpha_c = 0.99
        beta_c = 1.0e-6
        R0 = 1000.0
        R = 9000.0
        C1, C2, C3, C4, C5 = 1.0e-6, 2.0e-6, 3.0e-6, 4.0e-6, 5.0e-6
        M_mat = np.zeros((8, 8), dtype=np.float64)
        M_mat[0, 0], M_mat[0, 1], M_mat[1, 0], M_mat[1, 1] = -C1, C1, C1, -C1
        M_mat[2, 2] = -C2
        M_mat[3, 3], M_mat[3, 4], M_mat[4, 3], M_mat[4, 4] = -C3, C3, C3, -C3
        M_mat[5, 5] = -C4
        M_mat[6, 6], M_mat[6, 7], M_mat[7, 6], M_mat[7, 7] = -C5, C5, C5, -C5
        mass_matrix = M_mat

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            Ue = 0.1 * math.sin(200.0 * math.pi * t)
            g1 = beta_c * math.expm1((float(y[1]) - float(y[2])) / Uf)
            g2 = beta_c * math.expm1((float(y[4]) - float(y[5])) / Uf)
            return np.array(
                [
                    (float(y[0]) - Ue) / R0,
                    float(y[1]) / R + (float(y[1]) - Ub) / R + (1.0 - alpha_c) * g1,
                    float(y[2]) / R - g1,
                    (float(y[3]) - Ub) / R + alpha_c * g1,
                    float(y[4]) / R + (float(y[4]) - Ub) / R + (1.0 - alpha_c) * g2,
                    float(y[5]) / R - g2,
                    (float(y[6]) - Ub) / R + alpha_c * g2,
                    float(y[7]) / R,
                ],
                dtype=np.float64,
            )

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            dg1 = (beta_c / Uf) * math.exp((float(y[1]) - float(y[2])) / Uf)
            dg2 = (beta_c / Uf) * math.exp((float(y[4]) - float(y[5])) / Uf)
            J = np.zeros((8, 8), dtype=np.float64)
            J[0, 0] = 1.0 / R0
            J[1, 1] = 2.0 / R + (1.0 - alpha_c) * dg1
            J[1, 2] = -(1.0 - alpha_c) * dg1
            J[2, 1] = -dg1
            J[2, 2] = 1.0 / R + dg1
            J[3, 1] = alpha_c * dg1
            J[3, 2] = -alpha_c * dg1
            J[3, 3] = 1.0 / R
            J[4, 4] = 2.0 / R + (1.0 - alpha_c) * dg2
            J[4, 5] = -(1.0 - alpha_c) * dg2
            J[5, 4] = -dg2
            J[5, 5] = 1.0 / R + dg2
            J[6, 4] = alpha_c * dg2
            J[6, 5] = -alpha_c * dg2
            J[6, 6] = 1.0 / R
            J[7, 7] = 1.0 / R
            return J

    elif cid == "E4_high_freq_oscillator_events":
        omega = float(params.get("omega", 3.0))
        zeta = float(params.get("zeta", 0.05))
        threshold = float(params.get("threshold", 0.25))
        om2 = omega * omega
        damp = 2.0 * zeta * omega
        J_const = np.array([[0.0, 1.0], [-om2, -damp]], dtype=np.float64)

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            return np.array([float(y[1]), -om2 * float(y[0]) - damp * float(y[1])], dtype=np.float64)

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            return J_const

        def ev_cross(t: float, y: np.ndarray) -> float:
            return float(y[0]) - threshold

        ev_cross.terminal = False
        ev_cross.direction = 0
        events = [("crossing_0p25", ev_cross)]

    elif cid == "E5_grazing_double_root_events":
        omega = float(params.get("omega", 1.0))
        om2 = omega * omega
        tangent_level = float(params.get("tangent_level", 1.0))
        double_eps = float(params.get("double_eps", 1.0e-4))
        double_level = tangent_level - double_eps
        J_const = np.array([[0.0, 1.0], [-om2, 0.0]], dtype=np.float64)

        def rhs(t: float, y: np.ndarray) -> np.ndarray:
            return np.array([float(y[1]), -om2 * float(y[0])], dtype=np.float64)

        def jac_dense(t: float, y: np.ndarray) -> np.ndarray:
            return J_const

        def ev_tangent(t: float, y: np.ndarray) -> float:
            d = float(y[0]) - tangent_level
            return d * d

        ev_tangent.terminal = False
        ev_tangent.direction = 0

        def ev_double(t: float, y: np.ndarray) -> float:
            return float(y[0]) - double_level

        ev_double.terminal = False
        ev_double.direction = 0

        events = [("event_A_tangent", ev_tangent), ("event_B_double_crossing", ev_double)]

    else:
        raise ValueError(f"Unimplemented case_id: '{cid}'")

    return ProblemNumPy(
        case_id=cid,
        suite=suite,
        kind=kind,
        n=n,
        t0=t0,
        t1=t1,
        t_eval=t_eval,
        y0=y0,
        rhs=rhs,
        jac_dense=jac_dense,
        jac_sparse=jac_sparse,
        jac_banded=jac_banded,
        lband=lband,
        uband=uband,
        prefer_sparse_jac=prefer_sparse,
        is_dae=is_dae,
        mass_matrix=mass_matrix,
        stiff_rhs=stiff_rhs,
        nonstiff_rhs=nonstiff_rhs,
        events=events,
        case_meta=case,
    )


def build_jax_rhs(
    case: dict[str, Any],
    param_overrides: dict[str, Any] | None = None,
):
    """Build exact JAX x64 RHS function f(t, y, args) for any ODE/PDE case.
    Always enables jax_enable_x64 BEFORE any JAX array creation."""
    _, jnp = ensure_jax()
    cid = case["id"]
    kind = case["kind"]
    n = int(case["n"])
    params = dict(case.get("params") or {})
    if param_overrides:
        params.update(param_overrides)

    if cid == "A1_robertson_1e11":
        def f_jax(t, y, args):
            r1 = 0.04 * y[0]
            r2 = 1.0e4 * y[1] * y[2]
            r3 = 3.0e7 * y[1] * y[1]
            return jnp.stack([-r1 + r2, r1 - r2 - r3, r3])
        return f_jax

    if cid == "A2_hires":
        def f_jax(t, y, args):
            p57 = 280.0 * y[5] * y[7]
            return jnp.stack([
                -1.71 * y[0] + 0.43 * y[1] + 8.32 * y[2] + 0.0007,
                1.71 * y[0] - 8.75 * y[1],
                -10.03 * y[2] + 0.43 * y[3] + 0.035 * y[4],
                8.32 * y[1] + 1.71 * y[2] - 1.12 * y[3],
                -1.745 * y[4] + 0.43 * y[5] + 0.43 * y[6],
                -p57 + 0.69 * y[3] + 1.71 * y[4] - 0.43 * y[5] + 0.69 * y[6],
                p57 - 1.81 * y[6],
                -p57 + 1.81 * y[6],
            ])
        return f_jax

    if cid == "A3_oregonator":
        s_val, w_val, q_val = 77.27, 0.161, 8.375e-6
        def f_jax(t, y, args):
            return jnp.stack([
                s_val * (y[1] - y[0] * y[1] + y[0] - q_val * y[0] * y[0]),
                (-y[1] - y[0] * y[1] + y[2]) / s_val,
                w_val * (y[0] - y[2]),
            ])
        return f_jax

    if cid in ("A4_vdp_mu10", "A5_vdp_mu1000", "A6_vdp_mu1e6", "B2_midpoint_bubble_vdp50"):
        mu = float(params["mu"])
        def f_jax(t, y, args):
            return jnp.stack([y[1], mu * (1.0 - y[0] * y[0]) * y[1] - y[0]])
        return f_jax

    if cid == "A7_pollution20":
        k1, k2, k3, k4, k5 = 0.350, 0.266e2, 0.123e5, 0.860e-3, 0.820e-3
        k6, k7, k8, k9, k10 = 0.150e5, 0.130e-3, 0.240e5, 0.165e5, 0.900e4
        k11, k12, k13, k14, k15 = 0.220e-1, 0.120e5, 0.188e1, 0.163e5, 0.480e7
        k16, k17, k18, k19, k20 = 0.350e-3, 0.175e-1, 0.100e9, 0.444e12, 0.124e4
        k21, k22, k23, k24, k25 = 0.210e1, 0.578e1, 0.474e-1, 0.178e4, 0.312e1

        def f_jax(t, y, args):
            r1 = k1 * y[0]
            r2 = k2 * y[1] * y[3]
            r3 = k3 * y[4] * y[1]
            r4 = k4 * y[6]
            r5 = k5 * y[6]
            r6 = k6 * y[6] * y[5]
            r7 = k7 * y[8]
            r8 = k8 * y[8] * y[5]
            r9 = k9 * y[10] * y[1]
            r10 = k10 * y[10] * y[0]
            r11 = k11 * y[12]
            r12 = k12 * y[9] * y[1]
            r13 = k13 * y[13]
            r14 = k14 * y[0] * y[5]
            r15 = k15 * y[2]
            r16 = k16 * y[3]
            r17 = k17 * y[3]
            r18 = k18 * y[15]
            r19 = k19 * y[15]
            r20 = k20 * y[16] * y[5]
            r21 = k21 * y[18]
            r22 = k22 * y[18]
            r23 = k23 * y[0] * y[3]
            r24 = k24 * y[18] * y[0]
            r25 = k25 * y[19]
            return jnp.stack([
                -(r1 + r10 + r14 + r23 + r24) + (r2 + r3 + r9 + r11 + r12 + r22 + r25),
                -(r2 + r3 + r9 + r12) + (r1 + r21),
                -r15 + (r1 + r17 + r19 + r22),
                -(r2 + r16 + r17 + r23) + r15,
                -r3 + 2.0 * r4 + r6 + r7 + r13 + r20,
                -(r6 + r8 + r14 + r20) + (r3 + 2.0 * r18),
                -(r4 + r5 + r6) + r13,
                r4 + r5 + r6 + r7,
                -(r7 + r8),
                -r12 + r7 + r9,
                -(r9 + r10) + r8 + r11,
                r9,
                -r11 + r10,
                -r13 + r12,
                r14,
                -(r18 + r19) + r16,
                -r20,
                r20,
                -(r21 + r22 + r24) + r23 + r25,
                -r25 + r24,
            ])
        return f_jax

    if cid == "A8_e5_ultrascale":
        A_c, B_c, C_c, MC_c = 7.89e-10, 1.1e7, 1.13e3, 1.0e6 * 1.13e3
        def f_jax(t, y, args):
            t1_ = A_c * y[0]
            t2_ = B_c * y[0] * y[2]
            t3_ = MC_c * y[1] * y[2]
            t4_ = C_c * y[3]
            return jnp.stack([-t1_ - t2_, t1_ - t3_, t1_ - t2_ - t3_ + t4_, t2_ - t4_])
        return f_jax

    if cid == "A9_regime_burst_oscillator":
        amp = float(params.get("amp", 4000.0))
        w = float(params.get("width", 0.45))
        centers = jnp.asarray(params.get("centers", [5.0, 15.0, 25.0]), dtype=jnp.float64)
        kick = float(params.get("kick", 0.35))
        omega_kick = float(params.get("omega_kick", 2.3))

        def f_jax(t, y, args):
            z = y[2]
            sigma = 1.0 + amp * jnp.sum(jnp.exp(-(((z - centers) / w) ** 2)))
            return jnp.stack([
                y[1],
                -y[0] - sigma * (y[1] - jnp.cos(z)) - jnp.sin(z) + kick * jnp.sin(omega_kick * z),
                jnp.asarray(1.0, dtype=jnp.float64),
            ])
        return f_jax

    if cid == "A10_kreiss_nonnormal_zerocross":
        shear = float(params.get("shear", 18.0))
        omega = float(params.get("omega", 6.0))
        cubic = float(params.get("cubic", 0.05))
        d_vec = np.array([-0.5 - 3.0 * (i / 15.0) ** 2 for i in range(n)], dtype=np.float64)
        L_mat = np.diag(d_vec)
        for i in range(n):
            if i < n - 1:
                L_mat[i, i + 1] += shear
            if i % 2 == 0:
                L_mat[i, i + 1] += omega
            else:
                L_mat[i, i - 1] -= omega
        L_j = jnp.asarray(L_mat, dtype=jnp.float64)
        def f_jax(t, y, args):
            return L_j @ y - cubic * (y * y * y)
        return f_jax

    if cid == "B1_midpoint_bubble_prothero":
        lam = float(params.get("lambda", -1.0e4))
        def f_jax(t, y, args):
            return jnp.stack([
                lam * (y[0] - jnp.cos(y[1])) - jnp.sin(y[1]),
                jnp.asarray(1.0, dtype=jnp.float64),
            ])
        return f_jax

    if cid.startswith("B3_query_density_") or cid.startswith("B4_query_density_"):
        dx = 1.0 / (n + 1)
        D = float(params.get("diff", 0.05))
        r = float(params.get("react", 2.0))
        c_diff = D / (dx * dx)
        zero1 = jnp.zeros(1, dtype=jnp.float64)
        def f_jax(t, u, args):
            u_left = jnp.concatenate([zero1, u[:-1]])
            u_right = jnp.concatenate([u[1:], zero1])
            return c_diff * (u_left - 2.0 * u + u_right) + r * u * (1.0 - u)
        return f_jax

    if cid in ("C1_imex6_noncommuting_band_n256", "C2_imex6_noncommuting_band_n1024"):
        dx = 1.0 / (n + 1)
        inv_dx2 = 1.0 / (dx * dx)
        inv_2dx = 1.0 / (2.0 * dx)
        d0 = float(params.get("d0", 0.02))
        d1 = float(params.get("d1", 0.08))
        adv_amp = float(params.get("adv", 0.5))
        react_c = float(params.get("react", 25.0))
        thresh = float(params.get("thresh", 0.25))
        x = (np.arange(n, dtype=np.float64) + 1.0) * dx
        d_plus = jnp.asarray(d0 + d1 * (np.sin(math.pi * (x + 0.5 * dx)) ** 2), dtype=jnp.float64)
        d_minus = jnp.asarray(d0 + d1 * (np.sin(math.pi * (x - 0.5 * dx)) ** 2), dtype=jnp.float64)
        a_vec = jnp.asarray(adv_amp * np.cos(2.0 * math.pi * x), dtype=jnp.float64)
        zero1 = jnp.zeros(1, dtype=jnp.float64)

        def f_jax(t, u, args):
            u_left = jnp.concatenate([zero1, u[:-1]])
            u_right = jnp.concatenate([u[1:], zero1])
            L_u = (d_plus * (u_right - u) - d_minus * (u - u_left)) * inv_dx2
            N_u = -a_vec * (u_right - u_left) * inv_2dx + react_c * u * (1.0 - u) * (u - thresh)
            return L_u + N_u
        return f_jax

    if cid == "C3_periodic_burgers_react_n256":
        length = float(params.get("length", 2.0 * math.pi))
        dx = length / n
        c_diff = float(params.get("nu", 0.05)) / (dx * dx)
        inv_2dx = 1.0 / (2.0 * dx)
        r = float(params.get("react", 4.0))

        def f_jax(t, u, args):
            up = jnp.roll(u, -1)
            um = jnp.roll(u, 1)
            return c_diff * (um - 2.0 * u + up) - u * (up - um) * inv_2dx + r * u * (1.0 - u)
        return f_jax

    if cid in (
        "C4_brusselator_2d_sparse_n512",
        "C5_brusselator_2d_sparse_n2048",
        "C6_brusselator_2d_sparse_n4096",
    ):
        nx = int(case["nx"])
        ny = int(case["ny"])
        inv_dx2 = float(nx * nx)
        inv_dy2 = float(ny * ny)
        A_c = float(params.get("a", 1.0))
        B_c = float(params.get("b", 3.0))
        alpha = float(params.get("alpha", 0.02))

        def lap2d(grid):
            xm = jnp.pad(grid[:, :-1], ((0, 0), (1, 0)), mode="edge")
            xp = jnp.pad(grid[:, 1:], ((0, 0), (0, 1)), mode="edge")
            ym = jnp.pad(grid[:-1, :], ((1, 0), (0, 0)), mode="edge")
            yp = jnp.pad(grid[1:, :], ((0, 1), (0, 0)), mode="edge")
            return (xm - 2.0 * grid + xp) * inv_dx2 + (ym - 2.0 * grid + yp) * inv_dy2

        def f_jax(t, y, args):
            uv = y.reshape((ny, nx, 2))
            u = uv[:, :, 0]
            v = uv[:, :, 1]
            u2v = u * u * v
            du = alpha * lap2d(u) + A_c + u2v - (B_c + 1.0) * u
            dv = alpha * lap2d(v) + B_c * u - u2v
            return jnp.stack([du, dv], axis=-1).ravel()
        return f_jax

    if cid.startswith("D6_c5_fisher_kpp_n"):
        dx = 1.0 / (n + 1)
        inv = 1.0 / (dx * dx)
        zero1 = jnp.zeros(1, dtype=jnp.float64)
        def f_jax(t, u, args):
            u_left = jnp.concatenate([zero1, u[:-1]])
            u_right = jnp.concatenate([u[1:], zero1])
            return (u_left - 2.0 * u + u_right) * inv + u * (1.0 - u)
        return f_jax

    if cid == "D7_adr_2d_mf_n4096":
        nx = int(case["nx"])
        ny = int(case["ny"])
        dx = 1.0 / (nx + 1)
        dy = 1.0 / (ny + 1)
        cx = float(params.get("dx_diff", 0.02)) / (dx * dx)
        cy = float(params.get("dy_diff", 0.02)) / (dy * dy)
        advx = float(params.get("ax", 0.4)) / (2.0 * dx)
        advy = float(params.get("ay", -0.3)) / (2.0 * dy)
        r = float(params.get("react", 4.0))

        def f_jax(t, y, args):
            u = y.reshape((ny, nx))
            u_pad = jnp.pad(u, ((1, 1), (1, 1)), mode="constant", constant_values=0.0)
            u_L = u_pad[1:-1, :-2]
            u_R = u_pad[1:-1, 2:]
            u_D = u_pad[:-2, 1:-1]
            u_U = u_pad[2:, 1:-1]
            res = cx * (u_L - 2.0 * u + u_R) + cy * (u_D - 2.0 * u + u_U) - advx * (u_R - u_L) - advy * (u_U - u_D) + r * u * (1.0 - u)
            return res.ravel()
        return f_jax

    if cid == "E1_robertson_dae":
        def f_jax(t, y, args):
            return jnp.stack([
                -0.04 * y[0] + 1.0e4 * y[1] * y[2],
                0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1],
                y[0] + y[1] + y[2] - 1.0,
            ])
        return f_jax

    if cid == "E2_akzo_nobel_dae":
        k1, k2, k3, k4 = 18.7, 0.58, 0.09, 0.42
        K_c, klA, Ks, pCO2, H_c = 34.4, 3.3, 115.83, 0.9, 737.0
        def f_jax(t, y, args):
            sq1 = jnp.sqrt(jnp.maximum(y[1], 0.0))
            r1 = k1 * (y[0] ** 4) * sq1
            r2 = k2 * y[2] * y[3]
            r3 = (k2 / K_c) * y[0] * y[4]
            r4 = k3 * y[0] * y[3] * y[3]
            r5 = k4 * y[5] * y[5] * sq1
            Fin = klA * (pCO2 / H_c - y[1])
            return jnp.stack([
                -2.0 * r1 + r2 - r3 - r4,
                -0.5 * r1 - r4 - 0.5 * r5 + Fin,
                r1 - r2 + r3,
                -r2 + r3 - 2.0 * r4,
                r2 - r3 + r5,
                Ks * y[0] * y[3] - y[5],
            ])
        return f_jax

    if cid == "E3_transistor_amplifier_dae":
        Ub, Uf, alpha_c, beta_c, R0, R = 6.0, 0.026, 0.99, 1.0e-6, 1000.0, 9000.0
        def f_jax(t, y, args):
            Ue = 0.1 * jnp.sin(200.0 * jnp.pi * t)
            g1 = beta_c * jnp.expm1((y[1] - y[2]) / Uf)
            g2 = beta_c * jnp.expm1((y[4] - y[5]) / Uf)
            return jnp.stack([
                (y[0] - Ue) / R0,
                y[1] / R + (y[1] - Ub) / R + (1.0 - alpha_c) * g1,
                y[2] / R - g1,
                (y[3] - Ub) / R + alpha_c * g1,
                y[4] / R + (y[4] - Ub) / R + (1.0 - alpha_c) * g2,
                y[5] / R - g2,
                (y[6] - Ub) / R + alpha_c * g2,
                y[7] / R,
            ])
        return f_jax

    if cid == "E4_high_freq_oscillator_events":
        omega = float(params.get("omega", 3.0))
        zeta = float(params.get("zeta", 0.05))
        om2 = omega * omega
        damp = 2.0 * zeta * omega
        def f_jax(t, y, args):
            return jnp.stack([y[1], -om2 * y[0] - damp * y[1]])
        return f_jax

    if cid == "E5_grazing_double_root_events":
        omega = float(params.get("omega", 1.0))
        om2 = omega * omega
        def f_jax(t, y, args):
            return jnp.stack([y[1], -om2 * y[0]])
        return f_jax

    if kind == "mol_exported":
        # Only build dense JAX operator if small enough (<= 1024)
        if n <= 1024:
            L_j = jnp.asarray(case["L_csc"].toarray(), dtype=jnp.float64)
            rkind = case["reaction_kind"]
            forcing = case.get("forcing")
            forcing_j = jnp.asarray(forcing, dtype=jnp.float64) if forcing is not None else None
            if rkind == "linear_forced":
                def f_jax(t, y, args):
                    return L_j @ y + forcing_j if forcing_j is not None else L_j @ y
                return f_jax
            if rkind == "sphere_linear":
                def f_jax(t, y, args):
                    return L_j @ y
                return f_jax
            if rkind == "allen_cahn":
                def f_jax(t, y, args):
                    return L_j @ y + y - y * y * y
                return f_jax
            if rkind == "gray_scott_interleaved":
                feed = float(params["feed"])
                kill = float(params["kill"])
                fk = feed + kill
                def f_jax(t, y, args):
                    out = L_j @ y
                    u = y[0::2]
                    v = y[1::2]
                    uv2 = u * v * v
                    out = out.at[0::2].add(-uv2 + feed * (1.0 - u))
                    out = out.at[1::2].add(uv2 - fk * v)
                    return out
                return f_jax

    return None


def build_jax_c3_fft_operators(case: dict[str, Any]):
    """Build exact orthonormal real-FFT packing + exact discrete Laplacian eigenvalues
    + nonstiff physical RHS for C3_periodic_burgers_react_n256."""
    _, jnp = ensure_jax()
    n = int(case["n"])
    assert n % 2 == 0, "Periodic FFT requires even n"
    half = n // 2
    params = dict(case.get("params") or {})
    length = float(params.get("length", 2.0 * math.pi))
    dx = length / n
    inv_2dx = 1.0 / (2.0 * dx)
    nu = float(params.get("nu", 0.05))
    r = float(params.get("react", 4.0))

    k = np.arange(half + 1, dtype=np.float64)
    lam_k = (2.0 * nu / (dx * dx)) * (np.cos(2.0 * np.pi * k / n) - 1.0)
    lam_pack = jnp.asarray(np.concatenate([lam_k, lam_k[1:half]]), dtype=jnp.float64)

    s0 = 1.0 / math.sqrt(n)
    smid = math.sqrt(2.0 / n)
    s_inv_mid = math.sqrt(n / 2.0)
    scale_fwd = jnp.asarray(
        np.concatenate([[s0], np.full(half - 1, smid), [s0]]),
        dtype=jnp.float64,
    )
    scale_inv = 1.0 / scale_fwd
    zero1 = jnp.zeros(1, dtype=jnp.float64)

    def from_phys(u):
        h = jnp.fft.rfft(u)
        hr = h.real * scale_fwd
        hi = h.imag[1:half] * smid
        return jnp.concatenate([hr, hi])

    def to_phys(z):
        hr = z[: half + 1] * scale_inv
        hi = jnp.concatenate([zero1, z[half + 1 :] * s_inv_mid, zero1])
        return jnp.fft.irfft(hr + 1j * hi, n=n)

    def nonstiff_phys(t, u, args):
        up = jnp.roll(u, -1)
        um = jnp.roll(u, 1)
        return -u * (up - um) * inv_2dx + r * u * (1.0 - u)

    return lam_pack, from_phys, to_phys, nonstiff_phys
