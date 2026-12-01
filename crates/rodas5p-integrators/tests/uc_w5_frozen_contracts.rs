//! Contracts of the frozen-matrix W-method driver (plan VIGILODE-UC-20261201,
//! node UC-W1).
//!
//! - the block form of the table is the recorded D6 table, bit for bit;
//! - the order is 5 with the exact Jacobian, with the zero matrix and with a
//!   random matrix;
//! - a step on a factor of another step is the step of the W-method with the
//!   scaled matrix, and the stated embedded difference decides acceptance;
//! - a last sweep that explodes rejects the attempt although the table's own
//!   difference does not see it;
//! - exactly 16 solves per attempt, and the matrix and the factor are renewed
//!   for the documented reasons only;
//! - a dense and a sparse factor give the same run up to rounding;
//! - the step-ratio monitor stops on stiff kinetics, does not stop on the
//!   Brusselator, never enters the solution and can be switched off;
//! - refusals precede every callback and stops keep the accepted prefix.

mod b1_problems;
mod uc_grid_problems;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use b1_problems::{brusselator_problem, hires_problem};
use rodas5p_core::{CoreError, CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::assembly::SparsityPattern;
use rodas5p_integrators::stage_clients::dense_lu::{DenseLuMode, DenseLuStageClient};
use rodas5p_integrators::stage_clients::{SparseLuPath, SparseLuStageClient};
use rodas5p_integrators::{
    AcceptControl, AdaptiveStepConfig, OdeProblem, OutputSchedule, StageLinearSystem, W5_D6_GAMMA,
    W5_D6_STAGES, W5_FROZEN_MAX_AGE, W5_MONITOR_RATIO, W5_MONITOR_WINDOW, W5FrozenControl,
    W5FrozenResult, W5FrozenStop, W5StepMonitor, integrate_rodas5p_fast_client_observed_with_atol,
    integrate_rodas5p_fast_client_observed_with_atol_and_control, integrate_w5_frozen_observed,
    robertson_problem, w5_d6_table,
};
use uc_grid_problems::{GridOperator, ode_problem};

const S: usize = W5_D6_STAGES;

fn recorded() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/vigilode_vr3d_static_common_w_20261129/D6_TABLE.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("the recorded table"))
        .expect("a JSON table")
}

fn vector(value: &serde_json::Value) -> Vec<f64> {
    let entries = value.as_array().expect("an array").iter();
    entries.map(|x| x.as_f64().expect("a number")).collect()
}

fn matrix(value: &serde_json::Value) -> Vec<Vec<f64>> {
    let rows = value.as_array().expect("an array").iter();
    rows.map(vector).collect()
}

#[test]
fn the_block_form_is_the_recorded_table_bit_for_bit() {
    let (table, json) = (w5_d6_table(), recorded());
    let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(
        table.gamma.to_bits(),
        json["gamma"].as_f64().unwrap().to_bits()
    );
    let (a, c) = (matrix(&json["raw_A"]), matrix(&json["Cscaled"]));
    for i in 0..S {
        assert_eq!(bits(&table.a[i]), bits(&a[i]), "A row {i}");
        assert_eq!(bits(&table.c_scaled[i]), bits(&c[i]), "C row {i}");
    }
    assert_eq!(bits(&table.b), bits(&vector(&json["raw_b"])));
    assert_eq!(bits(&table.e), bits(&vector(&json["raw_e"])));
}

/// Gaussian elimination with partial pivoting (test oracle).
fn gauss(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for k in 0..n {
        let p = (k..n)
            .max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))
            .unwrap();
        a.swap(k, p);
        b.swap(k, p);
        for i in k + 1..n {
            let l = a[i][k] / a[k][k];
            let (upper, lower) = a.split_at_mut(i);
            for (x, v) in lower[0][k..].iter_mut().zip(&upper[k][k..]) {
                *x -= l * v;
            }
            b[i] -= l * b[k];
        }
    }
    for k in (0..n).rev() {
        for j in k + 1..n {
            b[k] -= a[k][j] * b[j];
        }
        b[k] /= a[k][k];
    }
    b
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Call {
    Linearize,
    Factor(f64),
    Solve,
}

/// A client with a given matrix, or the problem's own Jacobian; logs calls.
struct Given {
    n: usize,
    matrix: Option<Vec<Vec<f64>>>,
    current: Vec<Vec<f64>>,
    shifted: Vec<Vec<f64>>,
    log: Arc<Mutex<Vec<Call>>>,
}

impl Given {
    fn new(n: usize, matrix: Option<Vec<Vec<f64>>>) -> (Box<Self>, Arc<Mutex<Vec<Call>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let client = Self {
            n,
            matrix,
            current: Vec::new(),
            shifted: Vec::new(),
            log: Arc::clone(&log),
        };
        (Box::new(client), log)
    }
}

