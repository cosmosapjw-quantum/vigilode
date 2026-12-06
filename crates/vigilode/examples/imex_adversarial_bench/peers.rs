//! Zero-allocation Rust Peer IMEX Integrators & No-Recycling Krylov Linear Backend.
//!
//! Includes:
//! - `ARK3(2)4L[2]SA` (adaptive 3(2), 4 stages, `gamma = 0.435866521508459`)
//! - `ARK5(4)8L[2]SA` (adaptive 5(4), 8 stages, `gamma = 0.205`)
//! - `ARS(4,4,3)` (fixed-step L-stable order 3, 5 stages)
//! - `IMEX-SSP3(4,3,3)` (fixed-step L-stable SSP order 3, 4 implicit stages)
//! - `BPR(3,5,3)` (fixed-step stiffly-accurate order 3, 5 stages)
//! - `SBDF2` & `SBDF3` (fixed-step multistep IMEX-BDF2/3, 1 linear solve/step, bootstrapped via `ARK4(3)6L[2]SA`)
//! - `NoRecyclingKrylovImexLinear` (column-tested GMRES with `CurrentWProjection` disabled)
#![allow(dead_code)]

use std::borrow::Cow;
use std::mem::swap;

use rodas5p_core::{
    CoreError, CoreResult, LinearOperator, OperatorApplicationWork, WorkCounters,
    next_operator_token, safe_l2, scaled_error_component,
};
use rodas5p_integrators::{
    AdaptiveControllerState, AdaptiveFailureKind, AdaptiveStepConfig, ImexRosenbrockConfig,
    ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear, LinearJvpFn,
    adaptive_next_step_after_attempt,
};
use rodas5p_krylov::{GmresConfig, ResidualAccounting, StagedGmresWorkspace};

/// Partitioned additive DIRK-IMEX tableau with optional embedded weights.
#[derive(Clone, Copy, Debug)]
pub struct ArkTableau<const S: usize> {
    pub id: &'static str,
    pub order: usize,
    pub explicit_first_stage: bool,
    pub gamma: f64,
    pub c_imp: [f64; S],
    pub c_exp: [f64; S],
    pub a_imp: [[f64; S]; S],
    pub a_exp: [[f64; S]; S],
    pub b: [f64; S],
    pub b_hat: Option<[f64; S]>,
}

/// Kennedy-Carpenter `ARK3(2)4L[2]SA` (exact SUNDIALS coefficients).
#[expect(
    clippy::excessive_precision,
    reason = "preserve exact published SUNDIALS/Pareschi-Russo decimal literal tokens without truncation"
)]
pub const ARK3_2_4L2SA_TABLEAU: ArkTableau<4> = ArkTableau {
    id: "ark3-2-4l2sa",
    order: 3,
    explicit_first_stage: true,
    gamma: 0.435866521508459,
    c_imp: [0.0, 0.87173304301691801, 0.59999999999999998, 1.0],
    c_exp: [0.0, 0.87173304301691801, 0.59999999999999998, 1.0],
    a_imp: [
        [0.0, 0.0, 0.0, 0.0],
        [0.435866521508459, 0.435866521508459, 0.0, 0.0],
        [
            0.25764824606642722,
            -0.093514767574886248,
            0.435866521508459,
            0.0,
        ],
        [
            0.18764102434672383,
            -0.59529747357695495,
            0.97178992772177208,
            0.435866521508459,
        ],
    ],
    a_exp: [
        [0.0, 0.0, 0.0, 0.0],
        [0.87173304301691801, 0.0, 0.0, 0.0],
        [0.52758901197630037, 0.072410988023699593, 0.0, 0.0],
        [
            0.39909600767607012,
            -0.43755765461351942,
            1.0384616469374492,
            0.0,
        ],
    ],
    b: [
        0.18764102434672383,
        -0.59529747357695495,
        0.97178992772177208,
        0.435866521508459,
    ],
    b_hat: Some([
        0.21474028622338914,
        -0.4851622638849391,
        0.86872500252038753,
        0.40169697514116243,
    ]),
};

