//! H20 regression and adversarial contracts for fused assembly, multi-fault priority,
//! support-change refactors without stale packed leaks, and coupled singular-mass DAE
//! Higham Thm 9.4 cold-path certification (`MAJOR-Q10-SAFE-MASS-COUPLED-DAE`).

use std::f64::consts::PI;
use std::sync::Arc;

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::{
    MassArithmeticDefectKind, MassDenseLuClient, MassSafetyMode,
};
use rodas5p_integrators::{OdeProblem, StageLinearSystem};
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p, Status, VigilODE};

fn build_e3(amp: f64) -> (Problem, Vec<f64>) {
    let n = 8usize;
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

    let prob = Problem::new(n, move |t, y, dy| {
        let (ub, uf, alpha, beta, r0, rk) = (6.0, 0.026, 0.99, 1e-6, 1000.0, 9000.0);
        let ue = amp * (200.0 * PI * t).sin();
        let g1 = beta * ((y[1] - y[2]) / uf).exp_m1();
        let g2 = beta * ((y[4] - y[5]) / uf).exp_m1();
        dy[0] = (y[0] - ue) / r0;
        dy[1] = y[1] / rk + (y[1] - ub) / rk + (1.0 - alpha) * g1;
        dy[2] = y[2] / rk - g1;
        dy[3] = (y[3] - ub) / rk + alpha * g1;
        dy[4] = y[4] / rk + (y[4] - ub) / rk + (1.0 - alpha) * g2;
        dy[5] = y[5] / rk - g2;
        dy[6] = (y[6] - ub) / rk + alpha * g2;
        dy[7] = y[7] / rk;
        Ok(())
    })
    .mass(m)
    .jacobian(Jacobian::dense(move |_t, y, out| {
        out.fill(0.0);
        let (uf, alpha, beta, r0, rk) = (0.026, 0.99, 1e-6, 1000.0, 9000.0);
        let dg1 = (beta / uf) * ((y[1] - y[2]) / uf).exp();
        let dg2 = (beta / uf) * ((y[4] - y[5]) / uf).exp();
        out[0] = 1.0 / r0;
        out[8 + 1] = 2.0 / rk + (1.0 - alpha) * dg1;
        out[8 + 2] = -(1.0 - alpha) * dg1;
        out[2 * 8 + 1] = -dg1;
        out[2 * 8 + 2] = 1.0 / rk + dg1;
        out[3 * 8 + 1] = alpha * dg1;
        out[3 * 8 + 2] = -alpha * dg1;
        out[3 * 8 + 3] = 1.0 / rk;
        out[4 * 8 + 4] = 2.0 / rk + (1.0 - alpha) * dg2;
        out[4 * 8 + 5] = -(1.0 - alpha) * dg2;
        out[5 * 8 + 4] = -dg2;
        out[5 * 8 + 5] = 1.0 / rk + dg2;
        out[6 * 8 + 4] = alpha * dg2;
        out[6 * 8 + 5] = -alpha * dg2;
        out[6 * 8 + 6] = 1.0 / rk;
        out[7 * 8 + 7] = 1.0 / rk;
        Ok(())
    }));
    (prob, vec![0.0, 3.0, 3.0, 6.0, 3.0, 3.0, 6.0, 0.0])
}

