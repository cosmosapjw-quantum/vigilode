"""JAX / Diffrax x64 JIT benchmark runner arms (Tsit5, Kvaerno5, KenCarp4 FFT)
for VIGILODE-ADV-BENCH-20261206.

Enforces:
- jax.config.update("jax_enable_x64", True) BEFORE any JAX array creation
- .block_until_ready() strictly INSIDE the CLOCK_MONOTONIC timed region
- Forward rfft + integration + inverse irfft strictly INSIDE the timed region for C3 FFT
- Exact separation of cold_process_seconds, warmup_wall_seconds, and warm_single_solve_seconds
- Native SaveAt(ts=t_eval) continuous interpolant with zero interior step clipping
"""

from __future__ import annotations

import statistics
import tracemalloc
from typing import Any

import numpy as np

from common import (
    WallCapExceeded,
    case_extra_diagnostics,
    elapsed_s,
    empty_work,
    make_result,
    mono_ns,
    validate_trajectory,
)
from problems import (
    build_jax_c3_fft_operators,
    build_jax_rhs,
    compute_atol,
    ensure_jax,
)

MAX_STEPS = 100_000
KVAERNO_MAX_DENSE_N = 512

# In-process compiled JIT cache for warm --batch sweeps (never used in --mode cold)
_JIT_CACHE: dict[tuple[str, str, int, float, float, int], Any] = {}


def _import_diffrax_stack():
    jax, jnp = ensure_jax()
    # Fail-closed guard against accidental float32 fallback
    if jnp.zeros(1).dtype != jnp.float64:
        raise RuntimeError(f"JAX x64 enforcement failed: default dtype is {jnp.zeros(1).dtype}")
    import diffrax
    import equinox as eqx
    import optimistix as optx

    return jax, jnp, diffrax, eqx, optx


def _make_linear_diag_root_finder(optx, jnp):
    """Exact O(N) diagonal linear solver for Diffrax IMEX KenCarp4 in spectral space.

    For implicit stage equation fn(z) = z - gamma * (lam * z) - rhs = 0,
    fn is exact affine diagonal, so diag(d fn / dz) = fn(z + 1) - fn(z) = 1 - gamma * lam,
    and one Newton step z_new = z - fn(z) / diag_j is exact to machine precision without
    assembling any dense N x N Jacobian.
    """

    class LinearDiagRootFinder(optx.AbstractRootFinder):
        lam_real: Any
        rtol: float = 1.0e-12
        atol: float = 1.0e-12
        norm: Any = optx.max_norm

        def init(self, fn, y, args, options, f_struct, aux_struct, tags):
            return jnp.asarray(False)

        def step(self, fn, y, args, options, state, tags):
            f_val, aux = fn(y, args)
            ones = jnp.ones_like(y)
            f_plus, _ = fn(y + ones, args)
            diag_j = f_plus - f_val
            y_new = y - f_val / diag_j
            return y_new, jnp.asarray(True), aux

        def terminate(self, fn, y, args, options, state, tags):
            return state, optx.RESULTS.successful

        def postprocess(self, fn, y, aux, args, options, state, tags, result):
            return y, aux, {}

    return LinearDiagRootFinder


def _classify_diffrax_result(diffrax, res) -> tuple[bool, str, str]:
    """Map diffrax.RESULTS item to (is_success, canonical_terminal_state, raw_name)."""
    R = diffrax.RESULTS
    if bool(res == R.successful):
        return True, "COMPLETE_OK", "successful"
    if bool(res == R.max_steps_reached):
        return False, "STEP_LIMIT_EXCEEDED", "max_steps_reached"
    if hasattr(R, "max_steps_rejected") and bool(res == R.max_steps_rejected):
        return False, "STEP_LIMIT_EXCEEDED", "max_steps_rejected"
    if hasattr(R, "breakdown") and bool(res == R.breakdown):
        return False, "KRYLOV_EXHAUSTED", "breakdown"

    for name in (
        "dt_min_reached",
        "stagnation",
        "singular",
        "nonlinear_max_steps_reached",
        "nonlinear_divergence",
        "nonfinite",
        "nonfinite_input",
        "conlim",
        "internal_error",
        "event_occurred",
    ):
        if hasattr(R, name) and bool(res == getattr(R, name)):
            return False, "STAGNATION", name
    return False, "STAGNATION", str(res)


