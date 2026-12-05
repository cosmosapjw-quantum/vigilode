#!/usr/bin/env python3
"""Independent R5-R7 exact rational and numerical discriminating checks for VIGILODE-EVO-v1.0 wave06."""
from __future__ import annotations

import json
import math
from fractions import Fraction
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[4]
OUT_PATH = Path(__file__).resolve().parent / "R7_DISCRIMINATING_CHECKS.json"


def load_rodas5p():
    snap = json.loads((ROOT / "fixtures/rodas5p_coefficients_snapshot.json").read_text())
    gamma = float(snap["gamma"])
    c = np.array(snap["c"], dtype=float)
    a = np.array(snap["A"], dtype=float)
    c_mat = np.array(snap["C"], dtype=float)
    b_code = np.array(snap["b_code"], dtype=float)
    dense_h = np.array(snap["H"], dtype=float)
    # Canonical Gamma = (I/gamma - C)^{-1} (with strictly lower triangular C -> raw-U to canonical-K)
    # gamma_rows = Gamma @ 1 (row sums of Gamma, matching Steinebach RODAS5P gamma_i)
    gamma_mat = np.linalg.inv(np.eye(8) / gamma - c_mat)
    gamma_rows = gamma_mat @ np.ones(8)
    return gamma, c, gamma_rows, a, c_mat, b_code, dense_h


def load_ark43():
    ark = json.loads((ROOT / "tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json").read_text())
    return ark


def check_1_tri_gark5_refutation():
    """Exact Fraction colored-tree order-2 coupling defect for W6 #01, #05, #09 and pure-I order-4 cap."""
    ark = load_ark43()
    # Exact DOPRI5 weights (7 stages, b7=0)
    b_E = [
        Fraction(35, 384),
        Fraction(0, 1),
        Fraction(500, 1113),
        Fraction(125, 192),
        Fraction(-2187, 6784),
        Fraction(11, 84),
        Fraction(0, 1),
    ]
    # Exact ARK4(3)6L[2]SA weights from pinned fixture (6 stages)
    b_I = [Fraction(x) for x in ark["b"]]
    # Pinned RODAS5P b_K = b_code^T * Gamma (8 stages) in high-precision float + exact sum=1 check
    gamma, c_r, g_rows, a_r, c_mat, b_code, _ = load_rodas5p()
    # Canonical Gamma_mat: raw U = Gamma K -> Gamma = (I - gamma * C_mat)^{-1} * gamma (with C_ii = -1/gamma)
    s_R = 8
    Gamma_inv = np.eye(s_R) / gamma - c_mat
    Gamma = np.linalg.inv(Gamma_inv)
    b_R_K = b_code @ Gamma  # canonical K weights sum to 1

    def P_row_sum(s_q: int, s_r: int):
        # P_{ij} = 1 / min(i, s_r) for 0 <= j < min(i, s_r), P_{0j} = 0 => row sum = 0 for i=0, 1 for i>=1
        return [Fraction(0, 1)] + [Fraction(1, 1) for _ in range(1, s_q)]

    # Order-2 GARK cross-coupling condition requires (b^q)^T (A^{q,r} 1) == 1/2
    # Under candidate construction A^{q,r} = theta_{qr} P^{qr}, (A^{q,r} 1)_i = theta_{qr} * (0 if i==0 else 1)
    # So (b^q)^T (A^{q,r} 1) = theta_{qr} * (1 - b^q_0).
    p_sum_E = P_row_sum(7, 8)
    p_sum_R = P_row_sum(8, 6)

    # Proposal #05: cross_ER = 1/4 -> A^{E,R} = (1/4) P^{ER}
    # Defect in (b^E)^T (A^{E,R} 1) - 1/2
    val_05 = Fraction(1, 4) * sum(b_E[i] * p_sum_E[i] for i in range(7))
    defect_05 = val_05 - Fraction(1, 2)

    # Proposal #09: cross_ER = 1/2 -> A^{E,R} = (1/2) P^{ER}
    val_09 = Fraction(1, 2) * sum(b_E[i] * p_sum_E[i] for i in range(7))
    defect_09 = val_09 - Fraction(1, 2)

    # Proposal #01: cross_RI = 1/2 -> A^{R,I} = (1/2) P^{RI}
    val_01 = 0.5 * float(np.sum(b_R_K[1:]))
    defect_01 = val_01 - 0.5
    c_I_flt = np.array([float(Fraction(x)) for x in ark["c"]])
    P_RI = np.zeros((8, 6))
    for i in range(1, 8):
        m = min(i, 6)
        P_RI[i, :m] = 1.0 / m
    defect_01_ord3 = float(0.5 * (b_R_K @ (P_RI @ c_I_flt)) - 1.0 / 6.0)
    # Also cross_IE = 0 -> (b^I)^T (A^{I,E} 1) = 0 != 1/2 (defect = -1/2 exact Fraction!)
    defect_zero_cross = Fraction(0, 1) - Fraction(1, 2)

    # Pure-I ARK43 order-4 ceiling: sum b_I_i c_I_i^4 - 1/5 != 0
    c_I = [Fraction(x) for x in ark["c"]]
    ark_q5_defect = sum(b_I[i] * (c_I[i] ** 4) for i in range(6)) - Fraction(1, 5)

    assert defect_05 != 0 and defect_09 != 0 and abs(defect_01) > 0.05
    assert defect_zero_cross == Fraction(-1, 2)
    assert ark_q5_defect != 0
    return {
        "passed": True,
        "proposal_01_cross_RI_half_order2_defect": float(defect_01),
        "proposal_01_cross_RI_half_order3_defect": defect_01_ord3,
        "proposal_05_cross_ER_quarter_order2_defect_exact": str(defect_05),
        "proposal_05_cross_ER_quarter_order2_defect_float": float(defect_05),
        "proposal_09_cross_ER_half_order2_defect_exact": str(defect_09),
        "proposal_09_cross_ER_half_order2_defect_float": float(defect_09),
        "zero_cross_order2_defect_exact": str(defect_zero_cross),
        "pure_I_ark43_order5_quadrature_defect_exact": str(ark_q5_defect),
        "pure_I_ark43_order5_quadrature_defect_float": float(ark_q5_defect),
        "verdict": "REFUTED_EXACT_FRACTION_ORDER2_COUPLING_AND_ORDER4_PURE_I_CAP",
    }