impl StageLinearSystem for Given {
    fn dimension(&self) -> usize {
        self.n
    }
    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.log.lock().unwrap().push(Call::Linearize);
        self.current = match &self.matrix {
            Some(m) => m.clone(),
            None => {
                let mut j = DenseMatrix::zeros(self.n, self.n);
                problem.dense_jacobian_into(t, y, &mut j, counters)?;
                (0..self.n)
                    .map(|r| (0..self.n).map(|c| j[(r, c)]).collect())
                    .collect()
            }
        };
        Ok(())
    }
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        self.log.lock().unwrap().push(Call::Factor(inv_h_gamma));
        counters.direct_factorizations += 1;
        self.shifted = self.current.clone();
        for (r, row) in self.shifted.iter_mut().enumerate() {
            for v in row.iter_mut() {
                *v = -*v;
            }
            row[r] += inv_h_gamma;
        }
        Ok(())
    }
    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        self.log.lock().unwrap().push(Call::Solve);
        counters.direct_solve_calls += 1;
        b.copy_from_slice(&gauss(self.shifted.clone(), b.to_vec()));
        Ok(())
    }
}

/// A smooth nonlinear problem of order 3 with a dense Jacobian.
fn smooth() -> OdeProblem {
    let rhs = Arc::new(|_t: f64, y: &[f64], out: &mut [f64]| {
        out[0] = -y[0] + 2.0 * y[1] * y[2];
        out[1] = -2.0 * y[0] * y[2] + 0.5 * y[1];
        out[2] = 0.3 * y[0] * y[1] - y[2] + (0.5 * y[0]).sin();
        Ok(())
    });
    let jacobian = Arc::new(|_t: f64, y: &[f64]| {
        let mut j = DenseMatrix::zeros(3, 3);
        let rows = [
            [-1.0, 2.0 * y[2], 2.0 * y[1]],
            [-2.0 * y[2], 0.5, -2.0 * y[0]],
            [0.3 * y[1] + 0.5 * (0.5 * y[0]).cos(), 0.3 * y[0], -1.0],
        ];
        for (r, row) in rows.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                j[(r, c)] = *v;
            }
        }
        Ok(j)
    });
    OdeProblem::new(
        "smooth",
        3,
        rhs,
        None,
        Some(jacobian),
        None,
        None,
        true,
        None,
        None,
    )
    .expect("a problem")
}

const START: [f64; 3] = [1.0, 0.7, -0.4];

fn smooth_rhs(y: &[f64]) -> Vec<f64> {
    vec![
        -y[0] + 2.0 * y[1] * y[2],
        -2.0 * y[0] * y[2] + 0.5 * y[1],
        0.3 * y[0] * y[1] - y[2] + (0.5 * y[0]).sin(),
    ]
}

fn reference(tf: f64) -> Vec<f64> {
    let steps = 20_000;
    let h = tf / steps as f64;
    let mut y = START.to_vec();
    let axpy = |y: &[f64], a: f64, k: &[f64]| -> Vec<f64> {
        y.iter().zip(k).map(|(x, v)| x + a * v).collect()
    };
    for _ in 0..steps {
        let k1 = smooth_rhs(&y);
        let k2 = smooth_rhs(&axpy(&y, h / 2.0, &k1));
        let k3 = smooth_rhs(&axpy(&y, h / 2.0, &k2));
        let k4 = smooth_rhs(&axpy(&y, h, &k3));
        for i in 0..3 {
            y[i] += h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
    }
    y
}

/// A configuration that accepts every step of size `h`.
fn fixed(h: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol: 1.0,
        atol: 1.0e3,
        initial_step: h,
        max_step: h,
        ..AdaptiveStepConfig::default()
    }
}

fn run(
    problem: &OdeProblem,
    client: Box<dyn StageLinearSystem>,
    span: (f64, f64),
    y0: &[f64],
    config: &AdaptiveStepConfig,
    monitor: W5StepMonitor,
) -> W5FrozenResult {
    integrate_w5_frozen_observed(
        problem,
        client,
        span,
        y0,
        W5FrozenControl {
            adaptive: config,
            atol: &vec![config.atol; y0.len()],
            monitor,
        },
        &OutputSchedule::new(vec![span.0, span.1]).expect("a schedule"),
    )
    .expect("a run")
    .0
}

fn max_difference(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .fold(0.0_f64, |m, (x, y)| m.max((x - y).abs()))
}

