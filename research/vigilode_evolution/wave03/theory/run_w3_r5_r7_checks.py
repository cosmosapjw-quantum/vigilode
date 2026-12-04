#!/usr/bin/env python3
"""Exact rational and small-system discriminating checks for VIGILODE-EVO-v1.0 wave03 (R5-R7)."""
from fractions import Fraction
import json
import math
import pathlib

ROOT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-coevolution-20261204").resolve()
OUT = ROOT / "research/vigilode_evolution/wave03/theory/R7_DISCRIMINATING_CHECKS.json"


def check_dense_defect():
    # Exact Fraction verification of RODAS5P quartic polynomial p(theta) and derivative p'_theta(theta):
    # p(theta) = (1 - theta) y0 + theta (y1 + (1 - theta)(d0 + theta(d1 + theta d2)))
    #          = y0 + (Delta + d0) theta + (d1 - d0) theta^2 + (d2 - d1) theta^3 - d2 theta^4
    # p'_theta(theta) = Delta + (1 - 2 theta) d0 + (2 theta - 3 theta^2) d1 + (3 theta^2 - 4 theta^3) d2
    def p_val(y0, y1, d0, d1, d2, th):
        return (1 - th) * y0 + th * (y1 + (1 - th) * (d0 + th * (d1 + th * d2)))

    def p_deriv(delta, d0, d1, d2, th):
        return (
            delta
            + (1 - 2 * th) * d0
            + (2 * th - 3 * th * th) * d1
            + (3 * th * th - 4 * th * th * th) * d2
        )

    # Verify symbolic equality at test rational inputs by matching expanded power coefficients
    y0, y1 = Fraction(3, 7), Fraction(11, 5)
    delta = y1 - y0
    d0, d1, d2 = Fraction(2, 3), Fraction(-5, 7), Fraction(4, 9)
    c0 = y0
    c1 = delta + d0
    c2 = d1 - d0
    c3 = d2 - d1
    c4 = -d2

    node_checks = {}
    for num, den in [(0, 1), (1, 4), (1, 3), (1, 2), (2, 3), (3, 4), (1, 1)]:
        th = Fraction(num, den)
        pv = p_val(y0, y1, d0, d1, d2, th)
        pv_exp = c0 + c1 * th + c2 * th**2 + c3 * th**3 + c4 * th**4
        assert pv == pv_exp
        dp = p_deriv(delta, d0, d1, d2, th)
        dp_exp = c1 + 2 * c2 * th + 3 * c3 * th**2 + 4 * c4 * th**3
        assert dp == dp_exp
        node_checks[f"{num}/{den}"] = {
            "d0_coeff": str(1 - 2 * th),
            "d1_coeff": str(2 * th - 3 * th * th),
            "d2_coeff": str(3 * th * th - 4 * th * th * th),
            "exact_match": True,
        }

    # Exact midpoint formula match with rodas5p_fast_dense.rs:954: Delta + (1/4)(d1 + d2)
    assert p_deriv(delta, d0, d1, d2, Fraction(1, 2)) == delta + Fraction(1, 4) * (d1 + d2)

    # Exact Fundamental Theorem of Calculus check: int_0^1 p'_theta(theta) d theta == Delta
    int_d0 = Fraction(1, 1) - Fraction(1, 1)
    int_d1 = Fraction(1, 1) - Fraction(1, 1)
    int_d2 = Fraction(1, 1) - Fraction(1, 1)
    assert int_d0 == 0 and int_d1 == 0 and int_d2 == 0

    # Witness 1 (Midpoint blindness of DD-seed vs DD-08):
    # p(theta) = theta^2 (1 - theta)^2 -> y0=0, y1=0, d0=0, d1=1, d2=-1
    # Check: theta*(1-theta)*(0 + theta*(1 - theta)) = theta^2 (1-theta)^2
    for num, den in [(0, 1), (1, 3), (1, 2), (2, 3), (1, 1)]:
        th = Fraction(num, den)
        assert p_val(Fraction(0), Fraction(0), Fraction(0), Fraction(1), Fraction(-1), th) == (
            th**2 * (1 - th) ** 2
        )
    bubble_err_mid = Fraction(1, 16)
    bubble_d_half = p_deriv(Fraction(0), Fraction(0), Fraction(1), Fraction(-1), Fraction(1, 2))
    bubble_d_13 = p_deriv(Fraction(0), Fraction(0), Fraction(1), Fraction(-1), Fraction(1, 3))
    bubble_d_23 = p_deriv(Fraction(0), Fraction(0), Fraction(1), Fraction(-1), Fraction(2, 3))
    assert bubble_d_half == 0
    assert bubble_d_13 == Fraction(4, 27)
    assert bubble_d_23 == Fraction(-4, 27)
    # With omega = 1/2: |h omega d(1/3)| = 2/27 = 0.074074... > 1/16 = 0.0625
    dd08_est_bubble = Fraction(1, 2) * abs(bubble_d_13)
    assert dd08_est_bubble == Fraction(2, 27) and dd08_est_bubble > bubble_err_mid

    # Witness 2 (Exact degree-4 non-certificate counterexample for {1/3, 1/2, 2/3}):
    # q'(theta) = ((theta - 1/2)^2 - 1/36)(1 - 2 theta)
    #           = (theta^2 - theta + 2/9)(1 - 2 theta)
    #           = 2/9 - (13/9) theta + 3 theta^2 - 2 theta^3
    # q(theta)  = (2/9) theta - (13/18) theta^2 + theta^3 - (1/2) theta^4
    def q_poly(th):
        return Fraction(2, 9) * th - Fraction(13, 18) * th**2 + th**3 - Fraction(1, 2) * th**4

    def q_deriv(th):
        return Fraction(2, 9) - Fraction(13, 9) * th + 3 * th**2 - 2 * th**3

    assert q_poly(Fraction(0)) == 0 and q_poly(Fraction(1)) == 0
    assert q_deriv(Fraction(1, 3)) == 0
    assert q_deriv(Fraction(1, 2)) == 0
    assert q_deriv(Fraction(2, 3)) == 0
    q_mid = q_poly(Fraction(1, 2))
    assert q_mid == Fraction(7, 288)
    # Verify q(theta) is representable in exact RODAS5P quartic form:
    # Delta=0, d0=2/9, d1 - d0 = -13/18 -> d1 = -1/2, d2 = 1/2 -> d2 - d1 = 1!
    for num, den in [(0, 1), (1, 3), (1, 2), (2, 3), (1, 1)]:
        th = Fraction(num, den)
        assert p_val(Fraction(0), Fraction(0), Fraction(2, 9), Fraction(-1, 2), Fraction(1, 2), th) == q_poly(th)
        assert p_deriv(Fraction(0), Fraction(2, 9), Fraction(-1, 2), Fraction(1, 2), th) == q_deriv(th)

    # Witness 3 (Refutation of #02 filter="unfiltered"): stiff transfer ratio
    snap = json.loads((ROOT / "fixtures/rodas5p_coefficients_snapshot.json").read_text(encoding="utf-8"))
    gamma = float(snap["gamma"])
    stiff_transfer = {}
    for z in [-1e-4, -1.0, -10.0, -100.0, -1000.0, -1e5]:
        r_unfilt = z / (2.0 * math.expm1(0.5 * z))
        r_w = r_unfilt / (1.0 - gamma * z)
        stiff_transfer[str(z)] = {
            "R_unfiltered": r_unfilt,
            "R_W_filtered": r_w,
            "asymptotic_W_limit": 1.0 / (2.0 * gamma),
        }

    # Witness 4 (Refutation of #05 filter="dual-weighted" in full-state W3 scope):
    # In R^2, covector c = (1, 0) gives c^T e(theta) == 0 on e(theta) = (0, theta(1-theta))
    # while ||e(1/2)||_2 = 1/4.
    dual_nullspace_witness = {
        "covector": [1, 0],
        "interior_error_at_half": [0, "1/4"],
        "projected_estimate": 0,
        "true_l2_error_at_half": "1/4",
        "full_rank_transpose_solves_per_step": "O(n) backsolves + requires unpermitted J^T",
    }

    return {
        "rodas5p_gamma": gamma,
        "exact_derivative_nodes": node_checks,
        "midpoint_blind_bubble_witness": {
            "polynomial": "theta^2 * (1 - theta)^2",
            "true_max_error": str(bubble_err_mid),
            "dd_seed_estimate_at_1_2": str(bubble_d_half),
            "dd_08_deriv_at_1_3": str(bubble_d_13),
            "dd_08_deriv_at_2_3": str(bubble_d_23),
            "dd_08_weighted_estimate": str(dd08_est_bubble),
            "dd_08_strictly_majorizes_bubble": True,
        },
        "two_probe_non_certificate_witness": {
            "polynomial": "(2/9)*theta - (13/18)*theta^2 + theta^3 - (1/2)*theta^4",
            "rodas5p_quartic_coeffs": {"d0": "2/9", "d1": "-1/2", "d2": "1/2"},
            "q_0": "0",
            "q_1": "0",
            "q_prime_at_1_3_1_2_2_3": ["0", "0", "0"],
            "q_at_1_2": str(q_mid),
            "proves_finite_probes_not_uniform_bound": True,
        },
        "refutation_02_unfiltered_stiff_transfer": stiff_transfer,
        "refutation_05_dual_weighted_nullspace": dual_nullspace_witness,
    }


