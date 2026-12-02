//! FRG Part I & II IMEX-Rosenbrock-W two-colored order verifier and transpose stage budget allocator.
//!
//! Zero-allocation stack-array implementations (`const S: usize`) using directed
//! outward interval arithmetic (`crate::directed::Interval`) for:
//! - Partitioned IMEX / Rosenbrock-W two-colored tree order conditions through order 4
//!   with no `[J_N, L] = 0` commutation assumption (FRG Part I Sec. VIII.B-C, Eqs. 96-110).
//! - Weak stage order `tau_I^(2)` and stiff error-estimator contamination screening
//!   (FRG Part I Sec. VIII.D, Prop. VIII.4, Eqs. 111-114).
//! - Continuous 3rd-order dense-output order and stiff-limit (`z -> -inf`) boundedness.
//! - Lower-triangular stage error sensitivity recursion and Lagrange-optimal per-stage
//!   linear residual budgets (FRG Part I Thm. XVII.1, Eqs. 266-270; Sec. XVIII.D, Eq. 302).

use crate::directed::{Interval, add_up, check_binary64_environment, div_up, mul_up};
use crate::{CoreError, CoreResult};
use serde::Serialize;

const ZERO: Interval = Interval { lo: 0.0, hi: 0.0 };
const ONE: Interval = Interval { lo: 1.0, hi: 1.0 };

const fn fb(bits: u64) -> f64 {
    f64::from_bits(bits)
}

/// Static partitioned additive/linear-implicit IMEX tableau with continuous 3rd-order dense output.
#[derive(Clone, Copy, Debug)]
pub struct PartitionedImexTableau<const S: usize> {
    pub id: &'static str,
    pub gamma: f64,
    pub c: [f64; S],
    pub a_imp: [[f64; S]; S],
    pub a_exp: [[f64; S]; S],
    pub b: [f64; S],
    pub b_hat: [f64; S],
    pub dense_d1: [f64; S],
    pub dense_d2: [f64; S],
    pub dense_d3: [f64; S],
    pub critical_depth: usize,
}

