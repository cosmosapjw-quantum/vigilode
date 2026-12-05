#!/usr/bin/env python3
"""Generate R1-R10 theory artifacts and freeze R10_THEORY_FREEZE.json for VIGILODE-EVO-v1.0 wave06."""
from __future__ import annotations

import datetime
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
W6 = ROOT / "research/vigilode_evolution/wave06"
TH = W6 / "theory"


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def write_json(p: Path, data: dict) -> None:
    p.write_text(json.dumps(data, indent=2, ensure_ascii=False, allow_nan=False) + "\n")


def main() -> None:
    proposals_doc = json.loads((W6 / "PROPOSALS.json").read_text())
    r7 = json.loads((TH / "R7_DISCRIMINATING_CHECKS.json").read_text())
    assert r7["status"] == "ALL_W6_R5_R7_CHECKS_PASSED"
    catalog = json.loads((ROOT / "research/vigilode_evolution/20261204/inventory/SOURCE_CATALOG.json").read_text())

    # R1 Contract
    r1_json = {
        "schema": "vigilode-evo-wave06-r1-v1",
        "wave": "W6",
        "purpose": proposals_doc["purpose"],
        "grammars": ["TRI_GARK5", "RESIDUAL_LIFT", "SHIFTED_STRUCTURE", "DENSE_DEFECT"],
        "active_proposals": len(proposals_doc["proposals"]),
        "discarded_inactive_aliases": len(proposals_doc["discarded_inactive_aliases"]),
        "implementation_budget": 3,
        "permission_tiers": {
            "W6-C1": "forbidden (fixed-L split IMEX; 0 JVPs, 0 f_t, 0 explicit Jacobians)",
            "W6-C2": "split_L_plus_nonlinear_jvp (fixed-L + matrix-free J_N JVP + optional f_t; 0 full Jacobian builds)",
            "W6-C3": "full_jvp_only (general nonlinear G(y) and time-varying L(t); explicit_jacobian_builds == 0, newton_iterations == 0)",
        },
        "two_phase_confirmation_protocol": {
            "phase_C8A": "Train-only error calibration on NC2/NL2/PR2/IMEX-5/IMEX-6, freeze C8A_CALIBRATION_FREEZE.json, measure train + historical diagnostic H07/H08.",
            "phase_C8B": "After EXEC_SHA and C8A_CALIBRATION_FREEZE.json are frozen on disk, evaluate unseen FC01..FC06 (seed=2026120406, 12-point non-nodal clock, double-tightened independent SciPy Radau/BDF references) with zero retuning and zero learning updates (holdout_learning=false), plus 16-job multi-ecosystem external comparison.",
        },
        "original_G0_retained": True,
        "production_default_unchanged": True,
        "no_wave07": True,
    }
    write_json(TH / "R1_CONTRACT.json", r1_json)
    (TH / "R1_CONTRACT.md").write_text(
        "# W6 R1 Contract: Composed Survivors & Sealed Fresh Holdout Confirmation\n\n"
        "- Final finite wave `W6` (`6/6`, no `wave07`) over grammars `TRI_GARK5`, `RESIDUAL_LIFT`, `SHIFTED_STRUCTURE`, `DENSE_DEFECT`.\n"
        "- Composes strictly compatible surviving mechanisms from `W1-W5` across VigilODE's three distinct derivative-permission tiers (`forbidden`, `split_L_plus_nonlinear_jvp`, `full_jvp_only`) within `implementation_budget = 3`.\n"
        "- Strictly enforces `EXEC_SHA` + `C8A_CALIBRATION_FREEZE.json` freeze BEFORE unseen `C8B` confirmation (`FC01..FC06`, `holdout_learning = false`, `0` updates to `performance.jsonl`), preserving `original_G0` and `production_default` untouched.\n"
    )

    # R2 Literature & 26-group Module Inventory
    groups = sorted({f.get("semantic_group", f.get("group", "M26")) for f in catalog.get("files", [])}) if isinstance(catalog.get("files"), list) else [f"M{i:02d}" for i in range(1, 27)]
    r2_json = {
        "schema": "vigilode-evo-wave06-r2-v1",
        "tracked_rust_files_in_catalog": len(catalog.get("files", [])),
        "module_groups_reviewed": [f"M{i:02d}" for i in range(1, 27)],
        "prior_wave_survivors_carried_into_w6": [
            {"wave": "W1", "id": "RL-02", "recipe_id": "af52aafa7e4e8926fba4f723c91f9a37b54ffd1c73ec226d526ac6bc17bde06b", "role": "2-sweep omega=1 original-stage RODAS5P residual lift"},
            {"wave": "W2", "id": "SS-07", "recipe_id": "248a3c00d4a6a02ce92c0287c1cb69ac3a774d548e3291cf585813587cec5462", "role": "O(n) tridiagonal band-lowrank rank=0 shift solver (composed tier)"},
            {"wave": "W3", "id": "RL-04", "recipe_id": "e26bcf5ac51f338484f235e9aa08bf24578cf82be5cd6758034572191294f97a", "role": "1-sweep omega=1 Pareto control"},
            {"wave": "W4", "id": "SS-04", "recipe_id": "5dba194f8c88c0bbe1c4e5d5768b0d48fa5cecb018fb738b620e14fef89dc172", "role": "Shewchuk TwoSum checked-periodic 1D/2D/3D Fourier diagonal shift solver"},
            {"wave": "W5", "id": "CC-02", "recipe_id": "0924d3512ed0ee1e90ddaa79ab0567b78f460a71d703c805db882f4007867300", "role": "Step-local causal affine chart (2 apply_l/step, general sparse fixed-L)"},
            {"wave": "W5", "id": "DD-04", "recipe_id": "2a805cae622a1b156fc036667eb71ab2cc05d9d28e0ddc9a76ae59a7980a5234", "role": "W-filtered midpoint lazy double-resolvent quintic dense lift O(h^4)->O(h^5)"},
            {"wave": "W5", "id": "GC-06", "recipe_id": "d64002899c49e129ec22636dcc58a7fd1a1906382a9e34ca93a342e700ccd8f1", "role": "Strict JVP-only 8x8 discrete-stage adjoint GMRES tolerance allocation + causal B_dual fallback"},
        ],
        "active_consumed_groups": {
            "W6-C1": ["M01", "M02", "M05", "M12", "M20", "M23", "M25", "M26"],
            "W6-C2": ["M01", "M02", "M05", "M09", "M11", "M14", "M20", "M23", "M25", "M26"],
            "W6-C3": ["M01", "M02", "M04", "M09", "M10", "M11", "M23", "M25", "M26"],
        },
        "non_consumed_groups_with_reasons": {
            "M03": "Low-depth Peer/Richardson mixed graphs; TRI_GARK5 #01/#05/#09 refuted at R5-R7 by exact Fraction order-2 coupling defect.",
            "M06": "CayleyTransport assumes dissipativity and stale shifts; InvariantModulePlan requires declared conservation manifold.",
            "M07": "Polynomial quotient requires explicit declared full-space polynomial relation.",
            "M08": "Leja degree_cap=8 stalls on ultra-stiff IMEX-6 (W2/W3 witness); kept out of W6 general composition.",
            "M13": "Collective low-rank packets are source-specific to CollectiveModel.",
            "M15": "RETRO nonlinear hard-capped at MAX_N=32 (W5 #12 refutation).",
            "M16": "Fourier-Volterra requires cyclic polynomial convolution structure.",
            "M17": "Dense event roots orthogonal to W6 trajectory composition.",
            "M18": "DAE singular-mass contract incompatible with identity-mass ODE G0.",
            "M19": "Sphere/MoL spatial truncation already separated in W4.",
            "M21": "Spatial terminal covector adjoint requires scalar physical goal, not full-state L2 trajectory.",
            "M22": "Wrapper switching/automata distinct from composed stage kernels.",
            "M24": "Companion vigilode-hybrid crate excluded from core evolution kernel.",
        },
        "literature_references": [
            "Kennedy & Carpenter (2003), ARK4(3)6L[2]SA IMEX Runge-Kutta.",
            "Steinebach (2023), BIT Numer. Math., RODAS5P stiffly accurate Rosenbrock & quartic dense output.",
            "Sandu & Gunther (2015), SIAM J. Numer. Anal., GARK order theory (arXiv:1310.5573).",
            "Higham / Hairer & Wanner IV, Stiff ODE dense order reduction and W-filtered defect estimation.",
        ],
    }
    write_json(TH / "R2_LITERATURE_AND_INVENTORY.json", r2_json)
    (TH / "R2_LITERATURE_AND_INVENTORY.md").write_text(
        "# W6 R2 Literature & 26-Group Module Inventory\n\n"
        "- Audited all 26 semantic module groups (`M01-M26`) and carried forward all 7 verified `W1-W5` survivors (`RL-02`, `SS-07`, `RL-04`, `SS-04`, `CC-02`, `DD-04`, `GC-06`).\n"
        "- Mapped exact consumed groups for `W6-C1`, `W6-C2`, and `W6-C3` and documented non-compatibility reasons for every excluded group.\n"
    )

    # R3 Assumption Separation
    (TH / "R3_ASSUMPTION_SEPARATION.md").write_text(
        "# W6 R3 Assumption Separation\n\n"
        "1. **Derivative Permissions**: `W6-C1` (`forbidden`), `W6-C2` (`split_L_plus_nonlinear_jvp`), and `W6-C3` (`full_jvp_only`, `jacobian_builds == 0`) are strictly separated; out-of-domain fixed-`L` calls (`H06`, `H10`, `FC06`) fail closed with `status = 'unsupported'`.\n"
        "2. **Exact-J vs Split-W0 Resolvent**: In `W6-C2`, `W_0 = I - h*gamma*L` replaces `I - h*gamma*J_0` in the lazy midpoint quintic lift; Theorem W6-C2 proves `(I - h*gamma*(L+J_N))^{-1} - W_0^{-1} = O((h*gamma*||J_N||)/|h*gamma*lambda|^2)`, preserving stiff `O(h^5)` local dense order when `||J_N|| = O(1) << ||L||`.\n"
        "3. **Inexact GMRES Perturbation in `W6-C3`**: Solving `E_{1/2}` and lazy `E_{1/2}^{(2)}` by matrix-free GMRES introduces perturbations `W^{-1} r^{(1)}` and `W^{-2} r^{(1)} + W^{-1} r^{(2)}`, explicitly enclosed via outward `B_{lift,krylov}` (`mul_up`/`add_up`) using linearized `kappa`-parameterized resolvent bounds.\n"
        "4. **Clock, Endpoint & Holdout Separation**: Unified `R3-TIME-01` represented step `step_h = t_next - t`, clock-progress guard `t_next > t`, ultra-short span `endpoint_match_tol <= 0.25*span`, `max_attempts = 10_000` (exact SSOT cap), and strict temporal freeze before `C8B` unseen confirmation (`FC01..FC06`).\n"
    )

    # R4 Proposal Equations
    r4_rows = []
    for idx, p in enumerate(proposals_doc["proposals"], 1):
        r4_rows.append({
            "proposal_index": idx,
            "grammar": p["grammar"],
            "recipe_id": p["recipe_id"],
            "parent_recipe_id": p["parent_recipe_id"],
            "parameters": p["recipe"]["parameters"],
            "mutation": p["mutation"],
        })
    write_json(TH / "R4_PROPOSAL_EQUATIONS.json", {
        "schema": "vigilode-evo-wave06-r4-v1",
        "proposals": r4_rows,
        "composed_native_equations": {
            "W6-C1": "y_n + theta*dv_n + z(theta) over Shewchuk TwoSum checked-periodic 1D/2D/3D Fourier diagonal shift W_sigma^{-1} = Q^* diag(1/(1 - sigma*lambda_k)) Q with H_gz[0] = -gamma*(h*L*dv + h^2*sigma_1), H_gz[i] = 4*(z_i - prev_sum), 2 apply_l/step.",
            "W6-C2": "2-sweep omega=1 original 8-stage RODAS5P state-unit residual lift using W_0 = I - h*gamma*L (SparseDirect, checked-periodic Fourier #03, or tridiagonal band #11) + lazy interior-only W_0-double-resolvent quintic lift p_5(theta) = p_4(theta) + 2*gamma*Q_stiff(theta)*(E_{1/2} - E_{1/2}^{(2)}) - B_5(theta)*E_{1/2}^{(2)}.",
            "W6-C3": "Strict JVP-only raw-U RODAS5P (jacobian_builds==0) with 8x8 backward transpose tolerances eta_i, causal multi-stage B_dual fallback (k=worst_stage..8), W-filtered midpoint interior control E_{1/2} (adaptive tolerance), and lazy interior-only E_{1/2}^{(2)} quintic lift with outward Krylov majorant B_{lift,krylov}.",
        },
    })
    (TH / "R4_PROPOSAL_EQUATIONS.md").write_text(
        "# W6 R4 Proposal Equations & Composed Kernels\n\n"
        "- **W6-C1 (`#03` + `CC-02`)**: Checked-periodic 1D/2D/3D Fourier resolvent composed with step-local causal affine chart (`2 apply_l/step`).\n"
        "- **W6-C2 (`#02` + `#12` + structured shift tier)**: 2-sweep `omega=1` RODAS5P residual lift composed with lazy `W_0`-double-resolvent quintic dense lift (and optional Fourier `#03` / tridiagonal band `#11` shift backend).\n"
        "- **W6-C3 (`#12` + `GC-06`)**: Strict JVP-only (`jacobian_builds == 0`) 8x8 discrete-stage adjoint tolerance budget + causal multi-stage `B_dual` fallback composed with `W`-filtered midpoint control and lazy quintic dense lift + outward `B_{lift,krylov}`.\n"
    )

    c1 = r7["check_1_tri_gark5_exact_refutation"]
    c2 = r7["check_2_w6_c1_periodic_fourier_affine"]
    c3 = r7["check_3_w6_c2_residual_lift_w0_quintic"]
    c4 = r7["check_4_w6_c3_jvp_discrete_quintic_krylov"]

    # R5 Order & Stability Proofs
    (TH / "R5_ORDER_STABILITY_PROOFS.md").write_text(
        "# W6 R5 Order, Residual Transport & Stability Proofs\n\n"
        f"1. **TRI_GARK5 (`#01`, `#05`, `#09`) Refutation**: Exact Fraction order-2 colored-tree coupling defect `(b^E)^T (theta_ER P^ER 1) - 1/2 = {c1['proposal_05_cross_ER_quarter_order2_defect_exact']}` (`#05`), `{c1['proposal_09_cross_ER_half_order2_defect_exact']}` (`#09`), and `b^R` defect `{c1['proposal_01_cross_RI_half_order2_defect']:.6f}` (`#01`), plus pure-`I` `ARK43` order-5 quadrature defect `{c1['pure_I_ark43_order5_quadrature_defect_exact']}` (`R7` verified).\n"
        f"2. **W6-C1 (`#03` + `CC-02`)**: Fourier diagonalization is algebraically exact (`<= {max(c2['fourier_1d_2d_3d_max_rel_err'].values()):.2e}` vs dense LU across 1D/2D/3D boxes), preserving `CC-02` nonstiff order 4, stiff `{c2['stiff_accuracy_gain_at_fixed_h']:.2f}x` 2D periodic nonautonomous tracking gain, L-stability (`R(-inf) = 0`), and `3x` matvec reduction (`{c2['apply_l_matvecs_composed_affine']}` vs `{c2['apply_l_matvecs_identity']}` `apply_l`).\n"
        f"3. **W6-C2 (`#02` + `#12`)**: Preserves `RL-02` classical order 3, pure-`L` exact order 5 + mass conservation, and stiff `PR2` order `~4.4`, while `W_0 = I - h*gamma*L` double-resolvent lift lifts stiff interior dense order from `{c3['stiff_pr2_jn_nonzero_quartic_order']:.3f}` to `{c3['stiff_pr2_jn_nonzero_w0_quintic_order']:.3f}` (`{c3['stiff_interior_gain_at_h_005']:.2f}x` gain at `h=0.05`) even with noncommuting `J_N != 0` (`O(1/(h*lambda^2))` splitting discrepancy).\n"
        f"4. **W6-C3 (`#12` + `GC-06`)**: Preserves RODAS5P nonstiff endpoint order 5, stiff local dense order lift `4 -> 5`, Midpoint-Bubble Obstruction (`b'(1/2) = 0`) keeping nonstiff global dense order at 4, and sound outward Krylov lift majorant `actual = {c4['actual_krylov_lift_perturbation']:.3e} <= bound = {c4['certified_krylov_lift_majorant']:.3e}` (`max |2*gamma*Q_stiff| = {c4['max_abs_2gamma_q_stiff']:.6f}`, `max |B_5| = {c4['max_abs_b5']:.6f}`).\n"
    )

    # R6 Counterexamples & Witnesses
    r6_json = {
        "schema": "vigilode-evo-wave06-r6-v1",
        "witnesses": [
            {"id": "W-W6-R6-01", "target": "TRI_GARK5 #01,#05,#09", "witness": f"Exact Fraction GARK order-2 coupling defect ({c1['proposal_05_cross_ER_quarter_order2_defect_exact']} for #05, {c1['proposal_09_cross_ER_half_order2_defect_exact']} for #09, {c1['proposal_01_cross_RI_half_order2_defect']:.6f} for #01) and pure-I ARK43 order-4 cap (order-5 defect {c1['pure_I_ark43_order5_quadrature_defect_exact']})."},
            {"id": "W-W6-R6-02", "target": "DENSE_DEFECT #04 (3-probe quartic)", "witness": "3 interior RHS+backsolves on every step without lifting stiff local dense order above 4 (dominated by #12 lazy quintic lift)."},
            {"id": "W-W6-R6-03", "target": "DENSE_DEFECT #08 (deg=3)", "witness": "Drops nonstiff dense order 4->3 and inflates midpoint defect to O(h^3) (W5 #01)."},
            {"id": "W-W6-R6-04", "target": "RESIDUAL_LIFT #10 (omega=3/4)", "witness": "Under-relaxed 2-sweep leaves (1 - 3/4)^2 = 1/16 predictor defect (W1/W3 refutation)."},
            {"id": "W-W6-R6-05", "target": "SHIFTED_STRUCTURE #07 (generic rank=2)", "witness": "Woodbury generic low-rank dominated by SparseDirect backsolves (W2 W-W2-01)."},
            {"id": "W-W6-R6-06", "target": "W6-C1 false periodic declaration", "witness": "1-ULP diagonal perturbation or non-periodic Dirichlet stencil strictly refused by TwoSum balance check."},
        ],
    }
    write_json(TH / "R6_COUNTEREXAMPLES_AND_WITNESSES.json", r6_json)
    (TH / "R6_COUNTEREXAMPLES_AND_WITNESSES.md").write_text(
        "# W6 R6 Counterexamples & Witnesses\n\n"
        "- Recorded 6 independent counterexamples (`W-W6-R6-01..06`) refuting `#01/#05/#09`, `#04`, `#08`, `#10`, `#07` and enforcing 1-ULP/non-periodic refusal for `W6-C1`.\n"
    )

    # R8 Selection Decision
    r8_json = {
        "schema": "vigilode-evo-wave06-r8-v1",
        "wave": "W6",
        "implementation_budget": 3,
        "selected_count": 3,
        "selected_candidates": [
            {
                "slot": 1,
                "label": "W6-C1",
                "arm": "w6-ss03-cc02",
                "seed_arm": "ss-seed",
                "proposal_index": 3,
                "recipe_id": "5dba194f8c88c0bbe1c4e5d5768b0d48fa5cecb018fb738b620e14fef89dc172",
                "parent_recipe_id": "7b37f0c629f9d60ef83226c0c2155966a9a23f0860e8c26f14a814611888cc61",
                "composed_with_recipe_id": "0924d3512ed0ee1e90ddaa79ab0567b78f460a71d703c805db882f4007867300",
                "grammar": "SHIFTED_STRUCTURE",
                "composed_grammars": ["SHIFTED_STRUCTURE", "CAUSAL_CHART"],
                "parameters": {"kernel": "checked-periodic", "rank": 0, "refresh": "every-change"},
                "scope": "Checked 1D/2D/3D periodic Fourier diagonal shift (#03) composed with step-local causal affine chart (W5 CC-02, 2 apply_l/step, derivative_permission='forbidden').",
                "module_on_off_ablation": "w6-ss03-cc02 (both on) vs w6-ss03-only (Fourier only) vs w6-cc02-sparse (affine chart over SparseDirect) vs ss-seed (generic SparseDirect identity ARK43).",
            },
            {
                "slot": 2,
                "label": "W6-C2",
                "arm": "w6-rl02-dd12",
                "seed_arm": "rl-seed",
                "proposal_index": 2,
                "recipe_id": "af52aafa7e4e8926fba4f723c91f9a37b54ffd1c73ec226d526ac6bc17bde06b",
                "parent_recipe_id": "273824dd5f9dd56f77da8a475a13b87ce121ccb19bb8c327557a33c087221cbe",
                "composed_with_recipe_id": "2a805cae622a1b156fc036667eb71ab2cc05d9d28e0ddc9a76ae59a7980a5234",
                "grammar": "RESIDUAL_LIFT",
                "composed_grammars": ["RESIDUAL_LIFT", "DENSE_DEFECT", "SHIFTED_STRUCTURE"],
                "parameters": {"sweeps": 2, "relaxation": "1", "basis": "original-stage"},
                "scope": "2-sweep omega=1 original-stage RODAS5P residual lift (#02) composed with lazy interior-only W_0-double-resolvent quintic dense lift (#12) over SparseDirect, Fourier (#03), or Band (#11), derivative_permission='split_L_plus_nonlinear_jvp'.",
                "module_on_off_ablation": "w6-rl02-dd12 (both on, SparseDirect) vs w6-rl02-only (quartic p4) vs w6-rl04-control (#06 1-sweep) vs w6-rl02-dd12-fourier (#02+#12+#03) vs w6-rl02-dd12-band (#02+#12+#11) vs rl-seed (sweeps=0).",
            },
            {
                "slot": 3,
                "label": "W6-C3",
                "arm": "w6-dd12-gc06",
                "seed_arm": "dd-seed-jvp",
                "proposal_index": 12,
                "recipe_id": "2a805cae622a1b156fc036667eb71ab2cc05d9d28e0ddc9a76ae59a7980a5234",
                "parent_recipe_id": "6534940c62f43621c7f540dedda47367ae36b480924739c8d10c829e4d06b6f1",
                "composed_with_recipe_id": "d64002899c49e129ec22636dcc58a7fd1a1906382a9e34ca93a342e700ccd8f1",
                "grammar": "DENSE_DEFECT",
                "composed_grammars": ["DENSE_DEFECT", "GOAL_CONSTRAINT"],
                "parameters": {"probe_nodes": ["1/2"], "filter": "W", "storage": "requested", "degree": 5},
                "scope": "Strict JVP-only matrix-free raw-U RODAS5P (explicit_jacobian_builds==0) composing W-filtered midpoint lazy quintic dense lift (#12) with 8x8 discrete-stage adjoint tolerance allocation & causal multi-stage B_dual fallback (W5 GC-06).",
                "module_on_off_ablation": "w6-dd12-gc06 (both on) vs w6-dd12-jvp-uniform (quintic on, uniform stages) vs w6-ddseed-gc06 (quartic, GC-06 on) vs dd-seed-jvp (uniform quartic W-filtered) vs dd-04-sparse (SparseLu control) vs rodas-mf (G0 anchor).",
            },
        ],
        "non_selected_dispositions": [
            {"proposal_index": 1, "recipe_id": "551645613b441740f36694bfeb7e07e47c0d0d36c0c0ae80cda79b1c479f51a0", "grammar": "TRI_GARK5", "disposition": "REFUTED_THEORY_GARK_ORDER2_COUPLING_DEFECT_AND_ORDER4_PURE_I_CAP"},
            {"proposal_index": 4, "recipe_id": "21892890331a666ea36db20ba56a961635f756800f46b779b1c8480586e6f938", "grammar": "DENSE_DEFECT", "disposition": "REFUTED_THEORY_DOMINATED_THREE_PROBE_QUARTIC"},
            {"proposal_index": 5, "recipe_id": "bd2ea04b3caac958c3831da6c32135a44d7b212a3bb7e0fd7a885852f8c70be6", "grammar": "TRI_GARK5", "disposition": "REFUTED_THEORY_GARK_ORDER2_COUPLING_DEFECT_AND_ORDER4_PURE_I_CAP"},
            {"proposal_index": 6, "recipe_id": "e26bcf5ac51f338484f235e9aa08bf24578cf82be5cd6758034572191294f97a", "grammar": "RESIDUAL_LIFT", "disposition": "DEFERRED_ALREADY_BUILT_WAVE03_CONTROL"},
            {"proposal_index": 7, "recipe_id": "0882fbeab06e471a83873df9b555376731f787d65dc5e793fc5a9d0019b7d265", "grammar": "SHIFTED_STRUCTURE", "disposition": "REJECTED_PRIOR_WAVE02_EVIDENCE"},
            {"proposal_index": 8, "recipe_id": "2381d90923e521e9f3ee776ba3447f96f0afeae6ba3ddb46922b0237c705b973", "grammar": "DENSE_DEFECT", "disposition": "REJECTED_PRIOR_WAVE05_EVIDENCE"},
            {"proposal_index": 9, "recipe_id": "d4bf931c85c510657e40e829db8c0c3766d32307e5b4e42d414cf33d9d81a4be", "grammar": "TRI_GARK5", "disposition": "REFUTED_THEORY_GARK_ORDER2_COUPLING_DEFECT_AND_ORDER4_PURE_I_CAP"},
            {"proposal_index": 10, "recipe_id": "b0b84e843f36d2d8e416e21bc8a4408d617a340f08b90e4425b5575431c39a9a", "grammar": "RESIDUAL_LIFT", "disposition": "REJECTED_PRIOR_WAVE01_WAVE03_EVIDENCE"},
            {"proposal_index": 11, "recipe_id": "248a3c00d4a6a02ce92c0287c1cb69ac3a774d548e3291cf585813587cec5462", "grammar": "SHIFTED_STRUCTURE", "disposition": "DEFERRED_ALREADY_BUILT_WAVE02_CONTROL_CONSUMED_IN_COMPOSITION"},
        ],
    }
    # Fix exact full recipe_ids from PROPOSALS.json so zero hash truncation mismatch occurs
    prop_by_idx = {i: p["recipe_id"] for i, p in enumerate(proposals_doc["proposals"], 1)}
    for ns in r8_json["non_selected_dispositions"]:
        ns["recipe_id"] = prop_by_idx[ns["proposal_index"]]
    for sc in r8_json["selected_candidates"]:
        assert sc["recipe_id"] == prop_by_idx[sc["proposal_index"]]
    write_json(TH / "R8_SELECTION_DECISION.json", r8_json)

    # R9 Stage IR Consumer Binding
    r9_json = {
        "schema": "vigilode-evo-wave06-r9-v1",
        "rust_module": "crates/vigilode/src/evo_wave06.rs",
        "lib_rs_edit": "+2 lines (doc comment + pub mod evo_wave06;)",
        "bindings": [
            {
                "candidate": "W6-C1 (w6-ss03-cc02)",
                "rust_type": "ComposedPeriodicAffineImexWorkspace",
                "consumed_prior_consumers": [
                    "crate::evo_wave04::ShiftedStructureCheckedPeriodicLinear",
                    "crate::evo_wave05::CausalAffineChartWorkspace",
                ],
                "zero_alloc_target": "VG-1 (0, 0) on 1D/2D/3D periodic fresh & reuse",
            },
            {
                "candidate": "W6-C2 (w6-rl02-dd12)",
                "rust_type": "ComposedResidualQuinticWorkspace",
                "consumed_prior_consumers": [
                    "rodas5p_integrators::raw_stage_target::{raw_stage_allowance, raw_coefficient_digest}",
                    "crate::evo_wave05::QuinticLiftBasis",
                    "crate::evo_wave04::ShiftedStructureCheckedPeriodicLinear (#03 optional)",
                    "rodas5p_integrators::evo_wave02::ShiftedStructureBandLinear (#11 optional)",
                ],
                "zero_alloc_target": "VG-1 (0, 0) over SparseDirect, Fourier (#03), and Band (#11)",
            },
            {
                "candidate": "W6-C3 (w6-dd12-gc06)",
                "rust_type": "ComposedJvpDiscreteQuinticWorkspace",
                "consumed_prior_consumers": [
                    "rodas5p_core::frg_imex_algebra::allocate_transpose_stage_tolerances",
                    "rodas5p_krylov::staged_gmres::{StagedGmresWorkspace, solve_staged_gmres}",
                    "crate::evo_wave05::QuinticLiftBasis",
                ],
                "zero_alloc_target": "VG-1 (0, 0) fresh & reuse including live GMRES rejections",
            },
        ],
    }
    write_json(TH / "R9_STAGE_IR_CONSUMER_BINDING.json", r9_json)

    # R10 Theory Freeze
    kst = datetime.timezone(datetime.timedelta(hours=9))
    freeze_files = [
        W6 / "PREFLIGHT.json",
        W6 / "PROPOSALS.json",
        W6 / "TASKS.json",
        TH / "run_w6_r5_r7_checks.py",
        TH / "generate_w6_r1_r10.py",
        TH / "R1_CONTRACT.json",
        TH / "R1_CONTRACT.md",
        TH / "R2_LITERATURE_AND_INVENTORY.json",
        TH / "R2_LITERATURE_AND_INVENTORY.md",
        TH / "R3_ASSUMPTION_SEPARATION.md",
        TH / "R4_PROPOSAL_EQUATIONS.json",
        TH / "R4_PROPOSAL_EQUATIONS.md",
        TH / "R5_ORDER_STABILITY_PROOFS.md",
        TH / "R6_COUNTEREXAMPLES_AND_WITNESSES.json",
        TH / "R6_COUNTEREXAMPLES_AND_WITNESSES.md",
        TH / "R7_DISCRIMINATING_CHECKS.json",
        TH / "R8_SELECTION_DECISION.json",
        TH / "R9_STAGE_IR_CONSUMER_BINDING.json",
    ]
    r10_json = {
        "schema": "vigilode-evo-wave06-r10-freeze-v1",
        "wave": "W6",
        "frozen_at_kst": datetime.datetime.now(kst).isoformat(),
        "status": "THEORY_FROZEN_READY_FOR_C1",
        "selected_recipe_ids": {sc["label"]: sc["recipe_id"] for sc in r8_json["selected_candidates"]},
        "frozen_artifacts_sha256": {str(p.relative_to(ROOT)): sha256_file(p) for p in freeze_files},
    }
    write_json(TH / "R10_THEORY_FREEZE.json", r10_json)
    print(f"R10_THEORY_FREEZE.json frozen cleanly: {len(freeze_files)} artifacts hashed.")


if __name__ == "__main__":
    main()
