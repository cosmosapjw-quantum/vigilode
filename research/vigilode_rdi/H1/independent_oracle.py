"""H1 independent stage and continuous-extension comparison, Python 3.

Linear systems use one 2s-dimensional solve, in Y, U, or K coordinates.
For nonlinear f the explicit arguments are evaluated in their natural order.
The oracle reads no coefficients, stages, matrices or ICs from NATIVE.json.
"""
import argparse
from fractions import Fraction
from hashlib import sha256
import json
from pathlib import Path

import mpmath as mp
import numpy as np
import scipy
from scipy.integrate._ivp.rk import RK45

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
ARK = ROOT / "tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json"
ROS = ROOT / "fixtures/rodas5p_coefficients_snapshot.json"
METHODS = ("DOPRI5", "RODAS5P", "ARK43")
CASES = ("noncommuting", "zero_f", "zero_g", "scalar", "nonlinear")
TOL = 5e-13
mp.mp.dps = 80


def mpq(value):
    # Fraction(float) recovers its exact dyadic value. JSON coefficient
    # strings are treated as published decimal or fractional literals.
    v = Fraction(value)
    return mp.mpf(v.numerator) / v.denominator


def table(values):
    return mp.matrix([[mpq(x) for x in row] for row in values])


def weighted(weights, values):
    return sum((w * v for w, v in zip(weights, values, strict=True)), mp.zeros(2, 1))


def inputs(case):
    f, g = mp.matrix([[-2, 1], [0, -3]]), mp.matrix([[0, -1], [2, 0]])
    if case == "scalar":
        f, g = -2 * mp.eye(2), -3 * mp.eye(2)
    elif case == "zero_f":
        f = mp.zeros(2)
    elif case == "zero_g":
        g = mp.zeros(2)
    elif case not in ("noncommuting", "nonlinear"):
        raise ValueError(case)
    return f, g, mp.matrix([1, 2]), mpq("1/8")


def nonlinear(y):
    return mp.matrix([y[0] * y[1] / 8, -y[0] ** 2 / 16])


def full_block(stages, block, rhs):
    system = mp.zeros(2 * stages)
    for i in range(stages):
        for j in range(stages):
            operator_block = block(i, j)
            system[2*i:2*i+2, 2*j:2*j+2] = operator_block
    solution = mp.lu_solve(system, mp.matrix(list(rhs) * stages))
    return [solution[2*i:2*i+2, :] for i in range(stages)]


def dopri(f, g, y, h, nonlinear_case):
    # SciPy represents its endpoint/FSAL row outside the six advance rows.
    a = table(np.vstack((np.pad(RK45.A, ((0, 0), (0, 2))), np.append(RK45.B, 0))))
    weights = list(map(mpq, np.append(RK45.B, 0)))
    if nonlinear_case:
        k = []
        for i in range(7):
            stage = y + weighted([a[i,j] for j in range(i)], k)
            k.append(h * ((f+g)*stage + nonlinear(stage)))
    else:
        k = full_block(7, lambda i,j: int(i==j)*mp.eye(2)-h*a[i,j]*(f+g), h*(f+g)*y)
    endpoint = y + weighted(weights, k)
    defect = -weighted(list(map(mpq, RK45.E)), k)  # SciPy E = embedded - main
    quarter = table(RK45.P.tolist()) * mp.matrix([mpq("1/2") ** p for p in range(1,5)])
    states = [y + weighted(list(a[i, :]), k) for i in range(7)]
    return {"stages": k, "stage_states": states, "main": endpoint, "embedded": endpoint-defect,
            "error": defect, "dense_half": y+weighted(quarter,k)}


