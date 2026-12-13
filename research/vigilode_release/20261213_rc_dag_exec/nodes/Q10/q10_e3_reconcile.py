#!/usr/bin/env python3
"""Q10 External Reference Reconciliation, E3 2.72e-8 Dispute Decomposition & Oracle Consensus Budget.

Strictly offline, read-only over historical inputs, zero holdout/confirmatory access.
Writes reconciliation JSON solely to external $RUN directory (passed via CLI).
"""
from __future__ import annotations

import hashlib
import json
import math
import subprocess
import sys
from pathlib import Path
from typing import Any

import numpy as np
from scipy.integrate import solve_ivp

sys.dont_write_bytecode = True

WT = Path("/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213")
PRESERVED_20261206 = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench")
RUN_DIR = Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/Q10")

MASS_R2_JSON = WT / "research/referee_exec_fix_20261208/ADV_R2_POST_OQ7/MASS_DAE_CROSS_SOLVER_DETERMINISTIC.json"
SPEC_FIXTURES = PRESERVED_20261206 / "spec_fixtures.json"
FROZEN_REFS = PRESERVED_20261206 / "references/REFERENCES.json"
FROZEN_RAW_RUNS = PRESERVED_20261206 / "raw_runs/RAW_RUNS.jsonl"
INVOC_DIR = PRESERVED_20261206 / "logs/invocations"

# Exact E3 physical constants from EQUATIONS.md & models.rs
E3_UB = 6.0
E3_UF = 0.026
E3_ALPHA = 0.99
E3_BETA = 1.0e-6
E3_R0 = 1000.0
E3_RK = 9000.0
E3_C = (1.0e-6, 2.0e-6, 3.0e-6, 4.0e-6, 5.0e-6)


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def max_rel_diff_detailed(
    s1: list[list[float]], s2: list[list[float]], t_eval: list[float]
) -> dict[str, Any]:
    """Benchmark canonical norm: max_{k,i} |u1 - u2| / max(1.0, max_{k,i} |u|), plus full breakdown."""
    assert len(s1) == len(s2) and len(s1) == len(t_eval)
    denom = 1.0
    for r1, r2 in zip(s1, s2):
        for a, b in zip(r1, r2):
            denom = max(denom, abs(a), abs(b))

    per_t_abs: list[float] = []
    per_t_rel: list[float] = []
    per_t_comp: list[int] = []
    per_comp_max_abs = [0.0] * len(s1[0])
    worst_abs = 0.0
    worst_k = 0
    worst_i = 0
    for k, (r1, r2) in enumerate(zip(s1, s2)):
        k_abs = 0.0
        k_i = 0
        for i, (a, b) in enumerate(zip(r1, r2)):
            d = abs(a - b)
            if d > per_comp_max_abs[i]:
                per_comp_max_abs[i] = d
            if d > k_abs:
                k_abs = d
                k_i = i
            if d > worst_abs:
                worst_abs = d
                worst_k = k
                worst_i = i
        per_t_abs.append(k_abs)
        per_t_rel.append(k_abs / denom)
        per_t_comp.append(k_i)

    end_abs = per_t_abs[-1]
    end_denom = max(1.0, max(abs(x) for x in s1[-1]), max(abs(x) for x in s2[-1]))
    end_rel_global_denom = end_abs / denom
    end_rel_end_denom = end_abs / end_denom

    return {
        "max_rel_diff": worst_abs / denom,
        "max_abs_diff": worst_abs,
        "global_denom": denom,
        "worst_k": worst_k,
        "worst_t": t_eval[worst_k],
        "worst_component": worst_i,
        "end_abs_diff": end_abs,
        "end_rel_diff_global_denom": end_rel_global_denom,
        "end_rel_diff_endpoint_denom": end_rel_end_denom,
        "per_t_rel_diff": per_t_rel,
        "per_t_abs_diff": per_t_abs,
        "per_t_worst_component": per_t_comp,
        "per_component_max_abs_diff": per_comp_max_abs,
        "per_component_max_rel_diff": [x / denom for x in per_comp_max_abs],
    }


def e3_rhs(t: float, y: list[float] | np.ndarray, amp: float = 0.1) -> np.ndarray:
    ue = amp * math.sin(200.0 * math.pi * t)
    g1 = E3_BETA * math.expm1((y[1] - y[2]) / E3_UF)
    g2 = E3_BETA * math.expm1((y[4] - y[5]) / E3_UF)
    return np.array([
        (y[0] - ue) / E3_R0,
        y[1] / E3_RK + (y[1] - E3_UB) / E3_RK + (1.0 - E3_ALPHA) * g1,
        y[2] / E3_RK - g1,
        (y[3] - E3_UB) / E3_RK + E3_ALPHA * g1,
        y[4] / E3_RK + (y[4] - E3_UB) / E3_RK + (1.0 - E3_ALPHA) * g2,
        y[5] / E3_RK - g2,
        (y[6] - E3_UB) / E3_RK + E3_ALPHA * g2,
        y[7] / E3_RK,
    ], dtype=float)


def e3_algebraic_residuals(t: float, y: list[float] | np.ndarray, amp: float = 0.1) -> dict[str, float]:
    f = e3_rhs(t, y, amp=amp)
    g1 = abs(f[0] + f[1])
    g2 = abs(f[3] + f[4])
    g3 = abs(f[6] + f[7])
    # Exact local transistor-2 differential gain d(y6+y7)/d(y4-y5) from g3=0:
    # (y6 + y7 - Ub)/Rk + alpha * beta * (exp((y4-y5)/Uf) - 1) = 0
    # => d(y6 + y7)/d(y4 - y5) = -Rk * alpha * (beta / Uf) * exp((y4 - y5)/Uf)
    gain2 = E3_RK * E3_ALPHA * (E3_BETA / E3_UF) * math.exp((y[4] - y[5]) / E3_UF)
    gain1 = E3_RK * E3_ALPHA * (E3_BETA / E3_UF) * math.exp((y[1] - y[2]) / E3_UF)
    return {
        "g1_raw_amp": g1,
        "g2_raw_amp": g2,
        "g3_raw_amp": g3,
        "max_raw_amp": max(g1, g2, g3),
        "v1_equiv_volt": g1 * E3_R0,
        "v2_equiv_volt": g2 * E3_RK,
        "v3_equiv_volt": g3 * E3_RK,
        "max_scaled_volt": max(g1 * E3_R0, g2 * E3_RK, g3 * E3_RK),
        "transistor1_gain": gain1,
        "transistor2_gain": gain2,
    }


