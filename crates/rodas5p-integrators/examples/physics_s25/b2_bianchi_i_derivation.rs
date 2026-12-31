//! B2: Untiled axisymmetric Bianchi I photon Boltzmann hierarchy (k_cov || e_3).
//!
//! Conventions:
//! - Metric (-,+,+,+): ds^2 = -dt^2 + a_perp(t)^2 (dx^2 + dy^2) + a_par(t)^2 dz^2
//! - Volume expansion H(t) = (2 a_perp'/a_perp + a_par'/a_par) / 3
//! - Shear sigma_ij = diag(-sigma_par/2, -sigma_par/2, sigma_par), sigma_par = a_par'/a_par - H
//! - Physical wavenumber k_phys(t) = k_3 / a_par(t) >= 0
//! - Bolometric comoving brightness f_tilde_s(t, mu) = a(t)^4 int_0^inf E^3 f_s dE
//!   under explicit boundary condition [E^4 f_s]_{E=0}^{inf} = 0
//! - Phase convention matching S24: u_{l,s} = i^l <phi_{l,s}, f_tilde_s>,
//!   with I in 0..=L and Q in L+1..2L (total dimension 2*L).

#[inline]
pub fn link_b(l: usize, s: usize) -> f64 {
    if l < s {
        return 0.0;
    }
    let j = (l + 1) as f64;
    ((j * j - (s * s) as f64) / (4.0 * j * j - 1.0)).sqrt()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BianchiStateParams {
    pub k_phys: f64,
    pub sigma_par: f64,
    pub nu: f64,
}

/// Phased axisymmetric Bianchi I generator A_L(k_phys, sigma_par, nu).
pub struct BianchiIGenerator {
    pub top: usize,
    b0: Vec<f64>, // b_{l,0} for l = 0..=top+1
    b2: Vec<f64>, // b_{l,2} for l = 0..=top+1 (0 for l < 2)
}

impl BianchiIGenerator {
    pub fn new(top: usize) -> Self {
        assert!(top >= 2);
        let b0: Vec<f64> = (0..=top + 1).map(|l| link_b(l, 0)).collect();
        let b2: Vec<f64> = (0..=top + 1).map(|l| link_b(l, 2)).collect();
        Self { top, b0, b2 }
    }

    pub fn dim(&self) -> usize {
        2 * self.top
    }

    /// Applies A_L(p) * y into out (overwrites out).
    pub fn apply(&self, p: BianchiStateParams, y: &[f64], out: &mut [f64]) {
        let top = self.top;
        let q_off = top + 1;
        debug_assert_eq!(y.len(), 2 * top);
        debug_assert_eq!(out.len(), 2 * top);

        // 1. Collision nu * C y (exact match to S24)
        for (dst, &src) in out.iter_mut().zip(y) {
            *dst = -p.nu * src;
        }
        out[0] = 0.0;
        let sqrt6 = 6.0_f64.sqrt();
        let gain = p.nu * (y[2] - sqrt6 * y[q_off]) / 10.0;
        out[2] += gain;
        out[q_off] -= sqrt6 * gain;

        // 2. Streaming (-i k_phys mu) in phased u_{l,s}: lower +b, upper -b
        let kp = p.k_phys;
        if kp != 0.0 {
            for l in 0..top {
                let b = kp * self.b0[l];
                out[l] -= b * y[l + 1];
                out[l + 1] += b * y[l];
            }
            for l in 2..top {
                let b = kp * self.b2[l];
                let j = q_off + (l - 2);
                out[j] -= b * y[j + 1];
                out[j + 1] += b * y[j];
            }
        }

        // 3. Shear (-sigma_par * L_sigma) in phased u_{l,s} (note i^{l+-2} / i^l = -1)
        let sp = p.sigma_par;
        if sp != 0.0 {
            for (s, start, bs) in [(0usize, 0usize, &self.b0), (2usize, q_off, &self.b2)] {
                for l in s..=top {
                    let idx = start + (l - s);
                    let bl = bs[l];
                    let blm1 = if l > s { bs[l - 1] } else { 0.0 };
                    let diag = -(1.5 * (l as f64 + 4.0) * bl * bl
                        + 1.5 * (3.0 - l as f64) * blm1 * blm1
                        - 2.0);
                    out[idx] += sp * diag * y[idx];
                    if l + 2 <= top {
                        let c_up = 1.5 * (l as f64 + 4.0) * bl * bs[l + 1];
                        let c_dn = 1.5 * (1.0 - l as f64) * bl * bs[l + 1];
                        out[idx + 2] += sp * c_up * y[idx];
                        out[idx] += sp * c_dn * y[idx + 2];
                    }
                }
            }
        }
    }

    /// Dense column-major matrix entries (row-major flat Vec of size dim*dim) for CLI export.
    pub fn dense_matrix(&self, p: BianchiStateParams) -> Vec<f64> {
        let n = self.dim();
        let mut mat = vec![0.0; n * n];
        let mut e = vec![0.0; n];
        let mut col = vec![0.0; n];
        for j in 0..n {
            e[j] = 1.0;
            self.apply(p, &e, &mut col);
            e[j] = 0.0;
            for i in 0..n {
                mat[i * n + j] = col[i];
            }
        }
        mat
    }
}

pub fn run_cli() {
    let args: Vec<String> = std::env::args().collect();
    let l: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(12);
    let op = BianchiIGenerator::new(l);
    let p = BianchiStateParams {
        k_phys: 0.7,
        sigma_par: 0.4,
        nu: 1.3,
    };
    let n = op.dim();
    let mat = op.dense_matrix(p);
    println!("dim={n} top={l} k_phys={} sigma_par={} nu={}", p.k_phys, p.sigma_par, p.nu);
    for i in 0..n {
        let row: Vec<String> = (0..n).map(|j| format!("{:.17e}", mat[i * n + j])).collect();
        println!("{}", row.join(","));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn misner_minus_8_over_15_and_emt_conservation() {
        let op = BianchiIGenerator::new(6);
        let n = op.dim();
        let mut y = vec![0.0; n];
        y[0] = 1.0; // isotropic unit monopole rho = 1
        let mut out = vec![0.0; n];
        op.apply(
            BianchiStateParams {
                k_phys: 0.0,
                sigma_par: 1.0,
                nu: 0.0,
            },
            &y,
            &mut out,
        );
        // u_{2,0} = -sqrt(5) <P2 I>, pi_33 = (2/3) <P2 I> = -(2/(3*sqrt(5))) u_{2,0}
        let d_pi33 = -(2.0 / (3.0 * 5.0_f64.sqrt())) * out[2];
        assert!((d_pi33 - (-8.0 / 15.0)).abs() < 1e-15);
        assert!(out[0].abs() < 1e-15);

        // EMT conservation with nonzero quadrupole: d(rho)/dt = -sigma_{ab} pi^{ab} = -(3/2) sigma_par pi_33
        y[2] = -0.3 * 5.0_f64.sqrt(); // <P2 I> = 0.3, pi_33 = 0.2
        op.apply(
            BianchiStateParams {
                k_phys: 0.0,
                sigma_par: 0.7,
                nu: 0.0,
            },
            &y,
            &mut out,
        );
        let expected_drho = -1.5 * 0.7 * 0.2;
        assert!((out[0] - expected_drho).abs() < 1e-15);
    }

    #[test]
    fn static_and_isotropic_limits_match_s24() {
        let op = BianchiIGenerator::new(8);
        let x: Vec<f64> = (0..16).map(|k| (k as f64 * 0.37).sin()).collect();
        let mut out_b = vec![0.0; 16];
        let mut out_s = vec![0.0; 16];
        op.apply(
            BianchiStateParams {
                k_phys: 1.0,
                sigma_par: 0.0,
                nu: 2.5,
            },
            &x,
            &mut out_b,
        );
        crate::b1_timedep_nu::SplitThomsonOp::new(8).apply_total(2.5, &x, &mut out_s);
        for (a, b) in out_b.iter().zip(&out_s) {
            assert!((a - b).abs() < 1e-15);
        }
    }
}