/// Kennedy-Carpenter `ARK5(4)8L[2]SA` (exact SUNDIALS coefficients).
#[expect(
    clippy::excessive_precision,
    reason = "preserve exact published SUNDIALS/Pareschi-Russo decimal literal tokens without truncation"
)]
pub const ARK5_4_8L2SA_TABLEAU: ArkTableau<8> = ArkTableau {
    id: "ark5-4-8l2sa",
    order: 5,
    explicit_first_stage: true,
    gamma: 0.205,
    c_imp: [
        0.0,
        0.40999999999999998,
        0.25992958444838016,
        0.19815048669250362,
        0.92000000000000004,
        0.23999999999999999,
        0.59999999999999998,
        1.0,
    ],
    c_exp: [
        0.0,
        0.40999999999999998,
        0.25992958444838016,
        0.19815048669250362,
        0.92000000000000004,
        0.23999999999999999,
        0.59999999999999998,
        1.0,
    ],
    a_imp: [
        [0.0; 8],
        [0.205, 0.205, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [
            0.1025,
            -0.047570415551619845,
            0.205,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        [
            0.073899440792006915,
            0.0,
            -0.080748954099503292,
            0.205,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        [
            0.29921811830801498,
            0.0,
            2.4638206661140414,
            -2.0480387844220567,
            0.205,
            0.0,
            0.0,
            0.0,
        ],
        [
            0.14689238442881303,
            0.0,
            0.11740332879881549,
            -0.22170196800245401,
            -0.0075937452251744813,
            0.205,
            0.0,
            0.0,
        ],
        [
            0.17845729560319554,
            0.0,
            1.0197467452199207,
            -0.22154535039396367,
            -0.036124916205265319,
            -0.54553377422388716,
            0.205,
            0.0,
        ],
        [
            -0.09554858675139874,
            0.0,
            0.0,
            2.3386928037652464,
            -0.14043175608247527,
            -2.0705877079565589,
            0.76287524702518661,
            0.205,
        ],
    ],
    a_exp: [
        [0.0; 8],
        [0.41, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [
            0.17753520777580992,
            0.082394376672570227,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        [
            0.12262307902976895,
            0.0,
            0.075527407662734677,
            0.0,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        [
            2.2901776494938124,
            0.0,
            11.244925765143737,
            -12.615103414637549,
            0.0,
            0.0,
            0.0,
            0.0,
        ],
        [
            0.40294451783476792,
            0.0,
            1.3540123800181454,
            -1.4857008988406062,
            -0.031255999012307065,
            0.0,
            0.0,
            0.0,
        ],
        [
            1.4641384430844078,
            0.0,
            7.2304686798580153,
            -7.8446071229424232,
            -0.125,
            -0.125,
            0.0,
            0.0,
        ],
        [
            -1.6748080049977643,
            0.0,
            -6.3894386455592986,
            14.692200676518024,
            0.094666234325682705,
            -7.2111573276528604,
            1.4885370673662177,
            0.0,
        ],
    ],
    b: [
        -0.09554858675139874,
        0.0,
        0.0,
        2.3386928037652464,
        -0.14043175608247527,
        -2.0705877079565589,
        0.76287524702518661,
        0.20499999999999999,
    ],
    b_hat: Some([
        -0.09957696480500873,
        0.0,
        0.0,
        2.4071628799997749,
        -0.1601481830855136,
        -2.1442365964445265,
        0.77956562242499827,
        0.21723324191027585,
    ]),
};

/// Ascher-Ruuth-Spiteri `ARS(4,4,3)` (fixed-step L-stable order 3, 5 stages).
pub const ARS_4_4_3_TABLEAU: ArkTableau<5> = ArkTableau {
    id: "ars-4-4-3",
    order: 3,
    explicit_first_stage: true,
    gamma: 0.5,
    c_imp: [0.0, 0.5, 2.0 / 3.0, 0.5, 1.0],
    c_exp: [0.0, 0.5, 2.0 / 3.0, 0.5, 1.0],
    a_imp: [
        [0.0; 5],
        [0.0, 0.5, 0.0, 0.0, 0.0],
        [0.0, 1.0 / 6.0, 0.5, 0.0, 0.0],
        [0.0, -0.5, 0.5, 0.5, 0.0],
        [0.0, 1.5, -1.5, 0.5, 0.5],
    ],
    a_exp: [
        [0.0; 5],
        [0.5, 0.0, 0.0, 0.0, 0.0],
        [11.0 / 18.0, 1.0 / 18.0, 0.0, 0.0, 0.0],
        [5.0 / 6.0, -5.0 / 6.0, 0.5, 0.0, 0.0],
        [0.25, 1.75, 0.75, -1.75, 0.0],
    ],
    b: [0.0, 1.5, -1.5, 0.5, 0.5],
    b_hat: None,
};

const SSP3_ALPHA: f64 = 0.24169426078820838;
const SSP3_BETA: f64 = 0.060423565197052096;
#[expect(
    clippy::excessive_precision,
    reason = "preserve exact published SUNDIALS/Pareschi-Russo decimal literal tokens without truncation"
)]
const SSP3_ETA: f64 = 0.12915286960589581;

/// Pareschi-Russo `IMEX-SSP3(4,3,3)` (fixed-step L-stable SSP order 3, 4 implicit stages, `c_imp != c_exp`).
pub const IMEX_SSP3_4_3_3_TABLEAU: ArkTableau<4> = ArkTableau {
    id: "imex-ssp3-4-3-3",
    order: 3,
    explicit_first_stage: false,
    gamma: SSP3_ALPHA,
    c_imp: [SSP3_ALPHA, 0.0, 1.0, 0.5],
    c_exp: [0.0, 0.0, 1.0, 0.5],
    a_imp: [
        [SSP3_ALPHA, 0.0, 0.0, 0.0],
        [-SSP3_ALPHA, SSP3_ALPHA, 0.0, 0.0],
        [0.0, 1.0 - SSP3_ALPHA, SSP3_ALPHA, 0.0],
        [
            SSP3_BETA,
            SSP3_ETA,
            0.5 - SSP3_BETA - SSP3_ETA - SSP3_ALPHA,
            SSP3_ALPHA,
        ],
    ],
    a_exp: [
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.25, 0.25, 0.0],
    ],
    b: [0.0, 1.0 / 6.0, 1.0 / 6.0, 2.0 / 3.0],
    b_hat: None,
};

/// Boscarino-Pareschi-Russo `BPR(3,5,3)` (fixed-step stiffly-accurate order 3, 5 stages).
pub const BPR_3_5_3_TABLEAU: ArkTableau<5> = ArkTableau {
    id: "bpr-3-5-3",
    order: 3,
    explicit_first_stage: true,
    gamma: 0.5,
    c_imp: [0.0, 1.0, 2.0 / 3.0, 1.0, 1.0],
    c_exp: [0.0, 1.0, 2.0 / 3.0, 1.0, 1.0],
    a_imp: [
        [0.0; 5],
        [0.5, 0.5, 0.0, 0.0, 0.0],
        [5.0 / 18.0, -1.0 / 9.0, 0.5, 0.0, 0.0],
        [0.5, 0.0, 0.0, 0.5, 0.0],
        [0.25, 0.0, 0.75, -0.5, 0.5],
    ],
    a_exp: [
        [0.0; 5],
        [1.0, 0.0, 0.0, 0.0, 0.0],
        [4.0 / 9.0, 2.0 / 9.0, 0.0, 0.0, 0.0],
        [0.25, 0.0, 0.75, 0.0, 0.0],
        [0.25, 0.0, 0.75, 0.0, 0.0],
    ],
    b: [0.25, 0.0, 0.75, -0.5, 0.5],
    b_hat: None,
};

#[derive(Clone, Debug, Default)]
pub struct PeerSolveStats {
    pub success: bool,
    pub message: Cow<'static, str>,
    pub accepted_steps: usize,
    pub rejected_steps: usize,
    pub attempts: usize,
    pub counters: WorkCounters,
}

/// Dense observer choice; it never changes the tableau or endpoint controller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArkDenseOutputMode {
    /// Existing endpoint-value/endpoint-slope cubic, with no extra RHS probe.
    #[default]
    CubicHermite,
    /// Opt-in quartic, using one extra full RHS at the cubic's theta=2/3 state.
    ///
    /// Its local interpolation defect is O(h^5) for smooth solutions and a
    /// bounded Jacobian, so an order-five endpoint method can retain order five
    /// at requested interior times. This is NOT a stiffness-uniform claim:
    /// the extra RHS can amplify the cubic state error when h*||J|| is large.
    /// Only accepted intervals containing requested interior times are probed.
    QuarticHermite,
}

#[inline]
fn failure_kind(error: &CoreError) -> Option<AdaptiveFailureKind> {
    match error {
        CoreError::LinearSolve(_) => Some(AdaptiveFailureKind::LinearSolve),
        CoreError::NonlinearSolve(_) => Some(AdaptiveFailureKind::NonlinearSolve),
        CoreError::NonFinite(_) => Some(AdaptiveFailureKind::NonFinite),
        _ => None,
    }
}

#[inline]
fn eval_hermite_into(
    y0: &[f64],
    f0: &[f64],
    y1: &[f64],
    f1: &[f64],
    h: f64,
    theta: f64,
    out: &mut [f64],
) {
    let th2 = theta * theta;
    let th3 = th2 * theta;
    let h00 = 2.0 * th3 - 3.0 * th2 + 1.0;
    let h10 = h * (th3 - 2.0 * th2 + theta);
    let h01 = -2.0 * th3 + 3.0 * th2;
    let h11 = h * (th3 - th2);
    for k in 0..out.len() {
        out[k] = h00 * y0[k] + h10 * f0[k] + h01 * y1[k] + h11 * f1[k];
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn eval_quartic_hermite_into(
    y0: &[f64],
    f0: &[f64],
    y1: &[f64],
    f1: &[f64],
    h: f64,
    theta: f64,
    correction: &[f64],
    out: &mut [f64],
) {
    eval_hermite_into(y0, f0, y1, f1, h, theta, out);
    let bubble = theta * theta * (1.0 - theta) * (1.0 - theta);
    for k in 0..out.len() {
        out[k] += bubble * correction[k];
    }
}

#[inline]
#[expect(
    clippy::too_many_arguments,
    reason = "preserve flat caller-owned slices in zero-allocation peer integrator helper"
)]
fn emit_schedule_interval(
    times: &[f64],
    idx: &mut usize,
    t_old: f64,
    t_new: f64,
    h: f64,
    y_old: &[f64],
    f_old: &[f64],
    y_new: &[f64],
    f_new: &[f64],
    out_states: &mut [f64],
) {
    emit_schedule_interval_with_correction(
        times, idx, t_old, t_new, h, y_old, f_old, y_new, f_new, out_states, None,
    );
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn emit_schedule_interval_with_correction(
    times: &[f64],
    idx: &mut usize,
    t_old: f64,
    t_new: f64,
    h: f64,
    y_old: &[f64],
    f_old: &[f64],
    y_new: &[f64],
    f_new: &[f64],
    out_states: &mut [f64],
    quartic_correction: Option<&[f64]>,
) {
    let n = y_old.len();
    while *idx < times.len() && times[*idx] <= t_new {
        let tk = times[*idx];
        let dst = &mut out_states[*idx * n..(*idx + 1) * n];
        if tk <= t_old {
            dst.copy_from_slice(y_old);
        } else if tk == t_new {
            dst.copy_from_slice(y_new);
        } else {
            let theta = ((tk - t_old) / h).clamp(0.0, 1.0);
            if let Some(correction) = quartic_correction {
                eval_quartic_hermite_into(y_old, f_old, y_new, f_new, h, theta, correction, dst);
            } else {
                eval_hermite_into(y_old, f_old, y_new, f_new, h, theta, dst);
            }
        }
        *idx += 1;
    }
}

/// Zero-allocation generic workspace for partitioned DIRK-IMEX (`ArkTableau<S>`) peer solvers.
pub struct ArkPeerWorkspace<const S: usize> {
    dimension: usize,
    h_ki: [Vec<f64>; S],
    ke: [Vec<f64>; S],
    l_cur: Vec<f64>,
    n_cur: Vec<f64>,
    f_cur: Vec<f64>,
    l_next: Vec<f64>,
    n_next: Vec<f64>,
    f_next: Vec<f64>,
    h_l_y0: Vec<f64>,
    ki_tmp: Vec<f64>,
    rhs_u: Vec<f64>,
    u_stage: Vec<f64>,
    y_stage: Vec<f64>,
    y_cur: Vec<f64>,
    y_trial: Vec<f64>,
    err_buf: Vec<f64>,
}

impl<const S: usize> ArkPeerWorkspace<S> {
    pub fn new(dimension: usize) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "ArkPeerWorkspace dimension must be positive".into(),
            ));
        }
        Ok(Self {
            dimension,
            h_ki: std::array::from_fn(|_| vec![0.0; dimension]),
            ke: std::array::from_fn(|_| vec![0.0; dimension]),
            l_cur: vec![0.0; dimension],
            n_cur: vec![0.0; dimension],
            f_cur: vec![0.0; dimension],
            l_next: vec![0.0; dimension],
            n_next: vec![0.0; dimension],
            f_next: vec![0.0; dimension],
            h_l_y0: vec![0.0; dimension],
            ki_tmp: vec![0.0; dimension],
            rhs_u: vec![0.0; dimension],
            u_stage: vec![0.0; dimension],
            y_stage: vec![0.0; dimension],
            y_cur: vec![0.0; dimension],
            y_trial: vec![0.0; dimension],
            err_buf: vec![0.0; dimension],
        })
    }

    #[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
    fn attempt_step(
        &mut self,
        tab: &ArkTableau<S>,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t: f64,
        h: f64,
        atol: f64,
        rtol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<f64> {
        let n = self.dimension;
        let gamma = tab.gamma;
        let inv_gamma = 1.0 / gamma;
        let shift = h * gamma;
        let time_independent = linear.is_time_independent();
        let tol_factor = (0.005 * rtol).clamp(1.0e-13, 1.0e-6);

        for k in 0..n {
            self.h_l_y0[k] = h * self.l_cur[k];
        }

        let start_stage = if tab.explicit_first_stage {
            self.h_ki[0].copy_from_slice(&self.h_l_y0);
            self.ke[0].copy_from_slice(&self.n_cur);
            1
        } else {
            0
        };

        if time_independent {
            linear.prepare_shifted(t, shift, counters)?;
        }

        for i in start_stage..S {
            let ti_imp = t + tab.c_imp[i] * h;
            let ti_exp = t + tab.c_exp[i] * h;

            if time_independent {
                for k in 0..n {
                    self.rhs_u[k] = gamma * self.h_l_y0[k];
                }
            } else {
                linear.prepare_shifted(ti_imp, shift, counters)?;
                linear.apply_l(ti_imp, &self.y_cur, &mut self.ki_tmp, counters)?;
                for k in 0..n {
                    self.rhs_u[k] = gamma * (h * self.ki_tmp[k]);
                }
            }

            for j in 0..i {
                let a_ij = tab.a_imp[i][j];
                let ae_ij = tab.a_exp[i][j];
                if a_ij != 0.0 || ae_ij != 0.0 {
                    let h_ae_ij = h * ae_ij;
                    let hki_j = &self.h_ki[j];
                    let ke_j = &self.ke[j];
                    for k in 0..n {
                        self.rhs_u[k] += a_ij * hki_j[k] + h_ae_ij * ke_j[k];
                    }
                }
            }

            let tol = tol_factor * safe_l2(&self.rhs_u).max(atol);
            linear.solve_shifted_into(&self.rhs_u, &mut self.u_stage, tol, counters)?;

            for k in 0..n {
                self.y_stage[k] = self.y_cur[k] + self.u_stage[k];
            }

            if time_independent {
                for k in 0..n {
                    self.h_ki[i][k] =
                        self.h_l_y0[k] + (self.u_stage[k] - self.rhs_u[k]) * inv_gamma;
                }
            } else {
                linear.apply_l(ti_imp, &self.y_stage, &mut self.ki_tmp, counters)?;
                for k in 0..n {
                    self.h_ki[i][k] = h * self.ki_tmp[k];
                }
            }

            problem.eval_nonlinear_into(ti_exp, &self.y_stage, &mut self.ke[i], counters)?;
        }

        self.y_trial.copy_from_slice(&self.y_cur);
        for i in 0..S {
            let bi = tab.b[i];
            if bi != 0.0 {
                let hki_i = &self.h_ki[i];
                let ke_i = &self.ke[i];
                for k in 0..n {
                    self.y_trial[k] += bi * (hki_i[k] + h * ke_i[k]);
                }
            }
        }

        if !self.y_trial.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "Peer IMEX step produced NaN/Inf".into(),
            ));
        }

        if let Some(b_hat) = tab.b_hat {
            self.err_buf.fill(0.0);
            for i in 0..S {
                let diff_i = tab.b[i] - b_hat[i];
                if diff_i != 0.0 {
                    let hki_i = &self.h_ki[i];
                    let ke_i = &self.ke[i];
                    for k in 0..n {
                        self.err_buf[k] += diff_i * (hki_i[k] + h * ke_i[k]);
                    }
                }
            }
            let mut sum = 0.0_f64;
            for k in 0..n {
                let scale = atol + rtol * self.y_cur[k].abs().max(self.y_trial[k].abs());
                let z = scaled_error_component(self.err_buf[k], scale);
                sum += z * z;
            }
            let norm = (sum / n as f64).sqrt();
            Ok(if norm.is_finite() {
                norm
            } else {
                f64::INFINITY
            })
        } else {
            Ok(0.0)
        }
    }

    fn eval_start_rhs(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t0: f64,
        y0: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.y_cur.copy_from_slice(y0);
        linear.apply_l(t0, &self.y_cur, &mut self.l_cur, counters)?;
        problem.eval_nonlinear_into(t0, &self.y_cur, &mut self.n_cur, counters)?;
        for k in 0..self.dimension {
            self.f_cur[k] = self.l_cur[k] + self.n_cur[k];
        }
        Ok(())
    }

    fn advance_end_rhs(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_next: f64,
        need_next_rhs: bool,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if need_next_rhs {
            linear.apply_l(t_next, &self.y_trial, &mut self.l_next, counters)?;
            problem.eval_nonlinear_into(t_next, &self.y_trial, &mut self.n_next, counters)?;
            for k in 0..self.dimension {
                self.f_next[k] = self.l_next[k] + self.n_next[k];
            }
        }
        Ok(())
    }

    fn rotate_accepted(&mut self) {
        swap(&mut self.y_cur, &mut self.y_trial);
        swap(&mut self.l_cur, &mut self.l_next);
        swap(&mut self.n_cur, &mut self.n_next);
        swap(&mut self.f_cur, &mut self.f_next);
    }

    /// Form H4 = H3 + delta*theta^2*(1-theta)^2 without changing endpoint data.
    ///
    /// At c=2/3, q'(c)=-4/27 and H3'(c)=[4*(y1-y0)-h*f0]/3, where the
    /// prime denotes d/dtheta. The new full RHS is evaluated at H3(c), not at
    /// an internal RK stage (whose stage accuracy need not suffice here).
    /// This is the quartic Hermite construction described in SUNDIALS ARKODE,
    /// Mathematics / Interpolants. All slopes are state/time and delta is state.
    ///
    /// The embedded error buffer is dead after the scalar endpoint norm was
    /// computed. Reusing it and the stage scratch adds no retained allocation.
    fn prepare_quartic_correction(
        &mut self,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t: f64,
        h: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        let c = 2.0 / 3.0;
        eval_hermite_into(
            &self.y_cur,
            &self.f_cur,
            &self.y_trial,
            &self.f_next,
            h,
            c,
            &mut self.y_stage,
        );
        if !self.y_stage.iter().all(|value| value.is_finite()) {
            return Err(CoreError::NonFinite(
                "quartic Hermite probe state contains NaN/Inf".into(),
            ));
        }
        let probe_time = t + c * h;
        linear.apply_l(probe_time, &self.y_stage, &mut self.ki_tmp, counters)?;
        problem.eval_nonlinear_into(probe_time, &self.y_stage, &mut self.rhs_u, counters)?;
        for k in 0..self.dimension {
            let full_rhs = self.ki_tmp[k] + self.rhs_u[k];
            if !full_rhs.is_finite() {
                return Err(CoreError::NonFinite(
                    "quartic Hermite probe full RHS contains NaN/Inf".into(),
                ));
            }
            let derivative_theta =
                (4.0 * (self.y_trial[k] - self.y_cur[k]) - h * self.f_cur[k]) / 3.0;
            self.err_buf[k] = -6.75 * (h * full_rhs - derivative_theta);
            if !self.err_buf[k].is_finite() {
                return Err(CoreError::NonFinite(
                    "quartic Hermite dense correction contains NaN/Inf".into(),
                ));
            }
        }
        Ok(())
    }

    /// Preflight every due row before accepting/emitting any part of an interval.
    /// Finite endpoints and correction do not imply finite evaluated outputs.
    /// The scratch and arithmetic match emission; this adds one O(N*Q) pass,
    /// no RHS calls and no allocations. The cubic legacy path is unaffected.
    fn validate_quartic_schedule_interval(
        &mut self,
        times: &[f64],
        out_idx: usize,
        t_old: f64,
        t_new: f64,
        h: f64,
    ) -> CoreResult<()> {
        for &time in times
            .iter()
            .skip(out_idx)
            .take_while(|&&time| time <= t_new)
        {
            if time <= t_old {
                self.y_stage.copy_from_slice(&self.y_cur);
            } else if time == t_new {
                self.y_stage.copy_from_slice(&self.y_trial);
            } else {
                let theta = ((time - t_old) / h).clamp(0.0, 1.0);
                eval_quartic_hermite_into(
                    &self.y_cur,
                    &self.f_cur,
                    &self.y_trial,
                    &self.f_next,
                    h,
                    theta,
                    &self.err_buf,
                    &mut self.y_stage,
                );
            }
            if !self.y_stage.iter().all(|value| value.is_finite()) {
                return Err(CoreError::NonFinite(
                    "quartic Hermite requested output contains NaN/Inf".into(),
                ));
            }
        }
        Ok(())
    }

    /// Zero-allocation adaptive integration evaluating cubic Hermite dense output at `times`.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_adaptive_into(
        &mut self,
        tab: &ArkTableau<S>,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        times: &[f64],
        out_states: &mut [f64],
    ) -> CoreResult<PeerSolveStats> {
        self.integrate_adaptive_into_with_dense_output(
            tab,
            problem,
            linear,
            t_span,
            y0,
            adaptive,
            times,
            out_states,
            ArkDenseOutputMode::CubicHermite,
        )
    }

    /// Adaptive integration with an explicit dense observer choice.
    ///
    /// Accepted endpoints and step decisions use only the unchanged main and
    /// embedded RK formulae. Requested times select output work, never steps.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_adaptive_into_with_dense_output(
        &mut self,
        tab: &ArkTableau<S>,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        adaptive: &AdaptiveStepConfig,
        times: &[f64],
        out_states: &mut [f64],
        dense_output: ArkDenseOutputMode,
    ) -> CoreResult<PeerSolveStats> {
        adaptive.validate()?;
        if tab.b_hat.is_none() {
            return Err(CoreError::InvalidInput(
                "integrate_adaptive_into requires an embedded tableau".into(),
            ));
        }
        let (mut t, tf) = t_span;
        let n = self.dimension;
        if tf <= t || y0.len() != n || out_states.len() != times.len() * n {
            return Err(CoreError::InvalidInput(
                "invalid peer adaptive integration shape or span".into(),
            ));
        }

        let mut counters = WorkCounters::default();
        if let Err(e) = self.eval_start_rhs(problem, linear, t, y0, &mut counters) {
            return Ok(PeerSolveStats {
                success: false,
                message: Cow::Owned(e.to_string()),
                counters,
                ..PeerSolveStats::default()
            });
        }

        let mut out_idx = 0usize;
        while out_idx < times.len() && times[out_idx] <= t {
            out_states[out_idx * n..(out_idx + 1) * n].copy_from_slice(&self.y_cur);
            out_idx += 1;
        }

        let mut h = adaptive.initial_step.min(adaptive.max_step).min(tf - t);
        let mut controller = AdaptiveControllerState::default();
        let mut attempts = 0usize;
        let mut accepted_steps = 0usize;
        let mut rejected_steps = 0usize;
        let mut fatal_msg: Option<String> = None;

        while t < tf && attempts < adaptive.max_attempts {
            let rem = tf - t;
            let capped = h.min(adaptive.max_step).min(rem);
            let residue = 64.0 * f64::EPSILON * tf.abs().max(1.0);
            let trial_h = if capped + residue >= rem { rem } else { capped };
            if (trial_h < adaptive.min_step && t + trial_h < tf) || t + trial_h == t {
                break;
            }
            attempts += 1;

            let outcome = self.attempt_step(
                tab,
                problem,
                linear,
                t,
                trial_h,
                adaptive.atol,
                adaptive.rtol,
                &mut counters,
            );
            let (error, failure) = match outcome {
                Ok(err) if err <= 1.0 => (err, None),
                Ok(err) => (err, Some(AdaptiveFailureKind::LocalError)),
                Err(CoreError::FatalCallback(msg)) => {
                    fatal_msg = Some(msg);
                    (f64::INFINITY, Some(AdaptiveFailureKind::NonFinite))
                }
                Err(e) => match failure_kind(&e) {
                    Some(kind) => (f64::INFINITY, Some(kind)),
                    None => return Err(e),
                },
            };

            match failure {
                None => {
                    let t_next = if trial_h == rem { tf } else { t + trial_h };
                    let has_interior = out_idx < times.len() && times[out_idx] < t_next;
                    let need_next_rhs = t_next < tf || has_interior;
                    if let Err(e) =
                        self.advance_end_rhs(problem, linear, t_next, need_next_rhs, &mut counters)
                    {
                        fatal_msg = Some(e.to_string());
                        break;
                    }
                    let use_quartic =
                        dense_output == ArkDenseOutputMode::QuarticHermite && has_interior;
                    if use_quartic
                        && let Err(e) = self
                            .prepare_quartic_correction(problem, linear, t, trial_h, &mut counters)
                            .and_then(|()| {
                                self.validate_quartic_schedule_interval(
                                    times, out_idx, t, t_next, trial_h,
                                )
                            })
                    {
                        // Fail closed before committing this interval's outputs.
                        // The endpoint attempt was valid, but the requested
                        // dense observation could not be produced.
                        fatal_msg = Some(format!("quartic dense output failed: {e}"));
                        break;
                    }
                    counters.accepted_steps += 1;
                    accepted_steps += 1;
                    emit_schedule_interval_with_correction(
                        times,
                        &mut out_idx,
                        t,
                        t_next,
                        trial_h,
                        &self.y_cur,
                        &self.f_cur,
                        &self.y_trial,
                        &self.f_next,
                        out_states,
                        use_quartic.then_some(self.err_buf.as_slice()),
                    );
                    self.rotate_accepted();
                    t = t_next;
                }
                Some(kind) => {
                    counters.rejected_steps += 1;
                    rejected_steps += 1;
                    match kind {
                        AdaptiveFailureKind::LocalError => counters.local_error_failures += 1,
                        AdaptiveFailureKind::LinearSolve => counters.linear_solve_failures += 1,
                        AdaptiveFailureKind::NonlinearSolve => {
                            counters.nonlinear_solve_failures += 1
                        }
                        AdaptiveFailureKind::NonFinite => counters.nonfinite_step_failures += 1,
                    }
                }
            }

            if fatal_msg.is_some() {
                break;
            }
            h = adaptive_next_step_after_attempt(
                &mut controller,
                adaptive,
                h,
                trial_h,
                error,
                tab.order,
                failure.is_none(),
                false,
            )?;
        }

        let success = t >= tf && fatal_msg.is_none() && out_idx == times.len();
        let message = if success {
            Cow::Borrowed("success")
        } else if let Some(msg) = fatal_msg {
            Cow::Owned(msg)
        } else if attempts >= adaptive.max_attempts {
            Cow::Borrowed("max_attempts exceeded")
        } else {
            Cow::Borrowed("step size too small")
        };
        Ok(PeerSolveStats {
            success,
            message,
            accepted_steps,
            rejected_steps,
            attempts,
            counters,
        })
    }

    /// Zero-allocation fixed-step integration evaluating cubic Hermite dense output at `times`.
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_fixed_steps_into(
        &mut self,
        tab: &ArkTableau<S>,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
        times: &[f64],
        out_states: &mut [f64],
    ) -> CoreResult<PeerSolveStats> {
        self.integrate_fixed_steps_into_with_dense_output(
            tab,
            problem,
            linear,
            t_span,
            y0,
            n_steps,
            times,
            out_states,
            ArkDenseOutputMode::CubicHermite,
        )
    }

    /// Fixed-step counterpart of [`Self::integrate_adaptive_into_with_dense_output`].
    #[allow(clippy::too_many_arguments)]
    pub fn integrate_fixed_steps_into_with_dense_output(
        &mut self,
        tab: &ArkTableau<S>,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
        times: &[f64],
        out_states: &mut [f64],
        dense_output: ArkDenseOutputMode,
    ) -> CoreResult<PeerSolveStats> {
        let (t0, tf) = t_span;
        let n = self.dimension;
        if n_steps == 0 || tf <= t0 || y0.len() != n || out_states.len() != times.len() * n {
            return Err(CoreError::InvalidInput(
                "invalid peer fixed-step integration shape or span".into(),
            ));
        }

        let mut counters = WorkCounters::default();
        if let Err(e) = self.eval_start_rhs(problem, linear, t0, y0, &mut counters) {
            return Ok(PeerSolveStats {
                success: false,
                message: Cow::Owned(e.to_string()),
                counters,
                ..PeerSolveStats::default()
            });
        }

        let mut out_idx = 0usize;
        while out_idx < times.len() && times[out_idx] <= t0 {
            out_states[out_idx * n..(out_idx + 1) * n].copy_from_slice(&self.y_cur);
            out_idx += 1;
        }

        let mut t = t0;
        let h_nom = (tf - t0) / n_steps as f64;
        for step in 0..n_steps {
            let t_next = if step + 1 == n_steps {
                tf
            } else {
                t0 + ((step + 1) as f64) * h_nom
            };
            let step_h = t_next - t;
            if let Err(e) = self.attempt_step(
                tab,
                problem,
                linear,
                t,
                step_h,
                1.0e-12,
                1.0e-12,
                &mut counters,
            ) {
                return Ok(PeerSolveStats {
                    success: false,
                    message: Cow::Owned(e.to_string()),
                    accepted_steps: step,
                    attempts: step + 1,
                    counters,
                    ..PeerSolveStats::default()
                });
            }
            let has_interior = out_idx < times.len() && times[out_idx] < t_next;
            let need_next_rhs = step + 1 < n_steps || has_interior;
            if let Err(e) =
                self.advance_end_rhs(problem, linear, t_next, need_next_rhs, &mut counters)
            {
                return Ok(PeerSolveStats {
                    success: false,
                    message: Cow::Owned(e.to_string()),
                    accepted_steps: step,
                    attempts: step + 1,
                    counters,
                    ..PeerSolveStats::default()
                });
            }
            let use_quartic = dense_output == ArkDenseOutputMode::QuarticHermite && has_interior;
            if use_quartic
                && let Err(e) = self
                    .prepare_quartic_correction(problem, linear, t, step_h, &mut counters)
                    .and_then(|()| {
                        self.validate_quartic_schedule_interval(times, out_idx, t, t_next, step_h)
                    })
            {
                return Ok(PeerSolveStats {
                    success: false,
                    message: Cow::Owned(format!("quartic dense output failed: {e}")),
                    accepted_steps: step,
                    attempts: step + 1,
                    counters,
                    ..PeerSolveStats::default()
                });
            }
            counters.accepted_steps += 1;
            emit_schedule_interval_with_correction(
                times,
                &mut out_idx,
                t,
                t_next,
                step_h,
                &self.y_cur,
                &self.f_cur,
                &self.y_trial,
                &self.f_next,
                out_states,
                use_quartic.then_some(self.err_buf.as_slice()),
            );
            self.rotate_accepted();
            t = t_next;
        }

        Ok(PeerSolveStats {
            success: out_idx == times.len(),
            message: "success".into(),
            accepted_steps: n_steps,
            rejected_steps: 0,
            attempts: n_steps,
            counters,
        })
    }
}

