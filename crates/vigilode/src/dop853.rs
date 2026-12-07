//! Opt-in Dormand–Prince 8(5,3) explicit Runge–Kutta solver (`DOP853`).
//!
//! Implements the 12-stage eighth-order embedded pair of Hairer, Nørsett, and
//! Wanner (*Solving Ordinary Differential Equations I*, 2nd ed., Table 5.2) with
//! its combined `(err_5, err_3)` local error estimator, FSAL derivative reuse,
//! and optional 16-stage seventh-order continuous extension.
//!
//! This method is opt-in and explicit-choice-only in [`crate::MethodRegistry`];
//! neither [`crate::GeneralOde`] nor automatic selection chooses it.

use rodas5p_core::WorkCounters;
use rodas5p_integrators::Dopri5StopReason;
use serde::Serialize;

use crate::{
    Atol, CallbackError, ExplicitCallbackFailure, ExplicitSolveError, ExplicitUnsupported, Options,
    Problem,
};

/// Schema identifier for [`Dop853Stats`].
pub const DOP853_STATS_SCHEMA: &str = "vigilode.dop853-stats.v1";

/// Hairer–Nørsett–Wanner DOP853 stage nodes (12 RK + FSAL + 3 dense stages).
const C: [f64; 16] = [
    0.0,
    0.05260015195876773,
    0.0789002279381516,
    0.1183503419072274,
    0.2816496580927726,
    0.3333333333333333,
    0.25,
    0.3076923076923077,
    0.6512820512820513,
    0.6,
    0.8571428571428571,
    1.0,
    1.0,
    0.1,
    0.2,
    0.7777777777777778,
];

/// Eighth-order weights over stages `0..12`.
const B: [f64; 12] = [
    0.054293734116568765,
    0.0,
    0.0,
    0.0,
    0.0,
    4.450312892752409,
    1.8915178993145003,
    -5.801203960010585,
    0.3111643669578199,
    -0.1521609496625161,
    0.20136540080403034,
    0.04471061572777259,
];

/// Embedded third-order difference weights over stages `0..13`.
const E3: [f64; 13] = [
    -0.18980075407240762,
    0.0,
    0.0,
    0.0,
    0.0,
    4.450312892752409,
    1.8915178993145003,
    -5.801203960010585,
    -0.4226823213237919,
    -0.1521609496625161,
    0.20136540080403034,
    0.02265179219836082,
    0.0,
];

/// Embedded fifth-order difference weights over stages `0..13`.
const E5: [f64; 13] = [
    0.01312004499419488,
    0.0,
    0.0,
    0.0,
    0.0,
    -1.2251564463762044,
    -0.4957589496572502,
    1.6643771824549864,
    -0.35032884874997366,
    0.3341791187130175,
    0.08192320648511571,
    -0.022355307863886294,
    0.0,
];

/// Butcher matrix `A` for the 12 RK stages, FSAL stage 12, and 3 dense stages.
const A: [[f64; 16]; 16] = [
    [0.0; 16],
    [
        0.05260015195876773,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.0197250569845379,
        0.0591751709536137,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.02958758547680685,
        0.0,
        0.08876275643042054,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.2413651341592667,
        0.0,
        -0.8845494793282861,
        0.924834003261792,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.037037037037037035,
        0.0,
        0.0,
        0.17082860872947386,
        0.12546768756682242,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.037109375,
        0.0,
        0.0,
        0.17025221101954405,
        0.06021653898045596,
        -0.017578125,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.03709200011850479,
        0.0,
        0.0,
        0.17038392571223998,
        0.10726203044637328,
        -0.015319437748624402,
        0.008273789163814023,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.6241109587160757,
        0.0,
        0.0,
        -3.3608926294469414,
        -0.868219346841726,
        27.59209969944671,
        20.154067550477894,
        -43.48988418106996,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.47766253643826434,
        0.0,
        0.0,
        -2.4881146199716677,
        -0.590290826836843,
        21.230051448181193,
        15.279233632882423,
        -33.28821096898486,
        -0.020331201708508627,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        -0.9371424300859873,
        0.0,
        0.0,
        5.186372428844064,
        1.0914373489967295,
        -8.149787010746927,
        -18.52006565999696,
        22.739487099350505,
        2.4936055526796523,
        -3.0467644718982196,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        2.273310147516538,
        0.0,
        0.0,
        -10.53449546673725,
        -2.0008720582248625,
        -17.9589318631188,
        27.94888452941996,
        -2.8589982771350235,
        -8.87285693353063,
        12.360567175794303,
        0.6433927460157636,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.054293734116568765,
        0.0,
        0.0,
        0.0,
        0.0,
        4.450312892752409,
        1.8915178993145003,
        -5.801203960010585,
        0.3111643669578199,
        -0.1521609496625161,
        0.20136540080403034,
        0.04471061572777259,
        0.0,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.056167502283047954,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        0.25350021021662483,
        -0.2462390374708025,
        -0.12419142326381637,
        0.15329179827876568,
        0.00820105229563469,
        0.007567897660545699,
        -0.008298,
        0.0,
        0.0,
        0.0,
    ],
    [
        0.03183464816350214,
        0.0,
        0.0,
        0.0,
        0.0,
        0.028300909672366776,
        0.053541988307438566,
        -0.05492374857139099,
        0.0,
        0.0,
        -0.00010834732869724932,
        0.0003825710908356584,
        -0.00034046500868740456,
        0.1413124436746325,
        0.0,
        0.0,
    ],
    [
        -0.42889630158379194,
        0.0,
        0.0,
        0.0,
        0.0,
        -4.697621415361164,
        7.683421196062599,
        4.06898981839711,
        0.3567271874552811,
        0.0,
        0.0,
        0.0,
        -0.0013990241651590145,
        2.9475147891527724,
        -9.15095847217987,
        0.0,
    ],
];

