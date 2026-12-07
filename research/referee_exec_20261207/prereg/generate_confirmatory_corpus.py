#!/usr/bin/env python3
"""Confirmatory DAE corpus generator for PREREG-RL-N11-MASS-FAST-DEFAULT-20261207 (Q4).

Generates 8 pre-fold constant-mass index-<=1 DAE instances (x 6 tolerances 1e-4..1e-9 = 48 cells)
plus 1 impasse instance (CM6I_vdp_reduced_impasse). Deterministic seeded construction.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path

import numpy as np

TOLERANCE_LADDER = [1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]
ATOL_FACTOR = 1e-3  # Frozen E-suite DAE atol rule (atol = max(1e-12, 1e-3 * rtol))
GRID_POINTS = 11


def grid(t0: float, t1: float, k: int = GRID_POINTS) -> list[float]:
    return [float(t0 + (t1 - t0) * i / (k - 1)) for i in range(k)]


def build_cm2_matrices(seed: int = 2026120702) -> dict:
    rng = np.random.default_rng(seed)
    nd, na = 16, 8
    n = nd + na
    # Seeded orthogonal basis Q for symmetric negative-definite stiff block in [-1e4, -1e-1]
    q_raw = rng.standard_normal((nd, nd))
    q, _ = np.linalg.qr(q_raw)
    eigs = -np.geomspace(1e-1, 1e4, nd)
    a11 = q @ np.diag(eigs) @ q.T
    a12 = 0.25 * rng.standard_normal((nd, na))
    a21 = 0.25 * rng.standard_normal((na, nd))
    q2, _ = np.linalg.qr(rng.standard_normal((na, na)))
    a22 = -(q2 @ np.diag(np.linspace(1.5, 4.0, na)) @ q2.T)

    A = np.zeros((n, n), dtype=float)
    A[:nd, :nd] = a11
    A[:nd, nd:] = a12
    A[nd:, :nd] = a21
    A[nd:, nd:] = a22

    M = np.zeros((n, n), dtype=float)
    for i in range(nd):
        M[i, i] = 1.0

    b0 = rng.uniform(-0.5, 0.5, size=n)
    b1 = rng.uniform(-0.3, 0.3, size=n)
    omega = 2.0

    # Consistent initial state at t=0: A21 y1(0) + A22 y2(0) + b2(0) = 0
    y1_0 = np.linspace(0.2, 1.0, nd)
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


def build_p1_fem_matrices(n: int = 63) -> tuple[np.ndarray, np.ndarray, float]:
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
    cm2 = build_cm2_matrices()
    # Seeded well-conditioned nonsingular dense left transform P for CM3
    rng_p = np.random.default_rng(2026120703)
    u_p, _ = np.linalg.qr(rng_p.standard_normal((cm2["n"], cm2["n"])))
    v_p, _ = np.linalg.qr(rng_p.standard_normal((cm2["n"], cm2["n"])))
    s_p = np.linspace(0.7, 2.3, cm2["n"])
    P = u_p @ np.diag(s_p) @ v_p.T
    M3 = P @ cm2["M"]
    A3 = P @ cm2["A"]
    b0_3 = P @ cm2["b0"]
    b1_3 = P @ cm2["b1"]

    M5, K5, h5 = build_p1_fem_matrices(63)
    x5 = np.array([(i + 1) * h5 for i in range(63)], dtype=float)

    def make_cm4(cid: str, n: int) -> dict:
        x = np.linspace(0.0, 1.0, n)
        # g_L(t) = 0.2 + 0.1*sin(2*t), g_R(t) = 0.4 + 0.1*cos(2*t)
        # At t=0: g_L(0) = 0.2, g_R(0) = 0.5
        y0 = 0.2 + 0.3 * x + 0.25 * np.sin(np.pi * x)
        y0[0] = 0.2
        y0[-1] = 0.5
        return {
            "id": cid,
            "kind": "cm4_rd_dirichlet_alg",
            "n": n,
            "t_span": [0.0, 0.5],
            "t_grid": grid(0.0, 0.5),
            "y0": y0.tolist(),
            "params": {"D": 0.05, "r": 1.5, "omega": 2.0},
            "is_impasse": False,
            "reference_kind": "dual_external_reduced_ode",
        }

    instances = [
        {
            "id": "CM1_pendulum_idx1",
            "kind": "cm1_pendulum_idx1",
            "n": 5,
            "t_span": [0.0, 2.0],
            "t_grid": grid(0.0, 2.0),
            "y0": [1.0, 0.0, 0.0, 0.0, 0.0],
            "params": {"g": 9.81, "L": 1.0},
            "is_impasse": False,
            "reference_kind": "dual_external_reduced_ode",
        },
        {
            "id": "CM2_linear_semiexplicit_s1",
            "kind": "cm2_linear_dae",
            "n": cm2["n"],
            "t_span": [0.0, 1.0],
            "t_grid": grid(0.0, 1.0),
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
            "id": "CM3_left_transformed_s1",
            "kind": "cm3_linear_dae_transformed",
            "n": cm2["n"],
            "t_span": [0.0, 1.0],
            "t_grid": grid(0.0, 1.0),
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
        make_cm4("CM4a_rd_dirichlet_alg_n64", 64),
        make_cm4("CM4b_rd_dirichlet_alg_n256", 256),
        {
            "id": "CM5a_p1fem_heat_mode1_n63",
            "kind": "cm5_p1fem_heat",
            "n": 63,
            "t_span": [0.0, 0.5],
            "t_grid": grid(0.0, 0.5),
            "y0": np.sin(np.pi * x5).tolist(),
            "params": {
                "h": h5,
                "D": 0.1,
                "modes": [{"k": 1, "c0": 1.0, "amp": 0.5, "omega": 3.0}],
                "M_flat": M5.reshape(-1).tolist(),
                "K_flat": K5.reshape(-1).tolist(),
            },
            "is_impasse": False,
            "reference_kind": "closed_form_generalized_eigen",
        },
        {
            "id": "CM5b_p1fem_heat_multimode_n63",
            "kind": "cm5_p1fem_heat",
            "n": 63,
            "t_span": [0.0, 0.5],
            "t_grid": grid(0.0, 0.5),
            "y0": (
                0.8 * np.sin(np.pi * x5)
                + 0.4 * np.sin(3.0 * np.pi * x5)
                - 0.2 * np.sin(7.0 * np.pi * x5)
            ).tolist(),
            "params": {
                "h": h5,
                "D": 0.1,
                "modes": [
                    {"k": 1, "c0": 0.8, "amp": 0.4, "omega": 2.0},
                    {"k": 3, "c0": 0.4, "amp": 0.3, "omega": 5.0},
                    {"k": 7, "c0": -0.2, "amp": 0.2, "omega": 1.5},
                ],
                "M_flat": M5.reshape(-1).tolist(),
                "K_flat": K5.reshape(-1).tolist(),
            },
            "is_impasse": False,
            "reference_kind": "closed_form_generalized_eigen",
        },
        {
            "id": "CM6_vdp_reduced_prefold",
            "kind": "cm6_vdp_reduced",
            "n": 2,
            "t_span": [0.0, 0.70],
            "t_grid": grid(0.0, 0.70),
            "y0": [2.0, 2.0**3 / 3.0 - 2.0],
            "params": {},
            "is_impasse": False,
            "reference_kind": "dual_external_reduced_ode",
        },
        {
            "id": "CM6I_vdp_reduced_impasse",
            "kind": "cm6_vdp_reduced",
            "n": 2,
            "t_span": [0.0, 2.0],
            "t_grid": grid(0.0, 2.0),
            "y0": [2.0, 2.0**3 / 3.0 - 2.0],
            "params": {},
            "is_impasse": True,
            "reference_kind": "impasse_failure_expected",
        },
    ]

    return {
        "schema": "vigilode.prereg-rl-n11.confirmatory-corpus.v1",
        "prereg_id": "PREREG-RL-N11-MASS-FAST-DEFAULT-20261207",
        "tolerance_ladder": TOLERANCE_LADDER,
        "atol_factor": ATOL_FACTOR,
        "pre_fold_instances": sum(1 for c in instances if not c["is_impasse"]),
        "impasse_instances": sum(1 for c in instances if c["is_impasse"]),
        "total_pre_fold_cells": sum(1 for c in instances if not c["is_impasse"]) * len(TOLERANCE_LADDER),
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
                "pre_fold_instances": corpus["pre_fold_instances"],
                "impasse_instances": corpus["impasse_instances"],
                "total_pre_fold_cells": corpus["total_pre_fold_cells"],
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
