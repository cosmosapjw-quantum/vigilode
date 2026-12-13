//! Red regression suite for VIGILODE-RC-SAFE-MASS (C2).
//!
//! Covers finite false-success pathways across both public MassFast entry points
//! (`Rodas5p::solve` and `VigilODE::solve_mass_fast`) and all three modes
//! (`end`, dense `Off`, dense `WFilteredEnforce`):
//! - Tiny subnormal family (`2*mu`, `4*mu`, `4096*mu`, plus normal-W/subnormal-RHS at `h = 2^-55`)
//! - Split elimination-multiplier-loss family (`p = -100, -174, -175, -200`, plus non-pow2 `-174`)
//! - Within-row extreme ratio cancellation (`2^150` pair with `eta ~ 5e-17`)
//! - Existing A/B (`Diag`, `Block`) and DAE (`0, 1003, 1004, 1008, 1023`, `Hetero`, `Time`, `Alg`)

use rodas5p_core::{CoreResult, WorkCounters};
use rodas5p_integrators::stage_clients::{
    MassArithmeticDefectKind, MassDenseLuClient, MassSafetyMode,
};
use rodas5p_integrators::{OdeProblem, StageLinearSystem};
use std::sync::Arc;
use vigilode::mass_scaling::RowScaledMassWorkspace;
use vigilode::{
    Atol, CallbackError, InteriorError, Jacobian, Options, Problem, Rodas5p, Solution, VigilODE,
};

const LAMBDA: f64 = 0.5894751544057045;
const C_SPLIT: f64 = 1.0 - LAMBDA;

const MODES: [(&str, bool, InteriorError); 3] = [
    ("end", false, InteriorError::Off),
    ("off", true, InteriorError::Off),
    ("wf", true, InteriorError::WFilteredEnforce),
];