/// Seventh-order dense-output coefficients `D[0..4]` over all 16 stages.
const D: [[f64; 16]; 4] = [
    [
        -8.428938276109013,
        0.0,
        0.0,
        0.0,
        0.0,
        0.5667149535193777,
        -3.0689499459498917,
        2.38466765651207,
        2.117034582445028,
        -0.871391583777973,
        2.2404374302607883,
        0.6315787787694688,
        -0.08899033645133331,
        18.148505520854727,
        -9.194632392478356,
        -4.436036387594894,
    ],
    [
        10.427508642579134,
        0.0,
        0.0,
        0.0,
        0.0,
        242.28349177525817,
        165.20045171727028,
        -374.5467547226902,
        -22.113666853125306,
        7.733432668472264,
        -30.674084731089398,
        -9.332130526430229,
        15.697238121770845,
        -31.139403219565178,
        -9.35292435884448,
        35.81684148639408,
    ],
    [
        19.985053242002433,
        0.0,
        0.0,
        0.0,
        0.0,
        -387.0373087493518,
        -189.17813819516758,
        527.8081592054236,
        -11.57390253995963,
        6.8812326946963,
        -1.0006050966910838,
        0.7777137798053443,
        -2.778205752353508,
        -60.19669523126412,
        84.32040550667716,
        11.99229113618279,
    ],
    [
        -25.69393346270375,
        0.0,
        0.0,
        0.0,
        0.0,
        -154.18974869023643,
        -231.5293791760455,
        357.6391179106141,
        93.40532418362432,
        -37.45832313645163,
        104.0996495089623,
        29.8402934266605,
        -43.53345659001114,
        96.32455395918828,
        -39.17726167561544,
        -149.72683625798564,
    ],
];

/// One seventh-order continuous-output segment over `[t_old, t_new]`.
#[derive(Clone, Debug, Serialize)]
pub struct Dop853DenseSegment {
    /// Start time of the accepted step.
    pub t_old: f64,
    /// End time of the accepted step.
    pub t_new: f64,
    /// State at `t_old`.
    pub y_old: Vec<f64>,
    /// Seven HNW dense polynomial vectors (`7 * n`, row-major `[poly_idx * n + i]`).
    pub coeffs: Vec<f64>,
}

impl Dop853DenseSegment {
    /// Evaluate the seventh-order interpolant at `t` into `out`.
    pub fn evaluate_into(&self, t: f64, out: &mut [f64]) {
        let n = self.y_old.len();
        let h = self.t_new - self.t_old;
        let x = if h == 0.0 { 0.0 } else { (t - self.t_old) / h };
        let one_minus_x = 1.0 - x;
        for (i, dst) in out.iter_mut().enumerate().take(n) {
            let mut acc = self.coeffs[6 * n + i] * x;
            acc = (acc + self.coeffs[5 * n + i]) * one_minus_x;
            acc = (acc + self.coeffs[4 * n + i]) * x;
            acc = (acc + self.coeffs[3 * n + i]) * one_minus_x;
            acc = (acc + self.coeffs[2 * n + i]) * x;
            acc = (acc + self.coeffs[n + i]) * one_minus_x;
            acc = (acc + self.coeffs[i]) * x;
            *dst = self.y_old[i] + acc;
        }
    }
}

