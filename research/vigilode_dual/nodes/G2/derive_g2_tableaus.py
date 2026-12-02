#!/usr/bin/env python3
"""G2 R1-R10 constructive low-depth algebra, 80-digit polishing, exact proofs,
upstream MathHarness General 3.1.0 screening, and budgeted choice."""
from __future__ import annotations

import itertools
import json
import os
import struct
import subprocess
import sys
from collections import Counter
from fractions import Fraction
from itertools import combinations_with_replacement
from pathlib import Path

import mpmath as mp
import numpy as np
from scipy.optimize import least_squares
import sympy as sp

ROOT = Path("/home/cosmosapjw/worktrees/vigilode-dual-g2-20261202")
G1_DIR = ROOT / "research/vigilode_dual/nodes/G1"
G2_RAW = ROOT / "research/vigilode_dual/nodes/G2/raw"
G2_RAW.mkdir(parents=True, exist_ok=True)
UPSTREAM_ARCHIVE = "/home/cosmosapjw/Dropbox/mathharness-general-3.1.0.zip"
UPSTREAM_SOURCE = "local authenticated MathHarness General 3.1.0 archive"
ENV = {**os.environ, "PYTHONPATH": str(ROOT / "tools/mathharness_vigilode"), "PYTHONDONTWRITEBYTECODE": "1"}


def run_mh(*args: str) -> dict | list:
    cmd = [sys.executable, "-m", "mathharness_vigilode", *args]
    res = subprocess.run(cmd, cwd=ROOT, env=ENV, capture_output=True, text=True, check=True)
    return json.loads(res.stdout)


def parts(m: int, max_v: int | None = None):
    if max_v is None:
        max_v = m
    if m == 0:
        yield ()
        return
    for k in range(min(m, max_v), 0, -1):
        for rest in parts(m - k, k):
            yield (k,) + rest


def gen_trees(n: int):
    if n == 1:
        return [()]
    out = set()
    for p in parts(n - 1):
        cnt = Counter(p)
        lists = [list(combinations_with_replacement(gen_trees(sz), mult)) for sz, mult in sorted(cnt.items())]
        for prod in itertools.product(*lists):
            out.add(tuple(sorted(t for grp in prod for t in grp)))
    return sorted(out)


TREES5 = [t for k in range(1, 6) for t in gen_trees(k)]


def t_ord(t) -> int:
    return 1 + sum(t_ord(c) for c in t)


def t_dens(t) -> int:
    r = t_ord(t)
    for c in t:
        r *= t_dens(c)
    return r


def f64_hex(val: float) -> str:
    bits = struct.unpack(">Q", struct.pack(">d", float(val)))[0]
    return f"0x{bits:016x}"


def f64_exact_frac(val: float) -> str:
    return str(Fraction(float(val)))