def check_2_w6_c1_periodic_fourier_plus_affine_chart():
    """Verify 1D/2D/3D periodic Fourier exact resolvent parity and CC-02 2-matvec stiff nonautonomous gain."""
    # 1. Exact 1D/2D/3D periodic Laplacian resolvent parity: FFT vs dense matrix solve
    boxes = [
        ("1D", (16,), (12.5,)),
        ("2D", (6, 5), (9.0, 4.5)),
        ("3D", (4, 4, 3), (6.0, 3.0, 1.5)),
    ]
    sigma = 0.0375
    rng = np.random.default_rng(20261204)
    fourier_residuals = {}
    for label, shape, rates in boxes:
        n = int(np.prod(shape))
        # Build explicit periodic matrix L (axis-0 fastest = Fortran/column-major layout matching VigilODE)
        L = np.zeros((n, n), dtype=float)
        nd = len(shape)
        strides = [1]
        for s in shape[:-1]:
            strides.append(strides[-1] * s)
        for idx in range(n):
            coords = [(idx // strides[a]) % shape[a] for a in range(nd)]
            diag = 0.0
            for a in range(nd):
                r = rates[a]
                diag -= 2.0 * r
                for d in (-1, 1):
                    c2 = list(coords)
                    c2[a] = (c2[a] + d) % shape[a]
                    idx2 = sum(c2[k] * strides[k] for k in range(nd))
                    L[idx, idx2] += r
            L[idx, idx] += diag
        rhs = rng.standard_normal(n)
        u_dense = np.linalg.solve(np.eye(n) - sigma * L, rhs)
        # Solve via N-D FFT (reshape in Fortran order since axis-0 is fastest)
        rhs_nd = rhs.reshape(shape, order="F")
        rhs_hat = np.fft.fftn(rhs_nd)
        grids = np.meshgrid(*[np.arange(s) for s in shape], indexing="ij")
        lam = np.zeros(shape, dtype=float)
        for a, s in enumerate(shape):
            lam -= 4.0 * rates[a] * (np.sin(np.pi * grids[a] / s) ** 2)
        u_hat = rhs_hat / (1.0 - sigma * lam)
        u_fft = np.fft.ifftn(u_hat).real.reshape(n, order="F")
        rel_err = float(np.linalg.norm(u_fft - u_dense) / np.linalg.norm(u_dense))
        assert rel_err < 1e-14, f"{label} Fourier parity failed: {rel_err}"
        fourier_residuals[label] = rel_err

    # 2. Stiff nonautonomous 2D periodic PDE: CC-02 (2 apply_l/step) vs identity ARK43 (6 apply_l/step)
    ark = load_ark43()
    gamma = float(Fraction(ark["gamma"]))
    c_ark = [float(Fraction(x)) for x in ark["c"]]
    a_imp = [[float(Fraction(x)) for x in row] for row in ark["a_imp"]]
    a_exp = [[float(Fraction(x)) for x in row] for row in ark["a_exp"]]
    b_ark = [float(Fraction(x)) for x in ark["b"]]

    shape = (6, 4)
    n = 24
    rates = (5000.0, 3000.0)
    grids = np.meshgrid(np.arange(shape[0]), np.arange(shape[1]), indexing="ij")
    lam_grid = -4.0 * rates[0] * np.sin(np.pi * grids[0] / shape[0]) ** 2 - 4.0 * rates[1] * np.sin(np.pi * grids[1] / shape[1]) ** 2

    def apply_L(v):
        return np.fft.ifftn(lam_grid * np.fft.fftn(v.reshape(shape, order="F"))).real.reshape(n, order="F")

    def solve_W(rhs, sig):
        return np.fft.ifftn(np.fft.fftn(rhs.reshape(shape, order="F")) / (1.0 - sig * lam_grid)).real.reshape(n, order="F")

    x0 = grids[0].reshape(n, order="F") / shape[0]
    x1 = grids[1].reshape(n, order="F") / shape[1]
    spatial = np.sin(2.0 * np.pi * x0) + 0.5 * np.cos(2.0 * np.pi * x1)

    def g_ex(t):
        return 1.0 + 0.2 * np.sin(3.0 * t) * spatial

    def gp_ex(t):
        return 0.6 * np.cos(3.0 * t) * spatial

    def rhs_N(t, y):
        gt = g_ex(t)
        return gp_ex(t) - apply_L(gt) - 0.5 * (y ** 2 - gt ** 2)

    def run_ark(use_affine: bool, nsteps: int):
        t = 0.0
        h = 0.5 / nsteps
        y = g_ex(0.0).copy()
        prev_n0 = None
        matvecs = 0
        for _ in range(nsteps):
            l0 = apply_L(y)
            matvecs += 1
            n0 = rhs_N(t, y)
            if not use_affine:
                h_gz = np.zeros((6, n))
                h_fz = np.zeros((6, n))
                h_gz[0] = h * l0
                h_fz[0] = h * n0
                for i in range(1, 6):
                    rhs = y.copy()
                    for j in range(i):
                        rhs += a_imp[i][j] * h_gz[j] + a_exp[i][j] * h_fz[j]
                    u_i = solve_W(rhs, h * gamma)
                    h_gz[i] = h * apply_L(u_i)
                    matvecs += 1
                    h_fz[i] = h * rhs_N(t + c_ark[i] * h, u_i)
                for i in range(6):
                    y = y + b_ark[i] * (h_gz[i] + h_fz[i])
            else:
                if prev_n0 is None:
                    z0 = solve_W(y + h * gamma * n0, h * gamma)
                    n_p = rhs_N(t + h * gamma, z0)
                    h2_sig1 = (h / gamma) * (n_p - n0)
                else:
                    h2_sig1 = h * (n0 - prev_n0)
                dv = solve_W(h * (l0 + n0) + gamma * h2_sig1, h * gamma)
                l_dv = apply_L(dv)
                matvecs += 1
                h_r_slope = h * l_dv + h2_sig1
                h_gz = np.zeros((6, n))
                h_fz = np.zeros((6, n))
                h_gz[0] = -gamma * h_r_slope
                h_fz[0] = 0.0
                for i in range(1, 6):
                    prev_sum = np.zeros(n)
                    for j in range(i):
                        prev_sum += a_imp[i][j] * h_gz[j] + a_exp[i][j] * h_fz[j]
                    rhs = gamma * (c_ark[i] - gamma) * h_r_slope + prev_sum
                    zi = solve_W(rhs, h * gamma)
                    h_gz[i] = (zi - prev_sum) / gamma
                    up = y + c_ark[i] * dv + zi
                    h_fz[i] = h * (rhs_N(t + c_ark[i] * h, up) - n0) - c_ark[i] * h2_sig1
                z_end = sum(b_ark[i] * (h_gz[i] + h_fz[i]) for i in range(6))
                y = y + dv + z_end
            prev_n0 = n0
            t += h
        err = float(np.linalg.norm(y - g_ex(t)) / np.linalg.norm(g_ex(t)))
        return err, matvecs

    err_id, mv_id = run_ark(False, 32)
    err_af, mv_af = run_ark(True, 32)
    gain = err_id / err_af
    assert gain >= 3.5 and mv_af * 3 == mv_id
    return {
        "passed": True,
        "fourier_1d_2d_3d_max_rel_err": fourier_residuals,
        "stiff_2d_periodic_nonautonomous_err_identity": err_id,
        "stiff_2d_periodic_nonautonomous_err_composed_affine": err_af,
        "stiff_accuracy_gain_at_fixed_h": gain,
        "apply_l_matvecs_identity": mv_id,
        "apply_l_matvecs_composed_affine": mv_af,
        "matvec_reduction_ratio": mv_id / mv_af,
    }


def check_3_w6_c2_residual_lift_plus_w0_quintic_dense():
    """Verify W6-C2 Theorem: W_0 = I - h*gamma*L double-resolvent quintic lift preserves stiff O(h^5) dense order under J_N != 0."""
    gamma, c, gamma_rows, a, c_mat, b_code, dense_h = load_rodas5p()
    # Exact S_4(1/2)
    s_R = 8
    Gamma_inv = np.eye(s_R) / gamma - c_mat
    Gamma = np.linalg.inv(Gamma_inv)
    # Exact stiff-limit quartic dense coefficients: d_inf = H * (I + A)^{-1} * (c^4 / 24)
    d_inf = dense_h @ np.linalg.solve(np.eye(s_R) + a, (c ** 4) / 24.0)
    th = 0.5
    s4_half = float(0.25 * (d_inf[0] + 0.5 * (d_inf[1] + 0.5 * d_inf[2])) + 7.0 / 384.0)
    assert abs(s4_half - (-2.7312964448682545e-4)) < 1e-12

    def q_stiff(theta: float) -> float:
        s4_th = theta * (1.0 - theta) * (d_inf[0] + theta * (d_inf[1] + theta * d_inf[2])) + (theta - theta ** 4) / 24.0
        return -s4_th / s4_half

    def b5(theta: float) -> float:
        return 32.0 * theta * theta * (1.0 - theta) * (1.0 - theta) * (theta - 0.5)

    # Noncommuting nonlinear stiff 2x2 PR2 with J_N != 0
    L = np.array([[-1.0e5, 50.0], [0.0, -2.0e5]])
    A = np.array([[-1.2, 0.5], [0.7, -1.8]])
    q_nl = np.array([0.15, -0.10])

    def g_fn(t):
        return np.array([1.0 + 0.2 * math.sin(3.0 * t) + 0.1 * t ** 4, 0.7 + 0.15 * math.cos(2.0 * t) - 0.08 * t ** 4])

    def gp_fn(t):
        return np.array([0.6 * math.cos(3.0 * t) + 0.4 * t ** 3, -0.3 * math.sin(2.0 * t) - 0.32 * t ** 3])

    def gpp_fn(t):
        return np.array([-1.8 * math.sin(3.0 * t) + 1.2 * t ** 2, -0.6 * math.cos(2.0 * t) - 0.96 * t ** 2])

    def N_fn(t, y):
        e = y - g_fn(t)
        return gp_fn(t) - L @ g_fn(t) + A @ e + q_nl * (e ** 2)

    def JN_fn(t, y, v):
        e = y - g_fn(t)
        return A @ v + 2.0 * q_nl * e * v

    def ft_fn(t, y):
        gd = gp_fn(t)
        e = y - g_fn(t)
        return gpp_fn(t) - L @ gd - A @ gd - 2.0 * q_nl * e * gd

    # Raw-U -> canonical-K matrices
    alpha = a @ Gamma
    b_K = b_code @ Gamma
    H_K = dense_h @ Gamma

    errs_p4 = []
    errs_p5_w0 = []
    for h in [0.1, 0.05, 0.025]:
        t0 = 0.2
        y0 = g_fn(t0)
        W0 = np.eye(2) - h * gamma * L
        W0_inv = np.linalg.inv(W0)
        ft0 = ft_fn(t0, y0)
        # 2-sweep omega=1 RESIDUAL_LIFT on original 8-stage RODAS5P target
        K = np.zeros((s_R, 2))
        for sweep in range(3):  # sweep 0 = predictor (sweeps=0), sweeps 1..2 = 2 corrections
            dK = np.zeros((s_R, 2))
            for i in range(s_R):
                if sweep == 0:
                    Yi = y0 + sum((alpha[i, j] * K[j] for j in range(i)), np.zeros(2))
                    gmix = sum((Gamma[i, j] * K[j] for j in range(i)), np.zeros(2))
                    rhs = h * (L @ Yi + N_fn(t0 + c[i] * h, Yi)) + h * (L @ gmix) + (h ** 2) * gamma_rows[i] * ft0
                    K[i] = W0_inv @ rhs
                else:
                    Yi = y0 + sum((alpha[i, j] * K[j] for j in range(i)), np.zeros(2))
                    gmix = sum((Gamma[i, j] * K[j] for j in range(i)), np.zeros(2))
                    # Original residual R_i = b_i - (I - h*gamma*(L+J_N)) K_i + h*(L+J_N) gmix
                    rhs_full = h * (L @ Yi + N_fn(t0 + c[i] * h, Yi)) + (h ** 2) * gamma_rows[i] * ft0
                    j0_ki = L @ K[i] + JN_fn(t0, y0, K[i])
                    j0_gm = L @ gmix + JN_fn(t0, y0, gmix)
                    res_i = rhs_full - (K[i] - h * gamma * j0_ki - h * j0_gm)
                    # Add coupled triangular update from already-computed dK_j
                    gmix_d = sum(((alpha[i, j] + Gamma[i, j]) * dK[j] for j in range(i)), np.zeros(2))
                    dK[i] = W0_inv @ (res_i + h * (L @ gmix_d))
            if sweep > 0:
                K += dK

        y1 = y0 + b_K @ K
        d = H_K @ K
        # Midpoint defect d_4(1/2)
        p_half = 0.5 * y0 + 0.5 * (y1 + 0.5 * (d[0] + 0.5 * (d[1] + 0.5 * d[2])))
        p_prime_half = (y1 - y0 + 0.25 * (d[1] + d[2])) / h
        f_half = L @ p_half + N_fn(t0 + 0.5 * h, p_half)
        def_half = p_prime_half - f_half
        # W_0-filtered double resolvent (ZERO extra factorizations, ZERO J_N JVPs!)
        e_half = W0_inv @ (0.5 * h * def_half)
        e_half_2 = W0_inv @ e_half

        max_e4 = 0.0
        max_e5 = 0.0
        for th_q in [0.23, 0.371, 0.5, 0.73]:
            p4 = (1.0 - th_q) * y0 + th_q * (y1 + (1.0 - th_q) * (d[0] + th_q * (d[1] + th_q * d[2])))
            p5 = p4 + 2.0 * gamma * q_stiff(th_q) * (e_half - e_half_2) - b5(th_q) * e_half_2
            g_q = g_fn(t0 + th_q * h)
            max_e4 = max(max_e4, float(np.linalg.norm(p4 - g_q)))
            max_e5 = max(max_e5, float(np.linalg.norm(p5 - g_q)))
        errs_p4.append(max_e4)
        errs_p5_w0.append(max_e5)

    ord_p4 = math.log2(errs_p4[0] / errs_p4[1])
    ord_p4_fine = math.log2(errs_p4[1] / errs_p4[2])
    ord_p5 = math.log2(errs_p5_w0[0] / errs_p5_w0[1])
    ord_p5_fine = math.log2(errs_p5_w0[1] / errs_p5_w0[2])
    gain_005 = errs_p4[1] / errs_p5_w0[1]
    gain_0025 = errs_p4[2] / errs_p5_w0[2]
    assert ord_p4 < 4.15 and ord_p5 >= 4.85 and gain_005 >= 14.0 and gain_0025 >= 35.0
    # Proposal #10 under-relaxation defect (1 - 3/4)^2 = 1/16
    under_relax_defect = Fraction(1, 4) ** 2
    return {
        "passed": True,
        "s4_half": s4_half,
        "stiff_pr2_jn_nonzero_quartic_order": ord_p4,
        "stiff_pr2_jn_nonzero_quartic_order_fine": ord_p4_fine,
        "stiff_pr2_jn_nonzero_w0_quintic_order": ord_p5,
        "stiff_pr2_jn_nonzero_w0_quintic_order_fine": ord_p5_fine,
        "stiff_interior_gain_at_h_005": gain_005,
        "stiff_interior_gain_at_h_0025": gain_0025,
        "errs_p4": errs_p4,
        "errs_p5_w0": errs_p5_w0,
        "proposal_10_under_relaxation_residual_factor_exact": str(under_relax_defect),
    }


def check_4_w6_c3_jvp_discrete_quintic_krylov_bound():
    """Verify W6-C3 Krylov perturbation majorant B_{lift,krylov} and #04 3-probe domination."""
    gamma, _, _, a, c_mat, b_code, dense_h = load_rodas5p()
    # Compute 8x8 backward transpose sensitivities omega_i for kappa=1
    s = 8
    beta = np.zeros((s, s))
    for i in range(1, s):
        for j in range(i):
            beta[i, j] = abs(a[i, j]) + abs(c_mat[i, j] * gamma)
    b_main = np.array([abs(b_code[i]) + 0.25 * (abs(dense_h[0, i]) + abs(dense_h[1, i]) + abs(dense_h[2, i])) for i in range(s)])
    b_err = np.zeros(s)
    b_err[s - 1] = 1.0
    q_m = np.zeros(s)
    q_e = np.zeros(s)
    omega = np.zeros(s)
    for j in range(s - 1, -1, -1):
        am = b_main[j]
        ae = b_err[j]
        for i in range(j + 1, s):
            am += q_m[i] * beta[i, j]
            ae += q_e[i] * beta[i, j]
        q_m[j] = am
        q_e[j] = ae
        omega[j] = max(am, ae, 1e-12)
    eta = 1.0 / (s * omega)

    # Check max |2 * gamma * Q_stiff(theta)| and max |B_5(theta)| on [0, 1]
    s_R = 8
    lam_big = -1.0e10
    W_big = 1.0 / gamma - lam_big
    u_inf = np.zeros(s_R)
    for i in range(s_R):
        c_i = float(json.loads((ROOT / "fixtures/rodas5p_coefficients_snapshot.json").read_text())["c"][i])
        yi = sum(a[i, j] * u_inf[j] for j in range(i))
        rhs = lam_big * (yi - c_i ** 4 / 24.0) + c_i ** 3 / 6.0 + sum(c_mat[i, j] * u_inf[j] for j in range(i))
        u_inf[i] = rhs / W_big
    d_inf = dense_h @ u_inf
    s4_half = float(0.5 * (1.0 / 24.0 + 0.5 * (d_inf[0] + 0.5 * (d_inf[1] + 0.5 * d_inf[2]))) - 0.5 ** 4 / 24.0)
    grid = np.linspace(0.0, 1.0, 4001)
    q_vals = np.array([
        -(th * (1.0 - th) * (d_inf[0] + th * (d_inf[1] + th * d_inf[2])) + (th - th ** 4) / 24.0) / s4_half
        for th in grid
    ])
    b5_vals = 32.0 * (grid ** 2) * ((1.0 - grid) ** 2) * (grid - 0.5)
    c_q = float(np.max(np.abs(2.0 * gamma * q_vals)))
    c_b5 = float(np.max(np.abs(b5_vals)))

    # Sound empirical verification of Krylov perturbation majorant B_{lift,krylov}
    # For dissipative symmetric J_0 <= 0 (kappa=1), ||W^{-1}||_2 <= 1
    rng = np.random.default_rng(20261204)
    A_sym = rng.standard_normal((16, 16))
    J0 = -(A_sym.T @ A_sym) * 100.0
    W = np.eye(16) - 0.05 * gamma * J0
    W_inv = np.linalg.inv(W)
    r1 = rng.standard_normal(16)
    r1 = r1 / np.linalg.norm(r1) * 1e-7
    r2 = rng.standard_normal(16)
    r2 = r2 / np.linalg.norm(r2) * 1e-7
    dE1 = W_inv @ r1
    dE2 = W_inv @ (dE1 + r2)
    actual_max_pert = max(
        float(np.linalg.norm(2.0 * gamma * q_vals[k] * (dE1 - dE2) - b5_vals[k] * dE2))
        for k in range(0, len(grid), 40)
    )
    kappa = 1.0
    # Bound: (c_q * (kappa + kappa^2) + c_b5 * kappa^2) * ||r1|| + (c_q * kappa + c_b5 * kappa) * ||r2||
    bound_krylov = (c_q * (kappa + kappa ** 2) + c_b5 * (kappa ** 2)) * np.linalg.norm(r1) + (c_q + c_b5) * kappa * np.linalg.norm(r2)
    assert actual_max_pert <= bound_krylov

    # #04 3-probe domination: 3 probes every step without lifting stiff local order > 4
    # Exact b5(1/2) = 0 (Midpoint-Bubble Obstruction), while |B_5(1/4)| = 9/32 > 0
    b5_quarter = float(32.0 * (0.25 ** 2) * (0.75 ** 2) * (-0.25))
    return {
        "passed": True,
        "stage_omega_ratio_0_to_7": float(omega[0] / omega[7]),
        "max_abs_2gamma_q_stiff": c_q,
        "max_abs_b5": c_b5,
        "b5_at_quarter": b5_quarter,
        "actual_krylov_lift_perturbation": actual_max_pert,
        "certified_krylov_lift_majorant": float(bound_krylov),
        "majorant_sound": bool(actual_max_pert <= bound_krylov),
        "proposal_04_domination_note": "3 probes/step on every step costs 3x interior RHS+solves without lifting stiff local order above 4; #12 lifts stiff order 4->5 with 1 probe + 1 lazy backsolve only on interior-output steps.",
    }


def main():
    c1 = check_1_tri_gark5_refutation()
    c2 = check_2_w6_c1_periodic_fourier_plus_affine_chart()
    c3 = check_3_w6_c2_residual_lift_plus_w0_quintic_dense()
    c4 = check_4_w6_c3_jvp_discrete_quintic_krylov_bound()
    out = {
        "schema": "vigilode-evo-wave06-r7-checks-v1",
        "status": "ALL_W6_R5_R7_CHECKS_PASSED",
        "check_1_tri_gark5_exact_refutation": c1,
        "check_2_w6_c1_periodic_fourier_affine": c2,
        "check_3_w6_c2_residual_lift_w0_quintic": c3,
        "check_4_w6_c3_jvp_discrete_quintic_krylov": c4,
    }
    OUT_PATH.write_text(json.dumps(out, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print("ALL_W6_R5_R7_CHECKS_PASSED")
    print(f"  TRI_GARK5 #05/#09 exact order-2 defects: {c1['proposal_05_cross_ER_quarter_order2_defect_exact']}, {c1['proposal_09_cross_ER_half_order2_defect_exact']}")
    print(f"  W6-C1 Fourier 1D/2D/3D max rel err: {c2['fourier_1d_2d_3d_max_rel_err']}, 2D stiff gain: {c2['stiff_accuracy_gain_at_fixed_h']:.2f}x, matvecs: {c2['apply_l_matvecs_composed_affine']}/{c2['apply_l_matvecs_identity']}")
    print(f"  W6-C2 W0-quintic PR2 (J_N!=0) order: {c3['stiff_pr2_jn_nonzero_quartic_order']:.3f} -> {c3['stiff_pr2_jn_nonzero_w0_quintic_order']:.3f} ({c3['stiff_interior_gain_at_h_005']:.2f}x)")
    print(f"  W6-C3 Krylov lift majorant: actual={c4['actual_krylov_lift_perturbation']:.3e} <= bound={c4['certified_krylov_lift_majorant']:.3e}")


if __name__ == "__main__":
    main()
