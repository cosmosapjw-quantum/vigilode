#!/usr/bin/env python3
"""A2 R1-R10 symbolic cost/residual verification and MathHarness budgeted choice."""
from __future__ import annotations

import json
import math
import os
import subprocess
import sys
from pathlib import Path
import sympy as sp

ROOT = Path("/home/cosmosapjw/worktrees/vigilode-dual-a2-20261202")
A1_DIR = ROOT / "research/vigilode_dual/nodes/A1"
A2_RAW = ROOT / "research/vigilode_dual/nodes/A2/raw"
A2_RAW.mkdir(parents=True, exist_ok=True)
ENV = {**os.environ, "PYTHONPATH": str(ROOT / "tools/mathharness_vigilode"), "PYTHONDONTWRITEBYTECODE": "1"}


def run_mh(*args: str) -> dict | list:
    cmd = [sys.executable, "-m", "mathharness_vigilode", *args]
    res = subprocess.run(cmd, cwd=ROOT, env=ENV, capture_output=True, text=True, check=True)
    return json.loads(res.stdout)


def symbolic_checks() -> dict:
    # 1. Cost of symbolic reuse: K runs (or inspect+solve K=2)
    K, C_csc, C_cpr, C_sym, C_reset = sp.symbols("K C_csc C_cpr C_sym C_reset", positive=True)
    C_cold = K * (C_csc + C_cpr + C_sym)
    C_reuse = (C_csc + C_cpr + C_sym) + K * C_reset
    C_saved_sym = sp.simplify(C_cold - C_reuse)
    # Single-run inspect+solve corresponds to K=2:
    C_saved_inspect_solve = sp.simplify(C_saved_sym.subs(K, 2))
    # Break-even for K=2: C_saved > 0 iff 2*C_reset < C_csc + C_cpr + C_sym
    # 2. Reusable Stage-0 probe cost model:
    C_rhs, C_pc_prep, C_pc_app, C_jvp, C_check = sp.symbols(
        "C_rhs C_pc_prep C_pc_app C_jvp C_check", positive=True
    )
    C_probe_total = C_rhs + C_pc_prep + C_pc_app + C_jvp
    # When Attempt 1 Stage 0 matches (t0, y0, h0, epoch):
    # - Exact separable exit (||r0|| <= tol): saves 1 RHS + 1 PC prep + 1 PC app + 1 JVP => net overhead = C_check
    net_probe_exact_exit = sp.simplify(C_probe_total + C_check - C_probe_total)
    # - Non-exact PC warm start: saves 1 RHS + 1 PC prep + 1 PC app + 1 JVP (starting residual r0 reused) => net overhead = C_check
    # - Refused or routed to Sparse LU: probe work is still charged => net debit = C_probe_total
    net_probe_refused = C_probe_total

    # 3. Shift-dependent live residual & stale numeric authority counterexample (R3, R5, R6):
    # Exact 2x2 operator J = [[-100, 1], [0, -1]], z_prev = 10, z_curr = 20, b = [1, 1]^T
    J = sp.Matrix([[-100, 1], [0, -1]])
    I2 = sp.eye(2)
    z_prev, z_curr = sp.Rational(10), sp.Rational(20)
    b = sp.Matrix([1, 1])
    W_prev = z_prev * I2 - J
    W_curr = z_curr * I2 - J
    x_stale = W_prev.LUsolve(b)
    x_exact = W_curr.LUsolve(b)
    r_stale = sp.simplify(b - W_curr * x_stale)
    # Exact algebraic identity: b - W_curr * W_prev^{-1} b = (W_prev - W_curr) x_stale = (z_prev - z_curr) x_stale
    r_identity_diff = sp.simplify(r_stale - (z_prev - z_curr) * x_stale)
    rel_stale_res = float(sp.sqrt((r_stale.T * r_stale)[0]) / sp.sqrt((b.T * b)[0]))
    rel_state_err = float(sp.sqrt(((x_stale - x_exact).T * (x_stale - x_exact))[0]) / sp.sqrt((x_exact.T * x_exact)[0]))

    # 4. Stage mass identity (z - c) M(x) = M(b) for conservative diffusion L (1^T A L = 0):
    z_s, c_s, a1, a2, x1, x2, b1, b2, ell = sp.symbols("z c a1 a2 x1 x2 b1 b2 ell", positive=True)
    # Conservative 2-cell periodic/sphere Laplacian L with cell areas (a1, a2):
    # A L = [[-ell, ell], [ell, -ell]] => L = [[-ell/a1, ell/a1], [ell/a2, -ell/a2]]
    L_cons = sp.Matrix([[-ell / a1, ell / a1], [ell / a2, -ell / a2]])
    A_vec = sp.Matrix([a1, a2])
    W_sep = (z_s - c_s) * I2 - L_cons
    # (A^T W_sep x) = (z - c) (A^T x) - A^T L_cons x:
    mass_lhs = sp.simplify((A_vec.T * W_sep * sp.Matrix([x1, x2]))[0])
    mass_rhs = sp.simplify((z_s - c_s) * (a1 * x1 + a2 * x2))
    mass_identity_zero = sp.simplify(mass_lhs - mass_rhs) == 0

    # 5. Load A1 measured symbolic overhead motivating A2 (R1):
    a1_feat = json.loads((A1_DIR / "feature_contract.json").read_text())
    ov = a1_feat["extraction_overhead_summary_us"]
    n_cases_a1 = len(a1_feat.get("per_case_features", {}))

    return {
        "schema": "vigilode-dual-a2-symbolic-checks-v1",
        "symbolic_reuse_cost_eq": {
            "C_cold": str(C_cold),
            "C_reuse": str(C_reuse),
            "C_saved_sym": str(C_saved_sym),
            "C_saved_single_run_inspect_and_solve_K2": str(C_saved_inspect_solve),
            "a1_measured_motivation_us": {
                "n_cases": n_cases_a1,
                "symbolic_min_us": ov["a1_cand1_symbolic"]["min"],
                "symbolic_median_us": ov["a1_cand1_symbolic"]["median"],
                "symbolic_max_us": ov["a1_cand1_symbolic"]["max"],
                "separator_min_us": ov["a1_cand2_separator"]["min"],
                "separator_median_us": ov["a1_cand2_separator"]["median"],
                "separator_max_us": ov["a1_cand2_separator"]["max"],
                "symbolic_vs_separator_ratio_median": ov["symbolic_vs_separator_overhead_ratio_median"],
            },
        },
        "reusable_stage0_probe_cost_eq": {
            "C_probe_total": str(C_probe_total),
            "net_overhead_when_attempt1_stage0_matches": str(net_probe_exact_exit),
            "net_debit_when_refused_or_routed_elsewhere": str(net_probe_refused),
            "max_live_stage_actions": 1,
            "invalidation_keys": [
                "t_bits",
                "h_bits",
                "model_epoch",
                "y_bits_exact",
                "stage_preconditioner_present",
                "receiver_linear_tolerance",
            ],
        },
        "stale_shift_numeric_authority_counterexample": {
            "J": [[-100, 1], [0, -1]],
            "z_prev": 10,
            "z_curr": 20,
            "exact_residual_identity_verified": bool(r_identity_diff == sp.Matrix([0, 0])),
            "stale_relative_residual_l2": rel_stale_res,
            "stale_relative_solution_error_l2": rel_state_err,
            "conclusion": (
                f"Reusing a numeric factor across z_curr != z_prev produces O(|z_curr - z_prev| ||x||) "
                f"residual defect (here {rel_stale_res:.4f} rel residual); numeric reuse is legal ONLY "
                f"when current-shift residual ||b - (z_curr I - J) x|| meets linear tolerance."
            ),
        },
        "separable_stage_mass_identity": {
            "identity": "(z - c) * M(x) = M(b)",
            "mass_lhs": str(mass_lhs),
            "mass_rhs": str(mass_rhs),
            "exact_symbolic_verified": bool(mass_identity_zero),
        },
    }


