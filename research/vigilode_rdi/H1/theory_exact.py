#!/usr/bin/env python3
"""Reproduce H1 theory checks with exact rational arithmetic, independently of Rust.

Run from any directory in the checkout: python3 path/to/theory_exact.py
To retain output, redirect stdout to THEORY_EXACT.json. Only Git and SymPy are used.
"""
import ast
import hashlib
import json
import re
import subprocess
from pathlib import Path

import sympy as sp
from sympy import Matrix, Rational as Q, eye, zeros

BASE = "e47d0b838ee455cb46db0e66f38486d0f426a38e"
ROOT = Path(__file__).resolve().parents[3]
DOPRI = "crates/rodas5p-integrators/src/dopri5.rs"
ARK = "crates/rodas5p-core/src/frg_imex_algebra.rs"
RODAS = "fixtures/rodas5p_coefficients_snapshot.json"
H0 = "research/vigilode_rdi/H0/LITERATURE.md"
PINS = {
    DOPRI: "3b9790b02a3941673c017010c09ccf3b7a6287d89448e14b2a9ebef837cde909",
    ARK: "243283c1e12f76ecf53462bddee1c30043fdf612dfba3f814ece4e6db9dbf7bf",
    RODAS: "211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6",
}


def source(path):
    data = subprocess.check_output(["git", "show", BASE + ":" + path], cwd=ROOT)
    if path in PINS:
        assert hashlib.sha256(data).hexdigest() == PINS[path], path
    return data.decode()


def numeric_ast(node):
    if isinstance(node, ast.List):
        return [numeric_ast(x) for x in node.elts]
    if isinstance(node, ast.BinOp) and isinstance(node.op, ast.Div):
        return numeric_ast(node.left) / numeric_ast(node.right)
    if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub):
        return -numeric_ast(node.operand)
    if isinstance(node, ast.Constant) and isinstance(node.value, (int, float)):
        # Pinned integer literals are <2**53, other literals are terminating decimals.
        return Q(str(node.value))
    raise ValueError(ast.dump(node))


def array_after(source_text, declaration):
    match = re.search(declaration, source_text)
    if not match:
        raise ValueError(declaration)
    start = match.end()
    depth = 0
    for end in range(start, len(source_text)):
        ch = source_text[end]
        depth += (ch == "[") - (ch == "]")
        if depth == 0:
            literal = source_text[start:end + 1].replace("[0.0; 7]", "[0,0,0,0,0,0,0]")
            return numeric_ast(ast.parse(literal, mode="eval").body)
    raise ValueError("unterminated source array")


def weighted(stages, b):
    return (b.T * Matrix.hstack(*stages).T).T


def visible(v):
    return [float(x) for x in v]


# Pinned H0 order and witness orientation: E=A, I=B.
A = Matrix([[-2, 1], [0, -3]])
B = Matrix([[0, -1], [2, 0]])
v = Matrix([1, 2])
h = Q(1, 10)


def check_dopri():
    src = source(DOPRI)
    assert "DOPRI5_B: [f64; 7] = DOPRI5_A[6]" in src
    a = Matrix(array_after(src, r"pub const DOPRI5_A:[^\n]*?= "))
    bh = Matrix(array_after(src, r"pub const DOPRI5_B_EMBEDDED:[^\n]*?= "))
    b = a.row(6).T
    one = sp.ones(7, 1)
    z = sp.Symbol("z")
    # Strict lower triangularity terminates this expansion after seven terms.
    def stability(weights):
        return 1 + sum(z**(j + 1) * (weights.T * a**j * one)[0] for j in range(7))
    main = stability(b)
    assert sp.expand(main - sum(z**j/sp.factorial(j) for j in range(6)) - z**6/600) == 0
    k = []
    for i in range(7):
        prior = sum((a[i, j]*k[j] for j in range(i)), zeros(2, 1))
        k.append(h*(A+B)*(v + prior))
    y1 = v + weighted(k, b)
    assert k[-1] == h*(A+B)*y1
    assert y1 == Matrix([Q(7675601, 9375000), Q(7675601, 4687500)])
    return {"main_stability": str(main), "main_minus_embedded": str(sp.expand(main-stability(bh))),
            "main": [str(x) for x in y1], "fsal_exact": True}


