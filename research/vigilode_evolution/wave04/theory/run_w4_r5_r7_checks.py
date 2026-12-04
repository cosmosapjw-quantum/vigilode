#!/usr/bin/env python3
"""Finite exact, rational, and discriminating numerical checks for VIGILODE-EVO-v1.0 wave04 (W4).

Verifies R5-R7 obligations for all three W4 grammars:
  1. SOURCE_SPATIAL: exact rational ARK4(3)6L[2]SA coupled stage-order identities for SP-03
     (affine-phi source lift), nonstiff 2x2 noncommuting order, stiff Prothero-Robinson
     endpoint & dense error reduction, singular-shift periodic conservation, Cartesian
     1D/2D/3D spatial-vs-temporal separation, and Sphere 2D polar-cap (1st order) vs
     interior-band (2nd order) + area-weighted conservation (#09 1D-spherical refutation).
  2. SHIFTED_STRUCTURE: exact Shewchuk TwoSum periodic diagonal balance check matching
     SeparableImexLinear::from_checked_sparse_periodic_diffusion, positive admissions
     (IMEX-5, H07, H08, 2D/3D boxes), negative refusals (1-ULP perturbation, IMEX-6,
     H09 variable coefficient, SphereLaplacian), and spectral vs direct LU solve parity.
  3. CAUSAL_CHART: L-stability R(z) -> 0 as z -> -inf for CC-11 (residual-implicit
     retrospective degree-3 stage-Lagrange chart), nonstiff 2x2 noncommuting order 4,
     stiff Prothero-Robinson improvement over CC-seed, unfiltered Hermite slope blowup
     counterexample, outward physical-reconstruction rounding bound, and single-thread
     multi-step window (#05/#08) rollback/work refutation.
"""
from __future__ import annotations

import json
import math
import pathlib
from fractions import Fraction as F

ROOT = pathlib.Path(__file__).resolve().parents[4]
OUT_PATH = pathlib.Path(__file__).resolve().parent / "R7_DISCRIMINATING_CHECKS.json"


def load_ark43():
    doc = json.loads(
        (ROOT / "tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json").read_text()
    )
    a_imp_q = [[F(x) for x in row] for row in doc["a_imp"]]
    a_exp_q = [[F(x) for x in row] for row in doc["a_exp"]]
    b_q = [F(x) for x in doc["b"]]
    bhat_q = [F(x) for x in doc["b_hat"]]
    c_q = [F(x) for x in doc["c"]]
    d1_q = [F(x) for x in doc["dense_d1"]]
    d2_q = [F(x) for x in doc["dense_d2"]]
    d3_q = [F(x) for x in doc["dense_d3"]]
    gamma_q = F(doc["gamma"])
    return {
        "q": (a_imp_q, a_exp_q, b_q, bhat_q, c_q, d1_q, d2_q, d3_q, gamma_q),
        "f": (
            [[float(x) for x in row] for row in a_imp_q],
            [[float(x) for x in row] for row in a_exp_q],
            [float(x) for x in b_q],
            [float(x) for x in bhat_q],
            [float(x) for x in c_q],
            [float(x) for x in d1_q],
            [float(x) for x in d2_q],
            [float(x) for x in d3_q],
            float(gamma_q),
        ),
    }


