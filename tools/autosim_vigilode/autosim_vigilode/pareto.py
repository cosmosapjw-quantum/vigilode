"""Hard-gate filtering, suite-stratified 13-objective Pareto non-dominated sorting,
kernel deduplication, category champions, and pointwise regression auditing (`§11`).

Never mixes incomparable benchmark suites on the same Pareto front and never awards
speed/efficiency credit to any candidate that fails hard gates!
"""

from __future__ import annotations

from typing import Any
import math

# 13 minimization objectives (lower is strictly better; all derived from hard-gated metrics)
PARETO_OBJECTIVES_13: tuple[str, ...] = (
    "matched_error_wall_seconds",
    "endpoint_error",
    "peak_error",
    "dense_error",
    "constraint_defect",
    "invariant_drift",
    "worst_block_ratio",
    "jvp_calls",
    "rhs_calls",
    "linear_solves",
    "rejected_steps",
    "steady_alloc_bytes",
    "fallback_fraction",
)

SUITE_BY_FAMILY: dict[str, str] = {
    "ProtectedJfRodas5p": "matrix_free_stiff_18cell",
    "G3CurrentW": "matrix_free_stiff_18cell",
    "FrgCurrentW": "matrix_free_stiff_18cell",
    "F01_G3FrgHybrid": "matrix_free_stiff_18cell",
    "F05_Portfolio": "matrix_free_stiff_18cell",
    "F02_Kutta38RosW43L": "discovery_rdi_ode_dae",
    "F03_RosImex43LStableSA": "discovery_rdi_ode_dae",
    "F04_UnifiedDopri5": "discovery_explicit_rk",
    "F06_BandDenseZeroAlloc": "numerical_f06_band",
    "F07_R2Spatiotemporal": "spatial_f07_r2",
}


def suite_for_family(stage_family: str) -> str:
    return SUITE_BY_FAMILY.get(stage_family, f"other_{stage_family}")


def _valid(x):
    return type(x) in (int, float) and math.isfinite(x) and x >= 0


def extract_objective_vector(metrics):
    if not all(_valid(metrics.get(k)) for k in PARETO_OBJECTIVES_13):
        raise ValueError("incomplete objective evidence")
    return [float(metrics[k]) for k in PARETO_OBJECTIVES_13]


def achieved_error_cost(cases, targets):
    """Cheapest measured time meeting each target on a finite grid. No extrapolation."""
    if not targets or any(not _valid(t) for t in targets.values()):
        raise ValueError("invalid targets")
    seen = set()
    selected = {}
    for row in cases:
        name = row["case_id"]
        key = (name, row["rtol"])
        if key in seen or name not in targets:
            raise ValueError("duplicate cell or undeclared case")
        seen.add(key)
        if row["success"] is not True or row["false_success"] is not False:
            return None
        e, t = row["endpoint_error"], row["wall_seconds"]
        if not _valid(e) or not _valid(t) or not t:
            return None
        if e <= targets[name]:
            selected[name] = min(selected.get(name, math.inf), t)
    return math.fsum(selected.values()) if selected.keys() == targets.keys() else None


def _eligible(row):
    m = row["metrics"]
    return (m.get("cost_basis") == "matched_achieved_error"
            and m.get("steady_alloc_measured") is True
            and m.get("steady_alloc_bytes_measured") == m.get("steady_alloc_bytes")
            and all(_valid(m.get(k)) for k in PARETO_OBJECTIVES_13)
            and m["matched_error_wall_seconds"] > 0 and m["worst_block_ratio"] > 0
            and m["fallback_fraction"] <= 1
            and all(isinstance(m.get(k), str) and len(m[k]) == 64
                    and set(m[k]) <= set("0123456789abcdef")
                    for k in ("native_request_sha", "comparison_sha")))


