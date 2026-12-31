//! B5: Real VigilODE RODAS5P consumer for untiled axisymmetric Bianchi I photon transport,
//! with exact analytic `jvp` and `partial_t(t, u) = A_dot(t) u`, explicit physical-scope
//! refusals, and separate temporal vs angular/order refinement sweeps.

use std::sync::Arc;

use rodas5p_integrators::{
    AdaptiveStepConfig, MfStageSolvePolicy, OdeProblem, OutputSchedule, RoutingOptions,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};

use crate::b2_bianchi_i_derivation::{BianchiIGenerator, BianchiStateParams};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BianchiRefusal {
    NegativeScattering,
    NonPositiveScaleFactor,
    TiltedOrNonAxisymmetricUnsupported,
    UnknownInitialTail,
    OrderCapExceeded,
    InvalidHorizon,
}

impl BianchiRefusal {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NegativeScattering => "negative scattering rate nu < 0",
            Self::NonPositiveScaleFactor => "non-positive a_par <= 0",
            Self::TiltedOrNonAxisymmetricUnsupported => {
                "tilted or non-axisymmetric k_cov outside validated Bianchi I scope"
            }
            Self::UnknownInitialTail => "unknown initial high-order tail refused for certification",
            Self::OrderCapExceeded => "order L exceeds validated cap 64",
            Self::InvalidHorizon => "invalid or negative time horizon",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BianchiRegimeSpec {
    pub name: &'static str,
    pub k3: f64,
    pub h_iso: f64,
    pub sigma0: f64,
    pub omega: f64,
    pub nu: f64,
    pub t_end: f64,
    pub q: f64,
    pub tilted: bool,
    pub tail_known_zero: bool,
}

impl BianchiRegimeSpec {
    pub fn validate(&self) -> Result<(), BianchiRefusal> {
        if self.tilted {
            return Err(BianchiRefusal::TiltedOrNonAxisymmetricUnsupported);
        }
        if !self.tail_known_zero {
            return Err(BianchiRefusal::UnknownInitialTail);
        }
        if !self.nu.is_finite() || self.nu < 0.0 {
            return Err(BianchiRefusal::NegativeScattering);
        }
        if !self.t_end.is_finite() || self.t_end < 0.0 || !self.h_iso.is_finite() || self.h_iso < 0.0 {
            return Err(BianchiRefusal::InvalidHorizon);
        }
        if self.a_par(self.t_end) <= 0.0 {
            return Err(BianchiRefusal::NonPositiveScaleFactor);
        }
        Ok(())
    }

    /// Analytic scale factor a_par(t) = exp(H_iso * t + (sigma0/omega) * sin(omega * t))
    /// (reduces to exp((H_iso + sigma0) * t) as omega -> 0).
    pub fn a_par(&self, t: f64) -> f64 {
        let shear_int = if self.omega.abs() > 1e-12 {
            (self.sigma0 / self.omega) * (self.omega * t).sin()
        } else {
            self.sigma0 * t
        };
        (self.h_iso * t + shear_int).exp()
    }

    pub fn sigma_par(&self, t: f64) -> f64 {
        if self.omega.abs() > 1e-12 {
            self.sigma0 * (self.omega * t).cos()
        } else {
            self.sigma0
        }
    }

    pub fn sigma_par_dot(&self, t: f64) -> f64 {
        if self.omega.abs() > 1e-12 {
            -self.sigma0 * self.omega * (self.omega * t).sin()
        } else {
            0.0
        }
    }

    pub fn k_phys(&self, t: f64) -> f64 {
        self.k3 / self.a_par(t)
    }

    pub fn k_phys_dot(&self, t: f64) -> f64 {
        let h_par = self.h_iso + self.sigma_par(t);
        -h_par * self.k_phys(t)
    }

    pub fn params(&self, t: f64) -> BianchiStateParams {
        BianchiStateParams {
            k_phys: self.k_phys(t),
            sigma_par: self.sigma_par(t),
            nu: self.nu,
        }
    }

    pub fn params_dot(&self, t: f64) -> BianchiStateParams {
        BianchiStateParams {
            k_phys: self.k_phys_dot(t),
            sigma_par: self.sigma_par_dot(t),
            nu: 0.0,
        }
    }
}

pub fn solve_bianchi_rodas5p(
    spec: BianchiRegimeSpec,
    l: usize,
    p: i32,
) -> Result<([f64; 4], u64, u64), BianchiRefusal> {
    spec.validate()?;
    if !(2..=64).contains(&l) {
        return Err(BianchiRefusal::OrderCapExceeded);
    }
    let op = Arc::new(BianchiIGenerator::new(l));
    let op_r = op.clone();
    let op_j = op.clone();
    let op_t = op.clone();
    type PartialFn =
        Arc<dyn Fn(f64, &[f64], &mut [f64]) -> rodas5p_core::CoreResult<()> + Send + Sync>;
    let is_auto = spec.omega == 0.0 && spec.h_iso == 0.0 && spec.sigma0 == 0.0;
    let partial_t: Option<PartialFn> = if is_auto {
        None
    } else {
        Some(Arc::new(move |t: f64, u: &[f64], z: &mut [f64]| {
            op_t.apply(spec.params_dot(t), u, z);
            Ok(())
        }))
    };
    let ode = OdeProblem::new(
        spec.name,
        2 * l,
        Arc::new(move |t, u, z| {
            op_r.apply(spec.params(t), u, z);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |t, _, v, z| {
            op_j.apply(spec.params(t), v, z);
            Ok(())
        })),
        partial_t,
        is_auto,
        None,
        None,
    )
    .unwrap();
    let mut init = vec![0.0; 2 * l];
    init[0] = 1.0;
    init[2] = -spec.q / 5.0_f64.sqrt();
    let rtol = 10.0_f64.powi(-p);
    let ad = AdaptiveStepConfig {
        rtol,
        atol: rtol * 1e-3,
        initial_step: 0.002,
        max_attempts: 40_000,
        ..Default::default()
    };
    let sched = OutputSchedule::new(vec![0.0, spec.t_end]).unwrap();
    let linear = RoutingOptions::default().matrix_free;
    let res = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
        &ode,
        (0.0, spec.t_end),
        &init,
        &linear,
        &ad,
        &sched,
        MfStageSolvePolicy::ColumnTestedDoubling,
        false,
    )
    .unwrap()
    .observed;
    assert!(res.success && res.y.len() == 2);
    let y = &res.y[1];
    Ok((
        [y[0], y[1], -y[2], -y[l + 1]],
        res.counters.rhs_calls,
        res.counters.linear_iterations,
    ))
}

