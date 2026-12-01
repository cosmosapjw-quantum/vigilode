//! The right-preconditioner slot of the U-form matrix-free driver (plan
//! VIGILODE-UC-20261201, node UC-P2): without a preconditioner the driver is
//! the one it was, the preconditioner changes iterations and not accuracy,
//! its work is counted, its refusal rejects the attempt, a clone has its own
//! state, and every request outside the slot's scope is refused.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rodas5p_core::{CoreError, CoreResult, LinearSolverConfig, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OdeProblem, OutputSchedule,
    Rodas5pMfFastWorkspace, Rodas5pMfPreconditionedResult, RoutingOptions, StagePreconditioner,
    StageTargetOptions, StageTargetPolicy, integrate_rodas5p_mf_fast_observed_preconditioned,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};

const P2: MfStageSolvePolicy = MfStageSolvePolicy::ColumnTestedDoubling;
const SPAN: (f64, f64) = (0.0, 0.1);

/// `z I - diag(d)`, refusing every shift at or below `floor`.
struct Diagonal {
    d: Vec<f64>,
    floor: f64,
    shift: f64,
    prepared: Arc<AtomicU64>,
}

impl Diagonal {
    fn boxed(d: Vec<f64>) -> (Box<dyn StagePreconditioner>, Arc<AtomicU64>) {
        Self::with_floor(d, 0.0)
    }

    fn with_floor(d: Vec<f64>, floor: f64) -> (Box<dyn StagePreconditioner>, Arc<AtomicU64>) {
        let prepared = Arc::new(AtomicU64::new(0));
        let boxed = Box::new(Self {
            d,
            floor,
            shift: f64::NAN,
            prepared: Arc::clone(&prepared),
        });
        (boxed, prepared)
    }
}

impl StagePreconditioner for Diagonal {
    fn dimension(&self) -> usize {
        self.d.len()
    }
    fn id(&self) -> &'static str {
        "test-diagonal"
    }
    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.prepared.fetch_add(1, Ordering::Relaxed);
        if shift <= self.floor {
            return Err(CoreError::LinearSolve("test refusal".into()));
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
            floor: self.floor,
            shift: f64::NAN,
            prepared: Arc::clone(&self.prepared),
        })
    }
}

fn linear() -> LinearSolverConfig {
    RoutingOptions::default().matrix_free
}

fn adaptive(rtol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        atol: 1.0e-3 * rtol,
        rtol,
        initial_step: 1.0e-6,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    }
}

fn schedule(span: (f64, f64)) -> OutputSchedule {
    OutputSchedule::new(vec![span.0, span.1]).expect("a schedule")
}

fn run(
    problem: &OdeProblem,
    y0: &[f64],
    rtol: f64,
    policy: MfStageSolvePolicy,
    preconditioner: Box<dyn StagePreconditioner>,
) -> CoreResult<Rodas5pMfPreconditionedResult> {
    integrate_rodas5p_mf_fast_observed_preconditioned(
        problem,
        SPAN,
        y0,
        &adaptive(rtol),
        &schedule(SPAN),
        MfPreconditionedOptions {
            linear: linear(),
            policy,
            preconditioner,
        },
    )
}

