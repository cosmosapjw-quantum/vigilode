//! H10 separate instrumented stage-clock probe quantifying per-stage costs AND
//! explicit clock-observation overhead (`sum_stages - uninstrumented_wall`).
//!
//! Never linked into un-instrumented timing benchmarks.

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::{MassDenseLuClient, MassSafetyMode};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastInteriorControl, OdeProblem, StageLinearSystem,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

struct StageClockClient {
    inner: MassDenseLuClient,
    linearize_calls: Arc<AtomicU64>,
    linearize_ns: Arc<AtomicU64>,
    factor_calls: Arc<AtomicU64>,
    factor_ns: Arc<AtomicU64>,
    solve_calls: Arc<AtomicU64>,
    solve_ns: Arc<AtomicU64>,
    scale_calls: Arc<AtomicU64>,
    scale_ns: Arc<AtomicU64>,
    obs_rhs_calls: Arc<AtomicU64>,
    obs_rhs_ns: Arc<AtomicU64>,
}

impl StageLinearSystem for StageClockClient {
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
        let t0 = Instant::now();
        let r = self.inner.linearize(problem, t, y, counters);
        self.linearize_ns
            .fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
        self.linearize_calls.fetch_add(1, Ordering::Relaxed);
        r
    }
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        let t0 = Instant::now();
        let r = self.inner.factor(inv_h_gamma, counters);
        self.factor_ns
            .fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
        self.factor_calls.fetch_add(1, Ordering::Relaxed);
        r
    }
    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        let t0 = Instant::now();
        let r = self.inner.solve_in_place(b, counters);
        self.solve_ns
            .fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
        self.solve_calls.fetch_add(1, Ordering::Relaxed);
        r
    }
    fn stage_mass(&self) -> Option<rodas5p_integrators::stage_clients::StageMass<'_>> {
        self.inner.stage_mass()
    }
    fn configure_step_scales(&mut self, atol: f64, atol_vector: &[f64], rtol: f64, y: &[f64]) {
        let t0 = Instant::now();
        self.inner.configure_step_scales(atol, atol_vector, rtol, y);
        self.scale_ns
            .fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
        self.scale_calls.fetch_add(1, Ordering::Relaxed);
    }
    fn set_auxiliary_rhs_scale(&mut self, scale: f64) {
        self.inner.set_auxiliary_rhs_scale(scale);
    }
    fn observe_stage_rhs_assembly(&mut self, rhs_abs_bound_quarter: &[f64]) {
        let t0 = Instant::now();
        self.inner.observe_stage_rhs_assembly(rhs_abs_bound_quarter);
        self.obs_rhs_ns
            .fetch_add(t0.elapsed().as_nanos() as u64, Ordering::Relaxed);
        self.obs_rhs_calls.fetch_add(1, Ordering::Relaxed);
    }
}

