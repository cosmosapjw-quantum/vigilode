#!/usr/bin/env python3
"""E1: numerical and symbolic check of the stale-factor Cayley transport statements.

Setting. J real n x n, dissipative in the Euclidean inner product (J + J^T <= 0).
W(z) = z I - J is the RODAS5P stage matrix in the driver's unscaled convention,
z = 1/(h gamma). P = W(z_p) is a factor kept from an earlier attempt.

Claims checked (all are statements about exact arithmetic; the script checks them to
rounding on random and on structured matrices, and the scalar rational identity exactly):

 C1  I - omega P^{-1} W(z) = -kappa * Cay,  omega = 2 z_p/(z + z_p),
     kappa = (z - z_p)/(z + z_p),  Cay = 2 z_p P^{-1} - I = (z_p I - J)^{-1}(z_p I + J).
 C2  ||Cay||_2 <= 1 for dissipative J, hence ||I - omega P^{-1} W||_2 <= |kappa| < 1 for
     every pair z, z_p > 0. The unrelaxed iteration matrix I - P^{-1} W has norm up to
     |1 - z/z_p|, which exceeds 1 when z > 2 z_p (step more than halved).
 C3  W(z)^{-1} b = omega * sum_k (-kappa Cay)^k P^{-1} b; the m-term truncation has
     relative error <= |kappa|^(m+1) in the 2-norm, with no product by J.
 C4  omega = 2 z_p/(z+z_p) is the minimiser of the worst-case scalar contraction over the
     half-plane spectrum class (min-max over the disc with diameter [1, z/z_p]).
 C5  Complex target shift z = rho e^{i phi}, real stale shift z_p > 0: the same identity
     with complex omega, contraction |z - z_p|/|z + z_p|, minimal tan(phi/2) at z_p = rho.
 C6  With a drifted Jacobian, W = z I - (J + dJ):
     ||I - omega P^{-1} W||_2 <= |kappa| + |omega| ||P^{-1} dJ||_2.
"""
import json
import sys

import numpy as np
import sympy as sp

rng = np.random.default_rng(20261201)


def dissipative(n, kind):
    if kind == "symmetric":
        q, _ = np.linalg.qr(rng.standard_normal((n, n)))
        lam = -np.logspace(-3, 6, n)
        return q @ np.diag(lam) @ q.T
    if kind == "skew_plus_damping":
        k = rng.standard_normal((n, n))
        k = (k - k.T) * 50.0
        d = np.diag(rng.uniform(0.0, 5.0, n))
        return k - d
    if kind == "nonnormal":
        # strongly nonnormal, still J + J^T <= 0: shift a random matrix by its numerical abscissa
        g = rng.standard_normal((n, n)) * 20.0 + np.triu(rng.standard_normal((n, n)) * 200.0, 1)
        mu = np.max(np.linalg.eigvalsh((g + g.T) / 2))
        return g - (mu + 1e-9) * np.eye(n)
    if kind == "advection_diffusion":
        # central advection + diffusion, periodic: normal, eigenvalues near the imaginary axis
        e = np.ones(n)
        d2 = -2 * np.eye(n) + np.roll(np.eye(n), 1, 0) + np.roll(np.eye(n), -1, 0)
        d1 = (np.roll(np.eye(n), -1, 0) - np.roll(np.eye(n), 1, 0)) / 2
        return 1e-3 * n * n * d2 - 1.0 * n * d1.T
    raise ValueError(kind)


def norm2(a):
    return float(np.linalg.norm(a, 2))


rows = []
worst = {"c1_identity_residual": 0.0, "c2_ratio_to_kappa": 0.0, "c3_ratio_to_bound": 0.0,
         "c6_ratio_to_bound": 0.0, "cayley_norm": 0.0}
