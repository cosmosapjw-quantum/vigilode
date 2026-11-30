#!/usr/bin/env python3
"""Autonomous stiff test problems with analytic Jacobians (research lab of UC-20261201)."""
from __future__ import annotations

import numpy as np


class Problem:
    def __init__(self, name, f, jac, y0, t1, ascale, banded=None, note=""):
        self.name, self.f, self.jac, self.y0, self.t1 = name, f, jac, np.array(y0, float), t1
        self.ascale = ascale      # atol = rtol * ascale
        self.banded = banded      # (lower, upper) half widths of the Jacobian, or None
        self.note = note
        self.n = len(self.y0)


def robertson():
    def f(y):
        return np.array([-0.04 * y[0] + 1e4 * y[1] * y[2],
                         0.04 * y[0] - 1e4 * y[1] * y[2] - 3e7 * y[1] ** 2,
                         3e7 * y[1] ** 2])

    def jac(y):
        return np.array([[-0.04, 1e4 * y[2], 1e4 * y[1]],
                         [0.04, -1e4 * y[2] - 6e7 * y[1], -1e4 * y[1]],
                         [0.0, 6e7 * y[1], 0.0]])
    return Problem("robertson", f, jac, [1.0, 0.0, 0.0], 1e5, 1e-4)


def hires():
    def f(y):
        return np.array([
            -1.71 * y[0] + 0.43 * y[1] + 8.32 * y[2] + 0.0007,
            1.71 * y[0] - 8.75 * y[1],
            -10.03 * y[2] + 0.43 * y[3] + 0.035 * y[4],
            8.32 * y[1] + 1.71 * y[2] - 1.12 * y[3],
            -1.745 * y[4] + 0.43 * y[5] + 0.43 * y[6],
            -280.0 * y[5] * y[7] + 0.69 * y[3] + 1.71 * y[4] - 0.43 * y[5] + 0.69 * y[6],
            280.0 * y[5] * y[7] - 1.81 * y[6],
            -280.0 * y[5] * y[7] + 1.81 * y[6]])

    def jac(y):
        J = np.zeros((8, 8))
        J[0, 0], J[0, 1], J[0, 2] = -1.71, 0.43, 8.32
        J[1, 0], J[1, 1] = 1.71, -8.75
        J[2, 2], J[2, 3], J[2, 4] = -10.03, 0.43, 0.035
        J[3, 1], J[3, 2], J[3, 3] = 8.32, 1.71, -1.12
        J[4, 4], J[4, 5], J[4, 6] = -1.745, 0.43, 0.43
        J[5, 3], J[5, 4], J[5, 5], J[5, 6], J[5, 7] = 0.69, 1.71, -280.0 * y[7] - 0.43, 0.69, -280.0 * y[5]
        J[6, 5], J[6, 6], J[6, 7] = 280.0 * y[7], -1.81, 280.0 * y[5]
        J[7, 5], J[7, 6], J[7, 7] = -280.0 * y[7], 1.81, -280.0 * y[5]
        return J
    return Problem("hires", f, jac, [1, 0, 0, 0, 0, 0, 0, 0.0057], 321.8122, 1e-4)


def vdpol(mu=1000.0):
    f = lambda y: np.array([y[1], mu * (1 - y[0] ** 2) * y[1] - y[0]])
    jac = lambda y: np.array([[0.0, 1.0], [-2 * mu * y[0] * y[1] - 1.0, mu * (1 - y[0] ** 2)]])
    return Problem("vdpol1000", f, jac, [2.0, 0.0], 3000.0, 1e-3)


def orego():
    s, q, w = 77.27, 8.375e-6, 0.161
    f = lambda y: np.array([s * (y[1] + y[0] * (1 - q * y[0] - y[1])), (y[2] - (1 + y[0]) * y[1]) / s,
                            w * (y[0] - y[2])])
    jac = lambda y: np.array([[s * (1 - 2 * q * y[0] - y[1]), s * (1 - y[0]), 0.0],
                              [-y[1] / s, -(1 + y[0]) / s, 1 / s], [w, 0.0, -w]])
    return Problem("orego", f, jac, [1.0, 2.0, 3.0], 360.0, 1e-4)


