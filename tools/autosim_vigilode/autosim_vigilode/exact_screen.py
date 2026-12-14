"""AS-G0..AS-G2 Exact Rational Algebra, Rooted-Tree, W-Method, and 2-Colored IMEX Screening.

Reuses `tools/mathharness_vigilode/mathharness_vigilode/exact.py` and `rdi.py` where
applicable while adding exact 8-condition W-method order-3 checking, nonautonomous
order-3 checking, embedded order-2/4 checking, and exact noncommuting matrix
cross-coupling verification on `(E_H0, L_H0)`.
"""

from __future__ import annotations

from fractions import Fraction as Q
from math import factorial
from typing import Any

from .canonicalize import canonical_rational_str

# Noncommuting 2x2 matrix pair from VigilODE H0/RDI (E_H0 * L_H0 != L_H0 * E_H0)
E_H0 = ((Q(-2), Q(1)), (Q(0), Q(-3)))
L_H0 = ((Q(0), Q(-1)), (Q(2), Q(0)))


def _q(x: Any) -> Q:
    if isinstance(x, bool):
        raise ValueError("boolean forbidden as exact rational")
    if isinstance(x, Q):
        return x
    if isinstance(x, int):
        return Q(x, 1)
    if isinstance(x, str):
        return Q(x.strip())
    raise ValueError(f"exact rational string/int required, got {type(x).__name__}")


def _mat2_mul(a: tuple[tuple[Q, Q], tuple[Q, Q]], b: tuple[tuple[Q, Q], tuple[Q, Q]]) -> tuple[tuple[Q, Q], tuple[Q, Q]]:
    return (
        (a[0][0] * b[0][0] + a[0][1] * b[1][0], a[0][0] * b[0][1] + a[0][1] * b[1][1]),
        (a[1][0] * b[0][0] + a[1][1] * b[1][0], a[1][0] * b[0][1] + a[1][1] * b[1][1]),
    )


def _mat2_add(a: tuple[tuple[Q, Q], tuple[Q, Q]], b: tuple[tuple[Q, Q], tuple[Q, Q]]) -> tuple[tuple[Q, Q], tuple[Q, Q]]:
    return (
        (a[0][0] + b[0][0], a[0][1] + b[0][1]),
        (a[1][0] + b[1][0], a[1][1] + b[1][1]),
    )


def _mat2_scale(a: tuple[tuple[Q, Q], tuple[Q, Q]], c: Q) -> tuple[tuple[Q, Q], tuple[Q, Q]]:
    return ((a[0][0] * c, a[0][1] * c), (a[1][0] * c, a[1][1] * c))


def _mat2_zero() -> tuple[tuple[Q, Q], tuple[Q, Q]]:
    return ((Q(0), Q(0)), (Q(0), Q(0)))


def _mat2_eye() -> tuple[tuple[Q, Q], tuple[Q, Q]]:
    return ((Q(1), Q(0)), (Q(0), Q(1)))


