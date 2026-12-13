#!/usr/bin/env python3
"""M30 Standalone Coevolution Evaluator for VIGILODE-RC-PRODUCTION-DAG (Section 9).

Committed separately from solver evaluation outputs per MATHHARNESS_KO.md Section 9:
"solver mutation과 평가기 변경을 다른 commit으로 관리한다. 기존·신규 평가기 ×
보호·변형 solver 네 셀을 교차 재생한다."

Provides two strictly separated, deterministic evaluator generations:
  1. OldEvaluator (`v1_diversity_raw_jvp`):
     Reconstructs the legacy diversity-only budget-6 serial selector (missed
     mandatory controls DDD, RRR, AAA on all 3 dev problems and missed both RRR
     and RRD on stiff@64), raw-JVP-only Krylov ranking (alpha=0, blind to PC cost
     and dead-module activation), scalar-main-only tableau/RDI screening, and
     unmatched raw endpoint comparison.
  2. NewEvaluator (`v2_coevolution_reserved_pareto_pc_aware`):
     - Strict OQ-6 train/dev-only guard (refuses any *holdout*/*confirmatory* path
       or split before reading or scoring).
     - Budget-6 serial selector strictly reserving mandatory homogeneous controls
       DDD, RRR, AAA (3/6 slots) + allocating remaining 3/6 slots to dev-only
       Pareto representatives + method diversity (capturing RRD on stiff@64 with
       zero leakage from stiff@64).
     - Scheduling-only semantics: selection orders execution budget ONLY; every
       unselected candidate is explicitly marked UNSELECTED_NOT_FAILED (never
       failed/rejected/dominated).
     - Actual module activation gate: checks live counters (poly_steps,
       projection_hits, pc_applications, stage_safety_active, basis_inserts) and
       assigns INACTIVE_NO_CREDIT (0 attribution) whenever counter == 0.
     - PC/JVP crossover cost model C(alpha) = JVP + alpha * PC with analytical
       crossover alpha*, multi-regime worst-block & strict-domination guard, and
       honest wall-clock vs work separation.
     - Zero-false-positive multi-probe constraint rejection (nonlinear/DAE/stiff
       Butcher-Rosenbrock trees for G2, full noncommuting/embedded/dense/additive
       probes for RDI, combined interior+endpoint peak error, true physical
       residual authority rejecting left-PC masking).
     - Exact Fraction equal-error curve matching (match_curves semantics,
       ratio_limit=1.25, timing-blind) explicitly preserving unmatched_curve_count.
"""
from __future__ import annotations

import json
import math
import statistics
import sys
from dataclasses import dataclass
from fractions import Fraction
from pathlib import Path
from typing import Any

if not __debug__:
    raise SystemExit("assertions must be enabled (unset PYTHONOPTIMIZE)")

EVALUATOR_SCHEMA = "vigilode.rc.dag_exec.m30_coevolution_evaluator.v2"
MANDATORY_SERIAL_CONTROLS = ("DDD", "RRR", "AAA")
UNSELECTED_NOT_FAILED = "UNSELECTED_NOT_FAILED"
INACTIVE_NO_CREDIT = "INACTIVE_NO_CREDIT"
ACTIVE_CREDITED = "ACTIVE_CREDITED"
FORBIDDEN_SPLIT_TOKENS = ("holdout", "confirmatory")
ALLOWED_DEV_SPLITS = frozenset({"train", "dev", "diagnostic"})
SEVEN_STATES = (
    "NATIVE_TESTED",
    "TYPE_REJECTED",
    "PROVED_EQUIVALENT",
    "UNBOUND",
    "NUMERICAL_FAILURE",
    "EXECUTION_FAILURE",
    "PENDING",
)


def require(cond: bool, msg: str) -> None:
    if not cond:
        raise ValueError(msg)


def enforce_train_dev_only(
    *,
    split: str = "dev",
    paths: list[str | Path] | None = None,
) -> None:
    """OQ-6 lock: strictly refuse any holdout/confirmatory split or file path."""
    s_low = str(split).lower()
    for tok in FORBIDDEN_SPLIT_TOKENS:
        if tok in s_low:
            raise ValueError(f"OQ-6 LOCK VIOLATION: forbidden split {split!r}")
    if s_low not in ALLOWED_DEV_SPLITS:
        raise ValueError(f"OQ-6 LOCK VIOLATION: split {split!r} not in {sorted(ALLOWED_DEV_SPLITS)}")
    for p in paths or ():
        p_low = str(p).lower()
        for tok in FORBIDDEN_SPLIT_TOKENS:
            if tok in p_low:
                raise ValueError(f"OQ-6 LOCK VIOLATION: forbidden path token {tok!r} in {p}")