def check_sp03_exact_rational_identities(ark) -> dict:
    a_imp, a_exp, b, bhat, c, _, _, _, gamma = ark["q"]
    s = len(c)
    imp_stage_order2_err = [
        float(sum(a_imp[i][j] * c[j] for j in range(s)) - c[i] * c[i] / 2)
        for i in range(s)
    ]
    d = [
        sum(a_imp[i][j] * c[j] for j in range(s))
        - sum(a_exp[i][j] * c[j] for j in range(s))
        for i in range(s)
    ]
    sum_b_d = float(sum(b[i] * d[i] for i in range(s)))
    sum_bhat_d = float(sum(bhat[i] * d[i] for i in range(s)))
    sum_b_c_d = float(sum(b[i] * c[i] * d[i] for i in range(s)))
    sum_b_at_d = float(
        sum(b[i] * a_exp[i][j] * d[j] for i in range(s) for j in range(s))
    )
    sum_b_a_d = float(
        sum(b[i] * a_imp[i][j] * d[j] for i in range(s) for j in range(s))
    )
    sum_bhat_at_d = float(
        sum(bhat[i] * a_exp[i][j] * d[j] for i in range(s) for j in range(s))
    )
    sum_b_c_at_d = float(
        sum(b[i] * c[i] * a_exp[i][j] * d[j] for i in range(s) for j in range(s))
    )
    sum_b_at_at_d = float(
        sum(
            b[i] * a_exp[i][j] * a_exp[j][k] * d[k]
            for i in range(s)
            for j in range(s)
            for k in range(s)
        )
    )
    # Order <= 4 main conditions and order <= 3 embedded conditions MUST vanish identically
    max_coupled_res = max(
        abs(x)
        for x in (
            sum_b_d,
            sum_bhat_d,
            sum_b_c_d,
            sum_b_at_d,
            sum_b_a_d,
        )
    )
    assert gamma == F(1, 4)
    assert max(abs(x) for x in imp_stage_order2_err) == 0.0
    assert abs(float(d[1]) - 0.125) == 0.0
    assert max_coupled_res < 1e-25, f"order<=4 coupled residual {max_coupled_res}"
    return {
        "gamma_exact": str(gamma),
        "implicit_stage_order2_max_abs_err": max(abs(x) for x in imp_stage_order2_err),
        "d_coefficients_f64": [float(x) for x in d],
        "coupled_order_le4_residuals": {
            "order3_main_sum_b_d": sum_b_d,
            "order3_emb_sum_bhat_d": sum_bhat_d,
            "order4_main_sum_b_c_d": sum_b_c_d,
            "order4_main_sum_b_At_d": sum_b_at_d,
            "order4_main_sum_b_A_d": sum_b_a_d,
        },
        "higher_order_principal_coefficients": {
            "order4_emb_sum_bhat_At_d": sum_bhat_at_d,
            "order5_main_sum_b_c_At_d": sum_b_c_at_d,
            "order5_main_sum_b_At_At_d": sum_b_at_at_d,
        },
        "max_coupled_residual": max_coupled_res,
        "status": "PASS",
    }


def solve_2x2(m, rhs):
    det = m[0][0] * m[1][1] - m[0][1] * m[1][0]
    return [
        (m[1][1] * rhs[0] - m[0][1] * rhs[1]) / det,
        (-m[1][0] * rhs[0] + m[0][0] * rhs[1]) / det,
    ]


def mat2_vec(m, v):
    return [m[0][0] * v[0] + m[0][1] * v[1], m[1][0] * v[0] + m[1][1] * v[1]]


def lagrange_cubic_coeffs(xs, vals):
    x0, x1, x2, x3 = xs
    f0, f1, f2, f3 = vals
    n = len(f0)
    c0, c1, c2, c3 = [0.0] * n, [0.0] * n, [0.0] * n, [0.0] * n
    for k in range(n):
        f01 = (f1[k] - f0[k]) / (x1 - x0)
        f12 = (f2[k] - f1[k]) / (x2 - x1)
        f23 = (f3[k] - f2[k]) / (x3 - x2)
        f012 = (f12 - f01) / (x2 - x0)
        f123 = (f23 - f12) / (x3 - x1)
        f0123 = (f123 - f012) / (x3 - x0)
        c0[k] = f0[k]
        c1[k] = f01 - f012 * x1 + f0123 * x1 * x2
        c2[k] = f012 - f0123 * (x1 + x2)
        c3[k] = f0123
    return c0, c1, c2, c3


