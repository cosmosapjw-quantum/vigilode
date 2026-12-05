#!/usr/bin/env python3
"""Finite R4/R5 checks. Exact claims use Fraction; NumPy is diagnostic only."""
from fractions import Fraction as F
from pathlib import Path
import hashlib
from itertools import combinations
import json
import sys

import numpy as np


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "inventory/snapshots/fixtures/rodas5p_coefficients_snapshot.json"
SOURCE = ROOT / "inventory/snapshots/crates/vigilode/src/evo_wave06.rs"
OUTPUT = ROOT / "theory/algebra_exact_run/evidence.json"


def fq(value):
    return F.from_float(float(value))


def zero(m, n):
    return [[F(0) for _ in range(n)] for _ in range(m)]


def eye(n):
    return [[F(i == j) for j in range(n)] for i in range(n)]


def mm(a, b):
    if not a:
        return []
    assert len(a[0]) == len(b)
    return [[sum((x * b[k][j] for k, x in enumerate(row)), F(0))
             for j in range(len(b[0]))] for row in a]


def mv(a, v):
    return [sum((x*y for x, y in zip(row, v)), F(0)) for row in a]


def rref(a, ncols=None):
    a = [row[:] for row in a]
    n = len(a[0]) if a else (ncols or 0)
    piv = []
    r = 0
    for c in range(n):
        p = next((i for i in range(r, len(a)) if a[i][c]), None)
        if p is None:
            continue
        a[r], a[p] = a[p], a[r]
        v = a[r][c]
        a[r] = [x/v for x in a[r]]
        for i in range(len(a)):
            if i != r and a[i][c]:
                v = a[i][c]
                a[i] = [x-v*y for x, y in zip(a[i], a[r])]
        piv.append(c)
        r += 1
        if r == len(a):
            break
    return a, piv


def rank(a, ncols=None):
    return len(rref(a, ncols)[1])


def kernel(a):
    rr, piv = rref(a)
    n = len(a[0])
    basis = []
    for c in range(n):
        if c in piv:
            continue
        v = [F(0)] * n
        v[c] = F(1)
        for r, p in enumerate(piv):
            v[p] = -rr[r][c]
        assert mv(a, v) == [F(0)] * len(a)
        basis.append(v)
    return basis


def spark_certificate(a):
    """Exhaust all smaller supports, then return the first exact dependence."""
    n = len(a[0])
    counts = {}
    for size in range(1, min(len(a)+1, n)+1):
        counts[str(size)] = 0
        for cols in combinations(range(n), size):
            counts[str(size)] += 1
            sub = [[row[j] for j in cols] for row in a]
            if rank(sub) < size:
                local = kernel(sub)[0]
                witness = [F(0)]*n
                for j, x in zip(cols, local):
                    witness[j] = x
                assert sum(x != 0 for x in witness) == size
                assert mv(a, witness) == [F(0)]*len(a)
                return {"spark": size, "subsets_tested_by_size": counts,
                        "witness_columns": list(cols), "kernel_witness": witness,
                        "all_smaller_supports_exhausted": True}
    return {"spark": n+1, "subsets_tested_by_size": counts,
            "kernel_witness": None, "all_smaller_supports_exhausted": True}


def determinant(a):
    a = [r[:] for r in a]
    n = len(a)
    out = F(1)
    for k in range(n):
        p = next((i for i in range(k, n) if a[i][k]), None)
        if p is None:
            return F(0)
        if p != k:
            a[k], a[p] = a[p], a[k]
            out = -out
        pivot = a[k][k]
        out *= pivot
        for i in range(k+1, n):
            fac = a[i][k]/pivot
            for j in range(k+1, n):
                a[i][j] -= fac*a[k][j]
    return out


def inverse(a):
    n = len(a)
    rr, piv = rref([r+e for r, e in zip(a, eye(n))])
    assert piv == list(range(n))
    assert [r[:n] for r in rr] == eye(n)
    inv = [r[n:] for r in rr]
    assert mm(a, inv) == eye(n)
    return inv


def strings(x):
    if isinstance(x, F):
        return str(x)
    if isinstance(x, dict):
        return {k: strings(v) for k, v in x.items()}
    if isinstance(x, (list, tuple)):
        return [strings(v) for v in x]
    return x


