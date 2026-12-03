"""Necessary autonomous scalar checks for raw U form; exact rational inputs only.

Does not certify nonlinear/color-tree order, nonautonomous terms, A/L stability,
matrix amplification or implementation. The independent w variable represents
h times an approximate scalar linearization. For exact-J use w=z.
"""
from fractions import Fraction as Q
import math
from math import factorial

def rational(x):
    if isinstance(x, (float, bool)) or not isinstance(x, (str, int, Q)):
        raise ValueError("exact rational string/integer required")
    return Q(x)

def tableau(t):
    a=[[rational(v) for v in row] for row in t["A"]]
    c=[[rational(v) for v in row] for row in t["C"]]
    b=[rational(v) for v in t["b_code"]]
    gamma=rational(t["gamma"]); n=len(b)
    if not (0<n<=16 and gamma>0 and len(a)==len(c)==n):
        raise ValueError("invalid stage shape or gamma")
    for rows in (a,c):
        if any(len(row)!=n or any(row[j]!=0 for j in range(i,n)) for i,row in enumerate(rows)):
            raise ValueError("strict lower triangular raw-U rows required")
    return a,c,b,gamma

def _add(a,b):
    v=dict(a)
    for k,x in b.items():v[k]=v.get(k,Q(0))+x
    return {k:x for k,x in v.items() if x}

def _scale(a,c):return {k:x*c for k,x in a.items() if x*c}

def _mul(a,b,p):
    out={}
    for (i,j),x in a.items():
        for (k,l),y in b.items():
            if i+j+k+l<=p:out[i+k,j+l]=out.get((i+k,j+l),Q(0))+x*y
    return {k:x for k,x in out.items() if x}

def screen(t,p=5,mode="W"):
    if not 1<=p<=8 or mode not in ("W","exact-J"):
        raise ValueError("unsupported exact scalar screen")
    a,c,b,g=tableau(t); n=len(b)
    inv={(0,k) if mode=="W" else (k,0):g**k for k in range(p+1)}
    z={(1,0):Q(1)};one={(0,0):Q(1)};U=[];depth=[]
    for i in range(n):
        y=dict(one);mix={}
        ds=[]
        for j in range(i):
            y=_add(y,_scale(U[j],a[i][j]))
            mix=_add(mix,_scale(U[j],c[i][j]))
            if a[i][j] or c[i][j]:ds.append(depth[j])
        U.append(_mul(_scale(_add(_mul(z,y,p),mix),g),inv,p))
        depth.append(1+max(ds,default=0))
    R=dict(one)
    for w,v in zip(b,U):R=_add(R,_scale(v,w))
    err=_add(R,{(i,0):-Q(1,factorial(i)) for i in range(p+1)})
    return {"kind":"necessary_scalar_order_only","mode":mode,"order_tested":p,
            "exact_scalar_conditions":not err,
            "defects":[{"z":i,"w":j,"coefficient":str(v)} for (i,j),v in sorted(err.items())],
            "stage_levels":depth,"critical_depth_all_stages":max(depth),
            "main_depth":max((d for d,w in zip(depth,b) if w),default=0),
            "nonlinear_order_proven":False,"stability_proven":False,
            "note":"Decimal strings are exact represented decimals, not proof of underlying rounded published coefficients."}

def upstream_scalar_check(t,p=5,mode="W"):
    """Independent polynomial arithmetic from authenticated upstream, loaded by caller."""
    from mathharness_general.poly_exact import Polynomial as P
    a,c,b,g=tableau(t);z=P.var("z");w=P.var("w") if mode=="W" else z
    one=P.const(1);zero=P.const(0)
    def trunc(x):return P({m:v for m,v in x.terms.items() if sum(k for _,k in m)<=p})
    inv=zero
    for k in range(p+1):inv=inv+(w**k).scale(g**k)
    U=[]
    for i in range(len(b)):
        y=one;mix=zero
        for j in range(i):
            y=y+U[j].scale(a[i][j]);mix=mix+U[j].scale(c[i][j])
        U.append(trunc((z*y+mix).scale(g)*inv))
    R=one
    for c0,u in zip(b,U):R=R+u.scale(c0)
    target=zero
    for k in range(p+1):target=target+(z**k).scale(Q(1,factorial(k)))
    error=trunc(R-target)
    defs=[]
    for m,c0 in error.terms.items():
        powers=dict(m);defs.append({"z":powers.get("z",0),"w":powers.get("w",0),"coefficient":str(c0)})
    result=screen(t,p,mode)
    assert sorted(defs,key=lambda x:(x["z"],x["w"]))==result["defects"]
    return {"upstream_crosscheck":"MATCH","result":result}