/// Canonical verified Kennedy-Carpenter `ARK4(3)6L[2]SA` tableau:
/// - 6 stages, explicit stage 0 (`a_imp[0][0] == 0`), 5 shared-`gamma = 1/4` linear solves (`critical_depth = 5 <= 6`)
/// - Exact 4th-order partitioned IMEX for arbitrary noncommuting `[J_N, L] != 0`
/// - Exact L-stable main method (`R_I(-inf) = 0`), strictly A-damped embedded method (`R_hat_I(-inf) = -0.15`)
/// - Identically zero implicit stage-order-2 defect (`tau_I^(2) = 0`) and zero FRG Eq. (114) stiff estimator contamination
/// - Exact 3rd-order stiffly-bounded continuous dense output (`lim_{z -> -inf} R_I(theta, z) = 1 - theta`).
pub const ARK4_3_6L2SA_TABLEAU: PartitionedImexTableau<6> = PartitionedImexTableau {
    id: "ark4-3-6l2sa-imex-v1",
    gamma: 0.25,
    c: [0.0, 0.5, 83.0 / 250.0, 31.0 / 50.0, 17.0 / 20.0, 1.0],
    a_imp: [
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.25, 0.25, 0.0, 0.0, 0.0, 0.0],
        [8611.0 / 62500.0, -1743.0 / 31250.0, 0.25, 0.0, 0.0, 0.0],
        [
            5012029.0 / 34652500.0,
            -654441.0 / 2922500.0,
            174375.0 / 388108.0,
            0.25,
            0.0,
            0.0,
        ],
        [
            15267082809.0 / 155376265600.0,
            -71443401.0 / 120774400.0,
            730878875.0 / 902184768.0,
            2285395.0 / 8070912.0,
            0.25,
            0.0,
        ],
        [
            82889.0 / 524892.0,
            0.0,
            15625.0 / 83664.0,
            69875.0 / 102672.0,
            -2260.0 / 8211.0,
            0.25,
        ],
    ],
    a_exp: [
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.5, 0.0, 0.0, 0.0, 0.0, 0.0],
        [13861.0 / 62500.0, 6889.0 / 62500.0, 0.0, 0.0, 0.0, 0.0],
        [
            -116923316275.0 / 2393684061468.0,
            -2731218467317.0 / 15368042101831.0,
            9408046702089.0 / 11113171139209.0,
            0.0,
            0.0,
            0.0,
        ],
        [
            -451086348788.0 / 2902428689909.0,
            -2682348792572.0 / 7519795681897.0,
            12662868775082.0 / 11960479115383.0,
            3355817975965.0 / 11060851509271.0,
            0.0,
            0.0,
        ],
        [
            647845179188.0 / 3216320057751.0,
            73281519250.0 / 8382639484533.0,
            552539513391.0 / 3454668386233.0,
            3354512671639.0 / 8306763924573.0,
            4040.0 / 17871.0,
            0.0,
        ],
    ],
    b: [
        82889.0 / 524892.0,
        0.0,
        15625.0 / 83664.0,
        69875.0 / 102672.0,
        -2260.0 / 8211.0,
        0.25,
    ],
    b_hat: [
        4586570599.0 / 29645900160.0,
        0.0,
        178811875.0 / 945068544.0,
        814220225.0 / 1159782912.0,
        -3700637.0 / 11593932.0,
        61727.0 / 225920.0,
    ],
    dense_d1: [
        fb(0x3fef_eedf_fa73_7316),
        fb(0x3ad8_ec68_2f68_70be),
        fb(0x3fe8_5051_e5fc_a7fb),
        fb(0xc007_e703_eb60_e65f),
        fb(0x4010_cc26_f747_0f59),
        fb(0xbfff_822c_f692_7e30),
    ],
    dense_d2: [
        fb(0xbffb_3399_9884_be25),
        fb(0xbaf1_560a_3dfc_b20f),
        fb(0xbfea_5989_39a7_025f),
        fb(0x4022_6bd8_432b_5a18),
        fb(0xc027_54f7_461c_3ddf),
        fb(0x4013_ea55_9337_d763),
    ],
    dense_d3: [
        fb(0x3feb_85f9_affd_3b44),
        fb(0x3ae6_35e0_6445_2bbf),
        fb(0x3fd0_064a_6cc7_05c2),
        fb(0xc016_2b48_74cd_ab52),
        fb(0x401c_c3ee_ed94_cb65),
        fb(0xc006_1394_ab26_6faf),
    ],
    critical_depth: 5,
};

/// Certified outward interval report for partitioned IMEX order, stiff damping, and dense output.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ImexOrderReport {
    pub max_row_sum_imp_err: f64,
    pub max_row_sum_exp_err: f64,
    pub max_order4_tree_err: f64,
    pub max_embedded_order3_err: f64,
    pub max_tau_i2_err: f64,
    pub stiff_error_tau2_contamination: f64,
    pub r_inf_main_lo: f64,
    pub r_inf_main_hi: f64,
    pub r_inf_embedded_lo: f64,
    pub r_inf_embedded_hi: f64,
    pub max_dense_order3_err: f64,
    pub max_dense_stiff_blowup_coeff: f64,
    pub dense_r_inf_max_abs: f64,
}

impl ImexOrderReport {
    /// True when all 4th-order two-colored trees, embedded 3rd-order trees, dense 3rd-order
    /// conditions, L-stability (`|R_I(-inf)| <= tol`), A-damped embedded (`|R_hat_I(-inf)| < 1`),
    /// and finite stiff dense limit hold within `tol`.
    pub fn passes_order4_l_stable(&self, tol: f64) -> bool {
        tol.is_finite()
            && tol >= 0.0
            && self.max_row_sum_imp_err <= tol
            && self.max_row_sum_exp_err <= tol
            && self.max_order4_tree_err <= tol
            && self.max_embedded_order3_err <= tol
            && self.max_tau_i2_err <= tol
            && self.stiff_error_tau2_contamination <= tol
            && self.r_inf_main_lo.abs().max(self.r_inf_main_hi.abs()) <= tol
            && self
                .r_inf_embedded_lo
                .abs()
                .max(self.r_inf_embedded_hi.abs())
                < 1.0
            && self.max_dense_order3_err <= tol
            && self.max_dense_stiff_blowup_coeff <= tol
            && self.dense_r_inf_max_abs <= 1.0 + tol
    }
}

