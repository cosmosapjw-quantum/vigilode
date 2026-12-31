//! B1: Time-dependent scattering rate nu(t) on a flat single Fourier mode.
//! Demonstrates non-commutativity [S, C] != 0 via reversed histories with equal
//! optical depth, verifies segmented RODAS5P integration across discontinuities,
//! and recovers S24 in the constant-nu limit.

use std::sync::Arc;

use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, RoutingOptions,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};

fn link(l: usize, s: usize) -> f64 {
    let j = (l + 1) as f64;
    ((j * j - (s * s) as f64) / (4. * j * j - 1.)).sqrt()
}

pub struct SplitThomsonOp {
    pub top: usize,
    i_edges: Vec<f64>,
    q_edges: Vec<f64>,
}

impl SplitThomsonOp {
    pub fn new(l: usize) -> Self {
        Self {
            top: l,
            i_edges: (0..l).map(|j| link(j, 0)).collect(),
            q_edges: (2..l).map(|j| link(j, 2)).collect(),
        }
    }

    /// Collision operator C y (unit scattering rate).
    pub fn apply_collision(&self, y: &[f64], z: &mut [f64]) {
        let p = self.top + 1;
        for (out, x) in z.iter_mut().zip(y) {
            *out = -*x;
        }
        z[0] = 0.0;
        let a = 6.0_f64.sqrt();
        let gain = (y[2] - a * y[p]) / 10.0;
        z[2] += gain;
        z[p] -= a * gain;
    }

    /// Total generator (S + nu * C) y.
    pub fn apply_total(&self, nu: f64, y: &[f64], z: &mut [f64]) {
        self.apply_collision(y, z);
        for out in z.iter_mut() {
            *out *= nu;
        }
        let p = self.top + 1;
        for (start, edges) in [(0, &self.i_edges), (p, &self.q_edges)] {
            for (k, b) in edges.iter().enumerate() {
                let j = start + k;
                z[j] -= b * y[j + 1];
                z[j + 1] += b * y[j];
            }
        }
    }

    /// Time derivative nu_dot * C y for non-autonomous partial_t.
    pub fn apply_partial_t(&self, nu_dot: f64, y: &[f64], z: &mut [f64]) {
        self.apply_collision(y, z);
        for out in z.iter_mut() {
            *out *= nu_dot;
        }
    }
}

pub fn solve_segmented<F, G>(
    knots: &[f64],
    nu_fn: F,
    nu_dot_fn: G,
    autonomous_hint: bool,
    l: usize,
    q: f64,
    p: i32,
) -> ([f64; 4], u64, u64, f64)
where
    F: Fn(f64) -> f64 + Send + Sync + 'static,
    G: Fn(f64) -> f64 + Send + Sync + 'static,
{
    assert!(knots.len() >= 2);
    let op = Arc::new(SplitThomsonOp::new(l));
    let nu_arc = Arc::new(nu_fn);
    let nud_arc = Arc::new(nu_dot_fn);
    let mut y = vec![0.0; 2 * l];
    y[0] = 1.0;
    y[2] = -q / 5.0_f64.sqrt();

    let rtol = 10.0_f64.powi(-p);
    let linear = RoutingOptions::default().matrix_free;
    let mut total_rhs = 0u64;
    let mut total_iters = 0u64;

    for win in knots.windows(2) {
        let (t0, t1) = (win[0], win[1]);
        let op_r = op.clone();
        let op_j = op.clone();
        let op_t = op.clone();
        let nu_r = nu_arc.clone();
        let nu_j = nu_arc.clone();
        let nud_t = nud_arc.clone();
        type PartialFn = Arc<
            dyn Fn(f64, &[f64], &mut [f64]) -> rodas5p_core::CoreResult<()> + Send + Sync,
        >;
        let partial_t: Option<PartialFn> = if autonomous_hint {
            None
        } else {
            Some(Arc::new(move |t: f64, u: &[f64], z: &mut [f64]| {
                op_t.apply_partial_t(nud_t(t), u, z);
                Ok(())
            }))
        };
        let ode = OdeProblem::new(
            "s25_b1_timedep_nu",
            2 * l,
            Arc::new(move |t, u, z| {
                op_r.apply_total(nu_r(t), u, z);
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |t, _, v, z| {
                op_j.apply_total(nu_j(t), v, z);
                Ok(())
            })),
            partial_t,
            autonomous_hint,
            None,
            None,
        )
        .unwrap();
        let ad = AdaptiveStepConfig {
            rtol,
            atol: rtol * 1e-3,
            initial_step: 0.001,
            max_attempts: 40_000,
            ..Default::default()
        };
        let sched = OutputSchedule::new(vec![t0, t1]).unwrap();
        let res = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
            &ode,
            (t0, t1),
            &y,
            &linear,
            &ad,
            &sched,
            MfStageSolvePolicy::ColumnTestedDoubling,
            false,
        )
        .unwrap()
        .observed;
        assert!(res.success && res.y.len() == 2);
        y = res.y[1].clone();
        total_rhs += res.counters.rhs_calls;
        total_iters += res.counters.linear_iterations;
    }
    let energy = y.iter().map(|v| v * v).sum::<f64>();
    ([y[0], y[1], -y[2], -y[l + 1]], total_rhs, total_iters, energy)
}

