//! Contract tests for FRG CurrentW v2 (`FrgCurrentWConfig`) and
//! transpose-weighted outer-coupled stage tolerances (WS-2).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use rodas5p_core::{
    CoreError, CoreResult, DenseMatrix, InitialGuess, LinearSolverConfig, WorkCounters, safe_l2,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCurrentWConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    PhysicalKrylovConfig, Rodas5pMfFastWorkspace, RoutingOptions, StagePreconditioner,
    integrate_rodas5p_fast_observed_with_atol,
};
use rodas5p_krylov::ResidualAccounting;

struct CountingAlloc;

thread_local! {
    static COUNT_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
    static THREAD_ALLOC_COUNT: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = COUNT_THIS_THREAD.try_with(|flag| {
            if flag.get() {
                let _ = THREAD_ALLOC_COUNT.try_with(|cnt| cnt.set(cnt.get() + 1));
            }
        });
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

fn count_allocs_on_thread<T>(f: impl FnOnce() -> T) -> (T, usize) {
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    THREAD_ALLOC_COUNT.with(|cnt| cnt.set(0));
    COUNT_THIS_THREAD.with(|flag| flag.set(true));
    let out = f();
    COUNT_THIS_THREAD.with(|flag| flag.set(false));
    let count = THREAD_ALLOC_COUNT.with(|cnt| cnt.get());
    (out, count)
}

struct DiagonalPc {
    d: Vec<f64>,
    shift: f64,
}

impl DiagonalPc {
    fn boxed(d: Vec<f64>) -> Box<dyn StagePreconditioner> {
        Box::new(Self { d, shift: f64::NAN })
    }
}

impl StagePreconditioner for DiagonalPc {
    fn dimension(&self) -> usize {
        self.d.len()
    }
    fn id(&self) -> &'static str {
        "frg-cw-test-diagonal"
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        if !shift.is_finite()
            || self
                .d
                .iter()
                .any(|d| !(shift - d).is_finite() || shift == *d)
        {
            return Err(CoreError::LinearSolve("invalid shift in DiagonalPc".into()));
        }
        self.shift = shift;
        Ok(())
    }
    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        for (v, d) in x.iter_mut().zip(&self.d) {
            *v /= self.shift - d;
        }
        Ok(())
    }
    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(Self {
            d: self.d.clone(),
            shift: f64::NAN,
        })
    }
}

fn linear_cfg() -> LinearSolverConfig {
    let mut cfg = RoutingOptions::default().matrix_free;
    cfg.x0_strategy = InitialGuess::Zero;
    cfg
}

fn uniform11(tf: f64) -> Vec<f64> {
    (0..=10)
        .map(|k| if k == 10 { tf } else { tf * (k as f64) / 10.0 })
        .collect()
}

fn max_rel_err_over_schedule(computed: &[Vec<f64>], reference: &[Vec<f64>]) -> f64 {
    assert_eq!(computed.len(), reference.len());
    let mut max_rel = 0.0_f64;
    for (y_c, y_r) in computed.iter().zip(reference.iter()) {
        assert_eq!(y_c.len(), y_r.len());
        let diff: Vec<f64> = y_c.iter().zip(y_r).map(|(a, b)| a - b).collect();
        let err = safe_l2(&diff);
        let scale = safe_l2(y_r).max(1.0);
        max_rel = max_rel.max(err / scale);
    }
    max_rel
}