fn iv(x: f64) -> CoreResult<Interval> {
    if !x.is_finite() {
        return Err(CoreError::NonFinite(
            "IMEX tableau entry is not finite".into(),
        ));
    }
    Interval::point(x)
}

fn iv_rat(num: f64, den: f64) -> CoreResult<Interval> {
    let n = iv(num)?;
    let d = iv(den)?;
    n.div(d)
}

fn dot_iv<const S: usize>(a: &[Interval; S], b: &[Interval; S]) -> CoreResult<Interval> {
    let mut acc = ZERO;
    for i in 0..S {
        acc = acc.add(a[i].mul(b[i])?)?;
    }
    Ok(acc)
}

fn matvec_iv<const S: usize>(
    m: &[[Interval; S]; S],
    v: &[Interval; S],
) -> CoreResult<[Interval; S]> {
    let mut out = [ZERO; S];
    for i in 0..S {
        let mut acc = ZERO;
        for j in 0..S {
            acc = acc.add(m[i][j].mul(v[j])?)?;
        }
        out[i] = acc;
    }
    Ok(out)
}

fn hadamard_iv<const S: usize>(a: &[Interval; S], b: &[Interval; S]) -> CoreResult<[Interval; S]> {
    let mut out = [ZERO; S];
    for i in 0..S {
        out[i] = a[i].mul(b[i])?;
    }
    Ok(out)
}

/// Solve lower-triangular `L x = rhs` for stages `start..S` in outward interval arithmetic.
fn solve_lower_tri_iv<const S: usize>(
    mat: &[[Interval; S]; S],
    rhs: &[Interval; S],
    start: usize,
) -> CoreResult<[Interval; S]> {
    let mut x = [ZERO; S];
    for i in start..S {
        let diag = mat[i][i];
        if diag.lo <= 0.0 && diag.hi >= 0.0 {
            return Err(CoreError::InvalidInput(
                "implicit tableau diagonal contains zero on implicit stage".into(),
            ));
        }
        let mut s = rhs[i];
        for j in start..i {
            s = s.sub(mat[i][j].mul(x[j])?)?;
        }
        x[i] = s.div(diag)?;
    }
    Ok(x)
}

