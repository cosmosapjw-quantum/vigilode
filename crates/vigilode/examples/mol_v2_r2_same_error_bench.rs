//! Paired AB/BA same-PDE-error full-cost benchmark comparing shipped radius-1 MOL operators
//! against opt-in radius-2 fourth-order SBP / FV4 operators (`mol::v2_r2`).
//!
//! Usage:
//! `cargo run --profile measurement -p vigilode --example mol_v2_r2_same_error_bench -- --out path.json`

use std::env;
use std::f64::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use rodas5p_core::Preconditioner;
use rodas5p_integrators::mol::v2_r2::{
    AllenCahn4Sbp, CartesianLaplacian4Sbp, GrayScott4Sbp, LineLowOrderSpdPreconditioner,
    LinePentadiagonalPreconditioner, MolLineStagePreconditioner, SphereLaplacian4Fv,
    WeightedCgWorkspace,
};
use rodas5p_integrators::mol::{
    self, AllenCahn, Boundary, CartesianGrid, CartesianLaplacian, GrayScott, MolOperator,
    SphereGrid, SphereLaplacian,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OutputSchedule,
    RoutingOptions, integrate_rodas5p_mf_fast_observed_preconditioned,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};
use serde_json::{Value, json};
use vigilode::spatial::autonomous_mol_problem;
use vigilode::{Atol, Options, SolverStrategy, VigilODE, VigilodeOptions};

fn neumaier(values: impl Iterator<Item = f64>) -> f64 {
    let (mut sum, mut c) = (0.0f64, 0.0f64);
    for v in values {
        let t = sum + v;
        if sum.abs() >= v.abs() {
            c += (sum - t) + v;
        } else {
            c += (v - t) + sum;
        }
        sum = t;
    }
    sum + c
}

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0f64, |m, x| m.max(x.abs()))
}

fn rel_max_err(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .fold(0.0f64, |m, (x, y)| m.max((x - y).abs()))
        / max_abs(b).max(1e-30)
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(|a, b| a.total_cmp(b));
    let n = xs.len();
    if n == 0 {
        0.0
    } else if !n.is_multiple_of(2) {
        xs[n / 2]
    } else {
        0.5 * (xs[n / 2 - 1] + xs[n / 2])
    }
}

/// Runs `reps` paired AB/BA rounds (`2 * reps` observations per arm) after one warmup each.
fn paired_ab_ba_ms<A, B>(
    reps: usize,
    mut run_a: impl FnMut() -> A,
    mut run_b: impl FnMut() -> B,
) -> (A, B, Vec<f64>, Vec<f64>, f64, f64) {
    let _ = run_a();
    let _ = run_b();
    let mut times_a = Vec::with_capacity(2 * reps);
    let mut times_b = Vec::with_capacity(2 * reps);
    let mut last_a = None;
    let mut last_b = None;
    for _ in 0..reps {
        let t0 = Instant::now();
        let _ = run_a();
        times_a.push(t0.elapsed().as_secs_f64() * 1e3);

        let t1 = Instant::now();
        let _ = run_b();
        times_b.push(t1.elapsed().as_secs_f64() * 1e3);

        let t2 = Instant::now();
        last_b = Some(run_b());
        times_b.push(t2.elapsed().as_secs_f64() * 1e3);

        let t3 = Instant::now();
        last_a = Some(run_a());
        times_a.push(t3.elapsed().as_secs_f64() * 1e3);
    }
    let med_a = median(times_a.clone());
    let med_b = median(times_b.clone());
    (
        last_a.expect("reps >= 1"),
        last_b.expect("reps >= 1"),
        times_a,
        times_b,
        med_a,
        med_b,
    )
}

fn cart_factor(b: Boundary, x: f64, l: f64) -> (f64, f64) {
    match b {
        Boundary::Periodic => {
            let k = 2.0 * PI / l;
            let (s, c) = (k * x).sin_cos();
            let g = s.exp();
            (g, k * k * (c * c - s) * g)
        }
        Boundary::NeumannZero => {
            let k = PI / l;
            let (s, c) = (k * x).sin_cos();
            let g = c.exp();
            (g, k * k * (s * s - c) * g)
        }
        Boundary::DirichletZero => {
            let k = PI / l;
            let (s, c) = (k * x).sin_cos();
            let e = (x / l).exp();
            (s * e, e * (-k * k * s + 2.0 * k * c / l + s / (l * l)))
        }
    }
}

