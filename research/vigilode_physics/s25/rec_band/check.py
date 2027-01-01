"""Independent S25 REC reference and measured work comparison.

python3 check.py /path/to/rec_full_epoch_ionization_table_v2.json RUN_DIRECTORY
RUN_DIRECTORY must contain the three new CSV files from physics_s25 rec-band.
"""
import csv
import hashlib
import json
import math
from pathlib import Path
import platform
import statistics
import sys
from collections import defaultdict

import numpy as np
from numpy.polynomial.legendre import leggauss
import scipy
from scipy.integrate import solve_ivp
from scipy.interpolate import PchipInterpolator
from scipy.special import lpmv

REC_SHA = "c8f397c2ccfdd7901db71f60ecb1a835c85e8a803463107827dc38fb6e2c230e"
CASES = {"flrw": (0.001, 0.), "flrw_short": (0.003, 0.),
         "reversal": (0.001, 0.01), "collision": (0., 0.)}
SIGMA_C = 6.6524587321e-29 * 299792458.
MPC_LIGHT_SECONDS = 3.085677581491367e22 / 299792458.
TARGET = 1e-8


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def write(path, rows):
    with path.open("w", newline="") as f:
        w = csv.DictWriter(f, rows[0].keys(), lineterminator="\n")
        w.writeheader()
        w.writerows(rows)


class History:
    def __init__(self, path):
        assert sha(path) == REC_SHA
        raw = json.loads(path.read_bytes())
        f = raw["fields"]
        assert raw["clock"]["kind"] == "efold_normal"
        assert f["interpolation"] == "monotone_pchip"
        self.n = np.array(f["coordinate"])
        assert len(self.n) == 126 and np.all(np.diff(self.n) > 0)
        self.a0 = raw["clock"]["a_ref"]
        assert np.max(abs(self.a0 * np.exp(self.n) * (1 + np.array(f["z"])) - 1)) < 1e-14
        self.fields = PchipInterpolator(self.n, np.array([
            f["x_e"], f["n_h_proper_m3"], f["H_s_inv"]]), axis=1, extrapolate=False)
        self.grid = np.unique(np.r_[self.n, (self.n[1:] + self.n[:-1]) / 2,
            np.array([.01, .03, .1, .2, .5, .75, 1., 1.5, 2., 3., 4., 6., 8.,
                      10., 15., 20., 30., 50., 100.]) / self.rate(0.)])
        assert len(self.grid) == 270

    def rate(self, t):
        xe, nh, h = self.fields(t)
        return xe * nh * SIGMA_C / h

    def optical(self, count):
        x, w = leggauss(count)
        t, dt = self.grid, np.diff(self.grid)
        mid = 0.5 * (t[:-1] + t[1:])
        return np.r_[0., np.cumsum(dt * 0.5 * (self.rate(mid[:, None] + dt[:, None] * x / 2) @ w))]

    def coeff(self, case, n):
        k, shear = CASES[case]
        xe, nh, h = self.fields(n)
        dx, dn, dh = self.fields(n, 1)
        nu = xe * nh * SIGMA_C / h
        k0 = k / (MPC_LIGHT_SECONDS * self.a0 * np.exp(n + shear * np.sin(2 * n) / 2) * h)
        s = shear * np.cos(2 * n)
        return np.array([k0, s, nu, -k0 * (1. + s + dh / h),
                         -2 * shear * np.sin(2 * n), nu * (dx / xe + dn / nh - dh / h)])