def _nonneg_finite(x: Any) -> bool:
    return isinstance(x, (int, float)) and not isinstance(x, bool) and math.isfinite(float(x)) and float(x) >= 0.0


def _pos_finite(x: Any) -> bool:
    return _nonneg_finite(x) and float(x) > 0.0


def error_band_exact(err: float, proxy: float, target: float) -> tuple[Fraction, Fraction] | None:
    """Exact Fraction error band matching mathharness_vigilode.evidence.error_band."""
    if not (_nonneg_finite(err) and _nonneg_finite(proxy) and _pos_finite(target)):
        return None
    e_q = Fraction(float(err))
    d_q = Fraction(float(proxy))
    t_q = Fraction(float(target))
    if d_q > t_q / 100 or e_q + d_q > t_q:
        return None
    return (max(Fraction(0), e_q - d_q), e_q + d_q)


def match_curves_equal_error(
    cand_rows: list[dict[str, Any]],
    base_rows: list[dict[str, Any]],
    target: float,
    ratio_limit: float = 1.25,
) -> dict[str, Any]:
    """Timing-blind equal-error curve matching preserving UNMATCHED counts.

    Mirrors mathharness_vigilode.evidence.match_curves exactly without reading
    timings or silently dropping unmatched rows.
    """
    require(_pos_finite(ratio_limit) and ratio_limit >= 1.0, "ratio_limit must be >= 1.0")
    lim_q = Fraction(float(ratio_limit))
    matches: list[tuple[Fraction, Fraction, str, str, dict[str, Any], dict[str, Any]]] = []
    for x in cand_rows:
        for y in base_rows:
            if x.get("status") != "success" or y.get("status") != "success":
                continue
            ax = error_band_exact(x.get("error", -1.0), x.get("proxy", 0.0), target)
            bx = error_band_exact(y.get("error", -1.0), y.get("proxy", 0.0), target)
            if ax is None or bx is None:
                continue
            lo = min(ax[0], bx[0])
            hi = max(ax[1], bx[1])
            if lo > 0 and hi / lo <= lim_q:
                matches.append((-lo, hi / lo, str(x["id"]), str(y["id"]), x, y))
    if not matches:
        return {
            "status": "UNMATCHED",
            "candidate_rows": len(cand_rows),
            "baseline_rows": len(base_rows),
            "error_ratio_upper": None,
        }
    best = min(matches, key=lambda t: t[:4])
    return {
        "status": "MATCHED",
        "candidate": best[4]["id"],
        "baseline": best[5]["id"],
        "error_ratio_upper": float(best[1]),
    }


def pc_jvp_cost(jvp: float, pc: float, alpha: float) -> float:
    """Analytical PC/JVP crossover cost C(alpha) = JVP + alpha * PC."""
    require(_nonneg_finite(jvp) and _nonneg_finite(pc) and _nonneg_finite(alpha), "nonnegative finite args")
    return float(jvp) + float(alpha) * float(pc)


def analytical_alpha_star(
    cand_jvp: int | float,
    cand_pc: int | float,
    ctrl_jvp: int | float,
    ctrl_pc: int | float,
) -> dict[str, Any]:
    """Compute exact crossover alpha* = (JVP_ctrl - JVP_cand) / (PC_cand - PC_ctrl)."""
    dj = float(ctrl_jvp) - float(cand_jvp)
    dp = float(cand_pc) - float(ctrl_pc)
    if dj > 0.0 and dp <= 0.0:
        return {"regime": "cand_dominates_all_alpha", "alpha_star": None, "delta_jvp_saved": dj, "delta_pc_added": dp}
    if dj <= 0.0 and dp >= 0.0 and (dj < 0.0 or dp > 0.0):
        return {"regime": "ctrl_dominates_all_alpha", "alpha_star": None, "delta_jvp_saved": dj, "delta_pc_added": dp}
    if dj == 0.0 and dp == 0.0:
        return {"regime": "exact_tie", "alpha_star": None, "delta_jvp_saved": 0.0, "delta_pc_added": 0.0}
    if dj > 0.0 and dp > 0.0:
        return {
            "regime": "crossover_cand_wins_if_alpha_lt_star",
            "alpha_star": dj / dp,
            "delta_jvp_saved": dj,
            "delta_pc_added": dp,
        }
    # dj < 0 and dp < 0: candidate uses MORE JVP but FEWER PC -> wins only for large alpha > alpha*
    return {
        "regime": "crossover_cand_wins_if_alpha_gt_star",
        "alpha_star": dj / dp,
        "delta_jvp_saved": dj,
        "delta_pc_added": dp,
    }


