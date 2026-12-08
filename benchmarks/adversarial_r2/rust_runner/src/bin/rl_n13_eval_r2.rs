//! AF-3 single-arm measurement runner for RL-N13 (VIGILODE-REFEREE-EXEC-FIX-20261208).
//!
//! Leaves committed `rl_n13_eval.rs` untouched. Supports running a single case
//! (`d1` or `d7`) and single arm (`strict_1t`, `fast_1t`, or `parallel_6t`) with
//! `--warmups W --repeats R [--emit-state]` so the AF-3 quiet-host orchestrator
//! can pin 1T (`taskset -c 2`) and 6T (`taskset -c 0-5`) separately with cyclic
//! arm rotation across 2 passes, verify `rel_l2(y_fast_1t, y_parallel_6t) <= 1e-11`,
//! and evaluate the L-0331 `>= 1.5x` speed-up criterion cleanly.

use std::f64::consts::PI;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use adv_r2_runner::models::{FixtureFile, PhysModel};
use rodas5p_integrators::mol::v2_r2::CartesianLaplacian4Sbp;
use rodas5p_integrators::mol::{Boundary, CartesianGrid, MolOperator};
use rodas5p_integrators::{
    AdaptiveStepConfig, OdeProblem, OutputSchedule, integrate_rodas5p_routed_observed,
};
use rodas5p_krylov::{FastKernelScope, ParallelKernelScope};
use serde_json::{Value, json};

fn run_ref_rec(
    slice: &[f64],
    offset: usize,
    lo: usize,
    hi: usize,
    body: &(dyn Fn(usize, usize, &[f64]) + Sync),
) {
    let count = hi - lo;
    if count <= 1 {
        if count == 1 {
            body(lo, offset, slice);
        }
        return;
    }
    let mid_c = count / 2;
    let split_at = (slice.len() * mid_c) / count;
    let (left, right) = slice.split_at(split_at);
    rayon::join(
        || run_ref_rec(left, offset, lo, lo + mid_c, body),
        || run_ref_rec(right, offset + split_at, lo + mid_c, hi, body),
    );
}

fn run_mut_rec(
    slice: &mut [f64],
    offset: usize,
    lo: usize,
    hi: usize,
    body: &(dyn Fn(usize, usize, &mut [f64]) + Sync),
) {
    let count = hi - lo;
    if count <= 1 {
        if count == 1 {
            body(lo, offset, slice);
        }
        return;
    }
    let mid_c = count / 2;
    let split_at = (slice.len() * mid_c) / count;
    let (left, right) = slice.split_at_mut(split_at);
    rayon::join(
        || run_mut_rec(left, offset, lo, lo + mid_c, body),
        || run_mut_rec(right, offset + split_at, lo + mid_c, hi, body),
    );
}

fn rayon_ref_runner(slice: &[f64], chunks: usize, body: &(dyn Fn(usize, usize, &[f64]) + Sync)) {
    let t = chunks.clamp(1, 32).min(slice.len().max(1));
    run_ref_rec(slice, 0, 0, t, body);
}

fn rayon_mut_runner(
    slice: &mut [f64],
    chunks: usize,
    body: &(dyn Fn(usize, usize, &mut [f64]) + Sync),
) {
    let t = chunks.clamp(1, 32).min(slice.len().max(1));
    run_mut_rec(slice, 0, 0, t, body);
}

fn rel_l2(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(a.len(), b.len());
    let mut d2 = 0.0_f64;
    let mut b2 = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let d = x - y;
        d2 += d * d;
        b2 += y * y;
    }
    d2.sqrt() / b2.sqrt().max(1.0)
}

