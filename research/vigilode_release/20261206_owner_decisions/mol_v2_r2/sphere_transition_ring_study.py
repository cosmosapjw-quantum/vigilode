#!/usr/bin/env python3
"""Quantitative Sphere FV4 Transition-Ring Impact Study.

Compares Cand-Sphere-R1-Baseline vs Cand-Sphere-R2-FV4 across Nt in {16, 32, 64, 128}
(Np = 2*Nt, R = 2.0, D = 0.5) on:
  1. Static truncation residual (L_h u - L u) on Y10, Y20, Y11, Y21, Y22 across
     sampled band [pi/6, 5*pi/6], pole rings {0, Nt-1}, transition rings {1, 2, Nt-3, Nt-2},
     global L^2_W, and global L^inf;
  2. Exact elliptic Helmholtz PDE solution (I - tau L_h)^{-1} (I - tau L) u for
     tau in {0.1, 0.5, 1.0};
  3. Exact parabolic diffusion PDE solution exp(t L_h) u_0 vs exp(t L) u_0 for
     t in {0.1, 0.5, 1.0}, plus combined multi-harmonic mass conservation and
     weighted energy dissipation.

Writes SPHERE_TRANSITION_RING_IMPACT.json alongside this script (or to --out).
"""

from __future__ import annotations

import argparse
import json
import math
import os
import platform
import sys
import time
from pathlib import Path
from typing import Any

# Enforce deterministic single-threaded BLAS before importing numpy/scipy.
for _var in ("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS", "NUMEXPR_NUM_THREADS"):
    os.environ.setdefault(_var, "1")

import numpy as np
import scipy

HERE = Path(__file__).resolve().parent
DEFAULT_OUT = HERE / "SPHERE_TRANSITION_RING_IMPACT.json"

RADIUS = 2.0
DIFFUSIVITY = 0.5
NU = DIFFUSIVITY / (RADIUS * RADIUS)
LADDER = [16, 32, 64, 128]
TIMES = [0.1, 0.5, 1.0]

# (name, degree l, azimuthal mode m, meridional profile f(theta))
HARMONICS: list[tuple[str, int, int, Any]] = [
    ("Y10", 1, 0, lambda t: np.cos(t)),
    ("Y20", 2, 0, lambda t: 1.5 * np.cos(t) ** 2 - 0.5),
    ("Y11", 1, 1, lambda t: np.sin(t)),
    ("Y21", 2, 1, lambda t: np.sin(t) * np.cos(t)),
    ("Y22", 2, 2, lambda t: np.sin(t) ** 2),
]


def neumaier_sum(arr: np.ndarray) -> float:
    s = 0.0
    c = 0.0
    for v in np.asarray(arr, dtype=np.float64).ravel():
        vf = float(v)
        t = s + vf
        if abs(s) >= abs(vf):
            c += (s - t) + vf
        else:
            c += (vf - t) + s
        s = t
    return s + c


def orders(errors: list[float]) -> list[float]:
    out: list[float] = []
    for a, b in zip(errors, errors[1:]):
        if a <= 0.0 or b <= 0.0 or not (math.isfinite(a) and math.isfinite(b)):
            out.append(float("nan"))
        else:
            out.append(math.log2(a / b))
    return out


