//! Dual-Epoch v2 constructor-delta witness contracts (Gate G-E2-3).
//!
//! Explicitly witnesses and quantifies the documented setup, memory, and
//! eager-allocation non-equivalences in [`Rodas5pMfFastWorkspace::new`]
//! relative to Epoch v1 (`9daf78fdb`):
//! 1. Unconditional computation of 8-stage `frg_eta_weights` via
//!    `allocate_transpose_stage_tolerances`, even when `frg_current_w` is `None`.
//! 2. Eager pre-allocation of `jvp_operator` (`Arc<JvpOperator>` + `Vec<f64>`
//!    state copy + `next_operator_token()` increment) with `0` user `jvp` or
//!    `rhs` callback invocations during `new()`.
//! 3. Transparent recording of inline struct size (`size_of`) and retained heap
//!    bytes (`krylov_workspace_bytes`), plus verification that prewarmed hot-loop
//!    integration steps under the shipped policy execute with `0` heap
//!    allocations while setup allocation count is explicitly non-zero.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rodas5p_core::frg_imex_algebra::allocate_transpose_stage_tolerances;
use rodas5p_core::{
    InitialGuess, LinearOperator, LinearSolverConfig, WorkCounters, rodas5p_coefficients,
};
use rodas5p_integrators::{
    KrylovWorkspaceOptions, MfStageSolvePolicy, OdeProblem, Rodas5pMfFastWorkspace, RoutingOptions,
};
use serde_json::json;

struct CountingAlloc;

thread_local! {
    static COUNT_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
    static THREAD_ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
    static THREAD_ALLOC_BYTES: Cell<usize> = const { Cell::new(0) };
}