pub fn run_cli() {
    println!("regime,sweep,L,p,E,I1,I2,Q2,rhs,iters");
    let regimes = [
        BianchiRegimeSpec {
            name: "shear_reversal",
            k3: 0.8,
            h_iso: 0.15,
            sigma0: 0.5,
            omega: 2.0,
            nu: 0.5,
            t_end: 1.8,
            q: 0.5,
            tilted: false,
            tail_known_zero: true,
        },
        BianchiRegimeSpec {
            name: "zero_shear_flrw",
            k3: 1.0,
            h_iso: 0.3,
            sigma0: 0.0,
            omega: 0.0,
            nu: 1.0,
            t_end: 1.8,
            q: 0.5,
            tilted: false,
            tail_known_zero: true,
        },
        BianchiRegimeSpec {
            name: "weak_scattering",
            k3: 0.7,
            h_iso: 0.1,
            sigma0: 0.35,
            omega: 0.0,
            nu: 0.2,
            t_end: 1.8,
            q: 0.5,
            tilted: false,
            tail_known_zero: true,
        },
        BianchiRegimeSpec {
            name: "strong_scattering",
            k3: 0.7,
            h_iso: 0.1,
            sigma0: 0.35,
            omega: 0.0,
            nu: 25.0,
            t_end: 1.8,
            q: 0.5,
            tilted: false,
            tail_known_zero: true,
        },
    ];
    for spec in regimes {
        // 1. Temporal refinement at fixed L = 14
        for p in [6, 8, 10, 12] {
            let (y, rhs, iters) = solve_bianchi_rodas5p(spec, 14, p).unwrap();
            println!(
                "{},temporal,14,{p},{:.17e},{:.17e},{:.17e},{:.17e},{rhs},{iters}",
                spec.name, y[0], y[1], y[2], y[3]
            );
        }
        // 2. Order refinement at fixed p = 12
        for l in [6, 10, 14, 20] {
            let (y, rhs, iters) = solve_bianchi_rodas5p(spec, l, 12).unwrap();
            println!(
                "{},order,{l},12,{:.17e},{:.17e},{:.17e},{:.17e},{rhs},{iters}",
                spec.name, y[0], y[1], y[2], y[3]
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_unsupported_bianchi_inputs() {
        let base = BianchiRegimeSpec {
            name: "base",
            k3: 0.5,
            h_iso: 0.1,
            sigma0: 0.2,
            omega: 0.0,
            nu: 1.0,
            t_end: 1.0,
            q: 0.5,
            tilted: false,
            tail_known_zero: true,
        };
        assert_eq!(
            solve_bianchi_rodas5p(BianchiRegimeSpec { nu: -0.1, ..base }, 8, 8).unwrap_err(),
            BianchiRefusal::NegativeScattering
        );
        assert_eq!(
            solve_bianchi_rodas5p(BianchiRegimeSpec { tilted: true, ..base }, 8, 8).unwrap_err(),
            BianchiRefusal::TiltedOrNonAxisymmetricUnsupported
        );
        assert_eq!(
            solve_bianchi_rodas5p(BianchiRegimeSpec { tail_known_zero: false, ..base }, 8, 8)
                .unwrap_err(),
            BianchiRefusal::UnknownInitialTail
        );
        assert_eq!(
            solve_bianchi_rodas5p(base, 65, 8).unwrap_err(),
            BianchiRefusal::OrderCapExceeded
        );
    }

    #[test]
    fn zero_shear_static_matches_s24_thomson() {
        let spec = BianchiRegimeSpec {
            name: "static",
            k3: 1.0,
            h_iso: 0.0,
            sigma0: 0.0,
            omega: 0.0,
            nu: 1.0,
            t_end: 2.0,
            q: 0.5,
            tilted: false,
            tail_known_zero: true,
        };
        let (yb, _, _) = solve_bianchi_rodas5p(spec, 12, 10).unwrap();
        let (ys, _, _) = crate::a3_error_decomposition::solve_thomson_rodas5p(2.0, 1.0, 0.5, 0.0, 12, 10);
        let diff = yb
            .iter()
            .zip(&ys)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(diff < 1e-10, "diff={diff}");
    }
}