def build_sphere_operator(
    candidate: str, nt: int, np_: int, radius: float = RADIUS, diff: float = DIFFUSIVITY
) -> dict[str, Any]:
    dt = math.pi / nt
    dp = 2.0 * math.pi / np_
    theta = (np.arange(nt, dtype=np.float64) + 0.5) * dt
    phi = (np.arange(np_, dtype=np.float64) + 0.5) * dp
    sin_mid = np.sin(theta)
    areas = (radius * math.sin(0.5 * dt)) * (radius * dp) * (2.0 * sin_mid)

    s_th = np.zeros((nt, nt), dtype=np.float64)
    if candidate == "Cand-Sphere-R1-Baseline":
        for k in range(nt - 1):
            c1 = diff * math.sin((k + 1) * dt) * dp / dt
            s_th[k, k] -= c1
            s_th[k + 1, k + 1] -= c1
            s_th[k, k + 1] += c1
            s_th[k + 1, k] += c1
        az_rate = diff * (dt / (sin_mid * dp)) / areas
        az_radius = 1
    elif candidate == "Cand-Sphere-R2-FV4":
        pref = diff * dp * (2.0 * math.sin(0.5 * dt) / (dt * dt))
        c2 = np.zeros(max(nt - 2, 0), dtype=np.float64)
        for i in range(1, nt - 3):
            c2[i] = -(1.0 / 12.0) * pref * math.sin((i + 1.5) * dt)
        c1 = np.zeros(nt - 1, dtype=np.float64)
        for k in range(nt - 1):
            left_c2 = c2[k - 1] if (0 <= k - 1 < len(c2)) else 0.0
            right_c2 = c2[k] if (k < len(c2)) else 0.0
            if left_c2 != 0.0 and right_c2 != 0.0:
                c1[k] = (4.0 / 3.0) * pref * math.sin((k + 1) * dt)
            else:
                c1[k] = pref * math.sin((k + 1) * dt) - 2.0 * (left_c2 + right_c2)
        for k in range(nt - 1):
            s_th[k, k] -= c1[k]
            s_th[k + 1, k + 1] -= c1[k]
            s_th[k, k + 1] += c1[k]
            s_th[k + 1, k] += c1[k]
        for i in range(len(c2)):
            if c2[i] != 0.0:
                s_th[i, i] -= c2[i]
                s_th[i + 2, i + 2] -= c2[i]
                s_th[i, i + 2] += c2[i]
                s_th[i + 2, i] += c2[i]
        az_rate = diff / ((radius * radius) * (sin_mid**2) * (dp * dp))
        az_radius = 2
    else:
        raise ValueError(f"unknown candidate {candidate}")

    l_th = s_th / areas[:, None]
    return {
        "candidate": candidate,
        "nt": nt,
        "np": np_,
        "dt": dt,
        "dp": dp,
        "theta": theta,
        "phi": phi,
        "areas": areas,
        "s_th": s_th,
        "l_th": l_th,
        "az_rate": az_rate,
        "az_radius": az_radius,
    }


def azimuthal_eigenvalue(az_radius: int, mode_m: int, dp: float) -> float:
    mu1 = -4.0 * (math.sin(0.5 * mode_m * dp) ** 2)
    if az_radius == 1:
        return mu1
    return mu1 - (mu1 * mu1) / 12.0


