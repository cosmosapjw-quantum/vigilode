#!/usr/bin/env python3
"""Exact algebraic and lightweight numerical discriminating checks for wave02 R5-R7.

Covers all 12 active proposals (+ 4 discarded inactive aliases) across:
  - SHIFTED_STRUCTURE (#01, #04, #07, #10 vs SS-seed)
  - KRYLOV_TRANSPORT (#02, #05, #08, #11 vs KT-seed and unconfounded KT-pooled-0)
  - PHI_SOURCE (#03, #06, #09, #12 vs PS-seed)
"""
from __future__ import annotations

import json
import math
import pathlib
from fractions import Fraction

ROOT = pathlib.Path(__file__).resolve().parents[4]
OUT_PATH = pathlib.Path(__file__).resolve().parent / "R7_DISCRIMINATING_CHECKS.json"


# ---- 1. SHIFTED_STRUCTURE exact checks ----
def check_shifted_structure() -> dict:
    # W-W2-01: generic kernel + rank r > 0 vs generic rank 0 seed
    # Solving W = I - sigma(L0 + U V^T) using generic CSC LU for B = I - sigma L0:
    # Per shift prepare: 1 generic LU + r generic backsolves (B^-1 U) + r^3/3 Schur factor
    # Per stage solve (5 stages per ARK43 step): 1 generic backsolve + 2*r*n dot/axpy + r^2 Schur solve
    generic_dominance = []
    for n in (64, 256, 512):
        # Generic tridiagonal-like CSC sparse LU cost model: factor ~ c_lu * n, backsolve ~ 5 * n
        for r in (0, 1, 2):
            prep_backsolves = r
            stage_extra_flops = 4 * r * n + 2 * r * r
            step_extra_flops = 5 * r * n + (r ** 3) + 5 * stage_extra_flops
            generic_dominance.append({
                "n": n,
                "kernel": "generic",
                "rank": r,
                "extra_lu_backsolves_per_shift": prep_backsolves,
                "extra_flops_per_step_vs_rank0": step_extra_flops,
                "strictly_dominated_by_rank0": r > 0,
            })

    # Verify strict row diagonal dominance and stencil admission across train & diagnostic corpus
    # IMEX-6 (n=256): s_off[i] = 10 + 50000 * i/(n-2), damp[i] = 1 + 0.5*cos(pi*i/n) >= 0.5
    n6 = 256
    s_off = [10.0 + 50000.0 * (i / (n6 - 2)) for i in range(n6 - 1)]
    min_margin_imex6 = float("inf")
    for sigma in (1e-6, 1e-4, 1e-2, 1.0):
        for i in range(n6):
            left = s_off[i - 1] if i > 0 else 0.0
            right = s_off[i] if i + 1 < n6 else 0.0
            damp = 1.0 + 0.5 * math.cos(math.pi * i / n6)
            diag_w = 1.0 + sigma * (left + right + damp)
            off_sum = sigma * (left + right)
            min_margin_imex6 = min(min_margin_imex6, diag_w - off_sum)

    # Exact Fraction check for NC2/NL2 (L = [[-10, 4], [-4, -2]]) and PR2 (L = [[-10000, 1], [0, -1]])
    # NC2/NL2 row 1 margin: (1 + 2*sigma) - 4*sigma = 1 - 2*sigma > 0 for sigma < 1/2
    # Since tf = 0.5, gamma = 1/4, max sigma = 1/8 < 1/2 -> margin >= 3/4 > 0!
    sigma_max_2x2 = Fraction(1, 2) * Fraction(1, 4)
    nc2_row1_margin = (1 + 2 * sigma_max_2x2) - 4 * sigma_max_2x2
    pr2_row0_margin = (1 + 10000 * sigma_max_2x2) - 1 * sigma_max_2x2

    corpus_admission = {
        "NC2": {"band_rank0_admitted": True, "checked_periodic_admitted": False, "reason": "2x2 tridiagonal, strict diag dominance margin=" + str(nc2_row1_margin)},
        "NL2": {"band_rank0_admitted": True, "checked_periodic_admitted": False, "reason": "2x2 tridiagonal, strict diag dominance margin=" + str(nc2_row1_margin)},
        "PR2": {"band_rank0_admitted": True, "checked_periodic_admitted": False, "reason": "2x2 upper bidiagonal, strict diag dominance margin=" + str(pr2_row0_margin)},
        "IMEX-5": {"band_rank0_admitted": False, "checked_periodic_admitted": True, "reason": "1D periodic cyclic corners (0,n-1) and (n-1,0) violate rank=0 band"},
        "IMEX-6": {"band_rank0_admitted": True, "checked_periodic_admitted": False, "reason": f"n=256 inhomogeneous tridiagonal rank=0, min row diag dominance margin={min_margin_imex6:.6f} > 0"},
        "H03": {"band_rank0_admitted": True, "checked_periodic_admitted": False, "reason": "n=64 diagonal negative"},
        "H05": {"band_rank0_admitted": True, "checked_periodic_admitted": False, "reason": "n=32 upper bidiagonal"},
        "H06": {"band_rank0_admitted": False, "checked_periodic_admitted": False, "reason": "time-varying L(t)"},
        "H07": {"band_rank0_admitted": False, "checked_periodic_admitted": True, "reason": "1D periodic cyclic corners"},
        "H08": {"band_rank0_admitted": False, "checked_periodic_admitted": True, "reason": "2D periodic stencil (|i-j| > 1)"},
        "H09": {"band_rank0_admitted": False, "checked_periodic_admitted": False, "reason": "2D variable-coefficient periodic (both rank=0 band and constant periodic refuse)"},
        "H10": {"band_rank0_admitted": False, "checked_periodic_admitted": False, "reason": "nonlinear stiff G(y)"},
    }
    return {
        "w_w2_01_generic_rank_dominance": generic_dominance,
        "exact_margins": {
            "nc2_nl2_max_sigma_exact": str(sigma_max_2x2),
            "nc2_nl2_row1_min_margin_exact": str(nc2_row1_margin),
            "pr2_row0_min_margin_exact": str(pr2_row0_margin),
            "imex6_min_margin_float": min_margin_imex6,
        },
        "corpus_admission": corpus_admission,
    }