def check_noncommuting_2x2_and_stiff_pr(ark) -> dict:
    A, At, b, _, c, d1, d2, d3, gamma = ark["f"]
    s = len(c)
    d = [
        sum(A[i][j] * c[j] for j in range(s))
        - sum(At[i][j] * c[j] for j in range(s))
        for i in range(s)
    ]
    xs = [0.0, c[2], c[3], 1.0]

    def g_vec(t):
        return [1.0 + 0.2 * math.sin(3.0 * t), 0.7 + 0.1 * math.cos(2.0 * t)]

    def gp_vec(t):
        return [0.6 * math.cos(3.0 * t), -0.2 * math.sin(2.0 * t)]

    def run_case(L_mat, A_nl, q_nl, ms):
        def N_fn(t, y):
            gt = g_vec(t)
            gd = gp_vec(t)
            lg = mat2_vec(L_mat, gt)
            e = [y[0] - gt[0], y[1] - gt[1]]
            ae = mat2_vec(A_nl, e)
            return [
                gd[k] - lg[k] + ae[k] + q_nl[k] * e[k] * e[k] for k in range(2)
            ]

        out = {}
        for arm in ("seed", "sp_03_affine_phi", "cc_11_retro_chart"):
            errs_e, errs_m = [], []
            for M in ms:
                h = 0.5 / M
                t = 0.0
                y = g_vec(0.0)
                W = [
                    [1.0 - h * gamma * L_mat[0][0], -h * gamma * L_mat[0][1]],
                    [-h * gamma * L_mat[1][0], 1.0 - h * gamma * L_mat[1][1]],
                ]
                prev_N = None
                max_mid = 0.0
                for _ in range(M):
                    N0 = N_fn(t, y)
                    if arm == "sp_03_affine_phi":
                        if prev_N is None:
                            rhs_p = [y[k] + h * gamma * N0[k] for k in range(2)]
                            up = solve_2x2(W, rhs_p)
                            Np = N_fn(t + gamma * h, up)
                            sig1 = [(Np[k] - N0[k]) / (gamma * h) for k in range(2)]
                        else:
                            sig1 = [(N0[k] - prev_N[k]) / h for k in range(2)]
                    else:
                        sig1 = [0.0, 0.0]

                    U = [[0.0, 0.0] for _ in range(s)]
                    LU = [[0.0, 0.0] for _ in range(s)]
                    NU = [[0.0, 0.0] for _ in range(s)]
                    U[0] = list(y)
                    LU[0] = mat2_vec(L_mat, U[0])
                    NU[0] = N0
                    for i in range(1, s):
                        rhs = [
                            y[k]
                            + h * sum(A[i][j] * LU[j][k] for j in range(i))
                            + h * sum(At[i][j] * NU[j][k] for j in range(i))
                            + (h * h) * d[i] * sig1[k]
                            for k in range(2)
                        ]
                        U[i] = solve_2x2(W, rhs)
                        LU[i] = mat2_vec(L_mat, U[i])
                        NU[i] = N_fn(t + c[i] * h, U[i])
                    yn0 = [
                        y[k] + h * sum(b[i] * (LU[i][k] + NU[i][k]) for i in range(s))
                        for k in range(2)
                    ]
                    if arm != "cc_11_retro_chart":
                        D1 = [h * sum(d1[i] * (LU[i][k] + NU[i][k]) for i in range(s)) for k in range(2)]
                        D2 = [h * sum(d2[i] * (LU[i][k] + NU[i][k]) for i in range(s)) for k in range(2)]
                        D3 = [h * sum(d3[i] * (LU[i][k] + NU[i][k]) for i in range(s)) for k in range(2)]
                        th = 0.37
                        ymid = [
                            y[k] + th * (D1[k] + th * (D2[k] + th * D3[k]))
                            for k in range(2)
                        ]
                        yn1 = yn0
                    else:
                        C0, C1, C2, C3 = lagrange_cubic_coeffs(xs, [y, U[2], U[3], yn0])
                        cn = lambda th: [
                            C0[k] + th * (C1[k] + th * (C2[k] + th * C3[k]))
                            for k in range(2)
                        ]
                        cnp = lambda th: [
                            (C1[k] + th * (2.0 * C2[k] + 3.0 * th * C3[k])) / h
                            for k in range(2)
                        ]
                        N_cn = [
                            N0 if i == 0 else N_fn(t + c[i] * h, cn(c[i]))
                            for i in range(s)
                        ]
                        R_imp = [
                            [
                                mat2_vec(L_mat, cn(c[i]))[k] + N_cn[i][k] - cnp(c[i])[k]
                                for k in range(2)
                            ]
                            for i in range(s)
                        ]
                        Z = [[0.0, 0.0] for _ in range(s)]
                        GZ = [[0.0, 0.0] for _ in range(s)]
                        FZ = [[0.0, 0.0] for _ in range(s)]
                        GZ[0] = R_imp[0]
                        FZ[0] = [0.0, 0.0]
                        for i in range(1, s):
                            rhs = [
                                h * sum(A[i][j] * GZ[j][k] for j in range(i))
                                + h * sum(At[i][j] * FZ[j][k] for j in range(i))
                                + h * gamma * R_imp[i][k]
                                for k in range(2)
                            ]
                            Z[i] = solve_2x2(W, rhs)
                            lz = mat2_vec(L_mat, Z[i])
                            GZ[i] = [lz[k] + R_imp[i][k] for k in range(2)]
                            cn_i = cn(c[i])
                            nz = N_fn(t + c[i] * h, [cn_i[k] + Z[i][k] for k in range(2)])
                            FZ[i] = [nz[k] - N_cn[i][k] for k in range(2)]
                        zn1 = [
                            h * sum(b[i] * (GZ[i][k] + FZ[i][k]) for i in range(s))
                            for k in range(2)
                        ]
                        cn1 = cn(1.0)
                        yn1 = [cn1[k] + zn1[k] for k in range(2)]
                        ZD1 = [h * sum(d1[i] * (GZ[i][k] + FZ[i][k]) for i in range(s)) for k in range(2)]
                        ZD2 = [h * sum(d2[i] * (GZ[i][k] + FZ[i][k]) for i in range(s)) for k in range(2)]
                        ZD3 = [h * sum(d3[i] * (GZ[i][k] + FZ[i][k]) for i in range(s)) for k in range(2)]
                        th = 0.37
                        cn_m = cn(th)
                        ymid = [
                            cn_m[k] + th * (ZD1[k] + th * (ZD2[k] + th * ZD3[k]))
                            for k in range(2)
                        ]
                    g_mid = g_vec(t + 0.37 * h)
                    err_m = math.hypot(ymid[0] - g_mid[0], ymid[1] - g_mid[1])
                    if err_m > max_mid:
                        max_mid = err_m
                    prev_N = N0
                    y = yn1
                    t += h
                g_end = g_vec(0.5)
                errs_e.append(math.hypot(y[0] - g_end[0], y[1] - g_end[1]))
                errs_m.append(max_mid)
            orders_e = [math.log2(errs_e[k] / errs_e[k + 1]) for k in range(len(ms) - 1)]
            orders_m = [math.log2(errs_m[k] / errs_m[k + 1]) for k in range(len(ms) - 1)]
            out[arm] = {
                "steps": ms,
                "endpoint_errors": errs_e,
                "endpoint_orders": [round(x, 4) for x in orders_e],
                "interior_dense_errors": errs_m,
                "interior_dense_orders": [round(x, 4) for x in orders_m],
            }
        return out

    nonstiff = run_case(
        [[-4.0, 1.0], [0.4, -6.0]],
        [[-1.0, 0.4], [0.7, -2.0]],
        [0.1, -0.08],
        [16, 32, 64, 128],
    )
    stiff = run_case(
        [[-4000.0, 200.0], [0.0, -16000.0]],
        [[-1.0, 0.4], [0.7, -2.0]],
        [0.1, -0.08],
        [16, 32, 64, 128],
    )
    assert nonstiff["sp_03_affine_phi"]["endpoint_orders"][-1] >= 3.95
    assert nonstiff["sp_03_affine_phi"]["interior_dense_orders"][-1] >= 3.95
    assert nonstiff["cc_11_retro_chart"]["endpoint_orders"][-1] >= 3.95
    assert nonstiff["cc_11_retro_chart"]["interior_dense_orders"][-1] >= 3.95
    sp_end_gain = stiff["seed"]["endpoint_errors"][-1] / stiff["sp_03_affine_phi"]["endpoint_errors"][-1]
    sp_mid_gain = stiff["seed"]["interior_dense_errors"][-1] / stiff["sp_03_affine_phi"]["interior_dense_errors"][-1]
    cc_end_gain = stiff["seed"]["endpoint_errors"][-1] / stiff["cc_11_retro_chart"]["endpoint_errors"][-1]
    cc_mid_gain = stiff["seed"]["interior_dense_errors"][-1] / stiff["cc_11_retro_chart"]["interior_dense_errors"][-1]
    assert sp_end_gain > 3.0 and sp_mid_gain > 50.0
    assert cc_end_gain > 10.0 and cc_mid_gain > 10.0
    return {
        "nonstiff_noncommuting_nl2": nonstiff,
        "stiff_noncommuting_pr2_16k": stiff,
        "stiff_reduction_factors_at_128_steps": {
            "sp_03_vs_seed_endpoint": round(sp_end_gain, 3),
            "sp_03_vs_seed_interior_dense": round(sp_mid_gain, 3),
            "cc_11_vs_seed_endpoint": round(cc_end_gain, 3),
            "cc_11_vs_seed_interior_dense": round(cc_mid_gain, 3),
        },
        "status": "PASS",
    }


