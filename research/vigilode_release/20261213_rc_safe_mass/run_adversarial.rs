//! Independent adversarial development suite for VIGILODE-RC-SAFE-MASS (C6: ADV-01..ADV-12).
//!
//! No holdout or confirmatory corpus is accessed (OQ-6 preserved).
//! Compile with `--cfg guard_baseline` against preserved unmodified `928f9952a` libraries
//! for baseline `guard` arm, and without `--cfg guard_baseline` against Candidate A+B libraries.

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

fn build_adv01(n: usize) -> (Problem, Vec<f64>, Vec<Option<f64>>) {
    let s0 = 2.0_f64.powi(1005);
    let s1 = 2.0_f64.powi(-900);
    let s2 = 2.0_f64.powi(1005);
    let mut m = vec![0.0; n * n];
    m[0] = s0;
    m[n + 1] = 0.0; // algebraic row
    m[2 * n + 2] = s2;
    for i in 3..n {
        m[i * n + i] = 1.0;
    }
    let mut hints = vec![None; n];
    hints[1] = Some(s1);
    let p = Problem::new(n, move |t, y, f| {
        f.fill(0.0);
        let y0_ex = 0.5 + 0.3 * (5.0 * t).sin();
        let dy0_ex = 1.5 * (5.0 * t).cos();
        let y2_ex = 0.4 * (3.0 * t).cos();
        let dy2_ex = -1.2 * (3.0 * t).sin();
        f[0] = s0 * (dy0_ex - 2.0 * (y[0] - y0_ex));
        f[1] = s1 * (y[1] - y[0] * y[0] - 0.2 * y[2]);
        f[2] = s2 * (dy2_ex - 0.5 * (y[2] - y2_ex) + 0.1 * (y[1] - y[0] * y[0] - 0.2 * y[2]));
        for i in 3..n {
            f[i] = -y[i];
        }
        Ok(())
    })
    .mass(m)
    .jacobian(Jacobian::dense(move |_, y, j| {
        j.fill(0.0);
        j[0] = -2.0 * s0;
        j[n] = -2.0 * s1 * y[0];
        j[n + 1] = s1;
        j[n + 2] = -0.2 * s1;
        j[2 * n] = -0.2 * s2 * y[0];
        j[2 * n + 1] = 0.1 * s2;
        j[2 * n + 2] = -0.52 * s2;
        for i in 3..n {
            j[i * n + i] = -1.0;
        }
        Ok(())
    }));
    let mut y0 = vec![0.0; n];
    y0[0] = 0.5;
    y0[2] = 0.4;
    y0[1] = 0.25 + 0.08;
    (p, y0, hints)
}

fn exact_adv01(t: f64, i: usize) -> f64 {
    let y0 = 0.5 + 0.3 * (5.0 * t).sin();
    let y2 = 0.4 * (3.0 * t).cos();
    match i {
        0 => y0,
        1 => y0 * y0 + 0.2 * y2,
        2 => y2,
        _ => 0.0,
    }
}

fn build_adv02(n: usize) -> (Problem, Vec<f64>) {
    let scales = [
        2.0_f64.powi(1008),
        2.0_f64.powi(-900),
        2.0_f64.powi(900),
        2.0_f64.powi(-950),
    ];
    let a = [
        [-4.0, 3.0, -1.0, 0.5],
        [2.0, -5.0, 1.5, -0.5],
        [0.5, -1.0, -3.0, 2.0],
        [-0.5, 1.0, -2.0, -4.0],
    ];
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = if i < 4 { scales[i] } else { 1.0 };
    }
    let y_ex = |t: f64, k: usize| (-((k + 1) as f64) * t).exp() + 0.1 * (((k + 2) as f64) * t).sin();
    let dy_ex = |t: f64, k: usize| {
        -((k + 1) as f64) * (-((k + 1) as f64) * t).exp()
            + 0.1 * ((k + 2) as f64) * (((k + 2) as f64) * t).cos()
    };
    let p = Problem::new(n, move |t, y, f| {
        f.fill(0.0);
        let ex = [y_ex(t, 0), y_ex(t, 1), y_ex(t, 2), y_ex(t, 3)];
        for i in 0..4 {
            let mut lin = 0.0;
            let mut lin_ex = 0.0;
            for j in 0..4 {
                lin += a[i][j] * y[j];
                lin_ex += a[i][j] * ex[j];
            }
            f[i] = scales[i] * (lin + (dy_ex(t, i) - lin_ex));
        }
        for i in 4..n {
            f[i] = -y[i];
        }
        Ok(())
    })
    .mass(m)
    .jacobian(Jacobian::dense(move |_, _, jac| {
        jac.fill(0.0);
        for i in 0..4 {
            for j in 0..4 {
                jac[i * n + j] = scales[i] * a[i][j];
            }
        }
        for i in 4..n {
            jac[i * n + i] = -1.0;
        }
        Ok(())
    }));
    let mut y0 = vec![0.0; n];
    for k in 0..4 {
        y0[k] = y_ex(0.0, k);
    }
    (p, y0)
}

fn build_adv03(n: usize, variant: &str) -> (Problem, Vec<f64>) {
    let s0 = 2.0_f64.powi(1023);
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

fn build_adv07(n: usize) -> (Problem, Vec<f64>) {
    let s = 2.0_f64.powi(150);
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = 1.0;
    }
    m[1] = s;
    m[2] = -s;
    let mut y0 = vec![0.0; n];
    y0[1] = 1.0;
    y0[2] = 1.0;
    let p = Problem::new(n, move |_, y, f| {
        f.fill(0.0);
        f[0] = 1.0;
        f[1] = y[1];
        f[2] = y[2];
        Ok(())
    })
    .autonomous()
    .mass(m)
    .jacobian(Jacobian::dense(move |_, _, j| {
        j.fill(0.0);
        j[n + 1] = 1.0;
        j[2 * n + 2] = 1.0;
        Ok(())
    }));
    (p, y0)
}

fn build_tiny(n: usize, units: u64) -> Problem {
    let a = f64::from_bits(units);
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = a;
    }
    Problem::new(n, move |_, _, f| {
        f.fill(a);
        Ok(())
    })
    .autonomous()
    .mass(m)
    .jacobian(Jacobian::dense(|_, _, j| {
        j.fill(0.0);
        Ok(())
    }))
}