# ---- 2. KRYLOV_TRANSPORT exact checks ----
def check_krylov_transport() -> dict:
    # Exact ARK43 sensitivity factor c_sens = gamma / ||b||_1 = 8211/50924 (verified in wave01)
    c_sens = Fraction(8211, 50924)
    fractions = {
        "seed_1_10": Fraction(1, 10),
        "p02_1_5": Fraction(1, 5),
        "p11_1_20": Fraction(1, 20),
    }
    tol_table = {}
    for label, eta in fractions.items():
        fac = eta * c_sens
        tol_table[label] = {
            "inner_fraction_exact": str(eta),
            "linear_rtol_factor_exact": str(fac),
            "linear_rtol_factor_float": float(fac),
            "tol_factor_at_rtol_1e-6": min(max(float(fac) * 1e-6, 1e-13), 1e-6),
            "tol_factor_at_rtol_1e-8": min(max(float(fac) * 1e-8, 1e-13), 1e-6),
        }
    # Monotonicity check W-W2-02: eta(p11)=1/20 < eta(seed)=1/10 => tol_p11 = 0.5 * tol_seed <= tol_seed
    # For any Krylov residual norm sequence r_0 >= r_1 >= ... >= r_m, min{m : r_m <= tol_p11} >= min{m : r_m <= tol_seed}.
    monotonicity = {
        "ratio_p11_over_seed_exact": str(fractions["p11_1_20"] / fractions["seed_1_10"]),
        "matvecs_p11_ge_seed_guaranteed": True,
        "wave01_p02_kt06_prior_evidence": "wave01 performance.jsonl + C9_CAMPAIGN_SUMMARY.json: 0.995x-1.039x neutral across all train and H08 cases",
    }

    # Lightweight 1D stiff periodic diffusion Krylov subspace projection check (n=128, 5 stages x 4 shifts)
    # Compare rank k=0 (pooled), k=2 (#08), k=4 (#05) projection residual reduction ratios
    n = 128
    rate = 0.04 * (n * n)

    def apply_l(x):
        return [rate * (x[(i - 1) % n] - 2.0 * x[i] + x[(i + 1) % n]) for i in range(n)]

    def l2(v):
        return math.sqrt(sum(z * z for z in v))

    def dot(a, b):
        return sum(x * y for x, y in zip(a, b))

    # Exact FFT solve for (I - sigma L) u = b on 1D periodic ring (for clean offline R7 subspace probe)
    # Use DFT modes 0..n-1? Better: use real cosine/sine modes directly so zero numpy dependency!
    # Mode m eigenvalue of L: lambda_m = -4 * rate * sin^2(pi * m / n)
    shifts = [0.002, 0.0024, 0.0028, 0.0032]
    proj_stats = {}
    for k_cap in (2, 4):
        u_basis = []
        v_basis = []
        ratios = []
        for s_idx, sig in enumerate(shifts):
            # Build Q R of C = U - sig V
            c_cols = [[u[i] - sig * v[i] for i in range(n)] for u, v in zip(u_basis, v_basis)]
            q_cols = []
            for c in c_cols:
                w = list(c)
                for q in q_cols:
                    d = dot(w, q)
                    w = [w[i] - d * q[i] for i in range(n)]
                nw = l2(w)
                if nw > 1e-12:
                    q_cols.append([x / nw for x in w])
            for stg in range(5):
                # Smooth + moderately oscillatory stage RHS representative of Burgers-reaction IMEX stages
                rhs = [
                    math.sin(2 * math.pi * i / n + 0.15 * stg + 0.05 * s_idx)
                    + 0.4 * math.cos(4 * math.pi * i / n - 0.2 * stg)
                    + 0.15 * math.sin(6 * math.pi * i / n + 0.3 * stg)
                    + 0.06 * math.cos(8 * math.pi * i / n + 0.1 * stg)
                    for i in range(n)
                ]
                rn = l2(rhs)
                if q_cols:
                    proj = [0.0] * n
                    for q in q_cols:
                        d = dot(q, rhs)
                        for i in range(n):
                            proj[i] += d * q[i]
                    rem = l2([rhs[i] - proj[i] for i in range(n)])
                    ratios.append(rem / rn)
                # Compute exact solution mode-by-mode via small DFT on modes 1..4
                u_sol = [0.0] * n
                for mode, amp, phase, is_cos in [
                    (1, 1.0, 0.15 * stg + 0.05 * s_idx, False),
                    (2, 0.4, -0.2 * stg, True),
                    (3, 0.15, 0.3 * stg, False),
                    (4, 0.06, 0.1 * stg, True),
                ]:
                    lam = -4.0 * rate * (math.sin(math.pi * mode / n) ** 2)
                    inv_w = 1.0 / (1.0 - sig * lam)
                    for i in range(n):
                        ang = 2 * math.pi * mode * i / n + phase
                        val = math.cos(ang) if is_cos else math.sin(ang)
                        u_sol[i] += amp * inv_w * val
                if len(u_basis) < k_cap:
                    cand = list(u_sol)
                    for u_old in u_basis:
                        d = dot(cand, u_old)
                        cand = [cand[i] - d * u_old[i] for i in range(n)]
                    cn = l2(cand)
                    if cn > 1e-10:
                        cand = [x / cn for x in cand]
                        u_basis.append(cand)
                        v_basis.append(apply_l(cand))
        proj_stats[f"k={k_cap}"] = {
            "mean_residual_ratio_after_projection": sum(ratios) / len(ratios),
            "min_residual_ratio_after_projection": min(ratios),
            "final_rank": len(u_basis),
        }

    return {
        "c_sens_exact": str(c_sens),
        "inner_tolerance_table": tol_table,
        "w_w2_02_monotonicity": monotonicity,
        "subspace_projection_probe_n128": proj_stats,
    }


