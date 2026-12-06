#!/usr/bin/env python3
"""Lane C Part 1: Deterministic Spatial Operator Candidate Study & Uniqueness Analysis.

Read-only with respect to Rust sources and frozen MOL contracts.
Evaluates Cartesian (R1-Baseline, R2-UniformW-Poly, R2-Central4-SBP) and
Sphere (R1-Baseline, R1-SincScaled, R2-FV4) candidates across all 6 predeclared axes
defined in STUDY_CONTRACT.json and writes SPATIAL_CANDIDATE_EVALUATION.json.
"""

from __future__ import annotations

import hashlib
import json
import math
import os
import platform
import sys
import time
from pathlib import Path
from typing import Any

# Enforce 1-thread execution before heavy BLAS operations.
for _var in ("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS"):
    os.environ.setdefault(_var, "1")

import numpy as np
import scipy
from scipy import sparse

HERE = Path(__file__).resolve().parent
WORKTREE_ROOT = HERE.parents[4]
CONTRACT_PATH = HERE / "STUDY_CONTRACT.json"
ORIGINAL_OBS_PATH = (
    WORKTREE_ROOT
    / "research"
    / "vigilode_release"
    / "20261206_frg"
    / "numerical"
    / "original_observations.json"
)
OUTPUT_PATH = HERE / "SPATIAL_CANDIDATE_EVALUATION.json"

F64_EPS = float(np.finfo(np.float64).eps)
CERT_TOL = 64.0 * F64_EPS
ABS_MATCH_TOL = 2.0e-11


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def orders(errors: list[float]) -> list[float]:
    out: list[float] = []
    for a, b in zip(errors, errors[1:]):
        if a <= 0.0 or b <= 0.0:
            out.append(float("nan"))
        else:
            out.append(math.log2(a / b))
    return out


def lcg_stream(seed: int, count: int) -> np.ndarray:
    """Exact 64-bit LCG matching mol_*_contracts.rs."""
    mask = (1 << 64) - 1
    out = np.empty(count, dtype=np.float64)
    s = seed & mask
    inv = 1.0 / float(1 << 53)
    for i in range(count):
        s = (s * 6_364_136_223_846_793_005 + 1_442_695_040_888_963_407) & mask
        out[i] = float(s >> 11) * inv
    return out


def neumaier_sum(arr: np.ndarray) -> float:
    s = 0.0
    c = 0.0
    for v in arr.ravel():
        vf = float(v)
        t = s + vf
        if abs(s) >= abs(vf):
            c += (s - t) + vf
        else:
            c += (vf - t) + s
        s = t
    return s + c


# =============================================================================
# 1. CARTESIAN OPERATORS (1D builders -> dD Kronecker sum / sparse CSC)
# =============================================================================


def cart_factor(bc: str, x: np.ndarray, length: float) -> tuple[np.ndarray, np.ndarray]:
    if bc == "P":
        k = 2.0 * math.pi / length
        s = np.sin(k * x)
        c = np.cos(k * x)
        g = np.exp(s)
        return g, (k * k) * (c * c - s) * g
    if bc == "N":
        k = math.pi / length
        s = np.sin(k * x)
        c = np.cos(k * x)
        g = np.exp(c)
        return g, (k * k) * (s * s - c) * g
    if bc == "D":
        k = math.pi / length
        s = np.sin(k * x)
        c = np.cos(k * x)
        e = np.exp(x / length)
        return s * e, e * (-k * k * s + 2.0 * k * c / length + s / (length * length))
    raise ValueError(f"unknown bc {bc}")


def cart_manufactured(
    cells: list[int], lengths: list[float], diff: list[float], bcs: list[str]
) -> tuple[np.ndarray, np.ndarray]:
    """Returns (u, lap) with array shape tuple(cells) in (x, y, z) indexing."""
    dims = len(cells)
    parts = [
        cart_factor(bcs[a], (np.arange(cells[a], dtype=np.float64) + 0.5) * (lengths[a] / cells[a]), lengths[a])
        for a in range(dims)
    ]
    u = np.ones(cells, dtype=np.float64)
    for a in range(dims):
        sh = [1] * dims
        sh[a] = cells[a]
        u = u * parts[a][0].reshape(sh)
    lap = np.zeros(cells, dtype=np.float64)
    for a in range(dims):
        sh = [1] * dims
        sh[a] = cells[a]
        term = np.broadcast_to(diff[a] * parts[a][1].reshape(sh), cells).copy()
        for b in range(dims):
            if b != a:
                shb = [1] * dims
                shb[b] = cells[b]
                term *= parts[b][0].reshape(shb)
        lap += term
    return u, lap


def cart_1d_operator(
    candidate: str, n: int, length: float, diff: float, bc: str
) -> tuple[np.ndarray, np.ndarray, dict[str, Any]]:
    """Return (A_1d, w_1d, meta) for one Cartesian axis.

    A_1d is (n, n), w_1d is (n,) positive quadrature weights summing to length.
    """
    h = length / float(n)
    rate = diff / (h * h)
    meta: dict[str, Any] = {"fallback_used": False, "note": ""}

    # Build dimensionless R1 matrix M (so L1 = rate * M)
    M = np.zeros((n, n), dtype=np.float64)
    for i in range(n):
        M[i, i] -= 2.0
        if i > 0:
            M[i, i - 1] += 1.0
        elif bc == "P":
            M[i, n - 1] += 1.0
        elif bc == "N":
            M[i, i] += 1.0
        elif bc == "D":
            M[i, i] -= 1.0
        if i + 1 < n:
            M[i, i + 1] += 1.0
        elif bc == "P":
            M[i, 0] += 1.0
        elif bc == "N":
            M[i, i] += 1.0
        elif bc == "D":
            M[i, i] -= 1.0

    if candidate == "Cand-Cart-R1-Baseline":
        return rate * M, np.full(n, h, dtype=np.float64), meta

    if candidate == "Cand-Cart-R2-UniformW-Poly":
        # L2 = rate * (M - M^2 / 12): uniform W=hI, symmetric, NSD, exact for all n >= 2.
        A = rate * (M - (M @ M) / 12.0)
        if n < 5:
            meta["note"] = f"wrapped/folded polynomial r=2 closure for n={n}<5"
        return A, np.full(n, h, dtype=np.float64), meta

    if candidate == "Cand-Cart-R2-Central4-SBP":
        if bc in ("P", "N"):
            A = rate * (M - (M @ M) / 12.0)
            if n < 5:
                meta["note"] = f"wrapped/folded r=2 closure for n={n}<5"
            return A, np.full(n, h, dtype=np.float64), meta
        # DirichletZero: exact integer diagonal-norm SBP for n >= 4
        if n < 4:
            # Documented edge case: n in {2, 3} cannot separate left/right 2-cell boundary weights.
            meta["fallback_used"] = True
            meta["note"] = f"n={n}<4 cannot host non-overlapping 2-cell SBP boundary weights; falls back to UniformW-Poly"
            A = rate * (M - (M @ M) / 12.0)
            return A, np.full(n, h, dtype=np.float64), meta
        w_rel = np.ones(n, dtype=np.float64)
        w_rel[0] = 25.0 / 24.0
        w_rel[1] = 23.0 / 24.0
        w_rel[-2] = 23.0 / 24.0
        w_rel[-1] = 25.0 / 24.0
        S = np.zeros((n, n), dtype=np.float64)
        for i in range(n):
            S[i, i] = -30.0
            if i - 1 >= 0:
                S[i, i - 1] = 16.0
            if i + 1 < n:
                S[i, i + 1] = 16.0
            if i - 2 >= 0:
                S[i, i - 2] = -1.0
            if i + 2 < n:
                S[i, i + 2] = -1.0
        S[0, 0] = -55.0
        S[0, 1] = 20.0
        S[1, 0] = 20.0
        S[1, 1] = -31.0
        S[-1, -1] = -55.0
        S[-1, -2] = 20.0
        S[-2, -1] = 20.0
        S[-2, -2] = -31.0
        A = (rate / 12.0) * ((1.0 / w_rel)[:, None] * S)
        if n == 4:
            meta["note"] = "n=4 exact non-overlapping 2+2 boundary SBP block (no interior rows)"
        return A, h * w_rel, meta

    raise ValueError(f"unknown cartesian candidate {candidate}")


def cart_apply_nd(ops_1d: list[np.ndarray], u: np.ndarray) -> np.ndarray:
    """Apply Kronecker sum sum_a I x ... x A_a x ... x I to array u with shape cells."""
    out = np.zeros_like(u)
    for a, A in enumerate(ops_1d):
        out += np.moveaxis(np.tensordot(A, u, axes=([1], [a])), 0, a)
    return out


def cart_weights_nd(ws_1d: list[np.ndarray]) -> np.ndarray:
    dims = len(ws_1d)
    w = np.ones([len(wi) for wi in ws_1d], dtype=np.float64)
    for a, wi in enumerate(ws_1d):
        sh = [1] * dims
        sh[a] = len(wi)
        w = w * wi.reshape(sh)
    return w


def cart_solve_helmholtz_exact(
    ops_1d: list[np.ndarray], ws_1d: list[np.ndarray], rhs: np.ndarray
) -> tuple[np.ndarray, float]:
    """Exact Kronecker eigendecomposition solve of (I - L_h) u_h = rhs."""
    dims = len(ops_1d)
    eigs, Qs, sws = [], [], []
    for A, w in zip(ops_1d, ws_1d):
        sw = np.sqrt(w)
        Sym = sw[:, None] * A * (1.0 / sw)[None, :]
        Sym = 0.5 * (Sym + Sym.T)
        lam, Q = np.linalg.eigh(Sym)
        eigs.append(lam)
        Qs.append(Q)
        sws.append(sw)
    y = rhs.copy()
    for a in range(dims):
        T = Qs[a].T * sws[a][None, :]
        y = np.moveaxis(np.tensordot(T, y, axes=([1], [a])), 0, a)
    denom = np.ones(rhs.shape, dtype=np.float64)
    for a in range(dims):
        sh = [1] * dims
        sh[a] = len(eigs[a])
        denom = denom - eigs[a].reshape(sh)
    y = y / denom
    for a in range(dims):
        T = (1.0 / sws[a])[:, None] * Qs[a]
        y = np.moveaxis(np.tensordot(T, y, axes=([1], [a])), 0, a)
    res = y - cart_apply_nd(ops_1d, y) - rhs
    rel_res = float(np.linalg.norm(res) / np.linalg.norm(rhs))
    return y, rel_res


def cart_helmholtz_cg(
    ops_1d: list[np.ndarray],
    rhs: np.ndarray,
    weights: np.ndarray | None = None,
    tol: float = 1e-13,
    max_iter: int = 5000,
) -> dict[str, Any]:
    """Conjugate gradients on (I - L) x = rhs (Euclidean if weights is None, else W-weighted)."""
    if weights is None:
        dot = lambda a, b: float(np.sum(a * b))
    else:
        dot = lambda a, b: float(np.sum(weights * a * b))
    fnorm = math.sqrt(dot(rhs, rhs))
    x = np.zeros_like(rhs)
    r = rhs.copy()
    p = r.copy()
    rr = dot(r, r)
    status = "max_iter"
    iters = 0
    for it in range(1, max_iter + 1):
        iters = it
        ap = p - cart_apply_nd(ops_1d, p)
        pap = dot(p, ap)
        if not math.isfinite(pap) or pap <= 0.0:
            status = "breakdown_nonpositive_pAp"
            break
        alpha = rr / pap
        x = x + alpha * p
        r = r - alpha * ap
        nxt = dot(r, r)
        if not math.isfinite(nxt) or nxt < 0.0:
            status = "breakdown_nonfinite_rr"
            break
        if math.sqrt(nxt) <= tol * fnorm:
            status = "converged"
            break
        p = r + (nxt / rr) * p
        rr = nxt
    true_r = x - cart_apply_nd(ops_1d, x) - rhs
    true_rel_res = float(math.sqrt(dot(true_r, true_r)) / fnorm) if status != "breakdown_nonfinite_rr" else float("nan")
    return {
        "solution": x,
        "iterations": iters,
        "true_relative_residual": true_rel_res,
        "status": status,
    }