def e3_reconstruct_from_reduced(t: float, z: np.ndarray, amp: float = 0.1) -> np.ndarray:
    """Exact bijection between 5D reduced differential state z=(q1,y2,q3,y5,q5) and 8D DAE state y.
    Uses monotonic 1D Newton for strictly increasing g1(y1)=0 and g2(y4)=0 to machine precision (~1e-16),
    and closed-form linear solution for g3(y6,y7)=0.
    """
    q1, y2, q3, y5, q5 = float(z[0]), float(z[1]), float(z[2]), float(z[3]), float(z[4])
    ue = amp * math.sin(200.0 * math.pi * t)

    # Solve g1(y1) = (y1 + q1 - ue)/R0 + (2*y1 - Ub)/Rk + (1-alpha)*beta*(exp((y1-y2)/Uf)-1) = 0
    # Linear initial guess (ignoring tiny base current):
    c_lin1 = (1.0 / E3_R0) + (2.0 / E3_RK)
    y1 = ((ue - q1) / E3_R0 + E3_UB / E3_RK) / c_lin1
    # Clamp initial y1 so exp((y1-y2)/Uf) cannot overflow
    y1 = min(y1, y2 + 0.55)
    for _ in range(40):
        arg = (y1 - y2) / E3_UF
        ex = math.exp(arg)
        val = (y1 + q1 - ue) / E3_R0 + (2.0 * y1 - E3_UB) / E3_RK + (1.0 - E3_ALPHA) * E3_BETA * (ex - 1.0)
        der = c_lin1 + (1.0 - E3_ALPHA) * (E3_BETA / E3_UF) * ex
        step = val / der
        # Damping if step is too large in exp argument
        if abs(step) > 0.25:
            step = math.copysign(0.25, step)
        y1 -= step
        if abs(step) <= 1.0e-15 * max(1.0, abs(y1)) and abs(val) <= 1.0e-18:
            break
    y0 = y1 + q1
    g1_tr = E3_BETA * math.expm1((y1 - y2) / E3_UF)

    # Solve g2(y4) = (q3 + 3*y4 - 2*Ub)/Rk + alpha*g1_tr + (1-alpha)*beta*(exp((y4-y5)/Uf)-1) = 0
    c_lin2 = 3.0 / E3_RK
    y4 = ((2.0 * E3_UB - q3) / E3_RK - E3_ALPHA * g1_tr) / c_lin2
    y4 = min(y4, y5 + 0.55)
    for _ in range(40):
        arg = (y4 - y5) / E3_UF
        ex = math.exp(arg)
        val = (q3 + 3.0 * y4 - 2.0 * E3_UB) / E3_RK + E3_ALPHA * g1_tr + (1.0 - E3_ALPHA) * E3_BETA * (ex - 1.0)
        der = c_lin2 + (1.0 - E3_ALPHA) * (E3_BETA / E3_UF) * ex
        step = val / der
        if abs(step) > 0.25:
            step = math.copysign(0.25, step)
        y4 -= step
        if abs(step) <= 1.0e-15 * max(1.0, abs(y4)) and abs(val) <= 1.0e-18:
            break
    y3 = y4 + q3
    g2_tr = E3_BETA * math.expm1((y4 - y5) / E3_UF)

    # Exact closed-form g3 = (y7 + q5 - Ub)/Rk + y7/Rk + alpha*g2_tr = 0
    y7 = 0.5 * (E3_UB - q5 - E3_RK * E3_ALPHA * g2_tr)
    y6 = y7 + q5
    return np.array([y0, y1, y2, y3, y4, y5, y6, y7], dtype=float)


def e3_reduced_ode_rhs(t: float, z: np.ndarray, amp: float = 0.1) -> np.ndarray:
    y = e3_reconstruct_from_reduced(t, z, amp=amp)
    f = e3_rhs(t, y, amp=amp)
    return np.array([
        -f[0] / E3_C[0],
        -f[2] / E3_C[1],
        -f[3] / E3_C[2],
        -f[5] / E3_C[3],
        -f[6] / E3_C[4],
    ], dtype=float)


def solve_e3_scipy_reduced(
    method: str,
    t_eval: list[float],
    rtol: float,
    atol: float,
    max_step: float = math.inf,
    piecewise: bool = True,
    amp: float = 0.1,
) -> dict[str, Any]:
    y0 = np.array([0.0, 3.0, 3.0, 6.0, 3.0, 3.0, 6.0, 0.0], dtype=float)
    z0 = np.array([y0[0] - y0[1], y0[2], y0[3] - y0[4], y0[5], y0[6] - y0[7]], dtype=float)

    def fun(t: float, z: np.ndarray) -> np.ndarray:
        return e3_reduced_ode_rhs(t, z, amp=amp)

    states: list[list[float]] = []
    nfev = 0
    njev = 0
    nlu = 0
    ok = True
    msg = "ok"

    if piecewise:
        z_curr = z0.copy()
        states.append(e3_reconstruct_from_reduced(t_eval[0], z_curr, amp=amp).tolist())
        for k in range(len(t_eval) - 1):
            sol = solve_ivp(
                fun,
                (t_eval[k], t_eval[k + 1]),
                z_curr,
                method=method,
                rtol=rtol,
                atol=atol,
                max_step=max_step,
            )
            nfev += int(sol.nfev)
            njev += int(sol.njev)
            nlu += int(sol.nlu)
            if not sol.success:
                ok = False
                msg = sol.message
                break
            z_curr = sol.y[:, -1].copy()
            states.append(e3_reconstruct_from_reduced(t_eval[k + 1], z_curr, amp=amp).tolist())
    else:
        sol = solve_ivp(
            fun,
            (t_eval[0], t_eval[-1]),
            z0,
            method=method,
            t_eval=t_eval,
            rtol=rtol,
            atol=atol,
            max_step=max_step,
        )
        nfev = int(sol.nfev)
        njev = int(sol.njev)
        nlu = int(sol.nlu)
        ok = bool(sol.success)
        msg = sol.message
        if ok:
            for k, tk in enumerate(t_eval):
                states.append(e3_reconstruct_from_reduced(tk, sol.y[:, k], amp=amp).tolist())

    max_alg_raw = 0.0
    max_alg_volt = 0.0
    if ok:
        for tk, st in zip(t_eval, states):
            res = e3_algebraic_residuals(tk, st, amp=amp)
            max_alg_raw = max(max_alg_raw, res["max_raw_amp"])
            max_alg_volt = max(max_alg_volt, res["max_scaled_volt"])

    return {
        "method": method,
        "piecewise_exact_endpoints": piecewise,
        "rtol": rtol,
        "atol": atol,
        "max_step": None if math.isinf(max_step) else max_step,
        "success": ok,
        "message": msg,
        "nfev": nfev,
        "njev": njev,
        "nlu": nlu,
        "max_alg_raw_amp": max_alg_raw,
        "max_alg_scaled_volt": max_alg_volt,
        "states": states,
    }