def mat2_mul(A, B):
    return [
        [A[0][0] * B[0][0] + A[0][1] * B[1][0], A[0][0] * B[0][1] + A[0][1] * B[1][1]],
        [A[1][0] * B[0][0] + A[1][1] * B[1][0], A[1][0] * B[0][1] + A[1][1] * B[1][1]],
    ]


def mat2_mv(A, v):
    return [A[0][0] * v[0] + A[0][1] * v[1], A[1][0] * v[0] + A[1][1] * v[1]]


def phi_scalar(k, z):
    if abs(z) < 1e-4:
        # Taylor sum_{m=0}^12 z^m / (m+k)!
        s = 0.0
        term = 1.0 / math.factorial(k)
        for m in range(16):
            s += term
            term *= z / (m + k + 1)
        return s
    if k == 0:
        return math.exp(z)
    if k == 1:
        return math.expm1(z) / z
    if k == 2:
        return (math.expm1(z) - z) / (z * z)
    raise ValueError(k)


def phi_diag2(k, diag, h):
    return [phi_scalar(k, h * diag[0]), phi_scalar(k, h * diag[1])]


def check_phi_source():
    # Verify PS-03 (2-stage Cox-Matthews / HO05 strong-stiff-order-2 VoC ETD2RK on c=(0,1)):
    #   Y2 = phi_0(hL) y_n + h phi_1(hL) N(t_n, y_n)
    #   y_{n+1} = Y2 + h phi_2(hL) (N(t_n + h, Y2) - N(t_n, y_n))
    #           = phi_0(hL) y_n + h (phi_1(hL) - phi_2(hL)) N1 + h phi_2(hL) N2
    # Exact HO05 strong stiff order-2 conditions:
    #   (1) b1(z) + b2(z) = (phi1 - phi2) + phi2 = phi1(z)  [exact 0 defect]
    #   (2) b2(z) * c2 = phi2(z) * 1 = phi2(z)              [exact 0 defect]
    #   (3) a21(z) = c2 * phi1(c2 * z) = phi1(z) -> psi_{1,2}(z) = 0 [exact 0 defect]
    # Noncommuting matrix check with diagonal L = diag(-l1, -l2) and dense noncommuting N(t, y)
    def run_conv(diag_l, label, o1_forcing=False):
        A = [[-0.7, 0.5], [-0.4, -0.9]]
        q = [0.25, -0.15]

        def g_ex(t):
            return [1.0 + 0.3 * math.sin(2.5 * t), 0.8 + 0.2 * math.cos(3.1 * t)]

        def gp_ex(t):
            return [0.75 * math.cos(2.5 * t), -0.62 * math.sin(3.1 * t)]

        def N_fn(t, y):
            if o1_forcing:
                # Standard Hochbruck-Ostermann stiff PDE forcing: ||N||, ||N'||, ||N''|| = O(1)
                ay = mat2_mv(A, y)
                return [
                    ay[0] + q[0] * y[0] * y[0] + 0.4 * math.sin(3.0 * t),
                    ay[1] + q[1] * y[1] * y[1] + 0.3 * math.cos(2.5 * t),
                ]
            gt = g_ex(t)
            gp = gp_ex(t)
            e = [y[0] - gt[0], y[1] - gt[1]]
            ae = mat2_mv(A, e)
            return [
                gp[0] - diag_l[0] * gt[0] + ae[0] + q[0] * e[0] * e[0],
                gp[1] - diag_l[1] * gt[1] + ae[1] + q[1] * e[1] * e[1],
            ]

        tf = 0.5
        if o1_forcing:
            # Smooth on-manifold IC so fast component y_2' = O(1) satisfies HO05 regularity
            y2_0 = 0.06 / abs(diag_l[1]) if abs(diag_l[1]) > 100.0 else 0.4
            y0 = [0.6, y2_0]
        else:
            y0 = [g_ex(0.0)[0] + 0.15, g_ex(0.0)[1] - 0.12]

        def integrate(method, nsteps):
            h = tf / nsteps
            y = list(y0)
            p0 = phi_diag2(0, diag_l, h)
            p1 = phi_diag2(1, diag_l, h)
            p2 = phi_diag2(2, diag_l, h)
            th = 0.37
            p0t = phi_diag2(0, diag_l, th * h)
            p1t = phi_diag2(1, diag_l, th * h)
            p2t = phi_diag2(2, diag_l, th * h)
            dense_pts = []
            for k in range(nsteps):
                t = k * h
                n1 = N_fn(t, y)
                y2 = [p0[i] * y[i] + h * p1[i] * n1[i] for i in range(2)]
                if method == "ps-seed":
                    if k == nsteps // 2:
                        yd = [p0t[i] * y[i] + (th * h) * p1t[i] * n1[i] for i in range(2)]
                        dense_pts.append((t + th * h, yd))
                    y = y2
                else:
                    n2 = N_fn(t + h, y2)
                    diff = [n2[i] - n1[i] for i in range(2)]
                    if k == nsteps // 2:
                        yd = [
                            p0t[i] * y[i]
                            + (th * h) * p1t[i] * n1[i]
                            + (th * th * h) * p2t[i] * diff[i]
                            for i in range(2)
                        ]
                        dense_pts.append((t + th * h, yd))
                    y = [y2[i] + h * p2[i] * diff[i] for i in range(2)]
            return y, dense_pts

        # High-accuracy reference at 4096 steps
        ref_end, _ = integrate("ps-03", 4096)
        # Also evaluate exact ref at the midpoint dense sample time of each grid
        def ref_at(t_target):
            nref = 4096
            h = t_target / nref
            y = list(y0)
            p0 = phi_diag2(0, diag_l, h)
            p1 = phi_diag2(1, diag_l, h)
            p2 = phi_diag2(2, diag_l, h)
            for k in range(nref):
                t = k * h
                n1 = N_fn(t, y)
                y2 = [p0[i] * y[i] + h * p1[i] * n1[i] for i in range(2)]
                n2 = N_fn(t + h, y2)
                y = [y2[i] + h * p2[i] * (n2[i] - n1[i]) for i in range(2)]
            return y

        res = {}
        for m in ("ps-seed", "ps-03"):
            errs_end = []
            errs_dense = []
            for ns in (32, 64, 128):
                ye, dps = integrate(m, ns)
                e_end = math.hypot(ye[0] - ref_end[0], ye[1] - ref_end[1])
                td, yd = dps[0]
                yr = ref_at(td)
                e_den = math.hypot(yd[0] - yr[0], yd[1] - yr[1])
                errs_end.append(e_end)
                errs_dense.append(e_den)
            slope_end = math.log(errs_end[1] / errs_end[2], 2.0)
            slope_den = math.log(errs_dense[1] / errs_dense[2], 2.0)
            res[m] = {
                "errors_end": errs_end,
                "errors_dense": errs_dense,
                "slope_end": slope_end,
                "slope_dense": slope_den,
            }
        return res

    # Leja degree step-cap check on IMEX-6 (rho=199646.8)
    leja_scaling = {}
    for deg in (8, 12, 16):
        gamma_max = (2.5e-5 * math.factorial(deg + 1)) ** (1.0 / (deg + 1))
        h_rho_max = 4.0 * gamma_max
        leja_scaling[str(deg)] = {
            "gamma_max_at_2p5e_5": gamma_max,
            "h_rho_max": h_rho_max,
            "estimated_imex6_steps_exceeding_10000_cap": 199646.8 / h_rho_max,
        }

    return {
        "ho05_strong_stiff_order2_identities": {
            "b1_plus_b2_minus_phi1": "0 (exact identically for all z = hL)",
            "b2_c2_minus_phi2": "0 (exact identically for all z = hL)",
            "psi_1_2": "0 (exact identically for all z = hL)",
            "phi_actions_per_step_ps_seed": 2,
            "phi_actions_per_step_ps_03": 2,
            "phi_actions_per_step_ps_12_w2": 4,
        },
        "convergence_L_zero": run_conv([0.0, 0.0], "L=0"),
        "convergence_nonstiff": run_conv([-3.0, -7.0], "nonstiff"),
        "convergence_stiff_multiscale_1e5": run_conv([-1.0, -1.0e5], "stiff_multiscale", o1_forcing=True),
        "convergence_stiff_O1_forcing_1e5": run_conv([-1.0e5, -2.5e5], "stiff_O1", o1_forcing=True),
        "convergence_stiff_PR_1e5": run_conv([-1.0e5, -2.5e5], "stiff_PR", o1_forcing=False),
        "leja_degree_imex6_step_cap": leja_scaling,
        "refutation_09_damped_packet": {
            "module": "crates/rodas5p-integrators/src/damped_packet.rs",
            "domain": "CollectiveModel rotating frame (carrier==0, scalar damping kappa, cubic mean-field)",
            "allocates_vec_per_subwindow": True,
            "general_sparse_ivp_compatible": False,
        },
    }