fn cart_manufactured(grid: &CartesianGrid, diffusivity: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let dims = grid.dims();
    let mut u = vec![0.0; grid.count()];
    let mut lap = vec![0.0; grid.count()];
    for cell in 0..grid.count() {
        let x = grid.centre(cell);
        let parts: Vec<(f64, f64)> = (0..dims)
            .map(|a| cart_factor(grid.boundaries()[a], x[a], grid.lengths()[a]))
            .collect();
        u[cell] = parts.iter().map(|p| p.0).product();
        lap[cell] = (0..dims)
            .map(|a| {
                let others: f64 = (0..dims).filter(|&b| b != a).map(|b| parts[b].0).product();
                diffusivity[a] * parts[a].1 * others
            })
            .sum();
    }
    (u, lap)
}

// =============================================================================
// Case 1: 3D Anisotropic Box [P, N, D] Helmholtz (WeightedCgWorkspace)
// =============================================================================

struct HelmholtzArmMetrics {
    pde_rel_err: f64,
    iterations: usize,
    matvecs: usize,
    preconditioner_apps: usize,
    true_relative_residual: f64,
}

fn solve_helmholtz_box(
    op: &dyn MolOperator,
    u_exact: &[f64],
    rhs: &[f64],
    pc: Option<&dyn Preconditioner>,
) -> HelmholtzArmMetrics {
    let mut ws = WeightedCgWorkspace::for_operator(op).unwrap();
    let mut x = vec![0.0; op.dimension()];
    let rep = ws
        .solve(
            op,
            1.0,
            rhs,
            &mut x,
            rodas5p_integrators::mol::v2_r2::WeightedCgOptions::new(1e-12, 20_000),
            pc,
        )
        .unwrap();
    assert!(rep.converged, "Helmholtz CG did not converge: {rep:?}");
    HelmholtzArmMetrics {
        pde_rel_err: rel_max_err(&x, u_exact),
        iterations: rep.iterations,
        matvecs: rep.matvecs,
        preconditioner_apps: rep.preconditioner_apps,
        true_relative_residual: rep.true_relative_residual,
    }
}

fn find_box_m_for_target(r2: bool, target: f64) -> (usize, f64) {
    let lengths = [1.0, 2.0, 0.5];
    let diff = [1.0, 0.5, 0.1];
    let bcs = [
        Boundary::Periodic,
        Boundary::NeumannZero,
        Boundary::DirichletZero,
    ];
    for m in [8usize, 12, 16, 20, 24, 32, 48, 64] {
        let grid = CartesianGrid::new(&[m, m, m / 2], &lengths, &bcs).unwrap();
        let (u, lap) = cart_manufactured(&grid, &diff);
        let rhs: Vec<f64> = u.iter().zip(&lap).map(|(a, b)| a - b).collect();
        let err = if r2 {
            let op = CartesianLaplacian4Sbp::new(grid, &diff).unwrap();
            let mut pc = LinePentadiagonalPreconditioner::new(op.structure(), 0).unwrap();
            pc.update(&op, 0.0, &vec![0.0; op.dimension()], 1.0)
                .unwrap();
            solve_helmholtz_box(&op, &u, &rhs, Some(&pc)).pde_rel_err
        } else {
            let op = CartesianLaplacian::new(grid, &diff).unwrap();
            let mut pc = LinePentadiagonalPreconditioner::new(op.structure(), 0).unwrap();
            pc.update(&op, 0.0, &vec![0.0; op.dimension()], 1.0)
                .unwrap();
            solve_helmholtz_box(&op, &u, &rhs, Some(&pc)).pde_rel_err
        };
        if err <= target {
            return (m, err);
        }
    }
    (64, f64::NAN)
}