#[test]
fn the_order_is_five_for_the_exact_the_zero_and_a_random_matrix() {
    let problem = smooth();
    let exact_end = reference(1.0);
    let random = vec![
        vec![-0.8, 0.5, 1.1],
        vec![0.9, -1.3, 0.2],
        vec![-0.4, 0.7, -0.6],
    ];
    for (label, given) in [
        ("exact", None),
        ("zero", Some(vec![vec![0.0; 3]; 3])),
        ("random", Some(random)),
    ] {
        let mut errors = Vec::new();
        for steps in [8, 16, 32] {
            // in the exact arm the matrix is 50 steps old at most: younger than
            // the run, so this is the frozen matrix of the start state
            let (client, log) = Given::new(3, given.clone());
            let config = fixed(1.0 / steps as f64);
            let out = run(
                &problem,
                client,
                (0.0, 1.0),
                &START,
                &config,
                W5StepMonitor::Off,
            );
            assert!(out.observed.success, "{label}");
            assert_eq!(
                (out.accepted_steps, out.rejected_steps),
                (steps, 0),
                "{label}"
            );
            let linearizations = log
                .lock()
                .unwrap()
                .iter()
                .filter(|c| **c == Call::Linearize)
                .count();
            assert_eq!(linearizations, 1, "{label}");
            errors.push(max_difference(&out.y, &exact_end));
        }
        for pair in errors.windows(2) {
            let order = (pair[0] / pair[1]).log2();
            assert!(order >= 4.6, "{label}: order {order}, {errors:?}");
        }
    }
}

/// One step of the W-method in the k form with the matrix `t`: the state and
/// the embedded difference `y_new - y_hat`.
fn k_form_step(y: &[f64], h: f64, t: &[Vec<f64>]) -> (Vec<f64>, Vec<f64>) {
    let json = recorded();
    let (alpha, gamma) = (matrix(&json["alpha"]), matrix(&json["Gamma"]));
    let (b, bhat) = (vector(&json["b"]), vector(&json["bhat"]));
    let n = y.len();
    let mut w = vec![vec![0.0; n]; n];
    for r in 0..n {
        for c in 0..n {
            w[r][c] = f64::from(u8::from(r == c)) - h * W5_D6_GAMMA * t[r][c];
        }
    }
    let mut k: Vec<Vec<f64>> = Vec::new();
    for i in 0..S {
        let (mut argument, mut coupled) = (y.to_vec(), vec![0.0; n]);
        for (j, kj) in k.iter().enumerate() {
            for r in 0..n {
                argument[r] += alpha[i][j] * kj[r];
                coupled[r] += gamma[i][j] * kj[r];
            }
        }
        let f = smooth_rhs(&argument);
        let rhs = (0..n)
            .map(|r| h * f[r] + h * (0..n).map(|c| t[r][c] * coupled[c]).sum::<f64>())
            .collect();
        k.push(gauss(w.clone(), rhs));
    }
    let combine = |weights: &dyn Fn(usize) -> f64, r: usize| -> f64 {
        (0..S).map(|j| weights(j) * k[j][r]).sum()
    };
    let new = (0..n).map(|r| y[r] + combine(&|j| b[j], r)).collect();
    let difference = (0..n).map(|r| combine(&|j| b[j] - bhat[j], r)).collect();
    (new, difference)
}

#[test]
fn a_step_on_a_stored_factor_is_the_w_method_with_the_scaled_matrix() {
    let problem = smooth();
    let t = vec![
        vec![-3.0, 0.5, 1.1],
        vec![0.9, -40.0, 0.2],
        vec![-0.4, 0.7, -0.6],
    ];
    // the second step is shorter because the span ends (kappa below 0.5), in
    // the second case so short that the factor is renewed
    for (first, second, renewed) in [(0.1, 0.06, false), (0.1, 0.03, true)] {
        let (client, log) = Given::new(3, Some(t.clone()));
        let out = run(
            &problem,
            client,
            (0.0, first + second),
            &START,
            &fixed(first),
            W5StepMonitor::Off,
        );
        assert_eq!(out.accepted_steps, 2);
        let factors: Vec<f64> = log
            .lock()
            .unwrap()
            .iter()
            .filter_map(|c| match c {
                Call::Factor(z) => Some(*z),
                _ => None,
            })
            .collect();
        assert_eq!(factors.len(), if renewed { 2 } else { 1 });
        assert_eq!(factors[0], 1.0 / (first * W5_D6_GAMMA));
        assert_eq!(out.work.step_factorizations, u64::from(renewed));
        assert_eq!(out.work.refresh_factorizations, 1);
        assert_eq!(out.work.scaled_attempts, u64::from(!renewed));
        let (y1, _) = k_form_step(&START, first, &t);
        let h2 = (first + second) - first;
        let c = if renewed { 1.0 } else { first / h2 };
        let scaled: Vec<Vec<f64>> = t
            .iter()
            .map(|row| row.iter().map(|v| c * v).collect())
            .collect();
        let (y2, _) = k_form_step(&y1, h2, &scaled);
        assert!(max_difference(&out.y, &y2) <= 1.0e-13, "{:?} {y2:?}", out.y);
        if !renewed {
            // the matrix does enter: the unscaled one is another step
            let (other, _) = k_form_step(&y1, h2, &t);
            assert!(max_difference(&out.y, &other) > 1.0e-9);
        }
    }
}