pub fn run_cli() {
    let l = 18;
    let q = 0.5;
    let p = 10;
    println!("case,mode,tau_opt,E,I1,I2,Q2,rhs,iters,energy");

    let cases: [(&str, &str, f64); 7] = [
        ("const_s24", "autonomous", 8.0),
        ("step_early", "segmented", 40.8),
        ("step_late", "segmented", 40.8),
        ("step_mean", "autonomous", 40.8),
        ("step_early_unsplit", "unsplit_jump", 40.8),
        ("smooth_early", "nonauto_partial_t", 40.8),
        ("smooth_late", "nonauto_partial_t", 40.8),
    ];
    for (name, mode, tau_opt) in cases {
        let (y, rhs, iters, en) = match name {
            "const_s24" => solve_segmented(&[0.0, 8.0], |_| 1.0, |_| 0.0, true, l, q, p),
            "step_early" => {
                // Split strictly at discontinuity t=4.0; evaluate segment interior with strict half check.
                let (y1, r1, i1, _) = {
                    let s = solve_segmented(&[0.0, 4.0], |_| 10.0, |_| 0.0, true, l, q, p);
                    s
                };
                let _ = y1;
                let op = Arc::new(SplitThomsonOp::new(l));
                let mut state = vec![0.0; 2 * l];
                state[0] = 1.0;
                state[2] = -q / 5.0_f64.sqrt();
                let rtol = 10.0_f64.powi(-p);
                let linear = RoutingOptions::default().matrix_free;
                let (mut tr, mut ti) = (0u64, 0u64);
                for (t0, t1, nu_v) in [(0.0, 4.0, 10.0), (4.0, 8.0, 0.2)] {
                    let op_r = op.clone();
                    let op_j = op.clone();
                    let ode = OdeProblem::new(
                        "b1_seg",
                        2 * l,
                        Arc::new(move |_, u, z| {
                            op_r.apply_total(nu_v, u, z);
                            Ok(())
                        }),
                        None,
                        None,
                        Some(Arc::new(move |_, _, v, z| {
                            op_j.apply_total(nu_v, v, z);
                            Ok(())
                        })),
                        None,
                        true,
                        None,
                        None,
                    )
                    .unwrap();
                    let ad = AdaptiveStepConfig {
                        rtol,
                        atol: rtol * 1e-3,
                        initial_step: 0.001,
                        max_attempts: 40_000,
                        ..Default::default()
                    };
                    let res = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
                        &ode,
                        (t0, t1),
                        &state,
                        &linear,
                        &ad,
                        &OutputSchedule::new(vec![t0, t1]).unwrap(),
                        MfStageSolvePolicy::ColumnTestedDoubling,
                        false,
                    )
                    .unwrap()
                    .observed;
                    state = res.y[1].clone();
                    tr += res.counters.rhs_calls;
                    ti += res.counters.linear_iterations;
                }
                let _ = (r1, i1);
                let e = state.iter().map(|v| v * v).sum::<f64>();
                ([state[0], state[1], -state[2], -state[l + 1]], tr, ti, e)
            }
            "step_late" => {
                let op = Arc::new(SplitThomsonOp::new(l));
                let mut state = vec![0.0; 2 * l];
                state[0] = 1.0;
                state[2] = -q / 5.0_f64.sqrt();
                let rtol = 10.0_f64.powi(-p);
                let linear = RoutingOptions::default().matrix_free;
                let (mut tr, mut ti) = (0u64, 0u64);
                for (t0, t1, nu_v) in [(0.0, 4.0, 0.2), (4.0, 8.0, 10.0)] {
                    let op_r = op.clone();
                    let op_j = op.clone();
                    let ode = OdeProblem::new(
                        "b1_seg",
                        2 * l,
                        Arc::new(move |_, u, z| {
                            op_r.apply_total(nu_v, u, z);
                            Ok(())
                        }),
                        None,
                        None,
                        Some(Arc::new(move |_, _, v, z| {
                            op_j.apply_total(nu_v, v, z);
                            Ok(())
                        })),
                        None,
                        true,
                        None,
                        None,
                    )
                    .unwrap();
                    let ad = AdaptiveStepConfig {
                        rtol,
                        atol: rtol * 1e-3,
                        initial_step: 0.001,
                        max_attempts: 40_000,
                        ..Default::default()
                    };
                    let res = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
                        &ode,
                        (t0, t1),
                        &state,
                        &linear,
                        &ad,
                        &OutputSchedule::new(vec![t0, t1]).unwrap(),
                        MfStageSolvePolicy::ColumnTestedDoubling,
                        false,
                    )
                    .unwrap()
                    .observed;
                    state = res.y[1].clone();
                    tr += res.counters.rhs_calls;
                    ti += res.counters.linear_iterations;
                }
                let e = state.iter().map(|v| v * v).sum::<f64>();
                ([state[0], state[1], -state[2], -state[l + 1]], tr, ti, e)
            }
            "step_mean" => solve_segmented(&[0.0, 8.0], |_| 5.1, |_| 0.0, true, l, q, p),
            "step_early_unsplit" => solve_segmented(
                &[0.0, 8.0],
                |t| if t < 4.0 { 10.0 } else { 0.2 },
                |_| 0.0,
                false,
                l,
                q,
                p,
            ),
            "smooth_early" => solve_segmented(
                &[0.0, 8.0],
                |t| 5.1 - 4.9 * (3.0 * (t - 4.0)).tanh(),
                |t| {
                    let c = (3.0 * (t - 4.0)).cosh();
                    -14.7 / (c * c)
                },
                false,
                l,
                q,
                p,
            ),
            "smooth_late" => solve_segmented(
                &[0.0, 8.0],
                |t| 5.1 + 4.9 * (3.0 * (t - 4.0)).tanh(),
                |t| {
                    let c = (3.0 * (t - 4.0)).cosh();
                    14.7 / (c * c)
                },
                false,
                l,
                q,
                p,
            ),
            _ => unreachable!(),
        };
        println!(
            "{name},{mode},{tau_opt:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{rhs},{iters},{en:.17e}",
            y[0], y[1], y[2], y[3]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noncommutativity_of_streaming_and_collision() {
        let op = SplitThomsonOp::new(6);
        let x: Vec<f64> = (0..12).map(|k| ((k + 1) as f64) * 0.1).collect();
        let mut cx = vec![0.0; 12];
        let mut scx = vec![0.0; 12];
        let mut sx = vec![0.0; 12];
        let mut csx = vec![0.0; 12];
        op.apply_collision(&x, &mut cx);
        op.apply_total(0.0, &cx, &mut scx);
        op.apply_total(0.0, &x, &mut sx);
        op.apply_collision(&sx, &mut csx);
        let comm_norm = scx
            .iter()
            .zip(&csx)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(comm_norm > 0.1);
    }

    #[test]
    fn constant_nu_recovers_s24_and_reversed_histories_differ() {
        let (yc, _, _, _) = solve_segmented(&[0.0, 4.0, 8.0], |_| 1.0, |_| 0.0, true, 12, 0.5, 10);
        let (ys, _, _, _) = solve_segmented(&[0.0, 8.0], |_| 1.0, |_| 0.0, true, 12, 0.5, 10);
        let split_diff = yc
            .iter()
            .zip(&ys)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(split_diff < 1e-9);
        // Smooth early vs smooth late share identical optical depth 40.8 yet differ strongly
        let (ye, _, _, _) = solve_segmented(
            &[0.0, 8.0],
            |t| 5.1 - 4.9 * (3.0 * (t - 4.0)).tanh(),
            |t| {
                let c = (3.0 * (t - 4.0)).cosh();
                -14.7 / (c * c)
            },
            false,
            10,
            0.5,
            8,
        );
        let (yl, _, _, _) = solve_segmented(
            &[0.0, 8.0],
            |t| 5.1 + 4.9 * (3.0 * (t - 4.0)).tanh(),
            |t| {
                let c = (3.0 * (t - 4.0)).cosh();
                14.7 / (c * c)
            },
            false,
            10,
            0.5,
            8,
        );
        let rev_diff = ye
            .iter()
            .zip(&yl)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(rev_diff > 0.05);
    }
}
