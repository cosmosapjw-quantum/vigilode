//! H23 E3 Transistor Amplifier 30-cell Public API + LegacyGuard + SequentialEnforce Probe.
//! Tests amp in {0.1, 0.4} x rtol in {1e-6, 1e-8, 1e-10, 1e-11, 1e-12} (atol = rtol * 1e-2)
//! across Rodas5p::solve, VigilODE::solve_mass_fast, Rodas5p::solve_row_scaled,
//! LegacyGuard (MassSafetyMode::LegacyGuard), and SequentialEnforce (InteriorError::Enforce),
//! plus post-failure factor invalidation verification on E3.

use std::f64::consts::PI;
use std::sync::Arc;
use std::time::Instant;

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::{MassDenseLuClient, MassSafetyMode};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastInteriorControl, OdeProblem, StageLinearSystem,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
};
use serde_json::{Value, json};
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p, Status, VigilODE};

const E3_UB: f64 = 6.0;
const E3_UF: f64 = 0.026;
const E3_ALPHA: f64 = 0.99;
const E3_BETA: f64 = 1.0e-6;
const E3_R0: f64 = 1000.0;
const E3_RK: f64 = 9000.0;

fn e3_mass_vec() -> Vec<f64> {
    let mut m = vec![0.0; 64];
    let (c1, c2, c3, c4, c5) = (1e-6, 2e-6, 3e-6, 4e-6, 5e-6);
    m[0] = -c1;
    m[1] = c1;
    m[8] = c1;
    m[9] = -c1;
    m[2 * 8 + 2] = -c2;
    m[3 * 8 + 3] = -c3;
    m[3 * 8 + 4] = c3;
    m[4 * 8 + 3] = c3;
    m[4 * 8 + 4] = -c3;
    m[5 * 8 + 5] = -c4;
    m[6 * 8 + 6] = -c5;
    m[6 * 8 + 7] = c5;
    m[7 * 8 + 6] = c5;
    m[7 * 8 + 7] = -c5;
    m
}

fn e3_rhs_eval(amp: f64, t: f64, y: &[f64], dy: &mut [f64]) {
    let ue = amp * (200.0 * PI * t).sin();
    let g1 = E3_BETA * ((y[1] - y[2]) / E3_UF).exp_m1();
    let g2 = E3_BETA * ((y[4] - y[5]) / E3_UF).exp_m1();
    dy[0] = (y[0] - ue) / E3_R0;
    dy[1] = y[1] / E3_RK + (y[1] - E3_UB) / E3_RK + (1.0 - E3_ALPHA) * g1;
    dy[2] = y[2] / E3_RK - g1;
    dy[3] = (y[3] - E3_UB) / E3_RK + E3_ALPHA * g1;
    dy[4] = y[4] / E3_RK + (y[4] - E3_UB) / E3_RK + (1.0 - E3_ALPHA) * g2;
    dy[5] = y[5] / E3_RK - g2;
    dy[6] = (y[6] - E3_UB) / E3_RK + E3_ALPHA * g2;
    dy[7] = y[7] / E3_RK;
}

fn e3_jac_eval(y: &[f64], out: &mut [f64]) {
    out.fill(0.0);
    let dg1 = (E3_BETA / E3_UF) * ((y[1] - y[2]) / E3_UF).exp();
    let dg2 = (E3_BETA / E3_UF) * ((y[4] - y[5]) / E3_UF).exp();
    out[0] = 1.0 / E3_R0;
    out[8 + 1] = 2.0 / E3_RK + (1.0 - E3_ALPHA) * dg1;
    out[8 + 2] = -(1.0 - E3_ALPHA) * dg1;
    out[2 * 8 + 1] = -dg1;
    out[2 * 8 + 2] = 1.0 / E3_RK + dg1;
    out[3 * 8 + 1] = E3_ALPHA * dg1;
    out[3 * 8 + 2] = -E3_ALPHA * dg1;
    out[3 * 8 + 3] = 1.0 / E3_RK;
    out[4 * 8 + 4] = 2.0 / E3_RK + (1.0 - E3_ALPHA) * dg2;
    out[4 * 8 + 5] = -(1.0 - E3_ALPHA) * dg2;
    out[5 * 8 + 4] = -dg2;
    out[5 * 8 + 5] = 1.0 / E3_RK + dg2;
    out[6 * 8 + 4] = E3_ALPHA * dg2;
    out[6 * 8 + 5] = -E3_ALPHA * dg2;
    out[6 * 8 + 6] = 1.0 / E3_RK;
    out[7 * 8 + 7] = 1.0 / E3_RK;
}

