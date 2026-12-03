"""Exact asymptotic coefficient of the ARK implicit-only scalar response.

The compiled control is imported from the native --coefficients payload.
JSON numbers from that payload are decoded as f64 and lifted to exact dyadics.
No floating-point fit or threshold is used to decide the existence of the limit.
"""
import argparse
from fractions import Fraction as Q
import hashlib
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]


def dot(row, col):
    return sum((a*b for a,b in zip(row, col, strict=True)), Q(0))


def series(ai):
    # u=(I-z A_I)^(-1)1 = w+s/z+O(z^-2).
    # The explicit first row fixes w0=1 and s0=0.
    assert not any(ai[0]) and all(ai[i][i] != 0 for i in range(1,len(ai)))
    w, s = [Q(1)], [Q(0)]
    for i in range(1,len(ai)):
        assert not any(ai[i][i+1:])
        w.append(-dot(ai[i][:i], w)/ai[i][i])
        s.append((w[i]-1-dot(ai[i][:i],s))/ai[i][i])
    return w,s


def study(ai, weights):
    ai = [list(map(Q, row)) for row in ai]
    w, s = series(ai)
    weights = {k:list(map(Q,v)) for k,v in weights.items()}
    weights["dense_half"] = [a/2+b/4+c/8 for a,b,c in zip(*(weights[k] for k in ("d1","d2","d3")), strict=True)]
    results = {}
    for name, b in weights.items():
        slope = dot(b,w)
        # Also report individual dense rows as coefficient projections z d_j^T u.
        offset = (1 if name in ("main", "embedded", "dense_half") else 0) + dot(b,s)
        probes = []
        for z in (-10**20, -10**30):
            u = []
            for i,row in enumerate(ai):
                u.append((1+z*dot(row[:i],u))/(1-z*row[i]))
            response = (1 if name in ("main","embedded","dense_half") else 0) + z*dot(b,u)
            remainder = response-(z*slope+offset)
            probes.append(dict(z=str(z),response=float(response),expansion_remainder=float(remainder)))
            assert abs(remainder)<Q(1,10**15)
        results[name] = dict(leading_exact=str(slope), leading_float=float(slope),
                             constant_exact=str(offset),constant_float=float(offset),
                             finite_limit=(slope==0), rational_probes=probes)
    return results


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--coefficients", type=Path, default=HERE/"COEFFICIENTS.json")
    coeff = parser.parse_args().coefficients
    fixture = ROOT/"tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json"
    native = json.loads(coeff.read_bytes())
    table = next(g for g in native["graphs"] if g["method"]=="ARK43")
    raw = json.loads(fixture.read_bytes())
    def weights(src,dense):
        return {"main":src["b"], "embedded":src["b_hat"],
                **{f"d{i}":dense[f"dense_d{i}"] for i in range(1,4)}}
    compiled = study(table["implicit"],weights(table,native["ark43_native"]))
    original = study(raw["a_imp"],weights(raw,raw))
    assert compiled["main"]["finite_limit"] and original["main"]["finite_limit"]
    assert original["embedded"]["finite_limit"] and not compiled["embedded"]["finite_limit"]
    assert not compiled["dense_half"]["finite_limit"]
    print(json.dumps(dict(
        z="h lambda, pure implicit scalar partition, z along negative real axis",
        expansion="output = z*leading + constant + O(1/z)",
        compiled_dyadics=compiled, fixture_rationals=original,
        hashes={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in (coeff,fixture)},
        scope="Exact arithmetic on fixed coefficient data. Separate from actual floating point trajectories."
    ), indent=2, allow_nan=False))


if __name__=="__main__":
    main()
