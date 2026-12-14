"""AS-G3 Exact Rational Stability Function, Hurwitz/Pole Check, Stiff Limit, and
Algebraic A-Stability Certificate (`|Q(iy)|^2 - |P(iy)|^2 >= 0` for all real y).

Never claims A-stability or L-stability from a finite grid scan alone!
"""

from __future__ import annotations

from fractions import Fraction as Q
from typing import Any

from .canonicalize import canonical_rational_str


def _q(x: Any) -> Q:
    return x if isinstance(x, Q) else Q(str(x).strip())


def _poly_trim(p: list[Q]) -> list[Q]:
    out = list(p)
    while len(out) > 1 and out[-1] == 0:
        out.pop()
    return out


def _poly_add(a: list[Q], b: list[Q]) -> list[Q]:
    n = max(len(a), len(b))
    return _poly_trim([(a[i] if i < len(a) else Q(0)) + (b[i] if i < len(b) else Q(0)) for i in range(n)])


def _poly_mul(a: list[Q], b: list[Q]) -> list[Q]:
    out = [Q(0)] * (len(a) + len(b) - 1)
    for i, x in enumerate(a):
        if x == 0:
            continue
        for j, y in enumerate(b):
            if y != 0:
                out[i + j] += x * y
    return _poly_trim(out)


def _poly_pow(p: list[Q], k: int) -> list[Q]:
    res = [Q(1)]
    for _ in range(k):
        res = _poly_mul(res, p)
    return res


def _poly_deriv(p: list[Q]) -> list[Q]:
    if len(p) <= 1:
        return [Q(0)]
    return _poly_trim([p[i] * i for i in range(1, len(p))])


def _poly_rem(a: list[Q], b: list[Q]) -> list[Q]:
    a = _poly_trim(a)
    b = _poly_trim(b)
    if len(b) == 1 and b[0] == 0:
        raise ZeroDivisionError("polynomial division by zero")
    while len(a) >= len(b) and not (len(a) == 1 and a[0] == 0):
        coef = a[-1] / b[-1]
        shift = len(a) - len(b)
        for i, bv in enumerate(b):
            a[shift + i] -= coef * bv
        a = _poly_trim(a)
    return a


def _sturm_positive_roots_count(p: list[Q]) -> int:
    """Count the exact number of distinct real roots in (0, +infinity) of a rational
    polynomial p(u) using exact rational Sturm sequences (after factoring out u=0
    and making p square-free)."""
    p = _poly_trim(p)
    # Factor out powers of u (roots at u = 0)
    k0 = 0
    while k0 < len(p) and p[k0] == 0:
        k0 += 1
    if k0 >= len(p):
        return 0
    p = p[k0:]
    if len(p) <= 1:
        return 0
    # Compute square-free part: g = gcd(p, p')
    a, b = list(p), _poly_deriv(p)
    while not (len(b) == 1 and b[0] == 0):
        a, b = b, _poly_rem(a, b)
    # Divide p by g if deg(g) > 0
    if len(a) > 1:
        # Exact polynomial division
        q_poly = [Q(0)] * (len(p) - len(a) + 1)
        rem = list(p)
        while len(rem) >= len(a) and not (len(rem) == 1 and rem[0] == 0):
            c = rem[-1] / a[-1]
            sh = len(rem) - len(a)
            q_poly[sh] = c
            for i, av in enumerate(a):
                rem[sh + i] -= c * av
            rem = _poly_trim(rem)
        p = _poly_trim(q_poly)

    seq = [p, _poly_deriv(p)]
    while len(seq[-1]) > 1:
        r = _poly_rem(seq[-2], seq[-1])
        if len(r) == 1 and r[0] == 0:
            break
        seq.append([-x for x in r])

    def sign_changes(vals: list[Q]) -> int:
        nz = [1 if v > 0 else -1 for v in vals if v != 0]
        return sum(1 for i in range(len(nz) - 1) if nz[i] * nz[i + 1] < 0)

    # At u = 0+: sign of polynomial is its lowest nonzero coefficient
    s0 = [next((c for c in poly if c != 0), Q(0)) for poly in seq]
    # At u = +inf: sign of polynomial is its leading coefficient
    sinf = [poly[-1] for poly in seq]
    return sign_changes(s0) - sign_changes(sinf)