ratios = [0.05, 0.2, 0.5, 0.8, 0.95, 1.05, 1.25, 2.0, 5.0, 20.0]
for kind in ["symmetric", "skew_plus_damping", "nonnormal", "advection_diffusion"]:
    for n in [6, 40]:
        j = dissipative(n, kind)
        assert np.max(np.linalg.eigvalsh((j + j.T) / 2)) <= 1e-7 * max(1.0, norm2(j))
        for z_p in [1e-2, 1.0, 1e3]:
            p = z_p * np.eye(n) - j
            pinv = np.linalg.inv(p)
            cay = 2 * z_p * pinv - np.eye(n)
            worst["cayley_norm"] = max(worst["cayley_norm"], norm2(cay))
            for r in ratios:  # r = h/h_p = z_p/z
                z = z_p / r
                w = z * np.eye(n) - j
                omega = 2 * z_p / (z + z_p)
                kappa = (z - z_p) / (z + z_p)
                g_relaxed = np.eye(n) - omega * pinv @ w
                g_plain = np.eye(n) - pinv @ w
                # relative to kappa, in units of the rounding of the explicit inverse
                c1 = norm2(g_relaxed + kappa * cay) / max(abs(kappa), 1e-300) / (
                    np.finfo(float).eps * np.linalg.cond(p))
                nr, npn = norm2(g_relaxed), norm2(g_plain)
                # C3: truncated transport, no product by J
                b = rng.standard_normal(n)
                x = np.linalg.solve(w, b)
                term = pinv @ b
                acc = term.copy()
                c3 = []
                floor = 1e3 * np.finfo(float).eps * np.linalg.cond(p)
                for m in range(0, 7):
                    xm = omega * acc
                    bound = abs(kappa) ** (m + 1)
                    if bound > floor:  # below the floor the comparison measures rounding, not C3
                        c3.append(float(np.linalg.norm(xm - x) / np.linalg.norm(x)) / bound)
                    term = -kappa * (cay @ term)
                    acc = acc + term
                c3 = c3 or [0.0]
                # C6: drifted Jacobian
                dj = rng.standard_normal((n, n))
                dj *= 0.05 * z_p / norm2(dj)
                w_d = z * np.eye(n) - (j + dj)
                g_d = np.eye(n) - omega * pinv @ w_d
                c6_bound = abs(kappa) + abs(omega) * norm2(pinv @ dj)
                row = dict(kind=kind, n=n, z_p=z_p, step_ratio=r, kappa=abs(kappa),
                           relaxed_norm=nr, plain_norm=npn, plain_bound=abs(1 - z / z_p),
                           c1_identity_residual=c1, c3_max_ratio=max(c3),
                           c6_norm=norm2(g_d), c6_bound=c6_bound)
                rows.append(row)
                worst["c1_identity_residual"] = max(worst["c1_identity_residual"], c1)
                worst["c2_ratio_to_kappa"] = max(worst["c2_ratio_to_kappa"], nr / abs(kappa))
                worst["c3_ratio_to_bound"] = max(worst["c3_ratio_to_bound"], max(c3))
                worst["c6_ratio_to_bound"] = max(worst["c6_ratio_to_bound"], norm2(g_d) / c6_bound)

# C1 exactly, as a rational identity in the spectral variable (functional calculus).
lam, a, bsym = sp.symbols("lambda a b", positive=False)
z_s, zp_s = sp.symbols("z z_p", positive=True)
omega_s = 2 * zp_s / (z_s + zp_s)
kappa_s = (z_s - zp_s) / (z_s + zp_s)
lhs = 1 - omega_s * (z_s - lam) / (zp_s - lam)
rhs = -kappa_s * (zp_s + lam) / (zp_s - lam)
c1_exact = sp.simplify(lhs - rhs) == 0

# C4: min over omega of max over the disc with diameter [1, rho] of |1 - omega mu|.
def worst_scalar(omega, rho, samples=2001):
    c, rad = (1 + rho) / 2, abs(rho - 1) / 2
    th = np.linspace(0, 2 * np.pi, samples)
    mu = c + rad * np.exp(1j * th)
    return float(np.max(np.abs(1 - omega * mu)))