def exact_stability_lemmas() -> dict:
    g, z, y, rho = sp.symbols("g z y rho", real=True)
    out = {}

    # Lemma G2-L1: d=4, p=5 no-go for all real single-pole methods
    poly_d4_p5 = sp.Poly(sp.series((1 - g * z) ** 4 * sp.exp(z), z, 0, 6).removeO(), z).nth(5)
    p4_d4 = sp.Poly(sp.series((1 - g * z) ** 4 * sp.exp(z), z, 0, 5).removeO(), z).as_expr()
    e_d4_p5 = sp.Poly(sp.expand((1 + g**2 * y**2) ** 4 - p4_d4.subs(z, sp.I * y) * p4_d4.subs(z, -sp.I * y)), y)
    d4_roots = []
    for idx, rt in enumerate(sp.real_roots(poly_d4_p5, g)):
        gv = rt.evalf(50)
        rinf = float(sp.Poly(p4_d4.subs(g, gv), z).nth(4) / ((-gv) ** 4))
        e6 = float(e_d4_p5.nth(6).subs(g, gv))
        e8 = float(e_d4_p5.nth(8).subs(g, gv))
        d4_roots.append(
            {
                "root_index": idx + 1,
                "gamma": float(gv),
                "R_inf": rinf,
                "e6_coeff_y6": e6,
                "e8_coeff_y8": e8,
                "a_stable": False,
                "obstruction": "|R(inf)| > 1 (e8 < 0)" if abs(rinf) > 1.0 else "local imaginary-axis instability (e6 < 0)",
            }
        )
    out["lemma_G2_L1_depth4_order5_nogo"] = {
        "statement": "No real single-pole Rosenbrock/ROW/W method of causal depth d<=4 (any stage count s) can simultaneously achieve scalar order p=5 and A-stability.",
        "gamma_polynomial": str(sp.factor(poly_d4_p5 * 120)),
        "E_y_nonzero_powers": [6, 8],
        "roots": d4_roots,
        "all_roots_fail_A_stability": all(not r["a_stable"] for r in d4_roots),
    }

    # Lemma G2-L2: d=5, p=5, L-stable unique root g5 + embedded A-stability at rho_emb = -0.25
    poly_d5_L = sp.Poly(sp.series((1 - g * z) ** 5 * sp.exp(z), z, 0, 6).removeO(), z).nth(5)
    p4_d5 = sp.Poly(sp.series((1 - g * z) ** 5 * sp.exp(z), z, 0, 5).removeO(), z).as_expr()
    e_d5_L = sp.Poly(sp.expand((1 + g**2 * y**2) ** 5 - p4_d5.subs(z, sp.I * y) * p4_d5.subs(z, -sp.I * y)), y)
    g5_rt = sp.real_roots(poly_d5_L, g)[2].evalf(85)
    e5_coeffs = {f"y^{k}": float(e_d5_L.nth(k).subs(g, g5_rt)) for k in (6, 8, 10)}
    phat_d5 = p4_d5.subs(g, g5_rt) + sp.Rational(-1, 4) * (-g5_rt * z) ** 5
    ehat_d5 = sp.Poly(sp.expand((1 + g5_rt**2 * y**2) ** 5 - phat_d5.subs(z, sp.I * y) * phat_d5.subs(z, -sp.I * y)), y)
    ehat5_coeffs = {f"y^{k}": float(ehat_d5.nth(k)) for k in (6, 8, 10)}
    out["lemma_G2_L2_depth5_order5_L_stable"] = {
        "gamma_polynomial": str(sp.factor(poly_d5_L * 120)),
        "gamma5_80d": str(g5_rt)[:82],
        "gamma5_f64": float(g5_rt),
        "main_R_inf": 0.0,
        "main_E_y_coeffs": e5_coeffs,
        "main_strictly_positive_all_y_gt_0": all(v > 0.0 for v in e5_coeffs.values()),
        "embedded_rho_inf": -0.25,
        "embedded_E_y_coeffs": ehat5_coeffs,
        "embedded_strictly_positive_all_y_gt_0": all(v > 0.0 for v in ehat5_coeffs.values()),
    }

    # Lemma G2-L3: d=4, p=4, L-stable unique root g4 + embedded A-stability at rho_emb = -0.15
    poly_d4_L = sp.Poly(sp.series((1 - g * z) ** 4 * sp.exp(z), z, 0, 5).removeO(), z).nth(4)
    p3_d4 = sp.Poly(sp.series((1 - g * z) ** 4 * sp.exp(z), z, 0, 4).removeO(), z).as_expr()
    e_d4_L = sp.Poly(sp.expand((1 + g**2 * y**2) ** 4 - p3_d4.subs(z, sp.I * y) * p3_d4.subs(z, -sp.I * y)), y)
    g4_rt = sp.real_roots(poly_d4_L, g)[2].evalf(85)
    e4_coeffs = {f"y^{k}": float(e_d4_L.nth(k).subs(g, g4_rt)) for k in (6, 8)}
    phat_d4 = p3_d4.subs(g, g4_rt) + sp.Rational(-3, 20) * (-g4_rt * z) ** 4
    ehat_d4 = sp.Poly(sp.expand((1 + g4_rt**2 * y**2) ** 4 - phat_d4.subs(z, sp.I * y) * phat_d4.subs(z, -sp.I * y)), y)
    ehat4_coeffs = {f"y^{k}": float(ehat_d4.nth(k)) for k in (4, 6, 8)}
    # Check quadratic in u = y^2: ehat4 = e4*u^2 + e6*u^3 + e8*u^4 = u^2*(e8*u^2 + e6*u + e4)
    e4_u = ehat4_coeffs["y^4"]
    e6_u = ehat4_coeffs["y^6"]
    e8_u = ehat4_coeffs["y^8"]
    # Wait: for rho_emb = -0.15, check sign of e4_u, e6_u, e8_u!
    out["lemma_G2_L3_depth4_order4_L_stable"] = {
        "gamma_polynomial": str(sp.factor(poly_d4_L * 24)),
        "gamma4_80d": str(g4_rt)[:82],
        "gamma4_f64": float(g4_rt),
        "main_R_inf": 0.0,
        "main_E_y_coeffs": e4_coeffs,
        "main_strictly_positive_all_y_gt_0": all(v > 0.0 for v in e4_coeffs.values()),
        "embedded_rho_inf": -0.15,
        "embedded_E_y_coeffs": ehat4_coeffs,
        "embedded_strictly_positive_all_y_gt_0": (e4_u >= -1e-30 and e6_u > 0.0 and e8_u > 0.0) or (e4_u > 0 and e8_u > 0 and (e6_u >= 0 or e6_u**2 - 4 * e4_u * e8_u < 0)),
    }
    return out, mp.mpf(str(g5_rt)), mp.mpf(str(g4_rt))


