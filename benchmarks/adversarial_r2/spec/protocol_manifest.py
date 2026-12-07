#!/usr/bin/env python3
"""Canonical problem & protocol manifest for VIGILODE-ADV-BENCH-20261206.

Generates:
  1. research/vigilode_release/20261206_adversarial_bench/PROTOCOL_MANIFEST.json
  2. /home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json

All five language runners (Rust, Fortran, C, Julia, Python) consume the exact
evaluation grids, initial conditions, probe vectors, and tolerance ladders
emitted here so that zero drift is possible across ecosystems.
"""

from __future__ import annotations

import datetime as dt
import json
import math
import os
from pathlib import Path

WORKTREE = Path(__file__).resolve().parents[3]
PRESERVED = Path(
    os.environ.get(
        "VIGILODE_ADV_PRESERVED_DIR",
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench",
    )
)
OUT_MANIFEST = (
    WORKTREE
    / "research/vigilode_release/20261206_adversarial_bench/PROTOCOL_MANIFEST.json"
)
OUT_FIXTURES = PRESERVED / "spec_fixtures.json"

RTOLS = [1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9, 1e-10]
TARGETS = [1e-4, 1e-6, 1e-8, 1e-10]


def linspace(a: float, b: float, n: int) -> list[float]:
    if n <= 1:
        return [a]
    return [a + (b - a) * i / (n - 1) for i in range(n)]


def golden_grid(t0: float, t1: float, m: int) -> list[float]:
    """Irrational non-nodal evaluation grid including endpoints (t0, ..., t1)."""
    phi = (5.0 ** 0.5 - 1.0) * 0.5
    pts = [t0 + (t1 - t0) * ((k * phi) % 1.0) for k in range(1, m - 1)]
    pts.sort()
    return [t0] + pts + [t1]


def deterministic_probe_vec(n: int, seed: int) -> list[float]:
    """Deterministic unit-ish perturbation vector for JVP / Jacobian parity."""
    vals = [
        math.sin(1.234567 * (i + 1) + 0.713 * seed)
        + 0.35 * math.cos(0.417 * (i + 1) * (seed + 1))
        for i in range(n)
    ]
    norm = math.sqrt(sum(v * v for v in vals)) or 1.0
    return [v / norm for v in vals]