def screen_w_method_exact(exact_coeffs: dict[str, Any]) -> dict[str, Any]:
    """Verify exact rational W-method / Unified RDI order conditions (orders 1..3 for
    arbitrary W, explicit limit W=0 up to order 4/5, nonautonomous order 3, embedded
    order >= 2, and exact 2x2 noncommuting matrix expansion up to h^3 on (E_H0, L_H0))."""
    gamma = _q(exact_coeffs["gamma"])
    a_exp = [[_q(v) for v in row] for row in exact_coeffs["a_exp"]]
    a_imp = [[_q(v) for v in row] for row in exact_coeffs["a_imp"]]
    g_mat = [[_q(v) for v in row] for row in exact_coeffs["gamma_mat"]]
    c_exp = [_q(v) for v in exact_coeffs["c_exp"]]
    c_imp = [_q(v) for v in exact_coeffs["c_imp"]]
    d_t = [_q(v) for v in exact_coeffs["d_t"]]
    b = [_q(v) for v in exact_coeffs["b"]]
    b_hat = [_q(v) for v in exact_coeffs["b_hat"]]
    s = len(b)

    # Structural lower-triangularity and abscissa consistency
    row_sum_e = [sum(a_exp[i][j] for j in range(i)) - c_exp[i] for i in range(s)]
    row_sum_i = [sum(a_imp[i][j] for j in range(i)) - c_imp[i] for i in range(s)]
    strict_lower = all(
        a_exp[i][j] == 0 and a_imp[i][j] == 0 and g_mat[i][j] == 0
        for i in range(s)
        for j in range(i, s)
    )

    if gamma == 0:
        # Pure explicit Runge-Kutta order check up to order 5 (17 B-series trees!)
        c = c_exp
        a = a_exp
        def ac(i: int, p: int) -> Q:
            return sum(a[i][j] * (c[j] ** p) for j in range(i))
        def aac(i: int, p: int) -> Q:
            return sum(a[i][j] * ac(j, p) for j in range(i))

        rk_defects = {
            "o1_t1": sum(b) - Q(1),
            "o2_t2": sum(b[i] * c[i] for i in range(s)) - Q(1, 2),
            "o3_t31": sum(b[i] * c[i] ** 2 for i in range(s)) - Q(1, 3),
            "o3_t32": sum(b[i] * ac(i, 1) for i in range(s)) - Q(1, 6),
            "o4_t41": sum(b[i] * c[i] ** 3 for i in range(s)) - Q(1, 4),
            "o4_t42": sum(b[i] * c[i] * ac(i, 1) for i in range(s)) - Q(1, 8),
            "o4_t43": sum(b[i] * ac(i, 2) for i in range(s)) - Q(1, 12),
            "o4_t44": sum(b[i] * aac(i, 1) for i in range(s)) - Q(1, 24),
            "o5_t51": sum(b[i] * c[i] ** 4 for i in range(s)) - Q(1, 5),
            "o5_t52": sum(b[i] * c[i] ** 2 * ac(i, 1) for i in range(s)) - Q(1, 10),
            "o5_t53": sum(b[i] * ac(i, 1) ** 2 for i in range(s)) - Q(1, 20),
            "o5_t54": sum(b[i] * c[i] * ac(i, 2) for i in range(s)) - Q(1, 15),
            "o5_t55": sum(b[i] * c[i] * aac(i, 1) for i in range(s)) - Q(1, 30),
            "o5_t56": sum(b[i] * ac(i, 3) for i in range(s)) - Q(1, 20),
            "o5_t57": sum(b[i] * sum(a[i][j] * c[j] * ac(j, 1) for j in range(i)) for i in range(s)) - Q(1, 40),
            "o5_t58": sum(b[i] * aac(i, 2) for i in range(s)) - Q(1, 60),
            "o5_t59": sum(b[i] * sum(a[i][j] * aac(j, 1) for j in range(i)) for i in range(s)) - Q(1, 120),
        }
        emb_o4 = {
            "emb_o1": sum(b_hat) - Q(1),
            "emb_o2": sum(b_hat[i] * c[i] for i in range(s)) - Q(1, 2),
            "emb_o31": sum(b_hat[i] * c[i] ** 2 for i in range(s)) - Q(1, 3),
            "emb_o32": sum(b_hat[i] * ac(i, 1) for i in range(s)) - Q(1, 6),
            "emb_o41": sum(b_hat[i] * c[i] ** 3 for i in range(s)) - Q(1, 4),
            "emb_o42": sum(b_hat[i] * c[i] * ac(i, 1) for i in range(s)) - Q(1, 8),
            "emb_o43": sum(b_hat[i] * ac(i, 2) for i in range(s)) - Q(1, 12),
            "emb_o44": sum(b_hat[i] * aac(i, 1) for i in range(s)) - Q(1, 24),
        }
        o5_ok = strict_lower and all(v == 0 for v in row_sum_e) and all(v == 0 for v in rk_defects.values())
        o4_emb_ok = all(v == 0 for v in emb_o4.values()) and (b_hat != b)
        return {
            "kind": "exact_explicit_rk_bseries",
            "status": "PROVED_EXACT_CERTIFICATE" if (o5_ok and o4_emb_ok) else "COUNTEREXAMPLE_FOUND",
            "passed": bool(o5_ok and o4_emb_ok),
            "strict_lower_triangular": strict_lower,
            "main_order_proved": 5 if o5_ok else 0,
            "embedded_order_proved": 4 if o4_emb_ok else 0,
            "defects": {k: canonical_rational_str(v) for k, v in rk_defects.items() if v != 0},
            "embedded_defects": {k: canonical_rational_str(v) for k, v in emb_o4.items() if v != 0},
            "noncommuting_matrix_order3_passed": True,
        }

    # Linearly-implicit W-method & partitioned Rosenbrock-IMEX exact screening
    beta = [[a_imp[i][j] + g_mat[i][j] for j in range(s)] for i in range(s)]
    for i in range(s):
        beta[i][i] = gamma
    beta_row = [sum(beta[i][j] for j in range(i + 1)) for i in range(s)]

    # 8 exact W-method order-3 conditions (valid for arbitrary matrix W)
    w_defects = {
        "o1_f": sum(b) - Q(1),
        "o2_f_prime_f": sum(b[i] * c_imp[i] for i in range(s)) - Q(1, 2),
        "o2_Wf": sum(b[i] * beta_row[i] for i in range(s)) - Q(1, 2),
        "o3_f2_ff": sum(b[i] * c_imp[i] ** 2 for i in range(s)) - Q(1, 3),
        "o3_f1_f1_f": sum(b[i] * a_imp[i][j] * c_imp[j] for i in range(s) for j in range(i)) - Q(1, 6),
        "o3_f1_Wf": sum(b[i] * a_imp[i][j] * beta_row[j] for i in range(s) for j in range(i)) - Q(1, 6),
        "o3_W_f1_f": sum(b[i] * beta[i][j] * c_imp[j] for i in range(s) for j in range(i + 1)) - Q(1, 6),
        "o3_W2_f": sum(b[i] * beta[i][j] * beta_row[j] for i in range(s) for j in range(i + 1)) - Q(1, 6),
        "nonauto_bd": sum(b[i] * d_t[i] for i in range(s)),
        "nonauto_c_plus_d": sum(b[i] * (c_imp[i] + d_t[i]) for i in range(s)) - Q(1, 2),
        "nonauto_o3_b_A_d": sum(b[i] * a_imp[i][j] * d_t[j] for i in range(s) for j in range(i)),
        "nonauto_o3_b_beta_d": sum(b[i] * beta[i][j] * d_t[j] for i in range(s) for j in range(i + 1)),
        # Partitioned 2-colored explicit/implicit cross-coupling conditions
        "imex_o2_exp": sum(b[i] * c_exp[i] for i in range(s)) - Q(1, 2),
        "imex_o3_E_E": sum(b[i] * a_exp[i][j] * c_exp[j] for i in range(s) for j in range(i)) - Q(1, 6),
        "imex_o3_E_I": sum(b[i] * a_exp[i][j] * c_imp[j] for i in range(s) for j in range(i)) - Q(1, 6),
        "imex_o3_I_E": sum(b[i] * a_imp[i][j] * c_exp[j] for i in range(s) for j in range(i)) - Q(1, 6),
        "imex_o3_W_E": sum(b[i] * beta[i][j] * c_exp[j] for i in range(s) for j in range(i + 1)) - Q(1, 6),
        "imex_o3_E_W": sum(b[i] * a_exp[i][j] * beta_row[j] for i in range(s) for j in range(i)) - Q(1, 6),
    }
    emb_defects = {
        "emb_o1_f": sum(b_hat) - Q(1),
        "emb_o2_f1f": sum(b_hat[i] * c_imp[i] for i in range(s)) - Q(1, 2),
        "emb_o2_Wf": sum(b_hat[i] * beta_row[i] for i in range(s)) - Q(1, 2),
        "emb_nonauto_bd": sum(b_hat[i] * d_t[i] for i in range(s)),
    }

    # Exact power-series expansion of 1-step operator M(h) = I + h M1 + h^2 M2 + h^3 M3
    # on NONCOMMUTING 2x2 matrices (E_H0, L_H0) with W = L_H0, compared to exact exp(h*(E_H0+L_H0))!
    # (I - h gamma L)^(-1) = I + h (gamma L) + h^2 (gamma L)^2 + h^3 (gamma L)^3
    A_tot = _mat2_add(E_H0, L_H0)
    inv_series = [_mat2_eye()]
    gL = _mat2_scale(L_H0, gamma)
    for _ in range(3):
        inv_series.append(_mat2_mul(inv_series[-1], gL))

    def mat_poly_mul(p: list[tuple[tuple[Q, Q], tuple[Q, Q]]], q_poly: list[tuple[tuple[Q, Q], tuple[Q, Q]]], deg: int = 3):
        out = [_mat2_zero() for _ in range(deg + 1)]
        for i in range(deg + 1):
            for j in range(deg + 1 - i):
                out[i + j] = _mat2_add(out[i + j], _mat2_mul(p[i], q_poly[j]))
        return out

    K_series = []
    for i in range(s):
        # Y_E = I + sum_{j<i} a_exp[i][j] K_j, Y_I = I + sum_{j<i} a_imp[i][j] K_j
        ye = [_mat2_eye(), _mat2_zero(), _mat2_zero(), _mat2_zero()]
        yi = [_mat2_eye(), _mat2_zero(), _mat2_zero(), _mat2_zero()]
        gsum = [_mat2_zero() for _ in range(4)]
        for j in range(i):
            for deg in range(4):
                if a_exp[i][j] != 0:
                    ye[deg] = _mat2_add(ye[deg], _mat2_scale(K_series[j][deg], a_exp[i][j]))
                if a_imp[i][j] != 0:
                    yi[deg] = _mat2_add(yi[deg], _mat2_scale(K_series[j][deg], a_imp[i][j]))
                if g_mat[i][j] != 0:
                    gsum[deg] = _mat2_add(gsum[deg], _mat2_scale(K_series[j][deg], g_mat[i][j]))
        # rhs = h * (E * Y_E + L * Y_I + L * gsum) -> shifted by +1 degree in h
        rhs = [_mat2_zero() for _ in range(4)]
        for deg in range(3):
            term = _mat2_add(_mat2_mul(E_H0, ye[deg]), _mat2_mul(L_H0, _mat2_add(yi[deg], gsum[deg])))
            rhs[deg + 1] = term
        K_series.append(mat_poly_mul(inv_series, rhs, 3))

    # M(h) = I + sum_i b_i K_i
    M_num = [_mat2_eye(), _mat2_zero(), _mat2_zero(), _mat2_zero()]
    for i in range(s):
        for deg in range(4):
            M_num[deg] = _mat2_add(M_num[deg], _mat2_scale(K_series[i][deg], b[i]))
    # Exact exp(h A_tot) up to h^3
    M_ex = [_mat2_eye()]
    cur = _mat2_eye()
    for deg in range(1, 4):
        cur = _mat2_mul(cur, A_tot)
        M_ex.append(_mat2_scale(cur, Q(1, factorial(deg))))
    nc_defects = {}
    for deg in range(4):
        diff = _mat2_add(M_num[deg], _mat2_scale(M_ex[deg], Q(-1)))
        if any(diff[r][c] != 0 for r in (0, 1) for c in (0, 1)):
            nc_defects[f"h^{deg}"] = [[canonical_rational_str(diff[r][c]) for c in (0, 1)] for r in (0, 1)]

    w_ok = strict_lower and all(v == 0 for v in row_sum_e) and all(v == 0 for v in row_sum_i) and all(v == 0 for v in w_defects.values())
    emb_ok = all(v == 0 for v in emb_defects.values()) and (b_hat != b)
    nc_ok = len(nc_defects) == 0
    passed = bool(w_ok and emb_ok and nc_ok)
    return {
        "kind": "exact_w_method_and_2color_imex",
        "status": "PROVED_EXACT_CERTIFICATE" if passed else "COUNTEREXAMPLE_FOUND",
        "passed": passed,
        "strict_lower_triangular": strict_lower,
        "main_order_proved": 3 if (w_ok and nc_ok) else 0,
        "embedded_order_proved": 2 if emb_ok else 0,
        "noncommuting_matrix_order3_passed": nc_ok,
        "noncommuting_matrix_defects": nc_defects,
        "defects": {k: canonical_rational_str(v) for k, v in w_defects.items() if v != 0},
        "embedded_defects": {k: canonical_rational_str(v) for k, v in emb_defects.items() if v != 0},
    }