def cart_assemble_csc(ops_1d: list[np.ndarray]) -> sparse.csc_matrix:
    """Assemble full sparse CSC matrix in Rust Fortran/x-fastest ordering: idx = i + Nx*(j + Ny*k)."""
    # In x-fastest ordering, Kronecker product ordering is A_{d-1} kron ... kron A_1 kron A_0!
    dims = len(ops_1d)
    total = sparse.csc_matrix((int(np.prod([A.shape[0] for A in ops_1d])),) * 2, dtype=np.float64)
    for a in range(dims):
        mat: sparse.spmatrix = sparse.csc_matrix([[1.0]], dtype=np.float64)
        for b in range(dims - 1, -1, -1):
            factor_b = sparse.csc_matrix(ops_1d[b]) if b == a else sparse.eye(ops_1d[b].shape[0], format="csc")
            mat = sparse.kron(mat, factor_b, format="csc")
        total = (total + mat).tocsc()
    total.eliminate_zeros()
    return total


def certify_weighted_self_adjoint_python(mat_csc: sparse.csc_matrix, weights: np.ndarray) -> dict[str, Any]:
    """Exact replica of crates/rodas5p-integrators/src/mol/mod.rs::certify_weighted_self_adjoint."""
    n = mat_csc.shape[0]
    W = sparse.diags(weights, format="csc")
    HL = (W @ mat_csc).tocsc()
    HL_T = HL.T.tocsc()

    # Symmetry defect over all stored entries
    coo = HL.tocoo()
    max_sym_defect = 0.0
    first_asym = None
    for r, c, val in zip(coo.row, coo.col, coo.data):
        if r == c:
            continue
        other = float(HL[c, r])
        scale = max(abs(float(val)), abs(other))
        if scale > 0.0:
            defect = abs(float(val) - other) / scale
            if defect > max_sym_defect:
                max_sym_defect = defect
            if defect > CERT_TOL and first_asym is None:
                first_asym = {"row": int(r), "col": int(c), "defect": float(defect)}

    # Symmetric part S = 0.5 * (HL + HL^T), Gershgorin row margin
    S = (0.5 * (HL + HL_T)).tocsr()
    diag = S.diagonal()
    abs_row_sum = np.asarray(np.abs(S).sum(axis=1)).ravel()
    off = abs_row_sum - np.abs(diag)
    scales = np.abs(diag) + off
    margins = np.where(scales > 0.0, (diag + off) / scales, 0.0)
    worst_row = int(np.argmax(margins))
    dissip_margin = float(margins[worst_row])

    gersh_pass = (first_asym is None) and (dissip_margin <= CERT_TOL)
    refusal = None
    if first_asym is not None:
        refusal = f"Asymmetric(row={first_asym['row']}, col={first_asym['col']}, defect={first_asym['defect']:.3e})"
    elif dissip_margin > CERT_TOL:
        refusal = f"NotDissipative(row={worst_row}, margin={dissip_margin:.6e})"

    return {
        "symmetry_defect": float(max_sym_defect),
        "gershgorin_dissipativity_margin": dissip_margin,
        "gershgorin_worst_row": worst_row,
        "tolerance": CERT_TOL,
        "certify_weighted_self_adjoint_pass": bool(gersh_pass),
        "refusal": refusal,
    }


def csc_bandwidth(mat_csc: sparse.csc_matrix) -> tuple[int, int]:
    coo = mat_csc.tocoo()
    if coo.nnz == 0:
        return (0, 0)
    lower = int(np.max(np.maximum(0, coo.row - coo.col)))
    upper = int(np.max(np.maximum(0, coo.col - coo.row)))
    return (lower, upper)


# =============================================================================
# 2. PROOF 1: CARTESIAN R=1 SPECTRAL UNIQUENESS + GREEN OBSTRUCTION
# =============================================================================


