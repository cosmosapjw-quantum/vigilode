"""SciPy solve_ivp benchmark runner arms (LSODA, Radau, BDF, DOP853, Events)
for VIGILODE-ADV-BENCH-20261206.
"""

from __future__ import annotations

import statistics
import tracemalloc
from typing import Any

import numpy as np
import scipy.integrate

from common import (
    WallCapExceeded,
    case_extra_diagnostics,
    compute_exact_event_diagnostics,
    elapsed_s,
    empty_work,
    make_result,
    mono_ns,
    validate_trajectory,
)
from problems import ProblemNumPy, build_numpy_problem, compute_atol

ARM_TO_METHOD = {
    "scipy_lsoda": "LSODA",
    "scipy_radau": "Radau",
    "scipy_bdf": "BDF",
    "scipy_dop853": "DOP853",
    "scipy_events": "Radau",
    "scipy_events_radau": "Radau",
    "scipy_events_dop853": "DOP853",
}


def _classify_scipy_failure(sol_status: int, message: str) -> str:
    msg = (message or "").lower()
    if "maximum number of steps" in msg or "mxstep" in msg or "step limit" in msg:
        return "STEP_LIMIT_EXCEEDED"
    if "krylov" in msg or "gmres" in msg or "bicg" in msg:
        return "KRYLOV_EXHAUSTED"
    return "STAGNATION"


def _extract_events(
    prob: ProblemNumPy,
    sol: Any,
) -> dict[str, Any] | None:
    if not prob.events or sol.t_events is None:
        return None
    out: dict[str, Any] = {}
    for idx, (ev_name, _) in enumerate(prob.events):
        te = np.asarray(sol.t_events[idx], dtype=np.float64)
        ye = np.asarray(sol.y_events[idx], dtype=np.float64) if sol.y_events is not None else np.empty((0, prob.n))
        out[ev_name] = {
            "count": int(te.size),
            "times": te.tolist() if te.size > 0 and np.isfinite(te).all() else [],
            "states": ye.tolist() if ye.size > 0 and np.isfinite(ye).all() else [],
        }
    return out


def _single_scipy_solve(
    prob: ProblemNumPy,
    arm: str,
    rtol: float,
    atol: float,
    wall_cap: float,
) -> tuple[Any, np.ndarray, np.ndarray, dict[str, Any] | None, float]:
    method = ARM_TO_METHOD[arm]
    is_events_arm = arm.startswith("scipy_events")
    use_jac = method in ("Radau", "BDF", "LSODA")
    wall_cap_ns = int(wall_cap * 1.0e9)

    t_start_ns = mono_ns()
    deadline_ns = t_start_ns + wall_cap_ns

    rhs_fn = prob.rhs

    def fun(t: float, y: np.ndarray) -> np.ndarray:
        if mono_ns() > deadline_ns:
            raise WallCapExceeded(f"wall_cap_{wall_cap}s_exceeded_in_rhs")
        return rhs_fn(t, y)

    kwargs: dict[str, Any] = {
        "method": method,
        "t_eval": prob.t_eval,
        "rtol": rtol,
        "atol": atol,
    }

    if use_jac:
        if method == "LSODA":
            if prob.jac_dense is not None:
                j_fn = prob.jac_dense

                def jac(t: float, y: np.ndarray):
                    if mono_ns() > deadline_ns:
                        raise WallCapExceeded(f"wall_cap_{wall_cap}s_exceeded_in_jac")
                    return j_fn(t, y)

                kwargs["jac"] = jac
            elif prob.jac_banded is not None and prob.lband is not None and prob.uband is not None:
                j_fn = prob.jac_banded

                def jac(t: float, y: np.ndarray):
                    if mono_ns() > deadline_ns:
                        raise WallCapExceeded(f"wall_cap_{wall_cap}s_exceeded_in_jac")
                    return j_fn(t, y)

                kwargs["jac"] = jac
                kwargs["lband"] = int(prob.lband)
                kwargs["uband"] = int(prob.uband)
            else:
                raise NotImplementedError("scipy_lsoda requires dense or banded Jacobian; sparse 2D not supported")
        else:
            if prob.prefer_sparse_jac and prob.jac_sparse is not None:
                j_fn = prob.jac_sparse
            elif prob.jac_dense is not None:
                j_fn = prob.jac_dense
            elif prob.jac_sparse is not None:
                j_fn = prob.jac_sparse
            else:
                j_fn = None

            if j_fn is not None:
                def jac(t: float, y: np.ndarray):
                    if mono_ns() > deadline_ns:
                        raise WallCapExceeded(f"wall_cap_{wall_cap}s_exceeded_in_jac")
                    return j_fn(t, y)

                kwargs["jac"] = jac

    if is_events_arm:
        if not prob.events:
            raise NotImplementedError(f"Arm '{arm}' requires an event case (E4 or E5)")
        kwargs["events"] = [ev_fn for _, ev_fn in prob.events]

    y0_fresh = prob.y0.copy()
    sol = scipy.integrate.solve_ivp(fun, (prob.t0, prob.t1), y0_fresh, **kwargs)
    times = np.asarray(sol.t, dtype=np.float64).copy()
    states = np.ascontiguousarray(sol.y.T, dtype=np.float64) if sol.y.size > 0 else np.empty((0, prob.n), dtype=np.float64)
    events_payload = _extract_events(prob, sol) if is_events_arm else None
    t_end_ns = mono_ns()

    dt = (t_end_ns - t_start_ns) * 1.0e-9
    if dt > wall_cap:
        raise WallCapExceeded(f"wall_cap_{wall_cap}s_exceeded_after_solve_{dt:.4f}s")
    return sol, times, states, events_payload, dt