/// Work and step record of a [`Dop853`] solve.
#[derive(Clone, Debug, Serialize)]
#[non_exhaustive]
pub struct Dop853Stats {
    /// Record schema version.
    pub schema: &'static str,
    /// Executed numerical method identifier (`"dop853"`).
    pub method: &'static str,
    /// Requested shared options.
    pub options: Options,
    /// Total work counters including rejected steps and dense-output stages.
    pub counters: WorkCounters,
    /// Number of accepted steps.
    pub accepted_steps: usize,
    /// Number of rejected steps.
    pub rejected_steps: usize,
    /// Number of extra 3-stage dense-output extensions computed.
    pub dense_extensions: usize,
}

/// Result of a [`Dop853`] integration, with optional 7th-order continuous output.
#[derive(Clone, Debug, Serialize)]
#[non_exhaustive]
pub struct Dop853Solution {
    /// Recorded output times, including the initial time.
    pub t: Vec<f64>,
    /// Recorded output states corresponding to `t`.
    pub y: Vec<Vec<f64>>,
    /// Whether integration reached the requested final time.
    pub success: bool,
    /// Human-readable status message.
    pub message: String,
    /// Time of the last accepted physical state.
    pub final_time: f64,
    /// Last accepted physical state.
    pub final_state: Vec<f64>,
    /// Typed stop reason when unsuccessful.
    pub stop_reason: Option<Dopri5StopReason>,
    /// Fatal or malformed callback failure, if any.
    pub callback_failure: Option<ExplicitCallbackFailure>,
    /// Work and step statistics.
    pub stats: Dop853Stats,
    /// Seventh-order dense segments when `options.dense_output` was enabled.
    pub dense_segments: Vec<Dop853DenseSegment>,
}

impl Dop853Solution {
    /// Evaluate the seventh-order continuous extension at `t`, if dense segments were stored.
    pub fn at(&self, t: f64) -> Option<Vec<f64>> {
        if self.dense_segments.is_empty() || !t.is_finite() {
            return None;
        }
        let first = self.dense_segments.first()?;
        let last = self.dense_segments.last()?;
        if t < first.t_old || t > last.t_new {
            return None;
        }
        let idx = self
            .dense_segments
            .partition_point(|seg| seg.t_new < t)
            .min(self.dense_segments.len() - 1);
        let seg = &self.dense_segments[idx];
        let mut out = vec![0.0; seg.y_old.len()];
        seg.evaluate_into(t, &mut out);
        Some(out)
    }
}

/// Opt-in Hairer–Nørsett–Wanner DOP853 eighth-order explicit solver.
pub struct Dop853;

fn validate_inputs(
    problem: &Problem,
    span: (f64, f64),
    y0: &[f64],
    options: &Options,
) -> Result<Vec<f64>, ExplicitSolveError> {
    if problem.mass.is_some() {
        return Err(ExplicitSolveError::Unsupported(
            ExplicitUnsupported::MassMatrix,
        ));
    }
    if !problem.events.is_empty() {
        return Err(ExplicitSolveError::Unsupported(ExplicitUnsupported::Events));
    }
    if problem.dimension == 0 {
        return Err(ExplicitSolveError::InvalidInput(
            "problem dimension must be positive".into(),
        ));
    }
    if y0.len() != problem.dimension {
        return Err(ExplicitSolveError::InvalidInput(format!(
            "y0 length {} != problem dimension {}",
            y0.len(),
            problem.dimension
        )));
    }
    if y0.iter().any(|v| !v.is_finite()) {
        return Err(ExplicitSolveError::InvalidInput(
            "y0 contains non-finite entries".into(),
        ));
    }
    let (t0, t1) = span;
    if !t0.is_finite() || !t1.is_finite() || t1 <= t0 {
        return Err(ExplicitSolveError::InvalidInput(
            "span must be finite with t1 > t0".into(),
        ));
    }
    if !options.rtol.is_finite() || options.rtol <= 0.0 {
        return Err(ExplicitSolveError::InvalidInput(
            "rtol must be finite and positive".into(),
        ));
    }
    if options.max_steps == 0 {
        return Err(ExplicitSolveError::InvalidInput(
            "max_steps must be positive".into(),
        ));
    }
    let atol = match &options.atol {
        Atol::Scalar(v) => {
            if !v.is_finite() || *v < 0.0 {
                return Err(ExplicitSolveError::InvalidInput(
                    "atol must be finite and nonnegative".into(),
                ));
            }
            vec![*v; problem.dimension]
        }
        Atol::Vector(v) => {
            if v.len() != problem.dimension || v.iter().any(|x| !x.is_finite() || *x < 0.0) {
                return Err(ExplicitSolveError::InvalidInput(
                    "atol vector must match dimension and be finite nonnegative".into(),
                ));
            }
            v.clone()
        }
    };
    if options.h0 < 0.0 || !options.h0.is_finite() {
        return Err(ExplicitSolveError::InvalidInput(
            "h0 must be finite and nonnegative".into(),
        ));
    }
    Ok(atol)
}