fn build_split(n: usize, a: f64, b: f64) -> Problem {
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = 1.0;
    }
    m[0] = a;
    m[1] = a * C_SPLIT;
    m[n] = b;
    m[n + 1] = b;
    Problem::new(n, move |_, _, f| {
        f.fill(0.0);
        f[1] = b * LAMBDA;
        Ok(())
    })
    .autonomous()
    .mass(m)
    .jacobian(Jacobian::dense(|_, _, j| {
        j.fill(0.0);
        Ok(())
    }))
}

fn run_adv08_direct_h55(n: usize, mode: &str, dense_output: bool, interior: FastInteriorControl) {
    let h = 2.0_f64.powi(-55);
    let a = f64::from_bits(2);
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = a;
    }
    let ode = OdeProblem::new(
        format!("adv08_h55_{n}"),
        n,
        Arc::new(move |_, _, out| {
            out.fill(a);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_, _| -> CoreResult<DenseMatrix> {
            Ok(DenseMatrix::zeros(n, n))
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-25,
        initial_step: h,
        min_step: 1.0e-25,
        max_attempts: 8,
        ..AdaptiveStepConfig::default()
    };
    let atol_vec = vec![1.0e-25; n];
    let y0 = vec![0.0; n];

    let run_with_client = |client: Box<dyn StageLinearSystem>, prob: &OdeProblem| -> (bool, f64, f64) {
        if dense_output {
            let r = match interior {
                FastInteriorControl::Off => integrate_rodas5p_fast_client_dense_observed(
                    prob, client, (0.0, h), &y0, &adaptive, &atol_vec,
                )
                .unwrap(),
                FastInteriorControl::WFilteredEnforce => {
                    integrate_rodas5p_fast_client_dense_observed_with_interior(
                        prob,
                        client,
                        (0.0, h),
                        &y0,
                        &adaptive,
                        &atol_vec,
                        FastInteriorControl::WFilteredEnforce,
                    )
                    .unwrap()
                }
            };
            let ok = r.fast.observed.success;
            let y_end = r.segments.state(r.segments.len())[0];
            let last_t = *r.segments.times().last().unwrap();
            (ok, last_t, (y_end - h).abs())
        } else {
            let sched = OutputSchedule::new(vec![0.0, h]).unwrap();
            let (fast, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
                prob, client, (0.0, h), &y0, &adaptive, &sched, &atol_vec,
            )
            .unwrap();
            let ok = fast.observed.success;
            let y_end = fast.observed.y.last().unwrap()[0];
            let last_t = *fast.observed.t.last().unwrap();
            (ok, last_t, (y_end - h).abs())
        }
    };

    #[cfg(guard_baseline)]
    {
        let client = Box::new(MassDenseLuClient::new(n, &m).unwrap());
        let (ok, last_t, err) = run_with_client(client, &ode);
        let cls = if !ok {
            "safe_refusal"
        } else if err > h * 1.0e-4 {
            "wrong_endpoint"
        } else {
            "accurate_unscaled"
        };
        emit(json!({
            "family": "ADV-08",
            "subcase": "direct_h2m55_2mu",
            "arm": "guard",
            "n": n,
            "mode": mode,
            "target_t": h,
            "last_t": last_t,
            "success": ok,
            "end_err": if ok { Some(err) } else { None },
            "classification": cls
        }));
    }

    #[cfg(not(guard_baseline))]
    {
        let c_a = Box::new(MassDenseLuClient::new(n, &m).unwrap());
        let (ok_a, lt_a, err_a) = run_with_client(c_a, &ode);
        let cls_a = if !ok_a {
            "safe_refusal"
        } else if err_a > h * 1.0e-4 {
            "wrong_endpoint"
        } else {
            "accurate_unscaled"
        };
        emit(json!({
            "family": "ADV-08",
            "subcase": "direct_h2m55_2mu",
            "arm": "candidate_a",
            "n": n,
            "mode": mode,
            "target_t": h,
            "last_t": lt_a,
            "success": ok_a,
            "end_err": if ok_a { Some(err_a) } else { None },
            "classification": cls_a
        }));

        // Candidate B pre-assembly scaled by RowScalePlan
        let plan = RowScalePlan::from_mass(n, &m, None).unwrap();
        let mut ms = m.clone();
        plan.scale_dense_matrix_in_place(&mut ms).unwrap();
        let plan_rhs = plan.clone();
        let ode_b = OdeProblem::new(
            format!("adv08_h55_scaled_{n}"),
            n,
            Arc::new(move |_, _, out| {
                out.fill(a);
                plan_rhs.scale_vector_in_place(out).unwrap();
                Ok(())
            }),
            None,
            Some(Arc::new(move |_, _| -> CoreResult<DenseMatrix> {
                Ok(DenseMatrix::zeros(n, n))
            })),
            None,
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let c_b = Box::new(MassDenseLuClient::new(n, &ms).unwrap());
        let (ok_b, lt_b, err_b) = run_with_client(c_b, &ode_b);
        let cls_b = if !ok_b {
            "safe_refusal"
        } else if err_b > h * 1.0e-4 {
            "wrong_endpoint"
        } else {
            "accurate_recovery"
        };
        emit(json!({
            "family": "ADV-08",
            "subcase": "direct_h2m55_2mu",
            "arm": "candidate_b",
            "n": n,
            "mode": mode,
            "target_t": h,
            "last_t": lt_b,
            "success": ok_b,
            "end_err": if ok_b { Some(err_b) } else { None },
            "classification": cls_b
        }));
    }
}

fn main() {
    // --- ADV-01: Long multi-step nonlinear DAE ---
    #[cfg(not(guard_baseline))]
    for n in [3usize, 64, 65] {
        let (p, y0, hints) = build_adv01(n);
        let con = |y: &[f64]| y[1] - y[0] * y[0] - 0.2 * y[2];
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
            let a_def = Rodas5p::solve(&p, (0.0, 2.5), &y0, &opts).unwrap();
            let a_fast = VigilODE::solve_mass_fast(&p, (0.0, 2.5), &y0, &opts).unwrap();
            eval_solution(
                "ADV-01", "long_nonlinear_dae", "candidate_a", n, mode, 2.5, dense,
                &a_def, &a_fast, &exact_adv01, Some(&con), 1e-8, 1e-7, 1e-8,
            );
            let b_def = Rodas5p::solve_row_scaled_with_hints(&p, (0.0, 2.5), &y0, &opts, Some(&hints)).unwrap();
            let b_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(&p, (0.0, 2.5), &y0, &opts, Some(&hints)).unwrap();
            eval_solution(
                "ADV-01", "long_nonlinear_dae", "candidate_b", n, mode, 2.5, dense,
                &b_def, &b_fast, &exact_adv01, Some(&con), 1e-8, 1e-7, 1e-8,
            );
        }
    }

    // --- ADV-02: Non-diagonal coupled Jacobian ---
    #[cfg(not(guard_baseline))]
    for n in [4usize, 64, 65] {
        let (p, y0) = build_adv02(n);
        let exact = |t: f64, i: usize| {
            if i < 4 {
                (-((i + 1) as f64) * t).exp() + 0.1 * (((i + 2) as f64) * t).sin()
            } else {
                0.0
            }
        };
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
                "ADV-02", "nondiagonal_coupled", "candidate_a", n, mode, 0.25, dense,
                &a_def, &a_fast, &exact, None, 1e-10, 1e-9, 0.0,
            );
            let b_def = Rodas5p::solve_row_scaled(&p, (0.0, 0.25), &y0, &opts).unwrap();
            let b_fast = VigilODE::solve_mass_fast_row_scaled(&p, (0.0, 0.25), &y0, &opts).unwrap();
            eval_solution(
                "ADV-02", "nondiagonal_coupled", "candidate_b", n, mode, 0.25, dense,
                &b_def, &b_fast, &exact, None, 1e-10, 1e-9, 0.0,
            );
        }
    }

    // --- ADV-03: Non-autonomous explicit Ft, diff Ft, and FD Jacobian + diff Ft ---
    #[cfg(not(guard_baseline))]
    for n in [64usize, 65] {
        let exact = |t: f64, i: usize| match i {
            0 => (2.0 * t).sin(),
            1 => (3.0 * t).cos() - 1.0,
            _ => 0.0,
        };
        for variant in ["explicit_ft", "diff_ft", "fd_jacobian_diff_ft"] {
            let (p, y0) = build_adv03(n, variant);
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
                    "ADV-03", variant, "candidate_a", n, mode, 0.25, dense,
                    &a_def, &a_fast, &exact, None, 1e-10, 1e-9, 0.0,
                );
                let b_def = Rodas5p::solve_row_scaled(&p, (0.0, 0.25), &y0, &opts).unwrap();
                let b_fast = VigilODE::solve_mass_fast_row_scaled(&p, (0.0, 0.25), &y0, &opts).unwrap();
                eval_solution(
                    "ADV-03", variant, "candidate_b", n, mode, 0.25, dense,
                    &b_def, &b_fast, &exact, None, 1e-10, 1e-9, 0.0,
                );
            }
        }
    }

    // --- ADV-04: Backward integration scope & time reversal ---
    #[cfg(not(guard_baseline))]
    {
        let calls = Arc::new(AtomicUsize::new(0));
        let c1 = Arc::clone(&calls);
        let p_rev = Problem::new(2, move |_, _, f| {
            c1.fetch_add(1, Ordering::SeqCst);
            f.fill(1.0);
            Ok(())
        })
        .autonomous()
        .mass(vec![1.0, 0.0, 0.0, 1.0]);
        let opts = Options::default();
        let r1 = matches!(Rodas5p::solve(&p_rev, (1.0, 0.0), &[0.0, 0.0], &opts), Err(SolveError::InvalidInput(_)));
        let r2 = matches!(VigilODE::solve_mass_fast(&p_rev, (1.0, 0.0), &[0.0, 0.0], &opts), Err(SolveError::InvalidInput(_)));
        let r3 = matches!(Rodas5p::solve_row_scaled(&p_rev, (1.0, 0.0), &[0.0, 0.0], &opts), Err(SolveError::InvalidInput(_)));
        let r4 = matches!(VigilODE::solve_mass_fast_row_scaled(&p_rev, (1.0, 0.0), &[0.0, 0.0], &opts), Err(SolveError::InvalidInput(_)));
        let cb_count = calls.load(Ordering::SeqCst);
        emit(json!({
            "family": "ADV-04",
            "subcase": "raw_reversed_span_refusal_zero_callbacks",
            "arm": "candidate_a_and_b",
            "all_invalid_input": r1 && r2 && r3 && r4,
            "callback_calls": cb_count,
            "classification": if r1 && r2 && r3 && r4 && cb_count == 0 { "setup_refusal" } else { "wrong_endpoint" }
        }));

        // Direct client negative shift: normal passes, tiny refuses.
        let mut c_norm = MassDenseLuClient::new(2, &[1.0, 0.0, 0.0, 1.0]).unwrap();
        let mut wc = WorkCounters::default();
        c_norm.factor(-4.0, &mut wc).unwrap();
        let mut b = [-8.0, 12.0];
        c_norm.solve_in_place(&mut b, &mut wc).unwrap();
        let norm_err = (b[0] - 2.0).abs().max((b[1] + 3.0).abs());
        let a_tiny = f64::from_bits(2);
        let mut c_tiny = MassDenseLuClient::new(2, &[a_tiny, 0.0, 0.0, a_tiny]).unwrap();
        let tiny_refused = c_tiny.factor(-4.0, &mut wc).is_err()
            && c_tiny.last_defect().map(|d| d.kind) == Some(MassArithmeticDefectKind::MassEntryUnderflow);
        emit(json!({
            "family": "ADV-04",
            "subcase": "direct_negative_shift_normal_and_tiny",
            "arm": "candidate_a",
            "normal_err": norm_err,
            "tiny_refused": tiny_refused,
            "classification": if norm_err < 1e-14 && tiny_refused { "accurate_unscaled" } else { "wrong_endpoint" }
        }));

        // Physical time-reversed DAE tau = 1 - t in [0, 1], exact y0(tau) = 0.5*exp(tau - 1), y1 = y0^2.
        let s0 = 2.0_f64.powi(1020);
        let s1 = 2.0_f64.powi(-900);
        let p_tau = Problem::new(2, move |_, y, f| {
            f[0] = s0 * y[0]; // dy0/dtau = +y0
            f[1] = s1 * (y[1] - y[0] * y[0]);
            Ok(())
        })
        .autonomous()
        .mass(vec![s0, 0.0, 0.0, 0.0])
        .jacobian(Jacobian::dense(move |_, y, j| {
            j.copy_from_slice(&[s0, 0.0, -2.0 * s1 * y[0], s1]);
            Ok(())
        }));
        let y0_start = 0.5 * (-1.0_f64).exp();
        let y0_vec = [y0_start, y0_start * y0_start];
        let hints = [None, Some(s1)];
        let opts = Options {
            h0: 1.0e-2,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1.0e-11,
            atol: Atol::Scalar(1.0e-13),
            max_steps: 2000,
            ..Options::default()
        };
        let b_def = Rodas5p::solve_row_scaled_with_hints(&p_tau, (0.0, 1.0), &y0_vec, &opts, Some(&hints)).unwrap();
        let b_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(&p_tau, (0.0, 1.0), &y0_vec, &opts, Some(&hints)).unwrap();
        let con = |y: &[f64]| y[1] - y[0] * y[0];
        eval_solution(
            "ADV-04", "physical_time_reversed_dae_tau_0_to_1", "candidate_b", 2, "wf", 1.0, true,
            &b_def, &b_fast,
            &|tau, i| {
                let x = 0.5 * (tau - 1.0).exp();
                if i == 0 { x } else { x * x }
            },
            Some(&con), 1e-10, 1e-9, 1e-10,
        );
    }

    // --- ADV-05: Algebraic zero-row semantics ---
    #[cfg(not(guard_baseline))]
    {
        let p_zero = Problem::new(2, |_, y, f| {
            f[0] = -y[0];
            f[1] = y[1] - y[0];
            Ok(())
        })
        .autonomous()
        .mass(vec![1.0, 0.0, 0.0, 0.0]);
        let missing = matches!(
            Rodas5p::solve_row_scaled(&p_zero, (0.0, 0.1), &[1.0, 1.0], &Options::default()),
            Err(SolveError::InvalidInput(_))
        );
        emit(json!({
            "family": "ADV-05",
            "subcase": "missing_hint_setup_refusal",
            "arm": "candidate_b",
            "refused": missing,
            "classification": if missing { "setup_refusal" } else { "wrong_endpoint" }
        }));

        let a_tiny = f64::from_bits(2);
        let h = 2.0_f64.powi(-16);
        for n in [2usize, 64, 65] {
            let mut m = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = if i == 1 { 0.0 } else { 1.0 };
            }
            let p = Problem::new(n, move |_, y, f| {
                f.fill(0.0);
                f[0] = 0.5;
                f[1] = a_tiny * (y[0] - y[1]);
                Ok(())
            })
            .autonomous()
            .mass(m)
            .jacobian(Jacobian::dense(move |_, _, j| {
                j.fill(0.0);
                j[n] = a_tiny;
                j[n + 1] = -a_tiny;
                Ok(())
            }));
            let mut hints = vec![None; n];
            hints[1] = Some(a_tiny);
            let y0 = vec![0.0; n];
            let opts = Options {
                h0: h,
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                rtol: 1.0e-6,
                atol: Atol::Scalar(1.0e-12),
                max_steps: 8,
                ..Options::default()
            };
            let a_def = Rodas5p::solve(&p, (0.0, h), &y0, &opts).unwrap();
            let a_fast = VigilODE::solve_mass_fast(&p, (0.0, h), &y0, &opts).unwrap();
            let con = |y: &[f64]| y[1] - y[0];
            let ex = |t: f64, i: usize| if i < 2 { 0.5 * t } else { 0.0 };
            eval_solution("ADV-05", "algebraic_tiny_2mu_n2_n64_n65", "candidate_a", n, "wf", h, true, &a_def, &a_fast, &ex, Some(&con), 1e-12, 1e-12, 1e-12);
            let b_def = Rodas5p::solve_row_scaled_with_hints(&p, (0.0, h), &y0, &opts, Some(&hints)).unwrap();
            let b_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(&p, (0.0, h), &y0, &opts, Some(&hints)).unwrap();
            eval_solution("ADV-05", "algebraic_tiny_2mu_n2_n64_n65", "candidate_b", n, "wf", h, true, &b_def, &b_fast, &ex, Some(&con), 1e-12, 1e-12, 1e-12);
        }
    }

    // --- ADV-06: Singular & near-singular pencil ---
    #[cfg(not(guard_baseline))]
    {
        let h = 2.0_f64.powi(-16);
        let opts = Options {
            h0: h,
            rtol: 1.0e-6,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 8,
            ..Options::default()
        };
        // 1. Singular M, nonsingular W (index-1)
        let p_idx1 = Problem::new(2, |_, y, f| {
            f[0] = -y[0];
            f[1] = y[0] - y[1];
            Ok(())
        })
        .autonomous()
        .mass(vec![1.0, 0.0, 0.0, 0.0])
        .jacobian(Jacobian::dense(|_, _, j| {
            j.copy_from_slice(&[-1.0, 0.0, 1.0, -1.0]);
            Ok(())
        }));
        let s1 = Rodas5p::solve(&p_idx1, (0.0, h), &[1.0, 1.0], &opts).unwrap();
        let s1f = VigilODE::solve_mass_fast(&p_idx1, (0.0, h), &[1.0, 1.0], &opts).unwrap();
        eval_solution("ADV-06", "singular_m_nonsingular_w_index1", "candidate_a", 2, "end", h, false, &s1, &s1f, &|t, _| (-t).exp(), Some(&|y| y[1] - y[0]), 1e-12, 1e-12, 1e-12);

        // 2. Exact zero row in W
        let mut c0 = MassDenseLuClient::new(2, &[1.0, 0.0, 0.0, 0.0]).unwrap();
        let mut wc = WorkCounters::default();
        let z_err = c0.factor(1.0, &mut wc).is_err()
            && c0.last_defect().map(|d| d.kind) == Some(MassArithmeticDefectKind::ZeroPencilRow);
        emit(json!({"family":"ADV-06","subcase":"exact_zero_row_w","arm":"candidate_a","refused":z_err,"classification": if z_err {"safe_refusal"} else {"wrong_endpoint"}}));

        // 3. Rank-1 nonzero pivot (3.7, 6.29)
        let mut c1 = MassDenseLuClient::new(2, &[3.7, 6.29, 3.7, 6.29]).unwrap();
        let r1_err = c1.factor(1.0, &mut wc).is_err()
            && c1.last_defect().map(|d| d.kind) == Some(MassArithmeticDefectKind::ZeroOrUnderflowPivot);
        emit(json!({"family":"ADV-06","subcase":"rank1_nonzero_pivot_3p7_6p29","arm":"candidate_a","refused":r1_err,"classification": if r1_err {"safe_refusal"} else {"wrong_endpoint"}}));

        // 4. Near-singular eps = 2^-50 and 2^-60
        for exp in [-50, -60] {
            let eps = 2.0_f64.powi(exp);
            let p_ns = Problem::new(2, move |_, _, f| {
                f[0] = 1.0;
                f[1] = 1.0 + eps;
                Ok(())
            })
            .autonomous()
            .mass(vec![1.0, 1.0, 1.0, 1.0 + eps])
            .jacobian(Jacobian::dense(|_, _, j| {
                j.fill(0.0);
                Ok(())
            }));
            let s = Rodas5p::solve(&p_ns, (0.0, h), &[0.0, 0.0], &opts).unwrap();
            let err = if s.is_success() {
                let y = s.final_state().unwrap();
                Some((y[0] - 0.0).abs().max((y[1] - h).abs()))
            } else {
                None
            };
            let cls = if !s.is_success() {
                "safe_refusal"
            } else if err.unwrap() <= 1e-12 {
                "accurate_unscaled"
            } else {
                "wrong_endpoint"
            };
            emit(json!({"family":"ADV-06","subcase":format!("near_singular_eps_2m{}", -exp),"arm":"candidate_a","success":s.is_success(),"end_err":err,"classification":cls}));
        }
    }

    // --- ADV-07: Within-row extreme ratio 2^150 cancellation ---
    {
        let h = 2.0_f64.powi(-16);
        let exact = |t: f64, i: usize| match i {
            0 => t,
            1 | 2 => t.exp(),
            _ => 0.0,
        };
        for n in [3usize, 64, 65, 180] {
            let (p, y0) = build_adv07(n);
            for (mode, dense, interior) in MODES {
                let opts = Options {
                    h0: h,
                    dense_output: dense,
                    interior_error: interior,
                    rtol: 1.0e-6,
                    atol: Atol::Scalar(1.0e-12),
                    max_steps: 8,
                    ..Options::default()
                };
                #[cfg(guard_baseline)]
                {
                    let g_def = Rodas5p::solve(&p, (0.0, h), &y0, &opts).unwrap();
                    let g_fast = VigilODE::solve_mass_fast(&p, (0.0, h), &y0, &opts).unwrap();
                    eval_solution("ADV-07", "within_row_2p150", "guard", n, mode, h, dense, &g_def, &g_fast, &exact, None, 1e-12, 1e-12, 0.0);
                }
                #[cfg(not(guard_baseline))]
                {
                    let a_def = Rodas5p::solve(&p, (0.0, h), &y0, &opts).unwrap();
                    let a_fast = VigilODE::solve_mass_fast(&p, (0.0, h), &y0, &opts).unwrap();
                    eval_solution("ADV-07", "within_row_2p150", "candidate_a", n, mode, h, dense, &a_def, &a_fast, &exact, None, 1e-12, 1e-12, 0.0);

                    let b_def = Rodas5p::solve_row_scaled(&p, (0.0, h), &y0, &opts).unwrap();
                    let b_fast = VigilODE::solve_mass_fast_row_scaled(&p, (0.0, h), &y0, &opts).unwrap();
                    eval_solution("ADV-07", "within_row_2p150", "candidate_b", n, mode, h, dense, &b_def, &b_fast, &exact, None, 1e-12, 1e-12, 0.0);

                    // Contrast: naive row scaling with LegacyGuard (NO Candidate A) falsely succeeds!
                    if mode == "end" {
                        let s = 2.0_f64.powi(150);
                        let mut m_raw = vec![0.0; n * n];
                        for i in 0..n {
                            m_raw[i * n + i] = 1.0;
                        }
                        m_raw[1] = s;
                        m_raw[2] = -s;
                        let plan = RowScalePlan::from_mass(n, &m_raw, None).unwrap();
                        let mut m_scaled = m_raw.clone();
                        plan.scale_dense_matrix_in_place(&mut m_scaled).unwrap();
                        let plan_r = plan.clone();
                        let ode_naive = OdeProblem::new(
                            format!("adv07_naive_{n}"),
                            n,
                            Arc::new(move |_, y, f| {
                                f.fill(0.0);
                                f[0] = 1.0;
                                f[1] = y[1];
                                f[2] = y[2];
                                plan_r.scale_vector_in_place(f).unwrap();
                                Ok(())
                            }),
                            None,
                            Some(Arc::new(move |_, _| -> CoreResult<DenseMatrix> {
                                let mut j = vec![0.0; n * n];
                                j[n + 1] = 1.0;
                                j[2 * n + 2] = 1.0;
                                DenseMatrix::new(n, n, j)
                            })),
                            None,
                            None,
                            true,
                            None,
                            None,
                        )
                        .unwrap();
                        let c_leg = Box::new(
                            MassDenseLuClient::with_safety_mode(n, &m_scaled, MassSafetyMode::LegacyGuard)
                                .unwrap(),
                        );
                        let adaptive = AdaptiveStepConfig {
                            rtol: 1.0e-6,
                            atol: 1.0e-12,
                            initial_step: h,
                            max_attempts: 8,
                            ..AdaptiveStepConfig::default()
                        };
                        let sched = OutputSchedule::new(vec![0.0, h]).unwrap();
                        let (fast, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
                            &ode_naive, c_leg, (0.0, h), &y0, &adaptive, &sched, &vec![1.0e-12; n],
                        )
                        .unwrap();
                        let err0 = (fast.observed.y.last().unwrap()[0] - h).abs();
                        emit(json!({
                            "family": "ADV-07",
                            "subcase": "within_row_2p150",
                            "arm": "naive_rows_legacy_guard",
                            "n": n,
                            "mode": mode,
                            "success": fast.observed.success,
                            "end_err": err0,
                            "classification": if fast.observed.success && err0 > 1e-12 { "wrong_endpoint" } else if !fast.observed.success { "safe_refusal" } else { "accurate_recovery" }
                        }));
                    }
                }
            }
        }
    }

    // --- ADV-08: Normal-W subnormal-RHS trap (both facade h=2^-39 u=1737 and direct h=2^-55 u=2) ---
    {
        let h_fac = 2.0_f64.powi(-39);
        for n in [1usize, 64, 65, 180] {
            let p = build_tiny(n, 1737);
            let y0 = vec![0.0; n];
            for (mode, dense, interior) in MODES {
                let opts = Options {
                    h0: h_fac,
                    dense_output: dense,
                    interior_error: interior,
                    rtol: 1.0e-6,
                    atol: Atol::Scalar(1.0e-18),
                    max_steps: 8,
                    ..Options::default()
                };
                #[cfg(guard_baseline)]
                {
                    let g_def = Rodas5p::solve(&p, (0.0, h_fac), &y0, &opts).unwrap();
                    let g_fast = VigilODE::solve_mass_fast(&p, (0.0, h_fac), &y0, &opts).unwrap();
                    eval_solution("ADV-08", "facade_h2m39_1737mu", "guard", n, mode, h_fac, dense, &g_def, &g_fast, &|t, _| t, None, h_fac * 1e-5, h_fac * 1e-5, 0.0);
                }
                #[cfg(not(guard_baseline))]
                {
                    let a_def = Rodas5p::solve(&p, (0.0, h_fac), &y0, &opts).unwrap();
                    let a_fast = VigilODE::solve_mass_fast(&p, (0.0, h_fac), &y0, &opts).unwrap();
                    eval_solution("ADV-08", "facade_h2m39_1737mu", "candidate_a", n, mode, h_fac, dense, &a_def, &a_fast, &|t, _| t, None, h_fac * 1e-5, h_fac * 1e-5, 0.0);
                    let b_def = Rodas5p::solve_row_scaled(&p, (0.0, h_fac), &y0, &opts).unwrap();
                    let b_fast = VigilODE::solve_mass_fast_row_scaled(&p, (0.0, h_fac), &y0, &opts).unwrap();
                    eval_solution("ADV-08", "facade_h2m39_1737mu", "candidate_b", n, mode, h_fac, dense, &b_def, &b_fast, &|t, _| t, None, h_fac * 1e-5, h_fac * 1e-5, 0.0);
                }
                let fi = match interior {
                    InteriorError::WFilteredEnforce => FastInteriorControl::WFilteredEnforce,
                    _ => FastInteriorControl::Off,
                };
                run_adv08_direct_h55(n, mode, dense, fi);
            }
        }
    }

    // --- ADV-09: Split non-power-of-two boundary p = -174 ---
    {
        let h = 2.0_f64.powi(-16);
        let exact = |t: f64, i: usize| match i {
            0 => -C_SPLIT * t,
            1 => t,
            _ => 0.0,
        };
        for n in [2usize, 64, 65, 180] {
            let p = build_split(n, 1.5 * 2.0_f64.powi(900), 1.3 * 2.0_f64.powi(-174));
            let y0 = vec![0.0; n];
            for (mode, dense, interior) in MODES {
                let opts = Options {
                    h0: h,
                    dense_output: dense,
                    interior_error: interior,
                    rtol: 1.0e-6,
                    atol: Atol::Scalar(1.0e-12),
                    max_steps: 8,
                    ..Options::default()
                };
                #[cfg(guard_baseline)]
                {
                    let g_def = Rodas5p::solve(&p, (0.0, h), &y0, &opts).unwrap();
                    let g_fast = VigilODE::solve_mass_fast(&p, (0.0, h), &y0, &opts).unwrap();
                    eval_solution("ADV-09", "split_nonpow2_m174", "guard", n, mode, h, dense, &g_def, &g_fast, &exact, None, 1e-12, 1e-12, 0.0);
                }
                #[cfg(not(guard_baseline))]
                {
                    let a_def = Rodas5p::solve(&p, (0.0, h), &y0, &opts).unwrap();
                    let a_fast = VigilODE::solve_mass_fast(&p, (0.0, h), &y0, &opts).unwrap();
                    eval_solution("ADV-09", "split_nonpow2_m174", "candidate_a", n, mode, h, dense, &a_def, &a_fast, &exact, None, 1e-12, 1e-12, 0.0);
                    let b_def = Rodas5p::solve_row_scaled(&p, (0.0, h), &y0, &opts).unwrap();
                    let b_fast = VigilODE::solve_mass_fast_row_scaled(&p, (0.0, h), &y0, &opts).unwrap();
                    eval_solution("ADV-09", "split_nonpow2_m174", "candidate_b", n, mode, h, dense, &b_def, &b_fast, &exact, None, 1e-12, 1e-12, 0.0);
                }
            }
        }
    }

    // --- ADV-10: Raw Inf/NaN, lossy transform, producer prior underflow, prescaled, -0.0 ---
    #[cfg(not(guard_baseline))]
    {
        let h = 2.0_f64.powi(-16);
        let opts = Options {
            h0: h,
            rtol: 1.0e-6,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 8,
            ..Options::default()
        };
        let cases: [(&str, Problem); 4] = [
            (
                "raw_inf_rhs",
                Problem::new(2, |_, _, f| { f[0] = f64::INFINITY; f[1] = 0.0; Ok(()) })
                    .autonomous().mass(vec![1.0, 0.0, 0.0, 1.0]),
            ),
            (
                "raw_nan_rhs",
                Problem::new(2, |_, _, f| { f[0] = f64::NAN; f[1] = 0.0; Ok(()) })
                    .autonomous().mass(vec![1.0, 0.0, 0.0, 1.0]),
            ),
            (
                "raw_inf_jac",
                Problem::new(2, |_, _, f| { f.fill(1.0); Ok(()) })
                    .autonomous().mass(vec![1.0, 0.0, 0.0, 1.0])
                    .jacobian(Jacobian::dense(|_, _, j| { j[0] = f64::INFINITY; Ok(()) })),
            ),
            (
                "raw_nan_ft",
                Problem::new(2, |_, _, f| { f.fill(1.0); Ok(()) })
                    .mass(vec![1.0, 0.0, 0.0, 1.0])
                    .jacobian(Jacobian::dense(|_, _, j| { j.fill(0.0); Ok(()) }))
                    .time_derivative(|_, _, ft| { ft[0] = f64::NAN; ft[1] = 0.0; Ok(()) }),
            ),
        ];
        for (name, p) in cases {
            let sa = Rodas5p::solve(&p, (0.0, h), &[0.0, 0.0], &opts).unwrap();
            let sb = Rodas5p::solve_row_scaled(&p, (0.0, h), &[0.0, 0.0], &opts).unwrap();
            emit(json!({
                "family": "ADV-10", "subcase": name, "arm": "candidate_a_and_b",
                "a_failed": !sa.is_success(), "b_failed": !sb.is_success(),
                "classification": if !sa.is_success() && !sb.is_success() { "safe_refusal" } else { "wrong_endpoint" }
            }));
        }

        // Lossy nonzero RHS 3 * 2^-52 under 2^1023
        let p_lossy = Problem::new(1, |_, _, f| {
            f[0] = 3.0 * 2.0_f64.powi(-52);
            Ok(())
        })
        .autonomous()
        .mass(vec![2.0_f64.powi(1023)])
        .jacobian(Jacobian::dense(|_, _, j| { j[0] = 0.0; Ok(()) }));
        let sb_lossy = Rodas5p::solve_row_scaled(&p_lossy, (0.0, h), &[0.0], &opts).unwrap();
        emit(json!({
            "family": "ADV-10", "subcase": "lossy_nonzero_rhs_3_2m52_under_2p1023",
            "arm": "candidate_b", "failed": !sb_lossy.is_success(),
            "classification": if !sb_lossy.is_success() { "safe_refusal" } else { "wrong_endpoint" }
        }));

        // Producer prior underflow M = mu, F = fl(mu/4) = 0.0
        let mu = f64::from_bits(1);
        let p_under = Problem::new(1, move |_, _, f| {
            f[0] = mu / 4.0; // already 0.0 before solver sees it
            Ok(())
        })
        .autonomous()
        .mass(vec![mu])
        .jacobian(Jacobian::dense(|_, _, j| { j[0] = 0.0; Ok(()) }));
        let sa_u = Rodas5p::solve(&p_under, (0.0, h), &[0.0], &opts).unwrap();
        let sb_u = Rodas5p::solve_row_scaled(&p_under, (0.0, h), &[0.0], &opts).unwrap();
        let sb_val = sb_u.final_state().unwrap()[0];
        emit(json!({
            "family": "ADV-10", "subcase": "producer_prior_underflow_mu_div_4",
            "arm": "candidate_a_and_b",
            "a_refused": !sa_u.is_success(),
            "b_preserves_represented_zero": sb_u.is_success() && sb_val == 0.0,
            "classification": if !sa_u.is_success() && sb_u.is_success() && sb_val == 0.0 { "producer_prior_loss" } else { "wrong_endpoint" }
        }));

        // Producer prescaled exact quarter
        let plan = RowScalePlan::fixed(&[-1074]).unwrap();
        let p_pre = plan.build_prescaled_problem(
            vec![1.0],
            Arc::new(|_, _, f| { f[0] = 0.25; Ok(()) }),
            Some(Arc::new(|_, _, j| { j[0] = 0.0; Ok(()) })),
            None,
            true,
        ).unwrap();
        let sp = Rodas5p::solve(&p_pre, (0.0, h), &[0.0], &opts).unwrap();
        let perr = (sp.final_state().unwrap()[0] - 0.25 * h).abs();
        emit(json!({
            "family": "ADV-10", "subcase": "producer_prescaled_exact_quarter",
            "arm": "candidate_b_prescaled",
            "success": sp.is_success(), "end_err": perr,
            "classification": if sp.is_success() && perr <= 1e-12 { "accurate_recovery" } else { "wrong_endpoint" }
        }));

        // Signed negative zero bit preserved
        let plan1023 = RowScalePlan::fixed(&[1023]).unwrap();
        let neg0_ok = plan1023.scale_entry(0, -0.0).unwrap().to_bits() == (-0.0_f64).to_bits()
            && matches!(plan1023.scale_entry(0, 3.0 * 2.0_f64.powi(-52)), Err(MassScaleError::LossyOrIrreversibleTransform { row: 0 }));
        emit(json!({
            "family": "ADV-10", "subcase": "signed_negative_zero_bit_preserved",
            "arm": "candidate_b",
            "preserved": neg0_ok,
            "classification": if neg0_ok { "accurate_recovery" } else { "wrong_endpoint" }
        }));
    }

    // --- ADV-11: Transient recoverable callback failure + retry ---
    #[cfg(not(guard_baseline))]
    {
        let h = 2.0_f64.powi(-16);
        let opts = Options {
            h0: h,
            rtol: 1.0e-6,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 32,
            ..Options::default()
        };
        // Recoverable RHS retry
        let rhs_tries = Arc::new(AtomicUsize::new(0));
        let rt = Arc::clone(&rhs_tries);
        let p_rr = Problem::new(2, move |_, _, f| {
            if rt.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(CallbackError::Recoverable("transient rhs".into()));
            }
            f.fill(1.0);
            Ok(())
        })
        .autonomous()
        .mass(vec![1.0, 0.0, 0.0, 1.0])
        .jacobian(Jacobian::dense(|_, _, j| { j.fill(0.0); Ok(()) }));
        let s_a = Rodas5p::solve(&p_rr, (0.0, h), &[0.0, 0.0], &opts).unwrap();
        rhs_tries.store(0, Ordering::SeqCst);
        let s_b = Rodas5p::solve_row_scaled(&p_rr, (0.0, h), &[0.0, 0.0], &opts).unwrap();
        let ok_rr = s_a.is_success() && s_b.is_success()
            && s_a.stats.rejected_steps >= 1 && s_b.stats.rejected_steps >= 1
            && (s_a.final_state().unwrap()[0] - h).abs() <= 1e-12
            && (s_b.final_state().unwrap()[0] - h).abs() <= 1e-12;
        emit(json!({
            "family": "ADV-11", "subcase": "recoverable_rhs_retry", "arm": "candidate_a_and_b",
            "a_rejected": s_a.stats.rejected_steps, "b_rejected": s_b.stats.rejected_steps,
            "classification": if ok_rr { "accurate_recovery" } else { "wrong_endpoint" }
        }));

        // Recoverable Jacobian retry
        let jac_tries = Arc::new(AtomicUsize::new(0));
        let jt = Arc::clone(&jac_tries);
        let p_jr = Problem::new(2, |_, _, f| { f.fill(1.0); Ok(()) })
            .autonomous()
            .mass(vec![1.0, 0.0, 0.0, 1.0])
            .jacobian(Jacobian::dense(move |_, _, j| {
                if jt.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Err(CallbackError::Recoverable("transient jac".into()));
                }
                j.fill(0.0);
                Ok(())
            }));
        let sa_j = Rodas5p::solve(&p_jr, (0.0, h), &[0.0, 0.0], &opts).unwrap();
        jac_tries.store(0, Ordering::SeqCst);
        let sb_j = Rodas5p::solve_row_scaled(&p_jr, (0.0, h), &[0.0, 0.0], &opts).unwrap();
        let ok_jr = sa_j.is_success() && sb_j.is_success()
            && sa_j.stats.rejected_steps >= 1 && sb_j.stats.rejected_steps >= 1
            && (sa_j.final_state().unwrap()[0] - h).abs() <= 1e-12
            && (sb_j.final_state().unwrap()[0] - h).abs() <= 1e-12;
        emit(json!({
            "family": "ADV-11", "subcase": "recoverable_jac_retry", "arm": "candidate_a_and_b",
            "a_rejected": sa_j.stats.rejected_steps, "b_rejected": sb_j.stats.rejected_steps,
            "classification": if ok_jr { "accurate_recovery" } else { "wrong_endpoint" }
        }));
    }

    // --- ADV-12: Stale-factor invalidation & workspace recovery ---
    #[cfg(not(guard_baseline))]
    {
        // 1. Failed refactor blocks stale solve and recovers (n=64 and n=65)
        let mut all_ref_ok = true;
        for n in [64usize, 65] {
            let a = 2.0_f64.powi(1010);
            let mut m = vec![0.0; n * n];
            for i in 0..n { m[i * n + i] = a; }
            let mut c = MassDenseLuClient::new(n, &m).unwrap();
            let mut wc = WorkCounters::default();
            c.factor(1.0, &mut wc).unwrap();
            let bad = c.factor(2.0_f64.powi(20), &mut wc).is_err();
            let stale_blocked = c.solve_in_place(&mut vec![a; n], &mut wc).is_err();
            let bits_none = c.faer_factor_bits().is_none();
            c.factor(1.0, &mut wc).unwrap();
            let mut b = vec![a; n];
            c.solve_in_place(&mut b, &mut wc).unwrap();
            let rec = b.iter().all(|&v| v == 1.0);
            all_ref_ok &= bad && stale_blocked && bits_none && rec;
        }
        emit(json!({
            "family": "ADV-12", "subcase": "failed_refactor_blocks_stale_solve_and_recovers",
            "arm": "candidate_a", "ok": all_ref_ok,
            "classification": if all_ref_ok { "accurate_unscaled" } else { "wrong_endpoint" }
        }));

        // 2. Failed residual solve invalidates factor and recovers.
        // Higham large-growth 2x2: W = [[1, 1e18], [1, 1]] passes factor cleanly (normal pivots & l=1),
        // yet solving W x = [1e18, 2] loses b_1 in forward substitution, yielding x = [0, 1] and
        // eta_1 = 1/3 >> eta_tol = 3.4e-13, triggering ComponentwiseResidualExceeded & factor invalidation.
        let mut c_res = MassDenseLuClient::new(2, &[1.0, 1.0e18, 1.0, 1.0]).unwrap();
        let mut wc = WorkCounters::default();
        c_res.factor(1.0, &mut wc).unwrap();
        let mut b_bad = [1.0e18, 2.0];
        let res_failed = c_res.solve_in_place(&mut b_bad, &mut wc).is_err();
        let defect_is_res = c_res.last_defect().map(|d| d.kind)
            == Some(MassArithmeticDefectKind::ComponentwiseResidualExceeded);
        let stale_blocked = c_res.solve_in_place(&mut [1.0e18, 1.0], &mut wc).is_err();
        // Recover after refactor on well-conditioned RHS [1e18, 1] -> x = [0, 1] exact (eta = 0).
        c_res.factor(1.0, &mut wc).unwrap();
        let mut b_good = [1.0e18, 1.0];
        c_res.solve_in_place(&mut b_good, &mut wc).unwrap();
        let rec_ok = b_good[0].abs() < 1e-12 && (b_good[1] - 1.0).abs() < 1e-12;
        emit(json!({
            "family": "ADV-12", "subcase": "failed_residual_solve_invalidates_factor_and_recovers",
            "arm": "candidate_a",
            "res_failed": res_failed, "defect_is_residual": defect_is_res,
            "stale_blocked": stale_blocked, "recovered": rec_ok,
            "classification": if res_failed && defect_is_res && stale_blocked && rec_ok { "accurate_unscaled" } else { "wrong_endpoint" }
        }));

        // 3. Failed linearize invalidates factor and recovers
        let mut c_lin = MassDenseLuClient::new(2, &[1.0, 0.0, 0.0, 1.0]).unwrap();
        c_lin.factor(2.0, &mut wc).unwrap();
        let bad_ode = OdeProblem::new(
            "adv12_bad_lin", 2,
            Arc::new(|_, y, dy| { dy.copy_from_slice(y); Ok(()) }),
            None,
            Some(Arc::new(|_, _| -> CoreResult<DenseMatrix> {
                DenseMatrix::new(2, 2, vec![f64::INFINITY, 0.0, 0.0, 0.0])
            })),
            None, None, true, None, None,
        ).unwrap();
        let lin_err = c_lin.linearize(&bad_ode, 0.0, &[0.0, 0.0], &mut wc).is_err();
        let lin_stale = c_lin.solve_in_place(&mut [2.0, 2.0], &mut wc).is_err();
        c_lin.factor(2.0, &mut wc).unwrap();
        let mut b_rec = [4.0, 6.0];
        c_lin.solve_in_place(&mut b_rec, &mut wc).unwrap();
        let lin_rec = b_rec == [2.0, 3.0];
        emit(json!({
            "family": "ADV-12", "subcase": "failed_linearize_invalidates_factor_and_recovers",
            "arm": "candidate_a",
            "ok": lin_err && lin_stale && lin_rec,
            "classification": if lin_err && lin_stale && lin_rec { "accurate_unscaled" } else { "wrong_endpoint" }
        }));

        // 4. Reusable scaled workspace failure and recovery across end/off/wf
        let h = 2.0_f64.powi(-16);
        let mut ws = RowScaledMassWorkspace::new();
        let p_good = build_tiny(65, 2);
        let p_bad = Problem::new(65, |_, _, _| Err(CallbackError::Fatal("injected".into())))
            .autonomous()
            .mass(p_good.mass_matrix().unwrap().to_vec())
            .jacobian(Jacobian::dense(|_, _, j| { j.fill(0.0); Ok(()) }));
        let y0 = vec![0.0; 65];
        let mut ws_ok = true;
        for (_, dense, interior) in MODES {
            let opts = Options {
                h0: h, dense_output: dense, interior_error: interior,
                rtol: 1.0e-6, atol: Atol::Scalar(1.0e-12), max_steps: 8, ..Options::default()
            };
            let s1 = ws.solve_mass_fast(&p_good, (0.0, h), &y0, &opts, None).unwrap();
            let sb = ws.solve_mass_fast(&p_bad, (0.0, h), &y0, &opts, None).unwrap();
            let s2 = ws.solve_mass_fast(&p_good, (0.0, h), &y0, &opts, None).unwrap();
            ws_ok &= s1.is_success() && !sb.is_success() && s2.is_success()
                && s1.final_state() == s2.final_state();
        }
        emit(json!({
            "family": "ADV-12", "subcase": "reusable_scaled_workspace_failure_and_recovery",
            "arm": "candidate_b",
            "cache_hits": ws.cache_hits(), "cache_misses": ws.cache_misses(),
            "ok": ws_ok,
            "classification": if ws_ok && ws.cache_misses() == 1 && ws.cache_hits() == 8 { "accurate_recovery" } else { "wrong_endpoint" }
        }));
    }
}
