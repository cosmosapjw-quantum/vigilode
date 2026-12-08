//! Independent-session paired AB/BA quiet-host timing runner for AF-5 (`OQ-1` / `L-0025`).
//!
//! Runs one OS-process session (`--session-index s`) over a selected subset of pre-fold cases from
//! a confirmatory `corpus.json`, executing `warmups` unrecorded pairs followed by `pairs` seeded
//! randomized AB (`seq -> fast`) / BA (`fast -> seq`) pairs and emitting per-case session medians
//! as JSON on stdout. Designed to be invoked under `taskset -c 2` only inside verified quiet windows.

use std::f64::consts::PI;
use std::fs;
use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};
use vigilode::{Atol, CallbackError, InteriorError, Jacobian, Options, Problem, Rodas5p, VigilODE};

struct BuiltCase {
    id: String,
    n: usize,
    t_span: (f64, f64),
    y0: Vec<f64>,
    facade_problem: Problem,
}

fn parse_f64_vec(v: &Value) -> Vec<f64> {
    v.as_array()
        .expect("f64 array")
        .iter()
        .map(|x| x.as_f64().expect("f64"))
        .collect()
}

fn build_case(inst: &Value) -> BuiltCase {
    let id = inst["id"].as_str().unwrap().to_string();
    let kind = inst["kind"].as_str().unwrap();
    let n = inst["n"].as_u64().unwrap() as usize;
    let t_span = (
        inst["t_span"][0].as_f64().unwrap(),
        inst["t_span"][1].as_f64().unwrap(),
    );
    let y0 = parse_f64_vec(&inst["y0"]);
    let p = &inst["params"];

    match kind {
        "cm1_pendulum_idx1" => {
            let g = p["g"].as_f64().unwrap();
            let mut mass = vec![0.0; 25];
            for i in 0..4 {
                mass[i * 5 + i] = 1.0;
            }
            let rhs_v = move |_t: f64, y: &[f64], dy: &mut [f64]| -> Result<(), CallbackError> {
                dy[0] = y[2];
                dy[1] = y[3];
                dy[2] = -y[0] * y[4];
                dy[3] = -g - y[1] * y[4];
                dy[4] = y[2] * y[2] + y[3] * y[3] - (y[0] * y[0] + y[1] * y[1]) * y[4] - g * y[1];
                Ok(())
            };
            let jac_v = move |_t: f64, y: &[f64], j: &mut [f64]| -> Result<(), CallbackError> {
                j.copy_from_slice(&[
                    0.0,
                    0.0,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                    0.0,
                    -y[4],
                    0.0,
                    0.0,
                    0.0,
                    -y[0],
                    0.0,
                    -y[4],
                    0.0,
                    0.0,
                    -y[1],
                    -2.0 * y[0] * y[4],
                    -2.0 * y[1] * y[4] - g,
                    2.0 * y[2],
                    2.0 * y[3],
                    -(y[0] * y[0] + y[1] * y[1]),
                ]);
                Ok(())
            };
            let facade_problem = Problem::new(5, rhs_v)
                .jacobian(Jacobian::dense(jac_v))
                .mass(mass)
                .autonomous();
            BuiltCase {
                id,
                n,
                t_span,
                y0,
                facade_problem,
            }
        }
        "cm2_linear_dae" | "cm3_linear_dae_transformed" => {
            let mass = parse_f64_vec(&p["M_flat"]);
            let a_mat = Arc::new(parse_f64_vec(&p["A_flat"]));
            let b0 = Arc::new(parse_f64_vec(&p["b0"]));
            let b1 = Arc::new(parse_f64_vec(&p["b1"]));
            let omega = p["omega"].as_f64().unwrap();

            let (a1, b0_1, b1_1) = (Arc::clone(&a_mat), Arc::clone(&b0), Arc::clone(&b1));
            let rhs_v = move |t: f64, y: &[f64], dy: &mut [f64]| -> Result<(), CallbackError> {
                let s = (omega * t).sin();
                for (i, d) in dy.iter_mut().enumerate().take(n) {
                    let row = &a1[i * n..(i + 1) * n];
                    let sum: f64 = row.iter().zip(y).map(|(a, yv)| a * yv).sum();
                    *d = sum + b0_1[i] + b1_1[i] * s;
                }
                Ok(())
            };
            let a2 = Arc::clone(&a_mat);
            let jac_v = move |_t: f64, _y: &[f64], j: &mut [f64]| -> Result<(), CallbackError> {
                j.copy_from_slice(&a2);
                Ok(())
            };
            let b1_2 = Arc::clone(&b1);
            let ft_v = move |t: f64, _y: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
                let c = omega * (omega * t).cos();
                for (o, &bv) in out.iter_mut().zip(b1_2.iter()) {
                    *o = c * bv;
                }
                Ok(())
            };
            let facade_problem = Problem::new(n, rhs_v)
                .jacobian(Jacobian::dense(jac_v))
                .time_derivative(ft_v)
                .mass(mass);
            BuiltCase {
                id,
                n,
                t_span,
                y0,
                facade_problem,
            }
        }
        "cm4_rd_dirichlet_alg" => {
            let diff = p["D"].as_f64().unwrap();
            let react = p["r"].as_f64().unwrap();
            let omega = p["omega"].as_f64().unwrap();
            let dx = 1.0 / ((n - 1) as f64);
            let inv_dx2 = diff / (dx * dx);
            let mut mass = vec![0.0; n * n];
            for i in 1..n - 1 {
                mass[i * n + i] = 1.0;
            }
            let rhs_v = move |t: f64, y: &[f64], dy: &mut [f64]| -> Result<(), CallbackError> {
                dy[0] = y[0] - (0.2 + 0.1 * (omega * t).sin());
                for i in 1..n - 1 {
                    dy[i] =
                        inv_dx2 * (y[i - 1] - 2.0 * y[i] + y[i + 1]) + react * y[i] * (1.0 - y[i]);
                }
                dy[n - 1] = y[n - 1] - (0.4 + 0.1 * (omega * t).cos());
                Ok(())
            };
            let jac_v = move |_t: f64, y: &[f64], j: &mut [f64]| -> Result<(), CallbackError> {
                j.fill(0.0);
                j[0] = 1.0;
                for i in 1..n - 1 {
                    j[i * n + (i - 1)] = inv_dx2;
                    j[i * n + i] = -2.0 * inv_dx2 + react * (1.0 - 2.0 * y[i]);
                    j[i * n + (i + 1)] = inv_dx2;
                }
                j[(n - 1) * n + (n - 1)] = 1.0;
                Ok(())
            };
            let ft_v = move |t: f64, _y: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
                out.fill(0.0);
                out[0] = -0.1 * omega * (omega * t).cos();
                out[n - 1] = 0.1 * omega * (omega * t).sin();
                Ok(())
            };
            let facade_problem = Problem::new(n, rhs_v)
                .jacobian(Jacobian::dense(jac_v))
                .time_derivative(ft_v)
                .mass(mass);
            BuiltCase {
                id,
                n,
                t_span,
                y0,
                facade_problem,
            }
        }
        "cm5_p1fem_heat" => {
            let h = p["h"].as_f64().unwrap();
            let diff = p["D"].as_f64().unwrap();
            let mass = parse_f64_vec(&p["M_flat"]);
            let k_mat = parse_f64_vec(&p["K_flat"]);
            let neg_dk: Arc<Vec<f64>> = Arc::new(k_mat.iter().map(|&v| -diff * v).collect());
            let mut mode_mvs: Vec<(f64, f64, Vec<f64>)> = Vec::new();
            for m in p["modes"].as_array().unwrap() {
                let k = m["k"].as_u64().unwrap() as f64;
                let amp = m["amp"].as_f64().unwrap();
                let omega = m["omega"].as_f64().unwrap();
                let vk: Vec<f64> = (0..n)
                    .map(|i| (k * PI * ((i + 1) as f64) * h).sin())
                    .collect();
                let mut mvk = vec![0.0; n];
                for (i, slot) in mvk.iter_mut().enumerate().take(n) {
                    let row = &mass[i * n..(i + 1) * n];
                    *slot = row.iter().zip(&vk).map(|(a, b)| a * b).sum();
                }
                mode_mvs.push((amp, omega, mvk));
            }
            let modes_arc = Arc::new(mode_mvs);

            let (dk1, m1) = (Arc::clone(&neg_dk), Arc::clone(&modes_arc));
            let rhs_v = move |t: f64, y: &[f64], dy: &mut [f64]| -> Result<(), CallbackError> {
                for (i, d) in dy.iter_mut().enumerate().take(n) {
                    let row = &dk1[i * n..(i + 1) * n];
                    *d = row.iter().zip(y).map(|(a, b)| a * b).sum();
                }
                for (amp, omega, mvk) in m1.iter() {
                    let s = amp * (omega * t).sin();
                    for (d, &mv) in dy.iter_mut().zip(mvk) {
                        *d += s * mv;
                    }
                }
                Ok(())
            };
            let dk2 = Arc::clone(&neg_dk);
            let jac_v = move |_t: f64, _y: &[f64], j: &mut [f64]| -> Result<(), CallbackError> {
                j.copy_from_slice(&dk2);
                Ok(())
            };
            let m2 = Arc::clone(&modes_arc);
            let ft_v = move |t: f64, _y: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
                out.fill(0.0);
                for (amp, omega, mvk) in m2.iter() {
                    let c = amp * omega * (omega * t).cos();
                    for (o, &mv) in out.iter_mut().zip(mvk) {
                        *o += c * mv;
                    }
                }
                Ok(())
            };
            let facade_problem = Problem::new(n, rhs_v)
                .jacobian(Jacobian::dense(jac_v))
                .time_derivative(ft_v)
                .mass(mass);
            BuiltCase {
                id,
                n,
                t_span,
                y0,
                facade_problem,
            }
        }
        "cm6_vdp_reduced" => {
            let mass = vec![0.0, 0.0, 0.0, 1.0];
            let rhs_v = |_t: f64, y: &[f64], dy: &mut [f64]| -> Result<(), CallbackError> {
                dy[0] = y[1] - (y[0] * y[0] * y[0] / 3.0 - y[0]);
                dy[1] = -y[0];
                Ok(())
            };
            let jac_v = |_t: f64, y: &[f64], j: &mut [f64]| -> Result<(), CallbackError> {
                j.copy_from_slice(&[1.0 - y[0] * y[0], 1.0, -1.0, 0.0]);
                Ok(())
            };
            let facade_problem = Problem::new(2, rhs_v)
                .jacobian(Jacobian::dense(jac_v))
                .mass(mass)
                .autonomous();
            BuiltCase {
                id,
                n,
                t_span,
                y0,
                facade_problem,
            }
        }
        other => panic!("unknown confirmatory case kind {other}"),
    }
}