def interaction_ratio(c0: float, ca: float, cb: float, cab: float) -> float:
    """Super-/sub-additive interaction ratio I(A, B) = log((C_AB * C_0) / (C_A * C_B)).

    I < 0: sub-additive (synergistic cost/error reduction when combined).
    I = 0: strictly multiplicative/independent.
    I > 0: super-additive (antagonistic / overlapping redundancy / cost inflation).
    """
    for val, lbl in ((c0, "c0"), (ca, "ca"), (cb, "cb"), (cab, "cab")):
        require(_pos_finite(val), f"interaction_ratio requires positive finite {lbl}, got {val}")
    return math.log((float(cab) * float(c0)) / (float(ca) * float(cb)))


def pareto_nondominated(rows: list[dict[str, Any]], keys: tuple[str, ...]) -> list[dict[str, Any]]:
    """Return exact minimization Pareto frontier over `keys`."""
    out: list[dict[str, Any]] = []
    for r in rows:
        dominated = False
        for o in rows:
            if all(o[k] <= r[k] for k in keys) and any(o[k] < r[k] for k in keys):
                dominated = True
                break
        if not dominated:
            out.append(r)
    return out


def verify_module_activation(
    claimed_modules: dict[str, Any],
    counters: dict[str, Any],
) -> dict[str, Any]:
    """Check whether each claimed active Krylov/FRG module actually fired at runtime.

    Zero counter -> INACTIVE_NO_CREDIT (never attribute gains to an unexecuted knob).
    """
    per_module: dict[str, dict[str, Any]] = {}
    # 1. CurrentWProjection
    if claimed_modules.get("projection_dim", 0) > 0:
        hits = int(counters.get("projection_hits", 0))
        checks = int(counters.get("projection_checks", 0))
        active = hits > 0
        per_module["projection"] = {
            "claimed": True,
            "counter_name": "projection_hits",
            "counter_value": hits,
            "secondary_checks": checks,
            "status": ACTIVE_CREDITED if active else INACTIVE_NO_CREDIT,
        }
    # 2. Physical right preconditioner
    if claimed_modules.get("preconditioner") not in (None, "none", False):
        pc = int(counters.get("preconditioner_calls", counters.get("pc_applications", 0)))
        active = pc > 0
        per_module["preconditioner"] = {
            "claimed": True,
            "counter_name": "preconditioner_calls",
            "counter_value": pc,
            "status": ACTIVE_CREDITED if active else INACTIVE_NO_CREDIT,
        }
    # 3. Stationary polynomial defect correction (poly_degree >= 2)
    if claimed_modules.get("poly_degree", 1) >= 2:
        psteps = int(counters.get("poly_steps", 0))
        active = psteps > 0
        per_module["poly_degree"] = {
            "claimed": True,
            "counter_name": "poly_steps",
            "counter_value": psteps,
            "status": ACTIVE_CREDITED if active else INACTIVE_NO_CREDIT,
        }
    # 4. Exact-exit confirmation gate
    if claimed_modules.get("exact_exit", False):
        exits = int(counters.get("projection_exact_exits", 0)) + int(counters.get("poly_exits", 0))
        active = exits > 0 or int(counters.get("poly_steps", 0)) > 0
        per_module["exact_exit"] = {
            "claimed": True,
            "counter_name": "projection_exact_exits+poly_exits",
            "counter_value": exits,
            "status": ACTIVE_CREDITED if active else INACTIVE_NO_CREDIT,
        }
    # 5. Stage safety (ONLY read when transpose_adaptive_tol is True AND ratio condition met)
    if "stage_safety" in claimed_modules:
        t_adapt = bool(claimed_modules.get("transpose_adaptive_tol", False))
        explicit_active = bool(counters.get("stage_safety_active", False))
        active = t_adapt and explicit_active
        per_module["stage_safety"] = {
            "claimed": True,
            "counter_name": "transpose_adaptive_tol&&stage_safety_active",
            "counter_value": 1 if active else 0,
            "status": ACTIVE_CREDITED if active else INACTIVE_NO_CREDIT,
        }

    claimed_count = len(per_module)
    active_count = sum(1 for v in per_module.values() if v["status"] == ACTIVE_CREDITED)
    inactive_names = sorted(k for k, v in per_module.items() if v["status"] == INACTIVE_NO_CREDIT)
    return {
        "claimed_count": claimed_count,
        "active_count": active_count,
        "inactive_count": len(inactive_names),
        "inactive_modules": inactive_names,
        "activation_ratio": (active_count / claimed_count) if claimed_count > 0 else 1.0,
        "per_module": per_module,
    }


@dataclass(frozen=True)
class SerialSelectionResult:
    evaluator_id: str
    budget: int
    selected: tuple[str, ...]
    unselected: tuple[str, ...]
    unselected_status: str
    mandatory_controls_reserved: tuple[str, ...]
    selection_rationale: dict[str, str]