def matrices(l):
    # Direct angular quadrature of the original operators. No Rust matrix input.
    x, w = leggauss(64)
    c = np.diag(np.r_[0., -np.ones(2*l-1)])
    g = np.zeros(2*l)
    g[2], g[l+1] = 1., -np.sqrt(6.)
    c += np.outer(g, g)/10.
    b, s = np.zeros_like(c), np.zeros_like(c)
    for m, sl in [(0, slice(0, l+1)), (2, slice(l+1, 2*l))]:
        j = np.arange(m, l+1)
        norms = np.array([math.sqrt((2*i+1)*math.factorial(i-m)/math.factorial(i+m))
                          for i in range(m, l+1)])[:, None]
        basis = norms*lpmv(m, j[:, None], x)
        prev = norms*lpmv(m, np.maximum(j-1, m)[:, None], x)
        prev[0] = 0.
        d = -j[:, None]*x*basis + (j[:, None]+m)*prev
        phase = 1j ** (j[:, None]-j[None, :])
        b[sl, sl] = (-1j*phase*((basis*(w/2)) @ (basis*x).T)).real
        s[sl, sl] = (phase*((basis*(w/2)) @ ((2-6*x*x)*basis + 1.5*x*d).T)).real
    s[np.abs(s) < 5e-13] = 0.
    b[np.abs(b) < 5e-13] = 0.
    assert np.max(abs(b+b.T)) < 1e-13
    return c, b, s


def reference(hist, case, l, method):
    c, b, s = matrices(l)
    k, shear = CASES[case]
    def operator(n):
        xe, nh, h = hist.fields(n)
        a = hist.a0 * math.exp(n + shear * math.sin(2*n) / 2.)
        return (xe * nh * SIGMA_C / h) * c + (k / (MPC_LIGHT_SECONDS*a*h)) * b + shear*math.cos(2*n)*s
    y = np.zeros(2*l)
    y[0], y[2] = 1., -0.5/math.sqrt(5.)
    t = hist.grid
    if method == "analytic":
        assert case == "collision"
        idx = [2, l+1]
        v = np.array([1., -np.sqrt(6.)])
        proj = (v @ y[idx])*v/7
        tau = hist.optical(24)[:, None]
        rows = np.zeros((len(t), len(y)))
        rows[:, 0] = 1.
        rows[:, idx] = np.exp(-tau)*(y[idx]-proj) + np.exp(-.3*tau)*proj
        return rows
    opts = dict(jac=lambda n, _: operator(n)) if method == "Radau" else {}
    result = [y]
    # Restart independently at every table knot to avoid crossing jumps in second derivatives.
    for a, z in zip(hist.n[:-1], hist.n[1:]):
        times = t[(t > a) & (t <= z)]
        sol = solve_ivp(lambda n, v: operator(n) @ v, [a, z], result[-1],
                        method=method, t_eval=times, rtol=2e-12, atol=2e-15, **opts)
        assert sol.success and np.array_equal(sol.t, times) and times[-1] == z
        result.extend(sol.y.T)
    return np.array(result)