def dominates(a_vec: list[float], b_vec: list[float], eps: float = 1e-12) -> bool:
    """Return True iff minimization vector `a_vec` dominates `b_vec`."""
    le_all = all(a <= b + eps for a, b in zip(a_vec, b_vec))
    lt_any = any(a < b - eps for a, b in zip(a_vec, b_vec))
    return le_all and lt_any


def compute_pareto_front(records: list[dict[str, Any]]) -> dict[str, Any]:
    """Filter strictly by `passed_hard_gates == True` and `false_success == False`,
    stratify strictly by comparable benchmark suite (never mixing microkernels with
    high-dimensional stiff ODE suites!), deduplicate identical kernel clones, and
    report per-suite non-dominated fronts and per-family champions."""
    admitted = [
        r
        for r in records
        if bool(r.get("passed_hard_gates", False))
        and not bool(r.get("false_success", True))
        and r.get("disposition") == "ADMITTED"
    ]
    gate_passes = len(admitted)
    admitted = [r for r in admitted if _eligible(r)]
    # Each comparison hash binds common targets, case set and conditions.
    by_suite: dict[str, list[dict[str, Any]]] = {}
    for r in admitted:
        suite = suite_for_family(r["stage_family"]) + "/" + r["metrics"]["comparison_sha"]
        by_suite.setdefault(suite, []).append(r)

    suite_fronts: dict[str, Any] = {}
    dedup_front_all: list[dict[str, Any]] = []

    for suite_name, items in sorted(by_suite.items()):
        # Deduplicate identical kernel/objective vectors before computing non-dominated set
        # while recording exact clone counts transparently.
        groups: dict[tuple[Any, ...], list[dict[str, Any]]] = {}
        for r in items:
            sig = (r["stage_family"], r["metrics"]["native_request_sha"])
            groups.setdefault(sig, []).append(r)

        for group in groups.values():
            if len({tuple(extract_objective_vector(r["metrics"])) for r in group}) > 1:
                raise ValueError("aggregate independent repeat measurements before ranking")
        reps = [grp[0] for grp in groups.values()]
        clone_counts = [len(grp) for grp in groups.values()]
        vecs = [extract_objective_vector(r["metrics"]) for r in reps]

        front_entries: list[dict[str, Any]] = []
        total_clones_on_front = 0
        for i, vi in enumerate(vecs):
            is_dom = any(i != j and dominates(vj, vi) for j, vj in enumerate(vecs))
            if not is_dom:
                r = reps[i]
                total_clones_on_front += clone_counts[i]
                entry = {
                    "suite": suite_name,
                    "candidate_id": r["candidate_id"],
                    "mode": r["mode"],
                    "stage_family": r["stage_family"],
                    "mutation_operator": r["mutation_operator"],
                    "generation": r["generation"],
                    "execution_route": r["execution_route"],
                    "identical_kernel_variants_in_group": clone_counts[i],
                    "steady_alloc_measured": bool(r["metrics"].get("steady_alloc_measured", False)),
                    "steady_alloc_bytes_measured": r["metrics"].get("steady_alloc_bytes_measured"),
                    "objectives": {k: float(r["metrics"][k]) for k in PARETO_OBJECTIVES_13},
                }
                front_entries.append(entry)
                dedup_front_all.append(entry)

        suite_fronts[suite_name] = {
            "admitted_in_suite": len(items),
            "distinct_kernel_vectors_in_suite": len(reps),
            "distinct_pareto_front_size": len(front_entries),
            "total_admitted_variants_on_front": total_clones_on_front,
            "pareto_front": front_entries,
        }

    # Category champions (best matched_error_wall_seconds among hard-gate-passing candidates per family)
    by_family: dict[str, list[dict[str, Any]]] = {}
    for r in admitted:
        by_family.setdefault(r["stage_family"] + "/" + r["metrics"]["comparison_sha"], []).append(r)

    champions: dict[str, Any] = {}
    for fam, items in sorted(by_family.items()):
        best = min(
            items,
            key=lambda x: (
                float(x["metrics"].get("matched_error_wall_seconds", 1e30)),
                float(x["metrics"].get("endpoint_error", 1e30)),
                float(x["metrics"].get("jvp_calls", 1e30)),
            ),
        )
        champions[fam] = {
            "suite": suite_for_family(best["stage_family"]),
            "candidate_id": best["candidate_id"],
            "mode": best["mode"],
            "generation": best["generation"],
            "mutation_operator": best["mutation_operator"],
            "matched_error_wall_seconds": float(best["metrics"].get("matched_error_wall_seconds", 0.0)),
            "endpoint_error": float(best["metrics"].get("endpoint_error", 0.0)),
            "jvp_calls": float(best["metrics"].get("jvp_calls", 0.0)),
            "pc_apps": best["metrics"].get("pc_apps"),
            "constraint_defect": float(best["metrics"].get("constraint_defect", 0.0)),
            "steady_alloc_measured": bool(best["metrics"].get("steady_alloc_measured", False)),
            "steady_alloc_bytes_measured": best["metrics"].get("steady_alloc_bytes_measured"),
        }

    return {
        "schema": "vigilode.autosim.pareto.v3_evidence_required",
        "stratification_policy": (
            "Pareto dominance is computed strictly within each comparable problem suite "
            "(never pooling F06 microkernels or F04 1D/2D ODEs against 18-cell high-dim stiff suites), "
            "with identical kernel/objective clones deduplicated before counting front size."
        ),
        "objective_names_13": list(PARETO_OBJECTIVES_13),
        "total_evaluated": len(records),
        "hard_gate_admitted_count": gate_passes,
        "hard_gate_rejected_count": len(records) - gate_passes,
        "ranking_eligible_count": len(admitted),
        "incomplete_or_unmatched_cost_count": gate_passes - len(admitted),
        "pareto_front_size": len(dedup_front_all),
        "suite_pareto_fronts": suite_fronts,
        "pareto_front": dedup_front_all,
        "category_champions": champions,
    }


