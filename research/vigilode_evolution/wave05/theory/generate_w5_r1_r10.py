#!/usr/bin/env python3
"""Generate R1-R10 theory artifacts and R10 freeze for VIGILODE-EVO-v1.0 wave05."""
from __future__ import annotations

import datetime as dt
import hashlib
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[4]
WAVE05 = ROOT / "research" / "vigilode_evolution" / "wave05"
THEORY = WAVE05 / "theory"
LINEAGE_HEAD = "8a4579e1b01a347eabe2264e6cba192df3cf76d2"


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write_json(path: Path, data: Any) -> None:
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False, allow_nan=False) + "\n", encoding="utf-8")


def main() -> None:
    THEORY.mkdir(parents=True, exist_ok=True)
    props_doc = json.loads((WAVE05 / "PROPOSALS.json").read_text(encoding="utf-8"))
    proposals = props_doc["proposals"]
    assert len(proposals) == 12, f"Expected 12 W5 proposals, found {len(proposals)}"

    # Execute R5-R7 discriminating checks live
    r7_raw = subprocess.check_output(
        [sys.executable, "-B", str(THEORY / "run_w5_r5_r7_checks.py")],
        cwd=ROOT,
        text=True,
    )
    r7_data = json.loads(r7_raw)
    assert r7_data["overall_status"] == "ALL_R5_R7_CHECKS_PASSED"

    # R1_CONTRACT
    r1 = {
        "schema": "vigilode-evo-wave05-r1-v1",
        "wave": "W5",
        "grammars": ["GOAL_CONSTRAINT", "DENSE_DEFECT", "CAUSAL_CHART"],
        "lineage_parent_commit": LINEAGE_HEAD,
        "branch": "research/vigilode-coevolution-20261204-wave05",
        "implementation_budget": 3,
        "train_cases": ["NC2", "NL2", "PR2", "IMEX-5", "IMEX-6"],
        "diagnostic_cases": ["H07", "H08"],
        "holdout_isolation": {
            "fresh_holdout_executed": False,
            "h08_split": "diagnostic",
            "h08_not_fresh_holdout": True,
            "h08_eligible_learning": False,
        },
        "timing_authority": "diagnostic_only",
        "hard_gates": {
            "vg1_hot_loop_allocations": 0,
            "vg2_order_and_stiff_consistency": "nonstiff endpoint >= 3.85 (ARK4) / >= 4.6 (RODAS5P), stiff PR reduction / stiff dense order lift 3->4",
            "vg3_invariants_and_bounds": "outward directed::Interval bounds, transactional rollback, exact endpoint preservation, strict derivative permission enforcement",
            "e4_offline_freeze": "Cargo.toml and Cargo.lock unmodified; 82/82 source_pins intact",
        },
        "non_claims": [
            "original_G0_achieved: false",
            "production_default_changed: false",
            "fresh_holdout_executed: false",
            "unavailable_wins_counted: 0",
        ],
    }
    write_json(THEORY / "R1_CONTRACT.json", r1)
    (THEORY / "R1_CONTRACT.md").write_text(
        "# W5 R1 Research Contract (`GOAL_CONSTRAINT`, `DENSE_DEFECT`, `CAUSAL_CHART`)\n\n"
        f"- **Parent commit**: `{LINEAGE_HEAD}` (`research/vigilode-coevolution-20261204-wave04`)\n"
        "- **Branch**: `research/vigilode-coevolution-20261204-wave05`\n"
        "- **Implementation budget**: `3` selected native candidates (1 per `W5` grammar) out of `12` active `PROPOSED_UNBUILT` proposals (`0` inactive aliases).\n"
        "- **Splits**: `train` (`NC2`, `NL2`, `PR2`, `IMEX-5`, `IMEX-6`) for matched `performance.jsonl` recording; `diagnostic` (`H07`, `H08` with `not_fresh_holdout=true`, `eligible_learning=false`).\n"
        "- **Timing authority**: `diagnostic_only`; hard promotion gates rely on deterministic `WorkCounters`, `VG-1` `(0, 0)` hot-loop allocations, `VG-2` order/stiff checks, and `VG-3` outward `directed::Interval` bounds.\n",
        encoding="utf-8",
    )

    # R2_LITERATURE_AND_INVENTORY
    r2 = {
        "schema": "vigilode-evo-wave05-r2-v1",
        "wave": "W5",
        "module_ports_inventory": {
            "CAUSAL_CHART": [
                {
                    "path": "crates/vigilode/src/cofactor_chart.rs",
                    "role": "CONSUMED_IN_CC02_OPTIONAL_EXPONENTIAL_COFACTOR",
                    "symbols": ["ExponentialCofactor", "cofactor_chart"],
                    "ablation": "CC-02 identity P=I vs declared scalar ExponentialCofactor P(t)=exp(alpha t) I vs CC-seed chart=identity",
                },
                {
                    "path": "crates/vigilode/src/oscillatory_chart.rs",
                    "role": "REFUTED_WITNESS_FOR_PROPOSAL_05",
                    "symbols": ["ExponentialChirpChart"],
                    "reason": "Forbids black-box frequency inference; requires declared 2nd-order (x,v) chirp pairs absent from dissipative W5 PDE/PR train corpus and inflates tolerance by sqrt(2)*max(1,gamma+omega).",
                },
                {
                    "path": "crates/rodas5p-integrators/src/retro_temporal.rs",
                    "role": "CARRIED_PRIOR_WAVE04_ANALYSIS",
                    "symbols": ["JetTable"],
                    "reason": "Evaluated in wave04 CC-11 (10 solves + 11 RHS/step); wave05 selects affine causal chart CC-02 (6 solves + 6 RHS + 2 matvecs/step).",
                },
                {
                    "path": "crates/rodas5p-integrators/src/retro_nonlinear.rs",
                    "role": "REFUTED_WITNESS_FOR_PROPOSAL_12",
                    "symbols": ["MAX_N=32"],
                    "reason": "Hard-capped at MAX_N=32 (< 256..1024 PDE dimensions) and order <= 2.",
                },
                {
                    "path": "crates/rodas5p-integrators/src/packet_trajectory.rs",
                    "role": "ANALYZED_NOT_CONSUMED",
                    "reason": "Trajectory packet storage is disallowed under requested-only non-retaining W5 dense/chart policy.",
                },
            ],
            "DENSE_DEFECT": [
                {
                    "path": "crates/rodas5p-integrators/src/rodas5p_fast_dense.rs",
                    "role": "EXACT_RODAS5P_QUARTIC_AUTHORITY",
                    "symbols": ["rodas5p_coefficients", "dense_h", "WFilteredEnforce"],
                    "ablation": "DD-04 (quintic double-resolvent lift) vs DD-seed (quartic W-filtered midpoint) vs DD-08 (wave03 2-node) vs DD-off",
                },
                {
                    "path": "crates/rodas5p-integrators/src/evo_wave03.rs",
                    "role": "CONSUMED_AS_BASE_CONTRACT_AND_LIVE_CONTROL",
                    "symbols": ["DenseDefectRunner", "DenseDefectConfig", "quartic_value_and_derivative_at"],
                    "ablation": "Retains wave03 DD-08 (#07) as live control arm without spending W5 implementation budget.",
                },
                {
                    "path": "crates/rodas5p-integrators/src/generic_verified.rs",
                    "role": "EXACT_DIRECTED_INTERVAL_ENCLOSURE_PATTERN",
                    "symbols": ["rodas5p_core::directed::Interval"],
                    "reason": "Outward interval enclosure carried directly into DD-04 quintic lift majorant.",
                },
                {
                    "path": "crates/rodas5p-integrators/src/dopri5_dense.rs",
                    "role": "ANALYZED_NOT_CONSUMED",
                    "reason": "Explicit DOPRI5 quartic dense polynomial is unstable in stiff PR/PDE regime.",
                },
                {
                    "path": "crates/rodas5p-integrators/src/imex_rosenbrock.rs",
                    "role": "CONSUMED_VIA_ARK4_3_6L2SA_IN_CC02",
                    "symbols": ["ARK4_3_6L2SA_TABLEAU", "ImexStiffLinear"],
                },
            ],
            "GOAL_CONSTRAINT": [
                {
                    "path": "crates/rodas5p-core/src/frg_imex_algebra.rs",
                    "role": "CONSUMED_LIVE_IN_GC06",
                    "symbols": ["allocate_transpose_stage_tolerances", "TransposeStageSensitivity"],
                    "ablation": "GC-06 (discrete-stage adjoint budget on) vs GC-seed (uniform stage-blind off) over identical matrix-free JVP-only RODAS5P",
                },
                {
                    "path": "crates/vigilode/src/spatial/adjoint.rs",
                    "role": "CONSUMED_IN_WAVE05_SPATIAL_ADJOINT_WITNESS",
                    "symbols": ["SpatialAdjointRoute", "DiffusionGrid"],
                    "reason": "Verifies exact discrete transpose pairing <c, L_step u> == <L_step^T c, u> on 1D/2D DiffusionGrid with full primal+transpose work accounting.",
                },
                {
                    "path": "crates/rodas5p-core/src/invariant_module.rs",
                    "role": "CONSUMED_IN_WAVE05_INVARIANT_WITNESS_FOR_03",
                    "symbols": ["InvariantModulePlan"],
                    "reason": "Demonstrates conservation certification on conservative linear systems vs fail-closed refusal on forced non-conservative PR2/IMEX-6.",
                },
                {
                    "path": "crates/rodas5p-integrators/src/frg_discrete_goal.rs",
                    "role": "CONSUMED_IN_WAVE05_OBSERVABLE_NULLSPACE_WITNESS_FOR_09",
                    "symbols": ["Goal", "Row"],
                    "reason": "Verifies discrete adjoint detection of hidden-mode coupling vs ker(c^T) blindness when dual_budget=off.",
                },
                {
                    "path": "crates/rodas5p-core/src/laguerre_adjoint.rs",
                    "role": "CONSUMED_IN_WAVE05_LAGUERRE_PROJECTION_CHECK",
                    "symbols": ["LaguerreAdjoint"],
                    "reason": "Verified as bounded temporal adjoint compression helper without violating zero-allocation hot loops.",
                },
                {
                    "path": "crates/vigilode/src/dae_evolution.rs",
                    "role": "FEATURE_GATED_BOUNDARY_DOCUMENTED",
                    "symbols": ["cfg(feature = \"polynomial-events\")"],
                    "reason": "Source-owned index-1 DAE contract requires polynomial-events feature and distinct singular-mass/consistent-IC contract.",
                },
            ],
        },
    }
    write_json(THEORY / "R2_LITERATURE_AND_INVENTORY.json", r2)
    (THEORY / "R2_LITERATURE_AND_INVENTORY.md").write_text(
        "# W5 R2 Literature & Module-Port Asset Inventory\n\n"
        "Every module port listed in `EVOLUTION_SSOT.json` for `CAUSAL_CHART`, `DENSE_DEFECT`, and `GOAL_CONSTRAINT` "
        "is accounted for in `R2_LITERATURE_AND_INVENTORY.json`:\n"
        "- **Active hot-loop consumers**: `ARK4_3_6L2SA_TABLEAU` + `ExponentialCofactor` (`CC-02`), "
        "`rodas5p_coefficients` + `DenseDefectRunner` + `directed::Interval` (`DD-04`), "
        "`allocate_transpose_stage_tolerances` + `solve_staged_gmres` (`GC-06`).\n"
        "- **Contract & witness consumers**: `spatial/adjoint.rs`, `invariant_module.rs`, `frg_discrete_goal.rs`, `laguerre_adjoint.rs`.\n"
        "- **Documented non-consumed / refused boundaries**: `oscillatory_chart.rs` (`#05`), `retro_nonlinear.rs` (`#12`), "
        "`packet_trajectory.rs` (requested-only storage), `dopri5_dense.rs` (explicit stiff instability), `dae_evolution.rs` (feature-gated singular-mass contract).\n",
        encoding="utf-8",
    )

    # R3_ASSUMPTION_SEPARATION.md
    (THEORY / "R3_ASSUMPTION_SEPARATION.md").write_text(
        "# W5 R3 Assumption Separation\n\n"
        "1. **Exact vs rounded coefficient authority**: `RODAS5P` exact snapshot (`fixtures/rodas5p_coefficients_snapshot.json`) "
        "and `ARK4(3)6L[2]SA` exact rational/bit-pinned constants remain strictly distinct from derived `S_4(theta)`, `Q_stiff(theta)`, and `omega_i`/`eta_i`, which are certified via `rodas5p_core::directed::Interval`.\n"
        "2. **Endpoint vs embedded vs dense separation**:\n"
        "   - `CC-02`: endpoint `b`, embedded `b - b_hat` (drift cancels identically), cubic dense `d1..d3` + affine lift `y_n + theta dv` are separate maps.\n"
        "   - `DD-04`: endpoint `b_code`, embedded `U_7`, base quartic `dense_h`, and lazy quintic correction `(Q_stiff, B_5)` are strictly distinct; endpoints `p_5(0)=y_0, p_5(1)=y_1` are invariant bit-for-bit.\n"
        "   - `GC-06`: raw-`U` endpoint `b_code`, embedded `U_7`, and continuous quartic `dense_h` are unchanged; only per-stage GMRES residual budgets `tau_i` are allocated by discrete-stage adjoint weights `omega_i` with certified outward residual transport `B_dual`.\n"
        "3. **Noncommuting & nonautonomous generality**: No `[J_N, L] = 0` or autonomous assumption is made; all proofs and tests include noncommuting `L, J_N` and explicit `t`-dependent forcing (`NL2`, `PR2`, `IMEX-5`, `IMEX-6`).\n"
        "4. **Constraint & observable separation**: `#03` (`declared-invariant`) and `#09` (`declared-linear-observable`, `dual_budget=off`) do not share the unconstrained full-state `GC-seed` contract and are kept cleanly separated from `performance.jsonl`.\n",
        encoding="utf-8",
    )

    # R4_PROPOSAL_EQUATIONS
    r4_entries = []
    summaries = {
        1: ("DENSE_DEFECT", "Degree-3 Hermite continuous extension over RODAS5P step: drops nonstiff dense order from 4 to 3 and inflates d(1/2) to O(h^3)."),
        2: ("CAUSAL_CHART", "Step-local causal affine chart y(t_n+tau)=P(tau)z(tau)+y_n+tau v_n, (I-h gamma L)dv=h(L y_n+N_0)+gamma h^2 sigma_1, cancellation-free H_gz[i]=4(z_i-prev_sum) (2 apply_l/step)."),
        3: ("GOAL_CONSTRAINT", "Full-state ODE + declared-invariant projection/certification via InvariantModulePlan; requires invariant conservation law and fails closed on forced PR2/IMEX-6."),
        4: ("DENSE_DEFECT", "Requested-only lazy double-resolvent quintic lift p_5(theta)=p_4(theta)+2*gamma*Q_stiff(theta)*(E_{1/2}-E_{1/2}^{(2)})-B_5(theta)*E_{1/2}^{(2)}, lifting stiff dense local order O(h^4)->O(h^5)."),
        5: ("CAUSAL_CHART", "Oscillatory chirp chart y=exp(alpha t + i omega t) z via ExponentialChirpChart: requires declared 2nd-order (x,v) oscillator pairs and inflates tol by sqrt(2)*max(1,gamma+omega)."),
        6: ("GOAL_CONSTRAINT", "Matrix-free JVP-only raw-U RODAS5P with 8x8 discrete-stage adjoint weights omega_i and Lagrange-optimal per-stage inner GMRES thresholds tau_i via allocate_transpose_stage_tolerances + certified outward B_dual=sum omega_i ||r_i||_2."),
        7: ("DENSE_DEFECT", "Two-node W-filtered quartic dense defect probes at {1/3, 2/3}; identical recipe_id to already-built wave03::DD-08."),
        8: ("CAUSAL_CHART", "Identity chart (P=I, c=0) with degree-5 interpolation over order-4 ARK4(3)6L[2]SA endpoint: no coordinate transport and endpoint order-4 ceiling."),
        9: ("GOAL_CONSTRAINT", "Declared linear observable c^T y with dual_budget=off: ker(c^T) is (n-1)-dimensional so hidden coupled modes corrupt c^T y(t_f) without discrete adjoint transport."),
        10: ("DENSE_DEFECT", "Dual-weighted filter on single midpoint probe at degree 4: identical to refuted wave03 #05 ((n-1)-D nullspace or O(n) transpose solves)."),
        11: ("CAUSAL_CHART", "Identity chart (P=I, c=0) with degree-4 interpolation: no coordinate transport over CC-seed."),
        12: ("GOAL_CONSTRAINT", "Full-state nonlinear-slab dual budget: retro_nonlinear hard-capped at MAX_N=32 and O(n) backward slab dual solves."),
    }
    for idx, p in enumerate(proposals, 1):
        r4_entries.append(
            {
                "proposal_index": idx,
                "recipe_id": p["recipe_id"],
                "parent_recipe_id": p["parent_recipe_id"],
                "grammar": p["grammar"],
                "parameters": p["recipe"]["parameters"],
                "equation_derivation": summaries[idx][1],
            }
        )
    write_json(THEORY / "R4_PROPOSAL_EQUATIONS.json", {"schema": "vigilode-evo-wave05-r4-v1", "wave": "W5", "proposals": r4_entries})
    r4_md = ["# W5 R4 Proposal Equations (All 12 Active Proposals)\n"]
    for row in r4_entries:
        r4_md.append(
            f"### #{row['proposal_index']:02d} `{row['grammar']}` (`{row['recipe_id'][:16]}...`)\n"
            f"- **Parameters**: `{json.dumps(row['parameters'])}`\n"
            f"- **Equation**: {row['equation_derivation']}\n"
        )
    (THEORY / "R4_PROPOSAL_EQUATIONS.md").write_text("\n".join(r4_md) + "\n", encoding="utf-8")

    # R5_ORDER_STABILITY_PROOFS.md
    cc = r7_data["checks"]["CC-02"]
    dd = r7_data["checks"]["DD-04"]
    gc = r7_data["checks"]["GC-06"]
    (THEORY / "R5_ORDER_STABILITY_PROOFS.md").write_text(
        "# W5 R5 Order, Stability, and Cancellation Proofs\n\n"
        "## 1. `CC-02` (`CAUSAL_CHART`: `chart=affine, window=1, degree=3`)\n"
        "- **Algebraic cancellation-free identity**: From `(I - h gamma L) dv = h(L_0 + N_0) + gamma h^2 sigma_1`, "
        "we have `h(L_0 + N_0) - dv = -gamma(h L dv + h^2 sigma_1)`. For `i = 1..5`, `(I - h gamma L) z_i = gamma h_ri + prev_sum` "
        "gives `h L z_i + h_ri = (z_i - prev_sum) / gamma = 4 (z_i - prev_sum)` identically, eliminating both stage `apply_l` matvecs (`2` vs `6` per step) "
        "and `O(|h L| eps)` subtractive cancellation (`|R(-1e12)| = "
        f"{cc['l_stability_r_minus_1e12_safe']:.3e}` vs naive `{cc['l_stability_r_minus_1e12_naive_cancellation_witness']:.3e}`).\n"
        f"- **Nonstiff nonlinear noncommuting order (`NL2`)**: endpoint `{cc['nl2_endpoint_orders'][1]:.3f}`, interior dense `{cc['nl2_dense_orders'][1]:.3f}`.\n"
        f"- **Stiff Prothero–Robinson (`PR2`, `M=128`)**: endpoint gain `{cc['pr2_endpoint_gain_ratio']:.2f}x`, dense gain `{cc['pr2_dense_gain_ratio']:.2f}x`.\n\n"
        "## 2. `DD-04` (`DENSE_DEFECT`: `probe_nodes=[1/2], filter=W, storage=requested, degree=5`)\n"
        "- **Universal stiff-order-4 residual polynomial**: Solving `(I + A) u_inf = c^4 / 24` gives `d_inf = H u_inf` and "
        f"`S_4(1/2) = {dd['S4_half']:.15e}`. With `Q_stiff(theta) = -S_4(theta)/S_4(1/2)` and `B_5(theta) = 32 theta^2(1-theta)^2(theta - 1/2)`:\n"
        "  - **Stiff limit (`z -> -inf`)**: `E_{1/2}^{(2)} = O(1/|z|) -> 0` (L-stable, observed ratio "
        f"`{dd['e_half_2_over_e_half_stiff_ratio']:.3e}`), while `2 gamma Q_stiff(theta)(E_{1/2} - E_{1/2}^{(2)})` cancels `100%` of `S_4(theta) h^4 g^{(4)}`, "
        f"lifting stiff local dense order from `{dd['stiff_p4_local_order']:.3f}` (`O(h^4)`) to `{dd['stiff_p5_local_order']:.3f}` (`O(h^5)`), a `{dd['stiff_gain_ratio_h005']:.2f}x` error reduction at `h=0.05`.\n"
        f"  - **Nonstiff limit (`h J_0 -> 0`)**: `E_{1/2} - E_{1/2}^{(2)} = O(h^6)` and analytical midpoint defect order jumps from `{dd['midpoint_defect_p4_order']:.3f}` to `{dd['midpoint_defect_p5_order']:.3f}` (`O(h^6)`), "
        "while the single-midpoint bubble `b(theta) = theta^2(1-theta)^2` satisfies `b'(1/2) = 0`, establishing the exact Midpoint-Bubble Order-5 Obstruction (nonstiff global order remains `4`, never overclaimed as `5`).\n\n"
        "## 3. `GC-06` (`GOAL_CONSTRAINT`: `goal=full-state, dual_budget=discrete-stage, constraint=none`)\n"
        "- **Exact 8x8 discrete-stage adjoint**: Applying `allocate_transpose_stage_tolerances` over `beta_{ij} = |A_{ij}| + |gamma C_{ij}|` yields "
        f"`max(omega)/min(omega) = {gc['omega_ratio_max_over_min']:.1f}x`, concentrating Krylov precision on early coupled stages while relaxing terminal stages within the certified outward transport majorant `B_dual = sum omega_i ||r_i||_2`.\n"
        f"- **Discriminating check (`N=48` stiff diffusion-reaction)**: GMRES matvecs drop from `{gc['gc_seed_gmres_matvecs']}` to `{gc['gc_06_gmres_matvecs']}` (`{100.0 * gc['gc_06_matvec_reduction_frac']:.1f}%` reduction) at rel error `{gc['gc_06_rel_err']:.3e}` (`<< rtol=1e-5`, `B_dual={gc['gc_06_b_dual_majorant']:.3e}`).\n",
        encoding="utf-8",
    )

    # R6_COUNTEREXAMPLES_AND_WITNESSES
    r6 = {
        "schema": "vigilode-evo-wave05-r6-v1",
        "wave": "W5",
        "witnesses": [
            {
                "id": "W-W5-R6-01",
                "target": "CC-02 naive L*z_i + r_i cancellation",
                "observed": f"|R(-1e12)| = {cc['l_stability_r_minus_1e12_naive_cancellation_witness']:.3e} (naive) vs {cc['l_stability_r_minus_1e12_safe']:.3e} (scaled increment 4*(z_i-prev_sum))",
                "implication": "Scaled-increment H_gz[i] = 4*(z_i - prev_sum) is mandatory for L-stability and subnormal safety.",
            },
            {
                "id": "W-W5-R6-02",
                "target": "Proposal #01 (DENSE_DEFECT degree=3)",
                "observed": f"Local dense order drops to {dd['proposal_01_deg3_local_order_drop']:.3f} (global order 3) vs {dd['nonstiff_p5_local_order']:.3f} (global order 4).",
                "implication": "Refuted prior to implementation.",
            },
            {
                "id": "W-W5-R6-03",
                "target": "DD-04 Midpoint-Bubble Order-5 Obstruction",
                "observed": f"b(theta)=theta^2(1-theta)^2 has b'(1/2)={dd['midpoint_bubble_prime_at_half']} and ratios [0.5625, 1.0, 0.5625].",
                "implication": "DD-04 honestly claims stiff dense order lift 3->4 and nonstiff order 4 (never order 5), motivating W6 multi-node degree-5 composition.",
            },
            {
                "id": "W-W5-R6-04",
                "target": "Proposal #09 (declared-linear-observable, dual_budget=off)",
                "observed": f"Unweighted local |c^T e| = {gc['witness_09_unweighted_local_obs_err']:.1f} while propagated |c^T dy(T)| = {gc['witness_09_propagated_obs_err']:.4f}, exactly matched by adjoint z^T e = {gc['witness_09_adjoint_pairing_detected']:.4f}.",
                "implication": "Observable-only step control without discrete adjoint transport fails on coupled modes.",
            },
            {
                "id": "W-W5-R6-05",
                "target": "Proposal #05 (CAUSAL_CHART oscillatory)",
                "observed": f"Tolerance inflation sqrt(2)*max(1,gamma+omega) = {gc['witness_05_oscillatory_tol_inflation_at_gamma1_omega10']:.2f}x at gamma=1, omega=10; dissipative PDE/PR corpus lacks declared (x,v) chirp pairs.",
                "implication": "Refuted prior to implementation.",
            },
            {
                "id": "W-W5-R6-06",
                "target": "Proposal #12 (GOAL_CONSTRAINT nonlinear-slab)",
                "observed": "retro_nonlinear hard-capped at MAX_N=32 (< 256..1024 PDE dimensions) with O(n) full-state slab dual scaling.",
                "implication": "Refuted prior to implementation.",
            },
        ],
    }
    write_json(THEORY / "R6_COUNTEREXAMPLES_AND_WITNESSES.json", r6)
    (THEORY / "R6_COUNTEREXAMPLES_AND_WITNESSES.md").write_text(
        "# W5 R6 Counterexamples and Pre-Implementation Witnesses\n\n"
        + "\n".join(f"- **{w['id']}** (`{w['target']}`): {w['observed']} -> {w['implication']}" for w in r6["witnesses"])
        + "\n",
        encoding="utf-8",
    )

    # R7_DISCRIMINATING_CHECKS.json
    write_json(THEORY / "R7_DISCRIMINATING_CHECKS.json", r7_data)

    # R8_SELECTION_DECISION.json
    p_by_idx = {i: p for i, p in enumerate(proposals, 1)}
    r8 = {
        "schema": "vigilode-evo-wave05-r8-v1",
        "wave": "W5",
        "implementation_budget": 3,
        "selected_count": 3,
        "selected_candidates": [
            {
                "slot": 1,
                "label": "CC-02",
                "arm": "cc-02",
                "seed_arm": "cc-seed",
                "proposal_index": 2,
                "recipe_id": p_by_idx[2]["recipe_id"],
                "parent_recipe_id": p_by_idx[2]["parent_recipe_id"],
                "grammar": "CAUSAL_CHART",
                "parameters": p_by_idx[2]["recipe"]["parameters"],
                "scope": "General 1D/2D/3D fixed-L split IVPs with step-local causal affine chart + cancellation-free scaled-increment ARK4(3)6L[2]SA (optional declared ExponentialCofactor), derivative_permission=forbidden",
                "module_on_off_ablation": "cc-02 (affine causal chart on) vs cc-seed (identity chart on identical SparseDirectImexLinear) and cc-02-cofactor (declared scalar ExponentialCofactor)",
            },
            {
                "slot": 2,
                "label": "DD-04",
                "arm": "dd-04",
                "seed_arm": "dd-seed",
                "proposal_index": 4,
                "recipe_id": p_by_idx[4]["recipe_id"],
                "parent_recipe_id": p_by_idx[4]["parent_recipe_id"],
                "grammar": "DENSE_DEFECT",
                "parameters": p_by_idx[4]["recipe"]["parameters"],
                "scope": "Full-ODE RODAS5P sparse-LU requested-only non-clipping quintic double-resolvent dense lift on W-filtered midpoint probe, lifting stiff dense local order O(h^4)->O(h^5) while keeping exact endpoints and L-stability",
                "module_on_off_ablation": "dd-04 (quintic lift on) vs dd-seed (quartic midpoint W-filtered) vs dd-08 (wave03 two-node control) vs dd-off (probes off)",
            },
            {
                "slot": 3,
                "label": "GC-06",
                "arm": "gc-06",
                "seed_arm": "gc-seed",
                "proposal_index": 6,
                "recipe_id": p_by_idx[6]["recipe_id"],
                "parent_recipe_id": p_by_idx[6]["parent_recipe_id"],
                "grammar": "GOAL_CONSTRAINT",
                "parameters": p_by_idx[6]["recipe"]["parameters"],
                "scope": "Strict matrix-free JVP-only raw-U RODAS5P with 8x8 discrete-stage adjoint tolerance allocation (allocate_transpose_stage_tolerances) and certified outward residual transport majorant B_dual, explicit_jacobian_builds==0",
                "module_on_off_ablation": "gc-06 (discrete-stage adjoint budget on) vs gc-seed (uniform stage-blind off) over identical zero-allocation staged GMRES raw-U RODAS5P",
            },
        ],
        "non_selected_dispositions": [
            {
                "proposal_index": 1,
                "recipe_id": p_by_idx[1]["recipe_id"],
                "grammar": "DENSE_DEFECT",
                "parameters": p_by_idx[1]["recipe"]["parameters"],
                "disposition": "REFUTED_THEORY_DEGREE3_ORDER_DROP_AND_DEFECT_INFLATION",
                "equations_summary": "Dropping RODAS5P dense degree from 4 to 3 drops nonstiff dense order from 4 to 3 and inflates midpoint defect to O(h^3) (witness W-W5-R6-02).",
            },
            {
                "proposal_index": 3,
                "recipe_id": p_by_idx[3]["recipe_id"],
                "grammar": "GOAL_CONSTRAINT",
                "parameters": p_by_idx[3]["recipe"]["parameters"],
                "disposition": "DEFERRED_CONTRACT_SEPARATE_DECLARED_INVARIANT_MANIFOLD",
                "equations_summary": "Requires declared conservation law / consistent-IC contract (InvariantModulePlan); fails closed on forced non-conservative PR2/IMEX-6 and cannot share unconstrained GC-seed comparison_contract.",
            },
            {
                "proposal_index": 5,
                "recipe_id": p_by_idx[5]["recipe_id"],
                "grammar": "CAUSAL_CHART",
                "parameters": p_by_idx[5]["recipe"]["parameters"],
                "disposition": "REFUTED_THEORY_NON_OSCILLATORY_DISSIPATIVE_DOMAIN_AND_TOL_INFLATION",
                "equations_summary": "ExponentialChirpChart forbids black-box frequency inference, requires declared 2nd-order (x,v) pairs absent from W5 corpus, and inflates tolerance by sqrt(2)*max(1,gamma+omega) (witness W-W5-R6-05).",
            },
            {
                "proposal_index": 7,
                "recipe_id": p_by_idx[7]["recipe_id"],
                "grammar": "DENSE_DEFECT",
                "parameters": p_by_idx[7]["recipe"]["parameters"],
                "disposition": "DEFERRED_ALREADY_BUILT_WAVE03_CONTROL",
                "equations_summary": "Identical recipe_id to already-built wave03::DD-08; retained as live cross-wave control arm dd-08 in C8.",
            },
            {
                "proposal_index": 8,
                "recipe_id": p_by_idx[8]["recipe_id"],
                "grammar": "CAUSAL_CHART",
                "parameters": p_by_idx[8]["recipe"]["parameters"],
                "disposition": "DEFERRED_BUDGET_IDENTITY_CHART_ENDPOINT_ORDER4_CEILING",
                "equations_summary": "chart=identity performs zero coordinate transport and ARK4(3)6L[2]SA endpoint order is 4, capping global trajectory order at 4.",
            },
            {
                "proposal_index": 9,
                "recipe_id": p_by_idx[9]["recipe_id"],
                "grammar": "GOAL_CONSTRAINT",
                "parameters": p_by_idx[9]["recipe"]["parameters"],
                "disposition": "REFUTED_THEORY_UNWEIGHTED_OBSERVABLE_BLIND_TO_HIDDEN_MODE_COUPLING",
                "equations_summary": "Controlling local |c^T e| with dual_budget=off has an (n-1)-D nullspace ker(c^T) that lets coupled modes corrupt c^T y(t_f) (witness W-W5-R6-04).",
            },
            {
                "proposal_index": 10,
                "recipe_id": p_by_idx[10]["recipe_id"],
                "grammar": "DENSE_DEFECT",
                "parameters": p_by_idx[10]["recipe"]["parameters"],
                "disposition": "REFUTED_PRIOR_WAVE03_EVIDENCE_AND_NULLSPACE",
                "equations_summary": "Identical to refuted wave03 #05 ((n-1)-D nullspace for scalar dual or O(n) transpose solves for full-state).",
            },
            {
                "proposal_index": 11,
                "recipe_id": p_by_idx[11]["recipe_id"],
                "grammar": "CAUSAL_CHART",
                "parameters": p_by_idx[11]["recipe"]["parameters"],
                "disposition": "DEFERRED_BUDGET_IDENTITY_CHART_NO_COORDINATE_TRANSPORT",
                "equations_summary": "chart=identity leaves ARK4(3)6L[2]SA stage equations unchanged vs CC-seed.",
            },
            {
                "proposal_index": 12,
                "recipe_id": p_by_idx[12]["recipe_id"],
                "grammar": "GOAL_CONSTRAINT",
                "parameters": p_by_idx[12]["recipe"]["parameters"],
                "disposition": "REFUTED_THEORY_FULL_STATE_NONLINEAR_SLAB_DUAL_SCALING_AND_DIM_CAP",
                "equations_summary": "retro_nonlinear hard-capped at MAX_N=32 and O(n) backward slab dual scaling (witness W-W5-R6-06).",
            },
        ],
    }
    write_json(THEORY / "R8_SELECTION_DECISION.json", r8)

    # R9_STAGE_IR_CONSUMER_BINDING.json
    r9 = {
        "schema": "vigilode-evo-wave05-r9-v1",
        "wave": "W5",
        "consumer_module": "crates/vigilode/src/evo_wave05.rs",
        "lib_export": "crates/vigilode/src/lib.rs (+2 lines: doc comment + pub mod evo_wave05;)",
        "bindings": [
            {
                "candidate": "CC-02",
                "struct": "CausalAffineChartWorkspace",
                "config": "CausalAffineChartConfig",
                "driver_ids": ["evo-w5-causal-affine-cc02-v1", "evo-w5-causal-identity-seed-v1"],
                "comparison_contract": {
                    "equations": "fixed_L_split_imex_causal_chart_ark43_deg3",
                    "derivative_permission": "forbidden",
                    "interior_control": "off",
                    "cache_policy": "sparse_lu_factor_reuse_fixed_L",
                    "output": "requested_dense_12",
                    "norm": "requested_time_max_rel_l2_floor_1e-30",
                },
                "consumed_assets": [
                    "rodas5p_core::frg_imex_algebra::ARK4_3_6L2SA_TABLEAU",
                    "rodas5p_core::directed::Interval",
                    "vigilode::cofactor_chart::ExponentialCofactor",
                ],
            },
            {
                "candidate": "DD-04",
                "struct": "DenseDefectQuinticRunner",
                "config": "DenseDefectQuinticConfig",
                "driver_ids": ["evo-w5-dense-defect-quintic-dd04-v1", "evo-w5-dense-defect-quartic-seed-v1"],
                "comparison_contract": {
                    "equations": "full_ode_rodas5p_sparse_lu_requested_dense_midpoint_w",
                    "derivative_permission": "full_jvp_plus_declared_sparsity_pattern",
                    "interior_control": "w_filtered_midpoint_1_2",
                    "cache_policy": "sparse_lu_symbolic_retained_numeric_reset_on_reuse",
                    "output": "requested_dense_12",
                    "norm": "requested_time_max_rel_l2_floor_1e-30",
                },
                "consumed_assets": [
                    "rodas5p_core::rodas5p_coefficients",
                    "rodas5p_core::directed::Interval",
                    "rodas5p_integrators::rodas5p_fast::{Workspace, StepSink, integrate_client}",
                    "rodas5p_integrators::evo_wave03::quartic_value_and_derivative_at",
                ],
            },
            {
                "candidate": "GC-06",
                "struct": "GoalConstraintDiscreteStageWorkspace",
                "config": "GoalConstraintDiscreteStageConfig",
                "driver_ids": ["evo-w5-goal-constraint-discrete-stage-gc06-v1", "evo-w5-goal-constraint-uniform-seed-v1"],
                "comparison_contract": {
                    "equations": "full_ode_rodas5p_matrix_free_raw_u_requested_dense",
                    "derivative_permission": "full_jvp_only",
                    "interior_control": "off",
                    "cache_policy": "staged_gmres_workspace_reuse_jvp_only",
                    "output": "requested_dense_12",
                    "norm": "requested_time_max_rel_l2_floor_1e-30",
                },
                "consumed_assets": [
                    "rodas5p_core::frg_imex_algebra::allocate_transpose_stage_tolerances",
                    "rodas5p_core::rodas5p_coefficients",
                    "rodas5p_core::directed::Interval",
                    "rodas5p_krylov::{StagedGmresConfig, StagedGmresWorkspace, solve_staged_gmres}",
                    "vigilode::spatial::adjoint::SpatialAdjointRoute (witness helper)",
                    "rodas5p_core::invariant_module::InvariantModulePlan (witness helper)",
                    "rodas5p_integrators::frg_discrete_goal (witness helper)",
                    "rodas5p_core::laguerre_adjoint (witness helper)",
                ],
            },
        ],
    }
    write_json(THEORY / "R9_STAGE_IR_CONSUMER_BINDING.json", r9)

    # R10_THEORY_FREEZE.json
    freeze_paths = [
        WAVE05 / "PREFLIGHT.json",
        WAVE05 / "PROPOSALS.json",
        WAVE05 / "TASKS.json",
        THEORY / "R1_CONTRACT.json",
        THEORY / "R1_CONTRACT.md",
        THEORY / "R2_LITERATURE_AND_INVENTORY.json",
        THEORY / "R2_LITERATURE_AND_INVENTORY.md",
        THEORY / "R3_ASSUMPTION_SEPARATION.md",
        THEORY / "R4_PROPOSAL_EQUATIONS.json",
        THEORY / "R4_PROPOSAL_EQUATIONS.md",
        THEORY / "R5_ORDER_STABILITY_PROOFS.md",
        THEORY / "R6_COUNTEREXAMPLES_AND_WITNESSES.json",
        THEORY / "R6_COUNTEREXAMPLES_AND_WITNESSES.md",
        THEORY / "R7_DISCRIMINATING_CHECKS.json",
        THEORY / "R8_SELECTION_DECISION.json",
        THEORY / "R9_STAGE_IR_CONSUMER_BINDING.json",
        THEORY / "run_w5_r5_r7_checks.py",
    ]
    r10 = {
        "schema": "vigilode-evo-wave05-r10-freeze-v1",
        "wave": "W5",
        "frozen_at": dt.datetime.now(dt.timezone(dt.timedelta(hours=9))).isoformat(timespec="seconds"),
        "lineage_head": LINEAGE_HEAD,
        "selected_candidates": [
            {
                "label": c["label"],
                "arm": c["arm"],
                "recipe_id": c["recipe_id"],
                "grammar": c["grammar"],
            }
            for c in r8["selected_candidates"]
        ],
        "r7_overall_status": r7_data["overall_status"],
        "frozen_artifacts_sha256": {
            str(p.relative_to(ROOT)): sha256_file(p) for p in freeze_paths
        },
        "remaining_coding_obligations": [
            "C1 observable semantic RED via typed C1_RED_UNIMPLEMENTED stubs",
            "VG-1 zero hot-loop heap allocations via CountingAlloc (--test-threads=1) across CC-02, DD-04, GC-06",
            "VG-2 nonstiff order >= 3.85 (CC-02) / >= 4.6 (GC-06), stiff PR2 >= 25x gain (CC-02), stiff dense order lift 3->4 (DD-04), JVP reduction at matching parity (GC-06)",
            "VG-3 outward directed::Interval bounds, transactional rollback, short-span & large-epoch guards, retryable error classification, module-port witnesses",
            "C8 train-only calibration, 15-block AB/BA paired timing, diagnostic split (H08 not_fresh_holdout), and 16-job external comparison",
            "C9 independent read-only adversarial audit + at most 1 surgical fix pass + separated ledgers",
            "C10 closeout, normal push, remote blob readback, external receipt, and clean stop at W5 boundary",
        ],
    }
    write_json(THEORY / "R10_THEORY_FREEZE.json", r10)
    print(f"Wrote R1-R10 theory artifacts and froze {len(freeze_paths)} files in R10_THEORY_FREEZE.json")


if __name__ == "__main__":
    main()