/// Zero-allocation fixed-step IMEX-BDF2 / IMEX-BDF3 (`SBDF2` / `SBDF3`, 1 linear solve/step)
/// bootstrapped with 1 or 2 steps of `ARK4(3)6L[2]SA` at the same step size `h`.
pub struct SbdfPeerWorkspace {
    dimension: usize,
    ark_ws: ImexRosenbrockWorkspace,
    y_cur: Vec<f64>,
    y_prev1: Vec<f64>,
    y_prev2: Vec<f64>,
    y_trial: Vec<f64>,
    l_cur: Vec<f64>,
    n_cur: Vec<f64>,
    f_cur: Vec<f64>,
    n_prev1: Vec<f64>,
    n_prev2: Vec<f64>,
    l_next: Vec<f64>,
    n_next: Vec<f64>,
    f_next: Vec<f64>,
    l_at_tnext: Vec<f64>,
    rhs_u: Vec<f64>,
    u_stage: Vec<f64>,
}

impl SbdfPeerWorkspace {
    pub fn new(dimension: usize) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "SbdfPeerWorkspace dimension must be positive".into(),
            ));
        }
        Ok(Self {
            dimension,
            ark_ws: ImexRosenbrockWorkspace::new(dimension)?,
            y_cur: vec![0.0; dimension],
            y_prev1: vec![0.0; dimension],
            y_prev2: vec![0.0; dimension],
            y_trial: vec![0.0; dimension],
            l_cur: vec![0.0; dimension],
            n_cur: vec![0.0; dimension],
            f_cur: vec![0.0; dimension],
            n_prev1: vec![0.0; dimension],
            n_prev2: vec![0.0; dimension],
            l_next: vec![0.0; dimension],
            n_next: vec![0.0; dimension],
            f_next: vec![0.0; dimension],
            l_at_tnext: vec![0.0; dimension],
            rhs_u: vec![0.0; dimension],
            u_stage: vec![0.0; dimension],
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn integrate_fixed_steps_into(
        &mut self,
        order: usize,
        problem: &ImexSplitProblem,
        linear: &mut dyn ImexStiffLinear,
        t_span: (f64, f64),
        y0: &[f64],
        n_steps: usize,
        times: &[f64],
        out_states: &mut [f64],
    ) -> CoreResult<PeerSolveStats> {
        if order != 2 && order != 3 {
            return Err(CoreError::InvalidInput(
                "SbdfPeerWorkspace supports order 2 (SBDF2) or 3 (SBDF3)".into(),
            ));
        }
        let (t0, tf) = t_span;
        let n = self.dimension;
        if n_steps == 0 || tf <= t0 || y0.len() != n || out_states.len() != times.len() * n {
            return Err(CoreError::InvalidInput(
                "invalid SBDF integration shape or span".into(),
            ));
        }

        let mut counters = WorkCounters::default();
        self.y_cur.copy_from_slice(y0);
        if let Err(e) = linear.apply_l(t0, &self.y_cur, &mut self.l_cur, &mut counters) {
            return Ok(PeerSolveStats {
                success: false,
                message: Cow::Owned(e.to_string()),
                counters,
                ..PeerSolveStats::default()
            });
        }
        if let Err(e) = problem.eval_nonlinear_into(t0, &self.y_cur, &mut self.n_cur, &mut counters)
        {
            return Ok(PeerSolveStats {
                success: false,
                message: Cow::Owned(e.to_string()),
                counters,
                ..PeerSolveStats::default()
            });
        }
        for k in 0..n {
            self.f_cur[k] = self.l_cur[k] + self.n_cur[k];
        }

        let mut out_idx = 0usize;
        while out_idx < times.len() && times[out_idx] <= t0 {
            out_states[out_idx * n..(out_idx + 1) * n].copy_from_slice(&self.y_cur);
            out_idx += 1;
        }

        let ark_cfg = ImexRosenbrockConfig::default();
        let time_independent = linear.is_time_independent();
        let mut last_shift_bits: Option<u64> = None;
        let mut t = t0;
        let h_nom = (tf - t0) / n_steps as f64;

        for step in 0..n_steps {
            let t_next = if step + 1 == n_steps {
                tf
            } else {
                t0 + ((step + 1) as f64) * h_nom
            };
            let step_h = t_next - t;

            if step < order - 1 {
                if let Err(e) = self.ark_ws.attempt(
                    problem,
                    linear,
                    t,
                    &self.y_cur,
                    step_h,
                    1.0e-12,
                    1.0e-12,
                    &ark_cfg,
                    &mut counters,
                ) {
                    return Ok(PeerSolveStats {
                        success: false,
                        message: Cow::Owned(e.to_string()),
                        accepted_steps: step,
                        attempts: step + 1,
                        counters,
                        ..PeerSolveStats::default()
                    });
                }
                self.y_trial.copy_from_slice(self.ark_ws.y_new());
                last_shift_bits = None;
            } else if order == 2 {
                let shift = (2.0 / 3.0) * step_h;
                let sbits = shift.to_bits();
                if !time_independent || last_shift_bits != Some(sbits) {
                    if let Err(e) = linear.prepare_shifted(t_next, shift, &mut counters) {
                        return Ok(PeerSolveStats {
                            success: false,
                            message: Cow::Owned(e.to_string()),
                            accepted_steps: step,
                            attempts: step + 1,
                            counters,
                            ..PeerSolveStats::default()
                        });
                    }
                    last_shift_bits = Some(sbits);
                }
                let l_ref = if time_independent {
                    &self.l_cur
                } else {
                    if let Err(e) =
                        linear.apply_l(t_next, &self.y_cur, &mut self.l_at_tnext, &mut counters)
                    {
                        return Ok(PeerSolveStats {
                            success: false,
                            message: Cow::Owned(e.to_string()),
                            accepted_steps: step,
                            attempts: step + 1,
                            counters,
                            ..PeerSolveStats::default()
                        });
                    }
                    &self.l_at_tnext
                };
                for (k, &l_k) in l_ref.iter().enumerate().take(n) {
                    self.rhs_u[k] = (1.0 / 3.0) * (self.y_cur[k] - self.y_prev1[k])
                        + shift * l_k
                        + shift * (2.0 * self.n_cur[k] - self.n_prev1[k]);
                }
                let tol = 1.0e-13 * safe_l2(&self.rhs_u).max(1.0e-12);
                if let Err(e) =
                    linear.solve_shifted_into(&self.rhs_u, &mut self.u_stage, tol, &mut counters)
                {
                    return Ok(PeerSolveStats {
                        success: false,
                        message: Cow::Owned(e.to_string()),
                        accepted_steps: step,
                        attempts: step + 1,
                        counters,
                        ..PeerSolveStats::default()
                    });
                }
                for k in 0..n {
                    self.y_trial[k] = self.y_cur[k] + self.u_stage[k];
                }
            } else {
                // SBDF3
                let shift = (6.0 / 11.0) * step_h;
                let sbits = shift.to_bits();
                if !time_independent || last_shift_bits != Some(sbits) {
                    if let Err(e) = linear.prepare_shifted(t_next, shift, &mut counters) {
                        return Ok(PeerSolveStats {
                            success: false,
                            message: Cow::Owned(e.to_string()),
                            accepted_steps: step,
                            attempts: step + 1,
                            counters,
                            ..PeerSolveStats::default()
                        });
                    }
                    last_shift_bits = Some(sbits);
                }
                let l_ref = if time_independent {
                    &self.l_cur
                } else {
                    if let Err(e) =
                        linear.apply_l(t_next, &self.y_cur, &mut self.l_at_tnext, &mut counters)
                    {
                        return Ok(PeerSolveStats {
                            success: false,
                            message: Cow::Owned(e.to_string()),
                            accepted_steps: step,
                            attempts: step + 1,
                            counters,
                            ..PeerSolveStats::default()
                        });
                    }
                    &self.l_at_tnext
                };
                for (k, &l_k) in l_ref.iter().enumerate().take(n) {
                    self.rhs_u[k] = (7.0 / 11.0) * (self.y_cur[k] - self.y_prev1[k])
                        - (2.0 / 11.0) * (self.y_prev1[k] - self.y_prev2[k])
                        + shift * l_k
                        + shift * (3.0 * self.n_cur[k] - 3.0 * self.n_prev1[k] + self.n_prev2[k]);
                }
                let tol = 1.0e-13 * safe_l2(&self.rhs_u).max(1.0e-12);
                if let Err(e) =
                    linear.solve_shifted_into(&self.rhs_u, &mut self.u_stage, tol, &mut counters)
                {
                    return Ok(PeerSolveStats {
                        success: false,
                        message: Cow::Owned(e.to_string()),
                        accepted_steps: step,
                        attempts: step + 1,
                        counters,
                        ..PeerSolveStats::default()
                    });
                }
                for k in 0..n {
                    self.y_trial[k] = self.y_cur[k] + self.u_stage[k];
                }
            }

            if !self.y_trial.iter().all(|v| v.is_finite()) {
                return Ok(PeerSolveStats {
                    success: false,
                    message: "SBDF step produced NaN/Inf".into(),
                    accepted_steps: step,
                    attempts: step + 1,
                    counters,
                    ..PeerSolveStats::default()
                });
            }

            let has_interior = out_idx < times.len() && times[out_idx] < t_next;
            let need_next_rhs = step + 1 < n_steps || has_interior;
            if need_next_rhs {
                if let Err(e) =
                    linear.apply_l(t_next, &self.y_trial, &mut self.l_next, &mut counters)
                {
                    return Ok(PeerSolveStats {
                        success: false,
                        message: Cow::Owned(e.to_string()),
                        accepted_steps: step,
                        attempts: step + 1,
                        counters,
                        ..PeerSolveStats::default()
                    });
                }
                if let Err(e) = problem.eval_nonlinear_into(
                    t_next,
                    &self.y_trial,
                    &mut self.n_next,
                    &mut counters,
                ) {
                    return Ok(PeerSolveStats {
                        success: false,
                        message: Cow::Owned(e.to_string()),
                        accepted_steps: step,
                        attempts: step + 1,
                        counters,
                        ..PeerSolveStats::default()
                    });
                }
                for k in 0..n {
                    self.f_next[k] = self.l_next[k] + self.n_next[k];
                }
            }

            counters.accepted_steps += 1;
            emit_schedule_interval(
                times,
                &mut out_idx,
                t,
                t_next,
                step_h,
                &self.y_cur,
                &self.f_cur,
                &self.y_trial,
                &self.f_next,
                out_states,
            );

            // Rotate history buffers in place (zero allocations):
            // prev2 <- prev1 <- cur <- trial
            swap(&mut self.y_prev2, &mut self.y_prev1);
            swap(&mut self.y_prev1, &mut self.y_cur);
            swap(&mut self.y_cur, &mut self.y_trial);

            swap(&mut self.n_prev2, &mut self.n_prev1);
            swap(&mut self.n_prev1, &mut self.n_cur);
            swap(&mut self.n_cur, &mut self.n_next);

            swap(&mut self.l_cur, &mut self.l_next);
            swap(&mut self.f_cur, &mut self.f_next);
            t = t_next;
        }

        Ok(PeerSolveStats {
            success: out_idx == times.len(),
            message: "success".into(),
            accepted_steps: n_steps,
            rejected_steps: 0,
            attempts: n_steps,
            counters,
        })
    }
}

type ApplyLinearFn = dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync;

struct ShiftedImexOp<'a> {
    dimension: usize,
    t: f64,
    shift: f64,
    apply_l: &'a ApplyLinearFn,
    token: u64,
}