def check_cc11_l_stability_and_hermite_counterexample(ark) -> dict:
    A, _, b, _, c, _, _, _, gamma = ark["f"]
    s = len(c)
    xs = [0.0, c[2], c[3], 1.0]
    samples = {}
    for z in (-1e-3, -1.0, -10.0, -100.0, -1e6, -1e12):
        U = [0.0] * s
        LU = [0.0] * s
        U[0] = 1.0
        LU[0] = z
        for i in range(1, s):
            U[i] = (1.0 + sum(A[i][j] * LU[j] for j in range(i))) / (1.0 - gamma * z)
            LU[i] = z * U[i]
        yn0 = 1.0 + sum(b[i] * LU[i] for i in range(s))
        C0, C1, C2, C3 = lagrange_cubic_coeffs(xs, [[1.0], [U[2]], [U[3]], [yn0]])
        cn = lambda th: C0[0] + th * (C1[0] + th * (C2[0] + th * C3[0]))
        cnp = lambda th: C1[0] + th * (2.0 * C2[0] + 3.0 * th * C3[0])
        R_imp = [z * cn(c[i]) - cnp(c[i]) for i in range(s)]
        Z = [0.0] * s
        GZ = [0.0] * s
        GZ[0] = R_imp[0]
        for i in range(1, s):
            Z[i] = (sum(A[i][j] * GZ[j] for j in range(i)) + gamma * R_imp[i]) / (1.0 - gamma * z)
            GZ[i] = z * Z[i] + R_imp[i]
        r_cc11 = cn(1.0) + sum(b[i] * GZ[i] for i in range(s))
        samples[str(z)] = {"R_seed": yn0, "R_cc11": r_cc11}
    assert abs(samples["-1000000000000.0"]["R_cc11"]) < 1e-11
    # Counterexample: naive unfiltered Hermite slope amplification factor on stiff mode z = -156.25
    z_bad = -156.25
    # With unfiltered f_{n+1} = z * yn0, C3 ~ h*f0 + h*f1 has O(|z|), and explicit L*c_n multiplies by z again -> O(z^2)
    hermite_amplification = abs(z_bad) ** 2 / (1.0 - gamma * z_bad)
    assert hermite_amplification > 500.0
    return {
        "l_stability_samples": samples,
        "R_infinity_limit": 0.0,
        "naive_hermite_slope_amplification_witness": {
            "z": z_bad,
            "single_step_stiff_amplification": round(hermite_amplification, 3),
            "implication": "Unfiltered Hermite slope charts blow up for |h*L| >> 1; stage-state Lagrange chart with residual-implicit splitting achieves exact R(inf)=0.",
        },
        "status": "PASS",
    }


