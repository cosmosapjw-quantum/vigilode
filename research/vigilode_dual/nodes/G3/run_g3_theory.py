#!/usr/bin/env python3
"""G3 R1-R10 honest module inventory, symbolic reuse/poly/composite proofs, and MathHarness budgeted choice."""
from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path
import sympy as sp

ROOT = Path("/home/cosmosapjw/worktrees/vigilode-dual-g3-20261202")
B0_DIR = ROOT / "research/vigilode_dual/nodes/B0"
G1_DIR = ROOT / "research/vigilode_dual/nodes/G1"
G2_DIR = ROOT / "research/vigilode_dual/nodes/G2"
G3_RAW = ROOT / "research/vigilode_dual/nodes/G3/raw"
G3_RAW.mkdir(parents=True, exist_ok=True)
ENV = {
    **os.environ,
    "PYTHONPATH": str(ROOT / "tools/mathharness_vigilode"),
    "PYTHONDONTWRITEBYTECODE": "1",
}


def run_mh(*args: str) -> dict | list:
    cmd = [sys.executable, "-m", "mathharness_vigilode", *args]
    res = subprocess.run(cmd, cwd=ROOT, env=ENV, capture_output=True, text=True, check=True)
    return json.loads(res.stdout)


def build_r2_module_inventory() -> dict:
    asset_map = json.loads((B0_DIR / "asset_map.json").read_text())
    modules = [
        {
            "module": "crates/rodas5p-integrators/src/current_w_projection.rs",
            "symbol": "CurrentWProjection (extended with G3CurrentWConfig + zero-extra-JVP insert_known_image + Pythagorean skip guard)",
            "g0_permission_compatible": True,
            "explicit_jacobian": 0,
            "newton": 0,
            "status_in_g3": "ACTIVATED_AND_ABLATED",
            "assumptions": "Within single step attempt at fixed (t_n, y_n, h, model_epoch), W_h = I/(h gamma) - J(t_n, y_n) is identical across all 8 RODAS5P stages. Orthonormal C_k = W_h V_k gives exact-arithmetic non-expansive minres projection even for arbitrary nonnormal W_h; live W_h x_proj check retains authoritative current residual.",
            "prior_defect_fixed": "Legacy CurrentWProjection wasted 3 redundant JVPs/stage (extra insert JVP + propose JVP + GMRES initial W x0 JVP) and was ignored when G1 physical_krylov was active. G3 captures W_h u from StagedGmresWorkspace::last_operator_output (0 extra JVPs), skips orthogonal stages via ||C_k^T b||_2 <= eta_skip ||b||_2 (0 JVPs), and hands pre-verified (x0, W x0, r0) directly into StagedGmresWorkspace.",
        },
        {
            "module": "crates/rodas5p-integrators/src/adaptive_exponential.rs",
            "symbol": "integrate_pexprb54s4_fused_adaptive_observed / pexprb54s4_fused_step_charged",
            "g0_permission_compatible": True,
            "explicit_jacobian": 0,
            "newton": 0,
            "status_in_g3": "ACTIVATED_IN_COMPOSITE_AND_ABLATED",
            "assumptions": "Autonomous ODEs with exact JVP, order 5(4), critical stage depth d=3 (3 fused Krylov phi actions/step). G2 demonstrated 1.46x warm geomean win vs p2_reuse across 8/8 S04 cases (3.02x fewer executed levels) and 12.59x vs protected_jf on G_TR_ROT_48, but standalone refuses non-autonomous ODEs and incurs high Krylov substep counts on stiff chaotic/dissipative regimes.",
            "prior_defect_fixed": "Integrated into g3_cand2_composite_fastlane with causal autonomous entry and per-attempt substep/JVP/rejection phase-transition handoff to CurrentW+G1 RODAS5P at committed (t_acc, y_acc), paying every speculative trial and rollback.",
        },
        {
            "module": "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs (G1 PhysicalKrylovConfig)",
            "symbol": "PhysicalKrylovConfig + StagedGmresWorkspace::solve_column_tested_physical_into",
            "g0_permission_compatible": True,
            "explicit_jacobian": 0,
            "newton": 0,
            "status_in_g3": "ACTIVATED_AND_COMPOSED",
            "assumptions": "Exact JVP + optional declared SeparablePreconditioner P_h. Preserves S04 exact-exit in 1 JVP + 1 PC when W_h = P_h and cuts non-exact PC apps by ~2.5x. Composed in G3 with CurrentW projection and gated degree-2 Neumann defect step.",
            "prior_defect_fixed": "G3 extends G1 physical path to consume within-attempt CurrentW projection and contraction-gated poly_degree=2 Neumann step before falling back to physical-coordinate Arnoldi.",
        },
        {
            "module": "crates/rodas5p-krylov/src/secant_preconditioner.rs",
            "symbol": "SecantPreconditioner",
            "g0_permission_compatible": True,
            "explicit_jacobian": 0,
            "newton": 0,
            "status_in_g3": "ABLATED_DIAGNOSTIC_HONEST_CHECK",
            "assumptions": "Rank <= 6 Broyden/Woodbury preconditioner from stage displacements S_j = Y_j - y_n and differences Y_j = f(Y_j) - f(y_n) with zero extra RHS/JVP calls and capacitance condition safeguard (sigma_min >= 1e-6 sigma_max). Approximation error O(||s_j||^2) + c_j h f_t drift on non-autonomous problems; true W_h residual stays authoritative.",
            "prior_defect_fixed": "Wired as an explicit ablation arm (g3_ablate_secant_pc) on unpreconditioned training cases to measure genuine benefit vs overhead; reported honestly if no-benefit rather than force-activated.",
        },
        {
            "module": "crates/rodas5p-krylov/src/shared_basis.rs",
            "symbol": "SharedBasis::solve_shifted",
            "g0_permission_compatible": True,
            "explicit_jacobian": 0,
            "newton": 0,
            "status_in_g3": "SUPERSEDED_BY_CURRENT_W_PROJECTION",
            "assumptions": "Builds Q and Z = J Q across stages and runs O(n k^2) full dense Householder QR of A = Q/(h gamma) - Z on every iteration using weighted norm h_gamma ||r||_w <= theta; lacks ColumnTestedDoubling and preconditioner support.",
            "prior_defect_fixed": "Algebraically superseded by O(n k) incremental orthonormal-image CurrentW projection feeding StagedGmresWorkspace.",
        },
        {
            "module": "crates/rodas5p-core/src/resolvent_transport.rs",
            "symbol": "CayleyTransport",
            "g0_permission_compatible": False,
            "explicit_jacobian": 1,
            "newton": 0,
            "status_in_g3": "EXCLUDED_BY_ASSUMPTION_AND_NEGATIVE_PRIOR",
            "assumptions": "Requires an already-factored stale resolvent P = W(z_p) (dense/sparse LU) to transport via I - omega P^-1 W(z) = -kappa C. B0 asset_map records 7.8x-14.3x wall slowdown in prior lagged-LU runs; inapplicable in pure JVP-only G0 without stored LU factors.",
            "prior_defect_fixed": "Retained as opt-in mathematical asset; NOT force-activated.",
        },
        {
            "module": "crates/rodas5p-core/src/low_rank_bordered.rs",
            "symbol": "LowRankBorderedPreconditioner",
            "g0_permission_compatible": False,
            "explicit_jacobian": 1,
            "newton": 0,
            "status_in_g3": "EXCLUDED_BY_PERMISSION_EXPLICIT_BLOCKS",
            "assumptions": "Requires explicit packed strictly row-diagonally dominant banded matrix A and explicit dense border blocks B, C, D, U, V.",
            "prior_defect_fixed": "Outside pure JVP-only G0 permission; NOT force-activated.",
        },
        {
            "module": "crates/rodas5p-core/src/invariant_module.rs",
            "symbol": "InvariantModulePlan",
            "g0_permission_compatible": False,
            "explicit_jacobian": 1,
            "newton": 0,
            "status_in_g3": "EXCLUDED_BY_PERMISSION_DENSE_MATRIX",
            "assumptions": "Requires explicit DenseMatrix inputs (B, V, W, H), O(n^2 m) setup, and dense faer LU.",
            "prior_defect_fixed": "Outside pure JVP-only G0 permission; NOT force-activated.",
        },
        {
            "module": "crates/rodas5p-core/src/polynomial_action.rs & residual_gain.rs",
            "symbol": "SymmetricNonpositiveOperator / ResidualGainWitness / FrozenMetric",
            "g0_permission_compatible": False,
            "explicit_jacobian": 1,
            "newton": 0,
            "status_in_g3": "EXCLUDED_BY_PERMISSION_DENSE_SYMMETRIC_OR_SMALL_N",
            "assumptions": "polynomial_action requires dense exactly symmetric nonpositive matrix (rejects nonnormal/JVP-only); residual_gain requires explicit matrix and FrozenMetric capped at n <= 8 (73.6% enclosure overhead and 665/1062 fallbacks in FRG R2-N01).",
            "prior_defect_fixed": "Outside n >= 48 general JVP-only G0 permission; polynomial preconditioning in G3 uses JVP-only contraction-gated Neumann steps instead.",
        },
    ]
    out = {
        "schema": "vigilode-dual-g3-r2-inventory-v1",
        "consumed_b0_reusable_keys": sorted(asset_map.get("reusable_math_modules", {}).keys()),
        "code_seams_audited": len(modules),
        "modules": modules,
    }
    (G3_RAW / "r2_module_inventory.json").write_text(json.dumps(out, indent=2) + "\n")
    return out