def _get_or_build_jit_solver(
    case: dict[str, Any],
    arm: str,
    use_cache: bool,
):
    jax, jnp, diffrax, eqx, optx = _import_diffrax_stack()
    cid = case["id"]
    n = int(case["n"])
    t0 = float(case["t0"])
    t1 = float(case["t1"])
    n_eval = len(case["t_eval"])
    cache_key = (cid, arm, n, t0, t1, n_eval)

    if use_cache and cache_key in _JIT_CACHE:
        return _JIT_CACHE[cache_key]

    if arm == "diffrax_kencarp4_fft_jit":
        if cid != "C3_periodic_burgers_react_n256":
            raise NotImplementedError(
                f"Arm 'diffrax_kencarp4_fft_jit' is only defined for periodic FFT case C3_periodic_burgers_react_n256 (got {cid})"
            )
        lam_pack, from_phys, to_phys, nonstiff_phys = build_jax_c3_fft_operators(case)
        root_finder_cls = _make_linear_diag_root_finder(optx, jnp)
        terms_fft = diffrax.MultiTerm(
            diffrax.ODETerm(lambda t, z, args: from_phys(nonstiff_phys(t, to_phys(z), args))),
            diffrax.ODETerm(lambda t, z, args: lam_pack * z),
        )
        solver_fft = diffrax.KenCarp4(root_finder=root_finder_cls(lam_real=lam_pack))

        @eqx.filter_jit
        def _run_jit(y0_phys, rtol_val, atol_val, ts_val):
            # Forward FFT, integration, and inverse FFT are ALL inside the timed JIT call.
            z0 = from_phys(y0_phys)
            sol = diffrax.diffeqsolve(
                terms_fft,
                solver_fft,
                t0=t0,
                t1=t1,
                dt0=None,
                y0=z0,
                saveat=diffrax.SaveAt(ts=ts_val),
                stepsize_controller=diffrax.PIDController(rtol=rtol_val, atol=atol_val),
                max_steps=MAX_STEPS,
                throw=False,
            )
            ys_phys = jax.vmap(to_phys)(sol.ys)
            return (
                sol.ts,
                ys_phys,
                sol.result,
                sol.stats["num_accepted_steps"],
                sol.stats["num_rejected_steps"],
            )

    elif arm in ("diffrax_tsit5_jit", "diffrax_kvaerno5_jit"):
        f_jax = build_jax_rhs(case)
        if f_jax is None:
            raise NotImplementedError(f"No JAX RHS available for case '{cid}' (n={n})")
        term = diffrax.ODETerm(f_jax)
        solver = diffrax.Tsit5() if arm == "diffrax_tsit5_jit" else diffrax.Kvaerno5()

        @eqx.filter_jit
        def _run_jit(y0_val, rtol_val, atol_val, ts_val):
            sol = diffrax.diffeqsolve(
                term,
                solver,
                t0=t0,
                t1=t1,
                dt0=None,
                y0=y0_val,
                saveat=diffrax.SaveAt(ts=ts_val),
                stepsize_controller=diffrax.PIDController(rtol=rtol_val, atol=atol_val),
                max_steps=MAX_STEPS,
                throw=False,
            )
            return (
                sol.ts,
                sol.ys,
                sol.result,
                sol.stats["num_accepted_steps"],
                sol.stats["num_rejected_steps"],
            )
    else:
        raise ValueError(f"Unknown diffrax arm: {arm}")

    if use_cache:
        _JIT_CACHE[cache_key] = _run_jit
    return _run_jit