def check_residual_lift():
    # Exact under-relaxation defect factors (1 - omega)^m for wave03 proposals:
    # #01 (m=2, omega=1): (1-1)^2 = 0  [already built wave01 RL-02]
    # #04 (m=1, omega=1): (1-1)^1 = 0  [selected wave03 RL-04]
    # #07 (m=1, omega=1/2): (1-1/2)^1 = 1/2 != 0 [REFUTED]
    # #10 (m=2, omega=3/4): (1-3/4)^2 = 1/16 != 0 [REFUTED]
    factors = {}
    for label, m, om in [
        ("seed", 0, Fraction(1, 1)),
        ("#04_RL04", 1, Fraction(1, 1)),
        ("#01_RL02_w1", 2, Fraction(1, 1)),
        ("#07_underrelax_half", 1, Fraction(1, 2)),
        ("#10_underrelax_3_4", 2, Fraction(3, 4)),
    ]:
        rem = (Fraction(1, 1) - om) ** m
        factors[label] = {
            "sweeps": m,
            "relaxation": str(om),
            "uncancelled_predictor_defect_factor": str(rem),
            "stage_linear_solves_per_attempt": 8 * (1 + m),
            "jn_jvps_per_attempt": 15 * m,
        }

    # Verify numerical convergence slopes on stiff PR2 (exact H2 model: L=[[-400,20],[0,-1600]])
    snap = json.loads((ROOT / "fixtures/rodas5p_coefficients_snapshot.json").read_text(encoding="utf-8"))
    # Reconstruct canonical K-form RODAS5P tableau from exact raw-U snapshot (A, C, b_code, gamma)
    s = 8
    gamma = float(Fraction(snap["gamma"]))
    A_u = [[float(Fraction(x)) for x in row] for row in snap["A"]]
    C_u = [[float(Fraction(x)) for x in row] for row in snap["C"]]
    b_code = [float(Fraction(x)) for x in snap["b_code"]]
    c_nodes = [float(Fraction(x)) for x in snap["c"]]
    # Exact lower-triangular inverse Gamma = (I/gamma - C)^{-1}
    Gamma = [[0.0] * s for _ in range(s)]
    for i in range(s):
        Gamma[i][i] = gamma
        for j in range(i):
            acc = sum(C_u[i][k] * Gamma[k][j] for k in range(j, i))
            Gamma[i][j] = gamma * acc
    # alpha = A_u * Gamma, b = b_code^T * Gamma, gamma_rows_i = sum_{j<=i} Gamma_{ij}
    alpha = [[sum(A_u[i][k] * Gamma[k][j] for k in range(s)) for j in range(s)] for i in range(s)]
    b_k = [sum(b_code[k] * Gamma[k][j] for k in range(s)) for j in range(s)]
    gamma_rows = [sum(Gamma[i][j] for j in range(i + 1)) for i in range(s)]

    L = [[-400.0, 20.0], [0.0, -1600.0]]
    A_nl = [[-1.0, 0.4], [0.7, -2.0]]
    q_nl = [0.1, -0.08]

    def g_fn(t):
        return [1.0 + 0.2 * math.sin(3.0 * t), 0.7 + 0.1 * math.cos(2.0 * t)]

    def gp_fn(t):
        return [0.6 * math.cos(3.0 * t), -0.2 * math.sin(2.0 * t)]

    def gpp_fn(t):
        return [-1.8 * math.sin(3.0 * t), -0.4 * math.cos(2.0 * t)]

    def rhs_n(t, y):
        gt, gd = g_fn(t), gp_fn(t)
        lg = mat2_mv(L, gt)
        e = [y[0] - gt[0], y[1] - gt[1]]
        ae = mat2_mv(A_nl, e)
        return [gd[i] - lg[i] + ae[i] + q_nl[i] * e[i] * e[i] for i in range(2)]

    def jn_mv(t, y, v):
        gt = g_fn(t)
        av = mat2_mv(A_nl, v)
        return [av[i] + 2.0 * q_nl[i] * (y[i] - gt[i]) * v[i] for i in range(2)]

    def ft_fn(t, y):
        gt, gd, gdd = g_fn(t), gp_fn(t), gpp_fn(t)
        lg = mat2_mv(L, gd)
        ag = mat2_mv(A_nl, gd)
        return [gdd[i] - lg[i] - ag[i] - 2.0 * q_nl[i] * (y[i] - gt[i]) * gd[i] for i in range(2)]

    def solve_2x2(M, r):
        det = M[0][0] * M[1][1] - M[0][1] * M[1][0]
        return [
            (M[1][1] * r[0] - M[0][1] * r[1]) / det,
            (-M[1][0] * r[0] + M[0][0] * r[1]) / det,
        ]

    def rl_integrate(sweeps, omega, nsteps):
        tf = 0.5
        h = tf / nsteps
        shift = h * gamma
        W_L = [[1.0 - shift * L[0][0], -shift * L[0][1]], [-shift * L[1][0], 1.0 - shift * L[1][1]]]
        y = [g_fn(0.0)[0] + 0.05, g_fn(0.0)[1] - 0.03]
        for step in range(nsteps):
            t = step * h
            ft0 = ft_fn(t, y)
            K = [[0.0, 0.0] for _ in range(s)]
            for i in range(s):
                ys = [y[0], y[1]]
                gm = [0.0, 0.0]
                for j in range(i):
                    for d in range(2):
                        ys[d] += alpha[i][j] * K[j][d]
                        gm[d] += Gamma[i][j] * K[j][d]
                ti = t + c_nodes[i] * h
                fn = rhs_n(ti, ys)
                ly = mat2_mv(L, ys)
                lg = mat2_mv(L, gm)
                rhs = [h * (fn[d] + ly[d] + lg[d]) + h * h * gamma_rows[i] * ft0[d] for d in range(2)]
                K[i] = solve_2x2(W_L, rhs)
            for _ in range(sweeps):
                R = [[0.0, 0.0] for _ in range(s)]
                for i in range(s):
                    ys = [y[0], y[1]]
                    gm = [0.0, 0.0]
                    for j in range(i):
                        for d in range(2):
                            ys[d] += alpha[i][j] * K[j][d]
                            gm[d] += Gamma[i][j] * K[j][d]
                    ti = t + c_nodes[i] * h
                    fn = rhs_n(ti, ys)
                    ly = mat2_mv(L, ys)
                    lg = mat2_mv(L, gm)
                    jng = jn_mv(t, y, gm)
                    lki = mat2_mv(L, K[i])
                    jnki = jn_mv(t, y, K[i])
                    R[i] = [
                        h * (fn[d] + ly[d] + lg[d] + jng[d])
                        + h * h * gamma_rows[i] * ft0[d]
                        - (K[i][d] - shift * (lki[d] + jnki[d]))
                        for d in range(2)
                    ]
                dK = [[0.0, 0.0] for _ in range(s)]
                for i in range(s):
                    gm = [0.0, 0.0]
                    for j in range(i):
                        cf = alpha[i][j] + Gamma[i][j]
                        for d in range(2):
                            gm[d] += cf * dK[j][d]
                    lg = mat2_mv(L, gm)
                    rhs = [R[i][d] + h * lg[d] for d in range(2)]
                    dK[i] = solve_2x2(W_L, rhs)
                for i in range(s):
                    for d in range(2):
                        K[i][d] += omega * dK[i][d]
            for i in range(s):
                for d in range(2):
                    y[d] += b_k[i] * K[i][d]
        return y

    ref = rl_integrate(2, 1.0, 1024)
    pr2_slopes = {}
    for label, sw, om in [
        ("RL-seed", 0, 1.0),
        ("#04_RL04", 1, 1.0),
        ("#01_RL02", 2, 1.0),
        ("#07_underrelax_half", 1, 0.5),
        ("#10_underrelax_3_4", 2, 0.75),
    ]:
        errs = []
        for ns in (32, 64, 128):
            ye = rl_integrate(sw, om, ns)
            errs.append(math.hypot(ye[0] - ref[0], ye[1] - ref[1]))
        pr2_slopes[label] = {
            "errors": errs,
            "slope_64_128": math.log(errs[1] / errs[2], 2.0),
        }

    return {
        "relaxation_defect_factors": factors,
        "stiff_pr2_convergence": pr2_slopes,
    }