fn eval_rhs(
    problem: &Problem,
    t: f64,
    y: &[f64],
    out: &mut [f64],
    counters: &mut WorkCounters,
) -> Result<(), (bool, ExplicitCallbackFailure)> {
    out.fill(f64::NAN);
    counters.rhs_calls += 1;
    match (problem.rhs)(t, y, out) {
        Ok(()) => {
            if out.iter().any(|v| !v.is_finite()) {
                Err((
                    false,
                    ExplicitCallbackFailure {
                        t,
                        message: "RHS callback produced non-finite output".into(),
                        malformed_output: true,
                    },
                ))
            } else {
                Ok(())
            }
        }
        Err(CallbackError::Recoverable(msg)) => Err((
            true,
            ExplicitCallbackFailure {
                t,
                message: msg,
                malformed_output: false,
            },
        )),
        Err(CallbackError::Fatal(msg)) => Err((
            false,
            ExplicitCallbackFailure {
                t,
                message: msg,
                malformed_output: false,
            },
        )),
    }
}

/// Compute stages `1..12`, `y_new`, and FSAL stage `12 = f(t + h, y_new)`.
#[allow(clippy::too_many_arguments)]
fn evaluate_rk_stages(
    problem: &Problem,
    t: f64,
    h: f64,
    y: &[f64],
    k_buf: &mut [f64],
    y_stage: &mut [f64],
    y_new: &mut [f64],
    counters: &mut WorkCounters,
) -> Result<(), (bool, ExplicitCallbackFailure)> {
    let n = y.len();
    for s in 1..12 {
        let a_row = &A[s];
        y_stage.copy_from_slice(y);
        for (j, &aij) in a_row.iter().enumerate().take(s) {
            if aij != 0.0 {
                let factor = h * aij;
                let kj = &k_buf[j * n..(j + 1) * n];
                for i in 0..n {
                    y_stage[i] += factor * kj[i];
                }
            }
        }
        let ks = &mut k_buf[s * n..(s + 1) * n];
        eval_rhs(problem, t + C[s] * h, y_stage, ks, counters)?;
    }

    y_new.copy_from_slice(y);
    for (j, &bj) in B.iter().enumerate() {
        if bj != 0.0 {
            let factor = h * bj;
            let kj = &k_buf[j * n..(j + 1) * n];
            for i in 0..n {
                y_new[i] += factor * kj[i];
            }
        }
    }
    let k12 = &mut k_buf[12 * n..13 * n];
    eval_rhs(problem, t + h, y_new, k12, counters)?;
    Ok(())
}

/// Compute the 3 extra dense stages `13..16` and fill the 7 dense polynomial vectors (`7 * n`).
#[allow(clippy::too_many_arguments)]
fn build_dense_coeffs(
    problem: &Problem,
    t: f64,
    h: f64,
    y_old: &[f64],
    y_new: &[f64],
    k_buf: &mut [f64],
    y_stage: &mut [f64],
    coeffs: &mut [f64],
    counters: &mut WorkCounters,
) -> Result<(), (bool, ExplicitCallbackFailure)> {
    let n = y_old.len();
    for s in 13..16 {
        let a_row = &A[s];
        y_stage.copy_from_slice(y_old);
        for (j, &aij) in a_row.iter().enumerate().take(s) {
            if aij != 0.0 {
                let factor = h * aij;
                let kj = &k_buf[j * n..(j + 1) * n];
                for i in 0..n {
                    y_stage[i] += factor * kj[i];
                }
            }
        }
        let ks = &mut k_buf[s * n..(s + 1) * n];
        eval_rhs(problem, t + C[s] * h, y_stage, ks, counters)?;
    }

    let k0 = &k_buf[0..n];
    let k12 = &k_buf[12 * n..13 * n];
    for i in 0..n {
        let dy = y_new[i] - y_old[i];
        coeffs[i] = dy;
        coeffs[n + i] = h * k0[i] - dy;
        coeffs[2 * n + i] = 2.0 * dy - h * (k12[i] + k0[i]);
    }
    for (row_idx, d_row) in D.iter().enumerate() {
        let dst = &mut coeffs[(3 + row_idx) * n..(4 + row_idx) * n];
        dst.fill(0.0);
        for (j, &dj) in d_row.iter().enumerate() {
            if dj != 0.0 {
                let factor = h * dj;
                let kj = &k_buf[j * n..(j + 1) * n];
                for i in 0..n {
                    dst[i] += factor * kj[i];
                }
            }
        }
    }
    Ok(())
}

