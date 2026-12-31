//! C3: Initial-tail transfer gain `||P_low e^{TA} Q_{>L}||_2`, admissible `eta_max`,
//! short-circuit refusal without ODE re-integration when initial error dominates budget,
//! and strict API/report separation between `estimated` and `certified_upper` quantities.

use crate::b2_bianchi_i_derivation::{BianchiIGenerator, BianchiStateParams};
use crate::b3_shear_contractivity::mu_infinity;
use crate::b4_residual_adjoint_bound::{adjoint_boundary_residual_4, apply_transpose};
use crate::c1_unknown_tail::InitialTail;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransferGainReport {
    pub cutoff_l: usize,
    pub top_adj: usize,
    pub n_steps: usize,
    /// Finite-dimensional singular value estimate `sigma_max(Psi_{L_adj}(0) Q_{>cutoff_l})`.
    pub estimated_gain: f64,
    /// Certified infinite-hierarchy upper bound `min(G(T,0), est + adj_tail_margin)`.
    pub certified_gain_upper: f64,
    pub adjoint_tail_error: f64,
    pub global_growth_g: f64,
    pub budget: f64,
    pub max_admissible_eta_estimated: f64,
    pub max_admissible_eta_certified: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TailBudgetDecision {
    Admissible {
        certified_initial_error: f64,
        estimated_initial_error: f64,
        remaining_budget_certified: f64,
    },
    /// Initial tail dominates budget: caller should NOT re-integrate with higher L or tighter rtol;
    /// instead improve initial-condition knowledge by at least `required_reduction_factor`.
    TailDominatedRefusal {
        current_eta: f64,
        required_eta_upper_certified: f64,
        required_reduction_factor: f64,
        certified_initial_error: f64,
        estimated_initial_error: f64,
        reintegration_skipped: bool,
    },
    UnknownTailRefused,
    InvalidInput,
}

impl TailBudgetDecision {
    pub fn as_tag(self) -> &'static str {
        match self {
            Self::Admissible { .. } => "admissible",
            Self::TailDominatedRefusal { .. } => "tail_dominated_refusal",
            Self::UnknownTailRefused => "unknown_tail_refused",
            Self::InvalidInput => "invalid_input",
        }
    }
}

fn rk4_step_adj(op: &BianchiIGenerator, p: BianchiStateParams, y: &mut [f64], dt: f64) {
    let n = y.len();
    let (mut k1, mut k2, mut k3, mut k4, mut tmp) = (
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
    );
    apply_transpose(op, p, y, &mut k1);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k1[i];
    }
    apply_transpose(op, p, &tmp, &mut k2);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k2[i];
    }
    apply_transpose(op, p, &tmp, &mut k3);
    for i in 0..n {
        tmp[i] = y[i] + dt * k3[i];
    }
    apply_transpose(op, p, &tmp, &mut k4);
    for i in 0..n {
        y[i] += (dt / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
    }
}

/// Largest eigenvalue of a symmetric 4x4 matrix via cyclic Jacobi rotations.
fn max_eig_sym4(mut a: [[f64; 4]; 4]) -> f64 {
    for _ in 0..64 {
        let mut max_off = 0.0_f64;
        let (mut p, mut q) = (0usize, 1usize);
        for i in 0..4 {
            for j in (i + 1)..4 {
                let v = a[i][j].abs();
                if v > max_off {
                    max_off = v;
                    p = i;
                    q = j;
                }
            }
        }
        if max_off <= 1e-15 * (1.0 + a[0][0].abs() + a[1][1].abs() + a[2][2].abs() + a[3][3].abs()) {
            break;
        }
        let app = a[p][p];
        let aqq = a[q][q];
        let apq = a[p][q];
        let tau = (aqq - app) / (2.0 * apq);
        let t = if tau >= 0.0 {
            1.0 / (tau + (1.0 + tau * tau).sqrt())
        } else {
            -1.0 / (-tau + (1.0 + tau * tau).sqrt())
        };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        for k in 0..4 {
            if k != p && k != q {
                let akp = a[k][p];
                let akq = a[k][q];
                a[k][p] = c * akp - s * akq;
                a[p][k] = a[k][p];
                a[k][q] = s * akp + c * akq;
                a[q][k] = a[k][q];
            }
        }
        a[p][p] = app - t * apq;
        a[q][q] = aqq + t * apq;
        a[p][q] = 0.0;
        a[q][p] = 0.0;
    }
    a[0][0].max(a[1][1]).max(a[2][2]).max(a[3][3]).max(0.0)
}