def _single_diffrax_call(
    run_jit,
    jax,
    jnp,
    diffrax,
    y0_np: np.ndarray,
    t_eval_np: np.ndarray,
    rtol: float,
    atol: float,
    wall_cap: float,
):
    """Execute one Diffrax JIT solve with CLOCK_MONOTONIC timer covering
    device dispatch, integration, inverse FFT (for C3), block_until_ready(), and host copy."""
    # Fresh immutable arrays each call -> guaranteed full state/history reset
    y0_j = jnp.asarray(y0_np, dtype=jnp.float64)
    ts_j = jnp.asarray(t_eval_np, dtype=jnp.float64)
    rtol_j = jnp.asarray(rtol, dtype=jnp.float64)
    atol_j = jnp.asarray(atol, dtype=jnp.float64)
    jax.block_until_ready((y0_j, ts_j, rtol_j, atol_j))

    t_start_ns = mono_ns()
    ts_out, ys_out, res_out, nacc_out, nrej_out = run_jit(y0_j, rtol_j, atol_j, ts_j)
    # CRITICAL: block_until_ready() MUST be strictly inside the timed region!
    jax.block_until_ready((ts_out, ys_out, res_out, nacc_out, nrej_out))
    ts_host = np.asarray(ts_out, dtype=np.float64)
    ys_host = np.ascontiguousarray(ys_out, dtype=np.float64)
    t_end_ns = mono_ns()

    dt = (t_end_ns - t_start_ns) * 1.0e-9
    ok_res, state_label, raw_res = _classify_diffrax_result(diffrax, res_out)
    nacc = int(nacc_out)
    nrej = int(nrej_out)

    if dt > wall_cap:
        raise WallCapExceeded(f"wall_cap_{wall_cap}s_exceeded_{dt:.4f}s")
    return ts_host, ys_host, ok_res, state_label, raw_res, nacc, nrej, dt


def _make_work(nacc: int, nrej: int) -> dict[str, int | None]:
    w = empty_work()
    w["accepted_steps"] = int(nacc)
    w["rejected_steps"] = int(nrej)
    w["output_clipped_steps"] = 0
    return w


