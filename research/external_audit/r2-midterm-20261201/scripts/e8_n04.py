"""E8: independent exact re-derivation of the R2-N04 scalar stability function and its stale-step interval structure.
Exact rational arithmetic (Fraction / sympy Poly with rational coefficients). No verdict is attached to the interval decomposition."""
import json, sys
from fractions import Fraction as F
from math import comb, factorial
import sympy as sp
x, y, a, th = sp.symbols('x y a theta')
def p(k, A): return sum(sp.Integer(comb(6, j)) * (-A) ** j / sp.factorial(k - j) for j in range(k + 1))
def m(k, A): return sum(sp.Integer(comb(k, j)) * (-A) ** (k - j) / sp.factorial(j + 1) for j in range(k + 1))
out = {}
# --- 1. re-derive numerator from the sweep recurrence with the exact 3-node Gauss table (Q(sqrt15))
s = sp.sqrt(15)
A = sp.Matrix([[sp.Rational(5, 36), sp.Rational(2, 9) - s / 15, sp.Rational(5, 36) - s / 30],
               [sp.Rational(5, 36) + s / 24, sp.Rational(2, 9), sp.Rational(5, 36) - s / 24],
               [sp.Rational(5, 36) + s / 30, sp.Rational(2, 9) + s / 15, sp.Rational(5, 36)]])
w = sp.Matrix([[sp.Rational(5, 18), sp.Rational(4, 9), sp.Rational(5, 18)]]); one = sp.ones(3, 1); I3 = sp.eye(3)
mom = [sp.simplify((w * A ** k * one)[0]) for k in range(6)]
out['gauss_moments_w_Q^k_1'] = [str(v) for v in mom]; assert mom == [sp.Rational(1, factorial(k + 1)) for k in range(6)]
zz = sp.symbols('z')
mk = [sp.expand((w * (A - a * I3) ** k * one)[0]) for k in range(6)]
assert all(sp.simplify(mk[k] - m(k, a)) == 0 for k in range(6))
num = (1 - a * zz) ** 6 + sum(zz ** (k + 1) * (1 - a * zz) ** (5 - k) * mk[k] for k in range(6))
num = sp.expand(num); assert all(sp.simplify(num.coeff(zz, k) - p(k, a)) == 0 for k in range(7))
out['numerator_p_k_matches_recurrence'] = True
# --- 2. p6 roots, gcd with m5, the two zero-free claims of the theorem (exact Sturm counts via sympy on rational polynomials)
P6 = sp.Poly(p(6, a), a); M5 = sp.Poly(m(5, a), a)
out['gcd_p6_m5'] = str(sp.gcd(P6, M5))
out['p6_real_root_intervals'] = [str(iv) for iv, mult in P6.intervals(eps=sp.Rational(1, 1000))]
def Nfun(g, t): return p(6, t * g) + (-p(6, g) / m(5, g)) * m(5, t * g)
def Dfun(g, t): return (t * g) ** 6
# N - D multiplied by m5(g) is polynomial; N04 uses N = p6(4g/5) m5(g) - p6(g) m5(4g/5) and D = (4g/5)^6 m5(g)
g = sp.symbols('g')
Np = sp.expand(p(6, sp.Rational(4, 5) * g) * m(5, g) - p(6, g) * m(5, sp.Rational(4, 5) * g)); Dp = sp.expand((sp.Rational(4, 5) * g) ** 6 * m(5, g))
Lp, Up = sp.Poly(sp.cancel((Np - Dp) / g), g), sp.Poly(sp.cancel((Np + Dp) / g), g)
out['N_over_D_at_g_zero_division'] = {'(N-D)/g degree': Lp.degree(), '(N+D)/g degree': Up.degree()}
def count_roots(P, lo, hi): return int(P.count_roots(lo, hi))
lo, hi = sp.Rational(1, 10 ** 6), sp.Rational(67, 200)
out['L_U_roots_in_(1e-6,67/200]'] = [count_roots(Lp, lo, hi), count_roots(Up, lo, hi)]
out['L_U_at_1_3'] = [str(Lp.eval(sp.Rational(1, 3))), str(Up.eval(sp.Rational(1, 3)))]
# --- 2b. the rest of the proof: the low interval including its left end, and the high interval (added after the review noted they were not evaluated here)
out['L_U_roots_in_[0,67/200]'] = [int(Lp.count_roots(0, sp.Rational(67, 200))), int(Up.count_roots(0, sp.Rational(67, 200)))]
out['L_U_at_0'] = [str(Lp.eval(0)), str(Up.eval(0))]
def Delta_poly(u):
    """H_u(g) = g^10 * Delta_g(u/g), Delta_g(x) = (1 + g^2 x^2)^6 - P5(ix) P5(-ix), P5 = sum_{k<=5} p_k(g) z^k (exact-J main numerator with L condition)."""
    X = sp.symbols('X'); pc = [p(k, g) for k in range(6)]
    Re = pc[0] - pc[2] * X ** 2 + pc[4] * X ** 4; Im = X * (pc[1] - pc[3] * X ** 2 + pc[5] * X ** 4)
    D = (1 + g ** 2 * X ** 2) ** 6 - Re ** 2 - Im ** 2
    return sp.Poly(sp.expand(sp.cancel(g ** 10 * D.subs(X, u / g))), g)