fn record_alloc_event(bytes: usize) {
    let _ = COUNT_THIS_THREAD.try_with(|flag| {
        if flag.get() {
            let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            let _ = THREAD_ALLOC_BYTES.try_with(|acc| acc.set(acc.get() + bytes));
        }
    });
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record_alloc_event(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record_alloc_event(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record_alloc_event(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

#[derive(Clone, Copy, Debug)]
struct AllocStats {
    count: usize,
    bytes: usize,
}

fn count_allocs_on_thread<T>(f: impl FnOnce() -> T) -> (T, AllocStats) {
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    THREAD_ALLOC_COUNT.with(|cnt| cnt.set(0));
    THREAD_ALLOC_BYTES.with(|acc| acc.set(0));
    COUNT_THIS_THREAD.with(|flag| flag.set(true));
    let out = f();
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    let stats = AllocStats {
        count: THREAD_ALLOC_COUNT.with(Cell::get),
        bytes: THREAD_ALLOC_BYTES.with(Cell::get),
    };
    (out, stats)
}

fn linear_cfg() -> LinearSolverConfig {
    let mut cfg = RoutingOptions::default().matrix_free;
    cfg.x0_strategy = InitialGuess::Zero;
    cfg
}

fn counted_diagonal_decay_8d() -> (OdeProblem, [f64; 8], Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let lambda = [-1.0, -5.0, -25.0, -100.0, -200.0, -400.0, -800.0, -1000.0];
    let n = lambda.len();
    let rhs_calls = Arc::new(AtomicUsize::new(0));
    let jvp_calls = Arc::new(AtomicUsize::new(0));

    let rhs_counter = Arc::clone(&rhs_calls);
    let rhs_lambda = lambda;
    let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
        rhs_counter.fetch_add(1, Ordering::SeqCst);
        for ((dst, &lam), &yi) in out.iter_mut().zip(&rhs_lambda).zip(y) {
            *dst = lam * yi;
        }
        Ok(())
    });

    let jvp_counter = Arc::clone(&jvp_calls);
    let jvp_lambda = lambda;
    let jvp = Arc::new(move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
        jvp_counter.fetch_add(1, Ordering::SeqCst);
        for ((dst, &lam), &vi) in out.iter_mut().zip(&jvp_lambda).zip(v) {
            *dst = lam * vi;
        }
        Ok(())
    });

    let problem = OdeProblem::new(
        "epoch-v2-ctor-delta-decay-8d",
        n,
        rhs,
        None,
        None,
        Some(jvp),
        None,
        true,
        None,
        None,
    )
    .expect("valid 8d matrix-free decay problem");
    let y0 = [1.0, -0.4, 0.2, 0.9, -0.3, 0.7, 0.1, -0.8];
    (problem, y0, rhs_calls, jvp_calls)
}

fn expected_rodas5p_frg_eta_weights() -> [f64; 8] {
    let coeffs = rodas5p_coefficients().expect("RODAS5P coefficients");
    assert_eq!(coeffs.stages(), 8);
    let mut beta = [[0.0_f64; 8]; 8];
    for (i, beta_row) in beta.iter_mut().enumerate().skip(1) {
        for (j, beta_ij) in beta_row.iter_mut().enumerate().take(i) {
            *beta_ij = coeffs.a[(i, j)].abs() + (coeffs.c_matrix[(i, j)] * coeffs.gamma).abs();
        }
    }
    let mut b_main = [0.0_f64; 8];
    let mut b_err = [0.0_f64; 8];
    for ((m, e), (&b_i, &bt_i)) in b_main
        .iter_mut()
        .zip(&mut b_err)
        .zip(coeffs.b.iter().zip(&coeffs.btilde))
    {
        *m = b_i;
        *e = b_i - bt_i;
    }
    let sens =
        allocate_transpose_stage_tolerances(&beta, &b_main, &b_err, 1.0, &[1.0; 8], 1.0, 1e-6, 1e6)
            .expect("RODAS5P transpose stage tolerances");
    let min_eta = sens.eta.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(min_eta.is_finite() && min_eta > 0.0);
    let mut weights = [1.0_f64; 8];
    for (dst, &eta_i) in weights.iter_mut().zip(&sens.eta) {
        *dst = (eta_i / min_eta).clamp(1.0, 2.5);
    }
    weights
}

fn retained_bytes_json(ws: &Rodas5pMfFastWorkspace) -> serde_json::Value {
    let kb = ws.krylov_workspace_bytes();
    let cw_bytes = ws.current_w_projection_bytes();
    let dq_bytes = ws.directional_quadratic_workspace_bytes();
    let snap_bytes = ws.attempt_snapshot().retained_bytes();
    let combined =
        kb.total() + kb.driver_scratch_bytes + kb.cached_state_bytes + cw_bytes + dq_bytes;
    json!({
        "krylov_total_bytes": kb.total(),
        "driver_scratch_bytes": kb.driver_scratch_bytes,
        "cached_state_bytes": kb.cached_state_bytes,
        "gmres_bytes": kb.gmres_bytes,
        "least_squares_bytes": kb.least_squares_bytes,
        "lgmres_bytes": kb.lgmres_bytes,
        "gcrodr_bytes": kb.gcrodr_bytes,
        "staged_bytes": kb.staged_bytes,
        "lgmres_into_bytes": kb.lgmres_into_bytes,
        "attempt_snapshot_bytes": snap_bytes,
        "current_w_projection_bytes": cw_bytes,
        "directional_quadratic_workspace_bytes": dq_bytes,
        "combined_reported_retained_bytes": combined
    })
}

#[test]
fn constructor_delta_quantifies_eager_allocations_zero_jvp_calls_and_frg_weights() {
    let (problem, y0, rhs_calls, jvp_calls) = counted_diagonal_decay_8d();
    let lin = linear_cfg();
    assert!(problem.supports_matrix_free_jvp());

    let tok_before = LinearOperator::token(
        problem
            .linearize_matrix_free(0.0, &y0)
            .expect("probe linearization before new")
            .as_ref(),
    );
    assert_eq!(jvp_calls.load(Ordering::SeqCst), 0);

    let (ws_res, ctor_alloc) =
        count_allocs_on_thread(|| Rodas5pMfFastWorkspace::new(&problem, &lin));
    let ws = ws_res.expect("Rodas5pMfFastWorkspace::new");

    let tok_after = LinearOperator::token(
        problem
            .linearize_matrix_free(0.0, &y0)
            .expect("probe linearization after new")
            .as_ref(),
    );

    // 1. User callbacks are NEVER invoked during constructor eager JvpOperator setup.
    assert_eq!(
        rhs_calls.load(Ordering::SeqCst),
        0,
        "Rodas5pMfFastWorkspace::new must invoke rhs 0 times"
    );
    assert_eq!(
        jvp_calls.load(Ordering::SeqCst),
        0,
        "Rodas5pMfFastWorkspace::new must invoke jvp 0 times during eager linearization"
    );

    // 2. Eager allocation and operator-token consumption are explicitly non-zero.
    assert!(
        ctor_alloc.count > 0 && ctor_alloc.bytes > 0,
        "Rodas5pMfFastWorkspace::new must report positive setup allocations"
    );
    let token_delta = tok_after.saturating_sub(tok_before);
    assert!(
        token_delta >= 2,
        "eager JvpOperator::new must advance operator token by >= 2 (got {token_delta})"
    );

    // 3. All opt-in flags default to disabled, yet frg_eta_weights is computed unconditionally.
    assert!(ws.frg_current_w().is_none());
    assert!(ws.g3_current_w().is_none());
    assert_eq!(ws.stage_solve_policy(), MfStageSolvePolicy::Shipped);

    let actual_weights = ws.frg_eta_weights();
    let expected_weights = expected_rodas5p_frg_eta_weights();
    for (stage_idx, (&actual, &expected)) in
        actual_weights.iter().zip(&expected_weights).enumerate()
    {
        assert!(
            actual.is_finite() && (1.0..=2.5).contains(&actual),
            "frg_eta_weights[{stage_idx}] out of [1.0, 2.5]: {actual}"
        );
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "frg_eta_weights[{stage_idx}] mismatch vs independent transpose sensitivity calculation"
        );
    }
    let min_w = actual_weights.iter().copied().fold(f64::INFINITY, f64::min);
    let max_w = actual_weights
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(min_w.to_bits(), 1.0_f64.to_bits());
    assert!(
        max_w > 1.0,
        "RODAS5P 8-stage transpose sensitivity weights must be non-uniform (max={max_w})"
    );

    // 4. Inline struct size and retained workspace bytes are positive and transparently logged.
    let inline_bytes = std::mem::size_of::<Rodas5pMfFastWorkspace>();
    let retained_after_new = ws.krylov_workspace_bytes();
    assert!(inline_bytes > 0);
    assert!(retained_after_new.driver_scratch_bytes > 0);
    assert_eq!(
        retained_after_new.cached_state_bytes,
        problem.dimension * std::mem::size_of::<f64>()
    );

    let payload = json!({
        "schema": "vigilode.epoch-v2.constructor-delta.v1",
        "phase": "constructor_new",
        "problem_dimension": problem.dimension,
        "workspace_inline_size_bytes": inline_bytes,
        "constructor_alloc_count": ctor_alloc.count,
        "constructor_alloc_bytes": ctor_alloc.bytes,
        "constructor_rhs_calls": rhs_calls.load(Ordering::SeqCst),
        "constructor_jvp_calls": jvp_calls.load(Ordering::SeqCst),
        "eager_operator_token_delta": token_delta,
        "stage_solve_policy": "Shipped",
        "frg_current_w_enabled": false,
        "g3_current_w_enabled": false,
        "frg_eta_weights": actual_weights,
        "retained_bytes": retained_bytes_json(&ws),
        "setup_memory_equivalence_with_v1_claimed": false
    });
    println!("EPOCH_V2_CONSTRUCTOR_DELTA {payload}");
}