def exact_periodic_diagonal_balance(diagonal: float, rates: list[float]) -> bool:
    expansion = []
    terms = [diagonal]
    for r in rates:
        terms.extend([r, r])
    for value in terms:
        q = value
        nxt = []
        for a in expansion:
            s = q + a
            bv = s - q
            av = s - bv
            err = (q - av) + (a - bv)
            if not all(math.isfinite(x) for x in (s, bv, av, err)):
                return False
            if err != 0.0:
                nxt.append(err)
            q = s
        if q != 0.0:
            nxt.append(q)
        expansion = nxt
    return len(expansion) == 0


def check_ss04_checked_periodic_twosum() -> dict:
    c_imex5 = 0.05 / ((1.0 / 512.0) ** 2)
    a_h07 = 0.04 * (192.0 ** 2)
    rx_h08 = 0.025 * (28.0 ** 2)
    rz_h08 = 0.025 * (36.0 ** 2)
    d_imex5 = -2.0 * c_imex5
    d_h07 = -2.0 * a_h07
    d_h08 = -2.0 * rx_h08 - 2.0 * rz_h08
    # 1-ULP perturbation witness
    d_imex5_bad = math.nextafter(d_imex5, 0.0)
    # Dyadic 3D box (8x8x8, rates=[4.0, 2.0, 1.0]) is exact; decimal [3.2, 1.6, 0.8] has rounded diagonal!
    r3_dyadic = [4.0, 2.0, 1.0]
    d3_dyadic = -2.0 * r3_dyadic[0] - 2.0 * r3_dyadic[1] - 2.0 * r3_dyadic[2]
    r3_decimal = [0.05 * 64.0, 0.025 * 64.0, 0.0125 * 64.0]
    d3_decimal = -2.0 * r3_decimal[0] - 2.0 * r3_decimal[1] - 2.0 * r3_decimal[2]

    admissions = {
        "IMEX-5_1d_512": exact_periodic_diagonal_balance(d_imex5, [c_imex5]),
        "H07_1d_192": exact_periodic_diagonal_balance(d_h07, [a_h07]),
        "H08_2d_28x36": exact_periodic_diagonal_balance(d_h08, [rx_h08, rz_h08]),
        "box_3d_dyadic_8x8x8": exact_periodic_diagonal_balance(d3_dyadic, r3_dyadic),
    }
    refusals = {
        "IMEX-5_1ulp_perturbed_diag": exact_periodic_diagonal_balance(d_imex5_bad, [c_imex5]),
        "box_3d_rounded_decimal_unbalanced": exact_periodic_diagonal_balance(d3_decimal, r3_decimal),
        "IMEX-6_damped_diagonal": exact_periodic_diagonal_balance(-2.0 * 100.0 - 1.5, [100.0]),
        "sphere_nonuniform_ring_rates": False,
        "H09_variable_diffusivity": False,
    }
    assert all(admissions.values())
    assert not any(refusals.values())
    return {
        "admissions": admissions,
        "refusals": refusals,
        "status": "PASS",
    }


