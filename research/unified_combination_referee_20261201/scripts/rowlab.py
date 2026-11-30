#!/usr/bin/env python3
"""Linearly implicit one-step methods in the U form with factor-reuse policies (research lab).

One driver for every tableau given in the raw-U form used by the VigilODE fast driver:

    W(z) U_i = f(y + sum_{j<i} A_ij U_j) + sum_{j<i} C_ij U_j / h,   W(z) = z I - T,  z = 1/(h gamma)
    y_new = y + sum_i b_i U_i,     error estimate = sum_i e_i U_i

T is the matrix used in W. For RODAS5P the order conditions need T = J(y_n). For a W-method
(the frozen W5 tables of VR3-C/VR3-D) every bounded T keeps the classical order.

Linear-algebra policies (all counted):
  fresh      T = J(y_n) at every accepted state, one LU per attempt.
  frozen     T kept from the last refresh; LU redone only when z changes (refactor) or
             never between refreshes (transport: Cayley series in the stored factor).
  lagged     T = J(y_n) fresh, stored LU of an older (z_p, T_p) used as a preconditioner of a
             Richardson iteration on the true residual (the rodas5p_lagged driver), with
             relaxation omega = 1 ("unit") or omega = 2 z_p/(z + z_p) ("cayley").

  lagged-jf  as lagged, but the Jacobian is assembled only when the factor is refreshed and
             the product J(y_n) v of the true residual is a directional difference of f
             (one right-hand side per product): Jacobian-free RODAS5P with a stale factor.
             `precond_terms = m` applies m extra Cayley terms in the preconditioner, so the
             step-ratio part of the contraction drops from |kappa| to |kappa|^(m+1).

Autonomous problems only. Research code: no claim about the Rust drivers follows from it.
"""
from __future__ import annotations

import json
import math
import pathlib
from dataclasses import dataclass, field

import numpy as np
import scipy.linalg as la

REPO = pathlib.Path(__file__).resolve().parents[3] if (pathlib.Path(__file__).resolve().parents[3] / "fixtures").is_dir() else pathlib.Path("/home/claude/vigilode")


@dataclass
class Tableau:
    name: str
    gamma: float
    A: np.ndarray
    C: np.ndarray
    b: np.ndarray
    e: np.ndarray
    levels: list            # lists of stage indices that may run concurrently
    w_method: bool          # classical order holds for every bounded T
    est_order: int          # order of the embedded solution

    @property
    def stages(self):
        return len(self.b)


def rodas5p() -> Tableau:
    d = json.loads((REPO / "fixtures/rodas5p_coefficients_snapshot.json").read_text())
    f = lambda x: np.array(x, dtype=float)
    A, C, b = f(d["A"]), f(d["C"]), f(d["b_code"])
    e = np.zeros(8)
    e[7] = 1.0
    return Tableau("RODAS5P", float(d["gamma"]), A, C, b, e, [[i] for i in range(8)], False, 4)


def _levels(widths):
    out, k = [], 0
    for w in widths:
        out.append(list(range(k, k + w)))
        k += w
    return out


def w5_radau13() -> Tableau:
    d = json.loads((REPO / "docs/vigilode_vr3c_exact_collocation_w5_20261129/RADAU_F64.json").read_text())
    f = lambda x: np.array(x, dtype=float)
    return Tableau("W5-RADAU13", d["gamma"], f(d["raw_A"]), f(d["raw_C"]), f(d["raw_b"]),
                   f(d["raw_b"]) - f(d["raw_bhat"]), _levels(d["widths"]), True, 4)


def w5_gauss13() -> Tableau:
    d = json.loads((REPO / "docs/vigilode_vr3c_exact_collocation_w5_20261129/GAUSS_F64.json").read_text())
    f = lambda x: np.array(x, dtype=float)
    return Tableau("W5-GAUSS13", d["gamma"], f(d["raw_A"]), f(d["raw_C"]), f(d["raw_b"]),
                   f(d["raw_b"]) - f(d["raw_bhat"]), _levels(d["widths"]), True, 4)


def w5_d6() -> Tableau:
    d = json.loads((REPO / "docs/vigilode_vr3d_static_common_w_20261129/D6_TABLE.json").read_text())
    f = lambda x: np.array(x, dtype=float)
    return Tableau("W5-D6-16", d["gamma"], f(d["raw_A"]), f(d["Cscaled"]) / d["gamma"], f(d["raw_b"]),
                   f(d["raw_e"]), _levels(d["widths"]), True, 4)


