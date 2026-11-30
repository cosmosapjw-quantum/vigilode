#!/usr/bin/env python3
"""E7 (exploratory emulation): a W-method with a stale-step factor needs no transport at all.

For a W-method the stage matrix is `z I - T` with an arbitrary matrix `T`. The stored factor of
`z_p I - T` equals `1/c` times the factor of `z I - c T`, `c = z/z_p = h_p/h`. So a stored solve scaled by
`z_p/z` is exactly a stage solve of the W-method with the matrix `c T`: the order conditions hold, no
factorization is needed when the step changes and no extra solve is spent. What is not known in advance
is the price in accuracy and stability of `c != 1` (the stiff components see `c h J`).

Arms: the frozen W5 tables of VR3 with the factor mode `scaled` (rowlab.Policy.factor), with and without
the step dead band [0.9, 1.6); a refactorization is forced when |kappa| = |h - h_p|/(h + h_p) > 0.5.
RODAS5P with the same mode is a control: it is not a W-method (W-order 2, finding of E3).

Predictions written before the run:
  P1  at most 0.12 factorizations and exactly `stages` stored solves per attempt;
  P2  on the Brusselator the accepted steps are at most 1.5 times rodas5p/fresh at matched error 1e-6;
  P3  on dense_relax_n300, HIRES and Robertson they are at least 4 times rodas5p/fresh.
Emulation; predictions for a native node, not evidence about the library.
Usage: e7_stale_scaled_w.py <out.json> [problem ...]
"""
import json
import sys
import time
from concurrent.futures import ProcessPoolExecutor

import numpy as np

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import e4_held_step as E4
import problems as P
import rowlab as R

BAND = (0.9, 1.6)
ARMS = {
    "rodas5p/fresh": (R.rodas5p, R.Policy(kind="fresh")),
    "w5d6/frozen-scaled": (R.w5_d6, R.Policy(kind="frozen", factor="scaled", max_age=50)),
    "w5d6/held-scaled": (R.w5_d6, R.Policy(kind="frozen", factor="scaled", max_age=50, deadband=BAND)),
    "w5r13/frozen-scaled": (R.w5_radau13, R.Policy(kind="frozen", factor="scaled", max_age=50)),
    "w5r13/held-scaled": (R.w5_radau13, R.Policy(kind="frozen", factor="scaled", max_age=50,
                                                 deadband=BAND)),
    "rodas5p/frozen-scaled": (R.rodas5p, R.Policy(kind="frozen", factor="scaled", max_age=50)),
}


def run_problem(name):
    p = P.ALL[name]()
    t0 = time.time()
    ref, proxy, ok = E4.reference(p)
    err = lambda y: float(np.max(np.abs(y - ref) / (p.ascale + np.abs(ref))))
    rows = []
    for arm, (mk, pol) in ARMS.items():
        tab = mk()
        for rtol in E4.RTOLS:
            t, y, w = R.integrate(p.f, p.jac, p.y0, 0.0, p.t1, rtol, rtol * p.ascale, tab, pol)
            done = bool(t >= p.t1) and not w.failed and bool(np.all(np.isfinite(y)))
            rows.append(dict(problem=name, n=p.n, arm=arm, rtol=rtol, completed=done,
                             error=err(y) if done else None, stages=tab.stages, **w.as_dict()))
    return dict(problem=name, n=p.n, reference_proxy=proxy, reference_ok=ok, seconds=time.time() - t0,
                rows=rows)


if __name__ == "__main__":
    out = sys.argv[1]
    names = sys.argv[2:] or E4.DEFAULT
    res = []
    with ProcessPoolExecutor(max_workers=1) as ex:
        for r in ex.map(run_problem, names):
            res.append(r)
            with open(out, "w") as fh:
                json.dump({"schema": "vigilode.uc20261201.e7-stale-scaled-w.v1", "rtols": E4.RTOLS,
                           "deadband": BAND, "status": "exploratory emulation", "problems": res}, fh, indent=1)
            print(r["problem"], "n=", r["n"], "%.1fs" % r["seconds"], flush=True)