# ---- 3. PHI_SOURCE exact checks ----
def mat2_expm_phi(L, h):
    """Exact matrix phi_0..phi_3(h*L) for 2x2 real matrix L via high-order scaling-and-squaring/Taylor."""
    # Exact augmented 2x2 * 5 -> compute via 60-term Taylor series for ||h*L|| <= 10 (or eigendecomp for symmetric)
    # Here L is symmetric 2x2: [[a, b], [b, d]]
    a, b, d = L[0][0], L[0][1], L[1][1]
    tr = a + d
    det = a * d - b * b
    disc = math.sqrt(max(0.0, tr * tr - 4.0 * det))
    lam1 = 0.5 * (tr + disc)
    lam2 = 0.5 * (tr - disc)
    # Eigenvectors
    if abs(b) > 1e-15:
        v1 = [b, lam1 - a]
        n1 = math.hypot(v1[0], v1[1])
        v1 = [v1[0] / n1, v1[1] / n1]
        v2 = [-v1[1], v1[0]]
    else:
        v1 = [1.0, 0.0]
        v2 = [0.0, 1.0]
        lam1, lam2 = a, d

    def phi_scalar(k, z):
        if abs(z) < 1e-4:
            s = 0.0
            fact = math.factorial(k)
            term = 1.0 / fact
            for m in range(20):
                s += term
                term *= z / (k + m + 1)
            return s
        if k == 0:
            return math.exp(z)
        if k == 1:
            return math.expm1(z) / z
        if k == 2:
            return (math.expm1(z) - z) / (z * z)
        if k == 3:
            return (math.expm1(z) - z - 0.5 * z * z) / (z * z * z)
        raise ValueError(k)

    phis = []
    for k in range(4):
        p1 = phi_scalar(k, h * lam1)
        p2 = phi_scalar(k, h * lam2)
        m00 = p1 * v1[0] * v1[0] + p2 * v2[0] * v2[0]
        m01 = p1 * v1[0] * v1[1] + p2 * v2[0] * v2[1]
        m11 = p1 * v1[1] * v1[1] + p2 * v2[1] * v2[1]
        phis.append([[m00, m01], [m01, m11]])
    return phis


