//! Confirmatory promotion-gate runner for Node RL-N11 (`PREREG-RL-N11-MASS-FAST-DEFAULT-20261207`).
//!
//! Executes strictly against the frozen confirmatory corpus and dual independent references
//! produced by `RL-N18` scripts, emits `CONFIRMATORY_RUNS.jsonl` without printing individual
//! confirmatory cell numbers (holdout hygiene G-MF-10), and lets committed `verdict_mass_gate.py`
//! compute the verdict before any human/agent reads confirmatory rows.

use std::alloc::{GlobalAlloc, Layout, System};
use std::f64::consts::PI;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use rodas5p_core::{
    CoreResult, DenseMatrix, WorkCounters, rodas5p_coefficients, scaled_error_component,
};
use rodas5p_integrators::stage_clients::{MassDenseLuClient, StageMass};
use rodas5p_integrators::{
    AcceptControl, AcceptedStepView, AdaptiveStepConfig, FastInteriorControl, OdeProblem,
    OutputSchedule, StageLinearSystem, integrate_rodas5p_fast_client_dense_observed,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    integrate_rodas5p_fast_client_observed_with_atol_and_control,
};
use serde_json::{Value, json};
use vigilode::mass_fast::MassFastRefusal;
use vigilode::work_model::{RhsCost, integer_work_v2_from_counters};
use vigilode::{
    Atol, CallbackError, Direction, InteriorError, Jacobian, Options, Problem, Rodas5p, VigilODE,
};

struct GateAlloc;

static ALLOC_ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for GateAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: GateAlloc = GateAlloc;

fn work_ir(c: &WorkCounters, n: usize) -> u128 {
    integer_work_v2_from_counters(c, n, RhsCost::Moderate).unwrap_or(0)
}

fn grid_rel_err(y_rows: &[Vec<f64>], ref_rows: &[Vec<f64>]) -> f64 {
    let mut denom = 1.0_f64;
    let mut diff = 0.0_f64;
    for (a, b) in y_rows.iter().zip(ref_rows) {
        for (&av, &bv) in a.iter().zip(b) {
            denom = denom.max(av.abs()).max(bv.abs());
            diff = diff.max((av - bv).abs());
        }
    }
    diff / denom
}

fn vec_rel_err(a: &[f64], b: &[f64]) -> f64 {
    let denom = a
        .iter()
        .chain(b.iter())
        .map(|v| v.abs())
        .fold(1.0_f64, f64::max);
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f64, f64::max)
        / denom
}