H12, H1 = Delta_poly(sp.Rational(1, 2)), Delta_poly(sp.Integer(1))
out['high_interval'] = {'H_1/2 degree': H12.degree(), 'H_1/2 roots in [21/25,1]': int(H12.count_roots(sp.Rational(21, 25), 1)), 'H_1/2(1)': str(H12.eval(1)), 'H_1 degree': H1.degree(), 'H_1 roots in [1,9/2]': int(H1.count_roots(1, sp.Rational(9, 2))), 'H_1(1)': str(H1.eval(1)), 'H_1/2(21/25) sign': str(sp.sign(H12.eval(sp.Rational(21, 25)))), 'H_1(9/2) sign': str(sp.sign(H1.eval(sp.Rational(9, 2))))}
# --- 2c. scalar imaginary-axis condition away from theta = 1 (g = 8/25): the window [43/50,2] concerns the stiff limit only
def imag_axis_sup(gv, thv, n=40000):
    """max over y of |R_theta(iy)| on a logarithmic grid (floating point, descriptive)"""
    import numpy as np
    a_ = float(thv * gv); beta = float(-p(6, gv) / m(5, gv)); pk = [float(p(k, thv * gv)) for k in range(6 + 1)]; m5 = float(m(5, thv * gv)); ys = np.logspace(-4, 4, n); z = 1j * ys
    num = sum(pk[k] * z ** k for k in range(7)) + beta * m5 * z ** 6; return float(np.max(np.abs(num / (1 - a_ * z) ** 6)))
out['imag_axis_max_abs_R_g_8/25'] = {str(t): imag_axis_sup(sp.Rational(8, 25), t) for t in (sp.Rational(1), sp.Rational(5, 4), sp.Rational(3, 2), sp.Rational(2), sp.Rational(3))}
# --- 2d. the same condition in exact arithmetic: E_theta(Y) = (1 + a^2 Y)^6 - |N_theta(i sqrt Y)|^2, a = theta g; |R| <= 1 on the axis iff E >= 0 for all Y >= 0
Yv = sp.symbols('Y'); g825 = sp.Rational(8, 25)
def axis_E(tv):
    a_ = tv * g825; c_ = [sp.expand(p(k, a_)) for k in range(7)]; c6 = c_[6] + (-p(6, g825) / m(5, g825)) * m(5, a_)
    Re = c_[0] - c_[2] * Yv + c_[4] * Yv ** 2 - c6 * Yv ** 3; Im = c_[1] - c_[3] * Yv + c_[5] * Yv ** 2
    return sp.Poly(sp.expand((1 + a_ ** 2 * Yv) ** 6 - Re ** 2 - Yv * Im ** 2), Yv)
cf = axis_E(th).all_coeffs()[::-1]; y3 = sp.Poly(cf[3], th)
def axis_check(tv):
    pe = axis_E(tv); lo_ = pe.all_coeffs()[::-1]; k = next(i for i, v in enumerate(lo_) if v != 0)
    q = sp.Poly(sum(lo_[i] * Yv ** (i - k) for i in range(k, len(lo_))), Yv)
    return {"lowest power of Y": k, "sign of lowest coefficient": str(sp.sign(lo_[k])), "positive roots (Sturm)": int(q.count_roots(0, sp.oo)), "condition holds on the whole axis": bool(q.count_roots(0, sp.oo) == 0 and lo_[k] > 0 and q.LC() > 0)}
out['imag_axis_exact_g_8/25'] = {"coefficients Y^0..Y^2 vanish for every theta": bool(all(sp.simplify(v) == 0 for v in cf[:3])), "isolating intervals of the theta roots of the Y^3 coefficient (width <= 1e-5)": [[str(iv[0][0]), str(iv[0][1])] for iv in y3.intervals(eps=sp.Rational(1, 10 ** 5))],
  "theta_checks": {str(t): axis_check(t) for t in (sp.Rational(43, 50), sp.Integer(1), sp.Rational(5, 4), sp.Rational(7, 5), sp.Rational(147, 100), sp.Rational(148, 100), sp.Rational(3, 2), sp.Integer(2), sp.Integer(3))}}