#[test]
fn the_embedded_difference_decides_acceptance_and_the_next_step() {
    let problem = smooth();
    let t = vec![vec![0.0; 3]; 3];
    let h = 0.2;
    let (y1, difference) = k_form_step(&START, h, &t);
    let tolerance = 1.0e-5;
    let sum: f64 = (0..3)
        .map(|r| {
            let scale = tolerance + tolerance * START[r].abs().max(y1[r].abs());
            (difference[r] / scale).powi(2)
        })
        .sum();
    let error = (sum / 3.0).sqrt();
    for (atol_scale, accepted) in [(error * 1.01, 1), (error * 0.99, 0)] {
        let config = AdaptiveStepConfig {
            rtol: tolerance * atol_scale,
            atol: tolerance * atol_scale,
            initial_step: h,
            max_attempts: 1,
            ..AdaptiveStepConfig::default()
        };
        let (client, _) = Given::new(3, Some(t.clone()));
        let out = run(
            &problem,
            client,
            (0.0, 1.0),
            &START,
            &config,
            W5StepMonitor::Off,
        );
        assert_eq!(out.accepted_steps, accepted, "{error}");
        assert_eq!(out.rejected_steps, 1 - accepted);
        assert_eq!(out.stop, Some(W5FrozenStop::AttemptBudget));
        let factor = 0.9 * (1.0_f64 / atol_scale * error).powf(-0.2);
        let expected = if accepted == 1 {
            factor
        } else {
            factor.min(0.9)
        };
        assert!(
            (out.h_next / h - expected).abs() <= 1.0e-9,
            "{}",
            out.h_next
        );
    }
}

fn brusselator(rtol: f64, monitor: W5StepMonitor) -> (W5FrozenResult, AdaptiveStepConfig) {
    let (problem, y0) = brusselator_problem(50).expect("a problem");
    let config = AdaptiveStepConfig {
        rtol,
        atol: rtol,
        initial_step: 1.0e-4,
        ..AdaptiveStepConfig::default()
    };
    let client = DenseLuStageClient::new(y0.len(), DenseLuMode::InPlace).expect("a client");
    let out = run(
        &problem,
        Box::new(client),
        (0.0, 10.0),
        &y0,
        &config,
        monitor,
    );
    (out, config)
}

#[test]
fn work_identities_and_renewal_reasons() {
    for rtol in [1.0e-4, 1.0e-6, 1.0e-8] {
        for monitor in [W5StepMonitor::Off, W5StepMonitor::Rodas5pProbe] {
            let (out, _) = brusselator(rtol, monitor);
            let (c, w) = (&out.observed.counters, &out.work);
            let label = format!("{rtol:e} {monitor:?} {w:?}");
            assert!(out.observed.success && out.stop.is_none(), "{label}");
            assert_eq!(
                out.attempts,
                out.accepted_steps + out.rejected_steps,
                "{label}"
            );
            let (attempts, probes) = (out.attempts as u64, w.monitor_probes);
            assert_eq!(c.linear_solves, 16 * attempts + 8 * probes, "{label}");
            assert_eq!(c.direct_solve_calls, c.linear_solves, "{label}");
            // f at every state with an attempt once, and 15 (7) more per attempt (probe)
            assert_eq!(
                c.rhs_calls,
                out.accepted_steps as u64 + 15 * attempts + 7 * probes,
                "{label}"
            );
            assert_eq!(c.jacobian_builds, w.matrix_refreshes + probes, "{label}");
            assert_eq!(
                c.direct_factorizations,
                w.refresh_factorizations + w.step_factorizations + probes,
                "{label}"
            );
            assert_eq!(
                w.matrix_refreshes,
                w.initial_refreshes + w.age_refreshes + w.rejection_refreshes,
                "{label}"
            );
            assert_eq!(w.initial_refreshes, 1, "{label}");
            assert_eq!(
                w.refresh_factorizations,
                w.matrix_refreshes + probes,
                "{label}"
            );
            assert_eq!(
                w.exact_step_attempts + w.scaled_attempts,
                attempts,
                "{label}"
            );
            assert!(
                w.rejection_refreshes <= out.rejected_steps as u64,
                "{label}"
            );
            assert!(w.scaled_attempts > attempts / 2, "{label}");
            if monitor == W5StepMonitor::Off {
                assert_eq!((probes, w.monitor_windows), (0, 0), "{label}");
                assert!(
                    w.age_refreshes <= (out.accepted_steps / W5_FROZEN_MAX_AGE) as u64,
                    "{label}"
                );
                assert!(c.direct_factorizations < attempts / 2, "{label}");
            }
        }
    }
}