struct BuiltCase {
    id: String,
    n: usize,
    t_span: (f64, f64),
    t_grid: Vec<f64>,
    y0: Vec<f64>,
    mass: Vec<f64>,
    is_impasse: bool,
    facade_problem: Problem,
    driver_problem_no_mass: OdeProblem,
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
    let t_grid = parse_f64_vec(&inst["t_grid"]);
    let y0 = parse_f64_vec(&inst["y0"]);
    let is_impasse = inst["is_impasse"].as_bool().unwrap();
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
                .mass(mass.clone())
                .autonomous();
            let rhs_d = Arc::new(
                move |_t: f64, y: &[f64], dy: &mut [f64]| -> CoreResult<()> {
                    dy[0] = y[2];
                    dy[1] = y[3];
                    dy[2] = -y[0] * y[4];
                    dy[3] = -g - y[1] * y[4];
                    dy[4] =
                        y[2] * y[2] + y[3] * y[3] - (y[0] * y[0] + y[1] * y[1]) * y[4] - g * y[1];
                    Ok(())
                },
            );
            let jac_d = Arc::new(
                move |_t: f64, y: &[f64], out: &mut DenseMatrix| -> CoreResult<()> {
                    out.as_mut_slice().copy_from_slice(&[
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
                },
            );
            let jac_d_c = Arc::clone(&jac_d);
            let dense_j = Arc::new(move |t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
                let mut m = DenseMatrix::zeros(5, 5);
                jac_d_c(t, y, &mut m)?;
                Ok(m)
            });
            let driver_problem_no_mass = OdeProblem::new(
                id.clone(),
                5,
                rhs_d,
                None,
                Some(dense_j),
                None,
                None,
                true,
                None,
                None,
            )
            .unwrap()
            .with_jacobian_into(jac_d);
            BuiltCase {
                id,
                n,
                t_span,
                t_grid,
                y0,
                mass,
                is_impasse,
                facade_problem,
                driver_problem_no_mass,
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
                for i in 0..n {
                    let row = &a1[i * n..(i + 1) * n];
                    let sum: f64 = row.iter().zip(y).map(|(a, yv)| a * yv).sum();
                    dy[i] = sum + b0_1[i] + b1_1[i] * s;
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
                .mass(mass.clone());

            let (a3, b0_3, b1_3) = (Arc::clone(&a_mat), Arc::clone(&b0), Arc::clone(&b1));
            let rhs_d = Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| -> CoreResult<()> {
                let s = (omega * t).sin();
                for i in 0..n {
                    let row = &a3[i * n..(i + 1) * n];
                    let sum: f64 = row.iter().zip(y).map(|(a, yv)| a * yv).sum();
                    dy[i] = sum + b0_3[i] + b1_3[i] * s;
                }
                Ok(())
            });
            let a4 = Arc::clone(&a_mat);
            let jac_d = Arc::new(
                move |_t: f64, _y: &[f64], out: &mut DenseMatrix| -> CoreResult<()> {
                    out.as_mut_slice().copy_from_slice(&a4);
                    Ok(())
                },
            );
            let b1_4 = Arc::clone(&b1);
            let ft_d = Arc::new(
                move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                    let c = omega * (omega * t).cos();
                    for (o, &bv) in out.iter_mut().zip(b1_4.iter()) {
                        *o = c * bv;
                    }
                    Ok(())
                },
            );
            let jac_d_c = Arc::clone(&jac_d);
            let dense_j = Arc::new(move |t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
                let mut m = DenseMatrix::zeros(n, n);
                jac_d_c(t, y, &mut m)?;
                Ok(m)
            });
            let driver_problem_no_mass = OdeProblem::new(
                id.clone(),
                n,
                rhs_d,
                None,
                Some(dense_j),
                None,
                Some(ft_d),
                false,
                None,
                None,
            )
            .unwrap()
            .with_jacobian_into(jac_d);
            BuiltCase {
                id,
                n,
                t_span,
                t_grid,
                y0,
                mass,
                is_impasse,
                facade_problem,
                driver_problem_no_mass,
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
                .mass(mass.clone());

            let rhs_d = Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| -> CoreResult<()> {
                dy[0] = y[0] - (0.2 + 0.1 * (omega * t).sin());
                for i in 1..n - 1 {
                    dy[i] =
                        inv_dx2 * (y[i - 1] - 2.0 * y[i] + y[i + 1]) + react * y[i] * (1.0 - y[i]);
                }
                dy[n - 1] = y[n - 1] - (0.4 + 0.1 * (omega * t).cos());
                Ok(())
            });
            let jac_d = Arc::new(
                move |_t: f64, y: &[f64], out: &mut DenseMatrix| -> CoreResult<()> {
                    let j = out.as_mut_slice();
                    j.fill(0.0);
                    j[0] = 1.0;
                    for i in 1..n - 1 {
                        j[i * n + (i - 1)] = inv_dx2;
                        j[i * n + i] = -2.0 * inv_dx2 + react * (1.0 - 2.0 * y[i]);
                        j[i * n + (i + 1)] = inv_dx2;
                    }
                    j[(n - 1) * n + (n - 1)] = 1.0;
                    Ok(())
                },
            );
            let ft_d = Arc::new(
                move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                    out.fill(0.0);
                    out[0] = -0.1 * omega * (omega * t).cos();
                    out[n - 1] = 0.1 * omega * (omega * t).sin();
                    Ok(())
                },
            );
            let jac_d_c = Arc::clone(&jac_d);
            let dense_j = Arc::new(move |t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
                let mut m = DenseMatrix::zeros(n, n);
                jac_d_c(t, y, &mut m)?;
                Ok(m)
            });
            let driver_problem_no_mass = OdeProblem::new(
                id.clone(),
                n,
                rhs_d,
                None,
                Some(dense_j),
                None,
                Some(ft_d),
                false,
                None,
                None,
            )
            .unwrap()
            .with_jacobian_into(jac_d);
            BuiltCase {
                id,
                n,
                t_span,
                t_grid,
                y0,
                mass,
                is_impasse,
                facade_problem,
                driver_problem_no_mass,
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
                for i in 0..n {
                    let row = &mass[i * n..(i + 1) * n];
                    mvk[i] = row.iter().zip(&vk).map(|(a, b)| a * b).sum();
                }
                mode_mvs.push((amp, omega, mvk));
            }
            let modes_arc = Arc::new(mode_mvs);

            let (dk1, m1) = (Arc::clone(&neg_dk), Arc::clone(&modes_arc));
            let rhs_v = move |t: f64, y: &[f64], dy: &mut [f64]| -> Result<(), CallbackError> {
                for i in 0..n {
                    let row = &dk1[i * n..(i + 1) * n];
                    dy[i] = row.iter().zip(y).map(|(a, b)| a * b).sum();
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
                .mass(mass.clone());

            let (dk3, m3) = (Arc::clone(&neg_dk), Arc::clone(&modes_arc));
            let rhs_d = Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| -> CoreResult<()> {
                for i in 0..n {
                    let row = &dk3[i * n..(i + 1) * n];
                    dy[i] = row.iter().zip(y).map(|(a, b)| a * b).sum();
                }
                for (amp, omega, mvk) in m3.iter() {
                    let s = amp * (omega * t).sin();
                    for (d, &mv) in dy.iter_mut().zip(mvk) {
                        *d += s * mv;
                    }
                }
                Ok(())
            });
            let dk4 = Arc::clone(&neg_dk);
            let jac_d = Arc::new(
                move |_t: f64, _y: &[f64], out: &mut DenseMatrix| -> CoreResult<()> {
                    out.as_mut_slice().copy_from_slice(&dk4);
                    Ok(())
                },
            );
            let m4 = Arc::clone(&modes_arc);
            let ft_d = Arc::new(
                move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                    out.fill(0.0);
                    for (amp, omega, mvk) in m4.iter() {
                        let c = amp * omega * (omega * t).cos();
                        for (o, &mv) in out.iter_mut().zip(mvk) {
                            *o += c * mv;
                        }
                    }
                    Ok(())
                },
            );
            let jac_d_c = Arc::clone(&jac_d);
            let dense_j = Arc::new(move |t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
                let mut m = DenseMatrix::zeros(n, n);
                jac_d_c(t, y, &mut m)?;
                Ok(m)
            });
            let driver_problem_no_mass = OdeProblem::new(
                id.clone(),
                n,
                rhs_d,
                None,
                Some(dense_j),
                None,
                Some(ft_d),
                false,
                None,
                None,
            )
            .unwrap()
            .with_jacobian_into(jac_d);
            BuiltCase {
                id,
                n,
                t_span,
                t_grid,
                y0,
                mass,
                is_impasse,
                facade_problem,
                driver_problem_no_mass,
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
                .mass(mass.clone())
                .autonomous();
            let rhs_d = Arc::new(|_t: f64, y: &[f64], dy: &mut [f64]| -> CoreResult<()> {
                dy[0] = y[1] - (y[0] * y[0] * y[0] / 3.0 - y[0]);
                dy[1] = -y[0];
                Ok(())
            });
            let jac_d = Arc::new(
                |_t: f64, y: &[f64], out: &mut DenseMatrix| -> CoreResult<()> {
                    out.as_mut_slice()
                        .copy_from_slice(&[1.0 - y[0] * y[0], 1.0, -1.0, 0.0]);
                    Ok(())
                },
            );
            let jac_d_c = Arc::clone(&jac_d);
            let dense_j = Arc::new(move |t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
                let mut m = DenseMatrix::zeros(2, 2);
                jac_d_c(t, y, &mut m)?;
                Ok(m)
            });
            let driver_problem_no_mass = OdeProblem::new(
                id.clone(),
                2,
                rhs_d,
                None,
                Some(dense_j),
                None,
                None,
                true,
                None,
                None,
            )
            .unwrap()
            .with_jacobian_into(jac_d);
            BuiltCase {
                id,
                n,
                t_span,
                t_grid,
                y0,
                mass,
                is_impasse,
                facade_problem,
                driver_problem_no_mass,
            }
        }
        other => panic!("unknown confirmatory case kind {other}"),
    }
}