def imex_rational(x):
    """Parse an exact rational string, integer, Fraction, or finite IEEE-754 float."""
    if isinstance(x, bool):
        raise ValueError("boolean not allowed as rational")
    if isinstance(x, (str, int, Q)):
        return Q(x)
    if isinstance(x, float):
        if not math.isfinite(x):
            raise ValueError("non-finite float not allowed")
        return Q(x)
    raise ValueError("exact rational string/number required")


def _dot(a, b):
    return sum((x * y for x, y in zip(a, b)), Q(0))


def _matvec(m, v):
    return [_dot(row, v) for row in m]


def _hadamard(a, b):
    return [x * y for x, y in zip(a, b)]


def _solve_lower_tri(mat, rhs, start):
    s = len(rhs)
    x = [Q(0)] * s
    for i in range(start, s):
        diag = mat[i][i]
        if diag == 0:
            raise ValueError("implicit tableau diagonal contains zero on implicit stage")
        acc = rhs[i] - sum((mat[i][j] * x[j] for j in range(start, i)), Q(0))
        x[i] = acc / diag
    return x


def _cubic_max_abs_on_unit_interval(g0, g1, g2, g3):
    """Rational upper enclosure of max |p(t)|, with t in [0,1].

    Split p' into monotone pieces. Enclose each interior simple root by
    bisection and bound the missed variation with sup |p'| on the unit
    interval. A repeated root of p' is the rational vertex itself.
    """
    zero, one = Q(0), Q(1)

    def value(t):
        return g0 + t*(g1 + t*(g2 + t*g3))

    def derivative(t):
        return g1 + t*(2*g2 + 3*t*g3)

    points = [zero, one]
    if not g3:
        if g2:
            stationary = -g1/(2*g2)
            if zero < stationary < one:
                points.append(stationary)
        return max(abs(value(t)) for t in points)

    vertex = -g2/(3*g3)
    if zero < vertex < one:
        points.insert(1, vertex)
    upper = max(abs(value(t)) for t in points)
    lipschitz = abs(g1) + 2*abs(g2) + 3*abs(g3)
    for left, right in zip(points, points[1:]):
        initial = derivative(left)
        if initial*derivative(right) >= 0:
            continue
        for _ in range(96):
            mid = (left+right)/2
            dm = derivative(mid)
            if not dm:
                left = right = mid
                break
            if (dm > 0) == (initial > 0):
                left = mid
            else:
                right = mid
        midpoint = (left+right)/2
        upper = max(upper, abs(value(midpoint)) + lipschitz*(right-left)/2)
    return upper


def imex_tableau(t):
    """Parse and structurally validate a partitioned IMEX-ARK tableau with dense output."""
    if not isinstance(t, dict):
        raise ValueError("IMEX tableau must be a JSON object")
    required = ("gamma", "c", "a_imp", "a_exp", "b", "b_hat", "dense_d1", "dense_d2", "dense_d3", "critical_depth")
    missing = [k for k in required if k not in t]
    if missing:
        raise ValueError("missing IMEX tableau fields: " + ", ".join(missing))

    gamma = imex_rational(t["gamma"])
    if gamma <= 0:
        raise ValueError("IMEX tableau gamma must be positive")

    c = [imex_rational(v) for v in t["c"]]
    b = [imex_rational(v) for v in t["b"]]
    b_hat = [imex_rational(v) for v in t["b_hat"]]
    d1 = [imex_rational(v) for v in t["dense_d1"]]
    d2 = [imex_rational(v) for v in t["dense_d2"]]
    d3 = [imex_rational(v) for v in t["dense_d3"]]
    s = len(b)
    if not (2 <= s <= 16):
        raise ValueError("IMEX tableau stage count must be in [2, 16]")
    for name, vec in (("c", c), ("b_hat", b_hat), ("dense_d1", d1), ("dense_d2", d2), ("dense_d3", d3)):
        if len(vec) != s:
            raise ValueError(f"IMEX vector {name} length mismatch")

    a_imp = [[imex_rational(v) for v in row] for row in t["a_imp"]]
    a_exp = [[imex_rational(v) for v in row] for row in t["a_exp"]]
    if len(a_imp) != s or len(a_exp) != s or any(len(r) != s for r in a_imp) or any(len(r) != s for r in a_exp):
        raise ValueError("IMEX matrix shape mismatch")

    for i in range(s):
        for j in range(s):
            if j > i and (a_imp[i][j] != 0 or a_exp[i][j] != 0):
                raise ValueError("IMEX tableau must be lower triangular")
            if j == i and a_exp[i][j] != 0:
                raise ValueError("explicit IMEX tableau must be strictly lower triangular")

    critical_depth = t["critical_depth"]
    if isinstance(critical_depth, bool) or not isinstance(critical_depth, int) or critical_depth < 0:
        raise ValueError("critical_depth must be a nonnegative integer")

    return {
        "id": t.get("id"),
        "stages": s,
        "gamma": gamma,
        "c": c,
        "a_imp": a_imp,
        "a_exp": a_exp,
        "b": b,
        "b_hat": b_hat,
        "dense_d1": d1,
        "dense_d2": d2,
        "dense_d3": d3,
        "critical_depth": critical_depth,
    }