def bruss1d(N):
    """Brusselator with diffusion (Hairer-Wanner BRUSS), u and v interleaved: band (2, 2)."""
    alpha = 1.0 / 50.0
    c = alpha * (N + 1) ** 2
    x = np.arange(1, N + 1) / (N + 1)

    def f(y):
        u, v = y[0::2], y[1::2]
        ul = np.concatenate(([1.0], u[:-1]))
        ur = np.concatenate((u[1:], [1.0]))
        vl = np.concatenate(([3.0], v[:-1]))
        vr = np.concatenate((v[1:], [3.0]))
        out = np.empty_like(y)
        out[0::2] = 1 + u * u * v - 4 * u + c * (ul - 2 * u + ur)
        out[1::2] = 3 * u - u * u * v + c * (vl - 2 * v + vr)
        return out

    def jac(y):
        n = 2 * N
        u, v = y[0::2], y[1::2]
        J = np.zeros((n, n))
        i = np.arange(N)
        J[2 * i, 2 * i] = 2 * u * v - 4 - 2 * c
        J[2 * i, 2 * i + 1] = u * u
        J[2 * i + 1, 2 * i] = 3 - 2 * u * v
        J[2 * i + 1, 2 * i + 1] = -u * u - 2 * c
        k = np.arange(N - 1)
        J[2 * k, 2 * k + 2] = c
        J[2 * k + 2, 2 * k] = c
        J[2 * k + 1, 2 * k + 3] = c
        J[2 * k + 3, 2 * k + 1] = c
        return J
    y0 = np.empty(2 * N)
    y0[0::2] = 1 + np.sin(2 * np.pi * x)
    y0[1::2] = 3.0
    return Problem(f"bruss1d_n{2 * N}", f, jac, y0, 10.0, 1.0, banded=(2, 2))


def adr_osc(N=200):
    """Periodic advection-diffusion-reaction, central differences: spectrum hugging the
    imaginary axis (|Im| up to a N, Re about -4 d N^2) with a bistable reaction."""
    a, d, k = 1.0, 2.5e-4, 50.0
    dx = 1.0 / N
    x = np.arange(N) * dx

    def f(u):
        up, um = np.roll(u, -1), np.roll(u, 1)
        return -a * (up - um) / (2 * dx) + d * (up - 2 * u + um) / dx ** 2 - k * u * (u - 1) * (u - 0.5)

    def jac(u):
        J = np.zeros((N, N))
        i = np.arange(N)
        J[i, i] = -2 * d / dx ** 2 - k * (3 * u * u - 3 * u + 0.5)
        J[i, (i + 1) % N] += -a / (2 * dx) + d / dx ** 2
        J[i, (i - 1) % N] += a / (2 * dx) + d / dx ** 2
        return J
    y0 = 0.5 + 0.45 * np.sin(2 * np.pi * x) * np.exp(-8 * (x - 0.5) ** 2)
    return Problem(f"adr_osc_n{N}", f, jac, y0, 2.0, 1.0, note="stiff-oscillatory")


def dense_chain(n=300, seed=7):
    """Dense-coupled stiff relaxation: y' = -D y + eps * tanh(G y) with a dense G. The
    Jacobian is full, so a factorization costs n/3 triangular solves."""
    rng = np.random.default_rng(seed)
    D = np.logspace(0, 5, n)
    G = rng.standard_normal((n, n)) / np.sqrt(n)
    eps = 5.0

    def f(y):
        return -D * y + eps * np.tanh(G @ y) + 1.0

    def jac(y):
        s = 1.0 / np.cosh(G @ y) ** 2
        return -np.diag(D) + eps * (s[:, None] * G)
    return Problem(f"dense_relax_n{n}", f, jac, np.linspace(-1, 1, n), 5.0, 1e-3, note="dense Jacobian")


ALL = {"robertson": robertson, "hires": hires, "vdpol1000": vdpol, "orego": orego,
       "bruss1d_n100": lambda: bruss1d(50), "bruss1d_n400": lambda: bruss1d(200),
       "adr_osc_n200": adr_osc, "dense_relax_n300": dense_chain}

if __name__ == "__main__":
    for name, mk in ALL.items():
        p = mk()
        y = p.y0 + 1e-3 * np.cos(np.arange(p.n))
        J = p.jac(y)
        eps = 1e-6
        Jfd = np.empty_like(J)
        for j in range(p.n):
            e = np.zeros(p.n)
            e[j] = eps * max(1.0, abs(y[j]))
            Jfd[:, j] = (p.f(y + e) - p.f(y - e)) / (2 * e[j])
        rel = np.max(np.abs(J - Jfd)) / max(1.0, np.max(np.abs(J)))
        ev = np.linalg.eigvals(J)
        print(f"{name:18s} n={p.n:4d} jac_fd_rel={rel:.1e} re[min,max]=({ev.real.min():.3g},{ev.real.max():.3g}) max|im|={np.abs(ev.imag).max():.3g}")
