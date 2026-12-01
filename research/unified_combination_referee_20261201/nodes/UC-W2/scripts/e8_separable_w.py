#!/usr/bin/env python3
"""E8 (emulation, node UC-W2): the D6 W-method with a separable matrix on the UC-C5 grid problem.

The stage matrix is z I - T with T the constant-coefficient Dirichlet Laplacian plus a constant rate,
inverted exactly by sine transforms whatever z: no Jacobian, no factorization. The baseline is RODAS5P
with the exact Jacobian and a sparse LU. Both run the controller of the native drivers (factor 0.2 to 5,
safety 0.9, exponent 1/5, scale atol + rtol max(|y|, |y_new|), h0 = 1e-6, atol = 1e-3 rtol).
Emulation: predictions for planning, not evidence about the library.

Usage: e8_separable_w.py baseline <dim> <m>            (RODAS5P only, for the check against native counts)
       e8_separable_w.py run <out.jsonl> <dim> <m> <contrast ...>   ("uc5" is the unscaled coefficient)
"""
import json
import math
import pathlib
import sys
import time

import numpy as np
import scipy.sparse as sp
import scipy.sparse.linalg as sl
from scipy.fft import dstn, idstn

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "scripts"))
import rowlab as R

D, RHO, T1 = 0.3, 4.0, 0.5
LADDER = [10 ** (-0.5 * k) for k in range(8, 17)]
MAX_ATTEMPTS = 3000
LAST_SWEEP = {"W5-D6-16": (slice(10, 13), slice(13, 16))}


class Grid:
    def __init__(self, dim, m, contrast):
        self.dim, self.m, self.n = dim, m, m ** dim
        h = 1.0 / (m + 1)
        g = (np.arange(m) + 1) * h
        if dim == 2:
            y, x = np.meshgrid(g, g, indexing="ij")
            z = np.zeros_like(x)
        else:
            z, y, x = np.meshgrid(g, g, g, indexing="ij")
        phi = np.sin(3 * x + 2 * y * y + z) * np.cos(1 + x * y - z)
        if contrast == "uc5":
            a = 1 + 0.5 * phi
        else:
            # affine to a mean level 1 with max/min equal to the contrast
            hat = 2 * (phi - phi.min()) / (phi.max() - phi.min()) - 1
            a = 1 + (contrast - 1) / (contrast + 1) * hat
        self.a, self.s = a, D / (h * h)
        idx = np.arange(self.n).reshape((m,) * dim)
        rows, cols, vals, diag = [], [], [], np.zeros(self.n)
        for axis in range(dim):
            lo = [slice(None)] * dim
            hi = [slice(None)] * dim
            lo[axis], hi[axis] = slice(0, -1), slice(1, None)
            i, j = idx[tuple(lo)].ravel(), idx[tuple(hi)].ravel()
            f = (self.s * 0.5 * (a[tuple(lo)] + a[tuple(hi)])).ravel()
            rows += [i, j]
            cols += [j, i]
            vals += [f, f]
            np.add.at(diag, i, f)
            np.add.at(diag, j, f)
            for end in (0, -1):
                face = [slice(None)] * dim
                face[axis] = end
                np.add.at(diag, idx[tuple(face)].ravel(), (self.s * a[tuple(face)]).ravel())
        self.L = (sp.csr_matrix((np.concatenate(vals), (np.concatenate(rows), np.concatenate(cols))),
                                (self.n, self.n)) - sp.diags(diag)).tocsr()
        k = np.arange(1, m + 1)
        lam = 4 * np.sin(np.pi * k / 2 / (m + 1)) ** 2

        self.lam = sum(lam.reshape([-1 if e == d else 1 for e in range(dim)]) for d in range(dim))
        bump = np.sin(np.pi * x) * np.sin(np.pi * y) * (np.sin(np.pi * z) if dim == 3 else 1.0)
        self.y0 = (0.1 + bump).ravel()

    def f(self, u):
        return self.L @ u + RHO * u * (1 - u)

    def jac(self, u):
        return self.L + sp.diags(RHO * (1 - 2 * u))

    def separable(self, z, level, rate):
        """x -> (z I - T)^-1 x for T = level Laplacian + rate."""
        d = z - rate + self.s * level * self.lam
        shape = (self.m,) * self.dim
        return lambda v: idstn(dstn(v.reshape(shape), 1) / d, 1).ravel()


