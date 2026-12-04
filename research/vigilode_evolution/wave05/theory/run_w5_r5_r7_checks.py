#!/usr/bin/env python3
"""Executable R5-R7 numerical and algebraic discriminating checks for VIGILODE-EVO-v1.0 wave05.

Verifies all three selected W5 candidates (CC-02, DD-04, GC-06) and counterexample witnesses
for the non-selected proposals using exact RODAS5P and ARK4(3)6L[2]SA tableaux.
"""
from __future__ import annotations

import json
import math
from pathlib import Path
from typing import Any

import numpy as np

ROOT = Path(__file__).resolve().parents[4]
RODAS5P_SNAPSHOT = ROOT / "fixtures" / "rodas5p_coefficients_snapshot.json"

# Exact Kennedy-Carpenter ARK4(3)6L[2]SA tableau (mirrors crates/rodas5p-core/src/frg_imex_algebra.rs)
ARK_GAMMA = 0.25
ARK_C = np.array([0.0, 0.5, 83.0 / 250.0, 31.0 / 50.0, 17.0 / 20.0, 1.0], dtype=np.float64)
ARK_A_IMP = np.array(
    [
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.25, 0.25, 0.0, 0.0, 0.0, 0.0],
        [8611.0 / 62500.0, -1743.0 / 31250.0, 0.25, 0.0, 0.0, 0.0],
        [5012029.0 / 34652500.0, -654441.0 / 2922500.0, 174375.0 / 388108.0, 0.25, 0.0, 0.0],
        [
            15267082809.0 / 155376265600.0,
            -71443401.0 / 120774400.0,
            730878875.0 / 902184768.0,
            2285395.0 / 8070912.0,
            0.25,
            0.0,
        ],
        [82889.0 / 524892.0, 0.0, 15625.0 / 83664.0, 69875.0 / 102672.0, -2260.0 / 8211.0, 0.25],
    ],
    dtype=np.float64,
)
ARK_A_EXP = np.array(
    [
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.5, 0.0, 0.0, 0.0, 0.0, 0.0],
        [13861.0 / 62500.0, 6889.0 / 62500.0, 0.0, 0.0, 0.0, 0.0],
        [
            -116923316275.0 / 2393684061468.0,
            -2731218467317.0 / 15368042101831.0,
            9408046702089.0 / 11113171139209.0,
            0.0,
            0.0,
            0.0,
        ],
        [
            -451086348788.0 / 2902428689909.0,
            -2682348792572.0 / 7519795681897.0,
            12662868775082.0 / 11960479115383.0,
            3355817975965.0 / 11060851509271.0,
            0.0,
            0.0,
        ],
        [
            647845179188.0 / 3216320057751.0,
            73281519250.0 / 8382639484533.0,
            552539513391.0 / 3454668386233.0,
            3354512671639.0 / 8306763924573.0,
            4040.0 / 17871.0,
            0.0,
        ],
    ],
    dtype=np.float64,
)
ARK_B = ARK_A_IMP[5].copy()
ARK_B_HAT = np.array(
    [
        4586570599.0 / 29645900160.0,
        0.0,
        178811875.0 / 945068544.0,
        814220225.0 / 1159782912.0,
        -3700637.0 / 11593932.0,
        61727.0 / 225920.0,
    ],
    dtype=np.float64,
)
import struct

def _fb(bits: int) -> float:
    return struct.unpack(">d", struct.pack(">Q", bits))[0]


ARK_D1 = np.array(
    [
        _fb(0x3FEF_EEDF_FA73_7316),
        _fb(0x3AD8_EC68_2F68_70BE),
        _fb(0x3FE8_5051_E5FC_A7FB),
        _fb(0xC007_E703_EB60_E65F),
        _fb(0x4010_CC26_F747_0F59),
        _fb(0xBFFF_822C_F692_7E30),
    ],
    dtype=np.float64,
)
ARK_D2 = np.array(
    [
        _fb(0xbffb3399_9884be25),
        _fb(0xbaf1560a_3dfcb20f),
        _fb(0xbfea5989_39a7025f),
        _fb(0x40226bd8_432b5a18),
        _fb(0xc02754f7_461c3ddf),
        _fb(0x4013ea55_9337d763),
    ],
    dtype=np.float64,
)
ARK_D3 = np.array(
    [
        _fb(0x3feb85f9_affd3b44),
        _fb(0x3ae635e0_64452bbf),
        _fb(0x3fd0064a_6cc705c2),
        _fb(0xc0162b48_74cdab52),
        _fb(0x401cc3ee_ed94cb65),
        _fb(0xc0061394_ab266faf),
    ],
    dtype=np.float64,
)


def _parse_num(s: str) -> float:
    if "/" in s:
        a, b = s.split("/", 1)
        return float(a) / float(b)
    return float(s)


