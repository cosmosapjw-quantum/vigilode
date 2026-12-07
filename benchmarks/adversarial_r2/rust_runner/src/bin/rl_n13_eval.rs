use adv_r2_runner::models::{FixtureFile, PhysModel};
use rodas5p_integrators::mol::v2_r2::CartesianLaplacian4Sbp;
use rodas5p_integrators::mol::{Boundary, CartesianGrid, MolOperator};
use rodas5p_integrators::{
    AdaptiveStepConfig, OdeProblem, OutputSchedule, integrate_rodas5p_routed_observed,
};
use rodas5p_krylov::{FastKernelScope, ParallelKernelScope};
use serde_json::{Value, json};
use std::f64::consts::PI;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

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

fn min_time_two_passes<T>(reps: usize, mut f: impl FnMut() -> T) -> (f64, T) {
    let mut last = f();
    let mut best = f64::INFINITY;
    for _pass in 0..2 {
        let t0 = Instant::now();
        for _ in 0..reps {
            last = black_box(f());
        }
        let dt = t0.elapsed().as_secs_f64() / reps as f64;
        if dt < best {
            best = dt;
        }
    }
    (best, last)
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

fn main() {
    let loadavg = std::fs::read_to_string("/proc/loadavg")
        .unwrap_or_default()
        .trim()
        .to_string();

    let pool6 = rayon::ThreadPoolBuilder::new()
        .num_threads(6)
        .build()
        .expect("6-thread rayon pool");

    // -------------------------------------------------------------------------
    // Case 1: D1_helmholtz_3d_pnd (12^3, n = 1728)
    // -------------------------------------------------------------------------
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
    // Verify D1Operator matches CartesianLaplacian4Sbp to rounding.
    {
        let mut a = vec![0.0; n1];
        let mut b = vec![0.0; n1];
        op1_ref.apply_into(0.0, &y0_d1, &mut a).unwrap();
        for (ai, &yi) in a.iter_mut().zip(&y0_d1) {
            *ai -= decay3 * yi;
        }
        d1_op.apply_serial(&y0_d1, &mut b);
        assert!(
            rel_l2(&a, &b) <= 1.0e-14,
            "D1 operator parity mismatch: {:e}",
            rel_l2(&a, &b)
        );
    }

    let make_d1_ode = |parallel: bool| {
        let op_r = Arc::clone(&d1_op);
        let op_j = Arc::clone(&d1_op);
        OdeProblem::new(
            "d1-12x12x12",
            n1,
            Arc::new(move |_t, y, dy| {
                if parallel {
                    op_r.apply_parallel(y, dy, 6);
                } else {
                    op_r.apply_serial(y, dy);
                }
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_t, _y, v, jv| {
                if parallel {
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
        .unwrap()
    };
    let ode_d1_1t = make_d1_ode(false);
    let ode_d1_6t = make_d1_ode(true);
    let adaptive_d1 = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-9,
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };
    let sched_d1 = OutputSchedule::new(vec![0.0, 0.5]).unwrap();

    let (d1_strict_1t_s, d1_strict_res) = min_time_two_passes(1, || {
        integrate_rodas5p_routed_observed(&ode_d1_1t, (0.0, 0.5), &y0_d1, &adaptive_d1, &sched_d1)
            .unwrap()
    });
    let (d1_fast_1t_s, d1_fast_res) = min_time_two_passes(2, || {
        let _fast = FastKernelScope::enter();
        integrate_rodas5p_routed_observed(&ode_d1_1t, (0.0, 0.5), &y0_d1, &adaptive_d1, &sched_d1)
            .unwrap()
    });
    let (d1_par_6t_s, d1_par_res) = min_time_two_passes(2, || {
        pool6.install(|| {
            let _fast = FastKernelScope::enter();
            let _par = ParallelKernelScope::enter_with_runners(
                6,
                1024,
                rayon_ref_runner,
                rayon_mut_runner,
            );
            integrate_rodas5p_routed_observed(
                &ode_d1_6t,
                (0.0, 0.5),
                &y0_d1,
                &adaptive_d1,
                &sched_d1,
            )
            .unwrap()
        })
    });
    let d1_y_1t = d1_fast_res.run.observed().y.last().unwrap();
    let d1_y_6t = d1_par_res.run.observed().y.last().unwrap();
    let d1_parity = rel_l2(d1_y_1t, d1_y_6t);
    let d1_speedup_vs_fast = d1_fast_1t_s / d1_par_6t_s;
    let d1_speedup_vs_strict = d1_strict_1t_s / d1_par_6t_s;

    // -------------------------------------------------------------------------
    // Case 2: D7_adr_2d_mf_n4096 (64^2, n = 4096)
    // -------------------------------------------------------------------------
    let spec_path =
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json";
    let ref_path =
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/references/REFERENCES.json";
    let fixtures: FixtureFile =
        serde_json::from_str(&std::fs::read_to_string(spec_path).unwrap()).unwrap();
    let refs_val: Value =
        serde_json::from_str(&std::fs::read_to_string(ref_path).unwrap()).unwrap();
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
    let d7_y_ref = d7_ref_states.last().unwrap();
    let d7_model = PhysModel::from_spec(d7_spec);
    let (nx7, ny7, n7) = (d7_model.nx, d7_model.ny, d7_model.n);
    assert_eq!(n7, 4096);

    // Verify D7 inline operator matches PhysModel to rounding.
    {
        let mut r_a = vec![0.0; n7];
        let mut r_b = vec![0.0; n7];
        d7_model.rhs(0.0, &d7_spec.y0, &mut r_a);
        d7_rhs_range(nx7, ny7, &d7_spec.y0, 0, &mut r_b);
        assert!(rel_l2(&r_a, &r_b) <= 1.0e-14);
    }

    let make_d7_ode = |parallel: bool| {
        OdeProblem::new(
            "D7_adr_2d_mf_n4096",
            n7,
            Arc::new(move |_t, y, dy| {
                if parallel {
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
                if parallel {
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
        .unwrap()
    };
    let ode_d7_1t = make_d7_ode(false);
    let ode_d7_6t = make_d7_ode(true);
    let adaptive_d7 = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: d7_spec.atol_for(1.0e-6),
        max_attempts: 50_000,
        ..AdaptiveStepConfig::default()
    };
    let sched_d7 = OutputSchedule::new(vec![d7_spec.t0, d7_spec.t1]).unwrap();

    let (d7_strict_1t_s, d7_strict_res) = min_time_two_passes(1, || {
        integrate_rodas5p_routed_observed(
            &ode_d7_1t,
            (d7_spec.t0, d7_spec.t1),
            &d7_spec.y0,
            &adaptive_d7,
            &sched_d7,
        )
        .unwrap()
    });
    let (d7_fast_1t_s, d7_fast_res) = min_time_two_passes(2, || {
        let _fast = FastKernelScope::enter();
        integrate_rodas5p_routed_observed(
            &ode_d7_1t,
            (d7_spec.t0, d7_spec.t1),
            &d7_spec.y0,
            &adaptive_d7,
            &sched_d7,
        )
        .unwrap()
    });
    let (d7_par_6t_s, d7_par_res) = min_time_two_passes(2, || {
        pool6.install(|| {
            let _fast = FastKernelScope::enter();
            let _par = ParallelKernelScope::enter_with_runners(
                6,
                1024,
                rayon_ref_runner,
                rayon_mut_runner,
            );
            integrate_rodas5p_routed_observed(
                &ode_d7_6t,
                (d7_spec.t0, d7_spec.t1),
                &d7_spec.y0,
                &adaptive_d7,
                &sched_d7,
            )
            .unwrap()
        })
    });
    let d7_y_1t = d7_fast_res.run.observed().y.last().unwrap();
    let d7_y_6t = d7_par_res.run.observed().y.last().unwrap();
    let d7_parity = rel_l2(d7_y_1t, d7_y_6t);
    let d7_err_1t = rel_l2(d7_y_1t, d7_y_ref);
    let d7_err_6t = rel_l2(d7_y_6t, d7_y_ref);
    let d7_speedup_vs_fast = d7_fast_1t_s / d7_par_6t_s;
    let d7_speedup_vs_strict = d7_strict_1t_s / d7_par_6t_s;

    let parity_ok = d1_parity <= 1.0e-11 && d7_parity <= 1.0e-11;
    let kill_triggered = d1_speedup_vs_fast < 1.5 || d7_speedup_vs_fast < 1.5 || !parity_ok;
    let verdict = if kill_triggered {
        "KILLED_NEGATIVE"
    } else {
        "PASS"
    };

    let payload = json!({
        "schema": "vigilode.referee-exec-20261207.rl-n13-eval.v1",
        "node": "RL-N13",
        "order_index": 17,
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": false,
            "production_default_changed": false,
            "no_wave07": true,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": false
        },
        "host_loadavg": loadavg,
        "threads": 6,
        "min_dim_threshold": 1024,
        "cases": [
            {
                "case_id": "D1_helmholtz_3d_pnd_12x12x12",
                "n": n1,
                "strict_1t_ms": d1_strict_1t_s * 1.0e3,
                "fast_1t_ms": d1_fast_1t_s * 1.0e3,
                "parallel_6t_ms": d1_par_6t_s * 1.0e3,
                "speedup_6t_over_fast_1t": d1_speedup_vs_fast,
                "speedup_6t_over_strict_1t": d1_speedup_vs_strict,
                "state_parity_6t_vs_fast_1t": d1_parity,
                "strict_1t_jvps": d1_strict_res.run.observed().counters.jvp_calls,
                "fast_1t_jvps": d1_fast_res.run.observed().counters.jvp_calls,
                "parallel_6t_jvps": d1_par_res.run.observed().counters.jvp_calls,
                "fast_1t_linear_iters": d1_fast_res.run.observed().counters.linear_iterations,
                "parallel_6t_linear_iters": d1_par_res.run.observed().counters.linear_iterations,
                "meets_l0331_1_5x_vs_fast_1t": d1_speedup_vs_fast >= 1.5
            },
            {
                "case_id": "D7_adr_2d_mf_n4096",
                "n": n7,
                "strict_1t_ms": d7_strict_1t_s * 1.0e3,
                "fast_1t_ms": d7_fast_1t_s * 1.0e3,
                "parallel_6t_ms": d7_par_6t_s * 1.0e3,
                "speedup_6t_over_fast_1t": d7_speedup_vs_fast,
                "speedup_6t_over_strict_1t": d7_speedup_vs_strict,
                "state_parity_6t_vs_fast_1t": d7_parity,
                "rel_l2_err_fast_1t_vs_ref": d7_err_1t,
                "rel_l2_err_parallel_6t_vs_ref": d7_err_6t,
                "strict_1t_jvps": d7_strict_res.run.observed().counters.jvp_calls,
                "fast_1t_jvps": d7_fast_res.run.observed().counters.jvp_calls,
                "parallel_6t_jvps": d7_par_res.run.observed().counters.jvp_calls,
                "fast_1t_linear_iters": d7_fast_res.run.observed().counters.linear_iterations,
                "parallel_6t_linear_iters": d7_par_res.run.observed().counters.linear_iterations,
                "meets_l0331_1_5x_vs_fast_1t": d7_speedup_vs_fast >= 1.5
            }
        ],
        "summary": {
            "parity_ok_le_1e11": parity_ok,
            "l0331_strict_rule_all_ge_1_5x_vs_fast_1t": !kill_triggered,
            "threshold_class": "REPO_PRECEDENT (ledger L-0331)"
        },
        "verdict": verdict
    });
    println!("{}", serde_json::to_string_pretty(&payload).unwrap());
}