struct XorShift64(u64);

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

fn median(values: &[f64]) -> f64 {
    assert!(!values.is_empty());
    let mut s = values.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let m = s.len() / 2;
    if s.len() % 2 == 1 {
        s[m]
    } else {
        0.5 * (s[m - 1] + s[m])
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut corpus_path = String::new();
    let mut session_index: usize = 0;
    let mut pairs: usize = 21;
    let mut warmups: usize = 2;
    let mut rtol: f64 = 1.0e-6;
    let mut selected_cases: Vec<String> = Vec::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--corpus" => {
                i += 1;
                corpus_path = args[i].clone();
            }
            "--session-index" => {
                i += 1;
                session_index = args[i].parse().expect("valid --session-index");
            }
            "--pairs" => {
                i += 1;
                pairs = args[i].parse().expect("valid --pairs");
            }
            "--warmups" => {
                i += 1;
                warmups = args[i].parse().expect("valid --warmups");
            }
            "--rtol" => {
                i += 1;
                rtol = args[i].parse().expect("valid --rtol");
            }
            "--cases" => {
                i += 1;
                selected_cases = args[i]
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
            }
            other => panic!("unknown argument {other}"),
        }
        i += 1;
    }
    assert!(!corpus_path.is_empty(), "--corpus is required");

    let corpus: Value = serde_json::from_str(&fs::read_to_string(&corpus_path).unwrap()).unwrap();
    let instances = corpus["instances"].as_array().unwrap();
    let cases: Vec<BuiltCase> = instances
        .iter()
        .filter(|inst| !inst["is_impasse"].as_bool().unwrap_or(false))
        .filter(|inst| {
            selected_cases.is_empty()
                || selected_cases
                    .iter()
                    .any(|cid| cid == inst["id"].as_str().unwrap())
        })
        .map(build_case)
        .collect();
    assert!(!cases.is_empty(), "no matching pre-fold cases selected");

    let atol = (1.0e-12_f64).max(1.0e-2 * rtol);
    let opts = Options {
        rtol,
        atol: Atol::Scalar(atol),
        h0: 1.0e-3,
        max_steps: 200_000,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        ..Options::default()
    };

    let mut case_reports = Vec::with_capacity(cases.len());
    for (case_idx, case) in cases.iter().enumerate() {
        let seed = 0xAF50_2026_1208_0000_u64 ^ ((session_index as u64) << 16) ^ (case_idx as u64);
        let mut rng = XorShift64::new(seed);

        for w in 0..warmups {
            if w % 2 == 0 {
                let s = Rodas5p::solve(&case.facade_problem, case.t_span, &case.y0, &opts).unwrap();
                let f =
                    VigilODE::solve_mass_fast(&case.facade_problem, case.t_span, &case.y0, &opts)
                        .unwrap();
                assert!(s.is_success() && f.is_success());
            } else {
                let f =
                    VigilODE::solve_mass_fast(&case.facade_problem, case.t_span, &case.y0, &opts)
                        .unwrap();
                let s = Rodas5p::solve(&case.facade_problem, case.t_span, &case.y0, &opts).unwrap();
                assert!(s.is_success() && f.is_success());
            }
        }

        let mut pair_records = Vec::with_capacity(pairs);
        let mut speedups = Vec::with_capacity(pairs);
        let mut log_speedups = Vec::with_capacity(pairs);
        let mut seq_attempts = 0usize;
        let mut fast_attempts = 0usize;

        for pair_idx in 0..pairs {
            let seq_first = (rng.next_u64() & 1) == 0;
            let (order, seq_ms, fast_ms) = if seq_first {
                let t0 = Instant::now();
                let s = Rodas5p::solve(&case.facade_problem, case.t_span, &case.y0, &opts).unwrap();
                let sm = t0.elapsed().as_secs_f64() * 1.0e3;
                let t1 = Instant::now();
                let f =
                    VigilODE::solve_mass_fast(&case.facade_problem, case.t_span, &case.y0, &opts)
                        .unwrap();
                let fm = t1.elapsed().as_secs_f64() * 1.0e3;
                assert!(s.is_success() && f.is_success());
                seq_attempts = s.stats.attempts;
                fast_attempts = f.stats.attempts;
                ("AB_seq_fast", sm, fm)
            } else {
                let t1 = Instant::now();
                let f =
                    VigilODE::solve_mass_fast(&case.facade_problem, case.t_span, &case.y0, &opts)
                        .unwrap();
                let fm = t1.elapsed().as_secs_f64() * 1.0e3;
                let t0 = Instant::now();
                let s = Rodas5p::solve(&case.facade_problem, case.t_span, &case.y0, &opts).unwrap();
                let sm = t0.elapsed().as_secs_f64() * 1.0e3;
                assert!(s.is_success() && f.is_success());
                seq_attempts = s.stats.attempts;
                fast_attempts = f.stats.attempts;
                ("BA_fast_seq", sm, fm)
            };
            let sp = seq_ms / fast_ms;
            let lsp = sp.ln();
            speedups.push(sp);
            log_speedups.push(lsp);
            pair_records.push(json!({
                "pair_index": pair_idx,
                "order": order,
                "seq_ms": seq_ms,
                "fast_ms": fast_ms,
                "speedup": sp,
                "log_speedup": lsp
            }));
        }

        case_reports.push(json!({
            "case": case.id,
            "n": case.n,
            "rtol": rtol,
            "atol": atol,
            "seed": seed,
            "seq_attempts": seq_attempts,
            "fast_attempts": fast_attempts,
            "session_median_speedup": median(&speedups),
            "session_median_log_speedup": median(&log_speedups),
            "pairs": pair_records
        }));
    }

    let report = json!({
        "schema": "vigilode.af5.mass-quiet-session.v1",
        "session_index": session_index,
        "warmups": warmups,
        "pairs_per_case": pairs,
        "rtol": rtol,
        "cases": case_reports
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
