//! Focused ARK548 dense-observer contracts; endpoints/controller stay unchanged.
//!
//! Run with `cargo test -p vigilode --profile measurement --offline -j2
//! --test imex_peer_dense_contracts -- --test-threads=1 --nocapture`.

#[path = "../examples/imex_adversarial_bench/peers.rs"]
mod peers;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

use peers::{
    ARK5_4_8L2SA_TABLEAU, ArkDenseOutputMode, ArkPeerWorkspace, ArkTableau, PeerSolveStats,
};
use rodas5p_core::{CoreError, CoreResult, WorkCounters};
use rodas5p_integrators::{AdaptiveStepConfig, ImexSplitProblem, ImexStiffLinear};

thread_local! {
    static COUNT_ALLOCATIONS: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct CountingAllocator;

fn count_allocation() {
    let _ = COUNT_ALLOCATIONS.try_with(|active| {
        if active.get() {
            let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        }
    });
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_allocation();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count_allocation();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count_allocation();
        unsafe { System.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

struct DiagonalLinear {
    lambda: f64,
    shift: f64,
    applications: usize,
    prepares: Vec<(u64, u64)>,
}

impl DiagonalLinear {
    fn new(lambda: f64) -> Self {
        Self {
            lambda,
            shift: 0.0,
            applications: 0,
            // Record the whole attempted mesh without allocation in the solve.
            prepares: Vec::with_capacity(4096),
        }
    }
}

impl ImexStiffLinear for DiagonalLinear {
    fn dimension(&self) -> usize {
        1
    }

    fn apply_l(
        &mut self,
        _: f64,
        y: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.applications += 1;
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        counters.linear_matvecs += 1;
        counters.linear_matvec_vectors += 1;
        out[0] = self.lambda * y[0];
        Ok(())
    }

    fn prepare_shifted(&mut self, t: f64, shift: f64, _: &mut WorkCounters) -> CoreResult<()> {
        self.shift = shift;
        self.prepares.push((t.to_bits(), shift.to_bits()));
        Ok(())
    }

    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        out: &mut [f64],
        _: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        out[0] = rhs[0] / (1.0 - self.shift * self.lambda);
        counters.linear_solves += 1;
        counters.direct_solve_calls += 1;
        Ok(())
    }
}

fn polynomial_problem(degree: i32, lambda: f64) -> ImexSplitProblem {
    ImexSplitProblem::new(
        format!("tracking-t{degree}"),
        1,
        false,
        Arc::new(move |t, _, out| {
            out[0] = degree as f64 * t.powi(degree - 1) - lambda * t.powi(degree);
            Ok(())
        }),
    )
    .unwrap()
}

fn fixed_polynomial(
    degree: i32,
    lambda: f64,
    steps: usize,
    times: &[f64],
    mode: ArkDenseOutputMode,
) -> (Vec<f64>, PeerSolveStats, DiagonalLinear) {
    let problem = polynomial_problem(degree, lambda);
    let mut linear = DiagonalLinear::new(lambda);
    let mut workspace = ArkPeerWorkspace::<8>::new(1).unwrap();
    let mut states = vec![f64::NAN; times.len()];
    let stats = workspace
        .integrate_fixed_steps_into_with_dense_output(
            &ARK5_4_8L2SA_TABLEAU,
            &problem,
            &mut linear,
            (0.0, 1.0),
            &[0.0],
            steps,
            times,
            &mut states,
            mode,
        )
        .unwrap();
    assert!(stats.success, "{}", stats.message);
    (states, stats, linear)
}

#[test]
fn quartic_polynomial_is_exact_and_one_probe_serves_all_interior_queries() {
    let times = [0.0, 0.25, 0.5, 0.75, 1.0];
    let (cubic, old, old_linear) =
        fixed_polynomial(4, 0.0, 1, &times, ArkDenseOutputMode::CubicHermite);
    let (quartic, new, new_linear) =
        fixed_polynomial(4, 0.0, 1, &times, ArkDenseOutputMode::QuarticHermite);
    for (&t, &y) in times.iter().zip(&quartic) {
        assert!((y - t.powi(4)).abs() < 3.0e-14, "t={t} y={y:.17e}");
    }
    assert!((cubic[2] - 0.5_f64.powi(4)).abs() > 0.06);
    assert_eq!(cubic[0].to_bits(), quartic[0].to_bits());
    assert_eq!(cubic[4].to_bits(), quartic[4].to_bits());
    assert_eq!(new.counters.rhs_calls, old.counters.rhs_calls + 1);
    assert_eq!(
        new.counters.rhs_evaluations,
        old.counters.rhs_evaluations + 1
    );
    assert_eq!(new_linear.applications, old_linear.applications + 1);
    assert_eq!(new.counters.jvp_vectors, old.counters.jvp_vectors + 1);
    assert_eq!(new.counters.linear_matvecs, old.counters.linear_matvecs + 1);
    assert_eq!(new.counters.linear_solves, old.counters.linear_solves);
    assert_eq!(new_linear.prepares, old_linear.prepares);
}

#[test]
fn endpoint_only_requests_have_zero_probe_cost() {
    let times = [0.0, 0.25, 0.5, 0.75, 1.0];
    let (old_states, old, old_linear) =
        fixed_polynomial(5, 0.0, 4, &times, ArkDenseOutputMode::CubicHermite);
    let (new_states, new, new_linear) =
        fixed_polynomial(5, 0.0, 4, &times, ArkDenseOutputMode::QuarticHermite);
    assert_eq!(old_states, new_states);
    assert_eq!(old.counters, new.counters);
    assert_eq!(old_linear.applications, new_linear.applications);
    assert_eq!(old_linear.prepares, new_linear.prepares);
}

#[test]
fn fixed_step_ark548_uniform_output_order_is_five_while_cubic_is_four() {
    let mut cubic_errors = Vec::new();
    let mut quartic_errors = Vec::new();
    for steps in [16_usize, 32, 64] {
        let mut times: Vec<_> = (0..steps)
            .map(|j| (j as f64 + 0.5) / steps as f64)
            .collect();
        times.push(1.0);
        for (mode, errors) in [
            (ArkDenseOutputMode::CubicHermite, &mut cubic_errors),
            (ArkDenseOutputMode::QuarticHermite, &mut quartic_errors),
        ] {
            let (states, stats, _) = fixed_polynomial(5, 0.0, steps, &times, mode);
            let error = times
                .iter()
                .zip(&states)
                .map(|(&t, &y)| (y - t.powi(5)).abs())
                .fold(0.0_f64, f64::max);
            assert!((states.last().unwrap() - 1.0).abs() < 5.0e-14);
            assert_eq!(stats.accepted_steps, steps);
            errors.push(error);
        }
    }
    println!("t5 fixed-step cubic max errors: {cubic_errors:?}");
    println!("t5 fixed-step quartic max errors: {quartic_errors:?}");
    for (errors, lower, upper) in [(&cubic_errors, 3.8, 4.2), (&quartic_errors, 4.7, 5.3)] {
        for pair in errors.windows(2) {
            let order = (pair[0] / pair[1]).log2();
            assert!((lower..upper).contains(&order), "observed order={order}");
        }
    }
    // Independent exact polynomial remainder at theta=1/2: h^5/96.
    for (&steps, &error) in [16_i32, 32, 64].iter().zip(&quartic_errors) {
        let reference = (1.0 / steps as f64).powi(5) / 96.0;
        assert!((error / reference - 1.0).abs() < 0.005);
    }
}

fn nonlinear_adaptive(
    times: &[f64],
    mode: Option<ArkDenseOutputMode>,
) -> (Vec<f64>, PeerSolveStats, DiagonalLinear) {
    let problem = ImexSplitProblem::new(
        "smooth-nonlinear",
        1,
        false,
        Arc::new(|t, y, out| {
            out[0] = 0.5 * t.sin() - 0.25 * y[0] * y[0];
            Ok(())
        }),
    )
    .unwrap();
    let mut linear = DiagonalLinear::new(-3.0);
    let mut workspace = ArkPeerWorkspace::<8>::new(1).unwrap();
    let adaptive = AdaptiveStepConfig {
        atol: 1.0e-12,
        rtol: 1.0e-10,
        initial_step: 0.5,
        max_step: 0.5,
        max_attempts: 4096,
        ..AdaptiveStepConfig::default()
    };
    let mut states = vec![f64::NAN; times.len()];
    let stats = match mode {
        Some(mode) => workspace.integrate_adaptive_into_with_dense_output(
            &ARK5_4_8L2SA_TABLEAU,
            &problem,
            &mut linear,
            (0.0, 2.0),
            &[0.75],
            &adaptive,
            times,
            &mut states,
            mode,
        ),
        None => workspace.integrate_adaptive_into(
            &ARK5_4_8L2SA_TABLEAU,
            &problem,
            &mut linear,
            (0.0, 2.0),
            &[0.75],
            &adaptive,
            times,
            &mut states,
        ),
    }
    .unwrap();
    assert!(stats.success, "{}", stats.message);
    (states, stats, linear)
}

#[test]
fn adaptive_endpoint_and_attempted_mesh_are_bitwise_independent_of_observer_and_grid() {
    let dense_times: Vec<_> = (0..=200).map(|j| j as f64 * 0.01).collect();
    let (legacy, baseline, baseline_linear) = nonlinear_adaptive(&dense_times, None);
    assert!(
        baseline.rejected_steps > 0,
        "test must cover rejected trials"
    );
    for (times, mode) in [
        (dense_times.as_slice(), ArkDenseOutputMode::CubicHermite),
        (dense_times.as_slice(), ArkDenseOutputMode::QuarticHermite),
        (&[0.0, 2.0][..], ArkDenseOutputMode::QuarticHermite),
        (
            &[0.0, 0.137, 1.791, 2.0][..],
            ArkDenseOutputMode::QuarticHermite,
        ),
    ] {
        let (states, stats, linear) = nonlinear_adaptive(times, Some(mode));
        assert_eq!(
            legacy.last().unwrap().to_bits(),
            states.last().unwrap().to_bits()
        );
        assert_eq!(baseline.attempts, stats.attempts);
        assert_eq!(baseline.accepted_steps, stats.accepted_steps);
        assert_eq!(baseline.rejected_steps, stats.rejected_steps);
        assert_eq!(baseline_linear.prepares, linear.prepares);
        assert_eq!(
            baseline.counters.linear_solves,
            stats.counters.linear_solves
        );
        if mode == ArkDenseOutputMode::CubicHermite {
            assert_eq!(states, legacy);
            assert_eq!(stats.counters, baseline.counters);
        }
    }
}

#[test]
fn quartic_probe_callback_failure_preserves_only_completed_prefix() {
    let problem = ImexSplitProblem::new(
        "probe-only-failure",
        1,
        false,
        Arc::new(|t, _, out| {
            // 2/3 is not a stage abscissa of ARK548.
            if (t - 2.0 / 3.0).abs() < 1.0e-15 {
                return Err(CoreError::FatalCallback(
                    "intentional dense probe failure".into(),
                ));
            }
            out[0] = 4.0 * t.powi(3);
            Ok(())
        }),
    )
    .unwrap();
    let times = [0.0, 0.5, 1.0];
    let mut states = [12345.0; 3];
    let mut workspace = ArkPeerWorkspace::<8>::new(1).unwrap();
    let mut linear = DiagonalLinear::new(0.0);
    let stats = workspace
        .integrate_fixed_steps_into_with_dense_output(
            &ARK5_4_8L2SA_TABLEAU,
            &problem,
            &mut linear,
            (0.0, 1.0),
            &[0.0],
            1,
            &times,
            &mut states,
            ArkDenseOutputMode::QuarticHermite,
        )
        .unwrap();
    assert!(!stats.success);
    assert!(stats.message.contains("quartic dense output failed"));
    assert!(stats.message.contains("intentional dense probe failure"));
    assert_eq!(states, [0.0, 12345.0, 12345.0]);
    assert_eq!(stats.accepted_steps, 0);
    assert_eq!(stats.attempts, 1);
    assert_eq!(stats.counters.rhs_evaluations, 10);
    assert_eq!(linear.applications, 3);
}

#[test]
fn quartic_dense_loop_has_no_heap_allocations_after_workspace_preparation() {
    let problem = polynomial_problem(5, 0.0);
    let mut workspace = ArkPeerWorkspace::<8>::new(1).unwrap();
    let mut linear = DiagonalLinear::new(0.0);
    let times: Vec<_> = (0..=128).map(|j| j as f64 / 128.0).collect();
    let mut states = vec![0.0; times.len()];
    ALLOCATIONS.with(|count| count.set(0));
    COUNT_ALLOCATIONS.with(|active| active.set(true));
    let outcome = workspace.integrate_fixed_steps_into_with_dense_output(
        &ARK5_4_8L2SA_TABLEAU,
        &problem,
        &mut linear,
        (0.0, 1.0),
        &[0.0],
        32,
        &times,
        &mut states,
        ArkDenseOutputMode::QuarticHermite,
    );
    COUNT_ALLOCATIONS.with(|active| active.set(false));
    let count = ALLOCATIONS.with(Cell::get);
    assert!(outcome.unwrap().success);
    assert_eq!(count, 0, "solver integration scope allocated {count} times");
}

#[test]
fn stiff_tracking_counterexample_does_not_promise_uniform_fifth_order() {
    // Independent exact-endpoint construction for y'=lambda*(y-t^4)+4*t^3.
    // H3-y = -h^4*q, q=theta^2*(1-theta)^2; at c=2/3 the physical RHS
    // adds lambda*(H3-y). Consequently H4-y = (lambda*h)*h^4*q/3.
    // Holding z=lambda*h fixed therefore retains h^4, and |z|>3 makes H4
    // worse than H3, even with exact endpoint values AND exact endpoint slopes.
    for h in [1.0_f64, 0.5, 0.25] {
        let z = -100.0;
        let lambda = z / h;
        let c = 2.0_f64 / 3.0;
        let y0 = 0.0;
        let y1 = h.powi(4);
        let f0 = 0.0;
        let f1 = 4.0 * h.powi(3);
        let cubic = |theta: f64| {
            (2.0 * theta.powi(3) - 3.0 * theta.powi(2) + 1.0) * y0
                + (theta.powi(3) - 2.0 * theta.powi(2) + theta) * h * f0
                + (-2.0 * theta.powi(3) + 3.0 * theta.powi(2)) * y1
                + (theta.powi(3) - theta.powi(2)) * h * f1
        };
        let probe = cubic(c);
        let probe_rhs = lambda * (probe - (c * h).powi(4)) + 4.0 * (c * h).powi(3);
        let derivative = (4.0 * (y1 - y0) - h * f0) / 3.0;
        let correction = (h * probe_rhs - derivative) / (-4.0 / 27.0);
        let exact = (0.5 * h).powi(4);
        let cubic_error = cubic(0.5) - exact;
        let quartic_error = cubic(0.5) + correction / 16.0 - exact;
        let predicted = z * h.powi(4) / 48.0;
        assert!((quartic_error / predicted - 1.0).abs() < 1.0e-13);
        assert!((quartic_error.abs() / cubic_error.abs() - z.abs() / 3.0).abs() < 1.0e-11);
        println!(
            "exact-endpoint stiff witness h={h} z={z}: H3={cubic_error:.12e} H4={quartic_error:.12e}"
        );
    }
}

#[test]
fn actual_ark548_stiff_tracking_also_can_worsen_with_quartic_observer() {
    // Finite, reproducible implementation witness, distinct from the exact-
    // endpoint algebra above. Here the underlying ARK endpoint also has error;
    // no claim about endpoint accuracy or general stiff order is made.
    let steps = 16;
    let mut times: Vec<_> = (0..steps)
        .map(|j| (j as f64 + 0.5) / steps as f64)
        .collect();
    times.push(1.0);
    let (cubic, old, old_linear) =
        fixed_polynomial(4, -100.0, steps, &times, ArkDenseOutputMode::CubicHermite);
    let (quartic, new, new_linear) =
        fixed_polynomial(4, -100.0, steps, &times, ArkDenseOutputMode::QuarticHermite);
    let error = |states: &[f64]| {
        times[..steps]
            .iter()
            .zip(states)
            .map(|(&t, &y)| (y - t.powi(4)).abs())
            .fold(0.0_f64, f64::max)
    };
    let cubic_error = error(&cubic);
    let quartic_error = error(&quartic);
    println!(
        "actual ARK548 tracking lambda=-100, h=1/16: cubic={cubic_error:.12e} quartic={quartic_error:.12e} endpoint={:.12e}",
        (cubic[steps] - 1.0).abs()
    );
    assert!(quartic_error > 3.0 * cubic_error);
    assert_eq!(cubic[steps].to_bits(), quartic[steps].to_bits());
    assert_eq!(old_linear.prepares, new_linear.prepares);
    assert_eq!(old.counters.linear_solves, new.counters.linear_solves);
    assert_eq!(
        new.counters.rhs_calls,
        old.counters.rhs_calls + steps as u64
    );
}

// An endpoint fixture for the observer's public-API overflow guards, not a
// numerical method used for order/performance claims. Zero update weights make
// both endpoint states exact constants, independently of the supplied slopes.
const OUTPUT_GUARD_TABLEAU: ArkTableau<1> = ArkTableau {
    id: "dense-output-guard-fixture",
    order: 1,
    explicit_first_stage: true,
    gamma: 0.25,
    c_imp: [0.0],
    c_exp: [0.0],
    a_imp: [[0.0]],
    a_exp: [[0.0]],
    b: [0.0],
    b_hat: Some([0.0]),
};

#[test]
fn quartic_requested_overflow_is_atomic_for_fixed_and_adaptive_entry_points() {
    let problem = ImexSplitProblem::new(
        "finite-probe-overflowing-output",
        1,
        false,
        Arc::new(|t, _, out| {
            out[0] = if (t - 2.0 / 3.0).abs() < 1.0e-15 {
                -2.6e307
            } else {
                0.0
            };
            Ok(())
        }),
    )
    .unwrap();
    // H3(c)=1.75e308 and delta=1.755e308 are both finite. H4(0.1) is
    // finite, but H4(0.5) overflows. No row of this interval may be committed.
    let times = [0.0, 0.1, 0.5, 1.0];
    let adaptive = AdaptiveStepConfig {
        initial_step: 1.0,
        max_step: 1.0,
        max_attempts: 8,
        ..AdaptiveStepConfig::default()
    };
    for adaptive_run in [false, true] {
        let mut workspace = ArkPeerWorkspace::<1>::new(1).unwrap();
        let mut linear = DiagonalLinear::new(0.0);
        let mut states = [12345.0; 4];
        let stats = if adaptive_run {
            workspace.integrate_adaptive_into_with_dense_output(
                &OUTPUT_GUARD_TABLEAU,
                &problem,
                &mut linear,
                (0.0, 1.0),
                &[1.75e308],
                &adaptive,
                &times,
                &mut states,
                ArkDenseOutputMode::QuarticHermite,
            )
        } else {
            workspace.integrate_fixed_steps_into_with_dense_output(
                &OUTPUT_GUARD_TABLEAU,
                &problem,
                &mut linear,
                (0.0, 1.0),
                &[1.75e308],
                1,
                &times,
                &mut states,
                ArkDenseOutputMode::QuarticHermite,
            )
        }
        .unwrap();
        assert!(!stats.success);
        assert!(stats.message.contains("requested output contains NaN/Inf"));
        assert_eq!(states, [1.75e308, 12345.0, 12345.0, 12345.0]);
        assert_eq!(stats.accepted_steps, 0);
        assert_eq!(stats.counters.accepted_steps, 0);
        assert_eq!(stats.attempts, 1);
        assert_eq!(stats.counters.rhs_evaluations, 3);
        assert_eq!(linear.applications, 3);
    }
}

#[test]
fn nonfinite_cubic_probe_is_rejected_before_any_probe_callback() {
    let problem = ImexSplitProblem::new(
        "nonfinite-probe-state",
        1,
        false,
        Arc::new(|t, _, out| {
            out[0] = if t == 1.0 { -1.5e308 } else { 0.0 };
            Ok(())
        }),
    )
    .unwrap();
    let mut workspace = ArkPeerWorkspace::<1>::new(1).unwrap();
    let mut linear = DiagonalLinear::new(0.0);
    let mut states = [12345.0; 3];
    let stats = workspace
        .integrate_fixed_steps_into_with_dense_output(
            &OUTPUT_GUARD_TABLEAU,
            &problem,
            &mut linear,
            (0.0, 1.0),
            &[1.6e308],
            1,
            &[0.0, 0.5, 1.0],
            &mut states,
            ArkDenseOutputMode::QuarticHermite,
        )
        .unwrap();
    assert!(!stats.success);
    assert!(stats.message.contains("probe state contains NaN/Inf"));
    assert_eq!(states, [1.6e308, 12345.0, 12345.0]);
    assert_eq!(stats.counters.rhs_evaluations, 2);
    assert_eq!(linear.applications, 2);
}