fn e3_alg_residuals(amp: f64, t: f64, y: &[f64]) -> (f64, f64, [f64; 3]) {
    let mut f = [0.0_f64; 8];
    e3_rhs_eval(amp, t, y, &mut f);
    let g1 = (f[0] + f[1]).abs();
    let g2 = (f[3] + f[4]).abs();
    let g3 = (f[6] + f[7]).abs();
    let max_raw = g1.max(g2).max(g3);
    let max_volt = (g1 * E3_R0).max(g2 * E3_RK).max(g3 * E3_RK);
    (max_raw, max_volt, [g1, g2, g3])
}

fn build_e3_problem(amp: f64) -> (Problem, Vec<f64>) {
    let prob = Problem::new(8, move |t, y, dy| {
        e3_rhs_eval(amp, t, y, dy);
        Ok(())
    })
    .mass(e3_mass_vec())
    .jacobian(Jacobian::dense(move |_t, y, out| {
        e3_jac_eval(y, out);
        Ok(())
    }));
    (prob, vec![0.0, 3.0, 3.0, 6.0, 3.0, 3.0, 6.0, 0.0])
}

fn build_e3_ode_no_mass(amp: f64) -> OdeProblem {
    OdeProblem::new(
        format!("e3_legacy_amp_{amp}"),
        8,
        Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| {
            e3_rhs_eval(amp, t, y, out);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
            let mut j = DenseMatrix::zeros(8, 8);
            e3_jac_eval(y, j.as_mut_slice());
            Ok(j)
        })),
        None,
        None,
        false,
        None,
        None,
    )
    .unwrap()
}

fn t_eval_grid() -> Vec<f64> {
    (0..=11).map(|k| (k as f64) * 0.2 / 11.0).collect()
}

fn status_name(s: &Status) -> String {
    format!("{s:?}")
}

fn y_bits_hex(y: &[f64]) -> Vec<String> {
    y.iter().map(|v| format!("{:016x}", v.to_bits())).collect()
}

fn eval_dense_grid(
    amp: f64,
    t_grid: &[f64],
    mut eval_fn: impl FnMut(f64) -> Result<Vec<f64>, String>,
) -> (Vec<Option<Vec<f64>>>, f64, f64, bool) {
    let mut states = Vec::with_capacity(t_grid.len());
    let mut max_raw = 0.0_f64;
    let mut max_volt = 0.0_f64;
    let mut all_ok = true;
    for &t in t_grid {
        match eval_fn(t) {
            Ok(y) if y.len() == 8 && y.iter().all(|v| v.is_finite()) => {
                let (raw, volt, _) = e3_alg_residuals(amp, t, &y);
                max_raw = max_raw.max(raw);
                max_volt = max_volt.max(volt);
                states.push(Some(y));
            }
            _ => {
                all_ok = false;
                states.push(None);
            }
        }
    }
    (states, max_raw, max_volt, all_ok)
}