#[test]
fn the_matrix_is_renewed_at_its_age_and_after_a_rejection_from_an_older_state() {
    // age: 120 equal steps without a rejection
    let (client, log) = Given::new(3, Some(vec![vec![0.0; 3]; 3]));
    let out = run(
        &smooth(),
        client,
        (0.0, 120.0 * 0.0078125),
        &START,
        &fixed(0.0078125),
        W5StepMonitor::Off,
    );
    assert_eq!((out.accepted_steps, out.rejected_steps), (120, 0));
    let mut solves = 0;
    let mut at = Vec::new();
    for call in log.lock().unwrap().iter() {
        match call {
            Call::Solve => solves += 1,
            Call::Linearize => at.push(solves / 16),
            Call::Factor(_) => {}
        }
    }
    assert_eq!(at, [0, 50, 100]);
    assert_eq!(out.work.age_refreshes, 2);
    assert_eq!(out.work.step_factorizations, 0);
    assert_eq!(out.work.exact_step_attempts, 120);

    // rejection: first attempts that are too long keep the matrix (it belongs
    // to the state) until one is accepted
    let config = AdaptiveStepConfig {
        rtol: 1.0e-8,
        atol: 1.0e-8,
        initial_step: 2.0,
        max_factor: 100.0,
        ..AdaptiveStepConfig::default()
    };
    let (client, log) = Given::new(3, None);
    let out = run(
        &smooth(),
        client,
        (0.0, 20.0),
        &START,
        &config,
        W5StepMonitor::Off,
    );
    assert!(out.observed.success);
    assert_eq!(
        out.observed.counters.local_error_failures,
        out.rejected_steps as u64
    );
    assert_eq!(out.work.initial_refreshes, 1);
    assert!(out.work.rejection_refreshes > 0, "{:?}", out.work);
    assert!(out.rejected_steps as u64 > out.work.rejection_refreshes);
    let (mut solves, mut second) = (0, None);
    for call in log.lock().unwrap().iter() {
        match call {
            Call::Linearize if solves > 0 && second.is_none() => second = Some(solves / 16),
            Call::Solve => solves += 1,
            _ => {}
        }
    }
    // at least one attempt was rejected before the first acceptance, and the
    // matrix outlived it
    assert!(second.expect("a renewal") >= 3, "{second:?}");
}

#[test]
fn a_last_sweep_that_explodes_rejects_the_attempt() {
    // y' = 0 while the last sweep's stages are evaluated with a huge value:
    // calls 13, 14, 15 of an attempt (call 0 is f(y))
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&calls);
    let rhs = Arc::new(move |_t: f64, _y: &[f64], out: &mut [f64]| {
        let call = seen.fetch_add(1, Ordering::Relaxed);
        out[0] = if (13..16).contains(&call) {
            1.0e40
        } else {
            0.0
        };
        Ok(())
    });
    let problem = OdeProblem::new(
        "explode",
        1,
        rhs,
        None,
        None,
        Some(no_jvp()),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let (client, _) = Given::new(1, Some(vec![vec![0.0]]));
    let config = AdaptiveStepConfig {
        initial_step: 0.1,
        ..AdaptiveStepConfig::default()
    };
    let out = run(
        &problem,
        client,
        (0.0, 1.0),
        &[1.0],
        &config,
        W5StepMonitor::Off,
    );
    assert!(out.observed.success);
    assert_eq!(out.rejected_steps, 1);
    assert_eq!(out.work.last_sweep_rejections, 1);
    assert_eq!(out.y, vec![1.0]);
}

