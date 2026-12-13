//! H40 (`mass_safety`) permanent integration contracts for `VIGILODE-RC-PRODUCTION-DAG`.
//!
//! Covers all 7 H40 safety & domain contracts across BOTH public APIs (`Rodas5p::solve`,
//! `VigilODE::solve_mass_fast`) and opt-in Candidate B (`Rodas5p::solve_row_scaled*`,
//! `VigilODE::solve_mass_fast_row_scaled*`, `RowScaledMassWorkspace`):
//! 1. Multi-algebraic rows (`m_alg in {2, 4, 8}`) with consistent ICs (`<= 1e-11`),
//!    extreme-scaled Candidate B recovery, and inconsistent IC refusal (0 false successes).
//! 2. Algebraic zero-mass rows without producer hints cleanly refused (0 callbacks) vs
//!    hinted recovery.
//! 3. Producer-side scaling & producer-vanished controls (`M = 2^-1074, F = 2^-1076 = 0.0`
//!    and `F = 2^-1075 = 0.0`): solver never hallucinates recovery from flushed `0.0`.
//! 4. Nonautonomous mass-matrix ODEs & DAEs with `y`-dependent `f_t`: explicit `f_t` vs
//!    FD `f_t` consistency across endpoint, dense `Off`, and dense `WFilteredEnforce`.
//! 5. Dense output + events with mass matrix: `Rodas5p::solve` routes cleanly outside
//!    `mass_fast::admit` (`rodas5p-sequential-dense-v2`), while `VigilODE::solve_mass_fast`
//!    enforces explicit `MassFastRefusal::Events` / `InteriorEnforce` capability refusals.
//! 6. Extreme condition numbers `kappa(W) in {1e4, 1e8, 1e12, 1e16}`: accurate recovery vs
//!    explicit safe refusal with zero false successes.
//! 7. Large mixed dense + diagonal mass matrices `n in {64, 65, 180, 256}`: verifies
//!    `MassSafetyMode::SafeDefault`, strict Candidate B opt-in (default never silently
//!    rescales), workspace reuse, and zero false successes.