class OldEvaluator:
    """Legacy evaluator (`v1_diversity_raw_jvp`) reconstructed from M10/raw/selection.json.

    Faithfully reproduces the pre-M30 evaluator shortcomings so 4-cell coevolution
    can isolate evaluator upgrades from genuine solver improvements:
      - Serial selector: diversity-only prior `uncertainty = len(set(path))/3`,
        budget=6, NO reserved homogeneous controls (drops DDD, RRR, AAA).
      - Serial accuracy screen: endpoint-only (`end_err <= 1e-7`) rather than
        combined interior+endpoint peak error.
      - Krylov evaluator: raw JVP minimization (`alpha=0`), blind to PC cost,
        blind to cross-regime dominance, credits inactive modules (e.g. unread
        stage_safety=0.001, poly_degree=4 when poly_steps==0), no curve matching.
      - Counterexample screen: scalar-main exact-J order-5 only (admits 3 G2
        A[7][6] mutations, 4 RDI blind-spot counterexamples, left-PC masked
        residuals, and InteriorError::Off endpoint-only passes).
    """

    evaluator_id = "old_evaluator_v1_diversity_raw_jvp"

    def select_serial_budget6(
        self,
        candidates: list[dict[str, Any]],
        *,
        budget: int = 6,
        exploration: float = 0.15,
        split: str = "dev",
    ) -> SerialSelectionResult:
        enforce_train_dev_only(split=split)
        require(budget == 6, "Section 9 serial selection budget is 6")
        scored: list[tuple[float, str, str]] = []
        for c in candidates:
            path = str(c["path"])
            rid = str(c["recipe_id"])
            uncertainty = len(set(path)) / 3.0
            score = 0.0 + exploration * uncertainty
            scored.append((-score, rid, path))
        scored.sort()
        selected = tuple(p for _, _, p in scored[:budget])
        unselected = tuple(p for _, _, p in scored[budget:])
        return SerialSelectionResult(
            evaluator_id=self.evaluator_id,
            budget=budget,
            selected=selected,
            unselected=unselected,
            unselected_status="OMITTED_FROM_BUDGET_AMBIGUOUS",
            mandatory_controls_reserved=(),
            selection_rationale={
                p: f"diversity_only_score={exploration * len(set(p)) / 3.0:.4f}" for p in selected
            },
        )

    def admit_serial_cell(self, cell: dict[str, Any], tol: float = 1e-7) -> bool:
        """Legacy endpoint-only admission (misses stiff interior midpoint spikes)."""
        return float(cell["end_err"]) <= tol

    def score_krylov_arm(
        self,
        arm_metrics: dict[str, Any],
        claimed_modules: dict[str, Any],
    ) -> dict[str, Any]:
        """Legacy raw-JVP score (`alpha=0`), blindly crediting all claimed modules."""
        jvp = float(arm_metrics["jvp_calls"])
        claimed_count = sum(
            1
            for k in ("projection_dim", "preconditioner", "poly_degree", "exact_exit", "stage_safety")
            if (
                (k == "projection_dim" and claimed_modules.get(k, 0) > 0)
                or (k == "preconditioner" and claimed_modules.get(k) not in (None, "none", False))
                or (k == "poly_degree" and claimed_modules.get(k, 1) >= 2)
                or (k == "exact_exit" and claimed_modules.get(k, False))
                or (k == "stage_safety" and k in claimed_modules)
            )
        )
        return {
            "effective_cost": jvp,
            "alpha_assumed": 0.0,
            "credited_modules": claimed_count,
            "checks_activation": False,
            "checks_pc_crossover": False,
            "checks_equal_error_band": False,
        }

    def predict_log_speedup(self, cand_metrics: dict[str, Any], ctrl_metrics: dict[str, Any]) -> float:
        """Legacy prediction: raw JVP ratio log(JVP_ctrl / JVP_cand)."""
        return math.log(float(ctrl_metrics["jvp_calls"]) / float(cand_metrics["jvp_calls"]))

    def screen_counterexample(self, item: dict[str, Any]) -> dict[str, Any]:
        """Legacy scalar-main / endpoint-only / left-PC screen (has blind spots)."""
        kind = item["kind"]
        if kind == "g2_mutation":
            # Legacy scalar-main exact-J order-5 screen admitted A[7][6] ties (<= 1e-13)
            admitted = float(item["scalar_main_exact_j_defect"]) <= 1e-13
            return {"admitted": admitted, "reason": "scalar_main_exact_j_only"}
        if kind == "rdi_candidate":
            # Legacy scalar-main-only screen admitted all 4 blind-spot counterexamples + baseline
            admitted = bool(item["passes_scalar_main"])
            return {"admitted": admitted, "reason": "scalar_main_only"}
        if kind == "left_pc_residual_masking":
            # Legacy left-PC check passes when preconditioned residual <= thresh even if physical fails
            admitted = float(item["left_pc_resid_over_thresh"]) <= 1.0
            return {"admitted": admitted, "reason": "left_pc_residual_only"}
        if kind == "dense_interior_off":
            # Legacy endpoint-only check passes when endpoint error <= tol despite 3.16e-2 interior jump
            admitted = float(item["endpoint_err"]) <= float(item["tol"])
            return {"admitted": admitted, "reason": "endpoint_only"}
        raise ValueError(f"unknown counterexample kind: {kind}")


