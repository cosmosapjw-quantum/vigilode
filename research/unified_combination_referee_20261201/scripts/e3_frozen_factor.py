#!/usr/bin/env python3
"""E3: work-precision by counters of factor-reuse policies (never-combined pairs of UC-R2).

Arms (one adaptive controller, one starting-step rule for every one-step arm):
  rodas5p/fresh              the protected method's linear algebra (Jacobian + LU per step)
  rodas5p/frozen             RODAS5P with a frozen Jacobian (expected: order loss; control arm)
  rodas5p/lagged-unit        fresh J, stored LU as Richardson preconditioner, omega = 1
  rodas5p/lagged-cayley      the same with omega = 2 z_p/(z + z_p)
  rodas5p/jf-lagged-*        Jacobian assembled only at a refresh; J v by a directional
                             difference of f (unit, cayley, cayley + 2 transport terms)
  w5r13/fresh                frozen W5(4) RADAU table of VR3-C with a fresh Jacobian per step
  w5r13/frozen-refactor      T frozen, LU redone when the step changes
  w5r13/frozen-transport     T frozen, one LU per refresh, Cayley series for other steps
  w5r13/frozen-transport-db  the same with a step dead band [1, 1.3)
  w5d6/frozen-transport      the 16-stage D6 table of VR3-D, frozen with transport
  scipy BDF / Radau / LSODA  external counters (nfev, njev, nlu), analytic Jacobian

Output: one row per (problem, arm, rtol) with the end-point error against a tight Radau
reference (and the reference's own cross-check), and every counter. No timing authority.
Usage: e3_frozen_factor.py <out.json> [problem ...]
"""
import json
import sys
import time
from concurrent.futures import ProcessPoolExecutor

import numpy as np
import scipy.integrate as si

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import problems as P
import rowlab as R

RTOLS = [1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]

CORE = {
    "rodas5p/fresh": (R.rodas5p, R.Policy(kind="fresh")),
    "rodas5p/lagged-unit": (R.rodas5p, R.Policy(kind="lagged", relaxation="unit", max_age=50)),
    "rodas5p/lagged-cayley": (R.rodas5p, R.Policy(kind="lagged", relaxation="cayley", max_age=50)),
    "rodas5p/jf-lagged-unit": (R.rodas5p, R.Policy(kind="lagged-jf", relaxation="unit", max_age=50)),
    "rodas5p/jf-lagged-cayley": (R.rodas5p, R.Policy(kind="lagged-jf", relaxation="cayley", max_age=50)),
    "rodas5p/jf-lagged-transport2": (R.rodas5p, R.Policy(kind="lagged-jf", relaxation="cayley", max_age=50,
                                                           precond_terms=2)),
    "w5r13/fresh": (R.w5_radau13, R.Policy(kind="fresh")),
}
FROZEN = {
    "rodas5p/frozen": (R.rodas5p, R.Policy(kind="frozen", factor="refactor", max_age=20)),
    "w5r13/frozen-refactor": (R.w5_radau13, R.Policy(kind="frozen", factor="refactor", max_age=50)),
    "w5r13/frozen-transport": (R.w5_radau13, R.Policy(kind="frozen", factor="transport", max_age=50)),
    "w5r13/frozen-transport-db": (R.w5_radau13, R.Policy(kind="frozen", factor="transport", max_age=50,
                                                         deadband=(1.0, 1.3))),
    "w5d6/frozen-transport": (R.w5_d6, R.Policy(kind="frozen", factor="transport", max_age=50)),
}
# The frozen-T arms are run only where their step counts stay within the attempt cap.
FROZEN_PROBLEMS = {"robertson", "hires", "orego", "bruss1d_n100"}


def reference(p):
    fun = lambda t, y: p.f(y)
    jac = lambda t, y: p.jac(y)
    a = si.solve_ivp(fun, (0, p.t1), p.y0, method="Radau", jac=jac, rtol=1e-12, atol=1e-12 * p.ascale)
    b = si.solve_ivp(fun, (0, p.t1), p.y0, method="BDF", jac=jac, rtol=1e-11, atol=1e-11 * p.ascale)
    ya, yb = a.y[:, -1], b.y[:, -1]
    proxy = float(np.max(np.abs(ya - yb) / (p.ascale + np.abs(ya))))
    return ya, proxy, bool(a.success and b.success)


def run_problem(name):
    p = P.ALL[name]()
    t0 = time.time()
    ref, proxy, ok = reference(p)
    rows = []
    err = lambda y: float(np.max(np.abs(y - ref) / (p.ascale + np.abs(ref))))
    arms = dict(CORE)
    if name in FROZEN_PROBLEMS:
        arms.update(FROZEN)
    for arm, (mk, pol) in arms.items():
        tab = mk()
        for rtol in RTOLS:
            t, y, w = R.integrate(p.f, p.jac, p.y0, 0.0, p.t1, rtol, rtol * p.ascale, tab, pol)
            done = bool(t >= p.t1) and not w.failed and bool(np.all(np.isfinite(y)))
            rows.append(dict(problem=name, n=p.n, arm=arm, rtol=rtol, completed=done,
                             error=err(y) if done else None, stages=tab.stages,
                             levels=len(tab.levels), **w.as_dict()))
    fun = lambda t, y: p.f(y)
    jac = lambda t, y: p.jac(y)
    for method in ["BDF", "Radau", "LSODA"]:
        for rtol in RTOLS:
            s = si.solve_ivp(fun, (0, p.t1), p.y0, method=method, jac=jac, rtol=rtol, atol=rtol * p.ascale)
            rows.append(dict(problem=name, n=p.n, arm="scipy/" + method, rtol=rtol, completed=bool(s.success),
                             error=err(s.y[:, -1]) if s.success else None, nfev=int(s.nfev),
                             njev=int(s.njev), nlu=int(s.nlu), accepted=int(len(s.t) - 1)))
    return dict(problem=name, n=p.n, banded=p.banded, note=p.note, ascale=p.ascale, t1=p.t1,
                reference_proxy=proxy, reference_ok=ok, seconds=time.time() - t0, rows=rows)


if __name__ == "__main__":
    out = sys.argv[1]
    names = sys.argv[2:] or list(P.ALL)
    u = {t().name: R.check_u_form(t()) for t in (R.w5_radau13, R.w5_d6)}
    res = []
    with ProcessPoolExecutor(max_workers=2) as ex:
        for r in ex.map(run_problem, names):
            res.append(r)
            # Rewritten after every problem: a late failure does not lose the finished ones.
            with open(out, "w") as fh:
                json.dump({"schema": "vigilode.uc20261201.e3-frozen-factor.v1", "rtols": RTOLS,
                           "u_form_vs_k_form_max_abs": u, "problems": res}, fh, indent=1)
            print(r["problem"], "n=", r["n"], "ref proxy %.2e" % r["reference_proxy"],
                  "%.1fs" % r["seconds"], flush=True)
