"""Independent 50-digit Decimal exact / Taylor matrix-exponential and analytical oracle.

Strictly independent from every Rust solver candidate so NO candidate is ever its own
reference. Used both to build SakanaAI/AutoSim ground-truth trajectories (`trajectories.npz`)
and to verify `ORACLE.json` errors across all development problems.
"""

from __future__ import annotations

from decimal import Decimal, getcontext
from typing import Any


def decimal_expm_2x2_vec(
    mat: tuple[tuple[str, str], tuple[str, str]],
    y0: tuple[str, str],
    t: str,
    prec: int = 50,
    terms: int = 80,
) -> list[float]:
    """Compute `exp(t * A) @ y0` for a 2x2 matrix to 50 decimal digits via scaling-and-squaring
    + exact Decimal Taylor series (zero SciPy/Rust solver dependency)."""
    getcontext().prec = prec
    A = [[Decimal(mat[0][0]), Decimal(mat[0][1])], [Decimal(mat[1][0]), Decimal(mat[1][1])]]
    td = Decimal(t)
    tA = [[td * A[r][c] for c in (0, 1)] for r in (0, 1)]
    norm = max(abs(tA[0][0]) + abs(tA[0][1]), abs(tA[1][0]) + abs(tA[1][1]))
    s = 0
    while norm > Decimal("0.25"):
        norm /= Decimal(2)
        s += 1
    scale = Decimal(2) ** s
    M = [[tA[r][c] / scale for c in (0, 1)] for r in (0, 1)]

    # Taylor series for exp(M)
    E = [[Decimal(1), Decimal(0)], [Decimal(0), Decimal(1)]]
    term = [[Decimal(1), Decimal(0)], [Decimal(0), Decimal(1)]]
    for k in range(1, terms + 1):
        kd = Decimal(k)
        nxt = [
            [
                (term[0][0] * M[0][0] + term[0][1] * M[1][0]) / kd,
                (term[0][0] * M[0][1] + term[0][1] * M[1][1]) / kd,
            ],
            [
                (term[1][0] * M[0][0] + term[1][1] * M[1][0]) / kd,
                (term[1][0] * M[0][1] + term[1][1] * M[1][1]) / kd,
            ],
        ]
        term = nxt
        E = [[E[r][c] + term[r][c] for c in (0, 1)] for r in (0, 1)]
        if max(abs(term[r][c]) for r in (0, 1) for c in (0, 1)) < Decimal(10) ** (-(prec - 4)):
            break

    # Square s times
    for _ in range(s):
        E = [
            [
                E[0][0] * E[0][0] + E[0][1] * E[1][0],
                E[0][0] * E[0][1] + E[0][1] * E[1][1],
            ],
            [
                E[1][0] * E[0][0] + E[1][1] * E[1][0],
                E[1][0] * E[0][1] + E[1][1] * E[1][1],
            ],
        ]
    v0, v1 = Decimal(y0[0]), Decimal(y0[1])
    out0 = E[0][0] * v0 + E[0][1] * v1
    out1 = E[1][0] * v0 + E[1][1] * v1
    return [float(out0), float(out1)]


def autosim_stiff_coupled_trajectory(
    y0: tuple[float, float],
    coupling: float,
    dt: float,
    n_steps: int,
) -> list[list[float]]:
    """50-digit exact reference trajectory for the AutoSim VigilODE stiff coupled system:
      u' = -(2 + 40 c) u + (1 - 20 c) v
      v' =  (2 + 10 c) u - (3 + 15 c) v
    Returns shape `(n_steps + 1, 2)` starting at t = 0."""
    getcontext().prec = 50
    cd = Decimal(repr(coupling))
    a00 = str(-(Decimal(2) + Decimal(40) * cd))
    a01 = str(Decimal(1) - Decimal(20) * cd)
    a10 = str(Decimal(2) + Decimal(10) * cd)
    a11 = str(-(Decimal(3) + Decimal(15) * cd))
    mat = ((a00, a01), (a10, a11))
    y0_s = (repr(y0[0]), repr(y0[1]))
    states = [[float(y0[0]), float(y0[1])]]
    for k in range(1, n_steps + 1):
        tk = str(Decimal(k) * Decimal(repr(dt)))
        states.append(decimal_expm_2x2_vec(mat, y0_s, tk))
    return states


def build_independent_oracle_bundle() -> dict[str, Any]:
    """Build exact 50-digit analytical references for the core verification benchmark."""
    getcontext().prec = 50
    e_m5 = float((-Decimal(5)).exp())
    e_m1 = float((-Decimal(1)).exp())
    nc_t1 = decimal_expm_2x2_vec((("-2", "0"), ("2", "-3")), ("1.3", "-0.7"), "1")
    return {
        "schema": "vigilode.autosim.oracle.v1",
        "precision_digits": 50,
        "method": "independent_decimal50_scaling_squaring_taylor_and_closed_form",
        "references": {
            "scalar_linear_decay_t1": {"y_exact": [e_m5], "formula": "exp(-5)"},
            "noncommuting_split_e_h0_l_h0_t1": {
                "y_exact": nc_t1,
                "formula": "exp(1 * (E_H0 + L_H0)) @ [1.3, -0.7]",
            },
            "nonautonomous_index1_dae_t1": {
                "y_exact": [float(Decimal(2) * Decimal(repr(e_m1))), float(Decimal(3) * Decimal(repr(e_m1)))],
                "formula": "[(1+t)exp(-t), (2+t)exp(-t)] at t=1",
            },
            "autosim_stiff_dev_sample_c0p25_t0p4": {
                "y_exact": autosim_stiff_coupled_trajectory((1.0, -0.5), 0.25, 0.02, 20)[-1],
                "formula": "50-digit exp(0.4 * A(c=0.25)) @ [1.0, -0.5]",
            },
        },
    }
