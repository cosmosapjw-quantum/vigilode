//! Auxiliary client solve accounting, failure and Off compatibility.
use rodas5p_core::{CoreError, CoreResult, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastInteriorControl, OdeProblem, StageLinearSystem,
    integrate_rodas5p_fast_client_dense_observed,
    integrate_rodas5p_fast_client_dense_observed_with_interior, prothero_robinson_problem,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
struct Client {
    w: f64,
    per_attempt: usize,
    fail_once: bool,
    calls: Arc<AtomicUsize>,
}
impl StageLinearSystem for Client {
    fn dimension(&self) -> usize {
        1
    }
    fn linearize(
        &mut self,
        _: &OdeProblem,
        _: f64,
        _: &[f64],
        _: &mut WorkCounters,
    ) -> CoreResult<()> {
        Ok(())
    }
    fn begin_attempt(&mut self, _: f64, _: &[f64], _: f64) -> CoreResult<()> {
        self.per_attempt = 0;
        Ok(())
    }
    fn factor(&mut self, shift: f64, c: &mut WorkCounters) -> CoreResult<()> {
        self.w = shift + 1.0e5;
        c.direct_factorizations += 1;
        Ok(())
    }
    fn solve_in_place(&mut self, b: &mut [f64], c: &mut WorkCounters) -> CoreResult<()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.per_attempt += 1;
        c.direct_solve_calls += 1;
        if self.per_attempt == 9 && self.fail_once {
            self.fail_once = false;
            return Err(CoreError::LinearSolve("auxiliary failure witness".into()));
        }
        b[0] /= self.w;
        Ok(())
    }
}
fn cfg() -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 100_000,
        ..AdaptiveStepConfig::default()
    }
}
fn client(fail_once: bool, calls: Arc<AtomicUsize>) -> Box<dyn StageLinearSystem> {
    Box::new(Client {
        w: 0.0,
        per_attempt: 0,
        fail_once,
        calls,
    })
}
#[test]
fn old_off_client_entry_is_bit_identical_to_explicit_off() {
    let (p, y) = prothero_robinson_problem(-1.0e5, 0.0, 0.0);
    let a = integrate_rodas5p_fast_client_dense_observed(
        &p,
        client(false, Arc::new(AtomicUsize::new(0))),
        (0.0, 2.0),
        &y,
        &cfg(),
        &[1.0e-8],
    )
    .unwrap();
    let b = integrate_rodas5p_fast_client_dense_observed_with_interior(
        &p,
        client(false, Arc::new(AtomicUsize::new(0))),
        (0.0, 2.0),
        &y,
        &cfg(),
        &[1.0e-8],
        FastInteriorControl::Off,
    )
    .unwrap();
    assert_eq!(a.fast.observed.t, b.fast.observed.t);
    assert_eq!(a.fast.observed.y, b.fast.observed.y);
    assert_eq!(a.fast.observed.counters, b.fast.observed.counters);
    assert_eq!(a.segments, b.segments);
    assert_eq!(a.interior, b.interior);
    assert_eq!(a.fast.driver, b.fast.driver);
    assert_eq!(a.fast.driver, "rodas5p-fast-client-dense-v1");
    assert_eq!(a.interior.samples, 0);
}
#[test]
fn failed_auxiliary_solve_is_charged_once_rejects_and_reuses_jacobian() {
    let (p, y) = prothero_robinson_problem(-1.0e5, 0.0, 0.0);
    let calls = Arc::new(AtomicUsize::new(0));
    let r = integrate_rodas5p_fast_client_dense_observed_with_interior(
        &p,
        client(true, Arc::clone(&calls)),
        (0.0, 2.0),
        &y,
        &cfg(),
        &[1.0e-8],
        FastInteriorControl::WFilteredEnforce,
    )
    .unwrap();
    assert!(r.fast.observed.success);
    let c = &r.fast.observed.counters;
    assert_eq!(c.linear_solve_failures, 1);
    assert!(r.fast.rejected_steps >= 1);
    assert_eq!(c.linear_solves, calls.load(Ordering::SeqCst) as u64);
    assert_eq!(c.direct_solve_calls, c.linear_solves);
    assert_eq!(
        c.linear_solves,
        8 * r.fast.attempts as u64 + r.interior.back_solves
    );
    assert_eq!(r.interior.rhs_calls, r.interior.back_solves);
    assert_eq!(r.interior.back_solves, r.interior.samples + 1);
    assert_eq!(
        r.fast.accepted_steps + r.fast.rejected_steps,
        r.fast.attempts
    );
    assert_eq!(r.segments.len(), r.fast.accepted_steps);
    assert!(r.fast.jacobian_reuses >= 1);
    assert_eq!(c.direct_factorizations, r.fast.attempts as u64);
    let mut value = [0.0];
    let mut worst = 0.0_f64;
    for k in 0..=200 {
        let t = k as f64 * 0.01;
        r.segments.evaluate_into(t, &mut value).unwrap();
        worst = worst.max((value[0] - t.sin()).abs() / (1.0e-8 + 1.0e-6 * t.sin().abs()));
    }
    assert!(worst <= 2.0);
    println!(
        "auxiliary failure: calls={} attempts={} rejects={} interior={:?} worst={worst}",
        c.linear_solves, r.fast.attempts, r.fast.rejected_steps, r.interior
    );
}
