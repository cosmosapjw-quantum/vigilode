//! E1: Exact moment obstruction for periodic heat kernels (`R = D T / h^2`).
//! - Universal Z-lattice barrier for `0 < R < 1/6`: `j^4 >= j^2 => 12 R^2 >= 2 R`.
//! - Separates mathematical threshold `1/6`, 7-point positivity threshold
//!   `r_- = (1 - sqrt(2/5))/2 ≈ 0.183772234`, and S24 implementation floor `1/5`.
//! - Explicitly tags evolution target: `ContinuumHeatEquation` vs `SemidiscreteRadiusOneMarkov`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodicEvolutionTarget {
    /// Targets exact continuous heat PDE `u_t = D Delta u` (`m_2 = 2R, m_4 = 12R^2, ...`).
    ContinuumHeatEquation,
    /// Targets exact matrix exponential `exp(t L_1)` of native radius-1 Markov Laplacian.
    SemidiscreteRadiusOneMarkov,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodicRegimeClass {
    /// `0 < R < 1/6`: impossible for ANY nonnegative integer-lattice kernel matching m2 and m4.
    UniversalNonneg4thMomentImpossible,
    /// `1/6 <= R < r_-`: 5-pt (m0..m4) nonnegative exists; 7-pt (m0..m6) has `w_2 < 0`.
    FivePtOkSevenPtNegativeW2,
    /// `r_- <= R < 1/5`: both 5-pt and 7-pt nonnegative for m=1; below S24 substep floor 1/5.
    SevenPtOkBelowS24Floor,
    /// `1/5 <= R <= 2/5`: inside S24 implementation floor and 7-pt positivity window.
    S24ImplementationAdmissible,
    /// `R > 2/5`: requires substepping `m >= ceil(2.5 R)` to remain inside S24 window.
    RequiresSubstepping,
}

impl PeriodicRegimeClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UniversalNonneg4thMomentImpossible => "universal_impossible_lt_1_6",
            Self::FivePtOkSevenPtNegativeW2 => "5pt_ok_7pt_neg_w2",
            Self::SevenPtOkBelowS24Floor => "7pt_ok_below_s24_floor",
            Self::S24ImplementationAdmissible => "s24_impl_admissible",
            Self::RequiresSubstepping => "requires_substepping",
        }
    }
}

/// Exact lower root `r_- = (1 - sqrt(2/5)) / 2` where 7-pt `w_2(r) = r(r - r^2 - 0.15)` vanishes.
pub fn r_minus_7pt() -> f64 {
    0.5 * (1.0 - (0.4_f64).sqrt())
}

/// 5-point symmetric weights matching `m_0 = 1, m_2 = 2r, m_4 = 12r^2`.
pub fn stencil_5pt(r: f64) -> [f64; 3] {
    let w2 = r * (6.0 * r - 1.0) / 12.0;
    let w1 = r * (4.0 - 6.0 * r) / 3.0;
    let w0 = 1.0 - 2.0 * (w1 + w2);
    [w0, w1, w2]
}

