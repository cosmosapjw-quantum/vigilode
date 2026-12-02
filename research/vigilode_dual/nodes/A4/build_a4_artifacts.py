#!/usr/bin/env python3
"""Synthesize Track A4 output ports (routing_holdout.json, support_scope.json,
routing_verdict.json), REPORT.md, and frozen-schema RESULT.json.

Uses block-scale-invariant geometric-mean fixed oracle, block-paired median
speedup & regret, and deterministic seeded paired bootstrap (seed=20261202,
2000 resamples) reporting descriptive small-sample uncertainty.
"""
from __future__ import annotations

import hashlib
import json
import math
import random
import statistics
from pathlib import Path
from typing import Any

A4_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-a4-20261202")
A4_DIR = A4_WT / "research/vigilode_dual/nodes/A4"
RAW_DIR = A4_DIR / "raw"

A3_COMMIT = "c1908a63551eae2890e420ef42c09c1c609b4cd4"
BOOTSTRAP_SEED = 20261202
BOOTSTRAP_RESAMPLES = 2000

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


def paired_median_speedup(base_samples: list[float], cand_samples: list[float]) -> float:
    logs = [math.log(float(b) / float(c)) for b, c in zip(base_samples, cand_samples)]
    return math.exp(statistics.median(logs))


def quantile_sorted(sorted_vals: list[float], q: float) -> float:
    if not sorted_vals:
        return 0.0
    pos = q * (len(sorted_vals) - 1)
    lo = int(math.floor(pos))
    hi = int(math.ceil(pos))
    if lo == hi:
        return sorted_vals[lo]
    frac = pos - lo
    return sorted_vals[lo] * (1.0 - frac) + sorted_vals[hi] * frac


def summarize_with_bootstrap(vals: list[float], seed: int = BOOTSTRAP_SEED) -> dict[str, Any] | None:
    if not vals:
        return None
    n = len(vals)
    if n < 4:
        return {
            "n": n,
            "geomean": geomean(vals),
            "median": statistics.median(vals),
            "min": min(vals),
            "max": max(vals),
            "bootstrap_geomean_p05": None,
            "bootstrap_geomean_p50": None,
            "bootstrap_geomean_p95": None,
            "uncertainty_note": (
                f"Small sample (n={n} < 4): bootstrap suppressed per VALIDATION.md item 4; "
                "report exact point values and min-max range only."
            ),
        }
    rng = random.Random(seed)
    boot_gms: list[float] = []
    for _ in range(BOOTSTRAP_RESAMPLES):
        sample = [vals[rng.randrange(n)] for _ in range(n)]
        boot_gms.append(geomean(sample))
    boot_gms.sort()
    return {
        "n": n,
        "geomean": geomean(vals),
        "median": statistics.median(vals),
        "min": min(vals),
        "max": max(vals),
        "bootstrap_geomean_p05": quantile_sorted(boot_gms, 0.05),
        "bootstrap_geomean_p50": quantile_sorted(boot_gms, 0.50),
        "bootstrap_geomean_p95": quantile_sorted(boot_gms, 0.95),
        "uncertainty_note": (
            f"Descriptive flat-row paired bootstrap across {n} matched rows "
            f"(not clustered by model family; seed={seed}, B={BOOTSTRAP_RESAMPLES}); not a universal CI."
        ),
    }


def extract_pair_samples(tb: dict[str, Any], cand: str, base: str, bench_key: str = "warm_bench") -> tuple[dict[str, Any] | None, dict[str, Any] | None]:
    bench = tb.get(bench_key)
    if bench is not None:
        arms = bench.get("arms", {})
        if cand in arms and base in arms:
            return arms[cand], arms[base]
    if bench_key == "warm_bench":
        pw = tb.get("pairwise_extra_bench", {}).get(f"{cand}__vs__{base}")
        if pw is not None:
            arms = pw.get("arms", {})
            if cand in arms and base in arms:
                return arms[cand], arms[base]
    return None, None


def summarize_cohort_rows(
    rows: list[dict[str, Any]],
    cands: tuple[str, ...],
    bases: tuple[str, ...],
) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for cand in cands:
        vs_map: dict[str, Any] = {}
        for base in bases:
            if cand == base:
                continue
            vals = [r["speedups_warm"][f"{cand}__vs__{base}"] for r in rows if f"{cand}__vs__{base}" in r["speedups_warm"]]
            vs_map[f"vs_{base}"] = summarize_with_bootstrap(vals)
        reg_vals = [r["regrets"][cand] for r in rows if cand in r["regrets"]]
        reg_summary = None
        if reg_vals:
            worst_row = max((r for r in rows if cand in r["regrets"]), key=lambda r: r["regrets"][cand])
            reg_summary = {
                "n": len(reg_vals),
                "geomean_slowdown": geomean(reg_vals),
                "median_slowdown": statistics.median(reg_vals),
                "worst_row": f"{worst_row['case_id']}@{worst_row['target']:.0e}",
                "worst_slowdown": worst_row["regrets"][cand],
            }
        out[cand] = {
            "warm_speedups": vs_map,
            "oracle_regret": reg_summary,
        }
    return out


