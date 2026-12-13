//! Development regressions for masked residuals, row-support changes and empty hints.
use rodas5p_core::{DenseMatrix, WorkCounters};
use rodas5p_integrators::{
    OdeProblem, StageLinearSystem,
    stage_clients::{MassArithmeticDefectKind, MassDenseLuClient},
};
use std::sync::Arc;
use vigilode::{
    Atol, InteriorError, Jacobian, Options, Problem, Rodas5p, VigilODE,
    mass_scaling::RowScaledMassWorkspace,
};

fn eye(n: usize) -> Vec<f64> {
    let mut m = vec![0.; n * n];
    for i in 0..n {
        m[i * n + i] = 1.;
    }
    m
}

#[test]
fn unrelated_component_cannot_hide_an_order_one_backward_error() {
    for n in [3usize, 64, 65, 180] {
        let a = 2f64.powi(900);
        let b = 2f64.powi(-200);
        let mut m = eye(n);
        m[0] = a;
        m[n] = b;
        m[n + 1] = b;
        let mut lu = MassDenseLuClient::new(n, &m).unwrap();
        let mut wc = WorkCounters::default();
        for p in [0, 100] {
            lu.factor(1., &mut wc).unwrap();
            let mut rhs = vec![0.; n];
            rhs[0] = a;
            rhs[2] = 2f64.powi(p);
            assert!(
                lu.solve_in_place(&mut rhs, &mut wc).is_err(),
                "n={n}, p={p}"
            );
            let e = lu.last_defect().unwrap();
            assert_eq!(
                e.kind,
                MassArithmeticDefectKind::ComponentwiseResidualExceeded
            );
            assert_eq!(e.row, Some(1));
            assert!((e.metric - 1.).abs() < 1e-14);
            assert!(lu.solve_in_place(&mut vec![0.; n], &mut wc).is_err());
            assert!(lu.faer_factor_bits().is_none());
        }
    }
}

#[test]
fn row_support_must_follow_the_original_equation_over_refactors() {
    for n in [2usize, 64, 65] {
        let mut lu = MassDenseLuClient::new(n, &eye(n)).unwrap();
        let mut wc = WorkCounters::default();
        for change in [0, 1, 2, 3, 0] {
            let problem = OdeProblem::new(
                "support",
                n,
                Arc::new(|_, _, f| {
                    f.fill(0.);
                    Ok(())
                }),
                None,
                Some(Arc::new(move |_, _| {
                    let mut j = vec![-0.; n * n];
                    match change {
                        1 => j[n - 1] = -1.,
                        2 => j[(n - 1) * n] = -1.,
                        3 => {
                            j[0] = 1.;
                            j[n - 1] = -1.;
                            j[(n - 1) * n] = -1.;
                            j[n * n - 1] = 1.;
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
            lu.linearize(&problem, 0., &vec![0.; n], &mut wc).unwrap();
            for alpha in [1., 3.] {
                lu.factor(alpha, &mut wc).unwrap();
                let mut rhs = vec![alpha; n];
                rhs[n - 1] = 2. * alpha;
                match change {
                    1 => rhs[0] += 2.,
                    2 => rhs[n - 1] += 1.,
                    3 => {
                        rhs[0] += 1.;
                        rhs[n - 1] -= 1.;
                    }
                    _ => {}
                }
                lu.solve_in_place(&mut rhs, &mut wc).unwrap();
                assert_eq!(rhs[0], 1.);
                assert_eq!(rhs[n - 1], 2.);
            }
        }
    }
}

#[test]
fn zero_state_column_must_not_mask_a_bad_split_solve() {
    let a = 2f64.powi(900);
    let b = 2f64.powi(-200);
    let l = 0.5894751544057045;
    let h = 2f64.powi(-16);
    for n in [3usize, 65] {
        let mut m = eye(n);
        m[0] = a;
        m[1] = a * (1. - l);
        m[n] = b;
        m[n + 1] = b;
        m[n + 2] = b * 2f64.powi(100);
        let p = Problem::new(n, move |_, _, v| {
            v.fill(0.);
            v[1] = b * l;
            Ok(())
        })
        .mass(m)
        .autonomous()
        .jacobian(Jacobian::dense(|_, _, j| {
            j.fill(0.);
            Ok(())
        }));
        let o = Options {
            h0: h,
            atol: Atol::Scalar(1e-12),
            rtol: 1e-6,
            max_steps: 8,
            dense_output: false,
            interior_error: InteriorError::Off,
            ..Options::default()
        };
        let y = vec![0.; n];
        for s in [
            Rodas5p::solve(&p, (0., h), &y, &o),
            VigilODE::solve_mass_fast(&p, (0., h), &y, &o),
        ] {
            let s = s.unwrap();
            if s.is_success() {
                assert_eq!(s.t.last(), Some(&h));
                assert!((s.final_state().unwrap()[1] - h).abs() < 1e-12);
            } else {
                assert!(s.stats.stop.is_some());
            }
        }
        let s = Rodas5p::solve_row_scaled(&p, (0., h), &y, &o).unwrap();
        assert!(s.is_success() && (s.final_state().unwrap()[1] - h).abs() < 1e-12);
    }
}

#[test]
fn empty_hint_validation_must_be_cache_independent() {
    let mut ws = RowScaledMassWorkspace::new();
    let h = 2f64.powi(-16);
    let o = Options {
        h0: h,
        ..Options::default()
    };
    let p = Problem::new(1, |_, _, v| {
        v[0] = 1.;
        Ok(())
    })
    .mass(vec![1.])
    .autonomous()
    .jacobian(Jacobian::dense(|_, _, j| {
        j.fill(0.);
        Ok(())
    }));
    for _ in 0..2 {
        assert!(
            ws.solve_mass_fast(&p, (0., h), &[0.], &o, Some(&[]))
                .is_err()
        );
        assert!(
            ws.solve_mass_fast(&p, (0., h), &[0.], &o, None)
                .unwrap()
                .is_success()
        );
    }
}