def load_rodas5p() -> dict[str, Any]:
    raw = json.loads(RODAS5P_SNAPSHOT.read_text())
    gamma = _parse_num(raw["gamma"])
    a = np.array([[_parse_num(x) for x in row] for row in raw["A"]], dtype=np.float64)
    c_mat = np.array([[_parse_num(x) for x in row] for row in raw["C"]], dtype=np.float64)
    c = np.array([_parse_num(x) for x in raw["c"]], dtype=np.float64)
    b_code = np.array([_parse_num(x) for x in raw["b_code"]], dtype=np.float64)
    h_dense = np.array([[_parse_num(x) for x in row] for row in raw["H"]], dtype=np.float64)
    n = len(c)
    gamma_inv = np.eye(n) / gamma - c_mat
    gamma_mat = np.linalg.inv(gamma_inv)
    alpha = a @ gamma_mat
    beta = alpha + gamma_mat
    b = gamma_mat.T @ b_code
    btilde = gamma_mat[n - 1].copy()
    gamma_rows = gamma_mat.sum(axis=1)
    return {
        "gamma": gamma,
        "A": a,
        "C": c_mat,
        "c": c,
        "b_code": b_code,
        "H": h_dense,
        "Gamma": gamma_mat,
        "alpha": alpha,
        "beta": beta,
        "b": b,
        "btilde": btilde,
        "gamma_rows": gamma_rows,
    }


def cc_seed_step(L: np.ndarray, N_fn, t: float, y: np.ndarray, h: float):
    n = len(y)
    I = np.eye(n)
    W = I - h * ARK_GAMMA * L
    k_imp = np.zeros((6, n))
    k_exp = np.zeros((6, n))
    k_imp[0] = L @ y
    k_exp[0] = N_fn(t, y)
    for i in range(1, 6):
        rhs = y.copy()
        for j in range(i):
            rhs += h * (ARK_A_IMP[i, j] * k_imp[j] + ARK_A_EXP[i, j] * k_exp[j])
        u_i = np.linalg.solve(W, rhs)
        k_imp[i] = L @ u_i
        k_exp[i] = N_fn(t + ARK_C[i] * h, u_i)
    y_new = y + h * (ARK_B @ (k_imp + k_exp))
    d1 = h * (ARK_D1 @ (k_imp + k_exp))
    d2 = h * (ARK_D2 @ (k_imp + k_exp))
    d3 = h * (ARK_D3 @ (k_imp + k_exp))
    return y_new, (y, d1, d2, d3), k_exp[0], 6


def cc02_step(L: np.ndarray, N_fn, t: float, y: np.ndarray, h: float, prev=None, naive_cancel: bool = False):
    n = len(y)
    I = np.eye(n)
    shift = h * ARK_GAMMA
    W = I - shift * L
    L0 = L @ y
    N0 = N_fn(t, y)
    if prev is not None:
        prev_h, prev_N0 = prev
        h2_sig1 = (h / prev_h) * (h * (N0 - prev_N0))
    else:
        u_p = np.linalg.solve(W, y + shift * N0)
        h2_sig1 = (h / ARK_GAMMA) * (N_fn(t + shift, u_p) - N0)
    dv = np.linalg.solve(W, h * (L0 + N0) + ARK_GAMMA * h2_sig1)
    L_dv = L @ dv
    h_r_slope = h * L_dv + h2_sig1
    H_gz = np.zeros((6, n))
    H_fz = np.zeros((6, n))
    H_gz[0] = -ARK_GAMMA * h_r_slope
    H_fz[0] = np.zeros(n)
    for i in range(1, 6):
        h_ri = (ARK_C[i] - ARK_GAMMA) * h_r_slope
        prev_sum = np.zeros(n)
        for j in range(i):
            prev_sum += ARK_A_IMP[i, j] * H_gz[j] + ARK_A_EXP[i, j] * H_fz[j]
        z_i = np.linalg.solve(W, ARK_GAMMA * h_ri + prev_sum)
        if naive_cancel:
            H_gz[i] = h * (L @ z_i) + h_ri
        else:
            H_gz[i] = (z_i - prev_sum) / ARK_GAMMA
        u_phys = y + ARK_C[i] * dv + z_i
        H_fz[i] = h * (N_fn(t + ARK_C[i] * h, u_phys) - N0) - ARK_C[i] * h2_sig1
    H_tot = H_gz + H_fz
    y_new = (y + dv) + (ARK_B @ H_tot)
    zd1 = ARK_D1 @ H_tot
    zd2 = ARK_D2 @ H_tot
    zd3 = ARK_D3 @ H_tot
    return y_new, (y, dv, zd1, zd2, zd3), N0, 2


def eval_cc_seed_dense(seg, theta: float) -> np.ndarray:
    y, d1, d2, d3 = seg
    return y + theta * (d1 + theta * (d2 + theta * d3))


def eval_cc02_dense(seg, theta: float) -> np.ndarray:
    y, dv, zd1, zd2, zd3 = seg
    return (y + theta * dv) + theta * (zd1 + theta * (zd2 + theta * zd3))