def main(tab, run):
    hist = History(tab)
    tau = hist.optical(24)
    tau_gap = float(np.max(abs(tau - hist.optical(12))))
    assert tau_gap < 1e-10
    coeff = read(run/"coeff.csv")
    assert len(coeff) == len(CASES)*len(hist.grid)
    coefficient_gap = 0.
    for name in CASES:
        vals = np.array([[float(r[k]) for k in ("n", "k", "shear", "nu", "dk", "dshear", "dnu")]
                         for r in coeff if r["case"] == name]).T
        assert np.max(abs(vals[0] - hist.grid)) < 1e-14
        gap = np.max(abs(vals[1:] - hist.coeff(name, vals[0]))/(1+abs(vals[1:])))
        coefficient_gap = max(coefficient_gap, float(gap))
        assert gap < 1e-11
    timing = defaultdict(list)
    for row in read(run/"time.csv"):
        key = (row["case"], int(row["l"]), int(row["p"]), row["arm"])
        assert int(row["rep"]) == len(timing[key]) and row["ok"] == "true"
        assert int(row["first"]) == (len(timing[key]) + int(row["arm"] == "band")) % 2
        timing[key].append(row)
    trajectory = defaultdict(list)
    with (run/"traj.csv").open() as f:
        rows = csv.reader(f)
        next(rows)
        for case, l, p, arm, n, *state in rows:
            assert len(state) == 2*int(l)
            trajectory[case, int(l), int(p), arm].append([float(n), *map(float, state)])
    assert len(trajectory) == len(timing) == 64 and set(trajectory) == set(timing)
    checks, scores, pairs = [], [], []
    for case in CASES:
        for l in (14, 32):
            rad = reference(hist, case, l, "Radau")
            dop = reference(hist, case, l, "DOP853")
            exact = reference(hist, case, l, "analytic") if case == "collision" else None
            ref = rad if exact is None else exact
            gap = float(np.max(abs(rad-dop)))
            assert gap < 5e-11
            analytic = None if exact is None else float(np.max(abs(rad-exact)))
            assert analytic is None or analytic < 5e-11
            checks.append(dict(case=case, l=l, radau_dop853=gap, radau_exact=analytic))
            print(checks[-1], flush=True)
            by_arm = defaultdict(list)
            for p in (6, 7, 8, 9):
                for arm in ("mf", "band"):
                    key = case, l, p, arm
                    seq = timing[key]
                    assert len(seq) == 9
                    raw = np.asarray(trajectory[key])
                    assert np.isfinite(raw).all() and np.max(abs(raw[:, 0]-hist.grid)) < 1e-14
                    diff = abs(raw[:, 1:]-ref)
                    im, jm = np.unravel_index(np.argmax(diff), diff.shape)
                    assert case != "collision" or np.max(diff[:, 0]) == 0.
                    ns = [int(v["ns"]) for v in seq[1:]]
                    costs = {}
                    for k in ("accepted", "rejected", "iterations", "solves", "rhs", "jvp", "clipped"):
                        assert len({r[k] for r in seq}) == 1
                        costs[k] = int(seq[0][k])
                    item = dict(case=case, l=l, p=p, arm=arm, error=float(diff.max()),
                                endpoint=float(diff[-1].max()), I0=float(diff[:, 0].max()),
                                layer=float(diff[hist.grid <= 100/hist.rate(0.)].max()),
                                N_max=float(hist.grid[im]), component=int(jm),
                                us=statistics.median(ns)/1000, **costs)
                    scores.append(item)
                    if item["error"] <= TARGET:
                        by_arm[arm].append(item)
            best = {a: min(by_arm[a], key=lambda r: r["us"]) for a in ("mf", "band")}
            r = dict(case=case, l=l, target=TARGET)
            for a in best:
                for col in ("p", "error", "us", "accepted", "rejected"):
                    r[a+"_"+col] = best[a][col]
            r["speedup"] = r["mf_us"]/r["band_us"]
            if r["mf_p"] == r["band_p"]:
                a, b = (timing[case, l, r["mf_p"], arm][1:] for arm in ("mf", "band"))
                ratios = [int(x["ns"])/int(y["ns"]) for x, y in zip(a, b)]
                r.update(wins=sum(x > 1 for x in ratios), min_ratio=min(ratios),
                         median_ratio=statistics.median(ratios), max_ratio=max(ratios))
            else:
                r.update(wins=None, min_ratio=None, median_ratio=None, max_ratio=None)
            pairs.append(r)
    write(run/"scores.csv", scores)
    write(run/"matches.csv", pairs)
    write(run/"references.csv", checks)
    data = dict(table_sha256=sha(tab), input_sha256={k: sha(run/k) for k in
        ["time.csv", "traj.csv", "coeff.csv"]}, tau=float(tau[-1]), optical_depth_gap=tau_gap,
        max_scaled_coeff_gap=coefficient_gap, python=platform.python_version(),
        scipy=scipy.__version__, numpy=np.__version__, measured_calls=sum(len(x) for x in timing.values()),
        sampled_times=len(hist.grid), configurations=len(scores))
    (run/"witness.json").write_text(json.dumps(data, indent=2) + "\n")
    print(json.dumps(data, indent=2), flush=True)
    for r in pairs:
        print(r, flush=True)


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