fn bench_case1_box_helmholtz(reps: usize) -> Value {
    let lengths = [1.0, 2.0, 0.5];
    let diff = [1.0, 0.5, 0.1];
    let bcs = [
        Boundary::Periodic,
        Boundary::NeumannZero,
        Boundary::DirichletZero,
    ];
    let mut target_rows = Vec::new();

    for target in [5.0e-3, 5.0e-4] {
        let (m_r1, _) = find_box_m_for_target(false, target);
        let (m_r2, _) = find_box_m_for_target(true, target);

        let g1 = CartesianGrid::new(&[m_r1, m_r1, m_r1 / 2], &lengths, &bcs).unwrap();
        let op1 = CartesianLaplacian::new(g1.clone(), &diff).unwrap();
        let (u1, lap1) = cart_manufactured(&g1, &diff);
        let rhs1: Vec<f64> = u1.iter().zip(&lap1).map(|(a, b)| a - b).collect();

        let g2 = CartesianGrid::new(&[m_r2, m_r2, m_r2 / 2], &lengths, &bcs).unwrap();
        let op2 = CartesianLaplacian4Sbp::new(g2.clone(), &diff).unwrap();
        let (u2, lap2) = cart_manufactured(&g2, &diff);
        let rhs2: Vec<f64> = u2.iter().zip(&lap2).map(|(a, b)| a - b).collect();

        let mut variants = Vec::new();
        for variant in [
            "unpreconditioned",
            "line_low_order_spd",
            "line_pentadiagonal",
        ] {
            let mut low1 = LineLowOrderSpdPreconditioner::for_cartesian(
                &g1,
                &diff,
                0,
                rodas5p_integrators::mol::v2_r2::DirichletSmallNPolicy::FallbackUniformWPoly,
            )
            .unwrap();
            let mut low2 = LineLowOrderSpdPreconditioner::for_cartesian_op(&op2, 0).unwrap();
            let mut p1 = LinePentadiagonalPreconditioner::new(op1.structure(), 0).unwrap();
            let mut p2 = LinePentadiagonalPreconditioner::new(op2.structure(), 0).unwrap();
            let z1 = vec![0.0; op1.dimension()];
            let z2 = vec![0.0; op2.dimension()];

            let (m1, m2, t1, t2, med1, med2) = paired_ab_ba_ms(
                reps,
                || match variant {
                    "unpreconditioned" => solve_helmholtz_box(&op1, &u1, &rhs1, None),
                    "line_low_order_spd" => {
                        low1.update(1.0).unwrap();
                        solve_helmholtz_box(&op1, &u1, &rhs1, Some(&low1))
                    }
                    _ => {
                        p1.update(&op1, 0.0, &z1, 1.0).unwrap();
                        solve_helmholtz_box(&op1, &u1, &rhs1, Some(&p1))
                    }
                },
                || match variant {
                    "unpreconditioned" => solve_helmholtz_box(&op2, &u2, &rhs2, None),
                    "line_low_order_spd" => {
                        low2.update(1.0).unwrap();
                        solve_helmholtz_box(&op2, &u2, &rhs2, Some(&low2))
                    }
                    _ => {
                        p2.update(&op2, 0.0, &z2, 1.0).unwrap();
                        solve_helmholtz_box(&op2, &u2, &rhs2, Some(&p2))
                    }
                },
            );

            variants.push(json!({
                "preconditioner": variant,
                "r1": {
                    "cells": g1.cells(),
                    "unknowns": op1.dimension(),
                    "pde_rel_err": m1.pde_rel_err,
                    "iterations": m1.iterations,
                    "matvecs": m1.matvecs,
                    "preconditioner_apps": m1.preconditioner_apps,
                    "true_relative_residual": m1.true_relative_residual,
                    "raw_ms": t1,
                    "median_ms": med1,
                },
                "r2": {
                    "cells": g2.cells(),
                    "unknowns": op2.dimension(),
                    "pde_rel_err": m2.pde_rel_err,
                    "iterations": m2.iterations,
                    "matvecs": m2.matvecs,
                    "preconditioner_apps": m2.preconditioner_apps,
                    "true_relative_residual": m2.true_relative_residual,
                    "raw_ms": t2,
                    "median_ms": med2,
                },
                "speedup_r1_over_r2": med1 / med2,
                "unknown_reduction_r1_over_r2": op1.dimension() as f64 / op2.dimension() as f64,
            }));
        }

        target_rows.push(json!({
            "pde_error_target": target,
            "r1_m": m_r1,
            "r2_m": m_r2,
            "variants": variants,
        }));
    }

    json!({
        "case": "3D_anisotropic_box_PND_Helmholtz",
        "lengths": lengths,
        "diffusivity": diff,
        "targets": target_rows,
    })
}

// =============================================================================
// Case 2: 2D Allen-Cahn & 2D Gray-Scott time-evolution IVP (MF Fast + VigilODE)
// =============================================================================

struct OdeRunMetrics {
    y_final: Vec<f64>,
    accepted_steps: usize,
    rhs_calls: u64,
    jvp_calls: u64,
    linear_iterations: u64,
    preconditioner_preps: u64,
    preconditioner_apps: u64,
}

fn run_mf_unprec(
    op: Arc<dyn MolOperator>,
    y0: &[f64],
    t_end: f64,
    rtol: f64,
    atol: f64,
) -> OdeRunMetrics {
    let ode = mol::ode_problem(op).unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: 1e-2,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, t_end]).unwrap();
    let linear = RoutingOptions::default().matrix_free;
    let res = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &ode,
        (0.0, t_end),
        y0,
        &linear,
        &adaptive,
        &schedule,
        MfStageSolvePolicy::ColumnTestedDoubling,
        false,
    )
    .unwrap();
    assert!(res.observed.success, "unpreconditioned MF RODAS5P failed");
    OdeRunMetrics {
        y_final: res.observed.y.last().unwrap().clone(),
        accepted_steps: res.accepted_steps,
        rhs_calls: res.observed.counters.rhs_calls,
        jvp_calls: res.observed.counters.jvp_calls,
        linear_iterations: res.observed.counters.linear_iterations,
        preconditioner_preps: 0,
        preconditioner_apps: 0,
    }
}