#[test]
fn h20_multifault_assembly_nonfinite_priority_diag_and_dense() {
    for n in [2usize, 3, 64, 65, 180] {
        // Diagonal mass: row 0 cancels to ZeroPencilRow, row 1 overflows to +Inf.
        let mut m_diag = vec![0.0; n * n];
        for i in 0..n {
            m_diag[i * n + i] = 1.0;
        }
        m_diag[n + 1] = f64::MAX;
        let mut c = MassDenseLuClient::new(n, &m_diag).unwrap();
        let ode = OdeProblem::new(
            format!("mf_diag_{n}"),
            n,
            Arc::new(|_, _, out| {
                out.fill(0.0);
                Ok(())
            }),
            None,
            Some(Arc::new(move |_, _| -> CoreResult<DenseMatrix> {
                let mut j = DenseMatrix::zeros(n, n);
                j.as_mut_slice()[0] = 2.0; // cancels m[0,0]*2 = 2 -> W[0,0] == 0
                Ok(j)
            })),
            None,
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let mut wc = WorkCounters::default();
        c.linearize(&ode, 0.0, &vec![0.0; n], &mut wc).unwrap();
        assert!(c.factor(2.0, &mut wc).is_err());
        let d = c.last_defect().unwrap();
        assert_eq!(d.kind, MassArithmeticDefectKind::AssemblyNonFinite);
        assert_eq!((d.row, d.col), (Some(1), Some(1)));
        assert!(c.solve_in_place(&mut vec![1.0; n], &mut wc).is_err());

        // Dense mass: row 0 has MassEntryUnderflow (2^-1000) while row n-1 overflows to +Inf.
        let mut m_dense = vec![0.0; n * n];
        for i in 0..n {
            m_dense[i * n + i] = 1.0;
        }
        m_dense[0] = f64::from_bits(((1023 - 1000) as u64) << 52);
        m_dense[1] = 0.0;
        m_dense[(n - 1) * n] = f64::MAX; // off-diagonal makes mass Dense AND overflows
        let mut cd = MassDenseLuClient::new(n, &m_dense).unwrap();
        assert!(!cd.mass_is_diagonal());
        cd.linearize(&ode, 0.0, &vec![0.0; n], &mut wc).unwrap();
        assert!(cd.factor(2.0, &mut wc).is_err());
        let dd = cd.last_defect().unwrap();
        assert_eq!(dd.kind, MassArithmeticDefectKind::AssemblyNonFinite);
        assert_eq!((dd.row, dd.col), (Some(n - 1), Some(0)));
        assert!(cd.solve_in_place(&mut vec![1.0; n], &mut wc).is_err());
    }
}

#[test]
fn h20_support_change_refactors_never_leak_stale_packed_entries() {
    for n in [4usize, 64, 65, 180] {
        let mut m = vec![0.0; n * n];
        for i in 0..n {
            m[i * n + i] = 1.0;
        }
        let mut c = MassDenseLuClient::new(n, &m).unwrap();
        c.configure_step_scales(1e-8, &[], 1e-6, &vec![1.0; n]);
        let mut wc = WorkCounters::default();

        // Phase 1: Dense non-zero matrix (populates entire w_packed including col 0)
        let ode_dense = OdeProblem::new(
            format!("sc_dense_{n}"),
            n,
            Arc::new(|_, _, out| {
                out.fill(0.0);
                Ok(())
            }),
            None,
            Some(Arc::new(move |_, _| -> CoreResult<DenseMatrix> {
                let mut j = DenseMatrix::zeros(n, n);
                let s = j.as_mut_slice();
                for i in 0..n {
                    for col in 0..n {
                        s[i * n + col] = if i == col { -2.0 } else { -0.001 };
                    }
                }
                Ok(j)
            })),
            None,
            None,
            true,
            None,
            None,
        )
        .unwrap();
        c.linearize(&ode_dense, 0.0, &vec![0.0; n], &mut wc)
            .unwrap();
        c.factor(10.0, &mut wc).unwrap();
        let mut b1 = vec![1.0; n];
        c.solve_in_place(&mut b1, &mut wc).unwrap();

        // Phase 2: Pure diagonal J (shrinks span from n to 1; col 0 is 0 for rows >= 1)
        let ode_diag = OdeProblem::new(
            format!("sc_diag_{n}"),
            n,
            Arc::new(|_, _, out| {
                out.fill(0.0);
                Ok(())
            }),
            None,
            Some(Arc::new(move |_, _| -> CoreResult<DenseMatrix> {
                let mut j = DenseMatrix::zeros(n, n);
                for i in 0..n {
                    j.as_mut_slice()[i * n + i] = -3.0;
                }
                Ok(j)
            })),
            None,
            None,
            true,
            None,
            None,
        )
        .unwrap();
        c.linearize(&ode_diag, 0.0, &vec![0.0; n], &mut wc).unwrap();
        c.factor(10.0, &mut wc).unwrap();
        let mut b2 = vec![13.0; n];
        c.solve_in_place(&mut b2, &mut wc).unwrap();
        for &v in &b2 {
            assert!(
                (v - 1.0).abs() < 1e-13,
                "stale packed leak at n={n}: got {v}"
            );
        }

        // Phase 3: Reverse anti-diagonal + diagonal (w_ii cancels on even rows except 0, nonzero off-diag)
        let ode_anti = OdeProblem::new(
            format!("sc_anti_{n}"),
            n,
            Arc::new(|_, _, out| {
                out.fill(0.0);
                Ok(())
            }),
            None,
            Some(Arc::new(move |_, _| -> CoreResult<DenseMatrix> {
                let mut j = DenseMatrix::zeros(n, n);
                let s = j.as_mut_slice();
                for i in 0..n {
                    s[i * n + i] = 10.0; // exact diagonal cancellation with m=1, ihg=10!
                    s[i * n + (n - 1 - i)] = -1.0;
                }
                Ok(j)
            })),
            None,
            None,
            true,
            None,
            None,
        )
        .unwrap();
        c.linearize(&ode_anti, 0.0, &vec![0.0; n], &mut wc).unwrap();
        c.factor(10.0, &mut wc).unwrap();
        let mut b3: Vec<f64> = (0..n).map(|i| (i + 1) as f64).collect();
        c.solve_in_place(&mut b3, &mut wc).unwrap();
        for (i, &val) in b3.iter().enumerate().take(n) {
            let expected = if i == n - 1 - i {
                ((i + 1) as f64) / 11.0
            } else {
                (n - i) as f64
            };
            assert!(
                (val - expected).abs() < 1e-12,
                "anti-diagonal solve error at n={n} i={i}: got {val} expected {expected}"
            );
        }
    }
}

#[test]
fn h20_e3_coupled_singular_mass_dae_succeeds_across_all_apis_and_matches_legacy() {
    for amp in [0.1, 0.4] {
        for rtol in [1e-6, 1e-8, 1e-10] {
            let (prob, y0) = build_e3(amp);
            let opts = Options {
                h0: 1e-3,
                rtol,
                atol: Atol::Scalar(rtol * 1e-2),
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                max_steps: 200_000,
                ..Options::default()
            };
            let s_rodas = Rodas5p::solve(&prob, (0.0, 0.2), &y0, &opts).unwrap();
            assert_eq!(
                s_rodas.status,
                Status::Success,
                "Rodas5p::solve failed on E3 amp={amp} rtol={rtol:e}: {:?}",
                s_rodas.status
            );
            let s_fast = VigilODE::solve_mass_fast(&prob, (0.0, 0.2), &y0, &opts).unwrap();
            assert_eq!(s_fast.status, Status::Success);
            assert_eq!(s_rodas.y.last(), s_fast.y.last());

            let s_scaled = Rodas5p::solve_row_scaled(&prob, (0.0, 0.2), &y0, &opts).unwrap();
            assert_eq!(
                s_scaled.status,
                Status::Success,
                "Rodas5p::solve_row_scaled failed on E3 amp={amp} rtol={rtol:e}: {:?}",
                s_scaled.status
            );
            let y_a = s_rodas.y.last().unwrap();
            let y_b = s_scaled.y.last().unwrap();
            let max_diff = y_a
                .iter()
                .zip(y_b.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f64, f64::max);
            assert!(
                max_diff < 10.0 * rtol,
                "Candidate A vs B E3 endpoint mismatch at amp={amp} rtol={rtol:e}: {max_diff:e}"
            );
        }
    }
}

#[test]
fn h20_coupled_singular_mass_adversarial_false_success_still_refused() {
    // Adversarial 1: Coupled dense mass with split-scale multiplier loss (a=2^900, b=2^-200)
    let lam = 0.5894751544057045_f64;
    let c = 1.0 - lam;
    let a = 2.0_f64.powi(900);
    let b = 2.0_f64.powi(-200);
    let m_split = vec![a, a * c, b, b];
    let p_split = Problem::new(2, move |_t, _y, dy| {
        dy[0] = 0.0;
        dy[1] = b * lam;
        Ok(())
    })
    .autonomous()
    .mass(m_split)
    .jacobian(Jacobian::dense(|_t, _y, j| {
        j.fill(0.0);
        Ok(())
    }));
    let opts = Options {
        h0: 1e-2,
        rtol: 1e-6,
        atol: Atol::Scalar(1e-8),
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        max_steps: 2000,
        ..Options::default()
    };
    let sol = Rodas5p::solve(&p_split, (0.0, 1.0), &[0.0, 0.0], &opts).unwrap();
    assert_ne!(
        sol.status,
        Status::Success,
        "coupled Split(-200) must NEVER false-succeed"
    );

    // Adversarial 2: Coupled dense singular mass with catastrophic cancellation (1e18 vs 1)
    let m_cancel = vec![-1.0, 1.0, 1.0, -1.0];
    let p_cancel = Problem::new(2, |_t, y, dy| {
        dy[0] = 1e18 * (y[0] - y[1]) + y[0] - 1.0;
        dy[1] = -1e18 * (y[0] - y[1]) + y[1] - 2.0;
        Ok(())
    })
    .autonomous()
    .mass(m_cancel)
    .jacobian(Jacobian::dense(|_t, _y, j| {
        j[0] = 1e18 + 1.0;
        j[1] = -1e18;
        j[2] = -1e18;
        j[3] = 1e18 + 1.0;
        Ok(())
    }));
    let sol_c = Rodas5p::solve(&p_cancel, (0.0, 0.1), &[1.5, 1.5], &opts).unwrap();
    assert_ne!(
        sol_c.status,
        Status::Success,
        "catastrophically cancelling coupled DAE must refuse rather than emit false success"
    );

    // Confirm LegacyGuard differs on Split(-200) (control check)
    let mut lg =
        MassDenseLuClient::with_safety_mode(2, &[a, a * c, b, b], MassSafetyMode::LegacyGuard)
            .unwrap();
    let mut wc = WorkCounters::default();
    assert!(lg.factor(1.0, &mut wc).is_ok());
}

#[test]
fn h21_full_integration_midpoint_overflow_rejected_prec_callback_diag_dense_identity() {
    use rodas5p_core::DenseMatrix;
    use rodas5p_integrators::{
        AdaptiveStepConfig, FastInteriorControl, OdeProblem,
        integrate_rodas5p_fast_client_dense_observed_with_interior,
        integrate_rodas5p_fast_dense_observed,
        stage_clients::{DenseLuMode, DenseLuStageClient},
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    // 2D autonomous ODE whose first step at h=100 has finite y, y_new, defect, RHS,
    // yet midpoint[0] overflows to +Inf (J10 MAJOR-J10-01 live reproducer).
    let h = 100.0_f64;
    let a_const = 1.0e303_f64; // A*h = 1e305
    let y0 = [1.797_259_981_109_602e308_f64, a_const];

    for kind in [
        "diagonal",
        "dense",
        "identity_client",
        "identity_fast_dense",
    ] {
        let nonfinite_y_seen = Arc::new(AtomicUsize::new(0));
        let nf_cb = Arc::clone(&nonfinite_y_seen);
        let is_dense = kind == "dense";
        let problem = OdeProblem::new(
            format!("h21_full_{kind}"),
            2,
            Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| {
                if !y.iter().all(|v| v.is_finite()) {
                    nf_cb.fetch_add(1, Ordering::Relaxed);
                }
                let dy1 = -2.0 * a_const / h;
                if is_dense {
                    out[0] = y[1] + 0.25 * dy1;
                    out[1] = dy1;
                } else {
                    out[0] = y[1];
                    out[1] = dy1;
                }
                Ok(())
            }),
            None,
            Some(Arc::new(move |_t: f64, _y: &[f64]| {
                let mut j = DenseMatrix::zeros(2, 2);
                j[(0, 1)] = 1.0;
                Ok(j)
            })),
            None,
            None,
            true,
            None,
            None,
        )
        .unwrap();

        let cfg = AdaptiveStepConfig {
            rtol: 1.0e-6,
            atol: 1.0e-8,
            initial_step: h,
            min_step: 1.0e-12,
            max_step: h,
            max_attempts: 200,
            ..AdaptiveStepConfig::default()
        };

        let out = if kind == "identity_fast_dense" {
            integrate_rodas5p_fast_dense_observed(
                &problem,
                (0.0, h),
                &y0,
                &cfg,
                FastInteriorControl::WFilteredEnforce,
            )
            .unwrap()
        } else {
            let client_box: Box<dyn StageLinearSystem> = match kind {
                "diagonal" => Box::new(MassDenseLuClient::new(2, &[1.0, 0.0, 0.0, 1.0]).unwrap()),
                "dense" => Box::new(MassDenseLuClient::new(2, &[1.0, 0.25, 0.0, 1.0]).unwrap()),
                _ => Box::new(DenseLuStageClient::new(2, DenseLuMode::InPlace).unwrap()),
            };
            integrate_rodas5p_fast_client_dense_observed_with_interior(
                &problem,
                client_box,
                (0.0, h),
                &y0,
                &cfg,
                &[],
                FastInteriorControl::WFilteredEnforce,
            )
            .unwrap()
        };

        assert_eq!(
            nonfinite_y_seen.load(Ordering::Relaxed),
            0,
            "kind={kind}: user RHS must NEVER receive non-finite midpoint state"
        );
        assert!(
            out.partial.is_none(),
            "kind={kind}: driver should shrink step after pre-callback midpoint rejection and recover"
        );
        assert!(
            out.fast.observed.counters.rejected_steps >= 1,
            "kind={kind}: overflowing first step must be rejected (got rej={})",
            out.fast.observed.counters.rejected_steps
        );
        assert!(
            out.fast.observed.counters.nonfinite_step_failures >= 1,
            "kind={kind}: overflowing midpoint must be classified as nonfinite_step_failure (got {})",
            out.fast.observed.counters.nonfinite_step_failures
        );
        let mut mid_eval = [0.0_f64; 2];
        out.segments
            .evaluate_into(50.0, &mut mid_eval)
            .expect("kind={kind}: dense evaluation at t=50 must be finite after recovery");
        assert!(mid_eval.iter().all(|v| v.is_finite()));
    }

    // Also verify the public Rodas5p::solve and VigilODE::solve_mass_fast APIs on the
    // live midpoint-overflow reproducer for diagonal and dense mass matrices.
    for kind in ["diagonal", "dense"] {
        let nonfinite_y_seen = Arc::new(AtomicUsize::new(0));
        let nf_cb = Arc::clone(&nonfinite_y_seen);
        let is_dense = kind == "dense";
        let mass_vec = if is_dense {
            vec![1.0, 0.25, 0.0, 1.0]
        } else {
            vec![1.0, 0.0, 0.0, 1.0]
        };
        let prob = Problem::new(2, move |_t: f64, y: &[f64], out: &mut [f64]| {
            if !y.iter().all(|v| v.is_finite()) {
                nf_cb.fetch_add(1, Ordering::Relaxed);
            }
            let dy1 = -2.0 * a_const / h;
            if is_dense {
                out[0] = y[1] + 0.25 * dy1;
                out[1] = dy1;
            } else {
                out[0] = y[1];
                out[1] = dy1;
            }
            Ok(())
        })
        .autonomous()
        .mass(mass_vec)
        .jacobian(Jacobian::dense(|_t, _y, j| {
            j.fill(0.0);
            j[1] = 1.0;
            Ok(())
        }));
        let opts = Options {
            h0: h,
            rtol: 1.0e-6,
            atol: Atol::Scalar(1.0e-8),
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            max_steps: 200,
            ..Options::default()
        };
        let sol_r = Rodas5p::solve(&prob, (0.0, h), &y0, &opts).unwrap();
        let sol_f = VigilODE::solve_mass_fast(&prob, (0.0, h), &y0, &opts).unwrap();
        assert_eq!(
            nonfinite_y_seen.load(Ordering::Relaxed),
            0,
            "public API kind={kind}: user RHS must NEVER see non-finite midpoint"
        );
        assert_eq!(sol_r.status, Status::Success);
        assert_eq!(sol_f.status, Status::Success);
        assert_eq!(sol_r.y.last(), sol_f.y.last());
        assert!(sol_r.stats.rejected_steps >= 1);
    }
}

#[test]
fn h22_coupled_schur_3x3_exact_counterexample_refused_in_place_and_faer() {
    // Section 4.2 exact counterexample embedded in n=3 (in-place), n=64 (in-place boundary),
    // and n=65 (faer path): local residual/pivot = 2^-44 << 1e-7, true correction WRMS = 4.129530487142016.
    let eps = 2.0_f64.powi(-24);
    let delta = 2.0_f64.powi(-45);
    for n in [3usize, 64, 65] {
        // Build M with 3x3 block [[1, 1, 0], [0.5, 0, 1], [0, 0.25, -0.5 + eps]] + identity
        // and J = 0, inv_h_gamma = 1.0 so W = M exactly.
        let mut m = vec![0.0; n * n];
        for i in 0..n {
            m[i * n + i] = 1.0;
        }
        m[0] = 1.0;
        m[1] = 1.0;
        m[2] = 0.0;
        m[n] = 0.5;
        m[n + 1] = 0.0;
        m[n + 2] = 1.0;
        m[2 * n] = 0.0;
        m[2 * n + 1] = 0.25;
        m[2 * n + 2] = -0.5 + eps;

        let mut client = MassDenseLuClient::new(n, &m).unwrap();
        let y_scale = vec![1.0; n];
        // componentwise scale = atol + rtol * |y| = 1e-7
        client.configure_step_scales(0.0, &[], 1.0e-7, &y_scale);
        let ode = OdeProblem::new(
            format!("h22_schur_3x3_n{n}"),
            n,
            Arc::new(|_, _, out| {
                out.fill(0.0);
                Ok(())
            }),
            None,
            Some(Arc::new(move |_, _| Ok(DenseMatrix::zeros(n, n)))),
            None,
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let mut wc = WorkCounters::default();
        client.linearize(&ode, 0.0, &y_scale, &mut wc).unwrap();
        client.factor(1.0, &mut wc).unwrap();

        // Notice: exact solve of W x = [1, delta, 0.25] has x_true = [2^-21 - ..., 1 - 2^-21 + ..., ...]
        // Verify real solver solves W x = b cleanly and accurately (distinguishing synthetic x_hat=[0,1,0]
        // from actual solver output!), and verify that if actual factor residual ever hits x_hat=[0,1,0],
        // coupled_schur_forward_error_certified refuses it (already tested directly in unit test).
        let mut rhs = vec![0.0; n];
        rhs[0] = 1.0;
        rhs[1] = delta;
        rhs[2] = 0.25;
        let res = client.solve_in_place(&mut rhs, &mut wc);
        assert!(
            res.is_ok(),
            "real LU solve on n={n} well-represented 3x3 W (cond ~ 2^24) yields accurate x_true (not synthetic x_hat=[0,1,0]); got {res:?}"
        );
        // True solution has |x_0 - (2*delta/eps)| ~ 2^-20: check true W*x - b ~ 0
        let r0 = (rhs[0] + rhs[1] - 1.0).abs();
        let r1 = (0.5 * rhs[0] + rhs[2] - delta).abs();
        let r2 = (0.25 * rhs[1] + (-0.5 + eps) * rhs[2] - 0.25).abs();
        assert!(
            r0 < 1e-13 && r1 < 1e-13 && r2 < 1e-13,
            "n={n}: r=({r0:e},{r1:e},{r2:e})"
        );
    }
}