def screen_imex_ark(t, tol=1e-12):
    """Exact rational screening of partitioned IMEX-ARK order-4 trees, embedded order-3,
    weak stage order tau_I^(2), FRG Eq. (114) stiff contamination, R_I(-inf), and
    3rd-order stiffly-bounded dense output R_I(theta, -inf).
    """
    tol_q = imex_rational(tol)
    if tol_q < 0:
        raise ValueError("tolerance must be nonnegative")

    tab = imex_tableau(t)
    s = tab["stages"]
    c = tab["c"]
    ai = tab["a_imp"]
    ae = tab["a_exp"]
    b = tab["b"]
    b_hat = tab["b_hat"]
    d1 = tab["dense_d1"]
    d2 = tab["dense_d2"]
    d3 = tab["dense_d3"]
    e = [Q(1)] * s

    ai_e = _matvec(ai, e)
    ae_e = _matvec(ae, e)
    row_imp_res = [ai_e[i] - c[i] for i in range(s)]
    row_exp_res = [ae_e[i] - c[i] for i in range(s)]
    max_row_imp = max(abs(r) for r in row_imp_res)
    max_row_exp = max(abs(r) for r in row_exp_res)

    c2 = _hadamard(c, c)
    c3 = _hadamard(c2, c)
    ai_c = _matvec(ai, c)
    ae_c = _matvec(ae, c)

    trees = {
        "p1": _dot(b, e) - Q(1),
        "p2": _dot(b, c) - Q(1, 2),
        "p3_bush": _dot(b, c2) - Q(1, 3),
        "p3_AI": _dot(b, ai_c) - Q(1, 6),
        "p3_AE": _dot(b, ae_c) - Q(1, 6),
        "p4_c3": _dot(b, c3) - Q(1, 4),
        "p4_cAIc": _dot(b, _hadamard(c, ai_c)) - Q(1, 8),
        "p4_cAEc": _dot(b, _hadamard(c, ae_c)) - Q(1, 8),
        "p4_AIc2": _dot(b, _matvec(ai, c2)) - Q(1, 12),
        "p4_AEc2": _dot(b, _matvec(ae, c2)) - Q(1, 12),
        "p4_AIAIc": _dot(b, _matvec(ai, ai_c)) - Q(1, 24),
        "p4_AIAEc": _dot(b, _matvec(ai, ae_c)) - Q(1, 24),
        "p4_AEAIc": _dot(b, _matvec(ae, ai_c)) - Q(1, 24),
        "p4_AEAEc": _dot(b, _matvec(ae, ae_c)) - Q(1, 24),
    }
    implicit_tree_names = ("p1", "p2", "p3_bush", "p3_AI", "p4_c3", "p4_cAIc", "p4_AIc2", "p4_AIAIc")
    max_order4_tree_err = max(abs(v) for v in trees.values())

    emb_trees = {
        "hat_p1": _dot(b_hat, e) - Q(1),
        "hat_p2": _dot(b_hat, c) - Q(1, 2),
        "hat_p3_bush": _dot(b_hat, c2) - Q(1, 3),
        "hat_p3_AI": _dot(b_hat, ai_c) - Q(1, 6),
        "hat_p3_AE": _dot(b_hat, ae_c) - Q(1, 6),
    }
    max_emb_err = max(abs(v) for v in emb_trees.values())

    # Weak stage order 2 vector: tau_I^(2) = A_I c - c^2 / 2 (FRG Eq. 111).
    tau_i2 = [ai_c[i] - c2[i] / 2 for i in range(s)]
    max_tau_i2_err = max(abs(v) for v in tau_i2)

    # Stiff limit z -> -inf of u(z) = (I - z A_I)^(-1) e.
    explicit_first = ai[0][0] == 0
    start = 1 if explicit_first else 0
    w_inf = [Q(0)] * s
    if explicit_first:
        w_inf[0] = Q(1)
        neg_col0 = [-ai[i][0] for i in range(s)]
        w_tail = _solve_lower_tri(ai, neg_col0, 1)
        for i in range(1, s):
            w_inf[i] = w_tail[i]
        rhs_sub = [w_inf[i] - Q(1) for i in range(s)]
        u_sub = _solve_lower_tri(ai, rhs_sub, 1)
    else:
        u_sub = _solve_lower_tri(ai, [-Q(1)] * s, 0)

    b_blow = _dot(b, w_inf)
    b_hat_blow = _dot(b_hat, w_inf)
    main_blowup = abs(b_blow) > tol_q
    emb_blowup = abs(b_hat_blow) > tol_q
    main_constant = Q(1) + _dot(b, u_sub)
    embedded_constant = Q(1) + _dot(b_hat, u_sub)
    r_inf_main = None if main_blowup else main_constant
    r_inf_embedded = None if emb_blowup else embedded_constant
    # R(z) = z*leading + constant + O(1/z), z -> -infinity.
    stiff_endpoint_limits_exact = {
        key: {"leading_coefficient": str(leading), "leading_is_zero": leading == 0,
              "constant_term": str(const), "finite_limit": str(const) if leading == 0 else None}
        for key, leading, const in (("main", b_blow, main_constant),
                                    ("embedded", b_hat_blow, embedded_constant))
    }

    # FRG Eq. (114): lim_{z->-inf} z (b - b_hat)^T (I - z A_I)^(-1) tau_I^(2).
    diff_b = [b[i] - b_hat[i] for i in range(s)]
    stiff_tau2_blowup = explicit_first and tau_i2[0] != 0 and diff_b[0] != 0
    if stiff_tau2_blowup:
        stiff_tau2_signed = None
        stiff_tau2_abs = None
    else:
        inv_tau2 = _solve_lower_tri(ai, tau_i2, start)
        stiff_tau2_signed = -_dot(diff_b, inv_tau2)
        stiff_tau2_abs = abs(stiff_tau2_signed)

    # Dense output 3rd-order checks: b*(theta) = theta d1 + theta^2 d2 + theta^3 d3.
    dense_sum_res = [d1[i] + d2[i] + d3[i] - b[i] for i in range(s)]
    max_dense_sum_err = max(abs(v) for v in dense_sum_res)

    d_targets = {
        "d1": (d1, (Q(1), Q(0), Q(0), Q(0), Q(0))),
        "d2": (d2, (Q(0), Q(1, 2), Q(0), Q(0), Q(0))),
        "d3": (d3, (Q(0), Q(0), Q(1, 3), Q(1, 6), Q(1, 6))),
    }
    basis_vecs = (("e", e), ("c", c), ("c2", c2), ("AIc", ai_c), ("AEc", ae_c))
    dense_conds = {}
    max_dense_cond_err = Q(0)
    for dname, (dvec, targets) in d_targets.items():
        conds = {}
        for (bname, bvec), tgt in zip(basis_vecs, targets):
            res = _dot(dvec, bvec) - tgt
            conds[bname] = {"exact": str(res), "abs": float(abs(res))}
            max_dense_cond_err = max(max_dense_cond_err, abs(res))
        dense_conds[dname] = conds
    max_dense_order3_err = max(max_dense_sum_err, max_dense_cond_err)

    dense_blowup = {
        "d1": _dot(d1, w_inf),
        "d2": _dot(d2, w_inf),
        "d3": _dot(d3, w_inf),
    }
    max_dense_stiff_blowup = max(abs(v) for v in dense_blowup.values())
    g0 = Q(1)
    g1 = _dot(d1, u_sub)
    g2 = _dot(d2, u_sub)
    g3 = _dot(d3, u_sub)
    dense_r_inf_max_abs = _cubic_max_abs_on_unit_interval(g0, g1, g2, g3)

    # Implicit stage count & sequential dependency depth
    implicit_stage_count = sum(1 for i in range(s) if ai[i][i] != 0)
    stage_depths = []
    for i in range(s):
        deps = [stage_depths[j] for j in range(i) if ai[i][j] != 0 or ae[i][j] != 0]
        if i == 0 and explicit_first and not deps:
            stage_depths.append(0)
        else:
            stage_depths.append(1 + max(deps, default=0))
    implicit_solve_depth = max(stage_depths)

    passes = (
        max_row_imp <= tol_q
        and max_row_exp <= tol_q
        and max_order4_tree_err <= tol_q
        and max_emb_err <= tol_q
        and max_tau_i2_err <= tol_q
        and (not stiff_tau2_blowup)
        and stiff_tau2_abs <= tol_q
        and (not main_blowup)
        and abs(r_inf_main) <= tol_q
        and (not emb_blowup)
        and abs(r_inf_embedded) < Q(1)
        and max_dense_order3_err <= tol_q
        and max_dense_stiff_blowup <= tol_q
        and dense_r_inf_max_abs <= Q(1) + tol_q
        and tab["critical_depth"] <= s
    )

    return {
        "kind": "partitioned_imex_ark_order4_screen",
        "mode": "imex-ark",
        "id": tab["id"],
        "stages": s,
        "gamma": str(tab["gamma"]),
        "critical_depth": tab["critical_depth"],
        "implicit_stage_count": implicit_stage_count,
        "implicit_solve_depth": implicit_solve_depth,
        "row_sum_imp_residuals": [str(r) for r in row_imp_res],
        "row_sum_exp_residuals": [str(r) for r in row_exp_res],
        "max_row_sum_imp_err": float(max_row_imp),
        "max_row_sum_exp_err": float(max_row_exp),
        "order4_trees": {k: {"exact": str(v), "abs": float(abs(v))} for k, v in trees.items()},
        "max_order4_tree_err": float(max_order4_tree_err),
        "implicit_trees_exact_zero": all(trees[k] == 0 for k in implicit_tree_names),
        "embedded_order3_trees": {k: {"exact": str(v), "abs": float(abs(v))} for k, v in emb_trees.items()},
        "max_embedded_order3_err": float(max_emb_err),
        "tau_i2": [str(v) for v in tau_i2],
        "max_tau_i2_err": float(max_tau_i2_err),
        "stiff_tau2_contamination": None if stiff_tau2_abs is None else float(stiff_tau2_abs),
        "stiff_tau2_contamination_exact": None if stiff_tau2_signed is None else str(stiff_tau2_signed),
        "r_inf_main": None if r_inf_main is None else str(r_inf_main),
        "r_inf_main_abs": None if r_inf_main is None else float(abs(r_inf_main)),
        "r_inf_embedded": None if r_inf_embedded is None else str(r_inf_embedded),
        "r_inf_embedded_abs": None if r_inf_embedded is None else float(abs(r_inf_embedded)),
        "stiff_endpoint_limits_exact": stiff_endpoint_limits_exact,
        "b_blowup_coeff": str(b_blow),
        "b_hat_blowup_coeff": str(b_hat_blow),
        "dense_output": {
            "d1_plus_d2_plus_d3_minus_b": [str(v) for v in dense_sum_res],
            "d1_plus_d2_plus_d3_minus_b_max_err": float(max_dense_sum_err),
            "conditions": dense_conds,
            "max_dense_order3_err": float(max_dense_order3_err),
            "w_inf_dot_dk": {
                k: {"exact": str(v), "abs": float(abs(v))} for k, v in dense_blowup.items()
            },
            "max_dense_stiff_blowup_coeff": float(max_dense_stiff_blowup),
            "r_inf_poly_coeffs": {
                "theta0": str(g0),
                "theta1": str(g1),
                "theta2": str(g2),
                "theta3": str(g3),
                "theta0_float": float(g0),
                "theta1_float": float(g1),
                "theta2_float": float(g2),
                "theta3_float": float(g3),
            },
            "r_inf_max_abs": float(dense_r_inf_max_abs),
            "r_inf_max_abs_exact": str(dense_r_inf_max_abs),  # legacy key, exact rational upper bound
            "r_inf_max_abs_kind": "upper enclosure of constant-term cubic, conditional as a stiff limit",
            "finite_stiff_limit_all_theta_exact": all(v == 0 for v in dense_blowup.values()),
        },
        "passes_order4_l_stable": passes,
    }
