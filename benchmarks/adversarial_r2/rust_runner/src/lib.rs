//! Unified CLI for Rust (`vigilode 0.3.0-exp.2` + `diffsol 0.16.1`) benchmark runner (R2 identity `VIGILODE-ADV-BENCH-R2-20261207`).

pub mod alloc_hook;
pub mod arms_diffsol;
pub mod arms_vigilode;
pub mod builders;
pub mod models;
pub mod mol_suite;

use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{CaseSpec, FixtureFile, PhysModel};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WorkSummary {
    pub accepted_steps: Option<u64>,
    pub rejected_steps: Option<u64>,
    pub rhs_evals: Option<u64>,
    pub jac_evals: Option<u64>,
    pub jvp_evals: Option<u64>,
    pub factorizations: Option<u64>,
    pub linear_solves: Option<u64>,
    pub linear_iters: Option<u64>,
    pub output_clipped_steps: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunRecord {
    pub arm: String,
    pub language: String,
    pub league: String,
    pub case_id: String,
    pub rtol: f64,
    pub atol: f64,
    pub terminal_state: String,
    pub reached_t_end: bool,
    pub t_reached: f64,
    pub warm_single_solve_seconds: Option<f64>,
    pub timed_samples_seconds: Vec<f64>,
    pub warmup_wall_seconds: Option<f64>,
    pub cold_process_seconds: Option<f64>,
    pub workspace_reuse_solve_seconds: Option<f64>,
    pub states: Vec<Vec<f64>>,
    pub work: WorkSummary,
    pub alloc_calls: Option<u64>,
    pub alloc_bytes: Option<u64>,
    pub events: Option<Value>,
    pub diagnostics: Value,
}

pub fn median_f64(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    let mut v = xs.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

#[derive(Clone, Debug, Deserialize)]
struct BatchJob {
    #[serde(default)]
    case_id: String,
    #[serde(default)]
    arm: String,
    #[serde(default = "default_rtol")]
    rtol: f64,
    #[serde(default = "default_warmups")]
    warmups: usize,
    #[serde(default = "default_repeats")]
    repeats: usize,
    #[serde(default = "default_wall_cap")]
    wall_cap: f64,
    #[serde(default)]
    reuse: bool,
    #[serde(default)]
    mol_case: bool,
    #[serde(default)]
    mol_dir: Option<String>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    cmd: Option<String>,
}

fn default_rtol() -> f64 {
    1.0e-6
}
fn default_warmups() -> usize {
    2
}
fn default_repeats() -> usize {
    7
}
fn default_wall_cap() -> f64 {
    30.0
}

pub fn cli_main(is_alloc_bin: bool) -> Result<(), String> {
    if env::var_os("RAYON_NUM_THREADS").is_none() {
        // Default single-threaded deterministic execution unless explicitly set (e.g., 6T Suite D)
        // SAFETY: called at process entry before any worker threads or Rayon pool are spawned.
        unsafe {
            env::set_var("RAYON_NUM_THREADS", "1");
        }
    }
    let args: Vec<String> = env::args().collect();
    let get_arg = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };

    if let Some(selftest) = get_arg("--selftest") {
        let out_path = get_arg("--out");
        let payload = run_selftest(&selftest, is_alloc_bin)?;
        write_json_out(out_path.as_deref(), &payload)?;
        return Ok(());
    }

    let mode = get_arg("--mode").unwrap_or_else(|| "solve".into());
    let out_path = get_arg("--out");

    if mode == "export-mol" {
        let mol_dir = PathBuf::from(
            get_arg("--mol-dir")
                .ok_or_else(|| "--mol-dir required for --mode export-mol".to_string())?,
        );
        let ids = mol_suite::export_all_mol_operators(&mol_dir)?;
        let payload = json!({"exported_count": ids.len(), "mol_cases": ids});
        write_json_out(out_path.as_deref(), &payload)?;
        return Ok(());
    }

    let fixtures_path = PathBuf::from(get_arg("--fixtures").unwrap_or_else(|| {
        std::env::var("VIGILODE_ADV_FIXTURES").unwrap_or_else(|_| {
            "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json"
                .into()
        })
    }));
    let fixtures: FixtureFile = serde_json::from_str(
        &fs::read_to_string(&fixtures_path)
            .map_err(|e| format!("read {}: {e}", fixtures_path.display()))?,
    )
    .map_err(|e| format!("parse fixtures: {e}"))?;

    let legacy_unhoisted_c1c2 = args.iter().any(|a| a == "--legacy-unhoisted-c1c2");
    let hoist_c1c2 = !legacy_unhoisted_c1c2;

    if mode == "model_cost" {
        let filter_case = get_arg("--case");
        let target_ms: f64 = get_arg("--target-ms")
            .and_then(|s| s.parse().ok())
            .unwrap_or(5.0);
        let mut results = Vec::new();
        for spec in &fixtures.cases {
            if spec.n.is_none() || spec.probe_y.is_empty() {
                continue;
            }
            if let Some(ref cid) = filter_case
                && cid != "all"
                && cid != &spec.id
            {
                continue;
            }
            let model = PhysModel::from_spec_with_hoist(spec, hoist_c1c2);
            let n = model.n;
            let pt = spec.probe_t.unwrap_or(0.0);
            let mut dy = vec![0.0; n];
            let mut jv = vec![0.0; n];
            let mut jdense = if n <= 64 && model.is_banded().is_none() {
                vec![0.0; n * n]
            } else {
                Vec::new()
            };
            let mut jband = if let Some((ml, mu)) = model.is_banded() {
                vec![0.0; (ml + mu + 1) * n]
            } else {
                Vec::new()
            };

            // Calibrate iteration count for ~target_ms per sweep
            let t_cal = Instant::now();
            model.rhs(pt, &spec.probe_y, &mut dy);
            std::hint::black_box(&dy);
            let one_s = t_cal.elapsed().as_secs_f64().max(1.0e-8);
            let iters_rhs = ((target_ms * 1.0e-3) / one_s).clamp(20.0, 200_000.0) as usize;

            for _ in 0..2 {
                for _ in 0..iters_rhs {
                    model.rhs(pt, &spec.probe_y, &mut dy);
                    std::hint::black_box(&dy);
                }
            }
            let mut rhs_ns = Vec::with_capacity(7);
            for _ in 0..7 {
                let t0 = Instant::now();
                for _ in 0..iters_rhs {
                    model.rhs(pt, &spec.probe_y, &mut dy);
                    std::hint::black_box(&dy);
                }
                rhs_ns.push(t0.elapsed().as_secs_f64() * 1.0e9 / (iters_rhs as f64));
            }

            let jac_kind: &'static str = if model.is_banded().is_some() {
                "banded"
            } else if n <= 64 {
                "dense"
            } else {
                "jvp"
            };
            let eval_jac_once = |jd: &mut [f64], jb: &mut [f64], jvo: &mut [f64]| {
                if let Some((ml, mu)) = model.is_banded() {
                    model.jac_banded_row_major(pt, &spec.probe_y, ml, mu, jb);
                    std::hint::black_box(jb);
                } else if n <= 64 {
                    model.jac_dense_row_major(pt, &spec.probe_y, jd);
                    std::hint::black_box(jd);
                } else {
                    model.jvp(pt, &spec.probe_y, &spec.probe_v, jvo);
                    std::hint::black_box(jvo);
                }
            };
            let t_cal_j = Instant::now();
            eval_jac_once(&mut jdense, &mut jband, &mut jv);
            let one_j = t_cal_j.elapsed().as_secs_f64().max(1.0e-8);
            let iters_jac = ((target_ms * 1.0e-3) / one_j).clamp(10.0, 100_000.0) as usize;
            for _ in 0..2 {
                for _ in 0..iters_jac {
                    eval_jac_once(&mut jdense, &mut jband, &mut jv);
                }
            }
            let mut jac_ns = Vec::with_capacity(7);
            for _ in 0..7 {
                let t0 = Instant::now();
                for _ in 0..iters_jac {
                    eval_jac_once(&mut jdense, &mut jband, &mut jv);
                }
                jac_ns.push(t0.elapsed().as_secs_f64() * 1.0e9 / (iters_jac as f64));
            }
            let min_rhs = rhs_ns.iter().copied().fold(f64::INFINITY, f64::min);
            let min_jac = jac_ns.iter().copied().fold(f64::INFINITY, f64::min);
            results.push(json!({
                "case_id": spec.id,
                "n": n,
                "hoist_c1c2": hoist_c1c2,
                "iters_rhs": iters_rhs,
                "rhs_ns_median": median_f64(&rhs_ns),
                "rhs_ns_min": min_rhs,
                "jac_kind": jac_kind,
                "iters_jac": iters_jac,
                "jac_ns_median": median_f64(&jac_ns),
                "jac_ns_min": min_jac,
            }));
        }
        let payload = json!({
            "language": "rust",
            "mode": "model_cost",
            "hoist_c1c2": hoist_c1c2,
            "cases": results,
        });
        write_json_out(out_path.as_deref(), &payload)?;
        return Ok(());
    }

    if mode == "parity" {
        let mut results = Vec::new();
        for spec in &fixtures.cases {
            if spec.n.is_none() || spec.probe_y.is_empty() {
                continue;
            }
            let model = PhysModel::from_spec_with_hoist(spec, hoist_c1c2);
            let n = model.n;
            let pt = spec.probe_t.unwrap_or(0.0);
            let mut f_y0 = vec![0.0; n];
            let mut rhs = vec![0.0; n];
            let mut jvp = vec![0.0; n];
            model.rhs(spec.t0, &spec.y0, &mut f_y0);
            model.rhs(pt, &spec.probe_y, &mut rhs);
            model.jvp(pt, &spec.probe_y, &spec.probe_v, &mut jvp);
            let mut df_dt = vec![0.0; n];
            model.df_dt(pt, &spec.probe_y, &mut df_dt);
            let jac_norm_frob = {
                let mut sum2 = 0.0;
                if n <= 32 {
                    let mut dense = vec![0.0; n * n];
                    model.jac_dense_row_major(pt, &spec.probe_y, &mut dense);
                    for v in &dense {
                        sum2 += v * v;
                    }
                } else {
                    model.jac_entries(pt, &spec.probe_y, |_, _, v| {
                        sum2 += v * v;
                    });
                }
                sum2.sqrt()
            };
            results.push(json!({
                "case_id": spec.id,
                "n": n,
                "y0": spec.y0,
                "f_y0": f_y0,
                "rhs": rhs,
                "jvp": jvp,
                "df_dt": df_dt,
                "jac_frobenius": jac_norm_frob,
                "mass_matrix": model.mass_matrix(),
            }));
        }
        let payload = json!({"language": "rust", "cases": results});
        write_json_out(out_path.as_deref(), &payload)?;
        return Ok(());
    }

    let mol_dir = get_arg("--mol-dir").map(PathBuf::from);
    let wall_cap: f64 = get_arg("--wall-cap")
        .and_then(|s| s.parse().ok())
        .unwrap_or(30.0);

    if args.iter().any(|a| a == "--worker") {
        let stdin = io::stdin();
        let stdout = io::stdout();
        let mut out_lock = stdout.lock();
        for line_res in stdin.lock().lines() {
            let line = line_res.map_err(|e| format!("worker stdin: {e}"))?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let job: BatchJob = serde_json::from_str(trimmed)
                .map_err(|e| format!("worker parse json: {e}"))?;
            if job.cmd.as_deref() == Some("quit") {
                break;
            }
            let job_mode = job.mode.as_deref().unwrap_or(&mode);
            let job_mol_dir = job.mol_dir.as_deref().map(PathBuf::from).or_else(|| mol_dir.clone());
            let is_mol = job.mol_case || job.arm.starts_with("vigilode_mol_");
            let rec = dispatch_job(
                &fixtures,
                job_mol_dir.as_deref(),
                &job.case_id,
                &job.arm,
                job.rtol,
                job.warmups,
                job.repeats,
                job.wall_cap,
                job_mode == "alloc" || is_alloc_bin,
                job.reuse || job_mode == "reuse",
                job_mode == "cold",
                is_mol,
                hoist_c1c2,
            )?;
            serde_json::to_writer(&mut out_lock, &rec).map_err(|e| format!("worker write: {e}"))?;
            out_lock.write_all(b"\n").map_err(|e| format!("worker nl: {e}"))?;
            out_lock.flush().map_err(|e| format!("worker flush: {e}"))?;
        }
        return Ok(());
    }

    if let Some(batch_path) = get_arg("--batch") {
        let jobs: Vec<BatchJob> = serde_json::from_str(
            &fs::read_to_string(&batch_path).map_err(|e| format!("read batch: {e}"))?,
        )
        .map_err(|e| format!("parse batch: {e}"))?;
        let mut records = Vec::with_capacity(jobs.len());
        for job in jobs {
            let rec = dispatch_job(
                &fixtures,
                mol_dir.as_deref(),
                &job.case_id,
                &job.arm,
                job.rtol,
                job.warmups,
                job.repeats,
                job.wall_cap,
                mode == "alloc" || is_alloc_bin,
                job.reuse || mode == "reuse",
                mode == "cold",
                job.mol_case,
                hoist_c1c2,
            )?;
            records.push(rec);
        }
        write_json_out(out_path.as_deref(), &json!({"records": records}))?;
        return Ok(());
    }

    let case_id = get_arg("--case").ok_or_else(|| "--case required".to_string())?;
    let arm = get_arg("--arm").ok_or_else(|| "--arm required".to_string())?;
    let rtol: f64 = get_arg("--rtol")
        .unwrap_or_else(|| "1e-6".into())
        .parse()
        .map_err(|e| format!("bad --rtol: {e}"))?;
    let warmups: usize = get_arg("--warmups")
        .unwrap_or_else(|| "2".into())
        .parse()
        .map_err(|e| format!("bad --warmups: {e}"))?;
    let repeats: usize = get_arg("--repeats")
        .unwrap_or_else(|| "7".into())
        .parse()
        .map_err(|e| format!("bad --repeats: {e}"))?;
    let is_mol = arm.starts_with("vigilode_mol_");

    let rec = dispatch_job(
        &fixtures,
        mol_dir.as_deref(),
        &case_id,
        &arm,
        rtol,
        warmups,
        repeats,
        wall_cap,
        mode == "alloc" || is_alloc_bin,
        mode == "reuse",
        mode == "cold",
        is_mol,
        hoist_c1c2,
    )?;
    write_json_out(out_path.as_deref(), &serde_json::to_value(rec).unwrap())?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn dispatch_job(
    fixtures: &FixtureFile,
    mol_dir: Option<&std::path::Path>,
    case_id: &str,
    arm: &str,
    rtol: f64,
    warmups: usize,
    repeats: usize,
    wall_cap: f64,
    alloc_mode: bool,
    reuse_mode: bool,
    cold_mode: bool,
    is_mol: bool,
    hoist_c1c2: bool,
) -> Result<RunRecord, String> {
    let proc_start = Instant::now();
    if is_mol {
        let dir = mol_dir.ok_or_else(|| "--mol-dir required for MOL arm".to_string())?;
        let mut rec = mol_suite::run_vigilode_mol_case(
            arm,
            dir,
            case_id,
            rtol,
            if cold_mode { 0 } else { warmups },
            if cold_mode { 1 } else { repeats },
            alloc_mode,
        )?;
        if cold_mode {
            rec.cold_process_seconds = Some(proc_start.elapsed().as_secs_f64());
        }
        return Ok(rec);
    }

    let spec: &CaseSpec = fixtures
        .cases
        .iter()
        .find(|c| c.id == case_id)
        .ok_or_else(|| format!("unknown case {case_id}"))?;
    let (w, r) = if cold_mode { (0, 1) } else { (warmups, repeats) };
    let mut rec = if arm.starts_with("diffsol_") {
        arms_diffsol::run_diffsol(arm, spec, rtol, w, r, wall_cap, alloc_mode, reuse_mode)
    } else {
        arms_vigilode::run_vigilode_with_hoist(
            arm, spec, rtol, w, r, alloc_mode, reuse_mode, hoist_c1c2,
        )
    };
    if cold_mode {
        rec.cold_process_seconds = Some(proc_start.elapsed().as_secs_f64());
    }
    Ok(rec)
}

fn run_selftest(name: &str, is_alloc_bin: bool) -> Result<Value, String> {
    match name {
        "alloc-positive" => {
            if !is_alloc_bin || !alloc_hook::is_installed() {
                return Err("alloc-positive selftest must run under rust_bench_alloc".into());
            }
            alloc_hook::reset_and_start();
            let mut v: Vec<f64> = Vec::with_capacity(128);
            v.push(1.23);
            std::hint::black_box(&v);
            let (calls, bytes) = alloc_hook::stop_and_read();
            drop(v);

            // Negative (zero-allocation) control on pre-allocated stack buffer
            let mut buf = [0.0f64; 64];
            for (i, slot) in buf.iter_mut().enumerate() {
                *slot = (i as f64) * 0.25;
            }
            alloc_hook::reset_and_start();
            let mut acc = 0.0f64;
            for &x in &buf {
                acc += x * x;
            }
            std::hint::black_box(acc);
            let (neg_calls, neg_bytes) = alloc_hook::stop_and_read();

            Ok(json!({
                "selftest": "alloc-positive",
                "passed": calls >= 1 && bytes >= 1024 && neg_calls == 0 && neg_bytes == 0,
                "alloc_calls": calls,
                "alloc_bytes": bytes,
                "negative_control_calls": neg_calls,
                "negative_control_bytes": neg_bytes,
                "negative_control_passed": neg_calls == 0 && neg_bytes == 0
            }))
        }
        "no-step-clipping" => {
            // Smooth harmonic oscillator: increasing t_eval from 2 to 64 interior points must NOT
            // increase accepted_steps for Dopri5::solve_dense_observed or Rodas5p(InteriorError::Off).
            use vigilode::{Atol, CallbackError, Dopri5, InteriorError, Jacobian, Options, Problem, Rodas5p};
            let p = Problem::new(2, |_t, y, dy| {
                dy[0] = y[1];
                dy[1] = -y[0];
                Ok::<(), CallbackError>(())
            })
            .jacobian(Jacobian::dense(|_t, _y, j| {
                j.copy_from_slice(&[0.0, 1.0, -1.0, 0.0]);
                Ok(())
            }))
            .autonomous();
            let opts_d = Options {
                rtol: 1e-7,
                atol: Atol::Scalar(1e-10),
                ..Default::default()
            };
            let g2 = vec![0.0, 10.0];
            let g64: Vec<f64> = (0..64).map(|k| 10.0 * (k as f64) / 63.0).collect();
            let d2 = Dopri5::solve_dense_observed(&p, (0.0, 10.0), &[1.0, 0.0], &opts_d, &g2)
                .map_err(|e| e.to_string())?;
            let d64 = Dopri5::solve_dense_observed(&p, (0.0, 10.0), &[1.0, 0.0], &opts_d, &g64)
                .map_err(|e| e.to_string())?;

            let opts_r = Options {
                rtol: 1e-7,
                atol: Atol::Scalar(1e-10),
                dense_output: true,
                interior_error: InteriorError::Off,
                ..Default::default()
            };
            let r_sol = Rodas5p::solve(&p, (0.0, 10.0), &[1.0, 0.0], &opts_r)
                .map_err(|e| e.to_string())?;
            let r_vals_ok = g64.iter().all(|&t| r_sol.at(t).is_some());
            let passed = d2.stats.accepted_steps == d64.stats.accepted_steps
                && d64.stats.output_clipped_steps == 0
                && r_sol.stats.output_clipped_steps == 0
                && r_vals_ok;
            Ok(json!({
                "selftest": "no-step-clipping",
                "passed": passed,
                "dopri5_steps_2pts": d2.stats.accepted_steps,
                "dopri5_steps_64pts": d64.stats.accepted_steps,
                "dopri5_clipped_64pts": d64.stats.output_clipped_steps,
                "rodas5p_steps": r_sol.stats.accepted_steps,
                "rodas5p_clipped": r_sol.stats.output_clipped_steps
            }))
        }
        other => Err(format!("unknown selftest {other}")),
    }
}

fn write_json_out(path: Option<&str>, val: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(val).map_err(|e| e.to_string())? + "\n";
    if let Some(p) = path {
        let pb = PathBuf::from(p);
        if let Some(parent) = pb.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&pb, text).map_err(|e| format!("write {}: {e}", pb.display()))?;
    } else {
        print!("{text}");
    }
    Ok(())
}
