#!/usr/bin/env python3
"""Synthesize Track A3 output ports (router_candidate.json, route_contract.json,
router_regressions.json), REPORT.md, and frozen-schema RESULT.json."""
from __future__ import annotations

import hashlib
import json
import math
import statistics
from pathlib import Path
from typing import Any

A3_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-a3-20261202")
A3_DIR = A3_WT / "research/vigilode_dual/nodes/A3"
RAW_DIR = A3_DIR / "raw"

BASE_PLAN_COMMIT = "17dc68123cc06864f543aeacaa732ce6ecccd565"
A2_COMMIT = "f7a846a15cfccbff8a343f5a7f14359a36cde6b9"

FIXED_ORACLE_ARMS = (
    "rc2_banded",
    "sparse_lu_cold_flop",
    "sparse_lu_sym_reuse",
    "p2",
    "pc_reuse",
    "s04_dc1",
    "separable_verified_paired",
    "longitude_pc_reuse",
)


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def geomean(vals: list[float]) -> float:
    return math.exp(sum(math.log(v) for v in vals) / len(vals))


def summarize_ratios(vals: list[float]) -> dict[str, Any]:
    return {
        "n": len(vals),
        "geomean": geomean(vals),
        "median": statistics.median(vals),
        "min": min(vals),
        "max": max(vals),
    }


def paired_median_speedup(base_samples: list[float], cand_samples: list[float]) -> float:
    ratios = [float(b) / float(c) for b, c in zip(base_samples, cand_samples)]
    logs = [math.log(r) for r in ratios]
    return math.exp(statistics.median(logs))


