//! Single-tree integration contract tests for DAG node `J00`.
//!
//! Verifies:
//! 1. Opt-in `composite_portfolio` cold vs warm workspace reuse bit-identity.
//! 2. Failure-then-recovery workspace reset (`NaN` input / failing PC -> clean recovery).
//! 3. Contraction-benefit PC abstention (fixes M40 static `0.85` over-abstention while
//!    still abstaining on skew/nonnormal and cost-exceeding regimes).
//! 4. Zero mutual interference when interleaving default `Rodas5p::solve` (ODE),
//!    Candidate A safe-mass `Rodas5p::solve` (bordered PDE-DAE & coupled singular-mass DAE),
//!    Candidate B `RowScaledMassWorkspace`, and opt-in `CompositePortfolioWorkspace`
//!    in the same single source tree and process.
//! 5. Single-tree generic G0 development-rehearsal invariants (explicitly dev-only,
//!    `original_G0_achieved = false`, `OQ-6` locked).

use std::sync::Arc;

use rodas5p_core::{CoreError, CoreResult};
use rodas5p_integrators::{AdaptiveStepConfig, OdeProblem, OutputSchedule, StagePreconditioner};
use vigilode::composite_portfolio::{
    CompositePortfolioCandidate, CompositePortfolioConfig, CompositePortfolioWorkspace,
    DiagonalShiftPreconditioner,
};
use vigilode::mass_fast::RowScaledMassWorkspace;
use vigilode::{Atol, CallbackError, InteriorError, Jacobian, Options, Problem, Rodas5p, Status};

fn build_stiff_rd_ode(n: usize) -> (OdeProblem, Vec<f64>, Vec<f64>) {
    let dx = 1.0 / ((n + 1) as f64);
    let inv_dx2 = 1.0 / (dx * dx);
    let nu = 0.02_f64;
    let coeff = nu * inv_dx2;
    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let x = ((i + 1) as f64) * dx;
            0.25 + 0.5 * (std::f64::consts::PI * x).sin()
        })
        .collect();
    let j_diag: Vec<f64> = (0..n).map(|i| -2.0 * coeff - 1.5 - 2.0 * y0[i]).collect();

    let rhs = Arc::new(
        move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            let drive = 0.1 * (2.0 * t).sin();
            for i in 0..n {
                let left = if i > 0 { y[i - 1] } else { 0.0 };
                let right = if i + 1 < n { y[i + 1] } else { 0.0 };
                let diff = coeff * (left - 2.0 * y[i] + right);
                out[i] = diff - 1.5 * y[i] - y[i] * y[i] + drive;
            }
            Ok(())
        },
    );

    let jvp = Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let left = if i > 0 { v[i - 1] } else { 0.0 };
                let right = if i + 1 < n { v[i + 1] } else { 0.0 };
                out[i] = coeff * (left - 2.0 * v[i] + right) - (1.5 + 2.0 * y[i]) * v[i];
            }
            Ok(())
        },
    );

    let ode = OdeProblem::new(
        format!("j00_stiff_rd_{n}"),
        n,
        rhs,
        None,
        None,
        Some(jvp),
        None,
        false,
        None,
        None,
    )
    .expect("valid stiff RD ODE");
    (ode, y0, j_diag)
}

fn build_nonnormal_convdiff_ode(n: usize) -> (OdeProblem, Vec<f64>, Vec<f64>) {
    let sub = 13.0_f64;
    let sup = 1.0_f64;
    let diag = -14.5_f64;
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.2 + 0.3 * (((i + 1) as f64) / ((n + 1) as f64)))
        .collect();
    let j_diag = vec![diag; n];

    let rhs = Arc::new(
        move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let left = if i > 0 { y[i - 1] } else { 0.0 };
                let right = if i + 1 < n { y[i + 1] } else { 0.0 };
                out[i] = sub * left + diag * y[i] + sup * right - 0.25 * y[i] * y[i];
            }
            Ok(())
        },
    );

    let jvp = Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let left = if i > 0 { v[i - 1] } else { 0.0 };
                let right = if i + 1 < n { v[i + 1] } else { 0.0 };
                out[i] = sub * left + (diag - 0.5 * y[i]) * v[i] + sup * right;
            }
            Ok(())
        },
    );

    let ode = OdeProblem::new(
        format!("j00_nonnormal_cd_{n}"),
        n,
        rhs,
        None,
        None,
        Some(jvp),
        None,
        true,
        None,
        None,
    )
    .expect("valid nonnormal ODE");
    (ode, y0, j_diag)
}