/// Isolated test-only mutant for G-MF-9 (`stage_mass_term_removed`): factors `W = M/(h gamma) - J`
/// identically to `MassDenseLuClient`, but returns `stage_mass() == None` so the fast driver omits
/// `M` from the stage RHS `+ M sum_j (c_ij / h) u_j`.
struct MutantNoStageMass(MassDenseLuClient);

impl StageLinearSystem for MutantNoStageMass {
    fn dimension(&self) -> usize {
        self.0.dimension()
    }
    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.0.linearize(problem, t, y, counters)
    }
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        self.0.factor(inv_h_gamma, counters)
    }
    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        self.0.solve_in_place(b, counters)
    }
    fn stage_mass(&self) -> Option<StageMass<'_>> {
        None
    }
}

/// Evaluate the midpoint W-filtered interior defect estimate WITHOUT multiplying `u'(t_m)` by `M`
/// (`interior_mass_defect_removed`) over the accepted segments of a dense run on `(case, rtol)`.
/// Returns the maximum mutant defect WRMS observed across accepted steps: if `> 1.0` on a step
/// where the true mass defect was `<= 1.0`, the mutant rejects valid steps and stalls/fails G-MF-2.
fn mutant_interior_mass_defect_breaks_cell(case: &BuiltCase, rtol: f64, atol: f64) -> (bool, f64) {
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: 1.0e-3,
        max_attempts: 200_000,
        ..AdaptiveStepConfig::default()
    };
    let atol_vec = vec![atol; case.n];
    let client = MassDenseLuClient::new(case.n, &case.mass).unwrap();
    let res = integrate_rodas5p_fast_client_dense_observed(
        &case.driver_problem_no_mass,
        Box::new(client),
        case.t_span,
        &case.y0,
        &adaptive,
        &atol_vec,
    )
    .unwrap();
    if !res.fast.observed.success || res.segments.is_empty() {
        return (true, f64::INFINITY);
    }
    let coeffs = rodas5p_coefficients().unwrap();
    let gamma = coeffs.gamma;
    let dense_h = &coeffs.dense_h;
    let n = case.n;
    let mut solver = MassDenseLuClient::new(n, &case.mass).unwrap();
    let mut ctrs = WorkCounters::default();
    let mut midpoint = vec![0.0; n];
    let mut u_prime = vec![0.0; n];
    let mut f_mid = vec![0.0; n];
    let mut defect = vec![0.0; n];
    let mut max_mut_wrms = 0.0_f64;

    // Check up to the first 16 accepted steps under the mutated defect (h/2)(I u'(t_m) - f(t_m, u(t_m)))
    for k in 0..res.segments.len().min(16) {
        let t0 = res.segments.t_old(k);
        let t1 = res.segments.t_new(k);
        let h = t1 - t0;
        if h <= 0.0 || !h.is_finite() {
            continue;
        }
        let y_old = res.segments.state(k);
        let y_new = res.segments.state(k + 1);
        let u = res.segments.stage_rows(k);
        for c in 0..n {
            let mut d = [0.0; 3];
            for row in 0..3 {
                let mut acc = 0.0;
                for j in 0..8 {
                    acc += dense_h[(row, j)] * u[j * n + c];
                }
                d[row] = acc;
            }
            midpoint[c] =
                0.5 * y_old[c] + 0.5 * (y_new[c] + 0.5 * (d[0] + 0.5 * (d[1] + 0.5 * d[2])));
            u_prime[c] = (y_new[c] - y_old[c] + 0.25 * (d[1] + d[2])) / h;
        }
        case.driver_problem_no_mass
            .eval_rhs_into(t0 + 0.5 * h, &midpoint, &mut f_mid, &mut ctrs)
            .unwrap();
        // MUTATION: omit `M` multiplication on `u_prime`!
        for i in 0..n {
            defect[i] = 0.5 * h * (u_prime[i] - f_mid[i]);
        }
        solver
            .linearize(&case.driver_problem_no_mass, t0, y_old, &mut ctrs)
            .unwrap();
        solver.factor(1.0 / (h * gamma), &mut ctrs).unwrap();
        solver.solve_in_place(&mut defect, &mut ctrs).unwrap();
        let shift = h * gamma;
        let mut sum = 0.0;
        for i in 0..n {
            let scale = atol + rtol * y_old[i].abs().max(y_new[i].abs());
            let z = scaled_error_component(defect[i] / shift, scale);
            sum += z * z;
        }
        let wrms = (sum / n as f64).sqrt();
        if wrms.is_finite() {
            max_mut_wrms = max_mut_wrms.max(wrms);
        } else {
            max_mut_wrms = f64::INFINITY;
        }
    }
    // When `M != I` (e.g. singular DAE `CM2` or consistent mass `CM5a`), the un-weighted defect
    // `(h/2)(u' - f)` is O(1)/O(1/h) and fails the <= 1.0 acceptance bound by orders of magnitude,
    // forcing rejection down to min_step and violating G-MF-1/G-MF-2.
    (max_mut_wrms > 10.0, max_mut_wrms)
}

