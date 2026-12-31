//! Bit-exact access to the frozen S24 order selector `thomson::choose` and fixed counterexamples to it.
//! The exact judgement of many inputs is in research/vigilode_physics/s25/steps/A1.
use crate::thomson::choose;

/// Case: `t nu norm0 missing budget`. Answer: `L path damp total`, with `-` for an absent damping term,
/// or the refusal text of the selector. All numbers but L are f64 bit patterns in hexadecimal.
fn answer(case: &str) -> Result<String, String> {
    let x = case
        .split_whitespace()
        .map(|word| u64::from_str_radix(word, 16).map(f64::from_bits))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("{e} in case {case:?}"))?;
    let &[t, nu, norm0, missing, budget] = &x[..] else {
        return Err(format!("expected five bit patterns in case {case:?}"));
    };
    let hex = |x: f64| format!("{:016x}", x.to_bits());
    Ok(match choose(t, nu, norm0, missing, budget) {
        Ok(c) => {
            let damp = c.damp.map_or("-".into(), hex);
            format!("{} {} {damp} {}", c.l, hex(c.path), hex(c.total))
        }
        Err(refusal) => refusal.into(),
    })
}

/// One answer per line of standard input.
pub fn run() {
    for case in std::io::stdin().lines() {
        match answer(&case.expect("readable standard input")) {
            Ok(text) => println!("{text}"),
            Err(problem) => {
                eprintln!("{problem}");
                std::process::exit(2);
            }
        }
    }
}

/// The expected results are exact integer comparisons. At order 2 the bound is
/// missing + norm0 min(9 t^2/70, 9 t/(35 nu)).
#[cfg(test)]
mod tests {
    use super::*;

    /// x 2^k, which must be an integer of at most 2^53.
    fn units(x: f64, k: i32) -> u128 {
        let n = x * 2f64.powi(k);
        assert!(n.fract() == 0. && (0. ..=2f64.powi(53)).contains(&n));
        n as u128
    }

    /// t = 9/4: the bound is 729/1120. Factors 2 in t only scale it, and no smaller odd part of t fails like this.
    #[test]
    fn s24_defect_certifies_a_time_term_above_the_budget() {
        let budget = f64::from_bits(0x3fe4_d41d_41d4_1d41);
        assert!(729 << 53 > 1120 * units(budget, 53));
        assert_eq!(choose(2.25, 0., 1., 0., budget).unwrap().l, 2);
    }

    /// t = 1, nu = 5: the bound is 9/175. No positive integers t and nu with a smaller product fail like this.
    #[test]
    fn s24_defect_certifies_a_damping_term_above_the_budget() {
        let budget = f64::from_bits(0x3faa_54d8_80bb_3ee7);
        assert!(9 << 57 > 175 * units(budget, 57));
        assert_eq!(choose(1., 5., 1., 0., budget).unwrap().l, 2);
    }

    /// t = 11/2^28: the time term is 1089/560 of the gap 2^-53 between missing and budget.
    #[test]
    fn s24_defect_last_addition_hides_an_exceeded_budget() {
        let missing = 1f64.next_down();
        let gap = units(1., 53) - units(missing, 53);
        assert!(1089 > 560 * gap);
        let c = choose(11. * 2f64.powi(-28), 0., 1., missing, 1.).unwrap();
        assert_eq!((c.l, c.total), (2, 1.));
    }

    /// Largest relative excess found, row time, L = 54 of limits.csv in steps/A1. The exact bound lies 41 ulp above
    /// the budget and the first order that fits is 55.
    #[test]
    fn s24_defect_largest_excess_found() {
        let t = f64::from_bits(0x4050_4541_5d84_e234);
        let norm0 = f64::from_bits(0x4009_2de7_2c77_4496);
        let budget = f64::from_bits(0x3e05_8f90_5d19_7058);
        let c = choose(t, 0., norm0, 0., budget).unwrap();
        assert_eq!((c.l, c.total), (54, budget));
    }

    /// The bound is positive for every t > 0.
    #[test]
    fn s24_defect_reports_zero_for_a_positive_bound() {
        let c = choose(2f64.powi(-538), 0., 1., 0., 1e-13).unwrap();
        assert_eq!((c.l, c.path, c.total), (2, 0., 0.));
    }

