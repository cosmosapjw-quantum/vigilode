//! F1: Unified integration self-test exercising every validated S25 route and every
//! explicit refusal/failure mode without suppressing lint warnings.

use std::f64::consts::PI;

use rodas5p_integrators::mol::SphereGrid;

use crate::a2_rigorous_choose::{ChooseError, choose_rigorous};
use crate::b2_bianchi_i_derivation::BianchiStateParams;
use crate::b3_shear_contractivity::choose_s24_if_shear_free;
use crate::b4_residual_adjoint_bound::compute_certified_tail_bounds;
use crate::b5_bianchi_rodas5p::{BianchiRefusal, BianchiRegimeSpec};
use crate::c1_unknown_tail::{
    FieldRealizability, InitialTail, InitialTailError, check_stokes_realizable,
    choose_with_initial_tail,
};
use crate::c2_conditional_eta::{
    EtaPrior, PriorRefusal, conditional_eta_upper, legendre_p, legendre_tail_l2,
    required_moments_checklist,
};
use crate::c3_tail_gain::{
    TailBudgetDecision, assess_initial_tail_budget, compute_tail_transfer_gain,
};
use crate::d2_polar_contract::{
    BandwidthClaim, GuardedPolarGrid, LongitudeAlignment, PolarContractError, SamplingKind,
    SignContract,
};
use crate::d3_sphere_fct::{FctError, SphereFctFv4};
use crate::d4_sphere_suite::{
    SphereRoute, SphereRouteRefusal, SphereRouteRequest, select_verified_sphere_route,
};
use crate::e1_moment_obstruction::{
    PeriodicEvolutionTarget, PeriodicRegimeClass, classify_periodic_r,
};
use crate::e2_periodic_regimes::{AnisotropicPeriodicHeat, PeriodicError};
use crate::e3_consumer_cost::advance_fast;
use crate::g1_bianchi_damped_closure::{
    DampedClosureError, certify_timedep_bianchi_closure, choose_timedep_bianchi_l,
};
use crate::g2_sphere_fct_rk4::SphereFctSspRk104;
use crate::g3_brr_real_tail_bounds::{
    BRR43_CP22_SHA256, BrrInputRegime, BrrTailVerdict, REC_V2_KNOTS, REC_V2_SHA256,
    assess_brr_tail_regime, brr_beta_max,
};

pub struct GateCheck {
    pub id: &'static str,
    pub passed: bool,
    pub detail: String,
}