#[test]
fn prewarmed_shipped_hot_loop_zero_alloc_while_setup_nonzero() {
    let (problem, y0, rhs_calls, jvp_calls) = counted_diagonal_decay_8d();
    let lin = linear_cfg();

    let (ws_res, setup_alloc) = count_allocs_on_thread(|| {
        let mut ws = Rodas5pMfFastWorkspace::new(&problem, &lin)?;
        ws.set_krylov_workspace(KrylovWorkspaceOptions::ls_workspace())?;
        Ok::<_, rodas5p_core::CoreError>(ws)
    });
    let mut ws = ws_res.expect("workspace setup");
    assert_eq!(ws.stage_solve_policy(), MfStageSolvePolicy::Shipped);
    assert!(ws.frg_current_w().is_none());
    assert!(ws.g3_current_w().is_none());
    assert_eq!(rhs_calls.load(Ordering::SeqCst), 0);
    assert_eq!(jvp_calls.load(Ordering::SeqCst), 0);
    assert!(
        setup_alloc.count > 0 && setup_alloc.bytes > 0,
        "setup allocation count must be > 0 (no false setup equivalence with Epoch v1)"
    );

    // Warm up GMRES + least-squares buffers across 2 attempts so capacities stabilize.
    let mut ctr = WorkCounters::default();
    let mut y = y0;
    let h = 0.01_f64;
    let (_, warmup_alloc) = count_allocs_on_thread(|| {
        for step in 0..2_usize {
            let err = ws
                .attempt(
                    &problem,
                    step as f64 * h,
                    &y,
                    h,
                    step == 0,
                    None,
                    1.0e-11,
                    1.0e-9,
                    &mut ctr,
                )
                .expect("warmup attempt");
            assert!(err.is_finite());
            y.copy_from_slice(ws.y_new());
        }
    });

    let jvp_before_hot = jvp_calls.load(Ordering::SeqCst);
    let rhs_before_hot = rhs_calls.load(Ordering::SeqCst);
    let hot_steps = 5_usize;

    let (max_err, hot_alloc) = count_allocs_on_thread(|| {
        let mut max_err = 0.0_f64;
        for step in 2..(2 + hot_steps) {
            let err = ws
                .attempt(
                    &problem,
                    step as f64 * h,
                    &y,
                    h,
                    false,
                    None,
                    1.0e-11,
                    1.0e-9,
                    &mut ctr,
                )
                .expect("prewarmed shipped attempt");
            assert!(err.is_finite());
            max_err = max_err.max(err);
            y.copy_from_slice(ws.y_new());
        }
        max_err
    });

    assert_eq!(
        hot_alloc.count, 0,
        "prewarmed shipped hot loop allocated {} times ({} bytes)",
        hot_alloc.count, hot_alloc.bytes
    );
    assert_eq!(hot_alloc.bytes, 0);
    assert!(jvp_calls.load(Ordering::SeqCst) > jvp_before_hot);
    assert!(rhs_calls.load(Ordering::SeqCst) > rhs_before_hot);
    assert_eq!(ctr.jacobian_builds, 0);
    assert!(y.iter().all(|v| v.is_finite()));

    let payload = json!({
        "schema": "vigilode.epoch-v2.constructor-delta.v1",
        "phase": "prewarmed_shipped_hot_loop",
        "problem_dimension": problem.dimension,
        "workspace_inline_size_bytes": std::mem::size_of::<Rodas5pMfFastWorkspace>(),
        "setup_alloc_count": setup_alloc.count,
        "setup_alloc_bytes": setup_alloc.bytes,
        "warmup_alloc_count": warmup_alloc.count,
        "warmup_alloc_bytes": warmup_alloc.bytes,
        "hot_loop_steps": hot_steps,
        "hot_loop_alloc_count": hot_alloc.count,
        "hot_loop_alloc_bytes": hot_alloc.bytes,
        "hot_loop_jvp_calls": jvp_calls.load(Ordering::SeqCst) - jvp_before_hot,
        "hot_loop_rhs_calls": rhs_calls.load(Ordering::SeqCst) - rhs_before_hot,
        "hot_loop_max_wrms_error": max_err,
        "retained_bytes_after_warmup": retained_bytes_json(&ws),
        "setup_memory_equivalence_with_v1_claimed": false
    });
    println!("EPOCH_V2_CONSTRUCTOR_DELTA {payload}");
}