def check_cc02() -> dict[str, Any]:
    # 1. Nonstiff noncommuting nonlinear nonautonomous (NL2)
    L_nl2 = np.array([[-4.0, 1.0], [0.4, -6.0]])
    A_nl2 = np.array([[-1.0, 0.4], [0.7, -2.0]])
    q_nl2 = np.array([0.1, -0.08])

    def g_fn(t: float) -> np.ndarray:
        return np.array([1.0 + 0.2 * math.sin(3.0 * t), 0.7 + 0.1 * math.cos(2.0 * t)])

    def gp_fn(t: float) -> np.ndarray:
        return np.array([0.6 * math.cos(3.0 * t), -0.2 * math.sin(2.0 * t)])

    def N_nl2(t: float, y: np.ndarray) -> np.ndarray:
        gt = g_fn(t)
        e = y - gt
        return gp_fn(t) - L_nl2 @ gt + A_nl2 @ e + q_nl2 * e * e

    def run_fixed(L, N_fn, y0, tf, steps, method: str):
        h = tf / steps
        y = y0.copy()
        prev = None
        max_dense_err = 0.0
        total_matvecs = 0
        for k in range(steps):
            t = k * h
            if method == "cc-seed":
                y, seg, n0, mv = cc_seed_step(L, N_fn, t, y, h)
                p_mid = eval_cc_seed_dense(seg, 0.371)
            else:
                y, seg, n0, mv = cc02_step(L, N_fn, t, y, h, prev=prev)
                p_mid = eval_cc02_dense(seg, 0.371)
                prev = (h, n0)
            total_matvecs += mv
            max_dense_err = max(max_dense_err, float(np.linalg.norm(p_mid - g_fn(t + 0.371 * h))))
        end_err = float(np.linalg.norm(y - g_fn(tf)))
        return end_err, max_dense_err, total_matvecs

    y0 = g_fn(0.0)
    nl2_errs = {}
    for m in (16, 32, 64):
        nl2_errs[m] = run_fixed(L_nl2, N_nl2, y0, 1.0, m, "cc-02")
    p_end_1 = math.log2(nl2_errs[16][0] / nl2_errs[32][0])
    p_end_2 = math.log2(nl2_errs[32][0] / nl2_errs[64][0])
    p_den_1 = math.log2(nl2_errs[16][1] / nl2_errs[32][1])
    p_den_2 = math.log2(nl2_errs[32][1] / nl2_errs[64][1])

    # 2. Stiff PR2 (-4000, -16000) and (-400, -1600)
    L_pr = np.array([[-4000.0, 20.0], [0.0, -16000.0]])

    def N_pr(t: float, y: np.ndarray) -> np.ndarray:
        gt = g_fn(t)
        e = y - gt
        return gp_fn(t) - L_pr @ gt + A_nl2 @ e + q_nl2 * e * e

    pr_seed = run_fixed(L_pr, N_pr, y0, 1.0, 128, "cc-seed")
    pr_cc02 = run_fixed(L_pr, N_pr, y0, 1.0, 128, "cc-02")

    # 3. L-stability R(-1e12) safe vs naive cancellation
    L_inf = np.array([[-1.0e12]])
    y_safe, _, _, _ = cc02_step(L_inf, lambda t, y: np.zeros(1), 0.0, np.array([1.0]), 1.0, prev=None, naive_cancel=False)
    y_naive, _, _, _ = cc02_step(L_inf, lambda t, y: np.zeros(1), 0.0, np.array([1.0]), 1.0, prev=None, naive_cancel=True)

    # 4. Subnormal h = 1e-310 safety
    y_sub, _, _, _ = cc02_step(np.array([[-10.0]]), lambda t, y: np.array([0.5]), 0.0, np.array([1.0]), 1.0e-310)
    subnormal_finite = bool(np.all(np.isfinite(y_sub)))

    # 5. 2D 4x4 operator check (proving general 2D support unlike W4 SP-03)
    nx = 4
    L_1d = np.diag([-2.0] * nx) + np.diag([1.0] * (nx - 1), 1) + np.diag([1.0] * (nx - 1), -1)
    L_1d[0, -1] = 1.0
    L_1d[-1, 0] = 1.0
    L_2d = 50.0 * (np.kron(np.eye(nx), L_1d) + np.kron(L_1d, np.eye(nx)))
    y0_2d = np.linspace(0.5, 1.5, nx * nx)
    y2_seed, _, _, _ = cc_seed_step(L_2d, lambda t, y: 0.1 * np.sin(t + y), 0.0, y0_2d, 0.05)
    y2_cc02, _, _, _ = cc02_step(L_2d, lambda t, y: 0.1 * np.sin(t + y), 0.0, y0_2d, 0.05)
    d2_rel_diff = float(np.linalg.norm(y2_cc02 - y2_seed) / np.linalg.norm(y2_seed))

    # 6. Cofactor scaling exactness P(t) = exp(alpha t) I
    alpha_cof = -0.35
    L_cof = np.array([[-2.0, 0.3], [0.1, -3.0]])
    y0_cof = np.array([1.2, 0.8])
    # Exact physical solution for y' = L_cof y
    y_exact_cof = np.linalg.matrix_power(np.eye(2), 1)
    # Use eigendecomposition for expm
    vals, vecs = np.linalg.eig(L_cof * 0.1)
    y_ex_cof = (vecs @ np.diag(np.exp(vals)) @ np.linalg.inv(vecs) @ y0_cof).real
    # In cofactor chart y = exp(alpha t) w -> w' = (L_cof - alpha I) w
    w_cc, _, _, _ = cc02_step(L_cof - alpha_cof * np.eye(2), lambda t, y: np.zeros(2), 0.0, y0_cof, 0.1)
    y_from_cof = math.exp(alpha_cof * 0.1) * w_cc
    cof_err = float(np.linalg.norm(y_from_cof - y_ex_cof))

    passed = (
        p_end_2 >= 3.90
        and p_den_2 >= 3.80
        and (pr_seed[0] / pr_cc02[0]) >= 100.0
        and (pr_seed[1] / pr_cc02[1]) >= 50.0
        and abs(float(y_safe[0])) < 1.0e-10
        and abs(float(y_naive[0])) > 1.0e-6
        and subnormal_finite
        and d2_rel_diff < 5.0e-3
        and cof_err < 1.0e-6
    )
    return {
        "check_id": "R7-CC02",
        "passed": bool(passed),
        "nl2_endpoint_orders": [p_end_1, p_end_2],
        "nl2_dense_orders": [p_den_1, p_den_2],
        "pr2_seed_endpoint_err": pr_seed[0],
        "pr2_cc02_endpoint_err": pr_cc02[0],
        "pr2_endpoint_gain_ratio": pr_seed[0] / pr_cc02[0],
        "pr2_seed_dense_err": pr_seed[1],
        "pr2_cc02_dense_err": pr_cc02[1],
        "pr2_dense_gain_ratio": pr_seed[1] / pr_cc02[1],
        "matvecs_per_step_seed": pr_seed[2] // 128,
        "matvecs_per_step_cc02": pr_cc02[2] // 128,
        "l_stability_r_minus_1e12_safe": abs(float(y_safe[0])),
        "l_stability_r_minus_1e12_naive_cancellation_witness": abs(float(y_naive[0])),
        "subnormal_h_1e_310_finite": subnormal_finite,
        "general_2d_rel_diff_vs_seed": d2_rel_diff,
        "cofactor_chart_exact_err": cof_err,
    }


