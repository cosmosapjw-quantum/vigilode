//! C2: Conditional `eta` upper bounds under explicit physical priors,
//! explicit refusal of finite-sample-only tail certification, and Gauss-root
//! invisibility counterexample. Real BRR inputs remain `HOLD_AWAITING_PRIOR`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EtaPrior {
    /// Parseval bound: `||f||_{L^2(dmu/2)} <= total_l2_upper` with known low-order norm.
    AngularL2EnergyPrior {
        total_l2_upper: f64,
        low_l2_norm: f64,
    },
    /// Nonnegative Stokes bound: `0 <= I(mu) <= i_max_linf`, and if `polarized`, `|Q| <= I`.
    PointwiseBoundedStokesPrior {
        i_max_linf: f64,
        low_l2_norm: f64,
        polarized: bool,
    },
    /// Laplace-Beltrami Sobolev seminorm: `||(-Delta_{S^2})^m f||_{L^2(dmu/2)} <= s_m_upper`.
    /// For cutoff `cutoff_l`, every omitted mode has eigenvalue `>= (cutoff_l+1)(cutoff_l+2)`.
    /// At `cutoff_l = 2`, `(2+1)(2+2) = 12`, giving `eta <= s_m_upper / 12^m`.
    AngularSobolevPrior {
        s_m_upper: f64,
        order_m: u32,
        cutoff_l: usize,
    },
    /// Finite angular sample grid alone cannot bound an infinite multipole tail.
    FiniteGridSampleOnly {
        n_samples: usize,
        sample_values_max: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriorRefusal {
    FiniteSampleCannotBoundInfiniteTail,
    InvalidPriorParameter,
    InconsistentPriorEnergy,
    NonPositiveCutoffEigenvalue,
}

impl PriorRefusal {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FiniteSampleCannotBoundInfiniteTail => {
                "finite_sample_cannot_bound_infinite_tail"
            }
            Self::InvalidPriorParameter => "invalid_prior_parameter",
            Self::InconsistentPriorEnergy => "inconsistent_prior_energy",
            Self::NonPositiveCutoffEigenvalue => "non_positive_cutoff_eigenvalue",
        }
    }
}

/// Evaluates a conditional upper bound on the omitted tail L2 norm `eta`.
/// Uses outward safety rounding on arithmetic bounds and refuses finite-sample-only inputs.
pub fn conditional_eta_upper(prior: EtaPrior) -> Result<f64, PriorRefusal> {
    match prior {
        EtaPrior::AngularL2EnergyPrior {
            total_l2_upper,
            low_l2_norm,
        } => {
            if !total_l2_upper.is_finite()
                || !low_l2_norm.is_finite()
                || total_l2_upper < 0.0
                || low_l2_norm < 0.0
            {
                return Err(PriorRefusal::InvalidPriorParameter);
            }
            if low_l2_norm > total_l2_upper {
                return Err(PriorRefusal::InconsistentPriorEnergy);
            }
            let diff_sq = (total_l2_upper - low_l2_norm) * (total_l2_upper + low_l2_norm);
            let eta = diff_sq.max(0.0).sqrt();
            Ok(if eta == 0.0 {
                0.0
            } else {
                eta * (1.0 + 16.0 * f64::EPSILON)
            })
        }
        EtaPrior::PointwiseBoundedStokesPrior {
            i_max_linf,
            low_l2_norm,
            polarized,
        } => {
            if !i_max_linf.is_finite()
                || !low_l2_norm.is_finite()
                || i_max_linf < 0.0
                || low_l2_norm < 0.0
            {
                return Err(PriorRefusal::InvalidPriorParameter);
            }
            let total_sq = if polarized { 2.0 } else { 1.0 } * i_max_linf * i_max_linf;
            let low_sq = low_l2_norm * low_l2_norm;
            if low_sq > total_sq {
                return Err(PriorRefusal::InconsistentPriorEnergy);
            }
            let eta = (total_sq - low_sq).max(0.0).sqrt();
            Ok(if eta == 0.0 {
                0.0
            } else {
                eta * (1.0 + 16.0 * f64::EPSILON)
            })
        }
        EtaPrior::AngularSobolevPrior {
            s_m_upper,
            order_m,
            cutoff_l,
        } => {
            if !s_m_upper.is_finite() || s_m_upper < 0.0 || order_m == 0 {
                return Err(PriorRefusal::InvalidPriorParameter);
            }
            let eig = ((cutoff_l + 1) as f64) * ((cutoff_l + 2) as f64);
            if !eig.is_finite() || eig <= 0.0 {
                return Err(PriorRefusal::NonPositiveCutoffEigenvalue);
            }
            let denom = eig.powi(order_m as i32);
            if !denom.is_finite() || denom <= 0.0 {
                return Err(PriorRefusal::InvalidPriorParameter);
            }
            let eta = s_m_upper / denom;
            Ok(if eta == 0.0 {
                0.0
            } else {
                eta * (1.0 + 16.0 * f64::EPSILON)
            })
        }
        EtaPrior::FiniteGridSampleOnly {
            n_samples: _,
            sample_values_max: _,
        } => Err(PriorRefusal::FiniteSampleCannotBoundInfiniteTail),
    }
}

/// Evaluates Legendre polynomial `P_n(x)` via three-term recurrence.
pub fn legendre_p(n: usize, x: f64) -> f64 {
    if n == 0 {
        return 1.0;
    }
    if n == 1 {
        return x;
    }
    let (mut p0, mut p1) = (1.0, x);
    for k in 1..n {
        let kf = k as f64;
        let p2 = ((2.0 * kf + 1.0) * x * p1 - kf * p0) / (kf + 1.0);
        p0 = p1;
        p1 = p2;
    }
    p1
}