def run_diffrax_job(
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
    cid = case["id"]
    n = int(case["n"])
    t1 = float(case["t1"])
    t_eval_np = np.asarray(case["t_eval"], dtype=np.float64)
    y0_np = np.asarray(case["y0"], dtype=np.float64)

    base_diag: dict[str, Any] = {
        "mode": mode,
        "observer_policy": "diffrax_SaveAt_ts_native_interpolant_no_step_clip",
        "timer": "CLOCK_MONOTONIC_with_block_until_ready",
        "jax_enable_x64": True,
        "max_steps": MAX_STEPS,
        "wall_cap_s": float(wall_cap),
    }
    if arm == "diffrax_kencarp4_fft_jit":
        base_diag["linear_backend"] = "orthonormal_rfft_LinearDiagRootFinder"
        base_diag["timed_scope"] = "rfft_y0_plus_diffeqsolve_plus_irfft_output_plus_block_until_ready"

    # Explicit fail-closed unsupported checks
    if case.get("kind") == "dae_mass_matrix":
        base_diag["unsupported_reason"] = "diffrax_does_not_support_singular_mass_dae"
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="STAGNATION", reached_t_end=False, diagnostics=base_diag,
        )
    if arm == "diffrax_kencarp4_fft_jit" and cid != "C3_periodic_burgers_react_n256":
        base_diag["unsupported_reason"] = "diffrax_kencarp4_fft_jit_only_for_periodic_C3"
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="STAGNATION", reached_t_end=False, diagnostics=base_diag,
        )
    if arm == "diffrax_kvaerno5_jit" and n > KVAERNO_MAX_DENSE_N:
        base_diag["unsupported_reason"] = f"n_{n}_exceeds_diffrax_kvaerno5_dense_ad_limit_{KVAERNO_MAX_DENSE_N}"
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="STAGNATION", reached_t_end=False, diagnostics=base_diag,
        )

    try:
        jax, jnp, diffrax, _, _ = _import_diffrax_stack()
        use_cache = (mode != "cold")
        run_jit = _get_or_build_jit_solver(case, arm, use_cache=use_cache)
    except Exception as exc:
        base_diag["error"] = f"{type(exc).__name__}: {str(exc)[:300]}"
        return make_result(
            arm=arm, case=case, rtol=rtol, atol=atol,
            terminal_state="STAGNATION", reached_t_end=False, diagnostics=base_diag,
        )

    # ---- Mode: cold (fresh process including import + @jax.jit compilation + solve + block_until_ready) ----
    if mode == "cold":
        cold_cap = max(wall_cap, 60.0)
        try:
            ts, ys, ok_res, state_label, raw_res, nacc, nrej, dt = _single_diffrax_call(
                run_jit, jax, jnp, diffrax, y0_np, t_eval_np, rtol, atol, cold_cap,
            )
            cold_s = elapsed_s(proc_start_ns)
            ok_v, v_state, vdiag = validate_trajectory(
                times=ts, states=ys, t_eval=t_eval_np, y0=y0_np, t1=t1, solver_ok=ok_res,
            )
            final_state = "COMPLETE_OK" if (ok_res and ok_v) else (state_label if not ok_res else v_state)
            base_diag.update(vdiag)
            base_diag["diffrax_result"] = raw_res
            base_diag["cold_jit_plus_solve_seconds"] = dt
            base_diag.update(case_extra_diagnostics(case, ys if final_state == "COMPLETE_OK" else None))
            return make_result(
                arm=arm, case=case, rtol=rtol, atol=atol,
                terminal_state=final_state,
                reached_t_end=vdiag["reached_t_end"],
                t_reached=vdiag["t_reached"],
                cold_process_seconds=cold_s,
                states=ys.tolist() if final_state == "COMPLETE_OK" else None,
                work=_make_work(nacc, nrej),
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

    # ---- Mode: alloc (warmup JIT first without tracemalloc, then trace 1 warm solve) ----
    if mode == "alloc":
        warmup_samples: list[float] = []
        try:
            n_w = max(1, int(warmups))
            for w_idx in range(n_w):
                cap_w = max(wall_cap, 60.0) if w_idx == 0 else wall_cap
                _, _, _, _, _, _, _, dt_w = _single_diffrax_call(
                    run_jit, jax, jnp, diffrax, y0_np, t_eval_np, rtol, atol, cap_w,
                )
                warmup_samples.append(dt_w)

            tracemalloc.start()
            try:
                ts, ys, ok_res, state_label, raw_res, nacc, nrej, dt = _single_diffrax_call(
                    run_jit, jax, jnp, diffrax, y0_np, t_eval_np, rtol, atol, wall_cap,
                )
                cur_bytes, peak_bytes = tracemalloc.get_traced_memory()
            finally:
                tracemalloc.stop()

            ok_v, v_state, vdiag = validate_trajectory(
                times=ts, states=ys, t_eval=t_eval_np, y0=y0_np, t1=t1, solver_ok=ok_res,
            )
            final_state = "COMPLETE_OK" if (ok_res and ok_v) else (state_label if not ok_res else v_state)
            base_diag.update(vdiag)
            base_diag["diffrax_result"] = raw_res
            base_diag["warmup_samples_seconds"] = warmup_samples
            base_diag["allocation_metric"] = "python_tracemalloc_peak_bytes"
            base_diag["allocation_note"] = "python_tracemalloc_host_peak_bytes_excluding_xla_cpp_arena"
            base_diag["tracemalloc_current_bytes"] = int(cur_bytes)
            base_diag["tracemalloc_peak_bytes"] = int(peak_bytes)
            base_diag["alloc_audit_wall_seconds"] = dt
            base_diag.update(case_extra_diagnostics(case, ys if final_state == "COMPLETE_OK" else None))
            return make_result(
                arm=arm, case=case, rtol=rtol, atol=atol,
                terminal_state=final_state,
                reached_t_end=vdiag["reached_t_end"],
                t_reached=vdiag["t_reached"],
                warmup_wall_seconds=float(sum(warmup_samples)),
                states=ys.tolist() if final_state == "COMPLETE_OK" else None,
                work=_make_work(nacc, nrej),
                alloc_calls=None,
                alloc_bytes=int(peak_bytes) if final_state == "COMPLETE_OK" else None,
                peak_traced_bytes=int(peak_bytes) if final_state == "COMPLETE_OK" else None,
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

    # ---- Mode: solve / reuse (warmups including JIT compilation + retained warm timed repeats) ----
    warmup_samples: list[float] = []
    timed_samples: list[float] = []
    repeat_hashes: list[str] = []
    canonical_states = None
    canonical_vdiag: dict[str, Any] = {}
    canonical_work = empty_work()
    canonical_raw_res = ""

    try:
        for w_idx in range(max(0, int(warmups))):
            # Allow generous compile budget on warmup 0 so XLA compilation isn't misclassified
            cap_w = max(wall_cap, 60.0) if w_idx == 0 else wall_cap
            ts_w, ys_w, ok_w, st_w, raw_w, nacc_w, nrej_w, dt_w = _single_diffrax_call(
                run_jit, jax, jnp, diffrax, y0_np, t_eval_np, rtol, atol, cap_w,
            )
            warmup_samples.append(dt_w)
            ok_vw, vst_w, vd_w = validate_trajectory(
                times=ts_w, states=ys_w, t_eval=t_eval_np, y0=y0_np, t1=t1, solver_ok=ok_w,
            )
            if not (ok_w and ok_vw):
                fail_st = st_w if not ok_w else vst_w
                base_diag.update(vd_w)
                base_diag["failed_phase"] = f"warmup_{w_idx}"
                base_diag["diffrax_result"] = raw_w
                base_diag["warmup_samples_seconds"] = warmup_samples
                return make_result(
                    arm=arm, case=case, rtol=rtol, atol=atol,
                    terminal_state=fail_st,
                    reached_t_end=vd_w["reached_t_end"],
                    t_reached=vd_w["t_reached"],
                    warmup_wall_seconds=float(sum(warmup_samples)),
                    work=_make_work(nacc_w, nrej_w),
                    diagnostics=base_diag,
                )

        n_rep = max(1, int(repeats))
        for r_idx in range(n_rep):
            ts_r, ys_r, ok_r, st_r, raw_r, nacc_r, nrej_r, dt_r = _single_diffrax_call(
                run_jit, jax, jnp, diffrax, y0_np, t_eval_np, rtol, atol, wall_cap,
            )
            ok_vr, vst_r, vd_r = validate_trajectory(
                times=ts_r, states=ys_r, t_eval=t_eval_np, y0=y0_np, t1=t1, solver_ok=ok_r,
            )
            if not (ok_r and ok_vr):
                fail_st = st_r if not ok_r else vst_r
                base_diag.update(vd_r)
                base_diag["failed_phase"] = f"repeat_{r_idx}"
                base_diag["diffrax_result"] = raw_r
                base_diag["warmup_samples_seconds"] = warmup_samples
                return make_result(
                    arm=arm, case=case, rtol=rtol, atol=atol,
                    terminal_state=fail_st,
                    reached_t_end=vd_r["reached_t_end"],
                    t_reached=vd_r["t_reached"],
                    warmup_wall_seconds=float(sum(warmup_samples)),
                    work=_make_work(nacc_r, nrej_r),
                    diagnostics=base_diag,
                )
            timed_samples.append(dt_r)
            if vd_r["trajectory_sha256"] is not None:
                repeat_hashes.append(vd_r["trajectory_sha256"])
            if r_idx == 0:
                canonical_states = ys_r
                canonical_vdiag = vd_r
                canonical_work = _make_work(nacc_r, nrej_r)
                canonical_raw_res = raw_r

        med_s = float(statistics.median(timed_samples))
        base_diag.update(canonical_vdiag)
        base_diag["diffrax_result"] = canonical_raw_res
        base_diag["warmup_samples_seconds"] = warmup_samples
        base_diag["all_repeats_bit_identical"] = bool(len(set(repeat_hashes)) <= 1)
        base_diag.update(case_extra_diagnostics(case, canonical_states))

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
            work=canonical_work,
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