def _extract_work(sol: Any) -> dict[str, int | None]:
    w = empty_work()
    w["rhs_evals"] = int(sol.nfev) if getattr(sol, "nfev", None) is not None else None
    w["jac_evals"] = int(sol.njev) if getattr(sol, "njev", None) is not None else None
    w["factorizations"] = int(sol.nlu) if getattr(sol, "nlu", None) is not None else None
    w["output_clipped_steps"] = 0
    return w


def run_scipy_job(
    *,
    case: dict[str, Any],
    arm: str,
    mode: str,
    rtol: float,
    repeats: int,
    warmups: int,
    wall_cap: float,
    proc_start_ns: int,
) -> dict[str, Any]:
    atol = compute_atol(case, rtol)
    prob = build_numpy_problem(case)
    method = ARM_TO_METHOD[arm]

    base_diag: dict[str, Any] = {
        "mode": mode,
        "scipy_method": method,
        "observer_policy": "native_t_eval_dense_interpolant_no_step_clip",
        "timer": "CLOCK_MONOTONIC",
        "wall_cap_s": float(wall_cap),
    }

    # Explicit fail-closed unsupported checks
    if prob.is_dae:
        base_diag["unsupported_reason"] = "scipy_solve_ivp_does_not_support_singular_mass_dae"
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="STAGNATION", reached_t_end=False, diagnostics=base_diag,
        )
    if arm.startswith("scipy_events") and not prob.events:
        base_diag["unsupported_reason"] = "scipy_events_requires_suite_e_event_case"
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="STAGNATION", reached_t_end=False, diagnostics=base_diag,
        )
    if arm == "scipy_lsoda" and prob.jac_dense is None and prob.jac_banded is None:
        base_diag["unsupported_reason"] = "scipy_lsoda_requires_dense_or_banded_jacobian"
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="STAGNATION", reached_t_end=False, diagnostics=base_diag,
        )

    # ---- Mode: reuse (supports Brusselator b_reuse_seq or generic workspace reuse) ----
    if mode == "reuse":
        b_seq = (case.get("params") or {}).get("b_reuse_seq")
        if b_seq:
            return _run_scipy_brusselator_reuse(
                case=case, arm=arm, rtol=rtol, atol=atol,
                repeats=repeats, warmups=warmups, wall_cap=wall_cap,
                b_seq=[float(b) for b in b_seq], base_diag=base_diag,
            )
        # Generic reuse fallback: reuse ProblemNumPy across repeats
        mode_eff = "solve"
    else:
        mode_eff = mode

    # ---- Mode: cold ----
    if mode_eff == "cold":
        try:
            sol, times, states, events_payload, dt = _single_scipy_solve(prob, arm, rtol, atol, wall_cap)
            cold_s = elapsed_s(proc_start_ns)
            ok, state_label, vdiag = validate_trajectory(
                times=times, states=states, t_eval=prob.t_eval, y0=prob.y0, t1=prob.t1, solver_ok=bool(sol.success),
            )
            if not ok and not sol.success:
                state_label = _classify_scipy_failure(int(sol.status), str(sol.message))
            base_diag.update(vdiag)
            base_diag["scipy_status"] = int(sol.status)
            base_diag["scipy_message"] = str(sol.message)
            base_diag["cold_solve_only_seconds"] = dt
            base_diag.update(case_extra_diagnostics(case, states if ok else None))
            base_diag.update(compute_exact_event_diagnostics(case, events_payload))
            return make_result(
                arm=arm, case=case, rtol=rtol, atol=atol,
                terminal_state=state_label,
                reached_t_end=vdiag["reached_t_end"],
                t_reached=vdiag["t_reached"],
                cold_process_seconds=cold_s,
                states=states.tolist() if ok else None,
                work=_extract_work(sol),
                events=events_payload,
                diagnostics=base_diag,
            )
        except WallCapExceeded as exc:
            base_diag["timeout_message"] = str(exc)
            return make_result(
                arm=arm, case=case, rtol=rtol, atol=atol,
                terminal_state="TIMEOUT_INCOMPLETE", reached_t_end=False,
                cold_process_seconds=elapsed_s(proc_start_ns),
                diagnostics=base_diag,
            )
        except Exception as exc:
            base_diag["error"] = f"{type(exc).__name__}: {str(exc)[:300]}"
            return make_result(
                arm=arm, case=case, rtol=rtol, atol=atol,
                terminal_state="STAGNATION", reached_t_end=False,
                cold_process_seconds=elapsed_s(proc_start_ns),
                diagnostics=base_diag,
            )

    # ---- Mode: alloc (tracemalloc ONLY here, never in solve/cold/reuse) ----
    if mode_eff == "alloc":
        try:
            warmup_times = []
            for _ in range(max(0, warmups)):
                _, _, _, _, dw = _single_scipy_solve(prob, arm, rtol, atol, wall_cap)
                warmup_times.append(dw)
            tracemalloc.start()
            try:
                sol, times, states, events_payload, dt = _single_scipy_solve(prob, arm, rtol, atol, wall_cap)
                cur_bytes, peak_bytes = tracemalloc.get_traced_memory()
            finally:
                tracemalloc.stop()

            ok, state_label, vdiag = validate_trajectory(
                times=times, states=states, t_eval=prob.t_eval, y0=prob.y0, t1=prob.t1, solver_ok=bool(sol.success),
            )
            if not ok and not sol.success:
                state_label = _classify_scipy_failure(int(sol.status), str(sol.message))
            base_diag.update(vdiag)
            base_diag["scipy_status"] = int(sol.status)
            base_diag["scipy_message"] = str(sol.message)
            base_diag["allocation_metric"] = "python_tracemalloc_peak_bytes"
            base_diag["tracemalloc_current_bytes"] = int(cur_bytes)
            base_diag["tracemalloc_peak_bytes"] = int(peak_bytes)
            base_diag["alloc_audit_wall_seconds"] = dt
            base_diag.update(case_extra_diagnostics(case, states if ok else None))
            base_diag.update(compute_exact_event_diagnostics(case, events_payload))
            return make_result(
                arm=arm, case=case, rtol=rtol, atol=atol,
                terminal_state=state_label,
                reached_t_end=vdiag["reached_t_end"],
                t_reached=vdiag["t_reached"],
                warmup_wall_seconds=float(sum(warmup_times)) if warmup_times else 0.0,
                states=states.tolist() if ok else None,
                work=_extract_work(sol),
                alloc_calls=None,
                alloc_bytes=int(peak_bytes) if ok else None,
                peak_traced_bytes=int(peak_bytes) if ok else None,
                events=events_payload,
                diagnostics=base_diag,
            )
        except WallCapExceeded as exc:
            base_diag["timeout_message"] = str(exc)
            return make_result(
                arm=arm, case=case, rtol=rtol, atol=atol,
                terminal_state="TIMEOUT_INCOMPLETE", reached_t_end=False,
                diagnostics=base_diag,
            )
        except Exception as exc:
            base_diag["error"] = f"{type(exc).__name__}: {str(exc)[:300]}"
            return make_result(
                arm=arm, case=case, rtol=rtol, atol=atol,
                terminal_state="STAGNATION", reached_t_end=False,
                diagnostics=base_diag,
            )

    # ---- Mode: solve (warmups + retained timed repeats) ----
    warmup_samples: list[float] = []
    timed_samples: list[float] = []
    repeat_hashes: list[str] = []
    canonical_sol = None
    canonical_states = None
    canonical_events = None
    canonical_vdiag: dict[str, Any] = {}

    try:
        for w_idx in range(max(0, warmups)):
            sol_w, t_w, y_w, ev_w, dt_w = _single_scipy_solve(prob, arm, rtol, atol, wall_cap)
            warmup_samples.append(dt_w)
            ok_w, st_w, vd_w = validate_trajectory(
                times=t_w, states=y_w, t_eval=prob.t_eval, y0=prob.y0, t1=prob.t1, solver_ok=bool(sol_w.success),
            )
            if not ok_w:
                if not sol_w.success:
                    st_w = _classify_scipy_failure(int(sol_w.status), str(sol_w.message))
                base_diag.update(vd_w)
                base_diag["failed_phase"] = f"warmup_{w_idx}"
                base_diag["scipy_status"] = int(sol_w.status)
                base_diag["scipy_message"] = str(sol_w.message)
                base_diag["warmup_samples_seconds"] = warmup_samples
                return make_result(
                    arm=arm, case=case, rtol=rtol, atol=atol,
                    terminal_state=st_w,
                    reached_t_end=vd_w["reached_t_end"],
                    t_reached=vd_w["t_reached"],
                    warmup_wall_seconds=float(sum(warmup_samples)),
                    work=_extract_work(sol_w),
                    events=ev_w,
                    diagnostics=base_diag,
                )

        n_rep = max(1, int(repeats))
        for r_idx in range(n_rep):
            sol_r, t_r, y_r, ev_r, dt_r = _single_scipy_solve(prob, arm, rtol, atol, wall_cap)
            ok_r, st_r, vd_r = validate_trajectory(
                times=t_r, states=y_r, t_eval=prob.t_eval, y0=prob.y0, t1=prob.t1, solver_ok=bool(sol_r.success),
            )
            if not ok_r:
                if not sol_r.success:
                    st_r = _classify_scipy_failure(int(sol_r.status), str(sol_r.message))
                base_diag.update(vd_r)
                base_diag["failed_phase"] = f"repeat_{r_idx}"
                base_diag["scipy_status"] = int(sol_r.status)
                base_diag["scipy_message"] = str(sol_r.message)
                base_diag["warmup_samples_seconds"] = warmup_samples
                return make_result(
                    arm=arm, case=case, rtol=rtol, atol=atol,
                    terminal_state=st_r,
                    reached_t_end=vd_r["reached_t_end"],
                    t_reached=vd_r["t_reached"],
                    warmup_wall_seconds=float(sum(warmup_samples)),
                    work=_extract_work(sol_r),
                    events=ev_r,
                    diagnostics=base_diag,
                )
            timed_samples.append(dt_r)
            if vd_r["trajectory_sha256"] is not None:
                repeat_hashes.append(vd_r["trajectory_sha256"])
            if r_idx == 0:
                canonical_sol = sol_r
                canonical_states = y_r
                canonical_events = ev_r
                canonical_vdiag = vd_r

        med_s = float(statistics.median(timed_samples))
        base_diag.update(canonical_vdiag)
        base_diag["scipy_status"] = int(canonical_sol.status)
        base_diag["scipy_message"] = str(canonical_sol.message)
        base_diag["warmup_samples_seconds"] = warmup_samples
        base_diag["all_repeats_bit_identical"] = bool(len(set(repeat_hashes)) <= 1)
        base_diag.update(case_extra_diagnostics(case, canonical_states))
        base_diag.update(compute_exact_event_diagnostics(case, canonical_events))

        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="COMPLETE_OK",
            reached_t_end=True,
            t_reached=canonical_vdiag["t_reached"],
            warm_single_solve_seconds=med_s,
            timed_samples_seconds=timed_samples,
            warmup_wall_seconds=float(sum(warmup_samples)),
            workspace_reuse_solve_seconds=med_s if mode == "reuse" else None,
            states=canonical_states.tolist(),
            work=_extract_work(canonical_sol),
            events=canonical_events,
            diagnostics=base_diag,
        )
    except WallCapExceeded as exc:
        base_diag["timeout_message"] = str(exc)
        base_diag["warmup_samples_seconds"] = warmup_samples
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="TIMEOUT_INCOMPLETE", reached_t_end=False,
            warmup_wall_seconds=float(sum(warmup_samples)) if warmup_samples else None,
            diagnostics=base_diag,
        )
    except Exception as exc:
        base_diag["error"] = f"{type(exc).__name__}: {str(exc)[:300]}"
        base_diag["warmup_samples_seconds"] = warmup_samples
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="STAGNATION", reached_t_end=False,
            warmup_wall_seconds=float(sum(warmup_samples)) if warmup_samples else None,
            diagnostics=base_diag,
        )