def k_form_tables(name):
    """(alpha, Gamma, b, bhat, gamma) of a frozen W5 table, for the U-form consistency check."""
    path = {"W5-RADAU13": "docs/vigilode_vr3c_exact_collocation_w5_20261129/RADAU_F64.json",
            "W5-GAUSS13": "docs/vigilode_vr3c_exact_collocation_w5_20261129/GAUSS_F64.json",
            "W5-D6-16": "docs/vigilode_vr3d_static_common_w_20261129/D6_TABLE.json"}[name]
    d = json.loads((REPO / path).read_text())
    f = lambda x: np.array(x, dtype=float)
    return f(d["alpha"]), f(d["Gamma"]), f(d["b"]), f(d["bhat"]), d["gamma"]


@dataclass
class Work:
    nfev: int = 0
    njev: int = 0
    nlu: int = 0
    nsolve: int = 0       # triangular solve pairs with a stored factor
    nmatvec: int = 0      # products by the current T (lagged policy only)
    accepted: int = 0
    rejected: int = 0
    refreshes: int = 0
    transport_terms: int = 0
    stage_rounds: int = 0     # sequential stage levels executed (latency units with enough workers)
    solve_rounds: int = 0     # sequential back-substitution rounds on the critical path
    richardson: int = 0
    failed: str = ""

    def as_dict(self):
        return dict(self.__dict__)


@dataclass
class Policy:
    kind: str = "fresh"            # fresh | frozen | lagged | lagged-jf
    factor: str = "refactor"       # refactor | transport | scaled (frozen)
    relaxation: str = "cayley"     # unit | cayley              (lagged)
    max_age: int = 50              # accepted steps before a proactive refresh (frozen, lagged)
    kappa_max: float = 0.5         # refactor when |kappa| exceeds this (transport, lagged)
    delta: float = 1e-3            # transport truncation target |kappa|^(m+1) <= delta
    deadband: tuple = (1.0, 1.0)   # keep h when the proposed factor lies inside
    theta: float = 0.1             # lagged stage target scale (rodas5p_lagged)
    max_iter: int = 6              # lagged Richardson budget per stage
    q_max: float = 0.5             # lagged contraction refresh threshold
    precond_terms: int = 0         # extra Cayley terms inside the lagged preconditioner


RODAS5P_SENS = np.array([0.58, 0.24, 6.25, 5.97, 3.73, 4.57, 1.02, 1.00])