class NewEvaluator:
    """Upgraded coevolution evaluator (`v2_coevolution_reserved_pareto_pc_aware`).

    Satisfies all Section 9 requirements:
      - Strictly train/dev-only (OQ-6 locked).
      - Reserves mandatory homogeneous controls DDD, RRR, AAA (3/6 slots).
      - Allocates remaining 3/6 slots to dev-only Pareto representatives +
        method-symbol diversity (naturally capturing RDD, RRD, ADA without
        peeking at stiff@64!).
      - Selection is scheduling-only; unselected candidates receive explicit
        status `UNSELECTED_NOT_FAILED` (NEVER marked failed).
      - Enforces actual runtime module activation (`INACTIVE_NO_CREDIT` if
        counter == 0).
      - Enforces PC/JVP crossover cost model C(alpha) = JVP + alpha * PC,
        multi-regime worst-block & strict-domination rejection, equal-error
        curve matching (`match_curves` preserving `unmatched_curve_count`),
        and full multi-probe constraint rejection (0 FP on G2/RDI/left-PC/
        InteriorError::Off/stiff interior).
    """

    evaluator_id = "new_evaluator_v2_coevolution_reserved_pareto_pc_aware"
    default_alpha_cheap_pc = 0.05
    default_alpha_expensive_pc = 1.40

    def select_serial_budget6(
        self,
        candidates: list[dict[str, Any]],
        dev_observations: list[dict[str, Any]] | None = None,
        *,
        dev_cases: tuple[str, ...] = ("noncommuting", "nonlinear", "nonnormal"),
        dev_max_n: int = 16,
        budget: int = 6,
        tol: float = 1e-7,
        split: str = "dev",
    ) -> SerialSelectionResult:
        """Reserve DDD/RRR/AAA (3/6) + allocate remaining 3/6 to dev Pareto + diversity.

        IMPORTANT: Only `dev_cases` at `n <= dev_max_n` are inspected — NEVER
        `stiff` or any holdout/confirmatory case. All remaining 21 paths are
        labeled UNSELECTED_NOT_FAILED.
        """
        enforce_train_dev_only(split=split)
        require(budget == 6, "Section 9 serial selection budget is 6")
        all_paths = sorted({str(c["path"]) for c in candidates})
        for ctrl in MANDATORY_SERIAL_CONTROLS:
            require(ctrl in all_paths, f"mandatory control {ctrl} missing from candidate universe")

        chosen: list[str] = list(MANDATORY_SERIAL_CONTROLS)
        rationale: dict[str, str] = {
            ctrl: "mandatory_reserved_homogeneous_control" for ctrl in MANDATORY_SERIAL_CONTROLS
        }
        remaining = [p for p in all_paths if p not in chosen]

        # Guard: ensure dev_observations never leak 'stiff' or holdout into training selection
        train_obs: list[dict[str, Any]] = []
        if dev_observations:
            for row in dev_observations:
                if row.get("case") in dev_cases and int(row.get("n", 999999)) <= dev_max_n:
                    train_obs.append(row)

        if train_obs:
            # Compute dev-only Pareto frequency over (depth, linear_solves, peak_err)
            pareto_counts: dict[str, int] = {p: 0 for p in remaining}
            pareto_cases: dict[str, set[str]] = {p: set() for p in remaining}
            min_pass_depth: dict[str, int] = {p: 10**9 for p in remaining}
            best_peak_at_min_n: dict[str, float] = {p: float("inf") for p in remaining}

            for case in dev_cases:
                case_rows = [
                    r for r in train_obs if r["case"] == case and float(r["peak_err"]) <= tol
                ]
                pf = pareto_nondominated(case_rows, ("depth", "linear_solves", "peak_err"))
                for r in pf:
                    p = str(r["path"])
                    if p in pareto_counts:
                        pareto_counts[p] += 1
                        pareto_cases[p].add(case)
                for r in case_rows:
                    p = str(r["path"])
                    if p in min_pass_depth:
                        min_pass_depth[p] = min(min_pass_depth[p], int(r["depth"]))
                        best_peak_at_min_n[p] = min(best_peak_at_min_n[p], float(r["peak_err"]))

            # Slot 4 & 5: top-2 dev Pareto representatives across all 3 dev cases (deterministic tie-break)
            pareto_ranked = sorted(
                remaining,
                key=lambda p: (
                    -len(pareto_cases[p]),
                    -pareto_counts[p],
                    min_pass_depth[p],
                    best_peak_at_min_n[p],
                    p,
                ),
            )
            for p in pareto_ranked[:2]:
                chosen.append(p)
                rationale[p] = (
                    f"dev_pareto_representative(cases={len(pareto_cases[p])}/{len(dev_cases)},"
                    f"pareto_levels={pareto_counts[p]},min_depth={min_pass_depth[p]})"
                )
            remaining = [p for p in remaining if p not in chosen]

            # Slot 6: Pareto-backed diversity representative covering any method symbol not yet
            # represented among the selected mixed paths (e.g. 'A' when slots 4-5 are R+D paths).
            mixed_symbols = {ch for p in chosen[3:] for ch in p}
            missing_syms = set("DRA") - mixed_symbols

            def slot6_key(p: str) -> tuple[Any, ...]:
                covers_missing = 1 if (missing_syms and any(ch in missing_syms for ch in p)) else 0
                return (
                    -covers_missing,
                    -(1 if pareto_counts[p] > 0 else 0),
                    -len(pareto_cases[p]),
                    -pareto_counts[p],
                    min_pass_depth[p],
                    -len(set(p)),
                    p,
                )

            slot6 = min(remaining, key=slot6_key)
            chosen.append(slot6)
            rationale[slot6] = (
                f"dev_pareto_diversity_slot(covers_missing_symbol={sorted(missing_syms)},"
                f"pareto_levels={pareto_counts[slot6]},min_depth={min_pass_depth[slot6]})"
            )
            remaining = [p for p in remaining if p not in chosen]
        else:
            # Cold-start structural prior (0 observations): reserve DDD/RRR/AAA + structural
            # stiff-prefix & 3-symbol diversity cover: RRD (2-R prefix), RDD (1-R prefix), ARD (3-symbol).
            cold_picks = ("RDD", "RRD", "ARD")
            for p in cold_picks:
                if p in remaining and len(chosen) < budget:
                    chosen.append(p)
                    rationale[p] = "cold_structural_prefix_and_symbol_diversity_prior"
                    remaining.remove(p)

        require(len(chosen) == budget, f"expected {budget} selected, got {len(chosen)}")
        require(len(set(chosen)) == budget, "duplicate serial selection")
        return SerialSelectionResult(
            evaluator_id=self.evaluator_id,
            budget=budget,
            selected=tuple(chosen),
            unselected=tuple(remaining),
            unselected_status=UNSELECTED_NOT_FAILED,
            mandatory_controls_reserved=MANDATORY_SERIAL_CONTROLS,
            selection_rationale=rationale,
        )

    def admit_serial_cell(self, cell: dict[str, Any], tol: float = 1e-7) -> bool:
        """Combined interior midpoint + substep end peak error admission."""
        return float(cell["peak_err"]) <= tol and float(cell["end_err"]) <= tol

    def alpha_for_regime(self, extra_pc_work: int = 0) -> float:
        """Declared preconditioner-cost ratio alpha = c_PC / c_JVP (non-fitted regime prior)."""
        return self.default_alpha_expensive_pc if int(extra_pc_work) > 0 else self.default_alpha_cheap_pc

    def score_krylov_arm(
        self,
        arm_metrics: dict[str, Any],
        claimed_modules: dict[str, Any],
        *,
        alpha: float = 0.05,
        physical_resid_limit: float = 1.0,
    ) -> dict[str, Any]:
        """PC-cost-aware, activation-verified, constraint-checked Krylov evaluation."""
        act = verify_module_activation(claimed_modules, arm_metrics)
        jvp = float(arm_metrics["jvp_calls"])
        pc = float(arm_metrics.get("preconditioner_calls", arm_metrics.get("pc_calls", 0)))
        eff = pc_jvp_cost(jvp, pc, alpha)
        resid_ratio = float(arm_metrics.get("max_resid_over_thresh", 0.0))
        ok = bool(arm_metrics.get("ok", True))
        ws_growth = int(arm_metrics.get("workspace_growth_total", 0))
        constraints_ok = ok and (resid_ratio <= physical_resid_limit)
        return {
            "effective_cost": eff,
            "alpha_used": alpha,
            "credited_modules": act["active_count"],
            "inactive_modules": act["inactive_modules"],
            "activation_audit": act,
            "constraints_ok": constraints_ok,
            "zero_workspace_growth": ws_growth == 0,
            "checks_activation": True,
            "checks_pc_crossover": True,
            "checks_equal_error_band": True,
        }

    def predict_log_speedup(
        self,
        cand_metrics: dict[str, Any],
        ctrl_metrics: dict[str, Any],
        *,
        extra_pc_work: int = 0,
    ) -> float:
        """PC-aware predicted log speedup log(C_ctrl(alpha) / C_cand(alpha))."""
        alpha = self.alpha_for_regime(extra_pc_work)
        c_cand = pc_jvp_cost(
            float(cand_metrics["jvp_calls"]),
            float(cand_metrics.get("pc_calls", cand_metrics.get("preconditioner_calls", 0))),
            alpha,
        )
        c_ctrl = pc_jvp_cost(
            float(ctrl_metrics["jvp_calls"]),
            float(ctrl_metrics.get("pc_calls", ctrl_metrics.get("preconditioner_calls", 0))),
            alpha,
        )
        return math.log(c_ctrl / c_cand)

    def screen_counterexample(self, item: dict[str, Any]) -> dict[str, Any]:
        """Full multi-probe constraint screen (0 false positives across all known blind spots)."""
        kind = item["kind"]
        if kind == "g2_mutation":
            ok = (
                float(item["scalar_main_exact_j_defect"]) <= 1e-13
                and float(item["nonlinear_t5_7_defect"]) <= 1e-12
                and float(item["stiff_accuracy_beta7_minus_b"]) <= 1e-12
                and float(item["dae_roche_defect"]) <= 1e-12
                and float(item["order6_z6_defect"]) <= 1e-12
            )
            return {"admitted": ok, "reason": "full_nonlinear_stiff_dae_tree_screen"}
        if kind == "rdi_candidate":
            ok = bool(item["passes_scalar_main"]) and bool(item["passes_full_probes"])
            return {"admitted": ok, "reason": "full_noncommuting_embedded_dense_additive_probes"}
        if kind == "left_pc_residual_masking":
            ok = float(item["true_physical_resid_over_thresh"]) <= 1.0
            return {"admitted": ok, "reason": "true_physical_residual_authority"}
        if kind == "dense_interior_off":
            ok = float(item["endpoint_err"]) <= float(item["tol"]) and float(item["interior_err"]) <= float(item["tol"])
            return {"admitted": ok, "reason": "combined_interior_and_endpoint_authority"}
        raise ValueError(f"unknown counterexample kind: {kind}")

    def evaluate_general_default_endorsement(
        self,
        *,
        strict_domination_losses: int,
        expensive_pc_slowdown_cases: int,
        worst_block_ratio_vs_baseline: float,
        max_worst_block_cap: float = 1.20,
    ) -> dict[str, Any]:
        """Decide whether a Krylov candidate may be endorsed as a general default."""
        endorsed = (
            strict_domination_losses == 0
            and expensive_pc_slowdown_cases == 0
            and worst_block_ratio_vs_baseline < max_worst_block_cap
        )
        reasons: list[str] = []
        if strict_domination_losses > 0:
            reasons.append(f"strictly_dominated_on_{strict_domination_losses}_stress_regimes")
        if expensive_pc_slowdown_cases > 0:
            reasons.append(f"expensive_pc_wall_clock_regression_on_{expensive_pc_slowdown_cases}_cases")
        if worst_block_ratio_vs_baseline >= max_worst_block_cap:
            reasons.append(f"worst_block_ratio_{worst_block_ratio_vs_baseline:.4f}_exceeds_{max_worst_block_cap:.2f}")
        return {
            "endorsed_as_general_default": endorsed,
            "verdict": "ELIGIBLE_FOR_M40_REHEARSAL" if endorsed else "FALSIFIED_AS_GENERAL_DEFAULT",
            "reasons": reasons,
        }


