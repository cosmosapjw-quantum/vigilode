//! Focused contract tests for Dual-Track G4 frozen holdout & original-G0 qualification.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use rodas5p_core::{
    CoreResult, DenseMatrix, InitialGuess, LinearMethod, LinearSolverConfig, PreconditionerKind,
    WorkCounters, safe_l2,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, G3CompositeConfig, G3CurrentWConfig, MfStageSolvePolicy, OdeProblem,
    OutputSchedule, Rodas5pMfFastWorkspace, RoutingOptions,
    integrate_g3_composite_fastlane_observed, integrate_rodas5p_routed_observed_with_options,
};
use rodas5p_krylov::ResidualAccounting;

struct ThreadCountingAlloc;

thread_local! {
    static COUNT_THIS_THREAD: Cell<bool> = const { Cell::new(false) };
}

static THREAD_ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for ThreadCountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNT_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
            THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if COUNT_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
            THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNT_THIS_THREAD.try_with(|c| c.get()).unwrap_or(false) {
            THREAD_ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: ThreadCountingAlloc = ThreadCountingAlloc;

fn count_allocs_on_thread<T>(f: impl FnOnce() -> T) -> (T, usize) {
    COUNT_THIS_THREAD.with(|c| c.set(false));
    let before = THREAD_ALLOCS.load(Ordering::SeqCst);
    COUNT_THIS_THREAD.with(|c| c.set(true));
    let out = f();
    COUNT_THIS_THREAD.with(|c| c.set(false));
    let after = THREAD_ALLOCS.load(Ordering::SeqCst);
    (out, after.saturating_sub(before))
}

#[derive(Clone)]
struct GHoldoutCase {
    id: &'static str,
    family: &'static str,
    n: usize,
    rate: f64,
    omega: f64,
    coupling: f64,
    duration: f64,
    manufactured: bool,
}

impl GHoldoutCase {
    fn from_id(id: &str) -> Self {
        match id {
            "G-H2" => Self {
                id: "G-H2",
                family: "linear_diagonal",
                n: 128,
                rate: 10_000.0,
                omega: 0.0,
                coupling: 0.0,
                duration: 0.2,
                manufactured: false,
            },
            "G-H4" => Self {
                id: "G-H4",
                family: "damped_rotation",
                n: 128,
                rate: 3.0,
                omega: 250.0,
                coupling: 0.0,
                duration: 0.4,
                manufactured: false,
            },
            "G-H6" => Self {
                id: "G-H6",
                family: "nonnormal_chain",
                n: 128,
                rate: 200.0,
                omega: 0.0,
                coupling: 180.0,
                duration: 0.2,
                manufactured: false,
            },
            "G-H8" => Self {
                id: "G-H8",
                family: "nonlinear_tracking",
                n: 128,
                rate: 800.0,
                omega: 12.0,
                coupling: 0.1,
                duration: 0.4,
                manufactured: false,
            },
            "G-H9-MFG" => Self {
                id: "G-H9-MFG",
                family: "reentrant_tracking",
                n: 64,
                rate: 100.0,
                omega: 8.0,
                coupling: 0.1,
                duration: 1.0,
                manufactured: true,
            },
            "G-H11" => Self {
                id: "G-H11",
                family: "mixed_blocks",
                n: 128,
                rate: 200.0,
                omega: 80.0,
                coupling: 15.0,
                duration: 0.5,
                manufactured: false,
            },
            other => panic!("unexpected test case {other}"),
        }
    }

    fn is_autonomous(&self) -> bool {
        !matches!(self.family, "nonlinear_tracking" | "reentrant_tracking")
    }

    #[inline(always)]
    fn star_terms(i: usize, t: f64) -> (f64, f64, f64) {
        let freq = (1 + (i % 5)) as f64;
        let phase = 0.2 * (i % 7) as f64;
        let arg = freq * t + phase;
        let (s, c) = arg.sin_cos();
        (1.0 + 0.1 * s, 0.1 * freq * c, -0.1 * freq * freq * s)
    }

    fn y0(&self) -> Vec<f64> {
        if self.is_autonomous() {
            (0..self.n)
                .map(|i| (0.1 * (i + 1) as f64).sin() + 0.25 * (0.17 * (i + 1) as f64).cos())
                .collect()
        } else if self.manufactured {
            (0..self.n).map(|i| Self::star_terms(i, 0.0).0).collect()
        } else {
            (0..self.n)
                .map(|i| Self::star_terms(i, 0.0).0 + 0.02 * (i as f64).cos())
                .collect()
        }
    }

    fn apply_l0(&self, v: &[f64], out: &mut [f64]) {
        match self.family {
            "linear_diagonal" => {
                for i in 0..self.n {
                    let expo = i as f64 / (self.n - 1) as f64;
                    out[i] = -self.rate.powf(expo) * v[i];
                }
            }
            "damped_rotation" | "mixed_blocks" => {
                let blocks = self.n / 2;
                for j in 0..blocks {
                    let scale = 0.2 + 0.8 * (j as f64 / (blocks - 1) as f64);
                    let w = self.omega * scale;
                    let (a, b) = (2 * j, 2 * j + 1);
                    out[a] = -self.rate * v[a] - w * v[b];
                    out[b] = w * v[a] - self.rate * v[b];
                }
                if self.family == "mixed_blocks" {
                    for i in 0..self.n.saturating_sub(2) {
                        out[i] += self.coupling * v[i + 2];
                    }
                }
            }
            "nonnormal_chain" => {
                for i in 0..self.n {
                    out[i] = -self.rate * v[i];
                    if i + 1 < self.n {
                        out[i] += self.coupling * v[i + 1];
                    }
                }
            }
            "nonlinear_tracking" | "reentrant_tracking" => {
                for i in 0..self.n {
                    let frac = i as f64 / (self.n - 1) as f64;
                    out[i] = -self.rate * (0.2 + 0.8 * frac) * v[i];
                }
                for j in 0..(self.n / 2) {
                    let (a, b) = (2 * j, 2 * j + 1);
                    out[a] -= self.omega * v[b];
                    out[b] += self.omega * v[a];
                }
            }
            _ => unreachable!(),
        }
    }

    fn scale(&self, t: f64) -> f64 {
        if self.family == "reentrant_tracking" {
            let s = (TAU * t / self.duration).sin();
            1.0 + 9.0 * s * s
        } else {
            1.0
        }
    }

    fn dscale(&self, t: f64) -> f64 {
        if self.family == "reentrant_tracking" {
            (18.0 * PI / self.duration) * (2.0 * TAU * t / self.duration).sin()
        } else {
            0.0
        }
    }

    fn rhs(&self, t: f64, u: &[f64], out: &mut [f64]) {
        if self.is_autonomous() {
            self.apply_l0(u, out);
            return;
        }
        let sc = self.scale(t);
        for j in 0..(self.n / 2) {
            let (a, b) = (2 * j, 2 * j + 1);
            let (ysa, dysa, _) = Self::star_terms(a, t);
            let (ysb, dysb, _) = Self::star_terms(b, t);
            let ea = u[a] - ysa;
            let eb = u[b] - ysb;
            let fa = a as f64 / (self.n - 1) as f64;
            let fb = b as f64 / (self.n - 1) as f64;
            let l0a = -self.rate * (0.2 + 0.8 * fa) * ea - self.omega * eb;
            let l0b = -self.rate * (0.2 + 0.8 * fb) * eb + self.omega * ea;
            out[a] = dysa + sc * l0a - self.coupling * ea * ea * ea;
            out[b] = dysb + sc * l0b - self.coupling * eb * eb * eb;
        }
    }

    fn jvp(&self, t: f64, u: &[f64], v: &[f64], out: &mut [f64]) {
        if self.is_autonomous() {
            self.apply_l0(v, out);
            return;
        }
        self.apply_l0(v, out);
        let sc = self.scale(t);
        for i in 0..self.n {
            let e = u[i] - Self::star_terms(i, t).0;
            out[i] = sc * out[i] - 3.0 * self.coupling * e * e * v[i];
        }
    }

    fn df_dt(&self, t: f64, u: &[f64], out: &mut [f64]) {
        if self.is_autonomous() {
            out.fill(0.0);
            return;
        }
        let sc = self.scale(t);
        let dsc = self.dscale(t);
        for j in 0..(self.n / 2) {
            let (a, b) = (2 * j, 2 * j + 1);
            let (ysa, dysa, d2ysa) = Self::star_terms(a, t);
            let (ysb, dysb, d2ysb) = Self::star_terms(b, t);
            let ea = u[a] - ysa;
            let eb = u[b] - ysb;
            let la = -self.rate * (0.2 + 0.8 * (a as f64 / (self.n - 1) as f64));
            let lb = -self.rate * (0.2 + 0.8 * (b as f64 / (self.n - 1) as f64));
            let l0_diff_a = la * ea - self.omega * eb;
            let l0_diff_b = lb * eb + self.omega * ea;
            let l0_dys_a = la * dysa - self.omega * dysb;
            let l0_dys_b = lb * dysb + self.omega * dysa;
            out[a] = d2ysa + dsc * l0_diff_a - sc * l0_dys_a + 3.0 * self.coupling * ea * ea * dysa;
            out[b] = d2ysb + dsc * l0_diff_b - sc * l0_dys_b + 3.0 * self.coupling * eb * eb * dysb;
        }
    }

    fn build_ode(&self) -> OdeProblem {
        let mr = Arc::new(self.clone());
        let mj = Arc::clone(&mr);
        let mt = Arc::clone(&mr);
        let auto = self.is_autonomous();
        type DfDtCb = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
        let df_dt_cb: Option<DfDtCb> = if auto {
            None
        } else {
            Some(Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                mt.df_dt(t, y, out);
                Ok(())
            }))
        };
        OdeProblem::new(
            self.id,
            self.n,
            Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
                mr.rhs(t, y, out);
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(
                move |t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                    mj.jvp(t, y, v, out);
                    Ok(())
                },
            )),
            df_dt_cb,
            auto,
            None,
            None,
        )
        .unwrap()
    }
}