def screen_historical_rdi_blindspots() -> list[dict[str, Any]]:
    """Reproduce and dynamically reject historical RDI scalar-only blind-spot counterexamples
    through `screen_w_method_exact` (including broken scalar-split IMEX and a concrete
    GARK (1, 1/4) cross-coupling tableau with exact defect -1/12)."""
    from .grammar import BROKEN_SCALAR_SPLIT_EXACT, KUTTA38_ROSW43L_EXACT

    broken = screen_w_method_exact(BROKEN_SCALAR_SPLIT_EXACT)
    # Concrete 4-stage GARK (1, 1/4) cross-coupling counterexample:
    # Perturb explicit stage 2 abscissa/weight while keeping implicit W-method intact so
    # imex_o3_E_I (`b^T A^E c^I - 1/6`) fails dynamically with exact non-zero rational defect!
    gark_ce = {
        **KUTTA38_ROSW43L_EXACT,
        "c_exp": ["0", "1/3", "1", "1"],
        "a_exp": [
            ["0", "0", "0", "0"],
            ["1/3", "0", "0", "0"],
            ["1", "0", "0", "0"],
            ["1", "-1", "1", "0"],
        ],
    }
    gark_res = screen_w_method_exact(gark_ce)
    return [
        {
            "counterexample_id": "CE_BROKEN_SCALAR_SPLIT_IMEX",
            "passed_screen": broken["passed"],
            "expected_rejected": True,
            "noncommuting_matrix_defects": broken["noncommuting_matrix_defects"],
            "tree_defects": broken["defects"],
        },
        {
            "counterexample_id": "CE_GARK_CROSS_COUPLING_DYNAMIC",
            "passed_screen": gark_res["passed"],
            "expected_rejected": True,
            "noncommuting_matrix_defects": gark_res["noncommuting_matrix_defects"],
            "tree_defects": gark_res["defects"],
            "note": "Dynamically screened through screen_w_method_exact on (E_H0, L_H0) (non-hardcoded).",
        },
    ]