fn main() {
    let t_grid = t_eval_grid();
    let amps = [0.1_f64, 0.4_f64];
    let rtols = [1e-6_f64, 1e-8, 1e-10, 1e-11, 1e-12];
    let mut rows: Vec<Value> = Vec::new();

    for &amp in &amps {
        for &rtol in &rtols {
            let atol = rtol * 1e-2;
            let (prob, y0) = build_e3_problem(amp);
            let opts = Options {
                h0: 1e-3,
                rtol,
                atol: Atol::Scalar(atol),
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                max_steps: 200_000,
                ..Options::default()
            };

            // 3 public APIs
            for api in [
                "Rodas5p::solve",
                "VigilODE::solve_mass_fast",
                "Rodas5p::solve_row_scaled",
            ] {
                let t0 = Instant::now();
                let res = match api {
                    "Rodas5p::solve" => Rodas5p::solve(&prob, (0.0, 0.2), &y0, &opts),
                    "VigilODE::solve_mass_fast" => {
                        VigilODE::solve_mass_fast(&prob, (0.0, 0.2), &y0, &opts)
                    }
                    "Rodas5p::solve_row_scaled" => {
                        Rodas5p::solve_row_scaled(&prob, (0.0, 0.2), &y0, &opts)
                    }
                    _ => unreachable!(),
                };
                let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
                match res {
                    Ok(sol) => {
                        let t_end = sol.t.last().copied().unwrap_or(f64::NAN);
                        let y_end = sol.y.last().cloned().unwrap_or_default();
                        let (end_raw, end_volt, end_g) = if y_end.len() == 8 {
                            e3_alg_residuals(amp, t_end, &y_end)
                        } else {
                            (f64::NAN, f64::NAN, [f64::NAN; 3])
                        };
                        let (dense_states, dense_max_raw, dense_max_volt, dense_all_ok) =
                            if sol.status == Status::Success {
                                eval_dense_grid(amp, &t_grid, |tq| {
                                    sol.at(tq).ok_or_else(|| format!("at({tq}) returned None"))
                                })
                            } else {
                                (vec![None; t_grid.len()], f64::NAN, f64::NAN, false)
                            };
                        rows.push(json!({
                            "kind": "public_api",
                            "amp": amp,
                            "rtol": rtol,
                            "atol": atol,
                            "api": api,
                            "status": status_name(&sol.status),
                            "is_success": sol.status == Status::Success,
                            "driver_id": sol.stats.route.driver_id,
                            "entry_point": sol.stats.route.entry_point,
                            "t_end": t_end,
                            "y_end": y_end,
                            "y_end_bits": y_bits_hex(&y_end),
                            "end_alg_raw_amp": end_raw,
                            "end_alg_scaled_volt": end_volt,
                            "end_alg_g123": end_g,
                            "dense_all_ok": dense_all_ok,
                            "dense_max_alg_raw_amp": dense_max_raw,
                            "dense_max_alg_scaled_volt": dense_max_volt,
                            "dense_states": dense_states,
                            "accepted_steps": sol.stats.accepted_steps,
                            "rejected_steps": sol.stats.rejected_steps,
                            "linear_solve_failures": sol.stats.counters.linear_solve_failures,
                            "nonfinite_step_failures": sol.stats.counters.nonfinite_step_failures,
                            "rhs_calls": sol.stats.counters.rhs_calls,
                            "jacobian_builds": sol.stats.counters.jacobian_builds,
                            "direct_factorizations": sol.stats.counters.direct_factorizations,
                            "wall_ms": wall_ms,
                        }));
                    }
                    Err(e) => {
                        rows.push(json!({
                            "kind": "public_api",
                            "amp": amp,
                            "rtol": rtol,
                            "atol": atol,
                            "api": api,
                            "status": format!("Err({e:?})"),
                            "is_success": false,
                            "wall_ms": wall_ms,
                        }));
                    }
                }
            }

            // Comparator 4: LegacyGuard (MassSafetyMode::LegacyGuard)
            {
                let ode = build_e3_ode_no_mass(amp);
                let client = MassDenseLuClient::with_safety_mode(
                    8,
                    &e3_mass_vec(),
                    MassSafetyMode::LegacyGuard,
                )
                .unwrap();
                let cfg = AdaptiveStepConfig {
                    atol,
                    rtol,
                    initial_step: 1e-3,
                    max_attempts: 200_000,
                    ..AdaptiveStepConfig::default()
                };
                let t0 = Instant::now();
                let res = integrate_rodas5p_fast_client_dense_observed_with_interior(
                    &ode,
                    Box::new(client),
                    (0.0, 0.2),
                    &y0,
                    &cfg,
                    &[],
                    FastInteriorControl::WFilteredEnforce,
                );
                let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
                match res {
                    Ok(out) => {
                        let ok = out.partial.is_none();
                        let t_end = out.fast.observed.t.last().copied().unwrap_or(f64::NAN);
                        let y_end = out.fast.observed.y.last().cloned().unwrap_or_default();
                        let (end_raw, end_volt, end_g) = if y_end.len() == 8 {
                            e3_alg_residuals(amp, t_end, &y_end)
                        } else {
                            (f64::NAN, f64::NAN, [f64::NAN; 3])
                        };
                        let (dense_states, dense_max_raw, dense_max_volt, dense_all_ok) = if ok {
                            eval_dense_grid(amp, &t_grid, |tq| {
                                let mut buf = vec![0.0; 8];
                                out.segments
                                    .evaluate_into(tq, &mut buf)
                                    .map(|_| buf)
                                    .map_err(|e| format!("{e:?}"))
                            })
                        } else {
                            (vec![None; t_grid.len()], f64::NAN, f64::NAN, false)
                        };
                        rows.push(json!({
                            "kind": "comparator",
                            "amp": amp,
                            "rtol": rtol,
                            "atol": atol,
                            "api": "LegacyGuard",
                            "status": if ok { "Success" } else { "Partial" },
                            "is_success": ok,
                            "driver_id": out.fast.driver,
                            "t_end": t_end,
                            "y_end": y_end,
                            "y_end_bits": y_bits_hex(&y_end),
                            "end_alg_raw_amp": end_raw,
                            "end_alg_scaled_volt": end_volt,
                            "end_alg_g123": end_g,
                            "dense_all_ok": dense_all_ok,
                            "dense_max_alg_raw_amp": dense_max_raw,
                            "dense_max_alg_scaled_volt": dense_max_volt,
                            "dense_states": dense_states,
                            "accepted_steps": out.fast.observed.counters.accepted_steps,
                            "rejected_steps": out.fast.observed.counters.rejected_steps,
                            "linear_solve_failures": out.fast.observed.counters.linear_solve_failures,
                            "nonfinite_step_failures": out.fast.observed.counters.nonfinite_step_failures,
                            "rhs_calls": out.fast.observed.counters.rhs_calls,
                            "jacobian_builds": out.fast.observed.counters.jacobian_builds,
                            "direct_factorizations": out.fast.observed.counters.direct_factorizations,
                            "wall_ms": wall_ms,
                        }));
                    }
                    Err(e) => {
                        rows.push(json!({
                            "kind": "comparator",
                            "amp": amp,
                            "rtol": rtol,
                            "atol": atol,
                            "api": "LegacyGuard",
                            "status": format!("Err({e:?})"),
                            "is_success": false,
                            "wall_ms": wall_ms,
                        }));
                    }
                }
            }

            // Comparator 5: SequentialEnforce (protected sequential dense v2)
            {
                let seq_opts = Options {
                    interior_error: InteriorError::Enforce,
                    ..opts.clone()
                };
                let t0 = Instant::now();
                let res = Rodas5p::solve(&prob, (0.0, 0.2), &y0, &seq_opts);
                let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
                match res {
                    Ok(sol) => {
                        let t_end = sol.t.last().copied().unwrap_or(f64::NAN);
                        let y_end = sol.y.last().cloned().unwrap_or_default();
                        let (end_raw, end_volt, end_g) = if y_end.len() == 8 {
                            e3_alg_residuals(amp, t_end, &y_end)
                        } else {
                            (f64::NAN, f64::NAN, [f64::NAN; 3])
                        };
                        let (dense_states, dense_max_raw, dense_max_volt, dense_all_ok) =
                            if sol.status == Status::Success {
                                eval_dense_grid(amp, &t_grid, |tq| {
                                    sol.at(tq).ok_or_else(|| format!("at({tq}) returned None"))
                                })
                            } else {
                                (vec![None; t_grid.len()], f64::NAN, f64::NAN, false)
                            };
                        rows.push(json!({
                            "kind": "comparator",
                            "amp": amp,
                            "rtol": rtol,
                            "atol": atol,
                            "api": "SequentialEnforce",
                            "status": status_name(&sol.status),
                            "is_success": sol.status == Status::Success,
                            "driver_id": sol.stats.route.driver_id,
                            "entry_point": sol.stats.route.entry_point,
                            "t_end": t_end,
                            "y_end": y_end,
                            "y_end_bits": y_bits_hex(&y_end),
                            "end_alg_raw_amp": end_raw,
                            "end_alg_scaled_volt": end_volt,
                            "end_alg_g123": end_g,
                            "dense_all_ok": dense_all_ok,
                            "dense_max_alg_raw_amp": dense_max_raw,
                            "dense_max_alg_scaled_volt": dense_max_volt,
                            "dense_states": dense_states,
                            "accepted_steps": sol.stats.accepted_steps,
                            "rejected_steps": sol.stats.rejected_steps,
                            "linear_solve_failures": sol.stats.counters.linear_solve_failures,
                            "nonfinite_step_failures": sol.stats.counters.nonfinite_step_failures,
                            "rhs_calls": sol.stats.counters.rhs_calls,
                            "jacobian_builds": sol.stats.counters.jacobian_builds,
                            "direct_factorizations": sol.stats.counters.direct_factorizations,
                            "wall_ms": wall_ms,
                        }));
                    }
                    Err(e) => {
                        rows.push(json!({
                            "kind": "comparator",
                            "amp": amp,
                            "rtol": rtol,
                            "atol": atol,
                            "api": "SequentialEnforce",
                            "status": format!("Err({e:?})"),
                            "is_success": false,
                            "wall_ms": wall_ms,
                        }));
                    }
                }
            }
        }
    }

    // Post-failure factor invalidation verification on E3 MassDenseLuClient
    let mut invalidation_ok = false;
    {
        let ode = build_e3_ode_no_mass(0.4);
        let y0 = [0.0, 3.0, 3.0, 6.0, 3.0, 3.0, 6.0, 0.0];
        let mut client = MassDenseLuClient::new(8, &e3_mass_vec()).unwrap();
        let mut wc = WorkCounters::default();
        client.configure_step_scales(1e-10, &[], 1e-8, &y0);
        client.linearize(&ode, 0.0, &y0, &mut wc).unwrap();
        client.factor(1.0 / (1e-3 * 0.25), &mut wc).unwrap();
        let mut rhs = [1e-4; 8];
        let s1 = client.solve_in_place(&mut rhs, &mut wc).is_ok();
        // Induce failure via infinite inv_h_gamma (or NaN) -> must invalidate prior valid factor!
        let bad_fac = client.factor(f64::INFINITY, &mut wc).is_err();
        let mut rhs2 = [1e-4; 8];
        let stale_refused = client.solve_in_place(&mut rhs2, &mut wc).is_err();
        // Recover on clean refactor
        let rec_fac = client.factor(1.0 / (1e-3 * 0.25), &mut wc).is_ok();
        let mut rhs3 = [1e-4; 8];
        let rec_solve = client.solve_in_place(&mut rhs3, &mut wc).is_ok();
        invalidation_ok = s1 && bad_fac && stale_refused && rec_fac && rec_solve;
    }

    let doc = json!({
        "schema": "vigilode.continuation.h23_e3_raw.v1",
        "t_eval": t_grid,
        "public_api_cell_count": rows.iter().filter(|r| r["kind"] == "public_api").count(),
        "comparator_cell_count": rows.iter().filter(|r| r["kind"] == "comparator").count(),
        "post_failure_factor_invalidation_verified": invalidation_ok,
        "cells": rows,
    });
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
}