impl LinearOperator for ShiftedImexOp<'_> {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.dimension || y.len() != self.dimension {
            return Err(CoreError::Dimension("ShiftedImexOp shape mismatch".into()));
        }
        (self.apply_l)(self.t, x, y)?;
        for (yi, &xi) in y.iter_mut().zip(x) {
            *yi = xi - self.shift * *yi;
        }
        Ok(())
    }

    fn apply_with_work(
        &self,
        x: &[f64],
        y: &mut [f64],
        work: &mut OperatorApplicationWork,
    ) -> CoreResult<()> {
        if x.len() != self.dimension || y.len() != self.dimension {
            return Err(CoreError::Dimension("ShiftedImexOp shape mismatch".into()));
        }
        work.accumulate(self.application_work());
        self.apply(x, y)
    }

    fn application_work(&self) -> OperatorApplicationWork {
        OperatorApplicationWork {
            jvp_calls: 1,
            jvp_vectors: 1,
            ..OperatorApplicationWork::default()
        }
    }

    fn token(&self) -> u64 {
        self.token
    }
}

/// Matrix-free Krylov backend with `CurrentWProjection` recycling disabled (`x0 = 0` every solve).
pub struct NoRecyclingKrylovImexLinear {
    dimension: usize,
    time_independent: bool,
    apply_l_fn: LinearJvpFn,
    staged: StagedGmresWorkspace,
    gmres_config: GmresConfig,
    first_cycle_columns: usize,
    prepared_t: f64,
    prepared_shift: f64,
    prepared_token: u64,
    prepared_ready: bool,
}

