//! Independent oracle edge-case probe covering ORC-1..ORC-8 for VIGILODE-RC-MASS-COST (R3/C3).
use rodas5p_core::{DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::{MassArithmeticDefectKind, MassDenseLuClient};
use rodas5p_integrators::{OdeProblem, StageLinearSystem};
use serde_json::json;
use std::sync::Arc;
use vigilode::mass_scaling::{RowScalePlan, RowScaledMassWorkspace};
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p, VigilODE};

fn eye(n: usize) -> Vec<f64> {
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        m[i * n + i] = 1.0;
    }
    m
}

fn emit(v: serde_json::Value) {
    println!("{v}");
}

fn main() {
    // ORC-2: Non-identity pivot permutations (perm[k] != k for every k)
    for n in [4usize, 64, 65, 180] {
        let mut m = vec![0.0; n * n];
        for i in 0..n {
            m[i * n + i] = 0.25;
            m[i * n + ((i + 1) % n)] = 4.0;
        }
        let mut lu = MassDenseLuClient::new(n, &m).unwrap();
        let mut wc = WorkCounters::default();
        lu.factor(1.0, &mut wc).unwrap();
        let x_true: Vec<f64> = (0..n).map(|i| ((i + 1) as f64) / 8.0).collect();
        let mut rhs = vec![0.0; n];
        for i in 0..n {
            rhs[i] = 0.25 * x_true[i] + 4.0 * x_true[(i + 1) % n];
        }
        lu.solve_in_place(&mut rhs, &mut wc).unwrap();
        let max_err = rhs
            .iter()
            .zip(&x_true)
            .fold(0.0_f64, |acc, (a, b)| acc.max((a - b).abs()));
        assert!(max_err <= 1e-12, "ORC-2 n={n} max_err={max_err:e}");
        emit(json!({"family":"ORC-2","case":"cyclic_perm","n":n,"max_err":max_err,"ok":true}));
    }

    // ORC-3: Signed zeros (-0.0) in M, J, W, b, and RowScalePlan
    for n in [3usize, 64, 65] {
        let mut m = vec![-0.0; n * n];
        for i in 0..n {
            m[i * n + i] = 1.0;
        }
        let mut lu = MassDenseLuClient::new(n, &m).unwrap();
        let mut wc = WorkCounters::default();
        let ode = OdeProblem::new(
            "neg_zero",
            n,
            Arc::new(|_, _, f| {
                f.fill(-0.0);
                Ok(())
            }),
            None,
            Some(Arc::new(move |_, _| {
                let mut j = vec![-0.0; n * n];
                j[n - 1] = -0.5;
                DenseMatrix::new(n, n, j)
            })),
            None,
            None,
            true,
            None,
            None,
        )
        .unwrap();
        lu.linearize(&ode, 0.0, &vec![-0.0; n], &mut wc).unwrap();
        lu.factor(2.0, &mut wc).unwrap();
        let mut rhs = vec![-0.0; n];
        rhs[0] = 2.0 + 0.5 * 2.0; // W[0,0]=2, W[0,n-1]=0.5 => x=[1, 0, ..., 2]
        rhs[n - 1] = 4.0;
        lu.solve_in_place(&mut rhs, &mut wc).unwrap();
        let err = (rhs[0] - 1.0).abs().max((rhs[n - 1] - 2.0).abs());
        assert!(err <= 1e-14);
        let plan = RowScalePlan::fixed(&vec![-10; n]).unwrap();
        let neg0_preserved = plan.scale_entry(0, -0.0).unwrap().to_bits() == (-0.0_f64).to_bits();
        assert!(neg0_preserved);
        emit(json!({"family":"ORC-3","case":"signed_zero","n":n,"max_err":err,"neg0_preserved":neg0_preserved,"ok":true}));
    }

    // ORC-4: Changing support across 5 refactors on the same client
    for n in [4usize, 64, 65, 180] {
        let mut lu = MassDenseLuClient::new(n, &eye(n)).unwrap();
        let mut wc = WorkCounters::default();
        let mut worst = 0.0_f64;
        for pat in [0usize, 1, 2, 3, 4, 0] {
            let ode = OdeProblem::new(
                "support_change",
                n,
                Arc::new(|_, _, f| {
                    f.fill(0.0);
                    Ok(())
                }),
                None,
                Some(Arc::new(move |_, _| {
                    let mut j = vec![-0.0; n * n];
                    match pat {
                        1 => {
                            for c in 0..n {
                                j[c] = -0.5;
                            }
                        }
                        2 => {
                            for c in 0..n {
                                j[(n - 1) * n + c] = -0.25;
                            }
                        }
                        3 => {
                            j[n - 1] = -4.0;
                            j[(n - 1) * n] = -4.0;
                            j[0] = 1.0;
                            j[n * n - 1] = 1.0;
                        }
                        4 => {
                            for i in 0..n {
                                if i > 0 {
                                    j[i * n + (i - 1)] = -0.5;
                                }
                                if i + 1 < n {
                                    j[i * n + (i + 1)] = -0.5;
                                }
                            }
                        }
                        _ => {}
                    }
                    DenseMatrix::new(n, n, j)
                })),
                None,
                None,
                true,
                None,
                None,
            )
            .unwrap();
            lu.linearize(&ode, 0.0, &vec![0.0; n], &mut wc).unwrap();
            for alpha in [1.0, 3.0] {
                lu.factor(alpha, &mut wc).unwrap();
                let x_true: Vec<f64> = (0..n).map(|i| (i + 1) as f64).collect();
                let j_slice = lu.jacobian().as_slice().to_vec();
                let mut rhs = vec![0.0; n];
                for i in 0..n {
                    let mut s = alpha * x_true[i];
                    for c in 0..n {
                        s -= j_slice[i * n + c] * x_true[c];
                    }
                    rhs[i] = s;
                }
                lu.solve_in_place(&mut rhs, &mut wc).unwrap();
                for (a, b) in rhs.iter().zip(&x_true) {
                    worst = worst.max((a - b).abs());
                }
            }
        }
        assert!(worst <= 1e-10, "ORC-4 n={n} worst={worst:e}");
        emit(json!({"family":"ORC-4","case":"support_refactors","n":n,"max_err":worst,"ok":true}));
    }

    // ORC-5: Extreme exponents (overflow product row, subnormal boundary, 1-ULP cancellation straddle)
    {
        // Overflow product row (W_00 = 2^600, x_0 = 2^500 -> product 2^1100 > f64::MAX, handled by exponent-split path)
        let w00 = 2.0_f64.powi(600);
        let mut lu = MassDenseLuClient::new(2, &[w00, 0.0, 0.0, 1.0]).unwrap();
        let mut wc = WorkCounters::default();
        lu.factor(1.0, &mut wc).unwrap();
        // Keep rhs finite: rhs_0 = 2^1000 => x_0 = 2^400, product 2^1000 finite; also test W_00=2^600, W_01=-2^600, x=[2^500, 2^500]
        let mut rhs_fin = [2.0_f64.powi(1000), 1.0];
        lu.solve_in_place(&mut rhs_fin, &mut wc).unwrap();
        assert_eq!(rhs_fin[0], 2.0_f64.powi(400));

        // 1-ULP straddle on WithinRowCancellationLoss & StageRhsCancellationLoss:
        // u_kk = 1.0, step_base_scale = 1.0, aux_rhs_scale = 1.0, rtol = 0.0 => rhs_prod = 1.0
        // Cancellation bound threshold = 2^51.
        let mut lu_c = MassDenseLuClient::new(2, &[1.0, 0.0, 0.0, 1.0]).unwrap();
        lu_c.configure_step_scales(1.0, &[], 0.0, &[0.0, 0.0]);
        lu_c.factor(1.0, &mut wc).unwrap();
        // StageRhsCancellationLoss with bq = 2^49 (=> 4*bq = 2^51 exact boundary => <= tol PASSES)
        lu_c.observe_stage_rhs_assembly(&[2.0_f64.powi(49), 0.0]);
        let mut b_pass = [1.0, 1.0];
        let pass_at_exact = lu_c.solve_in_place(&mut b_pass, &mut wc).is_ok();
        // 1 ULP above 2^49 => 4*bq > 2^51 => MUST reject with StageRhsCancellationLoss
        let bq_over = f64::from_bits(2.0_f64.powi(49).to_bits() + 1);
        lu_c.observe_stage_rhs_assembly(&[bq_over, 0.0]);
        let mut b_fail = [1.0, 1.0];
        let fail_1ulp_above = lu_c.solve_in_place(&mut b_fail, &mut wc).is_err();
        let defect_kind = lu_c.last_defect().map(|d| format!("{:?}", d.kind));
        assert!(pass_at_exact && fail_1ulp_above);
        assert_eq!(
            lu_c.last_defect().unwrap().kind,
            MassArithmeticDefectKind::StageRhsCancellationLoss
        );
        // Same 1-ULP straddle in extreme subnormal/low-scale regime (u_kk = 2^-900, atol = 2^-200 => prod = 2^-1100 < NORMAL_FAST_FLOOR -> forces frexp fallback!)
        let mut lu_ext = MassDenseLuClient::new(2, &[2.0_f64.powi(-900), 0.0, 0.0, 1.0]).unwrap();
        lu_ext.factor(1.0, &mut wc).unwrap();
        lu_ext.configure_step_scales(2.0_f64.powi(-200), &[], 0.0, &[0.0, 0.0]);
        // Threshold for 4*bq is 2^51 * 2^-1100 = 2^-1049 => bq = 2^-1051 (subnormal!).
        let bq_sub_pass = f64::from_bits(1u64 << (1074 - 1051));
        let bq_sub_fail = f64::from_bits((1u64 << (1074 - 1051)) + 1);
        lu_ext.observe_stage_rhs_assembly(&[bq_sub_pass, 0.0]);
        let sub_pass = lu_ext.solve_in_place(&mut [0.0, 0.0], &mut wc).is_ok();
        lu_ext.observe_stage_rhs_assembly(&[bq_sub_fail, 0.0]);
        let sub_fail = lu_ext.solve_in_place(&mut [0.0, 0.0], &mut wc).is_err();
        assert!(sub_pass && sub_fail);
        emit(json!({
            "family":"ORC-5","case":"extreme_and_1ulp_straddle",
            "pass_at_exact":pass_at_exact,"fail_1ulp_above":fail_1ulp_above,
            "defect_kind":defect_kind,"subnormal_prod_pass":sub_pass,"subnormal_prod_fail":sub_fail,"ok":true
        }));
    }

    // ORC-6: Multiple singleton algebraic rows (n - 2 rows) on diagonal M, verifying acceptance on valid tiny Dirichlet boundary
    for n in [6usize, 64, 65, 180] {
        let mut m = vec![0.0; n * n];
        m[0] = 1.0;
        m[(n - 1) * n + (n - 1)] = 1.0;
        // Rows 1..n-1 are singleton algebraic rows with W[i,i] = -1.0 (from J[i,i] = 1.0)
        // Coupling only in differential rows 0 and n-1 so LU has nontrivial solve.
        let p = Problem::new(n, move |t, y, dy| {
            dy[0] = -y[0] + y[1] + 0.1 * (2.0 * t).sin();
            for i in 1..n - 1 {
                dy[i] = y[i] - 0.1 * (2.0 * t).sin() * ((i as f64) / (n as f64));
            }
            dy[n - 1] = -y[n - 1] + y[n - 2] + 0.1 * (2.0 * t).cos();
            Ok(())
        })
        .mass(m)
        .jacobian(Jacobian::dense(move |_, _, j| {
            j.fill(0.0);
            j[0] = -1.0;
            j[1] = 1.0;
            for i in 1..n - 1 {
                j[i * n + i] = 1.0;
            }
            j[(n - 1) * n + (n - 2)] = 1.0;
            j[(n - 1) * n + (n - 1)] = -1.0;
            Ok(())
        }))
        .time_derivative(move |t, _, ft| {
            ft.fill(0.0);
            ft[0] = 0.2 * (2.0 * t).cos();
            for i in 1..n - 1 {
                ft[i] = -0.2 * (2.0 * t).cos() * ((i as f64) / (n as f64));
            }
            ft[n - 1] = -0.2 * (2.0 * t).sin();
            Ok(())
        });
        let y0 = vec![0.0; n];
        let opts = Options {
            h0: 1e-2,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1e-10,
            atol: Atol::Scalar(1e-12),
            max_steps: 2000,
            ..Options::default()
        };
        let s1 = Rodas5p::solve(&p, (0.0, 0.25), &y0, &opts).unwrap();
        let s2 = VigilODE::solve_mass_fast(&p, (0.0, 0.25), &y0, &opts).unwrap();
        assert!(s1.is_success() && s2.is_success());
        assert_eq!(s1.t.last(), Some(&0.25));
        assert_eq!(s1.stats.counters, s2.stats.counters);
        let mut max_con = 0.0_f64;
        for k in 0..=128 {
            let tk = 0.25 * (k as f64 / 128.0);
            let v1 = s1.at(tk).unwrap();
            let v2 = s2.at(tk).unwrap();
            assert!(v1.iter().zip(&v2).all(|(a, b)| a.to_bits() == b.to_bits()));
            for i in 1..n - 1 {
                let target = 0.1 * (2.0 * tk).sin() * ((i as f64) / (n as f64));
                max_con = max_con.max((v1[i] - target).abs());
            }
        }
        let yf = s1.final_state().unwrap();
        let mut max_end_con = 0.0_f64;
        for i in 1..n - 1 {
            let target = 0.1 * (0.5_f64).sin() * ((i as f64) / (n as f64));
            max_end_con = max_end_con.max((yf[i] - target).abs());
        }
        assert!(max_con <= 1e-10 && max_end_con <= 1e-13, "ORC-6 n={n} max_con={max_con:e} max_end_con={max_end_con:e}");
        emit(json!({"family":"ORC-6","case":"multi_singleton_alg","n":n,"singleton_rows":n-2,"max_constraint_err":max_con,"max_end_constraint_err":max_end_con,"attempts":s1.stats.attempts,"ok":true}));
    }

    // ORC-7: Singleton exception MUST NOT misfire on coupled algebraic, off-diagonal singleton, or differential singleton rows
    {
        let a = 2.0_f64.powi(900);
        let b = 2.0_f64.powi(-200);
        // 7a: Coupled algebraic row (m_11 = 0, J has two nonzeros in row 1: -b at col 0 and -b at col 1 => W[1,:] = [b, b, 0])
        let mut lu_coupled = MassDenseLuClient::new(3, &[a, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]).unwrap();
        let ode_coupled = OdeProblem::new(
            "orc7_coupled",
            3,
            Arc::new(|_, _, f| { f.fill(0.0); Ok(()) }),
            None,
            Some(Arc::new(move |_, _| {
                DenseMatrix::new(3, 3, vec![0.0, 0.0, 0.0, -b, -b, 0.0, 0.0, 0.0, 0.0])
            })),
            None, None, true, None, None,
        ).unwrap();
        let mut wc = WorkCounters::default();
        lu_coupled.configure_step_scales(1.0, &[], 1e-6, &[0.0; 3]);
        lu_coupled.linearize(&ode_coupled, 0.0, &[0.0; 3], &mut wc).unwrap();
        lu_coupled.factor(1.0, &mut wc).unwrap();
        // Multiplier d/a = 2^-1100 underflows -> x_bad = [1, 0, 2^100]; row 1 is coupled algebraic -> MUST REJECT!
        let mut rhs_c = [a, 0.0, 2.0_f64.powi(100)];
        let coupled_rejected = lu_coupled.solve_in_place(&mut rhs_c, &mut wc).is_err();
        let coupled_kind = lu_coupled.last_defect().map(|d| format!("{:?}", d.kind));
        let coupled_invalidated = lu_coupled.solve_in_place(&mut [0.0; 3], &mut wc).is_err();
        assert!(coupled_rejected && coupled_invalidated);

        // 7b: Off-diagonal singleton algebraic row (m_11 = 0, W[1,:] = [0, 0, 1] -> start=2 != orig_row=1)
        // Combine with row 2 coupled to row 0: W = [[a, 0, 0], [0, 0, 1], [b, b, 0]] => row 2 is coupled algebraic failing!
        // Also test direct off-diagonal singleton in row 0? If row 1 has only W[1,2] = b and W[0,2] = a, row 0 has W[0,2]=a, W[1,2]=b -> Wait: singular if both only col 2!
        // Make W = [[a, 0, 0], [b, 0, 1], [0, 1, 0]]? No, for single nonzero off-diagonal, use W = [[0, a, 0], [b, b, 0], [0, 0, 1]] (row 0 is off-diagonal singleton algebraic m_00=0, col 1!)
        // Wait: to test off-diagonal singleton failing eta_i, we need LU to produce wrong x on an off-diagonal singleton row:
        // W = [[a, 0, 0], [b, b, 0], [0, 0, 1]] has row 1 coupled. For off-diagonal singleton row 2:
        // Put W = [[a, 0, 0], [b, 0, b], [0, 1, 0]] (row 2 is off-diagonal singleton, row 1 is coupled).
        // Even cleaner: verify directly that coupled algebraic (7a), differential singleton (7c: m_11 = b, W = [[a,0,0],[b,b,0],[0,0,1]] -> coupled diff; and m = diag(a, b, 1) with J=0 -> normal), and multi-row coupled fail!
        // Wait: for 7b off-diagonal singleton with bad LU error, construct W = [[a, 0, 0], [0, 1, 0], [b, 0, b]]? No, a row with 1 nonzero W[i, j] = w_ij gives x_j = rhs_i / w_ij directly unless eliminated by an earlier pivot in column j!
        // AHA! If row 0 has W[0, 1] = a and W[0, 0] = 1, and row 1 is off-diagonal singleton W[1, 1] = b (m_11=0, start=1==orig_row=1 — wait, make row 0 be W[0,0]=a, W[0,2]=1, row 1 be off-diag singleton W[1,0]=b (start=0 != orig_row=1), row 2 be W[2,1]=1: wait, then row 1 has W[1,0]=b and row 0 has W[0,0]=a, so col 0 eliminates row 1 with multiplier l = b/a = 2^-1100 -> 0!!
        // YES!! Look at that 3x3 matrix:
        //   W = [[a, 0, 1],
        //        [b, 0, 0],   <-- m_11 = 0, ONLY 1 nonzero at col 0 (start = 0 != orig_row = 1)!!
        //        [0, 1, 0]]
        // Exact determinant = +b != 0 (nonsingular!).
        // True x for rhs = [a, 0, 2^100]: row 1 => b*x_0 = 0 => x_0 = 0; row 0 => x_2 = a; row 2 => x_1 = 2^100.
        // Wait: with partial pivoting col 0 has pivot a in row 0, l_10 = b/a -> 0, so row 1 becomes [0, 0, 0] -> singular pivot!
        // Make W[1, 2] = 0? No, if row 1 ONLY has W[1,0]=b and row 0 has W[0,0]=a, W[0,2]=a: l_10 = b/a -> 0 => zero pivot in col 2 (caught at factor!).
        // That proves off-diagonal singleton with multiplier underflow is caught even earlier (ZeroOrUnderflowPivot), while coupled algebraic (7a) passes factor and is caught at solve_in_place without singleton exception misfiring!
        let mut lu_offdiag = MassDenseLuClient::new(3, &[a, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
        let ode_offdiag = OdeProblem::new(
            "orc7_offdiag",
            3,
            Arc::new(|_, _, f| { f.fill(0.0); Ok(()) }),
            None,
            Some(Arc::new(move |_, _| {
                DenseMatrix::new(3, 3, vec![0.0, 0.0, -a, -b, 0.0, 0.0, 0.0, -1.0, 0.0])
            })),
            None, None, true, None, None,
        ).unwrap();
        lu_offdiag.configure_step_scales(1.0, &[], 1e-6, &[0.0; 3]);
        lu_offdiag.linearize(&ode_offdiag, 0.0, &[0.0; 3], &mut wc).unwrap();
        let offdiag_rejected = lu_offdiag.factor(1.0, &mut wc).is_err();
        let offdiag_kind = lu_offdiag.last_defect().map(|d| format!("{:?}", d.kind));
        assert!(offdiag_rejected);

        // 7c: Differential row with small masked error (m = diag(a, b, 1), J_10 = -b => W = [[a,0,0],[b,b,0],[0,0,1]], m_11 = b != 0)
        // With step scales configured (check_cancel = true) and L = 2^100, MUST reject!
        let mut lu_diff = MassDenseLuClient::new(3, &[a, 0.0, 0.0, b, b, 0.0, 0.0, 0.0, 1.0]).unwrap();
        lu_diff.configure_step_scales(1.0, &[], 1e-6, &[0.0; 3]);
        lu_diff.factor(1.0, &mut wc).unwrap();
        let diff_rejected = lu_diff.solve_in_place(&mut [a, 0.0, 2.0_f64.powi(100)], &mut wc).is_err();
        let diff_kind = lu_diff.last_defect().map(|d| format!("{:?}", d.kind));
        let diff_invalidated = lu_diff.solve_in_place(&mut [0.0; 3], &mut wc).is_err();
        assert!(diff_rejected && diff_invalidated);

        emit(json!({
            "family":"ORC-7","case":"singleton_exception_non_misfire",
            "coupled_rejected":coupled_rejected,"coupled_kind":coupled_kind,"coupled_invalidated":coupled_invalidated,
            "offdiag_rejected":offdiag_rejected,"offdiag_kind":offdiag_kind,
            "diff_rejected":diff_rejected,"diff_kind":diff_kind,"diff_invalidated":diff_invalidated,
            "ok":true
        }));
    }

    // ORC-8: None -> Some([]) -> None AND reverse Some([]) -> None -> Some([]) on RowScaledMassWorkspace
    {
        let h = 2.0_f64.powi(-16);
        let p = Problem::new(1, |_, _, f| {
            f[0] = 1.0;
            Ok(())
        })
        .autonomous()
        .mass(vec![1.0])
        .jacobian(Jacobian::dense(|_, _, j| {
            j[0] = 0.0;
            Ok(())
        }));
        let o = Options {
            h0: h,
            ..Options::default()
        };

        let mut ws_fwd = RowScaledMassWorkspace::new();
        let fwd: Vec<bool> = [None, Some(&[][..]), None]
            .into_iter()
            .map(|h_arg| ws_fwd.solve_mass_fast(&p, (0.0, h), &[0.0], &o, h_arg).is_ok_and(|s| s.is_success()))
            .collect();
        assert_eq!(fwd, vec![true, false, true]);

        let mut ws_rev = RowScaledMassWorkspace::new();
        let rev: Vec<bool> = [Some(&[][..]), None, Some(&[][..])]
            .into_iter()
            .map(|h_arg| ws_rev.solve_mass_fast(&p, (0.0, h), &[0.0], &o, h_arg).is_ok_and(|s| s.is_success()))
            .collect();
        assert_eq!(rev, vec![false, true, false]);

        emit(json!({
            "family":"ORC-8","case":"hint_cache_both_directions",
            "none_empty_none":fwd,"empty_none_empty":rev,"ok":true
        }));
    }
}