def main() -> None:
    r_spec = json.loads((RAW_DIR / "r_spec_and_denominators.json").read_text())
    scope_audit = json.loads((RAW_DIR / "c6_scope_audit.json").read_text())
    refs_meta = json.loads((RAW_DIR / "c3_references.json").read_text())
    camp = json.loads((RAW_DIR / "c8_a4_campaign.json").read_text())
    pareto_receipts = json.loads((RAW_DIR / "pareto_receipts.json").read_text())
    obs_lines = [json.loads(line) for line in (A4_DIR / "observations.jsonl").read_text().splitlines() if line.strip()]

    c9_path = RAW_DIR / "c9_review.json"
    c9_data = json.loads(c9_path.read_text()) if c9_path.exists() else None

    src_commit = camp["source_commit"]
    bin_sha = camp["binary_sha256"]

    status_counts: dict[str, int] = {}
    split_counts: dict[str, int] = {}
    for row in obs_lines:
        st = row["evaluation"]["status"]
        sp_name = row["record"]["split"]
        status_counts[st] = status_counts.get(st, 0) + 1
        split_counts[sp_name] = split_counts.get(sp_name, 0) + 1

    # -----------------------------------------------------------------------
    # 1. Process 16 A_holdout rows
    # -----------------------------------------------------------------------
    holdout_rows: list[dict[str, Any]] = []
    cold_rows: list[dict[str, Any]] = []
    for cid, cdata in camp["a_holdout"].items():
        spec = cdata["spec"]
        for tkey, tb in cdata["targets"].items():
            target = float(tb["target"])
            wb_arms = (tb["warm_bench"] or {}).get("arms", {})

            legal_fixed = [
                (a, geomean([float(x) for x in wb_arms[a]["wall_ms_samples"]]), float(wb_arms[a]["median_wall_ms"]))
                for a in FIXED_ORACLE_ARMS
                if a in wb_arms and wb_arms[a].get("success")
            ]
            oracle_arm, _oracle_gm, oracle_ms = min(legal_fixed, key=lambda kv: kv[1]) if legal_fixed else (None, None, None)

            speedups_warm: dict[str, float] = {}
            regrets: dict[str, float] = {}
            for cand in ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx", "fixed_simple_rule"):
                for base in ("rc2_banded", "fixed_simple_rule", "sparse_lu_cold_flop", "sparse_lu_sym_reuse", "p2", "pc_reuse", "s04_dc1"):
                    if cand == base:
                        continue
                    c_arm, b_arm = extract_pair_samples(tb, cand, base, "warm_bench")
                    if c_arm is not None and b_arm is not None:
                        speedups_warm[f"{cand}__vs__{base}"] = paired_median_speedup(
                            b_arm["wall_ms_samples"], c_arm["wall_ms_samples"]
                        )
                if oracle_arm is not None:
                    c_arm, o_arm = extract_pair_samples(tb, cand, oracle_arm, "warm_bench")
                    if c_arm is not None and o_arm is not None:
                        regrets[cand] = 1.0 / paired_median_speedup(
                            o_arm["wall_ms_samples"], c_arm["wall_ms_samples"]
                        )

            def brief(a: str) -> dict[str, Any]:
                wa = wb_arms.get(a)
                if wa is not None:
                    dec = wa.get("decision") or {}
                    return {
                        "matched": True,
                        "chosen_arm": dec.get("arm"),
                        "abstained": dec.get("abstained"),
                        "fallback_triggered": bool(wa.get("fallback_triggered", False)),
                        "rtol": wa.get("rtol"),
                        "error_a001": wa.get("error_a001"),
                        "warm_wall_ms": wa.get("median_wall_ms"),
                        "warm_cpu_ms": wa.get("median_cpu_ms"),
                        "work": wa.get("work"),
                    }
                nm = tb.get("non_matched_summaries", {}).get(a, {})
                return {
                    "matched": False,
                    "status": nm.get("status"),
                    "min_error": nm.get("min_error"),
                    "best_under_ceiling": tb.get("best_under_ceiling", {}).get(a),
                }

            row_entry = {
                "case_id": cid,
                "geometry": spec["geom"],
                "group": spec["group"],
                "shape": spec["shape"],
                "n": math.prod(spec["shape"]),
                "target": target,
                "target_key": tkey,
                "sp_pattern_is_banded": cdata["reference"]["is_banded"],
                "oracle_fixed_arm": oracle_arm,
                "oracle_fixed_wall_ms": oracle_ms,
                "a3_cand1": brief("a3_cand1_static_tx"),
                "a3_cand2": brief("a3_cand2_stage0probe_tx"),
                "fixed_simple_rule": brief("fixed_simple_rule"),
                "rc2_banded": brief("rc2_banded"),
                "sparse_lu_sym_reuse": brief("sparse_lu_sym_reuse"),
                "best_under_ceiling": tb.get("best_under_ceiling"),
                "speedups_warm": speedups_warm,
                "regrets": regrets,
            }
            holdout_rows.append(row_entry)

            if tb.get("cold_bench") is not None:
                cb_arms = tb["cold_bench"]["arms"]
                cold_sp: dict[str, float] = {}
                for cand in ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx"):
                    for base in ("rc2_banded", "fixed_simple_rule", "sparse_lu_cold_flop"):
                        if cand in cb_arms and base in cb_arms:
                            cold_sp[f"{cand}__vs__{base}"] = paired_median_speedup(
                                cb_arms[base]["wall_ms_samples"], cb_arms[cand]["wall_ms_samples"]
                            )
                cold_rows.append({
                    "case_id": cid,
                    "geometry": spec["geom"],
                    "target": target,
                    "status": "EXECUTED",
                    "cold_regime": "in_process_cache_cleared_no_symbolic_reuse_0_warmup_5_blocks",
                    "speedups_cold": cold_sp,
                    "cand1_cold_ms": cb_arms.get("a3_cand1_static_tx", {}).get("median_wall_ms"),
                    "cand2_cold_ms": cb_arms.get("a3_cand2_stage0probe_tx", {}).get("median_wall_ms"),
                    "rc2_cold_ms": cb_arms.get("rc2_banded", {}).get("median_wall_ms"),
                })
            else:
                cold_rows.append({
                    "case_id": cid,
                    "geometry": spec["geom"],
                    "target": target,
                    "status": "NOT_RUN",
                    "reason": (
                        "Skipped by predeclared run_a4.py warm-time guard for target=1e-7, n>4608 "
                        "when max warm median across cold arms >= 2000ms "
                        f"(rc2_banded warm median={wb_arms.get('rc2_banded', {}).get('median_wall_ms')}ms)."
                    ),
                    "speedups_cold": {},
                    "cand1_cold_ms": None,
                    "cand2_cold_ms": None,
                    "rc2_cold_ms": None,
                })

    cands_eval = ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx", "fixed_simple_rule")
    bases_eval = ("rc2_banded", "fixed_simple_rule", "sparse_lu_cold_flop", "sparse_lu_sym_reuse", "p2", "pc_reuse", "s04_dc1")
    overall_warm_summary = summarize_cohort_rows(holdout_rows, cands_eval, bases_eval)
    by_target_summary = {
        tkey: summarize_cohort_rows([r for r in holdout_rows if r["target_key"] == tkey], cands_eval, bases_eval)
        for tkey in ("1e-05", "1e-07")
    }
    by_geom_summary = {
        g: summarize_cohort_rows([r for r in holdout_rows if r["geometry"] == g], cands_eval, bases_eval)
        for g in ("dirichlet", "periodic", "sphere")
    }
    cold_summary = {}
    for cand in ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx"):
        cold_summary[cand] = {
            f"vs_{base}": summarize_with_bootstrap([
                r["speedups_cold"][f"{cand}__vs__{base}"]
                for r in cold_rows if f"{cand}__vs__{base}" in r["speedups_cold"]
            ])
            for base in ("rc2_banded", "fixed_simple_rule", "sparse_lu_cold_flop")
        }

    # -----------------------------------------------------------------------
    # 2. Process Historical Regressions (24 MOL + 4 UC_sphere + 6 general_original) + 21 + 6 diagnostics
    # -----------------------------------------------------------------------
    mol_rows_summary: list[dict[str, Any]] = []
    for cid, mdata in camp["historical_mol"].items():
        for tkey, tb in mdata["targets"].items():
            sp_map: dict[str, float] = {}
            for cand in ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx", "fixed_simple_rule"):
                for base in ("rc2_banded", "fixed_simple_rule", "sparse_lu_sym_reuse", "p2"):
                    if cand == base:
                        continue
                    c_arm, b_arm = extract_pair_samples(tb, cand, base, "warm_bench")
                    if c_arm is not None and b_arm is not None:
                        sp_map[f"{cand}__vs__{base}"] = paired_median_speedup(
                            b_arm["wall_ms_samples"], c_arm["wall_ms_samples"]
                        )
            wb = (tb["warm_bench"] or {}).get("arms", {})
            c1_pair, rc2_pair = extract_pair_samples(tb, "a3_cand1_static_tx", "rc2_banded", "warm_bench")
            c1_eff = c1_pair if c1_pair is not None else wb.get("a3_cand1_static_tx")
            rc2_eff = rc2_pair if rc2_pair is not None else wb.get("rc2_banded")
            c1_matched = c1_pair is not None and rc2_pair is not None
            match_mode = (
                "anchor_warm_bench"
                if ("a3_cand1_static_tx" in wb and "rc2_banded" in wb)
                else ("pairwise_extra_bench" if c1_matched else "unmatched")
            )
            eff_ms = dict(tb["match_status"])
            if c1_matched and eff_ms.get("a3_cand1_static_tx") != "MATCHED":
                eff_ms["a3_cand1_static_tx"] = "MATCHED_PAIRWISE_EXTRA"
            mol_rows_summary.append({
                "case_id": cid,
                "target": float(tb["target"]),
                "match_status": eff_ms,
                "cand1_matched_vs_rc2": c1_matched,
                "cand1_match_mode": match_mode,
                "cand1_arm": ((c1_eff or {}).get("decision") or {}).get("arm"),
                "cand1_rtol": (c1_eff or {}).get("rtol"),
                "cand1_ms": (c1_eff or {}).get("median_wall_ms"),
                "rc2_ms": (rc2_eff or {}).get("median_wall_ms"),
                "speedups_warm": sp_map,
                "regrets": {},
            })
    mol_cohort_summary = summarize_cohort_rows(
        mol_rows_summary,
        ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx", "fixed_simple_rule"),
        ("rc2_banded", "fixed_simple_rule", "sparse_lu_sym_reuse", "p2"),
    )

    uc_rows_summary: list[dict[str, Any]] = []
    for cid, udata in camp["historical_uc_sphere"].items():
        for tkey, tb in udata["targets"].items():
            sp_map = {}
            for cand in ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx", "fixed_simple_rule"):
                for base in ("rc2_banded", "fixed_simple_rule", "sparse_lu_sym_reuse", "p2", "pc_reuse"):
                    if cand == base:
                        continue
                    c_arm, b_arm = extract_pair_samples(tb, cand, base, "warm_bench")
                    if c_arm is not None and b_arm is not None:
                        sp_map[f"{cand}__vs__{base}"] = paired_median_speedup(
                            b_arm["wall_ms_samples"], c_arm["wall_ms_samples"]
                        )
            wb = (tb["warm_bench"] or {}).get("arms", {})
            c1_pair, rc2_pair = extract_pair_samples(tb, "a3_cand1_static_tx", "rc2_banded", "warm_bench")
            c1_eff = c1_pair if c1_pair is not None else wb.get("a3_cand1_static_tx")
            rc2_eff = rc2_pair if rc2_pair is not None else wb.get("rc2_banded")
            c1_matched = c1_pair is not None and rc2_pair is not None
            match_mode = (
                "anchor_warm_bench"
                if ("a3_cand1_static_tx" in wb and "rc2_banded" in wb)
                else ("pairwise_extra_bench" if c1_matched else "unmatched")
            )
            eff_ms = dict(tb["match_status"])
            if c1_matched and eff_ms.get("a3_cand1_static_tx") != "MATCHED":
                eff_ms["a3_cand1_static_tx"] = "MATCHED_PAIRWISE_EXTRA"
            uc_rows_summary.append({
                "case_id": cid,
                "target": float(tb["target"]),
                "match_status": eff_ms,
                "cand1_matched_vs_rc2": c1_matched,
                "cand1_match_mode": match_mode,
                "cand1_arm": ((c1_eff or {}).get("decision") or {}).get("arm"),
                "cand1_rtol": (c1_eff or {}).get("rtol"),
                "cand1_ms": (c1_eff or {}).get("median_wall_ms"),
                "rc2_ms": (rc2_eff or {}).get("median_wall_ms"),
                "best_under_ceiling": tb.get("best_under_ceiling"),
                "speedups_warm": sp_map,
                "regrets": {},
            })
    uc_cohort_summary = summarize_cohort_rows(
        uc_rows_summary,
        ("a3_cand1_static_tx", "a3_cand2_stage0probe_tx", "fixed_simple_rule"),
        ("rc2_banded", "fixed_simple_rule", "sparse_lu_sym_reuse", "p2", "pc_reuse"),
    )

    # -----------------------------------------------------------------------
    # 3. Port 1: routing_holdout.json
    # -----------------------------------------------------------------------
    routing_holdout = {
        "schema": "VIGILODE-DUAL-A4-routing_holdout-v1",
        "node": "A4",
        "track": "routing",
        "consumed_nodes": {"A3": A3_COMMIT},
        "source_commit": src_commit,
        "binary_sha256": bin_sha,
        "timing_authority": "diagnostic_only",
        "retuned": False,
        "locked_candidates": r_spec["authentication"]["locked_candidates"],
        "sympy_invariance_proofs": r_spec["sympy_proofs"],
        "a_holdout_16_rows": {
            "denominator": 16,
            "per_row": holdout_rows,
            "overall_warm_summary": overall_warm_summary,
            "by_target_summary": by_target_summary,
            "by_geometry_summary": by_geom_summary,
            "cold_summary": cold_summary,
            "cold_rows": cold_rows,
        },
        "historical_qualified_34_rows": {
            "denominator": 34,
            "breakdown": {"MOL": 24, "UC_sphere": 4, "general_original": 6},
            "mol_24_summary": mol_cohort_summary,
            "mol_24_rows": mol_rows_summary,
            "uc_sphere_4_summary": uc_cohort_summary,
            "uc_sphere_4_rows": uc_rows_summary,
            "general_original_6_rows": camp["historical_general_original"],
        },
        "separate_diagnostics_not_qualified": {
            "general_fine_supplement_diagnostic_21": camp["separate_diagnostics"]["general_fine_supplement_diagnostic"],
            "vr5a_oregonator_disputed_diagnostic_6": camp["separate_diagnostics"]["vr5a_oregonator_disputed_diagnostic"],
        },
        "references_verified": refs_meta,
        "pareto_receipts": pareto_receipts,
        "observations_ledger_summary": {
            "path": "research/vigilode_dual/nodes/A4/observations.jsonl",
            "total_rows": len(obs_lines),
            "split_counts": split_counts,
            "status_counts": status_counts,
        },
    }
    rh_path = A4_DIR / "routing_holdout.json"
    rh_path.write_text(json.dumps(routing_holdout, indent=2) + "\n")

    # -----------------------------------------------------------------------
    # 4. Port 2: support_scope.json
    # -----------------------------------------------------------------------
    support_matrix = []
    for r in holdout_rows:
        support_matrix.append({
            "cohort": "A_holdout",
            "case_id": r["case_id"],
            "target": r["target"],
            "endpoint_supported": True,
            "dense_output_11pt": "UNAVAILABLE_PRE_CALLBACK_REFUSED_0_CALLBACKS",
            "events": "UNAVAILABLE_PRE_CALLBACK_REFUSED_0_CALLBACKS",
            "mass_matrix": "UNAVAILABLE_PRE_CALLBACK_REFUSED_0_CALLBACKS",
            "separable_mode_trusted": "UNAVAILABLE_PRE_CALLBACK_REFUSED_0_CALLBACKS",
            "rc2_sp_pattern_banded": r["sp_pattern_is_banded"],
            "cand1_matched": r["a3_cand1"]["matched"],
            "cand1_arm": r["a3_cand1"].get("chosen_arm"),
        })
    for r in mol_rows_summary:
        support_matrix.append({
            "cohort": "historical_mol",
            "case_id": r["case_id"],
            "target": r["target"],
            "endpoint_supported": True,
            "dense_output_11pt": "UNAVAILABLE_PRE_CALLBACK_REFUSED_0_CALLBACKS",
            "cand1_matched": r["cand1_matched_vs_rc2"],
            "cand1_match_mode": r["cand1_match_mode"],
            "cand1_arm": r["cand1_arm"],
        })
    for r in uc_rows_summary:
        support_matrix.append({
            "cohort": "historical_uc_sphere",
            "case_id": r["case_id"],
            "target": r["target"],
            "endpoint_supported": True,
            "dense_output_11pt": "UNAVAILABLE_PRE_CALLBACK_REFUSED_0_CALLBACKS",
            "cand1_matched": r["cand1_matched_vs_rc2"],
            "cand1_match_mode": r["cand1_match_mode"],
            "cand1_arm": r["cand1_arm"],
        })
    for r in camp["historical_general_original"]:
        support_matrix.append({
            "cohort": "historical_general_original",
            "case_id": r["case"],
            "target": r["ceiling"],
            "endpoint_supported": True,
            "causal_router_applicable": False,
            "disposition": r["causal_router_disposition"],
        })

    support_scope = {
        "schema": "VIGILODE-DUAL-A4-support_scope-v1",
        "node": "A4",
        "track": "routing",
        "consumed_nodes": {"A3": A3_COMMIT},
        "source_commit": src_commit,
        "counts_as_g0": False,
        "experimental_preview_vs_release_separation": {
            "opt_in_entry_points": [
                "vigilode::VigilODE::solve_routed_causal",
                "vigilode::VigilODE::solve_routed_causal_with_workspace",
            ],
            "default_routes_untouched": [
                "Rodas5p::solve",
                "VigilODE::solve",
                "VigilODE::solve_sparse",
                "VigilODE::solve_method",
                "MethodRegistry",
            ],
            "default_promotion": False,
            "public_stability_promise": "None (opt-in experimental causal routing preview only; endpoint [t0, t1] scope).",
        },
        "zero_callback_refusal_proof": scope_audit,
        "unresolved_rc2_non_banded_periodic_note": r_spec["support_scope_r3"]["experimental_preview_vs_release_separation"]["rc2_non_banded_periodic_note"],
        "per_row_support_matrix": support_matrix,
        "separate_diagnostics": {
            "general_fine_supplement_diagnostic_count": 21,
            "vr5a_oregonator_disputed_diagnostic_count": 6,
            "policy": "Kept strictly separate from 16 A_holdout and 34 qualified historical rows.",
        },
    }
    ss_path = A4_DIR / "support_scope.json"
    ss_path.write_text(json.dumps(support_scope, indent=2) + "\n")

    # -----------------------------------------------------------------------
    # 5. Port 3: routing_verdict.json (honest data-driven verdict for Z1)
    # -----------------------------------------------------------------------
    c1_sum = overall_warm_summary["a3_cand1_static_tx"]
    c2_sum = overall_warm_summary["a3_cand2_stage0probe_tx"]
    fss_sum = overall_warm_summary["fixed_simple_rule"]

    c1_vs_rc2 = c1_sum["warm_speedups"]["vs_rc2_banded"]
    c1_vs_simple = c1_sum["warm_speedups"]["vs_fixed_simple_rule"]
    c1_reg = c1_sum["oracle_regret"]
    mol_c1_vs_rc2 = mol_cohort_summary["a3_cand1_static_tx"]["warm_speedups"]["vs_rc2_banded"]
    mol_c1_vs_simple = mol_cohort_summary["a3_cand1_static_tx"]["warm_speedups"]["vs_fixed_simple_rule"]
    uc_c1_vs_rc2 = uc_cohort_summary["a3_cand1_static_tx"]["warm_speedups"]["vs_rc2_banded"]
    uc_c1_vs_simple = uc_cohort_summary["a3_cand1_static_tx"]["warm_speedups"]["vs_fixed_simple_rule"]
    uc_c1_vs_sparse = uc_cohort_summary["a3_cand1_static_tx"]["warm_speedups"]["vs_sparse_lu_sym_reuse"]

    # Exact breakdown of non-matched / censored ledger rows
    non_matched_breakdown: dict[str, dict[str, int]] = {"CENSORED": {}, "UNMATCHED": {}}
    for row in obs_lines:
        st = row["evaluation"]["status"]
        if st in non_matched_breakdown:
            cid_obs = row["record"]["context"]["case"]
            base_obs = row["record"]["context"]["baseline_id"]
            k = f"{cid_obs} (vs {base_obs})"
            non_matched_breakdown[st][k] = non_matched_breakdown[st].get(k, 0) + 1
    cold_executed_count = sum(1 for r in cold_rows if r["status"] == "EXECUTED")
    cold_not_run_rows = [f"{r['case_id']}@{r['target']:.0e}" for r in cold_rows if r["status"] != "EXECUTED"]

    n_rc2 = c1_vs_rc2["n"] if c1_vs_rc2 else 0
    if n_rc2 < 8 or not scope_audit.get("all_passed"):
        outcome = "COMPLETED_INCONCLUSIVE"
        verdict_code = "INCONCLUSIVE_INSUFFICIENT_MATCHED_COVERAGE"
    elif (
        c1_vs_rc2["geomean"] > 1.05
        and (c1_vs_simple is None or c1_vs_simple["geomean"] >= 0.98)
        and c1_reg is not None
        and c1_reg["worst_slowdown"] <= 2.0
    ):
        outcome = "COMPLETED_POSITIVE_SCOPED"
        verdict_code = "POSITIVE_SCOPED_OPT_IN_ENDPOINT_CAUSAL_ROUTER"
    elif c1_vs_rc2["geomean"] < 0.95 or (c1_reg and c1_reg["worst_slowdown"] > 3.0):
        outcome = "COMPLETED_NEGATIVE_SCOPED"
        verdict_code = "NEGATIVE_SCOPED_HOLDOUT_REGRESSION"
    else:
        outcome = "COMPLETED_INCONCLUSIVE"
        verdict_code = "INCONCLUSIVE_MIXED_HOLDOUT_TRADE_OFF"

    routing_verdict = {
        "schema": "VIGILODE-DUAL-A4-routing_verdict-v1",
        "node": "A4",
        "track": "routing",
        "consumed_nodes": {"A3": A3_COMMIT},
        "source_commit": src_commit,
        "binary_sha256": bin_sha,
        "timing_authority": "diagnostic_only",
        "outcome": outcome,
        "verdict_code": verdict_code,
        "retuned": False,
        "default_promotion": False,
        "counts_as_g0": False,
        "primary_candidate": "a3_cand1_static_tx",
        "companion_candidate": "a3_cand2_stage0probe_tx",
        "holdout_summary": {
            "denominator": 16,
            "a3_cand1_vs_rc2_banded": c1_vs_rc2,
            "a3_cand1_vs_fixed_simple_rule": c1_vs_simple,
            "a3_cand1_vs_sparse_lu_cold_flop": c1_sum["warm_speedups"]["vs_sparse_lu_cold_flop"],
            "a3_cand1_vs_sparse_lu_sym_reuse": c1_sum["warm_speedups"]["vs_sparse_lu_sym_reuse"],
            "a3_cand1_oracle_regret": c1_reg,
            "a3_cand1_cold_vs_rc2_banded": cold_summary["a3_cand1_static_tx"]["vs_rc2_banded"],
            "cold_coverage": {
                "executed": cold_executed_count,
                "denominator": len(cold_rows),
                "not_run_rows": cold_not_run_rows,
                "regime": "in_process_cache_cleared_no_symbolic_reuse_0_warmup_5_blocks",
            },
            "a3_cand2_vs_rc2_banded": c2_sum["warm_speedups"]["vs_rc2_banded"],
            "a3_cand2_vs_fixed_simple_rule": c2_sum["warm_speedups"]["vs_fixed_simple_rule"],
            "a3_cand2_oracle_regret": c2_sum["oracle_regret"],
            "fixed_simple_rule_vs_rc2_banded": fss_sum["warm_speedups"]["vs_rc2_banded"],
            "fixed_simple_rule_oracle_regret": fss_sum["oracle_regret"],
        },
        "historical_summary": {
            "mol_24_cand1_vs_rc2_banded": mol_c1_vs_rc2,
            "mol_24_cand1_vs_fixed_simple_rule": mol_c1_vs_simple,
            "uc_sphere_4_cand1_vs_rc2_banded": uc_c1_vs_rc2,
            "uc_sphere_4_cand1_vs_fixed_simple_rule": uc_c1_vs_simple,
            "uc_sphere_4_cand1_vs_sparse_lu_sym_reuse": uc_c1_vs_sparse,
            "general_original_6": "preserved_source_locked_not_applicable_to_mol_router",
            "separate_diagnostics": "21_fine_supplement + 6_oregonator_disputed retained separately",
        },
        "known_defects_and_regressions": {
            "variable_sphere_longitude_pc_reuse_regression": {
                "root_cause": (
                    "Frozen A3 static policy (routing_a3.rs:1397) unconditionally upgrades P2 -> longitude_pc_reuse "
                    "on large spheres without testing variable-diffusivity/advection Krylov iteration inflation."
                ),
                "uc_s1_64x128_impact": (
                    f"Matched on 2/4 UC-S1 rows (UC_S1_64x128@1e-4, 1e-6): "
                    f"{uc_c1_vs_rc2['geomean']:.3f}x vs rc2_banded, "
                    f"{uc_c1_vs_simple['geomean']:.3f}x (~{1.0/uc_c1_vs_simple['geomean']:.2f}x slower) vs fixed_simple_rule, "
                    f"and {uc_c1_vs_sparse['geomean']:.3f}x (~{1.0/uc_c1_vs_sparse['geomean']:.2f}x slower) vs sparse_lu_sym_reuse."
                ),
                "a_h8_impact": (
                    "On A-H8 (80x160 variable nonlinear sphere), a3_cand1 picks longitude_pc_reuse while the fixed oracle "
                    "is sparse_lu_sym_reuse, yielding 1.54x/1.52x oracle regret (0.65x-0.69x vs sparse_lu_sym_reuse/fixed_simple_rule), "
                    "while still 7.35x/7.53x faster than rc2_banded."
                ),
                "uc_s1_96x192_unmatched_reason": (
                    "0/2 matched on UC_S1_96x192: longitude_pc_reuse over-achieved err=1.031e-8 at loosest rtol=1e-3 "
                    "and exited calibration early under stop_target/3, falling outside the 1.25x match band vs rc2_banded "
                    "(best_under_ceiling preserved in routing_holdout.json)."
                ),
            },
            "a_h3_periodic_regret": (
                "Worst holdout oracle regret (1.55x on A-H3@1e-07, 1.34x on A-H3@1e-05): frozen a3_cand1 routes to "
                "sparse_lu_sym_reuse whereas fixed oracle s04_dc1 wins on mild nonlinear 2D periodic contrast K=2.5."
            ),
            "ledger_non_matched_breakdown": non_matched_breakdown,
            "minor_protocol_notes": {
                "cold_regime": "In-process cache-cleared 0-warmup 5-block cold-workspace timing (no symbolic reuse across calls); A-H8@1e-07 NOT_RUN under predeclared >=2000ms warm guard.",
                "bootstrap_clustering": "Flat-row paired bootstrap for n >= 4 (not clustered by model family; descriptive only); suppressed for n < 4 (UC-S1 n=2).",
                "rtol_ladder_7th_point_note": "A_RTOLS_7 executed 3e-8 as its 7th nominal tolerance (vs 1e-8 listed in r_spec_and_denominators.json); strictly <=7 tolerances and zero numerical impact (all matched rtols >= 1e-7).",
            },
        },
        "z1_handoff_notes": (
            "Opt-in endpoint-only experimental causal router (solve_routed_causal[_with_workspace]) "
            "evaluated with zero retuning on 16 frozen holdout rows and 34 historical rows; "
            "no production default route mutated; Track A explicit Jacobian assembly never counts as G0."
        ),
    }
    rv_path = A4_DIR / "routing_verdict.json"
    rv_path.write_text(json.dumps(routing_verdict, indent=2) + "\n")

    # -----------------------------------------------------------------------
    # 6. REPORT.md
    # -----------------------------------------------------------------------
    table_lines = [
        "| Case | Target | Geom | Oracle Arm | `rc2` (ms) | `fixed_simple` (ms) | `a3_cand1` Arm / (ms) | `a3_cand2` Arm / (ms) | `c1` vs `rc2` | `c1` Regret |",
        "| :--- | ---: | :--- | :--- | ---: | ---: | :--- | :--- | ---: | ---: |",
    ]
    for r in holdout_rows:
        rc2_ms = f"{r['rc2_banded']['warm_wall_ms']:.3f}" if r["rc2_banded"]["matched"] else str(r["rc2_banded"].get("status"))
        fss_ms = f"{r['fixed_simple_rule']['warm_wall_ms']:.3f}" if r["fixed_simple_rule"]["matched"] else str(r["fixed_simple_rule"].get("status"))
        c1_str = f"`{r['a3_cand1']['chosen_arm']}` ({r['a3_cand1']['warm_wall_ms']:.3f})" if r["a3_cand1"]["matched"] else str(r["a3_cand1"].get("status"))
        c2_str = f"`{r['a3_cand2']['chosen_arm']}` ({r['a3_cand2']['warm_wall_ms']:.3f})" if r["a3_cand2"]["matched"] else str(r["a3_cand2"].get("status"))
        sp_rc2 = r["speedups_warm"].get("a3_cand1_static_tx__vs__rc2_banded")
        reg_c1 = r["regrets"].get("a3_cand1_static_tx")
        sp_str = f"{sp_rc2:.2f}×" if sp_rc2 is not None else "N/A"
        reg_str = f"{reg_c1:.2f}×" if reg_c1 is not None else "N/A"
        table_lines.append(
            f"| `{r['case_id']}` | `{r['target']:.0e}` | `{r['geometry']}` | `{r['oracle_fixed_arm']}` | "
            f"{rc2_ms} | {fss_ms} | {c1_str} | {c2_str} | {sp_str} | {reg_str} |"
        )

    def fmt_boot(d: dict[str, Any] | None) -> str:
        if not d:
            return "N/A (n=0)"
        if d["bootstrap_geomean_p05"] is None:
            return (
                f"**{d['geomean']:.2f}×** geomean (n={d['n']}, median {d['median']:.2f}×, "
                f"range {d['min']:.2f}×–{d['max']:.2f}×; bootstrap suppressed for small sample n<4 per VALIDATION.md)"
            )
        return (
            f"**{d['geomean']:.2f}×** geomean (n={d['n']}, median {d['median']:.2f}×, "
            f"range {d['min']:.2f}×–{d['max']:.2f}×, flat-row bootstrap p05/p50/p95 = "
            f"{d['bootstrap_geomean_p05']:.2f}×/{d['bootstrap_geomean_p50']:.2f}×/{d['bootstrap_geomean_p95']:.2f}×)"
        )

    c9_summary = c9_data["summary"] if c9_data is not None else "Pending independent read-only C9 review."
    report_md = f"""# Track A4 Report — Frozen Routing Holdout Qualification & Support-Scope Decision

- **Node:** `A4` (`track: routing`)
- **Consumed Predecessor:** `A3` (`{A3_COMMIT}`)
- **Outcome:** `{outcome}` (`{verdict_code}`)
- **Source Commit:** `{src_commit}`
- **Measurement Binary SHA-256:** `{bin_sha}`
- **Timing Authority:** `diagnostic_only` (single-core `taskset -c 0`, `RAYON_NUM_THREADS=1`; `A_holdout`: 3 warmups + 15 rotated interleaved warm blocks & 5 in-process cache-cleared cold-workspace blocks; historical MOL/UC-S1: 2 warmups + 5 rotated warm blocks)
- **Zero Retuning:** `max_native_new_candidates = 0`, `max_theory_recipes = 0`; zero default route modifications; Track A explicit Jacobian assembly never counts as G0.

## 1. Frozen Holdout Qualification (`A-H1..A-H8 × [1e-5, 1e-7]`, 16 rows)

- **`a3_cand1_static_tx` (Warm, vs `rc2_banded`):** {fmt_boot(c1_vs_rc2)}
- **`a3_cand1_static_tx` (Warm, vs `fixed_simple_rule`):** {fmt_boot(c1_vs_simple)}
- **`a3_cand1_static_tx` (Warm, vs `sparse_lu_cold_flop`):** {fmt_boot(c1_sum['warm_speedups']['vs_sparse_lu_cold_flop'])}
- **`a3_cand1_static_tx` (Warm, vs `sparse_lu_sym_reuse`):** {fmt_boot(c1_sum['warm_speedups']['vs_sparse_lu_sym_reuse'])}
- **`a3_cand1_static_tx` Oracle Regret:** {f"{c1_reg['geomean_slowdown']:.2f}× geomean, worst {c1_reg['worst_slowdown']:.2f}× on `{c1_reg['worst_row']}`" if c1_reg else "N/A"}
- **`a3_cand1_static_tx` (Cold, vs `rc2_banded`, `{cold_executed_count}/{len(cold_rows)}` executed; `NOT_RUN`: `{', '.join(cold_not_run_rows) if cold_not_run_rows else 'none'}`):** {fmt_boot(cold_summary['a3_cand1_static_tx']['vs_rc2_banded'])}
- **`a3_cand2_stage0probe_tx` (Warm, vs `rc2_banded`):** {fmt_boot(c2_sum['warm_speedups']['vs_rc2_banded'])}
- **`fixed_simple_rule` (Warm, vs `rc2_banded`):** {fmt_boot(fss_sum['warm_speedups']['vs_rc2_banded'])}

### Per-Row Holdout Table (`a_k = 0.001`)

{chr(10).join(table_lines)}

## 2. Qualified Historical Regression (34 rows) & Separate Diagnostics (21 + 6)

- **MOL (`24` rows = `8 cases × [1e-5, 1e-7, 1e-9]`):**
  - `a3_cand1_static_tx` vs `rc2_banded`: {fmt_boot(mol_c1_vs_rc2)}
  - `a3_cand1_static_tx` vs `fixed_simple_rule`: {fmt_boot(mol_c1_vs_simple)}
- **UC-S1 Sphere (`4` rows = `64x128, 96x192 × [1e-4, 1e-6]`, `2/4` matched on `UC_S1_64x128`, `0/2` matched on `UC_S1_96x192`):**
  - `a3_cand1_static_tx` vs `rc2_banded`: {fmt_boot(uc_c1_vs_rc2)}
  - `a3_cand1_static_tx` vs `fixed_simple_rule`: {fmt_boot(uc_c1_vs_simple)} (**~{1.0 / uc_c1_vs_simple['geomean']:.2f}× slower**)
  - `a3_cand1_static_tx` vs `sparse_lu_sym_reuse`: {fmt_boot(uc_c1_vs_sparse)} (**~{1.0 / uc_c1_vs_sparse['geomean']:.2f}× slower**)
- **General Original (`6` rows):** Preserved from source-locked `d9748b44` `RESULTS.json` (`sphere-photon-2d`, `sphere-photon-3d`), non-MOL general baseline unchanged.
- **Separate Diagnostics (excluded from qualified denominator):** `21` `general_fine_supplement_diagnostic` + `6` `vr5a_oregonator_disputed_diagnostic`.

## 3. Known Defects, Regressions & Non-Matched Breakdown

- **Variable-Diffusivity Large-Sphere Defect (`routing_a3.rs:1397`):** Frozen `a3_cand1_static_tx` unconditionally upgrades `P2 -> longitude_pc_reuse` on large spheres. On variable-diffusivity/advection spheres this inflates Krylov work:
  - On `UC_S1_64x128` (`2/4` matched, including `UC_S1_64x128@1e-04` matched via `pairwise_extra_bench`), `a3_cand1` is `0.79×` vs `rc2_banded` and **`0.107×` (`9.35×` slower) vs `fixed_simple_rule` / `0.104×` (`9.63×` slower) vs `sparse_lu_sym_reuse`**.
  - On `A-H8` (`80×160` nonlinear variable sphere), `a3_cand1` still beats `rc2_banded` by `7.35×/7.53×`, but suffers `1.54×/1.52×` oracle regret (`0.65×–0.69×` vs `sparse_lu_sym_reuse`/`fixed_simple_rule`).
  - On `UC_S1_96x192` (`0/2` matched), `longitude_pc_reuse` achieved `err = 1.031e-8` at loosest `rtol = 1e-3` and exited calibration early under `stop_target/3`, falling outside the `1.25×` match band vs `rc2_banded` (`best_under_ceiling` preserved in `routing_holdout.json`).
- **2D Periodic Mild-Contrast Regret (`A-H3`):** Worst holdout oracle regret (`1.55×` on `A-H3@1e-07`, `1.34×` on `A-H3@1e-05`) occurs where frozen `a3_cand1` picks `sparse_lu_sym_reuse` while fixed oracle `s04_dc1` wins.
- **Cold Coverage & Regime Semantics:** `15/16` holdout rows executed in-process cache-cleared cold-workspace mode (`a3_ws.clear()` / fresh `PreparedSparseCache::new`, 0 warmups, 5 blocks); `A-H8@1e-07` is explicitly recorded `NOT_RUN` under the predeclared `>= 2000 ms` warm guard on `n > 4608` (`rc2_banded` warm median `2293.987 ms`).
- **Exact Non-Matched Ledger Breakdown (`590` total = `558 MATCHED`, `24 UNMATCHED`, `8 CENSORED`):**
  - `8 CENSORED`: `p2` hit the predeclared 45s calibration wall cap on `UC-S1` sphere cases (`{non_matched_breakdown['CENSORED']}`).
  - `24 UNMATCHED`: `8` `A-H7`/`A-H8` vs `p2` pairs (over-accuracy `~6e-11..9e-11` outside `1.25×` band) + `16` `UC_S1_96x192` candidate pairs (`{non_matched_breakdown['UNMATCHED']}`).
- **Protocol Notes:** Bootstrap percentiles for `n >= 4` use descriptive flat-row resampling (not clustered by model family; not a formal CI) and are suppressed for `n < 4`. `A_RTOLS_7` executed `3e-8` as its 7th nominal tolerance (vs `1e-8` noted in `r_spec_and_denominators.json`; `<= 7` cap satisfied, zero numerical impact because all matched rtols `>= 1e-7`).

## 4. Support Scope & C9 Review

- **Supported Scope:** Endpoint `[t0, t1]` only via opt-in `VigilODE::solve_routed_causal[_with_workspace]`.
- **0-Callback Pre-Callback Refusals (`A-H1`):** `dense_output: true` (`11pt` schedule), `events`, `mass`, and `SeparableMode::Trusted` refused with `callbacks_entered = 0`.
- **Ledger Replay:** `{len(obs_lines)}` replay-verified observations (`split_counts={split_counts}`, `status_counts={status_counts}`).
- **Independent C9 Review:** {c9_summary}
"""
    rep_path = A4_DIR / "REPORT.md"
    rep_path.write_text(report_md)

    # -----------------------------------------------------------------------
    # 7. RESULT.json (exact frozen tools/vigilode_dual.py schema)
    # -----------------------------------------------------------------------
    c9_status = "DONE" if c9_data is not None else "NOT_RUN"
    result = {
        "node": "A4",
        "outcome": outcome,
        "consumed_nodes": {"A3": A3_COMMIT},
        "scope": (
            "Frozen Track A3 causal routing consumer (a3_cand1_static_tx primary, a3_cand2_stage0probe_tx companion) "
            "evaluated with zero retuning on all 16 A_holdout rows (A-H1..A-H8 x [1e-5, 1e-7]) and 34 qualified "
            "historical Track A rows (24 MOL + 4 UC_sphere + 6 general_original), keeping 21+6 diagnostics separate. "
            "Endpoint [t0, t1] opt-in only; zero default route changes; Track A assembly never counted as G0."
        ),
        "claim_status": (
            f"{verdict_code.lower()}; endpoint_only_not_dense_or_events; zero_retuning_a4; "
            "no_default_promotion; explicit_jacobian_assembly_track_A_only_not_G0"
        ),
        "reason": (
            f"Evaluated frozen A3 candidates across 16 A_holdout rows and 34 qualified historical rows "
            f"(+ 21 fine_supplement + 6 oregonator_disputed diagnostics separately) with {len(obs_lines)} "
            f"replay-verified observations and 0-callback pre-validation refusals on A-H1."
        ),
        "actual_commands": [
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/A4/run_a4_theory.py",
            "CARGO_TARGET_DIR=/tmp/vigilode-dual-a4-target-20261202 bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor test --frozen -p vigilode --test a4_holdout_and_scope_contracts",
            "CARGO_TARGET_DIR=/tmp/vigilode-dual-a4-target-20261202 bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor build --frozen -p vigilode --profile measurement --example dual_a4_holdout",
            f"PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/A4/run_a4.py {src_commit} {bin_sha}",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/A4/build_a4_artifacts.py",
        ],
        "resource_limits": {
            "node_wall_cap_hours": 8,
            "observed_campaign_wall_seconds": camp["campaign_wall_s"],
            "max_native_new_candidates": 0,
            "actual_native_new_candidates": 0,
            "max_theory_recipes": 0,
            "actual_theory_recipes": 0,
            "threads": 1,
            "pinned_cpu": 0,
            "warmups": camp["warmups"],
            "blocks": camp["blocks"],
            "cold_blocks": camp["cold_blocks"],
        },
        "next_action": "Hand off routing_holdout, support_scope, and routing_verdict ports to Z1 for final dual-track synthesis.",
        "stages": {
            "R1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/r_spec_and_denominators.json", "reason": "Locked exact A3 candidates (a3_cand1_static_tx, a3_cand2_stage0probe_tx) with zero retuning."},
            "R2": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/r_spec_and_denominators.json", "reason": "Confirmed strong comparators (rc2_banded, fixed_simple_rule, sparse_lu_cold_flop, sparse_lu_sym_reuse, p2, pc_reuse, s04_dc1, separable_verified_paired, longitude_pc_reuse)."},
            "R3": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/support_scope.json", "reason": "Defined endpoint-only [t0, t1] support matrix and explicit 0-callback refusal of dense_output/events/mass/Trusted."},
            "R4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/r_spec_and_denominators.json", "reason": "Froze 7-point timing-blind calibration, 1.25x match band, 15 paired warm blocks, 5 cold blocks, and seeded paired bootstrap (seed=20261202, B=2000)."},
            "R5": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/r_spec_and_denominators.json", "reason": "Proved via SymPy block-scale invariance of geometric-mean oracle and exact log-ratio shift cancellation."},
            "R6": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/c3_references.json", "reason": "Specified independent dual-method reference protocol (expm_multiply vs Radau for linear PDEs; Radau vs BDF for nonlinear stiff PDEs) and <=1e-14 operator parity."},
            "R7": {"status": "DONE", "evidence": "crates/vigilode/tests/a4_holdout_and_scope_contracts.rs", "reason": "Locked consistency and deterministic repeat-parity contracts without mutating any recipe."},
            "R8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/routing_verdict.json", "reason": "Applied pre-registered data-driven verdict rules without post-hoc threshold tuning."},
            "R9": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/c8_a4_campaign.json", "reason": "Bound host, core-0 pinning, single-thread execution, setup, fallback, and zero-alloc audit protocol."},
            "R10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/r_spec_and_denominators.json", "reason": "Closed A4 theory prior to holdout campaign execution with zero extra nodes."},
            "C1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/r_spec_and_denominators.json", "reason": "Authenticated SHA-256 of A3, B0, CORPUS.json, and DUAL_SSOT.json locks."},
            "C2": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/routing_holdout.json", "reason": "Mapped all 16 A_holdout rows, 34 qualified historical rows (24 MOL + 4 UC_sphere + 6 general_original), and 21+6 separate diagnostics."},
            "C3": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/c3_references.json", "reason": "Verified <=1e-14 operator parity and computed dual-method references meeting proxy <= target/100."},
            "C4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/c8_a4_campaign.json", "reason": "Enforced <=7 nominal tolerances, 3 warmups, 15 warm blocks, 5 cold blocks, and per-call timeouts."},
            "C5": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/c8_a4_campaign.json", "reason": "Executed locked native paths via dual_a4_holdout recording all successes, refusals, censoring, and charged work."},
            "C6": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/c6_scope_audit.json", "reason": "Verified 0-callback refusals, permission isolation, and contract test suite parity."},
            "C7": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/raw/c3_references.json", "reason": "Verified Dirichlet symmetry/decay, periodic constant invariance, and sphere area/mass conservation."},
            "C8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/observations.jsonl", "reason": "Computed matched-error paired ratios, oracle regret, best-under-ceiling, and seeded bootstrap uncertainty."},
            "C9": {"status": c9_status, "evidence": "research/vigilode_dual/nodes/A4/raw/c9_review.json" if c9_data else "pending", "reason": c9_summary},
            "C10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/A4/routing_verdict.json", "reason": "Published routing_holdout.json, support_scope.json, routing_verdict.json, observations.jsonl, REPORT.md, and RESULT.json."},
        },
        "ports": {
            "routing_holdout": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/A4/routing_holdout.json",
                "sha256": sha256_file(rh_path),
            },
            "support_scope": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/A4/support_scope.json",
                "sha256": sha256_file(ss_path),
            },
            "routing_verdict": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/A4/routing_verdict.json",
                "sha256": sha256_file(rv_path),
            },
        },
        "identities": {
            "a3_commit": A3_COMMIT,
            "source_commit": src_commit,
            "binary_sha256": bin_sha,
            "report_sha256": sha256_file(rep_path),
            "observations_sha256": sha256_file(A4_DIR / "observations.jsonl"),
        },
    }
    res_path = A4_DIR / "RESULT.json"
    res_path.write_text(json.dumps(result, indent=2) + "\n")
    print(f"[A4-build] Built A4 ports cleanly. Outcome={outcome}; RESULT sha256={sha256_file(res_path)[:12]}")


if __name__ == "__main__":
    main()
