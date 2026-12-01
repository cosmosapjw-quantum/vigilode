"""Frozen candidate-independent model and independent reference generator for VIGILODE-DUAL-v1.0.

Implements:
- Oriented-face incidence A = -M^{-1} B^T G B - rho I for Cartesian Dirichlet/Periodic 2D/3D
  and Sphere (UC-S1 stencil & cancellation-free cell area).
- All 7 Track G dimensionless ODE families (linear_diagonal, damped_rotation, nonnormal_chain,
  nonlinear_tracking, reentrant_tracking, mixed_blocks, nonstiff_control).
- High-precision (50-digit Decimal) analytic exact solutions for FRG-P01, P03, P08, P09.
- Independent dual-method SciPy reference integrator (expm_multiply / DOP853 / Radau) and
  VALIDATION.md common error / disagreement proxy calculators.
"""

from __future__ import annotations

from decimal import Decimal, getcontext
import math
import time
from typing import Callable, Dict, List, Optional, Sequence, Tuple

import numpy as np
import scipy.integrate
import scipy.linalg
import scipy.sparse as sp
import scipy.sparse.linalg as spla

DECAY = 0.5
DETERMINISTIC_SEED = 20261202


# ---------------------------------------------------------------------------
# Common error metrics and backward-scaled operator comparison (VALIDATION.md)
# ---------------------------------------------------------------------------

def weighted_error(u: np.ndarray, u_ref: np.ndarray, a_k: float = 0.001) -> float:
    """VALIDATION.md metric: max_{t_i, k} |u_k(t_i) - u_ref,k(t_i)| / (a_k + |u_ref,k(t_i)|)."""
    u_arr = np.asarray(u, dtype=np.float64)
    r_arr = np.asarray(u_ref, dtype=np.float64)
    if u_arr.shape != r_arr.shape:
        raise ValueError(f"shape mismatch: {u_arr.shape} vs {r_arr.shape}")
    if not (np.all(np.isfinite(u_arr)) and np.all(np.isfinite(r_arr))):
        return float("inf")
    return float(np.max(np.abs(u_arr - r_arr) / (a_k + np.abs(r_arr))))


def abs_inf_error(u: np.ndarray, u_ref: np.ndarray) -> float:
    """Historical N13 locked absolute infinity norm."""
    u_arr = np.asarray(u, dtype=np.float64)
    r_arr = np.asarray(u_ref, dtype=np.float64)
    return float(np.max(np.abs(u_arr - r_arr)))


def backward_scaled_discrepancy(actual: np.ndarray, expected: np.ndarray) -> float:
    """Backward-scaled action discrepancy ||actual - expected||_inf / max(1, ||expected||_inf)."""
    a = np.asarray(actual, dtype=np.float64)
    e = np.asarray(expected, dtype=np.float64)
    denom = max(1.0, float(np.max(np.abs(e))))
    return float(np.max(np.abs(a - e)) / denom)


# ---------------------------------------------------------------------------
# High-precision analytic exact solutions for FRG-P01, P03, P08, P09
# ---------------------------------------------------------------------------

def analytic_exact(pid: int, t: float) -> np.ndarray:
    """Evaluate exact closed-form solutions for FRG-P01, P03, P08, P09 at 50-digit Decimal precision."""
    getcontext().prec = 55
    td = Decimal(str(t))
    if pid == 1:
        val = Decimal(1) / Decimal(2) + (Decimal(1) / Decimal(2)) * (-td).exp()
        return np.array([float(val)], dtype=np.float64)
    if pid == 3:
        lams = [Decimal(1), Decimal(10), Decimal(100), Decimal(1000)]
        out = []
        for i, lam in enumerate(lams):
            a = Decimal(1) / Decimal(i + 2)
            c = Decimal(1) / Decimal((i + 1) * (i + 2))
            val = a + c * (-lam * td).exp()
            out.append(float(val))
        return np.array(out, dtype=np.float64)
    if pid == 8:
        em = (-td).exp()
        out = []
        for i in range(8):
            deg = 7 - i
            if deg == 0:
                val = em
            else:
                fact = Decimal(math.factorial(deg))
                val = em * ((Decimal(2) * td) ** deg) / fact
            out.append(float(val))
        return np.array(out, dtype=np.float64)
    if pid == 9:
        val = Decimal(1) / (Decimal(1) + Decimal(3) * td.exp())
        return np.array([float(val)], dtype=np.float64)
    raise ValueError(f"unsupported B0 analytic pilot id: {pid}")