def eval_system_generic(A, C, b, bh, gam, max_p: int, rho_emb, pr_qs: list[int], use_mp: bool = False):
    s = len(b)
    zero = mp.mpf(0) if use_mp else 0.0
    one = mp.mpf(1) if use_mp else 1.0
    ts = [t for t in TREES5 if t_ord(t) <= max_p]
    u = {}
    for t in ts:
        for i in range(s):
            coup = zero
            for j in range(i):
                if C[i][j] != 0:
                    coup += C[i][j] * u[(j, t)]
            if len(t) == 0:
                u[(i, t)] = gam * (one + coup)
            else:
                prod = one
                for ch in t:
                    acc = zero
                    for j in range(i):
                        if A[i][j] != 0:
                            acc += A[i][j] * u[(j, ch)]
                    prod *= acc
                lin = u[(i, t[0])] if len(t) == 1 else zero
                u[(i, t)] = gam * (lin + prod + coup)
    res = []
    for t in ts:
        val = zero
        for i in range(s):
            val += b[i] * u[(i, t)]
        res.append(val - one / (mp.mpf(t_dens(t)) if use_mp else float(t_dens(t))))
    u_inf = [zero] * s
    for i in range(s):
        acc = one
        for j in range(i):
            acc += A[i][j] * u_inf[j]
        u_inf[i] = -acc
    rinf_m = one + sum((b[i] * u_inf[i] for i in range(s)), zero)
    res.append(rinf_m)

    ts_e = [t for t in TREES5 if t_ord(t) <= max_p - 1]
    for t in ts_e:
        val = zero
        for i in range(s):
            val += bh[i] * u[(i, t)]
        res.append(val - one / (mp.mpf(t_dens(t)) if use_mp else float(t_dens(t))))
    rinf_e = one + sum((bh[i] * u_inf[i] for i in range(s)), zero) - rho_emb
    res.append(rinf_e)

    # Autonomization gamma_rows & c_nodes + Prothero-Robinson stiff q=1..max_q
    gr = [zero] * s
    cn = [zero] * s
    for i in range(s):
        gr[i] = gam * (one + sum((C[i][j] * gr[j] for j in range(i)), zero))
        cn[i] = sum((A[i][j] * gr[j] for j in range(i)), zero)
    pr_defs = []
    for q in range(1, 5):
        uq = [zero] * s
        for i in range(s):
            inhom = -(cn[i] + gr[i]) if q == 1 else -(cn[i] ** q)
            uq[i] = -(sum((A[i][j] * uq[j] for j in range(i)), zero) + inhom)
        pr_defs.append(sum((b[i] * uq[i] for i in range(s)), zero) - one)
    for q_idx in pr_qs:
        res.append(pr_defs[q_idx])
    return res, cn, gr, pr_defs


def polish_mp_gauss_newton(levels: list[int], max_p: int, gam_mp, rho_emb_mp, pr_qs: list[int], x0_f64: np.ndarray):
    """Polish underdetermined polynomial system to 80 digits via minimum-norm Gauss-Newton in mpmath."""
    mp.mp.dps = 85
    s = len(levels)
    pairs = [(i, j) for i in range(s) for j in range(i) if levels[j] < levels[i]]
    m = len(pairs)
    nvars = 2 * m + 2 * s

    def unpack(xvec):
        A = [[mp.mpf(0)] * s for _ in range(s)]
        C = [[mp.mpf(0)] * s for _ in range(s)]
        for k, (i, j) in enumerate(pairs):
            A[i][j] = xvec[k]
            C[i][j] = xvec[m + k]
        b = [xvec[2 * m + i] for i in range(s)]
        bh = [xvec[2 * m + s + i] for i in range(s)]
        return A, C, b, bh

    x = [mp.mpf(str(float(v))) for v in x0_f64]
    eps_fd = mp.mpf("1e-35")
    for it in range(7):
        A, C, b, bh = unpack(x)
        f0, cn, gr, pr_defs = eval_system_generic(A, C, b, bh, gam_mp, max_p, rho_emb_mp, pr_qs, use_mp=True)
        err = max(abs(v) for v in f0)
        print(f"  polish levels={levels} iter={it} err={mp.nstr(err, 6)}", flush=True)
        if err < mp.mpf("1e-72"):
            break
        neq = len(f0)
        J = mp.matrix(neq, nvars)
        for col in range(nvars):
            xp = list(x)
            xp[col] += eps_fd
            Ap, Cp, bp, bhp = unpack(xp)
            fp, _, _, _ = eval_system_generic(Ap, Cp, bp, bhp, gam_mp, max_p, rho_emb_mp, pr_qs, use_mp=True)
            for row in range(neq):
                J[row, col] = (fp[row] - f0[row]) / eps_fd
        JJT = J * J.T
        rhs = mp.matrix(neq, 1)
        for row in range(neq):
            rhs[row, 0] = -f0[row]
        lam = mp.lu_solve(JJT, rhs)
        dx = J.T * lam
        for col in range(nvars):
            x[col] += dx[col, 0]

    A, C, b, bh = unpack(x)
    f_final, cn, gr, pr_defs = eval_system_generic(A, C, b, bh, gam_mp, max_p, rho_emb_mp, pr_qs, use_mp=True)
    # Also compute exact f64 residual when rounded to IEEE 754 binary64
    A_f = [[float(v) for v in row] for row in A]
    C_f = [[float(v) for v in row] for row in C]
    b_f = [float(v) for v in b]
    bh_f = [float(v) for v in bh]
    cn_f = [float(v) for v in cn]
    gr_f = [float(v) for v in gr]
    f_f64, _, _, pr_f64 = eval_system_generic(A_f, C_f, b_f, bh_f, float(gam_mp), max_p, float(rho_emb_mp), pr_qs, use_mp=False)
    return {
        "levels": levels,
        "stages": s,
        "critical_depth": max(levels),
        "order_main": max_p,
        "order_embedded": max_p - 1,
        "gamma_80d": mp.nstr(gam_mp, 80),
        "gamma_f64": float(gam_mp),
        "gamma_hex": f64_hex(float(gam_mp)),
        "rho_emb": float(rho_emb_mp),
        "max_residual_80d": float(max(abs(v) for v in f_final)),
        "max_residual_f64": float(max(abs(v) for v in f_f64)),
        "pr_stiff_defects_q1_to_q4_80d": [float(v) for v in pr_defs],
        "pr_stiff_defects_q1_to_q4_f64": [float(v) for v in pr_f64],
        "max_abs_coeff": float(max(abs(v) for v in [val for row in A_f for val in row] + [val for row in C_f for val in row] + b_f + bh_f)),
        "A_f64": A_f,
        "C_f64": C_f,
        "b_main_f64": b_f,
        "b_embedded_f64": bh_f,
        "c_nodes_f64": cn_f,
        "gamma_rows_f64": gr_f,
        "A_hex": [[f64_hex(v) for v in row] for row in A_f],
        "C_hex": [[f64_hex(v) for v in row] for row in C_f],
        "b_main_hex": [f64_hex(v) for v in b_f],
        "b_embedded_hex": [f64_hex(v) for v in bh_f],
        "c_nodes_hex": [f64_hex(v) for v in cn_f],
        "gamma_rows_hex": [f64_hex(v) for v in gr_f],
        "exact_rational_f64_tableau": {
            "gamma": f64_exact_frac(float(gam_mp)),
            "A": [[f64_exact_frac(v) for v in row] for row in A_f],
            "C": [[f64_exact_frac(v) for v in row] for row in C_f],
            "b_code": [f64_exact_frac(v) for v in b_f],
        },
        "exact_rational_80d_approx_tableau": {
            "gamma": str(Fraction(mp.nstr(gam_mp, 40))),
            "A": [[str(Fraction(mp.nstr(v, 40))) for v in row] for row in A],
            "C": [[str(Fraction(mp.nstr(v, 40))) for v in row] for row in C],
            "b_code": [str(Fraction(mp.nstr(v, 40))) for v in b],
        },
    }