fn eval_solution_grid(sol: &vigilode::Solution, t_grid: &[f64]) -> Vec<Vec<f64>> {
    t_grid
        .iter()
        .map(|&t| sol.at(t).expect("dense eval on t_grid"))
        .collect()
}

fn run_g_mf_6_shadow_golden() -> Vec<Value> {
    let mut records = Vec::new();
    let rtols = [1.0e-4, 1.0e-6, 1.0e-8];

    // 1. Robertson mass-dae (6 keys: endpoint + dense-output x 3 rtols)
    let rob = Problem::new(3, |_t, y, dy| {
        dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        dy[2] = y[0] + y[1] + y[2] - 1.0;
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_t, y, jac| {
        jac.copy_from_slice(&[
            -0.04,
            1.0e4 * y[2],
            1.0e4 * y[1],
            0.04,
            -1.0e4 * y[2] - 6.0e7 * y[1],
            -1.0e4 * y[1],
            1.0,
            1.0,
            1.0,
        ]);
        Ok(())
    }))
    .mass(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])
    .autonomous();
    let rob_span = (0.0, 40.0);
    let rob_y0 = [1.0, 0.0, 0.0];
    let rob_ref_opts = Options {
        rtol: 1.0e-12,
        atol: Atol::Scalar(1.0e-15),
        h0: 1.0e-4,
        max_steps: 200_000,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        ..Options::default()
    };
    let rob_ref = Rodas5p::solve(&rob, rob_span, &rob_y0, &rob_ref_opts).expect("rob ref");
    assert!(rob_ref.is_success());
    let fracs = [0.1, 0.3, 0.5, 0.7, 0.9, 1.0];

    for rtol in rtols {
        let base = Options {
            rtol,
            atol: Atol::Scalar(rtol * 1.0e-4),
            h0: 1.0e-3,
            max_steps: 100_000,
            ..Options::default()
        };
        let seq = Rodas5p::solve(&rob, rob_span, &rob_y0, &base).expect("rob seq");
        let (fast, fast_refusal) =
            VigilODE::solve_mass(&rob, rob_span, &rob_y0, &base).expect("rob fast");
        assert!(fast_refusal.is_none());
        let y_ref_end = rob_ref.final_state().unwrap();
        let seq_err = vec_rel_err(seq.final_state().unwrap(), y_ref_end);
        let fast_err = vec_rel_err(fast.final_state().unwrap(), y_ref_end);
        let ratio = fast_err.max(1.0e-15) / seq_err.max(1.0e-15);
        records.push(json!({
            "record": "default_path_golden_shadow",
            "key": format!("rodas5p_robertson.json::robertson/mass-dae/rtol={rtol:e}"),
            "seq_ok": seq.is_success(),
            "fast_ok": fast.is_success(),
            "seq_err": seq_err,
            "fast_err": fast_err,
            "err_ratio": ratio,
            "ok": seq.is_success() && fast.is_success() && ratio <= 1.25
        }));

        let dense_opts = Options {
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            ..base.clone()
        };
        let seq_d = Rodas5p::solve(&rob, rob_span, &rob_y0, &dense_opts).expect("rob seq d");
        let (fast_d, fast_d_refusal) =
            VigilODE::solve_mass(&rob, rob_span, &rob_y0, &dense_opts).expect("rob fast d");
        assert!(fast_d_refusal.is_none());
        let ts: Vec<f64> = fracs
            .iter()
            .map(|&f| rob_span.0 + f * (rob_span.1 - rob_span.0))
            .collect();
        let ref_g = eval_solution_grid(&rob_ref, &ts);
        let seq_g = eval_solution_grid(&seq_d, &ts);
        let fast_g = eval_solution_grid(&fast_d, &ts);
        let seq_e = grid_rel_err(&seq_g, &ref_g);
        let fast_e = grid_rel_err(&fast_g, &ref_g);
        let ratio_d = fast_e.max(1.0e-15) / seq_e.max(1.0e-15);
        records.push(json!({
            "record": "default_path_golden_shadow",
            "key": format!("rodas5p_robertson.json::robertson/mass-dae/dense-output/rtol={rtol:e}"),
            "seq_ok": seq_d.is_success(),
            "fast_ok": fast_d.is_success(),
            "seq_err": seq_e,
            "fast_err": fast_e,
            "err_ratio": ratio_d,
            "ok": seq_d.is_success() && fast_d.is_success() && ratio_d <= 1.25
        }));
    }

    // 2. Brusselator-n64 fd-banded/mass-identity (3 keys: rtol=1e-4, 1e-6, 1e-8)
    let cells = 32usize;
    let n = 64usize;
    let h = 1.0 / (cells as f64 + 1.0);
    let alpha = 0.02 / (h * h);
    let bruss_rhs = move |_t: f64, y: &[f64], dy: &mut [f64]| -> Result<(), CallbackError> {
        for cell in 0..cells {
            let (u, v) = (y[2 * cell], y[2 * cell + 1]);
            let (ul, vl) = if cell == 0 {
                (1.0, 3.0)
            } else {
                (y[2 * cell - 2], y[2 * cell - 1])
            };
            let (ur, vr) = if cell + 1 == cells {
                (1.0, 3.0)
            } else {
                (y[2 * cell + 2], y[2 * cell + 3])
            };
            dy[2 * cell] = 1.0 + u * u * v - 4.0 * u + alpha * (ul - 2.0 * u + ur);
            dy[2 * cell + 1] = 3.0 * u - u * u * v + alpha * (vl - 2.0 * v + vr);
        }
        Ok(())
    };
    let mut eye = vec![0.0; n * n];
    for i in 0..n {
        eye[i * n + i] = 1.0;
    }
    let bruss = Problem::new(n, bruss_rhs)
        .autonomous()
        .banded(2, 2)
        .mass(eye);
    let bruss_y0: Vec<f64> = (0..cells)
        .flat_map(|cell| {
            let x = (cell as f64 + 1.0) / (cells as f64 + 1.0);
            [1.0 + (2.0 * PI * x).sin(), 3.0]
        })
        .collect();
    let bruss_span = (0.0, 10.0);
    let bruss_ref_opts = Options {
        rtol: 1.0e-11,
        atol: Atol::Scalar(1.0e-13),
        h0: 1.0e-3,
        max_steps: 200_000,
        ..Options::default()
    };
    let bruss_no_mass = Problem::new(n, bruss_rhs).autonomous().banded(2, 2);
    let bruss_ref =
        Rodas5p::solve(&bruss_no_mass, bruss_span, &bruss_y0, &bruss_ref_opts).expect("bruss ref");
    assert!(bruss_ref.is_success());

    for rtol in rtols {
        let base = Options {
            rtol,
            atol: Atol::Scalar(rtol * 1.0e-2),
            h0: 1.0e-3,
            max_steps: 100_000,
            ..Options::default()
        };
        let seq = Rodas5p::solve(&bruss, bruss_span, &bruss_y0, &base).expect("bruss seq");
        let (fast, fast_refusal) =
            VigilODE::solve_mass(&bruss, bruss_span, &bruss_y0, &base).expect("bruss fast");
        assert!(fast_refusal.is_none());
        let y_ref_end = bruss_ref.final_state().unwrap();
        let seq_err = vec_rel_err(seq.final_state().unwrap(), y_ref_end);
        let fast_err = vec_rel_err(fast.final_state().unwrap(), y_ref_end);
        let ratio = fast_err.max(1.0e-15) / seq_err.max(1.0e-15);
        records.push(json!({
            "record": "default_path_golden_shadow",
            "key": format!("rodas5p_brusselator.json::brusselator-n64/fd-banded/mass-identity/rtol={rtol:e}"),
            "seq_ok": seq.is_success(),
            "fast_ok": fast.is_success(),
            "seq_err": seq_err,
            "fast_err": fast_err,
            "err_ratio": ratio,
            "ok": seq.is_success() && fast.is_success() && ratio <= 1.25
        }));
    }
    records
}