def pointwise_regression_audit(
    candidate_cases: list[dict[str, Any]],
    baseline_cases: list[dict[str, Any]],
    *,
    regression_ratio_limit: float = 1.05,
) -> dict[str, Any]:
    """Compare matched `(case_id, rtol)` cells between a candidate and baseline without
    hiding regressions behind geometric/aggregate means."""
    base_map = {(c["case_id"], float(c["rtol"])): c for c in baseline_cases}
    candidate_keys = {(c["case_id"], float(c["rtol"])) for c in candidate_cases}
    if (not base_map or len(base_map) != len(baseline_cases) or len(candidate_keys) != len(candidate_cases)
            or candidate_keys != set(base_map)):
        raise ValueError("pointwise audit requires complete, unique, matching cells")
    ratios: list[dict[str, Any]] = []
    worst_ratio = 0.0
    reg_count = 0
    for c in candidate_cases:
        key = (c["case_id"], float(c["rtol"]))
        b = base_map.get(key)
        if b is None:
            continue
        b_err = max(float(b["endpoint_error"]), 1e-16)
        c_err = max(float(c["endpoint_error"]), 1e-16)
        err_ratio = c_err / b_err
        b_t = max(float(b["wall_seconds"]), 1e-9)
        c_t = max(float(c["wall_seconds"]), 1e-9)
        time_ratio = c_t / b_t
        if time_ratio > worst_ratio:
            worst_ratio = time_ratio
        is_reg = time_ratio > regression_ratio_limit or (not bool(c["success"]) and bool(b["success"]))
        if is_reg:
            reg_count += 1
        ratios.append(
            {
                "case_id": c["case_id"],
                "rtol": float(c["rtol"]),
                "time_ratio_vs_baseline": time_ratio,
                "error_ratio_vs_baseline": err_ratio,
                "regressed": is_reg,
            }
        )
    return {
        "compared_cells": len(ratios),
        "worst_time_ratio_vs_baseline": worst_ratio,
        "regression_count": reg_count,
        "cells": ratios,
    }
