//! A3: Separate truncation, initial omission, temporal integration, roundoff, and
//! angular-reference errors on the 4 low-order Thomson observables, and halt order
//! escalation whenever temporal error dominates the accuracy budget.

use std::sync::Arc;

use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, RoutingOptions,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};

use crate::a2_rigorous_choose::{ChooseError, choose_rigorous};

fn link(l: usize, s: usize) -> f64 {
    let j = (l + 1) as f64;
    ((j * j - (s * s) as f64) / (4. * j * j - 1.)).sqrt()
}

pub struct ThomsonGenerator {
    pub top: usize,
    pub nu: f64,
    i_edges: Vec<f64>,
    q_edges: Vec<f64>,
}

impl ThomsonGenerator {
    pub fn new(l: usize, nu: f64) -> Self {
        Self {
            top: l,
            nu,
            i_edges: (0..l).map(|j| link(j, 0)).collect(),
            q_edges: (2..l).map(|j| link(j, 2)).collect(),
        }
    }

    pub fn action(&self, y: &[f64], z: &mut [f64]) {
        let p = self.top + 1;
        for (out, x) in z.iter_mut().zip(y) {
            *out = -self.nu * x;
        }
        z[0] = 0.0;
        let a = 6.0_f64.sqrt();
        let gain = self.nu * (y[2] - a * y[p]) / 10.0;
        z[2] += gain;
        z[p] -= a * gain;
        for (start, edges) in [(0, &self.i_edges), (p, &self.q_edges)] {
            for (k, b) in edges.iter().enumerate() {
                let j = start + k;
                z[j] -= b * y[j + 1];
                z[j + 1] += b * y[j];
            }
        }
    }
}

