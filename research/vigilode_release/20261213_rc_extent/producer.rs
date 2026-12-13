//! Follow-up producer experiment derived from the pinned SAFE-MASS driver.
#![allow(dead_code, unused_imports)]
use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::MassDenseLuClient;
#[cfg(not(guard_baseline))]
use rodas5p_integrators::stage_clients::{MassArithmeticDefectKind, MassSafetyMode};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastInteriorControl, OdeProblem, OutputSchedule, StageLinearSystem,
    integrate_rodas5p_fast_client_dense_observed,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    integrate_rodas5p_fast_client_observed_with_atol,
};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
#[cfg(not(guard_baseline))]
use vigilode::mass_scaling::{MassScaleError, RowScalePlan, RowScaledMassWorkspace};
use vigilode::{
    Atol, CallbackError, InteriorError, Jacobian, Options, Problem, Rodas5p, SolveError, VigilODE,
};

const LAMBDA: f64 = 0.5894751544057045;
const C_SPLIT: f64 = 1.0 - LAMBDA;

const MODES: [(&str, bool, InteriorError); 3] = [
    ("end", false, InteriorError::Off),
    ("off", true, InteriorError::Off),
    ("wf", true, InteriorError::WFilteredEnforce),
];

fn emit(val: serde_json::Value) {
    println!("{val}");
}

fn eval_solution(
    family: &str,
    subcase: &str,
    arm: &str,
    n: usize,
    mode: &str,
    t_end: f64,
    dense_output: bool,
    sol_def: &vigilode::Solution,
    sol_fast: &vigilode::Solution,
    exact: &impl Fn(f64, usize) -> f64,
    constraint: Option<&dyn Fn(&[f64]) -> f64>,
    tol_end: f64,
    tol_dense: f64,
    tol_con: f64,
) {
    let api_equal = sol_def.status == sol_fast.status
        && sol_def.stats.route.driver_id == sol_fast.stats.route.driver_id
        && sol_def.stats.counters == sol_fast.stats.counters
        && sol_def.t.len() == sol_fast.t.len()
        && sol_def
            .t
            .iter()
            .zip(&sol_fast.t)
            .all(|(a, b)| a.to_bits() == b.to_bits());
    let eq = |v: &[f64], w: &[f64]| {
        v.len() == n
            && w.len() == n
            && v.iter()
                .zip(w)
                .all(|(x, y)| x.is_finite() && x.to_bits() == y.to_bits())
    };
    assert!(
        api_equal
            && sol_def.stats.route.entry_point == sol_fast.stats.route.entry_point
            && sol_def.y.len() == sol_fast.y.len()
            && sol_def.y.iter().zip(&sol_fast.y).all(|(x, y)| eq(x, y))
    );
    let last_t = *sol_def.t.last().unwrap_or(&0.0);
    let success = sol_def.is_success();
    let reached = last_t == t_end;
    let mut end_err = 0.0_f64;
    let mut peak_err = 0.0_f64;
    let mut con_err = 0.0_f64;
    let mut grid_points = 0usize;
    if success {
        let start_k = if dense_output { 0 } else { 128 };
        for k in start_k..=128 {
            let tk = t_end * (k as f64 / 128.0);
            let yk = sol_def.at(tk).expect("sample");
            assert!(eq(&yk, &sol_fast.at(tk).unwrap()));
            for (i, &v) in yk.iter().enumerate() {
                let e = (v - exact(tk, i)).abs();
                peak_err = peak_err.max(e);
                if k == 128 {
                    end_err = end_err.max(e);
                }
            }
            if let Some(cf) = constraint {
                con_err = con_err.max(cf(&yk).abs());
            }
            grid_points += 1;
        }
    }
    let classification = if !success {
        "safe_refusal"
    } else if !reached || end_err > tol_end {
        "wrong_endpoint"
    } else if peak_err > tol_dense || (constraint.is_some() && con_err > tol_con) {
        "wrong_dense"
    } else if arm == "candidate_b" {
        "accurate_recovery"
    } else {
        "accurate_unscaled"
    };
    emit(json!({
        "family": family,
        "subcase": subcase,
        "arm": arm,
        "n": n,
        "mode": mode,
        "target_t": t_end,
        "last_t": last_t,
        "reached": reached,
        "success": success,
        "driver_id": sol_def.stats.route.driver_id,
        "entry_point": sol_def.stats.route.entry_point,
        "attempts": sol_def.stats.attempts,
        "accepted_steps": sol_def.stats.accepted_steps,
        "rejected_steps": sol_def.stats.rejected_steps,
        "api_bit_equal": api_equal,
        "grid_points": grid_points,
        "end_err": if success { Some(end_err) } else { None },
        "peak_err": if success { Some(peak_err) } else { None },
        "constraint_err": if success { Some(con_err) } else { None },
        "classification": classification
    }));
}

