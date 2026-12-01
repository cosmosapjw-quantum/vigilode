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