fn run_mf_precond(
    op: Arc<dyn MolOperator>,
    y0: &[f64],
    t_end: f64,
    rtol: f64,
    atol: f64,
    pc: Box<dyn rodas5p_integrators::StagePreconditioner>,
) -> OdeRunMetrics {
    let ode = mol::ode_problem(op).unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: 1e-2,
        max_attempts: 10_000,
        ..AdaptiveStepConfig::default()
    };
    let schedule = OutputSchedule::new(vec![0.0, t_end]).unwrap();
    let linear = RoutingOptions::default().matrix_free;
    let res = integrate_rodas5p_mf_fast_observed_preconditioned(
        &ode,
        (0.0, t_end),
        y0,
        &adaptive,
        &schedule,
        MfPreconditionedOptions {
            linear,
            policy: MfStageSolvePolicy::ColumnTestedDoubling,
            preconditioner: pc,
        },
    )
    .unwrap();
    assert!(
        res.result.observed.success,
        "preconditioned MF RODAS5P failed"
    );
    OdeRunMetrics {
        y_final: res.result.observed.y.last().unwrap().clone(),
        accepted_steps: res.result.accepted_steps,
        rhs_calls: res.result.observed.counters.rhs_calls,
        jvp_calls: res.result.observed.counters.jvp_calls,
        linear_iterations: res.result.observed.counters.linear_iterations,
        preconditioner_preps: res.work.preparations,
        preconditioner_apps: res.work.applications,
    }
}

fn run_vigilode_solve(
    op: Arc<dyn MolOperator>,
    y0: &[f64],
    t_end: f64,
    rtol: f64,
    atol: f64,
) -> OdeRunMetrics {
    let prob = autonomous_mol_problem(op);
    let opts = VigilodeOptions::new(Options {
        rtol,
        atol: Atol::Scalar(atol),
        h0: 1e-2,
        max_steps: 10_000,
        ..Options::default()
    })
    .strategy(SolverStrategy::RobustStiff);
    let sol = VigilODE::solve(&prob, (0.0, t_end), y0, opts).unwrap();
    assert!(sol.success(), "VigilODE::solve failed: {:?}", sol.status);
    OdeRunMetrics {
        y_final: sol.final_state().unwrap().to_vec(),
        accepted_steps: sol.stats.accepted_steps,
        rhs_calls: sol.stats.counters.rhs_calls,
        jvp_calls: sol.stats.counters.jvp_calls,
        linear_iterations: sol.stats.counters.linear_iterations,
        preconditioner_preps: 0,
        preconditioner_apps: sol.stats.counters.preconditioner_apps,
    }
}

fn subsample_2d_exact_centres(
    fine: &[f64],
    n_fine: usize,
    n_coarse: usize,
    species: usize,
) -> Vec<f64> {
    let ratio = n_fine / n_coarse;
    assert_eq!(ratio * n_coarse, n_fine);
    assert!(
        !ratio.is_multiple_of(2),
        "odd refinement factor keeps cell centres exact"
    );
    let offset = ratio / 2;
    let mut out = vec![0.0; n_coarse * n_coarse * species];
    for j in 0..n_coarse {
        let fj = j * ratio + offset;
        for i in 0..n_coarse {
            let fi = i * ratio + offset;
            let c_cell = i + n_coarse * j;
            let f_cell = fi + n_fine * fj;
            out[species * c_cell..species * (c_cell + 1)]
                .copy_from_slice(&fine[species * f_cell..species * (f_cell + 1)]);
        }
    }
    out
}

fn allen_cahn_ic(grid: &CartesianGrid) -> Vec<f64> {
    (0..grid.count())
        .map(|cell| {
            let x = grid.centre(cell);
            0.4 * (2.0 * PI * x[0]).sin() * (2.0 * PI * x[1]).cos() + 0.25 * (2.0 * PI * x[0]).cos()
        })
        .collect()
}

fn gray_scott_ic(grid: &CartesianGrid) -> Vec<f64> {
    let mut y = vec![0.0; 2 * grid.count()];
    for cell in 0..grid.count() {
        let x = grid.centre(cell);
        let bump = 0.25 * (1.0 + (2.0 * PI * x[0]).cos()) * (1.0 + (2.0 * PI * x[1]).cos());
        y[2 * cell] = 1.0 - 0.35 * bump;
        y[2 * cell + 1] = 0.25 * bump + 0.05 * (1.0 + (2.0 * PI * x[0]).sin());
    }
    y
}