#[derive(Clone)]
struct AlwaysFailPreconditioner {
    n: usize,
}

impl StagePreconditioner for AlwaysFailPreconditioner {
    fn dimension(&self) -> usize {
        self.n
    }

    fn id(&self) -> &'static str {
        "always-fail-test-pc"
    }

    fn prepare(&mut self, _shift: f64) -> CoreResult<()> {
        Err(CoreError::LinearSolve("injected PC prepare failure".into()))
    }

    fn apply(&mut self, _x: &mut [f64]) -> CoreResult<()> {
        Err(CoreError::LinearSolve("injected PC apply failure".into()))
    }

    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}

fn state_bits(y: &[f64]) -> Vec<u64> {
    y.iter().map(|v| v.to_bits()).collect()
}

fn max_abs_diff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f64, f64::max)
}

#[test]
fn j00_cold_warm_reuse_and_failure_recovery_bit_identical() {
    let n = 24usize;
    let (ode, y0, j_diag) = build_stiff_rd_ode(n);
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 4_000,
        ..AdaptiveStepConfig::default()
    };
    let sched = OutputSchedule::new(vec![0.0, 0.25]).expect("schedule");

    let cfg = CompositePortfolioConfig {
        deterministic_probe_alpha_hat: Some(0.25),
        ..CompositePortfolioConfig::default()
    };

    for candidate in [
        CompositePortfolioCandidate::ProtectedJfRodas5p,
        CompositePortfolioCandidate::FrgProjectionOnlyPoly1,
        CompositePortfolioCandidate::G3CompositeProj8Poly1,
        CompositePortfolioCandidate::CompositePortfolioAbstention,
    ] {
        let pc = Box::new(DiagonalShiftPreconditioner::new(j_diag.clone(), 0.75).unwrap());
        let mut ws_cold = CompositePortfolioWorkspace::new(&ode, candidate, Some(pc), cfg).unwrap();
        let run1 = ws_cold
            .integrate_observed(&ode, (0.0, 0.25), &y0, &adaptive, &sched)
            .unwrap();
        assert!(run1.success, "cold solve must succeed for {candidate:?}");
        assert_eq!(run1.counters.jacobian_builds, 0);
        assert_eq!(run1.counters.nonlinear_iterations, 0);

        // Inject a failure (NaN y0) on the warm workspace, then verify clean recovery
        let mut bad_y0 = y0.clone();
        bad_y0[3] = f64::NAN;
        assert!(
            ws_cold
                .integrate_observed(&ode, (0.0, 0.25), &bad_y0, &adaptive, &sched)
                .is_err()
        );
        assert!(ws_cold.last_receipt().is_none());

        let run2 = ws_cold
            .integrate_observed(&ode, (0.0, 0.25), &y0, &adaptive, &sched)
            .unwrap();
        assert!(run2.success);
        assert_eq!(
            state_bits(run1.y.last().unwrap()),
            state_bits(run2.y.last().unwrap()),
            "warm post-failure solve must be bit-identical to cold solve for {candidate:?}"
        );
        assert_eq!(run1.accepted_steps, run2.accepted_steps);
    }

    // Failing PC returns clean typed error and never panics
    let fail_pc = Box::new(AlwaysFailPreconditioner { n });
    let mut ws_fail = CompositePortfolioWorkspace::new(
        &ode,
        CompositePortfolioCandidate::CompositePortfolioAbstention,
        Some(fail_pc),
        cfg,
    )
    .unwrap();
    assert!(
        ws_fail
            .integrate_observed(&ode, (0.0, 0.25), &y0, &adaptive, &sched)
            .is_err()
    );
}