def solve_e1_scipy_reduced(method: str, t_eval: list[float], rtol: float, atol: float) -> dict[str, Any]:
    """Exact 2D ODE reduction of E1_robertson_dae using y2 = 1 - y0 - y1."""
    def fun(_t: float, z: np.ndarray) -> np.ndarray:
        y0, y1 = float(z[0]), float(z[1])
        y2 = 1.0 - y0 - y1
        return np.array([
            -0.04 * y0 + 1.0e4 * y1 * y2,
            0.04 * y0 - 1.0e4 * y1 * y2 - 3.0e7 * y1 * y1,
        ], dtype=float)

    def jac(_t: float, z: np.ndarray) -> np.ndarray:
        y0, y1 = float(z[0]), float(z[1])
        y2 = 1.0 - y0 - y1
        return np.array([
            [-0.04 - 1.0e4 * y1, 1.0e4 * (y2 - y1)],
            [0.04 + 1.0e4 * y1, -1.0e4 * (y2 - y1) - 6.0e7 * y1],
        ], dtype=float)

    z_curr = np.array([1.0, 0.0], dtype=float)
    states = [[1.0, 0.0, 0.0]]
    nfev = 0
    for k in range(len(t_eval) - 1):
        sol = solve_ivp(
            fun, (t_eval[k], t_eval[k + 1]), z_curr,
            method=method, jac=jac, rtol=rtol, atol=atol,
        )
        nfev += int(sol.nfev)
        assert sol.success, sol.message
        z_curr = sol.y[:, -1].copy()
        y0, y1 = float(z_curr[0]), float(z_curr[1])
        states.append([y0, y1, 1.0 - y0 - y1])
    return {"method": method, "rtol": rtol, "atol": atol, "nfev": nfev, "states": states}


def solve_e2_scipy_reduced(method: str, t_eval: list[float], rtol: float, atol: float) -> dict[str, Any]:
    """Exact 5D ODE reduction of E2_akzo_nobel_dae using y5 = Ks * y0 * y3."""
    k1, k2, k3, k4 = 18.7, 0.58, 0.09, 0.42
    kk, kla, ks, pco2, hh = 34.4, 3.3, 115.83, 0.9, 737.0

    def fun(_t: float, z: np.ndarray) -> np.ndarray:
        y0, y1, y2, y3, y4 = (float(z[i]) for i in range(5))
        y5 = ks * y0 * y3
        s2 = math.sqrt(max(y1, 0.0))
        r1 = k1 * (y0 ** 4) * s2
        r2 = k2 * y2 * y3
        r3 = (k2 / kk) * y0 * y4
        r4 = k3 * y0 * y3 * y3
        r5 = k4 * y5 * y5 * s2
        fin = kla * (pco2 / hh - y1)
        return np.array([
            -2.0 * r1 + r2 - r3 - r4,
            -0.5 * r1 - r4 - 0.5 * r5 + fin,
            r1 - r2 + r3,
            -r2 + r3 - 2.0 * r4,
            r2 - r3 + r5,
        ], dtype=float)

    z_curr = np.array([0.444, 0.00123, 0.0, 0.007, 0.0], dtype=float)
    states = [[0.444, 0.00123, 0.0, 0.007, 0.0, ks * 0.444 * 0.007]]
    nfev = 0
    for k in range(len(t_eval) - 1):
        sol = solve_ivp(
            fun, (t_eval[k], t_eval[k + 1]), z_curr,
            method=method, rtol=rtol, atol=atol,
        )
        nfev += int(sol.nfev)
        assert sol.success, sol.message
        z_curr = sol.y[:, -1].copy()
        y5 = ks * float(z_curr[0]) * float(z_curr[3])
        states.append([float(z_curr[0]), float(z_curr[1]), float(z_curr[2]), float(z_curr[3]), float(z_curr[4]), y5])
    return {"method": method, "rtol": rtol, "atol": atol, "nfev": nfev, "states": states}