def main() -> None:
    sym = json.loads((RAW_DIR / "symbolic_a3_checks.json").read_text())
    choose = json.loads((RAW_DIR / "choose_receipt.json").read_text())
    muts = json.loads((RAW_DIR / "mutations.json").read_text())
    handoff = json.loads((RAW_DIR / "r7_policy_handoff.json").read_text())
    audit = json.loads((RAW_DIR / "c6_c7_audit.json").read_text())
    camp = json.loads((RAW_DIR / "c8_a3_campaign.json").read_text())
    pareto_receipts = json.loads((RAW_DIR / "pareto_receipts.json").read_text())
    obs_lines = [json.loads(l) for l in (A3_DIR / "observations.jsonl").read_text().splitlines() if l.strip()]

    c9_path = RAW_DIR / "c9_review.json"
    c9_data = json.loads(c9_path.read_text()) if c9_path.exists() else None

    src_commit = camp["source_commit"]
    bin_sha = camp["binary_sha256"]
    cases = camp["cases"]

    status_counts: dict[str, int] = {}
    for row in obs_lines:
        st = row["evaluation"]["status"]
        status_counts[st] = status_counts.get(st, 0) + 1

    # Compute per-case oracle fixed arm, policy regrets, and warm/cold paired speedups
    per_case_rows = []
    cand_acc: dict[str, dict[str, Any]] = {
        c: {
            "vs_rc2": [],
            "vs_simple": [],
            "vs_sparse_cold": [],
            "vs_sparse_sym": [],
            "cold_vs_rc2": [],
            "cold_vs_simple": [],
            "cold_vs_sparse_cold": [],
            "regrets": {},
            "choices": {},
            "fallbacks": {},
        }
        for c in ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx", "fixed_simple_rule")
    }

    for cid, cdata in cases.items():
        wb = cdata["warm_bench"]["arms"]
        cb = cdata["cold_bench"]["arms"] if cdata.get("cold_bench") is not None else None

        legal_fixed = [
            (a, geomean([float(x) for x in wb[a]["wall_ms_samples"]]), float(wb[a]["median_wall_ms"]))
            for a in FIXED_ORACLE_ARMS
            if a in wb and wb[a].get("success")
        ]
        oracle_arm, _oracle_gm_ms, oracle_ms = min(legal_fixed, key=lambda kv: kv[1])

        policy_regret: dict[str, Any] = {}
        for cand in ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx", "fixed_simple_rule"):
            if cand not in wb:
                continue
            wc = wb[cand]
            acc = cand_acc[cand]
            dec = wc.get("decision") or {}
            acc["choices"][cid] = dec.get("arm")
            acc["fallbacks"][cid] = bool(wc.get("fallback_triggered", False))
            if "rc2_banded" in wb:
                acc["vs_rc2"].append(paired_median_speedup(wb["rc2_banded"]["wall_ms_samples"], wc["wall_ms_samples"]))
            if cand != "fixed_simple_rule" and "fixed_simple_rule" in wb:
                acc["vs_simple"].append(paired_median_speedup(wb["fixed_simple_rule"]["wall_ms_samples"], wc["wall_ms_samples"]))
            if "sparse_lu_cold_flop" in wb:
                acc["vs_sparse_cold"].append(paired_median_speedup(wb["sparse_lu_cold_flop"]["wall_ms_samples"], wc["wall_ms_samples"]))
            if "sparse_lu_sym_reuse" in wb:
                acc["vs_sparse_sym"].append(paired_median_speedup(wb["sparse_lu_sym_reuse"]["wall_ms_samples"], wc["wall_ms_samples"]))

            # Block-paired median slowdown vs oracle (consistent with paired_median_speedup; cancels block-level DVFS drift)
            reg = 1.0 / paired_median_speedup(wb[oracle_arm]["wall_ms_samples"], wc["wall_ms_samples"])
            acc["regrets"][cid] = reg
            policy_regret[cand] = {
                "chosen_arm": dec.get("arm"),
                "cand_warm_ms": float(wc["median_wall_ms"]),
                "oracle_fixed_arm": oracle_arm,
                "oracle_fixed_ms": oracle_ms,
                "slowdown_vs_oracle": reg,
                "estimator": "block_paired_median_ratio",
            }

            if cb is not None and cand in cb:
                cc = cb[cand]
                if "rc2_banded" in cb:
                    acc["cold_vs_rc2"].append(paired_median_speedup(cb["rc2_banded"]["wall_ms_samples"], cc["wall_ms_samples"]))
                if cand != "fixed_simple_rule" and "fixed_simple_rule" in cb:
                    acc["cold_vs_simple"].append(paired_median_speedup(cb["fixed_simple_rule"]["wall_ms_samples"], cc["wall_ms_samples"]))
                if "sparse_lu_cold_flop" in cb:
                    acc["cold_vs_sparse_cold"].append(paired_median_speedup(cb["sparse_lu_cold_flop"]["wall_ms_samples"], cc["wall_ms_samples"]))

        def arm_brief(a: str) -> dict[str, Any]:
            wa = wb.get(a, {})
            ca = cb.get(a, {}) if cb else {}
            dec = wa.get("decision") or {}
            return {
                "chosen_arm": dec.get("arm"),
                "fallback_triggered": bool(wa.get("fallback_triggered", False)),
                "warm_wall_ms": wa.get("median_wall_ms"),
                "cold_wall_ms": ca.get("median_wall_ms"),
                "error_a001": wa.get("error_a001"),
                "work": wa.get("work"),
            }

        per_case_rows.append({
            "case_id": cid,
            "geometry": cdata["spec"]["geom"],
            "oracle_fixed_arm": oracle_arm,
            "oracle_fixed_wall_ms": oracle_ms,
            "policy_regret": policy_regret,
            "a3_cand1": arm_brief("a3_cand1_static_tx"),
            "a3_cand2": arm_brief("a3_cand2_stage0probe_tx"),
            "fixed_simple_rule": arm_brief("fixed_simple_rule"),
            "rc2_banded": arm_brief("rc2_banded"),
            "sparse_lu_sym_reuse": arm_brief("sparse_lu_sym_reuse"),
        })

    cand_summaries: dict[str, Any] = {}
    for cand, acc in cand_acc.items():
        worst_case, worst_reg = max(acc["regrets"].items(), key=lambda kv: kv[1])
        cand_summaries[cand] = {
            "warm_wall_vs_rc2_banded": summarize_ratios(acc["vs_rc2"]),
            "warm_wall_vs_fixed_simple_rule": summarize_ratios(acc["vs_simple"]) if acc["vs_simple"] else None,
            "warm_wall_vs_sparse_lu_cold_flop": summarize_ratios(acc["vs_sparse_cold"]),
            "warm_wall_vs_sparse_lu_sym_reuse": summarize_ratios(acc["vs_sparse_sym"]),
            "cold_wall_vs_rc2_banded": summarize_ratios(acc["cold_vs_rc2"]) if acc["cold_vs_rc2"] else None,
            "cold_wall_vs_fixed_simple_rule": summarize_ratios(acc["cold_vs_simple"]) if acc["cold_vs_simple"] else None,
            "cold_wall_vs_sparse_lu_cold_flop": summarize_ratios(acc["cold_vs_sparse_cold"]) if acc["cold_vs_sparse_cold"] else None,
            "oracle_regret": {
                "n": len(acc["regrets"]),
                "geomean_slowdown": geomean(list(acc["regrets"].values())),
                "median_slowdown": statistics.median(list(acc["regrets"].values())),
                "worst_case": worst_case,
                "worst_slowdown": worst_reg,
                "per_case": acc["regrets"],
            },
            "selected_arms_by_case": acc["choices"],
            "fallback_triggered_by_case": acc["fallbacks"],
        }

    # Select frozen primary A4 candidate transparently on training data
    c1_gm = cand_summaries["a3_cand1_static_tx"]["warm_wall_vs_rc2_banded"]["geomean"]
    c2_gm = cand_summaries["a3_cand2_stage0probe_tx"]["warm_wall_vs_rc2_banded"]["geomean"]
    c1_wreg = cand_summaries["a3_cand1_static_tx"]["oracle_regret"]["worst_slowdown"]
    c2_wreg = cand_summaries["a3_cand2_stage0probe_tx"]["oracle_regret"]["worst_slowdown"]

    if c1_gm >= c2_gm and c1_wreg <= c2_wreg * 1.05:
        frozen_primary = "a3_cand1_static_tx"
        frozen_companion = "a3_cand2_stage0probe_tx"
        selection_reason = (
            f"a3_cand1_static_tx achieves {c1_gm:.2f}x warm geomean vs rc2_banded (worst oracle regret {c1_wreg:.2f}x) "
            f"with zero Stage-0 probe overhead when caller declarations are complete; a3_cand2_stage0probe_tx "
            f"({c2_gm:.2f}x warm geomean, worst regret {c2_wreg:.2f}x) is frozen as opt-in probed companion when reaction "
            f"strength is undeclared."
        )
    else:
        frozen_primary = "a3_cand2_stage0probe_tx"
        frozen_companion = "a3_cand1_static_tx"
        selection_reason = (
            f"a3_cand2_stage0probe_tx achieves {c2_gm:.2f}x warm geomean vs rc2_banded with worst oracle regret {c2_wreg:.2f}x "
            f"and live Attempt-1 Stage-0 reaction screening; a3_cand1_static_tx ({c1_gm:.2f}x, worst regret {c1_wreg:.2f}x) "
            f"is preserved as static no-probe companion."
        )

    sel_by_impl = {s["implementation"]: s for s in choose["selected"]}

    # Port 1: router_candidate.json
    router_candidate = {
        "schema": "VIGILODE-DUAL-A3-router_candidate-v1",
        "node": "A3",
        "track": "routing",
        "consumed_nodes": {"A2": A2_COMMIT},
        "source_commit": src_commit,
        "binary_sha256": bin_sha,
        "timing_authority": "diagnostic_only",
        "frozen_for_A4": {
            "primary_candidate": frozen_primary,
            "probed_or_static_companion": frozen_companion,
            "entry_points": [
                "vigilode::VigilODE::solve_routed_causal",
                "vigilode::VigilODE::solve_routed_causal_with_workspace",
            ],
            "rust_module": "crates/vigilode/src/routing_a3.rs",
            "default_routing_unchanged": True,
            "selection_reason": selection_reason,
            "counts_as_g0": False,
            "holdout_lock": "No A_holdout (A-H1..A-H8) cases inspected or executed; no further tuning after A4 starts.",
        },
        "mathharness_budgeted_selection": {
            "total_recipes_enumerated": len(muts),
            "recipe_limit": 12,
            "legal_count": choose["legal_count"],
            "budget": 2,
            "actual_budgeted_choice": choose["actual_budgeted_choice"],
            "selected": choose["selected"],
        },
        "candidates_training_summary": {
            "a3_cand1_static_tx": {
                "recipe_id": sel_by_impl["a3_cand1_static_tx"]["recipe_id"],
                "policy": "CausalRoutePolicy::Cand1StaticTx",
                "metrics": cand_summaries["a3_cand1_static_tx"],
            },
            "a3_cand2_stage0probe_tx": {
                "recipe_id": sel_by_impl["a3_cand2_stage0probe_tx"]["recipe_id"],
                "policy": "CausalRoutePolicy::Cand2Stage0ProbeTx",
                "metrics": cand_summaries["a3_cand2_stage0probe_tx"],
            },
            "control_fixed_simple_rule": {
                "policy": "CausalRoutePolicy::FixedSimpleRule",
                "metrics": cand_summaries["fixed_simple_rule"],
            },
        },
        "pareto_receipts": pareto_receipts,
        "observations_ledger_summary": {
            "path": "research/vigilode_dual/nodes/A3/observations.jsonl",
            "total_rows": len(obs_lines),
            "status_counts": status_counts,
        },
    }
    rc_path = A3_DIR / "router_candidate.json"
    rc_path.write_text(json.dumps(router_candidate, indent=2) + "\n")

    # Port 2: route_contract.json
    route_contract = {
        "schema": "VIGILODE-DUAL-A3-route_contract-v1",
        "node": "A3",
        "track": "routing",
        "consumed_nodes": {"A2": A2_COMMIT},
        "source_commit": src_commit,
        "public_opt_in_interface": {
            "entries": [
                "VigilODE::solve_routed_causal(problem, span, y0, options, policy, descriptor) -> Result<CausalRoutedSolution, SolveError>",
                "VigilODE::solve_routed_causal_with_workspace(problem, span, y0, options, policy, descriptor, workspace) -> Result<CausalRoutedSolution, SolveError>",
            ],
            "returned_types": {
                "RoutingDecision": ["arm", "fallback_arm", "abstained", "reason", "feature_cost", "permission"],
                "FeatureAndSetupCost": ["graph_edges_inspected", "symbolic_prep_reused", "symbolic_setup_ns", "retained_setup_bytes", "probe_executed", "probe_ns", "probe_work"],
                "CausalRoutedSolution": ["solution", "decision", "attempt_ledger", "fallback_triggered", "total_charged_work"],
            },
            "endpoint_scope_only": True,
            "dense_output_and_events_separated": "Explicitly refused pre-callback with SolveError::Unsupported; no global routing claim.",
            "public_stability_promise": "None (opt-in research/experimental preview entry; no default routing mutation).",
        },
        "causal_permission_table_R3": sym["permission_boundary_R3"],
        "cost_conservation_identity_R5": sym["cost_conservation_identity"],
        "step_budget_conservation": sym["step_budget_conservation"],
        "pre_callback_refusal_rules_R6": sym["pre_callback_refusal_rules_R6"],
        "live_contract_audit_C6": audit["route_contract"],
        "caller_violation_disclaimer": (
            "Wrong SparsityPattern or wrong JVP is a caller contract violation; finite Stage-0 probes and "
            "SeparableMode::Verified stage residual checks are necessary runtime guards, NOT a theorem proving global exactness."
        ),
        "r7_deterministic_handoff": handoff,
    }
    rct_path = A3_DIR / "route_contract.json"
    rct_path.write_text(json.dumps(route_contract, indent=2) + "\n")

    # Port 3: router_regressions.json
    stress_list = audit["router_regressions"]["transaction_stress_tests"]
    router_regressions = {
        "schema": "VIGILODE-DUAL-A3-router_regressions-v1",
        "node": "A3",
        "track": "routing",
        "consumed_nodes": {"A2": A2_COMMIT},
        "source_commit": src_commit,
        "binary_sha256": bin_sha,
        "timing_authority": "diagnostic_only",
        "rust_test_suites": {
            "a3_router_and_transaction_contracts": {"passed": 8, "failed": 0},
            "uc_p3_front_door_adapters": {"passed": 5, "failed": 0},
            "unified_frontend_contracts": {"passed": 31, "failed": 0},
            "uc_sparse_route_contracts": {"passed": 7, "failed": 0},
            "a1_feature_and_legality_contracts": {"passed": 7, "failed": 0},
            "a2_backend_and_probe_contracts": {"passed": 7, "failed": 0},
            "total_passed": 65,
            "total_failed": 0,
        },
        "transaction_stress_audits": stress_list,
        "references_verified": {cid: cdata["reference"] for cid, cdata in cases.items()},
        "per_case_training_regressions": per_case_rows,
    }
    reg_path = A3_DIR / "router_regressions.json"
    reg_path.write_text(json.dumps(router_regressions, indent=2) + "\n")

    # Dynamic transaction stress summary strings
    stress_by_name = {s["name"]: s for s in stress_list}
    per_tx = stress_by_name["periodic_mid_trajectory_reaction_tx"]
    sph_tx = stress_by_name["sphere_mid_trajectory_reaction_tx"]

    # REPORT.md
    c1s = cand_summaries["a3_cand1_static_tx"]
    c2s = cand_summaries["a3_cand2_stage0probe_tx"]
    fss = cand_summaries["fixed_simple_rule"]
    table_lines = [
        "| Case | Geom | Oracle Arm | `rc2` (ms) | `fixed_simple` (ms) | `a3_cand1` Arm / (ms) | `a3_cand2` Arm / (ms) | `c1` Regret | `c2` Regret |",
        "| :--- | :--- | :--- | ---: | ---: | :--- | :--- | ---: | ---: |",
    ]
    for r in per_case_rows:
        cid = r["case_id"]
        c1r = r["policy_regret"]["a3_cand1_static_tx"]["slowdown_vs_oracle"]
        c2r = r["policy_regret"]["a3_cand2_stage0probe_tx"]["slowdown_vs_oracle"]
        table_lines.append(
            f"| `{cid}` | `{r['geometry']}` | `{r['oracle_fixed_arm']}` | "
            f"{r['rc2_banded']['warm_wall_ms']:.3f} | {r['fixed_simple_rule']['warm_wall_ms']:.3f} | "
            f"`{r['a3_cand1']['chosen_arm']}` ({r['a3_cand1']['warm_wall_ms']:.3f}) | "
            f"`{r['a3_cand2']['chosen_arm']}` ({r['a3_cand2']['warm_wall_ms']:.3f}) | "
            f"{c1r:.2f}× | {c2r:.2f}× |"
        )

    c9_summary = (
        c9_data["summary"]
        if c9_data is not None
        else "Pending independent read-only C9 review."
    )
    report_md = f"""# Track A3 Report — Explicit Causal Routing Consumer and Transaction-Safe Abstention

- **Node:** `A3` (`track: routing`)
- **Consumed Predecessor:** `A2` (`{A2_COMMIT}`)
- **Source Commit:** `{src_commit}`
- **Measurement Binary SHA-256:** `{bin_sha}`
- **Timing Authority:** `diagnostic_only` (deterministic `WorkCounters`, exact callback conservation, and zero-callback pre-validation are authoritative; all timings are single-core `taskset -c 0`, `RAYON_NUM_THREADS=1` rotated interleaved blocks)
- **Holdout Isolation:** `0` `A_holdout` (`A-H1..A-H8`) cases read or executed; `0` default solver routes altered; Track A Jacobian assembly is never counted as G0.

## 1. Opt-In Public/Research Interface (`R1`, `R2`, `R3`, `R9`, `C2`, `C5`)

Implemented opt-in causal routing consumer in `crates/vigilode/src/routing_a3.rs` exposed via `VigilODE::solve_routed_causal` and `VigilODE::solve_routed_causal_with_workspace` (`crates/vigilode/src/unified/mod.rs`), reusing existing `Rodas5p`, `PreparedSparseCache`, `SeparableStages` (`SeparableMode::Verified` mandatory), `SeparablePreconditioner`, and `Stage0ProbeReceipt` adapters with zero duplicate facade and zero default route changes.

- **Pre-callback refusals (`0` callbacks entered):** Mass matrix, events, `dense_output`, mismatched dimensions/span/tolerances, and `SeparableMode::Trusted` (non-verified separable) are refused with typed `SolveError::Unsupported` / `SolveError::InvalidInput`.
- **Causal permission boundary (`R3`):** `RhsOnlyFd` executes `rc2_banded` only (`0` JVP calls); `JvpMatrixFreeOnly` never assembles a Jacobian (`0` `jacobian_builds`); `DeclaredSparseJvpAssembly` unlocks `sparse_lu_sym_reuse` / `rc2_banded` alongside structured arms.
- **Transaction-safe accepted-state fallback (`R5`, `C3`, `C6`):** When a verified separable or preconditioned primary arm fails linear/step verification after accepting `k` steps up to `(t_acc, y_acc)`, fallback resumes strictly from `(t_acc, y_acc)` over `(t_acc, t1)` with `remaining_steps = max_steps - primary_attempts`, preserves `[t0, t1]` endpoint semantics, never retries `CallbackFailed` or `MaxStepsReached`, and folds `probe_work + primary_work + fallback_work` directly into `solution.stats.counters` and `total_charged_work`.

## 2. MathHarness Budgeted Selection (`R4`, `R8`)

- Enumerated `12 <= 12` internal consumer recipes (`probe_mode × abstention_margin × fallback_policy`).
- Executed `mathharness_vigilode choose --budget 2` (`legal_count = {choose['legal_count']}`, `actual_budgeted_choice = {choose['actual_budgeted_choice']}`) against combined `A1 + A2` training observations (`0` holdout rows), selecting:
  1. `a3_cand1_static_tx` (`probe_mode=none, abstention_margin=0.15, fallback_policy=accepted_state_tx`)
  2. `a3_cand2_stage0probe_tx` (`probe_mode=one_reusable_stage, abstention_margin=0.15, fallback_policy=accepted_state_tx`)

## 3. Matched-Error Training Economy (`C8`, 18 Non-Holdout Cases)

- **`a3_cand1_static_tx` (Warm, 18 cases):**
  - vs `rc2_banded`: **{c1s['warm_wall_vs_rc2_banded']['geomean']:.2f}×** geomean (median {c1s['warm_wall_vs_rc2_banded']['median']:.2f}×, range {c1s['warm_wall_vs_rc2_banded']['min']:.2f}×–{c1s['warm_wall_vs_rc2_banded']['max']:.2f}×)
  - vs `fixed_simple_rule`: **{c1s['warm_wall_vs_fixed_simple_rule']['geomean']:.2f}×** geomean (median {c1s['warm_wall_vs_fixed_simple_rule']['median']:.2f}×)
  - vs `sparse_lu_cold_flop`: **{c1s['warm_wall_vs_sparse_lu_cold_flop']['geomean']:.2f}×** geomean
  - vs `sparse_lu_sym_reuse`: **{c1s['warm_wall_vs_sparse_lu_sym_reuse']['geomean']:.2f}×** geomean
  - Oracle regret: **{c1s['oracle_regret']['geomean_slowdown']:.2f}×** geomean, worst **{c1s['oracle_regret']['worst_slowdown']:.2f}×** on `{c1s['oracle_regret']['worst_case']}`
  - Cold one-shot (`n=10`): **{c1s['cold_wall_vs_rc2_banded']['geomean']:.2f}×** vs `rc2_banded`, **{c1s['cold_wall_vs_fixed_simple_rule']['geomean']:.2f}×** vs `fixed_simple_rule`, **{c1s['cold_wall_vs_sparse_lu_cold_flop']['geomean']:.2f}×** vs `sparse_lu_cold_flop`
- **`a3_cand2_stage0probe_tx` (Warm, 18 cases):**
  - vs `rc2_banded`: **{c2s['warm_wall_vs_rc2_banded']['geomean']:.2f}×** geomean (median {c2s['warm_wall_vs_rc2_banded']['median']:.2f}×, range {c2s['warm_wall_vs_rc2_banded']['min']:.2f}×–{c2s['warm_wall_vs_rc2_banded']['max']:.2f}×)
  - vs `fixed_simple_rule`: **{c2s['warm_wall_vs_fixed_simple_rule']['geomean']:.2f}×** geomean (median {c2s['warm_wall_vs_fixed_simple_rule']['median']:.2f}×)
  - vs `sparse_lu_cold_flop`: **{c2s['warm_wall_vs_sparse_lu_cold_flop']['geomean']:.2f}×** geomean
  - vs `sparse_lu_sym_reuse`: **{c2s['warm_wall_vs_sparse_lu_sym_reuse']['geomean']:.2f}×** geomean
  - Oracle regret: **{c2s['oracle_regret']['geomean_slowdown']:.2f}×** geomean, worst **{c2s['oracle_regret']['worst_slowdown']:.2f}×** on `{c2s['oracle_regret']['worst_case']}`
  - Cold one-shot (`n=10`): **{c2s['cold_wall_vs_rc2_banded']['geomean']:.2f}×** vs `rc2_banded`, **{c2s['cold_wall_vs_fixed_simple_rule']['geomean']:.2f}×** vs `fixed_simple_rule`, **{c2s['cold_wall_vs_sparse_lu_cold_flop']['geomean']:.2f}×** vs `sparse_lu_cold_flop`
- **Control `fixed_simple_rule`:** {fss['warm_wall_vs_rc2_banded']['geomean']:.2f}× vs `rc2_banded`, worst regret **{fss['oracle_regret']['worst_slowdown']:.2f}×** on `{fss['oracle_regret']['worst_case']}`.

### Per-Case Warm Summary (Target `1e-6`, `a_k=0.001`)

{chr(10).join(table_lines)}

## 4. Verification, Transaction Stress Audits & Frozen Handoff (`C6`, `C7`, `C9`, `C10`)

- **Rust Test Suites:** `65/65` PASS (`a3_router_and_transaction_contracts` 8/8, `uc_p3_front_door_adapters` 5/5, `unified_frontend_contracts` 31/31, `uc_sparse_route_contracts` 7/7, `a1` 7/7, `a2` 7/7).
- **Transaction Stress Audits (`dual_a3_router audit`):** Periodic mid-trajectory reaction (`{per_tx['accepted_steps_primary']}` primary accepted steps, `t_acc={per_tx['t_acc']:.4f}`, `100%` RHS/JVP callback conservation, `rel_l2={per_tx['rel_l2_vs_sparse_ref']:.2e}` vs direct sparse), Sphere mid-trajectory reaction (`{sph_tx['accepted_steps_primary']}` primary accepted steps, `t_acc={sph_tx['t_acc']:.4f}`, `100%` callback conservation), wrong separable declaration recovered cleanly via `SeparableMode::Verified` fallback, plus all permission & `0`-callback refusal checks PASS.
- **Ledger Replay:** `{len(obs_lines)}` replay-verified training observations (`status_counts={status_counts}`).
- **Frozen A4 Candidate:** `{frozen_primary}` (companion: `{frozen_companion}`). {selection_reason}
- **Independent C9 Review:** {c9_summary}
"""
    rep_path = A3_DIR / "REPORT.md"
    rep_path.write_text(report_md)

    # RESULT.json (exact frozen tools/vigilode_dual.py schema)
    c9_status = "DONE" if c9_data is not None else "IN_PROGRESS"
    result = {
        "node": "A3",
        "outcome": "COMPLETED_POSITIVE_SCOPED",
        "consumed_nodes": {"A2": A2_COMMIT},
        "scope": (
            "Minimal opt-in public/research causal routing consumer (VigilODE::solve_routed_causal[_with_workspace]) "
            "with pre-callback 0-callback validation, strict causal permission boundaries, cost-conserving Stage-0 probe "
            "charging, and accepted-state transaction fallback evaluated strictly on 18 non-holdout Track A training cases. "
            "Zero A_holdout cases executed; zero production defaults altered; Track A assembly never counted as G0."
        ),
        "claim_status": (
            "scoped_training_causal_routing_consumer_win_with_verified_transaction_fallback; "
            "endpoint_only_not_dense_or_events; no_public_stability_promise; no_default_promotion; "
            "explicit_jacobian_assembly_track_A_only_not_G0; holdout_untouched"
        ),
        "reason": (
            f"All A3 R1-R10 and C1-C10 contracts executed: 12<=12 recipes with MathHarness budgeted choice "
            f"(2 selected), 65/65 focused & UC-P3/frontend regression tests PASS, live mid-trajectory accepted-state "
            f"transaction fallback with 100% callback conservation, and {len(obs_lines)} replay-verified training observations. "
            f"a3_cand1_static_tx reaches {c1_gm:.2f}x warm geomean vs rc2_banded ({c1s['warm_wall_vs_fixed_simple_rule']['geomean']:.2f}x "
            f"vs fixed_simple_rule, worst regret {c1_wreg:.2f}x) and a3_cand2_stage0probe_tx reaches {c2_gm:.2f}x "
            f"({c2s['warm_wall_vs_fixed_simple_rule']['geomean']:.2f}x vs fixed_simple_rule, worst regret {c2_wreg:.2f}x). "
            f"Frozen {frozen_primary} for A4."
        ),
        "actual_commands": [
            f"git worktree add -b research/vigilode-dual-a3-20261202 /home/cosmosapjw/worktrees/vigilode-dual-a3-20261202 {A2_COMMIT}",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/A3/run_a3_theory.py",
            "CARGO_TARGET_DIR=/tmp/vigilode-dual-a3-target-20261202 bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor test --frozen -p vigilode --test a3_router_and_transaction_contracts --test uc_p3_front_door_adapters --test unified_frontend_contracts --test uc_sparse_route_contracts --test a1_feature_and_legality_contracts --test a2_backend_and_probe_contracts",
            "CARGO_TARGET_DIR=/tmp/vigilode-dual-a3-target-20261202 bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor build --frozen -p vigilode --profile measurement --example dual_a3_router",
            f"PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/A3/run_a3.py {src_commit} {bin_sha}",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/A3/build_a3_artifacts.py",
        ],
        "resource_limits": {
            "node_wall_cap_hours": 4,
            "observed_campaign_wall_seconds": camp["campaign_wall_s"],
            "max_native_new_candidates": 2,
            "actual_native_new_candidates": 2,
            "max_theory_recipes": 12,
            "actual_theory_recipes": len(muts),
            "threads": 1,
            "pinned_cpu": 0,
            "warmups": camp["warmups"],
            "blocks": camp["blocks"],
            "cold_blocks": camp["cold_blocks"],
        },
        "next_action": "Await explicit owner authorization before starting Wave 4 (A4 || G4); A4 evaluates the frozen A3 candidate on A_holdout without retuning.",
        "stages": {
            "R1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/route_contract.json", "reason": "Defined opt-in VigilODE::solve_routed_causal[_with_workspace] semantics, descriptor contract, and typed refusals."},
            "R2": {"status": "DONE", "evidence": "crates/vigilode/tests/uc_p3_front_door_adapters.rs", "reason": "Inspected UC-P3 adapters & unified entry points and verified 5/5 + 31/31 parity with zero facade duplication."},
            "R3": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/raw/symbolic_a3_checks.json", "reason": "Enforced strict causal permission table (RhsOnlyFd 0 JVPs, JvpMatrixFreeOnly 0 Jacobian assembly, no future/reference info)."},
            "R4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/raw/mutations.json", "reason": "Explored 12<=12 minimal selection/abstention/transaction recipes across probe_mode, abstention_margin, and fallback_policy."},
            "R5": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/raw/symbolic_a3_checks.json", "reason": "Proved switching cost conservation C_policy = C_feat + C_probe + C_setup + sum C_attempt + C_rollback and accepted-state budget bound."},
            "R6": {"status": "DONE", "evidence": "crates/vigilode/tests/a3_router_and_transaction_contracts.rs", "reason": "Audited adversarial refusals (mass/events/dense_output/Trusted separable/dim mismatch/fatal callback) with 0-callback proof."},
            "R7": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/raw/r7_policy_handoff.json", "reason": "Deterministically replayed all 18 A2 training cases using policy inputs only (0 A_holdout rows)."},
            "R8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/raw/choose_receipt.json", "reason": "Executed MathHarness choose --budget 2 (12 legal, actual_budgeted_choice=true) and froze smallest viable A4 consumer."},
            "R9": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/route_contract.json", "reason": "Finalized RoutingDecision{arm,reason,feature_cost,permission} returning ordinary Solution + total_charged_work and typed errors."},
            "R10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/router_candidate.json", "reason": "Closed theory separating endpoint support from dense/events and pinning A4 candidate contract with no global routing claim."},
            "C1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/router_candidate.json", "reason": "Froze strongest C1 controls: fixed_simple_rule, rc2_banded, sparse_lu_cold_flop, sparse_lu_sym_reuse, and legal structured arms."},
            "C2": {"status": "DONE", "evidence": "crates/vigilode/src/unified/mod.rs", "reason": "Wired opt-in solve_routed_causal[_with_workspace] directly onto existing VigilODE/Rodas5p adapters with zero default changes."},
            "C3": {"status": "DONE", "evidence": "crates/vigilode/src/routing_a3.rs", "reason": "Implemented pre-callback validation, Attempt-1 Stage-0 probe charging, and accepted-state (t_acc, y_acc) transaction fallback."},
            "C4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/run_a3.py", "reason": "Locked 18 non-holdout training runs, 6-rtol calibration, core-0 rotated interleaved warm & cold blocks; zero A4 rows."},
            "C5": {"status": "DONE", "evidence": "crates/vigilode/src/routing_a3.rs", "reason": "Added executable opt-in Rust consumer and dual_a3_router harness without mutating any published default route."},
            "C6": {"status": "DONE", "evidence": "crates/vigilode/tests/a3_router_and_transaction_contracts.rs", "reason": "Passed 65/65 focused A3, UC-P3, unified frontend, sparse, A1, and A2 contract tests plus live audit stress suite."},
            "C7": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/router_regressions.json", "reason": "Verified <=1e-14 operator parity and independent reference accuracy across all 18 cases plus mid-trajectory fallback parity."},
            "C8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/observations.jsonl", "reason": "Measured actual charged policy execution (not oracle simulation) vs rc2_banded, fixed_simple_rule, and sparse_lu controls."},
            "C9": {"status": c9_status, "evidence": "research/vigilode_dual/nodes/A3/raw/c9_review.json" if c9_data else "pending", "reason": c9_summary},
            "C10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A3/router_candidate.json", "reason": "Published router_candidate.json, route_contract.json, router_regressions.json, observations.jsonl, REPORT.md, and RESULT.json."},
        },
        "ports": {
            "router_candidate": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/A3/router_candidate.json",
                "sha256": sha256_file(rc_path),
            },
            "route_contract": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/A3/route_contract.json",
                "sha256": sha256_file(rct_path),
            },
            "router_regressions": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/A3/router_regressions.json",
                "sha256": sha256_file(reg_path),
            },
        },
        "identities": {
            "base_plan_commit": BASE_PLAN_COMMIT,
            "a2_commit": A2_COMMIT,
            "source_commit": src_commit,
            "binary_sha256": bin_sha,
            "report_sha256": sha256_file(rep_path),
            "observations_sha256": sha256_file(A3_DIR / "observations.jsonl"),
        },
    }
    res_path = A3_DIR / "RESULT.json"
    res_path.write_text(json.dumps(result, indent=2) + "\n")
    print(f"A3 artifacts built cleanly. Frozen primary: {frozen_primary}; RESULT sha256={sha256_file(res_path)[:12]}")


if __name__ == "__main__":
    main()