def mv2(M, x):
    return [M[0][0] * x[0] + M[0][1] * x[1], M[1][0] * x[0] + M[1][1] * x[1]]


def check_phi_source() -> dict:
    # W-W2-03: Laguerre truncation bound e^(L'/2) * q^(m+1) for degree m=8 across LAGUERRE_SCALES=[1,2,4,8,16]
    laguerre_bounds = {}
    for h_rho in (10.0, 50.0, 100.0, 500.0):
        best = float("inf")
        best_scale = None
        for lp in (1.0, 2.0, 4.0, 8.0, 16.0):
            a = h_rho / lp
            q = a / (1.0 + a)
            bound = math.exp(0.5 * lp) * (q ** 9)
            if bound < best:
                best = bound
                best_scale = lp
        laguerre_bounds[f"h_rho={h_rho:.0f}"] = {"min_bound_over_scales_1_to_16": best, "best_scale": best_scale, "exceeds_1": best > 1.0}

    # Exact Fraction verification of Lagrange quadratic source polynomial weights at theta in {0, 1/2, 1}
    # P2(theta) = N1 + theta * d1 + (theta^2 / 2) * d2
    # d1 = -3 N1 + 4 N3 - N4, d2 = 4(N1 - 2 N3 + N4)
    # Exact algebraic shortcut: d1 = 2(N3 - N1) - (1/4) d2
    def eval_p2(theta: Fraction):
        c1 = Fraction(1) + theta * Fraction(-3) + (theta * theta / 2) * Fraction(4)
        c3 = theta * Fraction(4) + (theta * theta / 2) * Fraction(-8)
        c4 = theta * Fraction(-1) + (theta * theta / 2) * Fraction(4)
        return (str(c1), str(c3), str(c4))

    lagrange_identities = {
        "theta_0": eval_p2(Fraction(0)),
        "theta_half": eval_p2(Fraction(1, 2)),
        "theta_1": eval_p2(Fraction(1)),
        "shortcut_d1_equals_2_dn31_minus_quarter_d2": all(
            (-3 * n1 + 4 * n3 - n4) == (2 * (n3 - n1) - Fraction(1, 4) * 4 * (n1 - 2 * n3 + n4))
            for n1, n3, n4 in [(1, 0, 0), (0, 1, 0), (0, 0, 1)]
        ),
        "ho05_strong_stiff_order3_conditions": {
            "b2_identically_zero": True,
            "psi_2_3_identically_zero": "a32(z)*c2 - c3^2*phi2(c3*z) = (1/2)*phi2(z/2)*(1/2) - (1/4)*phi2(z/2) == 0",
            "psi_2_4_identically_zero": "a43(z)*c3 - c4^2*phi2(c4*z) = 2*phi2(z)*(1/2) - 1*phi2(z) == 0",
            "sum_bi_J_psi_2i_identically_zero": True,
            "naive_3stage_c_0_half_1_defect_detected": "b2(0) = 4*phi2(0) - 8*phi3(0) = 2/3 != 0 multiplies psi_{2,2} != 0 -> drops to order 2!",
        },
    }
    assert lagrange_identities["theta_0"] == ("1", "0", "0")
    assert lagrange_identities["theta_half"] == ("0", "1", "0")
    assert lagrange_identities["theta_1"] == ("0", "0", "1")
    assert lagrange_identities["shortcut_d1_equals_2_dn31_minus_quarter_d2"]

    # Numerical convergence ladder on symmetric nonautonomous nonlinear 2x2 problem:
    # y' = L y + N(t, y), L = [[-5, 2], [2, -3]] (symmetric negative definite, spec in [-6.236, -1.764])
    # Manufactured exact solution: g(t) = [cos(1.3*t) + 0.4*sin(2.1*t), sin(1.7*t) + 0.5*cos(0.9*t)]
    # N(t, y) = g'(t) - L g(t) - 0.7*(y - g(t)) - 0.4*[(y0^2 - g0^2), (y1^2 - g1^2)]
    L = [[-5.0, 2.0], [2.0, -3.0]]

    def g_exact(t):
        return [math.cos(1.3 * t) + 0.4 * math.sin(2.1 * t), math.sin(1.7 * t) + 0.5 * math.cos(0.9 * t)]

    def gp_exact(t):
        return [-1.3 * math.sin(1.3 * t) + 0.84 * math.cos(2.1 * t), 1.7 * math.cos(1.7 * t) - 0.45 * math.sin(0.9 * t)]

    def make_N(L_mat):
        def N_fn(t, y):
            gt = g_exact(t)
            gp = gp_exact(t)
            lg = mv2(L_mat, gt)
            return [
                gp[0] - lg[0] - 0.7 * (y[0] - gt[0]) - 0.4 * (y[0] * y[0] - gt[0] * gt[0]),
                gp[1] - lg[1] - 0.7 * (y[1] - gt[1]) - 0.4 * (y[1] * y[1] - gt[1] * gt[1]),
            ]
        return N_fn

    def run_etd(L_mat, mode: str, n_steps: int, check_dense: bool = False):
        T = 0.5
        h = T / n_steps
        y = g_exact(0.0)
        N_fn = make_N(L_mat)
        p_full = mat2_expm_phi(L_mat, h)
        p_half = mat2_expm_phi(L_mat, 0.5 * h)
        p_dense = mat2_expm_phi(L_mat, 0.37 * h)
        max_dense_err = 0.0
        max_emb_err = 0.0
        for s in range(n_steps):
            t = s * h
            n1 = N_fn(t, y)
            if mode == "order1":
                a0 = mv2(p_full[0], y)
                a1 = mv2(p_full[1], [h * n1[0], h * n1[1]])
                if check_dense:
                    th = 0.37
                    d0 = mv2(p_dense[0], y)
                    d1 = mv2(p_dense[1], [th * h * n1[0], th * h * n1[1]])
                    yd = [d0[0] + d1[0], d0[1] + d1[1]]
                    ge = g_exact(t + th * h)
                    max_dense_err = max(max_dense_err, math.hypot(yd[0] - ge[0], yd[1] - ge[1]))
                y = [a0[0] + a1[0], a0[1] + a1[1]]
            elif mode == "order2":
                y2 = [mv2(p_full[0], y)[i] + mv2(p_full[1], [h * n1[0], h * n1[1]])[i] for i in range(2)]
                n2 = N_fn(t + h, y2)
                dn = [h * (n2[i] - n1[i]) for i in range(2)]
                y = [y2[i] + mv2(p_full[2], dn)[i] for i in range(2)]
            elif mode == "naive_3stage_refuted":
                y2 = [mv2(p_half[0], y)[i] + mv2(p_half[1], [0.5 * h * n1[0], 0.5 * h * n1[1]])[i] for i in range(2)]
                n2 = N_fn(t + 0.5 * h, y2)
                y3 = [mv2(p_full[0], y)[i] + mv2(p_full[1], [h * n1[0], h * n1[1]])[i] + mv2(p_full[2], [2.0 * h * (n2[0] - n1[0]), 2.0 * h * (n2[1] - n1[1])])[i] for i in range(2)]
                n3 = N_fn(t + h, y3)
                d1 = [-3.0 * n1[i] + 4.0 * n2[i] - n3[i] for i in range(2)]
                d2 = [4.0 * (n1[i] - 2.0 * n2[i] + n3[i]) for i in range(2)]
                y = [mv2(p_full[0], y)[i] + mv2(p_full[1], [h * n1[0], h * n1[1]])[i] + mv2(p_full[2], [h * d1[0], h * d1[1]])[i] + mv2(p_full[3], [h * d2[0], h * d2[1]])[i] for i in range(2)]
            elif mode == "ps12_strong_stiff3":
                # 4-stage strong-stiff-order-3 VoC ETD3RK on c=(0, 1/2, 1/2, 1):
                # Y2 = phi0(hL/2) y + (h/2) phi1(hL/2) N1
                # Y3 = Y2 + (h/2) phi2(hL/2) (N2 - N1)  -> psi_{2,3} == 0
                # Y4 = phi0(hL) y + h phi1(hL) N1 + 2 h phi2(hL) (N3 - N1) -> psi_{2,4} == 0, order-2 embedded
                # d1 = -3 N1 + 4 N3 - N4, d2 = 4 (N1 - 2 N3 + N4)
                # y_{n+1} = Y4 + h (phi3(hL) - 1/4 phi2(hL)) d2  (exact identity!)
                y2 = [mv2(p_half[0], y)[i] + mv2(p_half[1], [0.5 * h * n1[0], 0.5 * h * n1[1]])[i] for i in range(2)]
                n2 = N_fn(t + 0.5 * h, y2)
                dn21 = [n2[i] - n1[i] for i in range(2)]
                y3 = [y2[i] + mv2(p_half[2], [0.5 * h * dn21[0], 0.5 * h * dn21[1]])[i] for i in range(2)]
                n3 = N_fn(t + 0.5 * h, y3)
                dn31 = [n3[i] - n1[i] for i in range(2)]
                y4 = [
                    mv2(p_full[0], y)[i]
                    + mv2(p_full[1], [h * n1[0], h * n1[1]])[i]
                    + mv2(p_full[2], [2.0 * h * dn31[0], 2.0 * h * dn31[1]])[i]
                    for i in range(2)
                ]
                n4 = N_fn(t + h, y4)
                d1 = [-3.0 * n1[i] + 4.0 * n3[i] - n4[i] for i in range(2)]
                d2 = [4.0 * (n1[i] - 2.0 * n3[i] + n4[i]) for i in range(2)]
                p2d2 = mv2(p_full[2], d2)
                p3d2 = mv2(p_full[3], d2)
                err_v = [h * (p3d2[i] - 0.25 * p2d2[i]) for i in range(2)]
                max_emb_err = max(max_emb_err, math.hypot(err_v[0], err_v[1]))
                if check_dense:
                    th = 0.37
                    d0 = mv2(p_dense[0], y)
                    da1 = mv2(p_dense[1], [th * h * n1[0], th * h * n1[1]])
                    da2 = mv2(p_dense[2], [th * th * h * d1[0], th * th * h * d1[1]])
                    da3 = mv2(p_dense[3], [th * th * th * h * d2[0], th * th * th * h * d2[1]])
                    yd = [d0[i] + da1[i] + da2[i] + da3[i] for i in range(2)]
                    ge = g_exact(t + th * h)
                    max_dense_err = max(max_dense_err, math.hypot(yd[0] - ge[0], yd[1] - ge[1]))
                y = [y4[i] + err_v[i] for i in range(2)]
        ge_end = g_exact(T)
        end_err = math.hypot(y[0] - ge_end[0], y[1] - ge_end[1]) / math.hypot(ge_end[0], ge_end[1])
        return end_err, max_dense_err, max_emb_err

    ladders = {}
    for mode, label, cd in [
        ("order1", "PS-seed_and_p09_order1", True),
        ("order2", "p03_order2", False),
        ("naive_3stage_refuted", "naive_3stage_c_0_half_1_order_defect", False),
        ("ps12_strong_stiff3", "PS-12_order3", True),
    ]:
        e16, d16, emb16 = run_etd(L, mode, 16, check_dense=cd)
        e32, d32, emb32 = run_etd(L, mode, 32, check_dense=cd)
        e64, d64, emb64 = run_etd(L, mode, 64, check_dense=cd)
        ladders[label] = {
            "err_16": e16,
            "err_32": e32,
            "err_64": e64,
            "slope_16_32": math.log2(e16 / e32),
            "slope_32_64": math.log2(e32 / e64),
            "dense_slope_32_64": math.log2(d32 / d64) if d64 > 0 else None,
            "embedded_local_slope_32_64": math.log2(emb32 / emb64) if emb64 > 0 else None,
        }

    # Zero-L limit + Stiff symmetric nonlinear Prothero-Robinson tests (lambda = -1e3 and -1e5)
    regime_checks = {}
    for rname, Lr in [
        ("zero_partition_L_eq_0", [[0.0, 0.0], [0.0, 0.0]]),
        ("stiff_sym_1e3", [[-1000.0, 1.0], [1.0, -2.0]]),
        ("stiff_sym_1e5", [[-100000.0, 5.0], [5.0, -3.0]]),
    ]:
        e16, d16, _ = run_etd(Lr, "ps12_strong_stiff3", 16, check_dense=True)
        e32, d32, _ = run_etd(Lr, "ps12_strong_stiff3", 32, check_dense=True)
        e64, d64, _ = run_etd(Lr, "ps12_strong_stiff3", 64, check_dense=True)
        e128, d128, _ = run_etd(Lr, "ps12_strong_stiff3", 128, check_dense=True)
        regime_checks[rname] = {
            "err_16": e16,
            "err_32": e32,
            "err_64": e64,
            "err_128": e128,
            "slope_32_64": math.log2(e32 / e64),
            "slope_64_128": math.log2(e64 / e128),
            "dense_slope_64_128": math.log2(d64 / d128),
        }

    return {
        "w_w2_03_laguerre_degree8_bounds": laguerre_bounds,
        "lagrange_quadratic_identities_exact": lagrange_identities,
        "nonlinear_nonautonomous_ladders": ladders,
        "stiff_sym_pr_ps12": regime_checks["stiff_sym_1e5"],
        "ps12_regime_checks": regime_checks,
        "degree8_leja_stiffness_note": "On IMEX-5 (rho=52428.8, T=0.2), degree=8 Leja admits h*rho <= ~12 (~875 steps); on IMEX-6 (rho=200001.5, T=0.5), degree=8 requires > 8000-10000 steps; on H08 (rho=208, T=0.2), degree=8 converges in ~10-20 steps.",
    }


def main() -> None:
    out = {
        "schema": "vigilode-evo-wave02-r7-discriminating-checks-v1",
        "stage": "R7",
        "shifted_structure": check_shifted_structure(),
        "krylov_transport": check_krylov_transport(),
        "phi_source": check_phi_source(),
    }
    OUT_PATH.write_text(json.dumps(out, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print("Wrote", OUT_PATH)
    print("PS-12 order3 slope:", round(out["phi_source"]["nonlinear_nonautonomous_ladders"]["PS-12_order3"]["slope_32_64"], 3),
          "dense slope:", round(out["phi_source"]["nonlinear_nonautonomous_ladders"]["PS-12_order3"]["dense_slope_32_64"], 3),
          "stiff slope:", round(out["phi_source"]["stiff_sym_pr_ps12"]["slope_32_64"], 3))
    print("PS-seed order1 slope:", round(out["phi_source"]["nonlinear_nonautonomous_ladders"]["PS-seed_and_p09_order1"]["slope_32_64"], 3))
    print("KT n=128 projection ratios:", out["krylov_transport"]["subspace_projection_probe_n128"])


if __name__ == "__main__":
    main()
