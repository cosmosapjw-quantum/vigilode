use rodas5p_core::WorkCounters;
use vigilode::{DerivativeFallback, Dopri5, FallbackEngine, Jacobian, Options, Problem, Rodas5p};
#[derive(Clone, Debug)]
pub struct Run {
    pub success: bool,
    pub time: f64,
    pub state: Vec<f64>,
    pub attempts: usize,
    pub accepted: usize,
    pub rejected: usize,
    pub work: WorkCounters,
    pub route: &'static str,
    pub message: String,
}
pub fn explicit(p: &Problem, span: (f64, f64), u: &[f64], o: &Options) -> Result<Run, String> {
    let r = Dopri5::solve(p, span, u, o).map_err(|e| e.to_string())?;
    Ok(Run {
        success: r.success && r.final_time == span.1,
        time: r.final_time,
        state: r.final_state,
        attempts: r.stats.attempts,
        accepted: r.stats.accepted_steps,
        rejected: r.stats.rejected_steps,
        work: r.stats.counters,
        route: "DOPRI",
        message: r.message,
    })
}
pub fn direct(p: &Problem, span: (f64, f64), u: &[f64], o: &Options) -> Result<Run, String> {
    let r = Rodas5p::solve(p, span, u, o).map_err(|e| e.to_string())?;
    let t = *r.t.last().unwrap_or(&span.0);
    Ok(Run {
        success: r.is_success() && t == span.1,
        time: t,
        state: r.final_state().unwrap_or(u).to_vec(),
        attempts: r.stats.attempts,
        accepted: r.stats.accepted_steps,
        rejected: r.stats.rejected_steps,
        work: WorkCounters::from(&r.stats.counters),
        route: "DIRECT",
        message: r.stats.driver_message.clone(),
    })
}
pub fn pilot(
    p: &Problem,
    span: (f64, f64),
    u: &[f64],
    o: &Options,
    permission: DerivativeFallback,
    cap: usize,
) -> Result<Run, String> {
    let permitted = match (permission, p.jacobian_provider()) {
        (DerivativeFallback::ProvidedOnly, Jacobian::Dense(_) | Jacobian::Banded { .. }) => {
            p.is_autonomous() || p.time_derivative_fn().is_some()
        }
        (DerivativeFallback::AllowFiniteDifference, Jacobian::FiniteDifference) => {
            p.dimension() <= 8 && p.is_autonomous()
        }
        _ => false,
    };
    let quota = cap.min(o.max_steps / 2);
    if !permitted || quota == 0 {
        return explicit(p, span, u, o);
    }
    let mut po = o.clone();
    po.max_steps = quota;
    let r = Dopri5::solve(p, span, u, &po).map_err(|e| e.to_string())?;
    let mut a = Run {
        success: r.success && r.final_time == span.1,
        time: r.final_time,
        state: r.final_state,
        attempts: r.stats.attempts,
        accepted: r.stats.accepted_steps,
        rejected: r.stats.rejected_steps,
        work: r.stats.counters,
        route: "DOPRI",
        message: r.message,
    };
    if a.success
        || !FallbackEngine::follows_explicit_stop(r.stop_reason, r.callback_failure.is_some())
        || a.time >= span.1
    {
        return Ok(a);
    }
    let mut next = o.clone();
    next.max_steps = FallbackEngine::remaining_attempts(o.max_steps, a.attempts);
    if next.max_steps == 0 {
        return Ok(a);
    }
    // Retain physical prefix and do not replace it with a recomputed solution.
    match direct(p, (a.time, span.1), &a.state, &next) {
        Ok(b) => {
            a.success = b.success;
            a.time = b.time;
            a.state = b.state;
            a.attempts += b.attempts;
            a.accepted += b.accepted;
            a.rejected += b.rejected;
            a.work.accumulate(b.work);
            a.route = "DOPRI_DIRECT";
            a.message = b.message;
        }
        Err(e) => {
            a.success = false;
            a.route = "DOPRI_DIRECT_REFUSED";
            a.message = e;
        }
    }
    Ok(a)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use vigilode::{Atol, CallbackError};
    fn opts() -> Options {
        Options {
            rtol: 1e-7,
            atol: Atol::Scalar(1e-10),
            h0: 1e-3,
            max_steps: 10000,
            ..Default::default()
        }
    }
    #[test]
    fn budgeted_pilot_continues_with_direct_and_no_jvp() {
        let n = Arc::new(AtomicUsize::new(0));
        let j = n.clone();
        let p = Problem::new(1, |_, y, z| {
            z[0] = -1000. * y[0];
            Ok(())
        })
        .jacobian(Jacobian::dense(move |_, _, a| {
            j.fetch_add(1, Ordering::Relaxed);
            a[0] = -1000.;
            Ok(())
        }))
        .autonomous();
        let r = pilot(
            &p,
            (0., 1.),
            &[1.],
            &opts(),
            DerivativeFallback::ProvidedOnly,
            2,
        )
        .unwrap();
        assert!(r.success);
        assert_eq!(r.route, "DOPRI_DIRECT");
        assert!(r.state[0].abs() < 1e-8);
        assert!(n.load(Ordering::Relaxed) > 0);
        assert_eq!(r.work.jvp_calls, 0);
        assert_eq!(r.attempts, r.accepted + r.rejected);
        assert!(r.attempts <= 10000);
    }
    #[test]
    fn forbidden_and_fatal_never_call_derivatives() {
        let n = Arc::new(AtomicUsize::new(0));
        let j = n.clone();
        let p = Problem::new(1, |_, _, _| {
            Err(CallbackError::Fatal("intentional test".into()))
        })
        .jacobian(Jacobian::dense(move |_, _, _| {
            j.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }))
        .autonomous();
        let r = pilot(
            &p,
            (0., 1.),
            &[1.],
            &opts(),
            DerivativeFallback::ProvidedOnly,
            2,
        )
        .unwrap();
        assert!(!r.success);
        assert_eq!(r.time, 0.);
        assert_eq!(n.load(Ordering::Relaxed), 0);
        let j = n.clone();
        let p = Problem::new(1, |_, y, z| {
            z[0] = -y[0];
            Ok(())
        })
        .jacobian(Jacobian::dense(move |_, _, _| {
            j.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }))
        .autonomous();
        let r = pilot(
            &p,
            (0., 1.),
            &[1.],
            &opts(),
            DerivativeFallback::Forbidden,
            2,
        )
        .unwrap();
        assert!(r.success);
        assert_eq!(r.route, "DOPRI");
        assert_eq!(n.load(Ordering::Relaxed), 0);
    }
}