def _run_scipy_brusselator_reuse(
    *,
    case: dict[str, Any],
    arm: str,
    rtol: float,
    atol: float,
    repeats: int,
    warmups: int,
    wall_cap: float,
    b_seq: list[float],
    base_diag: dict[str, Any],
) -> dict[str, Any]:
    """Workspace-reuse sweep over Brusselator parameter B sequence (e.g., [2.8, 2.9, 3.0, 3.1, 3.2])."""
    probs = {b_val: build_numpy_problem(case, param_overrides={"b": b_val}) for b_val in b_seq}
    b_canon = 3.0 if 3.0 in probs else b_seq[len(b_seq) // 2]

    warmup_samples: list[float] = []
    sweep_per_solve_samples: list[float] = []
    per_b_times: dict[str, list[float]] = {f"{b:.2f}": [] for b in b_seq}
    canon_sol = None
    canon_states = None
    canon_vdiag: dict[str, Any] = {}

    try:
        for _ in range(max(0, warmups)):
            sol_w, t_w, y_w, _, dt_w = _single_scipy_solve(probs[b_canon], arm, rtol, atol, wall_cap)
            warmup_samples.append(dt_w)
            ok_w, st_w, vd_w = validate_trajectory(
                times=t_w, states=y_w, t_eval=probs[b_canon].t_eval,
                y0=probs[b_canon].y0, t1=probs[b_canon].t1, solver_ok=bool(sol_w.success),
            )
            if not ok_w:
                base_diag.update(vd_w)
                return make_result(
                    arm=arm, case=case, rtol=rtol, atol=atol,
                    terminal_state=st_w if sol_w.success else _classify_scipy_failure(int(sol_w.status), str(sol_w.message)),
                    reached_t_end=vd_w["reached_t_end"], t_reached=vd_w["t_reached"],
                    warmup_wall_seconds=float(sum(warmup_samples)),
                    diagnostics=base_diag,
                )

        n_rep = max(1, int(repeats))
        for r_idx in range(n_rep):
            for b_val in b_seq:
                p_b = probs[b_val]
                sol_r, t_r, y_r, _, dt_r = _single_scipy_solve(p_b, arm, rtol, atol, wall_cap)
                ok_r, st_r, vd_r = validate_trajectory(
                    times=t_r, states=y_r, t_eval=p_b.t_eval, y0=p_b.y0, t1=p_b.t1, solver_ok=bool(sol_r.success),
                )
                if not ok_r:
                    base_diag.update(vd_r)
                    base_diag["failed_b"] = b_val
                    return make_result(
                        arm=arm, case=case, rtol=rtol, atol=atol,
                        terminal_state=st_r if sol_r.success else _classify_scipy_failure(int(sol_r.status), str(sol_r.message)),
                        reached_t_end=vd_r["reached_t_end"], t_reached=vd_r["t_reached"],
                        warmup_wall_seconds=float(sum(warmup_samples)),
                        diagnostics=base_diag,
                    )
                sweep_per_solve_samples.append(dt_r)
                per_b_times[f"{b_val:.2f}"].append(dt_r)
                if r_idx == 0 and b_val == b_canon:
                    canon_sol = sol_r
                    canon_states = y_r
                    canon_vdiag = vd_r

        med_reuse = float(statistics.median(sweep_per_solve_samples))
        base_diag.update(canon_vdiag)
        base_diag["reuse_b_sequence"] = b_seq
        base_diag["reuse_per_b_median_seconds"] = {k: float(statistics.median(v)) for k, v in per_b_times.items()}
        base_diag["warmup_samples_seconds"] = warmup_samples
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="COMPLETE_OK",
            reached_t_end=True,
            t_reached=canon_vdiag["t_reached"],
            warm_single_solve_seconds=float(statistics.median(per_b_times[f"{b_canon:.2f}"])),
            timed_samples_seconds=sweep_per_solve_samples,
            warmup_wall_seconds=float(sum(warmup_samples)),
            workspace_reuse_solve_seconds=med_reuse,
            states=canon_states.tolist(),
            work=_extract_work(canon_sol),
            diagnostics=base_diag,
        )
    except WallCapExceeded as exc:
        base_diag["timeout_message"] = str(exc)
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="TIMEOUT_INCOMPLETE", reached_t_end=False,
            warmup_wall_seconds=float(sum(warmup_samples)) if warmup_samples else None,
            diagnostics=base_diag,
        )
    except Exception as exc:
        base_diag["error"] = f"{type(exc).__name__}: {str(exc)[:300]}"
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="STAGNATION", reached_t_end=False,
            diagnostics=base_diag,
        )