def certify_rational_stability(exact_coeffs: dict[str, Any]) -> dict[str, Any]:
    """Compute exact rational `R(z) = P(z) / Q(z)` and algebraically certify:
    1. All poles strictly in right half-plane (`gamma > 0` => pole at `z = 1/gamma > 0`),
    2. Exact stiff limit `R(infinity)`,
    3. Exact A-stability via nonnegativity of `E(u) = |Q(i sqrt(u))|^2 - |P(i sqrt(u))|^2`
       for all `u >= 0` using exact rational Sturm root counting on `(0, +infinity)`.
    """
    gamma = _q(exact_coeffs["gamma"])
    a_imp = [[_q(v) for v in row] for row in exact_coeffs["a_imp"]]
    g_mat = [[_q(v) for v in row] for row in exact_coeffs["gamma_mat"]]
    b = [_q(v) for v in exact_coeffs["b"]]
    s = len(b)

    if gamma == 0:
        # Pure explicit method: polynomial R(z), unbounded as |z| -> inf (NOT A-stable!)
        a_exp = [[_q(v) for v in row] for row in exact_coeffs["a_exp"]]
        K = []
        for i in range(s):
            yi = [Q(1)]
            for j in range(i):
                if a_exp[i][j] != 0:
                    yi = _poly_add(yi, [a_exp[i][j] * x for x in K[j]])
            K.append(_poly_mul([Q(0), Q(1)], yi))
        P = [Q(1)]
        for i in range(s):
            if b[i] != 0:
                P = _poly_add(P, [b[i] * x for x in K[i]])
        return {
            "kind": "explicit_polynomial_stability",
            "status": "PROVED_EXACT_CERTIFICATE",
            "a_stable_proved": False,
            "l_stable_proved": False,
            "r_infinity": "unbounded",
            "numerator_P": [canonical_rational_str(x) for x in P],
            "denominator_Q": ["1"],
            "note": "Explicit RK methods have polynomial R(z) and bounded stability region (not A-stable).",
        }

    # Exact-J implicit stability function: (1 - gamma z) K_i = z + z sum_{j<i} (a_imp + g_mat)_ij K_j
    beta = [[a_imp[i][j] + g_mat[i][j] for j in range(s)] for i in range(s)]
    denom1 = [Q(1), -gamma]
    N: list[list[Q]] = []
    for i in range(s):
        ni = _poly_mul([Q(0), Q(1)], _poly_pow(denom1, i))
        for j in range(i):
            if beta[i][j] != 0:
                term = _poly_mul([Q(0), beta[i][j]], _poly_mul(N[j], _poly_pow(denom1, i - 1 - j)))
                ni = _poly_add(ni, term)
        N.append(ni)

    P = _poly_pow(denom1, s)
    for i in range(s):
        if b[i] != 0:
            P = _poly_add(P, _poly_mul([b[i]], _poly_mul(N[i], _poly_pow(denom1, s - 1 - i))))
    Qpoly = _poly_pow(denom1, s)

    deg_q = len(Qpoly) - 1
    p_lead = P[deg_q] if len(P) > deg_q else Q(0)
    r_inf = p_lead / Qpoly[deg_q]

    def modsq_iy(p: list[Q]) -> list[Q]:
        pe = [((-1) ** k) * p[2 * k] for k in range((len(p) + 1) // 2)]
        po = [((-1) ** k) * p[2 * k + 1] for k in range(len(p) // 2)]
        e2 = _poly_mul(pe, pe) if pe else [Q(0)]
        o2 = _poly_mul([Q(0), Q(1)], _poly_mul(po, po)) if po else [Q(0)]
        return _poly_add(e2, o2)

    E_u = _poly_add(modsq_iy(Qpoly), [-x for x in modsq_iy(P)])
    poles_in_rhp = gamma > 0
    # E(u) >= 0 for all u >= 0 iff:
    # (a) E_u is identically 0 OR leading coeff > 0,
    # (b) lowest nonzero coeff > 0, and
    # (c) exact Sturm sequence finds 0 sign-changing roots in (0, +inf) (or all coeffs >= 0!).
    all_nonneg = all(c >= 0 for c in E_u)
    pos_roots = _sturm_positive_roots_count(E_u)
    lead_pos = E_u[-1] >= 0
    low_pos = next((c for c in E_u if c != 0), Q(0)) >= 0
    # Even-multiplicity roots don't change sign, so if all_nonneg or (lead_pos and low_pos and pos_roots == 0):
    e_nonneg_proved = bool(all_nonneg or (lead_pos and low_pos and pos_roots == 0))
    a_stable = bool(poles_in_rhp and e_nonneg_proved)
    l_stable = bool(a_stable and r_inf == 0)

    return {
        "kind": "exact_rational_routh_sturm_stability",
        "status": "PROVED_EXACT_CERTIFICATE" if a_stable else "COUNTEREXAMPLE_FOUND",
        "poles_strictly_rhp": poles_in_rhp,
        "pole_location": canonical_rational_str(Q(1) / gamma),
        "r_infinity": canonical_rational_str(r_inf),
        "numerator_P": [canonical_rational_str(x) for x in P],
        "denominator_Q": [canonical_rational_str(x) for x in Qpoly],
        "E_poly_y_squared": [canonical_rational_str(x) for x in E_u],
        "E_all_coeffs_nonneg": all_nonneg,
        "E_sturm_distinct_positive_roots": pos_roots,
        "a_stable_proved": a_stable,
        "l_stable_proved": l_stable,
    }
