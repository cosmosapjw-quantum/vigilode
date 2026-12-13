#!/usr/bin/env python3
"""Independent verifier, exact algebraic proof engine, and artifact emitter for DAG node P10
(`cartesian`: Cartesian r=1) of VIGILODE-RC-PRODUCTION-DAG.

Strict governance invariants:
- Frozen r=1 operators (`cartesian.rs`) and tests (`mol_cartesian_contracts.rs`) are immutable.
- Opt-in r=2 (`mol::v2_r2`) results are NEVER substituted as closing the frozen r=1 failure.
- Frozen `c1` failure (`min_order = 1.7849483342823311 < 1.9`) is strictly classified as FAIL_PRESERVED.
- Zero access to any *holdout* or *confirmatory* path (OQ-6 LOCKED).
"""
from __future__ import annotations

import hashlib
import json
import math
import re
import sys
from fractions import Fraction
from pathlib import Path
from typing import Any

if not __debug__:
    raise SystemExit("assertions must be enabled (unset PYTHONOPTIMIZE)")

WT = Path("/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213")
RUN = Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/P10")
OUT = WT / "research/vigilode_release/20261213_rc_dag_exec/nodes/P10"
LOG_FROZEN = Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/logs/p10_mol_cartesian_frozen.log")
LOG_C1_SEC = Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/logs/p10_c1_secondary.log")
RAW_JSON = RUN / "p10_cartesian_raw.json"
BIN_PATH = RUN / "p10_cartesian"
SRC_PATH = OUT / "p10_cartesian.rs"
CARTESIAN_RS = WT / "crates/rodas5p-integrators/src/mol/cartesian.rs"
CONTRACTS_RS = WT / "crates/rodas5p-integrators/tests/mol_cartesian_contracts.rs"


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def parse_v11_qual(log_text: str) -> dict[str, dict[str, Any]]:
    found: dict[str, dict[str, Any]] = {}
    for line in log_text.splitlines():
        idx = line.find("V11_QUAL ")
        if idx >= 0:
            payload = json.loads(line[idx + len("V11_QUAL "):])
            found[payload["test"]] = payload["data"]
    return found


def recompute_orders(errs: list[float]) -> list[float]:
    return [math.log2(a / b) for a, b in zip(errs, errs[1:])]


