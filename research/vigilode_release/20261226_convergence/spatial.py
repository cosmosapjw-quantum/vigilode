"""Independent P21 periodic cell-center diagnostic, Python standard library only."""
import cmath
import hashlib
import json
import math
from fractions import Fraction
from pathlib import Path

REF = "20261214_continuation_exec/nodes/P21/spatial.json"
PIN = "02a719b01689ce12e756783f57ab9d3ab080eecb41ce0c6411d31ef0f8459f07"
LADDER = (8, 16, 32, 64)
# Numerators ordered left to right and denominator.
STENCILS = {1: ((1, -2, 1), 1), 2: ((-1, 16, -30, 16, -1), 12)}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def moments(r):
    weights, divisor = STENCILS[r]
    coeff = [Fraction(sum(w * j ** k for j, w in enumerate(weights, -r)),
                      divisor * math.factorial(k)) for k in range(7)]
    require(coeff == [0, 0, 1, 0, Fraction(1, 12) if r == 1 else 0, 0,
                      Fraction(1, 360) if r == 1 else Fraction(-1, 90)], "moments")
    return list(map(str, coeff))


def apply(u, r):
    """Real-space periodic I - Dxx, independent of the spectral formula."""
    weights, divisor = STENCILS[r]
    n = len(u)
    return [x - n*n*math.fsum(w * u[(i+j) % n] for j, w in enumerate(weights, -r))
            / divisor for i, x in enumerate(u)]


def solve(f, r):
    n = len(f)
    freq = []
    for k in range(n):
        s = math.sin(math.pi*k/n)**2
        eig = 1 + 4*n*n*s*(1 + (r-1)*s/3)
        require(1 <= eig <= 1 + 16*n*n/3, "spectrum")
        freq.append(sum(a * cmath.exp(-1j*math.tau*j*k/n)
                        for j, a in enumerate(f)) / n / eig)
    raw = [sum(a * cmath.exp(1j*math.tau*j*k/n) for k, a in enumerate(freq))
           for j in range(n)]
    require(all(math.isfinite(a.real) and abs(a.imag) < 1e-10 for a in raw), "DFT")
    return [a.real for a in raw]


def err(u, v):
    return max(abs(a-b) for a, b in zip(u, v, strict=True))


def point(n, r):
    angles = [math.tau*(j+0.5)/n for j in range(n)]
    g = [math.exp(math.sin(t)) for t in angles]
    gxx = [math.tau**2 * (math.cos(t)**2 - math.sin(t)) * x
           for t, x in zip(angles, g)]
    f = [x-y for x, y in zip(g, gxx)]
    u = solve(f, r)
    error = err(u, g)
    residual = err(apply(u, r), f) / max(map(abs, f))
    roundtrip = err(solve(apply(g, r), r), g)
    wrong_sign = err(solve([x+y for x, y in zip(g, gxx)], r), g)
    ones = [1.0]*n
    require(err(solve(ones, r), ones) < 1e-12 and apply(ones, r) == ones, "constant")
    require(residual < 1e-9 and roundtrip < 1e-9, "real-space control")
    require(wrong_sign > 1 and 0 < error < 0.2, "source sign control")
    return dict(n=n, abs_inf=error, rel_inf=error/max(g), relative_residual=residual,
                discrete_roundtrip=roundtrip, wrong_sign_abs_inf=wrong_sign)


def main():
    raw = (Path(__file__).resolve().parents[1] / REF).read_bytes()
    require(hashlib.sha256(raw).hexdigest() == PIN, "frozen P21 reference changed")
    ref = json.loads(raw)
    proof = ref["c1_c7_exact_uniqueness_and_impossibility_proof"]
    result = dict(schema="P21.periodic_microstudy.v1", reference=REF, sha256=PIN,
                  native_replay=False, closes_P21=False, r2_substitution=False,
                  frozen_decision=ref["decision"])
    for r in STENCILS:
        rows = [point(n, r) for n in LADDER]
        for a, b in zip(rows, rows[1:]):
            for metric in ("abs_inf", "rel_inf"):
                b["p_"+metric] = math.log2(a[metric]/b[metric])
        result[f"r{r}"] = dict(taylor=moments(r), rows=rows)
    rows = result["r1"]["rows"]
    delta_e = max(abs(a["abs_inf"] - proof["isolated_1d_periodic_helmholtz_dft_errors"]
                      [str(a["n"])]) for a in rows)
    delta_p = max(abs(a["p_abs_inf"] - proof["isolated_1d_periodic_helmholtz_orders"]
                      [f'{a["n"]//2}_to_{a["n"]}']) for a in rows[1:])
    require(delta_e < 1e-12 and delta_p < 1e-9, "P21 absolute-error reproduction")
    require(rows[1]["p_abs_inf"] < 1.9 and rows[1]["p_rel_inf"] < 1.9, "r1 coarse")
    require(all(a["p_abs_inf"] > 3 and a["p_rel_inf"] > 3
                for a in result["r2"]["rows"][1:]), "r2 refinement")
    result.update(max_abs_delta_error=delta_e, max_abs_delta_order=delta_p)
    print(json.dumps(result, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
