//! C1: Unknown initial high-order moments, Stokes realizability vs signed Fourier
//! perturbations, and strict `InitialTail` typing that refuses to treat `Unknown` as zero.

use crate::a2_rigorous_choose::{ChooseError, RigorousChoice, choose_rigorous};
use crate::b2_bianchi_i_derivation::{BianchiIGenerator, BianchiStateParams};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InitialTail {
    KnownZero,
    Bounded(f64),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialTailError {
    UnknownTailRefusedForCertification,
    InvalidTailBound,
    Selector(ChooseError),
}

impl InitialTail {
    /// Extracts a verified numeric eta only when explicitly supplied.
    /// `InitialTail::Unknown` is NEVER converted to `0.0`.
    pub fn certified_eta(self) -> Result<f64, InitialTailError> {
        match self {
            Self::KnownZero => Ok(0.0),
            Self::Bounded(eta) if eta.is_finite() && eta >= 0.0 => Ok(eta),
            Self::Bounded(_) => Err(InitialTailError::InvalidTailBound),
            Self::Unknown => Err(InitialTailError::UnknownTailRefusedForCertification),
        }
    }
}

pub fn choose_with_initial_tail(
    t: f64,
    nu: f64,
    norm0: f64,
    tail: InitialTail,
    budget: f64,
) -> Result<RigorousChoice, InitialTailError> {
    let eta = tail.certified_eta()?;
    choose_rigorous(t, nu, norm0, eta, budget).map_err(InitialTailError::Selector)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldRealizability {
    /// True intensity/polarization distribution: f_theta >= 0 and f_phi >= 0 (I >= |Q| >= 0).
    NonnegativeStokesDistribution,
    /// Linearized spatial Fourier mode around isotropic bath (signed I_k, Q_k permitted).
    SignedFourierPerturbation,
}

/// Checks pointwise Stokes realizability `I(mu) >= |Q(mu)|` on a dense diagnostic grid.
pub fn check_stokes_realizable(i_vals: &[f64], q_vals: &[f64]) -> bool {
    i_vals.len() == q_vals.len()
        && i_vals
            .iter()
            .zip(q_vals)
            .all(|(&i, &q)| i.is_finite() && q.is_finite() && i >= q.abs() - 1e-14)
}

fn evolve_rk4(l: usize, p: BianchiStateParams, y0: &[f64], t_end: f64, steps: usize) -> [f64; 4] {
    let op = BianchiIGenerator::new(l);
    let n = op.dim();
    let dt = t_end / steps as f64;
    let mut y = y0.to_vec();
    let (mut k1, mut k2, mut k3, mut k4, mut tmp) = (
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
        vec![0.0; n],
    );
    for _ in 0..steps {
        op.apply(p, &y, &mut k1);
        for i in 0..n {
            tmp[i] = y[i] + 0.5 * dt * k1[i];
        }
        op.apply(p, &tmp, &mut k2);
        for i in 0..n {
            tmp[i] = y[i] + 0.5 * dt * k2[i];
        }
        op.apply(p, &tmp, &mut k3);
        for i in 0..n {
            tmp[i] = y[i] + dt * k3[i];
        }
        op.apply(p, &tmp, &mut k4);
        for i in 0..n {
            y[i] += (dt / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
    }
    [y[0], y[1], -y[2], -y[l + 1]]
}

pub fn run_cli() {
    let l = 24;
    let p = BianchiStateParams {
        k_phys: 1.0,
        sigma_par: 0.0,
        nu: 0.5,
    };
    let t_end = 4.0;
    let steps = 400;
    // Identical low-order initial state: u_{0,0}=1, u_{1,0}=0, u_{2,0}=-0.2/sqrt(5), u_{2,2}=0
    let mut y_base = vec![0.0; 2 * l];
    y_base[0] = 1.0;
    y_base[2] = -0.2 / 5.0_f64.sqrt();

    let mut y_stokes_pos = y_base.clone();
    // Adding +0.1 * P_3(mu): u_{3,0} = i^3 <phi_{3,0}, 0.1 P_3> = -i * 0.1/sqrt(7) in real phased basis -> coeff 0.1/sqrt(7)
    // Note: max |0.1 P_3| = 0.1, I_base(mu) >= 1 - 0.1 = 0.9 >> 0.1, so BOTH +/- perturbations are strictly realizable!
    y_stokes_pos[3] = 0.1 / 7.0_f64.sqrt();
    let mut y_stokes_neg = y_base.clone();
    y_stokes_neg[3] = -0.1 / 7.0_f64.sqrt();

    // Signed Fourier perturbation with large l=4 amplitude violating nonnegative I(mu)>=0 (allowed only as Fourier mode!)
    let mut y_fourier_a = y_base.clone();
    y_fourier_a[4] = 1.0; // 3.0 * P_4(mu): both signs dip strictly below zero
    let mut y_fourier_b = y_base.clone();
    y_fourier_b[4] = -1.0;

    let o_base = evolve_rk4(l, p, &y_base, t_end, steps);
    let o_sp = evolve_rk4(l, p, &y_stokes_pos, t_end, steps);
    let o_sn = evolve_rk4(l, p, &y_stokes_neg, t_end, steps);
    let o_fa = evolve_rk4(l, p, &y_fourier_a, t_end, steps);
    let o_fb = evolve_rk4(l, p, &y_fourier_b, t_end, steps);

    println!("pair,realizability,tail_norm_each,t,low_obs_diff_l2,exceeds_1e4,exceeds_1e7");
    let d_stokes = o_sp
        .iter()
        .zip(&o_sn)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt();
    let d_base_sp = o_base
        .iter()
        .zip(&o_sp)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt();
    let d_fourier = o_fa
        .iter()
        .zip(&o_fb)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt();
    println!(
        "stokes_p3_pm,nonnegative_stokes,{:.17e},{t_end},{d_stokes:.17e},{},{}",
        0.1 / 7.0_f64.sqrt(),
        d_stokes > 1e-4,
        d_stokes > 1e-7
    );
    println!(
        "stokes_vs_zero_p3,nonnegative_stokes,{:.17e},{t_end},{d_base_sp:.17e},{},{}",
        0.1 / 7.0_f64.sqrt(),
        d_base_sp > 1e-4,
        d_base_sp > 1e-7
    );
    println!(
        "fourier_p4_pm,signed_fourier,{:.17e},{t_end},{d_fourier:.17e},{},{}",
        1.0,
        d_fourier > 1e-4,
        d_fourier > 1e-7
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_tail_is_never_treated_as_zero() {
        assert_eq!(
            InitialTail::Unknown.certified_eta().unwrap_err(),
            InitialTailError::UnknownTailRefusedForCertification
        );
        assert_eq!(
            choose_with_initial_tail(2.0, 1.0, 1.0, InitialTail::Unknown, 1e-4).unwrap_err(),
            InitialTailError::UnknownTailRefusedForCertification
        );
        assert_eq!(
            choose_with_initial_tail(2.0, 1.0, 1.0, InitialTail::Bounded(-0.01), 1e-4).unwrap_err(),
            InitialTailError::InvalidTailBound
        );
        assert_eq!(
            choose_with_initial_tail(2.0, 1.0, 1.0, InitialTail::Bounded(f64::NAN), 1e-4)
                .unwrap_err(),
            InitialTailError::InvalidTailBound
        );
        assert!(choose_with_initial_tail(2.0, 1.0, 1.0, InitialTail::KnownZero, 1e-4).is_ok());
        assert!(choose_with_initial_tail(2.0, 1.0, 1.0, InitialTail::Bounded(1e-6), 1e-4).is_ok());
    }

    #[test]
    fn realizes_vs_signed_fourier_classification() {
        // I = 1 + 0.1 P3 >= 0.9 >= |0| (realizable)
        assert!(check_stokes_realizable(&[0.9, 1.0, 1.1], &[0.0, 0.2, -0.3]));
        // I = 1 + 2 P4 can hit negative values (only valid as signed Fourier perturbation)
        assert!(!check_stokes_realizable(&[3.0, -1.0, 0.5], &[0.0, 0.0, 0.0]));
    }
}