/// (a) 16D nonlinear nonstiff coupled Duffing oscillator (analogous to G-H12).
fn coupled_oscillator_16d() -> (OdeProblem, Vec<f64>) {
    let n = 16;
    let pairs = n / 2;
    let omega: Vec<f64> = (0..pairs).map(|k| 1.0 + 0.35 * k as f64).collect();
    let alpha = 0.25_f64;
    let couple = 0.2_f64;

    let rhs = {
        let omega = omega.clone();
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for k in 0..pairs {
                let q = y[2 * k];
                let p = y[2 * k + 1];
                let q_prev = y[2 * ((k + pairs - 1) % pairs)];
                let q_next = y[2 * ((k + 1) % pairs)];
                out[2 * k] = omega[k] * p;
                out[2 * k + 1] =
                    -omega[k] * q - alpha * q * q * q + couple * (q_next - 2.0 * q + q_prev);
            }
            Ok(())
        })
    };

    let jvp = {
        let omega = omega.clone();
        Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for k in 0..pairs {
                let q = y[2 * k];
                let vq = v[2 * k];
                let vp = v[2 * k + 1];
                let vq_prev = v[2 * ((k + pairs - 1) % pairs)];
                let vq_next = v[2 * ((k + 1) % pairs)];
                out[2 * k] = omega[k] * vp;
                out[2 * k + 1] = (-omega[k] - 3.0 * alpha * q * q - 2.0 * couple) * vq
                    + couple * (vq_next + vq_prev);
            }
            Ok(())
        })
    };

    let jac = {
        let omega = omega.clone();
        Arc::new(move |_t: f64, y: &[f64]| {
            let mut j = DenseMatrix::zeros(n, n);
            for k in 0..pairs {
                let q = y[2 * k];
                let prev = 2 * ((k + pairs - 1) % pairs);
                let next = 2 * ((k + 1) % pairs);
                j[(2 * k, 2 * k + 1)] = omega[k];
                j[(2 * k + 1, 2 * k)] = -omega[k] - 3.0 * alpha * q * q - 2.0 * couple;
                j[(2 * k + 1, prev)] += couple;
                j[(2 * k + 1, next)] += couple;
            }
            Ok(j)
        })
    };

    let y0: Vec<f64> = (0..pairs)
        .flat_map(|k| {
            let theta = 0.35 * (k as f64 + 1.0);
            [theta.cos(), 0.7 * theta.sin()]
        })
        .collect();

    let prob = OdeProblem::new(
        "coupled-oscillator-16d",
        n,
        rhs,
        None,
        Some(jac),
        Some(jvp),
        None,
        true,
        None,
        None,
    )
    .expect("16d oscillator");
    (prob, y0)
}

/// (b) 8D stiff coupled nonlinear Prothero-Robinson-like system (`P8`-like)
/// with closed-form exact trajectory `y_i(t) = sin((i + 1) * t + 0.1 * i)`.
fn stiff_coupled_pr_8d() -> (OdeProblem, Vec<f64>) {
    let n = 8;
    let rates: Vec<f64> = (0..n).map(|i| -30.0 * (1.0 + i as f64).powi(2)).collect();
    let mu = 1.5_f64;
    let couple = 8.0_f64;

    let star = |i: usize, t: f64| -> (f64, f64, f64) {
        let w = (i + 1) as f64;
        let arg = w * t + 0.1 * i as f64;
        let (s, c) = arg.sin_cos();
        (s, w * c, -w * w * s)
    };

    let rhs = {
        let rates = rates.clone();
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            let mut d = [0.0; 8];
            let mut dy = [0.0; 8];
            for i in 0..n {
                let (s, ds, _) = star(i, t);
                d[i] = y[i] - s;
                dy[i] = ds;
            }
            for i in 0..n {
                let c_term = if i + 1 < n { couple * d[i + 1] } else { 0.0 };
                out[i] = rates[i] * d[i] - mu * d[i] * d[i] + c_term + dy[i];
            }
            Ok(())
        })
    };

    let jvp = {
        let rates = rates.clone();
        Arc::new(move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let (s, _, _) = star(i, t);
                let di = y[i] - s;
                let c_term = if i + 1 < n { couple * v[i + 1] } else { 0.0 };
                out[i] = (rates[i] - 2.0 * mu * di) * v[i] + c_term;
            }
            Ok(())
        })
    };

    let ft = {
        let rates = rates.clone();
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            let mut d = [0.0; 8];
            let mut ds_arr = [0.0; 8];
            let mut d2s_arr = [0.0; 8];
            for i in 0..n {
                let (s, ds, d2s) = star(i, t);
                d[i] = y[i] - s;
                ds_arr[i] = ds;
                d2s_arr[i] = d2s;
            }
            for i in 0..n {
                let c_term = if i + 1 < n {
                    -couple * ds_arr[i + 1]
                } else {
                    0.0
                };
                out[i] = (-rates[i] + 2.0 * mu * d[i]) * ds_arr[i] + c_term + d2s_arr[i];
            }
            Ok(())
        })
    };

    let exact = Arc::new(move |t: f64| {
        (0..n)
            .map(|i| ((i + 1) as f64 * t + 0.1 * i as f64).sin())
            .collect()
    });

    let y0 = exact(0.0);
    let prob = OdeProblem::new(
        "stiff-coupled-pr-8d",
        n,
        rhs,
        None,
        None,
        Some(jvp),
        Some(ft),
        false,
        None,
        Some(exact),
    )
    .expect("8d stiff PR");
    (prob, y0)
}