#[test]
fn dense_and_sparse_factors_give_the_same_run_up_to_rounding() {
    for (dim, points) in [(2, 8), (3, 5)] {
        let grid = GridOperator::new(dim, points, 0.3, 4.0);
        let problem = ode_problem(&grid).expect("a problem");
        let y0 = grid.initial_state();
        let pattern = SparsityPattern::from_rows(grid.n, &grid.pattern_rows()).expect("a pattern");
        let config = AdaptiveStepConfig {
            rtol: 1.0e-6,
            atol: 1.0e-9,
            initial_step: 1.0e-6,
            ..AdaptiveStepConfig::default()
        };
        let dense = DenseLuStageClient::new(grid.n, DenseLuMode::Faer).expect("a client");
        let reference = run(
            &problem,
            Box::new(dense),
            (0.0, 0.5),
            &y0,
            &config,
            W5StepMonitor::default(),
        );
        assert!(reference.observed.success);
        for path in [SparseLuPath::Simplicial, SparseLuPath::Supernodal] {
            let sparse = SparseLuStageClient::with_path(&pattern, path).expect("a client");
            let out = run(
                &problem,
                Box::new(sparse),
                (0.0, 0.5),
                &y0,
                &config,
                W5StepMonitor::default(),
            );
            assert_eq!(out.accepted_steps, reference.accepted_steps);
            assert_eq!(out.rejected_steps, reference.rejected_steps);
            assert_eq!(out.work.matrix_refreshes, reference.work.matrix_refreshes);
            assert_eq!(
                out.work.step_factorizations,
                reference.work.step_factorizations
            );
            assert_eq!(out.work.scaled_attempts, reference.work.scaled_attempts);
            let worst = max_difference(&out.y, &reference.y);
            assert!(worst <= 1.0e-12, "{dim}D {path:?}: {worst}");
        }
    }
}

#[test]
fn the_end_point_error_follows_the_tolerance() {
    let (fine, _) = brusselator(1.0e-11, W5StepMonitor::Off);
    let mut errors = Vec::new();
    for rtol in [1.0e-4, 1.0e-6, 1.0e-8] {
        let (out, _) = brusselator(rtol, W5StepMonitor::Off);
        errors.push(max_difference(&out.y, &fine.y) / rtol);
    }
    assert!(
        errors.iter().all(|e| *e <= 50.0),
        "{errors:?} tolerance units"
    );
}

#[test]
fn the_monitor_stops_on_stiff_kinetics_and_not_on_the_brusselator() {
    for rtol in [1.0e-4, 1.0e-6] {
        let (out, _) = brusselator(rtol, W5StepMonitor::Rodas5pProbe);
        assert!(out.observed.success, "{:?}", out.stop);
        assert!(out.work.monitor_windows > 0);
        assert!(
            out.work.monitor_max_ratio <= W5_MONITOR_RATIO,
            "{:?}",
            out.work
        );
    }
    let cases = [
        ("robertson", robertson_problem().unwrap(), 1.0e5, 1.0e-10),
        ("hires", hires_problem().unwrap(), 321.8122, 1.0e-10),
    ];
    for (label, (problem, y0), tf, atol) in cases {
        let config = AdaptiveStepConfig {
            rtol: 1.0e-6,
            atol,
            initial_step: 1.0e-5,
            ..AdaptiveStepConfig::default()
        };
        let client = || Box::new(DenseLuStageClient::new(y0.len(), DenseLuMode::InPlace).unwrap());
        let out = run(
            &problem,
            client(),
            (0.0, tf),
            &y0,
            &config,
            W5StepMonitor::Rodas5pProbe,
        );
        let Some(W5FrozenStop::StepRatio {
            ratio,
            rodas5p_step,
        }) = out.stop
        else {
            panic!("{label}: {:?} after {} steps", out.stop, out.accepted_steps);
        };
        assert!(ratio > W5_MONITOR_RATIO && rodas5p_step > 0.0, "{label}");
        assert_eq!(ratio, out.work.monitor_max_ratio, "{label}");
        assert!(
            !out.observed.success && out.t < tf && out.t > 0.0,
            "{label}"
        );
        assert!(
            out.accepted_steps.is_multiple_of(W5_MONITOR_WINDOW),
            "{label}"
        );
        // the accepted prefix is usable: RODAS5P continues from it
        let schedule = OutputSchedule::new(vec![out.t, tf]).unwrap();
        let resume = AdaptiveStepConfig {
            initial_step: out.h_next,
            ..config
        };
        let (rest, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
            &problem,
            client(),
            (out.t, tf),
            &out.y,
            &resume,
            &schedule,
            &vec![atol; y0.len()],
        )
        .expect("a run");
        assert!(rest.observed.success, "{label}");
        // and off never stops
        let budget = AdaptiveStepConfig {
            max_attempts: 4 * out.attempts,
            ..config
        };
        let free = run(
            &problem,
            client(),
            (0.0, tf),
            &y0,
            &budget,
            W5StepMonitor::Off,
        );
        assert!(
            free.stop.is_none() || free.stop == Some(W5FrozenStop::AttemptBudget),
            "{label}: {:?}",
            free.stop
        );
        assert!(free.accepted_steps > out.accepted_steps, "{label}");
    }
}