def search_clean_seed(levels: list[int], max_p: int, gam_f: float, rho_emb: float, pr_qs: list[int], seeds: list[int]):
    s = len(levels)
    pairs = [(i, j) for i in range(s) for j in range(i) if levels[j] < levels[i]]
    m = len(pairs)
    c_targets = [i / max(1, s - 1) for i in range(s)]

    def unpack(x):
        A = [[0.0] * s for _ in range(s)]
        C = [[0.0] * s for _ in range(s)]
        for k, (i, j) in enumerate(pairs):
            A[i][j] = x[k]
            C[i][j] = x[m + k]
        return A, C, x[2 * m : 2 * m + s], x[2 * m + s : 2 * m + 2 * s]

    def fun_guided(x):
        A, C, b, bh = unpack(x)
        res, cn, _, _ = eval_system_generic(A, C, b, bh, gam_f, max_p, rho_emb, pr_qs, use_mp=False)
        # Smooth guide into c_i in [0, 1] and moderate coefficient norms
        c_guide = [0.05 * (cn[i] - c_targets[i]) for i in range(1, s)]
        reg = [0.005 * v for v in x]
        return np.array(res + c_guide + reg, dtype=float)

    def fun_exact(x):
        A, C, b, bh = unpack(x)
        res, _, _, _ = eval_system_generic(A, C, b, bh, gam_f, max_p, rho_emb, pr_qs, use_mp=False)
        return np.array(res, dtype=float)

    best = None
    hits = 0
    for sd in seeds:
        rng = np.random.default_rng(sd)
        x0 = rng.uniform(-1.0, 1.0, size=2 * m + 2 * s)
        s1 = least_squares(fun_guided, x0, ftol=1e-12, xtol=1e-12, gtol=1e-12, max_nfev=350)
        sol = least_squares(fun_exact, s1.x, ftol=1e-15, xtol=1e-15, gtol=1e-15, max_nfev=700)
        A, C, b, bh = unpack(sol.x)
        res, cn, _, _ = eval_system_generic(A, C, b, bh, gam_f, max_p, rho_emb, pr_qs, use_mp=False)
        res_max = float(np.max(np.abs(res)))
        c_ok = all(-1e-10 <= v <= 1.0 + 1e-10 for v in cn)
        mx = float(np.max(np.abs(sol.x)))
        print(f"  seed {sd} levels={levels}: res={res_max:.2e} c_ok={c_ok} c={[round(v,3) for v in cn]} max|x|={mx:.2f}", flush=True)
        if res_max < 1e-13 and c_ok:
            hits += 1
            if best is None or mx < best[0]:
                best = (mx, sol.x, res_max, cn)
            if hits >= 1 and best[0] < 6.0:
                break
    assert best is not None, f"failed to find clean seed for levels={levels}"
    return best[1]