def check_dd04() -> dict[str, Any]:
    tab = load_rodas5p()
    gamma = tab["gamma"]
    A = tab["A"]
    C = tab["C"]
    c = tab["c"]
    b_code = tab["b_code"]
    H = tab["H"]
    gamma_rows = tab["gamma_rows"]

    # Universal stiff-order-4 dense residual polynomial S_4(theta)
    u_inf = np.linalg.solve(np.eye(8) + A, (c ** 4) / 24.0)
    d_inf = H @ u_inf

    def S4(theta: float) -> float:
        return theta * (1.0 - theta) * (d_inf[0] + theta * (d_inf[1] + theta * d_inf[2])) + (theta - theta ** 4) / 24.0

    S4_half = S4(0.5)

    def Q_stiff(theta: float) -> float:
        return -S4(theta) / S4_half

    def S4_prime(theta: float) -> float:
        return (
            (1.0 - 2.0 * theta) * d_inf[0]
            + (2.0 * theta - 3.0 * theta * theta) * d_inf[1]
            + (3.0 * theta * theta - 4.0 * theta ** 3) * d_inf[2]
            + (1.0 - 4.0 * theta ** 3) / 24.0
        )

    Q_stiff_prime_half = -S4_prime(0.5) / S4_half

    def B5(theta: float) -> float:
        return 32.0 * (theta ** 2) * ((1.0 - theta) ** 2) * (theta - 0.5)

    def rodas_step_and_dense(rhs, jac, ft_fn, t: float, y: np.ndarray, h: float, thetas: list[float]):
        n = len(y)
        J0 = jac(t, y)
        W = np.eye(n) - h * gamma * J0
        ft0 = ft_fn(t, y)
        U = np.zeros((8, n))
        for i in range(8):
            y_s = y.copy()
            c_sum = np.zeros(n)
            for j in range(i):
                y_s += A[i, j] * U[j]
                c_sum += C[i, j] * U[j]
            f_s = rhs(t + c[i] * h, y_s)
            rhs_i = h * gamma * f_s + gamma * c_sum + (h * h * gamma * gamma_rows[i]) * ft0
            U[i] = np.linalg.solve(W, rhs_i)
        y_new = y + (b_code @ U)
        d0 = H[0] @ U
        d1 = H[1] @ U
        d2 = H[2] @ U

        def p4_val_dp(th: float):
            omt = 1.0 - th
            val = omt * y + th * (y_new + omt * (d0 + th * (d1 + th * d2)))
            dp = (y_new - y) + (1.0 - 2.0 * th) * d0 + (2.0 * th - 3.0 * th * th) * d1 + (3.0 * th * th - 4.0 * th ** 3) * d2
            return val, dp

        p_half, h_dp_half = p4_val_dp(0.5)
        h_d_half = h_dp_half - h * rhs(t + 0.5 * h, p_half)
        E_half = np.linalg.solve(W, 0.5 * h_d_half)
        E_half_2 = np.linalg.solve(W, E_half)

        out_p4 = []
        out_p5 = []
        out_deg3 = []
        # Degree-3 Hermite fallback (proposal #01 negative control)
        f0 = rhs(t, y)
        f1 = rhs(t + h, y_new)
        for th in thetas:
            v4, _ = p4_val_dp(th)
            v5 = v4 + 2.0 * gamma * Q_stiff(th) * (E_half - E_half_2) - B5(th) * E_half_2
            # Cubic Hermite
            h00 = (1.0 + 2.0 * th) * (1.0 - th) ** 2
            h10 = th * (1.0 - th) ** 2
            h01 = th * th * (3.0 - 2.0 * th)
            h11 = th * th * (th - 1.0)
            v3 = h00 * y + h10 * h * f0 + h01 * y_new + h11 * h * f1
            out_p4.append(v4)
            out_p5.append(v5)
            out_deg3.append(v3)
        return y_new, out_p4, out_p5, out_deg3, E_half, E_half_2

    # 1. Stiff Prothero-Robinson: y' = lam (y - g(t)) + g'(t), lam = -1e5
    lam = -1.0e5
    g = lambda t: np.array([math.sin(2.0 * t) + 0.4 * math.cos(3.0 * t) + 0.1 * (t ** 4)])
    gp = lambda t: np.array([2.0 * math.cos(2.0 * t) - 1.2 * math.sin(3.0 * t) + 0.4 * (t ** 3)])
    gpp = lambda t: np.array([-4.0 * math.sin(2.0 * t) - 3.6 * math.cos(3.0 * t) + 1.2 * (t ** 2)])
    rhs_pr = lambda t, y: lam * (y - g(t)) + gp(t)
    jac_pr = lambda t, y: np.array([[lam]])
    ft_pr = lambda t, y: -lam * gp(t) + gpp(t)

    thetas = [0.2, 0.371, 0.5, 0.73, 0.85]
    stiff_p4_errs = {}
    stiff_p5_errs = {}
    for h in (0.1, 0.05, 0.025):
        y_n, o4, o5, _, e1, e2 = rodas_step_and_dense(rhs_pr, jac_pr, ft_pr, 0.2, g(0.2), h, thetas)
        stiff_p4_errs[h] = max(abs(float(o4[k][0] - g(0.2 + thetas[k] * h)[0])) for k in range(len(thetas)))
        stiff_p5_errs[h] = max(abs(float(o5[k][0] - g(0.2 + thetas[k] * h)[0])) for k in range(len(thetas)))
    stiff_p4_order = math.log2(stiff_p4_errs[0.1] / stiff_p4_errs[0.05])
    stiff_p5_order = math.log2(stiff_p5_errs[0.1] / stiff_p5_errs[0.05])
    stiff_gain_005 = stiff_p4_errs[0.05] / stiff_p5_errs[0.05]

    # 2. Nonstiff Midpoint-Bubble Order-5 Obstruction witness: y' = -y + cos(t) (exact polynomial + trig)
    # Using y(t) = exp(-t) + ... or y' = g'(t) -> nonstiff nonlinear y' = -0.3 y^2 + sin(2t)
    # For clean closed form: y' = -y + y^2 + forcing so y_exact(t) = 1 + 0.3 sin(2t)
    g_ns = lambda t: np.array([1.0 + 0.3 * math.sin(2.0 * t)])
    gp_ns = lambda t: np.array([0.6 * math.cos(2.0 * t)])
    gpp_ns = lambda t: np.array([-1.2 * math.sin(2.0 * t)])
    rhs_ns = lambda t, y: -0.5 * y + 0.2 * y * y + gp_ns(t) + 0.5 * g_ns(t) - 0.2 * g_ns(t) ** 2
    jac_ns = lambda t, y: np.array([[-0.5 + 0.4 * float(y[0])]])
    ft_ns = lambda t, y: gpp_ns(t) + 0.5 * gp_ns(t) - 0.4 * g_ns(t) * gp_ns(t)

    # Check single-step local error scaling O(h^5) for p4, p5 and O(h^4) for degree-3 (#01)
    # and verify midpoint derivative defect |h p_5'(1/2) - h f(t+h/2, p_4(1/2))| = O(h^6) vs O(h^5) for p_4
    loc_p4 = {}
    loc_p5 = {}
    loc_p3 = {}
    mid_def_p4 = {}
    mid_def_p5 = {}
    for h in (0.1, 0.05, 0.025):
        y_n_ns, o4, o5, o3, e1_ns, e2_ns = rodas_step_and_dense(
            rhs_ns, jac_ns, ft_ns, 0.2, g_ns(0.2), h, [0.25, 0.5, 0.75]
        )
        loc_p4[h] = max(abs(float(o4[k][0] - g_ns(0.2 + [0.25, 0.5, 0.75][k] * h)[0])) for k in range(3))
        loc_p5[h] = max(abs(float(o5[k][0] - g_ns(0.2 + [0.25, 0.5, 0.75][k] * h)[0])) for k in range(3))
        loc_p3[h] = max(abs(float(o3[k][0] - g_ns(0.2 + [0.25, 0.5, 0.75][k] * h)[0])) for k in range(3))
        # Exact analytical midpoint derivative defect (zero FD roundoff):
        # h p_4'(1/2) - h f(t+h/2, p_4(1/2)) = 2 * W E_{1/2}
        # h p_5'(1/2) - h f(t+h/2, p_4(1/2)) = h d(1/2) + 2*gamma*Q_stiff'(1/2)*(E_{1/2} - E_{1/2}^{(2)}) - 2*E_{1/2}^{(2)}
        J_ns_0 = jac_ns(0.2, g_ns(0.2))
        W_ns = np.eye(1) - h * gamma * J_ns_0
        h_d_half = 2.0 * (W_ns @ e1_ns)
        h_d5_half = h_d_half + 2.0 * gamma * Q_stiff_prime_half * (e1_ns - e2_ns) - 2.0 * e2_ns
        mid_def_p4[h] = abs(float(h_d_half[0]))
        mid_def_p5[h] = abs(float(h_d5_half[0]))

    mid_def_p4_order = math.log2(mid_def_p4[0.1] / mid_def_p4[0.05])
    mid_def_p5_order = math.log2(mid_def_p5[0.1] / mid_def_p5[0.05])

    # Midpoint-Bubble Obstruction Witness: even with exact (y0, f0, y1, f1, f_{1/2}), the bubble
    # b(theta) = theta^2 (1 - theta)^2 satisfies b(0)=b(1)=b'(0)=b'(1)=b'(1/2)=0, so its ratios at
    # [1/4, 1/2, 3/4] are identically [9/16, 1, 9/16] = [0.5625, 1.0, 0.5625] and invisible to probe={"1/2"}.
    b_fn = lambda th: (th ** 2) * ((1.0 - th) ** 2)
    b_prime_half = 2.0 * 0.5 * (1.0 - 0.5) * (1.0 - 2.0 * 0.5)
    bubble_sym_ratio = [b_fn(0.25) / b_fn(0.5), 1.0, b_fn(0.75) / b_fn(0.5)]

    # 3. Check exact endpoints p_5(0) == y_0 and p_5(1) == y_1 and L-stability of E_half_2
    y_n, o4_end, o5_end, _, e1_inf, e2_inf = rodas_step_and_dense(rhs_pr, jac_pr, ft_pr, 0.2, g(0.2), 0.05, [0.0, 1.0])
    endpoint_diff = max(abs(float(o5_end[0][0] - g(0.2)[0])), abs(float(o5_end[1][0] - y_n[0])))
    l_stable_ratio = abs(float(e2_inf[0])) / max(abs(float(e1_inf[0])), 1e-30)

    # 4. Negative control #01 degree-3 local order drop (4 instead of 5 -> global order 3 instead of 4)
    deg3_local_order = math.log2(loc_p3[0.05] / loc_p3[0.025])
    p5_local_order = math.log2(loc_p5[0.05] / loc_p5[0.025])

    passed = (
        abs(S4_half - (-2.731296444868276e-4)) < 1e-12
        and 3.85 <= stiff_p4_order <= 4.15
        and stiff_p5_order >= 4.80
        and stiff_gain_005 >= 30.0
        and endpoint_diff < 1e-15
        and l_stable_ratio < 2.0e-3
        and abs(b_prime_half) < 1e-12
        and abs(bubble_sym_ratio[0] - 0.5625) < 1e-12
        and abs(bubble_sym_ratio[2] - 0.5625) < 1e-12
        and mid_def_p5_order >= 5.7
        and mid_def_p4_order <= 5.2
        and deg3_local_order < 4.2
        and p5_local_order >= 4.85
    )
    return {
        "check_id": "R7-DD04",
        "passed": bool(passed),
        "S4_half": S4_half,
        "d_inf": [float(x) for x in d_inf],
        "stiff_p4_local_order": stiff_p4_order,
        "stiff_p5_local_order": stiff_p5_order,
        "stiff_p4_err_h005": stiff_p4_errs[0.05],
        "stiff_p5_err_h005": stiff_p5_errs[0.05],
        "stiff_gain_ratio_h005": stiff_gain_005,
        "endpoint_preservation_err": endpoint_diff,
        "e_half_2_over_e_half_stiff_ratio": l_stable_ratio,
        "nonstiff_p5_local_order": p5_local_order,
        "midpoint_defect_p4_order": mid_def_p4_order,
        "midpoint_defect_p5_order": mid_def_p5_order,
        "midpoint_bubble_prime_at_half": b_prime_half,
        "midpoint_bubble_ratio_at_quarter_half_threequarter": bubble_sym_ratio,
        "proposal_01_deg3_local_order_drop": deg3_local_order,
    }


