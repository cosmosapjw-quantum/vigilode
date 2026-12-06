"""Common timing, validation, fail-closed terminal state classification,
and JSON schema utilities for VIGILODE-ADV-BENCH-20261206 Python runner.
"""

from __future__ import annotations

import hashlib
import math
import time
from typing import Any

import numpy as np

TERMINAL_STATES = (
    "COMPLETE_OK",
    "KRYLOV_EXHAUSTED",
    "STEP_LIMIT_EXCEEDED",
    "STAGNATION",
    "ACCURACY_REJECTED",
    "TIMEOUT_INCOMPLETE",
)

SCIPY_ARMS = {
    "scipy_lsoda",
    "scipy_radau",
    "scipy_bdf",
    "scipy_dop853",
    "scipy_events",
    "scipy_events_radau",
    "scipy_events_dop853",
}

DIFFRAX_ARMS = {
    "diffrax_tsit5_jit",
    "diffrax_kvaerno5_jit",
    "diffrax_kencarp4_fft_jit",
}

ALL_ARMS = sorted(SCIPY_ARMS | DIFFRAX_ARMS)


class WallCapExceeded(Exception):
    """Raised immediately when wall_cap is exceeded inside a solver callback or after a solve."""


def mono_ns() -> int:
    return time.clock_gettime_ns(time.CLOCK_MONOTONIC)


def elapsed_s(start_ns: int, end_ns: int | None = None) -> float:
    if end_ns is None:
        end_ns = mono_ns()
    return (end_ns - start_ns) * 1.0e-9


def get_league(arm: str, case: dict[str, Any]) -> str:
    if arm == "diffrax_kencarp4_fft_jit":
        return "L2_structured"
    if case.get("kind") == "mol_exported":
        return "L2_structured"
    leagues = case.get("leagues") or ["L1_blackbox"]
    if "L1_blackbox" in leagues:
        return "L1_blackbox"
    return str(leagues[0])


def empty_work() -> dict[str, int | None]:
    return {
        "accepted_steps": None,
        "rejected_steps": None,
        "rhs_evals": None,
        "jac_evals": None,
        "jvp_evals": None,
        "factorizations": None,
        "linear_solves": None,
        "linear_iters": None,
        "output_clipped_steps": 0,
    }


def make_result(
    *,
    arm: str,
    case: dict[str, Any],
    rtol: float,
    atol: float,
    terminal_state: str = "STAGNATION",
    reached_t_end: bool = False,
    t_reached: float | None = None,
    warm_single_solve_seconds: float | None = None,
    timed_samples_seconds: list[float] | None = None,
    warmup_wall_seconds: float | None = None,
    cold_process_seconds: float | None = None,
    workspace_reuse_solve_seconds: float | None = None,
    states: list[list[float]] | None = None,
    work: dict[str, int | None] | None = None,
    alloc_calls: int | None = None,
    alloc_bytes: int | None = None,
    peak_traced_bytes: int | None = None,
    events: dict[str, Any] | None = None,
    diagnostics: dict[str, Any] | None = None,
) -> dict[str, Any]:
    assert terminal_state in TERMINAL_STATES, f"Invalid terminal_state: {terminal_state}"
    return {
        "arm": arm,
        "language": "python",
        "league": get_league(arm, case),
        "case_id": case["id"],
        "rtol": float(rtol),
        "atol": float(atol),
        "terminal_state": terminal_state,
        "reached_t_end": bool(reached_t_end),
        "t_reached": float(t_reached) if (t_reached is not None and math.isfinite(t_reached)) else None,
        "warm_single_solve_seconds": float(warm_single_solve_seconds) if warm_single_solve_seconds is not None else None,
        "timed_samples_seconds": [float(x) for x in (timed_samples_seconds or [])],
        "warmup_wall_seconds": float(warmup_wall_seconds) if warmup_wall_seconds is not None else None,
        "cold_process_seconds": float(cold_process_seconds) if cold_process_seconds is not None else None,
        "workspace_reuse_solve_seconds": (
            float(workspace_reuse_solve_seconds) if workspace_reuse_solve_seconds is not None else None
        ),
        "states": states,
        "work": work if work is not None else empty_work(),
        "alloc_calls": alloc_calls,
        "alloc_bytes": alloc_bytes,
        "peak_traced_bytes": peak_traced_bytes,
        "events": events,
        "diagnostics": diagnostics if diagnostics is not None else {},
    }


