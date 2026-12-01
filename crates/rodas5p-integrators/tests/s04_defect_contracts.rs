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