fn ode_metrics_json(m: &OdeRunMetrics, pde_err: f64, raw_ms: &[f64], med_ms: f64) -> Value {
    json!({
        "pde_rel_err": pde_err,
        "accepted_steps": m.accepted_steps,
        "rhs_calls": m.rhs_calls,
        "jvp_calls": m.jvp_calls,
        "linear_iterations": m.linear_iterations,
        "preconditioner_preps": m.preconditioner_preps,
        "preconditioner_apps": m.preconditioner_apps,
        "raw_ms": raw_ms,
        "median_ms": med_ms,
    })
}

fn bench_case2_reaction_ivps(reps: usize) -> Value {
    let n_ref = 72usize;
    let n_r1 = 24usize;
    let n_r2 = 8usize;
    let rtol = 1e-6;
    let atol = 1e-9;

    // 2a. Allen-Cahn 2D Periodic, D = 1e-2, t in [0, 0.2]
    let t_ac = 0.2;
    let d_ac = 1e-2;
    let g_ref = CartesianGrid::new(&[n_ref, n_ref], &[1.0, 1.0], &[Boundary::Periodic; 2]).unwrap();
    let ac_ref_op = Arc::new(AllenCahn4Sbp::new(g_ref.clone(), d_ac).unwrap());
    let ac_y0_ref = allen_cahn_ic(&g_ref);
    let ac_ref_pc = Box::new(
        MolLineStagePreconditioner::pentadiagonal(ac_ref_op.as_ref(), 0, 0.0, &ac_y0_ref).unwrap(),
    );
    let ac_ref_sol = run_mf_precond(ac_ref_op, &ac_y0_ref, t_ac, 1e-9, 1e-11, ac_ref_pc).y_final;

    let g_r1 = CartesianGrid::new(&[n_r1, n_r1], &[1.0, 1.0], &[Boundary::Periodic; 2]).unwrap();
    let g_r2 = CartesianGrid::new(&[n_r2, n_r2], &[1.0, 1.0], &[Boundary::Periodic; 2]).unwrap();
    let ac_r1 = Arc::new(AllenCahn::new(g_r1.clone(), d_ac).unwrap());
    let ac_r2 = Arc::new(AllenCahn4Sbp::new(g_r2.clone(), d_ac).unwrap());
    let ac_y0_r1 = allen_cahn_ic(&g_r1);
    let ac_y0_r2 = allen_cahn_ic(&g_r2);
    let ac_ref_on_r1 = subsample_2d_exact_centres(&ac_ref_sol, n_ref, n_r1, 1);
    let ac_ref_on_r2 = subsample_2d_exact_centres(&ac_ref_sol, n_ref, n_r2, 1);

    let mut ac_routes = Vec::new();
    for route in [
        "mf_fast_unprec",
        "mf_fast_low_order_spd",
        "mf_fast_pentadiagonal",
        "vigilode_solve",
    ] {
        let (m1, m2, t1, t2, med1, med2) = paired_ab_ba_ms(
            reps,
            || match route {
                "mf_fast_unprec" => run_mf_unprec(ac_r1.clone(), &ac_y0_r1, t_ac, rtol, atol),
                "mf_fast_low_order_spd" => {
                    let pc = Box::new(MolLineStagePreconditioner::low_order_spd(
                        LineLowOrderSpdPreconditioner::for_cartesian(
                            &g_r1,
                            &[d_ac, d_ac],
                            0,
                            rodas5p_integrators::mol::v2_r2::DirichletSmallNPolicy::RefuseUnsupported,
                        )
                        .unwrap(),
                    ));
                    run_mf_precond(ac_r1.clone(), &ac_y0_r1, t_ac, rtol, atol, pc)
                }
                "mf_fast_pentadiagonal" => {
                    let pc = Box::new(
                        MolLineStagePreconditioner::pentadiagonal(
                            ac_r1.as_ref(),
                            0,
                            0.0,
                            &ac_y0_r1,
                        )
                        .unwrap(),
                    );
                    run_mf_precond(ac_r1.clone(), &ac_y0_r1, t_ac, rtol, atol, pc)
                }
                _ => run_vigilode_solve(ac_r1.clone(), &ac_y0_r1, t_ac, rtol, atol),
            },
            || match route {
                "mf_fast_unprec" => run_mf_unprec(ac_r2.clone(), &ac_y0_r2, t_ac, rtol, atol),
                "mf_fast_low_order_spd" => {
                    let pc = Box::new(MolLineStagePreconditioner::low_order_spd(
                        LineLowOrderSpdPreconditioner::for_allen_cahn_4sbp(&ac_r2, 0).unwrap(),
                    ));
                    run_mf_precond(ac_r2.clone(), &ac_y0_r2, t_ac, rtol, atol, pc)
                }
                "mf_fast_pentadiagonal" => {
                    let pc = Box::new(
                        MolLineStagePreconditioner::pentadiagonal(
                            ac_r2.as_ref(),
                            0,
                            0.0,
                            &ac_y0_r2,
                        )
                        .unwrap(),
                    );
                    run_mf_precond(ac_r2.clone(), &ac_y0_r2, t_ac, rtol, atol, pc)
                }
                _ => run_vigilode_solve(ac_r2.clone(), &ac_y0_r2, t_ac, rtol, atol),
            },
        );
        let e1 = rel_max_err(&m1.y_final, &ac_ref_on_r1);
        let e2 = rel_max_err(&m2.y_final, &ac_ref_on_r2);
        ac_routes.push(json!({
            "route": route,
            "r1_24x24": ode_metrics_json(&m1, e1, &t1, med1),
            "r2_8x8": ode_metrics_json(&m2, e2, &t2, med2),
            "speedup_r1_over_r2": med1 / med2,
        }));
    }

    // 2b. Gray-Scott 2D Periodic, Du=2e-3, Dv=1e-3, F=0.04, k=0.06, t in [0, 0.5]
    let t_gs = 0.5;
    let (du, dv, feed, kill) = (2e-3, 1e-3, 0.04, 0.06);
    let gs_ref_op = Arc::new(GrayScott4Sbp::new(g_ref.clone(), du, dv, feed, kill).unwrap());
    let gs_y0_ref = gray_scott_ic(&g_ref);
    let gs_ref_pc = Box::new(
        MolLineStagePreconditioner::pentadiagonal(gs_ref_op.as_ref(), 0, 0.0, &gs_y0_ref).unwrap(),
    );
    let gs_ref_sol = run_mf_precond(gs_ref_op, &gs_y0_ref, t_gs, 1e-9, 1e-11, gs_ref_pc).y_final;

    let gs_r1 = Arc::new(GrayScott::new(g_r1.clone(), du, dv, feed, kill).unwrap());
    let gs_r2 = Arc::new(GrayScott4Sbp::new(g_r2.clone(), du, dv, feed, kill).unwrap());
    let gs_y0_r1 = gray_scott_ic(&g_r1);
    let gs_y0_r2 = gray_scott_ic(&g_r2);
    let gs_ref_on_r1 = subsample_2d_exact_centres(&gs_ref_sol, n_ref, n_r1, 2);
    let gs_ref_on_r2 = subsample_2d_exact_centres(&gs_ref_sol, n_ref, n_r2, 2);

    let mut gs_routes = Vec::new();
    for route in [
        "mf_fast_unprec",
        "mf_fast_low_order_spd",
        "mf_fast_pentadiagonal",
        "vigilode_solve",
    ] {
        let (m1, m2, t1, t2, med1, med2) = paired_ab_ba_ms(
            reps,
            || match route {
                "mf_fast_unprec" => run_mf_unprec(gs_r1.clone(), &gs_y0_r1, t_gs, rtol, atol),
                "mf_fast_low_order_spd" => {
                    let gs_r1_aux = GrayScott4Sbp::new(g_r1.clone(), du, dv, feed, kill).unwrap();
                    let pc = Box::new(MolLineStagePreconditioner::low_order_spd(
                        LineLowOrderSpdPreconditioner::for_gray_scott_4sbp(&gs_r1_aux, 0).unwrap(),
                    ));
                    run_mf_precond(gs_r1.clone(), &gs_y0_r1, t_gs, rtol, atol, pc)
                }
                "mf_fast_pentadiagonal" => {
                    let pc = Box::new(
                        MolLineStagePreconditioner::pentadiagonal(
                            gs_r1.as_ref(),
                            0,
                            0.0,
                            &gs_y0_r1,
                        )
                        .unwrap(),
                    );
                    run_mf_precond(gs_r1.clone(), &gs_y0_r1, t_gs, rtol, atol, pc)
                }
                _ => run_vigilode_solve(gs_r1.clone(), &gs_y0_r1, t_gs, rtol, atol),
            },
            || match route {
                "mf_fast_unprec" => run_mf_unprec(gs_r2.clone(), &gs_y0_r2, t_gs, rtol, atol),
                "mf_fast_low_order_spd" => {
                    let pc = Box::new(MolLineStagePreconditioner::low_order_spd(
                        LineLowOrderSpdPreconditioner::for_gray_scott_4sbp(&gs_r2, 0).unwrap(),
                    ));
                    run_mf_precond(gs_r2.clone(), &gs_y0_r2, t_gs, rtol, atol, pc)
                }
                "mf_fast_pentadiagonal" => {
                    let pc = Box::new(
                        MolLineStagePreconditioner::pentadiagonal(
                            gs_r2.as_ref(),
                            0,
                            0.0,
                            &gs_y0_r2,
                        )
                        .unwrap(),
                    );
                    run_mf_precond(gs_r2.clone(), &gs_y0_r2, t_gs, rtol, atol, pc)
                }
                _ => run_vigilode_solve(gs_r2.clone(), &gs_y0_r2, t_gs, rtol, atol),
            },
        );
        let e1 = rel_max_err(&m1.y_final, &gs_ref_on_r1);
        let e2 = rel_max_err(&m2.y_final, &gs_ref_on_r2);
        gs_routes.push(json!({
            "route": route,
            "r1_24x24": ode_metrics_json(&m1, e1, &t1, med1),
            "r2_8x8": ode_metrics_json(&m2, e2, &t2, med2),
            "speedup_r1_over_r2": med1 / med2,
        }));
    }

    json!({
        "case": "2D_reaction_diffusion_IVPs",
        "reference_grid": [n_ref, n_ref],
        "allen_cahn": {
            "t_end": t_ac,
            "diffusivity": d_ac,
            "routes": ac_routes,
        },
        "gray_scott": {
            "t_end": t_gs,
            "params": {"du": du, "dv": dv, "feed": feed, "kill": kill},
            "routes": gs_routes,
        },
    })
}