fn estimate_error_norm(
    y: &[f64],
    y_new: &[f64],
    k_buf: &[f64],
    h: f64,
    rtol: f64,
    atol: &[f64],
) -> f64 {
    let n = y.len();
    let mut err5_sq = 0.0_f64;
    let mut err3_sq = 0.0_f64;
    for i in 0..n {
        let mut e5 = 0.0_f64;
        let mut e3 = 0.0_f64;
        for j in 0..13 {
            let kj = k_buf[j * n + i];
            let w5 = E5[j];
            let w3 = E3[j];
            if w5 != 0.0 {
                e5 += w5 * kj;
            }
            if w3 != 0.0 {
                e3 += w3 * kj;
            }
        }
        let sc = atol[i] + rtol * y[i].abs().max(y_new[i].abs());
        let sc = if sc > 0.0 { sc } else { f64::MIN_POSITIVE };
        let r5 = e5 / sc;
        let r3 = e3 / sc;
        err5_sq += r5 * r5;
        err3_sq += r3 * r3;
    }
    if err5_sq == 0.0 && err3_sq == 0.0 {
        return 0.0;
    }
    let denom = err5_sq + 0.01 * err3_sq;
    if !denom.is_finite() || denom <= 0.0 {
        return f64::INFINITY;
    }
    h.abs() * err5_sq / (denom * n as f64).sqrt()
}

#[allow(clippy::too_many_arguments)]
fn select_initial_step(
    problem: &Problem,
    t0: f64,
    t1: f64,
    y0: &[f64],
    f0: &[f64],
    rtol: f64,
    atol: &[f64],
    h_max: f64,
    y1: &mut [f64],
    f1: &mut [f64],
    counters: &mut WorkCounters,
) -> f64 {
    let n = y0.len();
    let mut d0_sq = 0.0_f64;
    let mut d1_sq = 0.0_f64;
    for i in 0..n {
        let sc = (atol[i] + rtol * y0[i].abs()).max(f64::MIN_POSITIVE);
        let a = y0[i] / sc;
        let b = f0[i] / sc;
        d0_sq += a * a;
        d1_sq += b * b;
    }
    let d0 = (d0_sq / n as f64).sqrt();
    let d1 = (d1_sq / n as f64).sqrt();
    let h0 = if d0 < 1.0e-5 || d1 < 1.0e-5 {
        1.0e-6
    } else {
        0.01 * d0 / d1
    }
    .min(t1 - t0)
    .min(h_max);
    for i in 0..n {
        y1[i] = y0[i] + h0 * f0[i];
    }
    if eval_rhs(problem, t0 + h0, y1, f1, counters).is_err() {
        return (0.1 * h0).max(1.0e-12).min(t1 - t0);
    }
    let mut d2_sq = 0.0_f64;
    for i in 0..n {
        let sc = (atol[i] + rtol * y0[i].abs()).max(f64::MIN_POSITIVE);
        let diff = (f1[i] - f0[i]) / sc;
        d2_sq += diff * diff;
    }
    let d2 = (d2_sq / n as f64).sqrt() / h0;
    let max_d = d1.max(d2);
    let h1 = if max_d <= 1.0e-15 {
        (1.0e-6_f64).max(h0 * 1.0e-3)
    } else {
        (0.01 / max_d).powf(1.0 / 9.0)
    };
    (100.0 * h0).min(h1).min(t1 - t0).min(h_max)
}

impl Dop853 {
    /// Solve an identity-mass ODE with adaptive Hairer–Nørsett–Wanner DOP853.
    pub fn solve(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &Options,
    ) -> Result<Dop853Solution, ExplicitSolveError> {
        Self::solve_inner(problem, span, y0, options, None)
    }