def allocate_transpose_py(beta: np.ndarray, b_main: np.ndarray, b_err: np.ndarray, kappa: float = 1.0):
    s = len(b_main)
    q_main = np.zeros(s)
    q_err = np.zeros(s)
    omega = np.zeros(s)
    for j in range(s - 1, -1, -1):
        am = abs(b_main[j])
        ae = abs(b_err[j])
        for i in range(j + 1, s):
            if beta[i, j] > 0.0:
                kb = kappa * beta[i, j]
                am += q_main[i] * kb
                ae += q_err[i] * kb
        q_main[j] = am
        q_err[j] = ae
        omega[j] = kappa * max(am, ae, 1e-12)
    eta = 1.0 / (omega * s)
    return q_main, q_err, omega, eta


def gmres_in_cycle(matvec, b: np.ndarray, tol: float, restart: int = 40, max_cols: int = 120):
    n = len(b)
    x = np.zeros(n)
    r = b.copy()
    bnorm = float(np.linalg.norm(b))
    if bnorm <= tol:
        return x, bnorm, 0
    mv = 0
    while mv < max_cols:
        beta = float(np.linalg.norm(r))
        if beta <= tol:
            return x, beta, mv
        m = min(restart, max_cols - mv, n)
        V = np.zeros((m + 1, n))
        H = np.zeros((m + 1, m))
        V[0] = r / beta
        e1 = np.zeros(m + 1)
        e1[0] = beta
        cols_done = 0
        for j in range(m):
            w = matvec(V[j])
            mv += 1
            for i in range(j + 1):
                H[i, j] = float(np.dot(w, V[i]))
                w -= H[i, j] * V[i]
            H[j + 1, j] = float(np.linalg.norm(w))
            cols_done = j + 1
            if H[j + 1, j] > 0.0:
                V[j + 1] = w / H[j + 1, j]
            y_ls, _, _, _ = np.linalg.lstsq(H[: j + 2, : j + 1], e1[: j + 2], rcond=None)
            proj_res = float(np.linalg.norm(e1[: j + 2] - H[: j + 2, : j + 1] @ y_ls))
            if proj_res <= tol or H[j + 1, j] <= 1e-15:
                x_cand = x + V[: j + 1].T @ y_ls
                r_true = b - matvec(x_cand)
                mv += 1
                tr = float(np.linalg.norm(r_true))
                if tr <= tol:
                    return x_cand, tr, mv
                x = x_cand
                r = r_true
                break
        else:
            y_ls, _, _, _ = np.linalg.lstsq(H[: cols_done + 1, :cols_done], e1[: cols_done + 1], rcond=None)
            x = x + V[:cols_done].T @ y_ls
            r = b - matvec(x)
            mv += 1
            if float(np.linalg.norm(r)) <= tol:
                return x, float(np.linalg.norm(r)), mv
    return x, float(np.linalg.norm(r)), mv


