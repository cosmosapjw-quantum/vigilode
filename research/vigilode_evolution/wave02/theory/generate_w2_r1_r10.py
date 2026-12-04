#!/usr/bin/env python3
"""Generate all substantive R1-R10 theory artifacts for VIGILODE-EVO-v1.0 wave02."""
from __future__ import annotations

import datetime
import hashlib
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parents[4]
W2 = ROOT / "research/vigilode_evolution/wave02"
TDIR = W2 / "theory"
KST = datetime.timezone(datetime.timedelta(hours=9))


def sha(p: pathlib.Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def write_json(name: str, obj: dict) -> pathlib.Path:
    p = TDIR / name
    p.write_text(json.dumps(obj, indent=2, ensure_ascii=False, allow_nan=False) + "\n")
    return p


def write_md(name: str, text: str) -> pathlib.Path:
    p = TDIR / name
    p.write_text(text.strip() + "\n")
    return p


def main() -> None:
    props_doc = json.loads((W2 / "PROPOSALS.json").read_text())
    r7 = json.loads((TDIR / "R7_DISCRIMINATING_CHECKS.json").read_text())
    props = props_doc["proposals"]
    aliases = props_doc["discarded_inactive_aliases"]
    assert len(props) == 12 and len(aliases) == 4

    # R1
    write_json("R1_CONTRACT.json", {
        "schema": "vigilode-evo-wave02-r1-contract-v1",
        "wave": "W2",
        "purpose": props_doc["purpose"],
        "grammars": ["SHIFTED_STRUCTURE", "KRYLOV_TRANSPORT", "PHI_SOURCE"],
        "proposal_denominator": 12,
        "discarded_inactive_aliases": 4,
        "implementation_budget": 3,
        "caps": {
            "wave_wall_seconds": 7200,
            "native_seconds": 120,
            "memory_gib": 8,
            "max_attempts": 10000,
            "build_jobs": 4,
            "numerical_threads": 1,
        },
        "accuracy_contract": {
            "targets": [1e-4, 1e-6, 1e-8],
            "calibration_grid": [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 3e-8, 1e-8, 3e-9, 1e-9],
            "norm": "max over requested clock of ||y - y_ref||_2 / max(||y_ref||_2, 1e-30)",
            "proxy_gate": "d <= target/100, E + d <= target, max(E + d) / min(E - d) <= 1.25",
            "holdout_learning": False,
        },
        "original_G0_unchanged": True,
        "timing_authority": "diagnostic_only",
    })
    write_md("R1_CONTRACT.md", """
# Wave02 R1 — Calculable Research Question & Comparison Contract

- **Wave**: `W2` (`SHIFTED_STRUCTURE`, `KRYLOV_TRANSPORT`, `PHI_SOURCE`)
- **Central Question**: Holding the original `ARK4(3)6L[2]SA` stage equations (for `SHIFTED_STRUCTURE` and `KRYLOV_TRANSPORT`) or exact Variation-of-Constants exponential integral (for `PHI_SOURCE`) fixed, which concrete internal mechanism produces genuine, unconfounded, zero-allocation work/wall improvements under matched physical requested-time error?
- **Key `wave01` Carry-Forward Requirements**:
  1. Include an explicit unconfounded `KT-pooled-0` (`solve_gmres_into` + pre-sized `GmresWorkspace::with_ls_workspace()`, `recycle_dimension = 0`) control alongside the SSOT-mandated `KT-seed` (`solve_gmres` bypass) so physical basis/image transport is never confounded by workspace/per-column-QR churn.
  2. Use a half-decade train calibration grid (`11` `rtol` values) and deduplicate identical `(case, cand_arm, base_arm, cand_rtol, base_rtol)` matches before paired timing and `performance.jsonl`.
  3. Enforce `VG-1` zero hot-loop allocation tests across ALL 3 selected native implementations and full callback audit instrumentation across ALL arm families.
""")

    # R2
    rust_files = sorted(str(p.relative_to(ROOT)) for p in (ROOT / "crates").rglob("*.rs"))
    r2_groups = [
        {"group": "M04", "relevance": "DIRECT_CONSUMER", "modules": ["crates/rodas5p-krylov/src/gmres.rs", "gmres_into.rs", "workspace.rs", "gcrodr.rs", "shared_basis.rs"], "wave02_role": "Consumed by KT-05 (recycle_dim=4), KT-pooled-0, KT-seed (solve_gmres bypass), and GCRO-DR(0) negative control."},
        {"group": "M05", "relevance": "DIRECT_CONSUMER", "modules": ["crates/rodas5p-core/src/low_rank_bordered.rs", "crates/rodas5p-core/src/bordered.rs", "crates/rodas5p-integrators/src/rdi_bordered_imex.rs", "crates/vigilode/src/graph_schur.rs"], "wave02_role": "LowRankBorderedPreconditioner(rank=0) + LowRankApplyWorkspace directly consumed by SS-07; graph_schur cubic solver unused (targets polynomial cubic pencils, not general tridiagonal IMEX)."},
        {"group": "M06", "relevance": "DIRECT_THEORY_REF", "modules": ["crates/rodas5p-core/src/resolvent_transport.rs"], "wave02_role": "Informs physical image transport W_sigma U = U - sigma L U validity and live-residual mismatch guards."},
        {"group": "M08", "relevance": "DIRECT_CONSUMER", "modules": ["crates/rodas5p-core/src/leja_action.rs", "polynomial_action.rs", "taylor_phi_total.rs"], "wave02_role": "leja_points_with_setup_work, leja_node_bounds_with_setup_work, leja_divided_differences_certified, CertifiedLejaCoeffCache directly consumed by PS-12 & PS-seed; cross-checked against leja_phi_action_enclosed_with_workspace; taylor_phi_total used as nonnormal growth witness."},
        {"group": "M10", "relevance": "DIRECT_CONSUMER", "modules": ["crates/rodas5p-integrators/src/frg_inner_budget.rs", "crates/rodas5p-integrators/src/evo_wave01.rs"], "wave02_role": "Exact ARK43 sensitivity factor c_sens = 8211/50924 scales inner_fraction for KT-05/KT-pooled-0/KT-seed."},
        {"group": "M13", "relevance": "NON_APPLICABLE_DOMAIN", "modules": ["crates/rodas5p-integrators/src/damped_packet.rs"], "wave02_role": "Unused in general IVP stepper: requires rotating-frame collective cubic model (CollectiveModel), not general split N(t,y)."},
        {"group": "M20", "relevance": "P0_ESTABLISHED_DEFERRED", "modules": ["crates/vigilode/src/imex_spatial.rs"], "wave02_role": "SeparableImexLinear::from_checked_sparse_periodic_diffusion already verified in P0; #10 deferred under budget=3 to avoid redundant P0 re-benchmarking."},
        {"group": "M01-M03,M07,M09,M11-M12,M14-M19,M21-M26", "relevance": "SUPPORT_OR_OTHER_WAVES", "modules": ["imex_rosenbrock.rs", "directed.rs", "sparse_direct.rs", "output.rs"], "wave02_role": "Shared infrastructure (ARK43 driver, directed rounding, SparseDirect seed, OutputSchedule); remaining specialized groups reserved for W3-W6."},
    ]
    write_json("R2_LITERATURE_AND_INVENTORY.json", {
        "schema": "vigilode-evo-wave02-r2-inventory-v1",
        "rust_source_file_count": len(rust_files),
        "module_group_audit_M01_M26": r2_groups,
    })
    write_md("R2_LITERATURE_AND_INVENTORY.md", f"""
# Wave02 R2 — Primary Asset Inventory & Module Consumption Map

Audited all `{len(rust_files)}` tracked Rust files across 9 crates and all 26 module groups (`M01–M26`) for `wave02`:
- **`SHIFTED_STRUCTURE` (`M05`, `M20`)**: Directly consumes `rodas5p_core::low_rank_bordered::{{LowRankBorderedPreconditioner, LowRankApplyWorkspace}}` (`rank=0`) for `SS-07`. `graph_schur.rs` (cubic pencil) is non-applicable to general tridiagonal IMEX; `imex_spatial.rs` (`#10`) is already verified in P0 and deferred under `implementation_budget=3`.
- **`KRYLOV_TRANSPORT` (`M04`, `M06`, `M10`)**: Directly consumes `rodas5p_krylov::{{solve_gmres, solve_gmres_into, GmresWorkspace::with_ls_workspace, solve_gcrodr}}` and `evo_wave01::ark43_stage_sensitivity_factor` (`c_sens = 8211/50924`).
- **`PHI_SOURCE` (`M08`, `M11`, `M13`)**: Directly consumes `rodas5p_core::leja_action::{{leja_points_with_setup_work, leja_node_bounds_with_setup_work, leja_divided_differences_certified, CertifiedLejaCoeffCache, leja_phi_action_enclosed_with_workspace}}` and `taylor_phi_total::certify_fused_phi_total` (nonnormal witness). `damped_packet.rs` is restricted to `CollectiveModel` rotating-frame cubic equations and left unused with explicit domain justification.
""")

    # R3
    write_md("R3_ASSUMPTION_SEPARATION.md", """
# Wave02 R3 — Strict Separation of Assumptions & Domains

1. **Original-Algebra-Preserving vs New Discretization**:
   - `SS-07` (`SHIFTED_STRUCTURE`) and `KT-05` / `KT-pooled-0` / `KT-seed` (`KRYLOV_TRANSPORT`) preserve the **exact `ARK4(3)6L[2]SA` stage equations, controller, and cubic dense output** (`derivative_permission = "forbidden"`, fixed linear `L`).
   - `PS-12` and `PS-seed` (`PHI_SOURCE`) define a **distinct Variation-of-Constants exponential integrator** (`ETD3RK` order 3 vs `ETD1` order 1, `derivative_permission = "forbidden"`, requiring **symmetric nonpositive** `L == L^T` with Gershgorin `spec(L) in [-rho, -lambda]`).
2. **Domain Boundaries (Explicit Typed Refusal, Never Silent Fallback)**:
   - `SS-07` (`band-lowrank, rank=0`): admits ONLY square `2 <= n <= 8192` CSC matrices with `|i - j| <= 1` and strict row diagonal dominance of `I - sigma L`. Refuses cyclic periodic (`IMEX-5`, `H07`), 2D stencils (`H08`, `H09`), time-varying `L(t)` (`H06`), and nonlinear `G(y)` (`H10`).
   - `KT-05` / `KT-pooled-0` / `KT-seed`: admits immutable time-independent `L` (`n <= 8192`); refuses `H06` and `H10`.
   - `PS-12` / `PS-seed`: admits ONLY symmetric nonpositive `L == L^T` with Gershgorin `lambda >= 0`; refuses non-symmetric `NC2, NL2, PR2, H05`, time-varying `H06`, and nonlinear `H10`.
3. **Unconfounded Attribution Separation**:
   - `KT-05` vs `KT-seed` mixes physical transport (`k=4`) with `solve_gmres_into` vs `solve_gmres` workspace/QR differences.
   - `KT-05` vs `KT-pooled-0` isolates pure `k=4` physical image transport (`W_sigma U = U - sigma L U`) on identical pre-sized `GmresWorkspace::with_ls_workspace()`.
""")

    # R4
    write_json("R4_PROPOSAL_EQUATIONS.json", {
        "schema": "vigilode-evo-wave02-r4-equations-v1",
        "proposals": [
            {
                "index": i + 1,
                "grammar": p["grammar"],
                "recipe_id": p["recipe_id"],
                "parameters": p["recipe"]["parameters"],
                "equations": p["equations"],
            }
            for i, p in enumerate(props)
        ],
    })
    write_md("R4_PROPOSAL_EQUATIONS.md", """
# Wave02 R4 — Typed Stage & Operator Equations

1. **`SS-07` (`SHIFTED_STRUCTURE`: `kernel="band-lowrank", rank=0`)**:
   - Exact tridiagonal extraction `L = tridiag(sub, diag, sup)` (rejecting any nonzero with `|i - j| > 1`).
   - For each new shift `sigma >= 0`, build `W = I - sigma L` and factor via `LowRankBorderedPreconditioner::refactor(n, 0, 0, &W_band, ...)`; solve via `apply_with_workspace` and certify original-CSC residual `||b - (u - sigma L u)||_2 <= tol`.
2. **`KT-05` (`KRYLOV_TRANSPORT`: `recycle_dimension=4, refresh="every-shift", inner_fraction="1/10"`)**:
   - Maintain orthonormal physical basis `U` (`k <= 4`) and exact images `V = L U`. On every shift prepare, form `C_sigma = U - sigma V` and MGS-QR `C_sigma = Q R`.
   - Stage 1 live operator mismatch check `||C_sigma alpha - W_sigma x0||_2 <= min(1e-9*scale, 0.25*tol).max(64*eps*scale)`.
   - Pass `Some(&x0)` into `solve_gmres_into` with pre-sized `GmresWorkspace::with_ls_workspace()` to certify live true residual `||b - W_sigma u||_2 <= tol`.
   - Unconfounded control `KT-pooled-0`: identical `GmresWorkspace::with_ls_workspace()` + `solve_gmres_into(..., rhs, None, ...)` with `recycle_dimension = 0`.
3. **`PS-12` (`PHI_SOURCE`: `action="leja", degree=8, source_order=3`) vs `PS-seed` (`source_order=1`)**:
   - Symmetric nonpositive Gershgorin enclosure `spec(L) in [-rho, -lambda]`; certified Opitz Newton-Leja divided differences `d_{j,k}` (`degree_cap = 8`, `k in 0..=3`) with outward truncation/DD/recurrence/summation bounds recorded separately.
   - `PS-seed`: `y_{n+1} = phi_0(hL) y_n + h phi_1(hL) N(t_n, y_n)`; embedded defect `h phi_2(hL) (N(t_n+h, y_{n+1}) - N_1)`; VoC dense `phi_0(theta h L) y_n + (theta h) phi_1(theta h L) N_1`.
   - `PS-12` (4-stage strong-stiff-order-3 VoC ETD3RK on `c = (0, 1/2, 1/2, 1)`, resolving the naive 3-stage `b2(0) != 0` order-2 defect discovered in `R7`):
     * `N_1 = N(t_n, y_n)`
     * `Y_2 = phi_0(hL/2) y_n + (h/2) phi_1(hL/2) N_1`, `N_2 = N(t_n + h/2, Y_2)` (predictor stage, `b_2 == 0` identically)
     * `Y_3 = Y_2 + (h/2) phi_2(hL/2) (N_2 - N_1)`, `N_3 = N(t_n + h/2, Y_3)` (exact `psi_{2,3}(z) == 0` for all `z`)
     * `Y_4 = phi_0(hL) y_n + h phi_1(hL) N_1 + 2 h phi_2(hL) (N_3 - N_1)` (exact `psi_{2,4}(z) == 0` for all `z`; also exact stiff-order-2 embedded readout `y_hat`), `N_4 = N(t_n + h, Y_4)`
     * `d_1 = -3 N_1 + 4 N_3 - N_4`, `d_2 = 4(N_1 - 2 N_3 + N_4)` (exact identity `d_1 = 2(N_3 - N_1) - (1/4) d_2`)
     * Main strong-stiff-order-3 readout: `y_{n+1} = Y_4 + h (phi_3(hL) - (1/4) phi_2(hL)) d_2 == phi_0(hL) y_n + h phi_1(hL) N_1 + h phi_2(hL) d_1 + h phi_3(hL) d_2` (one fused `phi_2`/`phi_3` Newton-Leja pass on `d_2`!)
     * Embedded error vector: `e_{n+1} = y_{n+1} - Y_4 = h (phi_3(hL) - (1/4) phi_2(hL)) d_2` (`estimator_order = 2`, zero extra RHS or matvec passes)
     * Continuous VoC dense output at `theta in (0, 1)`: `phi_0(theta h L) y_n + (theta h) phi_1(theta h L) N_1 + (theta^2 h) phi_2(theta h L) d_1 + (theta^3 h) phi_3(theta h L) d_2`.
""")

    # R5
    ps12_l = r7["phi_source"]["nonlinear_nonautonomous_ladders"]["PS-12_order3"]
    pssd_l = r7["phi_source"]["nonlinear_nonautonomous_ladders"]["PS-seed_and_p09_order1"]
    ps_naive = r7["phi_source"]["nonlinear_nonautonomous_ladders"]["naive_3stage_c_0_half_1_order_defect"]
    ps12_st = r7["phi_source"]["stiff_sym_pr_ps12"]
    ps12_z0 = r7["phi_source"]["ps12_regime_checks"]["zero_partition_L_eq_0"]
    write_md("R5_ORDER_STABILITY_PROOFS.md", f"""
# Wave02 R5 — Order, Stability & Residual Transport Proofs

1. **`SS-07` & `KT-05`**:
   - Both solve the exact shifted linear stage equations of `ARK4(3)6L[2]SA` to live residual `||b - W_sigma u||_2 <= tol_i`. Consequently, main (order 4), embedded (order 3), and cubic dense (order 3) accuracy orders match `ARK4(3)6L[2]SA` directly, with `tol_i = clamp(eta * (8211/50924) * rtol, 1e-13, 1e-6) * max(||b_i||_2, atol)`.
   - Exact row diagonal dominance margins verified in `R7`: `NC2/NL2` (`>= 3/4`), `PR2` (`>= 1250.875`), `IMEX-6` (`>= {r7['shifted_structure']['exact_margins']['imex6_min_margin_float']:.6f}`).
2. **`PS-12` (`source_order=3`) vs `PS-seed` (`source_order=1`)**:
   - **Pre-implementation R7 Catch**: Naive 3-stage ETD3RK on `c = (0, 1/2, 1)` drops to global order `{ps_naive['slope_32_64']:.3f}` on nonlinear problems because `b_2(0) = 4 phi_2(0) - 8 phi_3(0) = 2/3 != 0` multiplies `psi_{{2,2}} = -(1/4) phi_2(hL/2) != 0`.
   - **Frozen 4-Stage Strong-Stiff-Order-3 VoC Formulation (`c = (0, 1/2, 1/2, 1)`)**: Satisfies ALL FIVE Hochbruck–Ostermann (2005) strong stiff order-3 conditions identically for all `z = hL` and all non-commuting `J_N`: `sum b_i = phi_1`, `sum b_i c_i = phi_2`, `sum b_i c_i^2 = 2 phi_3`, `psi_{{1,i}} == 0`, and `b_2 == 0, psi_{{2,3}} == 0, psi_{{2,4}} == 0 => sum b_i J psi_{{2,i}} == 0`.
   - Exact Lagrange interpolation at `theta in {{0, 1/2, 1}}` yields `(1,0,0), (0,1,0), (0,0,1)` and exact algebraic shortcut `d_1 == 2(N_3 - N_1) - (1/4) d_2` verified in `Fraction` arithmetic.
   - Verified nonlinear nonautonomous convergence slopes (`R7`):
     * `PS-seed` (`source_order=1`): endpoint slope `{pssd_l['slope_32_64']:.3f}` (order 1).
     * `PS-12` (`L = 0` zero-partition limit): endpoint slope `{ps12_z0['slope_64_128']:.3f}`, dense slope `{ps12_z0['dense_slope_64_128']:.3f}` (order 3).
     * `PS-12` (nonstiff nonlinear): endpoint slope `{ps12_l['slope_32_64']:.3f}`, VoC dense slope `{ps12_l['dense_slope_32_64']:.3f}`, embedded local slope `{ps12_l['embedded_local_slope_32_64']:.3f}` (order 3 / embedded order 2).
     * `PS-12` (stiff symmetric nonlinear `lambda = -10^5`): endpoint slope `{ps12_st['slope_64_128']:.3f}`, VoC dense slope `{ps12_st['dense_slope_64_128']:.3f}` (zero stiff order reduction!).
   - Stability under `degree_cap = 8`: Leja polynomial approximation on `[-h*rho, 0]` is admitted ONLY when outward `truncation_bound + divided_difference_bound <= step_phi_budget` and `h * rho <= LEJA_RANGE_LIMIT = 600`; excessive steps trigger clean adaptive step reduction.
""")

    # R6
    witnesses = [
        {
            "id": "W-W2-01",
            "proposals": ["#01 (0882fbea)", "#04 (6245a8cb)"],
            "grammar": "SHIFTED_STRUCTURE",
            "statement": "kernel='generic' with rank in {1,2} lacks a fast structured B^-1; splitting L = L0 + U V^T over generic CSC LU strictly adds r extra backsolves per shift prepare + r^3 Schur + 4rn flops per stage over rank=0 generic seed.",
            "verdict": "REFUTED_THEORY_GATE",
        },
        {
            "id": "W-W2-02",
            "proposals": ["#11 (0f0cae71)"],
            "grammar": "KRYLOV_TRANSPORT",
            "statement": "inner_fraction=1/20 at recycle_dimension=0 halves inner GMRES tolerance (tol_p11 = 0.5 * tol_seed) at identical outer ARK43 accuracy, guaranteeing matvecs(#11) >= matvecs(seed).",
            "verdict": "REFUTED_THEORY_GATE",
        },
        {
            "id": "W-W2-03",
            "proposals": ["#06 (45d06854)"],
            "grammar": "PHI_SOURCE",
            "statement": "action='laguerre', degree=8, source_order=1: Laguerre recurrence lacks roundoff propagation bound (EstimateOnly in polynomial_action.rs), global order is capped at 1, and truncation bound e^(L'/2) q^9 exceeds 1.0 for all scales L' in [1..16] once h*rho >= 50.",
            "verdict": "REFUTED_THEORY_GATE",
        },
        {
            "id": "W-W2-04",
            "proposals": ["#09 (a0d9755e)"],
            "grammar": "PHI_SOURCE",
            "statement": "action='leja', degree=12, source_order=1: raising polynomial degree 8 -> 12 increases per-step matvecs by +50% while leaving global ODE convergence order capped at 1 (O(h)) for any nonzero N(t,y).",
            "verdict": "REFUTED_THEORY_GATE",
        },
    ]
    write_json("R6_COUNTEREXAMPLES_AND_WITNESSES.json", {"schema": "vigilode-evo-wave02-r6-witnesses-v1", "witnesses": witnesses})
    write_md("R6_COUNTEREXAMPLES_AND_WITNESSES.md", "\n".join(
        ["# Wave02 R6 — Counterexamples & Refutation Witnesses", ""]
        + [f"- **`{w['id']}`** ({w['grammar']} {', '.join(w['proposals'])}): {w['statement']} → **`{w['verdict']}`**" for w in witnesses]
    ))

    # R8
    dispositions = [
        (1, "REFUTED_THEORY_GATE", False, "W-W2-01: kernel='generic' rank=2 strictly dominated in LU backsolves and flops by rank=0 generic seed."),
        (2, "REJECTED_PRIOR_WAVE01_EVIDENCE", False, "Identical to wave01 KT-06 (321a6a52); empirically neutral 0.995x-1.039x across 65 paired train blocks."),
        (3, "DEFERRED_BUDGET_DOMINATED", False, "Valid order-2 ETD2RK lift, strictly dominated in order by #12 (order 3) under implementation_budget=3."),
        (4, "REFUTED_THEORY_GATE", False, "W-W2-01: kernel='generic' rank=1 strictly dominated by rank=0 generic seed."),
        (5, "SELECTED_NATIVE_C1_C10", True, "Candidate 2/3 (KT-05): recycle_dimension=4 matching ARK43's 4 prior implicit stages; paired vs KT-seed AND unconfounded KT-pooled-0."),
        (6, "REFUTED_THEORY_GATE", False, "W-W2-03: Laguerre EstimateOnly, order-1 cap, and degree-8 truncation bound > 1 at h*rho >= 50."),
        (7, "SELECTED_NATIVE_C1_C10", True, "Candidate 1/3 (SS-07): Exact O(n) tridiagonal rank=0 band solver via LowRankBorderedPreconditioner with live CSC residual check."),
        (8, "DEFERRED_ALREADY_BUILT_WAVE01_CONTROL", False, "Already built in wave01 (evo_wave01::KT-03); retained as live cross-control without spending a new wave02 slot."),
        (9, "REFUTED_THEORY_GATE", False, "W-W2-04: degree=12 with source_order=1 adds +50% action cost while remaining global order 1."),
        (10, "DEFERRED_P0_ESTABLISHED_BUDGET_CAP", False, "Checked periodic Fourier solver already built & verified in P0 (imex_spatial.rs); deferred under budget=3 to cover all 3 wave02 grammars."),
        (11, "REFUTED_THEORY_GATE", False, "W-W2-02: inner_fraction=1/20 halves linear tolerance at recycle_dim=0, guaranteeing >= matvecs vs seed."),
        (12, "SELECTED_NATIVE_C1_C10", True, "Candidate 3/3 (PS-12): Certified sparse Newton-Leja degree=8 ETD3RK quadratic source lift (order 1->3, VoC dense order 3, separate error components)."),
    ]
    full_disp = []
    selected = []
    for idx, disp, sel, reason in dispositions:
        p = props[idx - 1]
        row = {
            "index": idx,
            "recipe_id": p["recipe_id"],
            "grammar": p["grammar"],
            "parameters": p["recipe"]["parameters"],
            "disposition": disp,
            "selected_for_native_c1_c10": sel,
            "reason": reason,
        }
        full_disp.append(row)
        if sel:
            selected.append(row)
    assert len(selected) == 3

    write_json("R8_SELECTION_DECISION.json", {
        "schema": "vigilode-evo-wave02-r8-selection-v1",
        "stage": "R8",
        "proposal_denominator": 12,
        "discarded_inactive_aliases": 4,
        "implementation_budget": 3,
        "selected_native_count": 3,
        "refuted_theory_gate_count": sum(1 for _, d, _, _ in dispositions if d == "REFUTED_THEORY_GATE"),
        "rejected_prior_evidence_count": sum(1 for _, d, _, _ in dispositions if d == "REJECTED_PRIOR_WAVE01_EVIDENCE"),
        "deferred_budget_count": sum(1 for _, d, _, _ in dispositions if d.startswith("DEFERRED")),
        "selected_candidates": selected,
        "required_seed_baselines": [
            {"grammar": "SHIFTED_STRUCTURE", "label": "SS-seed", "recipe_id": "7b37f0c629f9ccc7a87a5af23c6805075a00451ddf41d2a7fa94ff7a5f2c8f48", "parameters": {"kernel": "generic", "rank": 0, "refresh": "every-change"}},
            {"grammar": "KRYLOV_TRANSPORT", "label": "KT-seed", "recipe_id": "5f4315baf824af474aca4aba1fe0a527187a03eb585e3ebba4271618abcee1eb", "parameters": {"recycle_dimension": 0, "refresh": "every-shift", "inner_fraction": "1/10"}},
            {"grammar": "PHI_SOURCE", "label": "PS-seed", "recipe_id": "e82d46af2c584029483f6e6738e2e064238e69866c758c4e1560e97e3d60e100", "parameters": {"action": "leja", "degree": 8, "source_order": 1}},
        ],
        "mandatory_unconfounded_ablation_control": {
            "label": "KT-pooled-0",
            "grammar": "KRYLOV_TRANSPORT",
            "purpose": "Isolates pure recycle_dimension=4 physical image transport from solve_gmres_into vs solve_gmres workspace/QR churn (wave01 C9-F01 lesson).",
            "parameters": {"recycle_dimension": 0, "pooled_gmres_workspace": True, "inner_fraction": "1/10"},
        },
        "full_12_proposal_dispositions": full_disp,
        "g0_unchanged": True,
    })

    # R9
    write_json("R9_STAGE_IR_CONSUMER_BINDING.json", {
        "schema": "vigilode-evo-wave02-r9-binding-v1",
        "stage": "R9",
        "target_rust_module": "crates/rodas5p-integrators/src/evo_wave02.rs",
        "bindings": [
            {
                "label": "SS-07",
                "recipe_id": "248a3c00d4a6a02ce92c0287c1cb69ac3a774d548e3291cf585813587cec5462",
                "rust_type": "ShiftedStructureBandLinear",
                "trait_impl": "ImexStiffLinear",
                "consumed_core_modules": ["rodas5p_core::low_rank_bordered::{LowRankBorderedPreconditioner, LowRankApplyWorkspace}"],
                "driver": "ImexRosenbrockWorkspace::integrate_sampled_dense_observed",
            },
            {
                "label": "KT-05 & KT-pooled-0",
                "recipe_id": "58617e31d59965e364c29df04e83697aa7317789918146a63430b5a80be3a308",
                "rust_type": "KrylovTransportW2Linear",
                "trait_impl": "ImexStiffLinear",
                "consumed_core_modules": ["rodas5p_krylov::{solve_gmres, solve_gmres_into, GmresWorkspace::with_ls_workspace}", "crate::evo_wave01::ark43_stage_sensitivity_factor"],
                "driver": "ImexRosenbrockWorkspace::integrate_sampled_dense_observed",
            },
            {
                "label": "PS-12 & PS-seed",
                "recipe_id": "c3615910066bca4fd3eb3e853b9e52efffc73a376d6cd22ffe23689574e54198",
                "rust_type": "PhiSourceWorkspace",
                "trait_impl": "standalone adaptive/fixed ETD-Leja workspace",
                "consumed_core_modules": ["rodas5p_core::leja_action::{leja_points_with_setup_work, leja_node_bounds_with_setup_work, leja_divided_differences_certified, CertifiedLejaCoeffCache, LejaSetupWork}", "rodas5p_core::directed::{Interval, add_up, sub_down, mul_up, mul_down}"],
                "driver": "PhiSourceWorkspace::integrate_sampled_observed",
            },
        ],
    })

    # R10 Freeze
    theory_files = sorted(p for p in TDIR.iterdir() if p.is_file() and p.name != "R10_THEORY_FREEZE.json")
    write_json("R10_THEORY_FREEZE.json", {
        "schema": "vigilode-evo-wave02-r10-freeze-v1",
        "stage": "R10",
        "status": "THEORY_FROZEN_READY_FOR_C1",
        "frozen_at_kst": datetime.datetime.now(KST).isoformat(),
        "parent_commit": "eb23798283e6723ba22e7a1a414b71e26b387934",
        "selected_native_recipes": [
            {"label": "SS-07", "recipe_id": "248a3c00d4a6a02ce92c0287c1cb69ac3a774d548e3291cf585813587cec5462", "parameters": {"kernel": "band-lowrank", "rank": 0, "refresh": "every-change"}},
            {"label": "KT-05", "recipe_id": "58617e31d59965e364c29df04e83697aa7317789918146a63430b5a80be3a308", "parameters": {"recycle_dimension": 4, "refresh": "every-shift", "inner_fraction": "1/10"}},
            {"label": "PS-12", "recipe_id": "c3615910066bca4fd3eb3e853b9e52efffc73a376d6cd22ffe23689574e54198", "parameters": {"action": "leja", "degree": 8, "source_order": 3}},
        ],
        "theory_artifact_sha256": {str(p.relative_to(ROOT)): sha(p) for p in theory_files},
    })
    print("Generated all R1-R10 wave02 theory artifacts cleanly (", len(theory_files) + 1, "files ).")


if __name__ == "__main__":
    main()