/// (c) 64D stiff 1D nonlinear diffusion-reaction system.
fn stiff_diffusion_reaction_64d() -> (OdeProblem, Vec<f64>, Vec<f64>) {
    let n = 64;
    let dx = 1.0 / (n + 1) as f64;
    let inv_dx2 = 0.25 / (dx * dx);
    let react = 4.0_f64;

    let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
        for i in 0..n {
            let left = if i > 0 { y[i - 1] } else { 0.0 };
            let right = if i + 1 < n { y[i + 1] } else { 0.0 };
            out[i] = inv_dx2 * (left - 2.0 * y[i] + right) + react * y[i] * (1.0 - y[i]);
        }
        Ok(())
    });

    let jvp = Arc::new(move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
        for i in 0..n {
            let left = if i > 0 { v[i - 1] } else { 0.0 };
            let right = if i + 1 < n { v[i + 1] } else { 0.0 };
            out[i] = inv_dx2 * (left - 2.0 * v[i] + right) + react * (1.0 - 2.0 * y[i]) * v[i];
        }
        Ok(())
    });

    let jac = Arc::new(move |_t: f64, y: &[f64]| {
        let mut j = DenseMatrix::zeros(n, n);
        for i in 0..n {
            j[(i, i)] = -2.0 * inv_dx2 + react * (1.0 - 2.0 * y[i]);
            if i > 0 {
                j[(i, i - 1)] = inv_dx2;
            }
            if i + 1 < n {
                j[(i, i + 1)] = inv_dx2;
            }
        }
        Ok(j)
    });

    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let x = (i + 1) as f64 * dx;
            0.15 + 0.6 * (PI * x).sin() + 0.1 * (3.0 * PI * x).sin()
        })
        .collect();
    let diag_est = vec![-2.0 * inv_dx2; n];

    let prob = OdeProblem::new(
        "stiff-diffusion-reaction-64d",
        n,
        rhs,
        None,
        Some(jac),
        Some(jvp),
        None,
        true,
        None,
        None,
    )
    .expect("64d diffusion-reaction");
    (prob, y0, diag_est)
}