fn fnv1a_f64_hex(vals: &[f64]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &v in vals {
        for byte in v.to_bits().to_le_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    let m = xs.len();
    if m == 0 {
        return f64::NAN;
    }
    if m % 2 == 1 {
        xs[m / 2]
    } else {
        0.5 * (xs[m / 2 - 1] + xs[m / 2])
    }
}

fn arg_val(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

/// Compact row-sparse 1D axis operator extracted from `CartesianLaplacian4Sbp`.
struct SparseAxis1d {
    rows: Vec<Vec<(usize, f64)>>,
}

impl SparseAxis1d {
    fn from_sbp4(n: usize, len: f64, bc: Boundary, diff: f64) -> Self {
        let g = CartesianGrid::new(&[n], &[len], &[bc]).unwrap();
        let op = CartesianLaplacian4Sbp::new(g, &[diff]).unwrap();
        let mut e = vec![0.0; n];
        let mut col = vec![0.0; n];
        let mut rows = vec![Vec::new(); n];
        for j in 0..n {
            e[j] = 1.0;
            op.apply_into(0.0, &e, &mut col).unwrap();
            e[j] = 0.0;
            for i in 0..n {
                if col[i] != 0.0 {
                    rows[i].push((j, col[i]));
                }
            }
        }
        Self { rows }
    }
}

struct D1Operator {
    nx: usize,
    ny: usize,
    ax: SparseAxis1d,
    ay: SparseAxis1d,
    az: SparseAxis1d,
    decay: f64,
}

impl D1Operator {
    fn apply_range(&self, v: &[f64], offset: usize, out_part: &mut [f64]) {
        let (nx, ny) = (self.nx, self.ny);
        let plane = nx * ny;
        for (local_i, dst) in out_part.iter_mut().enumerate() {
            let idx = offset + local_i;
            let iz = idx / plane;
            let rem = idx - iz * plane;
            let iy = rem / nx;
            let ix = rem - iy * nx;
            let mut acc = -self.decay * v[idx];
            for &(jx, c) in &self.ax.rows[ix] {
                acc += c * v[jx + iy * nx + iz * plane];
            }
            for &(jy, c) in &self.ay.rows[iy] {
                acc += c * v[ix + jy * nx + iz * plane];
            }
            for &(jz, c) in &self.az.rows[iz] {
                acc += c * v[ix + iy * nx + jz * plane];
            }
            *dst = acc;
        }
    }

    fn apply_serial(&self, v: &[f64], out: &mut [f64]) {
        self.apply_range(v, 0, out);
    }

    fn apply_parallel(&self, v: &[f64], out: &mut [f64], threads: usize) {
        rayon_mut_runner(out, threads, &|_cid, off, part| {
            self.apply_range(v, off, part);
        });
    }
}

fn d7_rhs_range(nx: usize, ny: usize, y: &[f64], offset: usize, out_part: &mut [f64]) {
    let dx = 1.0 / (nx as f64 + 1.0);
    let dy_h = 1.0 / (ny as f64 + 1.0);
    let cx = 0.02 / (dx * dx);
    let cy = 0.02 / (dy_h * dy_h);
    let ax = 0.4 / (2.0 * dx);
    let ay = -0.3 / (2.0 * dy_h);
    for (local_i, dst) in out_part.iter_mut().enumerate() {
        let p = offset + local_i;
        let iy = p / nx;
        let ix = p - iy * nx;
        let u = y[p];
        let ul = if ix > 0 { y[p - 1] } else { 0.0 };
        let ur = if ix + 1 < nx { y[p + 1] } else { 0.0 };
        let ud = if iy > 0 { y[p - nx] } else { 0.0 };
        let uu = if iy + 1 < ny { y[p + nx] } else { 0.0 };
        *dst =
            cx * (ul - 2.0 * u + ur) + cy * (ud - 2.0 * u + uu) - ax * (ur - ul) - ay * (uu - ud)
                + 4.0 * u * (1.0 - u);
    }
}

fn d7_jvp_range(nx: usize, ny: usize, y: &[f64], v: &[f64], offset: usize, out_part: &mut [f64]) {
    let dx = 1.0 / (nx as f64 + 1.0);
    let dy_h = 1.0 / (ny as f64 + 1.0);
    let cx = 0.02 / (dx * dx);
    let cy = 0.02 / (dy_h * dy_h);
    let ax = 0.4 / (2.0 * dx);
    let ay = -0.3 / (2.0 * dy_h);
    let diag_l = -2.0 * (cx + cy);
    for (local_i, dst) in out_part.iter_mut().enumerate() {
        let p = offset + local_i;
        let iy = p / nx;
        let ix = p - iy * nx;
        let vl = if ix > 0 { v[p - 1] } else { 0.0 };
        let vr = if ix + 1 < nx { v[p + 1] } else { 0.0 };
        let vd = if iy > 0 { v[p - nx] } else { 0.0 };
        let vu = if iy + 1 < ny { v[p + nx] } else { 0.0 };
        *dst = (cx + ax) * vl
            + (cx - ax) * vr
            + (cy + ay) * vd
            + (cy - ay) * vu
            + (diag_l + 4.0 * (1.0 - 2.0 * y[p])) * v[p];
    }
}

fn run_one_arm(
    ode: &OdeProblem,
    span: (f64, f64),
    y0: &[f64],
    adaptive: &AdaptiveStepConfig,
    sched: &OutputSchedule,
    arm: &str,
    pool6: Option<&rayon::ThreadPool>,
) -> (Vec<f64>, u64, u64) {
    let res = match arm {
        "strict_1t" => integrate_rodas5p_routed_observed(ode, span, y0, adaptive, sched).unwrap(),
        "fast_1t" => {
            let _fast = FastKernelScope::enter();
            integrate_rodas5p_routed_observed(ode, span, y0, adaptive, sched).unwrap()
        }
        "parallel_6t" => {
            let pool = pool6.expect("6-thread rayon pool");
            pool.install(|| {
                let _fast = FastKernelScope::enter();
                let _par = ParallelKernelScope::enter_with_runners(
                    6,
                    1024,
                    rayon_ref_runner,
                    rayon_mut_runner,
                );
                integrate_rodas5p_routed_observed(ode, span, y0, adaptive, sched).unwrap()
            })
        }
        other => panic!("unsupported --arm {other} (expected strict_1t|fast_1t|parallel_6t)"),
    };
    let obs = res.run.observed();
    let y_end = obs.y.last().unwrap().clone();
    (
        y_end,
        obs.counters.jvp_calls as u64,
        obs.counters.linear_iterations as u64,
    )
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let case_arg = arg_val(&args, "--case").unwrap_or_else(|| "d1".to_string());
    let arm = arg_val(&args, "--arm").unwrap_or_else(|| "fast_1t".to_string());
    let warmups: usize = arg_val(&args, "--warmups")
        .as_deref()
        .unwrap_or("2")
        .parse()
        .expect("parse --warmups");
    let repeats: usize = arg_val(&args, "--repeats")
        .as_deref()
        .unwrap_or("7")
        .parse()
        .expect("parse --repeats");
    let emit_state = has_flag(&args, "--emit-state");
    let spec_path = arg_val(&args, "--fixtures").unwrap_or_else(|| {
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json"
            .to_string()
    });
    let ref_path = arg_val(&args, "--references").unwrap_or_else(|| {
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/references/REFERENCES.json"
            .to_string()
    });
    let out_path = arg_val(&args, "--out");

    let is_parallel = arm == "parallel_6t";
    let pool6 = if is_parallel {
        Some(
            rayon::ThreadPoolBuilder::new()
                .num_threads(6)
                .build()
                .expect("6-thread rayon pool"),
        )
    } else {
        None
    };

    let (case_id, n, ode, span, y0, adaptive, sched, y_ref_opt, operator_parity) =
        match case_arg.as_str() {
            "d1" => {
                let lengths3 = [1.0, 1.2, 0.9];
                let diff3 = [0.15, 0.12, 0.18];
                let bcs3 = [
                    Boundary::Periodic,
                    Boundary::NeumannZero,
                    Boundary::DirichletZero,
                ];
                let decay3 = 1.5;
                let g1 = CartesianGrid::new(&[12, 12, 12], &lengths3, &bcs3).unwrap();
                let op1_ref = CartesianLaplacian4Sbp::new(g1.clone(), &diff3).unwrap();
                let n1 = op1_ref.dimension();
                assert_eq!(n1, 1728);
                let y0_d1: Vec<f64> = (0..n1)
                    .map(|c| {
                        let x = g1.centre(c);
                        0.4 * (2.0 * PI * x[0] / lengths3[0]).cos()
                            * (PI * x[1] / lengths3[1]).cos()
                            * (PI * x[2] / lengths3[2]).sin()
                            + 0.2 * (PI * x[2] / lengths3[2]).sin()
                    })
                    .collect();

                let d1_op = Arc::new(D1Operator {
                    nx: 12,
                    ny: 12,
                    ax: SparseAxis1d::from_sbp4(12, lengths3[0], bcs3[0], diff3[0]),
                    ay: SparseAxis1d::from_sbp4(12, lengths3[1], bcs3[1], diff3[1]),
                    az: SparseAxis1d::from_sbp4(12, lengths3[2], bcs3[2], diff3[2]),
                    decay: decay3,
                });
                let mut a = vec![0.0; n1];
                let mut b = vec![0.0; n1];
                op1_ref.apply_into(0.0, &y0_d1, &mut a).unwrap();
                for (ai, &yi) in a.iter_mut().zip(&y0_d1) {
                    *ai -= decay3 * yi;
                }
                d1_op.apply_serial(&y0_d1, &mut b);
                let op_par = rel_l2(&a, &b);
                assert!(op_par <= 1.0e-14, "D1 operator parity mismatch: {op_par:e}");

                let op_r = Arc::clone(&d1_op);
                let op_j = Arc::clone(&d1_op);
                let ode = OdeProblem::new(
                    "d1-12x12x12",
                    n1,
                    Arc::new(move |_t, y, dy| {
                        if is_parallel {
                            op_r.apply_parallel(y, dy, 6);
                        } else {
                            op_r.apply_serial(y, dy);
                        }
                        Ok(())
                    }),
                    None,
                    None,
                    Some(Arc::new(move |_t, _y, v, jv| {
                        if is_parallel {
                            op_j.apply_parallel(v, jv, 6);
                        } else {
                            op_j.apply_serial(v, jv);
                        }
                        Ok(())
                    })),
                    None,
                    true,
                    None,
                    None,
                )
                .unwrap();
                let adaptive = AdaptiveStepConfig {
                    rtol: 1.0e-6,
                    atol: 1.0e-9,
                    max_attempts: 50_000,
                    ..AdaptiveStepConfig::default()
                };
                let sched = OutputSchedule::new(vec![0.0, 0.5]).unwrap();
                (
                    "D1_helmholtz_3d_pnd_12x12x12".to_string(),
                    n1,
                    ode,
                    (0.0, 0.5),
                    y0_d1,
                    adaptive,
                    sched,
                    None,
                    op_par,
                )
            }
            "d7" => {
                let fixtures: FixtureFile =
                    serde_json::from_str(&std::fs::read_to_string(&spec_path).unwrap()).unwrap();
                let refs_val: Value =
                    serde_json::from_str(&std::fs::read_to_string(&ref_path).unwrap()).unwrap();
                let d7_spec = fixtures
                    .cases
                    .iter()
                    .find(|c| c.id == "D7_adr_2d_mf_n4096")
                    .expect("D7 spec");
                let d7_ref_case = refs_val
                    .get("cases")
                    .and_then(|c| c.get("D7_adr_2d_mf_n4096"))
                    .or_else(|| refs_val.get("D7_adr_2d_mf_n4096"))
                    .expect("D7 ref");
                let d7_ref_states: Vec<Vec<f64>> =
                    serde_json::from_value(d7_ref_case["states"].clone()).unwrap();
                let y_ref = d7_ref_states.last().unwrap().clone();
                let d7_model = PhysModel::from_spec(d7_spec);
                let (nx7, ny7, n7) = (d7_model.nx, d7_model.ny, d7_model.n);
                assert_eq!(n7, 4096);

                let mut r_a = vec![0.0; n7];
                let mut r_b = vec![0.0; n7];
                d7_model.rhs(0.0, &d7_spec.y0, &mut r_a);
                d7_rhs_range(nx7, ny7, &d7_spec.y0, 0, &mut r_b);
                let op_par = rel_l2(&r_a, &r_b);
                assert!(op_par <= 1.0e-14, "D7 operator parity mismatch: {op_par:e}");

                let ode = OdeProblem::new(
                    "D7_adr_2d_mf_n4096",
                    n7,
                    Arc::new(move |_t, y, dy| {
                        if is_parallel {
                            rayon_mut_runner(dy, 6, &|_cid, off, part| {
                                d7_rhs_range(nx7, ny7, y, off, part);
                            });
                        } else {
                            d7_rhs_range(nx7, ny7, y, 0, dy);
                        }
                        Ok(())
                    }),
                    None,
                    None,
                    Some(Arc::new(move |_t, y, v, jv| {
                        if is_parallel {
                            rayon_mut_runner(jv, 6, &|_cid, off, part| {
                                d7_jvp_range(nx7, ny7, y, v, off, part);
                            });
                        } else {
                            d7_jvp_range(nx7, ny7, y, v, 0, jv);
                        }
                        Ok(())
                    })),
                    None,
                    true,
                    None,
                    None,
                )
                .unwrap();
                let adaptive = AdaptiveStepConfig {
                    rtol: 1.0e-6,
                    atol: d7_spec.atol_for(1.0e-6),
                    max_attempts: 50_000,
                    ..AdaptiveStepConfig::default()
                };
                let sched = OutputSchedule::new(vec![d7_spec.t0, d7_spec.t1]).unwrap();
                (
                    "D7_adr_2d_mf_n4096".to_string(),
                    n7,
                    ode,
                    (d7_spec.t0, d7_spec.t1),
                    d7_spec.y0.clone(),
                    adaptive,
                    sched,
                    Some(y_ref),
                    op_par,
                )
            }
            other => panic!("unsupported --case {other} (expected d1|d7)"),
        };

    for _ in 0..warmups {
        let _ = black_box(run_one_arm(
            &ode,
            span,
            &y0,
            &adaptive,
            &sched,
            &arm,
            pool6.as_ref(),
        ));
    }

    let mut repeat_seconds = Vec::with_capacity(repeats);
    let mut last_y = Vec::new();
    let mut jvp_calls = 0_u64;
    let mut linear_iterations = 0_u64;
    for _ in 0..repeats {
        let t0 = Instant::now();
        let (y, jvps, lit) = black_box(run_one_arm(
            &ode,
            span,
            &y0,
            &adaptive,
            &sched,
            &arm,
            pool6.as_ref(),
        ));
        repeat_seconds.push(t0.elapsed().as_secs_f64());
        last_y = y;
        jvp_calls = jvps;
        linear_iterations = lit;
    }

    let med_s = median(repeat_seconds.clone());
    let min_s = repeat_seconds.iter().copied().fold(f64::INFINITY, f64::min);
    let err_vs_ref = y_ref_opt.as_ref().map(|yr| rel_l2(&last_y, yr));
    let mut payload = json!({
        "schema": "vigilode.referee-exec-fix-20261208.rl-n13-single-arm.v1",
        "case": case_arg,
        "case_id": case_id,
        "n": n,
        "arm": arm,
        "threads": if is_parallel { 6 } else { 1 },
        "min_dim_threshold": 1024,
        "warmups": warmups,
        "repeats": repeats,
        "operator_parity_rel_l2": operator_parity,
        "repeat_seconds": repeat_seconds,
        "median_seconds": med_s,
        "min_seconds": min_s,
        "final_state_fnv1a": fnv1a_f64_hex(&last_y),
        "rel_l2_err_vs_ref": err_vs_ref,
        "jvp_calls": jvp_calls,
        "linear_iterations": linear_iterations
    });
    if emit_state {
        payload["final_state"] = json!(last_y);
    }

    let text = serde_json::to_string_pretty(&payload).unwrap();
    if let Some(p) = out_path {
        std::fs::write(p, format!("{text}\n")).unwrap();
    } else {
        println!("{text}");
    }
}