def check_ark():
    src = source(ARK).split("pub const ARK4_3_6L2SA_TABLEAU:")[1]
    ae, ai, b, bh = [Matrix(array_after(src, rf"\n    {name}: "))
                      for name in ["a_exp", "a_imp", "b", "b_hat"]]
    # Shared 2-vector stages vs a single independently assembled 12-vector stage system.
    stages = []
    for i in range(6):
        rhs = v + sum((h*(ae[i, j]*A + ai[i, j]*B)*stages[j] for j in range(i)), zeros(2, 1))
        stages.append((eye(2) - h*ai[i, i]*B).inv()*rhs)
    coupled = eye(12) - h*(sp.kronecker_product(ae, A) + sp.kronecker_product(ai, B))
    entire = coupled.inv()*sp.kronecker_product(sp.ones(6, 1), v)
    assert entire == Matrix.vstack(*stages)
    assert stages[1] == Matrix([Q(725, 801), Q(1438, 801)])
    slopes = [h*(A+B)*stage for stage in stages]
    mismatch = max(map(abs, (ae-ai)*sp.ones(6, 1)))
    assert 0 < mismatch < Q(1, 10**25)
    return {"shared_vs_coupled_exact_residuals": 12*[0], "second_stage": [str(x) for x in stages[1]],
            "main": visible(v+weighted(slopes, b)), "embedded": visible(v+weighted(slopes, bh)),
            "max_row_sum_disagreement": float(mismatch), "row_sum_disagreement_exact": str(mismatch)}


def native_literal(value):
    if "/" in value:
        num, den = value.split("/")
        return Q(float(num) / float(den))
    return Q(float(value))


def check_rodas(snap, literal):
    raw_a, raw_c, dense = [Matrix([[literal(x) for x in row] for row in snap[key]])
                           for key in ["A", "C", "H"]]
    gamma = literal(snap["gamma"])
    b = Matrix(list(map(literal, snap["b_code"])))
    clock = Matrix(list(map(literal, snap["c"])))
    count = len(clock)
    g = (eye(count)/gamma - raw_c).inv()
    a = raw_a*g
    one = sp.ones(count, 1)
    d = g*one
    jac = A+B
    ft = Matrix([Q(2, 5), Q(-1, 3)])
    t = Q(1, 3)
    inv_shift = (eye(2)-h*gamma*jac).inv()
    public_k, raw_u = [], []
    for i in range(count):
        ty = (t+h*clock[i])*ft
        yu = v + sum((raw_a[i, j]*raw_u[j] for j in range(i)), zeros(2, 1))
        yk = v + sum((a[i, j]*public_k[j] for j in range(i)), zeros(2, 1))
        prev_u = sum((raw_c[i, j]*raw_u[j] for j in range(i)), zeros(2, 1))
        prev_k = sum((g[i, j]*public_k[j] for j in range(i)), zeros(2, 1))
        ru = gamma*(h*(jac*yu+ty) + prev_u + h*h*d[i]*ft)
        rk = h*(jac*yk+ty) + h*jac*prev_k + h*h*d[i]*ft
        raw_u.append(inv_shift*ru)
        public_k.append(inv_shift*rk)
    u = Matrix.hstack(*raw_u).T
    k = Matrix.hstack(*public_k).T
    assert u == g*k and b.T*u == (b.T*g)*k and dense*u == (dense*g)*k
    assert u.row(-1) == g.row(-1)*k
    closed = b.T*g
    third_zero = (closed*a**2*one)[0]
    third_jac = (closed*(a+g)**2*one)[0]
    assert abs(third_jac-Q(1, 6)) < Q(1, 10**14)
    assert abs(third_zero-Q(1, 6)) > Q(1, 25)
    return {"all_stage_components_exact": 2*count, "main_embedded_dense_maps_exact": True,
            "main": visible(v+(b.T*u).T), "embedded_error_last_U": visible(u.row(-1)),
            "max_clock_row_mismatch": float(max(map(abs, a*one-clock))),
            "cubic_coefficient_W_zero": float(third_zero), "cubic_coefficient_W_exact": float(third_jac),
            "W_zero_scalar_z_minus_one": float(1 - (closed*(eye(count)+a).inv()*one)[0])}