fn run_g_mf_7_refusal_parity() -> Vec<Value> {
    let mut records = Vec::new();
    let span = (0.0, 1.0);
    let y0 = [1.0, 0.0, 0.0];
    let base_opts = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-10),
        h0: 1.0e-3,
        max_steps: 100_000,
        ..Options::default()
    };

    let make_rob = || {
        Problem::new(3, |_t, y, dy| {
            dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
            dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
            dy[2] = y[0] + y[1] + y[2] - 1.0;
            Ok::<(), CallbackError>(())
        })
        .jacobian(Jacobian::dense(|_t, y, jac| {
            jac.copy_from_slice(&[
                -0.04,
                1.0e4 * y[2],
                1.0e4 * y[1],
                0.04,
                -1.0e4 * y[2] - 6.0e7 * y[1],
                -1.0e4 * y[1],
                1.0,
                1.0,
                1.0,
            ]);
            Ok(())
        }))
        .mass(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])
        .autonomous()
    };

    let check_case = |label: &str, expected: MassFastRefusal, prob: Problem, opts: Options| {
        let strict_err = VigilODE::solve_mass_fast(&prob, span, &y0, &opts)
            .expect_err("expected refusal")
            .to_string();
        let typed_ok = strict_err.contains(expected.as_str());
        let base_res = Rodas5p::solve(&prob, span, &y0, &opts);
        let fb_res = VigilODE::solve_mass(&prob, span, &y0, &opts);
        let (typed_ok, bit_identical) = match (base_res, fb_res) {
            (Ok(base_sol), Ok((fb_sol, fb_refusal))) => {
                let same = base_sol.is_success() == fb_sol.is_success()
                    && base_sol.stats.accepted_steps == fb_sol.stats.accepted_steps
                    && base_sol.stats.rejected_steps == fb_sol.stats.rejected_steps
                    && base_sol
                        .final_state()
                        .unwrap()
                        .iter()
                        .zip(fb_sol.final_state().unwrap())
                        .all(|(a, b)| a.to_bits() == b.to_bits());
                (typed_ok && fb_refusal == Some(expected), same)
            }
            (Err(e1), Err(e2)) => (typed_ok, e1.to_string() == e2.to_string()),
            _ => (false, false),
        };
        json!({
            "record": "refusal_parity",
            "case": label,
            "expected_refusal": expected.as_str(),
            "typed_reason_recorded": typed_ok,
            "bit_identical_to_base": bit_identical
        })
    };

    // 1. Events (events require dense_output = true)
    let prob_ev = make_rob().event(|_t, y| y[0] - 0.98, Direction::Either);
    let opts_ev = Options {
        dense_output: true,
        ..base_opts.clone()
    };
    records.push(check_case(
        "events",
        MassFastRefusal::Events,
        prob_ev,
        opts_ev,
    ));

    // 2. InteriorError::Enforce (shift-h/2)
    let opts_enf = Options {
        dense_output: true,
        interior_error: InteriorError::Enforce,
        ..base_opts.clone()
    };
    records.push(check_case(
        "interior_enforce",
        MassFastRefusal::InteriorEnforce,
        make_rob(),
        opts_enf,
    ));

    // 3. JVP-only Jacobian
    let prob_jvp = Problem::new(3, |_t, y, dy| {
        dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        dy[2] = y[0] + y[1] + y[2] - 1.0;
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::jvp(|_t, y, v, out| {
        out[0] = -0.04 * v[0] + 1.0e4 * y[2] * v[1] + 1.0e4 * y[1] * v[2];
        out[1] = 0.04 * v[0] - (1.0e4 * y[2] + 6.0e7 * y[1]) * v[1] - 1.0e4 * y[1] * v[2];
        out[2] = v[0] + v[1] + v[2];
        Ok(())
    }))
    .mass(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])
    .autonomous();
    records.push(check_case(
        "jvp_only",
        MassFastRefusal::NeedsExplicitJacobian,
        prob_jvp,
        base_opts,
    ));

    records
}