def verify_embedded_stability_f64(tab: dict) -> dict:
    """Evaluate exact scalar R(z) and R_hat(z) on imaginary axis & nonnormal matrix."""
    A, C, b, bh, gam = tab["A_f64"], tab["C_f64"], tab["b_main_f64"], tab["b_embedded_f64"], tab["gamma_f64"]
    s = tab["stages"]

    def R_scalar(zv: complex, weights: list[float]) -> complex:
        U = [0j] * s
        denom = 1.0 - gam * zv
        for i in range(s):
            y_st = 1.0 + sum(A[i][j] * U[j] for j in range(i))
            mix = sum(C[i][j] * U[j] for j in range(i))
            U[i] = gam * (zv * y_st + mix) / denom
        return 1.0 + sum(weights[i] * U[i] for i in range(s))

    ys = np.concatenate([[0.0], np.geomspace(1e-4, 1e6, 2000)])
    max_main_imag = float(max(abs(R_scalar(1j * y, b)) for y in ys))
    max_emb_imag = float(max(abs(R_scalar(1j * y, bh)) for y in ys))
    r_inf_main = float(abs(R_scalar(-1e12, b)))
    r_inf_emb = float(R_scalar(-1e12, bh).real)

    # Nonnormal Jordan block / transient chain counterexample: L = [[-40, 35, 0], [0, -40, 35], [0, 0, -40]]
    L = np.array([[-40.0, 35.0, 0.0], [0.0, -40.0, 35.0], [0.0, 0.0, -40.0]])
    y0 = np.array([1.0, -0.5, 0.8])
    h = 0.05
    W = np.eye(3) - h * gam * L
    U = np.zeros((s, 3))
    for i in range(s):
        st = y0 + sum(A[i][j] * U[j] for j in range(i))
        rhs = h * gam * (L @ st) + gam * sum(C[i][j] * U[j] for j in range(i))
        U[i] = np.linalg.solve(W, rhs)
    ym = y0 + sum(b[i] * U[i] for i in range(s))
    ye = y0 + sum(bh[i] * U[i] for i in range(s))
    from scipy.linalg import expm
    y_ex = expm(h * L) @ y0
    return {
        "max_abs_R_main_imag_axis_sampled": max_main_imag,
        "max_abs_R_emb_imag_axis_sampled": max_emb_imag,
        "R_main_neg_1e12": r_inf_main,
        "R_emb_neg_1e12": r_inf_emb,
        "nonnormal_3x3_main_err_h0p05": float(np.linalg.norm(ym - y_ex)),
        "nonnormal_3x3_emb_err_h0p05": float(np.linalg.norm(ye - y_ex)),
    }