def check_small_tableau():
    # Two genuinely nonlinear nonautonomous stages with rational data.
    gamma, t0, y0, j0, ft = Q(1, 4), Q(2, 5), Q(2, 3), Q(-4, 3), Q(3, 7)
    raw_a, raw_c = Matrix([[0, 0], [Q(5, 2), 0]]), Matrix([[0, 0], [Q(-2, 3), 0]])
    inv_g = eye(2)/gamma-raw_c
    g = inv_g.inv()
    a = raw_a*g
    c = a*sp.ones(2, 1)
    d = g*sp.ones(2, 1)
    def f(t, y):
        return j0*(y-y0) + Q(2, 7)*(y-y0)**2 + Q(5, 6) + ft*t
    u, k = [], []
    for i in range(2):
        tf = t0+h*c[i]
        yu = y0+sum(raw_a[i, j]*u[j] for j in range(i))
        yk = y0+sum(a[i, j]*k[j] for j in range(i))
        u.append((h*f(tf, yu) + sum(raw_c[i, j]*u[j] for j in range(i)) + h*h*d[i]*ft)/(1/gamma-h*j0))
        k.append((h*f(tf, yk) + h*j0*sum(g[i, j]*k[j] for j in range(i)) + h*h*d[i]*ft)/(1-h*gamma*j0))
    difference = inv_g*Matrix(u)-Matrix(k)
    assert difference == zeros(2, 1)
    return {"inverse_gamma_times_U_minus_K": [0, 0], "gamma_row_sums": list(map(str, d)),
            "U": list(map(str, u)), "K": list(map(str, k))}


def check_nonlinear():
    # Backward Euler physical root for y'=y^2, starting at y=1, h=1/10.
    be = (1-sp.sqrt(1-4*h))/(2*h)
    ros = 1 + h/(1-2*h)
    assert sp.simplify(be - 1 - h*be*be) == 0
    assert sp.simplify(ros - 1 - h*ros*ros) == -Q(1, 640)
    return {"backward_euler": str(be), "single_linearization": str(ros),
            "nonlinear_stage_residual_at_linearized_answer": "-1/640", "endpoint_gap": float(be-ros)}


def main():
    h0 = source(H0)
    assert "A=[[-2,1],[0,-3]], B=[[0,-1],[2,0]], v=[1,2]" in h0
    comm = (A*B-B*A)*v
    assert comm == Matrix([0, -6])
    snap = json.loads(source(RODAS))
    summary = {
        "baseline_commit": BASE, "source_sha256": PINS, "sympy": sp.__version__,
        "linear_probe": {"A": A.tolist(), "B": B.tolist(), "y0": [1, 2], "h": "1/10",
                         "commutator_action": [0, -6]},
        "DOPRI5_published_rationals": check_dopri(),
        "ARK43_published_rationals": check_ark(),
        "RODAS5P_input": {"f": "(A+B)y + t f_t", "t0": "1/3", "f_t": ["2/5", "-1/3"],
                         "clock": "same literal c in both forms", "d": "exact reconstructed gamma_matrix*1",
                         "literal_semantics": snap["provenance"]["literal_semantics"]},
        "RODAS5P_exact_decimal_rationalization": check_rodas(snap, Q),
        "RODAS5P_exact_binary64_rationalization": check_rodas(snap, native_literal),
        "small_nonlinear_rational_tableau": check_small_tableau(),
        "nonlinear_stage_counterexample": check_nonlinear(),
    }
    print(json.dumps(summary, indent=2, default=int))


if __name__ == "__main__":
    main()