/// `y' = diag(lambda) y`, with a JVP.
fn decay(lambda: &[f64]) -> OdeProblem {
    let (a, b) = (lambda.to_vec(), lambda.to_vec());
    OdeProblem::new(
        "uc-p2-decay",
        lambda.len(),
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
    .expect("a problem")
}

#[test]
fn s04_exact_current_inverse_avoids_arnoldi_and_checks_true_stage() {
    let lambda = [-1.0, -4.0, -11.0, -70.0];
    let p = decay(&lambda);
    let y = [1.0, -0.4, 0.2, 0.9];
    for cap in [1, 2] {
        let mut ws = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
        ws.set_gmres_into(true);
        ws.set_stage_solve_policy(P2).unwrap();
        ws.set_stage_preconditioner(Some(Diagonal::boxed(lambda.to_vec()).0))
            .unwrap();
        ws.set_defect_corrections(cap).unwrap();
        ws.set_stage_solve_records(true);
        let mut c = WorkCounters::default();
        ws.attempt(&p, 0.0, &y, 0.01, true, None, 1e-9, 1e-6, &mut c)
            .unwrap();
        assert_eq!(c.linear_solves, 8);
        assert_eq!(
            c.preconditioner_apps, 8,
            "the exact inverse must be applied once per stage"
        );
        assert_eq!(c.jvp_calls, 8);
        assert_eq!(c.linear_iterations, 0);
        assert_eq!(ws.stage_preconditioner_work().applications, 8);
        assert_eq!(ws.stage_solve_records().unwrap().len(), 8);
        for r in ws.stage_solve_records().unwrap() {
            assert!(r.residual_norm <= r.threshold);
        }
        let gamma = rodas5p_core::rodas5p_coefficients().unwrap().gamma;
        for ((u, y), l) in ws.stage(0).iter().zip(y).zip(lambda) {
            let b = 0.01 * gamma * l * y;
            assert!((b - (u - 0.01 * gamma * l * u)).abs() <= 1e-10 * b.abs() + 1e-14);
        }
    }
}

#[test]
fn s04_warm_and_cold_fallbacks_preserve_live_residual_and_account_all_work() {
    let lambda = [-1.0, -4.0, -11.0, -70.0];
    let p = decay(&lambda);
    let y = [1.0, -0.4, 0.2, 0.9];
    for (diag, warm) in [(vec![0.0; 4], true), (vec![1000.0; 4], false)] {
        let make = |cap| {
            let mut ws = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
            ws.set_gmres_into(true);
            ws.set_stage_solve_policy(P2).unwrap();
            ws.set_stage_preconditioner(Some(Diagonal::boxed(diag.clone()).0))
                .unwrap();
            ws.set_defect_corrections(cap).unwrap();
            ws.set_stage_solve_records(true);
            ws.set_residual_accounting(rodas5p_krylov::ResidualAccounting::ReuseConfirmed);
            ws
        };
        let mut base = make(0);
        let mut dc = make(2);
        let (mut c0, mut c1) = (WorkCounters::default(), WorkCounters::default());
        base.attempt(&p, 0.0, &y, 0.01, true, None, 1e-9, 1e-6, &mut c0)
            .unwrap();
        dc.attempt(&p, 0.0, &y, 0.01, true, None, 1e-9, 1e-6, &mut c1)
            .unwrap();
        let stats = dc.defect_correction_statistics();
        assert_eq!(stats.trials, 8);
        assert_eq!(stats.admitted, [0; 3]);
        assert_eq!(stats.applications, 24);
        assert_eq!(stats.residual_checks, 24);
        assert_eq!(stats.warm_fallbacks, if warm { 8 } else { 0 });
        assert_eq!(stats.cold_fallbacks, if warm { 0 } else { 8 });
        assert_eq!(c1.linear_solves, 8);
        assert_eq!(
            c1.preconditioner_apps,
            dc.stage_preconditioner_work().applications
        );
        if !warm {
            assert_eq!(dc.y_new(), base.y_new());
            assert_eq!(c1.preconditioner_apps, c0.preconditioner_apps + 24);
            assert_eq!(c1.jvp_calls, c0.jvp_calls + 24);
        }
        for (a, b) in dc.y_new().iter().zip(base.y_new()) {
            assert!((a - b).abs() < 1e-9);
        }
        for r in dc.stage_solve_records().unwrap() {
            assert!(r.residual_norm <= r.threshold);
        }

        // Reconstruct every raw-U right hand side from actual returned stages,
        // independently of the native stage-solver residual report.
        let cf = rodas5p_core::rodas5p_coefficients().unwrap();
        let hg = 0.01 * cf.gamma;
        for i in 0..8 {
            let mut b = [0.0; 4];
            let mut r = [0.0; 4];
            for k in 0..4 {
                let mut y_stage = y[k];
                let mut c = 0.0;
                for j in 0..i {
                    y_stage += cf.a[(i, j)] * dc.stage(j)[k];
                    c += cf.gamma * cf.c_matrix[(i, j)] * dc.stage(j)[k];
                }
                b[k] = hg * lambda[k] * y_stage + c;
                let u = dc.stage(i)[k];
                r[k] = b[k] - (u - hg * lambda[k] * u);
            }
            let target = (1e-10 * rodas5p_core::safe_l2(&b)).max(cf.gamma.abs() * 1e-14);
            assert!(rodas5p_core::safe_l2(&r) <= target * 1.001 + 1e-15);
        }
        // A changed shift prepares a new PC; compare against a fresh workspace.
        let mut c2 = WorkCounters::default();
        dc.attempt(&p, 0.0, &y, 0.004, false, None, 1e-9, 1e-6, &mut c2)
            .unwrap();
        let mut fresh = make(2);
        fresh
            .attempt(
                &p,
                0.0,
                &y,
                0.004,
                true,
                None,
                1e-9,
                1e-6,
                &mut WorkCounters::default(),
            )
            .unwrap();
        assert_eq!(dc.y_new(), fresh.y_new());
    }
}

#[test]
fn s04_unsupported_configuration_refuses_before_callbacks() {
    let p = decay(&[-1., -2.]);
    let mut ws = Rodas5pMfFastWorkspace::new(&p, &linear()).unwrap();
    assert!(ws.set_defect_corrections(3).is_err());
    ws.set_gmres_into(true);
    ws.set_stage_solve_policy(P2).unwrap();
    ws.set_defect_corrections(1).unwrap();
    let mut c = WorkCounters::default();
    let err = ws.attempt(&p, 0., &[1., 1.], 0.01, true, None, 1e-9, 1e-6, &mut c);
    assert!(matches!(err, Err(CoreError::InvalidInput(_))));
    assert_eq!(c.rhs_calls, 0);
    assert_eq!(c.jvp_calls, 0);
}