def p_add(a, b):
    return [(a[i] if i < len(a) else F(0)) +
            (b[i] if i < len(b) else F(0)) for i in range(max(len(a), len(b)))]


def p_scale(c, a):
    return [c*x for x in a]


def p_mul(a, b):
    out = [F(0)]*(len(a)+len(b)-1)
    for i, x in enumerate(a):
        for j, y in enumerate(b):
            out[i+j] += x*y
    return out


def rk_poly(t, nonlinear):
    w = F(1)/(3*t)
    aa = [[F(0)]*3, [F(1, 2), F(0), F(0)], [1-t, t, F(0)]]
    bb = [w, 1-2*w, w]
    kk = []
    for i in range(3):
        mix = [F(0)]
        for j in range(i):
            mix = p_add(mix, p_scale(aa[i][j], kk[j]))
        yy = p_add([F(1)], [F(0)]+mix)
        kk.append(p_mul(yy, yy) if nonlinear else yy)
    out = [F(1)]
    for i in range(3):
        out = p_add(out, [F(0)]+p_scale(bb[i], kk[i]))
    while len(out) > 1 and out[-1] == 0:
        out.pop()
    return out


def main():
    fixture = json.loads(FIXTURE.read_text())
    aa = [[fq(x) for x in row] for row in fixture["A"]]
    cc = [[fq(x) for x in row] for row in fixture["C"]]
    hh = [[fq(x) for x in row] for row in fixture["H"]]
    bb = [fq(x) for x in fixture["b_code"]]
    gamma = fq(fixture["gamma"])
    e7 = [F(0)]*7+[F(1)]
    readout = [bb, e7]+hh
    assert bb[:7] == aa[7][:7]
    assert all(aa[i][i-1] != 0 for i in range(1, 8))
    rr, piv = rref(readout)
    assert len(piv) == 5
    minor = [[row[j] for j in piv] for row in readout]
    minor_det = determinant(minor)
    assert minor_det != 0
    nk = kernel(readout)
    assert len(nk) == 3
    record_spark = spark_certificate(readout)
    assert record_spark["spark"] == 5
    assert record_spark["kernel_witness"][7] == 0

    forward_rows = []
    forward_ranks = []
    replay_ranks = []
    for k in range(9):
        fw = [r[:k] for r in readout]
        fw += [row[:k] for i in range(k, 8) for row in (aa[i], cc[i])]
        replay = fw + [row[:k] for i in range(1, 8) for row in (aa[i], cc[i])]
        forward_rows.append(fw)
        forward_ranks.append(rank(fw, k))
        replay_ranks.append(rank(replay, k))
    assert forward_ranks == [0, 1, 2, 3, 4, 5, 6, 5, 5]
    assert replay_ranks == list(range(9))
    primitive7 = [aa[7][:7], cc[7][:7]]+[row[:7] for row in hh]
    assert rank(primitive7) == 5
    assert rank(primitive7+forward_rows[7]) == 5

    # Exact scalar f=-y, h=1/10, J0=-1 residual transport on the rounded tableau.
    h = F(1, 10)
    s = h*gamma
    rsolve = 1/(1+s)
    coupling = [[rsolve*(-s*aa[i][j]+gamma*cc[i][j]) if j < i else F(0)
                 for j in range(8)] for i in range(8)]
    transfer = zero(8, 8)
    for i in range(8):
        transfer[i][i] = rsolve
        for j in range(i):
            for k in range(8):
                transfer[i][k] += coupling[i][j]*transfer[j][k]
    imk = [[F(i == j)-coupling[i][j] for j in range(8)] for i in range(8)]
    assert mm(imk, transfer) == [[rsolve*F(i == j) for j in range(8)] for i in range(8)]
    observed = mm(readout, transfer)
    assert rank(observed) == 5
    residual_spark = spark_certificate(observed)
    one_stage_visible = [any(observed[c][j] != 0 for c in range(5)) for j in range(8)]
    assert all(one_stage_visible)
    static_as_residual = mv(observed, nk[0])
    assert any(v != 0 for v in static_as_residual)
    # Backward block-row recurrence, independently from forward substitution.
    lam = [row[:] for row in readout]
    for out_i in range(5):
        for j in range(7, -1, -1):
            lam[out_i][j] = readout[out_i][j] + sum(
                (lam[out_i][i]*coupling[i][j] for i in range(j+1, 8)), F(0))
    assert [[rsolve*x for x in row] for row in lam] == observed

    # Orthonormal coordinates: numerical diagnostic, not exact arithmetic evidence.
    qrows = []
    for k, rows in enumerate(forward_rows):
        rk = forward_ranks[k]
        if rk == 0:
            qrows.append(np.empty((0, k)))
        elif rk == k:
            qrows.append(np.eye(k))
        else:
            arr = np.array([[float(x) for x in row] for row in rows])
            qrows.append(np.linalg.svd(arr, full_matrices=False)[2][:rk])
    ortho = []
    for k in range(8):
        q0, q1 = qrows[k], qrows[k+1]
        tk = q1[:, :k] @ q0.T
        vk = q1[:, k:k+1]
        residual = q1[:, :k]-tk@q0
        combined = np.hstack([tk, vk])
        orth_defect = combined@combined.T-np.eye(len(q1))
        rec_norm = float(np.linalg.norm(residual))
        orth_norm = float(np.linalg.norm(orth_defect))
        assert rec_norm < 1e-12 and orth_norm < 1e-12
        ortho.append({"cut": k, "nesting_residual_fro": rec_norm,
                      "row_orthogonality_defect_fro": orth_norm,
                      "combined_norm_2": float(np.linalg.norm(combined, 2))})
    singular_diagnostics = {}
    for name, rows in (("primitive_prefix7", primitive7), ("completed_readout", readout)):
        vals = np.linalg.svd(np.array([[float(x) for x in row] for row in rows]), compute_uv=False)
        singular_diagnostics[name] = {"singular_values": vals.tolist(),
                                     "condition_2": float(vals[0]/vals[-1])}

    # A nonlinear full source with an affine closed observation q=x+3.
    y = [F(1), F(2)]
    def fun(v):
        return [v[0]**2, (1+v[0])*v[1]]
    k0 = fun(y)
    k1 = fun([x+h*k for x, k in zip(y, k0)])
    full_main = [x+h*(a+b)/2 for x, a, b in zip(y, k0, k1)]
    u0 = y[0]+3
    l0 = (u0-3)**2
    l1 = (u0+h*l0-3)**2
    reduced_main = u0+h*(l0+l1)/2
    assert full_main[0]+3 == reduced_main == F(8221, 2000)
    theta = F(1, 2)
    beta0, beta1 = theta-theta**2/2, theta**2/2
    full_dense = y[0]+h*(beta0*k0[0]+beta1*k1[0])
    reduced_dense = u0+h*(beta0*l0+beta1*l1)
    assert full_dense+3 == reduced_dense == F(32421, 8000)
    assert h*(k1[0]-k0[0])/2 == F(21, 2000)

    # Exact projected shifted solve and nonzero intertwining defect.
    ss = F(1, 10)
    jj = [[F(-2), F(1)], [F(1), F(-2)]]
    ww = [[F(i == j)-ss*jj[i][j] for j in range(2)] for i in range(2)]
    rinv = inverse(ww)
    pp = [[F(1), F(1)]]
    assert mm(pp, rinv) == [[F(10, 11), F(10, 11)]]
    assert mv(rinv, [F(1), F(-1)]) == [F(10, 13), F(-10, 13)]
    jbad = [[F(-1), F(1)], [F(0), F(-2)]]
    wbad = [[F(i == j)-ss*jbad[i][j] for j in range(2)] for i in range(2)]
    rbad = inverse(wbad)
    defect = [rbad[0][0]-F(10, 11), rbad[0][1]]
    identity_rhs = [ss*F(10, 11)*x for x in rbad[1]]
    assert defect == identity_rhs == [F(0), F(5, 66)]

    # Nonlinear commutator, corrected quotient midpoint, and future feed-through.
    hh0 = F(1, 2)
    euler_full = (1+hh0)**2
    euler_reduced = 1+2*hh0
    assert euler_full-euler_reduced == F(1, 4)
    midpoint_full = ((1+hh0/2)/(1-hh0/2))**2
    midpoint_stage = 1/(1-hh0+hh0**2/4)
    assert midpoint_full == 1+2*hh0*midpoint_stage == F(25, 9)
    assert (1+hh0)/(1-hh0) == F(3)
    eps = F(1, 4)
    base_y2 = 1+hh0/2
    base_endpoint = 1+hh0*base_y2**2
    new_y2 = 1+hh0*(1+eps)/2
    pert_endpoint = 1+hh0*new_y2**2
    assert pert_endpoint-base_endpoint == F(41, 512)
    r2 = -hh0*base_y2*eps
    assert r2 == F(-5, 32)
    assert pert_endpoint+hh0*r2-base_endpoint == F(1, 512)

    # Distinguish scalar R(z) from the nonlinear branched-tree condition.
    mut = []
    for t in (F(1), F(2)):
        linear = rk_poly(t, False)
        nonlinear = rk_poly(t, True)
        assert linear == [F(1), F(1), F(1, 2), F(1, 6)]
        w = 1/(3*t)
        assert 3*t*w == 1
        bush = F(1, 4)+w/2
        assert nonlinear[3] == F(2, 3)+bush
        assert nonlinear[3]-1 == (F(1, 12) if t == 1 else F(0))
        mut.append({"t": t, "w": w, "linear_stability_coefficients": linear,
                    "nonlinear_y2_step_coefficients": nonlinear,
                    "b_c_squared": bush, "stage_depths": [1, 2, 3]})

    evidence = {
        "status": "finite_assertions_verified",
        "source_head_supplied_by_coordinator": "472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a",
        "fixture_sha256": hashlib.sha256(FIXTURE.read_bytes()).hexdigest(),
        "source_snapshot_sha256": hashlib.sha256(SOURCE.read_bytes()).hexdigest(),
        "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "domain": "Fraction.from_float(float(decimal_literal)); rounded binary64 coefficients represented exactly over Q",
        "readout": {"rank": 5, "nullity": 3, "pivot_columns": piv,
                    "pivot_minor_determinant": minor_det, "kernel_basis": nk,
                    "spark_certificate": record_spark},
        "prefix": {"forward_only_ranks": forward_ranks, "replay_live_ranks": replay_ranks,
                   "primitive_prefix7_rank": 5},
        "residual_transport_scalar": {"field": "f(y)=-y", "h": h, "rank": 5,
                    "all_one_stage_injections_visible": one_stage_visible,
                    "static_kernel_vector_as_injected_residual_readout": static_as_residual,
                    "forward_backward_identity_exact": True,
                    "spark_certificate": residual_spark},
        "orthonormal_basis_diagnostics": {"arithmetic": "NumPy binary64, not rigorous bounds",
                    "transitions": ortho, "primitive_singular_values": singular_diagnostics},
        "affine_heun": {"q": "x+3", "main_q": reduced_main,
                        "dense_q_half": reduced_dense, "embedded_error": F(21, 2000)},
        "projected_resolvent": {"hidden_residual_response": [F(10, 13), F(-10, 13)],
                                 "approximate_intertwining_defect": defect},
        "nonlinear_examples": {"euler_commutator": F(1, 4),
                     "corrected_midpoint_output": midpoint_full,
                     "standard_reduced_midpoint_output": F(3),
                     "future_stage_endpoint_difference": F(41, 512),
                     "tangent_cancelled_finite_difference": F(1, 512)},
        "coefficient_variety_mutations": mut,
        "non_claims": ["No native solver trajectory, adaptive acceptance or wall-time test",
                       "No bitwise parity claim for a changed representation",
                       "No exact-rank statement for C2 canonical-K coefficient tables",
                       "No fifth-order or G0 success claim"]}
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(json.dumps(strings(evidence), ensure_ascii=False, indent=2)+"\n")
    summary = {"rank_C": 5, "forward_prefix_ranks": forward_ranks,
               "replay_prefix_ranks": replay_ranks,
               "record_spark": record_spark["spark"],
               "residual_injection_spark": residual_spark["spark"],
               "condition_diagnostics": singular_diagnostics,
               "nonlinear_witnesses": strings(evidence["nonlinear_examples"]),
               "output": str(OUTPUT.relative_to(ROOT))}
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