def validate_trajectory(
    *,
    times: np.ndarray,
    states: np.ndarray,
    t_eval: np.ndarray,
    y0: np.ndarray,
    t1: float,
    solver_ok: bool,
) -> tuple[bool, str, dict[str, Any]]:
    """Fail-closed trajectory structural validation.

    Returns (ok, fail_state_if_not_ok, diag_dict).
    """
    times = np.asarray(times, dtype=np.float64)
    states = np.asarray(states, dtype=np.float64)
    n_eval = t_eval.size
    n = y0.size

    t_reached = float(times[-1]) if times.size > 0 and np.isfinite(times[-1]) else None
    t_tol = 1.0e-12 * max(1.0, abs(float(t1)))
    reached_t_end = bool(t_reached is not None and abs(t_reached - float(t1)) <= t_tol)
    shape_ok = bool(states.shape == (n_eval, n))
    finite_ok = bool(states.size > 0 and np.isfinite(states).all() and np.isfinite(times).all())
    clock_ok = bool(
        times.shape == t_eval.shape
        and finite_ok
        and np.allclose(times, t_eval, rtol=1.0e-12, atol=1.0e-12 * max(1.0, abs(float(t1))))
    )

    init_err = None
    init_ok = False
    if shape_ok and finite_ok:
        init_err = float(np.max(np.abs(states[0] - y0) / (1.0 + np.abs(y0))))
        init_ok = bool(init_err <= 128.0 * np.finfo(np.float64).eps)

    traj_sha = None
    if shape_ok and finite_ok:
        traj_sha = hashlib.sha256(np.ascontiguousarray(states, dtype="<f8").tobytes()).hexdigest()

    diag = {
        "reached_t_end": reached_t_end,
        "t_reached": t_reached,
        "shape_ok": shape_ok,
        "finite_ok": finite_ok,
        "clock_ok": clock_ok,
        "initial_state_ok": init_ok,
        "initial_state_rel_err": init_err,
        "trajectory_sha256": traj_sha,
    }

    if not finite_ok:
        return False, "STAGNATION", diag
    if not solver_ok or not reached_t_end:
        return False, "STAGNATION", diag
    if not shape_ok or not clock_ok or not init_ok:
        return False, "ACCURACY_REJECTED", diag
    return True, "COMPLETE_OK", diag


def case_extra_diagnostics(case: dict[str, Any], states: np.ndarray | None) -> dict[str, Any]:
    out: dict[str, Any] = {}
    if states is None or states.size == 0 or not np.isfinite(states).all():
        return out
    if case.get("check_positivity"):
        out["min_state_value"] = float(np.min(states))
        out["all_nonnegative"] = bool(np.min(states) >= -1.0e-14)
    if "check_mass_sum" in case:
        target = float(case["check_mass_sum"])
        sums = np.sum(states, axis=1)
        out["max_mass_conservation_drift"] = float(np.max(np.abs(sums - target)))
    if case.get("exact_solution") == "cos_t_and_t":
        t_eval = np.asarray(case["t_eval"], dtype=np.float64)
        exact = np.column_stack([np.cos(t_eval), t_eval])
        denom = np.maximum(np.linalg.norm(exact, axis=1), 1.0e-30)
        per_t = np.linalg.norm(states - exact, axis=1) / denom
        out["exact_max_rel_err"] = float(np.max(per_t))
        out["exact_interior_max_rel_err"] = float(np.max(per_t[1:-1])) if per_t.size > 2 else float(np.max(per_t))
        out["exact_endpoint_rel_err"] = float(per_t[-1])
    elif case.get("exact_solution") == "sin_t_cos_t":
        t_eval = np.asarray(case["t_eval"], dtype=np.float64)
        exact = np.column_stack([np.sin(t_eval), np.cos(t_eval)])
        denom = np.maximum(np.linalg.norm(exact, axis=1), 1.0e-30)
        per_t = np.linalg.norm(states - exact, axis=1) / denom
        out["exact_max_rel_err"] = float(np.max(per_t))
        out["exact_endpoint_rel_err"] = float(per_t[-1])
    elif case.get("kind") == "mol_exported" and case.get("exact") is not None:
        exact_end = np.asarray(case["exact"], dtype=np.float64)
        weights = np.asarray(case["weights"], dtype=np.float64)
        diff = states[-1] - exact_end
        num = float(np.sum(weights * diff * diff))
        den = float(np.sum(weights * exact_end * exact_end))
        out["mol_endpoint_weighted_l2_rel_err"] = math.sqrt(num / max(den, 1.0e-30))
    return out


def compute_exact_event_diagnostics(case: dict[str, Any], events_payload: dict[str, Any] | None) -> dict[str, Any]:
    """Compute exact diagnostic comparisons for Suite E event cases (never used by solver)."""
    if events_payload is None:
        return {}
    cid = case["id"]
    params = dict(case.get("params") or {})
    if cid == "E5_grazing_double_root_events":
        t1 = float(case["t1"])
        double_eps = float(params.get("double_eps", 1.0e-4))
        level_b = float(params.get("tangent_level", 1.0)) - double_eps
        # Exact roots of sin(t) = 1.0 on [0, t1]
        exact_a = []
        k = 0
        while True:
            t_r = 0.5 * math.pi + 2.0 * math.pi * k
            if t_r > t1:
                break
            exact_a.append(t_r)
            k += 1
        # Exact roots of sin(t) = level_b on [0, t1]
        alpha = math.asin(level_b)
        exact_b = []
        k = 0
        while True:
            r1 = alpha + 2.0 * math.pi * k
            r2 = (math.pi - alpha) + 2.0 * math.pi * k
            if r1 > t1:
                break
            exact_b.append(r1)
            if r2 <= t1:
                exact_b.append(r2)
            k += 1
        found_a = events_payload.get("event_A_tangent", {}).get("times", [])
        found_b = events_payload.get("event_B_double_crossing", {}).get("times", [])
        return {
            "exact_event_A_count": len(exact_a),
            "found_event_A_count": len(found_a),
            "exact_event_A_times": exact_a,
            "exact_event_B_count": len(exact_b),
            "found_event_B_count": len(found_b),
            "exact_event_B_times": exact_b,
        }
    if cid == "E4_high_freq_oscillator_events":
        found = events_payload.get("crossing_0p25", {}).get("times", [])
        return {"found_crossing_count": len(found)}
    return {}