def exact_rational_proofs() -> dict[str, Any]:
    """Exact Fraction proofs of r=1 cell-centered Dirichlet/Neumann boundary closures,
    1D discrete Dirichlet Green's function supraconvergence, and periodic dispersion."""
    # 1. Exact Dirichlet ghost-reflection Taylor series:
    # u(x) = sum_{m=1}^5 (u^(m)(0) / m!) x^m   (with u(0) = 0).
    # Cell centers x_0 = h/2, x_1 = 3h/2; ghost u_{-1} = -u_0 => (L_h u)_0 = (u_1 - 3 u_0)/h^2.
    # Coefficient of h^(m-2) u^(m)(0) in (L_h u)_0 is ((3/2)^m - 3*(1/2)^m) / m!.
    # Coefficient of h^(m-2) u^(m)(0) in u''(h/2) is (1/2)^(m-2) / (m-2)! for m >= 2 (0 for m=1).
    dirichlet_tau_coeffs: dict[str, str] = {}
    for m in range(1, 6):
        lh_coeff = (Fraction(3, 2) ** m - 3 * Fraction(1, 2) ** m) / math.factorial(m)
        exact_coeff = Fraction(0) if m < 2 else (Fraction(1, 2) ** (m - 2)) / math.factorial(m - 2)
        tau_coeff = lh_coeff - exact_coeff
        dirichlet_tau_coeffs[f"h^{m-2}*u^({m})(0)"] = str(tau_coeff)

    assert dirichlet_tau_coeffs["h^-1*u^(1)(0)"] == "0"
    assert dirichlet_tau_coeffs["h^0*u^(2)(0)"] == "-1/4"
    assert dirichlet_tau_coeffs["h^1*u^(3)(0)"] == "0"
    assert dirichlet_tau_coeffs["h^2*u^(4)(0)"] == "5/64"
    assert dirichlet_tau_coeffs["h^3*u^(5)(0)"] == "1/24"

    # Exact-data ghost boundary flux: (u_0 - u_ghost)/h = 2 u(h/2)/h.
    # Coefficient of h^(m-1) u^(m)(0) is 2*(1/2)^m / m!.
    dirichlet_flux_coeffs: dict[str, str] = {}
    for m in range(1, 5):
        c = 2 * (Fraction(1, 2) ** m) / math.factorial(m)
        err_c = c - (Fraction(1) if m == 1 else Fraction(0))
        dirichlet_flux_coeffs[f"h^{m-1}*u^({m})(0)"] = str(err_c)
    assert dirichlet_flux_coeffs["h^0*u^(1)(0)"] == "0"
    assert dirichlet_flux_coeffs["h^1*u^(2)(0)"] == "1/4"
    assert dirichlet_flux_coeffs["h^2*u^(3)(0)"] == "1/24"

    # Interior 3-point stencil: (u(x+h) - 2 u(x) + u(x-h))/h^2 - u''(x)
    interior_tau_coeffs: dict[str, str] = {}
    for m in range(0, 6):
        lh_c = (Fraction(1) + Fraction(-1) ** m - (2 if m == 0 else 0)) / math.factorial(m)
        ex_c = Fraction(1) if m == 2 else Fraction(0)
        interior_tau_coeffs[f"h^{m-2}*u^({m})(x)"] = str(lh_c - ex_c)
    assert interior_tau_coeffs["h^0*u^(2)(x)"] == "0"
    assert interior_tau_coeffs["h^1*u^(3)(x)"] == "0"
    assert interior_tau_coeffs["h^2*u^(4)(x)"] == "1/12"

    # 2. Exact Neumann ghost-reflection Taylor series:
    # u'(0) = 0, ghost u_{-1} = u_0 => (L_h u)_0 = (u_1 - u_0)/h^2.
    neumann_tau_coeffs: dict[str, str] = {}
    for m in (0, 2, 3, 4, 5):
        lh_c = (Fraction(3, 2) ** m - Fraction(1, 2) ** m) / math.factorial(m)
        ex_c = Fraction(0) if m < 2 else (Fraction(1, 2) ** (m - 2)) / math.factorial(m - 2)
        neumann_tau_coeffs[f"h^{m-2}*u^({m})(0)"] = str(lh_c - ex_c)
    assert neumann_tau_coeffs["h^0*u^(2)(0)"] == "0"
    assert neumann_tau_coeffs["h^1*u^(3)(0)"] == "1/24"
    assert neumann_tau_coeffs["h^2*u^(4)(0)"] == "1/12"

    # 3. Exact 1D discrete Dirichlet Green's function theorem (in Fraction):
    # Verify (-L_h) v = e^{(0)} has exact closed form v_i = (h^2 / 2) * (1 - (i + 1/2)/N)
    # for every N in {4, 8, 16, 32} and every row i in 0..N.
    greens_verified_n: list[int] = []
    for n in (4, 8, 16, 32):
        h = Fraction(1, n)
        v = [h * h * Fraction(1, 2) * (Fraction(1) - Fraction(2 * i + 1, 2 * n)) for i in range(n)]
        for i in range(n):
            if i == 0:
                lhs = (3 * v[0] - v[1]) / (h * h)
            elif i == n - 1:
                lhs = (3 * v[n - 1] - v[n - 2]) / (h * h)
            else:
                lhs = (2 * v[i] - v[i - 1] - v[i + 1]) / (h * h)
            expected = Fraction(1) if i == 0 else Fraction(0)
            assert lhs == expected, f"Green's function mismatch at N={n}, i={i}: {lhs} != {expected}"
        greens_verified_n.append(n)

    # Exact leading boundary state shift from tau_0 = -1/4 u''(0) applied to v_0 = (h^2/2)*(1 - h/(2L)):
    # e_0 = (-1/4 u''(0)) * (h^2 / 2) = -(h^2 / 8) u''(0) + O(h^3).
    # Combined with u(h/2) = (h/2) u'(0) + (h^2 / 8) u''(0) + O(h^3),
    # u_{h,0} = (h/2) u'(0) + (1/8 - 1/8) h^2 u''(0) + O(h^3) => solved flux 2 u_{h,0}/h = u'(0) + O(h^2)!
    boundary_shift_coeff = Fraction(-1, 4) * Fraction(1, 2)
    u_half_curvature_coeff = Fraction(1, 2) ** 2 / math.factorial(2)
    assert boundary_shift_coeff == Fraction(-1, 8)
    assert boundary_shift_coeff + u_half_curvature_coeff == Fraction(0)

    # 4. Exact 1D periodic dispersion series:
    # -4 sin^2(theta/2) / theta^2 = -2 (1 - cos(theta)) / theta^2
    # = sum_{m>=1} (-2) * (-1)^(m+1) * theta^(2m-2) / (2m)!
    periodic_disp = {
        f"theta^{2*m-2}": str(Fraction(-2 * ((-1) ** (m + 1)), math.factorial(2 * m)))
        for m in range(1, 5)
    }
    assert periodic_disp == {
        "theta^0": "-1",
        "theta^2": "1/12",
        "theta^4": "-1/360",
        "theta^6": "1/20160",
    }

    # 5. Independent Python verification of 1D periodic Helmholtz error on g_P(x) = exp(sin(2 pi x))
    # at m = 8, 16, 32, 64 via exact DFT eigenvalues (proving the coarse m=8->16 order < 1.9 in Python!).
    def dft_1d_periodic_helmholtz_err(m: int) -> float:
        h = 1.0 / m
        xs = [(i + 0.5) * h for i in range(m)]
        u = [math.exp(math.sin(2.0 * math.pi * x)) for x in xs]
        k = 2.0 * math.pi
        lap = [k * k * (math.cos(k * x) ** 2 - math.sin(k * x)) * ui for x, ui in zip(xs, u)]
        f = [ui - li for ui, li in zip(u, lap)]
        # Solve (I - L_h) u_h = f via exact discrete Fourier transform
        f_hat = [
            sum(f[j] * complex(math.cos(-2.0 * math.pi * j * r / m), math.sin(-2.0 * math.pi * j * r / m)) for j in range(m))
            for r in range(m)
        ]
        u_hat = [
            f_hat[r] / (1.0 + 4.0 * (math.sin(math.pi * r / m) ** 2) / (h * h))
            for r in range(m)
        ]
        uh = [
            sum(u_hat[r] * complex(math.cos(2.0 * math.pi * j * r / m), math.sin(2.0 * math.pi * j * r / m)) for r in range(m)).real / m
            for j in range(m)
        ]
        return max(abs(a - b) for a, b in zip(uh, u)) / max(abs(a) for a in u)

    py_1d_p_errs = [dft_1d_periodic_helmholtz_err(m) for m in (8, 16, 32, 64)]
    py_1d_p_orders = recompute_orders(py_1d_p_errs)
    assert py_1d_p_orders[0] < 1.9 and py_1d_p_orders[1] > 1.95 and py_1d_p_orders[2] > 1.99

    return {
        "dirichlet_r1_boundary_truncation_exact_coeffs": dirichlet_tau_coeffs,
        "dirichlet_r1_exact_data_flux_error_coeffs": dirichlet_flux_coeffs,
        "interior_r1_truncation_exact_coeffs": interior_tau_coeffs,
        "neumann_r1_boundary_truncation_exact_coeffs": neumann_tau_coeffs,
        "dirichlet_1d_greens_function_verified_exact_for_N": greens_verified_n,
        "dirichlet_supraconvergence_boundary_shift_coeff": str(boundary_shift_coeff),
        "dirichlet_solved_flux_o_h_cancellation_sum": str(boundary_shift_coeff + u_half_curvature_coeff),
        "periodic_r1_dispersion_series": periodic_disp,
        "python_dft_1d_periodic_helmholtz_verification": {
            "ladder": [8, 16, 32, 64],
            "errors": py_1d_p_errs,
            "orders": py_1d_p_orders,
        },
        "all_exact_proofs_verified": True,
    }


