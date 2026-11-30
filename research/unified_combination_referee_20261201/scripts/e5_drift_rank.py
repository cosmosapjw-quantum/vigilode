#!/usr/bin/env python3
"""E5 (exploratory): how many directions does a stale factor miss?

Along the accepted steps of fresh RODAS5P at rtol 1e-6 a factor of `P = z_p I - J_P` is stored every
`age` accepted steps and used for the following ones. For every step the deviation
`E = I - M^{-1} W` of the preconditioned stage matrix from the identity is formed for two
preconditioners: the Cayley-relaxed stored factor (`M^{-1} = omega P^{-1}`) and the transported one
with two extra terms. Its singular values say what an iteration has to remove:
  norm         the Richardson contraction bound in the 2-norm;
  rank(tol)    the number of singular values above tol: a Krylov method that has these directions in
               its space is left with a deviation below tol, so a space shared by the eight stages of
               a step (same W, eight right-hand sides) needs about rank(tol) + 8 products instead of
               8 (rank(tol) + 1).
Output: per problem and age the median and the 90th percentile over steps. Exploratory; an emulation.
Usage: e5_drift_rank.py <out.json>
"""
import json
import sys

import numpy as np

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import problems as P
import rowlab as R

RTOL = 1e-6
AGES = [5, 20]
TOLS = [1e-1, 1e-2, 1e-3]
NAMES = ["hires", "orego", "robertson", "bruss1d_n100", "dense_relax_n300"]


def trajectory(p, tab):
    """Accepted (y, h) of the fresh policy, with the controller of rowlab.integrate."""
    st = R.Stepper(p.f, p.jac, p.n, tab, R.Policy(kind="fresh"), RTOL, RTOL * p.ascale)
    y, t = np.array(p.y0, float), 0.0
    h = R.initial_step(p.f, y, 0.0, p.t1, RTOL, RTOL * p.ascale)
    expo, out, last_rejected = 1.0 / (tab.est_order + 1), [], False
    while t < p.t1 and len(out) < 4000:
        h = min(h, p.t1 - t)
        st.begin_state(y)
        y_new, err_vec = st.attempt(y, h)
        sc = RTOL * p.ascale + RTOL * np.maximum(np.abs(y), np.abs(y_new))
        err = float(np.sqrt(np.mean((err_vec / sc) ** 2)))
        fac = 0.9 * max(err, 1e-12) ** (-expo)
        if err <= 1.0:
            out.append((y.copy(), h))
            t, y = t + h, y_new
            fac = min(6.0, max(0.2, fac))
            h *= min(1.0, fac) if last_rejected else fac
            last_rejected = False
        else:
            h *= min(0.9, max(0.2, fac))
            last_rejected = True
    return out


def deviation(W, Pinv, zp, z, terms):
    n = W.shape[0]
    omega, kappa = 2 * zp / (z + zp), (z - zp) / (z + zp)
    C = 2 * zp * Pinv - np.eye(n)
    M, term = Pinv.copy(), Pinv.copy()
    for _ in range(terms):
        term = -kappa * (C @ term)
        M = M + term
    return np.eye(n) - omega * (M @ W)


def main(out):
    tab = R.rodas5p()
    res = []
    for name in NAMES:
        p = P.ALL[name]()
        steps = trajectory(p, tab)
        I = np.eye(p.n)
        for age in AGES:
            rows = {0: [], 2: []}
            for k, (y, h) in enumerate(steps):
                z = 1.0 / (h * tab.gamma)
                if k % age == 0:
                    zp, Pinv = z, np.linalg.inv(z * I - p.jac(y))
                    continue                      # the step that stores the factor solves exactly
                W = z * I - p.jac(y)
                for terms in rows:
                    s = np.linalg.svd(deviation(W, Pinv, zp, z, terms), compute_uv=False)
                    rows[terms].append([s[0]] + [int(np.sum(s > tol)) for tol in TOLS]
                                       + [abs((z - zp) / (z + zp))])
            for terms, r in rows.items():
                a = np.array(r)
                q = lambda col, pct: float(np.percentile(a[:, col], pct))
                entry = dict(problem=name, n=p.n, accepted=len(steps), age=age, transport_terms=terms,
                             norm_median=q(0, 50), norm_p90=q(0, 90),
                             kappa_median=q(4, 50), kappa_p90=q(4, 90),
                             contracting_fraction=float(np.mean(a[:, 0] < 1.0)))
                for j, tol in enumerate(TOLS):
                    entry[f"rank_{tol:g}_median"] = q(1 + j, 50)
                    entry[f"rank_{tol:g}_p90"] = q(1 + j, 90)
                res.append(entry)
                print(f"{name:18s} n={p.n:4d} age={age:2d} terms={terms} |E| med={entry['norm_median']:.2e} "
                      f"p90={entry['norm_p90']:.2e} contracting={entry['contracting_fraction']:.2f} "
                      f"rank>0.1: {entry['rank_0.1_median']:.0f}/{entry['rank_0.1_p90']:.0f} "
                      f">1e-2: {entry['rank_0.01_median']:.0f}/{entry['rank_0.01_p90']:.0f} "
                      f">1e-3: {entry['rank_0.001_median']:.0f}/{entry['rank_0.001_p90']:.0f} "
                      f"kappa med={entry['kappa_median']:.2f}", flush=True)
    json.dump({"schema": "vigilode.uc20261201.e5-drift-rank.v1", "rtol": RTOL, "ages": AGES, "tols": TOLS,
               "status": "exploratory emulation", "rows": res}, open(out, "w"), indent=1)


if __name__ == "__main__":
    main(sys.argv[1])