    /// q = 1: the caller of S24 computes sqrt(1 + q^2/5) below sqrt(6/5). With t = 5/4 the bound is 45/224 of the
    /// norm. It fits the budget for the computed norm m/2^52, but not for the exact one.
    #[test]
    fn s24_defect_caller_norm_lies_below_the_exact_norm() {
        let norm = |q: f64| (1. + q * q / 5.).sqrt();
        let m = units(norm(1.), 52);
        assert!(5 * m * m < 6 << 104);
        let budget = f64::from_bits(0x3fcc_2b28_a08f_6725);
        let b = units(budget, 55);
        assert!(45 * m <= 28 * b && 5 * 224 * 224 * b * b < (6 * 45 * 45) << 110);
        assert_eq!(choose(1.25, 0., norm(1.), 0., budget).unwrap().l, 2);
        // q = 1/2 and -1/2 of the S24 benchmark are on the safe side.
        let m = units(norm(0.5), 52);
        assert!(20 * m * m >= 21 << 104);
    }

    /// t = 11/4: the bound 1089/1120 of order 2 fits. t = 80: order 64 fits, see the exact judgement in the row
    /// "example refused" of boundary.csv in steps/A1.
    #[test]
    fn s24_defect_drops_orders_whose_bound_fits() {
        let budget = f64::from_bits(0x3fef_1d41_d41d_41d5);
        assert!(1089 << 53 < 1120 * units(budget, 53));
        assert_eq!(choose(2.75, 0., 1., 0., budget).unwrap().l, 3);
        let budget = f64::from_bits(0x3df7_1119_2c5d_9487);
        assert_eq!(
            choose(80., 0., 1., 0., budget).unwrap_err(),
            "tail order exceeds resource cap"
        );
    }

    /// nu = 1/3 rounded up, t = 3: nu t exceeds 1 but rounds to 1, so the damping term is skipped.
    /// It is larger than the time term up to nu t = 2, nothing else changes.
    #[test]
    fn s24_rounded_product_only_hides_an_inactive_term() {
        let nu = (1f64 / 3.).next_up();
        assert!(3 * units(nu, 54) > 1 << 54 && 3. * nu == 1.);
        let skipped = choose(3., nu, 1., 0., 1e-3).unwrap();
        let kept = choose(3., nu.next_up(), 1., 0., 1e-3).unwrap();
        assert!(skipped.damp.is_none() && kept.damp.is_some_and(|damp| damp > kept.path));
        assert_eq!(
            (skipped.l, skipped.path, skipped.total),
            (kept.l, kept.path, kept.total)
        );
    }

    #[test]
    fn s24_input_limits_at_neighbouring_floats() {
        let ok = |t, nu, norm0, missing, budget| choose(t, nu, norm0, missing, budget).is_ok();
        assert!(ok(128., 0., 1., 0., 1e4) && !ok(128f64.next_up(), 0., 1., 0., 1e4));
        assert!(ok(1., 1000., 1., 0., 1.) && !ok(1., 1000f64.next_up(), 1., 0., 1.));
        assert!(ok(1., 0., 4., 0., 1.) && !ok(1., 0., 4f64.next_up(), 0., 1.));
        assert!(ok(0., 0., 1., 0., 1e-13) && !ok(0., 0., 1., 0., 1e-13f64.next_down()));
        assert!(ok(0., 0., 1., 1f64.next_down(), 1.) && !ok(0., 0., 1., 1., 1.));
        assert!(ok(-0., -0., -0., -0., 1.) && !ok(-5e-324, 0., 1., 0., 1.));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.] {
            for k in 0..5 {
                let mut x = [1., 1., 1., 0., 1.];
                x[k] = bad;
                assert!(!ok(x[0], x[1], x[2], x[3], x[4]));
            }
        }
    }

    #[test]
    fn text_interface_keeps_every_bit() {
        let case = "4002000000000000 0 3ff0000000000000 0 3fe4d41d41d41d41";
        assert_eq!(
            answer(case).unwrap(),
            "2 3fe4d41d41d41d41 - 3fe4d41d41d41d41"
        );
        assert_eq!(
            answer("7ff8000000000000 0 0 0 0").unwrap(),
            "unsupported scales or unresolved initial radiation"
        );
        assert!(answer("0 0 0 0").is_err() && answer("0 0 0 0 1e-13").is_err());
    }
}
