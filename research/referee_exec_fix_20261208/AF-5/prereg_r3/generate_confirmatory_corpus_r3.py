#!/usr/bin/env python3
"""Confirmatory DAE corpus generator for PREREG-AF5-MASS-FAST-DEFAULT-R3-20261208 (Attempt 3).

Generates 8 pre-fold constant-mass index-<=1 DAE instances (x 6 tolerances 1e-4..1e-9 = 48 cells)
plus 1 impasse instance (CM6R3I_vdp_reduced_impasse, 6 impasse cells). Deterministic seeded
construction strictly disjoint from:
  - RL-N18 Attempt 1 spent corpus (CM1..CM6, CM6I; seeds 2026120702, 2026120703)
  - AF-5 Attempt 2 spent corpus (CM1R2..CM6R2, CM6R2I; seeds 2026120802, 2026120803)
  - Calibration cases E1, E2, E3
  - AF-5a synthetic exclusions (seed 0xAF50202612080001; n in {65, 128, 256})
Exercises orders <= 64 (n in {2, 5, 36, 52}), 64 < n < 165 (n = 112), AND two n >= 165 instances
crossing faer's 128*128 par_threshold: dense consistent P1-FEM mass (n = 175) and diagonal
singular mass (n = 224).
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

import numpy as np

PREREG_ID = "PREREG-AF5-MASS-FAST-DEFAULT-R3-20261208"
TOLERANCE_LADDER = [1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]
ATOL_FACTOR = 1e-2  # Matches rl_n11_mass_gate.rs: atol = max(1e-12, 1e-2 * rtol)
GRID_POINTS = 11
SEED_CM2 = 2026120832
SEED_CM3 = 2026120833


def grid(t0: float, t1: float, k: int = GRID_POINTS) -> list[float]:
    return [float(t0 + (t1 - t0) * i / (k - 1)) for i in range(k)]


def build_cm2_matrices(seed: int = SEED_CM2) -> dict:
    rng = np.random.default_rng(seed)
    nd, na = 24, 12
    n = nd + na
    q_raw = rng.standard_normal((nd, nd))
    q, _ = np.linalg.qr(q_raw)
    eigs = -np.geomspace(1.5e-1, 6e3, nd)
    a11 = q @ np.diag(eigs) @ q.T
    a12 = 0.20 * rng.standard_normal((nd, na))
    a21 = 0.20 * rng.standard_normal((na, nd))
    q2, _ = np.linalg.qr(rng.standard_normal((na, na)))
    a22 = -(q2 @ np.diag(np.linspace(1.6, 4.2, na)) @ q2.T)

    A = np.zeros((n, n), dtype=float)
    A[:nd, :nd] = a11
    A[:nd, nd:] = a12
    A[nd:, :nd] = a21
    A[nd:, nd:] = a22

    M = np.zeros((n, n), dtype=float)
    for i in range(nd):
        M[i, i] = 1.0

    b0 = rng.uniform(-0.40, 0.40, size=n)
    b1 = rng.uniform(-0.25, 0.25, size=n)
    omega = 1.8

    y1_0 = np.linspace(0.25, 0.85, nd)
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


def build_p1_fem_matrices(n: int = 175) -> tuple[np.ndarray, np.ndarray, float]:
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
    # CM1R3: index-1 pendulum with fresh (g, L, theta0, dtheta0)
    g1 = 9.798
    L1 = 0.85
    theta0 = 0.42
    dtheta0 = -0.15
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
    s_p = np.linspace(0.75, 2.25, cm2["n"])
    P = u_p @ np.diag(s_p) @ v_p.T
    M3 = P @ cm2["M"]
    A3 = P @ cm2["A"]
    b0_3 = P @ cm2["b0"]
    b1_3 = P @ cm2["b1"]

    n5 = 175
    M5, K5, h5 = build_p1_fem_matrices(n5)
    x5 = np.array([(i + 1) * h5 for i in range(n5)], dtype=float)

    def make_cm4(cid: str, n: int) -> dict:
        x = np.linspace(0.0, 1.0, n)
        # Matches rl_n11_mass_gate.rs boundary constraints:
        # g_L(t) = 0.2 + 0.1*sin(omega*t) -> g_L(0) = 0.2
        # g_R(t) = 0.4 + 0.1*cos(omega*t) -> g_R(0) = 0.5
        y0 = 0.2 + 0.3 * x + 0.18 * np.sin(3.0 * np.pi * x) + 0.12 * np.sin(np.pi * x)
        y0[0] = 0.2
        y0[-1] = 0.5
        return {
            "id": cid,
            "kind": "cm4_rd_dirichlet_alg",
            "n": n,
            "t_span": [0.0, 0.40],
            "t_grid": grid(0.0, 0.40),
            "y0": y0.tolist(),
            "params": {"D": 0.04, "r": 1.4, "omega": 2.1},
            "is_impasse": False,
            "reference_kind": "dual_external_reduced_ode",
        }

    u0_vdp = 2.35
    v0_vdp = u0_vdp**3 / 3.0 - u0_vdp
    # Exact fold time for u' = -u/(u^2 - 1): t_fold = (u0^2 - 1)/2 - ln(u0) = 1.406835...
    t_fold = 0.5 * (u0_vdp * u0_vdp - 1.0) - math.log(u0_vdp)
    assert 1.10 < t_fold < 2.20, t_fold

    instances = [
        {
            "id": "CM1R3_pendulum_idx1",
            "kind": "cm1_pendulum_idx1",
            "n": 5,
            "t_span": [0.0, 1.85],
            "t_grid": grid(0.0, 1.85),
            "y0": [x0_1, y0_1, u0_1, v0_1, lam0_1],
            "params": {"g": g1, "L": L1, "theta0": theta0, "dtheta0": dtheta0},
            "is_impasse": False,
            "reference_kind": "dual_external_reduced_ode",
        },
        {
            "id": "CM2R3_linear_semiexplicit_s3",
            "kind": "cm2_linear_dae",
            "n": cm2["n"],
            "t_span": [0.0, 1.2],
            "t_grid": grid(0.0, 1.2),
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
            "id": "CM3R3_left_transformed_s3",
            "kind": "cm3_linear_dae_transformed",
            "n": cm2["n"],
            "t_span": [0.0, 1.2],
            "t_grid": grid(0.0, 1.2),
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
        make_cm4("CM4R3a_rd_dirichlet_alg_n52", 52),
        make_cm4("CM4R3b_rd_dirichlet_alg_n112", 112),
        make_cm4("CM4R3c_rd_dirichlet_alg_n224", 224),
        {
            "id": "CM5R3_p1fem_heat_multimode_n175",
            "kind": "cm5_p1fem_heat",
            "n": n5,
            "t_span": [0.0, 0.40],
            "t_grid": grid(0.0, 0.40),
            "y0": (
                0.70 * np.sin(np.pi * x5)
                - 0.30 * np.sin(3.0 * np.pi * x5)
                + 0.25 * np.sin(4.0 * np.pi * x5)
            ).tolist(),
            "params": {
                "h": h5,
                "D": 0.06,
                "modes": [
                    {"k": 1, "c0": 0.70, "amp": 0.40, "omega": 1.9},
                    {"k": 3, "c0": -0.30, "amp": 0.20, "omega": 3.7},
                    {"k": 4, "c0": 0.25, "amp": 0.15, "omega": 2.6},
                ],
                "M_flat": M5.reshape(-1).tolist(),
                "K_flat": K5.reshape(-1).tolist(),
            },
            "is_impasse": False,
            "reference_kind": "closed_form_generalized_eigen",
        },
        {
            "id": "CM6R3_vdp_reduced_prefold",
            "kind": "cm6_vdp_reduced",
            "n": 2,
            "t_span": [0.0, 1.10],
            "t_grid": grid(0.0, 1.10),
            "y0": [u0_vdp, v0_vdp],
            "params": {"u0": u0_vdp, "t_fold_exact": t_fold},
            "is_impasse": False,
            "reference_kind": "dual_external_reduced_ode",
        },
        {
            "id": "CM6R3I_vdp_reduced_impasse",
            "kind": "cm6_vdp_reduced",
            "n": 2,
            "t_span": [0.0, 2.20],
            "t_grid": grid(0.0, 2.20),
            "y0": [u0_vdp, v0_vdp],
            "params": {"u0": u0_vdp, "t_fold_exact": t_fold},
            "is_impasse": True,
            "reference_kind": "impasse_failure_expected",
        },
    ]

    return {
        "schema": "vigilode.prereg-af5-r3.confirmatory-corpus.v3",
        "prereg_id": PREREG_ID,
        "seeds": {"cm2": SEED_CM2, "cm3": SEED_CM3},
        "tolerance_ladder": TOLERANCE_LADDER,
        "atol_factor": ATOL_FACTOR,
        "atol_rule": "max(1e-12, 1e-2 * rtol)",
        "pre_fold_instances": sum(1 for c in instances if not c["is_impasse"]),
        "impasse_instances": sum(1 for c in instances if c["is_impasse"]),
        "total_pre_fold_cells": sum(1 for c in instances if not c["is_impasse"]) * len(TOLERANCE_LADDER),
        "n_gt_64_instances": [c["id"] for c in instances if (not c["is_impasse"]) and c["n"] > 64],
        "n_ge_165_spindle_regime_instances": [
            c["id"] for c in instances if (not c["is_impasse"]) and c["n"] >= 165
        ],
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
                "n_ge_165_spindle_regime_instances": corpus["n_ge_165_spindle_regime_instances"],
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
