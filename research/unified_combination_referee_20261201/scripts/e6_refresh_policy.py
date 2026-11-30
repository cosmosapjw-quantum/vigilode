#!/usr/bin/env python3
"""E6 (exploratory emulation): a refresh rule that counts solves, not factorizations.

B1's rule keeps a stored factor until a stage needs a seventh Richardson iteration or the measured
contraction exceeds 0.5. That minimizes factorizations, the quantity B1's gate counts, and it maximizes
the iterations per stage. Finding K1/K2 of this run: one factorization costs 17 to 50 solves on this
host, so the stored factor should be dropped much earlier.

Arms: RODAS5P stage equations, fresh Jacobian, Cayley-relaxed stored factor (no transport terms), with
(q_max, max_iter) = (0.5, 6) [B1], (0.25, 3), (0.1, 2), (0.05, 1); and the fresh policy.
For every arm: per attempt the stored-factor solves s, the Jacobian products m and the factorizations
phi, the accepted steps and the end-point error against the fresh run, and the predicted cost ratio
    (s + m * (M/S) + phi * (F/S)) / (8 + F/S)
for the kernel triples measured on this host (UC_N3_LOCAL, UC_K2):
    dense n=600   F/S = 34, M/S = 1      sparse 2D   F/S = 18, M/S = 0.06
    sparse 3D     F/S = 48, M/S = 0.01   flop model  F/S = 200, M/S = 1 (dense n = 600 by operation count)
The Jacobian evaluation and the right-hand sides are the same in both arms and are left out.
Usage: e6_refresh_policy.py <out.json>
"""
import json
import sys

import numpy as np

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import problems as P
import rowlab as R

RULES = [(0.5, 6), (0.25, 3), (0.1, 2), (0.05, 1)]
KERNELS = {"dense600": (34.0, 1.0), "sparse2d": (18.0, 0.06), "sparse3d": (48.0, 0.01),
           "flops_dense600": (200.0, 1.0)}
NAMES = ["hires", "orego", "bruss1d_n100", "dense_relax_n300"]
RTOLS = [1e-6, 1e-8]


def main(out):
    tab = R.rodas5p()
    rows = []
    for name in NAMES:
        p = P.ALL[name]()
        for rtol in RTOLS:
            tf, yf, wf = R.integrate(p.f, p.jac, p.y0, 0.0, p.t1, rtol, rtol * p.ascale, tab,
                                     R.Policy(kind="fresh"))
            for q_max, max_iter in RULES:
                pol = R.Policy(kind="lagged", relaxation="cayley", max_age=10 ** 9, q_max=q_max,
                               max_iter=max_iter)
                t, y, w = R.integrate(p.f, p.jac, p.y0, 0.0, p.t1, rtol, rtol * p.ascale, tab, pol)
                done = bool(t >= p.t1) and not w.failed
                att = w.accepted + w.rejected
                s, m, phi = w.nsolve / att, w.nmatvec / att, w.nlu / att
                row = dict(problem=name, n=p.n, rtol=rtol, q_max=q_max, max_iter=max_iter, completed=done,
                           accepted=w.accepted, accepted_fresh=wf.accepted, attempts=att,
                           solves_per_attempt=s, products_per_attempt=m, factorizations_per_attempt=phi,
                           difference_to_fresh=float(np.max(np.abs(y - yf) / (p.ascale + np.abs(yf)))),
                           predicted_cost_ratio={k: (s + m * ms + phi * fs) / (8 + fs)
                                                 for k, (fs, ms) in KERNELS.items()})
                rows.append(row)
                c = row["predicted_cost_ratio"]
                print(f"{name:18s} rtol={rtol:.0e} q={q_max:4.2f} it={max_iter} acc={w.accepted:5d}/{wf.accepted:5d} "
                      f"s={s:5.1f} m={m:5.1f} phi={phi:4.2f} diff={row['difference_to_fresh']:.1e} | "
                      + " ".join(f"{k}={v:4.2f}" for k, v in c.items()), flush=True)
    json.dump({"schema": "vigilode.uc20261201.e6-refresh-policy.v1", "status": "exploratory emulation",
               "kernels_F_over_S_and_M_over_S": KERNELS, "rows": rows}, open(out, "w"), indent=1)


if __name__ == "__main__":
    main(sys.argv[1])