class Stepper:
    def __init__(self, f, jac, n, tab: Tableau, pol: Policy, rtol, atol):
        self.f, self.jac, self.n, self.tab, self.pol = f, jac, n, tab, pol
        self.rtol, self.atol = rtol, atol
        self.w = Work()
        self.T = None          # matrix used in W (frozen/fresh) or current Jacobian (lagged)
        self.lu = None
        self.z_p = None
        self.T_p = None        # Jacobian of the stored factor (lagged)
        self.age = 0
        self.need_refresh = True
        self.I = np.eye(n)

    # ---- factor management -------------------------------------------------------
    def _factor(self, z, T):
        self.lu = la.lu_factor(z * self.I - T, check_finite=False)
        self.z_p = z
        self.w.nlu += 1

    def _back(self, v):
        self.w.nsolve += 1
        return la.lu_solve(self.lu, v, check_finite=False)

    def begin_state(self, y):
        """Called once per accepted state (before the first attempt from it)."""
        p = self.pol
        if p.kind == "fresh":
            self.T = self.jac(y)
            self.w.njev += 1
            self.lu = None
        elif p.kind == "lagged":
            self.T = self.jac(y)
            self.w.njev += 1
            if self.age >= p.max_age:
                self.need_refresh = True
        elif p.kind == "lagged-jf":
            self.f0 = None
            if self.age >= p.max_age:
                self.need_refresh = True
        else:  # frozen
            if self.T is None or self.need_refresh or self.age >= p.max_age:
                self.T = self.jac(y)
                self.w.njev += 1
                self.w.refreshes += 1
                self.lu = None
                self.age = 0
                self.need_refresh = False

    def prepare(self, h):
        """Per attempt: make W(z) available. Returns the per-solve closure."""
        p, z = self.pol, 1.0 / (h * self.tab.gamma)
        if p.kind == "fresh":
            self._factor(z, self.T)
            return lambda rhs, stage: self._back(rhs), 1
        if p.kind == "frozen":
            if self.lu is None:
                self._factor(z, self.T)
            if z == self.z_p:
                return lambda rhs, stage: self._back(rhs), 1
            if p.factor == "refactor":
                self._factor(z, self.T)
                return lambda rhs, stage: self._back(rhs), 1
            kappa = (z - self.z_p) / (z + self.z_p)
            if p.factor == "scaled":
                # A W-method admits any matrix in place of the Jacobian. The stored factor of
                # z_p I - T is 1/c times the factor of z I - c T with c = z / z_p = h_p / h, so one
                # stored solve times z_p / z is the stage solve of the W-method with the matrix c T:
                # no factorization and no extra solve. The step ratio is bounded as for transport.
                if abs(kappa) > p.kappa_max:
                    self._factor(z, self.T)
                    return lambda rhs, stage: self._back(rhs), 1
                s = self.z_p / z
                return lambda rhs, stage: s * self._back(rhs), 1
            if abs(kappa) > p.kappa_max:
                self._factor(z, self.T)
                return lambda rhs, stage: self._back(rhs), 1
            omega = 2.0 * self.z_p / (z + self.z_p)
            m = max(0, int(math.ceil(math.log(p.delta) / math.log(abs(kappa)))) - 1)
            z_p = self.z_p

            def solve(rhs, stage):
                t = self._back(rhs)
                acc = t.copy()
                for _ in range(m):
                    t = -kappa * (2.0 * z_p * self._back(t) - t)
                    acc += t
                self.w.transport_terms += m
                return omega * acc
            return solve, m + 1
        # lagged: true residual with the current Jacobian, stored factor as preconditioner
        jf = p.kind == "lagged-jf"
        y_n = self.y_now

        def refresh():
            if jf:
                self.T = self.jac(y_n)       # assembled only here
                self.w.njev += 1
            self._factor(z, self.T)
            self.T_p = self.T
            self.w.refreshes += 1
            self.age = 0
            self.need_refresh = False
            self.fresh_here = (id(y_n), z)

        if self.lu is None or self.need_refresh:
            refresh()
        if getattr(self, "fresh_here", None) == (id(y_n), z):
            return lambda rhs, stage: self._back(rhs), 1
        kappa = (z - self.z_p) / (z + self.z_p)
        omega = 2.0 * self.z_p / (z + self.z_p) if p.relaxation == "cayley" else 1.0
        z_p, m = self.z_p, (p.precond_terms if p.relaxation == "cayley" else 0)
        scale = self.atol + self.rtol * np.abs(y_n)
        targets = p.theta / (8.0 * np.maximum(RODAS5P_SENS, 1.0)) if self.tab.name == "RODAS5P" \
            else np.full(self.tab.stages, p.theta / (8.0 * 6.25))
        sqrt_eps = math.sqrt(np.finfo(float).eps)

        def matvec(x):
            self.w.nmatvec += 1
            if not jf:
                return self.T @ x
            if self.f0 is None:
                self.f0 = self.f(y_n)
                self.w.nfev += 1
            nx = float(np.linalg.norm(x))
            if nx == 0.0:
                return np.zeros_like(x)
            eps = sqrt_eps * (1.0 + float(np.linalg.norm(y_n))) / nx
            self.w.nfev += 1
            return (self.f(y_n + eps * x) - self.f0) / eps

        def precond(v):
            t = self._back(v)
            acc = t.copy()
            for _ in range(m):
                t = -kappa * (2.0 * z_p * self._back(t) - t)
                acc += t
            self.w.transport_terms += m
            return omega * acc

        def solve(rhs, stage):
            x = precond(rhs)
            prev = None
            for it in range(p.max_iter + 1):
                r = rhs - (z * x - matvec(x))
                d = precond(r)
                nrm = float(np.sqrt(np.mean((d / scale) ** 2)))
                x = x + d
                self.w.richardson += 1
                if nrm <= targets[stage]:
                    return x
                if (prev is not None and nrm / prev > p.q_max) or it == p.max_iter:
                    refresh()
                    raise _Refreshed()
                prev = nrm
            return x
        return solve, 2 + m

    # ---- one attempt -------------------------------------------------------------
    def attempt(self, y, h):
        tab = self.tab
        self.y_now = y
        solve, rounds = self.prepare(h)
        s = tab.stages
        U = np.zeros((s, self.n))
        for level in tab.levels:
            for i in level:
                Y = y + tab.A[i, :i] @ U[:i] if i else y
                rhs = self.f(Y)
                self.w.nfev += 1
                if i:
                    rhs = rhs + (tab.C[i, :i] @ U[:i]) / h
                try:
                    U[i] = solve(rhs, i)
                except _Refreshed:
                    solve = lambda r, stage: self._back(r)
                    U[i] = solve(rhs, i)
            self.w.stage_rounds += 1
            self.w.solve_rounds += rounds
        y_new = y + tab.b @ U
        err_vec = tab.e @ U
        return y_new, err_vec