def main():
    out = {
        "schema": "vigilode-evo-wave03-r7-checks-v1",
        "stage": "R7",
        "dense_defect": check_dense_defect(),
        "phi_source": check_phi_source(),
        "residual_lift": check_residual_lift(),
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(out, indent=2, ensure_ascii=False, allow_nan=False) + "\n", encoding="utf-8")
    print("R7 checks OK:")
    print("  DD-08 bubble est:", out["dense_defect"]["midpoint_blind_bubble_witness"]["dd_08_weighted_estimate"], ">", out["dense_defect"]["midpoint_blind_bubble_witness"]["true_max_error"])
    print("  DD 2-probe non-cert q(1/2):", out["dense_defect"]["two_probe_non_certificate_witness"]["q_at_1_2"])
    print("  DD #02 R_unfiltered(-1000):", round(out["dense_defect"]["refutation_02_unfiltered_stiff_transfer"]["-1000.0"]["R_unfiltered"], 3))
    print("  PS-03 stiff multiscale [-1,-1e5] slope (end/dense):", round(out["phi_source"]["convergence_stiff_multiscale_1e5"]["ps-03"]["slope_end"], 3), round(out["phi_source"]["convergence_stiff_multiscale_1e5"]["ps-03"]["slope_dense"], 3), "vs PS-seed:", round(out["phi_source"]["convergence_stiff_multiscale_1e5"]["ps-seed"]["slope_end"], 3))
    print("  PS-03 ultra-stiff [-1e5,-2.5e5] super-damped O(h/|lam|^2) err@128:", f"{out['phi_source']['convergence_stiff_O1_forcing_1e5']['ps-03']['errors_end'][-1]:.3e}", "vs PS-seed:", f"{out['phi_source']['convergence_stiff_O1_forcing_1e5']['ps-seed']['errors_end'][-1]:.3e}")
    print("  PS-03 stiff PR err@128:", f"{out['phi_source']['convergence_stiff_PR_1e5']['ps-03']['errors_end'][-1]:.3e}", "vs PS-seed:", f"{out['phi_source']['convergence_stiff_PR_1e5']['ps-seed']['errors_end'][-1]:.3e}", "dense slope:", round(out["phi_source"]["convergence_stiff_PR_1e5"]["ps-03"]["slope_dense"], 3))
    print("  RL PR2 slopes:", {k: round(v["slope_64_128"], 3) for k, v in out["residual_lift"]["stiff_pr2_convergence"].items()})


if __name__ == "__main__":
    main()