fn p11_riccati_problem() -> (OdeProblem, Vec<f64>) {
    let lams = [1.0_f64, 10.0, 100.0, 1000.0];
    let y0: Vec<f64> = (0..4).map(|i| 1.0 / (4.0 * (i + 1) as f64)).collect();
    let ode = OdeProblem::new(
        "P11",
        4,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..4 {
                out[i] = -lams[i] * y[i] + y[i] * y[i];
            }
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(
            move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| {
                for i in 0..4 {
                    out[i] = (-lams[i] + 2.0 * y[i]) * v[i];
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
    (ode, y0)
}

fn uniform11(tf: f64) -> Vec<f64> {
    (0..=10)
        .map(|k| if k == 10 { tf } else { tf * (k as f64) / 10.0 })
        .collect()
}

fn linear_cfg() -> LinearSolverConfig {
    let mut cfg = RoutingOptions::default().matrix_free;
    cfg.method = LinearMethod::Gmres;
    cfg.preconditioner = PreconditionerKind::None;
    cfg.x0_strategy = InitialGuess::Zero;
    cfg
}

#[test]
fn g4_explicit_jacobian_and_newton_zero_across_holdout_and_p11() {
    let mut problems: Vec<(OdeProblem, Vec<f64>, f64)> = ["G-H2", "G-H4", "G-H6", "G-H8"]
        .into_iter()
        .map(|id| {
            let m = GHoldoutCase::from_id(id);
            let y0 = m.y0();
            let tf = m.duration;
            (m.build_ode(), y0, tf)
        })
        .collect();
    let (p11, p11_y0) = p11_riccati_problem();
    problems.push((p11, p11_y0, 1.0));

    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-9,
        initial_step: 1e-4,
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };

    for (ode, y0, tf) in &problems {
        let schedule = OutputSchedule::new(uniform11(*tf)).unwrap();

        let comp = integrate_g3_composite_fastlane_observed(
            ode,
            (0.0, *tf),
            y0,
            &adaptive,
            &schedule,
            &G3CompositeConfig::for_rtol(adaptive.rtol),
            None,
        )
        .unwrap();
        assert!(comp.observed.success, "composite failed on {}", ode.name);
        assert_eq!(comp.observed.counters.jacobian_builds, 0);
        assert_eq!(comp.observed.counters.nonlinear_iterations, 0);
        assert_eq!(comp.observed.counters.direct_factorizations, 0);
        assert!(comp.observed.counters.jvp_calls > 0);

        let mut ws = Rodas5pMfFastWorkspace::new(ode, &linear_cfg()).unwrap();
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
            .unwrap();
        ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
        ws.set_g3_current_w(Some(G3CurrentWConfig::default()))
            .unwrap();
        let cw = ws
            .integrate_observed(ode, (0.0, *tf), y0, &adaptive, &schedule)
            .unwrap();
        assert!(cw.observed.success, "current_w failed on {}", ode.name);
        assert_eq!(cw.observed.counters.jacobian_builds, 0);
        assert_eq!(cw.observed.counters.nonlinear_iterations, 0);
        assert_eq!(cw.observed.counters.direct_factorizations, 0);

        let routing = RoutingOptions {
            krylov_ls_workspace: true,
            matrix_free_policy: MfStageSolvePolicy::Shipped,
            ..RoutingOptions::default()
        };
        let pjf = integrate_rodas5p_routed_observed_with_options(
            ode,
            (0.0, *tf),
            y0,
            &adaptive,
            &schedule,
            &routing,
        )
        .unwrap();
        assert!(pjf.run.observed().success);
        assert_eq!(pjf.run.observed().counters.jacobian_builds, 0);
        assert_eq!(pjf.run.observed().counters.nonlinear_iterations, 0);
    }
}

#[test]
fn g4_uniform11_schedule_exact_timestamps_and_length() {
    for id in ["G-H2", "G-H8"] {
        let m = GHoldoutCase::from_id(id);
        let ode = m.build_ode();
        let y0 = m.y0();
        let expected_t = uniform11(m.duration);
        let schedule = OutputSchedule::new(expected_t.clone()).unwrap();
        let adaptive = AdaptiveStepConfig {
            rtol: 1e-6,
            atol: 1e-9,
            initial_step: 1e-4,
            max_attempts: 50_000,
            ..AdaptiveStepConfig::default()
        };

        let comp = integrate_g3_composite_fastlane_observed(
            &ode,
            (0.0, m.duration),
            &y0,
            &adaptive,
            &schedule,
            &G3CompositeConfig::for_rtol(1e-6),
            None,
        )
        .unwrap();
        assert_eq!(comp.observed.t.len(), 11);
        assert_eq!(comp.observed.y.len(), 11);
        for (a, b) in comp.observed.t.iter().zip(&expected_t) {
            assert!((a - b).abs() <= 1e-15);
        }

        let mut ws = Rodas5pMfFastWorkspace::new(&ode, &linear_cfg()).unwrap();
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
            .unwrap();
        ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
        ws.set_g3_current_w(Some(G3CurrentWConfig::default()))
            .unwrap();
        let cw = ws
            .integrate_observed(&ode, (0.0, m.duration), &y0, &adaptive, &schedule)
            .unwrap();
        assert_eq!(cw.observed.t.len(), 11);
        assert_eq!(cw.observed.y.len(), 11);
        for (a, b) in cw.observed.t.iter().zip(&expected_t) {
            assert!((a - b).abs() <= 1e-15);
        }

        let routing = RoutingOptions {
            krylov_ls_workspace: true,
            matrix_free_policy: MfStageSolvePolicy::Shipped,
            ..RoutingOptions::default()
        };
        let pjf = integrate_rodas5p_routed_observed_with_options(
            &ode,
            (0.0, m.duration),
            &y0,
            &adaptive,
            &schedule,
            &routing,
        )
        .unwrap();
        assert_eq!(pjf.run.observed().t.len(), 11);
        assert_eq!(pjf.run.observed().y.len(), 11);
        for (a, b) in pjf.run.observed().t.iter().zip(&expected_t) {
            assert!((a - b).abs() <= 1e-15);
        }
    }
}

#[test]
fn g4_composite_phase_switch_and_work_conservation() {
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-9,
        initial_step: 1e-4,
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };

    for id in ["G-H2", "G-H4", "G-H6", "G-H11"] {
        let m = GHoldoutCase::from_id(id);
        let ode = m.build_ode();
        let y0 = m.y0();
        let schedule = OutputSchedule::new(uniform11(m.duration)).unwrap();
        let res = integrate_g3_composite_fastlane_observed(
            &ode,
            (0.0, m.duration),
            &y0,
            &adaptive,
            &schedule,
            &G3CompositeConfig::for_rtol(1e-6),
            None,
        )
        .unwrap();
        let diag = &res.diagnostics;
        assert!(res.observed.success);
        assert_eq!(diag.initial_phase, "shared_phi");
        assert!(diag.phi_rollback_jvps <= res.observed.counters.jvp_calls);
        assert_eq!(
            res.observed.counters.accepted_steps,
            diag.phi_steps_accepted + diag.rodas_steps_accepted
        );
        assert_eq!(
            res.observed.counters.rejected_steps,
            diag.phi_steps_rejected + diag.rodas_steps_rejected
        );
        if diag.phase_switches == 0 {
            assert_eq!(diag.rodas_steps_accepted, 0);
            assert_eq!(diag.depth_median, 3);
            assert_eq!(diag.depth_p95, 3);
            assert_eq!(diag.fallback_fraction, 0.0);
        } else {
            assert_eq!(diag.phase_switches, 1);
            let total = (diag.phi_steps_accepted + diag.rodas_steps_accepted) as f64;
            let expected_fb = diag.rodas_steps_accepted as f64 / total;
            assert!((diag.fallback_fraction - expected_fb).abs() <= 1e-12);
            assert!(diag.depth_median == 3 || diag.depth_median == 8);
            assert!(diag.depth_p95 == 3 || diag.depth_p95 == 8);
        }
    }
}

#[test]
fn g4_rhs_only_permission_check_zero_jvp_and_jvp_refusal() {
    let jvp_probe_calls = Arc::new(AtomicU64::new(0));
    let n = 4;
    let lams = [1.0_f64, 10.0, 100.0, 1000.0];
    let y0: Vec<f64> = (0..n).map(|i| 1.0 / (4.0 * (i + 1) as f64)).collect();

    // RHS-only FD problem (provides dense Jacobian built from finite-differenced RHS; jvp == None)
    let rhs_only_ode = OdeProblem::new(
        "P11-rhs-only-fd",
        n,
        Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            for i in 0..n {
                out[i] = -lams[i] * y[i] + y[i] * y[i];
            }
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t: f64, y: &[f64]| {
            let mut jac = DenseMatrix::zeros(n, n);
            let mut f0 = vec![0.0; n];
            let mut f1 = vec![0.0; n];
            for i in 0..n {
                f0[i] = -lams[i] * y[i] + y[i] * y[i];
            }
            let eps_base = f64::EPSILON.sqrt();
            for j in 0..n {
                let h = eps_base * y[j].abs().max(1.0);
                let mut yp = y.to_vec();
                yp[j] += h;
                for i in 0..n {
                    f1[i] = -lams[i] * yp[i] + yp[i] * yp[i];
                    jac[(i, j)] = (f1[i] - f0[i]) / h;
                }
            }
            Ok(jac)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();

    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-9,
        initial_step: 1e-3,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(uniform11(1.0)).unwrap();

    // JVP-only arms MUST refuse an RHS-only problem rather than fabricating a JVP.
    assert!(
        integrate_g3_composite_fastlane_observed(
            &rhs_only_ode,
            (0.0, 1.0),
            &y0,
            &adaptive,
            &schedule,
            &G3CompositeConfig::for_rtol(1e-6),
            None,
        )
        .is_err()
    );
    assert!(Rodas5pMfFastWorkspace::new(&rhs_only_ode, &linear_cfg()).is_err());

    // Dense FD route runs with strictly 0 JVP calls.
    let routed = integrate_rodas5p_routed_observed_with_options(
        &rhs_only_ode,
        (0.0, 1.0),
        &y0,
        &adaptive,
        &schedule,
        &RoutingOptions::default(),
    )
    .unwrap();
    assert!(routed.run.observed().success);
    assert_eq!(routed.run.observed().counters.jvp_calls, 0);
    assert_eq!(routed.run.observed().counters.jvp_vectors, 0);
    assert_eq!(jvp_probe_calls.load(Ordering::Relaxed), 0);
}

#[test]
fn g4_nonautonomous_and_small_n_direct_current_w_routing() {
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-6,
        atol: 1e-9,
        initial_step: 1e-4,
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };

    let gh8 = GHoldoutCase::from_id("G-H8");
    let res_gh8 = integrate_g3_composite_fastlane_observed(
        &gh8.build_ode(),
        (0.0, gh8.duration),
        &gh8.y0(),
        &adaptive,
        &OutputSchedule::new(uniform11(gh8.duration)).unwrap(),
        &G3CompositeConfig::for_rtol(1e-6),
        None,
    )
    .unwrap();
    assert!(res_gh8.observed.success);
    assert_eq!(res_gh8.diagnostics.initial_phase, "current_w_rodas5p");
    assert_eq!(res_gh8.diagnostics.phase_switches, 0);
    assert_eq!(res_gh8.diagnostics.depth_median, 8);
    assert_eq!(res_gh8.diagnostics.fallback_fraction, 0.0);

    let (p11, p11_y0) = p11_riccati_problem();
    let res_p11 = integrate_g3_composite_fastlane_observed(
        &p11,
        (0.0, 1.0),
        &p11_y0,
        &adaptive,
        &OutputSchedule::new(uniform11(1.0)).unwrap(),
        &G3CompositeConfig::for_rtol(1e-6),
        None,
    )
    .unwrap();
    assert!(res_p11.observed.success);
    assert_eq!(res_p11.diagnostics.initial_phase, "current_w_rodas5p");
    assert_eq!(res_p11.diagnostics.phase_switches, 0);
    assert_eq!(res_p11.diagnostics.depth_median, 8);
    assert_eq!(res_p11.diagnostics.fallback_fraction, 0.0);
}

#[test]
fn g4_zero_allocation_hot_loop_on_holdout_models() {
    for id in ["G-H2", "G-H8"] {
        let m = GHoldoutCase::from_id(id);
        let ode = m.build_ode();
        let y0 = m.y0();
        let mut ws = Rodas5pMfFastWorkspace::new(&ode, &linear_cfg()).unwrap();
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)
            .unwrap();
        ws.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
        ws.set_g3_current_w(Some(G3CurrentWConfig::default()))
            .unwrap();

        let mut ctr = WorkCounters::default();
        // Warmup outside allocation gate
        ws.attempt(&ode, 0.0, &y0, 1e-4, true, None, 1e-9, 1e-6, &mut ctr)
            .unwrap();
        let y1 = ws.y_new().to_vec();

        let (res, allocs) = count_allocs_on_thread(|| {
            ws.attempt(&ode, 1e-4, &y1, 1e-4, true, None, 1e-9, 1e-6, &mut ctr)
        });
        assert!(res.is_ok(), "attempt failed on {id}");
        assert_eq!(allocs, 0, "hot-loop heap allocations detected on {id}");
    }
}

#[test]
fn g4_manufactured_g_h9_mfg_exact_accuracy() {
    let m = GHoldoutCase::from_id("G-H9-MFG");
    let ode = m.build_ode();
    let y0 = m.y0();
    let exact_end: Vec<f64> = (0..m.n)
        .map(|i| GHoldoutCase::star_terms(i, m.duration).0)
        .collect();
    let adaptive = AdaptiveStepConfig {
        rtol: 1e-7,
        atol: 1e-10,
        initial_step: 1e-4,
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(uniform11(m.duration)).unwrap();
    let res = integrate_g3_composite_fastlane_observed(
        &ode,
        (0.0, m.duration),
        &y0,
        &adaptive,
        &schedule,
        &G3CompositeConfig::for_rtol(1e-7),
        None,
    )
    .unwrap();
    assert!(res.observed.success);
    let diff: Vec<f64> = res
        .observed
        .y
        .last()
        .unwrap()
        .iter()
        .zip(&exact_end)
        .map(|(a, b)| a - b)
        .collect();
    let err = safe_l2(&diff);
    assert!(err <= 1e-6, "G-H9-MFG exact error too high: {err:e}");
}
