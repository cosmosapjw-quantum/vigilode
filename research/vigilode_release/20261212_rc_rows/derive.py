"""Synthetic algebra and independent scalar reconstruction, using only the pinned tableau."""
import json
import math
import sys
from decimal import Decimal as D, localcontext
from pathlib import Path

d = json.loads(Path(sys.argv[1]).read_bytes())
with localcontext() as ctx:
    ctx.prec = 80
    gamma = D(d["gamma"])
    c = [[D(x) for x in row] for row in d["C"]]
    b = list(map(D, d["b_code"]))

    def q(x):
        k = []
        for row in c:
            k.append(gamma*x*(1 + sum(a*v for a, v in zip(row, k))))
        return k[-1], sum(a*v for a, v in zip(b, k))

    lo, hi = D("0.589"), D("0.590")
    assert q(lo)[0]*q(hi)[0] < 0
    for _ in range(228):
        mid = (lo+hi)/2
        if q(lo)[0]*q(mid)[0] <= 0:
            hi = mid
        else:
            lo = mid
    lam = D.from_float(0.5894751544057045)
    estimator, gain = q(lam)
    assert lo < hi and abs(lam-lo) < D("1e-15")
    assert abs(estimator) < D("1e-14") and D("1.032") < gain < D("1.033")
    w = 1/(D(2)**-18*gamma)+1
    maxval = D.from_float(sys.float_info.max)
    assert w*D(2)**1003 <= maxval < w*D(2)**1004
    split = dict(root_interval=[str(lo), str(hi)], lambda_input=str(lam), q8=str(estimator),
                 gain=str(gain), predicted_y2=str(gain*D(2)**-16),
                 eta2=str((1-lam)/(3-lam)), w_dae=str(w), min_shift=20)
h = 2.0**-16
mu = math.ulp(0.0)
m = mu*2
w = m*(1/(h*float(gamma)))
rhs, k = [], []
for row in c:
    r = m
    for a, v in zip(row, k):
        r += m*((float(a)/h)*v)
    rhs.append(int(r/mu))
    k.append(r/w)
y = sum(float(a)*v for a, v in zip(b, k))
assert k[-1] == 0 and y < 0 and int(w/mu) == 618446
print(json.dumps(dict(split=split, tiny=dict(W_units=int(w/mu), rhs_units=rhs, K=k,
                 predicted_y=y, exact=h)), sort_keys=True, indent=2))
