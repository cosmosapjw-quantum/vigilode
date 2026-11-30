#!/usr/bin/env python3
"""E4 (exploratory emulation): W5 tables with a frozen Jacobian and a held step.

Question raised by findings K1 and K2 of this run: a device that keeps the RODAS5P stage equations
exact with a stored factor needs 34 to 100 solves per attempt, and one factorization costs only 17 to
50 solves in every kernel configuration measured on this host. A W-method needs no iteration. With a
frozen matrix T and a step that is held while the controller's proposal stays inside a dead band, the
stage matrix does not change, so no factorization and no transport term is needed between changes.

Arms (controller, starting step and error norm of `rowlab.integrate` for all of them):
  rodas5p/fresh           protected method's linear algebra
  w5r13/fresh             VR3-C RADAU table, fresh Jacobian and LU per step
  w5r13/frozen-refactor   T frozen, LU redone whenever h changes, no dead band (as in E3)
  w5r13/held-refactor     the same with the dead band [0.9, 1.6): h changes only by a rejection or by
                          a proposed growth of at least 1.6
  w5d6/held-refactor      the 16-stage D6 table of VR3-D with the same policy
  w5d6/held-transport     D6, T frozen, one LU per refresh of T, Cayley transport for the rare other h
  scipy BDF / Radau / LSODA

Predictions written before the run:
  P1  on the parabolic and dense problems the held arms use at most 0.25 factorizations and at most 18
      stored-factor solves per accepted step;
  P2  there, at matched end-point error, their accepted steps are at most 1.5 times rodas5p/fresh;
  P3  on Robertson and HIRES they need at least 5 times the steps of rodas5p/fresh (order reduction of
      the W5 tables on very stiff nonlinear problems, seen in E3).
The numbers are an emulation. They are predictions for a native node, not evidence about the library.
Usage: e4_held_step.py <out.json> [problem ...]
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
BAND = (0.9, 1.6)
ARMS = {
    "rodas5p/fresh": (R.rodas5p, R.Policy(kind="fresh")),
    "w5r13/fresh": (R.w5_radau13, R.Policy(kind="fresh")),
    "w5r13/frozen-refactor": (R.w5_radau13, R.Policy(kind="frozen", factor="refactor", max_age=50)),
    "w5r13/held-refactor": (R.w5_radau13, R.Policy(kind="frozen", factor="refactor", max_age=50,
                                                   deadband=BAND)),
    "w5d6/held-refactor": (R.w5_d6, R.Policy(kind="frozen", factor="refactor", max_age=50, deadband=BAND)),
    "w5d6/held-transport": (R.w5_d6, R.Policy(kind="frozen", factor="transport", max_age=50,
                                              deadband=BAND)),
}
DEFAULT = ["bruss1d_n100", "bruss1d_n400", "dense_relax_n300", "adr_osc_n200", "hires", "robertson"]


def reference(p):
    fun = lambda t, y: p.f(y)
    jac = lambda t, y: p.jac(y)
    a = si.solve_ivp(fun, (0, p.t1), p.y0, method="Radau", jac=jac, rtol=1e-12, atol=1e-12 * p.ascale)
    b = si.solve_ivp(fun, (0, p.t1), p.y0, method="BDF", jac=jac, rtol=1e-11, atol=1e-11 * p.ascale)
    ya, yb = a.y[:, -1], b.y[:, -1]
    return ya, float(np.max(np.abs(ya - yb) / (p.ascale + np.abs(ya)))), bool(a.success and b.success)


def run_problem(name):
    p = P.ALL[name]()
    t0 = time.time()
    ref, proxy, ok = reference(p)
    err = lambda y: float(np.max(np.abs(y - ref) / (p.ascale + np.abs(ref))))
    rows = []
    for arm, (mk, pol) in ARMS.items():
        tab = mk()
        for rtol in RTOLS:
            t, y, w = R.integrate(p.f, p.jac, p.y0, 0.0, p.t1, rtol, rtol * p.ascale, tab, pol)
            done = bool(t >= p.t1) and not w.failed and bool(np.all(np.isfinite(y)))
            rows.append(dict(problem=name, n=p.n, arm=arm, rtol=rtol, completed=done,
                             error=err(y) if done else None, stages=tab.stages, **w.as_dict()))
    fun = lambda t, y: p.f(y)
    jac = lambda t, y: p.jac(y)
    for method in ["BDF", "Radau", "LSODA"]:
        for rtol in RTOLS:
            s = si.solve_ivp(fun, (0, p.t1), p.y0, method=method, jac=jac, rtol=rtol, atol=rtol * p.ascale)
            rows.append(dict(problem=name, n=p.n, arm="scipy/" + method, rtol=rtol, completed=bool(s.success),
                             error=err(s.y[:, -1]) if s.success else None, nfev=int(s.nfev),
                             njev=int(s.njev), nlu=int(s.nlu), accepted=int(len(s.t) - 1)))
    return dict(problem=name, n=p.n, banded=p.banded, reference_proxy=proxy, reference_ok=ok,
                seconds=time.time() - t0, rows=rows)


if __name__ == "__main__":
    out = sys.argv[1]
    names = sys.argv[2:] or DEFAULT
    res = []
    with ProcessPoolExecutor(max_workers=2) as ex:
        for r in ex.map(run_problem, names):
            res.append(r)
            with open(out, "w") as fh:
                json.dump({"schema": "vigilode.uc20261201.e4-held-step.v1", "rtols": RTOLS,
                           "deadband": BAND, "status": "exploratory emulation", "problems": res}, fh, indent=1)
            print(r["problem"], "n=", r["n"], "ref proxy %.2e" % r["reference_proxy"],
                  "%.1fs" % r["seconds"], flush=True)