def verify_cartesian_spectral_uniqueness() -> dict[str, Any]:
    """Verify Q Lambda Q^T == L1 exactly for complete Fourier/DCT-II/DST-II bases."""
    tests = [
        ("P", 8, 1.0, 1.0),
        ("P", 48, 1.0, 1.0),
        ("N", 8, 2.0, 0.5),
        ("N", 48, 1.0, 1.0),
        ("D", 4, 0.5, 0.1),
        ("D", 8, 0.5, 0.1),
        ("D", 48, 1.0, 1.0),
    ]
    rows = []
    max_recon_rel = 0.0
    max_ortho_err = 0.0
    for bc, n, length, diff in tests:
        h = length / n
        rate = diff / (h * h)
        idx = np.arange(n, dtype=np.float64) + 0.5
        if bc == "P":
            # Real orthonormal Fourier basis on cell centres (i + 0.5)
            Q = np.zeros((n, n), dtype=np.float64)
            lams = np.zeros(n, dtype=np.float64)
            Q[:, 0] = 1.0 / math.sqrt(n)
            lams[0] = 0.0
            col = 1
            for k in range(1, (n + 1) // 2):
                th = 2.0 * math.pi * k / n
                lam = rate * (-4.0 * math.sin(0.5 * th) ** 2)
                Q[:, col] = math.sqrt(2.0 / n) * np.cos(th * idx)
                lams[col] = lam
                col += 1
                Q[:, col] = math.sqrt(2.0 / n) * np.sin(th * idx)
                lams[col] = lam
                col += 1
            if n % 2 == 0:
                th = math.pi
                Q[:, col] = (1.0 / math.sqrt(n)) * np.sin(th * idx)  # (-1)^i / sqrt(n)
                lams[col] = rate * (-4.0)
            basis_name = "Real-DFT-cell-centred"
        elif bc == "N":
            Q = np.zeros((n, n), dtype=np.float64)
            lams = np.zeros(n, dtype=np.float64)
            for k in range(n):
                th = math.pi * k / n
                scale = math.sqrt(1.0 / n) if k == 0 else math.sqrt(2.0 / n)
                Q[:, k] = scale * np.cos(th * idx)
                lams[k] = rate * (-4.0 * math.sin(0.5 * th) ** 2)
            basis_name = "DCT-II"
        else:  # D
            Q = np.zeros((n, n), dtype=np.float64)
            lams = np.zeros(n, dtype=np.float64)
            for k in range(1, n + 1):
                th = math.pi * k / n
                scale = math.sqrt(1.0 / n) if k == n else math.sqrt(2.0 / n)
                Q[:, k - 1] = scale * np.sin(th * idx)
                lams[k - 1] = rate * (-4.0 * math.sin(0.5 * th) ** 2)
            basis_name = "DST-II"

        ortho_err = float(np.max(np.abs(Q.T @ Q - np.eye(n))))
        L_recon = (Q * lams[None, :]) @ Q.T
        L1, _, _ = cart_1d_operator("Cand-Cart-R1-Baseline", n, length, diff, bc)
        recon_abs = float(np.max(np.abs(L_recon - L1)))
        recon_rel = recon_abs / float(np.max(np.abs(L1)))
        max_recon_rel = max(max_recon_rel, recon_rel)
        max_ortho_err = max(max_ortho_err, ortho_err)
        rows.append(
            {
                "bc": bc,
                "n": n,
                "basis": basis_name,
                "orthonormality_max_err": ortho_err,
                "reconstruction_max_abs_err": recon_abs,
                "reconstruction_rel_err": recon_rel,
            }
        )

    # Also verify uniform-W Dirichlet Green obstruction for K in [2, 3, 4, 6, 8]
    green_rows = []
    for K in [2, 3, 4, 6, 8]:
        xs = np.arange(K + 3, dtype=np.float64) + 0.5
        u = xs
        v = xs**2
        # Interior cut across K-1 | K for 12 * h^2 * A = [-1, 16, -30, 16, -1]
        cut_term = (
            (u[K - 2] * v[K] - v[K - 2] * u[K])
            - 16.0 * (u[K - 1] * v[K] - v[K - 1] * u[K])
            + (u[K - 1] * v[K + 1] - v[K - 1] * u[K + 1])
        )
        uniform_vol_term = 24.0 * float(np.sum(u[:K]))
        uniform_defect = uniform_vol_term + float(cut_term)
        # SBP diagonal weights w0=25/24, w1=23/24, w_i=1 (i>=2)
        w_sbp = np.ones(K, dtype=np.float64)
        w_sbp[0] = 25.0 / 24.0
        w_sbp[1] = 23.0 / 24.0
        sbp_vol_term = 24.0 * float(np.sum(w_sbp * u[:K]))
        sbp_defect = sbp_vol_term + float(cut_term)
        green_rows.append(
            {
                "boundary_block_width_K": K,
                "uniform_W_green_defect": uniform_defect,
                "sbp_W_green_defect": sbp_defect,
                "sbp_weight_sum_minus_K": float(np.sum(w_sbp) - K),
            }
        )

    return {
        "theorem": "Complete orthonormal cell-centred Fourier/DCT-II/DST-II basis + lambda_k = -(4 D/h^2) sin^2(theta_k/2) uniquely determines L_h as the radius-1 3-point stencil.",
        "orthonormal_reconstructions": rows,
        "max_orthonormality_err": max_ortho_err,
        "max_reconstruction_rel_err": max_recon_rel,
        "uniform_W_r2_dirichlet_green_obstruction": {
            "theorem": "For uniform weights W=hI and 5-point interior stencil (-1,16,-30,16,-1)/(12 h^2), discrete Green's identity on (x, x^2) yields invariant defect +1 != 0 for every finite boundary block K>=2; diagonal SBP weights w0=25/24*h, w1=23/24*h restore exact Green defect 0 while preserving total volume sum W_i = L.",
            "checks": green_rows,
        },
    }


def eval_c1_secondary_all_candidates(contract: dict[str, Any]) -> dict[str, Any]:
    out = {}
    for cand in ["Cand-Cart-R1-Baseline", "Cand-Cart-R2-UniformW-Poly", "Cand-Cart-R2-Central4-SBP"]:
        rows = []
        worst = 0.0
        for case in contract["frozen_benchmarks_and_contracts"]["cartesian_c1_secondary"]["cases"]:
            cells = case["cells"]
            lengths = case["lengths"]
            diff = case["diffusivity"]
            bcs = case["boundaries"]
            modes = case["modes"]
            dims = len(cells)
            ops_1d = [cart_1d_operator(cand, cells[a], lengths[a], diff[a], bcs[a])[0] for a in range(dims)]
            v = np.ones(cells, dtype=np.float64)
            lam_r1 = 0.0
            for a in range(dims):
                n = cells[a]
                h = lengths[a] / n
                rate = diff[a] / (h * h)
                th = (2.0 * math.pi * modes[a] / n) if bcs[a] == "P" else (math.pi * modes[a] / n)
                lam_r1 += rate * (-4.0 * math.sin(0.5 * th) ** 2)
                idx = np.arange(n, dtype=np.float64) + 0.5
                vec_a = np.sin(th * idx) if bcs[a] == "D" else np.cos(th * idx)
                sh = [1] * dims
                sh[a] = n
                v = v * vec_a.reshape(sh)
            lv = cart_apply_nd(ops_1d, v)
            defect = float(np.max(np.abs(lv - lam_r1 * v)) / (abs(lam_r1) * np.max(np.abs(v))))
            worst = max(worst, defect)
            rows.append(
                {
                    "cells": cells,
                    "boundaries": bcs,
                    "modes": modes,
                    "lambda_r1": lam_r1,
                    "relative_defect": defect,
                    "pass_le_1e10": defect <= 1e-10,
                }
            )
        out[cand] = {"rows": rows, "max_relative_defect": worst, "pass": worst <= 1e-10}
    return out


# =============================================================================
# 3. CARTESIAN FULL 6-AXIS EVALUATION (c1, c7, c3, c4-c6, cost)
# =============================================================================


def eval_cartesian_c1_and_cost(
    contract: dict[str, Any], orig_by_test: dict[str, Any]
) -> dict[str, Any]:
    orig_c1_rows = orig_by_test["c1_cartesian_helmholtz_convergence"]["rows"]
    cases_spec = contract["frozen_benchmarks_and_contracts"]["cartesian_c1_helmholtz"]["cases"]

    def make_cells(rule: str, m: int) -> list[int]:
        if rule == "[m]":
            return [m]
        if rule == "[m, m]":
            return [m, m]
        if rule == "[m, m, m]":
            return [m, m, m]
        if rule == "[m, m, m/2]":
            return [m, m, m // 2]
        raise ValueError(rule)

    results = {}
    for cand in ["Cand-Cart-R1-Baseline", "Cand-Cart-R2-UniformW-Poly", "Cand-Cart-R2-Central4-SBP"]:
        rows = []
        min_order = float("inf")
        max_orig_disc = 0.0
        cg_summary = []

        for case in cases_spec:
            for bc in case["boundaries"]:
                errs = []
                levels = []
                for m in case["ladder"]:
                    cells = make_cells(case["cells_rule"], m)
                    dims = len(cells)
                    u, lap = cart_manufactured(cells, case["lengths"], case["diffusivity"], bc)
                    rhs = u - lap
                    built = [
                        cart_1d_operator(cand, cells[a], case["lengths"][a], case["diffusivity"][a], bc[a])
                        for a in range(dims)
                    ]
                    ops_1d = [b[0] for b in built]
                    ws_1d = [b[1] for b in built]
                    metas = [b[2] for b in built]
                    uh, exact_res = cart_solve_helmholtz_exact(ops_1d, ws_1d, rhs)
                    err = float(np.max(np.abs(uh - u)) / np.max(np.abs(u)))
                    errs.append(err)

                    # Run CG cost comparison on selected representative levels + all 3D levels
                    cg_info: dict[str, Any] = {}
                    run_cg = (
                        (case["id"] == "1D" and m in (32, 128))
                        or (case["id"] == "2D" and m in (16, 64))
                        or (case["id"] in ("3D", "3D-anisotropic-box"))
                    )
                    if run_cg:
                        w_nd = cart_weights_nd(ws_1d)
                        w_cg = cart_helmholtz_cg(ops_1d, rhs, weights=w_nd, tol=1e-13, max_iter=3000)
                        cg_info["weighted_cg_iterations"] = w_cg["iterations"]
                        cg_info["weighted_cg_status"] = w_cg["status"]
                        cg_info["weighted_cg_rel_res"] = w_cg["true_relative_residual"]
                        cg_info["weighted_cg_vs_exact_err"] = float(
                            np.max(np.abs(w_cg["solution"] - uh)) / np.max(np.abs(uh))
                        )
                        # Also test unweighted Euclidean CG when cand has non-uniform Dirichlet weights!
                        if cand == "Cand-Cart-R2-Central4-SBP" and "D" in bc:
                            e_cg = cart_helmholtz_cg(ops_1d, rhs, weights=None, tol=1e-13, max_iter=3000)
                            cg_info["euclidean_cg_iterations"] = e_cg["iterations"]
                            cg_info["euclidean_cg_status"] = e_cg["status"]
                            cg_info["euclidean_cg_rel_res"] = e_cg["true_relative_residual"]
                        cg_summary.append(
                            {
                                "case": case["id"],
                                "boundaries": bc,
                                "m": m,
                                "cells": cells,
                                **cg_info,
                            }
                        )

                    levels.append(
                        {
                            "m": m,
                            "cells": cells,
                            "error": err,
                            "exact_solve_rel_res": exact_res,
                            "axis_meta": metas,
                            **cg_info,
                        }
                    )

                ords = orders(errs)
                min_order = min(min_order, min(ords))
                row: dict[str, Any] = {
                    "case": case["id"],
                    "boundaries": bc,
                    "lengths": case["lengths"],
                    "diffusivity": case["diffusivity"],
                    "errors": errs,
                    "orders": ords,
                    "pass": all(o >= 1.9 for o in ords),
                    "levels": levels,
                }
                if cand == "Cand-Cart-R1-Baseline":
                    orig_row = next(
                        r for r in orig_c1_rows if r["case"] == case["id"] and r["boundaries"] == bc
                    )
                    disc = max(abs(a - b) for a, b in zip(errs, orig_row["errors"]))
                    assert disc <= ABS_MATCH_TOL, (case["id"], bc, disc)
                    max_orig_disc = max(max_orig_disc, disc)
                    row["native_error_max_discrepancy"] = disc
                rows.append(row)

        results[cand] = {
            "rows": rows,
            "min_order": min_order,
            "pass_count": sum(1 for r in rows if r["pass"]),
            "total_cases": len(rows),
            "all_pass": all(r["pass"] for r in rows),
            "cg_benchmarks": cg_summary,
        }
        if cand == "Cand-Cart-R1-Baseline":
            results[cand]["max_native_discrepancy_all_11_cases"] = max_orig_disc
    return results


def eval_reaction_c7(contract: dict[str, Any], orig_by_test: dict[str, Any]) -> dict[str, Any]:
    orig_c7_rows = orig_by_test["c7_reaction_truncation"]["rows"]
    cases_spec = contract["frozen_benchmarks_and_contracts"]["reaction_c7_truncation"]["cases"]

    def product_field(n: int, lengths: list[float], phase: float) -> tuple[np.ndarray, np.ndarray]:
        dims = len(lengths)
        factors, second = [], []
        for axis, length in enumerate(lengths):
            x = (np.arange(n, dtype=np.float64) + 0.5) * (length / n)
            angle = 2.0 * math.pi * x / length + phase
            s, c = np.sin(angle), np.cos(angle)
            sh = [1] * dims
            sh[axis] = n
            f = np.exp(s).reshape(sh)
            factors.append(f)
            second.append(((2.0 * math.pi / length) ** 2 * (c * c - s)).reshape(sh) * f)
        val = np.ones([n] * dims, dtype=np.float64)
        for f in factors:
            val = val * f
        lap = np.zeros_like(val)
        for axis in range(dims):
            term = np.broadcast_to(second[axis], val.shape).copy()
            for other in range(dims):
                if other != axis:
                    term *= factors[other]
            lap += term
        return val, lap

    def apply_periodic_lap(u: np.ndarray, lengths: list[float], radius: int) -> np.ndarray:
        out = np.zeros_like(u)
        for axis, length in enumerate(lengths):
            h = length / u.shape[axis]
            if radius == 1:
                out += (np.roll(u, 1, axis) - 2.0 * u + np.roll(u, -1, axis)) / (h * h)
            else:
                out += (
                    -np.roll(u, 2, axis)
                    + 16.0 * np.roll(u, 1, axis)
                    - 30.0 * u
                    + 16.0 * np.roll(u, -1, axis)
                    - np.roll(u, -2, axis)
                ) / (12.0 * h * h)
        return out

    # Note: on all-Periodic grids, Cand-Cart-R2-UniformW-Poly and Cand-Cart-R2-Central4-SBP are identical!
    out = {}
    for cand, radius in [
        ("Cand-Cart-R1-Baseline", 1),
        ("Cand-Cart-R2-UniformW-Poly", 2),
        ("Cand-Cart-R2-Central4-SBP", 2),
    ]:
        rows = []
        min_ord = float("inf")
        max_orig_disc = 0.0
        for case in cases_spec:
            model = case["model"]
            dims = case["dims"]
            lengths = case["lengths"]
            errs = []
            for n in case["ladder"]:
                a, la = product_field(n, lengths, 0.0)
                b, lb = product_field(n, lengths, 1.0)
                u, v, lu, lv = 0.3 * a, 0.2 * b, 0.3 * la, 0.2 * lb
                du = apply_periodic_lap(u, lengths, radius)
                dv = apply_periodic_lap(v, lengths, radius)
                if model == "GrayScott":
                    r1, r2 = -u * v * v + 0.04 * (1.0 - u), u * v * v - 0.1 * v
                    exact = [0.002 * lu + r1, 0.001 * lv + r2]
                    disc = [0.002 * du + r1, 0.001 * dv + r2]
                elif model == "Brusselator":
                    r1, r2 = 1.0 + u * u * v - 4.4 * u, 3.4 * u - u * u * v
                    exact = [r1 + 0.002 * lu, r2 + 0.004 * lv]
                    disc = [r1 + 0.002 * du, r2 + 0.004 * dv]
                elif model == "SineGordon":
                    exact = [v, 0.5 * lu - np.sin(u)]
                    disc = [v, 0.5 * du - np.sin(u)]
                else:  # AllenCahn
                    y = 0.5 * a - 0.6
                    exact = [0.005 * la + y - y * y * y]
                    disc = [0.01 * apply_periodic_lap(y, lengths, radius) + y - y * y * y]
                err = float(
                    max(np.max(np.abs(d - e)) for d, e in zip(disc, exact))
                    / max(np.max(np.abs(e)) for e in exact)
                )
                errs.append(err)
            ords = orders(errs)
            min_ord = min(min_ord, min(ords))
            row: dict[str, Any] = {
                "model": model,
                "dims": dims,
                "ladder": case["ladder"],
                "errors": errs,
                "orders": ords,
                "pass": all(o >= 1.9 for o in ords),
            }
            if cand == "Cand-Cart-R1-Baseline":
                orig_row = next(r for r in orig_c7_rows if r["model"] == model and r["dims"] == dims)
                disc_err = max(abs(a - b) for a, b in zip(errs, orig_row["errors"]))
                assert disc_err <= ABS_MATCH_TOL, (model, dims, disc_err)
                max_orig_disc = max(max_orig_disc, disc_err)
                row["native_error_max_discrepancy"] = disc_err
            rows.append(row)
        out[cand] = {
            "rows": rows,
            "min_order": min_ord,
            "pass_count": sum(1 for r in rows if r["pass"]),
            "total_cases": len(rows),
            "all_pass": all(r["pass"] for r in rows),
        }
        if cand == "Cand-Cart-R1-Baseline":
            out[cand]["max_native_discrepancy_all_5_cases"] = max_orig_disc
    return out


def eval_cartesian_axes_c3_c4_c5_c6(contract: dict[str, Any]) -> dict[str, Any]:
    """Evaluate conservation (c3), W-self-adjointness, spectral NSD, Gershgorin cert, JVP/CSC/FD, reaction JVP, and N<4 edge case."""
    small_grids = contract["frozen_benchmarks_and_contracts"]["secondary_structure_and_certificate_contracts"][
        "cartesian_small_grids_c4_c5_c6"
    ]
    c1_cases = contract["frozen_benchmarks_and_contracts"]["cartesian_c1_helmholtz"]["cases"]

    def make_cells(rule: str, m: int) -> list[int]:
        return {"[m]": [m], "[m, m]": [m, m], "[m, m, m]": [m, m, m], "[m, m, m/2]": [m, m, m // 2]}[rule]

    results = {}
    for cand, radius in [
        ("Cand-Cart-R1-Baseline", 1),
        ("Cand-Cart-R2-UniformW-Poly", 2),
        ("Cand-Cart-R2-Central4-SBP", 2),
    ]:
        # C3 conservation on closed BCs (using largest and smallest ladder levels to stay fast & exact)
        max_cons_defect = 0.0
        cons_rows = []
        for case in c1_cases:
            for bc in case["boundaries"]:
                if "D" in bc:
                    continue
                for m in case["ladder"]:
                    cells = make_cells(case["cells_rule"], m)
                    dims = len(cells)
                    built = [
                        cart_1d_operator(cand, cells[a], case["lengths"][a], case["diffusivity"][a], bc[a])
                        for a in range(dims)
                    ]
                    ops_1d = [b[0] for b in built]
                    ws_1d = [b[1] for b in built]
                    w_nd = cart_weights_nd(ws_1d)
                    n_total = int(np.prod(cells))
                    u_rand = (0.5 + lcg_stream(0x5EED_0000 + m, n_total)).reshape(cells, order="F")
                    u_smooth, _ = cart_manufactured(cells, case["lengths"], case["diffusivity"], bc)
                    # Compute abs-scale upper bound via |A_a| applied to |u|
                    abs_ops = [np.abs(A) for A in ops_1d]
                    for fname, u in [("random", u_rand), ("smooth", u_smooth)]:
                        lu = cart_apply_nd(ops_1d, u)
                        total = abs(neumaier_sum(w_nd * lu))
                        abs_lu = cart_apply_nd(abs_ops, np.abs(u))
                        scale = neumaier_sum(w_nd * abs_lu)
                        defect = total / scale
                        max_cons_defect = max(max_cons_defect, defect)
                        cons_rows.append(
                            {
                                "case": case["id"],
                                "boundaries": bc,
                                "m": m,
                                "field": fname,
                                "defect": defect,
                            }
                        )

        # C4/C5/C6 on all 10 small configurations from mol_cartesian_contracts.rs
        small_rows = []
        max_sym = 0.0
        max_eig_overall = -float("inf")
        max_gersh = -float("inf")
        max_csc_def = 0.0
        max_fd_def = 0.0
        all_uniform_w = True
        all_gersh_pass = True

        for cfg in small_grids:
            cells = cfg["cells"]
            lengths = cfg["lengths"]
            diff = cfg["diffusivity"]
            bcs = cfg["boundaries"]
            dims = len(cells)
            built = [cart_1d_operator(cand, cells[a], lengths[a], diff[a], bcs[a]) for a in range(dims)]
            ops_1d = [b[0] for b in built]
            ws_1d = [b[1] for b in built]
            w_nd = cart_weights_nd(ws_1d)
            w_flat = w_nd.ravel(order="F")
            n = len(w_flat)

            mat_csc = cart_assemble_csc(ops_1d)
            cert = certify_weighted_self_adjoint_python(mat_csc, w_flat)

            # Exact spectral max eigenvalue (sum of 1D max eigenvalues of W_a^{-1/2}(W_a A_a)W_a^{-1/2})
            max_eig_nd = 0.0
            for A, w in zip(ops_1d, ws_1d):
                sw = np.sqrt(w)
                Sym = 0.5 * (sw[:, None] * A * (1.0 / sw)[None, :] + (sw[:, None] * A * (1.0 / sw)[None, :]).T)
                max_eig_nd += float(np.linalg.eigvalsh(Sym)[-1])

            # JVP / CSC / FD checks matching mol_cartesian_contracts.rs
            stream = lcg_stream(17 + n, 2 * n)
            u_flat = 0.5 + stream[:n]
            v_flat = stream[n:] - 0.5
            u_arr = u_flat.reshape(cells, order="F")
            v_arr = v_flat.reshape(cells, order="F")
            jvp_flat = cart_apply_nd(ops_1d, v_arr).ravel(order="F")  # linear: jvp == apply(v)
            jv_csc = mat_csc @ v_flat
            abs_scale = float(np.max(np.abs(mat_csc) @ np.abs(v_flat)))
            csc_def = float(np.max(np.abs(jv_csc - jvp_flat)) / abs_scale)
            delta = 1e-6 * max(float(np.max(np.abs(u_flat))), 1.0) / float(np.max(np.abs(v_flat)))
            fp = cart_apply_nd(ops_1d, (u_flat + delta * v_flat).reshape(cells, order="F")).ravel(order="F")
            fm = cart_apply_nd(ops_1d, (u_flat - delta * v_flat).reshape(cells, order="F")).ravel(order="F")
            fd_def = float(np.max(np.abs((fp - fm) / (2.0 * delta) - jvp_flat)) / abs_scale)

            # Weight checks
            vol = float(np.prod(lengths))
            cell_vol = vol / float(n)
            weight_sum_err = abs(neumaier_sum(w_flat) - vol) / vol
            is_uniform_w = bool(np.allclose(w_flat, cell_vol, rtol=1e-14, atol=0.0))
            all_uniform_w = all_uniform_w and is_uniform_w
            all_gersh_pass = all_gersh_pass and cert["certify_weighted_self_adjoint_pass"]

            bw = csc_bandwidth(mat_csc)
            max_sym = max(max_sym, cert["symmetry_defect"])
            max_eig_overall = max(max_eig_overall, max_eig_nd)
            max_gersh = max(max_gersh, cert["gershgorin_dissipativity_margin"])
            max_csc_def = max(max_csc_def, csc_def)
            max_fd_def = max(max_fd_def, fd_def)

            small_rows.append(
                {
                    "cells": cells,
                    "boundaries": bcs,
                    "n": n,
                    "nnz": int(mat_csc.nnz),
                    "bandwidth": list(bw),
                    "weights_positive": bool(np.all(w_flat > 0.0)),
                    "weights_equal_cell_volume": is_uniform_w,
                    "weight_sum_rel_error": float(weight_sum_err),
                    "spectral_max_eigenvalue": float(max_eig_nd),
                    "spectral_nsd_pass": bool(max_eig_nd <= 1e-12 * sum(4.0 * d / (l / c) ** 2 for d, l, c in zip(diff, lengths, cells))),
                    "csc_relative_defect": csc_def,
                    "fd_relative_defect": fd_def,
                    **cert,
                }
            )

        # Reaction-diffusion nonlinear JVP/CSC/FD checks on the 4 grids from mol_reaction_contracts.rs
        rx_grids = [
            ([12, 10], ["P", "P"]),
            ([12, 10], ["N", "D"]),
            ([20], ["N"]),
            ([6, 5, 4], ["P", "N", "D"]),
        ]
        rx_max_csc = 0.0
        rx_max_fd = 0.0
        rx_all_uniform_w = True
        for cells, bcs in rx_grids:
            dims = len(cells)
            lengths = [1.0] * dims
            n_cells = int(np.prod(cells))
            built_unit = [cart_1d_operator(cand, cells[a], 1.0, 1.0, bcs[a]) for a in range(dims)]
            L_unit_ops = [b[0] for b in built_unit]
            ws_1d = [b[1] for b in built_unit]
            w_flat = cart_weights_nd(ws_1d).ravel(order="F")
            cell_vol = 1.0 / float(n_cells)
            if not bool(np.allclose(w_flat, cell_vol, rtol=1e-14, atol=0.0)):
                rx_all_uniform_w = False
            L_csc = cart_assemble_csc(L_unit_ops)

            for model in ("GrayScott", "Brusselator", "AllenCahn", "SineGordon"):
                sp = 1 if model == "AllenCahn" else 2
                n = sp * n_cells
                stream = lcg_stream(31 + n, 2 * n)
                u_vec = 0.2 + stream[:n]
                v_vec = stream[n:] - 0.5

                def eval_rhs(state: np.ndarray) -> np.ndarray:
                    if model == "AllenCahn":
                        return 1e-2 * (L_csc @ state) + state - state**3
                    a_s, b_s = state[0::2], state[1::2]
                    out_v = np.empty_like(state)
                    if model == "GrayScott":
                        uv2 = a_s * b_s * b_s
                        out_v[0::2] = 2e-3 * (L_csc @ a_s) - uv2 + 0.04 * (1.0 - a_s)
                        out_v[1::2] = 1e-3 * (L_csc @ b_s) + uv2 - 0.10 * b_s
                    elif model == "Brusselator":
                        u2v = a_s * a_s * b_s
                        out_v[0::2] = 1.0 + u2v - 4.4 * a_s + 2e-3 * (L_csc @ a_s)
                        out_v[1::2] = 3.4 * a_s - u2v + 4e-3 * (L_csc @ b_s)
                    else:  # SineGordon
                        out_v[0::2] = b_s
                        out_v[1::2] = 0.5 * (L_csc @ a_s) - np.sin(a_s)
                    return out_v

                # Analytic JVP and exact sparse Jacobian
                if model == "AllenCahn":
                    jvp = 1e-2 * (L_csc @ v_vec) + (1.0 - 3.0 * u_vec**2) * v_vec
                    J_csc = (1e-2 * L_csc + sparse.diags(1.0 - 3.0 * u_vec**2, format="csc")).tocsc()
                else:
                    a_s, b_s = u_vec[0::2], u_vec[1::2]
                    da, db = v_vec[0::2], v_vec[1::2]
                    jvp = np.empty_like(v_vec)
                    if model == "GrayScott":
                        j00, j01, j10, j11 = -b_s**2 - 0.04, -2.0 * a_s * b_s, b_s**2, 2.0 * a_s * b_s - 0.10
                        jvp[0::2] = 2e-3 * (L_csc @ da) + j00 * da + j01 * db
                        jvp[1::2] = 1e-3 * (L_csc @ db) + j10 * da + j11 * db
                        J00 = 2e-3 * L_csc + sparse.diags(j00, format="csc")
                        J01 = sparse.diags(j01, format="csc")
                        J10 = sparse.diags(j10, format="csc")
                        J11 = 1e-3 * L_csc + sparse.diags(j11, format="csc")
                    elif model == "Brusselator":
                        j00, j01, j10, j11 = 2.0 * a_s * b_s - 4.4, a_s**2, 3.4 - 2.0 * a_s * b_s, -(a_s**2)
                        jvp[0::2] = 2e-3 * (L_csc @ da) + j00 * da + j01 * db
                        jvp[1::2] = 4e-3 * (L_csc @ db) + j10 * da + j11 * db
                        J00 = 2e-3 * L_csc + sparse.diags(j00, format="csc")
                        J01 = sparse.diags(j01, format="csc")
                        J10 = sparse.diags(j10, format="csc")
                        J11 = 4e-3 * L_csc + sparse.diags(j11, format="csc")
                    else:  # SineGordon
                        jvp[0::2] = db
                        jvp[1::2] = 0.5 * (L_csc @ da) - np.cos(a_s) * da
                        J00 = sparse.csc_matrix((n_cells, n_cells))
                        J01 = sparse.eye(n_cells, format="csc")
                        J10 = 0.5 * L_csc - sparse.diags(np.cos(a_s), format="csc")
                        J11 = sparse.csc_matrix((n_cells, n_cells))
                    # Interleave block matrix into (u0, v0, u1, v1, ...) order
                    P_even = sparse.csc_matrix(
                        (np.ones(n_cells), (2 * np.arange(n_cells), np.arange(n_cells))), shape=(n, n_cells)
                    )
                    P_odd = sparse.csc_matrix(
                        (np.ones(n_cells), (2 * np.arange(n_cells) + 1, np.arange(n_cells))), shape=(n, n_cells)
                    )
                    J_csc = (
                        P_even @ J00 @ P_even.T
                        + P_even @ J01 @ P_odd.T
                        + P_odd @ J10 @ P_even.T
                        + P_odd @ J11 @ P_odd.T
                    ).tocsc()

                jv = J_csc @ v_vec
                scale = float(np.max(np.abs(J_csc) @ np.abs(v_vec)))
                csc_def = float(np.max(np.abs(jv - jvp)) / scale)
                delta = 1e-6 * max(float(np.max(np.abs(u_vec))), 1.0) / float(np.max(np.abs(v_vec)))
                fd = (eval_rhs(u_vec + delta * v_vec) - eval_rhs(u_vec - delta * v_vec)) / (2.0 * delta)
                fd_def = float(np.max(np.abs(fd - jvp)) / scale)
                rx_max_csc = max(rx_max_csc, csc_def)
                rx_max_fd = max(rx_max_fd, fd_def)

        # Check Dirichlet N in {2, 3, 4} edge cases explicitly
        dirichlet_small_n = []
        for n_test in [2, 3, 4]:
            A_d, w_d, meta_d = cart_1d_operator(cand, n_test, 0.5, 0.1, "D")
            sw = np.sqrt(w_d)
            Sym = 0.5 * (sw[:, None] * A_d * (1.0 / sw)[None, :] + (sw[:, None] * A_d * (1.0 / sw)[None, :]).T)
            eigs_d = np.linalg.eigvalsh(Sym)
            dirichlet_small_n.append(
                {
                    "n": n_test,
                    "fallback_used": meta_d["fallback_used"],
                    "note": meta_d["note"],
                    "max_eig": float(eigs_d[-1]),
                    "weights_positive": bool(np.all(w_d > 0.0)),
                    "weight_sum_rel_err": float(abs(np.sum(w_d) - 0.5) / 0.5),
                }
            )

        results[cand] = {
            "stencil_radius": radius,
            "interior_nnz_per_row_by_dim": {str(d): 1 + 2 * radius * d for d in (1, 2, 3)},
            "conservation_c3": {
                "max_defect": max_cons_defect,
                "pass_le_1e12": max_cons_defect <= 1e-12,
                "num_checks": len(cons_rows),
            },
            "weighted_self_adjointness_c4_c6": {
                "max_symmetry_defect": max_sym,
                "symmetry_pass_le_64eps": max_sym <= CERT_TOL,
                "max_spectral_eigenvalue": max_eig_overall,
                "spectral_nsd_pass": max_eig_overall <= 1e-12,
                "max_gershgorin_margin": max_gersh,
                "certify_weighted_self_adjoint_all_pass": all_gersh_pass,
                "all_weights_equal_cell_volume": all_uniform_w,
                "small_grid_rows": small_rows,
            },
            "jacobian_jvp_consistency": {
                "linear_max_csc_defect": max_csc_def,
                "linear_max_fd_defect": max_fd_def,
                "reaction_16_cases_max_csc_defect": rx_max_csc,
                "reaction_16_cases_max_fd_defect": rx_max_fd,
                "reaction_all_weights_equal_cell_volume": rx_all_uniform_w,
                "jvp_pass": (max_csc_def <= 1e-12 and max_fd_def <= 1e-6 and rx_max_csc <= 1e-12 and rx_max_fd <= 1e-6),
            },
            "dirichlet_small_n_edge_cases": dirichlet_small_n,
        }
    return results


# =============================================================================
# 4. SPHERE OPERATORS (Baseline, R1-SincScaled, R2-FV4) + PROOFS + 6 AXES
# =============================================================================


SPHERE_R = 2.0
SPHERE_D = 0.5
SPHERE_LADDER = [16, 32, 64, 128]

SPHERE_HARMONICS = [
    ("Y10", 1.0, lambda t, p: np.cos(t)),
    ("Y20", 2.0, lambda t, p: 1.5 * np.cos(t) ** 2 - 0.5),
    ("Y11", 1.0, lambda t, p: np.sin(t) * np.cos(p)),
    ("Y21", 2.0, lambda t, p: np.sin(t) * np.cos(t) * np.cos(p)),
    ("Y22", 2.0, lambda t, p: np.sin(t) ** 2 * np.cos(2.0 * p)),
]


def sphere_build_1d(
    candidate: str, nt: int, np_: int, radius: float = SPHERE_R, diff: float = SPHERE_D
) -> dict[str, Any]:
    dt = math.pi / nt
    dp = 2.0 * math.pi / np_
    theta = (np.arange(nt, dtype=np.float64) + 0.5) * dt
    sin_mid = np.sin(theta)
    areas = (radius * math.sin(0.5 * dt)) * (radius * dp) * (2.0 * sin_mid)

    S_th = np.zeros((nt, nt), dtype=np.float64)
    if candidate == "Cand-Sphere-R1-Baseline":
        for i in range(nt - 1):
            c1 = diff * math.sin((i + 1) * dt) * dp / dt
            S_th[i, i] -= c1
            S_th[i + 1, i + 1] -= c1
            S_th[i, i + 1] += c1
            S_th[i + 1, i] += c1
        az_rate = diff * (dt / (sin_mid * dp)) / areas
        az_radius = 1
        stencil_radius = 1
    elif candidate == "Cand-Sphere-R1-SincScaled":
        for i in range(nt - 1):
            c1 = diff * math.sin((i + 1) * dt) * dp / math.sin(dt)
            S_th[i, i] -= c1
            S_th[i + 1, i + 1] -= c1
            S_th[i, i + 1] += c1
            S_th[i + 1, i] += c1
        az_rate = diff * (dt / (sin_mid * dp)) / areas
        az_radius = 1
        stencil_radius = 1
    elif candidate == "Cand-Sphere-R2-FV4":
        pref = diff * dp * (2.0 * math.sin(0.5 * dt) / (dt * dt))
        c2 = np.zeros(max(nt - 2, 0), dtype=np.float64)
        for i in range(1, nt - 3):
            c2[i] = -(1.0 / 12.0) * pref * math.sin((i + 1.5) * dt)
        c1 = np.zeros(nt - 1, dtype=np.float64)
        for k in range(nt - 1):
            left_c2 = c2[k - 1] if (0 <= k - 1 < len(c2)) else 0.0
            right_c2 = c2[k] if (k < len(c2)) else 0.0
            if left_c2 != 0.0 and right_c2 != 0.0:
                c1[k] = (4.0 / 3.0) * pref * math.sin((k + 1) * dt)
            else:
                c1[k] = pref * math.sin((k + 1) * dt) - 2.0 * (left_c2 + right_c2)
        for k in range(nt - 1):
            S_th[k, k] -= c1[k]
            S_th[k + 1, k + 1] -= c1[k]
            S_th[k, k + 1] += c1[k]
            S_th[k + 1, k] += c1[k]
        for i in range(len(c2)):
            S_th[i, i] -= c2[i]
            S_th[i + 2, i + 2] -= c2[i]
            S_th[i, i + 2] += c2[i]
            S_th[i + 2, i] += c2[i]
        az_rate = diff / ((radius * radius) * (sin_mid**2) * (dp * dp))
        az_radius = 2
        stencil_radius = 2
    else:
        raise ValueError(candidate)

    L_th = S_th / areas[:, None]
    # 1D periodic azimuthal stencil matrix M_phi (dimensionless)
    M1 = np.zeros((np_, np_), dtype=np.float64)
    for j in range(np_):
        M1[j, j] -= 2.0
        M1[j, (j - 1) % np_] += 1.0
        M1[j, (j + 1) % np_] += 1.0
    M_phi = M1 if az_radius == 1 else (M1 - (M1 @ M1) / 12.0)

    return {
        "nt": nt,
        "np": np_,
        "dt": dt,
        "dp": dp,
        "theta": theta,
        "areas": areas,
        "S_th": S_th,
        "L_th": L_th,
        "az_rate": az_rate,
        "M_phi": M_phi,
        "az_radius": az_radius,
        "stencil_radius": stencil_radius,
    }


def sphere_apply_2d(op: dict[str, Any], u_2d: np.ndarray) -> np.ndarray:
    out = op["L_th"] @ u_2d
    if op["az_radius"] == 1:
        dphi = np.roll(u_2d, 1, axis=1) - 2.0 * u_2d + np.roll(u_2d, -1, axis=1)
    else:
        dphi = (
            -np.roll(u_2d, 2, axis=1)
            + 16.0 * np.roll(u_2d, 1, axis=1)
            - 30.0 * u_2d
            + 16.0 * np.roll(u_2d, -1, axis=1)
            - np.roll(u_2d, -2, axis=1)
        ) / 12.0
    return out + op["az_rate"][:, None] * dphi


def sphere_assemble_csc(op: dict[str, Any]) -> sparse.csc_matrix:
    """Assemble full CSC matrix in Rust longitude-fastest order: index = ring * np + j."""
    nt, np_ = op["nt"], op["np"]
    L_th_sp = sparse.csc_matrix(op["L_th"])
    I_phi = sparse.eye(np_, format="csc")
    meridional = sparse.kron(L_th_sp, I_phi, format="csc")
    D_az = sparse.diags(op["az_rate"], format="csc")
    M_phi_sp = sparse.csc_matrix(op["M_phi"])
    azimuthal = sparse.kron(D_az, M_phi_sp, format="csc")
    mat = (meridional + azimuthal).tocsc()
    mat.eliminate_zeros()
    return mat


def verify_sphere_r1_obstruction() -> dict[str, Any]:
    """Verify exact telescoping uniqueness of C_{k+1/2} on Y10 and closed-form Y20 residual."""
    nu = SPHERE_D / (SPHERE_R * SPHERE_R)
    rows = []
    max_c_rel_err = 0.0
    max_y20_closed_err = 0.0
    for nt in SPHERE_LADDER:
        np_ = 2 * nt
        dt = math.pi / nt
        dp = 2.0 * math.pi / np_
        theta = (np.arange(nt, dtype=np.float64) + 0.5) * dt
        z = np.cos(theta)
        areas = (SPHERE_R * math.sin(0.5 * dt)) * (SPHERE_R * dp) * (2.0 * np.sin(theta))
        # Unique face conductances forced by exactness on Y10 = cos(theta):
        # C_{k+1/2} = -2 * nu * sum_{i=0..k} (areas[i] * z[i]) / (z[k+1] - z[k])
        cum = np.cumsum(areas * z)[:-1]
        c_telescoped = -2.0 * nu * cum / (z[1:] - z[:-1])
        c_analytic = SPHERE_D * np.sin(np.arange(1, nt) * dt) * dp / math.sin(dt)
        c_rel_err = float(np.max(np.abs(c_telescoped - c_analytic) / c_analytic))
        max_c_rel_err = max(max_c_rel_err, c_rel_err)

        # Verify L_h^{sinc} Y20 == nu * [1.5(1+cos d) - 3(1+2cos d) z^2]
        op_sinc = sphere_build_1d("Cand-Sphere-R1-SincScaled", nt, np_)
        y20 = 1.5 * z**2 - 0.5
        ly20 = op_sinc["L_th"] @ y20
        closed_ly20 = nu * (1.5 * (1.0 + math.cos(dt)) - 3.0 * (1.0 + 2.0 * math.cos(dt)) * z**2)
        closed_res = 3.0 * nu * (math.sin(0.5 * dt) ** 2) * (4.0 * z**2 - 1.0)
        y20_closed_err = float(np.max(np.abs(ly20 - closed_ly20)))
        y20_res_err = float(np.max(np.abs((ly20 - (-6.0 * nu * y20)) - closed_res)))
        max_y20_closed_err = max(max_y20_closed_err, y20_closed_err, y20_res_err)

        band_mask = (theta >= math.pi / 6.0) & (theta <= 5.0 * math.pi / 6.0)
        first_deg = float(theta[band_mask][0] * 180.0 / math.pi)
        rows.append(
            {
                "nt": nt,
                "first_band_ring_deg": first_deg,
                "conductance_uniqueness_rel_err": c_rel_err,
                "y20_closed_form_max_abs_err": y20_closed_err,
                "y20_residual_formula_max_abs_err": y20_res_err,
            }
        )
    return {
        "theorem": "Any r=1 conservative area-weighted self-adjoint zonal flux operator exact on Y10=cos(theta) uniquely satisfies C_{k+1/2} = D*dphi*sin(theta_{k+1/2})/sin(dtheta) = C_base/sinc(dtheta), forcing L_h Y20 - (-6 nu Y20) = 3 nu sin^2(dtheta/2) (4 cos^2(theta) - 1), whose maximum on the moving sampled band [pi/6, 5*pi/6] yields order ~1.53 < 1.9.",
        "max_conductance_rel_err": max_c_rel_err,
        "max_y20_closed_form_abs_err": max_y20_closed_err,
        "levels": rows,
    }


def eval_sphere_all_candidates(
    contract: dict[str, Any], orig_by_test: dict[str, Any]
) -> dict[str, Any]:
    orig_rows = orig_by_test["c2_sphere_convergence"]["rows"]
    small_grids = contract["frozen_benchmarks_and_contracts"]["secondary_structure_and_certificate_contracts"][
        "sphere_small_grids_c4_c5_c6"
    ]
    out = {}

    for cand in ["Cand-Sphere-R1-Baseline", "Cand-Sphere-R1-SincScaled", "Cand-Sphere-R2-FV4"]:
        # 1. C2 convergence across all 5 harmonics
        harm_rows = []
        band_all_pass = True
        y11_pole_pass = True
        max_orig_disc = 0.0
        for name, ell, fn in SPHERE_HARMONICS:
            band_errs, pole_errs, l2_errs = [], [], []
            for nt in SPHERE_LADDER:
                np_ = 2 * nt
                op = sphere_build_1d(cand, nt, np_)
                t = op["theta"]
                p = (np.arange(np_, dtype=np.float64) + 0.5) * op["dp"]
                T, P = np.meshgrid(t, p, indexing="ij")
                y = fn(T, P)
                ly = sphere_apply_2d(op, y)
                lam = -SPHERE_D * ell * (ell + 1.0) / (SPHERE_R * SPHERE_R)
                scale = abs(lam) * float(np.max(np.abs(y)))
                e = np.abs(ly - lam * y) / scale
                band_mask = (t >= math.pi / 6.0) & (t <= 5.0 * math.pi / 6.0)
                band_errs.append(float(np.max(e[band_mask, :])))
                pole_errs.append(float(max(np.max(e[0, :]), np.max(e[-1, :]))))
                w2d = np.broadcast_to(op["areas"][:, None], y.shape)
                num = neumaier_sum(w2d * (ly - lam * y) ** 2)
                den = neumaier_sum(w2d * (lam * y) ** 2)
                l2_errs.append(math.sqrt(num / den))

            bo = orders(band_errs)
            po = orders(pole_errs)
            lo = orders(l2_errs)
            b_ok = all((not math.isnan(x)) and x >= 1.9 for x in bo)
            band_all_pass = band_all_pass and b_ok
            if name == "Y11":
                y11_pole_pass = all(0.8 <= x <= 1.2 for x in po)
            row: dict[str, Any] = {
                "mode": name,
                "degree": ell,
                "band_errors": band_errs,
                "band_orders": bo,
                "band_pass": b_ok,
                "pole_ring_errors": pole_errs,
                "pole_ring_orders": po,
                "weighted_l2_errors": l2_errs,
                "weighted_l2_orders": lo,
            }
            if cand == "Cand-Sphere-R1-Baseline":
                orig = next(r for r in orig_rows if r["mode"] == name)
                disc_b = max(abs(a - b) for a, b in zip(band_errs, orig["band_errors"]))
                disc_p = max(abs(a - b) for a, b in zip(pole_errs, orig["pole_ring_errors"]))
                disc_l = max(abs(a - b) for a, b in zip(l2_errs, orig["weighted_l2_errors"]))
                assert max(disc_b, disc_p, disc_l) <= ABS_MATCH_TOL, (name, disc_b, disc_p, disc_l)
                max_orig_disc = max(max_orig_disc, disc_b, disc_p, disc_l)
                row["native_max_discrepancy"] = max(disc_b, disc_p, disc_l)
            harm_rows.append(row)

        # 2. C3 conservation across SPHERE_LADDER
        max_cons_defect = 0.0
        for nt in SPHERE_LADDER:
            np_ = 2 * nt
            op = sphere_build_1d(cand, nt, np_)
            n = nt * np_
            u_rand = (0.5 + lcg_stream(0x5BEA_0000 + nt, n)).reshape((nt, np_))
            t = op["theta"]
            p = (np.arange(np_, dtype=np.float64) + 0.5) * op["dp"]
            T, P = np.meshgrid(t, p, indexing="ij")
            u_smooth = (
                1.0
                + (1.5 * np.cos(T) ** 2 - 0.5)
                + 0.5 * np.sin(T) * np.cos(P)
                + 0.25 * (np.sin(T) ** 2) * np.cos(2.0 * P)
            )
            w2d = np.broadcast_to(op["areas"][:, None], (nt, np_))
            abs_L_th = np.abs(op["L_th"])
            abs_M_phi = np.abs(op["M_phi"])
            for u in (u_rand, u_smooth):
                lu = sphere_apply_2d(op, u)
                total = abs(neumaier_sum(w2d * lu))
                # Upper bound from |J| |u| using exact diagonal-offdiag split
                abs_u = np.abs(u)
                # exact |L| |u| on off-diags + diag:
                # L_ij = L_th[i,k]*delta_{j,l} + az_rate[i]*M_phi[j,l]*delta_{i,k}
                # Diagonal entry is L_th[i,i] + az_rate[i]*M_phi[j,j] (both negative, so |sum| = sum|.|)
                abs_lu = abs_L_th @ abs_u + op["az_rate"][:, None] * (abs_u @ abs_M_phi.T)
                scale = neumaier_sum(w2d * abs_lu)
                max_cons_defect = max(max_cons_defect, total / scale)

        # 3. C4/C5/C6 on small grids (8,16), (5,7), (4,2) + spectral NSD up to nt=64
        small_rows = []
        max_sym = 0.0
        max_eig_overall = -float("inf")
        max_gersh = -float("inf")
        max_csc_def = 0.0
        max_fd_def = 0.0
        all_gersh_pass = True

        for nt, np_ in small_grids:
            op = sphere_build_1d(cand, nt, np_)
            n = nt * np_
            w_flat = np.repeat(op["areas"], np_)
            mat_csc = sphere_assemble_csc(op)
            cert = certify_weighted_self_adjoint_python(mat_csc, w_flat)

            # Exact full-matrix spectral check via W^{1/2} L W^{-1/2}
            sw = np.sqrt(w_flat)
            Sym_full = (sparse.diags(sw) @ mat_csc @ sparse.diags(1.0 / sw)).toarray()
            Sym_full = 0.5 * (Sym_full + Sym_full.T)
            eigs = np.linalg.eigvalsh(Sym_full)
            max_eig = float(eigs[-1])
            second_eig = float(eigs[-2])

            stream = lcg_stream(99 + n, 2 * n)
            u_flat = 0.5 + stream[:n]
            v_flat = stream[n:] - 0.5
            jvp_flat = sphere_apply_2d(op, v_flat.reshape((nt, np_))).ravel()
            jv_csc = mat_csc @ v_flat
            abs_scale = float(np.max(np.abs(mat_csc) @ np.abs(v_flat)))
            csc_def = float(np.max(np.abs(jv_csc - jvp_flat)) / abs_scale)
            delta = 1e-6 * max(float(np.max(np.abs(u_flat))), 1.0) / float(np.max(np.abs(v_flat)))
            fp = sphere_apply_2d(op, (u_flat + delta * v_flat).reshape((nt, np_))).ravel()
            fm = sphere_apply_2d(op, (u_flat - delta * v_flat).reshape((nt, np_))).ravel()
            fd_def = float(np.max(np.abs((fp - fm) / (2.0 * delta) - jvp_flat)) / abs_scale)

            area_exact = 4.0 * math.pi * SPHERE_R * SPHERE_R
            weight_err = abs(neumaier_sum(w_flat) - area_exact) / area_exact
            const_max = float(np.max(np.abs(sphere_apply_2d(op, np.ones((nt, np_))))))
            bw = csc_bandwidth(mat_csc)

            max_sym = max(max_sym, cert["symmetry_defect"])
            max_eig_overall = max(max_eig_overall, max_eig)
            max_gersh = max(max_gersh, cert["gershgorin_dissipativity_margin"])
            max_csc_def = max(max_csc_def, csc_def)
            max_fd_def = max(max_fd_def, fd_def)
            all_gersh_pass = all_gersh_pass and cert["certify_weighted_self_adjoint_pass"]

            small_rows.append(
                {
                    "rings": nt,
                    "longitudes": np_,
                    "n": n,
                    "nnz": int(mat_csc.nnz),
                    "bandwidth": list(bw),
                    "weight_sum_rel_err": float(weight_err),
                    "constant_mode_max": const_max,
                    "spectral_max_eigenvalue": max_eig,
                    "spectral_second_eigenvalue": second_eig,
                    "csc_relative_defect": csc_def,
                    "fd_relative_defect": fd_def,
                    **cert,
                }
            )

        # Also check meridional spectral NSD and Gershgorin margin across SPHERE_LADDER [16, 32, 64, 128]
        ladder_spectral = []
        for nt in SPHERE_LADDER:
            op = sphere_build_1d(cand, nt, 2 * nt)
            inv_sw = 1.0 / np.sqrt(op["areas"])
            Sym_th = inv_sw[:, None] * op["S_th"] * inv_sw[None, :]
            Sym_th = 0.5 * (Sym_th + Sym_th.T)
            eigs_th = np.linalg.eigvalsh(Sym_th)
            # Full-operator Gershgorin margin (ring i has azimuth M_phi + S_th)
            # Worst row margin on S_full = S_th (meridional) + A_i * az_rate[i] * M_phi (azimuthal)
            # Since diag(S_th) < 0 and diag(M_phi) < 0, S_ii = S_th[i,i] + A_i * az_rate[i] * M_phi[0,0]
            # and off_i = sum_{k!=i} |S_th[i,k]| + A_i * az_rate[i] * sum_{l!=0} |M_phi[0,l]|
            diag_th = np.diag(op["S_th"])
            off_th = np.sum(np.abs(op["S_th"]), axis=1) - np.abs(diag_th)
            m_diag = float(op["M_phi"][0, 0])
            m_off = float(np.sum(np.abs(op["M_phi"][0, :])) - abs(m_diag))
            az_w = op["areas"] * op["az_rate"]
            s_diag = diag_th + az_w * m_diag
            s_off = off_th + az_w * m_off
            margins = (s_diag + s_off) / (np.abs(s_diag) + s_off)
            # Exact nnz for nt x (2*nt)
            nnz_th = int(np.count_nonzero(op["S_th"]))
            nnz_phi_off = int(np.count_nonzero(op["M_phi"][0, 1:]))
            total_nnz = (2 * nt) * (nnz_th + nt * nnz_phi_off)
            ladder_spectral.append(
                {
                    "nt": nt,
                    "np": 2 * nt,
                    "meridional_max_eig": float(eigs_th[-1]),
                    "meridional_second_eig": float(eigs_th[-2]),
                    "full_gershgorin_margin": float(np.max(margins)),
                    "total_csc_nnz": total_nnz,
                    "mean_nnz_per_row": float(total_nnz) / float(nt * 2 * nt),
                }
            )
            max_gersh = max(max_gersh, float(np.max(margins)))
            all_gersh_pass = all_gersh_pass and (float(np.max(margins)) <= CERT_TOL)

        # 4. Sphere Helmholtz W-weighted CG benchmark on nt=16, 32 (cost axis)
        sphere_cg_rows = []
        for nt in (16, 32):
            np_ = 2 * nt
            op = sphere_build_1d(cand, nt, np_)
            t = op["theta"]
            p = (np.arange(np_, dtype=np.float64) + 0.5) * op["dp"]
            T, P = np.meshgrid(t, p, indexing="ij")
            u_exact = 1.0 + (1.5 * np.cos(T) ** 2 - 0.5) + 0.5 * np.sin(T) * np.cos(P) + 0.25 * (np.sin(T) ** 2) * np.cos(2.0 * P)
            # Exact Laplacian of u_exact
            nu = SPHERE_D / (SPHERE_R * SPHERE_R)
            lap_exact = (
                -6.0 * nu * (1.5 * np.cos(T) ** 2 - 0.5)
                - 2.0 * nu * (0.5 * np.sin(T) * np.cos(P))
                - 6.0 * nu * (0.25 * (np.sin(T) ** 2) * np.cos(2.0 * P))
            )
            rhs = u_exact - lap_exact
            w2d = np.broadcast_to(op["areas"][:, None], (nt, np_))
            # Unpreconditioned W-weighted CG
            dot = lambda a, b: float(np.sum(w2d * a * b))
            fnorm = math.sqrt(dot(rhs, rhs))
            x = np.zeros_like(rhs)
            r = rhs.copy()
            pv = r.copy()
            rr = dot(r, r)
            iters = 0
            for it in range(1, 5000):
                iters = it
                ap = pv - sphere_apply_2d(op, pv)
                alpha = rr / dot(pv, ap)
                x = x + alpha * pv
                r = r - alpha * ap
                nxt = dot(r, r)
                if math.sqrt(nxt) <= 1e-13 * fnorm:
                    break
                pv = r + (nxt / rr) * pv
                rr = nxt
            true_r = x - sphere_apply_2d(op, x) - rhs
            sphere_cg_rows.append(
                {
                    "nt": nt,
                    "np": np_,
                    "unpreconditioned_w_cg_iterations": iters,
                    "true_relative_residual": float(math.sqrt(dot(true_r, true_r)) / fnorm),
                    "solution_rel_error": float(np.max(np.abs(x - u_exact)) / np.max(np.abs(u_exact))),
                }
            )

        out[cand] = {
            "stencil_radius": 1 if "R1" in cand else 2,
            "interior_nnz_per_row": 5 if "R1" in cand else 9,
            "c2_harmonics": {
                "rows": harm_rows,
                "band_all_pass": band_all_pass,
                "y11_pole_first_order_pass": y11_pole_pass,
            },
            "conservation_c3": {
                "max_defect": max_cons_defect,
                "pass_le_1e12": max_cons_defect <= 1e-12,
            },
            "weighted_self_adjointness_c4_c6": {
                "max_symmetry_defect": max_sym,
                "symmetry_pass_le_64eps": max_sym <= CERT_TOL,
                "max_spectral_eigenvalue_small_grids": max_eig_overall,
                "spectral_nsd_pass": max_eig_overall <= 1e-12,
                "max_gershgorin_margin": max_gersh,
                "certify_weighted_self_adjoint_all_pass": all_gersh_pass,
                "small_grid_rows": small_rows,
                "ladder_spectral_rows": ladder_spectral,
            },
            "jacobian_jvp_consistency": {
                "max_csc_defect": max_csc_def,
                "max_fd_defect": max_fd_def,
                "jvp_pass": (max_csc_def <= 1e-12 and max_fd_def <= 1e-6),
            },
            "helmholtz_w_cg_benchmark": sphere_cg_rows,
        }
        if cand == "Cand-Sphere-R1-Baseline":
            out[cand]["c2_harmonics"]["max_native_discrepancy_all_5_modes"] = max_orig_disc
    return out


# =============================================================================
# 5. COST MODEL & LINE-PRECONDITIONER SPECTRAL AUDIT (AXIS 6)
# =============================================================================


def eval_cost_and_line_preconditioner() -> dict[str, Any]:
    """Analytic FLOP ratios (tridiagonal vs pentadiagonal, matvec) + empirical preconditioned condition numbers."""
    # Exact FLOPs per unknown per line (matching src/mol/line.rs for tridiagonal):
    line_flops = {
        "nonperiodic_tridiagonal_thomas": {"factor_flops_per_unknown": 4, "solve_flops_per_unknown": 5},
        "nonperiodic_pentadiagonal_lu": {
            "factor_flops_per_unknown": 11,
            "solve_flops_per_unknown": 9,
            "factor_ratio_vs_tri": 11.0 / 4.0,
            "solve_ratio_vs_tri": 9.0 / 5.0,
        },
        "periodic_cyclic_tridiagonal_sherman_morrison": {"factor_flops_per_unknown": 9, "solve_flops_per_unknown": 7},
        "periodic_cyclic_pentadiagonal_woodbury_rank2": {
            "factor_flops_per_unknown": 29,
            "solve_flops_per_unknown": 13,
            "factor_ratio_vs_cyclic_tri": 29.0 / 9.0,
            "solve_ratio_vs_cyclic_tri": 13.0 / 7.0,
        },
    }

    matvec_cost = {}
    for label, nnz_r1, nnz_r2 in [
        ("Cartesian_1D", 3, 5),
        ("Cartesian_2D", 5, 9),
        ("Cartesian_3D", 7, 13),
        ("Sphere_2D", 5, 9),
    ]:
        matvec_cost[label] = {
            "r1_interior_nnz": nnz_r1,
            "r2_interior_nnz": nnz_r2,
            "nnz_ratio_r2_over_r1": nnz_r2 / nnz_r1,
            "r1_general_spmv_flops": 2 * nnz_r1 - 1,
            "r2_general_spmv_flops": 2 * nnz_r2 - 1,
            "spmv_flop_ratio_r2_over_r1": (2 * nnz_r2 - 1) / (2 * nnz_r1 - 1),
        }

    # Empirical line-preconditioner quality: if existing LineTridiagonalPreconditioner (drops i+/-2)
    # is used on a 1D/line stage matrix W = s*I - L_r2 vs exact Pentadiagonal line solve!
    # Dropping +1/(12 h^2) off-diagonals leaves row sum s - D/(6 h^2), so M_tri becomes INDEFINITE
    # whenever shift s < D/(6 h^2)!
    precond_checks = []
    for label, n, bc, shift in [
        ("1D-P-n64-s1", 64, "P", 1.0),
        ("1D-P-n64-s100", 64, "P", 100.0),
        ("1D-P-n64-s1000_above_crit", 64, "P", 1000.0),
        ("1D-D-n64-s1", 64, "D", 1.0),
        ("1D-N-n64-s1", 64, "N", 1.0),
    ]:
        A_r2, _, _ = cart_1d_operator("Cand-Cart-R2-Central4-SBP", n, 1.0, 1.0, bc)
        W_mat = shift * np.eye(n) - A_r2
        # Build tridiagonal truncation M_tri keeping ONLY diagonal + i+/-1 (and cyclic corners if P)
        M_tri = np.zeros_like(W_mat)
        for i in range(n):
            M_tri[i, i] = W_mat[i, i]
            if i > 0:
                M_tri[i, i - 1] = W_mat[i, i - 1]
            elif bc == "P":
                M_tri[i, n - 1] = W_mat[i, n - 1]
            if i + 1 < n:
                M_tri[i, i + 1] = W_mat[i, i + 1]
            elif bc == "P":
                M_tri[i, 0] = W_mat[i, 0]
        crit_shift = (1.0 * n * n) / 6.0  # D / (6 h^2)
        m_tri_eigs = np.linalg.eigvals(M_tri).real
        m_tri_min_eig = float(np.min(m_tri_eigs))
        m_tri_indef = bool(m_tri_min_eig <= 0.0)
        eigs_pre = np.linalg.eigvals(np.linalg.solve(M_tri, W_mat)).real
        min_pre = float(np.min(eigs_pre))
        max_pre = float(np.max(eigs_pre))
        cond_pre = (max_pre / min_pre) if min_pre > 0.0 else None
        precond_checks.append(
            {
                "case": label,
                "shift": shift,
                "critical_shift_D_over_6h2": crit_shift,
                "M_tri_min_eig": m_tri_min_eig,
                "M_tri_is_indefinite": m_tri_indef,
                "min_eig_Mtri_inv_W": min_pre,
                "max_eig_Mtri_inv_W": max_pre,
                "cond_Mtri_inv_W_if_spd": cond_pre,
                "cond_Mpenta_inv_W": 1.0,
                "note": (
                    "INDEFINITE: dropping +1/(12 h^2) entries makes M_tri lose diagonal dominance for s < D/(6 h^2) (min eig ~ s - D/(6 h^2) < 0); unsafe as Thomas preconditioner."
                    if m_tri_indef
                    else "SPD (s > D/(6 h^2)), but still requires pentadiagonal for exact 1D line solve and loses robustness at moderate/small shifts."
                ),
            }
        )

    # Also compare full-grid CSC nnz on largest benchmark grids
    csc_storage_ratios = {}
    for label, cells, bcs in [
        ("Cart_2D_128x128_PP", [128, 128], ["P", "P"]),
        ("Cart_3D_32x32x32_PPP", [32, 32, 32], ["P", "P", "P"]),
        ("Cart_3D_aniso_32x32x16_PND", [32, 32, 16], ["P", "N", "D"]),
    ]:
        # Analytic exact CSC nnz from 1D nnz counts:
        # For Kronecker sum of 1D matrices with diagonal always present:
        # total_nnz = N_cells * (1 + sum_a (nnz_a / n_a - 1))
        n_total = int(np.prod(cells))
        nnz_r1 = 1.0
        nnz_r2 = 1.0
        for c, b in zip(cells, bcs):
            A1, _, _ = cart_1d_operator("Cand-Cart-R1-Baseline", c, 1.0, 1.0, b)
            A2, _, _ = cart_1d_operator("Cand-Cart-R2-Central4-SBP", c, 1.0, 1.0, b)
            nnz_r1 += (np.count_nonzero(A1) / c) - 1.0
            nnz_r2 += (np.count_nonzero(A2) / c) - 1.0
        csc_storage_ratios[label] = {
            "n_cells": n_total,
            "r1_total_nnz": int(round(n_total * nnz_r1)),
            "r2_total_nnz": int(round(n_total * nnz_r2)),
            "nnz_ratio_r2_over_r1": float(nnz_r2 / nnz_r1),
        }

    # Sphere 128x256 CSC nnz
    op_s1 = sphere_build_1d("Cand-Sphere-R1-Baseline", 128, 256)
    op_s2 = sphere_build_1d("Cand-Sphere-R2-FV4", 128, 256)
    s1_nnz = 256 * (int(np.count_nonzero(op_s1["S_th"])) + 128 * int(np.count_nonzero(op_s1["M_phi"][0, 1:])))
    s2_nnz = 256 * (int(np.count_nonzero(op_s2["S_th"])) + 128 * int(np.count_nonzero(op_s2["M_phi"][0, 1:])))
    csc_storage_ratios["Sphere_128x256"] = {
        "n_cells": 128 * 256,
        "r1_total_nnz": s1_nnz,
        "r2_total_nnz": s2_nnz,
        "nnz_ratio_r2_over_r1": float(s2_nnz / s1_nnz),
    }

    return {
        "line_solver_flops": line_flops,
        "matvec_cost_per_cell": matvec_cost,
        "csc_storage_ratios": csc_storage_ratios,
        "line_tridiagonal_vs_pentadiagonal_on_r2": precond_checks,
        "analytic_cg_condition_ratio_periodic": {
            "r1_max_1d_eig_over_rate": 4.0,
            "r2_max_1d_eig_over_rate": 16.0 / 3.0,
            "kappa_ratio_r2_over_r1": 4.0 / 3.0,
            "asymptotic_cg_iter_ratio_sqrt_kappa": math.sqrt(4.0 / 3.0),
        },
    }


def main() -> None:
    t0 = time.perf_counter()
    contract = json.loads(CONTRACT_PATH.read_text(encoding="utf-8"))
    orig_obs = json.loads(ORIGINAL_OBS_PATH.read_text(encoding="utf-8"))
    orig_by_test = {r["test"]: r["data"] for r in orig_obs["records"]}

    cart_uniqueness = verify_cartesian_spectral_uniqueness()
    c1_secondary = eval_c1_secondary_all_candidates(contract)
    cart_c1 = eval_cartesian_c1_and_cost(contract, orig_by_test)
    rx_c7 = eval_reaction_c7(contract, orig_by_test)
    cart_axes = eval_cartesian_axes_c3_c4_c5_c6(contract)
    sphere_obstruction = verify_sphere_r1_obstruction()
    sphere_eval = eval_sphere_all_candidates(contract, orig_by_test)
    cost_audit = eval_cost_and_line_preconditioner()

    elapsed = time.perf_counter() - t0

    # Assemble concise 6-axis comparison summary across all 6 candidates
    summary_table = {
        "Cand-Cart-R1-Baseline": {
            "frozen_c1_helmholtz_all_pass": cart_c1["Cand-Cart-R1-Baseline"]["all_pass"],
            "frozen_c1_min_order": cart_c1["Cand-Cart-R1-Baseline"]["min_order"],
            "frozen_c7_reaction_all_pass": rx_c7["Cand-Cart-R1-Baseline"]["all_pass"],
            "frozen_c7_min_order": rx_c7["Cand-Cart-R1-Baseline"]["min_order"],
            "c1_secondary_pass": c1_secondary["Cand-Cart-R1-Baseline"]["pass"],
            "conservation_max_defect": cart_axes["Cand-Cart-R1-Baseline"]["conservation_c3"]["max_defect"],
            "weighted_symmetry_max_defect": cart_axes["Cand-Cart-R1-Baseline"]["weighted_self_adjointness_c4_c6"]["max_symmetry_defect"],
            "spectral_nsd_pass": cart_axes["Cand-Cart-R1-Baseline"]["weighted_self_adjointness_c4_c6"]["spectral_nsd_pass"],
            "certify_weighted_self_adjoint_gershgorin_pass": cart_axes["Cand-Cart-R1-Baseline"]["weighted_self_adjointness_c4_c6"]["certify_weighted_self_adjoint_all_pass"],
            "uniform_cell_volume_weights": cart_axes["Cand-Cart-R1-Baseline"]["weighted_self_adjointness_c4_c6"]["all_weights_equal_cell_volume"],
            "jvp_csc_fd_pass": cart_axes["Cand-Cart-R1-Baseline"]["jacobian_jvp_consistency"]["jvp_pass"],
            "stencil_radius": 1,
            "shipped_mol_gate_status": "FAIL (frozen c1 min 1.784948, frozen c7 min 1.332808)",
        },
        "Cand-Cart-R2-UniformW-Poly": {
            "frozen_c1_helmholtz_all_pass": cart_c1["Cand-Cart-R2-UniformW-Poly"]["all_pass"],
            "frozen_c1_min_order": cart_c1["Cand-Cart-R2-UniformW-Poly"]["min_order"],
            "frozen_c7_reaction_all_pass": rx_c7["Cand-Cart-R2-UniformW-Poly"]["all_pass"],
            "frozen_c7_min_order": rx_c7["Cand-Cart-R2-UniformW-Poly"]["min_order"],
            "c1_secondary_pass": c1_secondary["Cand-Cart-R2-UniformW-Poly"]["pass"],
            "conservation_max_defect": cart_axes["Cand-Cart-R2-UniformW-Poly"]["conservation_c3"]["max_defect"],
            "weighted_symmetry_max_defect": cart_axes["Cand-Cart-R2-UniformW-Poly"]["weighted_self_adjointness_c4_c6"]["max_symmetry_defect"],
            "spectral_nsd_pass": cart_axes["Cand-Cart-R2-UniformW-Poly"]["weighted_self_adjointness_c4_c6"]["spectral_nsd_pass"],
            "certify_weighted_self_adjoint_gershgorin_pass": cart_axes["Cand-Cart-R2-UniformW-Poly"]["weighted_self_adjointness_c4_c6"]["certify_weighted_self_adjoint_all_pass"],
            "uniform_cell_volume_weights": cart_axes["Cand-Cart-R2-UniformW-Poly"]["weighted_self_adjointness_c4_c6"]["all_weights_equal_cell_volume"],
            "jvp_csc_fd_pass": cart_axes["Cand-Cart-R2-UniformW-Poly"]["jacobian_jvp_consistency"]["jvp_pass"],
            "stencil_radius": 2,
            "note": "Passes 3D PPP and all c7, but STILL FAILS c1 3D-anisotropic-box [P,N,D] (1.8414 < 1.9) due to proven uniform-W Dirichlet Green obstruction.",
        },
        "Cand-Cart-R2-Central4-SBP": {
            "frozen_c1_helmholtz_all_pass": cart_c1["Cand-Cart-R2-Central4-SBP"]["all_pass"],
            "frozen_c1_min_order": cart_c1["Cand-Cart-R2-Central4-SBP"]["min_order"],
            "frozen_c7_reaction_all_pass": rx_c7["Cand-Cart-R2-Central4-SBP"]["all_pass"],
            "frozen_c7_min_order": rx_c7["Cand-Cart-R2-Central4-SBP"]["min_order"],
            "c1_secondary_pass": c1_secondary["Cand-Cart-R2-Central4-SBP"]["pass"],
            "conservation_max_defect": cart_axes["Cand-Cart-R2-Central4-SBP"]["conservation_c3"]["max_defect"],
            "weighted_symmetry_max_defect": cart_axes["Cand-Cart-R2-Central4-SBP"]["weighted_self_adjointness_c4_c6"]["max_symmetry_defect"],
            "spectral_nsd_pass": cart_axes["Cand-Cart-R2-Central4-SBP"]["weighted_self_adjointness_c4_c6"]["spectral_nsd_pass"],
            "certify_weighted_self_adjoint_gershgorin_pass": cart_axes["Cand-Cart-R2-Central4-SBP"]["weighted_self_adjointness_c4_c6"]["certify_weighted_self_adjoint_all_pass"],
            "uniform_cell_volume_weights": cart_axes["Cand-Cart-R2-Central4-SBP"]["weighted_self_adjointness_c4_c6"]["all_weights_equal_cell_volume"],
            "jvp_csc_fd_pass": cart_axes["Cand-Cart-R2-Central4-SBP"]["jacobian_jvp_consistency"]["jvp_pass"],
            "stencil_radius": 2,
            "secondary_incompatibilities": [
                "c1_secondary hardcoded 3-point eigenvalues (-4 sin^2(theta/2)) fail by ~1e-2 >> 1e-10",
                "c4_c5_c6 stencil_radius == 1 assertion fails (r = 2)",
                "certify_weighted_self_adjoint Gershgorin row-dominance check fails (margin +0.0625 interior, up to +0.08824 = 3/34 on Dirichlet SBP row 1 > 64*eps) despite true spectral NSD",
                "DirichletZero SBP weights (25/24, 23/24) are non-uniform: breaks Euclidean CG symmetry in helmholtz_cg (needs W-weighted CG) and reaction c4_c5_c6 `*w == grid.cell_volume()` check",
                "DirichletZero SBP requires N >= 4 (N in {2,3} falls back to uniform-W polynomial)",
                "LineTridiagonalPreconditioner drops i+/-2 (+1/(12 h^2)) couplings and becomes INDEFINITE for shift s < D/(6 h^2); exact line solve requires pentadiagonal (2.75x-3.22x factor FLOPs, 1.80x-1.86x solve FLOPs)",
            ],
        },
        "Cand-Sphere-R1-Baseline": {
            "frozen_c2_band_all_pass": sphere_eval["Cand-Sphere-R1-Baseline"]["c2_harmonics"]["band_all_pass"],
            "frozen_c2_y11_pole_pass": sphere_eval["Cand-Sphere-R1-Baseline"]["c2_harmonics"]["y11_pole_first_order_pass"],
            "conservation_max_defect": sphere_eval["Cand-Sphere-R1-Baseline"]["conservation_c3"]["max_defect"],
            "weighted_symmetry_max_defect": sphere_eval["Cand-Sphere-R1-Baseline"]["weighted_self_adjointness_c4_c6"]["max_symmetry_defect"],
            "spectral_nsd_pass": sphere_eval["Cand-Sphere-R1-Baseline"]["weighted_self_adjointness_c4_c6"]["spectral_nsd_pass"],
            "certify_weighted_self_adjoint_gershgorin_pass": sphere_eval["Cand-Sphere-R1-Baseline"]["weighted_self_adjointness_c4_c6"]["certify_weighted_self_adjoint_all_pass"],
            "jvp_csc_fd_pass": sphere_eval["Cand-Sphere-R1-Baseline"]["jacobian_jvp_consistency"]["jvp_pass"],
            "stencil_radius": 1,
            "shipped_mol_gate_status": "FAIL (frozen Y10 1.853106, Y20 1.489467 and 1.896228)",
        },
        "Cand-Sphere-R1-SincScaled": {
            "frozen_c2_band_all_pass": sphere_eval["Cand-Sphere-R1-SincScaled"]["c2_harmonics"]["band_all_pass"],
            "frozen_c2_y11_pole_pass": sphere_eval["Cand-Sphere-R1-SincScaled"]["c2_harmonics"]["y11_pole_first_order_pass"],
            "conservation_max_defect": sphere_eval["Cand-Sphere-R1-SincScaled"]["conservation_c3"]["max_defect"],
            "weighted_symmetry_max_defect": sphere_eval["Cand-Sphere-R1-SincScaled"]["weighted_self_adjointness_c4_c6"]["max_symmetry_defect"],
            "spectral_nsd_pass": sphere_eval["Cand-Sphere-R1-SincScaled"]["weighted_self_adjointness_c4_c6"]["spectral_nsd_pass"],
            "certify_weighted_self_adjoint_gershgorin_pass": sphere_eval["Cand-Sphere-R1-SincScaled"]["weighted_self_adjointness_c4_c6"]["certify_weighted_self_adjoint_all_pass"],
            "jvp_csc_fd_pass": sphere_eval["Cand-Sphere-R1-SincScaled"]["jacobian_jvp_consistency"]["jvp_pass"],
            "stencil_radius": 1,
            "note": "Exact on Y10 (~1e-14 roundoff noise, hence negative apparent log2 ratio), STILL FAILS Y20 (1.529384 < 1.9) and Y11 (1.701383 < 1.9); proves r=1 face-conductance obstruction.",
        },
        "Cand-Sphere-R2-FV4": {
            "frozen_c2_band_all_pass": sphere_eval["Cand-Sphere-R2-FV4"]["c2_harmonics"]["band_all_pass"],
            "frozen_c2_y11_pole_pass": sphere_eval["Cand-Sphere-R2-FV4"]["c2_harmonics"]["y11_pole_first_order_pass"],
            "conservation_max_defect": sphere_eval["Cand-Sphere-R2-FV4"]["conservation_c3"]["max_defect"],
            "weighted_symmetry_max_defect": sphere_eval["Cand-Sphere-R2-FV4"]["weighted_self_adjointness_c4_c6"]["max_symmetry_defect"],
            "spectral_nsd_pass": sphere_eval["Cand-Sphere-R2-FV4"]["weighted_self_adjointness_c4_c6"]["spectral_nsd_pass"],
            "certify_weighted_self_adjoint_gershgorin_pass": sphere_eval["Cand-Sphere-R2-FV4"]["weighted_self_adjointness_c4_c6"]["certify_weighted_self_adjoint_all_pass"],
            "jvp_csc_fd_pass": sphere_eval["Cand-Sphere-R2-FV4"]["jacobian_jvp_consistency"]["jvp_pass"],
            "stencil_radius": 2,
            "secondary_incompatibilities": [
                "c4_c5_c6_sphere stencil_radius == 1 assertion fails (r = 2)",
                "certify_weighted_self_adjoint Gershgorin row-dominance check fails for Nt>=5 (margin up to +0.0625 > 64*eps) despite provable exact spectral NSD",
                "Global weighted-L2 order on zonal modes (Y10, Y20, Y22) drops from ~2.0 to ~1.0 due to O(1) transition-face truncation error on rings 1 & 2 (outside [pi/6, 5*pi/6])",
                "9-point stencil increases CSC nnz by ~1.79x, SpMV FLOPs by 1.89x, and exact line solves require pentadiagonal/cyclic-pentadiagonal (2.75x-3.22x factor, 1.80x-1.86x solve)",
            ],
        },
    }

    report = {
        "schema": "vigilode.release-blockers.spatial-candidate-evaluation.v1",
        "study_contract_path": str(CONTRACT_PATH.relative_to(WORKTREE_ROOT)),
        "study_contract_sha256": sha256_file(CONTRACT_PATH),
        "original_observations_sha256": sha256_file(ORIGINAL_OBS_PATH),
        "execution_receipt": {
            "python_version": sys.version.split()[0],
            "numpy_version": np.__version__,
            "scipy_version": scipy.__version__,
            "platform": platform.platform(),
            "env_threads": {
                "OMP_NUM_THREADS": os.environ.get("OMP_NUM_THREADS"),
                "OPENBLAS_NUM_THREADS": os.environ.get("OPENBLAS_NUM_THREADS"),
                "MKL_NUM_THREADS": os.environ.get("MKL_NUM_THREADS"),
            },
            "wall_time_seconds": elapsed,
            "within_60s_cap": elapsed < 60.0,
            "native_cargo_invoked": False,
            "rust_source_modified": False,
            "frozen_shipped_mol_gates_reclassified": False,
        },
        "six_axis_summary": summary_table,
        "proof_1_cartesian_spectral_uniqueness_and_green_obstruction": cart_uniqueness,
        "cartesian_c1_secondary_eigenvectors": c1_secondary,
        "cartesian_c1_helmholtz_and_cg": cart_c1,
        "reaction_c7_truncation": rx_c7,
        "cartesian_axes_c3_c4_c5_c6": cart_axes,
        "proof_3_sphere_r1_face_conductance_obstruction": sphere_obstruction,
        "sphere_all_candidates": sphere_eval,
        "axis_6_cost_and_line_preconditioner": cost_audit,
    }

    OUTPUT_PATH.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote {OUTPUT_PATH} in {elapsed:.3f}s")
    print(json.dumps(summary_table, indent=2))


if __name__ == "__main__":
    main()