// =============================================================================
// Case 3: Sphere multi-harmonic diffusion IVP (exact analytic u(t))
// =============================================================================

fn sphere_eval_analytic(grid: &SphereGrid, nu: f64, t: f64) -> Vec<f64> {
    let e1 = (-2.0 * nu * t).exp();
    let e2 = (-6.0 * nu * t).exp();
    (0..grid.count())
        .map(|cell| {
            let (th, ph) = grid.centre(cell);
            let y10 = th.cos();
            let y20 = 1.5 * th.cos().powi(2) - 0.5;
            let y11 = th.sin() * ph.cos();
            let y22 = th.sin().powi(2) * (2.0 * ph).cos();
            1.0 + e1 * (0.8 * y10 + 0.5 * y11) + e2 * (0.6 * y20 + 0.25 * y22)
        })
        .collect()
}

fn sphere_error_summary(
    grid: &SphereGrid,
    weights: &[f64],
    y0: &[f64],
    y_num: &[f64],
    y_exact: &[f64],
) -> (f64, f64, f64) {
    let scale = max_abs(y_exact);
    let mut band_err = 0.0f64;
    for cell in 0..grid.count() {
        let (th, _) = grid.centre(cell);
        if (PI / 6.0..=5.0 * PI / 6.0).contains(&th) {
            band_err = band_err.max((y_num[cell] - y_exact[cell]).abs() / scale);
        }
    }
    let l2_num = neumaier(
        y_num
            .iter()
            .zip(y_exact)
            .zip(weights)
            .map(|((a, b), w)| w * (a - b).powi(2)),
    );
    let l2_den = neumaier(y_exact.iter().zip(weights).map(|(b, w)| w * b * b));
    let l2_err = (l2_num / l2_den).sqrt();

    let m0 = neumaier(y0.iter().zip(weights).map(|(a, w)| a * w));
    let m1 = neumaier(y_num.iter().zip(weights).map(|(a, w)| a * w));
    let mass_drift = (m1 - m0).abs() / m0.abs();
    (band_err, l2_err, mass_drift)
}