def integrate(grid, tab, rtol, mode, level=None, guard=True):
    """mode 'lu': T = J(y_n), sparse LU per attempt. mode 'sep': T separable, the rate rho(1-2 mean(y_n))."""
    atol, n = 1e-3 * rtol, grid.n
    y, t, h = grid.y0.copy(), 0.0, 1e-6
    A, C, b, e = tab.A, tab.C, tab.b, tab.e
    acc = rej = 0
    U = np.zeros((tab.stages, n))
    while t < T1 and acc + rej < MAX_ATTEMPTS:
        h = min(h, T1 - t)
        if h < 1e-13:
            break
        z = 1.0 / (h * tab.gamma)
        if mode == "lu":
            lu = sl.splu((z * sp.eye(n) - grid.jac(y)).tocsc())
            solve = lu.solve
        else:
            solve = grid.separable(z, level, RHO * (1 - 2 * float(y.mean())))
        ok = True
        with np.errstate(all="ignore"):
            for i in range(tab.stages):
                Y = y + A[i, :i] @ U[:i] if i else y
                rhs = grid.f(Y)
                if i:
                    rhs = rhs + (C[i, :i] @ U[:i]) / h
                if not np.all(np.isfinite(rhs)):
                    ok = False
                    break
                U[i] = solve(rhs)
            err = math.inf
            if ok:
                y_new = y + b @ U
                sc = atol + rtol * np.maximum(np.abs(y), np.abs(y_new))
                err = float(np.sqrt(np.mean(((e @ U) / sc) ** 2)))
                if guard and tab.name in LAST_SWEEP:
                    src, dst = LAST_SWEEP[tab.name]
                    err = max(err, float(np.sqrt(np.mean(((e[src] @ U[dst]) / sc) ** 2))))
                if not np.all(np.isfinite(y_new)) or not math.isfinite(err):
                    err = math.inf
        fac = 0.2 if math.isinf(err) else min(5.0, max(0.2, 0.9 * max(err, 1e-16) ** -0.2))
        if err <= 1.0:
            acc, t, y = acc + 1, t + h, y_new
            h *= fac
        else:
            rej += 1
            h *= min(0.9, fac)
    return (y if t >= T1 else None), acc, rej


def main():
    if sys.argv[1] == "baseline":
        grid = Grid(int(sys.argv[2]), int(sys.argv[3]), "uc5")
        print("contrast", grid.a.max() / grid.a.min(), "mean", grid.a.mean())
        for rtol in (1e-4, 1e-6):
            _, acc, rej = integrate(grid, R.rodas5p(), rtol, "lu")
            print("rodas5p", rtol, acc, rej)
        return
    out, dim, m = sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    d6, rad, ros = R.w5_d6(), R.w5_radau13(), R.rodas5p()
    with open(out, "a") as fh:
        for word in sys.argv[5:]:
            grid = Grid(dim, m, word if word == "uc5" else float(word))
            ref, _, _ = integrate(grid, ros, 1e-10, "lu")
            err = lambda y: None if y is None else float(np.max(np.abs(y - ref) / (1e-3 + np.abs(ref))))
            mean, top = float(grid.a.mean()), float(grid.a.max())
            arms = {"rodas5p": lambda r: integrate(grid, ros, r, "lu"),
                    "d6-mean": lambda r: integrate(grid, d6, r, "sep", mean),
                    "d6-max": lambda r: integrate(grid, d6, r, "sep", top),
                    "d6-mean-table-estimate": lambda r: integrate(grid, d6, r, "sep", mean, guard=False),
                    "radau13-mean": lambda r: integrate(grid, rad, r, "sep", mean)}
            for rtol in LADDER:
                for name, run in arms.items():
                    t0 = time.time()
                    y, acc, rej = run(rtol)
                    fh.write(json.dumps({"dimension": dim, "m": m, "contrast": word, "a_min": float(grid.a.min()),
                                         "a_max": top, "a_mean": mean, "arm": name, "rtol": rtol,
                                         "completed": y is not None, "accepted": acc, "rejected": rej,
                                         "error": err(y), "seconds": time.time() - t0}) + "\n")
                    fh.flush()


main()
