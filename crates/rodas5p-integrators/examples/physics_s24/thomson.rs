//! Scalar Fourier mode in a stationary electron bath. See TRANSPORT.md.
//! I occupies 0..=L, Q occupies L+1..2L. Both carry phase i^l.
use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, RoutingOptions,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};
use std::sync::Arc;
const MAX_L: usize = 64;
fn link(l: usize, s: usize) -> f64 {
    let j = (l + 1) as f64;
    ((j * j - (s * s) as f64) / (4. * j * j - 1.)).sqrt()
}
#[derive(Clone, Copy, Debug)]
pub struct Choice {
    pub l: usize,
    pub path: f64,
    pub damp: Option<f64>,
    pub total: f64,
}
/// Uniform-in-time error on l<=2 in normalized Euclidean norm.
/// norm0 bounds the known low input; missing bounds omitted initial data.
/// All l>=3 shells have damping nu. Arithmetic is not outward rounded.
pub fn choose(
    t: f64,
    nu: f64,
    norm0: f64,
    missing: f64,
    budget: f64,
) -> Result<Choice, &'static str> {
    if ![t, nu, norm0, missing, budget]
        .iter()
        .all(|x| x.is_finite() && *x >= 0.)
        || t > 128.
        || nu > 1000.
        || norm0 > 4.
        || budget < 1e-13
        || missing >= budget
    {
        return Err("unsupported scales or unresolved initial radiation");
    }
    let mut path = norm0;
    let mut damp = if nu * t > 1. {
        Some(norm0 * t * nu)
    } else {
        None
    };
    for l in 2..=MAX_L {
        let r = (2 * (l - 1)) as f64;
        let b = link(l, 0);
        path *= (t * b / r) * (t * b / (r - 1.));
        damp = damp.map(|a| a * (b / nu) * (b / nu));
        let total = missing + path.min(damp.unwrap_or(f64::INFINITY));
        if total <= budget {
            return Ok(Choice {
                l,
                path,
                damp,
                total,
            });
        }
    }
    Err("tail order exceeds resource cap")
}
struct Generator {
    top: usize,
    nu: f64,
    i: Vec<f64>,
    q: Vec<f64>,
}
impl Generator {
    fn new(l: usize, nu: f64) -> Self {
        Self {
            top: l,
            nu,
            i: (0..l).map(|j| link(j, 0)).collect(),
            q: (2..l).map(|j| link(j, 2)).collect(),
        }
    }
    fn action(&self, y: &[f64], z: &mut [f64]) {
        let p = self.top + 1;
        for (out, x) in z.iter_mut().zip(y) {
            *out = -self.nu * x;
        }
        z[0] = 0.;
        let a = 6.0_f64.sqrt();
        let gain = self.nu * (y[2] - a * y[p]) / 10.;
        z[2] += gain;
        z[p] -= a * gain;
        for (start, edges) in [(0, &self.i), (p, &self.q)] {
            for (k, b) in edges.iter().enumerate() {
                let j = start + k;
                z[j] -= b * y[j + 1];
                z[j + 1] += b * y[j];
            }
        }
    }
}
fn problem(l: usize, nu: f64) -> OdeProblem {
    let g = Arc::new(Generator::new(l, nu));
    let a = g.clone();
    OdeProblem::new(
        "stationary_thomson",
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
    .unwrap()
}
fn solve(t: f64, nu: f64, q: f64, l: usize, p: i32) -> ([f64; 4], u64, u64, f64) {
    let ode = problem(l, nu);
    let mut init = vec![0.; 2 * l];
    init[0] = 1.;
    init[2] = -q / 5.0_f64.sqrt();
    let rtol = 10.0_f64.powi(-p);
    let ad = AdaptiveStepConfig {
        rtol,
        atol: rtol * 1e-3,
        initial_step: 0.001,
        max_attempts: 10_000,
        ..Default::default()
    };
    let sched = OutputSchedule::new(vec![0., t]).unwrap();
    let linear = RoutingOptions::default().matrix_free;
    let v = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &ode,
        (0., t),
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
    let energy = y.iter().map(|u| u * u).sum::<f64>();
    assert!(energy <= 1. + q * q / 5. + 1e-8);
    (
        [y[0], y[1], -y[2], -y[l + 1]],
        v.counters.rhs_calls,
        v.counters.linear_iterations,
        energy,
    )
}
pub fn run() {
    println!("t,nu,q,budget,p,L,path,damp,bound,E,phase_dipole,I2,Q2,rhs,iters,norm2");
    for t in [2., 8., 16.] {
        for nu in [0., 1., 10., 100.] {
            for q in [-0.5, 0.5] {
                for eps in [0.0, 1e-4, 1e-7] {
                    let sel = if eps == 0. {
                        Choice {
                            l: 2,
                            path: 0.,
                            damp: None,
                            total: 0.,
                        }
                    } else {
                        choose(t, nu, (1.0_f64 + q * q / 5.).sqrt(), 0., eps).unwrap()
                    };
                    let l = sel.l;
                    let bound = if eps == 0. {
                        String::new()
                    } else {
                        format!("{:.17e}", sel.total)
                    };
                    let path = if eps == 0. {
                        String::new()
                    } else {
                        format!("{:.17e}", sel.path)
                    };
                    let damp = sel.damp.map_or_else(String::new, |v| format!("{v:.17e}"));
                    for p in if eps == 0. { &[10][..] } else { &[10, 12][..] } {
                        let ([e, d, i, s], rhs, iters, en) = solve(t, nu, q, l, *p);
                        println!(
                            "{t},{nu},{q},{eps},{p},{l},{path},{damp},{bound},{e:.17e},{d:.17e},{i:.17e},{s:.17e},{rhs},{iters},{en:.17e}"
                        );
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unresolved_tail_is_not_silently_discarded() {
        assert!(choose(1., 1., 1., 0.1, 1e-5).is_err());
        assert!(choose(2., -1., 1., 0., 1e-6).is_err());
        assert!(choose(f64::NAN, 1., 1., 0., 1e-6).is_err());
        assert!(choose(0., 1., 1., 0., 1e-6).is_ok_and(|c| c.l == 2));
        assert!(choose(64., 0., 1., 0., 1e-13).is_ok());
        assert_eq!(
            choose(128., 0., 1., 0., 1e-13).unwrap_err(),
            "tail order exceeds resource cap"
        );
        assert!(
            choose(16., 100., 1., 0., 1e-7).unwrap().l < choose(16., 0., 1., 0., 1e-7).unwrap().l
        );
    }
    #[test]
    fn skew_streaming_and_dissipative_scattering() {
        for l in [2, 3, 19, 64] {
            let x: Vec<_> = (0..2 * l).map(|j| ((j + 3) as f64).sin()).collect();
            for nu in [0., 1., 100.] {
                let mut y = vec![0.; 2 * l];
                Generator::new(l, nu).action(&x, &mut y);
                let diss = nu
                    * (x[1..].iter().map(|z| z * z).sum::<f64>()
                        - (x[2] - 6.0_f64.sqrt() * x[l + 1]).powi(2) / 10.);
                assert!((x.iter().zip(y).map(|(a, b)| a * b).sum::<f64>() + diss).abs() < 1e-10);
            }
        }
    }
    #[test]
    fn free_monopole() {
        let t = 2.0_f64;
        let ([e, _, _, q], _, _, _) = solve(t, 0., 0., 16, 10);
        assert!((e - t.sin() / t).abs() < 1e-9 && q.abs() < 1e-12);
    }
}