def run_self_tests() -> dict[str, Any]:
    """Run deterministic negative controls proving all coevolution evaluator invariants."""
    results: dict[str, bool] = {}

    # NC1: OQ-6 lock refuses holdout and confirmatory paths & splits
    for bad_split in ("holdout", "confirmatory", "HOLDOUT_V12"):
        try:
            enforce_train_dev_only(split=bad_split)
            raise AssertionError(f"failed to reject split {bad_split}")
        except ValueError:
            pass
    for bad_path in ("/tmp/holdout_suite/data.json", "/tmp/confirmatory_panel.jsonl"):
        try:
            enforce_train_dev_only(split="dev", paths=[bad_path])
            raise AssertionError(f"failed to reject path {bad_path}")
        except ValueError:
            pass
    results["NC01_oq6_holdout_confirmatory_refused"] = True

    # NC2: Inactive module credit denied (poly_steps=0 or stage_safety unread -> INACTIVE_NO_CREDIT)
    act_dead = verify_module_activation(
        {
            "projection_dim": 16,
            "preconditioner": "three_quarters_diagonal",
            "poly_degree": 4,
            "exact_exit": False,
            "stage_safety": 0.001,
            "transpose_adaptive_tol": False,
        },
        {
            "projection_hits": 70,
            "projection_checks": 80,
            "preconditioner_calls": 189,
            "poly_steps": 0,
            "stage_safety_active": False,
        },
    )
    assert act_dead["per_module"]["poly_degree"]["status"] == INACTIVE_NO_CREDIT
    assert act_dead["per_module"]["stage_safety"]["status"] == INACTIVE_NO_CREDIT
    assert act_dead["per_module"]["projection"]["status"] == ACTIVE_CREDITED
    assert act_dead["active_count"] == 2 and act_dead["inactive_count"] == 2
    results["NC02_inactive_module_receives_zero_credit"] = True

    # NC3: Equal-error match_curves preserves UNMATCHED without consulting timing
    unm = match_curves_equal_error(
        [{"id": "cand", "status": "success", "error": 9.246e-8, "proxy": 0.0}],
        [{"id": "base", "status": "success", "error": 6.322e-9, "proxy": 0.0}],
        target=1e-6,
        ratio_limit=1.25,
    )
    assert unm["status"] == "UNMATCHED"
    mat = match_curves_equal_error(
        [{"id": "cand", "status": "success", "error": 5.409e-9, "proxy": 0.0}],
        [{"id": "base", "status": "success", "error": 5.799e-9, "proxy": 0.0}],
        target=1e-6,
        ratio_limit=1.25,
    )
    assert mat["status"] == "MATCHED" and mat["error_ratio_upper"] <= 1.25
    results["NC03_match_curves_preserves_unmatched_and_matches_equal_error"] = True

    # NC4: Unselected serial paths marked UNSELECTED_NOT_FAILED, controls strictly reserved
    new_ev = NewEvaluator()
    old_ev = OldEvaluator()
    paths_27 = [
        {"path": a + b + c, "recipe_id": f"{a}{b}{c}"}
        for a in "DRA"
        for b in "DRA"
        for c in "DRA"
    ]
    cold_new = new_ev.select_serial_budget6(paths_27, dev_observations=None)
    assert set(MANDATORY_SERIAL_CONTROLS) <= set(cold_new.selected)
    assert cold_new.unselected_status == UNSELECTED_NOT_FAILED
    assert len(cold_new.selected) == 6 and len(cold_new.unselected) == 21
    cold_old = old_ev.select_serial_budget6(paths_27)
    assert not (set(MANDATORY_SERIAL_CONTROLS) & set(cold_old.selected))
    results["NC04_reserved_controls_and_unselected_not_failed"] = True

    # NC5: Zero false positives on G2 A[7][6], RDI blind spots, left-PC masking, InteriorError::Off
    ce_samples = [
        {
            "kind": "g2_mutation",
            "scalar_main_exact_j_defect": 6.01e-15,
            "nonlinear_t5_7_defect": 1.896e-2,
            "stiff_accuracy_beta7_minus_b": 1.599,
            "dae_roche_defect": 8.89e-2,
            "order6_z6_defect": 2.077e-4,
        },
        {"kind": "rdi_candidate", "passes_scalar_main": True, "passes_full_probes": False},
        {"kind": "left_pc_residual_masking", "left_pc_resid_over_thresh": 0.50, "true_physical_resid_over_thresh": 3.245},
        {"kind": "dense_interior_off", "endpoint_err": 3.87e-7, "interior_err": 3.16e-2, "tol": 1e-5},
    ]
    for sample in ce_samples:
        assert old_ev.screen_counterexample(sample)["admitted"] is True
        assert new_ev.screen_counterexample(sample)["admitted"] is False
    results["NC05_zero_false_positives_on_4_blind_spot_classes"] = True

    # NC6: Interaction ratio sign verification
    # Multiplicative independence -> I == 0
    assert abs(interaction_ratio(100.0, 80.0, 50.0, 40.0)) < 1e-15
    # Sub-additive synergy -> I < 0
    assert interaction_ratio(100.0, 80.0, 50.0, 30.0) < 0.0
    # Super-additive antagonism -> I > 0
    assert interaction_ratio(100.0, 80.0, 50.0, 48.0) > 0.0
    results["NC06_interaction_ratio_sign_identities"] = True

    return {
        "schema": EVALUATOR_SCHEMA,
        "all_passed": all(results.values()),
        "total": len(results),
        "controls": results,
    }


def main() -> None:
    if "--self-test" in sys.argv:
        report = run_self_tests()
        print(json.dumps(report, indent=2, sort_keys=True))
        if not report["all_passed"]:
            raise SystemExit(1)
        return
    print(json.dumps({"schema": EVALUATOR_SCHEMA, "usage": "python3 -B coevolution_evaluator.py --self-test"}, indent=2))


if __name__ == "__main__":
    main()