/// Verify partitioned IMEX tableau order conditions (through order 4 for arbitrary noncommuting
/// `[J_N, L] != 0`), embedded order 3, weak stage order 2, L-stability, and 3rd-order dense output
/// using zero-allocation directed outward interval arithmetic.
pub fn verify_partitioned_imex_order4<const S: usize>(
    tab: &PartitionedImexTableau<S>,
) -> CoreResult<ImexOrderReport> {
    check_binary64_environment()?;
    if S < 2 {
        return Err(CoreError::InvalidInput(
            "IMEX tableau requires at least 2 stages".into(),
        ));
    }
    if !(tab.gamma.is_finite() && tab.gamma > 0.0) {
        return Err(CoreError::InvalidInput(
            "IMEX tableau gamma must be finite and positive".into(),
        ));
    }

    let mut c = [ZERO; S];
    let mut b = [ZERO; S];
    let mut b_hat = [ZERO; S];
    let mut d1 = [ZERO; S];
    let mut d2 = [ZERO; S];
    let mut d3 = [ZERO; S];
    let mut ai = [[ZERO; S]; S];
    let mut ae = [[ZERO; S]; S];
    let e = [ONE; S];

    for i in 0..S {
        c[i] = iv(tab.c[i])?;
        b[i] = iv(tab.b[i])?;
        b_hat[i] = iv(tab.b_hat[i])?;
        d1[i] = iv(tab.dense_d1[i])?;
        d2[i] = iv(tab.dense_d2[i])?;
        d3[i] = iv(tab.dense_d3[i])?;
        for j in 0..S {
            if j > i && (tab.a_imp[i][j] != 0.0 || tab.a_exp[i][j] != 0.0) {
                return Err(CoreError::InvalidInput(
                    "IMEX tableau must be lower triangular".into(),
                ));
            }
            if j == i && tab.a_exp[i][j] != 0.0 {
                return Err(CoreError::InvalidInput(
                    "explicit IMEX tableau must be strictly lower triangular".into(),
                ));
            }
            ai[i][j] = iv(tab.a_imp[i][j])?;
            ae[i][j] = iv(tab.a_exp[i][j])?;
        }
    }

    // Row-sum consistency: A_I e == c, A_E e == c.
    let ai_e = matvec_iv(&ai, &e)?;
    let ae_e = matvec_iv(&ae, &e)?;
    let mut max_row_sum_imp_err = 0.0_f64;
    let mut max_row_sum_exp_err = 0.0_f64;
    for i in 0..S {
        max_row_sum_imp_err = max_row_sum_imp_err.max(ai_e[i].sub(c[i])?.mag());
        max_row_sum_exp_err = max_row_sum_exp_err.max(ae_e[i].sub(c[i])?.mag());
    }

    let c2 = hadamard_iv(&c, &c)?;
    let c3 = hadamard_iv(&c2, &c)?;
    let ai_c = matvec_iv(&ai, &c)?;
    let ae_c = matvec_iv(&ae, &c)?;
    let c_ai_c = hadamard_iv(&c, &ai_c)?;
    let c_ae_c = hadamard_iv(&c, &ae_c)?;
    let ai_c2 = matvec_iv(&ai, &c2)?;
    let ae_c2 = matvec_iv(&ae, &c2)?;
    let ai_ai_c = matvec_iv(&ai, &ai_c)?;
    let ai_ae_c = matvec_iv(&ai, &ae_c)?;
    let ae_ai_c = matvec_iv(&ae, &ai_c)?;
    let ae_ae_c = matvec_iv(&ae, &ae_c)?;

    let r_1_2 = iv_rat(1.0, 2.0)?;
    let r_1_3 = iv_rat(1.0, 3.0)?;
    let r_1_4 = iv_rat(1.0, 4.0)?;
    let r_1_6 = iv_rat(1.0, 6.0)?;
    let r_1_8 = iv_rat(1.0, 8.0)?;
    let r_1_12 = iv_rat(1.0, 12.0)?;
    let r_1_24 = iv_rat(1.0, 24.0)?;

    let tree_errs = [
        dot_iv(&b, &e)?.sub(ONE)?.mag(),
        dot_iv(&b, &c)?.sub(r_1_2)?.mag(),
        dot_iv(&b, &c2)?.sub(r_1_3)?.mag(),
        dot_iv(&b, &ai_c)?.sub(r_1_6)?.mag(),
        dot_iv(&b, &ae_c)?.sub(r_1_6)?.mag(),
        dot_iv(&b, &c3)?.sub(r_1_4)?.mag(),
        dot_iv(&b, &c_ai_c)?.sub(r_1_8)?.mag(),
        dot_iv(&b, &c_ae_c)?.sub(r_1_8)?.mag(),
        dot_iv(&b, &ai_c2)?.sub(r_1_12)?.mag(),
        dot_iv(&b, &ae_c2)?.sub(r_1_12)?.mag(),
        dot_iv(&b, &ai_ai_c)?.sub(r_1_24)?.mag(),
        dot_iv(&b, &ai_ae_c)?.sub(r_1_24)?.mag(),
        dot_iv(&b, &ae_ai_c)?.sub(r_1_24)?.mag(),
        dot_iv(&b, &ae_ae_c)?.sub(r_1_24)?.mag(),
    ];
    let mut max_order4_tree_err = 0.0_f64;
    for err in tree_errs {
        max_order4_tree_err = max_order4_tree_err.max(err);
    }

    let emb_errs = [
        dot_iv(&b_hat, &e)?.sub(ONE)?.mag(),
        dot_iv(&b_hat, &c)?.sub(r_1_2)?.mag(),
        dot_iv(&b_hat, &c2)?.sub(r_1_3)?.mag(),
        dot_iv(&b_hat, &ai_c)?.sub(r_1_6)?.mag(),
        dot_iv(&b_hat, &ae_c)?.sub(r_1_6)?.mag(),
    ];
    let mut max_embedded_order3_err = 0.0_f64;
    for err in emb_errs {
        max_embedded_order3_err = max_embedded_order3_err.max(err);
    }

    // Weak stage order 2 vector: tau_I^(2) = A_I c - c^2 / 2 (FRG Eq. 111).
    let mut tau_i2 = [ZERO; S];
    let mut max_tau_i2_err = 0.0_f64;
    for i in 0..S {
        tau_i2[i] = ai_c[i].sub(c2[i].mul(r_1_2)?)?;
        max_tau_i2_err = max_tau_i2_err.max(tau_i2[i].mag());
    }

    // Stiff limit z -> -inf of u(z) = (I - z A_I)^(-1) e:
    // Case ESDIRK (a_imp[0][0] == 0): u_0 = 1, and on stages 1..S:
    //   A_I[1..S, 1..S] u_inf[1..S] = -A_I[1..S, 0]  (O(1) limit w_inf),
    //   A_I[1..S, 1..S] u_sub[1..S] = e[1..S] - w_inf[1..S]  (O(1/z) term: z (u - w_inf) -> -u_sub).
    // Case SDIRK (a_imp[0][0] > 0): w_inf = 0, A_I u_sub = e.
    let explicit_first = tab.a_imp[0][0] == 0.0;
    let mut w_inf = [ZERO; S];
    let start = if explicit_first { 1 } else { 0 };
    let u_sub = if explicit_first {
        w_inf[0] = ONE;
        let mut neg_col0 = [ZERO; S];
        for i in 1..S {
            neg_col0[i] = ZERO.sub(ai[i][0])?;
        }
        let w_tail = solve_lower_tri_iv(&ai, &neg_col0, 1)?;
        w_inf[1..S].copy_from_slice(&w_tail[1..S]);
        let mut rhs_sub = [ZERO; S];
        for i in 1..S {
            rhs_sub[i] = w_inf[i].sub(ONE)?;
        }
        solve_lower_tri_iv(&ai, &rhs_sub, 1)?
    } else {
        let neg_one = ZERO.sub(ONE)?;
        let neg_e = [neg_one; S];
        solve_lower_tri_iv(&ai, &neg_e, 0)?
    };

    // Check R_I(-inf) = 1 + b^T u_sub when b^T w_inf == 0 (no O(z) blowup).
    let b_blow = dot_iv(&b, &w_inf)?;
    let b_hat_blow = dot_iv(&b_hat, &w_inf)?;
    let r_inf_main = if b_blow.mag() > 1.0e-10 {
        Interval::new(f64::NEG_INFINITY, f64::INFINITY)?
    } else {
        ONE.add(dot_iv(&b, &u_sub)?)?
    };
    let r_inf_embedded = if b_hat_blow.mag() > 1.0e-10 {
        Interval::new(f64::NEG_INFINITY, f64::INFINITY)?
    } else {
        ONE.add(dot_iv(&b_hat, &u_sub)?)?
    };

    // FRG Eq. (114): lim_{z->-inf} z (b - b_hat)^T (I - z A_I)^(-1) tau_I^(2)
    // = -(b - b_hat)^T A_I[start..S]^(-1) tau_I^(2)[start..S] (since tau_I^(2)[0] == 0).
    let inv_tau2 = solve_lower_tri_iv(&ai, &tau_i2, start)?;
    let mut diff_b = [ZERO; S];
    for i in 0..S {
        diff_b[i] = b[i].sub(b_hat[i])?;
    }
    let stiff_error_tau2_contamination = dot_iv(&diff_b, &inv_tau2)?.mag();

    // Dense output 3rd-order checks: b*(theta) = theta d1 + theta^2 d2 + theta^3 d3.
    let mut max_dense_order3_err = 0.0_f64;
    for i in 0..S {
        let sum_d = d1[i].add(d2[i])?.add(d3[i])?;
        max_dense_order3_err = max_dense_order3_err.max(sum_d.sub(b[i])?.mag());
    }
    let dense_checks = [
        // d1^T [e, c, c^2, A_I c, A_E c] == [1, 0, 0, 0, 0]
        dot_iv(&d1, &e)?.sub(ONE)?.mag(),
        dot_iv(&d1, &c)?.mag(),
        dot_iv(&d1, &c2)?.mag(),
        dot_iv(&d1, &ai_c)?.mag(),
        dot_iv(&d1, &ae_c)?.mag(),
        // d2^T [e, c, c^2, A_I c, A_E c] == [0, 1/2, 0, 0, 0]
        dot_iv(&d2, &e)?.mag(),
        dot_iv(&d2, &c)?.sub(r_1_2)?.mag(),
        dot_iv(&d2, &c2)?.mag(),
        dot_iv(&d2, &ai_c)?.mag(),
        dot_iv(&d2, &ae_c)?.mag(),
        // d3^T [e, c, c^2, A_I c, A_E c] == [0, 0, 1/3, 1/6, 1/6]
        dot_iv(&d3, &e)?.mag(),
        dot_iv(&d3, &c)?.mag(),
        dot_iv(&d3, &c2)?.sub(r_1_3)?.mag(),
        dot_iv(&d3, &ai_c)?.sub(r_1_6)?.mag(),
        dot_iv(&d3, &ae_c)?.sub(r_1_6)?.mag(),
    ];
    for err in dense_checks {
        max_dense_order3_err = max_dense_order3_err.max(err);
    }

    // Stiff limit of dense output: R_I(theta, -inf) = 1 + theta (d1^T u_sub) + theta^2 (d2^T u_sub) + theta^3 (d3^T u_sub),
    // provided d_k^T w_inf == 0!
    let max_dense_stiff_blowup_coeff = dot_iv(&d1, &w_inf)?
        .mag()
        .max(dot_iv(&d2, &w_inf)?.mag())
        .max(dot_iv(&d3, &w_inf)?.mag());
    let g1 = dot_iv(&d1, &u_sub)?;
    let g2 = dot_iv(&d2, &u_sub)?;
    let g3 = dot_iv(&d3, &u_sub)?;
    // Sample + interval enclosure over 32 uniform subintervals of [0, 1] for max |1 + g1 t + g2 t^2 + g3 t^3|.
    let mut dense_r_inf_max_abs = 0.0_f64;
    let steps = 32_usize;
    for k in 0..steps {
        let lo = (k as f64) / (steps as f64);
        let hi = ((k + 1) as f64) / (steps as f64);
        let t_iv = Interval::new(lo, hi)?;
        let t2 = t_iv.mul(t_iv)?;
        let t3 = t2.mul(t_iv)?;
        let val = ONE.add(g1.mul(t_iv)?)?.add(g2.mul(t2)?)?.add(g3.mul(t3)?)?;
        dense_r_inf_max_abs = dense_r_inf_max_abs.max(val.mag());
    }

    Ok(ImexOrderReport {
        max_row_sum_imp_err,
        max_row_sum_exp_err,
        max_order4_tree_err,
        max_embedded_order3_err,
        max_tau_i2_err,
        stiff_error_tau2_contamination,
        r_inf_main_lo: r_inf_main.lo,
        r_inf_main_hi: r_inf_main.hi,
        r_inf_embedded_lo: r_inf_embedded.lo,
        r_inf_embedded_hi: r_inf_embedded.hi,
        max_dense_order3_err,
        max_dense_stiff_blowup_coeff,
        dense_r_inf_max_abs,
    })
}