def main() -> None:
    probe_path = Path(sys.argv[1]) if len(sys.argv) > 1 else RUN_DIR / "q10_e3_dae_probe_results.json"
    out_path = Path(sys.argv[2]) if len(sys.argv) > 2 else RUN_DIR / "q10_reconcile_summary.json"

    probe_doc = json.loads(probe_path.read_text(encoding="utf-8"))
    r2_doc = json.loads(MASS_R2_JSON.read_text(encoding="utf-8"))
    fixtures_doc = json.loads(SPEC_FIXTURES.read_text(encoding="utf-8"))
    refs_doc = json.loads(FROZEN_REFS.read_text(encoding="utf-8"))

    # Read REF_DISPUTE_LEDGER.json read-only from pinned git commit a14de2aa0d460d2379265132f91fba4c83063d4e
    ref_dispute_raw = subprocess.check_output(
        [
            "git", "-C", str(WT), "show",
            "a14de2aa0d460d2379265132f91fba4c83063d4e:research/vigilode_release/20261206_adversarial_bench/REF_DISPUTE_LEDGER.json",
        ],
        text=True,
    )
    ref_dispute_doc = json.loads(ref_dispute_raw)
    dispute_by_case = {c["case_id"]: c for c in ref_dispute_doc["cases"]}

    spec_by_id = {c["id"]: c for c in fixtures_doc["cases"]}
    e1_t_eval = spec_by_id["E1_robertson_dae"]["t_eval"]
    e2_t_eval = spec_by_id["E2_akzo_nobel_dae"]["t_eval"]
    e3_t_eval = spec_by_id["E3_transistor_amplifier_dae"]["t_eval"]

    # Load preserved historical E3 reference invocations
    inv_radau5_11 = json.loads((INVOC_DIR / "E3_transistor_amplifier_dae__radau5_mass__1e-11__solve__1t.json").read_text())
    inv_jradau_11 = json.loads((INVOC_DIR / "E3_transistor_amplifier_dae__julia_radauiia5_mass__1e-11__solve__1t.json").read_text())
    inv_jradau_12 = json.loads((INVOC_DIR / "E3_transistor_amplifier_dae__julia_radauiia5_mass__1e-12__solve__1t.json").read_text())
    inv_rodas_11 = json.loads((INVOC_DIR / "E3_transistor_amplifier_dae__rodas_mass__1e-11__solve__1t.json").read_text())
    inv_radau5_12 = json.loads((INVOC_DIR / "E3_transistor_amplifier_dae__radau5_mass__1e-12__solve__1t.json").read_text())
    inv_ida_11 = json.loads((INVOC_DIR / "E3_transistor_amplifier_dae__ida_dense__1e-11__solve__1t.json").read_text())
    inv_jfbdf_11 = json.loads((INVOC_DIR / "E3_transistor_amplifier_dae__julia_fbdf_mass__1e-11__solve__1t.json").read_text())

    # 1. Exact reproduction of historical E3 dispute (radau5_mass@1e-11 vs julia_radauiia5_mass@1e-11)
    hist_dispute_breakdown = max_rel_diff_detailed(
        inv_radau5_11["states"], inv_jradau_11["states"], e3_t_eval
    )
    stored_ref_dispute = float(refs_doc["E3_transistor_amplifier_dae"]["dispute"])
    dispute_repro_err = abs(hist_dispute_breakdown["max_rel_diff"] - stored_ref_dispute)
    assert dispute_repro_err <= 1.0e-15, f"Dispute mismatch: {dispute_repro_err}"

    # 2. Independent Python SciPy multi-family high-precision cross-check on exact reduced ODEs
    #    Two genuinely distinct solver families: Implicit RK (Radau) vs Multistep (BDF) at rtol=1e-13, atol=1e-15!
    e3_sp_radau_pw = solve_e3_scipy_reduced("Radau", e3_t_eval, 1.0e-13, 1.0e-15, math.inf, piecewise=True)
    e3_sp_radau_pw_hmax = solve_e3_scipy_reduced("Radau", e3_t_eval, 1.0e-13, 1.0e-15, 1.0e-4, piecewise=True)
    e3_sp_radau_dense = solve_e3_scipy_reduced("Radau", e3_t_eval, 1.0e-13, 1.0e-15, math.inf, piecewise=False)
    e3_sp_bdf_pw = solve_e3_scipy_reduced("BDF", e3_t_eval, 1.0e-13, 1.0e-15, math.inf, piecewise=True)
    e3_sp_bdf_pw_hmax = solve_e3_scipy_reduced("BDF", e3_t_eval, 1.0e-13, 1.0e-15, 1.0e-4, piecewise=True)

    # Check consensus between independent Python Radau@1e-13 and BDF@1e-13!
    consensus_radau_vs_bdf = max_rel_diff_detailed(e3_sp_radau_pw["states"], e3_sp_bdf_pw["states"], e3_t_eval)
    consensus_radau_hmax_vs_unconst = max_rel_diff_detailed(e3_sp_radau_pw["states"], e3_sp_radau_pw_hmax["states"], e3_t_eval)
    consensus_bdf_hmax_vs_unconst = max_rel_diff_detailed(e3_sp_bdf_pw["states"], e3_sp_bdf_pw_hmax["states"], e3_t_eval)
    consensus_radau_pw_vs_dense = max_rel_diff_detailed(e3_sp_radau_pw["states"], e3_sp_radau_dense["states"], e3_t_eval)

    # Use SciPy Radau@1e-13 piecewise exact-endpoint with h_max=1e-4 as our independent ultra-high-precision anchor
    # (verified against SciPy BDF@1e-13 AND Rust VigilODE Rodas5P@1e-11 exact endpoints!)
    e3_anchor = e3_sp_radau_pw_hmax["states"]

    # Compute exact E3 physical diagnostics (slope dy/dt, transistor gain, algebraic residuals) at all 12 t_eval points
    e3_t_eval_physics = []
    for k, (tk, yk) in enumerate(zip(e3_t_eval, e3_anchor)):
        alg_anchor = e3_algebraic_residuals(tk, yk)
        alg_r1 = e3_algebraic_residuals(tk, inv_radau5_11["states"][k])
        alg_r2 = e3_algebraic_residuals(tk, inv_jradau_11["states"][k])
        alg_j12 = e3_algebraic_residuals(tk, inv_jradau_12["states"][k])
        # Compute exact dy/dt on the reduced manifold via finite difference on exact reconstruction
        eps_t = 1.0e-8
        z_k = np.array([yk[0] - yk[1], yk[2], yk[3] - yk[4], yk[5], yk[6] - yk[7]], dtype=float)
        dz_dt = e3_reduced_ode_rhs(tk, z_k)
        y_plus = e3_reconstruct_from_reduced(tk + eps_t, z_k + eps_t * dz_dt)
        y_minus = e3_reconstruct_from_reduced(tk - eps_t, z_k - eps_t * dz_dt)
        dy_dt = (y_plus - y_minus) / (2.0 * eps_t)
        e3_t_eval_physics.append({
            "k": k,
            "t": tk,
            "y_anchor": yk,
            "dy_dt_y6": float(dy_dt[6]),
            "dy_dt_y7": float(dy_dt[7]),
            "dy_dt_linf": float(np.max(np.abs(dy_dt))),
            "y4_minus_y5": float(yk[4] - yk[5]),
            "transistor2_gain": alg_anchor["transistor2_gain"],
            "anchor_alg_max_volt": alg_anchor["max_scaled_volt"],
            "radau5_1e11_alg_max_volt": alg_r1["max_scaled_volt"],
            "radau5_1e11_g3_volt": alg_r1["v3_equiv_volt"],
            "julia_radauiia5_1e11_alg_max_volt": alg_r2["max_scaled_volt"],
            "julia_radauiia5_1e11_g3_volt": alg_r2["v3_equiv_volt"],
            "julia_radauiia5_1e12_alg_max_volt": alg_j12["max_scaled_volt"],
            "radau5_1e11_y6_err": float(inv_radau5_11["states"][k][6] - yk[6]),
            "julia_radauiia5_1e11_y6_err": float(inv_jradau_11["states"][k][6] - yk[6]),
            "julia_radauiia5_1e12_y6_err": float(inv_jradau_12["states"][k][6] - yk[6]),
            "radau5_1e11_cap5_q5_err": float((inv_radau5_11["states"][k][6] - inv_radau5_11["states"][k][7]) - (yk[6] - yk[7])),
            "julia_radauiia5_1e11_cap5_q5_err": float((inv_jradau_11["states"][k][6] - inv_jradau_11["states"][k][7]) - (yk[6] - yk[7])),
            "radau5_1e11_sum67_err": float((inv_radau5_11["states"][k][6] + inv_radau5_11["states"][k][7]) - (yk[6] + yk[7])),
            "julia_radauiia5_1e11_sum67_err": float((inv_jradau_11["states"][k][6] + inv_jradau_11["states"][k][7]) - (yk[6] + yk[7])),
        })

    # 3. Compare ALL historical references & preserved E3 arms against independent consensus anchor
    hist_e3_vs_anchor = {
        "radau5_mass_1e11_stored_ref1": max_rel_diff_detailed(inv_radau5_11["states"], e3_anchor, e3_t_eval),
        "julia_radauiia5_mass_1e11_stored_ref2": max_rel_diff_detailed(inv_jradau_11["states"], e3_anchor, e3_t_eval),
        "julia_radauiia5_mass_1e12": max_rel_diff_detailed(inv_jradau_12["states"], e3_anchor, e3_t_eval),
        "rodas_mass_1e11_first_10_pts_t_le_0p1636": max_rel_diff_detailed(
            inv_rodas_11["states"][:10], e3_anchor[:10], e3_t_eval[:10]
        ),
    }

    # Load warm E3 runs from RAW_RUNS.jsonl and score vs BOTH stored disputed ref AND new independent consensus anchor
    raw_e3_comparison = []
    for line in FROZEN_RAW_RUNS.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        if row.get("case_id") != "E3_transistor_amplifier_dae" or row.get("timing_mode") != "warm":
            continue
        if row.get("rtol") not in (1.0e-4, 1.0e-6, 1.0e-8, 1.0e-10):
            continue
        st = row.get("states")
        if not st or len(st) != len(e3_t_eval) or any(x is None for r in st for x in r):
            raw_e3_comparison.append({
                "arm": row["arm"],
                "rtol": row["rtol"],
                "terminal_state": row["terminal_state"],
                "err_vs_disputed_radau5_ref": None,
                "err_vs_independent_consensus": None,
            })
            continue
        d_old = max_rel_diff_detailed(st, inv_radau5_11["states"], e3_t_eval)
        d_new = max_rel_diff_detailed(st, e3_anchor, e3_t_eval)
        raw_e3_comparison.append({
            "arm": row["arm"],
            "rtol": row["rtol"],
            "terminal_state": row["terminal_state"],
            "err_vs_disputed_radau5_ref": d_old["max_rel_diff"],
            "end_err_vs_disputed_radau5_ref": d_old["end_rel_diff_global_denom"],
            "err_vs_independent_consensus": d_new["max_rel_diff"],
            "end_err_vs_independent_consensus": d_new["end_rel_diff_global_denom"],
            "worst_k_vs_consensus": d_new["worst_k"],
            "worst_comp_vs_consensus": d_new["worst_component"],
        })

    # 4. Evaluate our fresh native Rust probe runs on E3 vs BOTH independent consensus anchor AND stored ref
    rust_e3_vs_anchor = []
    rust_e3_by_key: dict[tuple[str, float], dict[str, Any]] = {}
    for run in probe_doc["runs"]:
        if run["case_id"] != "E3_transistor_amplifier_dae":
            continue
        rust_e3_by_key[(run["route_label"], float(run["rtol"]))] = run
        entry: dict[str, Any] = {
            "route_label": run["route_label"],
            "safety_mode": run["safety_mode"],
            "driver_id": run["driver_id"],
            "rtol": run["rtol"],
            "atol": run["atol"],
            "h_max": run["h_max"],
            "interior_control": run["interior_control"],
            "status": run["status"],
            "reached_t_end": run["reached_t_end"],
            "final_time": run["final_time"],
            "accepted_steps": run["accepted_steps"],
            "rejected_steps": run["rejected_steps"],
            "linear_solve_failures": run["linear_solve_failures"],
            "local_error_failures": run["local_error_failures"],
            "safe_defects": run.get("safe_defects"),
        }
        if run["reached_t_end"] and len(run["states"]) == len(e3_t_eval):
            d_new = max_rel_diff_detailed(run["states"], e3_anchor, e3_t_eval)
            d_old = max_rel_diff_detailed(run["states"], inv_radau5_11["states"], e3_t_eval)
            entry["err_vs_independent_consensus"] = d_new["max_rel_diff"]
            entry["end_err_vs_independent_consensus"] = d_new["end_rel_diff_global_denom"]
            entry["worst_k_vs_consensus"] = d_new["worst_k"]
            entry["worst_comp_vs_consensus"] = d_new["worst_component"]
            entry["err_vs_disputed_radau5_ref"] = d_old["max_rel_diff"]
            entry["t_eval_max_alg_scaled_volt"] = run["defect"]["t_eval_max_alg_scaled"]
            entry["t_eval_max_dae_defect_inf"] = run["defect"]["t_eval_max_dae_defect_inf"]
            entry["dense_grid_100_max_alg_scaled_volt"] = run["defect"]["dense_grid_100_max_alg_scaled"]
            entry["dense_grid_100_max_dae_defect_inf"] = run["defect"]["dense_grid_100_max_dae_defect_inf"]
            entry["max_step_h_observed"] = run["defect"]["max_step_h"]
        rust_e3_vs_anchor.append(entry)

    # Check h_max = 1e-4 vs unconstrained on Rust LegacyGuard across tolerances
    hmax_aliasing_comparison = {}
    for rtol in (1.0e-6, 1.0e-8, 1.0e-10, 1.0e-11):
        r_unc = rust_e3_by_key.get(("fast_client_legacy_guard", rtol))
        r_cap = rust_e3_by_key.get(("fast_client_legacy_guard_hmax_1e4", rtol))
        if r_unc and r_cap and r_unc["reached_t_end"] and r_cap["reached_t_end"]:
            diff_cap_vs_unc = max_rel_diff_detailed(r_unc["states"], r_cap["states"], e3_t_eval)
            e_unc = max_rel_diff_detailed(r_unc["states"], e3_anchor, e3_t_eval)["max_rel_diff"]
            e_cap = max_rel_diff_detailed(r_cap["states"], e3_anchor, e3_t_eval)["max_rel_diff"]
            hmax_aliasing_comparison[f"{rtol:.0e}"] = {
                "unconstrained_max_step_h": r_unc["defect"]["max_step_h"],
                "hmax_1e4_max_step_h": r_cap["defect"]["max_step_h"],
                "unconstrained_accepted_steps": r_unc["accepted_steps"],
                "hmax_1e4_accepted_steps": r_cap["accepted_steps"],
                "diff_unconstrained_vs_hmax_1e4": diff_cap_vs_unc["max_rel_diff"],
                "err_unconstrained_vs_consensus": e_unc,
                "err_hmax_1e4_vs_consensus": e_cap,
            }

    # Check Rust exact-endpoint 1e-11 vs SciPy Radau 1e-13 vs SciPy BDF 1e-13 (THREE independent families!)
    three_family_consensus_e3 = {}
    r_pw11 = rust_e3_by_key.get(("piecewise_exact_endpoints_1e11_legacy_guard", 1.0e-11))
    if r_pw11 and r_pw11["reached_t_end"]:
        three_family_consensus_e3 = {
            "scipy_radau_1e13_vs_scipy_bdf_1e13": consensus_radau_vs_bdf["max_rel_diff"],
            "scipy_radau_1e13_vs_vigilode_rodas5p_1e11_pw": max_rel_diff_detailed(
                e3_sp_radau_pw_hmax["states"], r_pw11["states"], e3_t_eval
            )["max_rel_diff"],
            "scipy_bdf_1e13_vs_vigilode_rodas5p_1e11_pw": max_rel_diff_detailed(
                e3_sp_bdf_pw_hmax["states"], r_pw11["states"], e3_t_eval
            )["max_rel_diff"],
            "scipy_radau_1e13_pw_vs_hmax_1e4": consensus_radau_hmax_vs_unconst["max_rel_diff"],
            "scipy_bdf_1e13_pw_vs_hmax_1e4": consensus_bdf_hmax_vs_unconst["max_rel_diff"],
            "scipy_radau_1e13_pw_vs_dense_eval": consensus_radau_pw_vs_dense["max_rel_diff"],
        }

    # 5. Reconcile E1_robertson_dae and E2_akzo_nobel_dae at rtol = 1e-10
    e1_sp_radau = solve_e1_scipy_reduced("Radau", e1_t_eval, 1.0e-13, 1.0e-15)
    e1_sp_bdf = solve_e1_scipy_reduced("BDF", e1_t_eval, 1.0e-13, 1.0e-15)
    e1_inv_radau5 = json.loads((INVOC_DIR / "E1_robertson_dae__radau5_mass__1e-13__solve__1t.json").read_text())
    e1_inv_ida = json.loads((INVOC_DIR / "E1_robertson_dae__ida_dense__1e-13__solve__1t.json").read_text())

    e2_sp_radau = solve_e2_scipy_reduced("Radau", e2_t_eval, 1.0e-13, 1.0e-15)
    e2_sp_bdf = solve_e2_scipy_reduced("BDF", e2_t_eval, 1.0e-13, 1.0e-15)
    e2_inv_radau5 = json.loads((INVOC_DIR / "E2_akzo_nobel_dae__radau5_mass__1e-13__solve__1t.json").read_text())
    e2_inv_ida = json.loads((INVOC_DIR / "E2_akzo_nobel_dae__ida_dense__1e-13__solve__1t.json").read_text())

    rust_e1_pw12 = next(r for r in probe_doc["runs"] if r["case_id"] == "E1_robertson_dae" and r["route_label"] == "piecewise_exact_endpoints_1e12")
    rust_e2_pw12 = next(r for r in probe_doc["runs"] if r["case_id"] == "E2_akzo_nobel_dae" and r["route_label"] == "piecewise_exact_endpoints_1e12")

    e1_reconcile = {
        "historical_dispute_radau5_vs_ida_1e13": max_rel_diff_detailed(e1_inv_radau5["states"], e1_inv_ida["states"], e1_t_eval),
        "stored_dispute": float(refs_doc["E1_robertson_dae"]["dispute"]),
        "budget_for_rtol_1e10": 0.01 * 1.0e-10,
        "quarantined_under_historical_ref": float(refs_doc["E1_robertson_dae"]["dispute"]) > 0.01 * 1.0e-10,
        "scipy_radau_1e13_vs_scipy_bdf_1e13": max_rel_diff_detailed(e1_sp_radau["states"], e1_sp_bdf["states"], e1_t_eval)["max_rel_diff"],
        "hist_radau5_1e13_vs_scipy_radau_1e13": max_rel_diff_detailed(e1_inv_radau5["states"], e1_sp_radau["states"], e1_t_eval)["max_rel_diff"],
        "hist_ida_1e13_vs_scipy_radau_1e13": max_rel_diff_detailed(e1_inv_ida["states"], e1_sp_radau["states"], e1_t_eval)["max_rel_diff"],
        "vigilode_pw_1e12_vs_scipy_radau_1e13": max_rel_diff_detailed(rust_e1_pw12["states"], e1_sp_radau["states"], e1_t_eval)["max_rel_diff"],
        "vigilode_pw_1e12_vs_hist_radau5_1e13": max_rel_diff_detailed(rust_e1_pw12["states"], e1_inv_radau5["states"], e1_t_eval)["max_rel_diff"],
        "vigilode_all_routes_1e6_to_1e12_pass": all(
            r["reached_t_end"] for r in probe_doc["runs"] if r["case_id"] == "E1_robertson_dae"
        ),
        "vigilode_e1_routes_summary": [
            {
                "route_label": r["route_label"],
                "rtol": r["rtol"],
                "accepted_steps": r["accepted_steps"],
                "rejected_steps": r["rejected_steps"],
                "err_vs_scipy_radau_1e13": max_rel_diff_detailed(r["states"], e1_sp_radau["states"], e1_t_eval)["max_rel_diff"],
                "t_eval_max_alg_raw": r["defect"]["t_eval_max_alg_raw"],
            }
            for r in probe_doc["runs"] if r["case_id"] == "E1_robertson_dae" and r["reached_t_end"]
        ],
    }

    e2_reconcile = {
        "historical_dispute_radau5_vs_ida_1e13": max_rel_diff_detailed(e2_inv_radau5["states"], e2_inv_ida["states"], e2_t_eval),
        "stored_dispute": float(refs_doc["E2_akzo_nobel_dae"]["dispute"]),
        "budget_for_rtol_1e10": 0.01 * 1.0e-10,
        "quarantined_under_historical_ref": float(refs_doc["E2_akzo_nobel_dae"]["dispute"]) > 0.01 * 1.0e-10,
        "scipy_radau_1e13_vs_scipy_bdf_1e13": max_rel_diff_detailed(e2_sp_radau["states"], e2_sp_bdf["states"], e2_t_eval)["max_rel_diff"],
        "hist_radau5_1e13_vs_scipy_radau_1e13": max_rel_diff_detailed(e2_inv_radau5["states"], e2_sp_radau["states"], e2_t_eval)["max_rel_diff"],
        "hist_ida_1e13_vs_scipy_radau_1e13": max_rel_diff_detailed(e2_inv_ida["states"], e2_sp_radau["states"], e2_t_eval)["max_rel_diff"],
        "vigilode_pw_1e12_vs_scipy_radau_1e13": max_rel_diff_detailed(rust_e2_pw12["states"], e2_sp_radau["states"], e2_t_eval)["max_rel_diff"],
        "vigilode_pw_1e12_vs_hist_radau5_1e13": max_rel_diff_detailed(rust_e2_pw12["states"], e2_inv_radau5["states"], e2_t_eval)["max_rel_diff"],
        "vigilode_all_routes_1e6_to_1e12_pass": all(
            r["reached_t_end"] for r in probe_doc["runs"] if r["case_id"] == "E2_akzo_nobel_dae"
        ),
        "vigilode_e2_routes_summary": [
            {
                "route_label": r["route_label"],
                "rtol": r["rtol"],
                "accepted_steps": r["accepted_steps"],
                "rejected_steps": r["rejected_steps"],
                "err_vs_scipy_radau_1e13": max_rel_diff_detailed(r["states"], e2_sp_radau["states"], e2_t_eval)["max_rel_diff"],
                "t_eval_max_alg_raw": r["defect"]["t_eval_max_alg_raw"],
            }
            for r in probe_doc["runs"] if r["case_id"] == "E2_akzo_nobel_dae" and r["reached_t_end"]
        ],
    }

    # 6. Extract historical 9-arm deterministic R2 summary for E1/E2/E3
    r2_cell_summary = []
    for cell in r2_doc["cells"]:
        r2_cell_summary.append({
            "case_id": cell["case_id"],
            "rtol": cell["rtol"],
            "ref_status": cell["ref_status"],
            "ref_dispute": cell["ref_dispute"],
            "ref_pair": cell["ref_pair"],
            "vigilode_fast_vs_default_max_rel_state_diff": cell["vigilode_fast_vs_default"]["max_rel_state_diff"],
            "complete_ok_arms": [a for a, v in cell["arms"].items() if v["terminal_state"] == "COMPLETE_OK"],
            "failed_arms": {a: v["terminal_state"] for a, v in cell["arms"].items() if v["terminal_state"] != "COMPLETE_OK"},
        })

    # 7. Secondary E3 amp=0.4 diagnostic summary (confirming 0.1 vs 0.4 amplitude distinction)
    e3_amp04_runs = [
        {
            "route_label": r["route_label"],
            "rtol": r["rtol"],
            "reached_t_end": r["reached_t_end"],
            "status": r["status"],
            "accepted_steps": r["accepted_steps"],
            "rejected_steps": r["rejected_steps"],
            "linear_solve_failures": r["linear_solve_failures"],
            "y5_comp6": r["states"][5][6] if len(r["states"]) > 5 else None,
        }
        for r in probe_doc["runs"]
        if r["case_id"] == "E3_transistor_amplifier_dae_amp0p4_diag"
    ]

    summary = {
        "schema": "vigilode.rc.dag_exec.q10_e3_reconcile.v1",
        "input_digests": {
            "q10_e3_dae_probe_results.json": sha256_file(probe_path),
            "MASS_DAE_CROSS_SOLVER_DETERMINISTIC.json": sha256_file(MASS_R2_JSON),
            "spec_fixtures.json": sha256_file(SPEC_FIXTURES),
            "REFERENCES.json": sha256_file(FROZEN_REFS),
            "E3_radau5_mass_1e11.json": sha256_file(INVOC_DIR / "E3_transistor_amplifier_dae__radau5_mass__1e-11__solve__1t.json"),
            "E3_julia_radauiia5_mass_1e11.json": sha256_file(INVOC_DIR / "E3_transistor_amplifier_dae__julia_radauiia5_mass__1e-11__solve__1t.json"),
        },
        "equation_identity_audit": {
            "benchmark_case_id": "E3_transistor_amplifier_dae",
            "actual_benchmark_forcing": "Ue(t) = 0.1 * sin(200 * pi * t) (2-transistor 8-state amplifier, confirmed across Rust models.rs, C problems.c, Fortran, Julia, and EQUATIONS.md)",
            "prompt_note_distinction": "Prompt cited 0.4*sin(200*pi*t) (classical Hairer-Wanner 1-transistor 5-state amplitude); exact benchmark uses 0.1*sin(200*pi*t) on the 2-transistor 8-state circuit. Both were probed independently; all dispute reconciliation uses exact benchmark Ue(t) = 0.1*sin(200*pi*t).",
            "exact_left_kernel_invariants": [
                "g1(t, y) = f0(t, y) + f1(y) = (y0 - Ue(t))/R0 + y1/R1 + (y1 - Ub)/R2 + (1 - alpha)*beta*(exp((y1 - y2)/Uf) - 1) = 0",
                "g2(y)    = f3(y) + f4(y)    = (y3 - Ub)/R4 + alpha*g_tr1 + y4/R5 + (y4 - Ub)/R6 + (1 - alpha)*beta*(exp((y4 - y5)/Uf) - 1) = 0",
                "g3(y)    = f6(y) + f7(y)    = (y6 - Ub)/R8 + alpha*g_tr2 + y7/R9 = 0",
            ],
        },
        "e3_historical_dispute_reproduction": {
            "stored_dispute": stored_ref_dispute,
            "recomputed_dispute": hist_dispute_breakdown["max_rel_diff"],
            "reproduction_abs_diff": dispute_repro_err,
            "ref_pair": ["radau5_mass", "julia_radauiia5_mass"],
            "ref_families": ["radau_iia_fortran", "radau_iia_julia"],
            "distinct_mathematical_families": False,
            "fallback_used": bool(dispute_by_case["E3_transistor_amplifier_dae"]["fallback_used"]),
            "rtol_ref": float(dispute_by_case["E3_transistor_amplifier_dae"]["rtol_ref"]),
            "atol_ref": float(dispute_by_case["E3_transistor_amplifier_dae"]["atol_ref"]),
            "breakdown": hist_dispute_breakdown,
            "failed_primary_ref2_ida_1e11": {
                "terminal_state": inv_ida_11["terminal_state"],
                "t_reached": inv_ida_11["t_reached"],
                "accepted_steps": inv_ida_11["work"]["accepted_steps"],
            },
            "failed_radau5_1e12": {
                "terminal_state": inv_radau5_12["terminal_state"],
                "t_reached": inv_radau5_12["t_reached"],
                "accepted_steps": inv_radau5_12["work"]["accepted_steps"],
            },
            "failed_julia_fbdf_1e11": {
                "terminal_state": inv_jfbdf_11["terminal_state"],
                "t_reached": inv_jfbdf_11["t_reached"],
            },
        },
        "e3_independent_reduced_ode_consensus": {
            "scipy_radau_1e13_pw": {k: v for k, v in e3_sp_radau_pw.items() if k != "states"},
            "scipy_radau_1e13_pw_hmax_1e4": {k: v for k, v in e3_sp_radau_pw_hmax.items() if k != "states"},
            "scipy_radau_1e13_dense": {k: v for k, v in e3_sp_radau_dense.items() if k != "states"},
            "scipy_bdf_1e13_pw": {k: v for k, v in e3_sp_bdf_pw.items() if k != "states"},
            "scipy_bdf_1e13_pw_hmax_1e4": {k: v for k, v in e3_sp_bdf_pw_hmax.items() if k != "states"},
            "three_family_consensus": three_family_consensus_e3,
            "consensus_radau_vs_bdf_full": consensus_radau_vs_bdf,
        },
        "e3_historical_refs_vs_independent_consensus": hist_e3_vs_anchor,
        "e3_t_eval_physics_and_constraint_residuals": e3_t_eval_physics,
        "e3_hmax_forcing_aliasing_decomposition": hmax_aliasing_comparison,
        "e3_raw_9arm_vs_old_and_new_refs": raw_e3_comparison,
        "e3_rust_probe_vs_consensus": rust_e3_vs_anchor,
        "e3_amp0p4_secondary_diag": e3_amp04_runs,
        "e1_reconcile": e1_reconcile,
        "e2_reconcile": e2_reconcile,
        "r2_9arm_matrix_summary": r2_cell_summary,
    }

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(summary, indent=2, sort_keys=True, allow_nan=False) + "\n", encoding="utf-8")
    print(f"Wrote {out_path} ({out_path.stat().st_size} bytes)")
    print("=== HEADLINE NUMBERS ===")
    print(f"Historical E3 dispute (radau5@1e-11 vs julia_radauiia5@1e-11): {hist_dispute_breakdown['max_rel_diff']:.12e} at k={hist_dispute_breakdown['worst_k']} t={hist_dispute_breakdown['worst_t']:.6f} comp={hist_dispute_breakdown['worst_component']}")
    print(f"Historical E3 endpoint (t=0.2) dispute:                         {hist_dispute_breakdown['end_rel_diff_global_denom']:.12e}")
    print(f"Independent 2-family SciPy consensus (Radau@1e-13 vs BDF@1e-13): {consensus_radau_vs_bdf['max_rel_diff']:.12e}")
    if three_family_consensus_e3:
        print(f"Independent 3-family check (SciPy Radau@1e-13 vs VigilODE 1e-11 pw): {three_family_consensus_e3['scipy_radau_1e13_vs_vigilode_rodas5p_1e11_pw']:.12e}")
    print(f"True error of stored ref1 (radau5_mass@1e-11) vs consensus:          {hist_e3_vs_anchor['radau5_mass_1e11_stored_ref1']['max_rel_diff']:.12e} (end={hist_e3_vs_anchor['radau5_mass_1e11_stored_ref1']['end_rel_diff_global_denom']:.3e})")
    print(f"True error of stored ref2 (julia_radauiia5@1e-11) vs consensus:      {hist_e3_vs_anchor['julia_radauiia5_mass_1e11_stored_ref2']['max_rel_diff']:.12e} (end={hist_e3_vs_anchor['julia_radauiia5_mass_1e11_stored_ref2']['end_rel_diff_global_denom']:.3e})")
    print(f"True error of julia_radauiia5@1e-12 vs consensus:                    {hist_e3_vs_anchor['julia_radauiia5_mass_1e12']['max_rel_diff']:.12e}")
    print(f"True error of rodas_mass@1e-11 (k=0..9) vs consensus:                {hist_e3_vs_anchor['rodas_mass_1e11_first_10_pts_t_le_0p1636']['max_rel_diff']:.12e}")
    p5 = e3_t_eval_physics[5]
    print(f"At k=5 (t={p5['t']:.6f}): |dy6/dt|={abs(p5['dy_dt_y6']):.1f} V/s, gain2={p5['transistor2_gain']:.1f}, alg_g3_volt: anchor={p5['anchor_alg_max_volt']:.2e}, radau5@1e-11={p5['radau5_1e11_g3_volt']:.2e}, jradau@1e-11={p5['julia_radauiia5_1e11_g3_volt']:.2e}")
    print(f"E1 SciPy Radau@1e-13 vs BDF@1e-13: {e1_reconcile['scipy_radau_1e13_vs_scipy_bdf_1e13']:.3e} | hist radau5 vs ida: {e1_reconcile['stored_dispute']:.3e}")
    print(f"E2 SciPy Radau@1e-13 vs BDF@1e-13: {e2_reconcile['scipy_radau_1e13_vs_scipy_bdf_1e13']:.3e} | hist radau5 vs ida: {e2_reconcile['stored_dispute']:.3e}")


if __name__ == "__main__":
    main()