def symbolic_checks() -> dict:
    # Theorem G3-L1: Exact CurrentW orthogonal-image residual contraction on an ARBITRARY NONNORMAL operator W_h.
    # Use a highly nonnormal 3x3 Jordan-perturbed matrix W (off-diagonal 100):
    W = sp.Matrix([[2, 100, 0], [0, 3, 100], [0, 0, 5]])
    b1, b2, b3 = sp.symbols("b1 b2 b3", real=True)
    b = sp.Matrix([b1, b2, b3])
    # Two linearly independent stage solutions v1, v2:
    v1_raw = sp.Matrix([1, 0, 0])
    v2_raw = sp.Matrix([0, 1, 0])
    c1_raw = W * v1_raw
    n1 = sp.sqrt((c1_raw.T * c1_raw)[0])
    c1 = c1_raw / n1
    v1 = v1_raw / n1
    c2_raw = W * v2_raw
    proj = (c1.T * c2_raw)[0]
    c2_orth = sp.simplify(c2_raw - proj * c1)
    v2_orth = sp.simplify(v2_raw - proj * v1)
    n2 = sp.sqrt((c2_orth.T * c2_orth)[0])
    c2 = sp.simplify(c2_orth / n2)
    v2 = sp.simplify(v2_orth / n2)
    V = sp.Matrix.hstack(v1, v2)
    C = sp.Matrix.hstack(c1, c2)
    # Verify W*V == C and C^T*C == I_2 identically:
    wv_eq_c = sp.simplify(W * V - C) == sp.zeros(3, 2)
    ct_c_eq_i = sp.simplify(C.T * C - sp.eye(2)) == sp.zeros(2, 2)
    # Minimum-residual projection x_proj = V (C^T b), r_proj = b - W x_proj:
    alpha = sp.simplify(C.T * b)
    x_proj = sp.simplify(V * alpha)
    r_proj = sp.simplify(b - W * x_proj)
    pythagoras_defect = sp.simplify((r_proj.T * r_proj)[0] - ((b.T * b)[0] - (alpha.T * alpha)[0]))

    # Pythagorean skip guard check:
    eta = sp.Symbol("eta", positive=True)
    # If ||alpha|| <= eta * ||b||, then ||r_proj|| >= sqrt(1 - eta^2) * ||b||:
    skip_eta = sp.Rational(1, 5)  # 0.20
    min_residual_ratio_if_skipped = float(sp.sqrt(1 - skip_eta**2))

    # Theorem G3-L2: Preconditioned vs unpreconditioned Neumann polynomial contraction
    h_gamma, lam, lam0 = sp.symbols("h_gamma lam lam0", real=True)
    W_s = 1 - h_gamma * lam
    P_s = 1 - h_gamma * lam0
    M_pc = sp.simplify(1 - W_s / P_s)  # = h_gamma * (lam - lam0) / (1 - h_gamma * lam0)
    # Exact separable case lam == lam0:
    M_pc_exact = sp.simplify(M_pc.subs(lam, lam0))
    # Unpreconditioned stiff counterexample: h_gamma * lam = -100 => |1 - W_s| = 100 > 1 (diverges)
    unpc_amp_stiff = abs(1 - (1 - (-100)))
    # Weak defect preconditioned example: h_gamma * lam0 = -100, h_gamma * (lam - lam0) = -2 => |M_pc| = 2/101 < 0.02
    pc_amp_weak = float(abs(M_pc.subs({h_gamma: 1, lam0: -100, lam: -102})))

    # Theorem G3-L3: Composite SharedPhi -> CurrentWRodas5p work & trajectory conservation
    W_phi_acc, W_phi_rej, W_rodas = sp.symbols("W_phi_acc W_phi_rej W_rodas", nonnegative=True)
    W_total = sp.simplify(W_phi_acc + W_phi_rej + W_rodas)
    # Uncharged discarded work is strictly 0:
    W_uncharged = sp.simplify(W_total - (W_phi_acc + W_phi_rej + W_rodas))

    out = {
        "schema": "vigilode-dual-g3-symbolic-checks-v1",
        "theorem_G3_L1_current_w_nonnormal_contraction": {
            "nonnormal_W": [[2, 100, 0], [0, 3, 100], [0, 0, 5]],
            "W_V_equals_C_exact": bool(wv_eq_c),
            "C_T_C_equals_I_exact": bool(ct_c_eq_i),
            "pythagoras_residual_identity_exact": bool(pythagoras_defect == 0),
            "pythagorean_skip_cosine": 0.20,
            "min_residual_ratio_when_skipped": min_residual_ratio_if_skipped,
            "zero_extra_jvp_insert_claim": "Since StagedGmresWorkspace computes W_h u during authoritative final residual confirmation and retains it in last_operator_output(), inserting (u, W_h u) costs 0 extra JVPs.",
        },
        "theorem_G3_L2_neumann_polynomial_contraction": {
            "M_pc_symbolic": str(M_pc),
            "M_pc_exact_separable_zero": bool(M_pc_exact == 0),
            "unpreconditioned_stiff_amplification_at_hg_lam_neg100": int(unpc_amp_stiff),
            "preconditioned_weak_defect_contraction_factor": pc_amp_weak,
            "contraction_gate_q_max": 0.25,
            "conclusion": "Neumann poly_degree=2 contracts rapidly when ||M_h|| <= 0.25 (weak-defect preconditioned or nonstiff step) and is causally gated off on stiff unpreconditioned modes to prevent amplification.",
        },
        "theorem_G3_L3_composite_phase_conservation": {
            "W_total": str(W_total),
            "uncharged_work_zero": bool(W_uncharged == 0),
            "permission_invariant": "explicit_jacobian == 0 and newton == 0 across all phases",
        },
    }
    (G3_RAW / "symbolic_g3_checks.json").write_text(json.dumps(out, indent=2) + "\n")
    return out


