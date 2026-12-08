#!/usr/bin/env python3
"""Independent reference generator for PREREG-AF5-MASS-FAST-DEFAULT-R2-20261208 (Attempt 2).

Closed-form analytical references where available (CM2R2, CM3R2, CM5R2); two independent
non-VigilODE external solvers (SciPy Radau + SciPy DOP853 or BDF at rtol=1e-13, atol=1e-15)
on the index-reduced ODEs otherwise (CM1R2, CM4R2a/b/c, CM6R2), checking the frozen dispute
rule (absolute cap 1e-9, target ratio 0.01 * min_rtol = 1e-11).
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np
from scipy.integrate import solve_ivp
from scipy.linalg import expm
from scipy.sparse import diags


def grid_rel_diff(a: np.ndarray, b: np.ndarray) -> float:
    denom = max(1.0, float(np.max(np.abs(a))), float(np.max(np.abs(b))))
    return float(np.max(np.abs(a - b)) / denom)


def ref_cm1(inst: dict) -> dict:
    p = inst["params"]
    g = float(p["g"])
    L = float(p["L"])
    theta0 = float(p["theta0"])
    dtheta0 = float(p.get("dtheta0", 0.0))
    t_grid = np.array(inst["t_grid"], dtype=float)

    # Index-reduced pendulum ODE in polar angle theta (x = L cos(theta), y = L sin(theta)):
    # theta'' = -(g / L) cos(theta),  lam = theta'^2 - (g / L) sin(theta).
    def rhs(_t, z):
        th, dth = z
        return [dth, -(g / L) * np.cos(th)]

    s1 = solve_ivp(rhs, inst["t_span"], [theta0, dtheta0], method="DOP853", t_eval=t_grid, rtol=1e-13, atol=1e-15)
    s2 = solve_ivp(rhs, inst["t_span"], [theta0, dtheta0], method="Radau", t_eval=t_grid, rtol=1e-13, atol=1e-15)
    assert s1.success and s2.success

    def lift(sol):
        th, dth = sol.y[0], sol.y[1]
        x = L * np.cos(th)
        y = L * np.sin(th)
        u = -L * np.sin(th) * dth
        v = L * np.cos(th) * dth
        lam = dth * dth - (g / L) * np.sin(th)
        return np.vstack([x, y, u, v, lam]).T

    y1, y2 = lift(s1), lift(s2)
    assert np.max(np.abs(y1[0] - np.array(inst["y0"], dtype=float))) < 1e-13
    dispute = grid_rel_diff(y1, y2)
    return {"method": "dual_external(DOP853,Radau)", "dispute": dispute, "y_grid": y1.tolist()}


def ref_cm2_closed_form(inst: dict) -> dict:
    p = inst["params"]
    nd, na = p["nd"], p["na"]
    n = nd + na
    A = np.array(p["A_flat"], dtype=float).reshape(n, n)
    b0 = np.array(p["b0"], dtype=float)
    b1 = np.array(p["b1"], dtype=float)
    omega = float(p["omega"])
    y0 = np.array(inst["y0"], dtype=float)
    t_grid = np.array(inst["t_grid"], dtype=float)

    a11, a12 = A[:nd, :nd], A[:nd, nd:]
    a21, a22 = A[nd:, :nd], A[nd:, nd:]
    inv_a22 = np.linalg.inv(a22)
    a_red = a11 - a12 @ inv_a22 @ a21
    c0 = b0[:nd] - a12 @ inv_a22 @ b0[nd:]
    c1 = b1[:nd] - a12 @ inv_a22 @ b1[nd:]

    p_const = -np.linalg.solve(a_red, c0)
    block = np.block([[a_red, omega * np.eye(nd)], [-omega * np.eye(nd), a_red]])
    rhs_p = np.concatenate([-c1, np.zeros(nd)])
    sol_p = np.linalg.solve(block, rhs_p)
    p_sin, p_cos = sol_p[:nd], sol_p[nd:]

    y1_h0 = y0[:nd] - (p_const + p_cos)
    rows = []
    for t in t_grid:
        y1 = expm(t * a_red) @ y1_h0 + p_const + p_sin * np.sin(omega * t) + p_cos * np.cos(omega * t)
        bt2 = b0[nd:] + b1[nd:] * np.sin(omega * t)
        y2 = -inv_a22 @ (a21 @ y1 + bt2)
        rows.append(np.concatenate([y1, y2]))
    y_cf = np.array(rows)
    assert np.max(np.abs(y_cf[0] - y0)) < 1e-12

    def rhs_red(t, z):
        return a_red @ z + c0 + c1 * np.sin(omega * t)

    s_check = solve_ivp(
        rhs_red,
        inst["t_span"],
        y0[:nd],
        method="Radau",
        jac=lambda _t, _z: a_red,
        t_eval=t_grid,
        rtol=1e-13,
        atol=1e-15,
    )
    assert s_check.success
    rows_chk = []
    for idx, t in enumerate(t_grid):
        y1 = s_check.y[:, idx]
        bt2 = b0[nd:] + b1[nd:] * np.sin(omega * t)
        y2 = -inv_a22 @ (a21 @ y1 + bt2)
        rows_chk.append(np.concatenate([y1, y2]))
    dispute = grid_rel_diff(y_cf, np.array(rows_chk))
    return {"method": "closed_form_expm_vs_Radau", "dispute": dispute, "y_grid": y_cf.tolist()}


def ref_cm4(inst: dict) -> dict:
    n = inst["n"]
    D = float(inst["params"]["D"])
    r = float(inst["params"]["r"])
    omega = float(inst["params"]["omega"])
    dx = 1.0 / (n - 1)
    inv_dx2 = 1.0 / (dx * dx)
    t_grid = np.array(inst["t_grid"], dtype=float)
    y0 = np.array(inst["y0"], dtype=float)
    z0 = y0[1:-1]

    def gL(t):
        return 0.2 + 0.1 * np.sin(omega * t)

    def gR(t):
        return 0.4 + 0.1 * np.cos(omega * t)

    def rhs(t, z):
        uL, uR = gL(t), gR(t)
        out = np.empty_like(z)
        out[0] = D * inv_dx2 * (uL - 2.0 * z[0] + z[1]) + r * z[0] * (1.0 - z[0])
        out[1:-1] = D * inv_dx2 * (z[:-2] - 2.0 * z[1:-1] + z[2:]) + r * z[1:-1] * (1.0 - z[1:-1])
        out[-1] = D * inv_dx2 * (z[-2] - 2.0 * z[-1] + uR) + r * z[-1] * (1.0 - z[-1])
        return out

    m = n - 2
    off = np.full(m - 1, D * inv_dx2)

    def jac(_t, z):
        main = -2.0 * D * inv_dx2 + r * (1.0 - 2.0 * z)
        return diags([off, main, off], [-1, 0, 1], format="csc")

    s1 = solve_ivp(rhs, inst["t_span"], z0, method="Radau", jac=jac, t_eval=t_grid, rtol=1e-13, atol=1e-15)
    s2 = solve_ivp(rhs, inst["t_span"], z0, method="BDF", jac=jac, t_eval=t_grid, rtol=1e-13, atol=1e-15)
    assert s1.success and s2.success

    def lift(sol):
        rows = []
        for idx, t in enumerate(t_grid):
            full = np.empty(n, dtype=float)
            full[0] = gL(t)
            full[1:-1] = sol.y[:, idx]
            full[-1] = gR(t)
            rows.append(full)
        return np.array(rows)

    y1, y2 = lift(s1), lift(s2)
    dispute = grid_rel_diff(y1, y2)
    return {"method": "dual_external(Radau,BDF)", "dispute": dispute, "y_grid": y1.tolist()}


def ref_cm5(inst: dict) -> dict:
    p = inst["params"]
    n = inst["n"]
    h = float(p["h"])
    D = float(p["D"])
    t_grid = np.array(inst["t_grid"], dtype=float)
    x = np.array([(i + 1) * h for i in range(n)], dtype=float)
    rows = np.zeros((len(t_grid), n), dtype=float)
    for m in p["modes"]:
        k = int(m["k"])
        c0 = float(m["c0"])
        amp = float(m["amp"])
        omega = float(m["omega"])
        ck = np.cos(k * np.pi * h)
        lam = D * (6.0 / (h * h)) * (1.0 - ck) / (2.0 + ck)
        denom = lam * lam + omega * omega
        c_hom = c0 + amp * omega / denom
        vk = np.sin(k * np.pi * x)
        for idx, t in enumerate(t_grid):
            at = c_hom * np.exp(-lam * t) + amp * (lam * np.sin(omega * t) - omega * np.cos(omega * t)) / denom
            rows[idx] += at * vk

    M = np.array(p["M_flat"], dtype=float).reshape(n, n)
    K = np.array(p["K_flat"], dtype=float).reshape(n, n)
    invM = np.linalg.inv(M)
    A = -D * (invM @ K)
    mode_vecs = [(float(m["amp"]), float(m["omega"]), np.sin(int(m["k"]) * np.pi * x)) for m in p["modes"]]

    def rhs(t, y):
        f_mode = np.zeros(n, dtype=float)
        for amp, omega, vk in mode_vecs:
            f_mode += amp * np.sin(omega * t) * vk
        return A @ y + f_mode

    s2 = solve_ivp(
        rhs,
        inst["t_span"],
        np.array(inst["y0"]),
        method="Radau",
        jac=lambda _t, _y: A,
        t_eval=t_grid,
        rtol=1e-13,
        atol=1e-15,
    )
    assert s2.success
    dispute = grid_rel_diff(rows, s2.y.T)
    return {"method": "closed_form_generalized_eigen_vs_Radau", "dispute": dispute, "y_grid": rows.tolist()}


def ref_cm6(inst: dict) -> dict:
    t_grid = np.array(inst["t_grid"], dtype=float)
    y0_0 = float(inst["y0"][0])

    def rhs(_t, z):
        u = z[0]
        return [-u / (u * u - 1.0)]

    s1 = solve_ivp(rhs, inst["t_span"], [y0_0], method="DOP853", t_eval=t_grid, rtol=1e-13, atol=1e-15)
    s2 = solve_ivp(rhs, inst["t_span"], [y0_0], method="Radau", t_eval=t_grid, rtol=1e-13, atol=1e-15)
    assert s1.success and s2.success

    def lift(sol):
        u = sol.y[0]
        v = u**3 / 3.0 - u
        return np.vstack([u, v]).T

    y1, y2 = lift(s1), lift(s2)
    dispute = grid_rel_diff(y1, y2)
    return {"method": "dual_external(DOP853,Radau)", "dispute": dispute, "y_grid": y1.tolist()}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--corpus", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()

    corpus = json.loads(args.corpus.read_text())
    min_rtol = min(float(r) for r in corpus["tolerance_ladder"])
    target_cap = 0.01 * min_rtol
    abs_cap = 1e-9

    refs = {}
    cm2_ref = None
    for inst in corpus["instances"]:
        cid = inst["id"]
        if inst["is_impasse"]:
            refs[cid] = {"method": "impasse_expected_failure", "dispute": 0.0, "y_grid": None}
            continue
        kind = inst["kind"]
        if kind == "cm1_pendulum_idx1":
            r = ref_cm1(inst)
        elif kind == "cm2_linear_dae":
            r = ref_cm2_closed_form(inst)
            cm2_ref = r
        elif kind == "cm3_linear_dae_transformed":
            assert cm2_ref is not None
            r = {
                "method": "closed_form_cm2_invariance_T2.1",
                "dispute": cm2_ref["dispute"],
                "y_grid": cm2_ref["y_grid"],
            }
        elif kind == "cm4_rd_dirichlet_alg":
            r = ref_cm4(inst)
        elif kind == "cm5_p1fem_heat":
            r = ref_cm5(inst)
        elif kind == "cm6_vdp_reduced":
            r = ref_cm6(inst)
        else:
            raise ValueError(f"unknown kind {kind}")
        if r["dispute"] > abs_cap or r["dispute"] > target_cap:
            raise RuntimeError(
                f"Reference dispute exceeded frozen rule on {cid}: {r['dispute']} "
                f"(abs_cap={abs_cap}, target_cap={target_cap})"
            )
        refs[cid] = r

    out = {
        "schema": "vigilode.prereg-af5-r2.references.v2",
        "prereg_id": corpus["prereg_id"],
        "dispute_rule": {"abs_cap": abs_cap, "target_ratio": 0.01, "target_cap": target_cap},
        "references": refs,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(out, indent=2) + "\n")
    print(json.dumps({cid: {"method": v["method"], "dispute": v["dispute"]} for cid, v in refs.items()}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