#[test]
fn j00_contraction_benefit_pc_abstention_policy_contracts() {
    let n = 32usize;
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 4_000,
        ..AdaptiveStepConfig::default()
    };
    let sched = OutputSchedule::new(vec![0.0, 0.2]).expect("schedule");

    // 1. Stiff symmetric RD with moderately expensive PC (alpha_hat = 1.5 > M40's static 0.85):
    //    strong contraction (small eta_pc) justifies keeping the PC!
    let (ode_stiff, y0_stiff, jdiag_stiff) = build_stiff_rd_ode(n);
    let pc_stiff = Box::new(DiagonalShiftPreconditioner::new(jdiag_stiff.clone(), 0.75).unwrap());
    let cfg_moderate = CompositePortfolioConfig {
        deterministic_probe_alpha_hat: Some(1.5),
        ..CompositePortfolioConfig::default()
    };
    let mut ws_mod = CompositePortfolioWorkspace::new(
        &ode_stiff,
        CompositePortfolioCandidate::CompositePortfolioAbstention,
        Some(pc_stiff),
        cfg_moderate,
    )
    .unwrap();
    let run_mod = ws_mod
        .integrate_observed(&ode_stiff, (0.0, 0.2), &y0_stiff, &adaptive, &sched)
        .unwrap();
    assert!(run_mod.success);
    assert!(
        !run_mod.receipt.pc_abstained,
        "contraction-benefit policy should retain strong PC at alpha_hat=1.5: {:?}",
        run_mod.receipt
    );
    assert!(run_mod.pc_apps > run_mod.receipt.probe_pc_calls);

    // 2. Extremely expensive PC (alpha_hat = 50.0) exceeds contraction benefit -> must abstain!
    let pc_exp = Box::new(DiagonalShiftPreconditioner::new(jdiag_stiff, 0.75).unwrap());
    let cfg_exp = CompositePortfolioConfig {
        deterministic_probe_alpha_hat: Some(50.0),
        ..CompositePortfolioConfig::default()
    };
    let mut ws_exp = CompositePortfolioWorkspace::new(
        &ode_stiff,
        CompositePortfolioCandidate::CompositePortfolioAbstention,
        Some(pc_exp),
        cfg_exp,
    )
    .unwrap();
    let run_exp = ws_exp
        .integrate_observed(&ode_stiff, (0.0, 0.2), &y0_stiff, &adaptive, &sched)
        .unwrap();
    assert!(run_exp.success);
    assert!(
        run_exp.receipt.pc_abstained,
        "extreme alpha_hat=50 must trigger PC abstention: {:?}",
        run_exp.receipt
    );
    assert_eq!(
        run_exp.receipt.selected_route,
        "abstain_pc_cost_exceeds_contraction_benefit"
    );
    assert!(max_abs_diff(run_mod.y.last().unwrap(), run_exp.y.last().unwrap()) < 1.0e-5);

    // 3. Strongly nonnormal convection-diffusion -> skew_ratio >= 0.45 abstains from diagonal PC
    let (ode_nn, y0_nn, jdiag_nn) = build_nonnormal_convdiff_ode(n);
    let pc_nn = Box::new(DiagonalShiftPreconditioner::new(jdiag_nn, 0.75).unwrap());
    let cfg_nn = CompositePortfolioConfig {
        deterministic_probe_alpha_hat: Some(0.1),
        ..CompositePortfolioConfig::default()
    };
    let mut ws_nn = CompositePortfolioWorkspace::new(
        &ode_nn,
        CompositePortfolioCandidate::CompositePortfolioAbstention,
        Some(pc_nn),
        cfg_nn,
    )
    .unwrap();
    let run_nn = ws_nn
        .integrate_observed(&ode_nn, (0.0, 0.2), &y0_nn, &adaptive, &sched)
        .unwrap();
    assert!(run_nn.success);
    assert!(
        run_nn.receipt.pc_abstained,
        "high skew nonnormal ODE must abstain from diagonal PC: {:?}",
        run_nn.receipt
    );
}