fn bench_case3_sphere_ivp(reps: usize) -> Value {
    let radius = 2.0;
    let diff = 0.5;
    let nu = diff / (radius * radius);
    let t_end = 0.5;
    let rtol = 1e-6;
    let atol = 1e-9;

    // Same-error pair: r=1 (32 x 64) vs r=2 (16 x 32)
    let g1 = SphereGrid::new(32, 64, radius).unwrap();
    let g2 = SphereGrid::new(16, 32, radius).unwrap();
    let op1 = Arc::new(SphereLaplacian::new(g1.clone(), diff).unwrap());
    let op2 = Arc::new(SphereLaplacian4Fv::new(g2.clone(), diff).unwrap());
    let y0_1 = sphere_eval_analytic(&g1, nu, 0.0);
    let y0_2 = sphere_eval_analytic(&g2, nu, 0.0);
    let ex_1 = sphere_eval_analytic(&g1, nu, t_end);
    let ex_2 = sphere_eval_analytic(&g2, nu, t_end);

    let mut routes = Vec::new();
    for route in [
        "mf_fast_unprec",
        "mf_fast_low_order_spd_lon",
        "mf_fast_pentadiagonal_lon",
        "vigilode_solve",
    ] {
        let (m1, m2, t1, t2, med1, med2) = paired_ab_ba_ms(
            reps,
            || match route {
                "mf_fast_unprec" => run_mf_unprec(op1.clone(), &y0_1, t_end, rtol, atol),
                "mf_fast_low_order_spd_lon" => {
                    let pc = Box::new(MolLineStagePreconditioner::low_order_spd(
                        LineLowOrderSpdPreconditioner::for_sphere(&g1, diff, 0).unwrap(),
                    ));
                    run_mf_precond(op1.clone(), &y0_1, t_end, rtol, atol, pc)
                }
                "mf_fast_pentadiagonal_lon" => {
                    let pc = Box::new(
                        MolLineStagePreconditioner::pentadiagonal_linear(op1.as_ref(), 0).unwrap(),
                    );
                    run_mf_precond(op1.clone(), &y0_1, t_end, rtol, atol, pc)
                }
                _ => run_vigilode_solve(op1.clone(), &y0_1, t_end, rtol, atol),
            },
            || match route {
                "mf_fast_unprec" => run_mf_unprec(op2.clone(), &y0_2, t_end, rtol, atol),
                "mf_fast_low_order_spd_lon" => {
                    let pc = Box::new(MolLineStagePreconditioner::low_order_spd(
                        LineLowOrderSpdPreconditioner::for_sphere_op(&op2, 0).unwrap(),
                    ));
                    run_mf_precond(op2.clone(), &y0_2, t_end, rtol, atol, pc)
                }
                "mf_fast_pentadiagonal_lon" => {
                    let pc = Box::new(
                        MolLineStagePreconditioner::pentadiagonal_linear(op2.as_ref(), 0).unwrap(),
                    );
                    run_mf_precond(op2.clone(), &y0_2, t_end, rtol, atol, pc)
                }
                _ => run_vigilode_solve(op2.clone(), &y0_2, t_end, rtol, atol),
            },
        );
        let (band1, l2_1, mass1) =
            sphere_error_summary(&g1, op1.structure().weights(), &y0_1, &m1.y_final, &ex_1);
        let (band2, l2_2, mass2) =
            sphere_error_summary(&g2, op2.structure().weights(), &y0_2, &m2.y_final, &ex_2);
        routes.push(json!({
            "route": route,
            "r1_32x64": {
                "band_pde_err": band1,
                "global_l2_w_pde_err": l2_1,
                "mass_drift": mass1,
                "accepted_steps": m1.accepted_steps,
                "rhs_calls": m1.rhs_calls,
                "jvp_calls": m1.jvp_calls,
                "linear_iterations": m1.linear_iterations,
                "preconditioner_preps": m1.preconditioner_preps,
                "preconditioner_apps": m1.preconditioner_apps,
                "raw_ms": t1,
                "median_ms": med1,
            },
            "r2_16x32": {
                "band_pde_err": band2,
                "global_l2_w_pde_err": l2_2,
                "mass_drift": mass2,
                "accepted_steps": m2.accepted_steps,
                "rhs_calls": m2.rhs_calls,
                "jvp_calls": m2.jvp_calls,
                "linear_iterations": m2.linear_iterations,
                "preconditioner_preps": m2.preconditioner_preps,
                "preconditioner_apps": m2.preconditioner_apps,
                "raw_ms": t2,
                "median_ms": med2,
            },
            "speedup_r1_over_r2": med1 / med2,
        }));
    }

    json!({
        "case": "Sphere_multiharmonic_diffusion_IVP",
        "radius": radius,
        "diffusivity": diff,
        "t_end": t_end,
        "exact_solution": "1 + exp(-2 nu t)(0.8 Y10 + 0.5 Y11) + exp(-6 nu t)(0.6 Y20 + 0.25 Y22)",
        "routes": routes,
    })
}

fn main() {
    let mut out_path: Option<PathBuf> = None;
    let mut reps: usize = 3;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => {
                out_path = Some(PathBuf::from(
                    args.next().expect("--out requires a file path"),
                ));
            }
            "--reps" => {
                reps = args
                    .next()
                    .expect("--reps requires an integer")
                    .parse::<usize>()
                    .expect("--reps must be a positive integer")
                    .max(1);
            }
            other => {
                panic!("unknown argument: {other}");
            }
        }
    }

    let t_start = Instant::now();
    let case1 = bench_case1_box_helmholtz(reps);
    let case2 = bench_case2_reaction_ivps(reps);
    let case3 = bench_case3_sphere_ivp(reps);
    let total_seconds = t_start.elapsed().as_secs_f64();

    let report = json!({
        "schema": "vigilode.mol_v2_r2.same_error_bench.v1",
        "reps_ab_ba": reps,
        "total_wall_seconds": total_seconds,
        "case_1_box_helmholtz": case1,
        "case_2_reaction_ivps": case2,
        "case_3_sphere_ivp": case3,
    });

    let serialized = serde_json::to_string_pretty(&report).unwrap() + "\n";
    if let Some(path) = out_path {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, &serialized).unwrap();
    }
    print!("{serialized}");
}