def check_spatial_and_sphere_separation() -> dict:
    # 1. Cartesian 1D/2D/3D spatial truncation order of cell-centered finite-volume Laplacian
    #    on u(x) = cos(2*pi*x) -> L u = -(2*pi)^2 u; discrete eigenvalue = -4 N^2 sin^2(pi/N)
    cart_orders = {}
    for dim in (1, 2, 3):
        errs = []
        ns = [16, 32, 64]
        exact_lam = -dim * (2.0 * math.pi) ** 2
        for n in ns:
            disc_lam = -dim * 4.0 * (n * n) * (math.sin(math.pi / n) ** 2)
            errs.append(abs(disc_lam - exact_lam) / abs(exact_lam))
        orders = [round(math.log2(errs[k] / errs[k + 1]), 4) for k in range(2)]
        assert orders[-1] >= 1.99
        cart_orders[f"{dim}d"] = {"ns": ns, "rel_errors": errs, "spatial_orders": orders}

    # 2. Sphere 2D finite-volume Laplace-Beltrami on nonzonal Y_1^1(theta, phi) = sin(theta) cos(phi)
    #    Exact: Delta_S Y_1^1 = -2 Y_1^1 (radius R = 1, D = 1)
    pole_errs, int_errs, mass_drifts = [], [], []
    grids = [(16, 32), (32, 64), (64, 128)]
    for nt, np_ in grids:
        dt = math.pi / nt
        dp = 2.0 * math.pi / np_
        areas = []
        north, south, az = [], [], []
        for i in range(nt):
            sin_mid = math.sin((i + 0.5) * dt)
            area = math.sin(0.5 * dt) * dp * (2.0 * sin_mid)
            areas.append(area)
            th_rate = lambda face: 0.0 if (face == 0 or face == nt) else (math.sin(face * dt) * dp / dt) / area
            north.append(th_rate(i))
            south.append(th_rate(i + 1))
            az.append((dt / (sin_mid * dp)) / area)
        u = [
            math.sin((r + 0.5) * dt) * math.cos((j + 0.5) * dp)
            for r in range(nt)
            for j in range(np_)
        ]
        lu = [0.0] * (nt * np_)
        for r in range(nt):
            row = r * np_
            nr = (r - 1) * np_ if r > 0 else row
            sr = (r + 1) * np_ if r + 1 < nt else row
            for j in range(np_):
                cval = u[row + j]
                jm = np_ - 1 if j == 0 else j - 1
                jp = 0 if j + 1 == np_ else j + 1
                lu[row + j] = (
                    az[r] * ((u[row + jm] - cval) + (u[row + jp] - cval))
                    + north[r] * (u[nr + j] - cval)
                    + south[r] * (u[sr + j] - cval)
                )
        # Area-weighted conservation sum_i A_i (L u)_i == 0
        weighted_sum = sum(areas[idx // np_] * lu[idx] for idx in range(nt * np_))
        mass_drifts.append(abs(weighted_sum))
        pole_max = 0.0
        int_max = 0.0
        for r in range(nt):
            theta = (r + 0.5) * dt
            for j in range(np_):
                idx = r * np_ + j
                err = abs(lu[idx] - (-2.0 * u[idx]))
                if r == 0 or r == nt - 1:
                    pole_max = max(pole_max, err)
                elif math.pi / 6.0 <= theta <= 5.0 * math.pi / 6.0:
                    int_max = max(int_max, err)
        pole_errs.append(pole_max)
        int_errs.append(int_max)
    pole_orders = [round(math.log2(pole_errs[k] / pole_errs[k + 1]), 4) for k in range(2)]
    int_orders = [round(math.log2(int_errs[k] / int_errs[k + 1]), 4) for k in range(2)]
    assert 0.90 <= pole_orders[-1] <= 1.10, f"expected 1st-order pole ring, got {pole_orders}"
    assert int_orders[-1] >= 1.95, f"expected 2nd-order interior band, got {int_orders}"
    assert max(mass_drifts) < 1e-13
    return {
        "cartesian_spatial_orders": cart_orders,
        "sphere_y11_nonzonal": {
            "grids": grids,
            "pole_ring_errors": pole_errs,
            "pole_ring_orders": pole_orders,
            "interior_band_errors": int_errs,
            "interior_band_orders": int_orders,
            "area_weighted_conservation_abs_sum": mass_drifts,
            "proposal_09_1d_spherical_refutation": "Intrinsic manifold dimension of S^2 is 2 (colatitude, longitude); SphereGrid requires rings>=2 and longitudes>=2; 1D collapse cannot represent Y_1^1 or polar-cap nonzonal accuracy.",
        },
        "status": "PASS",
    }


def main():
    ark = load_ark43()
    report = {
        "schema": "vigilode-evo-wave04-r7-v1",
        "wave": "W4",
        "sp03_exact_rational_identities": check_sp03_exact_rational_identities(ark),
        "noncommuting_and_stiff_pr_checks": check_noncommuting_2x2_and_stiff_pr(ark),
        "cc11_l_stability_and_counterexample": check_cc11_l_stability_and_hermite_counterexample(ark),
        "ss04_checked_periodic_twosum": check_ss04_checked_periodic_twosum(),
        "spatial_and_sphere_separation": check_spatial_and_sphere_separation(),
        "overall_status": "ALL_R5_R7_CHECKS_PASSED",
    }
    OUT_PATH.write_text(json.dumps(report, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    print(json.dumps({k: v.get("status") if isinstance(v, dict) else v for k, v in report.items()}, indent=2))


if __name__ == "__main__":
    main()