fn run_adjoint(
    op_a: &BianchiIGenerator,
    top_adj: usize,
    p: BianchiStateParams,
    t_end: f64,
    n_steps: usize,
    mu: f64,
) -> (Vec<Vec<f64>>, f64) {
    let dt = t_end / n_steps as f64;
    let low_idx = [0usize, 1, 2, top_adj + 1];
    let mut psi: Vec<Vec<f64>> = low_idx
        .iter()
        .map(|&j| {
            let mut e = vec![0.0; op_a.dim()];
            e[j] = 1.0;
            e
        })
        .collect();

    let mut adj_res_norm = vec![0.0; n_steps + 1];
    for step_rev in 0..=n_steps {
        let k = n_steps - step_rev;
        let mut r_sq = 0.0;
        for row in 0..4 {
            let ra = adjoint_boundary_residual_4(top_adj, p, &psi[row]);
            r_sq += ra.iter().map(|v| v * v).sum::<f64>();
        }
        adj_res_norm[k] = r_sq.sqrt();
        if step_rev < n_steps {
            for row in 0..4 {
                rk4_step_adj(op_a, p, &mut psi[row], dt);
            }
        }
    }

    // Backpropagate adjoint truncation error bound e_adj(0).
    let mut e_adj = 0.0_f64;
    let g_step = (mu * dt).exp();
    for k in (0..n_steps).rev() {
        e_adj = g_step * e_adj + 0.5 * dt * (adj_res_norm[k] + g_step * adj_res_norm[k + 1]);
    }
    (psi, e_adj)
}

/// Computes both the finite-dimensional estimate and certified infinite-dimensional upper bound
/// for the transfer gain from initial modes `l > cutoff_l` to low-order observables `l <= 2`.
pub fn compute_tail_transfer_gain(
    cutoff_l: usize,
    top_adj: usize,
    p: BianchiStateParams,
    t_end: f64,
    budget: f64,
    min_steps: usize,
) -> Result<TransferGainReport, &'static str> {
    if cutoff_l < 2 || top_adj < cutoff_l + 6 {
        return Err("requires cutoff_l >= 2 and top_adj >= cutoff_l + 6");
    }
    if !t_end.is_finite() || t_end < 0.0 || !budget.is_finite() || budget <= 0.0 {
        return Err("invalid t_end or budget");
    }
    let stiff_scale = p.nu.abs() + p.k_phys.abs() + 4.0 * p.sigma_par.abs();
    let req_steps = ((stiff_scale * t_end * 12.0).ceil() as usize)
        .max(min_steps)
        .max(400);
    let n_steps = if req_steps.is_multiple_of(2) {
        req_steps
    } else {
        req_steps + 1
    };
    let op_a = BianchiIGenerator::new(top_adj);
    let mu = mu_infinity(p.sigma_par);
    let global_g = (mu * t_end).exp();

    let (psi_coarse, _) = run_adjoint(&op_a, top_adj, p, t_end, n_steps / 2, mu);
    let (psi, e_adj) = run_adjoint(&op_a, top_adj, p, t_end, n_steps, mu);

    // Measure high-order temporal error directly via step-doubling (no crude (nu*dt)^4 blowup).
    let q_off = top_adj + 1;
    let mut high_diff_sq = 0.0_f64;
    for i in 0..4 {
        for l in (cutoff_l + 1)..=top_adj {
            let d0 = psi[i][l] - psi_coarse[i][l];
            let d2 = psi[i][q_off + (l - 2)] - psi_coarse[i][q_off + (l - 2)];
            high_diff_sq += d0 * d0 + d2 * d2;
        }
    }
    let temp_margin = 2.0 * high_diff_sq.sqrt();
    // Backward error margin scales with operator norm * double-precision roundoff.
    let e_adj_cert =
        1.05 * e_adj + temp_margin + 1e-12 * stiff_scale.max(1.0) * global_g.max(1.0);

    // Build 4x4 Gram matrix M = (Psi(0) Q_{>cutoff_l}) (Psi(0) Q_{>cutoff_l})^T.
    let mut gram = [[0.0_f64; 4]; 4];
    for i in 0..4 {
        for j in i..4 {
            let mut s = 0.0_f64;
            for l in (cutoff_l + 1)..=top_adj {
                s += psi[i][l] * psi[j][l];
                s += psi[i][q_off + (l - 2)] * psi[j][q_off + (l - 2)];
            }
            gram[i][j] = s;
            gram[j][i] = s;
        }
    }
    let estimated_gain = max_eig_sym4(gram).sqrt();
    let certified_gain_upper = global_g.min(estimated_gain + e_adj_cert);
    let max_admissible_eta_estimated = if estimated_gain > 0.0 {
        budget / estimated_gain
    } else {
        f64::INFINITY
    };
    let max_admissible_eta_certified = if certified_gain_upper > 0.0 {
        budget / certified_gain_upper
    } else {
        f64::INFINITY
    };

    Ok(TransferGainReport {
        cutoff_l,
        top_adj,
        n_steps,
        estimated_gain,
        certified_gain_upper,
        adjoint_tail_error: e_adj_cert,
        global_growth_g: global_g,
        budget,
        max_admissible_eta_estimated,
        max_admissible_eta_certified,
    })
}