fn build_c8_ode(n: usize) -> (Vec<f64>, OdeProblem, Vec<f64>) {
    let dx = 1.0 / ((n - 1) as f64);
    let diff = 0.04 / (dx * dx);
    let mut mass = vec![0.0; n * n];
    for i in 0..n - 1 {
        mass[i * n + i] = 1.0;
    }
    let mut y0 = vec![0.0; n];
    for (i, slot) in y0.iter_mut().enumerate().take(n - 1) {
        let x = (i as f64) * dx;
        *slot = 0.4 + 0.3 * (std::f64::consts::PI * x).sin() + 0.1 * x;
    }
    y0[n - 1] = 0.5 * y0[0] + 0.5 * y0[n - 2];

    let fill_rhs = move |y: &[f64], out: &mut [f64]| {
        for i in 0..n - 1 {
            let yl = if i > 0 { y[i - 1] } else { y[0] };
            let yr = if i + 1 < n - 1 { y[i + 1] } else { y[n - 1] };
            out[i] = diff * (yl - 2.0 * y[i] + yr) - 0.5 * y[i] * (1.0 + 0.2 * y[i]);
        }
        out[n - 1] = y[n - 1] - 0.5 * y[0] - 0.5 * y[n - 2];
    };
    let fill_jac = move |y: &[f64], s: &mut [f64]| {
        s.fill(0.0);
        for i in 0..n - 1 {
            let row = &mut s[i * n..(i + 1) * n];
            let reac_d = -0.5 * (1.0 + 0.4 * y[i]);
            if i == 0 {
                row[0] = -diff + reac_d;
                row[1] = diff;
            } else {
                row[i - 1] = diff;
                row[i] = -2.0 * diff + reac_d;
                row[i + 1] = diff;
            }
        }
        let last = &mut s[(n - 1) * n..n * n];
        last[0] = -0.5;
        last[n - 2] = -0.5;
        last[n - 1] = 1.0;
    };

    let ode = OdeProblem::new(
        format!("h10_clk_{n}"),
        n,
        Arc::new(move |_, y, out| {
            fill_rhs(y, out);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_, y| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(n, n);
            fill_jac(y, m.as_mut_slice());
            Ok(m)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap()
    .with_jacobian_into(Arc::new(move |_, y, out: &mut DenseMatrix| {
        fill_jac(y, out.as_mut_slice());
        Ok(())
    }));

    (mass, ode, y0)
}

fn median_f64(vals: &mut [f64]) -> f64 {
    vals.sort_by(|a, b| a.total_cmp(b));
    let m = vals.len();
    if m % 2 == 1 {
        vals[m / 2]
    } else {
        0.5 * (vals[m / 2 - 1] + vals[m / 2])
    }
}

fn main() {
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 20_000,
        ..AdaptiveStepConfig::default()
    };

    let mut dims_out = serde_json::Map::new();
    for n in [63usize, 64, 65, 66, 180] {
        let (mass, ode, y0) = build_c8_ode(n);
        let atol_vec = vec![1.0e-8; n];
        let mut modes_out = serde_json::Map::new();

        for (mname, mode) in [
            ("legacy_guard", MassSafetyMode::LegacyGuard),
            ("safe_default", MassSafetyMode::SafeDefault),
        ] {
            let mut uninst_wall = Vec::new();
            let mut inst_wall = Vec::new();
            let mut setup_ns_v = Vec::new();
            let mut lin_ns_v = Vec::new();
            let mut fac_ns_v = Vec::new();
            let mut sol_ns_v = Vec::new();
            let mut scl_ns_v = Vec::new();
            let mut obs_ns_v = Vec::new();
            let mut calls_snap: Option<Value> = None;

            for rep in 0..15 {
                // Uninstrumented reference wall in same process (strictly alternating)
                let tu0 = Instant::now();
                let cu = Box::new(MassDenseLuClient::with_safety_mode(n, &mass, mode).unwrap());
                let ru = integrate_rodas5p_fast_client_dense_observed_with_interior(
                    &ode, cu, (0.0, 0.25), &y0, &adaptive, &atol_vec,
                    FastInteriorControl::WFilteredEnforce,
                ).unwrap();
                let uw = tu0.elapsed().as_nanos() as f64;
                assert!(ru.partial.is_none());

                let lin_c = Arc::new(AtomicU64::new(0));
                let lin_n = Arc::new(AtomicU64::new(0));
                let fac_c = Arc::new(AtomicU64::new(0));
                let fac_n = Arc::new(AtomicU64::new(0));
                let sol_c = Arc::new(AtomicU64::new(0));
                let sol_n = Arc::new(AtomicU64::new(0));
                let scl_c = Arc::new(AtomicU64::new(0));
                let scl_n = Arc::new(AtomicU64::new(0));
                let obs_c = Arc::new(AtomicU64::new(0));
                let obs_n = Arc::new(AtomicU64::new(0));

                let ti0 = Instant::now();
                let ts0 = Instant::now();
                let inner = MassDenseLuClient::with_safety_mode(n, &mass, mode).unwrap();
                let setup_ns = ts0.elapsed().as_nanos() as f64;
                let wrapped = Box::new(StageClockClient {
                    inner,
                    linearize_calls: lin_c.clone(),
                    linearize_ns: lin_n.clone(),
                    factor_calls: fac_c.clone(),
                    factor_ns: fac_n.clone(),
                    solve_calls: sol_c.clone(),
                    solve_ns: sol_n.clone(),
                    scale_calls: scl_c.clone(),
                    scale_ns: scl_n.clone(),
                    obs_rhs_calls: obs_c.clone(),
                    obs_rhs_ns: obs_n.clone(),
                });
                let ri = integrate_rodas5p_fast_client_dense_observed_with_interior(
                    &ode, wrapped, (0.0, 0.25), &y0, &adaptive, &atol_vec,
                    FastInteriorControl::WFilteredEnforce,
                ).unwrap();
                let iw = ti0.elapsed().as_nanos() as f64;
                assert!(ri.partial.is_none());
                assert_eq!(ru.fast.observed.y.last(), ri.fast.observed.y.last());

                if rep >= 3 {
                    uninst_wall.push(uw);
                    inst_wall.push(iw);
                    setup_ns_v.push(setup_ns);
                    lin_ns_v.push(lin_n.load(Ordering::Relaxed) as f64);
                    fac_ns_v.push(fac_n.load(Ordering::Relaxed) as f64);
                    sol_ns_v.push(sol_n.load(Ordering::Relaxed) as f64);
                    scl_ns_v.push(scl_n.load(Ordering::Relaxed) as f64);
                    obs_ns_v.push(obs_n.load(Ordering::Relaxed) as f64);
                    calls_snap = Some(json!({
                        "linearize_calls": lin_c.load(Ordering::Relaxed),
                        "factor_calls": fac_c.load(Ordering::Relaxed),
                        "solve_calls": sol_c.load(Ordering::Relaxed),
                        "scale_calls": scl_c.load(Ordering::Relaxed),
                        "obs_rhs_calls": obs_c.load(Ordering::Relaxed),
                    }));
                }
            }

            let uw_m = median_f64(&mut uninst_wall);
            let iw_m = median_f64(&mut inst_wall);
            let setup_m = median_f64(&mut setup_ns_v);
            let lin_m = median_f64(&mut lin_ns_v);
            let fac_m = median_f64(&mut fac_ns_v);
            let sol_m = median_f64(&mut sol_ns_v);
            let scl_m = median_f64(&mut scl_ns_v);
            let obs_m = median_f64(&mut obs_ns_v);
            let sum_client_stages = setup_m + lin_m + fac_m + sol_m + scl_m + obs_m;

            modes_out.insert(
                mname.to_string(),
                json!({
                    "uninstrumented_wall_ns_median": uw_m,
                    "instrumented_wall_ns_median": iw_m,
                    "clock_observation_overhead_ns": iw_m - uw_m,
                    "calls": calls_snap.unwrap(),
                    "stages_ns_median": {
                        "setup_client": setup_m,
                        "linearize": lin_m,
                        "factor": fac_m,
                        "solve_in_place": sol_m,
                        "configure_step_scales": scl_m,
                        "observe_stage_rhs_assembly": obs_m,
                        "sum_client_stages": sum_client_stages,
                        "driver_rhs_dense_other": iw_m - sum_client_stages,
                    }
                }),
            );
        }
        dims_out.insert(n.to_string(), Value::Object(modes_out));
    }

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schema": "vigilode-h10-stage-clocks-raw-v1",
            "dimensions": dims_out,
        }))
        .unwrap()
    );
}