def mode_operator_and_eig(op: dict[str, Any], mode_m: int) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Return exact 1D meridional operator L_m and symmetric eigendecomposition of W^{1/2} L_m W^{-1/2}."""
    mu_m = azimuthal_eigenvalue(op["az_radius"], mode_m, op["dp"])
    l_m = op["l_th"] + np.diag(op["az_rate"] * mu_m)
    sw = np.sqrt(op["areas"])
    sym_m = (sw[:, None] * l_m) * (1.0 / sw)[None, :]
    sym_m = 0.5 * (sym_m + sym_m.T)
    eigs, q_mat = np.linalg.eigh(sym_m)
    return l_m, eigs, q_mat


def apply_2d(op: dict[str, Any], u_2d: np.ndarray) -> np.ndarray:
    out = op["l_th"] @ u_2d
    if op["az_radius"] == 1:
        dphi = np.roll(u_2d, 1, axis=1) - 2.0 * u_2d + np.roll(u_2d, -1, axis=1)
    else:
        dphi = (
            -np.roll(u_2d, 2, axis=1)
            + 16.0 * np.roll(u_2d, 1, axis=1)
            - 30.0 * u_2d
            + 16.0 * np.roll(u_2d, -1, axis=1)
            - np.roll(u_2d, -2, axis=1)
        ) / 12.0
    return out + op["az_rate"][:, None] * dphi


def field_error_metrics(
    op: dict[str, Any], diff_2d: np.ndarray, ref_2d: np.ndarray
) -> dict[str, float]:
    t = op["theta"]
    nt = op["nt"]
    scale = float(np.max(np.abs(ref_2d)))
    abs_rel = np.abs(diff_2d) / scale
    band_mask = (t >= math.pi / 6.0) & (t <= 5.0 * math.pi / 6.0)
    pole_idx = [0, nt - 1]
    trans_idx = [1, 2, nt - 3, nt - 2]
    w2d = np.broadcast_to(op["areas"][:, None], diff_2d.shape)
    l2_num = neumaier_sum(w2d * (diff_2d**2))
    l2_den = neumaier_sum(w2d * (ref_2d**2))
    return {
        "band": float(np.max(abs_rel[band_mask, :])),
        "pole_rings": float(np.max(abs_rel[pole_idx, :])),
        "transition_rings": float(np.max(abs_rel[trans_idx, :])),
        "global_l2_w": math.sqrt(l2_num / l2_den),
        "global_linf": float(np.max(abs_rel)),
    }


def summarize_ladder(per_level: list[dict[str, float]]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for key in ("band", "pole_rings", "transition_rings", "global_l2_w", "global_linf"):
        errs = [lvl[key] for lvl in per_level]
        out[key] = {"errors": errs, "orders": orders(errs)}
    return out


def study_candidate(candidate: str) -> dict[str, Any]:
    ops = {nt: build_sphere_operator(candidate, nt, 2 * nt) for nt in LADDER}
    mode_cache: dict[tuple[int, int], tuple[np.ndarray, np.ndarray, np.ndarray]] = {}
    for nt in LADDER:
        for mode_m in (0, 1, 2):
            mode_cache[(nt, mode_m)] = mode_operator_and_eig(ops[nt], mode_m)

    # 1. Static truncation residual across all 5 harmonics
    static_rows = []
    for name, ell, mode_m, prof_fn in HARMONICS:
        lam_exact = -NU * ell * (ell + 1)
        per_level = []
        for nt in LADDER:
            op = ops[nt]
            f_th = prof_fn(op["theta"])
            cos_m = np.cos(mode_m * op["phi"])
            y_2d = f_th[:, None] * cos_m[None, :]
            ly_2d = apply_2d(op, y_2d)
            exact_2d = lam_exact * y_2d
            per_level.append(field_error_metrics(op, ly_2d - exact_2d, exact_2d))
        static_rows.append(
            {
                "mode": name,
                "degree": ell,
                "azimuthal_m": mode_m,
                **summarize_ladder(per_level),
            }
        )

    # 2. Elliptic Helmholtz (I - tau L_h) u_h = (I - tau L) u_exact
    helmholtz_by_tau = {}
    for tau in TIMES:
        tau_rows = []
        for name, ell, mode_m, prof_fn in HARMONICS:
            lam_exact = -NU * ell * (ell + 1)
            per_level = []
            max_solve_res = 0.0
            for nt in LADDER:
                op = ops[nt]
                l_m, _, _ = mode_cache[(nt, mode_m)]
                f_th = prof_fn(op["theta"])
                rhs_m = (1.0 - tau * lam_exact) * f_th
                mat = np.eye(nt, dtype=np.float64) - tau * l_m
                uh_m = np.linalg.solve(mat, rhs_m)
                rel_res = float(np.linalg.norm(mat @ uh_m - rhs_m) / np.linalg.norm(rhs_m))
                max_solve_res = max(max_solve_res, rel_res)

                cos_m = np.cos(mode_m * op["phi"])
                uh_2d = uh_m[:, None] * cos_m[None, :]
                ex_2d = f_th[:, None] * cos_m[None, :]
                per_level.append(field_error_metrics(op, uh_2d - ex_2d, ex_2d))
            tau_rows.append(
                {
                    "mode": name,
                    "degree": ell,
                    "azimuthal_m": mode_m,
                    "max_linear_solve_rel_res": max_solve_res,
                    **summarize_ladder(per_level),
                }
            )
        helmholtz_by_tau[f"tau={tau}"] = tau_rows

    # 3. Parabolic diffusion u_h(t) = exp(t L_h) u_0 vs exp(t lambda) u_0
    parabolic_by_t = {}
    for t_end in TIMES:
        t_rows = []
        for name, ell, mode_m, prof_fn in HARMONICS:
            lam_exact = -NU * ell * (ell + 1)
            per_level = []
            for nt in LADDER:
                op = ops[nt]
                _, eigs, q_mat = mode_cache[(nt, mode_m)]
                sw = np.sqrt(op["areas"])
                f_th = prof_fn(op["theta"])
                # Exact matrix exponential via W^{1/2} L_m W^{-1/2} = Q diag(eigs) Q^T
                uh_m = (1.0 / sw) * (q_mat @ (np.exp(t_end * eigs) * (q_mat.T @ (sw * f_th))))
                ex_m = math.exp(t_end * lam_exact) * f_th
                cos_m = np.cos(mode_m * op["phi"])
                uh_2d = uh_m[:, None] * cos_m[None, :]
                ex_2d = ex_m[:, None] * cos_m[None, :]
                per_level.append(field_error_metrics(op, uh_2d - ex_2d, ex_2d))
            t_rows.append(
                {
                    "mode": name,
                    "degree": ell,
                    "azimuthal_m": mode_m,
                    **summarize_ladder(per_level),
                }
            )
        parabolic_by_t[f"t={t_end}"] = t_rows

    # 4. Combined multi-harmonic parabolic field: accuracy + mass conservation + energy dissipation
    combined_by_t = {}
    for t_end in TIMES:
        per_level = []
        diagnostics = []
        for nt in LADDER:
            op = ops[nt]
            th = op["theta"]
            ph = op["phi"]
            sw = np.sqrt(op["areas"])
            w2d = np.broadcast_to(op["areas"][:, None], (nt, op["np"]))

            # u_0 = 1 + 0.8 Y10 + 0.6 Y20 + 0.5 Y11 + 0.25 Y22
            f0 = 1.0 + 0.8 * np.cos(th) + 0.6 * (1.5 * np.cos(th) ** 2 - 0.5)
            f1 = 0.5 * np.sin(th)
            f2 = 0.25 * (np.sin(th) ** 2)

            u0_2d = f0[:, None] + f1[:, None] * np.cos(ph)[None, :] + f2[:, None] * np.cos(2.0 * ph)[None, :]
            e1 = math.exp(-2.0 * NU * t_end)
            e2 = math.exp(-6.0 * NU * t_end)
            ex_2d = (
                (1.0 + e1 * 0.8 * np.cos(th) + e2 * 0.6 * (1.5 * np.cos(th) ** 2 - 0.5))[:, None]
                + (e1 * f1)[:, None] * np.cos(ph)[None, :]
                + (e2 * f2)[:, None] * np.cos(2.0 * ph)[None, :]
            )

            uh_2d = np.zeros_like(u0_2d)
            for mode_m, f_vec in ((0, f0), (1, f1), (2, f2)):
                _, eigs, q_mat = mode_cache[(nt, mode_m)]
                uh_m = (1.0 / sw) * (q_mat @ (np.exp(t_end * eigs) * (q_mat.T @ (sw * f_vec))))
                uh_2d += uh_m[:, None] * np.cos(mode_m * ph)[None, :]

            per_level.append(field_error_metrics(op, uh_2d - ex_2d, ex_2d))

            mass0 = neumaier_sum(w2d * u0_2d)
            mass_t = neumaier_sum(w2d * uh_2d)
            mass_drift = abs(mass_t - mass0) / abs(mass0)
            energy0 = 0.5 * neumaier_sum(w2d * (u0_2d**2))
            energy_t = 0.5 * neumaier_sum(w2d * (uh_2d**2))
            l_uh = apply_2d(op, uh_2d)
            dissipation_rate = neumaier_sum(w2d * uh_2d * l_uh)
            diagnostics.append(
                {
                    "nt": nt,
                    "np": op["np"],
                    "mass_rel_drift": mass_drift,
                    "energy_0": energy0,
                    "energy_t": energy_t,
                    "energy_monotone_nonincreasing": bool(energy_t <= energy0 + 1e-14 * energy0),
                    "weighted_dissipation_rate_u_W_Lu": dissipation_rate,
                    "dissipation_nonpositive": bool(dissipation_rate <= 1e-12 * energy0),
                }
            )
        combined_by_t[f"t={t_end}"] = {
            **summarize_ladder(per_level),
            "conservation_and_energy": diagnostics,
        }

    return {
        "static_truncation": static_rows,
        "elliptic_helmholtz": helmholtz_by_tau,
        "parabolic_diffusion": parabolic_by_t,
        "combined_multiharmonic_parabolic": combined_by_t,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Sphere FV4 transition-ring impact study")
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT, help="Output JSON path")
    args = parser.parse_args()

    t0 = time.perf_counter()
    r1 = study_candidate("Cand-Sphere-R1-Baseline")
    r2 = study_candidate("Cand-Sphere-R2-FV4")
    elapsed = time.perf_counter() - t0

    # Build a compact headline comparison of static vs elliptic vs parabolic on Y10, Y20, Y11, Y22
    def pick_mode(rows: list[dict[str, Any]], mode: str) -> dict[str, Any]:
        return next(r for r in rows if r["mode"] == mode)

    headline = {}
    for mode in ("Y10", "Y20", "Y11", "Y21", "Y22"):
        s2 = pick_mode(r2["static_truncation"], mode)
        h2 = pick_mode(r2["elliptic_helmholtz"]["tau=0.5"], mode)
        p2 = pick_mode(r2["parabolic_diffusion"]["t=0.5"], mode)
        h1 = pick_mode(r1["elliptic_helmholtz"]["tau=0.5"], mode)
        p1 = pick_mode(r1["parabolic_diffusion"]["t=0.5"], mode)
        headline[mode] = {
            "r2_static_band_min_order": min(s2["band"]["orders"]),
            "r2_static_transition_ring_orders": s2["transition_rings"]["orders"],
            "r2_static_global_l2_orders": s2["global_l2_w"]["orders"],
            "r2_helmholtz_tau0p5_band_orders": h2["band"]["orders"],
            "r2_helmholtz_tau0p5_global_l2_orders": h2["global_l2_w"]["orders"],
            "r2_helmholtz_tau0p5_nt128_global_l2_err": h2["global_l2_w"]["errors"][-1],
            "r1_helmholtz_tau0p5_nt128_global_l2_err": h1["global_l2_w"]["errors"][-1],
            "r2_parabolic_t0p5_band_orders": p2["band"]["orders"],
            "r2_parabolic_t0p5_global_l2_orders": p2["global_l2_w"]["orders"],
            "r2_parabolic_t0p5_nt128_global_l2_err": p2["global_l2_w"]["errors"][-1],
            "r1_parabolic_t0p5_nt128_global_l2_err": p1["global_l2_w"]["errors"][-1],
        }

    report = {
        "schema": "vigilode.mol_v2_r2.sphere_transition_ring_impact.v1",
        "parameters": {
            "radius": RADIUS,
            "diffusivity": DIFFUSIVITY,
            "nu": NU,
            "ladder_nt": LADDER,
            "times_and_taus": TIMES,
        },
        "execution_receipt": {
            "python_version": sys.version.split()[0],
            "numpy_version": np.__version__,
            "scipy_version": scipy.__version__,
            "platform": platform.platform(),
            "wall_time_seconds": elapsed,
        },
        "headline_comparison": headline,
        "Cand-Sphere-R1-Baseline": r1,
        "Cand-Sphere-R2-FV4": r2,
    }

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote {args.out} in {elapsed:.3f}s")
    print(json.dumps(headline, indent=2))


if __name__ == "__main__":
    main()