use rodas5p_core::WorkCounters;
use rodas5p_integrators::StageLinearSystem;
use rodas5p_integrators::stage_clients::{
    MassArithmeticDefectKind, MassDenseLuClient, MassSafetyMode,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use vigilode::mass_fast::MassFastRefusal;
use vigilode::mass_scaling::{MassScaleError, RowScalePlan, RowScaledMassWorkspace};
use vigilode::{
    Atol, Direction, InteriorError, Jacobian, Options, Problem, Rodas5p, Solution, SolveError,
    VigilODE,
};

const MODES: [(&str, bool, InteriorError); 3] = [
    ("end", false, InteriorError::Off),
    ("off", true, InteriorError::Off),
    ("wf", true, InteriorError::WFilteredEnforce),
];

const LAMBDA_SPLIT: f64 = 0.5894751544057045;
const C_SPLIT: f64 = 1.0 - LAMBDA_SPLIT;

fn assert_solutions_bit_equal(label: &str, a: &Solution, b: &Solution) {
    assert_eq!(a.status, b.status, "{label}: status diverged");
    assert_eq!(
        a.stats.route.driver_id, b.stats.route.driver_id,
        "{label}: driver_id diverged"
    );
    assert_eq!(
        a.stats.counters, b.stats.counters,
        "{label}: counters diverged"
    );
    assert_eq!(
        a.t.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        b.t.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "{label}: t bits diverged"
    );
    assert_eq!(a.y.len(), b.y.len(), "{label}: y length diverged");
    for (va, vb) in a.y.iter().zip(&b.y) {
        assert_eq!(
            va.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            vb.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "{label}: y bits diverged"
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn assert_accurate(
    label: &str,
    sol: &Solution,
    t_end: f64,
    dense_output: bool,
    exact: &impl Fn(f64, usize) -> f64,
    constraint: Option<&dyn Fn(f64, &[f64]) -> f64>,
    tol_end: f64,
    tol_dense: f64,
    tol_con: f64,
) {
    assert!(
        sol.is_success(),
        "{label}: expected Success, got {:?}, stop={:?}",
        sol.status,
        sol.stats.stop
    );
    assert_eq!(
        *sol.t.last().expect("nonempty times"),
        t_end,
        "{label}: did not reach t_end"
    );
    let start_k = if dense_output { 0 } else { 128 };
    for k in start_k..=128 {
        let tk = t_end * (k as f64 / 128.0);
        let yk = sol.at(tk).expect("sample");
        let bound = if k == 128 { tol_end } else { tol_dense };
        for (i, &v) in yk.iter().enumerate() {
            let ex = exact(tk, i);
            let err = (v - ex).abs();
            assert!(
                v.is_finite() && err <= bound,
                "{label}: k={k} t={tk:e} comp={i} got={v:e} exact={ex:e} err={err:e} > {bound:e}"
            );
        }
        if let Some(cf) = constraint {
            let ce = cf(tk, &yk).abs();
            assert!(
                ce.is_finite() && ce <= tol_con,
                "{label}: k={k} t={tk:e} constraint_err={ce:e} > {tol_con:e}"
            );
        }
    }
}

fn assert_safe_refusal(label: &str, sol: &Solution, t_end: f64) {
    assert!(
        !sol.is_success(),
        "{label}: expected safe refusal, got Success at {:?}",
        sol.t.last()
    );
    let last_t = *sol.t.last().expect("nonempty times");
    assert!(
        sol.stats.stop.is_some() && last_t < t_end,
        "{label}: refusal must record stop before t_end (last_t={last_t:e}, stop={:?})",
        sol.stats.stop
    );
}

// ---------------------------------------------------------------------------
// Suite 1: Multi-algebraic rows (2, 4, 8)
// ---------------------------------------------------------------------------

fn multi_alg_phi(k: usize, y: &[f64]) -> f64 {
    match k % 4 {
        0 => 0.5 + y[0] * y[0] + 0.25 * y[2],
        1 => 0.5 + y[1] + 0.4 * y[0] * y[3],
        2 => 0.5 + 0.5 * (y[2] * y[2] + y[3] * y[3]) + 0.2 * y[0],
        _ => 0.5 + y[0] * y[1] + 0.3 * y[3],
    }
}

fn multi_alg_phi_grad(k: usize, y: &[f64]) -> [f64; 4] {
    match k % 4 {
        0 => [2.0 * y[0], 0.0, 0.25, 0.0],
        1 => [0.4 * y[3], 1.0, 0.0, 0.4 * y[0]],
        2 => [0.2, 0.0, y[2], y[3]],
        _ => [y[1], y[0], 0.0, 0.3],
    }
}

fn multi_alg_exact(t: f64, i: usize, nonlinear_z: bool) -> f64 {
    let yd = [(-t).exp(), (-2.0 * t).exp(), t.cos(), t.sin()];
    if i < 4 {
        yd[i]
    } else {
        let phi = multi_alg_phi(i - 4, &yd);
        if nonlinear_z {
            -1.0 + (1.0 + 2.0 * phi).sqrt()
        } else {
            phi
        }
    }
}

fn build_multi_algebraic(
    m_alg: usize,
    nonlinear_z: bool,
    row_scales: Option<Vec<f64>>,
) -> (Problem, Vec<f64>, Vec<Option<f64>>) {
    let n = 4 + m_alg;
    let scales = row_scales.unwrap_or_else(|| vec![1.0; n]);
    let m_base: [[f64; 4]; 4] = [
        [2.0, 0.5, 0.0, 0.0],
        [0.5, 2.0, 0.0, 0.0],
        [0.0, 0.0, 1.5, 0.25],
        [0.0, 0.0, 0.25, 1.5],
    ];
    let mut mass = vec![0.0; n * n];
    for i in 0..4 {
        for j in 0..4 {
            mass[i * n + j] = scales[i] * m_base[i][j];
        }
    }
    let mut hints = vec![None; n];
    for i in 4..n {
        hints[i] = Some(scales[i]);
    }
    let scales_rhs = scales.clone();
    let scales_jac = scales;
    let p = Problem::new(n, move |_, y, f| {
        f.fill(0.0);
        let mut r = [0.0_f64; 8];
        for k in 0..m_alg {
            let zk = y[4 + k];
            let lhs = if nonlinear_z { zk + 0.5 * zk * zk } else { zk };
            r[k] = lhs - multi_alg_phi(k, y);
        }
        let mut g = [0.0_f64; 8];
        for k in 0..m_alg {
            let mut sum = 2.0 * r[k];
            if k > 0 {
                sum -= 0.25 * r[k - 1];
            }
            if k + 1 < m_alg {
                sum -= 0.25 * r[k + 1];
            }
            g[k] = sum;
        }
        let v = [-y[0], -2.0 * y[1], -y[3], y[2]];
        for i in 0..4 {
            let mut mv = 0.0;
            for j in 0..4 {
                mv += m_base[i][j] * v[j];
            }
            f[i] = scales_rhs[i] * (mv + if i == 0 { 0.05 * g[0] } else { 0.0 });
        }
        for k in 0..m_alg {
            f[4 + k] = scales_rhs[4 + k] * g[k];
        }
        Ok(())
    })
    .autonomous()
    .mass(mass)
    .jacobian(Jacobian::dense(move |_, y, jac| {
        jac.fill(0.0);
        let mut dphi = [[0.0_f64; 4]; 8];
        for k in 0..m_alg {
            dphi[k] = multi_alg_phi_grad(k, y);
        }
        let mut dg0_dy = vec![0.0_f64; n];
        for k in 0..m_alg {
            let mut row = vec![0.0_f64; n];
            let terms: [(Option<usize>, f64); 3] = [
                (k.checked_sub(1), -0.25),
                (Some(k), 2.0),
                (if k + 1 < m_alg { Some(k + 1) } else { None }, -0.25),
            ];
            for (opt_q, coeff) in terms {
                if let Some(q) = opt_q {
                    let dlhs = if nonlinear_z { 1.0 + y[4 + q] } else { 1.0 };
                    row[4 + q] += coeff * dlhs;
                    for j in 0..4 {
                        row[j] -= coeff * dphi[q][j];
                    }
                }
            }
            if k == 0 {
                dg0_dy.copy_from_slice(&row);
            }
            for j in 0..n {
                jac[(4 + k) * n + j] = scales_jac[4 + k] * row[j];
            }
        }
        let dv_dy: [[f64; 4]; 4] = [
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, -2.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        for i in 0..4 {
            let s = scales_jac[i];
            for j in 0..4 {
                let mut sum = 0.0;
                for l in 0..4 {
                    sum += m_base[i][l] * dv_dy[l][j];
                }
                jac[i * n + j] = s * sum;
            }
            if i == 0 {
                for j in 0..n {
                    jac[j] += s * 0.05 * dg0_dy[j];
                }
            }
        }
        Ok(())
    }));
    let y0 = (0..n)
        .map(|i| multi_alg_exact(0.0, i, nonlinear_z))
        .collect();
    (p, y0, hints)
}

#[test]
fn h40_multi_algebraic_consistent_scaled_and_inconsistent_ics() {
    let t_end = 0.5;
    for m_alg in [2usize, 4, 8] {
        let n = 4 + m_alg;
        let exact_nl = |t: f64, i: usize| multi_alg_exact(t, i, true);
        let con_nl = move |_t: f64, y: &[f64]| -> f64 {
            (0..m_alg)
                .map(|k| {
                    let zk = y[4 + k];
                    (zk + 0.5 * zk * zk - multi_alg_phi(k, y)).abs()
                })
                .fold(0.0_f64, f64::max)
        };

        let (p_unit, y0_cons, hints_unit) = build_multi_algebraic(m_alg, true, None);
        let mut ext_scales = vec![1.0; n];
        ext_scales[0] = 2.0_f64.powi(1005);
        ext_scales[1] = 2.0_f64.powi(-900);
        ext_scales[2] = 2.0_f64.powi(950);
        ext_scales[3] = 2.0_f64.powi(-950);
        for k in 0..m_alg {
            ext_scales[4 + k] = if k % 2 == 0 {
                2.0_f64.powi(-920 - (k as i32) * 5)
            } else {
                2.0_f64.powi(920 + (k as i32) * 5)
            };
        }
        let (p_ext, y0_ext, hints_ext) = build_multi_algebraic(m_alg, true, Some(ext_scales));
        let mut ws_unit = RowScaledMassWorkspace::new();
        let mut ws_ext = RowScaledMassWorkspace::new();

        for (mode, dense, interior) in MODES {
            let opts = Options {
                h0: 1.0e-2,
                dense_output: dense,
                interior_error: interior,
                rtol: 1.0e-13,
                atol: Atol::Scalar(1.0e-15),
                max_steps: 40_000,
                ..Options::default()
            };

            // Consistent unit-scale: A & B accurate <= 1e-11
            let sa_def = Rodas5p::solve(&p_unit, (0.0, t_end), &y0_cons, &opts).unwrap();
            let sa_fast =
                VigilODE::solve_mass_fast(&p_unit, (0.0, t_end), &y0_cons, &opts).unwrap();
            assert_solutions_bit_equal(&format!("malg{m_alg} unit A {mode}"), &sa_def, &sa_fast);
            assert_accurate(
                &format!("malg{m_alg} unit A {mode}"),
                &sa_def,
                t_end,
                dense,
                &exact_nl,
                Some(&con_nl),
                1.0e-11,
                1.0e-11,
                1.0e-11,
            );

            let sb_def = Rodas5p::solve_row_scaled_with_hints(
                &p_unit,
                (0.0, t_end),
                &y0_cons,
                &opts,
                Some(&hints_unit),
            )
            .unwrap();
            let sb_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(
                &p_unit,
                (0.0, t_end),
                &y0_cons,
                &opts,
                Some(&hints_unit),
            )
            .unwrap();
            let sb_ws = ws_unit
                .solve_mass_fast(&p_unit, (0.0, t_end), &y0_cons, &opts, Some(&hints_unit))
                .unwrap();
            assert_solutions_bit_equal(&format!("malg{m_alg} unit B {mode}"), &sb_def, &sb_fast);
            assert_solutions_bit_equal(&format!("malg{m_alg} unit WS {mode}"), &sb_def, &sb_ws);
            assert_accurate(
                &format!("malg{m_alg} unit B {mode}"),
                &sb_def,
                t_end,
                dense,
                &exact_nl,
                Some(&con_nl),
                1.0e-11,
                1.0e-11,
                1.0e-11,
            );

            // Consistent extreme-scale: A refuses, B + WS recover <= 1e-11
            let sa_ext = Rodas5p::solve(&p_ext, (0.0, t_end), &y0_ext, &opts).unwrap();
            let sa_ext_f = VigilODE::solve_mass_fast(&p_ext, (0.0, t_end), &y0_ext, &opts).unwrap();
            assert_solutions_bit_equal(&format!("malg{m_alg} ext A {mode}"), &sa_ext, &sa_ext_f);
            assert_safe_refusal(&format!("malg{m_alg} ext A {mode}"), &sa_ext, t_end);

            let sb_ext = Rodas5p::solve_row_scaled_with_hints(
                &p_ext,
                (0.0, t_end),
                &y0_ext,
                &opts,
                Some(&hints_ext),
            )
            .unwrap();
            let sb_ext_f = VigilODE::solve_mass_fast_row_scaled_with_hints(
                &p_ext,
                (0.0, t_end),
                &y0_ext,
                &opts,
                Some(&hints_ext),
            )
            .unwrap();
            let sb_ext_ws = ws_ext
                .solve_mass_fast(&p_ext, (0.0, t_end), &y0_ext, &opts, Some(&hints_ext))
                .unwrap();
            assert_solutions_bit_equal(&format!("malg{m_alg} ext B {mode}"), &sb_ext, &sb_ext_f);
            assert_solutions_bit_equal(&format!("malg{m_alg} ext WS {mode}"), &sb_ext, &sb_ext_ws);
            assert_accurate(
                &format!("malg{m_alg} ext B {mode}"),
                &sb_ext,
                t_end,
                dense,
                &exact_nl,
                Some(&con_nl),
                1.0e-11,
                1.0e-11,
                1.0e-11,
            );

            // Nonlinear inconsistent IC: refused across ALL modes & APIs with 0 accepted steps
            let mut y0_inc = y0_cons.clone();
            for k in 0..m_alg {
                y0_inc[4 + k] += 0.5;
            }
            let opts_inc = Options {
                h0: 1.0e-2,
                dense_output: dense,
                interior_error: interior,
                rtol: 1.0e-10,
                atol: Atol::Scalar(1.0e-12),
                max_steps: 2_000,
                ..Options::default()
            };
            let inc_a = Rodas5p::solve(&p_unit, (0.0, t_end), &y0_inc, &opts_inc).unwrap();
            let inc_af =
                VigilODE::solve_mass_fast(&p_unit, (0.0, t_end), &y0_inc, &opts_inc).unwrap();
            assert_solutions_bit_equal(&format!("malg{m_alg} inc A {mode}"), &inc_a, &inc_af);
            assert_safe_refusal(&format!("malg{m_alg} inc A {mode}"), &inc_a, t_end);
            assert_eq!(inc_a.stats.accepted_steps, 0);

            let inc_b = Rodas5p::solve_row_scaled_with_hints(
                &p_unit,
                (0.0, t_end),
                &y0_inc,
                &opts_inc,
                Some(&hints_unit),
            )
            .unwrap();
            let inc_bf = VigilODE::solve_mass_fast_row_scaled_with_hints(
                &p_unit,
                (0.0, t_end),
                &y0_inc,
                &opts_inc,
                Some(&hints_unit),
            )
            .unwrap();
            assert_solutions_bit_equal(&format!("malg{m_alg} inc B {mode}"), &inc_b, &inc_bf);
            assert_safe_refusal(&format!("malg{m_alg} inc B {mode}"), &inc_b, t_end);
            assert_eq!(inc_b.stats.accepted_steps, 0);
        }

        // Linear-in-z inconsistent IC refused under default WFilteredEnforce
        let (p_lin, mut y0_lin_inc, _) = build_multi_algebraic(m_alg, false, None);
        for k in 0..m_alg {
            y0_lin_inc[4 + k] += 0.5;
        }
        let opts_wf = Options {
            h0: 1.0e-2,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1.0e-10,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 2_000,
            ..Options::default()
        };
        let lin_a = Rodas5p::solve(&p_lin, (0.0, t_end), &y0_lin_inc, &opts_wf).unwrap();
        let lin_af =
            VigilODE::solve_mass_fast(&p_lin, (0.0, t_end), &y0_lin_inc, &opts_wf).unwrap();
        assert_solutions_bit_equal(&format!("malg{m_alg} lin inc wf"), &lin_a, &lin_af);
        assert_safe_refusal(&format!("malg{m_alg} lin inc wf"), &lin_a, t_end);
        assert_eq!(lin_a.stats.accepted_steps, 0);
    }
}

// ---------------------------------------------------------------------------
// Suite 2: Algebraic zero-mass rows without producer hint vs hinted
// ---------------------------------------------------------------------------

#[test]
fn h40_algebraic_zero_mass_row_hint_and_refusal_contract() {
    let t_end = 0.25;
    let opts = Options {
        h0: 2.0_f64.powi(-12),
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        rtol: 1.0e-12,
        atol: Atol::Scalar(1.0e-14),
        max_steps: 20_000,
        ..Options::default()
    };

    for (n, alg_rows) in [
        (2usize, vec![1usize]),
        (6, vec![4, 5]),
        (64, vec![1, 32, 63]),
        (65, vec![1, 32, 64]),
    ] {
        let s_alg = 2.0_f64.powi(-900);
        let s_diff = 2.0_f64.powi(900);
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_rhs = Arc::clone(&calls);

        let mut mass = vec![0.0; n * n];
        let mut is_alg = vec![false; n];
        for &r in &alg_rows {
            is_alg[r] = true;
        }
        for i in 0..n {
            if !is_alg[i] {
                mass[i * n + i] = if i == 0 { s_diff } else { 1.0 };
            }
        }
        let is_alg_rhs = is_alg.clone();
        let is_alg_jac = is_alg.clone();
        let p = Problem::new(n, move |_, y, f| {
            calls_rhs.fetch_add(1, Ordering::SeqCst);
            f.fill(0.0);
            f[0] = -s_diff * y[0];
            for i in 1..n {
                f[i] = if is_alg_rhs[i] {
                    s_alg * (y[i] - y[0] * y[0])
                } else {
                    -y[i]
                };
            }
            Ok(())
        })
        .autonomous()
        .mass(mass.clone())
        .jacobian(Jacobian::dense(move |_, y, jac| {
            jac.fill(0.0);
            jac[0] = -s_diff;
            for i in 1..n {
                if is_alg_jac[i] {
                    jac[i * n] = -2.0 * s_alg * y[0];
                    jac[i * n + i] = s_alg;
                } else {
                    jac[i * n + i] = -1.0;
                }
            }
            Ok(())
        }));

        let mut y0 = vec![0.0; n];
        y0[0] = 0.8;
        for &r in &alg_rows {
            y0[r] = 0.64;
        }

        let first = alg_rows[0];
        assert!(matches!(
            RowScalePlan::from_mass(n, &mass, None),
            Err(MassScaleError::ZeroMassAndHintRow { row }) if row == first
        ));
        assert!(matches!(
            Rodas5p::solve_row_scaled(&p, (0.0, t_end), &y0, &opts),
            Err(SolveError::InvalidInput(_))
        ));
        assert!(matches!(
            VigilODE::solve_mass_fast_row_scaled(&p, (0.0, t_end), &y0, &opts),
            Err(SolveError::InvalidInput(_))
        ));
        let mut ws = RowScaledMassWorkspace::new();
        assert!(matches!(
            ws.solve_mass_fast(&p, (0.0, t_end), &y0, &opts, None),
            Err(SolveError::InvalidInput(_))
        ));
        let mut zero_h = vec![None; n];
        zero_h[first] = Some(0.0);
        assert!(matches!(
            RowScalePlan::from_mass(n, &mass, Some(&zero_h)),
            Err(MassScaleError::ZeroMassAndHintRow { row }) if row == first
        ));
        let mut nan_h = vec![None; n];
        nan_h[first] = Some(f64::NAN);
        assert!(matches!(
            RowScalePlan::from_mass(n, &mass, Some(&nan_h)),
            Err(MassScaleError::NonFiniteInput { row }) if row == first
        ));
        if alg_rows.len() > 1 {
            let mut partial = vec![None; n];
            partial[first] = Some(s_alg);
            let second = alg_rows[1];
            assert!(matches!(
                RowScalePlan::from_mass(n, &mass, Some(&partial)),
                Err(MassScaleError::ZeroMassAndHintRow { row }) if row == second
            ));
        }
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "n={n}: unhinted setup refusal must not invoke RHS callbacks"
        );

        // Default Candidate A safely refuses extreme scale; hinted Candidate B succeeds <= 1e-11
        let sa = Rodas5p::solve(&p, (0.0, t_end), &y0, &opts).unwrap();
        let sa_f = VigilODE::solve_mass_fast(&p, (0.0, t_end), &y0, &opts).unwrap();
        assert_solutions_bit_equal(&format!("hint default n={n}"), &sa, &sa_f);
        assert_safe_refusal(&format!("hint default n={n}"), &sa, t_end);

        let mut hints = vec![None; n];
        for &r in &alg_rows {
            hints[r] = Some(s_alg);
        }
        let sb = Rodas5p::solve_row_scaled_with_hints(&p, (0.0, t_end), &y0, &opts, Some(&hints))
            .unwrap();
        let sb_f = VigilODE::solve_mass_fast_row_scaled_with_hints(
            &p,
            (0.0, t_end),
            &y0,
            &opts,
            Some(&hints),
        )
        .unwrap();
        let sb_ws = ws
            .solve_mass_fast(&p, (0.0, t_end), &y0, &opts, Some(&hints))
            .unwrap();
        assert_solutions_bit_equal(&format!("hint B n={n}"), &sb, &sb_f);
        assert_solutions_bit_equal(&format!("hint WS n={n}"), &sb, &sb_ws);
        let is_alg_ex = is_alg.clone();
        let exact = move |t: f64, i: usize| {
            let x = 0.8 * (-t).exp();
            if i == 0 {
                x
            } else if is_alg_ex[i] {
                x * x
            } else {
                0.0
            }
        };
        assert_accurate(
            &format!("hinted B n={n}"),
            &sb,
            t_end,
            true,
            &exact,
            None,
            1.0e-11,
            1.0e-11,
            1.0e-11,
        );
    }
}

// ---------------------------------------------------------------------------
// Suite 3: Producer-side scaling & producer-vanished control
// ---------------------------------------------------------------------------

#[test]
fn h40_producer_scaling_and_vanished_control_no_hallucination() {
    let mu = f64::from_bits(1); // 2^-1074
    let f_quarter = mu / 4.0; // 2^-1076 == 0.0
    let f_half = mu / 2.0; // 2^-1075 == 0.0
    assert_eq!(f_quarter.to_bits(), 0u64);
    assert_eq!(f_half.to_bits(), 0u64);
    let h = 2.0_f64.powi(-16);

    for (flushed_val, true_slope) in [(f_quarter, 0.25_f64), (f_half, 0.50_f64)] {
        for n in [1usize, 2, 64, 65] {
            let mut mass = vec![0.0; n * n];
            let mut eye = vec![0.0; n * n];
            for i in 0..n {
                mass[i * n + i] = mu;
                eye[i * n + i] = 1.0;
            }
            let p_raw = Problem::new(n, move |_, _, f| {
                f.fill(flushed_val);
                Ok(())
            })
            .autonomous()
            .mass(mass)
            .jacobian(Jacobian::dense(|_, _, j| {
                j.fill(0.0);
                Ok(())
            }));
            let plan = RowScalePlan::fixed(&vec![-1074i32; n]).unwrap();
            let p_pre = plan
                .build_prescaled_problem(
                    eye,
                    Arc::new(move |_, _, f| {
                        f.fill(true_slope);
                        Ok(())
                    }),
                    Some(Arc::new(|_, _, j| {
                        j.fill(0.0);
                        Ok(())
                    })),
                    None,
                    true,
                )
                .unwrap();

            let y0 = vec![0.0; n];
            let mut ws = RowScaledMassWorkspace::new();
            for (mode, dense, interior) in MODES {
                let opts = Options {
                    h0: h,
                    dense_output: dense,
                    interior_error: interior,
                    rtol: 1.0e-8,
                    atol: Atol::Scalar(1.0e-14),
                    max_steps: 16,
                    ..Options::default()
                };

                // Candidate A safely refuses raw vanished problem
                let sa = Rodas5p::solve(&p_raw, (0.0, h), &y0, &opts).unwrap();
                let sa_f = VigilODE::solve_mass_fast(&p_raw, (0.0, h), &y0, &opts).unwrap();
                assert_solutions_bit_equal(&format!("vanished A n={n} {mode}"), &sa, &sa_f);
                assert_safe_refusal(&format!("vanished A n={n} {mode}"), &sa, h);

                // Candidate B solves represented 1*y'=0 -> EXACT 0.0 (never hallucinates true_slope*h!)
                let sb = Rodas5p::solve_row_scaled(&p_raw, (0.0, h), &y0, &opts).unwrap();
                let sb_f =
                    VigilODE::solve_mass_fast_row_scaled(&p_raw, (0.0, h), &y0, &opts).unwrap();
                let sb_ws = ws
                    .solve_mass_fast(&p_raw, (0.0, h), &y0, &opts, None)
                    .unwrap();
                assert_solutions_bit_equal(&format!("vanished B n={n} {mode}"), &sb, &sb_f);
                assert_solutions_bit_equal(&format!("vanished WS n={n} {mode}"), &sb, &sb_ws);
                assert!(sb.is_success());
                assert!(
                    sb.final_state().unwrap().iter().all(|&v| v == 0.0),
                    "solver must NEVER hallucinate recovery from flushed 0.0"
                );

                // Producer pre-scaled recovers exact true_slope * t <= 1e-15
                let sp = Rodas5p::solve(&p_pre, (0.0, h), &y0, &opts).unwrap();
                let sp_f = VigilODE::solve_mass_fast(&p_pre, (0.0, h), &y0, &opts).unwrap();
                assert_solutions_bit_equal(&format!("prescaled n={n} {mode}"), &sp, &sp_f);
                assert_accurate(
                    &format!("prescaled n={n} {mode}"),
                    &sp,
                    h,
                    dense,
                    &move |t, _| true_slope * t,
                    None,
                    1.0e-15,
                    1.0e-15,
                    0.0,
                );
            }
        }
    }

    // High-scale producer overflow boundary at 2^1023
    let s = 2.0_f64.powi(1023);
    let p_1023 = Problem::new(2, move |t, y, f| {
        f[0] = s * (2.0 * (2.0 * t).cos()) - s * (y[0] - (2.0 * t).sin());
        f[1] = -y[1];
        Ok(())
    })
    .mass(vec![s, 0.0, 0.0, 1.0])
    .jacobian(Jacobian::dense(move |_, _, j| {
        j.copy_from_slice(&[-s, 0.0, 0.0, -1.0]);
        Ok(())
    }))
    .time_derivative(move |t, _, ft| {
        ft[0] = s * (-4.0 * (2.0 * t).sin() + 2.0 * (2.0 * t).cos());
        ft[1] = 0.0;
        Ok(())
    });
    let opts = Options {
        h0: 1.0e-2,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        rtol: 1.0e-12,
        atol: Atol::Scalar(1.0e-14),
        max_steps: 20_000,
        ..Options::default()
    };
    assert_safe_refusal(
        "2^1023 A",
        &Rodas5p::solve(&p_1023, (0.0, 0.25), &[0.0, 0.0], &opts).unwrap(),
        0.25,
    );
    assert_safe_refusal(
        "2^1023 B",
        &Rodas5p::solve_row_scaled(&p_1023, (0.0, 0.25), &[0.0, 0.0], &opts).unwrap(),
        0.25,
    );
    let p_1023_pre = RowScalePlan::fixed(&[1023, 0])
        .unwrap()
        .build_prescaled_problem(
            vec![1.0, 0.0, 0.0, 1.0],
            Arc::new(|t, y, f| {
                f[0] = 2.0 * (2.0 * t).cos() - (y[0] - (2.0 * t).sin());
                f[1] = -y[1];
                Ok(())
            }),
            Some(Arc::new(|_, _, j| {
                j.copy_from_slice(&[-1.0, 0.0, 0.0, -1.0]);
                Ok(())
            })),
            Some(Arc::new(|t, _, ft| {
                ft[0] = -4.0 * (2.0 * t).sin() + 2.0 * (2.0 * t).cos();
                ft[1] = 0.0;
                Ok(())
            })),
            false,
        )
        .unwrap();
    let sp = Rodas5p::solve(&p_1023_pre, (0.0, 0.25), &[0.0, 0.0], &opts).unwrap();
    assert_accurate(
        "2^1023 prescaled",
        &sp,
        0.25,
        true,
        &|t, i| if i == 0 { (2.0 * t).sin() } else { 0.0 },
        None,
        1.0e-11,
        1.0e-11,
        0.0,
    );
}

// ---------------------------------------------------------------------------
// Suite 4: Nonautonomous mass-matrix ODEs/DAEs (explicit f_t vs FD f_t)
// ---------------------------------------------------------------------------

fn nonaut_exact(t: f64, i: usize) -> f64 {
    let y0 = 1.0 + 0.3 * (2.0 * t).sin();
    let y1 = 0.8 + 0.2 * (3.0 * t).cos();
    match i {
        0 => y0,
        1 => y1,
        2 => y0 * y0 + 0.25 * (4.0 * t).sin() * y1,
        _ => 0.0,
    }
}

fn build_nonaut(
    n: usize,
    is_dae: bool,
    scales: [f64; 3],
    explicit_jac: bool,
    explicit_ft: bool,
) -> (Problem, Vec<f64>, Vec<Option<f64>>) {
    let [s0, s1, s2] = scales;
    let mut mass = vec![0.0; n * n];
    mass[0] = s0 * 2.0;
    mass[1] = s0 * 0.5;
    mass[n] = s1 * 0.5;
    mass[n + 1] = s1 * 1.5;
    mass[2 * n + 2] = if is_dae { 0.0 } else { s2 * 1.25 };
    for i in 3..n {
        mass[i * n + i] = 1.0;
    }
    let mut hints = vec![None; n];
    if is_dae {
        hints[2] = Some(s2);
    }
    let mut p = Problem::new(n, move |t, y, f| {
        f.fill(0.0);
        let y0_ex = 1.0 + 0.3 * (2.0 * t).sin();
        let dy0_ex = 0.6 * (2.0 * t).cos();
        let y1_ex = 0.8 + 0.2 * (3.0 * t).cos();
        let dy1_ex = -0.6 * (3.0 * t).sin();
        let a_t = 1.0 + 0.4 * (2.0 * t).cos();
        f[0] = s0 * ((2.0 * dy0_ex + 0.5 * dy1_ex) - a_t * (y[0] - y0_ex));
        f[1] = s1 * ((0.5 * dy0_ex + 1.5 * dy1_ex) - a_t * (y[1] - y1_ex));
        if is_dae {
            f[2] = s2 * (y[2] - y[0] * y[0] - 0.25 * (4.0 * t).sin() * y[1]);
        } else {
            let y2_ex = y0_ex * y0_ex + 0.25 * (4.0 * t).sin() * y1_ex;
            let dy2_ex =
                2.0 * y0_ex * dy0_ex + (4.0 * t).cos() * y1_ex + 0.25 * (4.0 * t).sin() * dy1_ex;
            f[2] = s2 * (1.25 * dy2_ex - a_t * (y[2] - y2_ex));
        }
        for i in 3..n {
            f[i] = -y[i];
        }
        Ok(())
    })
    .mass(mass);
    if explicit_jac {
        p = p.jacobian(Jacobian::dense(move |t, y, jac| {
            jac.fill(0.0);
            let a_t = 1.0 + 0.4 * (2.0 * t).cos();
            jac[0] = -s0 * a_t;
            jac[n + 1] = -s1 * a_t;
            if is_dae {
                jac[2 * n] = -2.0 * s2 * y[0];
                jac[2 * n + 1] = -0.25 * s2 * (4.0 * t).sin();
                jac[2 * n + 2] = s2;
            } else {
                jac[2 * n + 2] = -s2 * a_t;
            }
            for i in 3..n {
                jac[i * n + i] = -1.0;
            }
            Ok(())
        }));
    }
    if explicit_ft {
        p = p.time_derivative(move |t, y, ft| {
            ft.fill(0.0);
            let y0_ex = 1.0 + 0.3 * (2.0 * t).sin();
            let dy0_ex = 0.6 * (2.0 * t).cos();
            let d2y0_ex = -1.2 * (2.0 * t).sin();
            let y1_ex = 0.8 + 0.2 * (3.0 * t).cos();
            let dy1_ex = -0.6 * (3.0 * t).sin();
            let d2y1_ex = -1.8 * (3.0 * t).cos();
            let a_t = 1.0 + 0.4 * (2.0 * t).cos();
            let da_t = -0.8 * (2.0 * t).sin();
            ft[0] = s0 * ((2.0 * d2y0_ex + 0.5 * d2y1_ex) + a_t * dy0_ex - da_t * (y[0] - y0_ex));
            ft[1] = s1 * ((0.5 * d2y0_ex + 1.5 * d2y1_ex) + a_t * dy1_ex - da_t * (y[1] - y1_ex));
            if is_dae {
                ft[2] = s2 * (-(4.0 * t).cos() * y[1]);
            } else {
                let y2_ex = y0_ex * y0_ex + 0.25 * (4.0 * t).sin() * y1_ex;
                let dy2_ex = 2.0 * y0_ex * dy0_ex
                    + (4.0 * t).cos() * y1_ex
                    + 0.25 * (4.0 * t).sin() * dy1_ex;
                let d2y2_ex = 2.0 * (dy0_ex * dy0_ex + y0_ex * d2y0_ex)
                    - 4.0 * (4.0 * t).sin() * y1_ex
                    + 2.0 * (4.0 * t).cos() * dy1_ex
                    + 0.25 * (4.0 * t).sin() * d2y1_ex;
                ft[2] = s2 * (1.25 * d2y2_ex + a_t * dy2_ex - da_t * (y[2] - y2_ex));
            }
            Ok(())
        });
    }
    let mut y0 = vec![0.0; n];
    for i in 0..3 {
        y0[i] = nonaut_exact(0.0, i);
    }
    (p, y0, hints)
}

#[test]
fn h40_nonautonomous_explicit_vs_fd_ft_consistency() {
    let t_end = 0.5;
    let con_dae = |t: f64, y: &[f64]| (y[2] - y[0] * y[0] - 0.25 * (4.0 * t).sin() * y[1]).abs();
    for is_dae in [false, true] {
        for n in [3usize, 64, 65] {
            for (mode, dense, interior) in MODES {
                let opts = Options {
                    h0: 1.0e-2,
                    dense_output: dense,
                    interior_error: interior,
                    rtol: 1.0e-12,
                    atol: Atol::Scalar(1.0e-14),
                    max_steps: 40_000,
                    ..Options::default()
                };
                let tol_d = if mode == "off" { 1.0e-8 } else { 1.0e-10 };
                let c_opt: Option<&dyn Fn(f64, &[f64]) -> f64> =
                    if is_dae { Some(&con_dae) } else { None };
                let (p_ex, y0, _) = build_nonaut(n, is_dae, [1.0, 1.0, 1.0], true, true);
                let (p_fd, _, _) = build_nonaut(n, is_dae, [1.0, 1.0, 1.0], true, false);
                let (p_both, _, _) = build_nonaut(n, is_dae, [1.0, 1.0, 1.0], false, false);

                let s_ex = Rodas5p::solve(&p_ex, (0.0, t_end), &y0, &opts).unwrap();
                let s_ex_f = VigilODE::solve_mass_fast(&p_ex, (0.0, t_end), &y0, &opts).unwrap();
                let s_fd = Rodas5p::solve(&p_fd, (0.0, t_end), &y0, &opts).unwrap();
                let s_fd_f = VigilODE::solve_mass_fast(&p_fd, (0.0, t_end), &y0, &opts).unwrap();
                let s_both = Rodas5p::solve(&p_both, (0.0, t_end), &y0, &opts).unwrap();
                let s_both_f =
                    VigilODE::solve_mass_fast(&p_both, (0.0, t_end), &y0, &opts).unwrap();

                assert_solutions_bit_equal("nonaut ex", &s_ex, &s_ex_f);
                assert_solutions_bit_equal("nonaut fd", &s_fd, &s_fd_f);
                assert_solutions_bit_equal("nonaut both", &s_both, &s_both_f);
                for (lbl, sol) in [("ex", &s_ex), ("fd", &s_fd), ("both", &s_both)] {
                    assert_accurate(
                        &format!("nonaut dae={is_dae} n={n} {mode} {lbl}"),
                        sol,
                        t_end,
                        dense,
                        &nonaut_exact,
                        c_opt,
                        1.0e-11,
                        tol_d,
                        tol_d,
                    );
                }
                let start_k = if dense { 0 } else { 128 };
                let mut max_diff = 0.0_f64;
                for k in start_k..=128 {
                    let tk = t_end * (k as f64 / 128.0);
                    let ya = s_ex.at(tk).unwrap();
                    let yb = s_fd.at(tk).unwrap();
                    for (a, b) in ya.iter().zip(&yb) {
                        max_diff = max_diff.max((a - b).abs());
                    }
                }
                assert!(
                    max_diff <= 1.0e-10,
                    "explicit_ft vs fd_ft diverged: {max_diff:e} (dae={is_dae} n={n} {mode})"
                );
            }
        }
    }

    // Extreme-scaled nonautonomous DAE: Candidate A refuses; Candidate B recovers both explicit & FD f_t
    let scales = [2.0_f64.powi(1000), 2.0_f64.powi(-900), 2.0_f64.powi(-850)];
    let mut ws = RowScaledMassWorkspace::new();
    for explicit_ft in [true, false] {
        let (p_ext, y0, hints) = build_nonaut(65, true, scales, true, explicit_ft);
        let opts = Options {
            h0: 1.0e-2,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1.0e-12,
            atol: Atol::Scalar(1.0e-14),
            max_steps: 40_000,
            ..Options::default()
        };
        let sa = Rodas5p::solve(&p_ext, (0.0, t_end), &y0, &opts).unwrap();
        assert_safe_refusal("nonaut ext A", &sa, t_end);
        let sb =
            Rodas5p::solve_row_scaled_with_hints(&p_ext, (0.0, t_end), &y0, &opts, Some(&hints))
                .unwrap();
        let sb_ws = ws
            .solve_mass_fast(&p_ext, (0.0, t_end), &y0, &opts, Some(&hints))
            .unwrap();
        assert_solutions_bit_equal("nonaut ext B vs WS", &sb, &sb_ws);
        assert_accurate(
            "nonaut ext B",
            &sb,
            t_end,
            true,
            &nonaut_exact,
            Some(&con_dae),
            1.0e-11,
            1.0e-10,
            1.0e-10,
        );
    }
}

// ---------------------------------------------------------------------------
// Suite 5: Dense output + events with mass matrix
// ---------------------------------------------------------------------------

#[test]
fn h40_dense_output_and_events_routing_and_mass_fast_boundary() {
    let t_end = 1.5;
    let t_ev0 = 2.0_f64.ln();
    let t_ev1 = std::f64::consts::FRAC_PI_3;
    let exact = |t: f64, i: usize| {
        let y0 = (-t).exp();
        let y1 = t.cos();
        match i {
            0 => y0,
            1 => y1,
            2 => y0 * y0 + 0.5 * y1,
            _ => 0.0,
        }
    };

    for (terminal, scales) in [
        (false, [1.0, 1.0, 1.0]),
        (true, [1.0, 1.0, 1.0]),
        (
            true,
            [2.0_f64.powi(900), 2.0_f64.powi(-900), 2.0_f64.powi(-850)],
        ),
    ] {
        let [s0, s1, s2] = scales;
        let p = Problem::new(3, move |t, y, f| {
            let dy0 = -y[0];
            let dy1 = -t.sin();
            f[0] = s0 * (2.0 * dy0 + 0.5 * dy1);
            f[1] = s1 * (0.5 * dy0 + 1.5 * dy1);
            f[2] = s2 * (y[2] - y[0] * y[0] - 0.5 * y[1]);
            Ok(())
        })
        .mass(vec![
            s0 * 2.0,
            s0 * 0.5,
            0.0,
            s1 * 0.5,
            s1 * 1.5,
            0.0,
            0.0,
            0.0,
            0.0,
        ])
        .jacobian(Jacobian::dense(move |_, y, j| {
            j.copy_from_slice(&[
                -2.0 * s0,
                0.0,
                0.0,
                -0.5 * s1,
                0.0,
                0.0,
                -2.0 * s2 * y[0],
                -0.5 * s2,
                s2,
            ]);
            Ok(())
        }))
        .time_derivative(move |t, _, ft| {
            ft[0] = s0 * (-0.5 * t.cos());
            ft[1] = s1 * (-1.5 * t.cos());
            ft[2] = 0.0;
            Ok(())
        })
        .event(|_, y| y[0] - 0.5, Direction::Down);
        let p = if terminal {
            p.terminal_event(|_, y| y[1] - 0.5, Direction::Down)
        } else {
            p.event(|_, y| y[1] - 0.5, Direction::Down)
        };
        let y0 = [1.0, 1.0, 1.5];
        let hints = [None, None, Some(s2)];
        let opts = Options {
            h0: 1.0e-2,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1.0e-12,
            atol: Atol::Scalar(1.0e-14),
            max_steps: 20_000,
            ..Options::default()
        };

        // Explicit capability boundary refusal on all MassFast entries
        match VigilODE::solve_mass_fast(&p, (0.0, t_end), &y0, &opts) {
            Err(SolveError::InvalidInput(msg)) => {
                assert!(msg.contains(MassFastRefusal::Events.as_str()), "{msg}")
            }
            other => panic!("expected Events refusal, got {:?}", other.map(|s| s.status)),
        }
        match VigilODE::solve_mass_fast_row_scaled_with_hints(
            &p,
            (0.0, t_end),
            &y0,
            &opts,
            Some(&hints),
        ) {
            Err(SolveError::InvalidInput(msg)) => {
                assert!(msg.contains(MassFastRefusal::Events.as_str()), "{msg}")
            }
            other => panic!(
                "expected Events refusal on row_scaled fast, got {:?}",
                other.map(|s| s.status)
            ),
        }
        let mut ws = RowScaledMassWorkspace::new();
        match ws.solve_mass_fast(&p, (0.0, t_end), &y0, &opts, Some(&hints)) {
            Err(SolveError::InvalidInput(msg)) => {
                assert!(msg.contains(MassFastRefusal::Events.as_str()), "{msg}")
            }
            other => panic!(
                "expected Events refusal on workspace, got {:?}",
                other.map(|s| s.status)
            ),
        }
        assert!(matches!(
            Rodas5p::solve(
                &p,
                (0.0, t_end),
                &y0,
                &Options {
                    dense_output: false,
                    ..opts.clone()
                }
            ),
            Err(SolveError::Unsupported(_))
        ));

        // Clean fallback routing to sequential dense driver
        let is_ext = s0 != 1.0;
        let sol = if is_ext {
            Rodas5p::solve_row_scaled_with_hints(&p, (0.0, t_end), &y0, &opts, Some(&hints))
                .unwrap()
        } else {
            Rodas5p::solve(&p, (0.0, t_end), &y0, &opts).unwrap()
        };
        assert!(sol.is_success());
        assert_eq!(sol.stats.route.driver_id, "rodas5p-sequential-dense-v2");
        if !is_ext {
            let (sol_m, why) = VigilODE::solve_mass(&p, (0.0, t_end), &y0, &opts).unwrap();
            assert_eq!(why, Some(MassFastRefusal::Events));
            assert_solutions_bit_equal("events solve_mass fallback", &sol, &sol_m);
        }
        assert_eq!(sol.events.len(), 2);
        assert!((sol.events[0].t - t_ev0).abs() <= 1.0e-11);
        assert!((sol.events[1].t - t_ev1).abs() <= 1.0e-11);
        for ev in &sol.events {
            assert_eq!(ev.direction, Direction::Down);
            for i in 0..3 {
                assert!((ev.y[i] - exact(ev.t, i)).abs() <= 1.0e-11);
            }
        }
        let expected_last = if terminal { t_ev1 } else { t_end };
        assert!((*sol.t.last().unwrap() - expected_last).abs() <= 1.0e-11);
    }
}

// ---------------------------------------------------------------------------
// Suite 6: Extreme condition numbers kappa(W) in {1e4, 1e8, 1e12, 1e16}
// ---------------------------------------------------------------------------

#[test]
fn h40_extreme_condition_numbers_recovery_vs_safe_refusal() {
    let h = 2.0_f64.powi(-12);
    let t_end = 0.25;
    let exact_2 = |t: f64, i: usize| match i {
        0 => (-t).exp(),
        1 => (-2.0 * t).exp(),
        _ => 0.0,
    };

    for kappa in [1.0e4_f64, 1.0e8, 1.0e12, 1.0e16] {
        // 6a. Row-equilibratable: accurate across all kappa in {1e4..1e16}
        for n in [2usize, 64] {
            let mut m = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = 1.0;
            }
            m[0] = 2.0;
            m[1] = 1.0;
            m[n] = kappa;
            m[n + 1] = 2.0 * kappa;
            let p = Problem::new(n, move |_, y, f| {
                f.fill(0.0);
                f[0] = -2.0 * y[0] - 2.0 * y[1];
                f[1] = kappa * (-y[0] - 4.0 * y[1]);
                for i in 2..n {
                    f[i] = -y[i];
                }
                Ok(())
            })
            .autonomous()
            .mass(m)
            .jacobian(Jacobian::dense(move |_, _, j| {
                j.fill(0.0);
                j[0] = -2.0;
                j[1] = -2.0;
                j[n] = -kappa;
                j[n + 1] = -4.0 * kappa;
                for i in 2..n {
                    j[i * n + i] = -1.0;
                }
                Ok(())
            }));
            let mut y0 = vec![0.0; n];
            y0[0] = 1.0;
            y0[1] = 1.0;
            let opts = Options {
                h0: h,
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                rtol: 1.0e-11,
                atol: Atol::Scalar(1.0e-13),
                max_steps: 20_000,
                ..Options::default()
            };
            let sa = Rodas5p::solve(&p, (0.0, t_end), &y0, &opts).unwrap();
            let sb = Rodas5p::solve_row_scaled(&p, (0.0, t_end), &y0, &opts).unwrap();
            assert_accurate(
                &format!("row_eq A kappa={kappa:e} n={n}"),
                &sa,
                t_end,
                true,
                &exact_2,
                None,
                1.0e-10,
                1.0e-9,
                0.0,
            );
            assert_accurate(
                &format!("row_eq B kappa={kappa:e} n={n}"),
                &sb,
                t_end,
                true,
                &exact_2,
                None,
                1.0e-10,
                1.0e-9,
                0.0,
            );
        }

        // 6b. Irreducible SPD near-singular: 1e4..1e12 accurate (<=1e-4), 1e16 safely refused!
        let m11 = 1.0 + (4.0 / kappa).max(f64::EPSILON);
        let p_irr = Problem::new(2, move |_, y, f| {
            f[0] = -y[0] - 2.0 * y[1];
            f[1] = -y[0] - 2.0 * m11 * y[1];
            Ok(())
        })
        .autonomous()
        .mass(vec![1.0, 1.0, 1.0, m11])
        .jacobian(Jacobian::dense(move |_, _, j| {
            j.copy_from_slice(&[-1.0, -2.0, -1.0, -2.0 * m11]);
            Ok(())
        }));
        for (mode, dense, interior) in MODES {
            let opts = Options {
                h0: h,
                dense_output: dense,
                interior_error: interior,
                rtol: 1.0e-6,
                atol: Atol::Scalar(1.0e-9),
                max_steps: 2_000,
                ..Options::default()
            };
            let sa = Rodas5p::solve(&p_irr, (0.0, t_end), &[1.0, 1.0], &opts).unwrap();
            let sa_f = VigilODE::solve_mass_fast(&p_irr, (0.0, t_end), &[1.0, 1.0], &opts).unwrap();
            assert_solutions_bit_equal(&format!("irr A {kappa:e} {mode}"), &sa, &sa_f);
            let sb = Rodas5p::solve_row_scaled(&p_irr, (0.0, t_end), &[1.0, 1.0], &opts).unwrap();
            if kappa >= 1.0e16 {
                assert_safe_refusal(&format!("irr A 1e16 {mode}"), &sa, t_end);
                assert_safe_refusal(&format!("irr B 1e16 {mode}"), &sb, t_end);
            } else {
                for sol in [&sa, &sb] {
                    if sol.is_success() {
                        assert_accurate(
                            &format!("irr {kappa:e} {mode}"),
                            sol,
                            t_end,
                            dense,
                            &exact_2,
                            None,
                            1.0e-4,
                            1.0e-4,
                            0.0,
                        );
                    } else {
                        assert_safe_refusal(&format!("irr {kappa:e} {mode}"), sol, t_end);
                    }
                }
            }
        }

        // 6c. Direct Higham growth W = [[1, kappa], [1, 1]]: never false success
        let mut client = MassDenseLuClient::new(2, &[1.0, kappa, 1.0, 1.0]).unwrap();
        let mut wc = WorkCounters::default();
        client.factor(1.0, &mut wc).unwrap();
        let mut rhs = [kappa, 2.0];
        if client.solve_in_place(&mut rhs, &mut wc).is_ok() {
            let err = (rhs[0] - kappa / (kappa - 1.0))
                .abs()
                .max((rhs[1] - (kappa - 2.0) / (kappa - 1.0)).abs());
            assert!(
                err <= 1.0e-3,
                "Higham kappa={kappa:e} false success err={err:e}"
            );
        } else {
            assert_eq!(
                client.last_defect().map(|d| d.kind),
                Some(MassArithmeticDefectKind::ComponentwiseResidualExceeded)
            );
        }
    }

    // 6d. Split(-200) (kappa ~ 2^1100): A refuses, B recovers <= 1e-12
    let h_sp = 2.0_f64.powi(-16);
    let a_sp = 2.0_f64.powi(900);
    let b_sp = 2.0_f64.powi(-200);
    let p_sp = Problem::new(2, move |_, _, f| {
        f[0] = 0.0;
        f[1] = b_sp * LAMBDA_SPLIT;
        Ok(())
    })
    .autonomous()
    .mass(vec![a_sp, a_sp * C_SPLIT, b_sp, b_sp])
    .jacobian(Jacobian::dense(|_, _, j| {
        j.fill(0.0);
        Ok(())
    }));
    let opts = Options {
        h0: h_sp,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        rtol: 1.0e-8,
        atol: Atol::Scalar(1.0e-12),
        max_steps: 16,
        ..Options::default()
    };
    assert_safe_refusal(
        "split 2^1100 A",
        &Rodas5p::solve(&p_sp, (0.0, h_sp), &[0.0, 0.0], &opts).unwrap(),
        h_sp,
    );
    let sb_sp = Rodas5p::solve_row_scaled(&p_sp, (0.0, h_sp), &[0.0, 0.0], &opts).unwrap();
    assert_accurate(
        "split 2^1100 B",
        &sb_sp,
        h_sp,
        true,
        &|t, i| if i == 0 { -C_SPLIT * t } else { t },
        None,
        1.0e-12,
        1.0e-12,
        0.0,
    );
}

// ---------------------------------------------------------------------------
// Suite 7: Large mixed dense + diagonal mass matrices n in {64, 65, 180, 256}
// ---------------------------------------------------------------------------

fn large_mixed_exact(t: f64, i: usize) -> f64 {
    let y0 = (-t).exp();
    let y1 = (-2.0 * t).exp();
    let y2 = t.cos();
    let y3 = t.sin();
    match i {
        0 => y0,
        1 => y1,
        2 => y2,
        3 => y3,
        4 => y0 * y0 + 0.25 * y2,
        5 => y1 + 0.5 * y0 * y3,
        _ => (0.1 + 0.01 * ((i % 5) as f64)) * (-(0.5 + 0.05 * ((i % 4) as f64)) * t).exp(),
    }
}

fn build_large_mixed(
    n: usize,
    dense_block: bool,
    extreme_optin: bool,
) -> (Vec<f64>, Problem, Vec<f64>, Vec<Option<f64>>) {
    let mut mass = vec![0.0; n * n];
    let s_hi = if extreme_optin {
        2.0_f64.powi(1008)
    } else {
        1.0
    };
    let s_lo = if extreme_optin {
        2.0_f64.powi(-950)
    } else {
        1.0
    };
    if dense_block {
        let blk: [[f64; 4]; 4] = [
            [2.0, 0.5, 0.1, 0.0],
            [0.5, 2.0, 0.25, 0.1],
            [0.1, 0.25, 1.75, 0.3],
            [0.0, 0.1, 0.3, 1.5],
        ];
        let row_s = [s_hi, s_lo, 1.0, 1.0];
        for i in 0..4 {
            for j in 0..4 {
                mass[i * n + j] = row_s[i] * blk[i][j];
            }
        }
    } else {
        mass[0] = s_hi * 2.0;
        mass[n + 1] = s_lo * 2.0;
        mass[2 * n + 2] = 1.75;
        mass[3 * n + 3] = 1.5;
    }
    for i in 6..n {
        mass[i * n + i] = if extreme_optin && i == n - 1 {
            s_lo
        } else {
            1.0 + 0.05 * ((i % 7) as f64)
        };
    }
    let mut hints = vec![None; n];
    hints[4] = Some(s_lo);
    hints[5] = Some(1.0);
    let m_rhs = mass.clone();
    let m_jac = mass.clone();
    let p = Problem::new(n, move |_, y, f| {
        let v = [-y[0], -2.0 * y[1], -y[3], y[2]];
        for i in 0..4 {
            let mut sum = 0.0;
            for j in 0..4 {
                sum += m_rhs[i * n + j] * v[j];
            }
            f[i] = sum;
        }
        f[4] = s_lo * (y[4] - y[0] * y[0] - 0.25 * y[2]);
        f[5] = y[5] - y[1] - 0.5 * y[0] * y[3];
        for i in 6..n {
            f[i] = -m_rhs[i * n + i] * (0.5 + 0.05 * ((i % 4) as f64)) * y[i];
        }
        Ok(())
    })
    .autonomous()
    .mass(mass.clone())
    .jacobian(Jacobian::dense(move |_, y, jac| {
        jac.fill(0.0);
        let dv: [[f64; 4]; 4] = [
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, -2.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        for i in 0..4 {
            for j in 0..4 {
                let mut sum = 0.0;
                for l in 0..4 {
                    sum += m_jac[i * n + l] * dv[l][j];
                }
                jac[i * n + j] = sum;
            }
        }
        jac[4 * n] = -2.0 * s_lo * y[0];
        jac[4 * n + 2] = -0.25 * s_lo;
        jac[4 * n + 4] = s_lo;
        jac[5 * n] = -0.5 * y[3];
        jac[5 * n + 1] = -1.0;
        jac[5 * n + 3] = -0.5 * y[0];
        jac[5 * n + 5] = 1.0;
        for i in 6..n {
            jac[i * n + i] = -m_jac[i * n + i] * (0.5 + 0.05 * ((i % 4) as f64));
        }
        Ok(())
    }));
    let y0 = (0..n).map(|i| large_mixed_exact(0.0, i)).collect();
    (mass, p, y0, hints)
}

#[test]
fn h40_large_mixed_dense_diagonal_safe_default_and_strict_optin() {
    let t_end = 0.5;
    let con = |_t: f64, y: &[f64]| {
        (y[4] - y[0] * y[0] - 0.25 * y[2])
            .abs()
            .max((y[5] - y[1] - 0.5 * y[0] * y[3]).abs())
    };
    let opts = Options {
        h0: 1.0e-2,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        rtol: 1.0e-11,
        atol: Atol::Scalar(1.0e-13),
        max_steps: 20_000,
        ..Options::default()
    };

    for n in [64usize, 65, 180, 256] {
        // Mixed dense+diagonal & pure diagonal well-scaled
        for dense_block in [true, false] {
            let (mass, p, y0, hints) = build_large_mixed(n, dense_block, false);
            let client = MassDenseLuClient::new(n, &mass).unwrap();
            assert_eq!(client.safety_mode(), MassSafetyMode::SafeDefault);
            assert_eq!(client.mass_is_diagonal(), !dense_block);

            let s_def = Rodas5p::solve(&p, (0.0, t_end), &y0, &opts).unwrap();
            let s_fast = VigilODE::solve_mass_fast(&p, (0.0, t_end), &y0, &opts).unwrap();
            assert_solutions_bit_equal(
                &format!("large n={n} dense={dense_block}"),
                &s_def,
                &s_fast,
            );
            assert_accurate(
                &format!("large n={n} dense={dense_block}"),
                &s_def,
                t_end,
                true,
                &large_mixed_exact,
                Some(&con),
                1.0e-10,
                1.0e-10,
                1.0e-10,
            );

            let mut ws = RowScaledMassWorkspace::new();
            let sw1 = ws
                .solve_mass_fast(&p, (0.0, t_end), &y0, &opts, Some(&hints))
                .unwrap();
            let sw2 = ws
                .solve_mass_fast(&p, (0.0, t_end), &y0, &opts, Some(&hints))
                .unwrap();
            assert_eq!(ws.cache_misses(), 1);
            assert_eq!(ws.cache_hits(), 1);
            assert_solutions_bit_equal(&format!("large ws n={n}"), &sw1, &sw2);
        }

        // Strict Candidate B opt-in: default route NEVER silently rescales
        let (_m_ext, p_ext, y0_ext, hints_ext) = build_large_mixed(n, true, true);
        let sa = Rodas5p::solve(&p_ext, (0.0, t_end), &y0_ext, &opts).unwrap();
        let sa_f = VigilODE::solve_mass_fast(&p_ext, (0.0, t_end), &y0_ext, &opts).unwrap();
        assert_solutions_bit_equal(&format!("strict optin default n={n}"), &sa, &sa_f);
        assert_safe_refusal(&format!("strict optin default n={n}"), &sa, t_end);

        let sb = Rodas5p::solve_row_scaled_with_hints(
            &p_ext,
            (0.0, t_end),
            &y0_ext,
            &opts,
            Some(&hints_ext),
        )
        .unwrap();
        let sb_f = VigilODE::solve_mass_fast_row_scaled_with_hints(
            &p_ext,
            (0.0, t_end),
            &y0_ext,
            &opts,
            Some(&hints_ext),
        )
        .unwrap();
        let mut ws_ext = RowScaledMassWorkspace::new();
        let sb_ws = ws_ext
            .solve_mass_fast(&p_ext, (0.0, t_end), &y0_ext, &opts, Some(&hints_ext))
            .unwrap();
        assert_solutions_bit_equal(&format!("strict optin B n={n}"), &sb, &sb_f);
        assert_solutions_bit_equal(&format!("strict optin WS n={n}"), &sb, &sb_ws);
        assert_accurate(
            &format!("strict optin B n={n}"),
            &sb,
            t_end,
            true,
            &large_mixed_exact,
            Some(&con),
            1.0e-10,
            1.0e-10,
            1.0e-10,
        );
    }
}