#[test]
fn a_probe_is_the_protected_trial_step_and_does_not_enter_the_solution() {
    // Fixed steps with a matrix that does not depend on the state: a probe
    // renews the same matrix and the same factor, so the run is unchanged.
    let problem = smooth();
    let t = vec![
        vec![-3.0, 0.5, 1.1],
        vec![0.9, -4.0, 0.2],
        vec![-0.4, 0.7, -0.6],
    ];
    let config = fixed(0.015625);
    let mut ends = Vec::new();
    for monitor in [W5StepMonitor::Off, W5StepMonitor::Rodas5pProbe] {
        let (client, _) = Given::new(3, Some(t.clone()));
        let out = run(&problem, client, (0.0, 0.5), &START, &config, monitor);
        assert!(out.observed.success);
        ends.push(out);
    }
    assert_eq!(ends[0].y, ends[1].y);
    assert_eq!(ends[1].work.monitor_probes, 1);
    // the estimate of RODAS5P's step is the protected driver's next step
    let config = AdaptiveStepConfig {
        rtol: 1.0e-7,
        atol: 1.0e-7,
        initial_step: 1.0e-3,
        ..AdaptiveStepConfig::default()
    };
    let span = (0.0, 4.0);
    let limited = |max_attempts, monitor| {
        let limit = AdaptiveStepConfig {
            max_attempts,
            ..config.clone()
        };
        let (client, _) = Given::new(3, None);
        run(&problem, client, span, &START, &limit, monitor)
    };
    let attempts = (W5_MONITOR_WINDOW..40)
        .find(|&m| limited(m, W5StepMonitor::Off).accepted_steps == W5_MONITOR_WINDOW)
        .expect("a prefix of one window");
    let prefix = limited(attempts, W5StepMonitor::Off);
    let trial = AdaptiveStepConfig {
        initial_step: prefix.h_next,
        max_step: f64::MAX,
        ..config.clone()
    };
    let (client, _) = Given::new(3, None);
    let mut protected = None;
    let (one, _, _) = integrate_rodas5p_fast_client_observed_with_atol_and_control(
        &problem,
        client,
        (prefix.t, span.1),
        &prefix.y,
        &trial,
        &OutputSchedule::new(vec![prefix.t, span.1]).unwrap(),
        &[config.atol; 3],
        &mut |view| {
            protected = Some((view.attempts, view.h_next));
            AcceptControl::Stop
        },
    )
    .expect("a run");
    let (tries, protected) = protected.expect("an accepted step");
    assert_eq!((one.accepted_steps, tries), (1, 1));
    let probed = limited(attempts + 1, W5StepMonitor::Rodas5pProbe);
    assert_eq!(probed.work.monitor_probes, 1);
    let estimate = probed.work.monitor_last_step;
    let factor = protected / prefix.h_next;
    assert!(
        (0.21..4.9).contains(&factor),
        "the controller's limits are not active: {factor}"
    );
    assert!(
        (estimate / (factor * prefix.h_next) - 1.0).abs() <= 1.0e-12,
        "{estimate}"
    );
}

type Jvp = Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;

/// A JVP that no test may reach (a problem must declare a derivative).
fn no_jvp() -> Jvp {
    Arc::new(|_t: f64, _y: &[f64], _v: &[f64], _out: &mut [f64]| {
        panic!("the clients of these tests do not read the problem's JVP")
    })
}

#[test]
fn refusals_precede_every_callback() {
    let calls = Arc::new(AtomicUsize::new(0));
    let make = |autonomous: bool, mass: Option<DenseMatrix>| {
        let count = Arc::clone(&calls);
        let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            count.fetch_add(1, Ordering::Relaxed);
            out.copy_from_slice(y);
            Ok(())
        });
        OdeProblem::new(
            "refusal",
            2,
            rhs,
            None,
            None,
            Some(no_jvp()),
            None,
            autonomous,
            mass,
            None,
        )
        .unwrap()
    };
    let mut identity = DenseMatrix::zeros(2, 2);
    identity[(0, 0)] = 1.0;
    identity[(1, 1)] = 1.0;
    let good = AdaptiveStepConfig::default();
    let bad = AdaptiveStepConfig {
        rtol: -1.0,
        ..AdaptiveStepConfig::default()
    };
    type Case<'a> = (
        OdeProblem,
        usize,
        usize,
        usize,
        (f64, f64),
        &'a AdaptiveStepConfig,
    );
    let cases: [Case<'_>; 7] = [
        (make(false, None), 2, 2, 2, (0.0, 1.0), &good),
        (make(true, Some(identity)), 2, 2, 2, (0.0, 1.0), &good),
        (make(true, None), 3, 2, 2, (0.0, 1.0), &good),
        (make(true, None), 2, 3, 2, (0.0, 1.0), &good),
        (make(true, None), 2, 2, 1, (0.0, 1.0), &good),
        (make(true, None), 2, 2, 2, (1.0, 0.0), &good),
        (make(true, None), 2, 2, 2, (0.0, 1.0), &bad),
    ];
    for (i, (problem, client_n, y_n, atol_n, span, config)) in cases.into_iter().enumerate() {
        let (client, log) = Given::new(client_n, Some(vec![vec![0.0; client_n]; client_n]));
        let outcome = integrate_w5_frozen_observed(
            &problem,
            client,
            span,
            &vec![1.0; y_n],
            W5FrozenControl {
                adaptive: config,
                atol: &vec![1.0e-6; atol_n],
                monitor: W5StepMonitor::default(),
            },
            &OutputSchedule::new(vec![0.0, 1.0]).unwrap(),
        );
        assert!(
            matches!(
                outcome,
                Err(CoreError::InvalidInput(_) | CoreError::Dimension(_))
            ),
            "case {i}"
        );
        assert!(log.lock().unwrap().is_empty(), "case {i}");
    }
    assert_eq!(calls.load(Ordering::Relaxed), 0);
}