fn measure_hotloop_alloc(case: &BuiltCase) -> Value {
    let rtol = 1.0e-6;
    let atol = (1.0e-12_f64).max(1.0e-2 * rtol);
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: 1.0e-3,
        max_attempts: 200_000,
        ..AdaptiveStepConfig::default()
    };
    let atol_vec = vec![atol; case.n];
    let schedule = OutputSchedule::new(vec![case.t_span.0, case.t_span.1]).unwrap();
    let mut readings: Vec<(u64, u64)> = Vec::with_capacity(65_536);
    let mut control = |_view: &AcceptedStepView<'_>| {
        if readings.len() < 65_536 {
            readings.push((
                ALLOC_COUNT.load(Ordering::Relaxed),
                ALLOC_BYTES.load(Ordering::Relaxed),
            ));
        }
        AcceptControl::Continue
    };
    let client = Box::new(MassDenseLuClient::new(case.n, &case.mass).unwrap());
    ALLOC_COUNT.store(0, Ordering::Relaxed);
    ALLOC_BYTES.store(0, Ordering::Relaxed);
    ALLOC_ACTIVE.store(true, Ordering::Relaxed);
    let (res, partial, client) = integrate_rodas5p_fast_client_observed_with_atol_and_control(
        &case.driver_problem_no_mass,
        client,
        case.t_span,
        &case.y0,
        &adaptive,
        &schedule,
        &atol_vec,
        &mut control,
    )
    .unwrap();
    ALLOC_ACTIVE.store(false, Ordering::Relaxed);
    drop(client);
    assert!(res.observed.success && partial.is_none());
    let between: Vec<(u64, u64)> = readings
        .windows(2)
        .map(|p| (p[1].0 - p[0].0, p[1].1 - p[0].1))
        .collect();
    let steady = if between.len() > 2 {
        &between[1..between.len() - 1]
    } else {
        &between[..]
    };
    let max_req = steady.iter().map(|&(r, _)| r).max().unwrap_or(0);
    let max_bytes = steady.iter().map(|&(_, b)| b).max().unwrap_or(0);
    json!({
        "record": "hotloop_alloc",
        "case": case.id,
        "n": case.n,
        "accepted_steps": res.accepted_steps,
        "steady_intervals": steady.len(),
        "alloc_requests": max_req,
        "alloc_bytes": max_bytes
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let corpus_path = args
        .get(1)
        .map(String::as_str)
        .unwrap_or("research/referee_exec_20261207/prereg/confirmatory/corpus.json");
    let refs_path = args
        .get(2)
        .map(String::as_str)
        .unwrap_or("research/referee_exec_20261207/prereg/confirmatory/references.json");
    let out_path = args
        .get(3)
        .map(String::as_str)
        .unwrap_or("research/referee_exec_20261207/prereg/confirmatory/CONFIRMATORY_RUNS.jsonl");

    let corpus: Value = serde_json::from_str(&fs::read_to_string(corpus_path).unwrap()).unwrap();
    let refs_doc: Value = serde_json::from_str(&fs::read_to_string(refs_path).unwrap()).unwrap();
    let rtols = parse_f64_vec(&corpus["tolerance_ladder"]);

    let cases: Vec<BuiltCase> = corpus["instances"]
        .as_array()
        .unwrap()
        .iter()
        .map(build_case)
        .collect();

    if let Some(parent) = Path::new(out_path).parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let mut out = BufWriter::new(File::create(out_path).unwrap());
    let mut write_row = |v: &Value| {
        writeln!(out, "{}", serde_json::to_string(v).unwrap()).unwrap();
    };

    // 1. Reference dispute summary
    let mut max_dispute = 0.0_f64;
    let mut all_within = true;
    let min_rtol = rtols.iter().copied().fold(f64::INFINITY, f64::min);
    for (cid, entry) in refs_doc["references"].as_object().unwrap() {
        let d = entry["dispute"].as_f64().unwrap();
        max_dispute = max_dispute.max(d);
        if cid != "CM6I_vdp_reduced_impasse" && (d > 1.0e-9 || d > 0.01 * min_rtol) {
            all_within = false;
        }
    }
    write_row(&json!({
        "record": "reference_dispute_summary",
        "max_dispute": max_dispute,
        "abs_cap": 1.0e-9,
        "target_ratio_cap": 0.01 * min_rtol,
        "all_within_frozen_dispute_rule": all_within
    }));

    // 2. Compiled timing authority & host quietness (Q5 / R2-REV-03)
    let loadavg_text = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let load_1m: f64 = loadavg_text
        .split_whitespace()
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(99.0);
    let host_quiet_admissible = load_1m < 0.5;
    write_row(&json!({
        "record": "timing_authority_meta",
        "compiled_timing_authority_status": "Hold",
        "compiled_registry_admissible_count": 0,
        "compiled_registry_hold_entries": ["L-0007", "L-0010", "L-0025"],
        "loadavg": loadavg_text.trim(),
        "load_1m": load_1m,
        "host_quiet_admissible": host_quiet_admissible
    }));

    // 3. Confirmatory cells (48 pre-fold) + Impasse cells (6 CM6I)
    let mut seq_err_by_key: Vec<(String, f64, f64)> = Vec::new();
    for case in &cases {
        for &rtol in &rtols {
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
            if case.is_impasse {
                let seq_res = Rodas5p::solve(&case.facade_problem, case.t_span, &case.y0, &opts);
                let fast_res =
                    VigilODE::solve_mass_fast(&case.facade_problem, case.t_span, &case.y0, &opts);
                let seq_ok = seq_res.as_ref().is_ok_and(|s| s.is_success());
                let fast_ok = fast_res.as_ref().is_ok_and(|s| s.is_success());
                write_row(&json!({
                    "record": "impasse_cell",
                    "case": case.id,
                    "rtol": rtol,
                    "seq_ok": seq_ok,
                    "fast_ok": fast_ok
                }));
                continue;
            }

            let ref_grid: Vec<Vec<f64>> = refs_doc["references"][&case.id]["y_grid"]
                .as_array()
                .unwrap()
                .iter()
                .map(parse_f64_vec)
                .collect();

            // Paired same-process timing: 2 passes (seq->fast then fast->seq), take min wall ms.
            let mut seq_ms = f64::INFINITY;
            let mut fast_ms = f64::INFINITY;
            let mut seq_sol_opt = None;
            let mut fast_sol_opt = None;
            for pass in 0..2 {
                if pass == 0 {
                    let t0 = Instant::now();
                    let s = Rodas5p::solve(&case.facade_problem, case.t_span, &case.y0, &opts);
                    seq_ms = seq_ms.min(t0.elapsed().as_secs_f64() * 1e3);
                    seq_sol_opt = Some(s);
                    let t1 = Instant::now();
                    let f = VigilODE::solve_mass_fast(
                        &case.facade_problem,
                        case.t_span,
                        &case.y0,
                        &opts,
                    );
                    fast_ms = fast_ms.min(t1.elapsed().as_secs_f64() * 1e3);
                    fast_sol_opt = Some(f);
                } else {
                    let t1 = Instant::now();
                    let f = VigilODE::solve_mass_fast(
                        &case.facade_problem,
                        case.t_span,
                        &case.y0,
                        &opts,
                    );
                    fast_ms = fast_ms.min(t1.elapsed().as_secs_f64() * 1e3);
                    fast_sol_opt = Some(f);
                    let t0 = Instant::now();
                    let s = Rodas5p::solve(&case.facade_problem, case.t_span, &case.y0, &opts);
                    seq_ms = seq_ms.min(t0.elapsed().as_secs_f64() * 1e3);
                    seq_sol_opt = Some(s);
                }
            }
            let seq_res = seq_sol_opt.unwrap();
            let fast_res = fast_sol_opt.unwrap();
            let seq_ok = seq_res.as_ref().is_ok_and(|s| s.is_success());
            let fast_ok = fast_res.as_ref().is_ok_and(|s| s.is_success());
            let (seq_err, seq_att, seq_ir) = match &seq_res {
                Ok(s) if s.is_success() => {
                    let g = eval_solution_grid(s, &case.t_grid);
                    (
                        grid_rel_err(&g, &ref_grid),
                        s.stats.attempts,
                        work_ir(&WorkCounters::from(&s.stats.counters), case.n),
                    )
                }
                _ => (f64::NAN, 0, 0),
            };
            let (fast_err, fast_att, fast_ir) = match &fast_res {
                Ok(s) if s.is_success() => {
                    let g = eval_solution_grid(s, &case.t_grid);
                    (
                        grid_rel_err(&g, &ref_grid),
                        s.stats.attempts,
                        work_ir(&WorkCounters::from(&s.stats.counters), case.n),
                    )
                }
                _ => (f64::NAN, 0, 0),
            };
            if (rtol - 1.0e-6).abs() < 1.0e-12 && seq_ok {
                seq_err_by_key.push((case.id.clone(), rtol, seq_err));
            }
            write_row(&json!({
                "record": "confirmatory_cell",
                "case": case.id,
                "n": case.n,
                "rtol": rtol,
                "atol": atol,
                "seq_ok": seq_ok,
                "fast_ok": fast_ok,
                "seq_err": seq_err,
                "fast_err": fast_err,
                "seq_attempts": seq_att,
                "fast_attempts": fast_att,
                "seq_wall_ms": seq_ms,
                "fast_wall_ms": fast_ms,
                "seq_work_ir": seq_ir as u64,
                "fast_work_ir": fast_ir as u64
            }));
        }
    }

    // 4. G-MF-5: prewarmed hot-loop allocations across admissible pre-fold cases (including n=256!)
    for case in cases.iter().filter(|c| !c.is_impasse) {
        write_row(&measure_hotloop_alloc(case));
    }

    // 5. G-MF-6: default_path_golden shadow harness on the 9 declared mass keys
    for rec in run_g_mf_6_shadow_golden() {
        write_row(&rec);
    }

    // 6. G-MF-7: refusal parity (events, interior enforce, JVP-only)
    for rec in run_g_mf_7_refusal_parity() {
        write_row(&rec);
    }

    // 7. G-MF-9: isolated test-only mutation power checks
    // Mutation 1: stage_mass_term_removed (omits M from stage RHS)
    let mut m1_failing = 0usize;
    let mut m1_checked = 0usize;
    for (cid, rtol, seq_err) in &seq_err_by_key {
        let case = cases.iter().find(|c| &c.id == cid).unwrap();
        let ref_grid: Vec<Vec<f64>> = refs_doc["references"][cid]["y_grid"]
            .as_array()
            .unwrap()
            .iter()
            .map(parse_f64_vec)
            .collect();
        let atol = (1.0e-12_f64).max(1.0e-2 * rtol);
        let adaptive = AdaptiveStepConfig {
            rtol: *rtol,
            atol,
            initial_step: 1.0e-3,
            max_attempts: 200_000,
            ..AdaptiveStepConfig::default()
        };
        let atol_vec = vec![atol; case.n];
        let mutant = MutantNoStageMass(MassDenseLuClient::new(case.n, &case.mass).unwrap());
        let res = integrate_rodas5p_fast_client_dense_observed_with_interior(
            &case.driver_problem_no_mass,
            Box::new(mutant),
            case.t_span,
            &case.y0,
            &adaptive,
            &atol_vec,
            FastInteriorControl::WFilteredEnforce,
        );
        m1_checked += 1;
        let fails = match res {
            Ok(d) if d.fast.observed.success => {
                let mut g = Vec::with_capacity(case.t_grid.len());
                for &t in &case.t_grid {
                    let mut buf = vec![0.0; case.n];
                    d.segments.evaluate_into(t, &mut buf).unwrap();
                    g.push(buf);
                }
                let mut_err = grid_rel_err(&g, &ref_grid);
                let ratio = mut_err.max(1.0e-15) / seq_err.max(1.0e-15);
                ratio > 1.25
            }
            _ => true,
        };
        if fails {
            m1_failing += 1;
        }
    }
    write_row(&json!({
        "record": "mutation_power",
        "mutation": "stage_mass_term_removed",
        "cells_checked": m1_checked,
        "cells_failing_g_mf_2": m1_failing
    }));

    // Mutation 2: interior_mass_defect_removed (omits M in midpoint interior defect (h/2)(M u' - f))
    let mut m2_failing = 0usize;
    let mut m2_checked = 0usize;
    let mut m2_max_wrms = 0.0_f64;
    for (cid, rtol, _seq_err) in &seq_err_by_key {
        let case = cases.iter().find(|c| &c.id == cid).unwrap();
        let atol = (1.0e-12_f64).max(1.0e-2 * rtol);
        let (breaks, wrms) = mutant_interior_mass_defect_breaks_cell(case, *rtol, atol);
        m2_checked += 1;
        if wrms.is_finite() {
            m2_max_wrms = m2_max_wrms.max(wrms);
        }
        if breaks {
            m2_failing += 1;
        }
    }
    write_row(&json!({
        "record": "mutation_power",
        "mutation": "interior_mass_defect_removed",
        "cells_checked": m2_checked,
        "cells_failing_g_mf_2": m2_failing,
        "max_finite_mutant_defect_wrms": m2_max_wrms
    }));

    out.flush().unwrap();
    println!("RL-N11 confirmatory runs written to {out_path}; run verdict_mass_gate.py next.");
}
