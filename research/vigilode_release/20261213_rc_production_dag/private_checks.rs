#[cfg(test)]
mod rc_production_checks {
    use super::*;

    #[test]
    fn normal_floor_is_stricter_than_the_oracle_text() {
        let u = f64::from_bits(0.5f64.to_bits() - 1);
        let eff = 2.0 * f64::MIN_POSITIVE;
        for k in [49, 51] {
            let bound = 2.0f64.powi(-1022 + k);
            let s = 2.0f64.powi(-k);
            assert_eq!(s * bound, f64::MIN_POSITIVE);
            assert_eq!(u * eff, s * bound);
            assert!(cancellation_exceeds(bound, 51 - k, u, 1.0, -1021, 0.25).is_some());
            assert!(!normal_cancellation_passes(
                bound,
                s,
                u * eff,
                u * eff >= NORMAL_FAST_FLOOR
            ));
        }
    }

    #[test]
    fn rounded_slow_and_fast_are_not_exact_real_comparisons() {
        let u = 1.0 + f64::EPSILON;
        let eff = 1.0 - f64::EPSILON;
        let (m, e) = frexp_pos(eff);
        assert_eq!(u * eff, 1.0);
        assert!(cancellation_exceeds(2.0f64.powi(49), 2, u, m, e, 0.25).is_none());
        assert!(normal_cancellation_passes(
            2.0f64.powi(49),
            2.0f64.powi(-49),
            u * eff,
            true
        ));
    }

    #[test]
    fn overflowing_opposite_products_exercise_scaled_branch() {
        let a = 2.0f64.powi(600);
        let b = 2.0f64.powi(500);
        assert!((a * b).is_infinite());
        let (eta, d) = row_componentwise_residual_fast(&[a, -a], &[b, b], 0.0, 1.0e-14);
        assert_eq!(eta, Some(0.0));
        assert!(matches!(
            d,
            RowDenom::Scaled {
                mant: 1.0,
                exp: 1101
            }
        ));
    }

    #[test]
    fn nonfinite_has_priority_over_an_earlier_zero_pencil_row() {
        for n in [2usize, 64, 65, 180] {
            let mut m = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = 1.;
            }
            m[n + 1] = f64::MAX;
            let mut c = MassDenseLuClient::new(n, &m).unwrap();
            c.jacobian.as_mut_slice()[0] = 2.;
            let mut wc = WorkCounters::default();
            assert!(c.factor(2., &mut wc).is_err());
            let d = c.last_defect().unwrap();
            assert_eq!(d.kind, MassArithmeticDefectKind::AssemblyNonFinite);
            assert_eq!((d.row, d.col), (Some(1), Some(1)));
            assert!(c.solve_in_place(&mut vec![1.; n], &mut wc).is_err());
        }
    }

    #[test]
    fn offdiagonal_singleton_reaches_the_postsolve_gate() {
        let mut c = MassDenseLuClient::new(3, &[0., 0., 0., 0., 1., 0., 0., 0., 1.]).unwrap();
        c.jacobian
            .as_mut_slice()
            .copy_from_slice(&[0., -1., 0., -1., 1., 0., 0., 0., 0.]);
        c.configure_step_scales(1., &[], 0., &[0.; 3]);
        c.factor(1., &mut WorkCounters::default()).unwrap();
        c.rhs_saved.copy_from_slice(&[0., 0., 1.]);
        let (d, inv) = c
            .check_post_solve_safety(&[0., 1e-30, 1.], false)
            .unwrap_err();
        assert_eq!(
            d.kind,
            MassArithmeticDefectKind::ComponentwiseResidualExceeded
        );
        assert_eq!(d.row, Some(0));
        assert!(inv);
    }
}