#[test]
fn vg1_zero_alloc_hot_loop_unpreconditioned_and_preconditioned() {
    let lambda = [-1.0, -5.0, -25.0, -100.0, -200.0, -400.0, -800.0, -1000.0];
    let n = lambda.len();
    let a = lambda.to_vec();
    let b = lambda.to_vec();
    let prob = OdeProblem::new(
        "frg-vg1-decay",
        n,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for ((o, l), v) in out.iter_mut().zip(&a).zip(y) {
                *o = l * v;
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                for ((o, l), x) in out.iter_mut().zip(&b).zip(v) {
                    *o = l * x;
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let y0 = [1.0, -0.4, 0.2, 0.9, -0.3, 0.7, 0.1, -0.8];
    let lin = linear_cfg();
    let frg_cfg = FrgCurrentWConfig::default();

    // 1. Unpreconditioned FrgCurrentWConfig
    let mut ws = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws.set_frg_current_w(Some(frg_cfg)).unwrap();

    let mut ctr = WorkCounters::default();
    ws.attempt(&prob, 0.0, &y0, 0.01, true, None, 1e-11, 1e-9, &mut ctr)
        .unwrap();
    let mut y = ws.y_new().to_vec();
    let (_, allocs_unpc) = count_allocs_on_thread(|| {
        for step in 1..=5 {
            ws.attempt(
                &prob,
                step as f64 * 0.01,
                &y,
                0.01,
                false,
                None,
                1e-11,
                1e-9,
                &mut ctr,
            )
            .unwrap();
            y.copy_from_slice(ws.y_new());
        }
    });
    assert_eq!(
        allocs_unpc, 0,
        "unpreconditioned FrgCurrentWConfig allocated {allocs_unpc} times in hot loop"
    );
    assert_eq!(ctr.jacobian_builds, 0);
    assert!(ws.g3_current_w_statistics().projection_checks > 0);

    // 2. Right-preconditioned FrgCurrentWConfig (with approximate 0.85 * lambda diagonal PC)
    let approx_diag: Vec<f64> = lambda.iter().map(|&l| 0.85 * l).collect();
    let mut ws_pc = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws_pc.set_gmres_into(true);
    ws_pc
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_pc.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_pc
        .set_stage_preconditioner(Some(DiagonalPc::boxed(approx_diag)))
        .unwrap();
    ws_pc
        .set_physical_krylov(Some(PhysicalKrylovConfig {
            exact_exit: true,
            restart_cap: Some(40),
        }))
        .unwrap();
    ws_pc.set_frg_current_w(Some(frg_cfg)).unwrap();

    let mut ctr_pc = WorkCounters::default();
    ws_pc
        .attempt(&prob, 0.0, &y0, 0.01, true, None, 1e-11, 1e-9, &mut ctr_pc)
        .unwrap();
    let mut y_pc = ws_pc.y_new().to_vec();
    let (_, allocs_pc) = count_allocs_on_thread(|| {
        for step in 1..=5 {
            ws_pc
                .attempt(
                    &prob,
                    step as f64 * 0.01,
                    &y_pc,
                    0.01,
                    false,
                    None,
                    1e-11,
                    1e-9,
                    &mut ctr_pc,
                )
                .unwrap();
            y_pc.copy_from_slice(ws_pc.y_new());
        }
    });
    assert_eq!(
        allocs_pc, 0,
        "preconditioned FrgCurrentWConfig allocated {allocs_pc} times in hot loop"
    );
    assert_eq!(ctr_pc.jacobian_builds, 0);
    assert!(ws_pc.g3_current_w_statistics().projection_checks > 0);
}

#[test]
fn vg2_tight_1e8_reachability_and_step_parity() {
    let lin = linear_cfg();
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-9,
        atol: 1.0e-11,
        initial_step: 1.0e-3,
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };
    let ref_adaptive = AdaptiveStepConfig {
        rtol: 1.0e-13,
        atol: 1.0e-15,
        initial_step: 1.0e-4,
        max_attempts: 200_000,
        ..AdaptiveStepConfig::default()
    };

    let (osc_prob, osc_y0) = coupled_oscillator_16d();
    let (pr_prob, pr_y0) = stiff_coupled_pr_8d();
    let (dr_prob, dr_y0, dr_diag) = stiff_diffusion_reaction_64d();

    enum RefSource {
        DirectJac,
        ExactFn,
    }

    struct TightCase<'a> {
        name: &'static str,
        prob: &'a OdeProblem,
        y0: &'a [f64],
        tf: f64,
        ref_src: RefSource,
        pc_diag: Option<&'a [f64]>,
    }

    let cases = [
        TightCase {
            name: "16d-oscillator",
            prob: &osc_prob,
            y0: &osc_y0,
            tf: 1.0,
            ref_src: RefSource::DirectJac,
            pc_diag: None,
        },
        TightCase {
            name: "8d-stiff-pr",
            prob: &pr_prob,
            y0: &pr_y0,
            tf: 0.4,
            ref_src: RefSource::ExactFn,
            pc_diag: None,
        },
        TightCase {
            name: "64d-diffusion-reaction",
            prob: &dr_prob,
            y0: &dr_y0,
            tf: 0.2,
            ref_src: RefSource::DirectJac,
            pc_diag: Some(dr_diag.as_slice()),
        },
    ];

    for TightCase {
        name,
        prob,
        y0,
        tf,
        ref_src,
        pc_diag,
    } in cases
    {
        for (clock_name, times) in [("endpoints", vec![0.0, tf]), ("uniform11", uniform11(tf))] {
            let schedule = OutputSchedule::new(times.clone()).unwrap();
            let ref_states: Vec<Vec<f64>> = match ref_src {
                RefSource::DirectJac => {
                    let atol_vec = vec![ref_adaptive.atol; prob.dimension];
                    let (ref_res, _) = integrate_rodas5p_fast_observed_with_atol(
                        prob,
                        (0.0, tf),
                        y0,
                        &ref_adaptive,
                        &schedule,
                        &atol_vec,
                    )
                    .unwrap();
                    assert!(ref_res.observed.success, "ref failed on {name}");
                    ref_res.observed.y
                }
                RefSource::ExactFn => times
                    .iter()
                    .map(|&t| prob.exact(t).expect("exact fn"))
                    .collect(),
            };

            // Cold p2_reuse baseline
            let mut ws_p2 = Rodas5pMfFastWorkspace::new(prob, &lin).unwrap();
            ws_p2.set_gmres_into(true);
            ws_p2
                .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                .unwrap();
            ws_p2.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            let res_p2 = ws_p2
                .integrate_observed(prob, (0.0, tf), y0, &adaptive, &schedule)
                .unwrap();
            assert!(
                res_p2.observed.success,
                "p2_reuse failed on {name} ({clock_name})"
            );

            // FRG CurrentW v2 (unpreconditioned)
            let mut ws_frg = Rodas5pMfFastWorkspace::new(prob, &lin).unwrap();
            ws_frg.set_gmres_into(true);
            ws_frg
                .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                .unwrap();
            ws_frg.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
            ws_frg
                .set_frg_current_w(Some(FrgCurrentWConfig::default()))
                .unwrap();
            let res_frg = ws_frg
                .integrate_observed(prob, (0.0, tf), y0, &adaptive, &schedule)
                .unwrap();
            assert!(
                res_frg.observed.success,
                "frg_current_w failed on {name} ({clock_name})"
            );
            assert_eq!(res_frg.observed.t, times);
            assert_eq!(res_frg.observed.counters.jacobian_builds, 0);
            assert_eq!(res_frg.observed.counters.direct_factorizations, 0);

            let rel_err = max_rel_err_over_schedule(&res_frg.observed.y, &ref_states);
            let step_ratio = res_frg.accepted_steps as f64 / (res_p2.accepted_steps.max(1) as f64);
            eprintln!(
                "[tight_1e8] {name} ({clock_name}): rel_err={rel_err:.3e}, frg_steps={}, p2_steps={}, ratio={step_ratio:.3}",
                res_frg.accepted_steps, res_p2.accepted_steps
            );
            assert!(
                rel_err <= 1.0e-8,
                "{name} ({clock_name}): rel_err {rel_err:.3e} > 1.0e-8"
            );
            assert!(
                step_ratio <= 1.20,
                "{name} ({clock_name}): step_ratio {step_ratio:.3} > 1.20 ({} vs {})",
                res_frg.accepted_steps,
                res_p2.accepted_steps
            );

            // If diagonal preconditioner is available (64D diffusion-reaction), verify preconditioned FRG CurrentW v2 too!
            if let Some(diag) = pc_diag {
                let mut ws_frg_pc = Rodas5pMfFastWorkspace::new(prob, &lin).unwrap();
                ws_frg_pc.set_gmres_into(true);
                ws_frg_pc
                    .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
                    .unwrap();
                ws_frg_pc.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
                ws_frg_pc
                    .set_stage_preconditioner(Some(DiagonalPc::boxed(diag.to_vec())))
                    .unwrap();
                ws_frg_pc
                    .set_physical_krylov(Some(PhysicalKrylovConfig {
                        exact_exit: true,
                        restart_cap: Some(40),
                    }))
                    .unwrap();
                ws_frg_pc
                    .set_frg_current_w(Some(FrgCurrentWConfig::default()))
                    .unwrap();
                let res_frg_pc = ws_frg_pc
                    .integrate_observed(prob, (0.0, tf), y0, &adaptive, &schedule)
                    .unwrap();
                assert!(
                    res_frg_pc.observed.success,
                    "preconditioned frg_current_w failed on {name} ({clock_name})"
                );
                let rel_err_pc = max_rel_err_over_schedule(&res_frg_pc.observed.y, &ref_states);
                let step_ratio_pc =
                    res_frg_pc.accepted_steps as f64 / (res_p2.accepted_steps.max(1) as f64);
                eprintln!(
                    "[tight_1e8_pc] {name} ({clock_name}): rel_err={rel_err_pc:.3e}, frg_pc_steps={}, p2_steps={}, ratio={step_ratio_pc:.3}",
                    res_frg_pc.accepted_steps, res_p2.accepted_steps
                );
                assert!(
                    rel_err_pc <= 1.0e-8,
                    "{name} ({clock_name}) preconditioned: rel_err {rel_err_pc:.3e} > 1.0e-8"
                );
                assert!(
                    step_ratio_pc <= 1.20,
                    "{name} ({clock_name}) preconditioned: step_ratio {step_ratio_pc:.3} > 1.20"
                );
            }
        }
    }
}

#[test]
fn vg2_order_ladder_endpoints_and_uniform11() {
    let (prob, y0) = coupled_oscillator_16d();
    let tf = 1.0;
    let mut lin = linear_cfg();
    lin.rtol = 1.0e-12;
    lin.atol = 1.0e-14;

    let ref_times = uniform11(tf);
    let ref_sched = OutputSchedule::new(ref_times.clone()).unwrap();
    let ref_adaptive = AdaptiveStepConfig {
        rtol: 1.0e-14,
        atol: 1.0e-16,
        initial_step: 1.0e-4,
        max_attempts: 200_000,
        ..AdaptiveStepConfig::default()
    };
    let (ref_res, _) = integrate_rodas5p_fast_observed_with_atol(
        &prob,
        (0.0, tf),
        &y0,
        &ref_adaptive,
        &ref_sched,
        &vec![ref_adaptive.atol; prob.dimension],
    )
    .unwrap();
    assert!(ref_res.observed.success);

    let mut ws = Rodas5pMfFastWorkspace::new(&prob, &lin).unwrap();
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws.set_frg_current_w(Some(FrgCurrentWConfig::default()))
        .unwrap();

    // Fixed-step ladder with step counts = 10 * 2^k (k = 0..=3 -> 10, 20, 40, 80 steps),
    // which hits both the endpoint t=1.0 and every Uniform(11) timestamp t = 0.0, 0.1, ..., 1.0.
    let step_counts = [10_usize, 20, 40, 80];
    let mut endpoint_errs = Vec::with_capacity(step_counts.len());
    let mut uniform11_errs = Vec::with_capacity(step_counts.len());

    for &steps in &step_counts {
        let h = tf / steps as f64;
        let stride = steps / 10;
        let mut y = y0.clone();
        let mut ctr = WorkCounters::default();
        let mut max_u11_err = 0.0_f64;

        for step in 0..steps {
            let t = step as f64 * h;
            ws.attempt(&prob, t, &y, h, step == 0, None, 1.0e-15, 1.0e-13, &mut ctr)
                .unwrap();
            y.copy_from_slice(ws.y_new());
            if (step + 1) % stride == 0 {
                let sample_idx = (step + 1) / stride;
                let diff: Vec<f64> = y
                    .iter()
                    .zip(&ref_res.observed.y[sample_idx])
                    .map(|(a, b)| a - b)
                    .collect();
                max_u11_err = max_u11_err.max(safe_l2(&diff));
            }
        }
        let end_diff: Vec<f64> = y
            .iter()
            .zip(ref_res.observed.y.last().unwrap())
            .map(|(a, b)| a - b)
            .collect();
        endpoint_errs.push(safe_l2(&end_diff));
        uniform11_errs.push(max_u11_err);
    }

    let endpoint_slopes: Vec<f64> = endpoint_errs
        .windows(2)
        .filter(|w| w[1] > 1.0e-12)
        .map(|w| (w[0] / w[1]).log2())
        .collect();
    let uniform11_slopes: Vec<f64> = uniform11_errs
        .windows(2)
        .filter(|w| w[1] > 1.0e-12)
        .map(|w| (w[0] / w[1]).log2())
        .collect();

    eprintln!(
        "[order_ladder] endpoint_errs={endpoint_errs:?}, slopes={endpoint_slopes:?}; uniform11_errs={uniform11_errs:?}, slopes={uniform11_slopes:?}"
    );
    assert!(
        endpoint_slopes.len() >= 2 && endpoint_slopes.iter().all(|&s| s >= 4.8),
        "Endpoints order ladder slopes {endpoint_slopes:?} < 4.8 (errs={endpoint_errs:?})"
    );
    assert!(
        uniform11_slopes.len() >= 2 && uniform11_slopes.iter().all(|&s| s >= 4.8),
        "Uniform(11) order ladder slopes {uniform11_slopes:?} < 4.8 (errs={uniform11_errs:?})"
    );
}

#[test]
fn vg3_conditioning_guard_and_negative_controls() {
    // 1. Invalid FrgCurrentWConfig parameters rejected cleanly.
    let bad_configs = [
        FrgCurrentWConfig {
            projection_dim: 17,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            min_projection_cosine: -0.01,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            min_projection_cosine: 1.01,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            min_projection_cosine: f64::NAN,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            max_basis_amplification: 0.99,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            max_basis_amplification: f64::INFINITY,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            stage_safety: 0.0,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            stage_safety: 1.0,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            stage_safety: f64::NAN,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            poly_degree: 0,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            poly_degree: 5,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            contraction_gate: 0.0,
            ..FrgCurrentWConfig::default()
        },
        FrgCurrentWConfig {
            contraction_gate: 1.0,
            ..FrgCurrentWConfig::default()
        },
    ];
    let (osc_prob, _) = coupled_oscillator_16d();
    let lin = linear_cfg();
    let mut ws_chk = Rodas5pMfFastWorkspace::new(&osc_prob, &lin).unwrap();
    for bad in bad_configs {
        assert!(bad.validate().is_err(), "expected invalid config: {bad:?}");
        assert!(ws_chk.set_frg_current_w(Some(bad)).is_err());
    }

    // 2. Pre-callback refusal when workspace preconditions are violated (e.g. Shipped policy or non-gmres_into).
    let cb_calls = Arc::new(AtomicUsize::new(0));
    let cb_rhs = Arc::clone(&cb_calls);
    let cb_jvp = Arc::clone(&cb_calls);
    let counted_prob = OdeProblem::new(
        "counted-precheck",
        2,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            cb_rhs.fetch_add(1, Ordering::Relaxed);
            out[0] = -y[0];
            out[1] = -2.0 * y[1];
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                cb_jvp.fetch_add(1, Ordering::Relaxed);
                out[0] = -v[0];
                out[1] = -2.0 * v[1];
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut ws_bad = Rodas5pMfFastWorkspace::new(&counted_prob, &lin).unwrap();
    // gmres_into is false and policy is Shipped!
    ws_bad
        .set_frg_current_w(Some(FrgCurrentWConfig::default()))
        .unwrap();
    let mut ctr = WorkCounters::default();
    let err = ws_bad.attempt(
        &counted_prob,
        0.0,
        &[1.0, 1.0],
        0.01,
        true,
        None,
        1e-9,
        1e-6,
        &mut ctr,
    );
    assert!(matches!(err, Err(CoreError::InvalidInput(_))));
    assert_eq!(
        cb_calls.load(Ordering::Relaxed),
        0,
        "precondition failure must refuse before any problem callback"
    );

    // 3. Stale span never leaks across state, step size h, or model_epoch changes.
    let epoch = Arc::new(AtomicU64::new(1));
    let e_fn = Arc::clone(&epoch);
    let e_rhs = Arc::clone(&epoch);
    let e_jvp = Arc::clone(&epoch);
    let epoch_prob = OdeProblem::new(
        "frg-epoch-shift",
        4,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            let e = e_rhs.load(Ordering::Relaxed);
            let rates = if e == 1 {
                [-2.0, -10.0, -30.0, -80.0]
            } else {
                [-300.0, -5.0, -150.0, -1.0]
            };
            for i in 0..4 {
                out[i] = rates[i] * y[i] + if i + 1 < 4 { 4.0 * y[i + 1] } else { 0.0 };
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                let e = e_jvp.load(Ordering::Relaxed);
                let rates = if e == 1 {
                    [-2.0, -10.0, -30.0, -80.0]
                } else {
                    [-300.0, -5.0, -150.0, -1.0]
                };
                for i in 0..4 {
                    out[i] = rates[i] * v[i] + if i + 1 < 4 { 4.0 * v[i + 1] } else { 0.0 };
                }
                Ok(())
            },
        )),
        None,
        true,
        None,
        None,
    )
    .unwrap()
    .with_model_epoch(Arc::new(move || e_fn.load(Ordering::Relaxed)));

    let mut ws_stale = Rodas5pMfFastWorkspace::new(&epoch_prob, &lin).unwrap();
    ws_stale.set_gmres_into(true);
    ws_stale
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_stale.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_stale
        .set_frg_current_w(Some(FrgCurrentWConfig::default()))
        .unwrap();

    let y = [1.0, -0.5, 0.25, 0.8];
    let mut ctr_stale = WorkCounters::default();
    ws_stale
        .attempt(
            &epoch_prob,
            0.0,
            &y,
            0.02,
            false,
            None,
            1e-11,
            1e-9,
            &mut ctr_stale,
        )
        .unwrap();

    epoch.store(2, Ordering::Relaxed);
    let y2 = [0.4, 0.9, -0.7, 0.1];
    ws_stale
        .attempt(
            &epoch_prob,
            0.0,
            &y2,
            0.005,
            false,
            None,
            1e-11,
            1e-9,
            &mut ctr_stale,
        )
        .unwrap();
    let y_after = ws_stale.y_new().to_vec();

    let mut ws_ref = Rodas5pMfFastWorkspace::new(&epoch_prob, &lin).unwrap();
    ws_ref.set_gmres_into(true);
    ws_ref
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_ref.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_ref
        .set_frg_current_w(Some(FrgCurrentWConfig::default()))
        .unwrap();
    let mut ctr_ref = WorkCounters::default();
    ws_ref
        .attempt(
            &epoch_prob,
            0.0,
            &y2,
            0.005,
            true,
            None,
            1e-11,
            1e-9,
            &mut ctr_ref,
        )
        .unwrap();

    for (a, b) in y_after.iter().zip(ws_ref.y_new()) {
        assert_eq!(
            a.to_bits(),
            b.to_bits(),
            "stale leakage across epoch/state/h"
        );
    }

    // 4. Conditioning-amplified column rejected safely on multi-scale stiff problem.
    let stiff_ms_prob = OdeProblem::new(
        "frg-multiscale-amp",
        2,
        Arc::new(|t: f64, y: &[f64], out: &mut [f64]| {
            out[0] = -y[0];
            out[1] = -1.0e5 * (y[1] - 10.0 * t * t) + 20.0 * t;
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| {
                out[0] = -v[0];
                out[1] = -1.0e5 * v[1];
                Ok(())
            },
        )),
        Some(Arc::new(|t: f64, _y: &[f64], out: &mut [f64]| {
            out[0] = 0.0;
            out[1] = 2.0e6 * t + 20.0;
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();
    let mut ws_amp = Rodas5pMfFastWorkspace::new(&stiff_ms_prob, &lin).unwrap();
    ws_amp.set_gmres_into(true);
    ws_amp
        .set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
        .unwrap();
    ws_amp.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    ws_amp
        .set_frg_current_w(Some(FrgCurrentWConfig {
            max_basis_amplification: 2.0,
            ..FrgCurrentWConfig::default()
        }))
        .unwrap();
    ws_amp.set_stage_solve_records(true);

    let mut ctr_amp = WorkCounters::default();
    ws_amp
        .attempt(
            &stiff_ms_prob,
            0.0,
            &[1.0, 1.0e-5],
            0.05,
            true,
            None,
            1e-11,
            1e-9,
            &mut ctr_amp,
        )
        .unwrap();
    assert!(
        ctr_amp.recycle_dropped_vectors > 0,
        "expected conditioning amplification guard to drop at least one column, got {ctr_amp:?}"
    );
    for rec in ws_amp.stage_solve_records().unwrap() {
        assert!(
            rec.residual_norm <= rec.threshold,
            "stage {} residual {:e} > threshold {:e}",
            rec.stage,
            rec.residual_norm,
            rec.threshold
        );
    }
}
