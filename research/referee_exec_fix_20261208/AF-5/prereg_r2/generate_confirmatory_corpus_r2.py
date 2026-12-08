#!/usr/bin/env python3
"""Confirmatory DAE corpus generator for PREREG-AF5-MASS-FAST-DEFAULT-R2-20261208 (Attempt 2).

Generates 8 pre-fold constant-mass index-<=1 DAE instances (x 6 tolerances 1e-4..1e-9 = 48 cells)
plus 1 impasse instance (CM6R2I_vdp_reduced_impasse, 6 impasse cells). Deterministic seeded
construction strictly disjoint from:
  - RL-N18 spent corpus (CM1..CM6, CM6I; seeds 2026120702, 2026120703)
  - Calibration cases E1, E2, E3
  - AF-5a synthetic test problems (seed 0xAF50202612080001; n in {65, 128, 256})
Exercises orders both <= 64 (n in {2, 5, 30, 48}) and > 64 (n in {79, 96, 192}), including both
diagonal singular mass (n=96, 192) and dense consistent P1-FEM mass (n=79) above n=64.
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

import numpy as np

PREREG_ID = "PREREG-AF5-MASS-FAST-DEFAULT-R2-20261208"
TOLERANCE_LADDER = [1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]
ATOL_FACTOR = 1e-2  # Matches rl_n11_mass_gate.rs: atol = max(1e-12, 1e-2 * rtol)
GRID_POINTS = 11
SEED_CM2 = 2026120802
SEED_CM3 = 2026120803


def grid(t0: float, t1: float, k: int = GRID_POINTS) -> list[float]:
    return [float(t0 + (t1 - t0) * i / (k - 1)) for i in range(k)]


def build_cm2_matrices(seed: int = SEED_CM2) -> dict:
    rng = np.random.default_rng(seed)
    nd, na = 20, 10
    n = nd + na
    q_raw = rng.standard_normal((nd, nd))
    q, _ = np.linalg.qr(q_raw)
    eigs = -np.geomspace(2e-1, 8e3, nd)
    a11 = q @ np.diag(eigs) @ q.T
    a12 = 0.22 * rng.standard_normal((nd, na))
    a21 = 0.22 * rng.standard_normal((na, nd))
    q2, _ = np.linalg.qr(rng.standard_normal((na, na)))
    a22 = -(q2 @ np.diag(np.linspace(1.8, 4.5, na)) @ q2.T)

    A = np.zeros((n, n), dtype=float)
    A[:nd, :nd] = a11
    A[:nd, nd:] = a12
    A[nd:, :nd] = a21
    A[nd:, nd:] = a22

    M = np.zeros((n, n), dtype=float)
    for i in range(nd):
        M[i, i] = 1.0

    b0 = rng.uniform(-0.45, 0.45, size=n)
    b1 = rng.uniform(-0.28, 0.28, size=n)
    omega = 2.5

    y1_0 = np.linspace(0.15, 0.95, nd)
    b_t0 = b0.copy()  # sin(0) = 0
    y2_0 = -np.linalg.solve(a22, a21 @ y1_0 + b_t0[nd:])
    y0 = np.concatenate([y1_0, y2_0])
    resid0 = float(np.max(np.abs(a21 @ y1_0 + a22 @ y2_0 + b_t0[nd:])))
    assert resid0 < 1e-13, resid0

    return {
        "nd": nd,
        "na": na,
        "n": n,
        "M": M,
        "A": A,
        "b0": b0,
        "b1": b1,
        "omega": omega,
        "y0": y0,
    }


def build_p1_fem_matrices(n: int = 79) -> tuple[np.ndarray, np.ndarray, float]:
    h = 1.0 / (n + 1)
    M = np.zeros((n, n), dtype=float)
    K = np.zeros((n, n), dtype=float)
    for i in range(n):
        M[i, i] = 2.0 * h / 3.0
        K[i, i] = 2.0 / h
        if i + 1 < n:
            M[i, i + 1] = h / 6.0
            M[i + 1, i] = h / 6.0
            K[i, i + 1] = -1.0 / h
            K[i + 1, i] = -1.0 / h
    return M, K, h


def build_corpus() -> dict:
    # CM1R2: index-1 pendulum with new (g, L, theta0)
    g1 = 9.80665
    L1 = 1.25
    theta0 = -0.30
    dtheta0 = 0.0
    x0_1 = L1 * math.cos(theta0)
    y0_1 = L1 * math.sin(theta0)
    u0_1 = -L1 * math.sin(theta0) * dtheta0
    v0_1 = L1 * math.cos(theta0) * dtheta0
    lam0_1 = dtheta0 * dtheta0 - (g1 / L1) * math.sin(theta0)
    cm1_resid = abs(u0_1 * u0_1 + v0_1 * v0_1 - (x0_1 * x0_1 + y0_1 * y0_1) * lam0_1 - g1 * y0_1)
    assert cm1_resid < 1e-14, cm1_resid

    cm2 = build_cm2_matrices(SEED_CM2)
    rng_p = np.random.default_rng(SEED_CM3)
    u_p, _ = np.linalg.qr(rng_p.standard_normal((cm2["n"], cm2["n"])))
    v_p, _ = np.linalg.qr(rng_p.standard_normal((cm2["n"], cm2["n"])))
    s_p = np.linspace(0.65, 2.35, cm2["n"])
    P = u_p @ np.diag(s_p) @ v_p.T
    M3 = P @ cm2["M"]
    A3 = P @ cm2["A"]
    b0_3 = P @ cm2["b0"]
    b1_3 = P @ cm2["b1"]

    n5 = 79
    M5, K5, h5 = build_p1_fem_matrices(n5)
    x5 = np.array([(i + 1) * h5 for i in range(n5)], dtype=float)

    def make_cm4(cid: str, n: int) -> dict:
        x = np.linspace(0.0, 1.0, n)
        # Matches rl_n11_mass_gate.rs boundary constraints:
        # g_L(t) = 0.2 + 0.1*sin(omega*t) -> g_L(0) = 0.2
        # g_R(t) = 0.4 + 0.1*cos(omega*t) -> g_R(0) = 0.5
        y0 = 0.2 + 0.3 * x + 0.20 * np.sin(2.0 * np.pi * x) + 0.15 * np.sin(np.pi * x)
        y0[0] = 0.2
        y0[-1] = 0.5
        return {
            "id": cid,
            "kind": "cm4_rd_dirichlet_alg",
            "n": n,
            "t_span": [0.0, 0.45],
            "t_grid": grid(0.0, 0.45),
            "y0": y0.tolist(),
            "params": {"D": 0.045, "r": 1.6, "omega": 2.4},
            "is_impasse": False,
            "reference_kind": "dual_external_reduced_ode",
        }

    u0_vdp = 2.20
    v0_vdp = u0_vdp**3 / 3.0 - u0_vdp
    # Exact fold time for u' = -u/(u^2 - 1): t_fold = (u0^2 - 1)/2 - ln(u0) = 1.131543...
    t_fold = 0.5 * (u0_vdp * u0_vdp - 1.0) - math.log(u0_vdp)
    assert 0.90 < t_fold < 2.0, t_fold

    instances = [
        {
            "id": "CM1R2_pendulum_idx1",
            "kind": "cm1_pendulum_idx1",
            "n": 5,
            "t_span": [0.0, 2.2],
            "t_grid": grid(0.0, 2.2),
            "y0": [x0_1, y0_1, u0_1, v0_1, lam0_1],
            "params": {"g": g1, "L": L1, "theta0": theta0, "dtheta0": dtheta0},
            "is_impasse": False,
            "reference_kind": "dual_external_reduced_ode",
        },
        {
            "id": "CM2R2_linear_semiexplicit_s2",
            "kind": "cm2_linear_dae",
            "n": cm2["n"],
            "t_span": [0.0, 1.1],
            "t_grid": grid(0.0, 1.1),
            "y0": cm2["y0"].tolist(),
            "params": {
                "nd": cm2["nd"],
                "na": cm2["na"],
                "M_flat": cm2["M"].reshape(-1).tolist(),
                "A_flat": cm2["A"].reshape(-1).tolist(),
                "b0": cm2["b0"].tolist(),
                "b1": cm2["b1"].tolist(),
                "omega": cm2["omega"],
            },
            "is_impasse": False,
            "reference_kind": "closed_form_reduced_expm",
        },
        {
            "id": "CM3R2_left_transformed_s2",
            "kind": "cm3_linear_dae_transformed",
            "n": cm2["n"],
            "t_span": [0.0, 1.1],
            "t_grid": grid(0.0, 1.1),
            "y0": cm2["y0"].tolist(),
            "params": {
                "nd": cm2["nd"],
                "na": cm2["na"],
                "M_flat": M3.reshape(-1).tolist(),
                "A_flat": A3.reshape(-1).tolist(),
                "b0": b0_3.tolist(),
                "b1": b1_3.tolist(),
                "omega": cm2["omega"],
            },
            "is_impasse": False,
            "reference_kind": "closed_form_cm2_invariance",
        },
        make_cm4("CM4R2a_rd_dirichlet_alg_n48", 48),
        make_cm4("CM4R2b_rd_dirichlet_alg_n96", 96),
        make_cm4("CM4R2c_rd_dirichlet_alg_n192", 192),
        {
            "id": "CM5R2_p1fem_heat_multimode_n79",
            "kind": "cm5_p1fem_heat",
            "n": n5,
            "t_span": [0.0, 0.45],
            "t_grid": grid(0.0, 0.45),
            "y0": (
                0.75 * np.sin(np.pi * x5)
                - 0.35 * np.sin(2.0 * np.pi * x5)
                + 0.20 * np.sin(5.0 * np.pi * x5)
            ).tolist(),
            "params": {
                "h": h5,
                "D": 0.08,
                "modes": [
                    {"k": 1, "c0": 0.75, "amp": 0.45, "omega": 2.2},
                    {"k": 2, "c0": -0.35, "amp": 0.25, "omega": 4.4},
                    {"k": 5, "c0": 0.20, "amp": 0.15, "omega": 1.7},
                ],
                "M_flat": M5.reshape(-1).tolist(),
                "K_flat": K5.reshape(-1).tolist(),
            },
            "is_impasse": False,
            "reference_kind": "closed_form_generalized_eigen",
        },
        {
            "id": "CM6R2_vdp_reduced_prefold",
            "kind": "cm6_vdp_reduced",
            "n": 2,
            "t_span": [0.0, 0.90],
            "t_grid": grid(0.0, 0.90),
            "y0": [u0_vdp, v0_vdp],
            "params": {"u0": u0_vdp, "t_fold_exact": t_fold},
            "is_impasse": False,
            "reference_kind": "dual_external_reduced_ode",
        },
        {
            "id": "CM6R2I_vdp_reduced_impasse",
            "kind": "cm6_vdp_reduced",
            "n": 2,
            "t_span": [0.0, 2.0],
            "t_grid": grid(0.0, 2.0),
            "y0": [u0_vdp, v0_vdp],
            "params": {"u0": u0_vdp, "t_fold_exact": t_fold},
            "is_impasse": True,
            "reference_kind": "impasse_failure_expected",
        },
    ]

    return {
        "schema": "vigilode.prereg-af5-r2.confirmatory-corpus.v2",
        "prereg_id": PREREG_ID,
        "seeds": {"cm2": SEED_CM2, "cm3": SEED_CM3},
        "tolerance_ladder": TOLERANCE_LADDER,
        "atol_factor": ATOL_FACTOR,
        "atol_rule": "max(1e-12, 1e-2 * rtol)",
        "pre_fold_instances": sum(1 for c in instances if not c["is_impasse"]),
        "impasse_instances": sum(1 for c in instances if c["is_impasse"]),
        "total_pre_fold_cells": sum(1 for c in instances if not c["is_impasse"]) * len(TOLERANCE_LADDER),
        "n_gt_64_instances": [c["id"] for c in instances if (not c["is_impasse"]) and c["n"] > 64],
        "instances": instances,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    corpus = build_corpus()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(corpus, indent=2) + "\n")
    print(
        json.dumps(
            {
                "output": str(args.output),
                "prereg_id": corpus["prereg_id"],
                "pre_fold_instances": corpus["pre_fold_instances"],
                "impasse_instances": corpus["impasse_instances"],
                "total_pre_fold_cells": corpus["total_pre_fold_cells"],
                "n_gt_64_instances": corpus["n_gt_64_instances"],
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