    /// Solve with adaptive DOP853 and evaluate on strictly increasing observation `times`
    /// inside `[span.0, span.1]`, computing the 3 extra 7th-order dense stages only on
    /// accepted steps that cover an interior observation time.
    pub fn solve_observed(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &Options,
        times: &[f64],
    ) -> Result<Dop853Solution, ExplicitSolveError> {
        if times.is_empty()
            || times
                .iter()
                .any(|&t| !t.is_finite() || t < span.0 || t > span.1)
            || times.windows(2).any(|w| w[0] >= w[1])
        {
            return Err(ExplicitSolveError::InvalidInput(
                "observation times must be strictly increasing within span".into(),
            ));
        }
        Self::solve_inner(problem, span, y0, options, Some(times))
    }

    /// Fixed-step DOP853 integration for classical order-8 and dense-order-7 verification.
    pub fn solve_fixed_step(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        step: f64,
        dense_output: bool,
    ) -> Result<Dop853Solution, ExplicitSolveError> {
        if !step.is_finite() || step <= 0.0 {
            return Err(ExplicitSolveError::InvalidInput(
                "fixed step must be finite and positive".into(),
            ));
        }
        let options = Options {
            h0: step,
            dense_output,
            ..Default::default()
        };
        let _atol = validate_inputs(problem, span, y0, &options)?;
        let n = problem.dimension;
        let (t0, t1) = span;
        let mut counters = WorkCounters::default();
        let mut k_buf = vec![0.0_f64; 16 * n];
        let mut y_stage = vec![0.0_f64; n];
        let mut y_curr = y0.to_vec();
        let mut y_new = vec![0.0_f64; n];
        let mut dense_coeffs = vec![0.0_f64; 7 * n];
        let mut dense_segments = Vec::new();
        let mut out_t = vec![t0];
        let mut out_y = vec![y_curr.clone()];

        if let Err((_rec, failure)) =
            eval_rhs(problem, t0, &y_curr, &mut k_buf[0..n], &mut counters)
        {
            return Ok(Dop853Solution {
                t: out_t,
                y: out_y,
                success: false,
                message: failure.message.clone(),
                final_time: t0,
                final_state: y_curr,
                stop_reason: Some(Dopri5StopReason::Callback),
                callback_failure: Some(failure),
                stats: Dop853Stats {
                    schema: DOP853_STATS_SCHEMA,
                    method: "dop853",
                    options,
                    counters,
                    accepted_steps: 0,
                    rejected_steps: 0,
                    dense_extensions: 0,
                },
                dense_segments,
            });
        }

        let mut t = t0;
        let mut accepted = 0usize;
        let mut dense_extensions = 0usize;
        while t < t1 && accepted < options.max_steps {
            let h = step.min(t1 - t);
            if h <= 0.0 {
                break;
            }
            if let Err((_rec, failure)) = evaluate_rk_stages(
                problem,
                t,
                h,
                &y_curr,
                &mut k_buf,
                &mut y_stage,
                &mut y_new,
                &mut counters,
            ) {
                return Ok(Dop853Solution {
                    t: out_t,
                    y: out_y,
                    success: false,
                    message: failure.message.clone(),
                    final_time: t,
                    final_state: y_curr,
                    stop_reason: Some(Dopri5StopReason::Callback),
                    callback_failure: Some(failure),
                    stats: Dop853Stats {
                        schema: DOP853_STATS_SCHEMA,
                        method: "dop853",
                        options,
                        counters,
                        accepted_steps: accepted,
                        rejected_steps: 0,
                        dense_extensions,
                    },
                    dense_segments,
                });
            }
            let t_next = if (t1 - (t + h)).abs() <= 1e-14 * (t1 - t0).max(1.0) {
                t1
            } else {
                t + h
            };
            if dense_output {
                if let Err((_rec, failure)) = build_dense_coeffs(
                    problem,
                    t,
                    t_next - t,
                    &y_curr,
                    &y_new,
                    &mut k_buf,
                    &mut y_stage,
                    &mut dense_coeffs,
                    &mut counters,
                ) {
                    return Ok(Dop853Solution {
                        t: out_t,
                        y: out_y,
                        success: false,
                        message: failure.message.clone(),
                        final_time: t,
                        final_state: y_curr,
                        stop_reason: Some(Dopri5StopReason::Callback),
                        callback_failure: Some(failure),
                        stats: Dop853Stats {
                            schema: DOP853_STATS_SCHEMA,
                            method: "dop853",
                            options,
                            counters,
                            accepted_steps: accepted,
                            rejected_steps: 0,
                            dense_extensions,
                        },
                        dense_segments,
                    });
                }
                dense_extensions += 1;
                dense_segments.push(Dop853DenseSegment {
                    t_old: t,
                    t_new: t_next,
                    y_old: y_curr.clone(),
                    coeffs: dense_coeffs.clone(),
                });
            }
            k_buf.copy_within(12 * n..13 * n, 0);
            y_curr.copy_from_slice(&y_new);
            t = t_next;
            accepted += 1;
            counters.accepted_steps += 1;
            out_t.push(t);
            out_y.push(y_curr.clone());
        }

        let success = t >= t1;
        Ok(Dop853Solution {
            t: out_t,
            y: out_y,
            success,
            message: if success {
                "DOP853 fixed-step integration succeeded".into()
            } else {
                "DOP853 reached max_steps".into()
            },
            final_time: t,
            final_state: y_curr,
            stop_reason: (!success).then_some(Dopri5StopReason::AttemptBudget),
            callback_failure: None,
            stats: Dop853Stats {
                schema: DOP853_STATS_SCHEMA,
                method: "dop853",
                options,
                counters,
                accepted_steps: accepted,
                rejected_steps: 0,
                dense_extensions,
            },
            dense_segments,
        })
    }