impl NoRecyclingKrylovImexLinear {
    pub fn new(
        dimension: usize,
        time_independent: bool,
        apply_l_fn: LinearJvpFn,
        gmres_config: GmresConfig,
    ) -> CoreResult<Self> {
        if dimension == 0 {
            return Err(CoreError::Dimension(
                "NoRecyclingKrylovImexLinear dimension must be positive".into(),
            ));
        }
        gmres_config.validate()?;
        let first_cycle_columns = 10.min(gmres_config.restart).max(1);
        let max_cols = gmres_config
            .restart
            .min(gmres_config.max_arnoldi)
            .min(dimension.max(1));
        let mut staged = StagedGmresWorkspace::default();
        staged.prepare(dimension, max_cols);
        Ok(Self {
            dimension,
            time_independent,
            apply_l_fn,
            staged,
            gmres_config,
            first_cycle_columns,
            prepared_t: 0.0,
            prepared_shift: 0.0,
            prepared_token: next_operator_token(),
            prepared_ready: false,
        })
    }
}

impl ImexStiffLinear for NoRecyclingKrylovImexLinear {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        out: &mut [f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() {
            return Err(CoreError::NonFinite("apply_l time must be finite".into()));
        }
        if y.len() != self.dimension || out.len() != self.dimension {
            return Err(CoreError::Dimension(
                "NoRecyclingKrylovImexLinear::apply_l shape mismatch".into(),
            ));
        }
        if !y.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "NoRecyclingKrylovImexLinear::apply_l input contains NaN/Inf".into(),
            ));
        }
        counters.jvp_calls += 1;
        counters.jvp_vectors += 1;
        counters.linear_matvecs += 1;
        counters.linear_matvec_vectors += 1;
        (self.apply_l_fn)(t, y, out)?;
        if !out.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "NoRecyclingKrylovImexLinear::apply_l output contains NaN/Inf".into(),
            ));
        }
        Ok(())
    }

    fn prepare_shifted(
        &mut self,
        t: f64,
        shift: f64,
        _counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite() || !shift.is_finite() || shift < 0.0 {
            return Err(CoreError::InvalidInput(
                "NoRecyclingKrylovImexLinear::prepare_shifted requires finite t and shift >= 0"
                    .into(),
            ));
        }
        self.prepared_t = t;
        self.prepared_shift = shift;
        self.prepared_token = next_operator_token();
        self.prepared_ready = true;
        Ok(())
    }

    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !self.prepared_ready {
            return Err(CoreError::LinearSolve(
                "NoRecyclingKrylovImexLinear::solve_shifted_into called before prepare_shifted"
                    .into(),
            ));
        }
        if rhs.len() != self.dimension || u.len() != self.dimension {
            return Err(CoreError::Dimension(
                "NoRecyclingKrylovImexLinear::solve_shifted_into shape mismatch".into(),
            ));
        }
        if !(tol.is_finite() && tol >= 0.0) {
            return Err(CoreError::InvalidInput(
                "linear solve tolerance must be finite and nonnegative".into(),
            ));
        }
        if !rhs.iter().all(|v| v.is_finite()) {
            return Err(CoreError::NonFinite(
                "NoRecyclingKrylovImexLinear::solve_shifted_into RHS contains NaN/Inf".into(),
            ));
        }

        let op = ShiftedImexOp {
            dimension: self.dimension,
            t: self.prepared_t,
            shift: self.prepared_shift,
            apply_l: &*self.apply_l_fn,
            token: self.prepared_token,
        };
        let stage_cfg = GmresConfig {
            atol: tol,
            rtol: 0.0,
            ..self.gmres_config
        };
        let report = self.staged.solve_column_tested_preverified_into(
            &op,
            rhs,
            None,
            None,
            &stage_cfg,
            self.first_cycle_columns,
            ResidualAccounting::ReuseConfirmed,
            u,
            counters,
            None,
        )?;
        if !(report.residual_norm.is_finite() && report.residual_norm <= tol) {
            return Err(CoreError::LinearSolve(format!(
                "NoRecyclingKrylovImexLinear: GMRES residual {:.3e} exceeds tolerance {:.3e}",
                report.residual_norm, tol
            )));
        }
        Ok(())
    }

    fn is_time_independent(&self) -> bool {
        self.time_independent
    }
}