fn build_adv03(n: usize, variant: &str, power: i32) -> (Problem, Vec<f64>) {
    let s0 = 2.0_f64.powi(power);
    let s1 = 2.0_f64.powi(-950);
    let mut m = vec![0.0; n * n];
    m[0] = s0;
    m[n + 1] = s1;
    for i in 2..n {
        m[i * n + i] = 1.0;
    }
    let mut p = Problem::new(n, move |t, y, f| {
        f.fill(0.0);
        f[0] = s0 * (2.0 * (2.0 * t).cos() - (y[0] - (2.0 * t).sin()));
        f[1] = s1 * (-3.0 * (3.0 * t).sin() - (y[1] - ((3.0 * t).cos() - 1.0)));
        for i in 2..n {
            f[i] = -y[i];
        }
        Ok(())
    })
    .mass(m);
    if variant != "fd_jacobian_diff_ft" {
        p = p.jacobian(Jacobian::dense(move |_, _, j| {
            j.fill(0.0);
            j[0] = -s0;
            j[n + 1] = -s1;
            for i in 2..n {
                j[i * n + i] = -1.0;
            }
            Ok(())
        }));
    }
    if variant == "explicit_ft" {
        p = p.time_derivative(move |t, _, ft| {
            ft.fill(0.0);
            ft[0] = s0 * (-4.0 * (2.0 * t).sin() + 2.0 * (2.0 * t).cos());
            ft[1] = s1 * (-9.0 * (3.0 * t).cos() - 3.0 * (3.0 * t).sin());
            Ok(())
        });
    }
    (p, vec![0.0; n])
}

fn main() {
    for power in [1023, 1022, 0] {
        // --- ADV-03: Non-autonomous explicit Ft, diff Ft, and FD Jacobian + diff Ft ---
        #[cfg(not(guard_baseline))]
        for n in [64usize, 65] {
            let exact = |t: f64, i: usize| match i {
                0 => (2.0 * t).sin(),
                1 => (3.0 * t).cos() - 1.0,
                _ => 0.0,
            };
            for variant in ["explicit_ft", "diff_ft", "fd_jacobian_diff_ft"] {
                let (p, y0) = build_adv03(n, variant, power);
                for (mode, dense, interior) in MODES {
                    let opts = Options {
                        h0: 1.0e-2,
                        dense_output: dense,
                        interior_error: interior,
                        rtol: 1.0e-11,
                        atol: Atol::Scalar(1.0e-13),
                        max_steps: 2000,
                        ..Options::default()
                    };
                    let a_def = Rodas5p::solve(&p, (0.0, 0.25), &y0, &opts).unwrap();
                    let a_fast = VigilODE::solve_mass_fast(&p, (0.0, 0.25), &y0, &opts).unwrap();
                    eval_solution(
                        &format!("ADV-03-{power}"),
                        variant,
                        "candidate_a",
                        n,
                        mode,
                        0.25,
                        dense,
                        &a_def,
                        &a_fast,
                        &exact,
                        None,
                        1e-10,
                        1e-9,
                        0.0,
                    );
                    let b_def = Rodas5p::solve_row_scaled(&p, (0.0, 0.25), &y0, &opts).unwrap();
                    let b_fast =
                        VigilODE::solve_mass_fast_row_scaled(&p, (0.0, 0.25), &y0, &opts).unwrap();
                    eval_solution(
                        &format!("ADV-03-{power}"),
                        variant,
                        "candidate_b",
                        n,
                        mode,
                        0.25,
                        dense,
                        &b_def,
                        &b_fast,
                        &exact,
                        None,
                        1e-10,
                        1e-9,
                        0.0,
                    );
                }
            }
        }
    }
}