def main() -> None:
    frozen_log_text = LOG_FROZEN.read_text(encoding="utf-8")
    c1_sec_log_text = LOG_C1_SEC.read_text(encoding="utf-8")
    raw = json.loads(RAW_JSON.read_text(encoding="utf-8"))

    # Parse frozen V11_QUAL lines
    frozen_qual = parse_v11_qual(frozen_log_text)
    c1_sec_qual = parse_v11_qual(c1_sec_log_text)

    c1_data = frozen_qual["c1_cartesian_helmholtz_convergence"]
    c1_sec_data = c1_sec_qual["c1_secondary_eigen_and_truncation"]
    c3_data = frozen_qual["c3_cartesian_conservation"]
    c456_data = frozen_qual["c4_c5_c6_cartesian"]

    # Verify frozen log expectations exactly
    assert c1_data["pass"] is False
    assert math.isclose(c1_data["min_order"], 1.7849483342823311, rel_tol=1e-15, abs_tol=1e-15)
    failing_rows = [r for r in c1_data["rows"] if not r["pass"]]
    passing_rows = [r for r in c1_data["rows"] if r["pass"]]
    assert len(failing_rows) == 2 and len(passing_rows) == 9
    assert failing_rows[0]["case"] == "3D" and failing_rows[0]["boundaries"] == ["P", "P", "P"]
    assert failing_rows[1]["case"] == "3D-anisotropic-box" and failing_rows[1]["boundaries"] == ["P", "N", "D"]
    assert c1_sec_data["eigen_pass"] is True
    max_frozen_eigen_defect = max(r["relative_defect"] for r in c1_sec_data["eigenvectors"])
    assert max_frozen_eigen_defect <= 1e-10
    assert c3_data["pass"] is True and c3_data["max_defect"] <= 1e-12
    assert c456_data["pass"] is True and len(c456_data["rows"]) == 10
    assert "test result: FAILED. 4 passed; 1 failed" in frozen_log_text
    assert "test result: ok. 1 passed; 0 failed" in c1_sec_log_text

    # Run exact rational proofs
    proofs = exact_rational_proofs()

    # Independently cross-check Rust steady Helmholtz results vs frozen log and recompute orders
    steady_by_case = {r["case"]: r for r in raw["steady_helmholtz_spatial_refinement"]}
    for r in raw["steady_helmholtz_spatial_refinement"]:
        h_errs = [lv["helmholtz_rel_linf"] for lv in r["levels"]]
        recomp = recompute_orders(h_errs)
        for a, b in zip(recomp, r["helmholtz_linf_orders"]):
            assert math.isclose(a, b, rel_tol=1e-12, abs_tol=1e-12)

    # Cross-check exact match between frozen 3D-PPP / 3D-aniso-PND and standalone Rust run
    rust_3d_ppp = steady_by_case["3D-PPP-extended"]
    for i in range(3):
        assert math.isclose(
            rust_3d_ppp["levels"][i]["helmholtz_rel_linf"],
            failing_rows[0]["errors"][i],
            rel_tol=1e-10,
            abs_tol=1e-12,
        )
    assert rust_3d_ppp["helmholtz_linf_orders"][0] < 1.9
    assert rust_3d_ppp["helmholtz_linf_orders"][1] >= 1.9
    assert rust_3d_ppp["helmholtz_linf_orders"][2] >= 1.99

    rust_3d_pnd = steady_by_case["3D-anisotropic-PND-extended"]
    for i in range(3):
        assert math.isclose(
            rust_3d_pnd["levels"][i]["helmholtz_rel_linf"],
            failing_rows[1]["errors"][i],
            rel_tol=1e-10,
            abs_tol=1e-12,
        )
    assert rust_3d_pnd["helmholtz_linf_orders"][0] < 1.9
    assert rust_3d_pnd["helmholtz_linf_orders"][1] >= 1.99
    assert rust_3d_pnd["helmholtz_linf_orders"][2] >= 1.99

    # Cross-check Python DFT 1D periodic errors vs Rust isolated 1D periodic axis
    ablation = raw["anisotropic_3d_pnd_axis_ablation"]
    rust_axis0_p = ablation["isolated_1d_axes"][0]
    for a, b in zip(
        proofs["python_dft_1d_periodic_helmholtz_verification"]["errors"],
        rust_axis0_p["helmholtz_rel_linf"],
    ):
        assert math.isclose(a, b, rel_tol=1e-10, abs_tol=1e-12)

    # Verify Dirichlet r=1 boundary closure defect numerically matches exact algebraic proof
    d1 = steady_by_case["1D-D"]
    assert all(o < 0.05 for o in d1["trunc_linf_orders"]), "1D-D L_inf truncation must be O(1)"
    assert all(0.49 < o < 0.55 for o in d1["trunc_l2w_orders"]), "1D-D L2_W truncation must be O(h^0.5)"
    assert all(0.99 < o < 1.10 for o in d1["trunc_l1w_orders"]), "1D-D L1_W truncation must be O(h)"
    assert d1["trunc_interior_linf_orders"][-1] > 1.99, "1D-D interior truncation must be O(h^2)"
    assert 0.99 < d1["exact_data_flux_err_0_orders"][-1] < 1.01, "1D-D exact-data ghost flux must be O(h)"
    assert 1.99 < d1["helmholtz_linf_orders"][-1] < 2.01, "1D-D Helmholtz state must supraconverge O(h^2)"
    d1_finest = d1["levels"][-1]["dirichlet_boundary_audit"]
    assert abs(d1_finest["tau_0"] - (-math.pi / 2.0)) < 2e-4
    # Check 5/64 * h^2 * g_D^(4)(0) at N=256!
    # For g_D(x) = sin(pi x) e^x: g_D^(4)(0) = 4 pi (1 - pi^2)
    h_256 = 1.0 / 256.0
    g4_0 = 4.0 * math.pi * (1.0 - math.pi ** 2)
    pred_h2_term = (5.0 / 64.0) * (h_256 ** 2) * g4_0
    assert math.isclose(d1_finest["tau_0_residual_from_minus_quarter_upp"], pred_h2_term, rel_tol=5e-3)

    # Control: Dirichlet eigenfunction sin(pi x) has u''(0)=u''(1)=0 -> O(h^2) truncation!
    d1_eig = steady_by_case["1D-D-eigenfunction"]
    assert d1_eig["trunc_linf_orders"][-1] > 1.99
    assert d1_eig["exact_data_flux_err_0_orders"][-1] > 1.99

    # Control: Asymmetric Neumann has u'''(0) != 0 -> O(h) boundary truncation
    n1_asym = steady_by_case["1D-N-asymmetric"]
    assert 0.85 < n1_asym["trunc_linf_orders"][-1] < 1.05

    # Verify temporal refinement space-time separation
    temp_summary: dict[str, Any] = {}
    for tc in raw["temporal_refinement_space_time_separation"]:
        errs = [row["pure_temporal_abs_linf"] for row in tc["fixed_step_sweep"]]
        ords = recompute_orders(errs)
        for a, b in zip(ords, tc["fixed_step_temporal_orders"]):
            assert math.isclose(a, b, rel_tol=1e-12, abs_tol=1e-12)
        assert tc["ref_fixed_vs_adaptive_rel_linf"] < 1e-13
        # Fine temporal steps must achieve order >= 4.8 (RODAS5P order 5)
        assert ords[-1] >= 4.8 and ords[-2] >= 4.8, f"temporal order < 4.8 on {tc['case']}: {ords}"
        finest_adap = tc["adaptive_rtol_sweep"][-1]
        assert finest_adap["pure_temporal_abs_linf"] < 1e-11
        assert math.isclose(finest_adap["total_over_spatial_floor"], 1.0, rel_tol=1e-6, abs_tol=1e-6)
        temp_summary[tc["case"]] = {
            "spatial_floor_abs_linf": tc["spatial_floor_abs_linf"],
            "spatial_floor_rel_linf": tc["spatial_floor_rel_linf"],
            "exact_rhs_trunc_linf_at_T": tc["exact_rhs_trunc_linf_at_T"],
            "fixed_step_temporal_orders": ords,
            "finest_fixed_pure_temporal_err": errs[-1],
            "finest_adaptive_rtol_1e_11_pure_temporal_err": finest_adap["pure_temporal_abs_linf"],
            "finest_adaptive_total_over_spatial_floor": finest_adap["total_over_spatial_floor"],
            "time_order_ge_4p8_verified": True,
            "spatial_floor_uneliminated_by_time_refinement": True,
        }

    # Verify independent contracts (C1-secondary, C3 static & dynamic, C4, C5, C6)
    ic = raw["independent_c1_secondary_c3_c4_c5_c6"]
    indep_max_eigen = max(r["relative_defect"] for r in ic["c1_secondary_eigenvectors"])
    assert indep_max_eigen <= 1e-10
    assert math.isclose(indep_max_eigen, max_frozen_eigen_defect, rel_tol=1e-12, abs_tol=1e-16)
    assert ic["c3_static_conservation"]["pass"] is True
    assert ic["c3_dynamic_conservation"]["pass"] is True
    assert ic["c4_c5_c6"]["all_pass"] is True

    # Build primary DAG artifact: cartesian.json
    cartesian_artifact = {
        "schema": "vigilode.rc.dag_exec.p10_cartesian.v1",
        "node": "P10",
        "title": "Cartesian r=1",
        "release_posture": "0.3.0-exp.2 HOLD",
        "frozen_r1_status": "FAIL_PRESERVED",
        "r2_opt_in_substituted_for_r1": False,
        "frozen_r1_source_hashes": {
            "crates/rodas5p-integrators/src/mol/cartesian.rs": sha256_file(CARTESIAN_RS),
            "crates/rodas5p-integrators/tests/mol_cartesian_contracts.rs": sha256_file(CONTRACTS_RS),
        },
        "frozen_test_suite_extraction": {
            "log": str(LOG_FROZEN),
            "log_sha256": sha256_file(LOG_FROZEN),
            "exit_code": 101,
            "passed_count": 4,
            "failed_count": 1,
            "c1_helmholtz": {
                "test_id": "mol_cartesian_contracts::c1_helmholtz_solution_converges_at_second_order_for_every_boundary",
                "status": "FAIL_PRESERVED",
                "rule": c1_data["rule"],
                "min_order": c1_data["min_order"],
                "passing_cases_count": len(passing_rows),
                "failing_cases_count": len(failing_rows),
                "failing_cases": [
                    {
                        "case": r["case"],
                        "boundaries": r["boundaries"],
                        "lengths": r["lengths"],
                        "diffusivity": r["diffusivity"],
                        "cells_ladder": [lv["cells"] for lv in r["levels"]],
                        "errors": r["errors"],
                        "orders": r["orders"],
                        "failing_transition_order": r["orders"][0],
                        "fine_transition_order": r["orders"][1],
                    }
                    for r in failing_rows
                ],
            },
            "c1_secondary": {
                "test_id": "mol_cartesian_contracts::c1_secondary_eigenvectors_are_exact_and_periodic_truncation_is_second_order",
                "status": "PASS",
                "log": str(LOG_C1_SEC),
                "log_sha256": sha256_file(LOG_C1_SEC),
                "exit_code": 0,
                "eigen_rule": c1_sec_data["eigen_rule"],
                "eigen_pass": c1_sec_data["eigen_pass"],
                "max_eigenvector_relative_defect": max_frozen_eigen_defect,
                "eigenvector_cases_count": len(c1_sec_data["eigenvectors"]),
                "periodic_truncation": c1_sec_data["periodic_truncation"],
            },
            "c3_conservation": {
                "status": "PASS",
                "rule": c3_data["rule"],
                "max_defect": c3_data["max_defect"],
                "rows_count": len(c3_data["rows"]),
            },
            "c4_c5_c6_jvp_structure_certificate": {
                "status": "PASS",
                "rows_count": len(c456_data["rows"]),
                "all_pass": c456_data["pass"],
            },
        },
        "exact_algebraic_root_cause_analysis": {
            "summary": (
                "Two distinct, exact algebraic mechanisms are proved for frozen CartesianLaplacian (r=1): "
                "(A) Frozen c1 Helmholtz failure (exit 101, min_order=1.7849483342823311 < 1.9) occurs exclusively on the "
                "coarse 3D transitions 3D-PPP (8->16: 1.7849, 16->32: 1.9667, 32->64: 1.9925) and 3D-anisotropic-box [P,N,D] "
                "([8,8,4]->[16,16,8]: 1.8652, [16,16,8]->[32,32,16]: 1.9961, [32,32,16]->[64,64,32]: 1.9978) due to "
                "pre-asymptotic r=1 3-point dispersive compression on multi-harmonic exp(sin(2 pi x/L)) at N=8 (already "
                "1.7921 < 1.9 in isolated 1D-P at 8->16) combined with coarse N_z=4 Dirichlet discretization; "
                "(B) Cell-centered DirichletZero ghost-cell reflection u_{-1} = -u_0 creates an exact O(1) zeroth-order "
                "boundary local truncation defect tau_0 = (L_h u)_0 - u''(h/2) = -1/4 u''(0) + (5/64) h^2 u^(4)(0) + O(h^3) "
                "whenever u''|_{partial Omega} != 0 (O(1) in L_inf, O(h^0.5) in L2_W, O(h) in L1_W, and O(h) in exact-data "
                "boundary normal flux 2 u(h/2)/h - u'(0) = +1/4 h u''(0)), while discrete Green's-function damping "
                "v_i = (h^2/2)(1 - x_i/L) causes the solved state u_h to supraconverge at O(h^2)."
            ),
            "exact_rational_proofs": proofs,
            "dirichlet_1d_n256_h2_residual_verification": {
                "measured_tau_0": d1_finest["tau_0"],
                "leading_minus_quarter_upp0": -math.pi / 2.0,
                "measured_h2_residual": d1_finest["tau_0_residual_from_minus_quarter_upp"],
                "predicted_5_over_64_h2_u4_0": pred_h2_term,
                "relative_agreement": abs(d1_finest["tau_0_residual_from_minus_quarter_upp"] - pred_h2_term) / abs(pred_h2_term),
            },
            "anisotropic_3d_pnd_axis_ablation": ablation,
        },
        "independent_manufactured_solution_study": {
            "steady_helmholtz_summary": {
                r["case"]: {
                    "boundaries": r["boundaries"],
                    "ladder": r["ladder"],
                    "helmholtz_linf_orders": r["helmholtz_linf_orders"],
                    "helmholtz_l2w_orders": r["helmholtz_l2w_orders"],
                    "trunc_linf_orders": r["trunc_linf_orders"],
                    "trunc_l2w_orders": r["trunc_l2w_orders"],
                    "trunc_l1w_orders": r["trunc_l1w_orders"],
                    "trunc_interior_linf_orders": r["trunc_interior_linf_orders"],
                    **(
                        {
                            "exact_data_flux_err_0_orders": r["exact_data_flux_err_0_orders"],
                            "solved_flux_err_0_orders": r["solved_flux_err_0_orders"],
                        }
                        if "exact_data_flux_err_0_orders" in r
                        else {}
                    ),
                }
                for r in raw["steady_helmholtz_spatial_refinement"]
            },
            "parabolic_pde_spatial_summary": {
                "one_d_direct": {
                    r["case"]: {
                        "ladder": r["ladder"],
                        "state_linf_orders": r["state_linf_orders"],
                        "state_l2w_orders": r["state_l2w_orders"],
                        "exact_rhs_trunc_linf_orders": r["exact_rhs_trunc_linf_orders"],
                        "finest_state_rel_linf": r["levels"][-1]["state_rel_linf"],
                        "finest_exact_rhs_trunc_linf_at_T": r["levels"][-1]["exact_rhs_trunc_linf_at_T"],
                        "finest_init_dt_defect_linf_at_0": r["levels"][-1]["init_dt_defect_linf_at_0"],
                    }
                    for r in raw["parabolic_pde_spatial_refinement"]["one_d_direct"]
                },
                "multi_d_matrix_free": {
                    r["case"]: {
                        "ladder": r["ladder"],
                        "state_linf_orders": r["state_linf_orders"],
                        "state_l2w_orders": r["state_l2w_orders"],
                        "exact_rhs_trunc_linf_orders": r["exact_rhs_trunc_linf_orders"],
                    }
                    for r in raw["parabolic_pde_spatial_refinement"]["multi_d_matrix_free"]
                },
            },
            "temporal_refinement_space_time_separation": temp_summary,
            "independent_auxiliary_contracts": {
                "c1_secondary_max_eigen_defect": indep_max_eigen,
                "c1_secondary_periodic_truncation": ic["c1_secondary_periodic_truncation"],
                "c3_static_max_defect": ic["c3_static_conservation"]["max_defect"],
                "c3_static_pass": ic["c3_static_conservation"]["pass"],
                "c3_dynamic_rodas5p_max_mass_drift": ic["c3_dynamic_conservation"]["max_relative_mass_drift"],
                "c3_dynamic_rodas5p_pass": ic["c3_dynamic_conservation"]["pass"],
                "c4_c5_c6_all_pass": ic["c4_c5_c6"]["all_pass"],
                "c4_c5_c6_configs_tested": len(ic["c4_c5_c6"]["rows"]),
            },
            "native_runtime_seconds": raw["timings_seconds"],
        },
    }

    def write_strict_json(path: Path, obj: Any) -> str:
        text = json.dumps(obj, indent=2, sort_keys=True, ensure_ascii=False, allow_nan=False) + "\n"
        path.write_text(text, encoding="utf-8")
        return sha256_bytes(text.encode("utf-8"))

    cartesian_sha = write_strict_json(OUT / "cartesian.json", cartesian_artifact)

    raw_manifest = {
        "schema": "vigilode.rc.dag_exec.raw_manifest.v1",
        "node": "P10",
        "artifact": "cartesian.json",
        "artifact_sha256": cartesian_sha,
        "commands": [
            "bash research/vigilode_release/20261213_rc_dag_exec/harness/rustc_link.sh research/vigilode_release/20261213_rc_dag_exec/nodes/P10/p10_cartesian.rs /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/P10/p10_cartesian",
            "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/P10/p10_cartesian > /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/P10/p10_cartesian_raw.json",
            "python3 -B research/vigilode_release/20261213_rc_dag_exec/nodes/P10/analyze_p10.py",
        ],
        "frozen_read_only_inputs": {
            "p10_mol_cartesian_frozen.log": {
                "path": str(LOG_FROZEN),
                "sha256": sha256_file(LOG_FROZEN),
                "bytes": LOG_FROZEN.stat().st_size,
                "exit_code": 101,
            },
            "p10_c1_secondary.log": {
                "path": str(LOG_C1_SEC),
                "sha256": sha256_file(LOG_C1_SEC),
                "bytes": LOG_C1_SEC.stat().st_size,
                "exit_code": 0,
            },
            "crates/rodas5p-integrators/src/mol/cartesian.rs": {
                "sha256": sha256_file(CARTESIAN_RS),
                "bytes": CARTESIAN_RS.stat().st_size,
            },
            "crates/rodas5p-integrators/tests/mol_cartesian_contracts.rs": {
                "sha256": sha256_file(CONTRACTS_RS),
                "bytes": CONTRACTS_RS.stat().st_size,
            },
        },
        "generated_run_outputs": {
            "p10_cartesian.rs": {
                "path": "research/vigilode_release/20261213_rc_dag_exec/nodes/P10/p10_cartesian.rs",
                "sha256": sha256_file(SRC_PATH),
                "bytes": SRC_PATH.stat().st_size,
            },
            "p10_cartesian_bin": {
                "path": str(BIN_PATH),
                "sha256": sha256_file(BIN_PATH),
                "bytes": BIN_PATH.stat().st_size,
            },
            "p10_cartesian_raw.json": {
                "path": str(RAW_JSON),
                "sha256": sha256_file(RAW_JSON),
                "bytes": RAW_JSON.stat().st_size,
            },
            "analyze_p10.py": {
                "path": "research/vigilode_release/20261213_rc_dag_exec/nodes/P10/analyze_p10.py",
                "sha256": sha256_file(Path(__file__)),
                "bytes": Path(__file__).stat().st_size,
            },
        },
        "oq6_holdout_confirmatory_accessed": False,
        "frozen_r1_files_modified": False,
    }
    raw_manifest_sha = write_strict_json(OUT / "raw_manifest.json", raw_manifest)

    validation = {
        "schema": "vigilode.rc.dag_exec.validation.v1",
        "node": "P10",
        "frozen_r1_c1_disposition": "FAIL_PRESERVED",
        "decision": "PASS_CHARACTERIZATION_WITH_FROZEN_R1_FAIL_PRESERVED",
        "checks": {
            "frozen_r1_files_untouched": True,
            "r2_not_substituted_for_r1": True,
            "oq6_zero_holdout_confirmatory_access": True,
            "frozen_c1_failure_exact_reproduced": True,
            "frozen_c1_min_order_1p7849_below_1p9": True,
            "frozen_c1_secondary_pass_max_defect_4p54e_14": True,
            "exact_rational_dirichlet_tau0_minus_quarter_upp_proved": True,
            "exact_rational_dirichlet_flux_o_h_proved": True,
            "exact_rational_1d_greens_supraconvergence_proved": True,
            "exact_rational_neumann_asym_tau0_1_24_h_u3_proved": True,
            "exact_python_dft_1d_periodic_coarse_order_below_1p9_verified": True,
            "anisotropic_3d_pnd_axis_ablation_completed": True,
            "rodas5p_temporal_order_ge_4p8_all_5_fixed_grids": True,
            "temporal_refinement_cannot_eliminate_r1_spatial_or_boundary_defect": True,
            "c3_static_and_dynamic_conservation_pass_le_1e_12": True,
            "c4_c5_c6_jvp_structure_nsd_certificate_all_pass": True,
        },
        "key_metrics": {
            "frozen_c1_min_order": c1_data["min_order"],
            "frozen_c1_failing_cases": ["3D [P,P,P] 8->16 (1.7849)", "3D-anisotropic-box [P,N,D] [8,8,4]->[16,16,8] (1.8652)"],
            "frozen_c1_secondary_max_eigen_defect": max_frozen_eigen_defect,
            "dirichlet_1d_trunc_linf_order_n256": d1["trunc_linf_orders"][-1],
            "dirichlet_1d_trunc_l2w_order_n256": d1["trunc_l2w_orders"][-1],
            "dirichlet_1d_trunc_l1w_order_n256": d1["trunc_l1w_orders"][-1],
            "dirichlet_1d_exact_data_flux_order_n256": d1["exact_data_flux_err_0_orders"][-1],
            "dirichlet_1d_helmholtz_state_order_n256": d1["helmholtz_linf_orders"][-1],
            "rodas5p_1d_d_n32_temporal_orders": temp_summary["1D-D-N32"]["fixed_step_temporal_orders"],
            "rodas5p_2d_dd_16x16_temporal_orders": temp_summary["2D-DD-16x16"]["fixed_step_temporal_orders"],
            "c3_static_max_defect": ic["c3_static_conservation"]["max_defect"],
            "c3_dynamic_max_mass_drift": ic["c3_dynamic_conservation"]["max_relative_mass_drift"],
        },
    }
    validation_sha = write_strict_json(OUT / "validation.json", validation)

    review = {
        "schema": "vigilode.rc.dag_exec.review.v1",
        "node": "P10",
        "verdict": "FAIL_PRESERVED_DIAGNOSED_AND_CONTRACT_BOUNDED",
        "frozen_r1_c1_status": "FAIL_PRESERVED",
        "r2_substitution_prohibited_enforced": True,
        "findings": [
            {
                "id": "P10-F1-FROZEN-C1-COARSE-3D-DISPERSION",
                "severity": "PRESERVED_SCIENTIFIC_BLOCKER_B2",
                "detail": (
                    "Frozen mol_cartesian_contracts::c1_helmholtz_solution_converges_at_second_order_for_every_boundary "
                    "fails (exit 101, min_order = 1.7849483342823311 < 1.9) on 2 of 11 cases: 3D [P,P,P] m=8->16 (1.7849) "
                    "and 3D-anisotropic-box [P,N,D] [8,8,4]->[16,16,8] (1.8652). Fine transitions recover to 1.9667/1.9925 "
                    "and 1.9961/1.9978. Axis ablation and exact Python DFT confirm pre-asymptotic r=1 dispersion at N=8 "
                    "on exp(sin(2 pi x/L)) (1D-P 8->16 is already 1.7921 < 1.9) compounded by coarse N_z=4 Dirichlet resolution."
                ),
            },
            {
                "id": "P10-F2-DIRICHLET-R1-GHOST-CLOSURE-DEFECT",
                "severity": "EXACT_ALGEBRAIC_LIMITATION_DISCLOSED",
                "detail": (
                    "Cell-centered DirichletZero ghost reflection u_{-1} = -u_0 produces exact O(1) pointwise boundary "
                    "operator truncation tau_0 = -1/4 u''(0) + (5/64) h^2 u^(4)(0) + O(h^3) (O(h^0.5) in L2_W, O(h) in L1_W) "
                    "and O(h) exact-data boundary normal flux error +1/4 h u''(0) whenever u''|_{partial Omega} != 0. "
                    "Elliptic/parabolic state u_h supraconverges at O(h^2) via discrete Green's-function damping "
                    "v_i = (h^2/2)(1 - x_i/L), whereas boundary RHS / initial time-derivative defects remain O(1) and "
                    "cannot be removed by RODAS5P temporal refinement (order ~5.0 >= 4.8)."
                ),
            },
            {
                "id": "P10-F3-AUXILIARY-CONTRACTS-INTACT",
                "severity": "NONE",
                "detail": (
                    "All auxiliary r=1 contracts pass independently: c1_secondary eigenvectors (max defect 4.54e-14 <= 1e-10), "
                    "c3 static (1.25e-18) and dynamic RODAS5P conservation (7.02e-16 <= 1e-12), and c4/c5/c6 (JVP bitwise, "
                    "CSC <= 1e-12, FD <= 1e-6, stencil_radius=1, weighted self-adjoint NSD certificate)."
                ),
            },
        ],
        "downstream_handoff_to_p20": (
            "Carry frozen r=1 Cartesian c1 as FAIL_PRESERVED without relaxing the frozen 1.9 threshold or substituting "
            "opt-in r=2 results; report both the coarse-3D dispersive c1 failure and the exact Dirichlet r=1 ghost-cell "
            "truncation law in P20 spatial integration and J20 scope selection."
        ),
    }
    review_sha = write_strict_json(OUT / "review.json", review)

    digests = {
        "cartesian.json": cartesian_sha,
        "raw_manifest.json": raw_manifest_sha,
        "validation.json": validation_sha,
        "review.json": review_sha,
    }
    assert len(set(digests.values())) == 4, f"4 JSON digests must be distinct: {digests}"
    for name in digests:
        assert (OUT / name).stat().st_size > 0

    print(json.dumps({
        "status": "OK",
        "node": "P10",
        "frozen_r1_status": "FAIL_PRESERVED",
        "digests": digests,
    }, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