/// 7-point symmetric weights (S24 `periodic.rs`) matching `m_0, m_2, m_4, m_6`.
pub fn stencil_7pt(r: f64) -> [f64; 4] {
    [
        (18.0 - 49.0 * r + 84.0 * r * r - 60.0 * r * r * r) / 18.0,
        r * (6.0 - 13.0 * r + 10.0 * r * r) / 4.0,
        r * (r - r * r - 0.15),
        r * (2.0 - 15.0 * r + 30.0 * r * r) / 180.0,
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeriodicKernelDescriptor {
    pub r: f64,
    pub target: PeriodicEvolutionTarget,
    pub regime: PeriodicRegimeClass,
    pub w5_min: f64,
    pub w7_min: f64,
    pub moment_gap_m4_minus_m2: f64,
}

pub fn classify_periodic_r(r: f64) -> PeriodicKernelDescriptor {
    let rm = r_minus_7pt();
    let w5 = stencil_5pt(r);
    let w7 = stencil_7pt(r);
    let w5_min = w5.iter().copied().fold(f64::INFINITY, f64::min);
    let w7_min = w7.iter().copied().fold(f64::INFINITY, f64::min);
    let (regime, target) = if r < 1.0 / 6.0 {
        (
            PeriodicRegimeClass::UniversalNonneg4thMomentImpossible,
            PeriodicEvolutionTarget::SemidiscreteRadiusOneMarkov,
        )
    } else if r < rm {
        (
            PeriodicRegimeClass::FivePtOkSevenPtNegativeW2,
            PeriodicEvolutionTarget::ContinuumHeatEquation,
        )
    } else if r < 0.2 {
        (
            PeriodicRegimeClass::SevenPtOkBelowS24Floor,
            PeriodicEvolutionTarget::ContinuumHeatEquation,
        )
    } else if r <= 0.4 {
        (
            PeriodicRegimeClass::S24ImplementationAdmissible,
            PeriodicEvolutionTarget::ContinuumHeatEquation,
        )
    } else {
        (
            PeriodicRegimeClass::RequiresSubstepping,
            PeriodicEvolutionTarget::ContinuumHeatEquation,
        )
    };
    PeriodicKernelDescriptor {
        r,
        target,
        regime,
        w5_min,
        w7_min,
        moment_gap_m4_minus_m2: 12.0 * r * r - 2.0 * r,
    }
}

pub fn run_cli() {
    let rm = r_minus_7pt();
    let probes = [
        0.05,
        0.10,
        0.15,
        1.0 / 6.0 - 1e-6,
        1.0 / 6.0,
        0.175,
        rm - 1e-6,
        rm,
        0.19,
        0.2 - 1e-6,
        0.2,
        0.25,
        0.348_976_661_009_841_54,
        0.4,
        0.5,
    ];
    println!("r,regime,target,m4_minus_m2,w5_min,w7_min,w7_2");
    for r in probes {
        let d = classify_periodic_r(r);
        let w7 = stencil_7pt(r);
        let tgt = match d.target {
            PeriodicEvolutionTarget::ContinuumHeatEquation => "ContinuumHeatEquation",
            PeriodicEvolutionTarget::SemidiscreteRadiusOneMarkov => "SemidiscreteRadiusOneMarkov",
        };
        println!(
            "{r:.17e},{},{tgt},{:.17e},{:.17e},{:.17e},{:.17e}",
            d.regime.as_str(),
            d.moment_gap_m4_minus_m2,
            d.w5_min,
            d.w7_min,
            w7[2]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_one_sixth_r_minus_and_one_fifth() {
        let rm = r_minus_7pt();
        assert!((rm - 0.183_772_233_983_162_05).abs() < 1e-15);

        let below = classify_periodic_r(1.0 / 6.0 - 1e-5);
        assert_eq!(below.regime, PeriodicRegimeClass::UniversalNonneg4thMomentImpossible);
        assert_eq!(below.target, PeriodicEvolutionTarget::SemidiscreteRadiusOneMarkov);
        assert!(below.moment_gap_m4_minus_m2 < 0.0 && below.w5_min < 0.0 && below.w7_min < 0.0);

        let mid = classify_periodic_r(0.175);
        assert_eq!(mid.regime, PeriodicRegimeClass::FivePtOkSevenPtNegativeW2);
        assert!(mid.w5_min >= 0.0 && mid.w7_min < 0.0);

        let hi = classify_periodic_r(0.19);
        assert_eq!(hi.regime, PeriodicRegimeClass::SevenPtOkBelowS24Floor);
        assert!(hi.w5_min >= 0.0 && hi.w7_min >= 0.0);

        let s24 = classify_periodic_r(0.25);
        assert_eq!(s24.regime, PeriodicRegimeClass::S24ImplementationAdmissible);
        assert_eq!(s24.target, PeriodicEvolutionTarget::ContinuumHeatEquation);
    }
}