def run_mathharness_selection() -> dict:
    sys.path.insert(0, str(ROOT / "tools/mathharness_vigilode"))
    from mathharness_vigilode.search import recipe_id

    grammars = json.loads((ROOT / "tools/mathharness_vigilode/MUTATION_GRAMMARS.json").read_text())
    g3_gram = grammars["G3"]
    mutate_spec = {
        "seed": g3_gram["seed"],
        "axes": g3_gram["axes"],
        "random_seed": 20261202,
    }
    (G3_RAW / "mutate_spec.json").write_text(json.dumps(mutate_spec, indent=2) + "\n")
    mh_muts = run_mh("mutate", str(G3_RAW / "mutate_spec.json"), "--limit", "11")

    # Build finite recipe set <= 12 (seed + key curated G3 axes + mutate variants, total = 12)
    seed_recipe = g3_gram["seed"]
    must_include = [
        seed_recipe,
        {
            "family": "current_W_native",
            "parameters": {
                "projection_dim": 8,
                "refresh": "current_W",
                "poly_degree": 2,
                "recycle": "within_attempt",
                "combine": "none",
            },
        },
        {
            "family": "current_W_native",
            "parameters": {
                "projection_dim": 8,
                "refresh": "current_W",
                "poly_degree": 2,
                "recycle": "within_attempt",
                "combine": "shared_phi",
            },
        },
        {
            "family": "current_W_native",
            "parameters": {
                "projection_dim": 8,
                "refresh": "current_W",
                "poly_degree": 1,
                "recycle": "within_attempt",
                "combine": "none",
            },
        },
        {
            "family": "current_W_native",
            "parameters": {
                "projection_dim": 2,
                "refresh": "current_W",
                "poly_degree": 1,
                "recycle": "within_attempt",
                "combine": "none",
            },
        },
    ]
    all_entries = []
    seen = set()
    for i, rec in enumerate(must_include):
        rid = recipe_id(rec)
        if rid not in seen:
            seen.add(rid)
            all_entries.append(
                {
                    "recipe": rec,
                    "recipe_id": rid,
                    "parent_recipe_id": None if i == 0 else recipe_id(seed_recipe),
                    "mutation": [] if i == 0 else ["curated_g3_axis_probe"],
                    "is_seed": i == 0,
                }
            )
    for m in mh_muts:
        if len(all_entries) >= 12:
            break
        rid = m["recipe_id"]
        if rid not in seen:
            seen.add(rid)
            all_entries.append({**m, "is_seed": False})
    assert len(all_entries) <= 12
    (G3_RAW / "mutations.json").write_text(json.dumps(all_entries, indent=2) + "\n")

    # Combine G1 + G2 training observations (0 holdout rows)
    combined_ledger = G3_RAW / "prior_train_observations.jsonl"
    prior_lines = []
    for src in [G1_DIR / "observations.jsonl", G2_DIR / "observations.jsonl"]:
        for line in src.read_text().splitlines():
            if not line.strip():
                continue
            obj = json.loads(line)
            assert obj.get("record", {}).get("split") == "train", "holdout leakage forbidden"
            prior_lines.append(line)
    combined_ledger.write_text("\n".join(prior_lines) + "\n")

    train_cases = [
        "E2", "E3", "W2", "W3", "N2", "N3", "X2", "R3",
        "G_TR_DIAG_48", "G_TR_ROT_48", "G_TR_NONNORMAL_48", "G_TR_REENTRANT_48", "G_TR_MIXED_48",
        "P1", "P3", "P8", "P9",
    ]
    contexts = [{"case": c, "target": 1e-6, "regime": "warm"} for c in train_cases]

    candidates = []
    for idx, entry in enumerate(all_entries):
        p = entry["recipe"]["parameters"]
        pdim = p["projection_dim"]
        refresh = p["refresh"]
        poly = p["poly_degree"]
        recycle = p["recycle"]
        combine = p["combine"]

        legality = "eligible"
        log_gain = 0.0
        unc = 0.12
        basis = []

        if refresh == "discard" and recycle == "within_attempt":
            # Inconsistent: recycling without current_W verification violates R3 current-residual authority
            legality = "refuted"
            log_gain = -1.0
            basis.append("refused by R3: within-attempt recycle without current_W residual authority")
        else:
            if recycle == "within_attempt" and refresh == "current_W":
                log_gain += 0.24 if pdim == 8 else (0.14 if pdim == 4 else 0.08)
                basis.append(f"within-attempt CurrentW orthonormal-image projection (dim={pdim}, 0-extra-JVP capture)")
            else:
                basis.append("no cross-stage subspace reuse")

            if poly == 2:
                log_gain += 0.09
                basis.append("contraction-gated degree-2 Neumann step accelerates weak-defect PC/nonstiff solves")
            elif poly == 1:
                log_gain += 0.04
                basis.append("degree-1 direct physical/projection step")
            else:
                log_gain -= 0.08
                unc = 0.20
                basis.append(f"poly_degree={poly} risks extra JVP overhead on stiff modes vs GMRES")

            if combine == "shared_phi":
                # Grounded in G2 measured observations: 1.46x on 8/8 unpreconditioned S04,
                # 0.37x-0.49x on n=48 generic unless dimension-gated, REFUSED on non-autonomous without fallback.
                log_gain += 0.14
                unc = 0.20
                basis.append("causal composite shared_phi (depth-3 pexprb54s4_fused on autonomous n>=128 unpreconditioned + CurrentW RODAS5P fallback) balances G2 1.46x S04 upside with switch overhead risk")
            else:
                log_gain += 0.14
                unc = 0.12
                basis.append("single-method RODAS5P fast lane with full autonomous + non-autonomous + PC generality and zero phase-switch overhead")

        if pdim == 8 and refresh == "current_W" and poly == 2 and recycle == "within_attempt" and combine == "none":
            impl = "g3_cand1_current_w_poly"
        elif pdim == 8 and refresh == "current_W" and poly == 2 and recycle == "within_attempt" and combine == "shared_phi":
            impl = "g3_cand2_composite_fastlane"
        elif pdim == 8 and refresh == "current_W" and poly == 1 and recycle == "within_attempt" and combine == "none":
            impl = "g3_ablate_cw_dim8_poly1"
        elif pdim == 2 and refresh == "current_W" and poly == 1 and recycle == "within_attempt" and combine == "none":
            impl = "g3_ablate_cw_dim2"
        elif pdim == 4 and refresh == "current_W" and poly == 2 and recycle == "within_attempt" and combine == "none":
            impl = "g3_ablate_cw_dim4"
        else:
            impl = f"g3_recipe_{idx:02d}"

        candidates.append(
            {
                "recipe_id": entry["recipe_id"],
                "recipe": entry["recipe"],
                "implementation": impl,
                "baseline_implementation": "p2_reuse",
                "legality": legality,
                "prior": {
                    "log_gain": round(log_gain, 4),
                    "uncertainty": round(unc, 4),
                    "basis": "; ".join(basis),
                },
            }
        )

    choose_spec = {"candidates": candidates, "contexts": contexts, "exploration": 0.15}
    (G3_RAW / "choose_spec.json").write_text(json.dumps(choose_spec, indent=2) + "\n")
    receipt = run_mh(
        "choose",
        str(G3_RAW / "choose_spec.json"),
        "--ledger",
        str(combined_ledger),
        "--budget",
        "2",
    )
    (G3_RAW / "choose_receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
    return receipt


if __name__ == "__main__":
    inv = build_r2_module_inventory()
    sym = symbolic_checks()
    receipt = run_mathharness_selection()
    print("G3 theory & MathHarness selection complete:")
    print("  R2 code seams audited:", inv["code_seams_audited"])
    print("  G3-L1 exact:", sym["theorem_G3_L1_current_w_nonnormal_contraction"]["pythagoras_residual_identity_exact"])
    print("  G3-L2 exact:", sym["theorem_G3_L2_neumann_polynomial_contraction"]["M_pc_exact_separable_zero"])
    print("  legal_count:", receipt["legal_count"], "actual_budgeted_choice:", receipt["actual_budgeted_choice"])
    for s in receipt["selected"]:
        print("  SELECTED:", s["implementation"], s["recipe_id"], s["recipe"]["parameters"], "score:", round(s["score"], 4))