c4 = []
for rho in [0.1, 0.5, 0.9, 1.5, 3.0, 10.0]:
    grid = np.linspace(0.01, 2.5 / max(1.0, rho) + 1.0, 4001)
    vals = np.array([worst_scalar(o, rho) for o in grid])
    k = int(np.argmin(vals))
    c4.append(dict(rho=rho, omega_grid_argmin=float(grid[k]), omega_formula=2 / (1 + rho),
                   minimum=float(vals[k]), kappa=abs(rho - 1) / (rho + 1)))

# C5: complex shifts from one real factor.
c5 = []
for kind in ["symmetric", "nonnormal", "skew_plus_damping"]:
    n = 30
    j = dissipative(n, kind)
    for phi_deg in [10, 30, 48.69, 70, 85]:  # 48.69 deg: complex pair of Radau IIA(3)
        phi = np.deg2rad(phi_deg)
        for scale in [0.5, 1.0, 2.0]:
            rho = 3.0
            z = rho * np.exp(1j * phi)
            z_p = rho * scale
            pinv = np.linalg.inv(z_p * np.eye(n) - j)
            w = z * np.eye(n) - j
            omega = 2 * z_p / (z + z_p)
            g = np.eye(n) - omega * pinv @ w
            c5.append(dict(kind=kind, phi_deg=phi_deg, z_p_over_rho=scale, norm=norm2(g),
                           bound=abs(z - z_p) / abs(z + z_p), tan_half_phi=float(np.tan(phi / 2))))

checks = {
    "C1_exact_rational_identity": bool(c1_exact),
    "C1_matrix_identity_max_residual_in_eps_cond_units": worst["c1_identity_residual"],
    "C2_max_relaxed_norm_over_kappa": worst["c2_ratio_to_kappa"],
    "C2_max_cayley_norm": worst["cayley_norm"],
    "C2_plain_norm_exceeds_one_cases": sum(1 for r in rows if r["plain_norm"] > 1.0),
    "C2_relaxed_norm_exceeds_one_cases": sum(1 for r in rows if r["relaxed_norm"] > 1.0),
    "C3_max_error_over_kappa_power": worst["c3_ratio_to_bound"],
    "C4_max_abs_omega_error": max(abs(r["omega_grid_argmin"] - r["omega_formula"]) for r in c4),
    "C4_max_abs_minimum_minus_kappa": max(abs(r["minimum"] - r["kappa"]) for r in c4),
    "C5_max_norm_over_bound": max(r["norm"] / r["bound"] for r in c5),
    "C5_min_bound_at_equal_modulus": all(
        abs(r["bound"] - r["tan_half_phi"]) < 1e-12 for r in c5 if r["z_p_over_rho"] == 1.0),
    "C6_max_norm_over_bound": worst["c6_ratio_to_bound"],
    "cases": len(rows),
}
# Norm ratios are computed from explicit inverses of matrices with condition number up to
# about 1e8; the tolerance is the corresponding rounding level, not a slack in the claims.
tol = 1e-4
ok = (checks["C1_exact_rational_identity"]
      and checks["C1_matrix_identity_max_residual_in_eps_cond_units"] < 1e3
      and checks["C2_max_relaxed_norm_over_kappa"] <= 1 + tol
      and checks["C2_max_cayley_norm"] <= 1 + tol
      and checks["C2_relaxed_norm_exceeds_one_cases"] == 0
      and checks["C3_max_error_over_kappa_power"] <= 1 + tol
      and checks["C4_max_abs_omega_error"] < 2e-3
      and checks["C5_max_norm_over_bound"] <= 1 + tol
      and checks["C5_min_bound_at_equal_modulus"]
      and checks["C6_max_norm_over_bound"] <= 1 + tol)
out = {"schema": "vigilode.uc20261201.e1-cayley-transport.v1", "pass": bool(ok), "checks": checks,
       "c4": c4, "c5_sample": c5[:6], "rows_sample": rows[:4],
       "radau_iia3_complex_pair_contraction": float(np.tan(np.deg2rad(48.69) / 2))}
json.dump(out, open(sys.argv[1], "w"), indent=1)
print(json.dumps(checks, indent=1))
print("PASS" if ok else "FAIL")
sys.exit(0 if ok else 1)