class _Refreshed(Exception):
    pass


def initial_step(f, y0, t0, t1, rtol, atol, order=5):
    """Hairer-Wanner starting step (II.4), the same for every one-step arm."""
    sc = atol + rtol * np.abs(y0)
    f0 = f(y0)
    d0 = np.sqrt(np.mean((y0 / sc) ** 2))
    d1 = np.sqrt(np.mean((f0 / sc) ** 2))
    h0 = 1e-6 if (d0 < 1e-5 or d1 < 1e-5) else 0.01 * d0 / d1
    y1 = y0 + h0 * f0
    d2 = np.sqrt(np.mean(((f(y1) - f0) / sc) ** 2)) / h0
    h1 = max(1e-6, h0 * 1e-3) if max(d1, d2) <= 1e-15 else (0.01 / max(d1, d2)) ** (1.0 / (order + 1))
    return min(100 * h0, h1, abs(t1 - t0))


def integrate(f, jac, y0, t0, t1, rtol, atol, tab: Tableau, pol: Policy, max_attempts=20000):
    y = np.array(y0, dtype=float)
    n = len(y)
    st = Stepper(f, jac, n, tab, pol, rtol, atol)
    w = st.w
    t = t0
    h = initial_step(f, y, t0, t1, rtol, atol)
    w.nfev += 2
    expo = 1.0 / (tab.est_order + 1)
    last_rejected = False
    fresh_state = True
    attempts = 0
    while t < t1:
        if attempts >= max_attempts:
            w.failed = "max_attempts"
            break
        attempts += 1
        h = min(h, t1 - t)
        if h <= 1e-14 * max(1.0, abs(t)):
            w.failed = "step_too_small"
            break
        if fresh_state:
            st.begin_state(y)
            fresh_state = False
        try:
            y_new, err_vec = st.attempt(y, h)
        except (la.LinAlgError, FloatingPointError, ValueError) as exc:
            w.failed = "linear:" + type(exc).__name__
            break
        if not (np.all(np.isfinite(y_new)) and np.all(np.isfinite(err_vec))):
            err = 1e10
        else:
            sc = atol + rtol * np.maximum(np.abs(y), np.abs(y_new))
            err = float(np.sqrt(np.mean((err_vec / sc) ** 2)))
        fac = 0.9 * max(err, 1e-12) ** (-expo)
        if err <= 1.0:
            w.accepted += 1
            t += h
            y = y_new
            st.age += 1
            fac = min(6.0, max(0.2, fac))
            if last_rejected:
                fac = min(1.0, fac)
            lo, hi = pol.deadband
            if lo <= fac < hi:
                fac = 1.0
            h *= fac
            last_rejected = False
            fresh_state = True
        else:
            w.rejected += 1
            h *= min(0.9, max(0.2, fac))
            last_rejected = True
            if pol.kind == "frozen" and st.age > 0:
                st.need_refresh = True     # a stale T is the first suspect: refresh and retry
                fresh_state = True
    return t, y, w


def check_u_form(tab: Tableau, seed=3):
    """U form against the k form of the frozen table on one nonlinear step with a random T."""
    alpha, Gamma, b, bhat, gamma = k_form_tables(tab.name)
    rng = np.random.default_rng(seed)
    n = 5
    M = rng.standard_normal((n, n))
    f = lambda y: np.tanh(M @ y) + 0.3 * y ** 2
    T = rng.standard_normal((n, n))
    y = rng.standard_normal(n)
    h = 0.07
    W = np.eye(n) - h * gamma * T
    s = len(b)
    K = np.zeros((s, n))
    for i in range(s):
        rhs = h * f(y + alpha[i, :i] @ K[:i]) + h * T @ (Gamma[i, :i] @ K[:i])
        K[i] = np.linalg.solve(W, rhs)
    yk, yhk = y + b @ K, y + bhat @ K
    z = 1.0 / (h * gamma)
    Wz = z * np.eye(n) - T
    U = np.zeros((s, n))
    for i in range(s):
        rhs = f(y + tab.A[i, :i] @ U[:i]) + (tab.C[i, :i] @ U[:i]) / h
        U[i] = np.linalg.solve(Wz, rhs)
    yu = y + tab.b @ U
    eu = tab.e @ U
    return float(np.max(np.abs(yu - yk))), float(np.max(np.abs(np.abs(eu) - np.abs(yk - yhk))))