def build_cases() -> list[dict]:
    cases: list[dict] = []

    # ---- Suite A: Classic Stiff, Nonnormal, Zero-Crossing & Auto-Switching ODEs ----
    cases.append({
        "id": "A1_robertson_1e11",
        "suite": "A",
        "kind": "ode_dense",
        "n": 3,
        "t0": 0.0,
        "t1": 1.0e11,
        "t_eval": [0.0, 0.4, 4.0, 40.0, 400.0, 4.0e3, 4.0e4, 4.0e5, 4.0e6, 4.0e7, 4.0e9, 1.0e11],
        "y0": [1.0, 0.0, 0.0],
        "atol_factor": 1.0e-4,
        "atol_floor": 1.0e-14,
        "probe_t": 4.0,
        "probe_y": [0.85, 1.8e-5, 0.149982],
        "check_positivity": True,
        "check_mass_sum": 1.0,
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })
    cases.append({
        "id": "A2_hires",
        "suite": "A",
        "kind": "ode_dense",
        "n": 8,
        "t0": 0.0,
        "t1": 321.8122,
        "t_eval": [0.0, 0.5, 2.0, 8.0, 20.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 321.8122],
        "y0": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0057],
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 5.0,
        "probe_y": [0.7, 0.12, 0.05, 0.03, 0.02, 0.04, 0.01, 0.005],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })
    cases.append({
        "id": "A3_oregonator",
        "suite": "A",
        "kind": "ode_dense",
        "n": 3,
        "t0": 0.0,
        "t1": 360.0,
        "t_eval": linspace(0.0, 360.0, 12),
        "y0": [1.0, 2.0, 3.0],
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 10.0,
        "probe_y": [1.5, 1.2, 2.5],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
        "dvode_iopt0_diagnostic": True,
    })
    for cid, mu, t1 in [
        ("A4_vdp_mu10", 10.0, 20.0),
        ("A5_vdp_mu1000", 1000.0, 2000.0),
        ("A6_vdp_mu1e6", 1.0e6, 2.0e6),
    ]:
        cases.append({
            "id": cid,
            "suite": "A",
            "kind": "ode_dense",
            "n": 2,
            "t0": 0.0,
            "t1": t1,
            "t_eval": linspace(0.0, t1, 12),
            "y0": [2.0, 0.0],
            "params": {"mu": mu},
            "atol_factor": 1.0e-2,
            "atol_floor": 1.0e-12,
            "probe_t": 0.25 * t1,
            "probe_y": [1.3, -0.4],
            "wall_cap_s": 20.0 if mu >= 1e6 else 15.0,
            "leagues": ["L1_blackbox"],
            "dvode_iopt0_diagnostic": (cid == "A5_vdp_mu1000"),
        })
    cases.append({
        "id": "A7_pollution20",
        "suite": "A",
        "kind": "ode_dense",
        "n": 20,
        "t0": 0.0,
        "t1": 60.0,
        "t_eval": linspace(0.0, 60.0, 12),
        "y0": [
            0.0, 0.2, 0.0, 0.04, 0.0, 0.0, 0.1, 0.3, 0.01, 0.0,
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.007, 0.0, 0.0, 0.0,
        ],
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 5.0,
        "probe_y": [0.02 + 0.01 * ((i * 7) % 11) for i in range(20)],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })
    cases.append({
        "id": "A8_e5_ultrascale",
        "suite": "A",
        "kind": "ode_dense",
        "n": 4,
        "t0": 0.0,
        "t1": 1.0e11,
        "t_eval": [0.0, 1.0e1, 1.0e2, 1.0e3, 1.0e4, 1.0e5, 1.0e6, 1.0e7, 1.0e8, 1.0e9, 1.0e10, 1.0e11],
        "y0": [1.76e-3, 0.0, 0.0, 0.0],
        "atol_factor": 1.0e-16,
        "atol_floor": 1.0e-24,
        "probe_t": 1.0e3,
        "probe_y": [1.75e-3, 1.0e-10, 1.0e-10, 1.0e-12],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })
    cases.append({
        "id": "A9_regime_burst_oscillator",
        "suite": "A",
        "kind": "ode_switching",
        "n": 3,
        "t0": 0.0,
        "t1": 40.0,
        "t_eval": [0.0, 4.0, 5.0, 6.0, 12.0, 15.0, 16.0, 22.0, 25.0, 26.0, 33.0, 40.0],
        "y0": [0.2, 1.0, 0.0],
        "params": {"amp": 4000.0, "width": 0.45, "centers": [5.0, 15.0, 25.0], "kick": 0.35, "omega_kick": 2.3},
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 5.1,
        "probe_y": [0.35, -0.75, 5.1],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })
    cases.append({
        "id": "A10_kreiss_nonnormal_zerocross",
        "suite": "A",
        "kind": "ode_dense",
        "n": 16,
        "t0": 0.0,
        "t1": 10.0,
        "t_eval": linspace(0.0, 10.0, 12),
        "y0": [((-1.0) ** i) / (1.0 + 0.2 * i) for i in range(16)],
        "params": {"shear": 18.0, "omega": 6.0, "cubic": 0.05},
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 1.25,
        "probe_y": [0.5 * math.sin(i + 1.0) for i in range(16)],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })

    # ---- Suite B: Adversarial Interior Dense Output & Query-Density / Cache Stress ----
    cases.append({
        "id": "B1_midpoint_bubble_prothero",
        "suite": "B",
        "kind": "ode_dense_interior",
        "n": 2,
        "t0": 0.0,
        "t1": 10.0,
        "t_eval": golden_grid(0.0, 10.0, 64),
        "y0": [1.0, 0.0],
        "params": {"lambda": -1.0e4},
        "exact_solution": "cos_t_and_t",
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 2.5,
        "probe_y": [0.2, 2.5],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox", "L2_structured"],
    })
    cases.append({
        "id": "B2_midpoint_bubble_vdp50",
        "suite": "B",
        "kind": "ode_dense_interior",
        "n": 2,
        "t0": 0.0,
        "t1": 30.0,
        "t_eval": golden_grid(0.0, 30.0, 64),
        "y0": [2.0, 0.0],
        "params": {"mu": 50.0},
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 4.0,
        "probe_y": [1.4, -0.3],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })
    for n_b, cid_prefix in [(64, "B3_query_density_n64"), (256, "B4_query_density_n256")]:
        dx = 1.0 / (n_b + 1)
        y0_b = [math.sin(math.pi * (i + 1) * dx) for i in range(n_b)]
        probe_b = [0.6 * y + 0.1 * math.sin(2.0 * math.pi * (i + 1) * dx) for i, y in enumerate(y0_b)]
        for m_q in (16, 128, 1024):
            cases.append({
                "id": f"{cid_prefix}_m{m_q}",
                "suite": "B",
                "kind": "pde_banded_dense",
                "n": n_b,
                "ml": 1,
                "mu": 1,
                "t0": 0.0,
                "t1": 1.0,
                "t_eval": golden_grid(0.0, 1.0, m_q),
                "y0": y0_b,
                "params": {"diff": 0.05, "react": 2.0, "m_queries": m_q},
                "atol_factor": 1.0e-2,
                "atol_floor": 1.0e-12,
                "probe_t": 0.3,
                "probe_y": probe_b,
                "wall_cap_s": 20.0,
                "leagues": ["L1_blackbox", "L2_structured"],
            })

    # ---- Suite C: 1D/2D Banded, Periodic IMEX & Sparse (Fresh vs Reuse) PDEs ----
    for n_c, cid in [(256, "C1_imex6_noncommuting_band_n256"), (1024, "C2_imex6_noncommuting_band_n1024")]:
        dx = 1.0 / (n_c + 1)
        y0_c = [
            0.5 * math.sin(math.pi * (i + 1) * dx) + 0.25 * math.sin(3.0 * math.pi * (i + 1) * dx)
            for i in range(n_c)
        ]
        probe_c = [0.4 + 0.2 * math.sin(2.0 * math.pi * (i + 1) * dx) for i in range(n_c)]
        cases.append({
            "id": cid,
            "suite": "C",
            "kind": "pde_banded_imex",
            "n": n_c,
            "ml": 1,
            "mu": 1,
            "t0": 0.0,
            "t1": 1.0,
            "t_eval": linspace(0.0, 1.0, 12),
            "y0": y0_c,
            "params": {"d0": 0.02, "d1": 0.08, "adv": 0.5, "react": 25.0, "thresh": 0.25},
            "atol_factor": 1.0e-2,
            "atol_floor": 1.0e-12,
            "probe_t": 0.2,
            "probe_y": probe_c,
            "wall_cap_s": 25.0 if n_c == 1024 else 15.0,
            "leagues": ["L1_blackbox", "L2_structured"],
        })

    n_per = 256
    dx_per = 2.0 * math.pi / n_per
    y0_per = [0.5 + 0.4 * math.sin(i * dx_per) + 0.15 * math.cos(2.0 * i * dx_per) for i in range(n_per)]
    probe_per = [0.45 + 0.25 * math.cos(i * dx_per) for i in range(n_per)]
    cases.append({
        "id": "C3_periodic_burgers_react_n256",
        "suite": "C",
        "kind": "pde_periodic_imex",
        "n": n_per,
        "t0": 0.0,
        "t1": 1.0,
        "t_eval": linspace(0.0, 1.0, 12),
        "y0": y0_per,
        "params": {"nu": 0.05, "react": 4.0, "length": 2.0 * math.pi},
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 0.25,
        "probe_y": probe_per,
        "wall_cap_s": 20.0,
        "leagues": ["L1_blackbox", "L2_structured"],
    })

    for nx, ny, cid in [
        (16, 16, "C4_brusselator_2d_sparse_n512"),
        (32, 32, "C5_brusselator_2d_sparse_n2048"),
        (32, 64, "C6_brusselator_2d_sparse_n4096"),
    ]:
        n_tot = 2 * nx * ny
        y0_br = []
        probe_br = []
        for iy in range(ny):
            y_coord = (iy + 0.5) / ny
            for ix in range(nx):
                x_coord = (ix + 0.5) / nx
                u = 1.0 + 0.5 * math.sin(2.0 * math.pi * x_coord) * math.cos(math.pi * y_coord)
                v = 3.0 + 0.5 * math.cos(math.pi * x_coord) * math.sin(2.0 * math.pi * y_coord)
                y0_br.extend([u, v])
                probe_br.extend([0.9 * u + 0.1, 0.85 * v + 0.2])
        cases.append({
            "id": cid,
            "suite": "C",
            "kind": "pde_sparse_2d",
            "n": n_tot,
            "nx": nx,
            "ny": ny,
            "t0": 0.0,
            "t1": 2.0,
            "t_eval": [0.0, 2.0],
            "y0": y0_br,
            "params": {"a": 1.0, "b": 3.0, "alpha": 0.02, "b_reuse_seq": [2.8, 2.9, 3.0, 3.1, 3.2]},
            "atol_factor": 1.0e-2,
            "atol_floor": 1.0e-12,
            "probe_t": 0.5,
            "probe_y": probe_br,
            "wall_cap_s": 60.0 if n_tot >= 2048 else 25.0,
            "measure_workspace_reuse": True,
            "leagues": ["L1_blackbox", "L2_structured"],
        })

    # ---- Suite D: Same-PDE-Error (mol::v2_r2) & Matrix-Free Krylov Crossover (1T + 6T) ----
    cases.append({
        "id": "D1_helmholtz_3d_pnd",
        "suite": "D",
        "kind": "mol_v2_r2_factorial",
        "subkind": "helmholtz_3d_pnd",
        "t0": 0.0,
        "t1": 0.25,
        "grids_r1": [[8, 8, 8], [12, 12, 12], [16, 16, 16]],
        "grids_r2": [[8, 8, 8], [12, 12, 12]],
        "params": {"lengths": [1.0, 1.2, 0.9], "diff": [0.15, 0.12, 0.18], "decay": 1.5},
        "exact_solution": "manufactured_3d_pnd",
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "wall_cap_s": 60.0,
        "scaling_6t": True,
        "leagues": ["L2_structured"],
    })
    cases.append({
        "id": "D2_allen_cahn_2d",
        "suite": "D",
        "kind": "mol_v2_r2_factorial",
        "subkind": "allen_cahn_2d",
        "t0": 0.0,
        "t1": 0.5,
        "grids_r1": [[24, 24], [32, 32], [48, 48]],
        "grids_r2": [[16, 16], [24, 24], [32, 32]],
        "ref_grid": [64, 64],
        "params": {"eps": 0.08, "lengths": [1.0, 1.0]},
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "wall_cap_s": 60.0,
        "leagues": ["L2_structured"],
    })
    cases.append({
        "id": "D3_gray_scott_2d",
        "suite": "D",
        "kind": "mol_v2_r2_factorial",
        "subkind": "gray_scott_2d",
        "t0": 0.0,
        "t1": 2.0,
        "grids_r1": [[24, 24], [32, 32], [48, 48]],
        "grids_r2": [[16, 16], [24, 24], [32, 32]],
        "ref_grid": [64, 64],
        "params": {"du": 2.0e-4, "dv": 1.0e-4, "feed": 0.04, "kill": 0.06, "lengths": [1.0, 1.0]},
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "wall_cap_s": 60.0,
        "scaling_6t": True,
        "leagues": ["L2_structured"],
    })
    cases.append({
        "id": "D4_sphere_diffusion_band_y22",
        "suite": "D",
        "kind": "mol_v2_r2_factorial",
        "subkind": "sphere_y22",
        "t0": 0.0,
        "t1": 0.25,
        "grids_r1": [[16, 32], [24, 48], [32, 64]],
        "grids_r2": [[16, 32], [24, 48]],
        "params": {"diff": 0.2, "radius": 1.0, "mode": "Y22_band"},
        "exact_solution": "sphere_harmonic_l2",
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "wall_cap_s": 60.0,
        "leagues": ["L2_structured"],
    })
    cases.append({
        "id": "D5_sphere_diffusion_zonal_y10_adversarial",
        "suite": "D",
        "kind": "mol_v2_r2_factorial",
        "subkind": "sphere_y10_zonal",
        "t0": 0.0,
        "t1": 0.25,
        "grids_r1": [[16, 32], [24, 48], [32, 64]],
        "grids_r2": [[16, 32], [24, 48], [32, 64]],
        "params": {"diff": 0.2, "radius": 1.0, "mode": "Y10_zonal_adversarial"},
        "exact_solution": "sphere_harmonic_l1",
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "wall_cap_s": 60.0,
        "leagues": ["L2_structured"],
    })

    for n_f in (200, 400, 800, 1600):
        dx = 1.0 / (n_f + 1)
        y0_f = [math.sin(math.pi * (i + 1) * dx) for i in range(n_f)]
        probe_f = [0.7 * y for y in y0_f]
        cases.append({
            "id": f"D6_c5_fisher_kpp_n{n_f}",
            "suite": "D",
            "kind": "pde_c5_mf_crossover",
            "n": n_f,
            "ml": 1,
            "mu": 1,
            "t0": 0.0,
            "t1": 1.0,
            "t_eval": [0.0, 1.0],
            "y0": y0_f,
            "params": {"exact_c5_fisher": True},
            "atol_factor": 1.0e-2,
            "atol_floor": 1.0e-12,
            "probe_t": 0.3,
            "probe_y": probe_f,
            "wall_cap_s": 60.0 if n_f >= 800 else 25.0,
            "leagues": ["L1_blackbox", "L2_structured"],
        })

    nx_adr, ny_adr = 64, 64
    n_adr = nx_adr * ny_adr
    y0_adr = []
    probe_adr = []
    for iy in range(ny_adr):
        yc = (iy + 1.0) / (ny_adr + 1.0)
        for ix in range(nx_adr):
            xc = (ix + 1.0) / (nx_adr + 1.0)
            v = math.sin(math.pi * xc) * math.sin(math.pi * yc) + 0.25 * math.sin(2.0 * math.pi * xc) * math.sin(3.0 * math.pi * yc)
            y0_adr.append(v)
            probe_adr.append(0.8 * v)
    cases.append({
        "id": "D7_adr_2d_mf_n4096",
        "suite": "D",
        "kind": "pde_adr_2d_mf",
        "n": n_adr,
        "nx": nx_adr,
        "ny": ny_adr,
        "ml": nx_adr,
        "mu": nx_adr,
        "t0": 0.0,
        "t1": 0.5,
        "t_eval": [0.0, 0.5],
        "y0": y0_adr,
        "params": {"dx_diff": 0.02, "dy_diff": 0.02, "ax": 0.4, "ay": -0.3, "react": 4.0},
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 0.15,
        "probe_y": probe_adr,
        "wall_cap_s": 60.0,
        "scaling_6t": True,
        "leagues": ["L1_blackbox", "L2_structured"],
    })

    # ---- Suite E: Singular-Mass Index-1 DAEs & Adversarial Root/Polynomial Events ----
    cases.append({
        "id": "E1_robertson_dae",
        "suite": "E",
        "kind": "dae_mass_matrix",
        "n": 3,
        "t0": 0.0,
        "t1": 1.0e5,
        "t_eval": [0.0, 0.4, 4.0, 40.0, 400.0, 4.0e3, 2.0e4, 1.0e5],
        "y0": [1.0, 0.0, 0.0],
        "yp0": [-0.04, 0.04, 0.0],
        "mass_matrix_diag": [1.0, 1.0, 0.0],
        "atol_factor": 1.0e-4,
        "atol_floor": 1.0e-14,
        "probe_t": 4.0,
        "probe_y": [0.85, 1.8e-5, 0.149982],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })
    cases.append({
        "id": "E2_akzo_nobel_dae",
        "suite": "E",
        "kind": "dae_mass_matrix",
        "n": 6,
        "t0": 0.0,
        "t1": 180.0,
        "t_eval": linspace(0.0, 180.0, 12),
        "y0": [0.444, 0.00123, 0.0, 0.007, 0.0, 115.83 * 0.444 * 0.007],
        "mass_matrix_diag": [1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 10.0,
        "probe_y": [0.3, 0.002, 0.05, 0.005, 0.02, 115.83 * 0.3 * 0.005],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })
    cases.append({
        "id": "E3_transistor_amplifier_dae",
        "suite": "E",
        "kind": "dae_mass_matrix",
        "n": 8,
        "t0": 0.0,
        "t1": 0.2,
        "t_eval": linspace(0.0, 0.2, 12),
        "y0": [0.0, 3.0, 3.0, 6.0, 3.0, 3.0, 6.0, 0.0],
        "mass_non_diagonal": True,
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 0.01,
        "probe_y": [0.05, 2.95, 2.98, 5.9, 2.96, 2.97, 5.95, 0.02],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox"],
    })
    cases.append({
        "id": "E4_high_freq_oscillator_events",
        "suite": "E",
        "kind": "events_odd_crossing",
        "n": 2,
        "t0": 0.0,
        "t1": 20.0,
        "t_eval": linspace(0.0, 20.0, 12),
        "y0": [1.0, 0.0],
        "params": {"omega": 3.0, "zeta": 0.05, "threshold": 0.25},
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 1.0,
        "probe_y": [0.4, -1.2],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox", "L2_structured"],
    })
    cases.append({
        "id": "E5_grazing_double_root_events",
        "suite": "E",
        "kind": "events_grazing_double",
        "n": 2,
        "t0": 0.0,
        "t1": 10.0,
        "t_eval": linspace(0.0, 10.0, 12),
        "y0": [0.0, 1.0],
        "params": {"omega": 1.0, "tangent_level": 1.0, "double_eps": 1.0e-4},
        "exact_solution": "sin_t_cos_t",
        "atol_factor": 1.0e-2,
        "atol_floor": 1.0e-12,
        "probe_t": 1.5,
        "probe_y": [0.99, 0.07],
        "wall_cap_s": 15.0,
        "leagues": ["L1_blackbox", "L2_structured"],
    })

    for idx, c in enumerate(cases):
        if "n" in c:
            c["probe_v"] = deterministic_probe_vec(c["n"], idx + 1)
            te = c.get("t_eval", [])
            c["grid_scope"] = "endpoint_final_time" if len(te) == 2 else "dense_trajectory"
            c["len_t_eval"] = len(te)

    return cases


def main() -> None:
    cases = build_cases()
    protocol = {
        "schema": "vigilode.adversarial-bench.protocol-manifest.v1",
        "unit": "VIGILODE-ADV-BENCH-20261206",
        "generated_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "baseline_commit": "3c7a34b16c233ef834cf6ee23d2c6fa2dec2295b",
        "baseline_tree": "0b57b946348295f7ddf5f5b3dbe21f95eca34e48",
        "package_version": "0.3.0-exp.2",
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": False,
            "production_default_changed": False,
            "no_wave07": True,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": False,
        },
        "rtol_ladder": [1.0e-4, 1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8, 1.0e-9, 1.0e-10],
        "realized_rtol_ladders": {
            "ode_and_small_dense_n_le_64": [1.0e-4, 1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8, 1.0e-9, 1.0e-10],
            "medium_1d_pde_n_le_256": [1.0e-4, 1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8, 1.0e-9],
            "query_m1024_and_events": [1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8],
            "large_pde_n_ge_400": [1.0e-4, 1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8],
        },
        "accuracy_targets": TARGETS,
        "measurement_contract": {
            "warmups": 2,
            "retained_repeats": 7,
            "rotation_rule": "(base_shift_sha256 + block + slot) % num_active_arms across all 5 ecosystems via persistent workers",
            "primary_threads": 1,
            "primary_pinned_core": 2,
            "scaling_subtrack_suite": "D",
            "scaling_threads": 6,
            "scaling_pinned_cores": "0-5",
            "isa_target": "native_x86_64 (-march=native -fno-fast-math -ffp-contract=off for C/Fortran; target-cpu=native for Rust; --optimize=3 --math-mode=ieee for Julia; XLA float64 for JAX)",
            "parity_tolerance": 1.0e-12,
            "reference_dispute_metric": "max_k max_i |u1[k][i] - u2[k][i]| / max(1.0, max_{k,i} |u[k][i]|)",
            "reference_dispute_abs_cap": 1.0e-9,
            "reference_dispute_target_ratio": 0.01,
            "lens_a_max_err_ratio": 1.25,
            "bootstrap_draws": 10000,
            "timing_scopes": [
                "cold_process_seconds",
                "warm_single_solve_seconds",
                "workspace_reuse_solve_seconds",
            ],
            "terminal_states": [
                "COMPLETE_OK",
                "KRYLOV_EXHAUSTED",
                "STEP_LIMIT_EXCEEDED",
                "STAGNATION",
                "ACCURACY_REJECTED",
                "TIMEOUT_INCOMPLETE",
                "OUTPUT_GRID_UNSUPPORTED",
            ],
            "dvode_budget_policy": {
                "primary": "IOPT=1, IW(6)=100000, ITASK=5 single-step + TCRIT=t1 + DVINDY Nordsieck interpolation, native Fortran RHS/Jac",
                "historical_diagnostic": "IOPT=0, MXSTEP=500 (Suite A A3/A5 historical reproduction only; quarantined from league summaries)",
            },
            "leagues": {
                "L1_blackbox": "Standard zero-tuning entrypoints without custom preconditioning, IMEX splitting, FFT, or r=2 spatial changes.",
                "L2_structured": "Structure-informed / opt-in paths (prepared sparse reuse, IMEX/FFT, fortran_irkc IMEX-RKC, fortran_pirock, W6-C1/C2/C3, preconditioned/recycled Krylov, mol::v2_r2 4th-order operators, polynomial events) compared strictly against structured peers.",
            },
        },
        "adversarial_external_auditor": {
            "model": "claude-opus-5-5-high",
            "gate1": "Pre-Campaign Harness & Fairness Audit",
            "gate2": "Post-Campaign Statistical, Numerical & Counterexample Honesty Audit",
        },
        "case_count": len(cases),
        "cases": [
            {k: v for k, v in c.items() if k not in ("y0", "t_eval", "probe_y", "probe_v")}
            for c in cases
        ],
    }

    OUT_MANIFEST.parent.mkdir(parents=True, exist_ok=True)
    OUT_MANIFEST.write_text(json.dumps(protocol, indent=2) + "\n")
    OUT_FIXTURES.parent.mkdir(parents=True, exist_ok=True)
    OUT_FIXTURES.write_text(json.dumps({"cases": cases}, indent=2) + "\n")
    print(f"Wrote {len(cases)} cases to {OUT_MANIFEST} and {OUT_FIXTURES}")


if __name__ == "__main__":
    main()