    fn solve_inner(
        problem: &Problem,
        span: (f64, f64),
        y0: &[f64],
        options: &Options,
        observed_times: Option<&[f64]>,
    ) -> Result<Dop853Solution, ExplicitSolveError> {
        let atol = validate_inputs(problem, span, y0, options)?;
        let n = problem.dimension;
        let (t0, t1) = span;
        let h_max = t1 - t0;
        let h_min_floor = 0.0_f64;

        let mut counters = WorkCounters::default();
        let mut k_buf = vec![0.0_f64; 16 * n];
        let mut y_stage = vec![0.0_f64; n];
        let mut y_curr = y0.to_vec();
        let mut y_new = vec![0.0_f64; n];
        let mut dense_coeffs = vec![0.0_f64; 7 * n];
        let mut dense_eval = vec![0.0_f64; n];
        let mut dense_segments = Vec::new();

        let mut out_t = Vec::new();
        let mut out_y = Vec::new();
        let mut obs_idx = 0usize;
        if let Some(times) = observed_times {
            while obs_idx < times.len() && times[obs_idx] == t0 {
                out_t.push(t0);
                out_y.push(y_curr.clone());
                obs_idx += 1;
            }
        } else {
            out_t.push(t0);
            out_y.push(y_curr.clone());
        }

        if let Err((_rec, failure)) =
            eval_rhs(problem, t0, &y_curr, &mut k_buf[0..n], &mut counters)
        {
            return Ok(Dop853Solution {
                t: out_t,
                y: out_y,
                success: false,
                message: failure.message.clone(),
                final_time: t0,
                final_state: y_curr,
                stop_reason: Some(Dopri5StopReason::Callback),
                callback_failure: Some(failure),
                stats: Dop853Stats {
                    schema: DOP853_STATS_SCHEMA,
                    method: "dop853",
                    options: options.clone(),
                    counters,
                    accepted_steps: 0,
                    rejected_steps: 0,
                    dense_extensions: 0,
                },
                dense_segments,
            });
        }

        let mut h = if options.h0 > 0.0 {
            options.h0.min(t1 - t0).min(h_max)
        } else {
            let mut f1 = vec![0.0_f64; n];
            select_initial_step(
                problem,
                t0,
                t1,
                &y_curr,
                &k_buf[0..n],
                options.rtol,
                &atol,
                h_max,
                &mut y_stage,
                &mut f1,
                &mut counters,
            )
        };

        let mut t = t0;
        let mut accepted = 0usize;
        let mut rejected = 0usize;
        let mut dense_extensions = 0usize;
        let mut last_rejected = false;
        let mut stop_reason: Option<Dopri5StopReason> = None;
        let mut callback_failure: Option<ExplicitCallbackFailure> = None;
        let mut message = String::from("DOP853 integration succeeded");
        let max_attempts = options.max_steps.saturating_mul(10).max(options.max_steps);

        while t < t1 {
            if accepted >= options.max_steps || accepted + rejected >= max_attempts {
                stop_reason = Some(Dopri5StopReason::AttemptBudget);
                message = "DOP853 reached max_steps".into();
                break;
            }
            let min_step = h_min_floor.max(16.0 * f64::EPSILON * t.abs().max(t1.abs()).max(1.0));
            let remaining = t1 - t;
            let h_step = if h >= remaining || remaining - h <= 1e-13 * remaining.max(1.0) {
                remaining
            } else {
                h.min(h_max)
            };
            if h_step < min_step && h_step < remaining {
                stop_reason = Some(Dopri5StopReason::StepUnderflow);
                message = "DOP853 step size underflow".into();
                break;
            }

            match evaluate_rk_stages(
                problem,
                t,
                h_step,
                &y_curr,
                &mut k_buf,
                &mut y_stage,
                &mut y_new,
                &mut counters,
            ) {
                Ok(()) => {}
                Err((true, _)) => {
                    rejected += 1;
                    counters.rejected_steps += 1;
                    h = (0.5 * h_step).max(min_step);
                    last_rejected = true;
                    continue;
                }
                Err((false, failure)) => {
                    stop_reason = Some(Dopri5StopReason::Callback);
                    message = failure.message.clone();
                    callback_failure = Some(failure);
                    break;
                }
            }

            let err = estimate_error_norm(&y_curr, &y_new, &k_buf, h_step, options.rtol, &atol);
            if !err.is_finite() {
                rejected += 1;
                counters.rejected_steps += 1;
                h = 0.25 * h_step;
                last_rejected = true;
                continue;
            }

            if err <= 1.0 {
                let t_next = if (t1 - (t + h_step)).abs() <= 1e-14 * (t1 - t0).max(1.0) {
                    t1
                } else {
                    t + h_step
                };
                let needs_obs_interp = observed_times
                    .is_some_and(|times| obs_idx < times.len() && times[obs_idx] < t_next);
                if options.dense_output || needs_obs_interp {
                    match build_dense_coeffs(
                        problem,
                        t,
                        t_next - t,
                        &y_curr,
                        &y_new,
                        &mut k_buf,
                        &mut y_stage,
                        &mut dense_coeffs,
                        &mut counters,
                    ) {
                        Ok(()) => {
                            dense_extensions += 1;
                        }
                        Err((_rec, failure)) => {
                            stop_reason = Some(Dopri5StopReason::Callback);
                            message = failure.message.clone();
                            callback_failure = Some(failure);
                            break;
                        }
                    }
                    let seg = Dop853DenseSegment {
                        t_old: t,
                        t_new: t_next,
                        y_old: y_curr.clone(),
                        coeffs: dense_coeffs.clone(),
                    };
                    if let Some(times) = observed_times {
                        while obs_idx < times.len() && times[obs_idx] <= t_next {
                            let ti = times[obs_idx];
                            if ti == t_next {
                                out_t.push(ti);
                                out_y.push(y_new.clone());
                            } else {
                                seg.evaluate_into(ti, &mut dense_eval);
                                out_t.push(ti);
                                out_y.push(dense_eval.clone());
                            }
                            obs_idx += 1;
                        }
                    }
                    if options.dense_output {
                        dense_segments.push(seg);
                    }
                } else if let Some(times) = observed_times {
                    while obs_idx < times.len() && times[obs_idx] <= t_next {
                        out_t.push(times[obs_idx]);
                        out_y.push(y_new.clone());
                        obs_idx += 1;
                    }
                }

                k_buf.copy_within(12 * n..13 * n, 0);
                y_curr.copy_from_slice(&y_new);
                t = t_next;
                accepted += 1;
                counters.accepted_steps += 1;
                if observed_times.is_none() && options.dense_output {
                    out_t.push(t);
                    out_y.push(y_curr.clone());
                }

                let fac = if err == 0.0 {
                    6.0
                } else {
                    (0.9 * err.powf(-0.125)).clamp(0.333, 6.0)
                };
                let fac = if last_rejected { fac.min(1.0) } else { fac };
                h = (h_step * fac).min(h_max);
                last_rejected = false;
            } else {
                rejected += 1;
                counters.rejected_steps += 1;
                let fac = (0.9 * err.powf(-0.125)).clamp(0.2, 0.9);
                h = h_step * fac;
                last_rejected = true;
            }
        }

        let success = stop_reason.is_none() && t >= t1;
        if observed_times.is_none() && !options.dense_output && out_t.last().copied() != Some(t) {
            out_t.push(t);
            out_y.push(y_curr.clone());
        }

        Ok(Dop853Solution {
            t: out_t,
            y: out_y,
            success,
            message,
            final_time: t,
            final_state: y_curr,
            stop_reason,
            callback_failure,
            stats: Dop853Stats {
                schema: DOP853_STATS_SCHEMA,
                method: "dop853",
                options: options.clone(),
                counters,
                accepted_steps: accepted,
                rejected_steps: rejected,
                dense_extensions,
            },
            dense_segments,
        })
    }
}