def analytic_exact_schedule(pid: int, times: Sequence[float]) -> np.ndarray:
    return np.vstack([analytic_exact(pid, float(t)) for t in times])


# ---------------------------------------------------------------------------
# Cartesian Dirichlet / Periodic oriented-face incidence A = -B^T G B - rho I
# ---------------------------------------------------------------------------

def build_cartesian_model(
    shape: Sequence[int],
    contrast: float,
    D: float,
    q_scale: float,
    geometry: str = "dirichlet",
) -> Dict[str, object]:
    """Build exact oriented-face incidence B, face conductance G, A = -B^T G B - 0.5 I, q, y0."""
    if geometry not in ("dirichlet", "periodic"):
        raise ValueError(f"invalid Cartesian geometry: {geometry}")
    shape_t = tuple(int(m) for m in shape)
    d = len(shape_t)
    assert d in (2, 3) and all(m >= 4 and m % 2 == 0 for m in shape_t)
    n = math.prod(shape_t)
    strides = [math.prod(shape_t[:a]) for a in range(d)]

    def coord(i: int, a: int) -> int:
        return (i // strides[a]) % shape_t[a]

    # Cell diffusivity a_i (checkerboard half-blocks)
    a_cell = np.empty(n, dtype=np.float64)
    q = np.empty(n, dtype=np.float64)
    y0 = np.empty(n, dtype=np.float64)
    for i in range(n):
        hi_count = sum(1 for a in range(d) if coord(i, a) >= shape_t[a] // 2)
        a_cell[i] = 2.0 / (contrast + 1.0) if hi_count % 2 == 0 else 2.0 * contrast / (contrast + 1.0)
        if q_scale == 0.0:
            q[i] = 0.0
        else:
            q[i] = q_scale * (1.125 if coord(i, 0) < shape_t[0] // 2 else 1.875)
        bump = 1.0
        parity = 0
        for a in range(d):
            j = coord(i, a)
            parity += j
            if geometry == "periodic":
                bump *= math.cos(2.0 * math.pi * j / shape_t[a])
            else:
                h = 1.0 / (shape_t[a] + 1)
                bump *= math.sin(math.pi * (j + 1) * h)
        amp = 0.25 * bump if geometry == "periodic" else bump
        y0[i] = 0.1 + amp + (0.03 if parity % 2 == 0 else -0.03)

    # Construct oriented face-to-cell incidence matrix B and face conductance diagonal G
    b_rows: List[int] = []
    b_cols: List[int] = []
    b_vals: List[float] = []
    g_diag: List[float] = []
    f_idx = 0

    for a in range(d):
        m = shape_t[a]
        h = 1.0 / m if geometry == "periodic" else 1.0 / (m + 1)
        rate = D / (h * h)
        for i in range(n):
            j = coord(i, a)
            if geometry == "dirichlet":
                # Lower boundary face (j == 0)
                if j == 0:
                    b_rows.append(f_idx)
                    b_cols.append(i)
                    b_vals.append(1.0)
                    g_diag.append(rate * a_cell[i])
                    f_idx += 1
                # Upper boundary face (j == m - 1)
                if j + 1 == m:
                    b_rows.append(f_idx)
                    b_cols.append(i)
                    b_vals.append(1.0)
                    g_diag.append(rate * a_cell[i])
                    f_idx += 1
                else:
                    # Interior oriented face i -> i + strides[a]
                    o = i + strides[a]
                    b_rows.extend([f_idx, f_idx])
                    b_cols.extend([i, o])
                    b_vals.extend([-1.0, 1.0])
                    g_diag.append(rate * 0.5 * (a_cell[i] + a_cell[o]))
                    f_idx += 1
            else:
                # Periodic oriented face i -> (j+1)%m along axis a (exactly 1 per cell per axis)
                nj = (j + 1) % m
                o = i + (nj - j) * strides[a]
                b_rows.extend([f_idx, f_idx])
                b_cols.extend([i, o])
                b_vals.extend([-1.0, 1.0])
                g_diag.append(rate * 0.5 * (a_cell[i] + a_cell[o]))
                f_idx += 1

    B = sp.csc_matrix((b_vals, (b_rows, b_cols)), shape=(f_idx, n), dtype=np.float64)
    G = sp.diags(g_diag, format="csc", dtype=np.float64)
    K_a = (B.T @ G @ B).tocsc()
    A = (-K_a - DECAY * sp.eye(n, format="csc")).tocsc()
    sym_defect = float(np.max(np.abs((K_a - K_a.T).data))) if (K_a - K_a.T).nnz > 0 else 0.0

    def rhs(_t: float, u: np.ndarray) -> np.ndarray:
        return A @ u + q * u * (1.0 - u)

    def jvp(_t: float, u: np.ndarray, v: np.ndarray) -> np.ndarray:
        return A @ v + q * (1.0 - 2.0 * u) * v

    def jac(_t: float, u: np.ndarray) -> sp.csc_matrix:
        if q_scale == 0.0:
            return A
        return (A + sp.diags(q * (1.0 - 2.0 * u), format="csc")).tocsc()

    return {
        "geometry": geometry,
        "shape": list(shape_t),
        "n": n,
        "contrast": contrast,
        "D": D,
        "q_scale": q_scale,
        "B": B,
        "G": G,
        "K_a": K_a,
        "A": A,
        "symmetry_defect": sym_defect,
        "q": q,
        "y0": y0,
        "rhs": rhs,
        "jvp": jvp,
        "jac": jac,
        "linear": (q_scale == 0.0),
    }


# ---------------------------------------------------------------------------
# Sphere oriented-face incidence A = -M^{-1} B^T G B - rho I (UC-S1 stencil)
# ---------------------------------------------------------------------------

def build_sphere_model(
    nt: int,
    np_lon: int,
    contrast: float,
    D: float,
    q_scale: float,
    radius: float = 1.0,
) -> Dict[str, object]:
    """Build exact UC-S1 sphere face-incidence operator A = -M^{-1} B^T G B - 0.5 I."""
    n = nt * np_lon
    dt = math.pi / nt
    dp = 2.0 * math.pi / np_lon

    area = np.empty(n, dtype=np.float64)
    a_cell = np.empty(n, dtype=np.float64)
    q = np.empty(n, dtype=np.float64)
    y0 = np.empty(n, dtype=np.float64)

    for i in range(n):
        r = i // np_lon
        x = i % np_lon
        theta = (r + 0.5) * dt
        phi = x * dp
        sin_mid = math.sin(theta)
        # Cancellation-free area formula matching crates/vigilode/src/spatial.rs:136
        area[i] = (radius * math.sin(0.5 * dt)) * (radius * dp) * (2.0 * sin_mid)
        parity = int(r >= nt // 2) + int(x >= np_lon // 2)
        a_cell[i] = 2.0 / (contrast + 1.0) if parity % 2 == 0 else 2.0 * contrast / (contrast + 1.0)
        if q_scale == 0.0:
            q[i] = 0.0
        else:
            q[i] = q_scale * (1.125 if x < np_lon // 2 else 1.875)
        y0[i] = 0.3 + 0.1 * math.sin(theta) * math.cos(phi) + 0.03 * math.cos(2.0 * theta)

    b_rows: List[int] = []
    b_cols: List[int] = []
    b_vals: List[float] = []
    g_diag: List[float] = []
    f_idx = 0

    for i in range(n):
        r = i // np_lon
        x = i % np_lon
        theta_mid = (r + 0.5) * dt
        # East face (periodic longitude)
        nxt = r * np_lon + (x + 1) % np_lon
        b_rows.extend([f_idx, f_idx])
        b_cols.extend([i, nxt])
        b_vals.extend([-1.0, 1.0])
        g_diag.append(D * 0.5 * (a_cell[i] + a_cell[nxt]) * (dt / (math.sin(theta_mid) * dp)))
        f_idx += 1
        # South face (zero polar flux at r == nt - 1 and r == 0 north)
        if r + 1 < nt:
            s = i + np_lon
            b_rows.extend([f_idx, f_idx])
            b_cols.extend([i, s])
            b_vals.extend([-1.0, 1.0])
            g_diag.append(D * 0.5 * (a_cell[i] + a_cell[s]) * (math.sin((r + 1) * dt) * dp / dt))
            f_idx += 1

    B = sp.csc_matrix((b_vals, (b_rows, b_cols)), shape=(f_idx, n), dtype=np.float64)
    G = sp.diags(g_diag, format="csc", dtype=np.float64)
    M_inv = sp.diags(1.0 / area, format="csc", dtype=np.float64)
    K_sym = (B.T @ G @ B).tocsc()
    K_a = (M_inv @ K_sym).tocsc()
    A = (-K_a - DECAY * sp.eye(n, format="csc")).tocsc()
    mass_conservation_defect = float(np.max(np.abs(area @ (-K_a @ y0))))

    def rhs(_t: float, u: np.ndarray) -> np.ndarray:
        return A @ u + q * u * (1.0 - u)

    def jvp(_t: float, u: np.ndarray, v: np.ndarray) -> np.ndarray:
        return A @ v + q * (1.0 - 2.0 * u) * v

    def jac(_t: float, u: np.ndarray) -> sp.csc_matrix:
        if q_scale == 0.0:
            return A
        return (A + sp.diags(q * (1.0 - 2.0 * u), format="csc")).tocsc()

    return {
        "geometry": "sphere",
        "shape": [nt, np_lon],
        "n": n,
        "contrast": contrast,
        "D": D,
        "q_scale": q_scale,
        "radius": radius,
        "area": area,
        "B": B,
        "G": G,
        "K_a": K_a,
        "A": A,
        "mass_conservation_defect": mass_conservation_defect,
        "q": q,
        "y0": y0,
        "rhs": rhs,
        "jvp": jvp,
        "jac": jac,
        "linear": (q_scale == 0.0),
    }


# ---------------------------------------------------------------------------
# Track G 7 ODE model families (CORPUS.json G_holdout contract)
# ---------------------------------------------------------------------------

def build_g_model(
    family: str,
    n: int,
    rate: float,
    omega: float,
    coupling: float,
    T: float,
    manufactured: bool = False,
) -> Dict[str, object]:
    """Build exact Track G ODE model (autonomous linear or nonautonomous nonlinear tracking)."""
    L0 = np.zeros((n, n), dtype=np.float64)
    if family == "linear_diagonal":
        for i in range(n):
            expo = i / (n - 1) if n > 1 else 0.0
            L0[i, i] = -(rate ** expo)
    elif family in ("damped_rotation", "nonstiff_control", "mixed_blocks"):
        blocks = n // 2
        for j in range(blocks):
            scale = 0.2 + 0.8 * (j / (blocks - 1)) if blocks > 1 else 1.0
            w = omega * scale
            a, b = 2 * j, 2 * j + 1
            L0[a, a] = -rate
            L0[a, b] = -w
            L0[b, a] = w
            L0[b, b] = -rate
        if family == "mixed_blocks":
            for i in range(n - 2):
                L0[i, i + 2] += coupling
    elif family == "nonnormal_chain":
        for i in range(n):
            L0[i, i] = -rate
            if i + 1 < n:
                L0[i, i + 1] = coupling
    elif family in ("nonlinear_tracking", "reentrant_tracking"):
        for i in range(n):
            frac = i / (n - 1) if n > 1 else 0.0
            L0[i, i] = -rate * (0.2 + 0.8 * frac)
        for j in range(n // 2):
            a, b = 2 * j, 2 * j + 1
            L0[a, b] = -omega
            L0[b, a] = omega
    else:
        raise ValueError(f"unknown Track G family: {family}")

    autonomous = family not in ("nonlinear_tracking", "reentrant_tracking")
    idx = np.arange(n, dtype=np.float64)
    freq = (1 + (np.arange(n) % 5)).astype(np.float64)
    phase = 0.2 * (np.arange(n) % 7).astype(np.float64)

    def y_star(t: float) -> np.ndarray:
        return 1.0 + 0.1 * np.sin(freq * t + phase)

    def dy_star(t: float) -> np.ndarray:
        return 0.1 * freq * np.cos(freq * t + phase)

    def d2y_star(t: float) -> np.ndarray:
        return -0.1 * (freq ** 2) * np.sin(freq * t + phase)

    def scale(t: float) -> float:
        if family == "reentrant_tracking":
            s = math.sin(2.0 * math.pi * t / T)
            return 1.0 + 9.0 * s * s
        return 1.0

    def dscale(t: float) -> float:
        if family == "reentrant_tracking":
            return (18.0 * math.pi / T) * math.sin(4.0 * math.pi * t / T)
        return 0.0

    if autonomous:
        y0 = np.sin(0.1 * (idx + 1.0)) + 0.25 * np.cos(0.17 * (idx + 1.0))
    else:
        y0 = y_star(0.0) if manufactured else y_star(0.0) + 0.02 * np.cos(idx)

    def rhs(t: float, u: np.ndarray) -> np.ndarray:
        if autonomous:
            return L0 @ u
        e = u - y_star(t)
        return dy_star(t) + scale(t) * (L0 @ e) - coupling * (e ** 3)

    def jvp(t: float, u: np.ndarray, v: np.ndarray) -> np.ndarray:
        if autonomous:
            return L0 @ v
        e = u - y_star(t)
        return scale(t) * (L0 @ v) - 3.0 * coupling * (e ** 2) * v

    def jac(t: float, u: np.ndarray) -> np.ndarray:
        if autonomous:
            return L0
        e = u - y_star(t)
        return scale(t) * L0 - np.diag(3.0 * coupling * (e ** 2))

    def df_dt(t: float, u: np.ndarray) -> np.ndarray:
        if autonomous:
            return np.zeros(n, dtype=np.float64)
        e = u - y_star(t)
        dys = dy_star(t)
        return (
            d2y_star(t)
            + dscale(t) * (L0 @ e)
            - scale(t) * (L0 @ dys)
            + 3.0 * coupling * (e ** 2) * dys
        )

    return {
        "family": family,
        "n": n,
        "rate": rate,
        "omega": omega,
        "coupling": coupling,
        "T": T,
        "autonomous": autonomous,
        "manufactured": manufactured,
        "L0": L0,
        "y0": y0,
        "y_star": y_star,
        "rhs": rhs,
        "jvp": jvp,
        "jac": jac,
        "df_dt": df_dt,
    }


# ---------------------------------------------------------------------------
# Independent reference integrator (expm / DOP853 / Radau dual cross-check)
# ---------------------------------------------------------------------------

def compute_independent_reference(
    rhs: Callable[[float, np.ndarray], np.ndarray],
    jac: Callable[[float, np.ndarray], object],
    y0: np.ndarray,
    t_eval: Sequence[float],
    linear_A: Optional[object] = None,
) -> Dict[str, object]:
    """Compute primary reference + independent secondary reference to quantify empirical proxy d."""
    t_arr = np.asarray(t_eval, dtype=np.float64)
    t_span = (float(t_arr[0]), float(t_arr[-1]))
    y0_arr = np.asarray(y0, dtype=np.float64)

    t0 = time.perf_counter()
    if linear_A is not None:
        # Primary: matrix exponential action; Secondary: Radau tight (rtol=1e-11, atol=1e-13)
        if sp.issparse(linear_A):
            y_expm = np.vstack([
                y0_arr if ti == 0.0 else spla.expm_multiply(ti * linear_A, y0_arr)
                for ti in t_arr
            ])
        else:
            y_expm = np.vstack([
                y0_arr if ti == 0.0 else scipy.linalg.expm(ti * linear_A) @ y0_arr
                for ti in t_arr
            ])
        sol_radau = scipy.integrate.solve_ivp(
            rhs, t_span, y0_arr, method="Radau", t_eval=t_arr, jac=jac, rtol=1e-11, atol=1e-13
        )
        assert sol_radau.success, f"Radau linear cross-check failed: {sol_radau.message}"
        y_sec = sol_radau.y.T
        primary_name = "expm_multiply" if sp.issparse(linear_A) else "scipy.linalg.expm"
        secondary_name = "Radau(rtol=1e-11,atol=1e-13)"
        y_ref = y_expm
        meta = {"radau_nfev": int(sol_radau.nfev), "radau_njev": int(sol_radau.njev)}
    else:
        sol_dop = scipy.integrate.solve_ivp(
            rhs, t_span, y0_arr, method="DOP853", t_eval=t_arr, rtol=1e-12, atol=1e-14
        )
        sol_radau = scipy.integrate.solve_ivp(
            rhs, t_span, y0_arr, method="Radau", t_eval=t_arr, jac=jac, rtol=1e-11, atol=1e-13
        )
        assert sol_dop.success, f"DOP853 reference failed: {sol_dop.message}"
        assert sol_radau.success, f"Radau reference failed: {sol_radau.message}"
        primary_name = "DOP853(rtol=1e-12,atol=1e-14)"
        secondary_name = "Radau(rtol=1e-11,atol=1e-13)"
        y_ref = sol_dop.y.T
        y_sec = sol_radau.y.T
        meta = {
            "dop853_nfev": int(sol_dop.nfev),
            "radau_nfev": int(sol_radau.nfev),
            "radau_njev": int(sol_radau.njev),
        }

    elapsed = time.perf_counter() - t0
    return {
        "primary_method": primary_name,
        "secondary_method": secondary_name,
        "t_eval": t_arr.tolist(),
        "y_ref": y_ref,
        "proxy_a001": weighted_error(y_ref, y_sec, a_k=0.001),
        "proxy_a1": weighted_error(y_ref, y_sec, a_k=1.0),
        "proxy_abs_inf": abs_inf_error(y_ref, y_sec),
        "wall_seconds": elapsed,
        "solver_meta": meta,
    }