def run_mathharness_selection() -> None:
    grammars = json.loads((ROOT / "tools/mathharness_vigilode/MUTATION_GRAMMARS.json").read_text())
    a2_gram = grammars["A2"]
    mutate_spec = {
        "seed": a2_gram["seed"],
        "axes": a2_gram["axes"],
        "random_seed": 20261202,
    }
    (A2_RAW / "mutate_spec.json").write_text(json.dumps(mutate_spec, indent=2) + "\n")
    muts = run_mh("mutate", str(A2_RAW / "mutate_spec.json"), "--limit", "10")

    # Include seed + 10 mutations = 11 recipes (<= 12 limit)
    seed_recipe = a2_gram["seed"]
    # Compute recipe_id via mathharness_vigilode.search.recipe_id
    sys.path.insert(0, str(ROOT / "tools/mathharness_vigilode"))
    from mathharness_vigilode.search import recipe_id

    all_entries = [
        {
            "recipe": seed_recipe,
            "recipe_id": recipe_id(seed_recipe),
            "parent_recipe_id": None,
            "mutation": [],
            "is_seed": True,
        }
    ] + [{**m, "is_seed": False} for m in muts]
    (A2_RAW / "mutations.json").write_text(json.dumps(all_entries, indent=2) + "\n")

    # Grounded priors from A1 measured phase costs (18 non-holdout Track A training cases)
    # Build explicit training contexts matching A1 cases (split=train)
    train_cases = [
        ("E2", "dirichlet"), ("E3", "dirichlet"), ("W2", "dirichlet"), ("W3", "dirichlet"),
        ("N2", "dirichlet"), ("N3", "dirichlet"), ("X2", "dirichlet"), ("R3", "dirichlet"),
        ("S03_A2", "dirichlet"), ("S03_A4", "dirichlet"), ("S03_C1", "dirichlet"), ("S03_D1", "dirichlet"),
        ("PER_E2", "periodic"), ("PER_W2", "periodic"),
        ("SPH_16x32_E", "sphere"), ("SPH_16x32_V", "sphere"),
        ("SPH_32x64_E", "sphere"), ("SPH_32x64_V", "sphere"),
    ]
    contexts = [{"case": c, "geometry": g, "target": 1e-5, "regime": "warm"} for c, g in train_cases]

    candidates = []
    for idx, entry in enumerate(all_entries):
        p = entry["recipe"]["parameters"]
        # Hypothesis priors explicitly separated from measurements:
        # - symbolic_reuse=true saves 383-2021 us duplicate CSC/CPR/symbolic LU measured in A1
        # - separable_exit="checked" unlocks O(n log n) Verified Fourier/ring exact exit on periodic/sphere & S04 exact
        # - probe="one_reusable_stage" fixes A1's R3 1.95x regret by inspecting live Stage-0 residual while reusing Stage-0 work
        # - numeric_refresh="verified_current" adds per-stage JVP residual checks while adaptive h changes every step (lower prior gain, tested as diagnostic arm)
        log_gain = 0.0
        unc = 0.12
        basis_parts = []
        if p["symbolic_reuse"]:
            log_gain += 0.28
            basis_parts.append("eliminates A1 duplicate symbolic/CSC/CPR prep (383-2021 us)")
        else:
            log_gain -= 0.05
            basis_parts.append("repeats cold symbolic prep")
        if p["separable_exit"] == "checked":
            log_gain += 0.35
            basis_parts.append("enables live-JVP-verified separable fast exit (SeparableMode::Verified / S04)")
        else:
            basis_parts.append("disables separable fast exit")
        if p["probe"] == "one_reusable_stage":
            log_gain += 0.24
            unc = 0.16
            basis_parts.append("bounded Attempt-1 Stage-0 reusable probe fixes R3 masking with zero wasted exact stage")
        else:
            log_gain += 0.20
            basis_parts.append("zero probe overhead when structural routing suffices")
        if p["numeric_refresh"] == "verified_current":
            log_gain -= 0.12
            unc = 0.20
            basis_parts.append("same-shift live-residual numeric reuse has narrow adaptive-h hit window + JVP check cost")
        else:
            basis_parts.append("refactors every shift cleanly with zero stale numeric authority")

        impl_name = (
            "a2_cand1_symreuse_sep"
            if (p["symbolic_reuse"] and p["numeric_refresh"] == "every_shift" and p["separable_exit"] == "checked" and p["probe"] == "none")
            else "a2_cand2_symreuse_sep_stage0probe"
            if (p["symbolic_reuse"] and p["numeric_refresh"] == "every_shift" and p["separable_exit"] == "checked" and p["probe"] == "one_reusable_stage")
            else "a2_diag_verified_current_sparse"
            if (p["symbolic_reuse"] and p["numeric_refresh"] == "verified_current" and p["separable_exit"] == "checked" and p["probe"] == "none")
            else f"a2_recipe_{idx:02d}"
        )
        candidates.append(
            {
                "recipe_id": entry["recipe_id"],
                "recipe": entry["recipe"],
                "implementation": impl_name,
                "baseline_implementation": "a1_cand2_separator",
                "legality": "eligible",
                "prior": {
                    "log_gain": round(log_gain, 4),
                    "uncertainty": round(unc, 4),
                    "basis": "; ".join(basis_parts),
                },
            }
        )

    choose_spec = {"candidates": candidates, "contexts": contexts, "exploration": 0.15}
    (A2_RAW / "choose_spec.json").write_text(json.dumps(choose_spec, indent=2) + "\n")
    receipt = run_mh(
        "choose",
        str(A2_RAW / "choose_spec.json"),
        "--ledger",
        str(A1_DIR / "observations.jsonl"),
        "--budget",
        "2",
    )
    (A2_RAW / "choose_receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print("A2 symbolic checks & MathHarness choose complete:")
    print("  legal_count:", receipt["legal_count"], "actual_budgeted_choice:", receipt["actual_budgeted_choice"])
    for s in receipt["selected"]:
        print("  SELECTED:", s["implementation"], s["recipe_id"], s["recipe"]["parameters"], "score:", round(s["score"], 4))


if __name__ == "__main__":
    sym = symbolic_checks()
    (A2_RAW / "symbolic_a2_checks.json").write_text(json.dumps(sym, indent=2) + "\n")
    run_mathharness_selection()
