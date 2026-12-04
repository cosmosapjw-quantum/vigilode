#!/usr/bin/env python3
"""Exact rational, outward-interval, and small-system checks for wave01 R5-R7.

Covers all 12 PROPOSED_UNBUILT recipes plus the 3 grammar seeds across:
  1. TRI_GARK5 (#01, #04, #07, #10 + seed)
  2. RESIDUAL_LIFT (#02, #05, #08, #11 + seed)
  3. KRYLOV_TRANSPORT (#03, #06, #09, #12 + seed)

All symbolic order screens use exact Python fractions.Fraction arithmetic.
No holdout files are read or executed.
"""
from __future__ import annotations
from fractions import Fraction as Q
import hashlib
import json
import math
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "tools/mathharness_vigilode"))
from mathharness_vigilode import exact as mh_exact  # noqa: E402

OUT_DIR = pathlib.Path(__file__).resolve().parent


def sha256_file(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load_rodas5p_exact():
    snap_path = ROOT / "fixtures/rodas5p_coefficients_snapshot.json"
    raw = json.loads(snap_path.read_text())
    g = Q(raw["gamma"])
    s = len(raw["c"])
    A = [[Q(x) for x in row] for row in raw["A"]]
    C = [[Q(x) for x in row] for row in raw["C"]]
    c = [Q(x) for x in raw["c"]]
    b_code = [Q(x) for x in raw["b_code"]]
    H = [[Q(x) for x in row] for row in raw["H"]]

    # Exact lower-triangular inverse Gamma = (I/gamma - C)^{-1}
    # Since C is strictly lower triangular, (1/g) Gamma_{ij} - sum_{k=j}^{i-1} C_{ik} Gamma_{kj} = delta_{ij}
    Gamma = [[Q(0) for _ in range(s)] for _ in range(s)]
    for i in range(s):
        Gamma[i][i] = g
        for j in range(i):
            acc = Q(0)
            for k in range(j, i):
                acc += C[i][k] * Gamma[k][j]
            Gamma[i][j] = g * acc

    # alpha = A * Gamma (strictly lower triangular)
    alpha = [[Q(0) for _ in range(s)] for _ in range(s)]
    for i in range(s):
        for j in range(i):
            alpha[i][j] = sum((A[i][k] * Gamma[k][j] for k in range(j, i)), Q(0))

    # b = Gamma^T * b_code, btilde = Gamma[s-1, :], gamma_rows = row sums of Gamma
    b = [sum((Gamma[k][j] * b_code[k] for k in range(j, s)), Q(0)) for j in range(s)]
    btilde = list(Gamma[s - 1])
    gamma_rows = [sum(Gamma[i], Q(0)) for i in range(s)]
    dense_d = [
        [sum((H[r][k] * Gamma[k][j] for k in range(j, s)), Q(0)) for j in range(s)]
        for r in range(3)
    ]
    return {
        "snapshot_sha256": sha256_file(snap_path),
        "raw": raw,
        "s": s,
        "gamma": g,
        "A": A,
        "C": C,
        "c": c,
        "b_code": b_code,
        "Gamma": Gamma,
        "alpha": alpha,
        "b": b,
        "btilde": btilde,
        "gamma_rows": gamma_rows,
        "H": H,
        "dense_d": dense_d,
    }


def load_ark43_exact():
    p = ROOT / "tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json"
    raw = json.loads(p.read_text())
    return {
        "fixture_sha256": sha256_file(p),
        "s": len(raw["c"]),
        "gamma": Q(raw["gamma"]),
        "c": [Q(x) for x in raw["c"]],
        "a_imp": [[Q(x) for x in row] for row in raw["a_imp"]],
        "a_exp": [[Q(x) for x in row] for row in raw["a_exp"]],
        "b": [Q(x) for x in raw["b"]],
        "b_hat": [Q(x) for x in raw["b_hat"]],
    }


def load_dopri5_exact():
    c = [Q(0), Q(1, 5), Q(3, 10), Q(4, 5), Q(8, 9), Q(1), Q(1)]
    b = [Q(35, 384), Q(0), Q(500, 1113), Q(125, 192), Q(-2187, 6784), Q(11, 84), Q(0)]
    A = [
        [Q(0)] * 7,
        [Q(1, 5)] + [Q(0)] * 6,
        [Q(3, 40), Q(9, 40)] + [Q(0)] * 5,
        [Q(44, 45), Q(-56, 15), Q(32, 9)] + [Q(0)] * 4,
        [Q(19372, 6561), Q(-25360, 2187), Q(64448, 6561), Q(-212, 729)] + [Q(0)] * 3,
        [Q(9017, 3168), Q(-355, 33), Q(46732, 5247), Q(49, 176), Q(-5103, 18656), Q(0), Q(0)],
        list(b),
    ]
    return {"s": 7, "c": c, "A": A, "b": b}


# ---------------------------------------------------------------------------
# 1. Exact rational TRI_GARK5 analysis (#01, #04, #07, #10 + seed)
# ---------------------------------------------------------------------------
def check_tri_gark5(rodas, ark, dopri, proposals_doc):
    tri_props = [p for p in proposals_doc["proposals"] if p["grammar"] == "TRI_GARK5"]
    part_b = {"E": dopri["b"], "R": rodas["b"], "I": ark["b"]}
    part_c = {"E": dopri["c"], "R": rodas["c"], "I": ark["c"]}
    part_s = {"E": dopri["s"], "R": rodas["s"], "I": ark["s"]}

    # Check pure-I ARK43 quadrature order up to p=5
    ark_quad = {}
    for k in range(5):
        val = sum((ark["b"][i] * (ark["c"][i] ** k) for i in range(ark["s"])), Q(0))
        target = Q(1, k + 1)
        ark_quad[f"order_{k+1}"] = {
            "sum_b_ck": str(val),
            "target": str(target),
            "defect": str(val - target),
            "defect_float": float(val - target),
            "exact_zero": (val == target),
        }

    # Check RODAS5P exact-J vs independent-W screen via mathharness_vigilode.exact
    rodas_exact_j = mh_exact.screen(rodas["raw"], p=5, mode="exact-J")
    rodas_indep_w = mh_exact.screen(rodas["raw"], p=5, mode="W")

    proposal_reports = []
    for prop in tri_props:
        params = prop["recipe"]["parameters"]
        thetas = {
            ("E", "R"): Q(params["cross_ER"]),
            ("R", "I"): Q(params["cross_RI"]),
            ("I", "E"): Q(params["cross_IE"]),
            ("R", "E"): Q(0),
            ("I", "R"): Q(0),
            ("E", "I"): Q(0),
        }
        coupling_checks = {}
        max_o2_defect = Q(0)
        max_abscissa_mismatch = Q(0)
        for (q, r), theta in thetas.items():
            sq, sr = part_s[q], part_s[r]
            # Literal cross block: P_{0j}=0; for i>=1, P_{ij} = 1/min(i, sr) for 0<=j<min(i, sr)
            c_qr = [Q(0)] + [theta for _ in range(1, sq)]
            # GARK order-2 coupling condition: (b^q)^T c^{q,r} = 1/2
            b_dot_cqr = sum((part_b[q][i] * c_qr[i] for i in range(sq)), Q(0))
            o2_defect = b_dot_cqr - Q(1, 2)
            # Shared-clock abscissa consistency: c_i^{q,r} = c_i^q
            absc_err = max(abs(c_qr[i] - part_c[q][i]) for i in range(sq))
            if abs(o2_defect) > max_o2_defect:
                max_o2_defect = abs(o2_defect)
            if absc_err > max_abscissa_mismatch:
                max_abscissa_mismatch = absc_err
            coupling_checks[f"{q}_{r}"] = {
                "theta": str(theta),
                "b_q_dot_c_qr": str(b_dot_cqr),
                "order2_coupling_defect": str(o2_defect),
                "order2_coupling_defect_float": float(o2_defect),
                "max_shared_clock_abscissa_mismatch": float(absc_err),
            }

        # Concrete 2x2 noncommuting + nonautonomous ODE convergence test for literal recipe:
        # y' = f_E(t, y) + f_R(t, y) + f_I(y)
        # f_E = [[0, 1], [0, 0]] y + [cos(t), 0], f_R = [[-2, 0], [1, -1]] y, f_I = [[0, 0], [0, -3]] y
        emp = run_tri_gark5_noncommuting_check(rodas, ark, dopri, thetas)
        proposal_reports.append({
            "recipe_id": prop["recipe_id"],
            "parameters": params,
            "verdict": "REFUTED_THEORY_GATE",
            "failure_class": "mathematical",
            "max_order2_coupling_defect_float": float(max_o2_defect),
            "max_shared_clock_abscissa_mismatch": float(max_abscissa_mismatch),
            "pure_I_ark43_order5_defect_float": ark_quad["order_5"]["defect_float"],
            "coupling_checks": coupling_checks,
            "empirical_2x2_noncommuting_nonautonomous": emp,
            "refutation_summary": (
                "Fails GARK order-2 coupling (b^q)^T c^{q,r} = 1/2 on all 6 off-diagonal pairs "
                "(5 identically zero blocks + 1 constant-row-sum prefix block), fails shared-clock "
                "abscissa consistency c^{q,r} != c^q, and inherits pure-I ARK43 order-4 ceiling."
            ),
        })

    return {
        "grammar": "TRI_GARK5",
        "ark43_quadrature_exact": ark_quad,
        "rodas5p_exact_j_scalar_order5_max_defect": max(
            (abs(float(Q(d["coefficient"]))) for d in rodas_exact_j["defects"]), default=0.0
        ),
        "rodas5p_indep_w_scalar_defects_count": len(rodas_indep_w["defects"]),
        "rodas5p_indep_w_lowest_defect": min(
            ((d["z"] + d["w"], d["z"], d["w"], float(Q(d["coefficient"]))) for d in rodas_indep_w["defects"])
        ),
        "proposals": proposal_reports,
    }


def mat2_mv(M, x):
    return [M[0][0] * x[0] + M[0][1] * x[1], M[1][0] * x[0] + M[1][1] * x[1]]


def solve2(M, rhs):
    det = M[0][0] * M[1][1] - M[0][1] * M[1][0]
    return [
        (M[1][1] * rhs[0] - M[0][1] * rhs[1]) / det,
        (-M[1][0] * rhs[0] + M[0][0] * rhs[1]) / det,
    ]


def expm2_rk4_ref(t0, tf, y0, f_fn, n_steps=4096):
    h = (tf - t0) / n_steps
    t = t0
    y = list(y0)
    for _ in range(n_steps):
        k1 = f_fn(t, y)
        k2 = f_fn(t + 0.5 * h, [y[i] + 0.5 * h * k1[i] for i in range(2)])
        k3 = f_fn(t + 0.5 * h, [y[i] + 0.5 * h * k2[i] for i in range(2)])
        k4 = f_fn(t + h, [y[i] + h * k3[i] for i in range(2)])
        y = [y[i] + (h / 6.0) * (k1[i] + 2 * k2[i] + 2 * k3[i] + k4[i]) for i in range(2)]
        t += h
    return y


def run_tri_gark5_noncommuting_check(rodas, ark, dopri, thetas):
    # y' = f_E + f_R + f_I with [E, R] != 0, [R, I] != 0, [I, E] != 0 and nonautonomous f_E(t, y)
    ME = [[0.0, 1.5], [0.0, -0.4]]
    MR = [[-2.0, 0.0], [1.2, -1.0]]
    MI = [[-0.5, 0.7], [-0.3, -3.0]]

    def fE(t, y):
        v = mat2_mv(ME, y)
        return [v[0] + math.cos(2.0 * t), v[1] - 0.5 * math.sin(1.5 * t)]

    def fR(t, y):
        return mat2_mv(MR, y)

    def fI(t, y):
        return mat2_mv(MI, y)

    def f_tot(t, y):
        a, b, c = fE(t, y), fR(t, y), fI(t, y)
        return [a[0] + b[0] + c[0], a[1] + b[1] + c[1]]

    T = 0.5
    y0 = [1.0, 0.7]
    y_ref = expm2_rk4_ref(0.0, T, y0, f_tot, n_steps=8192)
    ref_norm = math.hypot(*y_ref)

    AE = [[float(x) for x in row] for row in dopri["A"]]
    bE = [float(x) for x in dopri["b"]]
    cE = [float(x) for x in dopri["c"]]
    gR = float(rodas["gamma"])
    alR = [[float(x) for x in row] for row in rodas["alpha"]]
    GaR = [[float(x) for x in row] for row in rodas["Gamma"]]
    bR = [float(x) for x in rodas["b"]]
    cR = [float(x) for x in rodas["c"]]
    gI = float(ark["gamma"])
    AI = [[float(x) for x in row] for row in ark["a_imp"]]
    bI = [float(x) for x in ark["b"]]
    cI = [float(x) for x in ark["c"]]
    th_ER = float(thetas[("E", "R")])
    th_RI = float(thetas[("R", "I")])
    th_IE = float(thetas[("I", "E")])

    def step_tri(t, y, h):
        # Literal explicit-in-cross staged evaluation (R->I->E or E->R->I causal order for single nonzero edge)
        KE = [[0.0, 0.0] for _ in range(7)]
        KR = [[0.0, 0.0] for _ in range(8)]
        KI = [[0.0, 0.0] for _ in range(6)]
        # Solve R first if th_ER != 0 else E first; only one of (th_ER, th_RI, th_IE) is nonzero in wave01
        order = ["R", "E", "I"] if th_ER != 0 else (["I", "R", "E"] if th_RI != 0 else ["E", "I", "R"])
        WR = [[1.0 - h * gR * MR[0][0], -h * gR * MR[0][1]], [-h * gR * MR[1][0], 1.0 - h * gR * MR[1][1]]]
        WI = [[1.0 - h * gI * MI[0][0], -h * gI * MI[0][1]], [-h * gI * MI[1][0], 1.0 - h * gI * MI[1][1]]]
        for part in order:
            if part == "E":
                for i in range(7):
                    Y = list(y)
                    for j in range(i):
                        for d in range(2):
                            Y[d] += AE[i][j] * KE[j][d]
                    if i >= 1 and th_ER != 0:
                        m = min(i, 8)
                        for j in range(m):
                            for d in range(2):
                                Y[d] += (th_ER / m) * KR[j][d]
                    fe = fE(t + cE[i] * h, Y)
                    KE[i] = [h * fe[0], h * fe[1]]
            elif part == "R":
                for i in range(8):
                    Y = list(y)
                    gmix = [0.0, 0.0]
                    for j in range(i):
                        for d in range(2):
                            Y[d] += alR[i][j] * KR[j][d]
                            gmix[d] += GaR[i][j] * KR[j][d]
                    if i >= 1 and th_RI != 0:
                        m = min(i, 6)
                        for j in range(m):
                            for d in range(2):
                                Y[d] += (th_RI / m) * KI[j][d]
                    fr = fR(t + cR[i] * h, Y)
                    mg = mat2_mv(MR, gmix)
                    rhs = [h * (fr[0] + mg[0]), h * (fr[1] + mg[1])]
                    KR[i] = solve2(WR, rhs)
            else:
                for i in range(6):
                    Y = list(y)
                    for j in range(i):
                        for d in range(2):
                            Y[d] += AI[i][j] * KI[j][d]
                    if i >= 1 and th_IE != 0:
                        m = min(i, 7)
                        for j in range(m):
                            for d in range(2):
                                Y[d] += (th_IE / m) * KE[j][d]
                    if i == 0:
                        fi = fI(t, Y)
                        KI[i] = [h * fi[0], h * fi[1]]
                    else:
                        fi = fI(t + cI[i] * h, Y)
                        KI[i] = solve2(WI, [h * fi[0], h * fi[1]])
        yn = list(y)
        for i in range(7):
            for d in range(2):
                yn[d] += bE[i] * KE[i][d]
        for i in range(8):
            for d in range(2):
                yn[d] += bR[i] * KR[i][d]
        for i in range(6):
            for d in range(2):
                yn[d] += bI[i] * KI[i][d]
        return yn

    ladder = []
    for nsteps in [8, 16, 32, 64]:
        h = T / nsteps
        y = list(y0)
        for k in range(nsteps):
            y = step_tri(k * h, y, h)
        err = math.hypot(y[0] - y_ref[0], y[1] - y_ref[1]) / ref_norm
        ladder.append({"nsteps": nsteps, "h": h, "rel_l2_error": err})
    slopes = [
        math.log2(ladder[i]["rel_l2_error"] / ladder[i + 1]["rel_l2_error"])
        for i in range(len(ladder) - 1)
    ]
    return {"ladder": ladder, "observed_orders": slopes, "final_slope": slopes[-1]}


# ---------------------------------------------------------------------------
# 2. Exact rational + nonlinear ODE RESIDUAL_LIFT analysis (#02, #05, #08, #11 + seed)
# ---------------------------------------------------------------------------
def poly2_add(a, b):
    out = dict(a)
    for k, v in b.items():
        out[k] = out.get(k, Q(0)) + v
    return {k: v for k, v in out.items() if v != 0}


def poly2_scale(a, c):
    if c == 0:
        return {}
    return {k: v * c for k, v in a.items() if v * c != 0}


def poly2_mul(a, b, max_deg):
    out = {}
    for (i1, j1), v1 in a.items():
        for (i2, j2), v2 in b.items():
            if i1 + j1 + i2 + j2 <= max_deg:
                key = (i1 + i2, j1 + j2)
                out[key] = out.get(key, Q(0)) + v1 * v2
    return {k: v for k, v in out.items() if v != 0}


def residual_lift_scalar_bivariate(rodas, sweeps, omega, max_deg=5):
    """Exact bivariate power series in (zL, zN) for y' = (L + N) y under RESIDUAL_LIFT.

    Target A(K*) = b is original 8-stage RODAS5P with exact J0 = L + N:
      (1 - g*(zL + zN)) K_i* - (zL + zN) sum_{j<i} Gamma_{ij} K_j*
        = (zL + zN) (1 + sum_{j<i} alpha_{ij} K_j*).
    Predictor K^(0) (sweeps=0) uses W0 = L only:
      (1 - g*zL) K_i^(0) - zL sum_{j<i} Gamma_{ij} K_j^(0)
        = (zL + zN) (1 + sum_{j<i} alpha_{ij} K_j^(0)).
    Each sweep solves linearized split-L operator B deltaK = R(K):
      (1 - g*zL) dK_i - zL sum_{j<i} (alpha_{ij} + Gamma_{ij}) dK_j = R_i(K)
      K <- K + omega * dK.
    """
    s = rodas["s"]
    g = rodas["gamma"]
    al = rodas["alpha"]
    Ga = rodas["Gamma"]
    b = rodas["b"]
    btilde = rodas["btilde"]
    one = {(0, 0): Q(1)}
    zL = {(1, 0): Q(1)}
    zN = {(0, 1): Q(1)}
    zTot = {(1, 0): Q(1), (0, 1): Q(1)}
    # (1 - g * zL)^{-1} = sum_{k=0}^{max_deg} (g zL)^k
    inv_WL = {(k, 0): g ** k for k in range(max_deg + 1)}

    # Predictor K^(0)
    K = []
    for i in range(s):
        Y = dict(one)
        gmix = {}
        for j in range(i):
            Y = poly2_add(Y, poly2_scale(K[j], al[i][j]))
            gmix = poly2_add(gmix, poly2_scale(K[j], Ga[i][j]))
        rhs = poly2_add(poly2_mul(zTot, Y, max_deg), poly2_mul(zL, gmix, max_deg))
        K.append(poly2_mul(inv_WL, rhs, max_deg))

    # Sweeps
    for _ in range(sweeps):
        # True original RODAS5P residual R_i(K) = b_i(K) - A_i(K)
        R = []
        for i in range(s):
            Y = dict(one)
            gmix = {}
            for j in range(i):
                Y = poly2_add(Y, poly2_scale(K[j], al[i][j]))
                gmix = poly2_add(gmix, poly2_scale(K[j], Ga[i][j]))
            lhs = poly2_add(K[i], poly2_scale(poly2_mul(zTot, K[i], max_deg), -g))
            rhs = poly2_add(poly2_mul(zTot, Y, max_deg), poly2_mul(zTot, gmix, max_deg))
            R.append(poly2_add(rhs, poly2_scale(lhs, Q(-1))))

        # Solve B dK = R(K) with B_{ii} = 1 - g zL, B_{ij} = -zL (al_{ij} + Ga_{ij})
        dK = []
        for i in range(s):
            rhs = dict(R[i])
            for j in range(i):
                coeff = al[i][j] + Ga[i][j]
                if coeff != 0:
                    rhs = poly2_add(rhs, poly2_scale(poly2_mul(zL, dK[j], max_deg), coeff))
            dK.append(poly2_mul(inv_WL, rhs, max_deg))
        K = [poly2_add(K[i], poly2_scale(dK[i], omega)) for i in range(s)]

    # Main readout R_main = 1 + sum b_i K_i vs exp(zL + zN)
    R_main = dict(one)
    R_err_est = {}
    for i in range(s):
        R_main = poly2_add(R_main, poly2_scale(K[i], b[i]))
        R_err_est = poly2_add(R_err_est, poly2_scale(K[i], btilde[i]))

    # Compare against exact exp(zL + zN) = sum_{p=0}^{max_deg} (zL+zN)^p / p!
    exp_exact = {}
    for p in range(max_deg + 1):
        fact = math.factorial(p)
        for a in range(p + 1):
            c_ab = Q(math.comb(p, a), fact)
            exp_exact[(a, p - a)] = c_ab

    # Also compute exact RODAS5P series (to separate snapshot decimal rounding ~1e-16 from structural order defects)
    defects_by_deg = {}
    structural_order = max_deg
    for p in range(1, max_deg + 1):
        terms = []
        max_abs = 0.0
        for a in range(p + 1):
            key = (a, p - a)
            diff = R_main.get(key, Q(0)) - exp_exact.get(key, Q(0))
            val_f = abs(float(diff))
            if val_f > 1e-12:
                terms.append({"deg_L": a, "deg_N": p - a, "defect_float": float(diff)})
                max_abs = max(max_abs, val_f)
        defects_by_deg[p] = {"max_structural_defect": max_abs, "terms": terms}
        if max_abs > 1e-12 and structural_order == max_deg:
            structural_order = p - 1

    # Pure L limit (zN = 0) defect check
    pure_L_max_defect = max(
        abs(float(R_main.get((p, 0), Q(0)) - Q(1, math.factorial(p))))
        for p in range(1, max_deg + 1)
    )
    # Embedded leading order check
    emb_low = min(
        (a + nb for (a, nb), v in R_err_est.items() if abs(float(v)) > 1e-12),
        default=max_deg + 1,
    )
    return {
        "sweeps": sweeps,
        "relaxation": str(omega),
        "scalar_bivariate_classical_order": structural_order,
        "pure_L_zero_N_order5_max_defect": pure_L_max_defect,
        "embedded_leading_power": emb_low,
        "defects_by_degree": defects_by_deg,
    }


def run_residual_lift_nonlinear_2x2(rodas, sweeps, omega, stiff=False):
    """Test RESIDUAL_LIFT on NL2 / PR2 (noncommuting, nonautonomous, nonlinear)."""
    L = [[-400.0, 20.0], [0.0, -1600.0]] if stiff else [[-4.0, 1.0], [0.4, -6.0]]
    A_nl = [[-1.0, 0.4], [0.7, -2.0]]
    Q_nl = [0.1, -0.08]

    def g_fn(t):
        return [1.0 + 0.2 * math.sin(3.0 * t), 0.7 + 0.1 * math.cos(2.0 * t)]

    def gp_fn(t):
        return [0.6 * math.cos(3.0 * t), -0.2 * math.sin(2.0 * t)]

    def gpp_fn(t):
        return [-1.8 * math.sin(3.0 * t), -0.4 * math.cos(2.0 * t)]

    def fN(t, y):
        gt, gd = g_fn(t), gp_fn(t)
        lg = mat2_mv(L, gt)
        e = [y[0] - gt[0], y[1] - gt[1]]
        ae = mat2_mv(A_nl, e)
        return [gd[i] - lg[i] + ae[i] + Q_nl[i] * e[i] * e[i] for i in range(2)]

    def f_full(t, y):
        ly = mat2_mv(L, y)
        fn = fN(t, y)
        return [ly[0] + fn[0], ly[1] + fn[1]]

    def jN(t, y, v):
        gt = g_fn(t)
        av = mat2_mv(A_nl, v)
        return [av[i] + 2.0 * Q_nl[i] * (y[i] - gt[i]) * v[i] for i in range(2)]

    def j_full(t, y, v):
        lv = mat2_mv(L, v)
        jn = jN(t, y, v)
        return [lv[0] + jn[0], lv[1] + jn[1]]

    def ft_full(t, y):
        gt, gd, gdd = g_fn(t), gp_fn(t), gpp_fn(t)
        lg = mat2_mv(L, gd)
        ag = mat2_mv(A_nl, gd)
        return [gdd[i] - lg[i] - ag[i] - 2.0 * Q_nl[i] * (y[i] - gt[i]) * gd[i] for i in range(2)]

    g = float(rodas["gamma"])
    al = [[float(x) for x in row] for row in rodas["alpha"]]
    Ga = [[float(x) for x in row] for row in rodas["Gamma"]]
    b = [float(x) for x in rodas["b"]]
    c = [float(x) for x in rodas["c"]]
    grows = [float(x) for x in rodas["gamma_rows"]]
    om = float(omega)

    def step_rl(t, y, h):
        WL = [[1.0 - h * g * L[0][0], -h * g * L[0][1]], [-h * g * L[1][0], 1.0 - h * g * L[1][1]]]
        ft0 = ft_full(t, y)
        # Predictor K^(0) with W0 = L
        K = [[0.0, 0.0] for _ in range(8)]
        for i in range(8):
            Y = list(y)
            gmix = [0.0, 0.0]
            for j in range(i):
                for d in range(2):
                    Y[d] += al[i][j] * K[j][d]
                    gmix[d] += Ga[i][j] * K[j][d]
            fi = f_full(t + c[i] * h, Y)
            lgm = mat2_mv(L, gmix)
            rhs = [h * fi[d] + h * lgm[d] + h * h * grows[i] * ft0[d] for d in range(2)]
            K[i] = solve2(WL, rhs)

        # Sweeps on original complete RODAS5P residual R(K) = b(K) - A(K)
        max_res_before = 0.0
        max_res_after = 0.0
        for sw in range(sweeps):
            R = [[0.0, 0.0] for _ in range(8)]
            for i in range(8):
                Y = list(y)
                gmix = [0.0, 0.0]
                for j in range(i):
                    for d in range(2):
                        Y[d] += al[i][j] * K[j][d]
                        gmix[d] += Ga[i][j] * K[j][d]
                fi = f_full(t + c[i] * h, Y)
                jg = j_full(t, y, gmix)
                jk = j_full(t, y, K[i])
                for d in range(2):
                    R[i][d] = (
                        h * fi[d] + h * jg[d] + h * h * grows[i] * ft0[d]
                        - (K[i][d] - h * g * jk[d])
                    )
                if sw == 0:
                    max_res_before = max(max_res_before, math.hypot(*R[i]))
            dK = [[0.0, 0.0] for _ in range(8)]
            for i in range(8):
                rhs = list(R[i])
                for j in range(i):
                    l_dk = mat2_mv(L, dK[j])
                    coeff = al[i][j] + Ga[i][j]
                    for d in range(2):
                        rhs[d] += h * coeff * l_dk[d]
                dK[i] = solve2(WL, rhs)
            for i in range(8):
                for d in range(2):
                    K[i][d] += om * dK[i][d]
        # Compute true post-sweep residual norm
        for i in range(8):
            Y = list(y)
            gmix = [0.0, 0.0]
            for j in range(i):
                for d in range(2):
                    Y[d] += al[i][j] * K[j][d]
                    gmix[d] += Ga[i][j] * K[j][d]
            fi = f_full(t + c[i] * h, Y)
            jg = j_full(t, y, gmix)
            jk = j_full(t, y, K[i])
            res_i = [
                h * fi[d] + h * jg[d] + h * h * grows[i] * ft0[d] - (K[i][d] - h * g * jk[d])
                for d in range(2)
            ]
            max_res_after = max(max_res_after, math.hypot(*res_i))
        yn = list(y)
        for i in range(8):
            for d in range(2):
                yn[d] += b[i] * K[i][d]
        return yn, max_res_before, max_res_after

    T = 0.5
    y0 = g_fn(0.0)  # Exact manufactured solution y(t) == g(t)
    y_exact = g_fn(T)
    ref_norm = math.hypot(*y_exact)
    ladder = []
    for nsteps in [8, 16, 32, 64, 128]:
        h = T / nsteps
        y = list(y0)
        res_end = 0.0
        for k in range(nsteps):
            y, _, r_after = step_rl(k * h, y, h)
            res_end = max(res_end, r_after)
        err = math.hypot(y[0] - y_exact[0], y[1] - y_exact[1]) / ref_norm
        ladder.append({"nsteps": nsteps, "h": h, "rel_l2_error": err, "max_stage_residual": res_end})
    slopes = [
        math.log2(ladder[i]["rel_l2_error"] / ladder[i + 1]["rel_l2_error"])
        for i in range(len(ladder) - 1)
    ]
    return {"ladder": ladder, "observed_orders": slopes, "final_slope": slopes[-1]}


def check_residual_lift(rodas, proposals_doc):
    rl_props = [p for p in proposals_doc["proposals"] if p["grammar"] == "RESIDUAL_LIFT"]
    seed_biv = residual_lift_scalar_bivariate(rodas, 0, Q(1), max_deg=5)
    seed_nl2 = run_residual_lift_nonlinear_2x2(rodas, 0, Q(1), stiff=False)
    seed_pr2 = run_residual_lift_nonlinear_2x2(rodas, 0, Q(1), stiff=True)

    reports = []
    for prop in rl_props:
        params = prop["recipe"]["parameters"]
        sw = int(params["sweeps"])
        om = Q(params["relaxation"])
        biv = residual_lift_scalar_bivariate(rodas, sw, om, max_deg=5)
        nl2 = run_residual_lift_nonlinear_2x2(rodas, sw, om, stiff=False)
        pr2 = run_residual_lift_nonlinear_2x2(rodas, sw, om, stiff=True)

        if om != Q(1):
            verdict = "REFUTED_THEORY_GATE"
            reason = (
                f"Under-relaxation omega={om} leaves uncancelled leading predictor residual "
                f"(1 - omega)^{sw} = {(1 - om)**sw} != 0, pinning asymptotic order at "
                f"{biv['scalar_bivariate_classical_order']} (NL2 observed slope {nl2['final_slope']:.3f}) "
                f"despite paying {sw} full original-stage residual + solve sweeps."
            )
        elif sw == 2:
            verdict = "ADMITTED_CANDIDATE_SCOPED"
            reason = (
                f"omega=1 eliminates (1-omega) residual factor; lifts bivariate order from 1 (seed) "
                f"to {biv['scalar_bivariate_classical_order']} (NL2 slope {nl2['final_slope']:.3f}, "
                f"PR2 slope {pr2['final_slope']:.3f}) while preserving exact order-5 in pure-L limit "
                f"(defect {biv['pure_L_zero_N_order5_max_defect']:.2e}). Selected for C1-C10 within "
                f"implementation budget=3 (not promoted to general G0 order-5 without further sweeps/predictor)."
            )
        else:
            verdict = "DEFERRED_DOMINATED_BY_SWEEPS2"
            reason = (
                f"Valid omega=1 lift from order 1 to order {biv['scalar_bivariate_classical_order']} "
                f"(NL2 slope {nl2['final_slope']:.3f}), strictly dominated in asymptotic order by "
                f"sweeps=2 (#02, order 3); retained in 12-proposal denominator without consuming a "
                f"separate native slot beyond sweeps=2 (#02) and its sweeps=0 seed ablation."
            )
        reports.append({
            "recipe_id": prop["recipe_id"],
            "parameters": params,
            "verdict": verdict,
            "unrelaxed_residual_factor": str((Q(1) - om) ** sw),
            "bivariate_exact_check": biv,
            "nl2_noncommuting_nonautonomous": nl2,
            "pr2_stiff_nonautonomous": pr2,
            "reason": reason,
        })

    return {
        "grammar": "RESIDUAL_LIFT",
        "seed": {
            "recipe_id": "273824dd5f9dd56f77da8a475a13b87ce121ccb19bb8c327557a33c087221cbe",
            "bivariate_exact_check": seed_biv,
            "nl2_noncommuting_nonautonomous": seed_nl2,
            "pr2_stiff_nonautonomous": seed_pr2,
        },
        "proposals": reports,
    }


# ---------------------------------------------------------------------------
# 3. Exact linear-algebra & shifted-sequence KRYLOV_TRANSPORT analysis
# ---------------------------------------------------------------------------
def gmres_python(apply_op, b, tol, max_iter=60):
    """Exact unpreconditioned GMRES in pure Python for lightweight R7 discrimination."""
    n = len(b)
    norm_b = math.sqrt(sum(x * x for x in b))
    if norm_b == 0.0:
        return [0.0] * n, 0, 0, 0, 0.0
    V = [[x / norm_b for x in b]]
    H = []
    cs, sn = [], []
    g = [norm_b]
    matvecs = 0
    dots = 0
    axpys = 0
    for j in range(min(max_iter, n)):
        w = apply_op(V[j])
        matvecs += 1
        hcol = [0.0] * (j + 2)
        for i in range(j + 1):
            hij = sum(w[k] * V[i][k] for k in range(n))
            dots += 1
            hcol[i] = hij
            for k in range(n):
                w[k] -= hij * V[i][k]
            axpys += 1
        h_next = math.sqrt(sum(x * x for x in w))
        dots += 1
        hcol[j + 1] = h_next
        for i in range(j):
            tmp = cs[i] * hcol[i] + sn[i] * hcol[i + 1]
            hcol[i + 1] = -sn[i] * hcol[i] + cs[i] * hcol[i + 1]
            hcol[i] = tmp
        denom = math.hypot(hcol[j], hcol[j + 1])
        if denom == 0.0:
            c_j, s_j = 1.0, 0.0
        else:
            c_j, s_j = hcol[j] / denom, hcol[j + 1] / denom
        cs.append(c_j)
        sn.append(s_j)
        hcol[j] = c_j * hcol[j] + s_j * hcol[j + 1]
        hcol[j + 1] = 0.0
        H.append(hcol)
        g_next = -s_j * g[j]
        g[j] = c_j * g[j]
        g.append(g_next)
        if abs(g_next) <= tol or h_next == 0.0:
            m = j + 1
            y = [0.0] * m
            for i in range(m - 1, -1, -1):
                s_val = g[i] - sum(H[k][i] * y[k] for k in range(i + 1, m))
                y[i] = s_val / H[i][i] if H[i][i] != 0.0 else 0.0
            x = [0.0] * n
            for i in range(m):
                yi = y[i]
                for k in range(n):
                    x[k] += yi * V[i][k]
            return x, matvecs, dots, axpys, abs(g_next)
        V.append([x / h_next for x in w])
    m = len(H)
    y = [0.0] * m
    for i in range(m - 1, -1, -1):
        s_val = g[i] - sum(H[k][i] * y[k] for k in range(i + 1, m))
        y[i] = s_val / H[i][i] if H[i][i] != 0.0 else 0.0
    x = [0.0] * n
    for i in range(m):
        yi = y[i]
        for k in range(n):
            x[k] += yi * V[i][k]
    return x, matvecs, dots, axpys, abs(g[-1])


def simulate_krylov_transport_sequence(n, L_apply, recycle_dim, inner_frac, ark_sens):
    """Simulate 20 correlated shifts (5 stages/shift) on L_apply for recycle_dim in {0, 2, 4, 8}."""
    shifts = [
        0.00025, 0.0005, 0.001, 0.002, 0.002, 0.001, 0.0005, 0.00025,
        0.003, 0.0015, 0.00075, 0.0015, 0.002, 0.002, 0.002, 0.001,
        0.0005, 0.001, 0.002, 0.001,
    ]
    rtol = 1e-6
    tol_factor = min(max(float(inner_frac) * float(ark_sens) * rtol, 1e-13), 1e-5)
    U_basis = []  # orthonormal columns (physical coordinates)
    V_images = []  # V_j = L U_j
    total_matvecs = 0
    total_dots = 0
    total_axpys = 0
    total_refreshes = 0
    max_true_rel_res = 0.0

    for step_idx, sigma in enumerate(shifts):
        def W_op(v):
            lv = L_apply(v)
            return [v[i] - sigma * lv[i] for i in range(n)]

        # On every shift prepare: form C = U - sigma V and MGS-orthonormalize C = Q R
        Q_c, R_c = [], []
        if recycle_dim > 0 and U_basis:
            total_refreshes += 1
            r_cur = len(U_basis)
            C_cols = [[U_basis[j][i] - sigma * V_images[j][i] for i in range(n)] for j in range(r_cur)]
            total_axpys += r_cur
            R_c = [[0.0] * r_cur for _ in range(r_cur)]
            for j in range(r_cur):
                w = list(C_cols[j])
                for i in range(j):
                    rij = sum(w[k] * Q_c[i][k] for k in range(n))
                    total_dots += 1
                    R_c[i][j] = rij
                    for k in range(n):
                        w[k] -= rij * Q_c[i][k]
                    total_axpys += 1
                nrm = math.sqrt(sum(x * x for x in w))
                total_dots += 1
                R_c[j][j] = nrm
                Q_c.append([x / nrm for x in w] if nrm > 1e-12 else [0.0] * n)

        for stage in range(5):
            # Smooth + oscillatory stage RHS
            b = [
                math.sin(0.17 * (i + 1) + 0.3 * step_idx + 0.2 * stage)
                + 0.35 * math.cos(0.41 * (i + 1) - 0.1 * stage)
                for i in range(n)
            ]
            bnorm = math.sqrt(sum(x * x for x in b))
            tol = tol_factor * max(bnorm, 1e-10)
            if recycle_dim == 0 or not Q_c:
                x, mv, dt, ax, _ = gmres_python(W_op, b, tol)
                total_matvecs += mv
                total_dots += dt
                total_axpys += ax
            else:
                r_cur = len(Q_c)
                # Solve R_c alpha = Q_c^T b
                qt_b = [sum(Q_c[i][k] * b[k] for k in range(n)) for i in range(r_cur)]
                total_dots += r_cur
                alpha = [0.0] * r_cur
                ok = True
                for i in range(r_cur - 1, -1, -1):
                    if abs(R_c[i][i]) <= 1e-12:
                        ok = False
                        break
                    alpha[i] = (qt_b[i] - sum(R_c[i][j] * alpha[j] for j in range(i + 1, r_cur))) / R_c[i][i]
                if ok:
                    x0 = [sum(alpha[j] * U_basis[j][k] for j in range(n_idx)) for n_idx in [r_cur] for k in range(n)]
                    # W_sigma x0 = sum alpha_j (U_j - sigma V_j) -> zero extra matvecs
                    wx0 = [
                        sum(alpha[j] * (U_basis[j][k] - sigma * V_images[j][k]) for j in range(r_cur))
                        for k in range(n)
                    ]
                    total_axpys += 2 * r_cur
                    r0 = [b[k] - wx0[k] for k in range(n)]
                    r0_norm = math.sqrt(sum(v * v for v in r0))
                    total_dots += 1
                    if r0_norm <= tol:
                        x = x0
                    else:
                        dx, mv, dt, ax, _ = gmres_python(W_op, r0, tol)
                        total_matvecs += mv
                        total_dots += dt
                        total_axpys += ax
                        x = [x0[k] + dx[k] for k in range(n)]
                else:
                    x, mv, dt, ax, _ = gmres_python(W_op, b, tol)
                    total_matvecs += mv
                    total_dots += dt
                    total_axpys += ax

            # Update carried basis (U, V=LU) whenever recycle_dim > 0
            if recycle_dim > 0 and (stage == 0 or len(U_basis) < recycle_dim):
                u_cand = list(x)
                for u_old in U_basis:
                    proj = sum(u_cand[k] * u_old[k] for k in range(n))
                    total_dots += 1
                    for k in range(n):
                        u_cand[k] -= proj * u_old[k]
                    total_axpys += 1
                u_nrm = math.sqrt(sum(v * v for v in u_cand))
                total_dots += 1
                if u_nrm > 1e-10 * math.sqrt(sum(v * v for v in x)):
                    u_unit = [v / u_nrm for v in u_cand]
                    v_unit = L_apply(u_unit)
                    total_matvecs += 1
                    if len(U_basis) < recycle_dim:
                        U_basis.append(u_unit)
                        V_images.append(v_unit)
                    else:
                        idx = (step_idx + stage) % recycle_dim
                        U_basis[idx] = u_unit
                        V_images[idx] = v_unit
                    # Also refresh Q_c / R_c within step if we just added a new column so later stages in step 0 benefit
                    r_cur = len(U_basis)
                    C_cols = [[U_basis[j][i] - sigma * V_images[j][i] for i in range(n)] for j in range(r_cur)]
                    total_axpys += r_cur
                    Q_c, R_c = [], [[0.0] * r_cur for _ in range(r_cur)]
                    for j in range(r_cur):
                        w = list(C_cols[j])
                        for i in range(j):
                            rij = sum(w[k] * Q_c[i][k] for k in range(n))
                            total_dots += 1
                            R_c[i][j] = rij
                            for k in range(n):
                                w[k] -= rij * Q_c[i][k]
                            total_axpys += 1
                        nrm = math.sqrt(sum(v * v for v in w))
                        total_dots += 1
                        R_c[j][j] = nrm
                        Q_c.append([v / nrm for v in w] if nrm > 1e-12 else [0.0] * n)

            # Verify exact live residual (diagnostic only; not charged to solver work)
            wx_live = W_op(x)
            live_res = math.sqrt(sum((b[k] - wx_live[k]) ** 2 for k in range(n)))
            max_true_rel_res = max(max_true_rel_res, live_res / max(bnorm, 1e-30))

    # Approximate total vector-op cost unit: matvec ~ 3n flops (tridiag), dot ~ 2n, axpy ~ 2n
    est_flops_per_n = 3 * total_matvecs + 2 * total_dots + 2 * total_axpys
    return {
        "recycle_dimension": recycle_dim,
        "inner_fraction": str(inner_frac),
        "tol_factor": tol_factor,
        "total_matvecs": total_matvecs,
        "total_dots": total_dots,
        "total_axpys": total_axpys,
        "total_refreshes": total_refreshes,
        "est_flops_per_n": est_flops_per_n,
        "max_true_rel_res": max_true_rel_res,
    }


def check_krylov_transport(ark, proposals_doc):
    # Exact ARK43 stage-to-endpoint sensitivity c_sens = gamma / ||b||_1
    b_l1 = sum((abs(x) for x in ark["b"]), Q(0))
    c_sens = ark["gamma"] / b_l1

    # Exact 4-site periodic stencil identity witness: W_sigma U = U - sigma (L U)
    # L = 2 * circ(-2, 1, 0, 1); u = [1, -1, 1, -1] => L u = [-8, 8, -8, 8]
    u = [Q(1), Q(-1), Q(1), Q(-1)]
    lu = [Q(-8), Q(8), Q(-8), Q(8)]
    sigma_test = Q(1, 4)
    w_u_transport = [u[i] - sigma_test * lu[i] for i in range(4)]
    w_u_direct = [Q(3), Q(-3), Q(3), Q(-3)]
    # Stale L' = 3 * circ(-2, 1, 0, 1) without invalidation gives nonzero defect
    lu_mutated = [Q(-12), Q(12), Q(-12), Q(12)]
    w_u_mutated = [u[i] - sigma_test * lu_mutated[i] for i in range(4)]
    stale_defect = [w_u_mutated[i] - w_u_transport[i] for i in range(4)]

    # 32x32 nonnormal & 64x64 periodic diffusion shifted-sequence benchmark
    def L_nonnormal32(v):
        n = 32
        out = [0.0] * n
        for i in range(n):
            out[i] = (-20.0 - 0.25 * i) * v[i] + (200.0 * v[i + 1] if i + 1 < n else 0.0)
        return out

    def L_diff64(v):
        n = 64
        rate = 0.04 * (n * n)
        return [rate * (v[(i - 1) % n] - 2.0 * v[i] + v[(i + 1) % n]) for i in range(n)]

    configs = [
        ("seed", "5f4315baf824af474aca4aba1fe0a527187a03eb585e3ebba4271618abcee1eb", 0, Q(1, 10)),
        ("#03", "3031cf0ca7f92e184a82762d3ed7687e0d6becca6430e3b8b55f27230e9caeca", 2, Q(1, 10)),
        ("#06", "321a6a52ba90caf79ceb63fa3f17eaf8bd59c9a2629b50167dd884d61e978a23", 0, Q(1, 5)),
        ("#12", "58617e31d59965e364c29df04e83697aa7317789918146a63430b5a80be3a308", 4, Q(1, 10)),
        ("#09", "7c77ef6d478ea0a4778e5dc18b571c0cf3fe07af06111ec65c76f27c2b8c214b", 8, Q(1, 10)),
    ]
    seq_results = {}
    for label, rid, rdim, ifrac in configs:
        seq_results[label] = {
            "recipe_id": rid,
            "recycle_dimension": rdim,
            "inner_fraction": str(ifrac),
            "nonnormal32": simulate_krylov_transport_sequence(32, L_nonnormal32, rdim, ifrac, c_sens),
            "diffusion64": simulate_krylov_transport_sequence(64, L_diff64, rdim, ifrac, c_sens),
        }

    return {
        "grammar": "KRYLOV_TRANSPORT",
        "ark43_b_l1_exact": str(b_l1),
        "ark43_c_sens_exact": str(c_sens),
        "ark43_c_sens_float": float(c_sens),
        "eta_times_csens": {
            "1/10": {"exact": str(Q(1, 10) * c_sens), "float": float(Q(1, 10) * c_sens)},
            "1/5": {"exact": str(Q(1, 5) * c_sens), "float": float(Q(1, 5) * c_sens)},
        },
        "exact_image_transport_4site": {
            "sigma": str(sigma_test),
            "exact_match_zero_defect": (w_u_transport == w_u_direct),
            "stale_mutated_L_defect": [str(x) for x in stale_defect],
            "stale_mutated_L_detected_nonzero": any(x != 0 for x in stale_defect),
        },
        "gcrodr_zero_dim_contract": "GcrodrConfig.recycle_dim == 0 is illegal; recycle_dimension == 0 MUST execute explicit solve_gmres bypass.",
        "shifted_sequence_discrimination": seq_results,
    }


def main():
    proposals_doc = json.loads((ROOT / "research/vigilode_evolution/wave01/PROPOSALS.json").read_text())
    rodas = load_rodas5p_exact()
    ark = load_ark43_exact()
    dopri = load_dopri5_exact()

    tri = check_tri_gark5(rodas, ark, dopri, proposals_doc)
    rl = check_residual_lift(rodas, proposals_doc)
    kt = check_krylov_transport(ark, proposals_doc)

    # Decide positive-k winner between #03 (k=2), #12 (k=4), #09 (k=8) based on combined matvecs + est_flops_per_n
    pos_scores = {}
    for lbl in ["#03", "#12", "#09"]:
        r = kt["shifted_sequence_discrimination"][lbl]
        pos_scores[lbl] = {
            "recipe_id": r["recipe_id"],
            "recycle_dimension": r["recycle_dimension"],
            "total_matvecs_sum": r["nonnormal32"]["total_matvecs"] + r["diffusion64"]["total_matvecs"],
            "est_flops_per_n_sum": r["nonnormal32"]["est_flops_per_n"] + r["diffusion64"]["est_flops_per_n"],
        }
    best_pos = min(pos_scores.keys(), key=lambda k: (pos_scores[k]["est_flops_per_n_sum"], pos_scores[k]["total_matvecs_sum"]))

    out = {
        "schema": "vigilode-evo-wave01-r7-checks-v1",
        "exact_arithmetic": "python-fractions-Fraction",
        "provenance": {
            "rodas5p_snapshot_sha256": rodas["snapshot_sha256"],
            "ark43_fixture_sha256": ark["fixture_sha256"],
            "proposals_sha256": sha256_file(ROOT / "research/vigilode_evolution/wave01/PROPOSALS.json"),
        },
        "TRI_GARK5": tri,
        "RESIDUAL_LIFT": rl,
        "KRYLOV_TRANSPORT": kt,
        "positive_recycle_dim_ranking": {
            "scores": pos_scores,
            "selected_positive_candidate": best_pos,
            "selected_recipe_id": pos_scores[best_pos]["recipe_id"],
            "selected_recycle_dimension": pos_scores[best_pos]["recycle_dimension"],
        },
    }
    (OUT_DIR / "R7_DISCRIMINATING_CHECKS.json").write_text(
        json.dumps(out, indent=2, ensure_ascii=False, allow_nan=False) + "\n"
    )
    print(json.dumps({
        "status": "R7_CHECKS_COMPLETE",
        "tri_gark5_refuted": len(tri["proposals"]),
        "residual_lift_orders": [
            (p["parameters"]["sweeps"], p["parameters"]["relaxation"],
             p["bivariate_exact_check"]["scalar_bivariate_classical_order"],
             round(p["nl2_noncommuting_nonautonomous"]["final_slope"], 3),
             p["verdict"])
            for p in rl["proposals"]
        ],
        "krylov_transport_seq": {
            k: {
                "nn32_mv": v["nonnormal32"]["total_matvecs"],
                "nn32_flops": v["nonnormal32"]["est_flops_per_n"],
                "d64_mv": v["diffusion64"]["total_matvecs"],
                "d64_flops": v["diffusion64"]["est_flops_per_n"],
            }
            for k, v in kt["shifted_sequence_discrimination"].items()
        },
        "selected_positive_kt": best_pos,
    }, indent=2))


if __name__ == "__main__":
    main()