#[test]
fn j00_single_tree_mutual_non_interference_mass_default_and_portfolio() {
    // 1. Default ODE problem (Robertson)
    let robertson = Problem::new(3, |_t, y, dy| {
        dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
        dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
        dy[2] = 3.0e7 * y[1] * y[1];
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_t, y, jac| {
        jac.copy_from_slice(&[
            -0.04,
            1.0e4 * y[2],
            1.0e4 * y[1],
            0.04,
            -1.0e4 * y[2] - 6.0e7 * y[1],
            -1.0e4 * y[1],
            0.0,
            6.0e7 * y[1],
            0.0,
        ]);
        Ok(())
    }))
    .autonomous();
    let opts_ode = Options {
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-10),
        ..Options::default()
    };

    // 2. Candidate A safe-mass bordered PDE-DAE (n=64)
    let n_dae = 64usize;
    let mut mass = vec![0.0_f64; n_dae * n_dae];
    for i in 0..(n_dae - 1) {
        mass[i * n_dae + i] = 1.0;
    }
    let dae_prob = Problem::new(n_dae, move |_t, y, dy| {
        for i in 0..(n_dae - 1) {
            let l = if i > 0 { y[i - 1] } else { 0.0 };
            let r = if i + 1 < n_dae - 1 { y[i + 1] } else { 0.0 };
            dy[i] = 10.0 * (l - 2.0 * y[i] + r) - y[i] + 0.2 * y[n_dae - 1];
        }
        dy[n_dae - 1] = y[n_dae - 1] - 0.5 * (y[0] + y[n_dae - 2]);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(move |_t, _y, jac| {
        jac.fill(0.0);
        for i in 0..(n_dae - 1) {
            if i > 0 {
                jac[i * n_dae + (i - 1)] = 10.0;
            }
            jac[i * n_dae + i] = -21.0;
            if i + 1 < n_dae - 1 {
                jac[i * n_dae + (i + 1)] = 10.0;
            }
            jac[i * n_dae + (n_dae - 1)] = 0.2;
        }
        jac[(n_dae - 1) * n_dae] = -0.5;
        jac[(n_dae - 1) * n_dae + (n_dae - 2)] = -0.5;
        jac[(n_dae - 1) * n_dae + (n_dae - 1)] = 1.0;
        Ok(())
    }))
    .mass(mass)
    .autonomous();
    let mut y0_dae = vec![0.25_f64; n_dae];
    y0_dae[n_dae - 1] = 0.5 * (y0_dae[0] + y0_dae[n_dae - 2]);
    let opts_dae = Options {
        h0: 1.0e-3,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-8),
        ..Options::default()
    };

    // 3. Candidate B opt-in row-scaled workspace on Tiny subnormal system
    let mu = f64::from_bits(1);
    let tiny_prob = Problem::new(2, move |_t, _y, dy| {
        dy[0] = 2.0 * mu;
        dy[1] = 2.0 * mu;
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(|_t, _y, jac| {
        jac.fill(0.0);
        Ok(())
    }))
    .mass(vec![2.0 * mu, 0.0, 0.0, 2.0 * mu])
    .autonomous();

    // Baseline isolated solves
    let sol_rob_base =
        Rodas5p::solve(&robertson, (0.0, 40.0), &[1.0, 0.0, 0.0], &opts_ode).unwrap();
    let sol_dae_base = Rodas5p::solve(&dae_prob, (0.0, 0.25), &y0_dae, &opts_dae).unwrap();
    assert_eq!(sol_rob_base.status, Status::Success);
    assert_eq!(sol_dae_base.status, Status::Success);

    // Interleave all 4 routes in one process
    let (ode_mf, y0_mf, jdiag_mf) = build_stiff_rd_ode(24);
    let adaptive_mf = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 4_000,
        ..AdaptiveStepConfig::default()
    };
    let sched_mf = OutputSchedule::new(vec![0.0, 0.2]).unwrap();
    let cfg_mf = CompositePortfolioConfig {
        deterministic_probe_alpha_hat: Some(0.25),
        ..CompositePortfolioConfig::default()
    };
    let mut ws_pf = CompositePortfolioWorkspace::new(
        &ode_mf,
        CompositePortfolioCandidate::CompositePortfolioAbstention,
        Some(Box::new(
            DiagonalShiftPreconditioner::new(jdiag_mf, 0.75).unwrap(),
        )),
        cfg_mf,
    )
    .unwrap();
    let mut ws_b = RowScaledMassWorkspace::new();

    // Candidate A refuses Tiny safely (0 false successes), Candidate B recovers Tiny accurately
    let sol_tiny_a =
        Rodas5p::solve(&tiny_prob, (0.0, 2.0_f64.powi(-16)), &[0.0, 0.0], &opts_ode).unwrap();
    assert_ne!(sol_tiny_a.status, Status::Success);
    let sol_tiny_b = ws_b
        .solve_mass_fast(
            &tiny_prob,
            (0.0, 2.0_f64.powi(-16)),
            &[0.0, 0.0],
            &opts_ode,
            None,
        )
        .unwrap();
    assert_eq!(sol_tiny_b.status, Status::Success);
    let h_end = 2.0_f64.powi(-16);
    assert!((sol_tiny_b.final_state().unwrap()[0] - h_end).abs() <= 1.0e-12);

    // Run portfolio, then re-run default ODE & Candidate A DAE and verify exact bit-identity
    let run_pf = ws_pf
        .integrate_observed(&ode_mf, (0.0, 0.2), &y0_mf, &adaptive_mf, &sched_mf)
        .unwrap();
    assert!(run_pf.success);

    let sol_rob_after =
        Rodas5p::solve(&robertson, (0.0, 40.0), &[1.0, 0.0, 0.0], &opts_ode).unwrap();
    let sol_dae_after = Rodas5p::solve(&dae_prob, (0.0, 0.25), &y0_dae, &opts_dae).unwrap();
    assert_eq!(
        state_bits(sol_rob_base.final_state().unwrap()),
        state_bits(sol_rob_after.final_state().unwrap())
    );
    assert_eq!(
        state_bits(sol_dae_base.final_state().unwrap()),
        state_bits(sol_dae_after.final_state().unwrap())
    );
    assert_eq!(
        state_bits(&sol_dae_base.at(0.125).unwrap()),
        state_bits(&sol_dae_after.at(0.125).unwrap())
    );
}