/// Short-circuit admission check: when initial tail error already meets or exceeds `budget`,
/// returns `TailDominatedRefusal` immediately with required input improvement factor.
pub fn assess_initial_tail_budget(
    tail: InitialTail,
    gain: &TransferGainReport,
) -> TailBudgetDecision {
    let eta = match tail {
        InitialTail::KnownZero => 0.0,
        InitialTail::Bounded(e) if e.is_finite() && e >= 0.0 => e,
        InitialTail::Bounded(_) => return TailBudgetDecision::InvalidInput,
        InitialTail::Unknown => return TailBudgetDecision::UnknownTailRefused,
    };
    if !gain.budget.is_finite()
        || gain.budget <= 0.0
        || !gain.certified_gain_upper.is_finite()
        || gain.certified_gain_upper < 0.0
    {
        return TailBudgetDecision::InvalidInput;
    }
    let cert_err = gain.certified_gain_upper * eta;
    let est_err = gain.estimated_gain * eta;
    if cert_err >= gain.budget {
        let req_eta = gain.max_admissible_eta_certified;
        let factor = if req_eta > 0.0 {
            eta / req_eta
        } else {
            f64::INFINITY
        };
        TailBudgetDecision::TailDominatedRefusal {
            current_eta: eta,
            required_eta_upper_certified: req_eta,
            required_reduction_factor: factor,
            certified_initial_error: cert_err,
            estimated_initial_error: est_err,
            reintegration_skipped: true,
        }
    } else {
        TailBudgetDecision::Admissible {
            certified_initial_error: cert_err,
            estimated_initial_error: est_err,
            remaining_budget_certified: gain.budget - cert_err,
        }
    }
}

pub fn run_cli() {
    let budget = 1e-4;
    let cases = [
        ("free_stream_nu0", 2, 18, 1.0, 0.0, 0.0, 2.0, 1e-3),
        ("moderate_nu1", 2, 18, 1.0, 0.0, 1.0, 2.0, 1e-3),
        ("strong_nu10", 2, 18, 1.0, 0.0, 10.0, 2.0, 1e-3),
        ("very_strong_nu100", 2, 18, 1.0, 0.0, 100.0, 2.0, 1e-3),
        ("sheared_pos_nu1", 2, 20, 0.8, 0.3, 1.0, 1.5, 1e-3),
        ("moderate_nu1_eta1e6", 2, 18, 1.0, 0.0, 1.0, 2.0, 1e-6),
    ];
    println!(
        "case_id,cutoff_l,top_adj,n_steps,nu,sigma_par,estimated_gain,certified_gain_upper,adj_tail_err,global_G,eta_max_est,eta_max_cert,test_eta,decision,reintegration_skipped,required_reduction"
    );
    for (name, cut, top_a, kp, sp, nu, t, test_eta) in cases {
        let p = BianchiStateParams {
            k_phys: kp,
            sigma_par: sp,
            nu,
        };
        let rep = compute_tail_transfer_gain(cut, top_a, p, t, budget, 200).unwrap();
        let dec = assess_initial_tail_budget(InitialTail::Bounded(test_eta), &rep);
        let (skipped, req_red) = match dec {
            TailBudgetDecision::TailDominatedRefusal {
                reintegration_skipped,
                required_reduction_factor,
                ..
            } => (reintegration_skipped, required_reduction_factor),
            _ => (false, 1.0),
        };
        println!(
            "{name},{cut},{top_a},{},{nu},{sp},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{:.17e},{test_eta:.17e},{},{skipped},{req_red:.17e}",
            rep.n_steps,
            rep.estimated_gain,
            rep.certified_gain_upper,
            rep.adjoint_tail_error,
            rep.global_growth_g,
            rep.max_admissible_eta_estimated,
            rep.max_admissible_eta_certified,
            dec.as_tag()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strong_scattering_attenuates_gain_and_short_circuits_dominated_tail() {
        let p10 = BianchiStateParams {
            k_phys: 1.0,
            sigma_par: 0.0,
            nu: 10.0,
        };
        let p100 = BianchiStateParams {
            k_phys: 1.0,
            sigma_par: 0.0,
            nu: 100.0,
        };
        let r10 = compute_tail_transfer_gain(2, 18, p10, 2.0, 1e-4, 200).unwrap();
        let r100 = compute_tail_transfer_gain(2, 18, p100, 2.0, 1e-4, 200).unwrap();
        assert!(r10.certified_gain_upper >= r10.estimated_gain);
        assert!(r100.certified_gain_upper >= r100.estimated_gain);
        assert!(r10.certified_gain_upper < 1e-3);
        assert!(r100.certified_gain_upper < r10.certified_gain_upper);
        assert!(r10.max_admissible_eta_certified <= r10.max_admissible_eta_estimated);

        // Short-circuit test: unknown refused, large eta skips re-integration.
        assert_eq!(
            assess_initial_tail_budget(InitialTail::Unknown, &r10),
            TailBudgetDecision::UnknownTailRefused
        );
        let p0 = BianchiStateParams {
            k_phys: 1.0,
            sigma_par: 0.0,
            nu: 0.0,
        };
        let r0 = compute_tail_transfer_gain(2, 18, p0, 2.0, 1e-4, 200).unwrap();
        match assess_initial_tail_budget(InitialTail::Bounded(1e-2), &r0) {
            TailBudgetDecision::TailDominatedRefusal {
                reintegration_skipped,
                required_reduction_factor,
                ..
            } => {
                assert!(reintegration_skipped);
                assert!(required_reduction_factor > 1.0);
            }
            other => panic!("expected TailDominatedRefusal, got {other:?}"),
        }
    }
}