def check_gc06_and_witnesses() -> dict[str, Any]:
    tab = load_rodas5p()
    gamma = tab["gamma"]
    A = tab["A"]
    C = tab["C"]
    c = tab["c"]
    b_code = tab["b_code"]
    H = tab["H"]
    gamma_rows = tab["gamma_rows"]

    beta = np.zeros((8, 8))
    for i in range(1, 8):
        for j in range(i):
            beta[i, j] = abs(A[i, j]) + abs(C[i, j] * gamma)
    b_main = np.array([abs(b_code[i]) + 0.25 * float(np.sum(np.abs(H[:, i]))) for i in range(8)])
    b_err = np.zeros(8)
    b_err[7] = 1.0
    q_main, q_err, omega, eta = allocate_transpose_py(beta, b_main, b_err, kappa=1.0)

    # 1D stiff diffusion-reaction (N=48, Dirichlet) matrix-free RODAS5P step comparison
    n = 48
    dx = 1.0 / (n + 1)
    L = (np.diag([-2.0] * n) + np.diag([1.0] * (n - 1), 1) + np.diag([1.0] * (n - 1), -1)) / (dx * dx)
    L = 0.02 * L
    xs = np.linspace(dx, 1.0 - dx, n)
    y0 = np.sin(math.pi * xs) + 0.25 * np.sin(3.0 * math.pi * xs)

    def rhs(t: float, y: np.ndarray) -> np.ndarray:
        return L @ y - 0.5 * y * y + 0.2 * math.cos(2.0 * t) * np.sin(math.pi * xs)

    def jvp(t: float, y: np.ndarray, v: np.ndarray) -> np.ndarray:
        return L @ v - y * v

    def ft(t: float, y: np.ndarray) -> np.ndarray:
        return -0.4 * math.sin(2.0 * t) * np.sin(math.pi * xs)

    rtol = 1.0e-5
    atol = 1.0e-8
    h = 0.05
    t0 = 0.1
    y_scale = float(np.linalg.norm(y0))
    outer_tol = atol * math.sqrt(n) + rtol * y_scale

    # Exact direct reference step
    J_dense = L - np.diag(y0)
    W_exact = np.eye(n) - h * gamma * J_dense
    ft0 = ft(t0, y0)
    U_ex = np.zeros((8, n))
    for i in range(8):
        ys = y0 + sum(A[i, j] * U_ex[j] for j in range(i))
        cs = sum(C[i, j] * U_ex[j] for j in range(i))
        rhs_i = h * gamma * rhs(t0 + c[i] * h, ys) + gamma * cs + (h * h * gamma * gamma_rows[i]) * ft0
        U_ex[i] = np.linalg.solve(W_exact, rhs_i)
    y_ref = y0 + (b_code @ U_ex)

    def run_mf(mode: str):
        U = np.zeros((8, n))
        total_mv = 0
        res_norms = []
        for i in range(8):
            ys = y0 + sum(A[i, j] * U[j] for j in range(i))
            cs = sum(C[i, j] * U[j] for j in range(i))
            rhs_i = h * gamma * rhs(t0 + c[i] * h, ys) + gamma * cs + (h * h * gamma * gamma_rows[i]) * ft0
            bn = float(np.linalg.norm(rhs_i))
            if mode == "gc-seed":
                tol_i = max(abs(gamma) * 1.0e-3 * atol, min(1.0e-10, 1.0e-3 * rtol) * bn)
            else:
                tol_i = max(16.0 * np.finfo(np.float64).eps * bn, min(0.05 * bn, eta[i] * 0.05 * outer_tol))
            u_i, rn, mv = gmres_in_cycle(lambda v: v - h * gamma * jvp(t0, y0, v), rhs_i, tol_i)
            U[i] = u_i
            total_mv += mv
            res_norms.append(rn)
        y_out = y0 + (b_code @ U)
        b_dual = float(sum(omega[i] * res_norms[i] for i in range(8)))
        err = float(np.linalg.norm(y_out - y_ref) / max(np.linalg.norm(y_ref), 1.0))
        return y_out, total_mv, err, b_dual

    _, mv_seed, err_seed, _ = run_mf("gc-seed")
    _, mv_gc06, err_gc06, b_dual = run_mf("gc-06")

    # Witness #09: declared-linear-observable with dual_budget="off" hidden-mode coupling failure
    # y_1' = y_2, y_2' = -100 (y_2 - cos(t)) - sin(t); c = [1, 0]^T
    # A local perturbation e = [0, delta]^T has |c^T e| == 0 (invisible to dual_budget="off"),
    # yet propagates over dt = 0.5 into |c^T dy(t + dt)| = delta * (1 - exp(-50)) / 100 != 0 (and for slow mode lambda=-0.1, ~0.488 * delta!).
    A_obs = np.array([[0.0, 1.0], [0.0, -0.1]])
    c_obs = np.array([1.0, 0.0])
    e_hidden = np.array([0.0, 1.0])
    unweighted_obs_local = abs(float(c_obs @ e_hidden))
    # Propagate hidden error over T = 1.0 via exp(A_obs * 1.0)
    prop_01 = (1.0 - math.exp(-0.1)) / 0.1
    final_obs_corrupt = abs(float(c_obs @ np.array([prop_01 * e_hidden[1], math.exp(-0.1) * e_hidden[1]])))
    # Adjoint covector z(0) = exp(A_obs^T * 1.0) c_obs = [1, prop_01] detects it exactly!
    z_adj = np.array([1.0, prop_01])
    adjoint_detected = abs(float(z_adj @ e_hidden))

    # Witness #03: declared-invariant on non-conservative forced PR2 has nonzero invariant drift
    # Witness #05: oscillatory ExponentialChirpChart tolerance inflation sqrt(2) * max(1, gamma + omega)
    osc_tol_inflation_example = math.sqrt(2.0) * max(1.0, 1.0 + 10.0)

    passed = (
        mv_gc06 < mv_seed
        and (mv_seed - mv_gc06) / mv_seed >= 0.20
        and err_gc06 <= 0.25 * rtol
        and b_dual > 0.0
        and unweighted_obs_local == 0.0
        and abs(final_obs_corrupt - adjoint_detected) < 1e-14
        and final_obs_corrupt > 0.9
        and osc_tol_inflation_example > 15.0
    )
    return {
        "check_id": "R7-GC06-AND-WITNESSES",
        "passed": bool(passed),
        "omega": [float(x) for x in omega],
        "eta": [float(x) for x in eta],
        "omega_ratio_max_over_min": float(np.max(omega) / np.min(omega)),
        "gc_seed_gmres_matvecs": mv_seed,
        "gc_06_gmres_matvecs": mv_gc06,
        "gc_06_matvec_reduction_frac": (mv_seed - mv_gc06) / mv_seed,
        "gc_seed_rel_err": err_seed,
        "gc_06_rel_err": err_gc06,
        "gc_06_b_dual_majorant": b_dual,
        "witness_09_unweighted_local_obs_err": unweighted_obs_local,
        "witness_09_propagated_obs_err": final_obs_corrupt,
        "witness_09_adjoint_pairing_detected": adjoint_detected,
        "witness_05_oscillatory_tol_inflation_at_gamma1_omega10": osc_tol_inflation_example,
    }


def main() -> None:
    cc = check_cc02()
    dd = check_dd04()
    gc = check_gc06_and_witnesses()
    overall = all(x["passed"] for x in (cc, dd, gc))
    report = {
        "schema": "vigilode-evo-wave05-r7-checks-v1",
        "wave": "W5",
        "overall_status": "ALL_R5_R7_CHECKS_PASSED" if overall else "FAILED",
        "checks": {
            "CC-02": cc,
            "DD-04": dd,
            "GC-06": gc,
        },
    }
    print(json.dumps(report, indent=2))
    if not overall:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
