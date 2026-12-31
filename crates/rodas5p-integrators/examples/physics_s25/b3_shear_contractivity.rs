//! B3: Shear Delta-l = +-2 couplings, S24 nearest-neighbor bound collapse,
//! and weighted energy A^T W + W A + W_dot contractivity restoration.

use crate::a2_rigorous_choose::{ChooseError, choose_rigorous};
use crate::b2_bianchi_i_derivation::{BianchiIGenerator, BianchiStateParams};

/// Infinite-hierarchy L^2 logarithmic norm upper bound for axisymmetric Bianchi I.
/// Proof: Re<u, A u> = -(5/2) sigma_par <P2(mu)>_{|u|^2} - nu D(u), with P2 in [-1/2, 1].
#[inline]
pub fn mu_infinity(sigma_par: f64) -> f64 {
    if sigma_par >= 0.0 {
        1.25 * sigma_par
    } else {
        -2.5 * sigma_par
    }
}

/// Restricts S24's factorial nearest-neighbor selector strictly to proven zero-shear scope.
pub fn choose_s24_if_shear_free(
    t: f64,
    nu: f64,
    sigma_par: f64,
    norm0: f64,
    missing: f64,
    budget: f64,
) -> Result<usize, &'static str> {
    if sigma_par != 0.0 {
        return Err("S24 factorial nearest-neighbor bound invalid when sigma_par != 0");
    }
    choose_rigorous(t, nu, norm0, missing, budget)
        .map(|c| c.l)
        .map_err(ChooseError::as_str)
}

/// Computes symmetric weighted-energy quadratic form v^T (A^T W + W A + W_dot) v
/// for diagonal time-dependent weight W(t) = w(t) * I.
pub fn weighted_energy_form(
    op: &BianchiIGenerator,
    p: BianchiStateParams,
    w: f64,
    w_dot: f64,
    v: &[f64],
) -> f64 {
    let mut av = vec![0.0; op.dim()];
    op.apply(p, v, &mut av);
    let av_dot_v: f64 = v.iter().zip(&av).map(|(x, y)| x * y).sum();
    let v2: f64 = v.iter().map(|x| x * x).sum();
    2.0 * w * av_dot_v + w_dot * v2
}

pub fn run_cli() {
    println!("kind,L,k_phys,sigma_par,nu,mu_inf,kw_max_sample,w_factor");
    let op = BianchiIGenerator::new(16);
    for sigma in [0.8, -0.8, 0.0, 1.5, -1.5] {
        let mu = mu_infinity(sigma);
        let p = BianchiStateParams {
            k_phys: 0.2,
            sigma_par: sigma,
            nu: 0.0,
        };
        // Check compensating weight W(t) = w(t) I with w_dot = -2 * mu * w -> K_W <= 0
        let w = 1.0;
        let w_dot = -2.0 * mu * w;
        let mut kw_max = f64::NEG_INFINITY;
        for j in 0..op.dim() {
            let mut e = vec![0.0; op.dim()];
            e[j] = 1.0;
            kw_max = kw_max.max(weighted_energy_form(&op, p, w, w_dot, &e));
        }
        println!("diag_probe,16,0.2,{sigma},0.0,{mu:.17e},{kw_max:.17e},{w:.17e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shear_creates_delta_l_2_coupling_and_refuses_s24_reuse() {
        let op = BianchiIGenerator::new(6);
        let mut y = vec![0.0; op.dim()];
        y[0] = 1.0;
        let mut out = vec![0.0; op.dim()];
        op.apply(
            BianchiStateParams {
                k_phys: 0.0,
                sigma_par: 0.8,
                nu: 0.0,
            },
            &y,
            &mut out,
        );
        // k=0 yet l=0 directly excites l=2!
        assert!(out[2].abs() > 1.0);
        // S24 factorial selector strictly refused for sigma != 0
        assert!(choose_s24_if_shear_free(1.0, 0.0, 0.8, 1.0, 0.0, 1e-4).is_err());
        assert!(choose_s24_if_shear_free(1.0, 0.0, 0.0, 1.0, 0.0, 1e-4).is_ok());
    }

    #[test]
    fn compensating_weight_restores_nonpositive_energy_rate() {
        let op = BianchiIGenerator::new(12);
        for sigma in [-1.2, 0.0, 0.9] {
            let mu = mu_infinity(sigma);
            let p = BianchiStateParams {
                k_phys: 0.5,
                sigma_par: sigma,
                nu: 0.3,
            };
            let v: Vec<f64> = (0..op.dim()).map(|k| ((k as f64) * 1.13).cos()).collect();
            let kw = weighted_energy_form(&op, p, 1.0, -2.0 * mu, &v);
            assert!(kw <= 1e-12, "kw={kw} sigma={sigma}");
        }
    }
}