/// Lower-triangular stage transpose sensitivities and Lagrange-optimal linear residual tolerances
/// (FRG Part I Thm. XVII.1, Eqs. 266-270; Sec. XVIII.D, Eq. 302).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransposeStageSensitivity<const S: usize> {
    pub q_main: [f64; S],
    pub q_err: [f64; S],
    pub omega: [f64; S],
    pub eta: [f64; S],
}

/// Compute backward transpose sensitivities `q_j = |l_j| + sum_{i > j} q_i * kappa * beta_{ij}`,
/// `omega_j = kappa * max(q_main_j, q_err_j)`, and Lagrange-optimal per-stage residual tolerances
/// `eta_i = (cost_slope_i * total_budget) / (omega_i * sum_j cost_slope_j)` clamped to `[eta_floor, eta_cap]`.
#[allow(clippy::too_many_arguments)]
pub fn allocate_transpose_stage_tolerances<const S: usize>(
    beta: &[[f64; S]; S],
    b_main: &[f64; S],
    b_err: &[f64; S],
    kappa: f64,
    cost_slope: &[f64; S],
    total_budget: f64,
    eta_floor: f64,
    eta_cap: f64,
) -> CoreResult<TransposeStageSensitivity<S>> {
    check_binary64_environment()?;
    if S == 0 {
        return Err(CoreError::InvalidInput(
            "stage count must be positive".into(),
        ));
    }
    if !(kappa.is_finite() && kappa >= 1.0) {
        return Err(CoreError::InvalidInput(
            "resolvent gain bound kappa must be finite and >= 1.0".into(),
        ));
    }
    if !(total_budget.is_finite() && total_budget > 0.0) {
        return Err(CoreError::InvalidInput(
            "total stage budget must be finite and positive".into(),
        ));
    }
    if !(eta_floor.is_finite() && eta_cap.is_finite() && eta_floor > 0.0 && eta_floor <= eta_cap) {
        return Err(CoreError::InvalidInput(
            "invalid [eta_floor, eta_cap] bounds".into(),
        ));
    }

    let mut cost_sum = 0.0_f64;
    for i in 0..S {
        if !(b_main[i].is_finite() && b_err[i].is_finite()) {
            return Err(CoreError::NonFinite(
                "readout weight contains NaN/Inf".into(),
            ));
        }
        if !(cost_slope[i].is_finite() && cost_slope[i] > 0.0) {
            return Err(CoreError::InvalidInput(
                "cost_slope entries must be finite and positive".into(),
            ));
        }
        cost_sum = add_up(cost_sum, cost_slope[i])?;
        for (j, &b_ij) in beta[i].iter().enumerate() {
            if !(b_ij.is_finite() && b_ij >= 0.0) {
                return Err(CoreError::InvalidInput(
                    "coupling matrix beta must be finite and nonnegative".into(),
                ));
            }
            if j >= i && b_ij != 0.0 {
                return Err(CoreError::InvalidInput(
                    "coupling matrix beta must be strictly lower triangular".into(),
                ));
            }
        }
    }

    let mut q_main = [0.0_f64; S];
    let mut q_err = [0.0_f64; S];
    let mut omega = [0.0_f64; S];

    for j in (0..S).rev() {
        let mut acc_main = b_main[j].abs();
        let mut acc_err = b_err[j].abs();
        for i in (j + 1)..S {
            if beta[i][j] > 0.0 {
                let kb = mul_up(kappa, beta[i][j])?;
                acc_main = add_up(acc_main, mul_up(q_main[i], kb)?)?;
                acc_err = add_up(acc_err, mul_up(q_err[i], kb)?)?;
            }
        }
        q_main[j] = acc_main;
        q_err[j] = acc_err;
        omega[j] = mul_up(kappa, acc_main.max(acc_err).max(1.0e-12))?;
    }

    let mut eta = [0.0_f64; S];
    for i in 0..S {
        let numerator = mul_up(cost_slope[i], total_budget)?;
        let denom = mul_up(omega[i], cost_sum)?;
        let raw = div_up(numerator, denom)?;
        eta[i] = raw.clamp(eta_floor, eta_cap);
    }

    Ok(TransposeStageSensitivity {
        q_main,
        q_err,
        omega,
        eta,
    })
}