pub fn run_all_checks() -> Vec<GateCheck> {
    let mut out = Vec::new();

    // A2: rigorous selector OK + order cap refusal
    let a2_ok = choose_rigorous(64.0, 1.0, 1.0, 0.0, 1e-7).is_ok();
    let a2_cap =
        choose_rigorous(128.0, 0.0, 1.0, 0.0, 1e-7).err() == Some(ChooseError::OrderCapExceeded);
    out.push(GateCheck {
        id: "A2_rigorous_and_cap",
        passed: a2_ok && a2_cap,
        detail: format!("t64_ok={a2_ok};t128_cap={a2_cap}"),
    });

    // B3: shear-free allowed, non-zero shear refused
    let b3_ok = choose_s24_if_shear_free(4.0, 1.0, 0.0, 1.0, 0.0, 1e-6).is_ok();
    let b3_ref = choose_s24_if_shear_free(4.0, 1.0, 0.3, 1.0, 0.0, 1e-6).is_err();
    out.push(GateCheck {
        id: "B3_shear_guard",
        passed: b3_ok && b3_ref,
        detail: format!("zero_shear_ok={b3_ok};shear_refused={b3_ref}"),
    });

    // B4: padded adjoint OK, unpadded refused
    let p_b4 = BianchiStateParams {
        k_phys: 0.8,
        sigma_par: 0.3,
        nu: 1.0,
    };
    let b4_ok = compute_certified_tail_bounds(6, 12, p_b4, 0.5, 1.0, 0.0, 64).is_ok();
    let b4_ref = compute_certified_tail_bounds(6, 7, p_b4, 0.5, 1.0, 0.0, 64).is_err();
    out.push(GateCheck {
        id: "B4_adjoint_pad_guard",
        passed: b4_ok && b4_ref,
        detail: format!("padded_ok={b4_ok};unpadded_refused={b4_ref}"),
    });

    // B5: BianchiRegimeSpec validation refusal strings
    let bad_tilt = BianchiRegimeSpec {
        name: "tilted",
        k3: 1.0,
        h_iso: 0.0,
        sigma0: 0.2,
        omega: 0.0,
        nu: 1.0,
        t_end: 1.0,
        q: 0.5,
        tilted: true,
        tail_known_zero: true,
    };
    let b5_err = bad_tilt.validate().unwrap_err();
    let b5_ok =
        b5_err == BianchiRefusal::TiltedOrNonAxisymmetricUnsupported && !b5_err.as_str().is_empty();
    out.push(GateCheck {
        id: "B5_bianchi_refusal",
        passed: b5_ok,
        detail: b5_err.as_str().to_string(),
    });

    // C1: InitialTail::{KnownZero, Bounded, Unknown}, choose_with_initial_tail, FieldRealizability, check_stokes_realizable
    let c1_zero = InitialTail::KnownZero.certified_eta() == Ok(0.0);
    let c1_bnd = choose_with_initial_tail(2.0, 1.0, 1.0, InitialTail::Bounded(1e-6), 1e-4).is_ok();
    let c1_unk = choose_with_initial_tail(2.0, 1.0, 1.0, InitialTail::Unknown, 1e-4).err()
        == Some(InitialTailError::UnknownTailRefusedForCertification);
    let real_kind = FieldRealizability::NonnegativeStokesDistribution;
    let signed_kind = FieldRealizability::SignedFourierPerturbation;
    let c1_real = check_stokes_realizable(&[1.0, 1.2], &[0.1, -0.2])
        && !check_stokes_realizable(&[-0.1, 1.0], &[0.0, 0.0])
        && real_kind != signed_kind;
    out.push(GateCheck {
        id: "C1_initial_tail_contract",
        passed: c1_zero && c1_bnd && c1_unk && c1_real,
        detail: format!("zero={c1_zero};bnd={c1_bnd};unk_ref={c1_unk};real={c1_real}"),
    });

    // C2: Conditional eta bounds, finite-sample refusal, legendre_p, legendre_tail_l2, required_moments_checklist
    let c2_sob = conditional_eta_upper(EtaPrior::AngularSobolevPrior {
        s_m_upper: 1.44,
        order_m: 2,
        cutoff_l: 2,
    })
    .is_ok();
    let c2_ref = conditional_eta_upper(EtaPrior::FiniteGridSampleOnly {
        n_samples: 8,
        sample_values_max: 1.0,
    })
    .err()
        == Some(PriorRefusal::FiniteSampleCannotBoundInfiniteTail);
    let c2_p = (legendre_p(2, 1.0) - 1.0).abs() < 1e-14 && legendre_tail_l2(8, 100.0) > 24.0;
    let c2_list = !required_moments_checklist(2).is_empty();
    out.push(GateCheck {
        id: "C2_prior_and_sample_refusal",
        passed: c2_sob && c2_ref && c2_p && c2_list,
        detail: format!("sob={c2_sob};ref={c2_ref};gl_norm={c2_p};list={c2_list}"),
    });

    // C3: Transfer gain and short-circuit refusal
    let p_c3 = BianchiStateParams {
        k_phys: 1.0,
        sigma_par: 0.0,
        nu: 10.0,
    };
    let g_c3 = compute_tail_transfer_gain(2, 18, p_c3, 2.0, 1e-4, 400).unwrap();
    let c3_adm = matches!(
        assess_initial_tail_budget(InitialTail::Bounded(1e-3), &g_c3),
        TailBudgetDecision::Admissible { .. }
    );
    let p_c3_free = BianchiStateParams {
        k_phys: 1.0,
        sigma_par: 0.0,
        nu: 0.0,
    };
    let g_free = compute_tail_transfer_gain(2, 18, p_c3_free, 2.0, 1e-4, 400).unwrap();
    let c3_skip = matches!(
        assess_initial_tail_budget(InitialTail::Bounded(1e-2), &g_free),
        TailBudgetDecision::TailDominatedRefusal {
            reintegration_skipped: true,
            ..
        }
    );
    out.push(GateCheck {
        id: "C3_gain_and_short_circuit",
        passed: g_c3.certified_gain_upper < 1e-3 && c3_adm && c3_skip,
        detail: format!("nu10_adm={c3_adm};free_skip={c3_skip}"),
    });

    // D2: GuardedPolarGrid OK + 4 contract refusals (incl. PointGauss)
    let d2_e1 = GuardedPolarGrid::new(
        16,
        32,
        SamplingKind::CellAverages,
        LongitudeAlignment::HalfCellMidpoint,
        BandwidthClaim::DeclaredVerified(12),
        SignContract::SignedAllowed,
    )
    .err()
        == Some(PolarContractError::CellAveragesNotSupported);
    let d2_e2 = GuardedPolarGrid::new(
        16,
        32,
        SamplingKind::PointMidpoints,
        LongitudeAlignment::SeamAlignedZero,
        BandwidthClaim::DeclaredVerified(12),
        SignContract::SignedAllowed,
    )
    .err()
        == Some(PolarContractError::LongitudeSeamMismatch);
    let d2_e3 = GuardedPolarGrid::new(
        16,
        32,
        SamplingKind::PointMidpoints,
        LongitudeAlignment::HalfCellMidpoint,
        BandwidthClaim::Unasserted,
        SignContract::SignedAllowed,
    )
    .err()
        == Some(PolarContractError::BandwidthNotDeclared);
    let d2_e4 = GuardedPolarGrid::new(
        16,
        32,
        SamplingKind::PointMidpoints,
        LongitudeAlignment::HalfCellMidpoint,
        BandwidthClaim::DeclaredVerified(12),
        SignContract::NonnegativeRequired,
    )
    .err()
        == Some(PolarContractError::PositivityNotGuaranteed);
    let d2_ok_grid = GuardedPolarGrid::new(
        16,
        32,
        SamplingKind::PointGauss,
        LongitudeAlignment::HalfCellMidpoint,
        BandwidthClaim::DeclaredVerified(12),
        SignContract::SignedAllowed,
    )
    .unwrap();
    let d2_run = d2_ok_grid.alias_unobservable_on_grid
        && d2_ok_grid
            .analyze_and_evolve(&vec![1.0; 16 * 32], 0.05)
            .is_ok();
    let d2_msg = !PolarContractError::CellAveragesNotSupported
        .as_str()
        .is_empty();
    out.push(GateCheck {
        id: "D2_guarded_polar_contracts",
        passed: d2_e1 && d2_e2 && d2_e3 && d2_e4 && d2_run && d2_msg,
        detail: format!("refusals={d2_e1}/{d2_e2}/{d2_e3}/{d2_e4};gauss_ok={d2_run}"),
    });

    // D3: SphereFctFv4 CFL refusal + diffusivity field read
    let g_d3 = SphereGrid::new(12, 24, 1.0).unwrap();
    let fct = SphereFctFv4::new(g_d3.clone(), 0.5).unwrap();
    let m0 = vec![1.0; g_d3.count()];
    let d3_err = fct
        .single_euler_mass_step(&m0, fct.dt_pos() * 1.1)
        .unwrap_err();
    let d3_ok = d3_err == FctError::ExceedsPositivityCfl
        && !d3_err.as_str().is_empty()
        && fct.diffusivity == 0.5;
    out.push(GateCheck {
        id: "D3_fct_cfl_guard",
        passed: d3_ok,
        detail: d3_err.as_str().to_string(),
    });

    // D4: select_verified_sphere_route valid + refusals (including BandLimitRequiredForSpectral label)
    let d4_sel = select_verified_sphere_route(SphereRouteRequest {
        need_nonnegative: true,
        need_mass_conservation: true,
        need_interior_4th_order: true,
        declared_band_limited: false,
        polar_ring_4th_order_required: false,
        n_t: 16,
        n_p: 32,
    }) == Ok(SphereRoute::SphereFctFv4Substepped);
    let d4_ref = select_verified_sphere_route(SphereRouteRequest {
        need_nonnegative: true,
        need_mass_conservation: true,
        need_interior_4th_order: true,
        declared_band_limited: false,
        polar_ring_4th_order_required: true,
        n_t: 16,
        n_p: 32,
    })
    .err()
        == Some(SphereRouteRefusal::PolarRingFourthOrderUnverified);
    let d4_lbl = !SphereRouteRefusal::PolarRingFourthOrderUnverified
        .as_str()
        .is_empty()
        && !SphereRouteRefusal::BandLimitRequiredForSpectral
            .as_str()
            .is_empty();
    out.push(GateCheck {
        id: "D4_sphere_route_selector",
        passed: d4_sel && d4_ref && d4_lbl,
        detail: format!("sel_fct={d4_sel};polar4_refused={d4_ref}"),
    });

    // E1/E2/E3: periodic obstruction, short refusal, target/diffs metadata, bitwise fast advance
    let e1_d = classify_periodic_r(0.1);
    let e1_ok = e1_d.regime == PeriodicRegimeClass::UniversalNonneg4thMomentImpossible
        && e1_d.target == PeriodicEvolutionTarget::SemidiscreteRadiusOneMarkov;
    let e2_err =
        AnisotropicPeriodicHeat::new(&[16, 16], &[2.0 * PI, 2.0 * PI], &[0.5, 0.5], 0.01, true)
            .unwrap_err();
    let e2_ref = e2_err == PeriodicError::ShortInterval && !e2_err.as_str().is_empty();
    let op_e3 =
        AnisotropicPeriodicHeat::new(&[16, 16], &[2.0 * PI, 2.0 * PI], &[0.5, 0.5], 0.4, true)
            .unwrap();
    let x_e3: Vec<f64> = (0..op_e3.count())
        .map(|i| 1.0 + 0.2 * (i as f64 * 0.1).sin())
        .collect();
    let bit_ok = op_e3
        .advance(&x_e3)
        .unwrap()
        .iter()
        .zip(advance_fast(&op_e3, &x_e3).unwrap())
        .all(|(a, b)| a.to_bits() == b.to_bits());
    let meta_ok = op_e3.diffs == vec![0.5, 0.5]
        && op_e3.target == PeriodicEvolutionTarget::ContinuumHeatEquation;
    out.push(GateCheck {
        id: "E1_E2_E3_periodic_gate",
        passed: e1_ok && e2_ref && bit_ok && meta_ok,
        detail: format!("e1={e1_ok};short_ref={e2_ref};bitwise={bit_ok};meta={meta_ok}"),
    });

    // G1: time-dependent damped 2-block Metzler closure & strict refusals
    let g1_hist = |t: f64| BianchiStateParams {
        k_phys: 0.8 / (1.0 + 0.3 * t),
        sigma_par: 0.6 * (2.5 * t).cos(),
        nu: 12.0,
    };
    let g1_rep =
        certify_timedep_bianchi_closure(8, 16, &g1_hist, &[], 1.2, 1.0, InitialTail::KnownZero, 64);
    let g1_tight = g1_rep
        .map(|r| {
            r.tier2_damped_adjoint_certified <= r.tier1_damped_metzler
                && r.tier1_damped_metzler < r.undamped_tier1_ref
        })
        .unwrap_or(false);
    let g1_err =
        choose_timedep_bianchi_l(&g1_hist, &[], 1.2, 1.0, InitialTail::Unknown, 1e-3, 12, 6)
            .unwrap_err();
    let g1_unk = g1_err == DampedClosureError::UnknownInitialTail && !g1_err.as_str().is_empty();
    out.push(GateCheck {
        id: "G1_damped_bianchi_closure",
        passed: g1_tight && g1_unk,
        detail: format!("tight={g1_tight};unknown_refused={g1_unk}"),
    });

    // G2: 4th-order space-time SSP-RK(10,4) sphere FCT operator & CFL refusal
    let g2_grid = SphereGrid::new(16, 32, 1.0).unwrap();
    let g2_op = SphereFctSspRk104::new(g2_grid.clone(), 0.1).unwrap();
    let mut g2_shock = vec![0.0_f64; g2_grid.count()];
    g2_shock[0] = 10.0 / g2_grid.ring_area(0);
    let g2_rep = g2_op.advance_ssp_rk104(&g2_shock, 0.02, 0.85).unwrap();
    let g2_cfl_ref = g2_op
        .euler_mass_step_2pass(&vec![1.0; g2_grid.count()], g2_op.dt_pos() * 1.1)
        .err()
        == Some(FctError::ExceedsPositivityCfl);
    let g2_ok = g2_rep.inner.min_val >= 0.0 && g2_rep.inner.mass_drift.abs() < 1e-12 && g2_cfl_ref;
    out.push(GateCheck {
        id: "G2_sphere_fct_ssprk104",
        passed: g2_ok,
        detail: format!(
            "min_ok={};drift_ok={};cfl_ref={g2_cfl_ref}",
            g2_rep.inner.min_val >= 0.0,
            g2_rep.inner.mass_drift.abs() < 1e-12
        ),
    });

    // G3: real BRR REC v2 / boosted Planck / BRR43 checkpoint / z=20 REI seam regimes
    let g3_early = assess_brr_tail_regime(BrrInputRegime::EarlyThermalBoostedCauchy {
        beta_max: brr_beta_max(),
        sigma_tilde: 1e-2,
        cutoff_l: 8,
    })
    .ok()
    .map(|v| {
        matches!(
            v,
            BrrTailVerdict::CertifiedEarlyDamped {
                certified_obs_err_l,
                ..
            } if certified_obs_err_l < 1e-16
        )
    })
    .unwrap_or(false);
    let g3_rei = assess_brr_tail_regime(BrrInputRegime::LateRecReiMacroSeam {
        x_e: REC_V2_KNOTS[125].x_e,
    })
    .ok()
    .map(|v| v.as_tag() == "HOLD_AWAITING_ANGULAR_PRIOR")
    .unwrap_or(false);
    let g3_pins = REC_V2_SHA256.len() == 64 && BRR43_CP22_SHA256.len() == 64;
    out.push(GateCheck {
        id: "G3_brr_real_tail_regimes",
        passed: g3_early && g3_rei && g3_pins,
        detail: format!("early_damped={g3_early};rei_hold={g3_rei};pins={g3_pins}"),
    });

    out
}

pub fn run_cli() {
    let checks = run_all_checks();
    println!("check_id,passed,detail");
    for ck in &checks {
        println!("{},{},{}", ck.id, ck.passed, ck.detail);
    }
    if checks.iter().any(|c| !c.passed) {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f1_integration_gate_all_pass() {
        for ck in run_all_checks() {
            assert!(ck.passed, "{} failed: {}", ck.id, ck.detail);
        }
    }
}