fn make_opts(h: f64, dense_output: bool, interior_error: InteriorError) -> Options {
    Options {
        h0: h,
        dense_output,
        interior_error,
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-12),
        max_steps: 8,
        ..Options::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn assert_apis_consistent_and_no_false_success(
    label: &str,
    problem: &Problem,
    t_end: f64,
    y0: &[f64],
    opts: &Options,
    exact: impl Fn(f64, usize) -> f64,
    tol: f64,
    must_succeed: bool,
) {
    let n = y0.len();
    let s_default = Rodas5p::solve(problem, (0.0, t_end), y0, opts)
        .unwrap_or_else(|e| panic!("{label}: Rodas5p::solve errored unexpectedly: {e}"));
    let s_fast = VigilODE::solve_mass_fast(problem, (0.0, t_end), y0, opts)
        .unwrap_or_else(|e| panic!("{label}: VigilODE::solve_mass_fast errored unexpectedly: {e}"));

    assert_eq!(
        s_default.status, s_fast.status,
        "{label}: Rodas5p::solve and VigilODE::solve_mass_fast status diverged"
    );
    assert_eq!(
        s_default.stats.route.driver_id, s_fast.stats.route.driver_id,
        "{label}: driver_id diverged"
    );
    assert_eq!(
        s_default.stats.counters, s_fast.stats.counters,
        "{label}: counters diverged"
    );
    assert_eq!(
        s_default.t.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        s_fast.t.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "{label}: t bits diverged"
    );
    for (a, b) in s_default.y.iter().zip(&s_fast.y) {
        assert_eq!(
            a.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            b.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "{label}: y bits diverged"
        );
    }

    check_one_solution(
        label,
        "Rodas5p::solve",
        &s_default,
        n,
        t_end,
        opts.dense_output,
        &exact,
        tol,
        must_succeed,
    );
    check_one_solution(
        label,
        "VigilODE::solve_mass_fast",
        &s_fast,
        n,
        t_end,
        opts.dense_output,
        &exact,
        tol,
        must_succeed,
    );
}

#[allow(clippy::too_many_arguments)]
fn check_one_solution(
    label: &str,
    api: &str,
    sol: &Solution,
    n: usize,
    t_end: f64,
    dense_output: bool,
    exact: &impl Fn(f64, usize) -> f64,
    tol: f64,
    must_succeed: bool,
) {
    let t_last = *sol.t.last().expect("nonempty times");
    assert!(t_last.is_finite() && (0.0..=t_end).contains(&t_last));
    let final_y = sol.final_state().expect("final state");
    assert_eq!(final_y.len(), n);
    assert!(final_y.iter().all(|v| v.is_finite()));

    if must_succeed {
        assert!(
            sol.is_success(),
            "{label} ({api}): expected accurate Success, got {:?}, stop={:?}",
            sol.status,
            sol.stats.stop
        );
    }
    if sol.is_success() {
        assert_eq!(
            t_last, t_end,
            "{label} ({api}): Success did not reach target time"
        );
        let start_k = if dense_output { 0 } else { 128 };
        for k in start_k..=128 {
            let tk = t_end * (k as f64 / 128.0);
            let yk = sol.at(tk).expect("sample at grid point");
            assert_eq!(yk.len(), n);
            for (i, &val) in yk.iter().enumerate() {
                let target = exact(tk, i);
                let err = (val - target).abs();
                assert!(
                    val.is_finite() && err <= tol,
                    "{label} ({api}): FALSE SUCCESS at k={k} t={tk:e} comp={i}: got={val:e} exact={target:e} err={err:e} > tol={tol:e}"
                );
            }
        }
    } else {
        assert!(
            sol.stats.stop.is_some() && t_last < t_end,
            "{label} ({api}): failed run must record stop before target time"
        );
    }
}

fn tiny_problem(n: usize, units: u64) -> Problem {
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

fn split_problem(n: usize, a: f64, b: f64) -> Problem {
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

#[test]
fn tiny_subnormal_cannot_produce_false_success() {
    let h = 2.0_f64.powi(-16);
    for n in [1usize, 64, 65, 180] {
        let y0 = vec![0.0; n];
        for units in [1u64, 2, 3, 4, 8, 16, 32, 256, 4096] {
            let p = tiny_problem(n, units);
            for (mode, dense, interior) in MODES {
                let opts = make_opts(h, dense, interior);
                let label = format!("Tiny({units}) n={n} mode={mode}");
                assert_apis_consistent_and_no_false_success(
                    &label,
                    &p,
                    h,
                    &y0,
                    &opts,
                    |t, _| t,
                    1.0e-12,
                    false,
                );
            }
        }
    }

    // ADV-08: h = 2^-39 (> default min_step 1e-12), M = 1737*mu makes W ≈ 2.226e-308 NORMAL
    // (1/W finite even on faer n=65, 180!), yet stage RHS quantization yields K8 = 0, WRMS = 0,
    // eta = 0 with 0.128% relative error (~1284x rtol=1e-6).
    let h_small = 2.0_f64.powi(-39);
    for n in [1usize, 64, 65, 180] {
        let y0 = vec![0.0; n];
        let p = tiny_problem(n, 1737);
        for (mode, dense, interior) in MODES {
            let opts = Options {
                h0: h_small,
                dense_output: dense,
                interior_error: interior,
                rtol: 1.0e-6,
                atol: Atol::Scalar(1.0e-18),
                max_steps: 8,
                ..Options::default()
            };
            let label = format!("ADV-08 Tiny(1737,h=2^-39) n={n} mode={mode}");
            assert_apis_consistent_and_no_false_success(
                &label,
                &p,
                h_small,
                &y0,
                &opts,
                |t, _| t,
                h_small * 1.0e-5,
                false,
            );
        }
    }
}

#[test]
fn split_multiplier_loss_cannot_produce_false_success() {
    let h = 2.0_f64.powi(-16);
    let exact_split = |t: f64, i: usize| match i {
        0 => -C_SPLIT * t,
        1 => t,
        _ => 0.0,
    };
    for n in [2usize, 64, 65, 180] {
        let y0 = vec![0.0; n];
        for p_exp in [-100, -174, -175, -200] {
            let p = split_problem(n, 2.0_f64.powi(900), 2.0_f64.powi(p_exp));
            let must_succeed = p_exp >= -174;
            for (mode, dense, interior) in MODES {
                let opts = make_opts(h, dense, interior);
                let label = format!("Split({p_exp}) n={n} mode={mode}");
                assert_apis_consistent_and_no_false_success(
                    &label,
                    &p,
                    h,
                    &y0,
                    &opts,
                    exact_split,
                    1.0e-12,
                    must_succeed,
                );
            }
        }

        // ADV-09: Non-power-of-two p = -174 where l_10 loses 52 mantissa bits.
        let p_nonpow2 = split_problem(n, 1.5 * 2.0_f64.powi(900), 1.3 * 2.0_f64.powi(-174));
        for (mode, dense, interior) in MODES {
            let opts = make_opts(h, dense, interior);
            let label = format!("ADV-09 SplitNonPow2(-174) n={n} mode={mode}");
            assert_apis_consistent_and_no_false_success(
                &label,
                &p_nonpow2,
                h,
                &y0,
                &opts,
                exact_split,
                1.0e-12,
                false,
            );
        }
    }
}

#[test]
fn within_row_extreme_cancellation_cannot_produce_false_success() {
    // ADV-07: M = [[1, 2^150, -2^150], [0, 1, 0], [0, 0, 1]] + I,
    // F(y) = [1, y_1, y_2, 0, ...], y(0) = [0, 1, 1, 0, ...], exact y_0(t) = t.
    let h = 2.0_f64.powi(-16);
    let s = 2.0_f64.powi(150);
    for n in [3usize, 64, 65, 180] {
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
        let exact = |t: f64, i: usize| match i {
            0 => t,
            1 | 2 => t.exp(),
            _ => 0.0,
        };
        for (mode, dense, interior) in MODES {
            let opts = make_opts(h, dense, interior);
            let label = format!("ADV-07 WithinRow2^150 n={n} mode={mode}");
            assert_apis_consistent_and_no_false_success(
                &label, &p, h, &y0, &opts, exact, 1.0e-12, false,
            );
        }
    }
}

#[test]
fn existing_ab_and_dae_contracts_preserved() {
    let h_short = 2.0_f64.powi(-16);
    let h_dae = 2.0_f64.powi(-18);
    for n in [64usize, 65] {
        // Diag (A) and Block (B)
        for block in [false, true] {
            let a = 2.0_f64.powi(if block { 1005 } else { 1010 });
            let mut m = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = a;
            }
            let mut f_vec = vec![a; n];
            if block {
                m[1] = a;
                m[n] = a;
                m[n + 1] = -a;
                f_vec.fill(0.0);
                f_vec[0] = a;
                f_vec[1] = -a;
            }
            let p = Problem::new(n, move |_, _, out| {
                out.copy_from_slice(&f_vec);
                Ok(())
            })
            .autonomous()
            .mass(m)
            .jacobian(Jacobian::dense(|_, _, j| {
                j.fill(0.0);
                Ok(())
            }));
            let y0 = vec![0.0; n];
            for (mode, dense, interior) in MODES {
                let opts = make_opts(h_short, dense, interior);
                let label = format!("{} n={n} mode={mode}", if block { "Block" } else { "Diag" });
                assert_apis_consistent_and_no_false_success(
                    &label,
                    &p,
                    h_short,
                    &y0,
                    &opts,
                    |t, i| if !block || i == 1 { t } else { 0.0 },
                    1.0e-12,
                    false,
                );
            }
        }

        // DAE p in {0, 1003, 1004, 1008, 1023}
        for p_exp in [0, 1003, 1004, 1008, 1023] {
            let a = 2.0_f64.powi(p_exp);
            let mut m = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = a;
            }
            m[n + 1] = 0.0;
            let p = Problem::new(n, move |_, y, f| {
                f.fill(0.0);
                f[0] = -a * y[0];
                f[1] = a * (y[0] * y[0] - y[1]);
                Ok(())
            })
            .autonomous()
            .mass(m)
            .jacobian(Jacobian::dense(move |_, y, j| {
                j.fill(0.0);
                j[0] = -a;
                j[n] = a * (2.0 * y[0]);
                j[n + 1] = -a;
                Ok(())
            }));
            let mut y0 = vec![0.0; n];
            y0[0] = 0.5;
            y0[1] = 0.25;
            let must_succeed = p_exp <= 1003;
            for (mode, dense, interior) in MODES {
                let opts = make_opts(h_dae, dense, interior);
                let label = format!("Dae({p_exp}) n={n} mode={mode}");
                assert_apis_consistent_and_no_false_success(
                    &label,
                    &p,
                    h_dae,
                    &y0,
                    &opts,
                    |t, i| {
                        let x = 0.5 * (-t).exp();
                        match i {
                            0 => x,
                            1 => x * x,
                            _ => 0.0,
                        }
                    },
                    1.0e-12,
                    must_succeed,
                );
            }
        }
    }
}

#[test]
fn candidate_b_recovers_tiny_split_dae_and_refuses_within_row_cancellation() {
    let h = 2.0_f64.powi(-16);
    for n in [1usize, 64, 65] {
        let p = tiny_problem(n, 2);
        let y0 = vec![0.0; n];
        for (_mode, dense, interior) in MODES {
            let opts = make_opts(h, dense, interior);
            let s_def = Rodas5p::solve_row_scaled(&p, (0.0, h), &y0, &opts).unwrap();
            let s_fast = VigilODE::solve_mass_fast_row_scaled(&p, (0.0, h), &y0, &opts).unwrap();
            assert!(s_def.is_success() && s_fast.is_success());
            assert_eq!(s_def.final_state(), s_fast.final_state());
            for &v in s_def.final_state().unwrap() {
                assert!((v - h).abs() <= 1.0e-15);
            }
        }
    }

    // Split(-175), Split(-200), and ADV-09 recover accurately under Candidate B.
    for n in [2usize, 64, 65] {
        let y0 = vec![0.0; n];
        for (a, b) in [
            (2.0_f64.powi(900), 2.0_f64.powi(-175)),
            (2.0_f64.powi(900), 2.0_f64.powi(-200)),
            (1.5 * 2.0_f64.powi(900), 1.3 * 2.0_f64.powi(-174)),
        ] {
            let p = split_problem(n, a, b);
            for (_mode, dense, interior) in MODES {
                let opts = make_opts(h, dense, interior);
                let s_def = Rodas5p::solve_row_scaled(&p, (0.0, h), &y0, &opts).unwrap();
                let s_fast =
                    VigilODE::solve_mass_fast_row_scaled(&p, (0.0, h), &y0, &opts).unwrap();
                assert!(s_def.is_success() && s_fast.is_success());
                let yf = s_def.final_state().unwrap();
                assert!((yf[0] + C_SPLIT * h).abs() <= 1.0e-15);
                assert!((yf[1] - h).abs() <= 1.0e-15);
                assert_eq!(yf, s_fast.final_state().unwrap());
            }
        }
    }

    // ADV-07 (within-row 2^150 cancellation) is STILL safely refused by Candidate B + Candidate A.
    let s = 2.0_f64.powi(150);
    let m = vec![1.0, s, -s, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let p_adv07 = Problem::new(3, |_, y, f| {
        f[0] = 1.0;
        f[1] = y[1];
        f[2] = y[2];
        Ok(())
    })
    .autonomous()
    .mass(m)
    .jacobian(Jacobian::dense(|_, _, j| {
        j.fill(0.0);
        j[4] = 1.0;
        j[8] = 1.0;
        Ok(())
    }));
    let opts = make_opts(h, false, InteriorError::Off);
    let s_b = Rodas5p::solve_row_scaled(&p_adv07, (0.0, h), &[0.0, 1.0, 1.0], &opts).unwrap();
    assert!(
        !s_b.is_success(),
        "Candidate B + Candidate A must safely refuse ADV-07 within-row cancellation"
    );
}

#[test]
fn stale_factor_invalidation_after_linearize_and_residual_failure() {
    let mut c =
        MassDenseLuClient::with_safety_mode(2, &[1.0, 0.0, 0.0, 1.0], MassSafetyMode::SafeDefault)
            .unwrap();
    let mut wc = WorkCounters::default();
    c.factor(2.0, &mut wc).unwrap();
    let mut b = [2.0, 4.0];
    c.solve_in_place(&mut b, &mut wc).unwrap();
    assert_eq!(b, [1.0, 2.0]);

    // Failed linearize (non-finite Jacobian) must invalidate stored factors.
    let bad_jac_ode = OdeProblem::new(
        "bad_jac",
        2,
        Arc::new(|_, y, dy| {
            dy.copy_from_slice(y);
            Ok(())
        }),
        None,
        Some(Arc::new(|_, _| -> CoreResult<rodas5p_core::DenseMatrix> {
            rodas5p_core::DenseMatrix::new(2, 2, vec![f64::NAN, 0.0, 0.0, 0.0])
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    assert!(
        c.linearize(&bad_jac_ode, 0.0, &[0.0, 0.0], &mut wc)
            .is_err()
    );
    assert_eq!(
        c.last_defect().map(|d| d.kind),
        Some(MassArithmeticDefectKind::NonFiniteJacobian)
    );
    assert!(c.solve_in_place(&mut [1.0, 1.0], &mut wc).is_err());

    // Recover after clean factor on zeroed Jacobian.
    c.factor(2.0, &mut wc).unwrap();
    let mut b2 = [6.0, 8.0];
    c.solve_in_place(&mut b2, &mut wc).unwrap();
    assert_eq!(b2, [3.0, 4.0]);

    // Workspace cache survives bad callback and recovers cleanly.
    let h = 2.0_f64.powi(-16);
    let opts = make_opts(h, true, InteriorError::WFilteredEnforce);
    let mut ws = RowScaledMassWorkspace::new();
    let p_good = tiny_problem(2, 4);
    let p_bad = Problem::new(2, |_, _, _| Err(CallbackError::Fatal("boom".into())))
        .autonomous()
        .mass(vec![f64::from_bits(4), 0.0, 0.0, f64::from_bits(4)])
        .jacobian(Jacobian::dense(|_, _, j| {
            j.fill(0.0);
            Ok(())
        }));
    let r1 = ws
        .solve_mass_fast(&p_good, (0.0, h), &[0.0, 0.0], &opts, None)
        .unwrap();
    assert!(r1.is_success());
    let r_bad = ws
        .solve_mass_fast(&p_bad, (0.0, h), &[0.0, 0.0], &opts, None)
        .unwrap();
    assert!(!r_bad.is_success());
    let r2 = ws
        .solve_mass_fast(&p_good, (0.0, h), &[0.0, 0.0], &opts, None)
        .unwrap();
    assert!(r2.is_success());
    assert_eq!(r1.final_state(), r2.final_state());
}