#[test]
fn j00_single_tree_generic_g0_dev_rehearsal_invariants() {
    let n = 48usize;
    let (ode, y0, j_diag) = build_stiff_rd_ode(n);
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 4_000,
        ..AdaptiveStepConfig::default()
    };
    let sched = OutputSchedule::new(vec![0.0, 0.25]).unwrap();
    let cfg = CompositePortfolioConfig {
        deterministic_probe_alpha_hat: Some(0.25),
        ..CompositePortfolioConfig::default()
    };

    let mut ws_base = CompositePortfolioWorkspace::new(
        &ode,
        CompositePortfolioCandidate::ProtectedJfRodas5p,
        None,
        cfg,
    )
    .unwrap();
    let base = ws_base
        .integrate_observed(&ode, (0.0, 0.25), &y0, &adaptive, &sched)
        .unwrap();
    assert!(base.success);

    for candidate in [
        CompositePortfolioCandidate::FrgProjectionOnlyPoly1,
        CompositePortfolioCandidate::G3CompositeProj8Poly1,
        CompositePortfolioCandidate::CompositePortfolioAbstention,
    ] {
        let pc = Box::new(DiagonalShiftPreconditioner::new(j_diag.clone(), 0.75).unwrap());
        let mut ws = CompositePortfolioWorkspace::new(&ode, candidate, Some(pc), cfg).unwrap();
        let run = ws
            .integrate_observed(&ode, (0.0, 0.25), &y0, &adaptive, &sched)
            .unwrap();
        assert!(run.success);
        assert_eq!(run.counters.jacobian_builds, 0, "G1 explicit J=0");
        assert_eq!(run.counters.nonlinear_iterations, 0, "G2 Newton=0");
        assert!(run.critical_depth_median <= 8, "G3 depth<=8");
        assert_eq!(run.fallback_steps, 0, "G4 fallback=0");
        assert!(
            (run.accepted_steps as f64) <= 1.20 * (base.accepted_steps as f64),
            "G7 accepted steps ratio <= 1.20 for {candidate:?}: {} vs {}",
            run.accepted_steps,
            base.accepted_steps
        );
        assert!(
            run.counters.jvp_calls < base.counters.jvp_calls,
            "opt-in candidate {candidate:?} should reduce JVP calls vs protected baseline: {} vs {}",
            run.counters.jvp_calls,
            base.counters.jvp_calls
        );
        assert!(
            max_abs_diff(run.y.last().unwrap(), base.y.last().unwrap()) < 1.0e-5,
            "solution must agree with protected baseline within tolerance"
        );
    }
}