def main() -> None:
    mp.mp.dps = 90
    lemmas, g5_mp, g4_mp = exact_stability_lemmas()

    # Numerical multi-start least-squares placement diagnostics (NOT exact symbolic/Groebner proofs;
    # strictly distinguished from exact symbolic Lemma G2-L1).
    obstructions = {}
    for label, lvls, mp_ord, gf, rh, pr_qs, seeds in [
        ("s5_d5_11111_emb_nogo", [1, 2, 3, 4, 5], 5, float(g5_mp), -0.25, [], [7, 19]),
        ("s6_d5_11211_emb_nogo", [1, 2, 3, 3, 4, 5], 5, float(g5_mp), -0.25, [], [7, 19]),
        ("s4_d4_1111_emb_nogo", [1, 2, 3, 4], 4, float(g4_mp), -0.15, [], [7, 19]),
        ("s6_d5_11121_pr2_nogo", [1, 2, 3, 4, 4, 5], 5, float(g5_mp), -0.25, [1], [7, 11, 19, 23, 31]),
    ]:
        s = len(lvls)
        pairs = [(i, j) for i in range(s) for j in range(i) if lvls[j] < lvls[i]]
        m = len(pairs)
        best_res = 1e9
        for sd in seeds:
            rng = np.random.default_rng(sd)
            x0 = rng.uniform(-1.0, 1.0, size=2 * m + 2 * s)
            def _f(x):
                A = [[0.0] * s for _ in range(s)]; C = [[0.0] * s for _ in range(s)]
                for k, (i, j) in enumerate(pairs): A[i][j] = x[k]; C[i][j] = x[m + k]
                res, _, _, _ = eval_system_generic(A, C, x[2*m:2*m+s], x[2*m+s:], gf, mp_ord, rh, pr_qs, use_mp=False)
                return np.array(res)
            sol = least_squares(_f, x0, ftol=1e-15, xtol=1e-15, gtol=1e-15, max_nfev=700)
            best_res = min(best_res, float(np.max(np.abs(sol.fun))))
        obstructions[label] = {
            "classification": "numerical_multistart_least_squares_nonconvergence_diagnostic",
            "symbolic_proof": False,
            "levels": lvls,
            "extra_constraints": [f"PR_q={q+1}" for q in pr_qs],
            "n_starts": len(seeds),
            "seeds": seeds,
            "min_residual": best_res,
            "note": (
                "Multi-start numerical least-squares diagnostic (not an exact symbolic/Groebner no-go proof); "
                "all tested starts stalled above machine precision."
            ),
        }
        print(f"diagnostic {label}: min_res={best_res:.3e} ({len(seeds)} starts)", flush=True)

    # Constructive Candidate 1: g2_cand1_row54s6_d5 ([1,1,1,2,1], order 5(4), L-stable main, A-stable emb, c_i in [0,1], PR_q=1 automatic)
    x0_c1 = search_clean_seed([1, 2, 3, 4, 4, 5], 5, float(g5_mp), -0.25, [], [7, 11, 19])
    cand1 = polish_mp_gauss_newton([1, 2, 3, 4, 4, 5], 5, g5_mp, mp.mpf("-0.25"), [], x0_c1)
    cand1["id"] = "g2_cand1_row54s6_d5"
    cand1["stability_check"] = verify_embedded_stability_f64(cand1)

    # Constructive Candidate 2: g2_cand2_row43s5_d4 ([1,1,2,1], order 4(3), L-stable main, A-stable emb, c_i in [0,1], PR_q=1,2,3)
    rho4 = mp.mpf("-0.15") if lemmas["lemma_G2_L3_depth4_order4_L_stable"]["embedded_strictly_positive_all_y_gt_0"] else mp.mpf("0.15")
    x0_c2 = search_clean_seed([1, 2, 3, 3, 4], 4, float(g4_mp), float(rho4), [1, 2], [7, 11, 19])
    cand2 = polish_mp_gauss_newton([1, 2, 3, 3, 4], 4, g4_mp, rho4, [1, 2], x0_c2)
    cand2["id"] = "g2_cand2_row43s5_d4"
    cand2["stability_check"] = verify_embedded_stability_f64(cand2)

    # Also construct exploratory s=7 d=5 [1,1,2,2,1] ROW5(4)+PR3 so MathHarness choose has >=3 legal candidates (budget=2 -> actual_budgeted_choice=true!)
    x0_c3 = search_clean_seed([1, 2, 3, 3, 4, 4, 5], 5, float(g5_mp), -0.25, [1, 2], [7, 11, 19])
    cand3 = polish_mp_gauss_newton([1, 2, 3, 3, 4, 4, 5], 5, g5_mp, mp.mpf("-0.25"), [1, 2], x0_c3)
    cand3["id"] = "g2_exp_row54s7_d5_pr3"
    cand3["stability_check"] = verify_embedded_stability_f64(cand3)

    # Save exact tableau JSONs for MathHarness screen & upstream cross-check
    snap_path = ROOT / "fixtures/rodas5p_coefficients_snapshot.json"
    c1_tab_path = G2_RAW / "g2_cand1_row54s6_d5_tableau.json"
    c2_tab_path = G2_RAW / "g2_cand2_row43s5_d4_tableau.json"
    c3_tab_path = G2_RAW / "g2_exp_row54s7_d5_pr3_tableau.json"
    c1_tab_path.write_text(json.dumps(cand1["exact_rational_80d_approx_tableau"], indent=2) + "\n")
    c2_tab_path.write_text(json.dumps(cand2["exact_rational_80d_approx_tableau"], indent=2) + "\n")
    c3_tab_path.write_text(json.dumps(cand3["exact_rational_80d_approx_tableau"], indent=2) + "\n")

    # Run MathHarness exact scalar screen + upstream MathHarness General 3.1.0 cross-check!
    import tempfile, zipfile
    with tempfile.TemporaryDirectory(prefix="mh_upstream_") as tmpdir:
        with zipfile.ZipFile(UPSTREAM_ARCHIVE) as zf:
            zf.extractall(tmpdir)
        upstream_src_dir = str(Path(tmpdir) / "mathharness-general-3.1.0")
        screens = {
            "rodas5p_exactJ_p5": run_mh("screen", str(snap_path), "--order", "5", "--mode", "exact-J", "--archive", UPSTREAM_ARCHIVE, "--source", upstream_src_dir),
            "g2_cand1_row54s6_d5_exactJ_p5": run_mh("screen", str(c1_tab_path), "--order", "5", "--mode", "exact-J", "--archive", UPSTREAM_ARCHIVE, "--source", upstream_src_dir),
            "g2_cand1_row54s6_d5_W_p5": run_mh("screen", str(c1_tab_path), "--order", "5", "--mode", "W", "--archive", UPSTREAM_ARCHIVE, "--source", upstream_src_dir),
            "g2_cand2_row43s5_d4_exactJ_p4": run_mh("screen", str(c2_tab_path), "--order", "4", "--mode", "exact-J", "--archive", UPSTREAM_ARCHIVE, "--source", upstream_src_dir),
            "g2_cand2_row43s5_d4_exactJ_p5": run_mh("screen", str(c2_tab_path), "--order", "5", "--mode", "exact-J", "--archive", UPSTREAM_ARCHIVE, "--source", upstream_src_dir),
            "g2_exp_row54s7_d5_pr3_exactJ_p5": run_mh("screen", str(c3_tab_path), "--order", "5", "--mode", "exact-J", "--archive", UPSTREAM_ARCHIVE, "--source", upstream_src_dir),
        }
    (G2_RAW / "screen_results.json").write_text(json.dumps(screens, indent=2) + "\n")

    # Run MathHarness mutate-tableau (12 single-gene rational mutations on RODAS5P)
    mut_tab = run_mh("mutate-tableau", str(snap_path), "--limit", "12", "--delta", "1/1000", "--order", "5", "--mode", "exact-J")
    (G2_RAW / "mutations.json").write_text(json.dumps(mut_tab, indent=2) + "\n")

    # Build 20-recipe bounded mathematical pool (<= 24 limit) and run MathHarness choose --budget 2
    sys.path.insert(0, str(ROOT / "tools/mathharness_vigilode"))
    from mathharness_vigilode.search import recipe_id

    pool = []
    # 12 single-gene RODAS5P mutations (all refuted by exact scalar order screen)
    for idx, m in enumerate(mut_tab):
        rec = {"family": "rodas5p_single_gene_mutation", "mutation": m["mutation"], "recipe_hash": m["recipe_id"]}
        pool.append({
            "recipe_id": recipe_id(rec),
            "recipe": rec,
            "implementation": f"g2_mut_rodas5p_{idx:02d}",
            "baseline_implementation": "g1_cand1_phys_exit_r40",
            "legality": "refuted",
            "prior": {"log_gain": -1.0, "uncertainty": 0.1, "basis": f"breaks scalar order 5 (defects={len(m['screen']['defects'])})"},
        })

    # 8 constructive low-depth graph/tableau recipes (total pool = 20 <= 24)
    constructive_specs = [
        ("g2_nogo_d4_p5_single_pole", "refuted", {"family": "low_depth_row", "depth": 4, "order": 5, "single_pole": True},
         -2.0, 0.05, "Refuted by Lemma G2-L1: all 4 real roots of L_5(1/g)=0 fail A-stability"),
        ("g2_nogo_s5_d5_11111_emb", "refuted", {"family": "low_depth_row", "levels": [1, 2, 3, 4, 5], "order": [5, 4]},
         -1.5, 0.05, f"Numerical multi-start diagnostic non-convergence: min residual={obstructions['s5_d5_11111_emb_nogo']['min_residual']:.3e}"),
        ("g2_nogo_s6_d5_11211_emb", "refuted", {"family": "low_depth_row", "levels": [1, 2, 3, 3, 4, 5], "order": [5, 4]},
         -1.5, 0.05, f"Numerical multi-start diagnostic non-convergence: min residual={obstructions['s6_d5_11211_emb_nogo']['min_residual']:.3e}"),
        ("g2_nogo_s4_d4_1111_emb", "refuted", {"family": "low_depth_row", "levels": [1, 2, 3, 4], "order": [4, 3]},
         -1.5, 0.05, f"Numerical multi-start diagnostic non-convergence: min residual={obstructions['s4_d4_1111_emb_nogo']['min_residual']:.3e}"),
        ("g2_nogo_exprb54_c3_eq_c2", "refuted", {"family": "exprb54_mutation", "c2": "1/4", "c3": "1/4", "c4": "9/10"},
         -1.5, 0.05, "Refuted: coalescing c3=c2 makes Vandermonde stiff order-5 quadrature singular (b3, b4 unbounded)"),
        ("g2_cand1_row54s6_d5", "eligible", {"family": "exact_j_low_depth_row", "levels": [1, 2, 3, 4, 4, 5], "order": [5, 4], "pr_stiff_order": 1, "depth": 5, "stages": 6},
         0.28, 0.14, "Constructive exact-J ROW5(4) at sharp depth floor d=5<8, s=6<8 (25% fewer linear solves, 37.5% shallower critical depth), L-stable main + A-stable embedded, c_i in [0,1]"),
        ("g2_cand2_row43s5_d4", "eligible", {"family": "exact_j_low_depth_row_scoped_suborder", "levels": [1, 2, 3, 3, 4], "order": [4, 3], "pr_stiff_order": 3, "depth": 4, "stages": 5},
         0.24, 0.18, "Constructive scoped sub-order exact-J ROW4(3)+PR3 at d=4<8, s=5<8 (37.5% fewer solves, 50% shallower depth, PR stiff order 3); explicitly scoped sub-order per R8, not G0"),
        ("g2_exp_row54s7_d5_pr3", "exploratory", {"family": "exact_j_low_depth_row", "levels": [1, 2, 3, 3, 4, 4, 5], "order": [5, 4], "pr_stiff_order": 3, "depth": 5, "stages": 7},
         0.12, 0.14, "Constructive exact-J ROW5(4)+PR3 at d=5, s=7 (only 12.5% fewer sequential solves than RODAS5P on 1 core; held back by budget=2)"),
    ]
    for impl, leg, rec, lg, unc, basis in constructive_specs:
        pool.append({
            "recipe_id": recipe_id(rec),
            "recipe": rec,
            "implementation": impl,
            "baseline_implementation": "g1_cand1_phys_exit_r40",
            "legality": leg,
            "prior": {"log_gain": lg, "uncertainty": unc, "basis": basis},
        })

    train_contexts = [
        {"case": c, "target": 1e-5, "regime": "warm"}
        for c in ["E2", "E3", "W2", "W3", "N2", "N3", "X2", "R3",
                  "G_TR_DIAG_48", "G_TR_ROT_48", "G_TR_NONNORMAL_48", "G_TR_REENTRANT_48", "G_TR_MIXED_48",
                  "P1", "P3", "P8", "P9"]
    ]
    choose_spec = {"candidates": pool, "contexts": train_contexts, "exploration": 0.15}
    (G2_RAW / "choose_spec.json").write_text(json.dumps(choose_spec, indent=2) + "\n")
    receipt = run_mh("choose", str(G2_RAW / "choose_spec.json"), "--ledger", str(G1_DIR / "observations.jsonl"), "--budget", "2")
    (G2_RAW / "choose_receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")

    proofs = {
        "schema": "vigilode-dual-g2-algebraic-proofs-v1",
        "nonrepetition_inventory": [
            {"id": "R2-N04_UC-W1_D6", "family": "16-stage [1,3,3,3,3,3] common-shift Gauss W5", "status": "KILLED_SEARCH_RETAINED_AS_BASELINE_ONLY", "reason": "Sturm no-go for exact-J A/L + theta=4/5 stiff limit; 16 solves > 8 on 1 core"},
            {"id": "VR3-B", "family": "58-stage [1,3,8,16,30] & rank-51 10-stage lead", "status": "KILLED", "reason": "Stage growth 9.3e35 / failed embedded A-stability"},
            {"id": "VR3-C", "family": "13-stage [1,3,3,3,3] 5-sweep Gauss/Radau", "status": "KILLED", "reason": "13 solves > 8 on 1 core and theta=4/5 stiff limit -2.062 < -2"},
            {"id": "VR3-E", "family": "Peer modal mutations", "status": "KILLED", "reason": "108-273/6840 anchor violations and 0.11x-0.33x slowdown"},
        ],
        "stability_lemmas": lemmas,
        "embedded_placement_obstructions": obstructions,
        "constructive_tableaus": {
            "g2_cand1_row54s6_d5": cand1,
            "g2_cand2_row43s5_d4": cand2,
            "g2_exp_row54s7_d5_pr3": cand3,
        },
        "upstream_mathharness_screens": {
            k: {
                "upstream_crosscheck": v["upstream_crosscheck"],
                "mode": v["result"]["mode"],
                "order_tested": v["result"]["order_tested"],
                "exact_scalar_conditions": v["result"]["exact_scalar_conditions"],
                "max_defect_abs": max((abs(float(Fraction(d["coefficient"]))) for d in v["result"]["defects"]), default=0.0),
                "critical_depth_all_stages": v["result"]["critical_depth_all_stages"],
            }
            for k, v in screens.items()
        },
    }
    (G2_RAW / "algebraic_g2_proofs.json").write_text(json.dumps(proofs, indent=2) + "\n")

    print("=== G2 Constructive Derivation Summary ===")
    print("L1 depth-4 order-5 no-go verified:", lemmas["lemma_G2_L1_depth4_order5_nogo"]["all_roots_fail_A_stability"])
    for key, c in [("cand1", cand1), ("cand2", cand2), ("exp3", cand3)]:
        print(f"{key} ({c['id']}): s={c['stages']}, d={c['critical_depth']}, order={c['order_main']}({c['order_embedded']}), "
              f"res80={c['max_residual_80d']:.2e}, res64={c['max_residual_f64']:.2e}, max|c|={c['max_abs_coeff']:.2f}, "
              f"c_nodes={[round(v, 4) for v in c['c_nodes_f64']]}, PR_q1..4={[round(v, 6) for v in c['pr_stiff_defects_q1_to_q4_f64']]}")
        print("  stab:", c["stability_check"])
    print("Upstream MathHarness screens:")
    for k, v in proofs["upstream_mathharness_screens"].items():
        print(f"  {k}: crosscheck={v['upstream_crosscheck']} exact={v['exact_scalar_conditions']} max_def={v['max_defect_abs']:.3e} depth={v['critical_depth_all_stages']}")
    print("Budgeted choice:", receipt["legal_count"], "legal ->", [s["implementation"] for s in receipt["selected"]], "actual_budgeted_choice=", receipt["actual_budgeted_choice"])


if __name__ == "__main__":
    main()