#[test]
fn stops_and_failures_keep_the_accepted_prefix() {
    // attempt budget
    let (client, _) = Given::new(3, None);
    let config = AdaptiveStepConfig {
        max_attempts: 5,
        initial_step: 1.0e-3,
        ..AdaptiveStepConfig::default()
    };
    let problem = smooth();
    let out = run(
        &problem,
        client,
        (0.0, 10.0),
        &START,
        &config,
        W5StepMonitor::Off,
    );
    assert_eq!(out.stop, Some(W5FrozenStop::AttemptBudget));
    assert_eq!(out.attempts, 5);
    assert!(!out.observed.success && out.t > 0.0);

    // a fatal callback and a non-finite right-hand side after some states
    for fatal in [true, false] {
        let count = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&count);
        let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
            let call = seen.fetch_add(1, Ordering::Relaxed);
            if fatal && call == 40 {
                return Err(CoreError::FatalCallback("stop".into()));
            }
            out[0] = if !fatal && call == 40 {
                f64::NAN
            } else {
                -y[0]
            };
            Ok(())
        });
        let problem = OdeProblem::new(
            "late",
            1,
            rhs,
            None,
            None,
            Some(no_jvp()),
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let (client, log) = Given::new(1, Some(vec![vec![-1.0]]));
        let config = AdaptiveStepConfig {
            initial_step: 1.0e-3,
            ..AdaptiveStepConfig::default()
        };
        let out = run(
            &problem,
            client,
            (0.0, 1.0),
            &[1.0],
            &config,
            W5StepMonitor::Off,
        );
        // calls 0..=15 are the first attempt, 16..=31 the second
        if fatal {
            assert_eq!(out.stop, Some(W5FrozenStop::FatalCallback));
            assert_eq!((out.accepted_steps, out.rejected_steps), (2, 1));
            assert!((out.y[0] - (-out.t).exp()).abs() <= 1.0e-9);
        } else {
            assert!(out.observed.success);
            assert_eq!(out.observed.counters.nonfinite_step_failures, 1);
            // the failed attempt left nothing to reuse
            assert_eq!(out.work.initial_refreshes, 2);
            assert_eq!(
                log.lock()
                    .unwrap()
                    .iter()
                    .filter(|c| **c == Call::Linearize)
                    .count() as u64,
                out.work.matrix_refreshes
            );
            assert!((out.y[0] - (-1.0_f64).exp()).abs() <= 1.0e-5);
        }
    }
}

/// A client whose fifth solve returns an infinite entry once.
struct Poisoned {
    inner: Box<Given>,
    solves: usize,
}

impl StageLinearSystem for Poisoned {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }
    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.inner.linearize(problem, t, y, counters)
    }
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        self.inner.factor(inv_h_gamma, counters)
    }
    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        self.inner.solve_in_place(b, counters)?;
        self.solves += 1;
        if self.solves == 5 {
            b[0] = f64::INFINITY;
        }
        Ok(())
    }
}

#[test]
fn a_solution_that_is_not_finite_is_a_linear_solve_failure() {
    let (inner, _) = Given::new(3, None);
    let client = Box::new(Poisoned { inner, solves: 0 });
    let config = AdaptiveStepConfig {
        initial_step: 1.0e-3,
        ..AdaptiveStepConfig::default()
    };
    let out = run(
        &smooth(),
        client,
        (0.0, 1.0),
        &START,
        &config,
        W5StepMonitor::Off,
    );
    assert!(out.observed.success);
    assert_eq!(out.observed.counters.linear_solve_failures, 1);
    assert_eq!(out.observed.counters.nonfinite_step_failures, 0);
    assert_eq!(out.work.initial_refreshes, 2);
}
