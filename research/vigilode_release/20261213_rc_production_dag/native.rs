//! Independent experiment driver. Calls the existing native graph interpreter and MF solver.
#![allow(dead_code)]
#[path = "../../../crates/vigilode/examples/rdi_h1/algebra.rs"]
mod algebra;
use rodas5p_core::{InitialGuess, LinearMethod, PreconditionerKind};
use rodas5p_integrators::{
    AdaptiveStepConfig, FrgCurrentWConfig, G3CurrentWConfig, MfStageSolvePolicy, OdeProblem,
    OutputSchedule, Rodas5pMfFastWorkspace, RoutingOptions,
};
use rodas5p_krylov::ResidualAccounting;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead},
    sync::Arc,
};

fn apply(s: f64, x: &[f64], out: &mut [f64]) {
    for i in 0..12 {
        let d = (i + 1) as f64;
        out[2 * i] = -d * x[2 * i] + s * x[2 * i + 1];
        out[2 * i + 1] = -d * x[2 * i + 1];
    }
}
fn current(job: &Value, s: f64) -> algebra::Result<Value> {
    let ode = OdeProblem::new(
        "paired",
        24,
        Arc::new(move |_, x, out| {
            apply(s, x, out);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, v, out| {
            apply(s, v, out);
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )?;
    let mut lin = RoutingOptions::default().matrix_free;
    lin.method = LinearMethod::Gmres;
    lin.preconditioner = PreconditionerKind::None;
    lin.x0_strategy = InitialGuess::Zero;
    if let Some(r) = job["restart"].as_u64() {
        lin.restart = r as usize;
    }
    let mut w = Rodas5pMfFastWorkspace::new(&ode, &lin)?;
    w.set_gmres_into(true);
    w.set_stage_solve_policy(MfStageSolvePolicy::ColumnTestedDoubling)?;
    w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    let group = job["group"].as_str().unwrap_or(job["id"].as_str().unwrap());
    if group == "G3" {
        let p = &job["params"];
        w.set_g3_current_w(Some(G3CurrentWConfig {
            projection_dim: p["projection_dim"].as_u64().unwrap() as usize,
            poly_degree: p["poly_degree"].as_u64().unwrap() as usize,
            ..G3CurrentWConfig::default()
        }))?;
    } else if group != "reuse" {
        let p = &job["params"];
        let cfg = if group == "default" {
            FrgCurrentWConfig::default()
        } else {
            FrgCurrentWConfig {
                projection_dim: p["projection_dim"].as_u64().unwrap() as usize,
                min_projection_cosine: p["min_projection_cosine"].as_f64().unwrap(),
                max_basis_amplification: p["max_basis_amplification"].as_f64().unwrap(),
                transpose_adaptive_tol: p["transpose_adaptive_tol"].as_bool().unwrap(),
                stage_safety: p["stage_safety"].as_f64().unwrap(),
                poly_degree: p["poly_degree"].as_u64().unwrap() as usize,
                contraction_gate: p["contraction_gate"].as_f64().unwrap(),
            }
        };
        w.set_frg_current_w(Some(cfg))?;
    }
    let opt = AdaptiveStepConfig {
        atol: 1e-8,
        rtol: 1e-6,
        initial_step: 1e-3,
        max_attempts: 256,
        ..Default::default()
    };
    let clock: Vec<f64> = (0..=4).map(|k| k as f64 / 16.).collect();
    let sched = OutputSchedule::new(clock.clone())?;
    let r = w.integrate_observed(&ode, (0., 0.25), &[1.; 24], &opt, &sched)?;
    let obs = &r.observed;
    let ok = obs.success
        && obs.t == clock
        && obs.y.len() == clock.len()
        && obs
            .y
            .iter()
            .all(|z| z.len() == 24 && z.iter().all(|x| x.is_finite()));
    let mut err = 0.0_f64;
    if ok {
        for (&t, row) in clock.iter().zip(obs.y.iter()) {
            for i in 0..12 {
                let v = (-(i as f64 + 1.) * t).exp();
                err = err
                    .max((row[2 * i] - v * (1. + s * t)).abs())
                    .max((row[2 * i + 1] - v).abs());
            }
        }
    }
    let c = &obs.counters;
    Ok(
        json!({"ok":ok,"peak":ok.then_some(err),"msg":obs.message,"attempts":r.attempts,"accepted":r.accepted_steps,"rejected":r.rejected_steps,
    "jvp":c.jvp_calls,"rhs":c.rhs_calls,"jac":c.jacobian_builds,"nonlinear_iterations":c.nonlinear_iterations,"stats":w.g3_current_w_statistics(),
    "bits":obs.y.iter().flatten().map(|v|v.to_bits()).collect::<Vec<_>>() }),
    )
}
fn main() -> algebra::Result<()> {
    let graphs = algebra::graphs()?;
    let mut cases = vec![algebra::fixtures()[0], algebra::fixtures()[4]];
    cases.push(algebra::Problem {
        fixture: "nonnormal",
        f: [[0., 24.], [0., 0.]],
        g: [[-2., 0.], [0., -3.]],
        ..cases[0]
    });
    cases.push(algebra::Problem {
        fixture: "stiff",
        f: [[0., 1.], [0., 0.]],
        g: [[-80., 0.], [0., -1.]],
        ..cases[0]
    });
    for line in io::stdin().lock().lines() {
        let job: Value = serde_json::from_str(&line?)?;
        if job["kind"] == "current" {
            for s in [0, 16] {
                let out = current(&job, s as f64)
                    .unwrap_or_else(|e| json!({"ok":false,"error":e.to_string()}));
                println!("{}", json!({"id":job["id"],"s":s,"out":out}));
            }
            continue;
        }
        let path: Vec<_> = job["path"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| graphs.iter().find(|g| m == g.method).unwrap())
            .collect();
        assert_eq!(path.len(), 3);
        for &p in &cases {
            for n in [1, 2, 4, 8, 16] {
                let mut y = [1., 2.];
                let mut trace = vec![];
                let (mut depth, mut solves, mut stages, mut resid) = (0, 0, 0, 0f64);
                for _ in 0..n {
                    for g in &path {
                        let t = algebra::evaluate(g, p, y, 0.5 / (3 * n) as f64, 0.5)?;
                        y = t.main;
                        for v in [t.dense, y] {
                            trace.push(v.map(f64::to_bits));
                        }
                        let (d, _, k) = g.depths();
                        depth += d;
                        solves += k;
                        stages += g.c.len();
                        resid = resid.max(t.max_residual);
                    }
                }
                println!(
                    "{}",
                    json!({"id":job["id"],"n":n,"case":p.fixture,"trace":trace,"depth":depth,"stages":stages,"solves":solves,"resid":resid})
                );
            }
        }
    }
    Ok(())
}