def ark(f, g, y, h, nonlinear_case):
    src = json.loads(ARK.read_text())
    ae, ai = table(src["a_exp"]), table(src["a_imp"])
    if nonlinear_case:
        ke, ki = [], []
        for i in range(6):
            known = y + weighted([ae[i,j] for j in range(i)], ke)
            known += weighted([ai[i,j] for j in range(i)], ki)
            stage = mp.lu_solve(mp.eye(2)-h*ai[i,i]*g, known)
            ke.append(h*(f*stage + nonlinear(stage)))
            ki.append(h*g*stage)
    else:
        stages = full_block(6, lambda i,j:
                            int(i==j)*mp.eye(2)-h*(ae[i,j]*f+ai[i,j]*g), y)
        ke, ki = [h*f*s for s in stages], [h*g*s for s in stages]
    k = [e+i for e,i in zip(ke,ki,strict=True)]
    endpoint = y+weighted(map(mpq,src["b"]),k)
    embedded = y+weighted(map(mpq,src["b_hat"]),k)
    dense = y.copy()
    for i in range(1,4):
        dense += mpq("1/2")**i * weighted(map(mpq,src[f"dense_d{i}"]),k)
    states = [y + weighted(list(ae[i, :]), ke) + weighted(list(ai[i, :]), ki) for i in range(6)]
    return {"stages": k, "stage_states": states, "stages_e": ke, "stages_i": ki, "main":endpoint,
            "embedded":embedded,"error":endpoint-embedded,"dense_half":dense}


def rodas(f, g, y, h, nonlinear_case):
    src = json.loads(ROS.read_text())
    a,c = table(src["A"]),table(src["C"])
    gamma = mpq(src["gamma"])
    change = mp.eye(8)/gamma - c
    if nonlinear_case:
        # Exact frozen derivative of the physical RHS at y_n.
        jac = f+g+mp.matrix([[y[1]/8,y[0]/8],[-y[0]/8,0]])
        shift = mp.eye(2)/gamma - h*jac
        u = []
        for i in range(8):
            stage = y+weighted([a[i,j] for j in range(i)],u)
            known = h*((f+g)*stage+nonlinear(stage))
            known += weighted([c[i,j] for j in range(i)],u)
            u.append(mp.lu_solve(shift,known))
    else:
        u = full_block(8,lambda i,j: change[i,j]*mp.eye(2)
                       -h*(int(i==j)+a[i,j])*(f+g),h*(f+g)*y)
    k = [weighted(list(change[i,:]),u) for i in range(8)]
    endpoint = y+weighted(map(mpq,src["b_code"]),u)
    d = [weighted(map(mpq,row),u) for row in src["H"]]
    dense = (y+endpoint)/2 + (d[0]+d[1]/2+d[2]/4)/4
    states = [y + weighted(list(a[i, :]), u) for i in range(8)]
    return {"stages":k, "stage_states": states, "stages_u": u, "main":endpoint, "embedded":endpoint-u[-1],
            "error":u[-1],"dense_half":dense}


def numeric(values):
    if isinstance(values, list):
        return np.array([[float(x) for x in row] for row in values])
    return np.array([float(x) for x in values])


def difference(got, expected):
    a, b = np.asarray(got,dtype=float),numeric(expected)
    if a.shape != b.shape or not np.isfinite(a).all() or not np.isfinite(b).all():
        raise ValueError(f"invalid shape or values {a.shape}, expected {b.shape}")
    err = float(np.max(np.abs(a-b)))
    return err,err/(1+float(np.max(np.abs(b))))


def exact_limits():
    """Check integer/rational controls independently of high-precision block LU."""
    q = Fraction
    z = q(-5,8)
    fact = [1,1,2,6,24,120]
    dp = sum(z**j/f for j,f in enumerate(fact))+z**6/600
    assert dp == q(3367721,6291456)
    ar = json.loads(ARK.read_text())
    ze, zi = q(-1,4), q(-3,8)
    st = []
    for i in range(6):
        past = sum((ze*q(ar["a_exp"][i][j])+zi*q(ar["a_imp"][i][j]))*st[j] for j in range(i))
        st.append((1+past)/(1-zi*q(ar["a_imp"][i][i])))
    ar_ratio = 1+(ze+zi)*sum(q(b)*x for b,x in zip(ar["b"],st,strict=True))
    rs = json.loads(ROS.read_text())
    gamma = q(rs["gamma"])
    u = []
    for i in range(8):
        arg = 1+sum(q(rs["A"][i][j])*u[j] for j in range(i))
        coupling = sum(q(rs["C"][i][j])*u[j] for j in range(i))
        u.append(gamma*(z*arg+coupling)/(1-gamma*z))
    ros_ratio = 1+sum(q(b)*v for b,v in zip(rs["b_code"],u,strict=True))
    return {"DOPRI5":dp,"ARK43":ar_ratio,"RODAS5P":ros_ratio}