pub fn solve_thomson_rodas5p(
    t: f64,
    nu: f64,
    q: f64,
    eta_i3: f64,
    l: usize,
    p: i32,
) -> ([f64; 4], u64, u64) {
    let g = Arc::new(ThomsonGenerator::new(l, nu));
    let a = g.clone();
    let ode = OdeProblem::new(
        "s25_thomson",
        2 * l,
        Arc::new(move |_, u, z| {
            a.action(u, z);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, v, z| {
            g.action(v, z);
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let mut init = vec![0.0; 2 * l];
    init[0] = 1.0;
    init[2] = -q / 5.0_f64.sqrt();
    if l >= 3 && eta_i3 != 0.0 {
        init[3] = eta_i3;
    }
    let rtol = 10.0_f64.powi(-p);
    let ad = AdaptiveStepConfig {
        rtol,
        atol: rtol * 1e-3,
        initial_step: 0.001,
        max_attempts: 20_000,
        ..Default::default()
    };
    let sched = OutputSchedule::new(vec![0.0, t]).unwrap();
    let linear = RoutingOptions::default().matrix_free;
    let v = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &ode,
        (0.0, t),
        &init,
        &linear,
        &ad,
        &sched,
        MfStageSolvePolicy::ColumnTestedDoubling,
        false,
    )
    .unwrap()
    .observed;
    assert!(v.success && v.y.len() == 2);
    let y = &v.y[1];
    (
        [y[0], y[1], -y[2], -y[l + 1]],
        v.counters.rhs_calls,
        v.counters.linear_iterations,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetRegime {
    BalancedClosureReady,
    TemporalDominatedTightenRtol,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiagnosticSelection {
    pub l: usize,
    pub bound_hi: f64,
    pub temporal_probe_diff: f64,
    pub regime: BudgetRegime,
    pub recommended_p: i32,
}

/// Diagnoses whether temporal discretization error dominates the truncation budget.
/// When the two-tolerance probe difference exceeds `budget`, refuses to escalate `L`
/// and recommends tightening `rtol` (higher `p`) instead.
pub fn diagnose_and_select_thomson(
    t: f64,
    nu: f64,
    q: f64,
    missing: f64,
    budget: f64,
    p: i32,
) -> Result<DiagnosticSelection, ChooseError> {
    let norm0 = (1.0 + q * q / 5.0).sqrt();
    let sel = choose_rigorous(t, nu, norm0, missing, budget)?;
    let (y_cur, _, _) = solve_thomson_rodas5p(t, nu, q, 0.0, sel.l, p);
    let (y_ref, _, _) = solve_thomson_rodas5p(t, nu, q, 0.0, sel.l, p + 2);
    let temporal_probe_diff = y_cur
        .iter()
        .zip(&y_ref)
        .map(|(a, b)| (a - b) * (a - b))
        .sum::<f64>()
        .sqrt();
    if temporal_probe_diff > budget {
        Ok(DiagnosticSelection {
            l: sel.l,
            bound_hi: sel.total_hi,
            temporal_probe_diff,
            regime: BudgetRegime::TemporalDominatedTightenRtol,
            recommended_p: p + 2,
        })
    } else {
        Ok(DiagnosticSelection {
            l: sel.l,
            bound_hi: sel.total_hi,
            temporal_probe_diff,
            regime: BudgetRegime::BalancedClosureReady,
            recommended_p: p,
        })
    }
}

pub fn run_cli() {
    println!("t,nu,q,eta_i3,budget,p,L,bound_hi,regime,recommended_p,temporal_probe_diff,E,I1,I2,Q2,rhs,iters");
    let cases: [(f64, f64, f64, f64, f64); 4] = [
        (8.0, 1.0, 0.5, 0.0, 1e-7),
        (16.0, 0.0, -0.5, 0.0, 1e-7),
        (8.0, 10.0, 0.5, 0.0, 1e-4),
        (8.0, 1.0, 0.5, 5e-8, 1e-7),
    ];
    for (t, nu, q, eta_i3, budget) in cases {
        let norm0 = (1.0 + q * q / 5.0).sqrt();
        let sel = choose_rigorous(t, nu, norm0, eta_i3, budget).unwrap();
        for p in [4, 6, 8, 10, 12] {
            let (y, rhs, iters) = solve_thomson_rodas5p(t, nu, q, eta_i3, sel.l, p);
            let diag = diagnose_and_select_thomson(t, nu, q, eta_i3, budget, p).unwrap();
            let reg_s = match diag.regime {
                BudgetRegime::BalancedClosureReady => "balanced",
                BudgetRegime::TemporalDominatedTightenRtol => "temporal_dominated",
            };
            println!(
                "{t},{nu},{q},{eta_i3:.17e},{budget:.17e},{p},{},{:.17e},{reg_s},{},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{rhs},{iters}",
                sel.l,
                sel.total_hi,
                diag.recommended_p,
                diag.temporal_probe_diff,
                y[0],
                y[1],
                y[2],
                y[3]
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halts_order_escalation_when_temporal_error_dominates() {
        let d_loose = diagnose_and_select_thomson(16.0, 0.0, -0.5, 0.0, 1e-7, 4).unwrap();
        assert_eq!(d_loose.regime, BudgetRegime::TemporalDominatedTightenRtol);
        assert_eq!(d_loose.recommended_p, 6);
        let d_tight = diagnose_and_select_thomson(16.0, 0.0, -0.5, 0.0, 1e-7, 10).unwrap();
        assert_eq!(d_tight.regime, BudgetRegime::BalancedClosureReady);
        assert_eq!(d_tight.recommended_p, 10);
        assert_eq!(d_loose.l, d_tight.l); // L does NOT escalate when p is too loose!
    }

    #[test]
    fn nonzero_initial_omission_is_propagated_and_bounded() {
        let eta = 5e-8;
        let (y0, _, _) = solve_thomson_rodas5p(8.0, 1.0, 0.5, 0.0, 12, 10);
        let (y1, _, _) = solve_thomson_rodas5p(8.0, 1.0, 0.5, eta, 12, 10);
        let diff = y0
            .iter()
            .zip(&y1)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(diff > 0.0 && diff <= eta + 1e-10);
    }
}