# p6 <= 0 set: intervals between consecutive roots
out['p6_sign_samples'] = {str(v): str(sp.sign(P6.eval(v))) for v in (sp.Rational(1, 100), sp.Rational(1, 12), sp.Rational(1, 5), sp.Rational(33, 100), sp.Rational(5, 10), sp.Rational(84, 100), sp.Rational(1, 1))}
# --- 3. stale-step interval decomposition over theta in [1/3, 3] for a few g values (exact): F(theta) = N(theta)^2 - D(theta)^2 <= 0
def stab_exactJ(gv):
    """scalar exact-J A-stability on the imaginary axis: E(y) = (1+g^2 y)^6 - |P5(i sqrt y)|^2 >= 0, y >= 0; also L at infinity by construction."""
    c = [sp.Rational(p(k, gv)) for k in range(6)]
    Re = c[0] - c[2] * y + c[4] * y ** 2; Im2 = y * (c[1] - c[3] * y + c[5] * y ** 2) ** 2
    E = sp.Poly(sp.expand((1 + gv ** 2 * y) ** 6 - Re ** 2 - Im2), y)
    return E
res = {}
for gv in (sp.Rational(1, 4), sp.Rational(3, 10), sp.Rational(8, 25), sp.Rational(1, 3)):
    r = {}; E = stab_exactJ(gv); r['p6(g)'] = str(sp.Rational(p(6, gv)))
    r['p6(g)<=0 (necessary A condition)'] = bool(sp.Rational(p(6, gv)) <= 0)
    r['E_roots_in_(0,inf)'] = int(E.count_roots(0, sp.oo)) - (1 if E.eval(0) == 0 else 0)
    r['E_sign_at_1'] = str(sp.sign(E.eval(1))); r['E_leading_coeff_sign'] = str(sp.sign(E.LC()))
    r['exactJ_A_stable'] = bool(r['E_roots_in_(0,inf)'] == 0 and E.eval(1) > 0 and E.LC() > 0)
    Nt = sp.Poly(sp.expand(Nfun(gv, th)), th); Dt = sp.Poly(sp.expand(Dfun(gv, th)), th); Fp = sp.Poly(sp.expand((Nt ** 2 - Dt ** 2).as_expr()), th)
    r['roots_of_F_in_(1/3,3]'] = int(Fp.count_roots(sp.Rational(1, 3), 3))
    ivs = [iv for iv in Fp.intervals(eps=sp.Rational(1, 10 ** 8)) if iv[0][1] >= sp.Rational(1, 3) and iv[0][0] <= 3]
    pts = [sp.Rational(1, 3)] + [sum(iv[0]) / 2 for iv in ivs if sp.Rational(1, 3) < sum(iv[0]) / 2 < 3] + [sp.Integer(3)]
    ok = []
    for lo_, hi_ in zip(pts[:-1], pts[1:]):
        mid = (lo_ + hi_) / 2
        if Fp.eval(mid) <= 0: ok.append([float(lo_), float(hi_)])
    # merge contiguous
    merged = []
    for iv in ok:
        if merged and abs(merged[-1][1] - iv[0]) < 1e-7: merged[-1][1] = iv[1]
        else: merged.append(list(iv))
    r['theta_intervals_with_|R(-inf)|<=1 (approx endpoints, width<=2e-8)'] = [[round(u, 7), round(v, 7)] for u, v in merged]
    r['R(-inf) at theta=4/5'] = float(sp.Rational(Nfun(gv, sp.Rational(4, 5)) / Dfun(gv, sp.Rational(4, 5))))
    res[str(gv)] = r
out['stale_step_decomposition'] = res
json.dump(out, open(sys.argv[1], 'w'), indent=1)
for k, v in res.items(): print(k, v['p6(g)<=0 (necessary A condition)'], 'A-stable(exactJ):', v['exactJ_A_stable'], 'theta ok:', v['theta_intervals_with_|R(-inf)|<=1 (approx endpoints, width<=2e-8)'], 'R(4/5)=%.4f' % v['R(-inf) at theta=4/5'])
print('gcd(p6,m5)=', out['gcd_p6_m5'], 'L,U roots in low interval:', out['L_U_roots_in_(1e-6,67/200]'], out['L_U_at_1_3'])