def compare(document):
    expected_pairs = {(m,c) for m in METHODS for c in CASES}
    seen, summary = set(), []
    routines = {"DOPRI5":dopri,"ARK43":ark,"RODAS5P":rodas}
    ratios = exact_limits()
    for row in document["rows"]:
        method, case = key = row["method"], row["fixture"]
        if key not in expected_pairs or key in seen:
            raise ValueError(f"unexpected or duplicate row {key}")
        seen.add(key)
        f,g,y,h = inputs(case)
        if row["nonlinear"] is not (case == "nonlinear"):
            raise ValueError(f"{key} nonlinear flag differs")
        for name,x in (("f",f),("g",g)):
            if not np.array_equal(row[name],np.array(x.tolist(),dtype=float)):
                raise ValueError(f"{key} {name} differs from frozen input")
        if row["h"]!=float(h) or not np.array_equal(row["y0"],numeric(y)):
            raise ValueError(f"{key} step size or initial state differs")
        expected = routines[method](f,g,y,h,case=="nonlinear")
        channels = {}
        for name,value in expected.items():
            absolute,scaled = difference(row[name],value)
            if scaled>TOL:
                raise ValueError(f"{method}/{case}/{name}: abs={absolute}, scaled={scaled}")
            channels[name] = absolute
        item = {"method":method,"fixture":case,"max_abs_by_channel":channels}
        if case=="scalar":
            item["exact_rational_endpoint_first_component"] = str(ratios[method])
            if abs(float(ratios[method])-float(expected["main"][0]))>1e-15:
                raise ValueError(f"{method}: scalar closed-form check failed")
        if case!="nonlinear":
            physical = mp.expm(h*(f+g))*y
            item["discrete_vs_exact_ode_endpoint_inf"] = float(mp.norm(physical-expected["main"],mp.inf))
        summary.append(item)
    if seen!=expected_pairs:
        raise ValueError(f"missing rows {sorted(expected_pairs-seen)}")
    return summary


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--native",type=Path,default=HERE/"NATIVE.json")
    ap.add_argument("--out",type=Path,default=HERE/"INDEPENDENT_ORACLE.json")
    args = ap.parse_args()
    summary = compare(json.loads(args.native.read_text()))
    result = {"status":"PASS_SCOPED","decimal_working_precision":mp.mp.dps,
              "scaled_threshold":TOL,"normalization":"absmax/(1+max(abs(reference channel)))",
              "reference_coefficient_semantics":{
                  "RODAS5P":"snapshot decimal strings as exact rationals before 80-decimal arithmetic",
                  "ARK43":"fixture fractions; dense JSON floats lifted exactly as binary64 dyadics",
                  "DOPRI5":"independent SciPy RK45 binary64 constants lifted as exact dyadics; scalar stability polynomial independently exact"},
              "scipy":scipy.__version__,"mpmath":mp.__version__,"numpy":np.__version__,
              "native_sha256":sha256(args.native.read_bytes()).hexdigest(),
              "source_sha256":{str(p.relative_to(ROOT)):sha256(p.read_bytes()).hexdigest() for p in (ARK,ROS)},
              "rows":summary,"max_abs":max(max(r["max_abs_by_channel"].values()) for r in summary)}
    args.out.write_text(json.dumps(result,indent=2,allow_nan=False)+"\n")
    print(f"{len(summary)} method/fixture rows passed; max abs {result['max_abs']:.6g}")


if __name__ == "__main__":
    main()