/// Normalized `L^2(dmu/2)` norm of `alpha * P_n(mu)` is `|alpha| / sqrt(2n+1)`.
pub fn legendre_tail_l2(n: usize, alpha: f64) -> f64 {
    alpha.abs() / ((2 * n + 1) as f64).sqrt()
}

pub fn required_moments_checklist(cutoff_l: usize) -> Vec<&'static str> {
    if cutoff_l <= 2 {
        vec![
            "angular_l2_energy_or_pointwise_I_max",
            "sobolev_regularity_bound_laplace_beltrami_m",
            "polarization_Q_bound_if_polarized",
            "optical_depth_and_shear_history_on_t_interval",
        ]
    } else {
        vec![
            "explicit_initial_moments_l_3_to_cutoff_l",
            "angular_l2_energy_or_pointwise_I_max",
            "sobolev_regularity_bound_laplace_beltrami_m",
            "polarization_Q_bound_if_polarized",
            "optical_depth_and_shear_history_on_t_interval",
        ]
    }
}

pub fn run_cli() {
    let low_norm = (1.0_f64 + (0.2_f64 / 5.0_f64.sqrt()).powi(2)).sqrt();
    let cases: [(&str, EtaPrior, &str); 6] = [
        (
            "parseval_l2_1p05",
            EtaPrior::AngularL2EnergyPrior {
                total_l2_upper: 1.05,
                low_l2_norm: low_norm,
            },
            "conditional_bound",
        ),
        (
            "stokes_unpol_imax_1p2",
            EtaPrior::PointwiseBoundedStokesPrior {
                i_max_linf: 1.2,
                low_l2_norm: low_norm,
                polarized: false,
            },
            "conditional_bound",
        ),
        (
            "stokes_pol_imax_1p2",
            EtaPrior::PointwiseBoundedStokesPrior {
                i_max_linf: 1.2,
                low_l2_norm: low_norm,
                polarized: true,
            },
            "conditional_bound",
        ),
        (
            "sobolev_m1_s1_L2",
            EtaPrior::AngularSobolevPrior {
                s_m_upper: 1.0,
                order_m: 1,
                cutoff_l: 2,
            },
            "conditional_bound",
        ),
        (
            "sobolev_m2_s1_L2",
            EtaPrior::AngularSobolevPrior {
                s_m_upper: 1.0,
                order_m: 2,
                cutoff_l: 2,
            },
            "conditional_bound",
        ),
        (
            "finite_gl8_only",
            EtaPrior::FiniteGridSampleOnly {
                n_samples: 8,
                sample_values_max: 1.2,
            },
            "refused",
        ),
    ];

    println!("case_id,status,eta_upper,reason,real_input_status");
    for (id, prior, _kind) in cases {
        match conditional_eta_upper(prior) {
            Ok(eta) => println!("{id},conditional_ok,{eta:.17e},none,HOLD_AWAITING_PRIOR"),
            Err(err) => println!("{id},refused,NaN,{},HOLD_AWAITING_PRIOR", err.as_str()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_sample_only_is_explicitly_refused() {
        let err = conditional_eta_upper(EtaPrior::FiniteGridSampleOnly {
            n_samples: 64,
            sample_values_max: 1.0,
        })
        .unwrap_err();
        assert_eq!(err, PriorRefusal::FiniteSampleCannotBoundInfiniteTail);
    }

    #[test]
    fn sobolev_and_parseval_bounds_match_analytic_formulas() {
        // L=2 => (3*4)^2 = 144 => S_2 / 144
        let eta_s2 = conditional_eta_upper(EtaPrior::AngularSobolevPrior {
            s_m_upper: 1.44,
            order_m: 2,
            cutoff_l: 2,
        })
        .unwrap();
        assert!(eta_s2 >= 0.01 && eta_s2 <= 0.01 * (1.0 + 1e-13));

        // Parseval: sqrt(5^2 - 3^2) = 4
        let eta_p = conditional_eta_upper(EtaPrior::AngularL2EnergyPrior {
            total_l2_upper: 5.0,
            low_l2_norm: 3.0,
        })
        .unwrap();
        assert!(eta_p >= 4.0 && eta_p <= 4.0 * (1.0 + 1e-13));

        // Inconsistent energy must fail, not return 0.
        assert_eq!(
            conditional_eta_upper(EtaPrior::AngularL2EnergyPrior {
                total_l2_upper: 1.0,
                low_l2_norm: 1.1,
            })
            .unwrap_err(),
            PriorRefusal::InconsistentPriorEnergy
        );
        // Check Stokes polarized vs unpolarized factor sqrt(2*I^2 - low^2) vs sqrt(I^2 - low^2)
        let eu = conditional_eta_upper(EtaPrior::PointwiseBoundedStokesPrior {
            i_max_linf: 1.0,
            low_l2_norm: 0.6,
            polarized: false,
        })
        .unwrap();
        let ep = conditional_eta_upper(EtaPrior::PointwiseBoundedStokesPrior {
            i_max_linf: 1.0,
            low_l2_norm: 0.6,
            polarized: true,
        })
        .unwrap();
        assert!(eu >= 0.8 && ep > eu);
        assert!(!required_moments_checklist(2).is_empty());
        assert!(required_moments_checklist(4).len() > required_moments_checklist(2).len());
    }
}
