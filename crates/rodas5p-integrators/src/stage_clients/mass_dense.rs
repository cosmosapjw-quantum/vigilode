//! Dense mass-matrix stage client (referee loop 2026-12-07, node RL-C2).
//!
//! [`MassDenseLuClient`] runs the protected fast RODAS5P client driver on
//! `M y' = f(t, y)` with a constant, possibly singular mass matrix `M`. The
//! client owns `J`, the stage matrix `W = M/(h gamma) - J` and its LU, and it
//! reports `M` to the driver through [`StageLinearSystem::stage_mass`]. With
//! that report the driver forms the mass-form stage right-hand side
//!
//! ```text
//! W u_i = f(t + c_i h, y + sum_j a_ij u_j) + M sum_j (c_ij / h) u_j + h gamma_i f_t
//! ```
//!
//! (Hairer and Wanner, *Solving ODEs II*, IV.7, eq. (7.25) in the
//! transformed variables of the fast driver) and the W-filtered interior
//! estimate with the defect `(h/2) (M P'(t_m) - f(P(t_m)))`. The stage
//! equations, the embedded estimate and the interior estimate are those of
//! the sequential mass route (`sequential.rs`, `dense_output_v2.rs`); only
//! the driver, its storage and its order of floating-point operations
//! differ, so the two routes agree to rounding per step, not bit for bit.
//!
//! The problem passed to the driver keeps `mass_matrix = None`: the driver's
//! own run validation refuses a problem-level mass, and this client is the
//! single owner of `M`. A client that returns `None` from `stage_mass`
//! (every other client) keeps the identity-mass arithmetic bit for bit.
//!
//! A diagonal `M` is stored as its diagonal and applied entry by entry in the
//! driver's own summation order; without safety intervention the identity run is bit
//! for bit the run of [`crate::stage_clients::DenseLuStageClient`] in
//! [`crate::stage_clients::DenseLuMode::InPlace`].
//!
//! Scope: a dense Jacobian provider ([`OdeProblem::dense_jacobian_into`]),
//! index at most one (the pencil `M/(h gamma) - J` must be nonsingular for the
//! steps taken), consistent initial values. Allocation: every buffer —
//! including the `faer` LU matrix, permutation vectors, aligned RHS buffer,
//! and factorization/solve scratch for orders above
//! [`RODAS5P_FAST_SMALL_LU_MAX`] — is allocated in [`MassDenseLuClient::new`],
//! so [`StageLinearSystem::factor`] and [`StageLinearSystem::solve_in_place`]
//! perform zero heap allocations for every order `n`.

use faer::dyn_stack::{MemBuffer, MemStack};
use faer::linalg::lu::partial_pivoting::{factor as faer_lu_factor, solve as faer_lu_solve};
use faer::perm::PermRef;
use faer::{Conj, Mat, Par};
use rodas5p_core::{CoreError, CoreResult, DenseMatrix, WorkCounters};
use serde::Serialize;

use crate::{OdeProblem, RODAS5P_FAST_SMALL_LU_MAX, StageLinearSystem, lu_research};

/// Identifier of the mass-form dense stage client in run records.
pub const MASS_DENSE_LU_CLIENT_ID: &str = "mass-dense-lu-v1";

/// Machine unit roundoff `u = 2^-53` for IEEE-754 binary64.
const U_MACH: f64 = f64::EPSILON * 0.5;
/// Minimum binary exponent (`-969 = -1022 + 53`) for safe unscaled arithmetic so that
/// multiplying by `u_mach` stays normal and reciprocals stay finite/normal.
const MIN_SAFE_EXP: i32 = -969;
/// `2^-969` exact normal IEEE-754 binary64 threshold.
const MIN_SAFE_SCALE: f64 = f64::from_bits(0x0360_0000_0000_0000);
/// Componentwise backward-error safety multiplier (`eta_i <= 1024 * (n + 1) * u_mach`).
const RESIDUAL_TOL_FACTOR: f64 = 1024.0;
/// Maximum allowed ratio of pivot-normalized row rounding uncertainty to the local WRMS scale.
const CANCELLATION_TOL: f64 = 0.25;
/// Strict normal floor `2 * f64::MIN_POSITIVE = 2^-1021` for the exponent-free
/// cancellation fast path so that no product can undergo subnormal-to-normal
/// round-up at `2^-1022` and disagree with `frexp_pos`-normalized products.
const NORMAL_FAST_FLOOR: f64 = 2.0 * f64::MIN_POSITIVE;

/// Arithmetic safety policy for [`MassDenseLuClient`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MassSafetyMode {
    /// Candidate A default safety defense: detects finite-but-lossy subnormal/range,
    /// multiplier-loss, stage-RHS quantization, componentwise residual, and within-row
    /// cancellation hazards while keeping valid normal steps bit-identical and zero-alloc.
    #[default]
    SafeDefault,
    /// Legacy guard mode (non-finite and exact zero-pivot checks only), retained solely
    /// for controlled A/B research diagnostics.
    LegacyGuard,
}

/// Typed cause of an arithmetic safety refusal in [`MassDenseLuClient`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MassArithmeticDefectKind {
    /// Jacobian evaluation produced a NaN or infinite entry.
    NonFiniteJacobian,
    /// Shift `inv_h_gamma = 1 / (h * gamma)` is zero or non-finite.
    NonFiniteShift,
    /// A nonzero mass entry has magnitude below `2^-969` (subnormal or quantization cliff).
    MassEntryUnderflow,
    /// `M_ij / (h * gamma)` overflowed binary64.
    MassShiftOverflow,
    /// Nonzero `M_ij / (h * gamma)` underflowed below `2^-969`.
    MassShiftUnderflow,
    /// Pencil assembly `W = M / (h * gamma) - J` produced NaN/Inf.
    AssemblyNonFinite,
    /// An entire row of assembled `W` is identically zero.
    ZeroPencilRow,
    /// Row infinity-norm of `W` is below `2^-969`.
    RowScaleUnderflow,
    /// Complete cancellation in pencil row assembly (`max_j |W_ij| <= 4 * u_mach * max_op`).
    PencilRowCancellation,
    /// LU pivot is zero, non-finite, or below `2^-969`.
    ZeroOrUnderflowPivot,
    /// Elimination multiplier underflowed to zero or lost precision in subnormal rounding.
    EliminationMultiplierLoss,
    /// LU elimination produced a NaN or infinite entry.
    EliminationNonFinite,
    /// `|U_kk| * step_scale_k < 2^-969`, risking subnormal stage-RHS quantization.
    StageRhsQuantizationRisk,
    /// Right-hand side passed to `solve_in_place` contains NaN or Inf.
    RhsNonFinite,
    /// Back-substitution produced a NaN or infinite solution entry.
    SolveNonFinite,
    /// Componentwise backward error `eta_i` exceeded `1024 * (n + 1) * u_mach`.
    ComponentwiseResidualExceeded,
    /// Within-row extreme-ratio cancellation in `W x` exceeded local WRMS tolerance.
    WithinRowCancellationLoss,
    /// Stage or auxiliary RHS additive cancellation exceeded local WRMS tolerance.
    StageRhsCancellationLoss,
}

/// Diagnostic payload describing the most recent arithmetic safety refusal.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct MassArithmeticDefect {
    /// Typed defect category.
    pub kind: MassArithmeticDefectKind,
    /// Original row index involved, if applicable.
    pub row: Option<usize>,
    /// Column or component index involved, if applicable.
    pub col: Option<usize>,
    /// Observed diagnostic metric (e.g. `eta_i`, pivot magnitude, or uncertainty ratio).
    pub metric: f64,
    /// Threshold against which `metric` was compared.
    pub threshold: f64,
}

#[inline]
fn frexp_pos(x: f64) -> (f64, i32) {
    debug_assert!(x > 0.0 && x.is_finite());
    let bits = x.to_bits();
    let exp_bits = ((bits >> 52) & 0x7ff) as i32;
    if exp_bits != 0 {
        let mant = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | (1023u64 << 52));
        (mant, exp_bits - 1023)
    } else {
        let norm = x * f64::from_bits((1023u64 + 54) << 52);
        let nbits = norm.to_bits();
        let nexp = ((nbits >> 52) & 0x7ff) as i32;
        let mant = f64::from_bits((nbits & 0x000f_ffff_ffff_ffff) | (1023u64 << 52));
        (mant, nexp - 1023 - 54)
    }
}

/// Branchless FP-SIMD finiteness check: returns `true` iff every entry of `xs`
/// is finite (neither `NaN` nor `±Inf`).
///
/// Exact in IEEE-754 binary64: for any finite `x` (including `±0.0`, subnormals,
/// and `±f64::MAX`), `x * 0.0 == ±0.0`; for `±Inf` or `NaN`, `x * 0.0` is `NaN`,
/// which propagates through addition so `acc == 0.0` is `false`. Stays 100% in
/// SSE2/AVX2 FP registers with zero FP-to-integer domain crossings and zero
/// `clippy::eq_op` warnings.
#[inline]
pub(crate) fn slice_all_finite_simd(xs: &[f64]) -> bool {
    let mut a0 = 0.0_f64;
    let mut a1 = 0.0_f64;
    let mut a2 = 0.0_f64;
    let mut a3 = 0.0_f64;
    let chunks = xs.chunks_exact(4);
    let rem = chunks.remainder();
    for c in chunks {
        a0 += c[0] * 0.0;
        a1 += c[1] * 0.0;
        a2 += c[2] * 0.0;
        a3 += c[3] * 0.0;
    }
    let mut acc = (a0 + a1) + (a2 + a3);
    for &v in rem {
        acc += v * 0.0;
    }
    acc == 0.0
}

/// Fused copy + branchless 4-lane FP-SIMD finiteness check: copies `src` into `dst`
/// and returns `true` iff every entry of `src` is finite.
#[inline]
fn copy_and_check_finite_simd(dst: &mut [f64], src: &[f64]) -> bool {
    debug_assert_eq!(dst.len(), src.len());
    let mut a0 = 0.0_f64;
    let mut a1 = 0.0_f64;
    let mut a2 = 0.0_f64;
    let mut a3 = 0.0_f64;
    let mut dc = dst.chunks_exact_mut(4);
    let mut sc = src.chunks_exact(4);
    for (d, s) in (&mut dc).zip(&mut sc) {
        let v0 = s[0];
        let v1 = s[1];
        let v2 = s[2];
        let v3 = s[3];
        d[0] = v0;
        d[1] = v1;
        d[2] = v2;
        d[3] = v3;
        a0 += v0 * 0.0;
        a1 += v1 * 0.0;
        a2 += v2 * 0.0;
        a3 += v3 * 0.0;
    }
    let mut acc = (a0 + a1) + (a2 + a3);
    for (d, &v) in dc.into_remainder().iter_mut().zip(sc.remainder().iter()) {
        *d = v;
        acc += v * 0.0;
    }
    acc == 0.0
}

#[cold]
#[inline(never)]
fn find_first_nonfinite(xs: &[f64]) -> Option<(usize, f64)> {
    xs.iter()
        .enumerate()
        .find(|(_, v)| !v.is_finite())
        .map(|(idx, &val)| (idx, val))
}

#[cold]
#[inline(never)]
fn col_nonfinite_defect(
    col: &[f64],
    j: usize,
    kind: MassArithmeticDefectKind,
    perm_forward: Option<&[usize]>,
) -> MassArithmeticDefect {
    let (i, val) = find_first_nonfinite(col).expect("nonfinite entry guaranteed by SIMD check");
    let row = perm_forward.map_or(i, |p| p[i]);
    MassArithmeticDefect {
        kind,
        row: Some(row),
        col: Some(j),
        metric: val,
        threshold: f64::MAX,
    }
}

#[inline]
fn normal_pow2(exp: i32) -> f64 {
    debug_assert!((-1022..=1023).contains(&exp));
    f64::from_bits(((exp + 1023) as u64) << 52)
}

/// Compare `u_mach * (bound_mant * 2^bound_exp) / u_kk` against `tol * eff_scale`.
/// Returns `Some(ratio_to_eff_scale)` if the uncertainty exceeds `tol * eff_scale`.
fn cancellation_exceeds(
    bound_mant: f64,
    bound_exp: i32,
    u_kk: f64,
    eff_mant: f64,
    eff_exp: i32,
    tol: f64,
) -> Option<f64> {
    if bound_mant == 0.0 {
        return None;
    }
    if !(bound_mant.is_finite() && u_kk > 0.0 && u_kk.is_finite()) {
        return Some(f64::INFINITY);
    }
    if eff_mant == 0.0 {
        return Some(f64::INFINITY);
    }
    let (bm, be_off) = frexp_pos(bound_mant);
    let (um, ue) = frexp_pos(u_kk);
    let (tm, te) = frexp_pos(tol);
    let lhs_exp = bound_exp + be_off - 53;
    let rhs_exp = ue + eff_exp + te;
    let diff = lhs_exp - rhs_exp;
    let rhs_mant = um * eff_mant * tm; // in [1, 8)
    if diff >= 4 {
        let ratio = if diff + te > 900 {
            f64::INFINITY
        } else {
            (bm * normal_pow2((diff + te).clamp(-1022, 1022))) / (um * eff_mant)
        };
        return Some(ratio);
    }
    if diff <= -4 {
        return None;
    }
    let lhs_scaled = bm * normal_pow2(diff);
    if lhs_scaled > rhs_mant {
        let ratio = (lhs_scaled / rhs_mant) * tol;
        Some(ratio)
    } else {
        None
    }
}

/// Row denominator returned by [`row_componentwise_residual_fast`]: stays a raw
/// finite `f64` on the normal fast path (zero `frexp_pos` calls) and switches to
/// `(mant, exp)` only on the cold overflow/underflow exponent-split path.
#[derive(Clone, Copy)]
enum RowDenom {
    Normal(f64),
    Scaled { mant: f64, exp: i32 },
}

/// Exact IEEE-754 normal-range fast check equivalent to
/// `cancellation_exceeds(bound, u_kk, eff, CANCELLATION_TOL).is_none()`.
///
/// With `CANCELLATION_TOL = 0.25 = 2^-2` and `U_MACH = 2^-53`, `scale_pow2` is
/// `4 * U_MACH = 2^-51` for `den_comp` and `16 * U_MACH = 2^-49` for
/// `rhs_abs_bound_quarter`. Whenever `rhs_prod = u_kk * eff` and
/// `lhs = scale_pow2 * bound` are finite and `>= 2 * f64::MIN_POSITIVE`, every
/// multiplication occurs strictly inside IEEE-754 normal range, so `lhs <= rhs_prod`
/// holds if and only if `cancellation_exceeds` returns `None`. Every boundary,
/// subnormal, non-finite, or exceeding case returns `false` and falls through to
/// the exact unchanged `effective_scale_frexp` + `cancellation_exceeds` path.
#[inline]
fn normal_cancellation_passes(
    bound: f64,
    scale_pow2: f64,
    rhs_prod: f64,
    rhs_prod_ok: bool,
) -> bool {
    if bound == 0.0 {
        return true;
    }
    if !(rhs_prod_ok && bound.is_finite()) {
        return false;
    }
    let lhs = scale_pow2 * bound;
    lhs >= NORMAL_FAST_FLOOR && lhs <= rhs_prod
}

/// Componentwise backward-error fast check with a cold row-local exponent fallback.
/// An unrelated large solution component must not mask a residual in this row.
/// Returns `(None, denom)` ONLY when the normal fast path proves
/// `eta <= 0.5 * eta_tol < eta_tol` without performing an `f64` division (zero
/// threshold weakening); every row above `0.5 * eta_tol` or outside normal range
/// returns `Some(eta)` for the exact unchanged `eta > eta_tol` gate.
/// Caller guarantees all entries of `w_row`, `x`, and `bi` are finite.
/// Minimum positive `rhs_abs_bound_quarter` value `2^-972` so that
/// `16 * U_MACH * bq = 2^-49 * bq >= 2^-1021 = NORMAL_FAST_FLOOR`.
const MIN_BQ_NORMAL: f64 = f64::from_bits(((1023 - 972) as u64) << 52);
/// Exact power-of-two multiplier `1 / (4 * U_MACH) = 2^51`.
const INV_FOUR_U_MACH: f64 = f64::from_bits(((1023 + 51) as u64) << 52);
/// Exact power-of-two multiplier `1 / (16 * U_MACH) = 2^49`.
const INV_SIXTEEN_U_MACH: f64 = f64::from_bits(((1023 + 49) as u64) << 52);

#[inline]
fn dot_and_abs_sum(w_row: &[f64], x: &[f64]) -> (f64, f64) {
    match w_row.len() {
        3 => {
            let p0 = w_row[0] * x[0];
            let p1 = w_row[1] * x[1];
            let p2 = w_row[2] * x[2];
            (
                ((0.0_f64 + p0) + p1) + p2,
                ((0.0_f64 + p0.abs()) + p1.abs()) + p2.abs(),
            )
        }
        2 => {
            let p0 = w_row[0] * x[0];
            let p1 = w_row[1] * x[1];
            ((0.0_f64 + p0) + p1, (0.0_f64 + p0.abs()) + p1.abs())
        }
        1 => {
            let p0 = w_row[0] * x[0];
            (0.0_f64 + p0, 0.0_f64 + p0.abs())
        }
        _ => {
            let mut sum = 0.0_f64;
            let mut abs_sum = 0.0_f64;
            for (&w_ij, &x_j) in w_row.iter().zip(x.iter()) {
                let p = w_ij * x_j;
                sum += p;
                abs_sum += p.abs();
            }
            (sum, abs_sum)
        }
    }
}

/// 4-way vectorized `(sum_j w_j x_j, sum_j |w_j x_j|)` used strictly on the `0.5 * eta_tol`
/// fast post-solve gate (`RESIDUAL_TOL_FACTOR = 1024.0`, so `|sum4 - sum_seq| <= 2*(n-1)*u*abs_sum
/// <= (2/1024)*eta_tol*den_comp`, guaranteeing `|bi - sum_seq| <= 0.502*eta_tol*den_comp < eta_tol`).
/// Exact sequential `dot_and_abs_sum` remains the authority inside `check_row_slow`.
#[inline]
fn dot_and_abs_sum_fast4(w_row: &[f64], x: &[f64]) -> (f64, f64) {
    let len = w_row.len();
    if len < 4 {
        return dot_and_abs_sum(w_row, x);
    }
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let mut a0 = 0.0_f64;
    let mut a1 = 0.0_f64;
    let mut a2 = 0.0_f64;
    let mut a3 = 0.0_f64;
    let wc = w_row.chunks_exact(4);
    let xc = x.chunks_exact(4);
    let wr = wc.remainder();
    let xr = xc.remainder();
    for (w, xv) in wc.zip(xc) {
        let p0 = w[0] * xv[0];
        let p1 = w[1] * xv[1];
        let p2 = w[2] * xv[2];
        let p3 = w[3] * xv[3];
        s0 += p0;
        s1 += p1;
        s2 += p2;
        s3 += p3;
        a0 += p0.abs();
        a1 += p1.abs();
        a2 += p2.abs();
        a3 += p3.abs();
    }
    let mut sum = (s0 + s1) + (s2 + s3);
    let mut abs_sum = (a0 + a1) + (a2 + a3);
    for (&w_ij, &x_j) in wr.iter().zip(xr.iter()) {
        let p = w_ij * x_j;
        sum += p;
        abs_sum += p.abs();
    }
    (sum, abs_sum)
}

#[inline]
fn row_componentwise_residual_fast(
    w_row: &[f64],
    x: &[f64],
    bi: f64,
    fast_eta_tol: f64,
) -> (Option<f64>, RowDenom) {
    let (sum, abs_sum) = dot_and_abs_sum(w_row, x);
    let den_comp = bi.abs() + abs_sum;
    if sum.is_finite() && den_comp.is_finite() {
        if den_comp >= MIN_SAFE_SCALE {
            let res = (bi - sum).abs();
            if res <= fast_eta_tol * den_comp {
                return (None, RowDenom::Normal(den_comp));
            }
            return (Some(res / den_comp), RowDenom::Normal(den_comp));
        }
        if bi == 0.0
            && !w_row
                .iter()
                .zip(x.iter())
                .any(|(&w_ij, &x_j)| w_ij != 0.0 && x_j != 0.0)
        {
            return (None, RowDenom::Normal(0.0));
        }
    }
    let (eta, dm, de) = row_componentwise_residual_scaled(w_row, x, bi);
    (Some(eta), RowDenom::Scaled { mant: dm, exp: de })
}

/// Cold exponent-split rescaling for extreme overflow or subnormal underflow rows.
/// Truncates terms >100 binary orders below the largest term, and is an estimate,
/// not an exact accumulator or a forward-error certificate.
#[cold]
#[inline(never)]
fn row_componentwise_residual_scaled(w_row: &[f64], x: &[f64], bi: f64) -> (f64, f64, i32) {
    let mut e_max = i32::MIN;
    if bi != 0.0 {
        let (_, eb) = frexp_pos(bi.abs());
        e_max = e_max.max(eb);
    }
    for (&w_ij, &x_j) in w_row.iter().zip(x.iter()) {
        if w_ij != 0.0 && x_j != 0.0 {
            let (_, ew) = frexp_pos(w_ij.abs());
            let (_, ex) = frexp_pos(x_j.abs());
            e_max = e_max.max(ew + ex);
        }
    }
    if e_max == i32::MIN {
        return (0.0, 0.0, 0);
    }
    let mut scaled_sum = 0.0_f64;
    let mut scaled_abs_sum = 0.0_f64;
    for (&w_ij, &x_j) in w_row.iter().zip(x.iter()) {
        if w_ij != 0.0 && x_j != 0.0 {
            let (mw, ew) = frexp_pos(w_ij.abs());
            let (mx, ex) = frexp_pos(x_j.abs());
            let de = (ew + ex) - e_max;
            if de >= -100 {
                let mag = (mw * mx) * normal_pow2(de);
                let signed = if (w_ij < 0.0) ^ (x_j < 0.0) {
                    -mag
                } else {
                    mag
                };
                scaled_sum += signed;
                scaled_abs_sum += mag;
            }
        }
    }
    let scaled_b = if bi != 0.0 {
        let (mb, eb) = frexp_pos(bi.abs());
        let db = eb - e_max;
        if db >= -100 {
            let mag = mb * normal_pow2(db);
            if bi < 0.0 { -mag } else { mag }
        } else {
            0.0
        }
    } else {
        0.0
    };
    let scaled_den_comp = scaled_b.abs() + scaled_abs_sum;
    let scaled_r = (scaled_b - scaled_sum).abs();
    let eta = if scaled_den_comp > 0.0 {
        scaled_r / scaled_den_comp
    } else {
        0.0
    };
    let (dm, de) = if scaled_den_comp > 0.0 {
        let (m, off) = frexp_pos(scaled_den_comp);
        (m, e_max + off)
    } else {
        (0.0, 0)
    };
    (eta, dm, de)
}

/// Overflow/underflow-safe check of Higham's Schur-complement significance condition:
/// returns `true` iff `a_abs * u_off_max > U_MACH * pivot_abs * target_row_norm`.
/// When `false`, the exact Schur-complement update to the target row is already
/// strictly below 1 ULP of that row's norm (`<= u_mach * ||W_{i,:}||_inf`), so a
/// subnormal or underflowed multiplier causes zero loss of backward stability.
fn schur_update_significant(
    a_abs: f64,
    u_off_max: f64,
    pivot_abs: f64,
    target_row_norm: f64,
) -> bool {
    if !(a_abs > 0.0 && u_off_max > 0.0) {
        return false;
    }
    if !a_abs.is_finite() || !u_off_max.is_finite() {
        return true;
    }
    if !(pivot_abs > 0.0
        && pivot_abs.is_finite()
        && target_row_norm > 0.0
        && target_row_norm.is_finite())
    {
        return true;
    }
    let (ma, ea) = frexp_pos(a_abs);
    let (mu, eu) = frexp_pos(u_off_max);
    let (mp, ep) = frexp_pos(pivot_abs);
    let (mr, er) = frexp_pos(target_row_norm);
    let lhs_exp = ea + eu;
    let rhs_exp = ep + er - 53;
    let diff = lhs_exp - rhs_exp;
    let lhs_m = ma * mu; // in [1, 4)
    let rhs_m = mp * mr; // in [1, 4)
    if diff >= 3 {
        return true;
    }
    if diff <= -3 {
        return false;
    }
    lhs_m * normal_pow2(diff) > rhs_m
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn safe_lu_eliminate_row(
    i: usize,
    k: usize,
    row: &mut [f64],
    pivot: f64,
    pivot_end: usize,
    pivot_row: &[f64],
    u_off_max_cached: &mut Option<f64>,
    perm_small: &[usize],
    w_row_norm: &[f64],
    l_start: &mut [usize],
    row_end: &mut [usize],
) -> Result<(), MassArithmeticDefect> {
    let aik = row[k];
    if aik == 0.0 {
        return Ok(());
    }
    let orig_row = perm_small[i];
    let l = aik / pivot;
    if !l.is_finite() {
        return Err(MassArithmeticDefect {
            kind: MassArithmeticDefectKind::EliminationNonFinite,
            row: Some(orig_row),
            col: Some(k),
            metric: l,
            threshold: f64::MAX,
        });
    }
    if l == 0.0 {
        let u_off_max = *u_off_max_cached.get_or_insert_with(|| {
            pivot_row[1..]
                .iter()
                .fold(0.0_f64, |acc, v| acc.max(v.abs()))
        });
        if schur_update_significant(aik.abs(), u_off_max, pivot.abs(), w_row_norm[orig_row]) {
            return Err(MassArithmeticDefect {
                kind: MassArithmeticDefectKind::EliminationMultiplierLoss,
                row: Some(orig_row),
                col: Some(k),
                metric: 0.0,
                threshold: f64::MIN_POSITIVE,
            });
        }
    } else if l.abs() < f64::MIN_POSITIVE {
        // `|l| < 2^-1022` implies `|l * pivot| < 4.0`, so reconstruction cannot overflow.
        let recon_err = (l * pivot - aik).abs();
        let limit = 4.0 * U_MACH * aik.abs();
        let u_off_max = *u_off_max_cached.get_or_insert_with(|| {
            pivot_row[1..]
                .iter()
                .fold(0.0_f64, |acc, v| acc.max(v.abs()))
        });
        if (!recon_err.is_finite() || recon_err > limit)
            && schur_update_significant(aik.abs(), u_off_max, pivot.abs(), w_row_norm[orig_row])
        {
            return Err(MassArithmeticDefect {
                kind: MassArithmeticDefectKind::EliminationMultiplierLoss,
                row: Some(orig_row),
                col: Some(k),
                metric: recon_err / aik.abs(),
                threshold: 4.0 * U_MACH,
            });
        }
    }
    row[k] = l;
    l_start[i] = l_start[i].min(k);
    for (x, r) in row[k + 1..=pivot_end].iter_mut().zip(&pivot_row[1..]) {
        *x -= l * r;
        if !x.is_finite() {
            return Err(MassArithmeticDefect {
                kind: MassArithmeticDefectKind::EliminationNonFinite,
                row: Some(perm_small[i]),
                col: Some(k),
                metric: *x,
                threshold: f64::MAX,
            });
        }
    }
    row_end[i] = row_end[i].max(pivot_end);
    Ok(())
}

/// Bit-identical partial-pivoting LU for `n <= RODAS5P_FAST_SMALL_LU_MAX` with
/// explicit Candidate A checks (non-finite, underflow pivot, multiplier loss),
/// row-permutation tracking `perm_small`, and exact induction-proven zero-skipping
/// over any leading tridiagonal prefix `0..prefix_len` (`lo_i >= i.saturating_sub(1)`).
#[allow(clippy::too_many_arguments)]
fn safe_lu_in_place(
    a: &mut [f64],
    n: usize,
    pivots: &mut [usize],
    perm_small: &mut [usize],
    row_end: &mut [usize],
    l_start: &mut [usize],
    w_row_norm: &[f64],
    prefix_len: usize,
) -> Result<(), MassArithmeticDefect> {
    for (i, slot) in perm_small.iter_mut().enumerate() {
        *slot = i;
    }
    let mut band_active = prefix_len >= 3;
    for k in 0..n {
        // Induction invariant:
        // 1. `a` passed `AssemblyNonFinite` on entry, swaps permute finite entries, and every
        //    write checks finiteness, so every entry in column `k` is provably finite.
        // 2. While `band_active` holds, every row `i in (k + 2)..prefix_len` satisfies
        //    `a[i * n + k] == ±0.0` (never swapped or modified in steps `0..k`), so strict
        //    `v > max` never selects it and `if aik == 0.0` skips it identically.
        let mut p = k;
        let mut max = a[k * n + k].abs();
        if band_active && k + 2 < prefix_len {
            let i1 = k + 1;
            let v1 = a[i1 * n + k].abs();
            if v1 > max {
                max = v1;
                p = i1;
            }
            for i in prefix_len..n {
                let v = a[i * n + k].abs();
                if v > max {
                    max = v;
                    p = i;
                }
            }
        } else {
            for i in k + 1..n {
                let v = a[i * n + k].abs();
                if v > max {
                    max = v;
                    p = i;
                }
            }
        }
        if !(max > 0.0 && max.is_finite()) || max < MIN_SAFE_SCALE {
            return Err(MassArithmeticDefect {
                kind: MassArithmeticDefectKind::ZeroOrUnderflowPivot,
                row: Some(perm_small[p]),
                col: Some(k),
                metric: max,
                threshold: MIN_SAFE_SCALE,
            });
        }
        pivots[k] = p;
        if p != k {
            let span = row_end[k].max(row_end[p]) + 1;
            for j in 0..span {
                a.swap(k * n + j, p * n + j);
            }
            row_end.swap(k, p);
            l_start.swap(k, p);
            perm_small.swap(k, p);
            if p >= prefix_len {
                band_active = false;
            }
        }
        let pivot_end = row_end[k];
        let (top, bottom) = a.split_at_mut((k + 1) * n);
        let pivot_row = &top[k * n + k..k * n + pivot_end + 1];
        let pivot = pivot_row[0];
        let mut u_off_max_cached: Option<f64> = None;
        if band_active && k + 2 < prefix_len {
            safe_lu_eliminate_row(
                k + 1,
                k,
                &mut bottom[0..n],
                pivot,
                pivot_end,
                pivot_row,
                &mut u_off_max_cached,
                perm_small,
                w_row_norm,
                l_start,
                row_end,
            )?;
            for i in prefix_len..n {
                let off = i - (k + 1);
                safe_lu_eliminate_row(
                    i,
                    k,
                    &mut bottom[off * n..(off + 1) * n],
                    pivot,
                    pivot_end,
                    pivot_row,
                    &mut u_off_max_cached,
                    perm_small,
                    w_row_norm,
                    l_start,
                    row_end,
                )?;
            }
        } else {
            for (offset, row) in bottom.chunks_exact_mut(n).enumerate() {
                safe_lu_eliminate_row(
                    k + 1 + offset,
                    k,
                    row,
                    pivot,
                    pivot_end,
                    pivot_row,
                    &mut u_off_max_cached,
                    perm_small,
                    w_row_norm,
                    l_start,
                    row_end,
                )?;
            }
        }
    }
    Ok(())
}

/// The constant mass matrix of a client's stage operator `M/(h gamma) - J`,
/// as the fast driver reads it once when the client workspace is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StageMass<'a> {
    /// `M = diag(d)`: `d` has one entry per component.
    Diagonal(&'a [f64]),
    /// Row-major dense `M` with `dimension * dimension` entries.
    Dense(&'a [f64]),
    /// Row-major banded `M` with `dimension * (lower + upper + 1)` entries:
    /// row `i`, column `j` (`i - lower <= j <= i + upper`) sits at
    /// `i * (lower + upper + 1) + (j + lower - i)`. Out-of-matrix padding entries
    /// must be finite and are ignored in matrix-vector products.
    Banded {
        /// Lower half-bandwidth of `M`.
        lower: usize,
        /// Upper half-bandwidth of `M`.
        upper: usize,
        /// Row-major band storage (`dimension * (lower + upper + 1)` entries).
        values: &'a [f64],
    },
    /// Compressed sparse column (CSC) `M` of order `dimension`, with strictly
    /// increasing row indices per column (`0 <= row < dimension`) and
    /// `col_ptr.len() == dimension + 1`.
    SparseCsc {
        /// Column pointers (`dimension + 1` entries, `col_ptr[0] == 0`).
        col_ptr: &'a [usize],
        /// Row indices (`col_ptr[dimension]` entries).
        row_idx: &'a [usize],
        /// Nonzero values aligned with `row_idx`.
        values: &'a [f64],
    },
}

/// Owned storage of a validated mass matrix.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MassStore {
    Diagonal(Vec<f64>),
    Dense(Vec<f64>),
    Banded {
        lower: usize,
        upper: usize,
        values: Vec<f64>,
    },
    SparseCsc {
        col_ptr: Vec<usize>,
        row_idx: Vec<usize>,
        values: Vec<f64>,
    },
}

impl MassStore {
    /// Copy and validate a client's mass report for order `n`.
    pub(crate) fn from_report(n: usize, report: StageMass<'_>) -> CoreResult<Self> {
        match report {
            StageMass::Diagonal(d) => {
                if d.len() != n {
                    return Err(CoreError::Dimension(format!(
                        "the diagonal stage mass has {} entries for order {n}",
                        d.len()
                    )));
                }
                if !d.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::InvalidInput(
                        "the stage mass matrix has a NaN or infinite entry".into(),
                    ));
                }
                Ok(Self::Diagonal(d.to_vec()))
            }
            StageMass::Dense(m) => {
                if n.checked_mul(n) != Some(m.len()) {
                    return Err(CoreError::Dimension(format!(
                        "the dense stage mass has {} entries for order {n}",
                        m.len()
                    )));
                }
                if !m.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::InvalidInput(
                        "the stage mass matrix has a NaN or infinite entry".into(),
                    ));
                }
                Ok(Self::Dense(m.to_vec()))
            }
            StageMass::Banded {
                lower,
                upper,
                values,
            } => {
                if n == 0 || lower >= n || upper >= n {
                    return Err(CoreError::InvalidInput(format!(
                        "the banded stage mass ({lower}, {upper}) does not lie inside order {n}"
                    )));
                }
                let expected = lower
                    .checked_add(upper)
                    .and_then(|w| w.checked_add(1))
                    .and_then(|w| n.checked_mul(w));
                if expected != Some(values.len()) {
                    return Err(CoreError::Dimension(format!(
                        "the banded stage mass has {} entries for order {n} with band ({lower}, {upper})",
                        values.len()
                    )));
                }
                if !values.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::InvalidInput(
                        "the stage mass matrix has a NaN or infinite entry".into(),
                    ));
                }
                let width = lower + upper + 1;
                let mut owned = values.to_vec();
                // Zero out-of-matrix padding so callers can accumulate whole band rows safely.
                for i in 0..n {
                    let row = &mut owned[i * width..(i + 1) * width];
                    if i < lower {
                        row[..lower - i].fill(0.0);
                    }
                    if i + upper >= n {
                        let valid_end = lower + (n - 1 - i) + 1;
                        row[valid_end..].fill(0.0);
                    }
                }
                Ok(Self::Banded {
                    lower,
                    upper,
                    values: owned,
                })
            }
            StageMass::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                if n == 0 || col_ptr.len() != n + 1 {
                    return Err(CoreError::Dimension(format!(
                        "the sparse CSC stage mass has {} col_ptr entries for order {n}",
                        col_ptr.len()
                    )));
                }
                if col_ptr[0] != 0 || col_ptr[n] != row_idx.len() || row_idx.len() != values.len() {
                    return Err(CoreError::Dimension(
                        "the sparse CSC stage mass col_ptr/row_idx/values lengths do not match"
                            .into(),
                    ));
                }
                for j in 0..n {
                    let start = col_ptr[j];
                    let end = col_ptr[j + 1];
                    if start > end || end > row_idx.len() {
                        return Err(CoreError::InvalidInput(
                            "the sparse CSC stage mass has non-monotone col_ptr".into(),
                        ));
                    }
                    let mut prev_row: Option<usize> = None;
                    for &row in &row_idx[start..end] {
                        if row >= n {
                            return Err(CoreError::Dimension(format!(
                                "the sparse CSC stage mass row index {row} is out of bounds for order {n}"
                            )));
                        }
                        if prev_row.is_some_and(|prev| row <= prev) {
                            return Err(CoreError::InvalidInput(
                                "the sparse CSC stage mass rows must be strictly increasing per column"
                                    .into(),
                            ));
                        }
                        prev_row = Some(row);
                    }
                }
                if !values.iter().all(|v| v.is_finite()) {
                    return Err(CoreError::InvalidInput(
                        "the stage mass matrix has a NaN or infinite entry".into(),
                    ));
                }
                Ok(Self::SparseCsc {
                    col_ptr: col_ptr.to_vec(),
                    row_idx: row_idx.to_vec(),
                    values: values.to_vec(),
                })
            }
        }
    }

    /// `out = M x` (zero heap allocations).
    pub(crate) fn product_into(&self, x: &[f64], out: &mut [f64]) {
        match self {
            Self::Diagonal(d) => {
                for ((o, m), v) in out.iter_mut().zip(d).zip(x) {
                    *o = m * v;
                }
            }
            Self::Dense(m) => {
                let n = x.len();
                for (o, row) in out.iter_mut().zip(m.chunks_exact(n)) {
                    *o = row.iter().zip(x).map(|(a, b)| a * b).sum();
                }
            }
            Self::Banded {
                lower,
                upper,
                values,
            } => {
                let n = x.len();
                let width = *lower + *upper + 1;
                for (i, (o, row)) in out.iter_mut().zip(values.chunks_exact(width)).enumerate() {
                    let j_start = i.saturating_sub(*lower);
                    let j_end = (i + *upper).min(n - 1);
                    let mut sum = 0.0;
                    for j in j_start..=j_end {
                        sum += row[j + *lower - i] * x[j];
                    }
                    *o = sum;
                }
            }
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                out.fill(0.0);
                for (j, &xj) in x.iter().enumerate() {
                    for pos in col_ptr[j]..col_ptr[j + 1] {
                        out[row_idx[pos]] += values[pos] * xj;
                    }
                }
            }
        }
    }

    /// `out += M x` (zero heap allocations).
    #[allow(dead_code)]
    pub(crate) fn add_product_into(&self, x: &[f64], out: &mut [f64]) {
        match self {
            Self::Diagonal(d) => {
                for ((o, m), v) in out.iter_mut().zip(d).zip(x) {
                    *o += m * v;
                }
            }
            Self::Dense(m) => {
                let n = x.len();
                for (o, row) in out.iter_mut().zip(m.chunks_exact(n)) {
                    *o += row.iter().zip(x).map(|(a, b)| a * b).sum::<f64>();
                }
            }
            Self::Banded {
                lower,
                upper,
                values,
            } => {
                let n = x.len();
                let width = *lower + *upper + 1;
                for (i, (o, row)) in out.iter_mut().zip(values.chunks_exact(width)).enumerate() {
                    let j_start = i.saturating_sub(*lower);
                    let j_end = (i + *upper).min(n - 1);
                    let mut sum = 0.0;
                    for j in j_start..=j_end {
                        sum += row[j + *lower - i] * x[j];
                    }
                    *o += sum;
                }
            }
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                for (j, &xj) in x.iter().enumerate() {
                    for pos in col_ptr[j]..col_ptr[j + 1] {
                        out[row_idx[pos]] += values[pos] * xj;
                    }
                }
            }
        }
    }

    /// `out = M x` while accumulating `bound_q[i] = 0.25 * sum_j |M_ij x_j|`
    /// (zero heap allocations, bit-identical `out`).
    pub(crate) fn product_with_abs_bound_quarter_into(
        &self,
        x: &[f64],
        out: &mut [f64],
        bound_q: &mut [f64],
    ) {
        match self {
            Self::Diagonal(d) => {
                for (((o, bq), m), v) in out.iter_mut().zip(bound_q.iter_mut()).zip(d).zip(x) {
                    let prod = m * v;
                    *o = prod;
                    *bq = 0.25 * prod.abs();
                }
            }
            Self::Dense(m) => {
                let n = x.len();
                for ((o, bq), row) in out
                    .iter_mut()
                    .zip(bound_q.iter_mut())
                    .zip(m.chunks_exact(n))
                {
                    let mut sum = 0.0;
                    let mut ab = 0.0;
                    for (a, b) in row.iter().zip(x) {
                        sum += a * b;
                        ab += (0.25 * a.abs()) * b.abs();
                    }
                    *o = sum;
                    *bq = ab;
                }
            }
            Self::Banded {
                lower,
                upper,
                values,
            } => {
                let n = x.len();
                let width = *lower + *upper + 1;
                for (i, ((o, bq), row)) in out
                    .iter_mut()
                    .zip(bound_q.iter_mut())
                    .zip(values.chunks_exact(width))
                    .enumerate()
                {
                    let j_start = i.saturating_sub(*lower);
                    let j_end = (i + *upper).min(n - 1);
                    let mut sum = 0.0;
                    let mut ab = 0.0;
                    for j in j_start..=j_end {
                        let a = row[j + *lower - i];
                        sum += a * x[j];
                        ab += (0.25 * a.abs()) * x[j].abs();
                    }
                    *o = sum;
                    *bq = ab;
                }
            }
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                out.fill(0.0);
                bound_q.fill(0.0);
                for (j, &xj) in x.iter().enumerate() {
                    let axj = xj.abs();
                    for pos in col_ptr[j]..col_ptr[j + 1] {
                        let r = row_idx[pos];
                        let a = values[pos];
                        out[r] += a * xj;
                        bound_q[r] += (0.25 * a.abs()) * axj;
                    }
                }
            }
        }
    }

    /// `out += M x` while adding `0.25 * sum_j |M_ij x_j|` to `bound_q`
    /// (zero heap allocations, bit-identical `out`).
    pub(crate) fn add_product_with_abs_bound_quarter_into(
        &self,
        x: &[f64],
        out: &mut [f64],
        bound_q: &mut [f64],
    ) {
        match self {
            Self::Diagonal(d) => {
                for (((o, bq), m), v) in out.iter_mut().zip(bound_q.iter_mut()).zip(d).zip(x) {
                    let prod = m * v;
                    *o += prod;
                    *bq += 0.25 * prod.abs();
                }
            }
            Self::Dense(m) => {
                let n = x.len();
                for ((o, bq), row) in out
                    .iter_mut()
                    .zip(bound_q.iter_mut())
                    .zip(m.chunks_exact(n))
                {
                    let mut sum = 0.0;
                    let mut ab = 0.0;
                    for (a, b) in row.iter().zip(x) {
                        sum += a * b;
                        ab += (0.25 * a.abs()) * b.abs();
                    }
                    *o += sum;
                    *bq += ab;
                }
            }
            Self::Banded {
                lower,
                upper,
                values,
            } => {
                let n = x.len();
                let width = *lower + *upper + 1;
                for (i, ((o, bq), row)) in out
                    .iter_mut()
                    .zip(bound_q.iter_mut())
                    .zip(values.chunks_exact(width))
                    .enumerate()
                {
                    let j_start = i.saturating_sub(*lower);
                    let j_end = (i + *upper).min(n - 1);
                    let mut sum = 0.0;
                    let mut ab = 0.0;
                    for j in j_start..=j_end {
                        let a = row[j + *lower - i];
                        sum += a * x[j];
                        ab += (0.25 * a.abs()) * x[j].abs();
                    }
                    *o += sum;
                    *bq += ab;
                }
            }
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                for (j, &xj) in x.iter().enumerate() {
                    let axj = xj.abs();
                    for pos in col_ptr[j]..col_ptr[j + 1] {
                        let r = row_idx[pos];
                        let a = values[pos];
                        out[r] += a * xj;
                        bound_q[r] += (0.25 * a.abs()) * axj;
                    }
                }
            }
        }
    }

    pub(crate) fn report(&self) -> StageMass<'_> {
        match self {
            Self::Diagonal(d) => StageMass::Diagonal(d),
            Self::Dense(m) => StageMass::Dense(m),
            Self::Banded {
                lower,
                upper,
                values,
            } => StageMass::Banded {
                lower: *lower,
                upper: *upper,
                values,
            },
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => StageMass::SparseCsc {
                col_ptr,
                row_idx,
                values,
            },
        }
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        match self {
            Self::Diagonal(d) => d.capacity() * std::mem::size_of::<f64>(),
            Self::Dense(m) => m.capacity() * std::mem::size_of::<f64>(),
            Self::Banded { values, .. } => values.capacity() * std::mem::size_of::<f64>(),
            Self::SparseCsc {
                col_ptr,
                row_idx,
                values,
            } => {
                col_ptr.capacity() * std::mem::size_of::<usize>()
                    + row_idx.capacity() * std::mem::size_of::<usize>()
                    + values.capacity() * std::mem::size_of::<f64>()
            }
        }
    }
}

/// Preallocated in-place partial-pivoting LU storage for `n > RODAS5P_FAST_SMALL_LU_MAX`.
/// Uses the same faer algorithm and parameters as `LuFactorization::new` /
/// `LuFactorization::solve_in_place_with_workspace` with explicit `Par::Seq`
/// (matching `DenseLuReuseStageClient` and `SparseLuStageClient`, per owner decision
/// `OQ-7(a)`), preventing `spindle::with_lock` heap allocations when downstream crates
/// enable `faer/rayon` via Cargo feature unification while staying bit-identical in the
/// `vigilode` workspace and under single-threaded execution.
struct FaerInPlaceLu {
    par: Par,
    lu: Mat<f64>,
    perm_forward: Vec<usize>,
    perm_inverse: Vec<usize>,
    factor_scratch: MemBuffer,
    rhs: Mat<f64>,
    solve_scratch: MemBuffer,
    factored: bool,
}

impl FaerInPlaceLu {
    fn new(n: usize) -> Self {
        let par = Par::Seq;
        let factor_req =
            faer_lu_factor::lu_in_place_scratch::<usize, f64>(n, n, par, Default::default());
        let solve_req = faer_lu_solve::solve_in_place_scratch::<usize, f64>(n, 1, par);
        Self {
            par,
            lu: Mat::zeros(n, n),
            perm_forward: vec![0; n],
            perm_inverse: vec![0; n],
            factor_scratch: MemBuffer::new(factor_req),
            rhs: Mat::zeros(n, 1),
            solve_scratch: MemBuffer::new(solve_req),
            factored: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble_and_factor(
        &mut self,
        n: usize,
        mass: &MassStore,
        jacobian: &DenseMatrix,
        inv_h_gamma: f64,
        safety_mode: MassSafetyMode,
        jac_metadata_valid: bool,
        j_extent: &[(usize, usize)],
        w_packed: &mut Vec<f64>,
        w_row_norm: &mut [f64],
        packed_span: &mut [(usize, usize, usize)],
        perm_packed_span: &mut [(usize, usize, usize)],
        u_diag: &mut [f64],
    ) -> Result<(), MassArithmeticDefect> {
        self.factored = false;
        let jac = jacobian.as_slice();
        const TILE: usize = 16;
        match mass {
            MassStore::Diagonal(d) => {
                // 16x16 cache-tiled transpose of -J into column-major faer storage + diagonal shift.
                let mut jj = 0;
                while jj < n {
                    let j_end = (jj + TILE).min(n);
                    let mut ii = 0;
                    while ii < n {
                        let i_end = (ii + TILE).min(n);
                        for j in jj..j_end {
                            let col = self.lu.col_as_slice_mut(j);
                            for i in ii..i_end {
                                col[i] = -jac[i * n + j];
                            }
                        }
                        ii += TILE;
                    }
                    for (j, &diag_m) in d.iter().enumerate().take(j_end).skip(jj) {
                        self.lu.col_as_slice_mut(j)[j] += diag_m * inv_h_gamma;
                    }
                    jj += TILE;
                }
            }
            MassStore::Dense(m) => {
                let mut jj = 0;
                while jj < n {
                    let j_end = (jj + TILE).min(n);
                    let mut ii = 0;
                    while ii < n {
                        let i_end = (ii + TILE).min(n);
                        for j in jj..j_end {
                            let col = self.lu.col_as_slice_mut(j);
                            for (i, slot) in col.iter_mut().enumerate().take(i_end).skip(ii) {
                                let idx = i * n + j;
                                *slot = m[idx] * inv_h_gamma - jac[idx];
                            }
                        }
                        ii += TILE;
                    }
                    jj += TILE;
                }
            }
            MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
                unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
            }
        }

        // Global finiteness check BEFORE per-row validation preserves AssemblyNonFinite
        // priority over earlier-row defects. When mass is Diagonal and linearize() already
        // proved all J entries finite, off-diagonal W_ij = -J_ij is mathematically finite,
        // so only the n diagonal entries W_ii can ever become non-finite.
        if jac_metadata_valid && matches!(mass, MassStore::Diagonal(_)) {
            for j in 0..n {
                let w_jj = self.lu[(j, j)];
                if !w_jj.is_finite() {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::AssemblyNonFinite,
                        row: Some(j),
                        col: Some(j),
                        metric: w_jj,
                        threshold: f64::MAX,
                    });
                }
            }
        } else {
            for j in 0..n {
                let col = self.lu.col_as_slice(j);
                if !slice_all_finite_simd(col) {
                    return Err(col_nonfinite_defect(
                        col,
                        j,
                        MassArithmeticDefectKind::AssemblyNonFinite,
                        None,
                    ));
                }
            }
        }

        if safety_mode == MassSafetyMode::SafeDefault {
            validate_and_pack_rows_faer(
                n,
                mass,
                jac,
                inv_h_gamma,
                &self.lu,
                jac_metadata_valid,
                j_extent,
                w_packed,
                w_row_norm,
                packed_span,
            )?;
        }

        faer_lu_factor::lu_in_place(
            self.lu.as_mut(),
            &mut self.perm_forward,
            &mut self.perm_inverse,
            self.par,
            MemStack::new(&mut self.factor_scratch),
            Default::default(),
        );

        let safe = safety_mode == MassSafetyMode::SafeDefault;
        let min_piv = if safe { MIN_SAFE_SCALE } else { 0.0 };
        let mut any_subnormal_col = 0u64;
        for j in 0..n {
            let col = self.lu.col_as_slice(j);
            if !slice_all_finite_simd(col) {
                return Err(col_nonfinite_defect(
                    col,
                    j,
                    MassArithmeticDefectKind::EliminationNonFinite,
                    Some(&self.perm_forward),
                ));
            }
            let piv = col[j].abs();
            if piv == 0.0 || (safe && piv < min_piv) {
                return Err(MassArithmeticDefect {
                    kind: MassArithmeticDefectKind::ZeroOrUnderflowPivot,
                    row: Some(self.perm_forward[j]),
                    col: Some(j),
                    metric: piv,
                    threshold: min_piv,
                });
            }
            if safe {
                u_diag[j] = piv;
                if j >= 1 {
                    for &l_ik in &col[j + 1..] {
                        let mag = l_ik.to_bits() & 0x7fff_ffff_ffff_ffff;
                        any_subnormal_col |=
                            ((mag.wrapping_sub(1)) < (0x0010_0000_0000_0000 - 1)) as u64;
                    }
                }
            }
        }

        if safe {
            for (k, &orig_row) in self.perm_forward.iter().enumerate() {
                perm_packed_span[k] = packed_span[orig_row];
            }
            // Check column-0 elimination multipliers directly against assembled W,
            // gated by Higham's Schur-complement significance condition.
            let pivot0 = self.lu[(0, 0)];
            let mut u0_off_max = 0.0_f64;
            for j in 1..n {
                u0_off_max = u0_off_max.max(self.lu[(0, j)].abs());
            }
            for i in 1..n {
                let orig_row = self.perm_forward[i];
                let (pack_off, lo, hi) = packed_span[orig_row];
                let w_i0 = if lo == 0 && hi > 0 {
                    w_packed[pack_off]
                } else {
                    0.0
                };
                if w_i0 == 0.0 {
                    continue;
                }
                let l_i0 = self.lu[(i, 0)];
                if l_i0 == 0.0 {
                    if schur_update_significant(
                        w_i0.abs(),
                        u0_off_max,
                        pivot0.abs(),
                        w_row_norm[orig_row],
                    ) {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::EliminationMultiplierLoss,
                            row: Some(orig_row),
                            col: Some(0),
                            metric: 0.0,
                            threshold: f64::MIN_POSITIVE,
                        });
                    }
                } else if l_i0.abs() < f64::MIN_POSITIVE {
                    let recon_err = (l_i0 * pivot0 - w_i0).abs();
                    let limit = 4.0 * U_MACH * w_i0.abs();
                    if (!recon_err.is_finite() || recon_err > limit)
                        && schur_update_significant(
                            w_i0.abs(),
                            u0_off_max,
                            pivot0.abs(),
                            w_row_norm[orig_row],
                        )
                    {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::EliminationMultiplierLoss,
                            row: Some(orig_row),
                            col: Some(0),
                            metric: recon_err / w_i0.abs(),
                            threshold: 4.0 * U_MACH,
                        });
                    }
                }
            }
            // For columns k >= 1, reject subnormal multipliers only when their Schur update
            // `2 * |l_ik| * max_{j>k} |U_{kj}|` can perturb target row norm above 1 ULP.
            // Normal solves skip this entire second triangle pass in O(1) via `any_subnormal_col`.
            if any_subnormal_col != 0 {
                for k in 1..n {
                    let col = self.lu.col_as_slice(k);
                    let mut sub_mask = 0u64;
                    for &l_ik in &col[k + 1..] {
                        let mag = l_ik.to_bits() & 0x7fff_ffff_ffff_ffff;
                        sub_mask |= ((mag.wrapping_sub(1)) < (0x0010_0000_0000_0000 - 1)) as u64;
                    }
                    if sub_mask == 0 {
                        continue;
                    }
                    let mut uk_off_max = 0.0_f64;
                    for j in (k + 1)..n {
                        uk_off_max = uk_off_max.max(self.lu[(k, j)].abs());
                    }
                    for (i, &l_ik) in col.iter().enumerate().skip(k + 1) {
                        if l_ik != 0.0 && l_ik.abs() < f64::MIN_POSITIVE {
                            let orig_row = self.perm_forward[i];
                            if schur_update_significant(
                                2.0 * l_ik.abs(),
                                uk_off_max,
                                1.0,
                                w_row_norm[orig_row],
                            ) {
                                return Err(MassArithmeticDefect {
                                    kind: MassArithmeticDefectKind::EliminationMultiplierLoss,
                                    row: Some(orig_row),
                                    col: Some(k),
                                    metric: l_ik.abs(),
                                    threshold: f64::MIN_POSITIVE,
                                });
                            }
                        }
                    }
                }
            }
        }

        self.factored = true;
        Ok(())
    }

    fn solve_in_place(
        &mut self,
        n: usize,
        b: &mut [f64],
        check_output_finite: bool,
    ) -> CoreResult<()> {
        if !self.factored {
            return Err(not_factored());
        }
        self.rhs.col_as_slice_mut(0).copy_from_slice(b);
        let perm = PermRef::new_checked(&self.perm_forward, &self.perm_inverse, n);
        faer_lu_solve::solve_in_place_with_conj(
            self.lu.as_ref(),
            self.lu.as_ref(),
            perm,
            Conj::No,
            self.rhs.as_mut(),
            self.par,
            MemStack::new(&mut self.solve_scratch),
        );
        b.copy_from_slice(self.rhs.col_as_slice(0));
        if !check_output_finite || slice_all_finite_simd(b) {
            Ok(())
        } else {
            Err(CoreError::LinearSolve("LU produced NaN/Inf".into()))
        }
    }

    fn factor_bits(&self, n: usize) -> Option<(Vec<u64>, Vec<usize>, Vec<usize>)> {
        if !self.factored {
            return None;
        }
        let mut bits = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                bits.push(self.lu[(i, j)].to_bits());
            }
        }
        Some((bits, self.perm_forward.clone(), self.perm_inverse.clone()))
    }
}

/// Computed for every factor before pivoting. Only exact signed zeros
/// may be skipped. Interior zeros preserve the previous accumulation order.
fn residual_extent(row: &[f64]) -> (usize, usize) {
    let Some(lo) = row.iter().position(|v| *v != 0.0) else {
        return (0, 0);
    };
    let hi = row.iter().rposition(|v| *v != 0.0).expect("nonzero entry") + 1;
    (lo, hi)
}

/// Compute exact nonzero half-open interval `(lo, hi)` of a diagonal-mass pencil row `i`
/// given the Jacobian row's nonzero interval `(j_lo, j_hi)` and assembled diagonal `w_ii`.
#[inline]
fn diagonal_pencil_extent(
    j_row: &[f64],
    i: usize,
    j_lo: usize,
    j_hi: usize,
    w_ii: f64,
) -> (usize, usize) {
    if w_ii != 0.0 {
        if j_lo < j_hi {
            (j_lo.min(i), j_hi.max(i + 1))
        } else {
            (i, i + 1)
        }
    } else if j_lo >= j_hi {
        (0, 0)
    } else {
        let lo = if j_lo == i {
            match j_row[i + 1..j_hi].iter().position(|v| *v != 0.0) {
                Some(off) => i + 1 + off,
                None => return (0, 0),
            }
        } else {
            j_lo
        };
        let hi = if j_hi == i + 1 {
            match j_row[lo..i].iter().rposition(|v| *v != 0.0) {
                Some(off) => lo + off + 1,
                None => return (0, 0),
            }
        } else {
            j_hi
        };
        if hi <= lo { (0, 0) } else { (lo, hi) }
    }
}

/// Single-pass fused finiteness + exact per-row nonzero extent scan over `jac`
/// executed inside `linearize()`.
///
/// For `n_chunks <= 64` (`n < 520`), computes `nz_bits` branchlessly across all
/// 8-wide chunks (eliminating branch mispredictions on sparse/banded zero regions)
/// and checks finiteness only on `first_nz_chunk..=last_nz_chunk` using the exact
/// bitwise necessary condition `((b0 | ... | b7) & EXP_MASK) == EXP_MASK`.
#[inline]
fn scan_jacobian_finite_and_extents(
    n: usize,
    jac: &[f64],
    j_extent: &mut [(usize, usize)],
) -> bool {
    const EXP_MASK: u64 = 0x7ff0_0000_0000_0000;
    let mut bad = 0u64;
    let n_chunks = n / 8;
    let base_rem = n_chunks * 8;
    if n_chunks <= 64 {
        for (i, row) in jac.chunks_exact(n).enumerate() {
            let chunks = row.chunks_exact(8);
            let rem = chunks.remainder();
            let mut nz_bits = 0u64;
            let mut bit = 1u64;
            for c in chunks {
                let chunk_or = (c[0].to_bits() | c[1].to_bits())
                    | (c[2].to_bits() | c[3].to_bits())
                    | (c[4].to_bits() | c[5].to_bits())
                    | (c[6].to_bits() | c[7].to_bits());
                if (chunk_or << 1) != 0 {
                    nz_bits |= bit;
                }
                bit <<= 1;
            }
            let mut rem_lo = usize::MAX;
            let mut rem_hi = 0usize;
            for (ri, &v) in rem.iter().enumerate() {
                let b = v.to_bits();
                if (b << 1) != 0 {
                    bad |= (((b >> 52) & 0x7ff) + 1) & 0x800;
                    if rem_lo == usize::MAX {
                        rem_lo = base_rem + ri;
                    }
                    rem_hi = base_rem + ri + 1;
                }
            }
            let (lo, hi) = if nz_bits != 0 {
                let first_nz_chunk = nz_bits.trailing_zeros() as usize;
                let last_nz_chunk = 63 - nz_bits.leading_zeros() as usize;
                for ci in first_nz_chunk..=last_nz_chunk {
                    let s = ci * 8;
                    let c = &row[s..s + 8];
                    let b0 = c[0].to_bits();
                    let b1 = c[1].to_bits();
                    let b2 = c[2].to_bits();
                    let b3 = c[3].to_bits();
                    let b4 = c[4].to_bits();
                    let b5 = c[5].to_bits();
                    let b6 = c[6].to_bits();
                    let b7 = c[7].to_bits();
                    if ((b0 | b1 | b2 | b3 | b4 | b5 | b6 | b7) & EXP_MASK) == EXP_MASK {
                        bad |= ((((b0 >> 52) & 0x7ff) + 1)
                            | (((b1 >> 52) & 0x7ff) + 1)
                            | (((b2 >> 52) & 0x7ff) + 1)
                            | (((b3 >> 52) & 0x7ff) + 1)
                            | (((b4 >> 52) & 0x7ff) + 1)
                            | (((b5 >> 52) & 0x7ff) + 1)
                            | (((b6 >> 52) & 0x7ff) + 1)
                            | (((b7 >> 52) & 0x7ff) + 1))
                            & 0x800;
                    }
                }
                let start = first_nz_chunk * 8;
                let lo = start
                    + row[start..start + 8]
                        .iter()
                        .position(|v| (v.to_bits() << 1) != 0)
                        .expect("nonzero chunk");
                let hi = if rem_hi > 0 {
                    rem_hi
                } else {
                    let end_start = last_nz_chunk * 8;
                    end_start
                        + row[end_start..end_start + 8]
                            .iter()
                            .rposition(|v| (v.to_bits() << 1) != 0)
                            .expect("nonzero chunk")
                        + 1
                };
                (lo, hi)
            } else if rem_hi > 0 {
                (rem_lo, rem_hi)
            } else {
                (0, 0)
            };
            j_extent[i] = (lo, hi);
        }
        return bad == 0;
    }

    for (i, row) in jac.chunks_exact(n).enumerate() {
        let mut first_nz_chunk = usize::MAX;
        let mut last_nz_chunk = 0usize;
        let chunks = row.chunks_exact(8);
        let rem = chunks.remainder();
        for (ci, c) in chunks.enumerate() {
            let b0 = c[0].to_bits();
            let b1 = c[1].to_bits();
            let b2 = c[2].to_bits();
            let b3 = c[3].to_bits();
            let b4 = c[4].to_bits();
            let b5 = c[5].to_bits();
            let b6 = c[6].to_bits();
            let b7 = c[7].to_bits();
            if ((b0 | b1 | b2 | b3 | b4 | b5 | b6 | b7) << 1) != 0 {
                bad |= ((((b0 >> 52) & 0x7ff) + 1)
                    | (((b1 >> 52) & 0x7ff) + 1)
                    | (((b2 >> 52) & 0x7ff) + 1)
                    | (((b3 >> 52) & 0x7ff) + 1)
                    | (((b4 >> 52) & 0x7ff) + 1)
                    | (((b5 >> 52) & 0x7ff) + 1)
                    | (((b6 >> 52) & 0x7ff) + 1)
                    | (((b7 >> 52) & 0x7ff) + 1))
                    & 0x800;
                if first_nz_chunk == usize::MAX {
                    first_nz_chunk = ci;
                }
                last_nz_chunk = ci;
            }
        }
        let mut rem_lo = usize::MAX;
        let mut rem_hi = 0usize;
        for (ri, &v) in rem.iter().enumerate() {
            let b = v.to_bits();
            if (b << 1) != 0 {
                bad |= (((b >> 52) & 0x7ff) + 1) & 0x800;
                if rem_lo == usize::MAX {
                    rem_lo = base_rem + ri;
                }
                rem_hi = base_rem + ri + 1;
            }
        }
        let (lo, hi) = if first_nz_chunk != usize::MAX {
            let start = first_nz_chunk * 8;
            let lo = start
                + row[start..start + 8]
                    .iter()
                    .position(|v| (v.to_bits() << 1) != 0)
                    .expect("nonzero chunk");
            let hi = if rem_hi > 0 {
                rem_hi
            } else {
                let end_start = last_nz_chunk * 8;
                end_start
                    + row[end_start..end_start + 8]
                        .iter()
                        .rposition(|v| (v.to_bits() << 1) != 0)
                        .expect("nonzero chunk")
                    + 1
            };
            (lo, hi)
        } else if rem_hi > 0 {
            (rem_lo, rem_hi)
        } else {
            (0, 0)
        };
        j_extent[i] = (lo, hi);
    }
    bad == 0
}

/// Validate mass entry range, shifted mass range, and row cancellation on row-major
/// assembled `W` (`in_place` orders `n <= RODAS5P_FAST_SMALL_LU_MAX`), packing only
/// each row's active `[lo..hi)` support contiguously into `w_packed` and fusing exact
/// tridiagonal prefix extraction (`w_sub`, `w_dia`, `w_sup`) while `w_row` is hot in L1D.
#[allow(clippy::too_many_arguments)]
fn validate_and_pack_rows_in_place(
    n: usize,
    mass: &MassStore,
    jac: &[f64],
    inv_h_gamma: f64,
    w_target: &[f64],
    jac_metadata_valid: bool,
    j_extent: &[(usize, usize)],
    w_packed: &mut Vec<f64>,
    w_row_norm: &mut [f64],
    packed_span: &mut [(usize, usize, usize)],
    row_end: &mut [usize],
    l_start: &mut [usize],
    w_sub: &mut [f64],
    w_dia: &mut [f64],
    w_sup: &mut [f64],
) -> Result<usize, MassArithmeticDefect> {
    w_packed.clear();
    let mut prefix_open = n >= 3;
    let mut prefix_len = 0usize;
    match mass {
        MassStore::Diagonal(d) => {
            for i in 0..n {
                let m_ii = d[i];
                let mut row_max_op = 0.0_f64;
                if m_ii != 0.0 {
                    if m_ii.abs() < MIN_SAFE_SCALE {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::MassEntryUnderflow,
                            row: Some(i),
                            col: Some(i),
                            metric: m_ii.abs(),
                            threshold: MIN_SAFE_SCALE,
                        });
                    }
                    let ms = m_ii * inv_h_gamma;
                    if !ms.is_finite() {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::MassShiftOverflow,
                            row: Some(i),
                            col: Some(i),
                            metric: ms,
                            threshold: f64::MAX,
                        });
                    }
                    if ms.abs() < MIN_SAFE_SCALE {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::MassShiftUnderflow,
                            row: Some(i),
                            col: Some(i),
                            metric: ms.abs(),
                            threshold: MIN_SAFE_SCALE,
                        });
                    }
                    row_max_op = row_max_op.max(ms.abs());
                }
                let j_row = &jac[i * n..(i + 1) * n];
                let w_row = &w_target[i * n..(i + 1) * n];
                let (lo, hi) = if jac_metadata_valid {
                    let (j_lo, j_hi) = j_extent[i];
                    diagonal_pencil_extent(j_row, i, j_lo, j_hi, w_row[i])
                } else {
                    residual_extent(w_row)
                };
                // For diagonal mass, `w_row[j] == -j_row[j]` bit-for-bit on every off-diagonal
                // column `j != i`, so a single pass over `w_row[lo..hi]` yields both exact
                // `row_max_w` and exact off-diagonal `row_max_op` without reading `j_row` off-diag.
                row_max_op = row_max_op.max(j_row[i].abs());
                let mut off_max = 0.0_f64;
                let row_max_w = if i >= lo && i < hi {
                    for &v in &w_row[lo..i] {
                        off_max = off_max.max(v.abs());
                    }
                    for &v in &w_row[i + 1..hi] {
                        off_max = off_max.max(v.abs());
                    }
                    off_max.max(w_row[i].abs())
                } else {
                    for &v in &w_row[lo..hi] {
                        off_max = off_max.max(v.abs());
                    }
                    off_max
                };
                row_max_op = row_max_op.max(off_max);
                if row_max_w == 0.0 {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::ZeroPencilRow,
                        row: Some(i),
                        col: None,
                        metric: 0.0,
                        threshold: MIN_SAFE_SCALE,
                    });
                }
                if row_max_w < MIN_SAFE_SCALE {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::RowScaleUnderflow,
                        row: Some(i),
                        col: None,
                        metric: row_max_w,
                        threshold: MIN_SAFE_SCALE,
                    });
                }
                if row_max_op > 0.0 && row_max_w <= 4.0 * U_MACH * row_max_op {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::PencilRowCancellation,
                        row: Some(i),
                        col: None,
                        metric: row_max_w / row_max_op,
                        threshold: 4.0 * U_MACH,
                    });
                }
                let pack_pos = w_packed.len();
                w_packed.extend_from_slice(&w_row[lo..hi]);
                packed_span[i] = (pack_pos, lo, hi);
                if prefix_open {
                    if lo >= i.saturating_sub(1) && hi <= (i + 2).min(n) {
                        w_sub[i] = if i > 0 { w_row[i - 1] } else { 0.0 };
                        w_dia[i] = w_row[i];
                        w_sup[i] = if i + 1 < n { w_row[i + 1] } else { 0.0 };
                        prefix_len = i + 1;
                    } else {
                        prefix_open = false;
                    }
                }
                row_end[i] = (hi - 1).max(i);
                l_start[i] = n;
                w_row_norm[i] = row_max_w;
            }
        }
        MassStore::Dense(m) => {
            for i in 0..n {
                let m_row = &m[i * n..(i + 1) * n];
                let j_row = &jac[i * n..(i + 1) * n];
                let w_row = &w_target[i * n..(i + 1) * n];
                let mut row_max_op = 0.0_f64;
                let mut row_max_w = 0.0_f64;
                for j in 0..n {
                    let m_ij = m_row[j];
                    if m_ij != 0.0 {
                        if m_ij.abs() < MIN_SAFE_SCALE {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::MassEntryUnderflow,
                                row: Some(i),
                                col: Some(j),
                                metric: m_ij.abs(),
                                threshold: MIN_SAFE_SCALE,
                            });
                        }
                        let ms = m_ij * inv_h_gamma;
                        if !ms.is_finite() {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::MassShiftOverflow,
                                row: Some(i),
                                col: Some(j),
                                metric: ms,
                                threshold: f64::MAX,
                            });
                        }
                        if ms.abs() < MIN_SAFE_SCALE {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::MassShiftUnderflow,
                                row: Some(i),
                                col: Some(j),
                                metric: ms.abs(),
                                threshold: MIN_SAFE_SCALE,
                            });
                        }
                        row_max_op = row_max_op.max(ms.abs());
                    }
                    row_max_op = row_max_op.max(j_row[j].abs());
                    row_max_w = row_max_w.max(w_row[j].abs());
                }
                if row_max_w == 0.0 {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::ZeroPencilRow,
                        row: Some(i),
                        col: None,
                        metric: 0.0,
                        threshold: MIN_SAFE_SCALE,
                    });
                }
                if row_max_w < MIN_SAFE_SCALE {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::RowScaleUnderflow,
                        row: Some(i),
                        col: None,
                        metric: row_max_w,
                        threshold: MIN_SAFE_SCALE,
                    });
                }
                if row_max_op > 0.0 && row_max_w <= 4.0 * U_MACH * row_max_op {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::PencilRowCancellation,
                        row: Some(i),
                        col: None,
                        metric: row_max_w / row_max_op,
                        threshold: 4.0 * U_MACH,
                    });
                }
                let (lo, hi) = residual_extent(w_row);
                let pack_pos = w_packed.len();
                w_packed.extend_from_slice(&w_row[lo..hi]);
                packed_span[i] = (pack_pos, lo, hi);
                if prefix_open {
                    if lo >= i.saturating_sub(1) && hi <= (i + 2).min(n) {
                        w_sub[i] = if i > 0 { w_row[i - 1] } else { 0.0 };
                        w_dia[i] = w_row[i];
                        w_sup[i] = if i + 1 < n { w_row[i + 1] } else { 0.0 };
                        prefix_len = i + 1;
                    } else {
                        prefix_open = false;
                    }
                }
                row_end[i] = (hi - 1).max(i);
                l_start[i] = n;
                w_row_norm[i] = row_max_w;
            }
        }
        MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
            unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
        }
    }
    Ok(prefix_len)
}

/// Validate mass entry range, shifted mass range, and row cancellation sequentially in
/// row-major order for `FaerInPlaceLu` (`n > RODAS5P_FAST_SMALL_LU_MAX`), packing only
/// each row's active `[lo..hi)` support into `w_packed` without any full `n x n`
/// column-to-row scatter copy.
#[allow(clippy::too_many_arguments)]
fn validate_and_pack_rows_faer(
    n: usize,
    mass: &MassStore,
    jac: &[f64],
    inv_h_gamma: f64,
    lu: &Mat<f64>,
    jac_metadata_valid: bool,
    j_extent: &[(usize, usize)],
    w_packed: &mut Vec<f64>,
    w_row_norm: &mut [f64],
    packed_span: &mut [(usize, usize, usize)],
) -> Result<(), MassArithmeticDefect> {
    w_packed.clear();
    match mass {
        MassStore::Diagonal(d) => {
            for i in 0..n {
                let m_ii = d[i];
                let mut row_max_op = 0.0_f64;
                if m_ii != 0.0 {
                    if m_ii.abs() < MIN_SAFE_SCALE {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::MassEntryUnderflow,
                            row: Some(i),
                            col: Some(i),
                            metric: m_ii.abs(),
                            threshold: MIN_SAFE_SCALE,
                        });
                    }
                    let ms = m_ii * inv_h_gamma;
                    if !ms.is_finite() {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::MassShiftOverflow,
                            row: Some(i),
                            col: Some(i),
                            metric: ms,
                            threshold: f64::MAX,
                        });
                    }
                    if ms.abs() < MIN_SAFE_SCALE {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::MassShiftUnderflow,
                            row: Some(i),
                            col: Some(i),
                            metric: ms.abs(),
                            threshold: MIN_SAFE_SCALE,
                        });
                    }
                    row_max_op = row_max_op.max(ms.abs());
                }
                let j_row = &jac[i * n..(i + 1) * n];
                let w_ii = lu[(i, i)];
                let (j_lo, j_hi) = if jac_metadata_valid {
                    j_extent[i]
                } else {
                    residual_extent(j_row)
                };
                let (lo, hi) = diagonal_pencil_extent(j_row, i, j_lo, j_hi, w_ii);
                row_max_op = row_max_op.max(j_row[i].abs());
                let pack_pos = w_packed.len();
                let mut off_max = 0.0_f64;
                if i >= lo && i < hi {
                    for &jv in &j_row[lo..i] {
                        w_packed.push(-jv);
                        off_max = off_max.max(jv.abs());
                    }
                    w_packed.push(w_ii);
                    for &jv in &j_row[i + 1..hi] {
                        w_packed.push(-jv);
                        off_max = off_max.max(jv.abs());
                    }
                } else {
                    for &jv in &j_row[lo..hi] {
                        w_packed.push(-jv);
                        off_max = off_max.max(jv.abs());
                    }
                }
                let row_max_w = if i >= lo && i < hi {
                    off_max.max(w_ii.abs())
                } else {
                    off_max
                };
                row_max_op = row_max_op.max(off_max);
                if row_max_w == 0.0 {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::ZeroPencilRow,
                        row: Some(i),
                        col: None,
                        metric: 0.0,
                        threshold: MIN_SAFE_SCALE,
                    });
                }
                if row_max_w < MIN_SAFE_SCALE {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::RowScaleUnderflow,
                        row: Some(i),
                        col: None,
                        metric: row_max_w,
                        threshold: MIN_SAFE_SCALE,
                    });
                }
                if row_max_op > 0.0 && row_max_w <= 4.0 * U_MACH * row_max_op {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::PencilRowCancellation,
                        row: Some(i),
                        col: None,
                        metric: row_max_w / row_max_op,
                        threshold: 4.0 * U_MACH,
                    });
                }
                packed_span[i] = (pack_pos, lo, hi);
                w_row_norm[i] = row_max_w;
            }
        }
        MassStore::Dense(m) => {
            for i in 0..n {
                let m_row = &m[i * n..(i + 1) * n];
                let j_row = &jac[i * n..(i + 1) * n];
                let mut row_max_op = 0.0_f64;
                let mut row_max_w = 0.0_f64;
                let mut lo = n;
                let mut hi = 0usize;
                for j in 0..n {
                    let m_ij = m_row[j];
                    if m_ij != 0.0 {
                        if m_ij.abs() < MIN_SAFE_SCALE {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::MassEntryUnderflow,
                                row: Some(i),
                                col: Some(j),
                                metric: m_ij.abs(),
                                threshold: MIN_SAFE_SCALE,
                            });
                        }
                        let ms = m_ij * inv_h_gamma;
                        if !ms.is_finite() {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::MassShiftOverflow,
                                row: Some(i),
                                col: Some(j),
                                metric: ms,
                                threshold: f64::MAX,
                            });
                        }
                        if ms.abs() < MIN_SAFE_SCALE {
                            return Err(MassArithmeticDefect {
                                kind: MassArithmeticDefectKind::MassShiftUnderflow,
                                row: Some(i),
                                col: Some(j),
                                metric: ms.abs(),
                                threshold: MIN_SAFE_SCALE,
                            });
                        }
                        row_max_op = row_max_op.max(ms.abs());
                    }
                    let j_ij = j_row[j];
                    row_max_op = row_max_op.max(j_ij.abs());
                    let w_ij = m_ij * inv_h_gamma - j_ij;
                    if w_ij != 0.0 {
                        if lo == n {
                            lo = j;
                        }
                        hi = j + 1;
                        row_max_w = row_max_w.max(w_ij.abs());
                    }
                }
                if row_max_w == 0.0 {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::ZeroPencilRow,
                        row: Some(i),
                        col: None,
                        metric: 0.0,
                        threshold: MIN_SAFE_SCALE,
                    });
                }
                if row_max_w < MIN_SAFE_SCALE {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::RowScaleUnderflow,
                        row: Some(i),
                        col: None,
                        metric: row_max_w,
                        threshold: MIN_SAFE_SCALE,
                    });
                }
                if row_max_op > 0.0 && row_max_w <= 4.0 * U_MACH * row_max_op {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::PencilRowCancellation,
                        row: Some(i),
                        col: None,
                        metric: row_max_w / row_max_op,
                        threshold: 4.0 * U_MACH,
                    });
                }
                let pack_pos = w_packed.len();
                for j in lo..hi {
                    w_packed.push(m_row[j] * inv_h_gamma - j_row[j]);
                }
                packed_span[i] = (pack_pos, lo, hi);
                w_row_norm[i] = row_max_w;
            }
        }
        MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
            unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
        }
    }
    Ok(())
}

/// The dense Jacobian, `W = M/(h gamma) - J` and its LU for a constant mass
/// matrix. See the module documentation.
pub struct MassDenseLuClient {
    n: usize,
    mass: MassStore,
    safety_mode: MassSafetyMode,
    /// The Jacobian at the last linearized state.
    jacobian: DenseMatrix,
    /// Row-major `W` and in-place factors for small orders (`n <= RODAS5P_FAST_SMALL_LU_MAX`).
    w: DenseMatrix,
    /// Unified index slab for in-place LU (`extents = if in_place { n } else { 0 }`):
    /// `[0..extents)` `pivots`, `[extents..2*extents)` `row_end`,
    /// `[2*extents..3*extents)` `l_start`, and (when `safe && in_place`)
    /// `[3*extents..4*extents)` `perm_small`.
    idx_slab: Vec<usize>,
    in_place: bool,
    in_place_factored: bool,
    faer_in_place: Option<FaerInPlaceLu>,
    /// Preallocated Candidate A buffers (zero hot-loop heap allocations).
    /// Active row supports `[lo..hi)` packed contiguously row-by-row for L1D locality;
    /// initialized via `Vec::with_capacity(n * n + 16)` to avoid zero-filling unused bytes.
    w_packed: Vec<f64>,
    /// Unified `10 * n` (diagonal mass) or `12 * n` (dense coupled mass) `f64` scratch slab for SafeDefault:
    /// `[0..n)` `w_row_norm`, `[n..2n)` `u_diag`, `[2n..3n)` `max_safe_den`,
    /// `[3n..4n)` `max_safe_bq`, `[4n..5n)` `step_base_scale`, `[5n..6n)` `rhs_abs_bound_quarter`,
    /// `[6n..7n)` `w_sub`, `[7n..8n)` `w_dia`, `[8n..9n)` `w_sup`, `[9n..10n)` `rhs_saved`,
    /// and for dense mass only: `[10n..11n)` cold-path `r_signed` / `delta_x`, `[11n..12n)` cold-path `r_bar` / `delta_bar`.
    f64_slab: Vec<f64>,
    /// Unified `2 * n` span slab: `[0..n)` `packed_span` (original row order, rebuilt
    /// on every factor independent of Jacobian band) and `[n..2n)` `perm_packed_span`
    /// (LU-permuted pivot order `k` for sequential post-solve reads).
    span_slab: Vec<(usize, usize, usize)>,
    // Exact per-row nonzero interval of `self.jacobian` cached by `linearize()`.
    j_extent: Vec<(usize, usize)>,
    jac_metadata_valid: bool,
    perm_is_identity: bool,
    /// Leading count `tridiag_prefix` (`0..=n`) of rows in identity-permutation order whose
    /// exact nonzero support in `W` lies within `[k.saturating_sub(1)..(k+2).min(n))`;
    /// recomputed from exact `W` on every `factor()`. Handles both pure tridiagonal matrices
    /// (`tridiag_prefix == n`) and bordered PDE-DAEs with trailing global constraint rows
    /// (`tridiag_prefix == n - 1`, etc.) without any band assumptions.
    tridiag_prefix: usize,
    all_step_eff_normal: bool,
    step_rtol: f64,
    step_scale_configured: bool,
    aux_rhs_scale: f64,
    rhs_bound_valid: bool,
    rhs_bq_all_safe_base: bool,
    thresholds_dirty: bool,
    last_defect: Option<MassArithmeticDefect>,
}

impl MassDenseLuClient {
    /// A client of order `n` for the row-major mass matrix `mass`
    /// (`n * n` finite entries; it may be singular) using [`MassSafetyMode::SafeDefault`].
    /// A matrix whose off-diagonal entries are all exactly zero is stored as its diagonal.
    pub fn new(n: usize, mass: &[f64]) -> CoreResult<Self> {
        Self::with_safety_mode(n, mass, MassSafetyMode::SafeDefault)
    }

    /// Construct a client with an explicit [`MassSafetyMode`].
    pub fn with_safety_mode(
        n: usize,
        mass: &[f64],
        safety_mode: MassSafetyMode,
    ) -> CoreResult<Self> {
        let addressable = n
            .checked_mul(n)
            .filter(|len| *len <= isize::MAX as usize / std::mem::size_of::<f64>());
        let Some(entries) = addressable.filter(|_| n > 0) else {
            return Err(CoreError::InvalidInput(format!(
                "the mass stage client needs a positive addressable order, got {n}"
            )));
        };
        if mass.len() != entries {
            return Err(CoreError::Dimension(format!(
                "the mass matrix has {} entries for order {n}",
                mass.len()
            )));
        }
        let diagonal = mass
            .iter()
            .enumerate()
            .all(|(k, v)| k / n == k % n || *v == 0.0);
        let store = if diagonal {
            if n <= RODAS5P_FAST_SMALL_LU_MAX {
                let mut diag_buf = [0.0_f64; RODAS5P_FAST_SMALL_LU_MAX];
                for (i, slot) in diag_buf[..n].iter_mut().enumerate() {
                    *slot = mass[i * n + i];
                }
                MassStore::from_report(n, StageMass::Diagonal(&diag_buf[..n]))?
            } else {
                MassStore::from_report(
                    n,
                    StageMass::Diagonal(&(0..n).map(|i| mass[i * n + i]).collect::<Vec<_>>()),
                )?
            }
        } else {
            MassStore::from_report(n, StageMass::Dense(mass))?
        };
        let in_place = n <= RODAS5P_FAST_SMALL_LU_MAX;
        let extents = if in_place { n } else { 0 };
        let safe = safety_mode == MassSafetyMode::SafeDefault;
        let slab_mult = if diagonal { 10 } else { 12 };
        let mut f64_slab = if safe {
            vec![0.0; slab_mult * n]
        } else {
            Vec::new()
        };
        if safe {
            // Initialize `max_safe_den` (`2n..3n`) and `max_safe_bq` (`3n..4n`) to `-1.0`
            // so any direct check before `refresh_safe_thresholds` enters the cold path.
            f64_slab[2 * n..4 * n].fill(-1.0);
        }
        let mut idx_slab = if in_place {
            vec![0usize; if safe { 4 * extents } else { 3 * extents }]
        } else {
            Vec::new()
        };
        if in_place {
            idx_slab[2 * extents..3 * extents].fill(n);
            if safe {
                for (i, slot) in idx_slab[3 * extents..4 * extents].iter_mut().enumerate() {
                    *slot = i;
                }
            }
        }
        Ok(Self {
            n,
            mass: store,
            safety_mode,
            jacobian: DenseMatrix::zeros(n, n),
            w: DenseMatrix::zeros(extents, extents),
            idx_slab,
            in_place,
            in_place_factored: false,
            faer_in_place: (!in_place).then(|| FaerInPlaceLu::new(n)),
            w_packed: if safe {
                Vec::with_capacity(n * n + 16)
            } else {
                Vec::new()
            },
            f64_slab,
            span_slab: if safe {
                vec![(0, 0, 0); 2 * n]
            } else {
                Vec::new()
            },
            j_extent: if safe { vec![(0, 0); n] } else { Vec::new() },
            jac_metadata_valid: false,
            perm_is_identity: false,
            tridiag_prefix: 0,
            all_step_eff_normal: false,
            step_rtol: 0.0,
            step_scale_configured: false,
            aux_rhs_scale: 1.0,
            rhs_bound_valid: false,
            rhs_bq_all_safe_base: false,
            thresholds_dirty: true,
            last_defect: None,
        })
    }

    #[inline]
    fn u_diag(&self) -> &[f64] {
        &self.f64_slab[self.n..2 * self.n]
    }

    #[inline]
    fn max_safe_den(&self) -> &[f64] {
        &self.f64_slab[2 * self.n..3 * self.n]
    }

    #[inline]
    fn max_safe_bq(&self) -> &[f64] {
        &self.f64_slab[3 * self.n..4 * self.n]
    }

    #[inline]
    fn step_base_scale(&self) -> &[f64] {
        &self.f64_slab[4 * self.n..5 * self.n]
    }

    #[inline]
    fn rhs_abs_bound_quarter(&self) -> &[f64] {
        &self.f64_slab[5 * self.n..6 * self.n]
    }

    #[inline]
    fn rhs_saved(&self) -> &[f64] {
        &self.f64_slab[9 * self.n..10 * self.n]
    }

    #[inline]
    fn pivots(&self) -> &[usize] {
        &self.idx_slab[..self.n]
    }

    #[inline]
    fn row_end(&self) -> &[usize] {
        &self.idx_slab[self.n..2 * self.n]
    }

    #[inline]
    fn l_start(&self) -> &[usize] {
        &self.idx_slab[2 * self.n..3 * self.n]
    }

    #[inline]
    fn perm_small(&self) -> &[usize] {
        &self.idx_slab[3 * self.n..4 * self.n]
    }

    #[inline]
    fn perm_packed_span(&self) -> &[(usize, usize, usize)] {
        &self.span_slab[self.n..2 * self.n]
    }

    /// Populate exact tridiagonal diagonal vectors (`w_sub`, `w_dia`, `w_sup`) for the
    /// longest leading prefix `0..tridiag_prefix` in identity-permutation order whose exact
    /// nonzero support in `W` lies within `[k.saturating_sub(1)..(k + 2).min(n))`.
    /// Recomputed from exact `W` on every `factor()`.
    #[inline]
    fn update_tridiag_exact_cache(&mut self) {
        let n = self.n;
        if !self.perm_is_identity || n < 3 {
            self.tridiag_prefix = 0;
            return;
        }
        let perm_span = &self.span_slab[n..2 * n];
        let mut prefix = 0usize;
        while prefix < n {
            let (_, lo, hi) = perm_span[prefix];
            if lo < prefix.saturating_sub(1) || hi > (prefix + 2).min(n) {
                break;
            }
            prefix += 1;
        }
        if prefix < 3 {
            self.tridiag_prefix = 0;
            return;
        }
        self.tridiag_prefix = prefix;
        let (_, w_tridiag) = self.f64_slab.split_at_mut(6 * n);
        let (w_sub, w_ds) = w_tridiag.split_at_mut(n);
        let (w_dia, w_sup) = w_ds.split_at_mut(n);
        let w_packed = self.w_packed.as_slice();
        for (k, &(pack_off, lo, hi)) in self.span_slab[n..n + prefix].iter().enumerate() {
            let row = &w_packed[pack_off..pack_off + (hi - lo)];
            w_sub[k] = if k > 0 && lo < k && k - 1 < hi {
                row[k - 1 - lo]
            } else {
                0.0
            };
            w_dia[k] = if lo <= k && k < hi { row[k - lo] } else { 0.0 };
            w_sup[k] = if k + 1 < n && lo <= k + 1 && k + 1 < hi {
                row[k + 1 - lo]
            } else {
                0.0
            };
        }
    }

    /// Active arithmetic safety policy of this client.
    pub fn safety_mode(&self) -> MassSafetyMode {
        self.safety_mode
    }

    /// Most recent arithmetic safety refusal recorded by this client, if any.
    pub fn last_defect(&self) -> Option<MassArithmeticDefect> {
        self.last_defect
    }

    /// Explicitly invalidate any stored LU factors (used by failure-safe workspace caches).
    pub fn invalidate_factors(&mut self) {
        self.in_place_factored = false;
        if let Some(faer) = self.faer_in_place.as_mut() {
            faer.factored = false;
        }
        self.tridiag_prefix = 0;
        self.rhs_bound_valid = false;
        self.rhs_bq_all_safe_base = false;
        self.aux_rhs_scale = 1.0;
        self.thresholds_dirty = true;
    }

    /// Recompute exact normal-range power-of-two unit-scale (`aux == 1.0`) thresholds
    /// `max_safe_den[k]` and `max_safe_bq[k]` lazily once per `(factor, step_scale)` pair.
    /// Auxiliary solves (`aux_rhs_scale != 1.0`) scale these unit thresholds conservatively
    /// without invalidating or recomputing them.
    #[inline]
    fn refresh_safe_thresholds(&mut self) {
        self.thresholds_dirty = false;
        self.rhs_bq_all_safe_base = false;
        if self.safety_mode != MassSafetyMode::SafeDefault {
            return;
        }
        let n = self.n;
        let factored = if self.in_place {
            self.in_place_factored
        } else {
            self.faer_in_place.as_ref().is_some_and(|f| f.factored)
        };
        if !(factored && self.step_scale_configured) {
            self.all_step_eff_normal = false;
            self.f64_slab[2 * n..4 * n].fill(-1.0);
            return;
        }
        let mut all_norm = true;
        let (_, tail) = self.f64_slab.split_at_mut(n);
        let (u_diag, tail) = tail.split_at_mut(n);
        let (max_safe_den, tail) = tail.split_at_mut(n);
        let (max_safe_bq, tail) = tail.split_at_mut(n);
        let step_base_scale = &tail[..n];
        for k in 0..n {
            let s1 = step_base_scale[k];
            let s1_ok = s1 >= NORMAL_FAST_FLOOR && s1.is_finite();
            all_norm &= s1_ok;
            let u_kk = u_diag[k];
            let prod = u_kk * s1;
            if s1_ok && prod >= NORMAL_FAST_FLOOR && prod.is_finite() {
                let d_lim = prod * INV_FOUR_U_MACH;
                let b_lim = prod * INV_SIXTEEN_U_MACH;
                max_safe_den[k] = if d_lim.is_finite() { d_lim } else { -1.0 };
                max_safe_bq[k] = if b_lim.is_finite() { b_lim } else { -1.0 };
            } else {
                max_safe_den[k] = -1.0;
                max_safe_bq[k] = -1.0;
            }
        }
        self.all_step_eff_normal = all_norm;
    }

    fn record_defect(&mut self, defect: MassArithmeticDefect, non_finite: bool) -> CoreError {
        self.last_defect = Some(defect);
        let msg = format!(
            "mass arithmetic safety refusal ({:?}, row={:?}, col={:?}, metric={:e}, threshold={:e})",
            defect.kind, defect.row, defect.col, defect.metric, defect.threshold
        );
        if non_finite {
            CoreError::NonFinite(msg)
        } else {
            CoreError::LinearSolve(msg)
        }
    }

    /// Whether the mass matrix is stored as a diagonal.
    pub fn mass_is_diagonal(&self) -> bool {
        matches!(self.mass, MassStore::Diagonal(_))
    }

    /// The Jacobian at the last linearized state (zero before the first).
    pub fn jacobian(&self) -> &DenseMatrix {
        &self.jacobian
    }

    /// Read-only snapshot of the faer `L\U` factor bits (row-major `u64` IEEE-754
    /// representation) and row permutations for `n > RODAS5P_FAST_SMALL_LU_MAX`.
    /// Returns `None` for small in-place orders or before the first factorization.
    pub fn faer_factor_bits(&self) -> Option<(Vec<u64>, Vec<usize>, Vec<usize>)> {
        if self.in_place {
            return None;
        }
        self.faer_in_place
            .as_ref()
            .and_then(|lu| lu.factor_bits(self.n))
    }
}

impl StageLinearSystem for MassDenseLuClient {
    fn dimension(&self) -> usize {
        self.n
    }

    /// The dense Jacobian at `(t, y)`; the driver has charged the build, so
    /// the count is put back to the driver's, as in the dense reference
    /// client.
    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.invalidate_factors();
        self.jac_metadata_valid = false;
        let charged_by_driver = counters.jacobian_builds;
        let built = problem.dense_jacobian_into(t, y, &mut self.jacobian, counters);
        counters.jacobian_builds = charged_by_driver;
        if let Err(err) = built {
            self.jacobian.as_mut_slice().fill(0.0);
            if self.safety_mode == MassSafetyMode::SafeDefault
                && matches!(err, CoreError::NonFinite(_))
            {
                self.last_defect = Some(MassArithmeticDefect {
                    kind: MassArithmeticDefectKind::NonFiniteJacobian,
                    row: None,
                    col: None,
                    metric: f64::NAN,
                    threshold: f64::MAX,
                });
            }
            return Err(err);
        }
        if self.safety_mode == MassSafetyMode::SafeDefault {
            let n = self.n;
            if !scan_jacobian_finite_and_extents(n, self.jacobian.as_slice(), &mut self.j_extent) {
                let (idx, val) = find_first_nonfinite(self.jacobian.as_slice())
                    .expect("nonfinite entry guaranteed by SIMD check");
                self.jacobian.as_mut_slice().fill(0.0);
                return Err(self.record_defect(
                    MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::NonFiniteJacobian,
                        row: Some(idx / n),
                        col: Some(idx % n),
                        metric: val,
                        threshold: f64::MAX,
                    },
                    true,
                ));
            }
            self.jac_metadata_valid = true;
        }
        Ok(())
    }

    /// `W = M/(h gamma) - J` and its LU. With a diagonal mass the assembly is
    /// "negate `J`, add `m_i / (h gamma)` to the diagonal", the dense
    /// reference client's order of operations.
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        let n = self.n;
        self.invalidate_factors();
        self.last_defect = None;
        counters.direct_factorizations += 1;
        if self.safety_mode == MassSafetyMode::SafeDefault
            && (!inv_h_gamma.is_finite() || inv_h_gamma == 0.0)
        {
            return Err(self.record_defect(
                MassArithmeticDefect {
                    kind: MassArithmeticDefectKind::NonFiniteShift,
                    row: None,
                    col: None,
                    metric: inv_h_gamma,
                    threshold: f64::MAX,
                },
                false,
            ));
        }

        if self.in_place {
            let target = self.w.as_mut_slice();
            match &self.mass {
                MassStore::Diagonal(d) => {
                    for (w, j) in target.iter_mut().zip(self.jacobian.as_slice()) {
                        *w = -j;
                    }
                    for (i, m) in d.iter().enumerate() {
                        target[i * n + i] += m * inv_h_gamma;
                    }
                }
                MassStore::Dense(m) => {
                    for ((w, j), mass) in target.iter_mut().zip(self.jacobian.as_slice()).zip(m) {
                        *w = mass * inv_h_gamma - j;
                    }
                }
                MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
                    unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
                }
            }
            if self.safety_mode == MassSafetyMode::SafeDefault {
                if self.jac_metadata_valid && matches!(&self.mass, MassStore::Diagonal(_)) {
                    for i in 0..n {
                        let w_ii = target[i * n + i];
                        if !w_ii.is_finite() {
                            return Err(self.record_defect(
                                MassArithmeticDefect {
                                    kind: MassArithmeticDefectKind::AssemblyNonFinite,
                                    row: Some(i),
                                    col: Some(i),
                                    metric: w_ii,
                                    threshold: f64::MAX,
                                },
                                false,
                            ));
                        }
                    }
                } else if !slice_all_finite_simd(target) {
                    let (idx, val) = find_first_nonfinite(target)
                        .expect("nonfinite entry guaranteed by SIMD check");
                    return Err(self.record_defect(
                        MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::AssemblyNonFinite,
                            row: Some(idx / n),
                            col: Some(idx % n),
                            metric: val,
                            threshold: f64::MAX,
                        },
                        false,
                    ));
                }
                let (w_row_norm, slab_rest) = self.f64_slab.split_at_mut(n);
                let (u_diag, slab_rest2) = slab_rest.split_at_mut(n);
                let (_, w_tridiag) = slab_rest2.split_at_mut(4 * n);
                let (w_sub, w_ds) = w_tridiag.split_at_mut(n);
                let (w_dia, w_sup_tail) = w_ds.split_at_mut(n);
                let w_sup = &mut w_sup_tail[..n];
                let (packed_span, perm_packed_span) = self.span_slab.split_at_mut(n);
                let (pivots, idx_rest) = self.idx_slab.split_at_mut(n);
                let (row_end, idx_rest) = idx_rest.split_at_mut(n);
                let (l_start, perm_small) = idx_rest.split_at_mut(n);
                let prefix_len = match validate_and_pack_rows_in_place(
                    n,
                    &self.mass,
                    self.jacobian.as_slice(),
                    inv_h_gamma,
                    target,
                    self.jac_metadata_valid,
                    &self.j_extent,
                    &mut self.w_packed,
                    w_row_norm,
                    packed_span,
                    row_end,
                    l_start,
                    w_sub,
                    w_dia,
                    w_sup,
                ) {
                    Ok(p) => p,
                    Err(defect) => return Err(self.record_defect(defect, false)),
                };
                if let Err(defect) = safe_lu_in_place(
                    target, n, pivots, perm_small, row_end, l_start, w_row_norm, prefix_len,
                ) {
                    return Err(self.record_defect(defect, false));
                }
                for (k, slot) in u_diag.iter_mut().enumerate() {
                    *slot = target[k * n + k].abs();
                }
                let mut id_perm = true;
                for (k, &orig_row) in perm_small.iter().enumerate() {
                    perm_packed_span[k] = packed_span[orig_row];
                    id_perm &= orig_row == k;
                }
                self.perm_is_identity = id_perm;
                self.tridiag_prefix = if id_perm && n >= 3 && prefix_len >= 3 {
                    prefix_len
                } else {
                    0
                };
            } else {
                let (pivots, idx_rest) = self.idx_slab.split_at_mut(n);
                let (row_end, l_start_tail) = idx_rest.split_at_mut(n);
                let l_start = &mut l_start_tail[..n];
                for (i, row) in target.chunks_exact(n).enumerate() {
                    let last = row.iter().rposition(|v| *v != 0.0).unwrap_or(0);
                    row_end[i] = last.max(i);
                    l_start[i] = n;
                }
                lu_research::zero_skipping(target, n, pivots, row_end, l_start)?;
            }
            if self.safety_mode == MassSafetyMode::SafeDefault && self.step_scale_configured {
                for k in 0..n {
                    let u_kk = self.u_diag()[k];
                    let s_k = self.step_base_scale()[k];
                    if u_kk > 0.0 && u_kk.is_finite() && s_k > 0.0 && s_k.is_finite() {
                        let (_, eu) = frexp_pos(u_kk);
                        let (_, es) = frexp_pos(s_k);
                        if eu + es < MIN_SAFE_EXP {
                            return Err(self.record_defect(
                                MassArithmeticDefect {
                                    kind: MassArithmeticDefectKind::StageRhsQuantizationRisk,
                                    row: Some(self.perm_small()[k]),
                                    col: Some(k),
                                    metric: (eu + es) as f64,
                                    threshold: MIN_SAFE_EXP as f64,
                                },
                                false,
                            ));
                        }
                    }
                }
            }
            self.in_place_factored = true;
            if self.safety_mode == MassSafetyMode::SafeDefault {
                self.thresholds_dirty = true;
            }
        } else if let Some(faer) = self.faer_in_place.as_mut() {
            let safe = self.safety_mode == MassSafetyMode::SafeDefault;
            let res = if safe {
                let (w_row_norm, slab_rest) = self.f64_slab.split_at_mut(n);
                let u_diag = &mut slab_rest[..n];
                let (packed_span, perm_packed_span) = self.span_slab.split_at_mut(n);
                faer.assemble_and_factor(
                    n,
                    &self.mass,
                    &self.jacobian,
                    inv_h_gamma,
                    self.safety_mode,
                    self.jac_metadata_valid,
                    &self.j_extent,
                    &mut self.w_packed,
                    w_row_norm,
                    packed_span,
                    perm_packed_span,
                    u_diag,
                )
            } else {
                faer.assemble_and_factor(
                    n,
                    &self.mass,
                    &self.jacobian,
                    inv_h_gamma,
                    self.safety_mode,
                    self.jac_metadata_valid,
                    &self.j_extent,
                    &mut self.w_packed,
                    &mut [],
                    &mut [],
                    &mut [],
                    &mut [],
                )
            };
            if let Err(defect) = res {
                return Err(self.record_defect(defect, false));
            }
            if safe {
                let mut id_perm = true;
                for (k, &orig_row) in faer.perm_forward.iter().enumerate() {
                    id_perm &= orig_row == k;
                }
                self.perm_is_identity = id_perm;
                self.update_tridiag_exact_cache();
                if self.step_scale_configured {
                    for k in 0..n {
                        let u_kk = self.u_diag()[k];
                        let s_k = self.step_base_scale()[k];
                        if u_kk > 0.0 && u_kk.is_finite() && s_k > 0.0 && s_k.is_finite() {
                            let (_, eu) = frexp_pos(u_kk);
                            let (_, es) = frexp_pos(s_k);
                            if eu + es < MIN_SAFE_EXP {
                                let orig_row = self
                                    .faer_in_place
                                    .as_mut()
                                    .map(|f| {
                                        f.factored = false;
                                        f.perm_forward[k]
                                    })
                                    .expect("faer");
                                self.tridiag_prefix = 0;
                                return Err(self.record_defect(
                                    MassArithmeticDefect {
                                        kind: MassArithmeticDefectKind::StageRhsQuantizationRisk,
                                        row: Some(orig_row),
                                        col: Some(k),
                                        metric: (eu + es) as f64,
                                        threshold: MIN_SAFE_EXP as f64,
                                    },
                                    false,
                                ));
                            }
                        }
                    }
                }
                self.thresholds_dirty = true;
            }
        }
        Ok(())
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        let n = self.n;
        if b.len() != n {
            self.rhs_bound_valid = false;
            self.rhs_bq_all_safe_base = false;
            return Err(CoreError::Dimension(
                "mass stage solve shape mismatch".into(),
            ));
        }
        counters.direct_solve_calls += 1;
        let rhs_bound_valid = self.rhs_bound_valid;
        let rhs_bq_all_safe_base = self.rhs_bq_all_safe_base;
        self.rhs_bound_valid = false;
        self.rhs_bq_all_safe_base = false;

        let factored = if self.in_place {
            self.in_place_factored
        } else {
            self.faer_in_place.as_ref().is_some_and(|f| f.factored)
        };
        if !factored {
            return Err(not_factored());
        }

        let safe = self.safety_mode == MassSafetyMode::SafeDefault;
        if safe {
            if !copy_and_check_finite_simd(&mut self.f64_slab[9 * n..10 * n], b) {
                let (i, val) = find_first_nonfinite(b).expect("nonfinite entry guaranteed by SIMD");
                return Err(self.record_defect(
                    MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::RhsNonFinite,
                        row: Some(i),
                        col: None,
                        metric: val,
                        threshold: f64::MAX,
                    },
                    true,
                ));
            }
        } else if !slice_all_finite_simd(b) {
            return Err(CoreError::NonFinite("LU RHS contains NaN/Inf".into()));
        }

        if self.in_place {
            lu_research::solve(
                self.w.as_slice(),
                n,
                self.pivots(),
                self.row_end(),
                self.l_start(),
                b,
            );
            if !safe && !slice_all_finite_simd(b) {
                return Err(CoreError::LinearSolve("LU produced NaN/Inf".into()));
            }
        } else {
            let Some(faer) = self.faer_in_place.as_mut() else {
                return Err(not_factored());
            };
            faer.solve_in_place(n, b, !safe)?;
        }

        if !safe {
            return Ok(());
        }

        if self.thresholds_dirty {
            self.refresh_safe_thresholds();
        }
        if let Err((defect, invalidate)) =
            self.check_post_solve_safety_with_base(b, rhs_bound_valid, rhs_bq_all_safe_base)
        {
            // Never change the tolerances or factorization policy. Only a failed
            // componentwise test on a nonsingular diagonal ODE may request one retry.
            if defect.kind == MassArithmeticDefectKind::ComponentwiseResidualExceeded
                && self.step_scale_configured
                && self.aux_rhs_scale == 1.0
                && matches!(&self.mass, MassStore::Diagonal(d) if d.iter().all(|v| v.is_normal()))
            {
                let updated = self.try_diagonal_correction(b, counters);
                self.refresh_safe_thresholds();
                if updated {
                    match self.check_post_solve_safety_with_base(b, rhs_bound_valid, false) {
                        Ok(()) => return Ok(()),
                        Err((rechecked, invalidate_again)) => {
                            if invalidate || invalidate_again {
                                self.invalidate_factors();
                            }
                            return Err(self.record_defect(rechecked, false));
                        }
                    }
                }
            }
            if invalidate {
                self.invalidate_factors();
            }
            return Err(self.record_defect(defect, false));
        }
        Ok(())
    }

    fn stage_mass(&self) -> Option<StageMass<'_>> {
        Some(self.mass.report())
    }

    fn configure_step_scales(&mut self, atol: f64, atol_vector: &[f64], rtol: f64, y: &[f64]) {
        if self.safety_mode != MassSafetyMode::SafeDefault || y.len() != self.n {
            return;
        }
        self.step_rtol = if rtol.is_finite() && rtol >= 0.0 {
            rtol
        } else {
            0.0
        };
        let n = self.n;
        if atol_vector.len() == n {
            for (slot, (&ai, &yi)) in self.f64_slab[4 * n..5 * n]
                .iter_mut()
                .zip(atol_vector.iter().zip(y.iter()))
            {
                *slot = ai + self.step_rtol * yi.abs();
            }
        } else {
            for (slot, &yi) in self.f64_slab[4 * n..5 * n].iter_mut().zip(y.iter()) {
                *slot = atol + self.step_rtol * yi.abs();
            }
        }
        self.step_scale_configured = true;
        self.thresholds_dirty = true;
        self.rhs_bq_all_safe_base = false;
    }

    fn set_auxiliary_rhs_scale(&mut self, scale: f64) {
        let next = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        if next.to_bits() == self.aux_rhs_scale.to_bits() {
            return;
        }
        self.aux_rhs_scale = next;
        // Unit thresholds remain valid across single auxiliary dense solves (`aux != 1.0`).
        self.rhs_bq_all_safe_base = false;
    }

    #[allow(clippy::manual_range_contains)]
    fn observe_stage_rhs_assembly(&mut self, rhs_abs_bound_quarter: &[f64]) {
        let n = self.n;
        if self.safety_mode != MassSafetyMode::SafeDefault || rhs_abs_bound_quarter.len() != n {
            self.rhs_bound_valid = false;
            self.rhs_bq_all_safe_base = false;
            return;
        }
        if self.thresholds_dirty {
            self.refresh_safe_thresholds();
        }
        // Always store `rhs_abs_bound_quarter` so any subsequent `set_auxiliary_rhs_scale`
        // or `configure_step_scales` call before `solve_in_place` reads exact bounds rather
        // than stale slab contents (fixing MAJOR-J10-02), while retaining `rhs_bq_all_safe_base`
        // to skip redundant per-row checks under the standard `configure -> set_aux -> observe -> solve` order.
        self.f64_slab[5 * n..6 * n].copy_from_slice(rhs_abs_bound_quarter);
        if self.perm_is_identity && self.step_scale_configured {
            let max_safe_bq = &self.f64_slab[3 * n..4 * n];
            let mut all_ok = true;
            if self.aux_rhs_scale == 1.0 {
                for (&bq, &lim) in rhs_abs_bound_quarter.iter().zip(max_safe_bq.iter()) {
                    all_ok &= (bq == 0.0) | ((bq >= MIN_BQ_NORMAL) & (bq <= lim));
                }
            } else {
                let aux_half = 0.5 * self.aux_rhs_scale;
                for (&bq, &lim_u) in rhs_abs_bound_quarter.iter().zip(max_safe_bq.iter()) {
                    let lim = lim_u * aux_half;
                    all_ok &= (bq == 0.0)
                        | ((lim_u > 0.0)
                            & (lim >= MIN_BQ_NORMAL)
                            & (lim <= f64::MAX)
                            & (bq >= MIN_BQ_NORMAL)
                            & (bq <= lim));
                }
            }
            self.rhs_bq_all_safe_base = all_ok;
        } else {
            self.rhs_bq_all_safe_base = false;
        }
        self.rhs_bound_valid = true;
    }
}

impl MassDenseLuClient {
    /// A single mixed-accumulation iterative refinement on a refused *ordinary*
    /// diagonal ODE. Work in original row order (the LU solve applies P).
    /// The caller rebuilds both disposable threshold arrays on every exit.
    #[cold]
    #[inline(never)]
    fn try_diagonal_correction(&mut self, x: &mut [f64], counters: &mut WorkCounters) -> bool {
        let n = self.n;
        let (work, rest) = self.f64_slab.split_at_mut(4 * n);
        let dx = &mut work[2 * n..3 * n];
        let scale = &rest[..n];
        let rhs = &rest[5 * n..6 * n];
        for (i, &(off, lo, hi)) in self.span_slab[..n].iter().enumerate() {
            let mut sum = rhs[i];
            let mut tail = 0.0;
            let mut den = sum.abs();
            for (&w, &z) in self.w_packed[off..off + (hi - lo)].iter().zip(&x[lo..hi]) {
                let p = -w * z;
                if w != 0.0 && z != 0.0 && !p.is_normal() {
                    return false;
                }
                let next = sum + p;
                let v = next - sum;
                tail += ((sum - (next - v)) + (p - v)) + (-w).mul_add(z, -p);
                sum = next;
                den += p.abs();
            }
            let r = sum + tail;
            // Do not rescue gross defects, non-finites or underflowed products.
            if !r.is_finite()
                || !den.is_finite()
                || r.abs() > f64::EPSILON.sqrt() * den
                || (den != 0.0 && !den.is_normal())
                || (r != 0.0 && !r.is_normal())
            {
                return false;
            }
            dx[i] = r;
        }
        counters.direct_solve_calls += 1;
        if self.in_place {
            lu_research::solve(
                self.w.as_slice(),
                n,
                &self.idx_slab[..n],
                &self.idx_slab[n..2 * n],
                &self.idx_slab[2 * n..3 * n],
                dx,
            );
        } else if !self
            .faer_in_place
            .as_mut()
            .is_some_and(|lu| lu.solve_in_place(n, dx, false).is_ok())
        {
            return false;
        }
        for ((&z, &d), &s) in x.iter().zip(dx.iter()).zip(scale) {
            if !d.is_finite() || !(s.is_normal() && s > 0.0) || d.abs() > s || !(z + d).is_finite()
            {
                return false;
            }
        }
        for (z, &d) in x.iter_mut().zip(dx.iter()) {
            if d != 0.0 {
                *z += d;
            }
        }
        true
    }

    #[allow(dead_code)]
    fn check_post_solve_safety(
        &mut self,
        b: &[f64],
        rhs_bound_valid: bool,
    ) -> Result<(), (MassArithmeticDefect, bool)> {
        self.check_post_solve_safety_with_base(b, rhs_bound_valid, false)
    }

    #[allow(clippy::manual_range_contains)]
    fn check_post_solve_safety_with_base(
        &mut self,
        b: &[f64],
        rhs_bound_valid: bool,
        rhs_bq_all_safe_base: bool,
    ) -> Result<(), (MassArithmeticDefect, bool)> {
        let n = self.n;
        let eta_tol = RESIDUAL_TOL_FACTOR * ((n + 1) as f64) * U_MACH;
        let fast_eta_tol = 0.5 * eta_tol;
        let check_cancel = self.step_scale_configured;
        let w_packed = self.w_packed.as_slice();
        let perm_packed_span = self.perm_packed_span();
        let rhs_saved = self.rhs_saved();
        let rhs_bq = self.rhs_abs_bound_quarter();
        let max_safe_den = self.max_safe_den();
        let max_safe_bq = self.max_safe_bq();

        // Fast path 1: verified exact tridiagonal leading prefix `0..tp` (`tp >= 3`,
        // `perm_is_identity`, recomputed from exact `W` on every `factor()`), plus exact
        // `w_packed` tail rows `tp..n` (e.g. bordered PDE-DAE constraint rows).
        // Straight-line branchless AVX2 loop over interior rows `1..interior_end`.
        // Soundness for folded `SolveNonFinite`: nonsingular `W` has >=1 nonzero entry
        // in every column `j`, so any non-finite `b[j]` makes `den` NaN/+Inf on that
        // row, forcing `den <= lim` false and `zero_i` false -> `all_ok == false` ->
        // cold scan checks `slice_all_finite_simd(b)` first and returns `SolveNonFinite`.
        let tp = self.tridiag_prefix;
        let aux_is_unit = self.aux_rhs_scale == 1.0;
        let effective_rhs_bound_valid = rhs_bound_valid && !rhs_bq_all_safe_base;
        if tp >= 3 && check_cancel {
            let w_sub = &self.f64_slab[6 * n..7 * n];
            let w_dia = &self.f64_slab[7 * n..8 * n];
            let w_sup = &self.f64_slab[8 * n..9 * n];
            let need_bq = effective_rhs_bound_valid;

            if aux_is_unit && !need_bq {
                let p0_1 = w_dia[0] * b[0];
                let p0_2 = w_sup[0] * b[1];
                let sum0 = p0_1 + p0_2;
                let den0 = rhs_saved[0].abs() + (p0_1.abs() + p0_2.abs());
                let mut all_ok = (den0 >= MIN_SAFE_SCALE)
                    & (den0 <= max_safe_den[0])
                    & ((rhs_saved[0] - sum0).abs() <= fast_eta_tol * den0);

                let interior_end = tp.min(n - 1);
                let m = interior_end - 1;
                let b_prev = &b[..m];
                let b_curr = &b[1..interior_end];
                let b_next = &b[2..interior_end + 1];
                let ws = &w_sub[1..interior_end];
                let wd = &w_dia[1..interior_end];
                let wu = &w_sup[1..interior_end];
                let rs = &rhs_saved[1..interior_end];
                let msd = &max_safe_den[1..interior_end];
                for i in 0..m {
                    let p0 = ws[i] * b_prev[i];
                    let p1 = wd[i] * b_curr[i];
                    let p2 = wu[i] * b_next[i];
                    let sum = (p0 + p1) + p2;
                    let den = rs[i].abs() + ((p0.abs() + p1.abs()) + p2.abs());
                    all_ok &= (den >= MIN_SAFE_SCALE)
                        & (den <= msd[i])
                        & ((rs[i] - sum).abs() <= fast_eta_tol * den);
                }

                if tp == n {
                    let last = n - 1;
                    let pn_0 = w_sub[last] * b[last - 1];
                    let pn_1 = w_dia[last] * b[last];
                    let sumn = pn_0 + pn_1;
                    let denn = rhs_saved[last].abs() + (pn_0.abs() + pn_1.abs());
                    all_ok &= (denn >= MIN_SAFE_SCALE)
                        & (denn <= max_safe_den[last])
                        & ((rhs_saved[last] - sumn).abs() <= fast_eta_tol * denn);
                } else {
                    for k in tp..n {
                        let (pack_off, start, end) = perm_packed_span[k];
                        let w_row = &w_packed[pack_off..pack_off + (end - start)];
                        let bi = rhs_saved[k];
                        let (sum, abs_sum) = dot_and_abs_sum_fast4(w_row, &b[start..end]);
                        let den_comp = bi.abs() + abs_sum;
                        all_ok &= (den_comp >= MIN_SAFE_SCALE)
                            & (den_comp <= max_safe_den[k])
                            & ((bi - sum).abs() <= fast_eta_tol * den_comp);
                    }
                }

                if all_ok {
                    return Ok(());
                }
                return self.check_post_solve_slow_scan(
                    b,
                    effective_rhs_bound_valid,
                    eta_tol,
                    fast_eta_tol,
                );
            }

            // Auxiliary (`aux != 1.0`) or unverified-bq fast path staying inside `tridiag_prefix`:
            // multiplies unit threshold by `0.5 * aux` (2^52-ULP safety margin against 1-ULP associative rounding).
            let aux_half = if aux_is_unit {
                1.0
            } else {
                0.5 * self.aux_rhs_scale
            };
            let den_lim = |u_lim: f64| -> f64 {
                if aux_is_unit {
                    u_lim
                } else {
                    let s = u_lim * aux_half;
                    if u_lim > 0.0 && s >= MIN_SAFE_SCALE && s.is_finite() {
                        s
                    } else {
                        -1.0
                    }
                }
            };
            let bq_lim = |u_lim: f64| -> f64 {
                if aux_is_unit {
                    u_lim
                } else {
                    let s = u_lim * aux_half;
                    if u_lim > 0.0 && s >= MIN_BQ_NORMAL && s.is_finite() {
                        s
                    } else {
                        -1.0
                    }
                }
            };

            let p0_1 = w_dia[0] * b[0];
            let p0_2 = w_sup[0] * b[1];
            let sum0 = p0_1 + p0_2;
            let den0 = rhs_saved[0].abs() + (p0_1.abs() + p0_2.abs());
            let mut all_ok = (den0 >= MIN_SAFE_SCALE)
                & (den0 <= den_lim(max_safe_den[0]))
                & ((rhs_saved[0] - sum0).abs() <= fast_eta_tol * den0);
            if need_bq {
                let bq0 = rhs_bq[0];
                all_ok &= (bq0 == 0.0) | ((bq0 >= MIN_BQ_NORMAL) & (bq0 <= bq_lim(max_safe_bq[0])));
            }

            let interior_end = tp.min(n - 1);
            let m = interior_end - 1;
            let b_prev = &b[..m];
            let b_curr = &b[1..interior_end];
            let b_next = &b[2..interior_end + 1];
            let ws = &w_sub[1..interior_end];
            let wd = &w_dia[1..interior_end];
            let wu = &w_sup[1..interior_end];
            let rs = &rhs_saved[1..interior_end];
            let msd = &max_safe_den[1..interior_end];
            let msb = &max_safe_bq[1..interior_end];
            let rbq = &rhs_bq[1..interior_end];
            for i in 0..m {
                let p0 = ws[i] * b_prev[i];
                let p1 = wd[i] * b_curr[i];
                let p2 = wu[i] * b_next[i];
                let sum = (p0 + p1) + p2;
                let den = rs[i].abs() + ((p0.abs() + p1.abs()) + p2.abs());
                all_ok &= (den >= MIN_SAFE_SCALE)
                    & (den <= den_lim(msd[i]))
                    & ((rs[i] - sum).abs() <= fast_eta_tol * den);
                if need_bq {
                    let bqi = rbq[i];
                    all_ok &= (bqi == 0.0) | ((bqi >= MIN_BQ_NORMAL) & (bqi <= bq_lim(msb[i])));
                }
            }

            if tp == n {
                let last = n - 1;
                let pn_0 = w_sub[last] * b[last - 1];
                let pn_1 = w_dia[last] * b[last];
                let sumn = pn_0 + pn_1;
                let denn = rhs_saved[last].abs() + (pn_0.abs() + pn_1.abs());
                all_ok &= (denn >= MIN_SAFE_SCALE)
                    & (denn <= den_lim(max_safe_den[last]))
                    & ((rhs_saved[last] - sumn).abs() <= fast_eta_tol * denn);
                if need_bq {
                    let bqn = rhs_bq[last];
                    all_ok &= (bqn == 0.0)
                        | ((bqn >= MIN_BQ_NORMAL) & (bqn <= bq_lim(max_safe_bq[last])));
                }
            } else {
                for k in tp..n {
                    let (pack_off, start, end) = perm_packed_span[k];
                    let w_row = &w_packed[pack_off..pack_off + (end - start)];
                    let bi = rhs_saved[k];
                    let (sum, abs_sum) = dot_and_abs_sum_fast4(w_row, &b[start..end]);
                    let den_comp = bi.abs() + abs_sum;
                    all_ok &= (den_comp >= MIN_SAFE_SCALE)
                        & (den_comp <= den_lim(max_safe_den[k]))
                        & ((bi - sum).abs() <= fast_eta_tol * den_comp);
                    if need_bq {
                        let bqk = rhs_bq[k];
                        all_ok &= (bqk == 0.0)
                            | ((bqk >= MIN_BQ_NORMAL) & (bqk <= bq_lim(max_safe_bq[k])));
                    }
                }
            }

            if all_ok {
                return Ok(());
            }
            return self.check_post_solve_slow_scan(
                b,
                effective_rhs_bound_valid,
                eta_tol,
                fast_eta_tol,
            );
        }

        // Fast path 1b: verified exact tridiagonal prefix for direct calls (`!check_cancel`).
        if tp >= 3 && !check_cancel {
            const SAFE_FINITE_CAP: f64 = f64::MAX * 0.25;
            let w_sub = &self.f64_slab[6 * n..7 * n];
            let w_dia = &self.f64_slab[7 * n..8 * n];
            let w_sup = &self.f64_slab[8 * n..9 * n];

            let p0_1 = w_dia[0] * b[0];
            let p0_2 = w_sup[0] * b[1];
            let sum0 = p0_1 + p0_2;
            let den0 = rhs_saved[0].abs() + (p0_1.abs() + p0_2.abs());
            let mut all_ok = (den0 >= MIN_SAFE_SCALE)
                & (den0 <= SAFE_FINITE_CAP)
                & ((rhs_saved[0] - sum0).abs() <= fast_eta_tol * den0);

            let interior_end = tp.min(n - 1);
            let m = interior_end - 1;
            let b_prev = &b[..m];
            let b_curr = &b[1..interior_end];
            let b_next = &b[2..interior_end + 1];
            let ws = &w_sub[1..interior_end];
            let wd = &w_dia[1..interior_end];
            let wu = &w_sup[1..interior_end];
            let rs = &rhs_saved[1..interior_end];
            for i in 0..m {
                let p0 = ws[i] * b_prev[i];
                let p1 = wd[i] * b_curr[i];
                let p2 = wu[i] * b_next[i];
                let sum = (p0 + p1) + p2;
                let den = rs[i].abs() + ((p0.abs() + p1.abs()) + p2.abs());
                all_ok &= (den >= MIN_SAFE_SCALE)
                    & (den <= SAFE_FINITE_CAP)
                    & ((rs[i] - sum).abs() <= fast_eta_tol * den);
            }

            if tp == n {
                let last = n - 1;
                let pn_0 = w_sub[last] * b[last - 1];
                let pn_1 = w_dia[last] * b[last];
                let sumn = pn_0 + pn_1;
                let denn = rhs_saved[last].abs() + (pn_0.abs() + pn_1.abs());
                all_ok &= (denn >= MIN_SAFE_SCALE)
                    & (denn <= SAFE_FINITE_CAP)
                    & ((rhs_saved[last] - sumn).abs() <= fast_eta_tol * denn);
            } else {
                for k in tp..n {
                    let (pack_off, start, end) = perm_packed_span[k];
                    let w_row = &w_packed[pack_off..pack_off + (end - start)];
                    let bi = rhs_saved[k];
                    let (sum, abs_sum) = dot_and_abs_sum_fast4(w_row, &b[start..end]);
                    let den_comp = bi.abs() + abs_sum;
                    all_ok &= (den_comp >= MIN_SAFE_SCALE)
                        & (den_comp <= SAFE_FINITE_CAP)
                        & ((bi - sum).abs() <= fast_eta_tol * den_comp);
                }
            }

            if all_ok {
                return Ok(());
            }
            return self.check_post_solve_slow_scan(
                b,
                effective_rhs_bound_valid,
                eta_tol,
                fast_eta_tol,
            );
        }

        // Fast path 2: general identity-permutation support (`tp < 3`, unit scale).
        if self.perm_is_identity && check_cancel && aux_is_unit {
            if !effective_rhs_bound_valid {
                for k in 0..n {
                    let (pack_off, start, end) = perm_packed_span[k];
                    let w_row = &w_packed[pack_off..pack_off + (end - start)];
                    let bi = rhs_saved[k];
                    let (sum, abs_sum) = dot_and_abs_sum_fast4(w_row, &b[start..end]);
                    let den_comp = bi.abs() + abs_sum;
                    let fast_ok = (den_comp >= MIN_SAFE_SCALE)
                        & (den_comp <= max_safe_den[k])
                        & ((bi - sum).abs() <= fast_eta_tol * den_comp);
                    if !fast_ok {
                        return self.check_post_solve_slow_scan(b, false, eta_tol, fast_eta_tol);
                    }
                }
            } else {
                for k in 0..n {
                    let (pack_off, start, end) = perm_packed_span[k];
                    let w_row = &w_packed[pack_off..pack_off + (end - start)];
                    let bi = rhs_saved[k];
                    let (sum, abs_sum) = dot_and_abs_sum_fast4(w_row, &b[start..end]);
                    let den_comp = bi.abs() + abs_sum;
                    let bq = rhs_bq[k];
                    let fast_ok = (den_comp >= MIN_SAFE_SCALE)
                        & (den_comp <= max_safe_den[k])
                        & ((bi - sum).abs() <= fast_eta_tol * den_comp)
                        & ((bq == 0.0) | ((bq >= MIN_BQ_NORMAL) & (bq <= max_safe_bq[k])));
                    if !fast_ok {
                        return self.check_post_solve_slow_scan(b, true, eta_tol, fast_eta_tol);
                    }
                }
            }
            return Ok(());
        }

        // Fast path 3: pivoted permutation, `!aux_is_unit`, or direct `!check_cancel` call.
        const SAFE_FINITE_CAP: f64 = f64::MAX * 0.25;
        let perm = if self.in_place {
            self.perm_small()
        } else {
            self.faer_in_place
                .as_ref()
                .expect("faer")
                .perm_forward
                .as_slice()
        };

        for k in 0..n {
            let orig_row = perm[k];
            let (pack_off, start, end) = perm_packed_span[k];
            let w_row = &w_packed[pack_off..pack_off + (end - start)];
            let bi = rhs_saved[orig_row];
            let (sum, abs_sum) = dot_and_abs_sum_fast4(w_row, &b[start..end]);
            let den_comp = bi.abs() + abs_sum;
            let fast_ok = if check_cancel {
                if aux_is_unit {
                    let bq_ok = !effective_rhs_bound_valid || {
                        let bq = rhs_bq[orig_row];
                        (bq == 0.0) | ((bq >= MIN_BQ_NORMAL) & (bq <= max_safe_bq[k]))
                    };
                    (den_comp >= MIN_SAFE_SCALE)
                        & (den_comp <= max_safe_den[k])
                        & ((bi - sum).abs() <= fast_eta_tol * den_comp)
                        & bq_ok
                } else {
                    false
                }
            } else {
                (den_comp >= MIN_SAFE_SCALE)
                    & (den_comp <= SAFE_FINITE_CAP)
                    & ((bi - sum).abs() <= fast_eta_tol * den_comp)
            };
            if !fast_ok {
                return self.check_post_solve_slow_scan(
                    b,
                    effective_rhs_bound_valid,
                    eta_tol,
                    fast_eta_tol,
                );
            }
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::manual_range_contains)]
    fn check_post_solve_slow_scan(
        &mut self,
        b: &[f64],
        rhs_bound_valid: bool,
        eta_tol: f64,
        fast_eta_tol: f64,
    ) -> Result<(), (MassArithmeticDefect, bool)> {
        // Check `SolveNonFinite` FIRST so a non-finite entry anywhere in `b` always
        // takes priority over an earlier row's finite residual/cancellation failure.
        if !slice_all_finite_simd(b) {
            let (i, val) = find_first_nonfinite(b).expect("nonfinite entry guaranteed by SIMD");
            return Err((
                MassArithmeticDefect {
                    kind: MassArithmeticDefectKind::SolveNonFinite,
                    row: Some(i),
                    col: Some(i),
                    metric: val,
                    threshold: f64::MAX,
                },
                false,
            ));
        }
        let n = self.n;
        let check_cancel = self.step_scale_configured;
        let aux_is_unit = self.aux_rhs_scale == 1.0;
        const SAFE_FINITE_CAP: f64 = f64::MAX * 0.25;
        let mut cached_x_max: Option<f64> = None;
        let mut coupled_cert: Option<bool> = None;
        for k in 0..n {
            let (orig_row, pack_off, start, end, bi, fast_ok) = {
                let perm = if self.in_place {
                    self.perm_small()
                } else {
                    self.faer_in_place
                        .as_ref()
                        .expect("faer")
                        .perm_forward
                        .as_slice()
                };
                let orig_row = if self.perm_is_identity { k } else { perm[k] };
                let (pack_off, start, end) = self.perm_packed_span()[k];
                let w_row = &self.w_packed[pack_off..pack_off + (end - start)];
                let bi = self.rhs_saved()[orig_row];
                let fast_ok = if !check_cancel {
                    let (sum, abs_sum) = dot_and_abs_sum_fast4(w_row, &b[start..end]);
                    let den_comp = bi.abs() + abs_sum;
                    (den_comp >= MIN_SAFE_SCALE)
                        & (den_comp <= SAFE_FINITE_CAP)
                        & ((bi - sum).abs() <= fast_eta_tol * den_comp)
                } else if aux_is_unit {
                    let (sum, abs_sum) = dot_and_abs_sum_fast4(w_row, &b[start..end]);
                    let den_comp = bi.abs() + abs_sum;
                    let bq_ok = !rhs_bound_valid || {
                        let bq = self.rhs_abs_bound_quarter()[orig_row];
                        (bq == 0.0) | ((bq >= MIN_BQ_NORMAL) & (bq <= self.max_safe_bq()[k]))
                    };
                    (den_comp >= MIN_SAFE_SCALE)
                        & (den_comp <= self.max_safe_den()[k])
                        & ((bi - sum).abs() <= fast_eta_tol * den_comp)
                        & bq_ok
                } else {
                    false
                };
                (orig_row, pack_off, start, end, bi, fast_ok)
            };
            if fast_ok {
                continue;
            }
            self.check_row_slow(
                orig_row,
                k,
                pack_off,
                start,
                end,
                b,
                bi,
                rhs_bound_valid,
                eta_tol,
                fast_eta_tol,
                &mut cached_x_max,
                &mut coupled_cert,
            )?;
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn check_row_slow(
        &mut self,
        orig_row: usize,
        k: usize,
        pack_off: usize,
        start: usize,
        end: usize,
        b: &[f64],
        bi: f64,
        rhs_bound_valid: bool,
        eta_tol: f64,
        fast_eta_tol: f64,
        cached_x_max: &mut Option<f64>,
        coupled_cert: &mut Option<bool>,
    ) -> Result<(), (MassArithmeticDefect, bool)> {
        let u_kk = self.u_diag()[k];
        let check_cancel = self.step_scale_configured;
        let (eta_opt, den, w_first) = {
            let w_row = &self.w_packed[pack_off..pack_off + (end - start)];
            let (e, d) = row_componentwise_residual_fast(w_row, &b[start..end], bi, fast_eta_tol);
            (e, d, w_row.first().copied().unwrap_or(0.0))
        };
        if let Some(eta) = eta_opt {
            let fails = !eta.is_finite() || eta > eta_tol;
            let checked_boundary = fails
                && eta.is_finite()
                && check_cancel
                && start == orig_row
                && end == start + 1
                && matches!(&self.mass, MassStore::Diagonal(d) if d[orig_row] == 0.0)
                && self.singleton_accurate(orig_row, w_first, b, eta_tol, cached_x_max);
            let checked_coupled = if fails
                && !checked_boundary
                && eta.is_finite()
                && check_cancel
                && end - start >= 2
                && matches!(&self.mass, MassStore::Dense(_))
            {
                if let Some(certified) = *coupled_cert {
                    certified
                } else {
                    let certified = self.coupled_schur_forward_error_certified(b, eta_tol);
                    *coupled_cert = Some(certified);
                    certified
                }
            } else {
                false
            };
            if fails && !checked_boundary && !checked_coupled {
                return Err((
                    MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::ComponentwiseResidualExceeded,
                        row: Some(orig_row),
                        col: Some(k),
                        metric: eta,
                        threshold: eta_tol,
                    },
                    true,
                ));
            }
        }
        if check_cancel {
            let s1 = self.step_base_scale()[k] * self.aux_rhs_scale;
            let s2 = self.step_rtol * b[k].abs();
            let eff = if s2 > s1 { s2 } else { s1 };
            let rhs_prod = u_kk * eff;
            let rhs_prod_ok = s1.is_finite()
                && s2.is_finite()
                && eff >= NORMAL_FAST_FLOOR
                && rhs_prod >= NORMAL_FAST_FLOOR
                && rhs_prod.is_finite();
            let within_ok = matches!(
                den,
                RowDenom::Normal(d)
                    if normal_cancellation_passes(d, 4.0 * U_MACH, rhs_prod, rhs_prod_ok)
            );
            let bq = self.rhs_abs_bound_quarter()[orig_row];
            let rhs_ok = !rhs_bound_valid
                || normal_cancellation_passes(bq, 16.0 * U_MACH, rhs_prod, rhs_prod_ok);
            if !(within_ok && rhs_ok) {
                self.check_cancellation_slow(
                    orig_row,
                    k,
                    u_kk,
                    b[k].abs(),
                    den,
                    within_ok,
                    rhs_bound_valid && !rhs_ok,
                    bq,
                )?;
            }
        }
        Ok(())
    }

    /// Cold-path whole-vector compensated residual, Higham Theorem 9.4 backward stability,
    /// monotone triangular Skeel/LAPACK forward-error upper bound (`delta_bar = |U|^{-1} |L|^{-1} P r_bar`),
    /// and actual LU correction (`delta_x = U^{-1} L^{-1} P r`) for non-diagonal coupled singular-mass
    /// DAE blocks (H22 repair).
    ///
    /// Never accepts based on a single local diagonal pivot `|U_{kk}|^{-1}` alone; tracks all
    /// off-diagonal triangular coupling and downstream pivot amplification across every component
    /// `j in 0..n` in original state coordinates with zero heap allocations (`f64_slab[10n..12n]`).
    #[cold]
    #[inline(never)]
    fn coupled_schur_forward_error_certified(&mut self, x: &[f64], eta_tol: f64) -> bool {
        #[inline]
        fn two_sum(a: f64, b: f64) -> (f64, f64) {
            let s = a + b;
            let v = s - a;
            let e = (a - (s - v)) + (b - v);
            (s, e)
        }

        #[inline]
        fn two_prod(a: f64, b: f64) -> (f64, f64) {
            let p = a * b;
            let e = a.mul_add(b, -p);
            (p, e)
        }

        let n = self.n;
        if n == 0 || !self.step_scale_configured || self.f64_slab.len() < 12 * n {
            return false;
        }
        let in_place = self.in_place;
        let perm_is_identity = self.perm_is_identity;
        let gamma2_coeff = ((n + 2) as f64) * ((n + 2) as f64) * U_MACH * U_MACH;

        // Stage 1: Compute exact compensated original-coordinate residuals `r_hi[k]` (Ogita-Rump-Oishi
        // TwoProd + TwoSum) and Higham Theorem 9.4 backward check across all `n` rows.
        {
            let (slab_ro, slab_rw) = self.f64_slab.split_at_mut(10 * n);
            let (r_signed, r_bar) = slab_rw.split_at_mut(n);
            let rhs_saved = &slab_ro[9 * n..10 * n];
            let u_diag = &slab_ro[n..2 * n];
            let perm_packed_span = &self.span_slab[n..2 * n];
            let w_packed = self.w_packed.as_slice();
            let perm: &[usize] = if in_place {
                &self.idx_slab[3 * n..4 * n]
            } else {
                self.faer_in_place
                    .as_ref()
                    .expect("faer")
                    .perm_forward
                    .as_slice()
            };

            for k in 0..n {
                let u_kk = u_diag[k];
                if !(u_kk > 0.0 && u_kk.is_finite()) {
                    return false;
                }
                let orig_row = if perm_is_identity { k } else { perm[k] };
                let (pack_off, start, end) = perm_packed_span[k];
                let w_row = &w_packed[pack_off..pack_off + (end - start)];
                let x_span = &x[start..end];
                let bi = rhs_saved[orig_row];

                // Compensated dot product: r_i = bi - sum_j w_ij x_j
                let mut sum = bi;
                let mut comp = 0.0_f64;
                let mut abs_wx = 0.0_f64;
                for (&w_ij, &x_j) in w_row.iter().zip(x_span.iter()) {
                    let (p, pe) = two_prod(-w_ij, x_j);
                    let (s, se) = two_sum(sum, p);
                    sum = s;
                    comp += se + pe;
                    abs_wx += (w_ij * x_j).abs();
                }
                let r_hi = sum + comp;
                let den_w = bi.abs() + abs_wx;
                if !(r_hi.is_finite() && den_w.is_finite()) {
                    return false;
                }

                // Higham Thm 9.4 backward bound in (L, U): |r_i| <= eta_tol * (|b_i| + (|L|_{k,:} |U| |x|))
                let mut lu_abs_x = 0.0_f64;
                if in_place {
                    let w_s = self.w.as_slice();
                    let row_end = &self.idx_slab[n..2 * n];
                    let l_start = &self.idx_slab[2 * n..3 * n];
                    for j in k..=row_end[k] {
                        lu_abs_x += w_s[k * n + j].abs() * x[j].abs();
                    }
                    for m in l_start[k]..k {
                        let l_km = w_s[k * n + m].abs();
                        if l_km != 0.0 {
                            let mut u_row = 0.0_f64;
                            for j in m..=row_end[m] {
                                u_row += w_s[m * n + j].abs() * x[j].abs();
                            }
                            lu_abs_x += l_km * u_row;
                        }
                    }
                } else {
                    let lu = &self.faer_in_place.as_ref().expect("faer").lu;
                    for j in k..n {
                        lu_abs_x += lu[(k, j)].abs() * x[j].abs();
                    }
                    for m in 0..k {
                        let l_km = lu[(k, m)].abs();
                        if l_km != 0.0 {
                            let mut u_row = 0.0_f64;
                            for j in m..n {
                                u_row += lu[(m, j)].abs() * x[j].abs();
                            }
                            lu_abs_x += l_km * u_row;
                        }
                    }
                }
                let den_lu = bi.abs() + lu_abs_x;
                if !(den_lu.is_finite()
                    && den_lu >= MIN_SAFE_SCALE
                    && r_hi.abs() <= eta_tol * den_lu)
                {
                    return false;
                }
                r_signed[k] = r_hi;
                // Ogita-Rump-Oishi Thm 4.4 rigorous bound on |b_i - (W x)_i| from TwoProd/TwoSum
                let rb = r_hi.abs() * (1.0 + 4.0 * U_MACH) + gamma2_coeff * den_w;
                if !rb.is_finite() {
                    return false;
                }
                r_bar[k] = rb;
            }

            // Stage 2: Forward & back substitution for BOTH:
            //   (a) signed LU correction `delta_x = U^{-1} L^{-1} P r_signed` (in `r_signed`)
            //   (b) monotone nonnegative upper bound `delta_bar = |U|^{-1} |L|^{-1} P r_bar` (in `r_bar`)
            if in_place {
                let w_s = self.w.as_slice();
                let row_end = &self.idx_slab[n..2 * n];
                let l_start = &self.idx_slab[2 * n..3 * n];
                for k in 0..n {
                    let mut sum_s = r_signed[k];
                    let mut sum_b = r_bar[k];
                    for m in l_start[k]..k {
                        let l_km = w_s[k * n + m];
                        if l_km != 0.0 {
                            sum_s -= l_km * r_signed[m];
                            sum_b += l_km.abs() * r_bar[m];
                        }
                    }
                    if !(sum_s.is_finite() && sum_b.is_finite()) {
                        return false;
                    }
                    r_signed[k] = sum_s;
                    r_bar[k] = sum_b;
                }
                for k in (0..n).rev() {
                    let u_kk = w_s[k * n + k];
                    if !(u_kk.is_finite() && u_kk != 0.0) {
                        return false;
                    }
                    let mut sum_s = r_signed[k];
                    let mut sum_b = r_bar[k];
                    for j in (k + 1)..=row_end[k] {
                        let u_kj = w_s[k * n + j];
                        if u_kj != 0.0 {
                            sum_s -= u_kj * r_signed[j];
                            sum_b += u_kj.abs() * r_bar[j];
                        }
                    }
                    let ds = sum_s / u_kk;
                    let db = sum_b / u_kk.abs();
                    if !(ds.is_finite() && db.is_finite()) {
                        return false;
                    }
                    r_signed[k] = ds;
                    r_bar[k] = db;
                }
            } else {
                let lu = &self.faer_in_place.as_ref().expect("faer").lu;
                for k in 0..n {
                    let mut sum_s = r_signed[k];
                    let mut sum_b = r_bar[k];
                    for m in 0..k {
                        let l_km = lu[(k, m)];
                        if l_km != 0.0 {
                            sum_s -= l_km * r_signed[m];
                            sum_b += l_km.abs() * r_bar[m];
                        }
                    }
                    if !(sum_s.is_finite() && sum_b.is_finite()) {
                        return false;
                    }
                    r_signed[k] = sum_s;
                    r_bar[k] = sum_b;
                }
                for k in (0..n).rev() {
                    let u_kk = lu[(k, k)];
                    if !(u_kk.is_finite() && u_kk != 0.0) {
                        return false;
                    }
                    let mut sum_s = r_signed[k];
                    let mut sum_b = r_bar[k];
                    for j in (k + 1)..n {
                        let u_kj = lu[(k, j)];
                        if u_kj != 0.0 {
                            sum_s -= u_kj * r_signed[j];
                            sum_b += u_kj.abs() * r_bar[j];
                        }
                    }
                    let ds = sum_s / u_kk;
                    let db = sum_b / u_kk.abs();
                    if !(ds.is_finite() && db.is_finite()) {
                        return false;
                    }
                    r_signed[k] = ds;
                    r_bar[k] = db;
                }
            }
        }

        // Stage 3: Componentwise AND global WRMS acceptance check in original state coordinates `j`.
        let mut wrms_sq_sum = 0.0_f64;
        for (j, &xj) in x.iter().enumerate().take(n) {
            let db = self.f64_slab[11 * n + j];
            let ds = self.f64_slab[10 * n + j].abs();
            let err_bound = db.max(ds);
            if !err_bound.is_finite() {
                return false;
            }
            if err_bound == 0.0 {
                continue;
            }
            let (eff_m, eff_e) = self.effective_scale_frexp(j, xj.abs());
            if eff_m == 0.0 {
                return false;
            }
            let (dm, de) = frexp_pos(err_bound);
            let exp_diff = de - eff_e;
            if exp_diff > 0 {
                return false;
            }
            let ratio = if exp_diff < -60 {
                0.0
            } else {
                (dm / eff_m) * f64::from_bits(((1023 + exp_diff) as u64) << 52)
            };
            if !(ratio.is_finite() && ratio <= CANCELLATION_TOL) {
                return false;
            }
            wrms_sq_sum += ratio * ratio;
        }
        let wrms = (wrms_sq_sum / (n as f64)).sqrt();
        wrms.is_finite() && wrms <= CANCELLATION_TOL
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn check_cancellation_slow(
        &self,
        orig_row: usize,
        k: usize,
        u_kk: f64,
        x_abs: f64,
        den: RowDenom,
        within_ok: bool,
        check_rhs: bool,
        bq: f64,
    ) -> Result<(), (MassArithmeticDefect, bool)> {
        let (eff_mant, eff_exp) = self.effective_scale_frexp(k, x_abs);
        if !within_ok {
            let (den_mant, den_exp) = match den {
                RowDenom::Normal(d) => {
                    if d == 0.0 {
                        (0.0, 0)
                    } else {
                        frexp_pos(d)
                    }
                }
                RowDenom::Scaled { mant, exp } => (mant, exp),
            };
            if let Some(ratio) =
                cancellation_exceeds(den_mant, den_exp, u_kk, eff_mant, eff_exp, CANCELLATION_TOL)
            {
                return Err((
                    MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::WithinRowCancellationLoss,
                        row: Some(orig_row),
                        col: Some(k),
                        metric: ratio,
                        threshold: CANCELLATION_TOL,
                    },
                    false,
                ));
            }
        }
        if check_rhs && bq != 0.0 {
            let (bm, be) = if bq.is_finite() {
                let (m, e) = frexp_pos(bq);
                (m, e + 2)
            } else {
                (f64::INFINITY, 0)
            };
            if let Some(ratio) =
                cancellation_exceeds(bm, be, u_kk, eff_mant, eff_exp, CANCELLATION_TOL)
            {
                return Err((
                    MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::StageRhsCancellationLoss,
                        row: Some(orig_row),
                        col: Some(k),
                        metric: ratio,
                        threshold: CANCELLATION_TOL,
                    },
                    false,
                ));
            }
        }
        Ok(())
    }

    fn singleton_accurate(
        &self,
        i: usize,
        w: f64,
        x: &[f64],
        tol: f64,
        cached_x_max: &mut Option<f64>,
    ) -> bool {
        let rhs = self.rhs_saved()[i];
        let direct = rhs / w;
        let scale = self.step_base_scale()[i] * self.aux_rhs_scale;
        let bound = tol * scale;
        if !(bound.is_normal()
            && bound > 0.0
            && (rhs == 0.0 || direct.is_normal())
            && (direct - x[i]).abs() <= bound)
        {
            return false;
        }
        let x_max =
            *cached_x_max.get_or_insert_with(|| x.iter().fold(0.0_f64, |a, v| a.max(v.abs())));
        let denom = rhs.abs() + w.abs() * x_max;
        denom.is_finite() && denom >= MIN_SAFE_SCALE && (rhs - w * x[i]).abs() / denom <= tol
    }

    /// Overflow/underflow-safe normalized `(mant, exp)` of
    /// `max(aux_rhs_scale * step_base_scale[k], step_rtol * x_abs)`.
    fn effective_scale_frexp(&self, k: usize, x_abs: f64) -> (f64, i32) {
        let base = self.step_base_scale()[k];
        let aux = self.aux_rhs_scale;
        let term1 = if base > 0.0 && base.is_finite() && aux > 0.0 && aux.is_finite() {
            let (mb, eb) = frexp_pos(base);
            let (ma, ea) = frexp_pos(aux);
            let prod = mb * ma;
            if prod >= 2.0 {
                (prod * 0.5, eb + ea + 1)
            } else {
                (prod, eb + ea)
            }
        } else {
            (0.0, i32::MIN)
        };
        let term2 = if self.step_rtol > 0.0 && x_abs > 0.0 && x_abs.is_finite() {
            let (mr, er) = frexp_pos(self.step_rtol);
            let (mx, ex) = frexp_pos(x_abs);
            let prod = mr * mx;
            if prod >= 2.0 {
                (prod * 0.5, er + ex + 1)
            } else {
                (prod, er + ex)
            }
        } else {
            (0.0, i32::MIN)
        };
        if term1.0 == 0.0 {
            return term2;
        }
        if term2.0 == 0.0 {
            return term1;
        }
        if term1.1 > term2.1 || (term1.1 == term2.1 && term1.0 >= term2.0) {
            term1
        } else {
            term2
        }
    }
}

fn not_factored() -> CoreError {
    CoreError::LinearSolve("the mass stage client has no factors of W".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_detection_and_products() {
        let diag = MassDenseLuClient::new(3, &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])
            .expect("diagonal mass");
        assert!(diag.mass_is_diagonal());
        assert_eq!(
            diag.stage_mass(),
            Some(StageMass::Diagonal(&[1.0, 1.0, 0.0]))
        );
        let dense = MassDenseLuClient::new(2, &[2.0, 1.0, 0.0, 3.0]).expect("dense mass");
        assert!(!dense.mass_is_diagonal());
        let mut out = [0.0; 2];
        dense.mass.product_into(&[1.0, -1.0], &mut out);
        assert_eq!(out, [1.0, -3.0]);
    }

    #[test]
    fn refuses_bad_shapes_and_values() {
        assert!(MassDenseLuClient::new(0, &[]).is_err());
        assert!(MassDenseLuClient::new(2, &[1.0, 0.0, 0.0]).is_err());
        assert!(MassDenseLuClient::new(1, &[f64::NAN]).is_err());
        assert!(MassStore::from_report(2, StageMass::Diagonal(&[1.0])).is_err());
        assert!(MassStore::from_report(2, StageMass::Dense(&[1.0, 2.0])).is_err());
    }

    #[test]
    fn factor_and_solve_the_pencil() {
        // M = [[2, 1], [0, 0]] (singular), J = [[-1, 0], [1, -1]], 1/(h gamma) = 4:
        // W = [[9, 4], [-1, 1]], W x = [13, 0] has x = [1, 1].
        let mut client = MassDenseLuClient::new(2, &[2.0, 1.0, 0.0, 0.0]).expect("mass");
        client
            .jacobian
            .as_mut_slice()
            .copy_from_slice(&[-1.0, 0.0, 1.0, -1.0]);
        let mut counters = WorkCounters::default();
        client.factor(4.0, &mut counters).expect("factor");
        let mut b = [13.0, 0.0];
        client.solve_in_place(&mut b, &mut counters).expect("solve");
        assert!((b[0] - 1.0).abs() < 1e-14 && (b[1] - 1.0).abs() < 1e-14);
        assert_eq!(counters.direct_factorizations, 1);
        assert_eq!(counters.direct_solve_calls, 1);
    }

    #[test]
    fn normal_cancellation_fast_path_never_disagrees_with_frexp() {
        let mut client = MassDenseLuClient::new(1, &[1.0]).expect("mass");
        let scales = [
            0.0,
            -0.0,
            f64::from_bits(1),
            f64::MIN_POSITIVE,
            NORMAL_FAST_FLOOR,
            (2.0 - f64::EPSILON) * f64::from_bits(((1023 - 512) as u64) << 52),
            1e-8,
            1.0,
            1.375,
            1e200,
            1e300,
            f64::MAX,
        ];
        let u_vals = [
            0.0,
            f64::from_bits(1),
            f64::MIN_POSITIVE,
            NORMAL_FAST_FLOOR,
            f64::from_bits(((1023 - 511) as u64) << 52),
            1.0,
            1.75,
            1e150,
            1e300,
        ];
        for &base in &scales {
            for &aux in &[f64::from_bits(((1023 - 511) as u64) << 52), 1.0, 1.25, 1e20] {
                client.f64_slab[4 * client.n] = base;
                client.aux_rhs_scale = aux;
                client.step_rtol = 1e-6;
                client.step_scale_configured = true;
                for &x_abs in &[0.0, 1e-12, 1.0, 1e200] {
                    let (eff_m, eff_e) = client.effective_scale_frexp(0, x_abs);
                    let s1 = base * aux;
                    let s2 = client.step_rtol * x_abs;
                    let eff = s1.max(s2);
                    for &u_kk in &u_vals {
                        let rhs_prod = u_kk * eff;
                        let rhs_prod_ok = s1.is_finite()
                            && s2.is_finite()
                            && eff >= NORMAL_FAST_FLOOR
                            && rhs_prod >= NORMAL_FAST_FLOOR
                            && rhs_prod.is_finite();
                        let mut bounds = vec![
                            0.0,
                            -0.0,
                            f64::from_bits(1),
                            f64::MIN_POSITIVE,
                            1e-300,
                            1.0,
                            1e15,
                            1e300,
                            f64::MAX,
                            f64::INFINITY,
                            f64::NAN,
                        ];
                        if rhs_prod_ok && (rhs_prod * (1.0 / (4.0 * U_MACH))).is_finite() {
                            let crit = rhs_prod / (4.0 * U_MACH);
                            bounds.push(f64::from_bits(crit.to_bits().saturating_sub(1)));
                            bounds.push(crit);
                            bounds.push(f64::from_bits(crit.to_bits().saturating_add(1)));
                        }
                        for &b in &bounds {
                            let fast_ok =
                                normal_cancellation_passes(b, 4.0 * U_MACH, rhs_prod, rhs_prod_ok);
                            let slow_res = if b == 0.0 {
                                None
                            } else if b.is_finite() && b > 0.0 {
                                let (bm, be) = frexp_pos(b);
                                cancellation_exceeds(bm, be, u_kk, eff_m, eff_e, CANCELLATION_TOL)
                            } else {
                                cancellation_exceeds(
                                    f64::INFINITY,
                                    0,
                                    u_kk,
                                    eff_m,
                                    eff_e,
                                    CANCELLATION_TOL,
                                )
                            };
                            if fast_ok {
                                assert!(
                                    slow_res.is_none(),
                                    "within-row fast path accepted a case rejected by frexp: base={base:e} aux={aux:e} x={x_abs:e} u={u_kk:e} b={b:e} slow={slow_res:?}"
                                );
                            }
                            let fast_rhs_ok =
                                normal_cancellation_passes(b, 16.0 * U_MACH, rhs_prod, rhs_prod_ok);
                            let slow_rhs_res = if b == 0.0 {
                                None
                            } else if b.is_finite() && b > 0.0 {
                                let (bm, be) = frexp_pos(b);
                                cancellation_exceeds(
                                    bm,
                                    be + 2,
                                    u_kk,
                                    eff_m,
                                    eff_e,
                                    CANCELLATION_TOL,
                                )
                            } else {
                                cancellation_exceeds(
                                    f64::INFINITY,
                                    0,
                                    u_kk,
                                    eff_m,
                                    eff_e,
                                    CANCELLATION_TOL,
                                )
                            };
                            if fast_rhs_ok {
                                assert!(
                                    slow_rhs_res.is_none(),
                                    "stage-rhs fast path accepted a case rejected by frexp: base={base:e} aux={aux:e} x={x_abs:e} u={u_kk:e} b={b:e} slow={slow_rhs_res:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn normal_floor_is_stricter_than_the_oracle_text() {
        let u = f64::from_bits(0.5f64.to_bits() - 1);
        let eff = 2.0 * f64::MIN_POSITIVE;
        for k in [49, 51] {
            let bound = 2.0f64.powi(-1022 + k);
            let s = 2.0f64.powi(-k);
            assert_eq!(s * bound, f64::MIN_POSITIVE);
            assert_eq!(u * eff, s * bound);
            assert!(cancellation_exceeds(bound, 51 - k, u, 1.0, -1021, 0.25).is_some());
            assert!(!normal_cancellation_passes(
                bound,
                s,
                u * eff,
                u * eff >= NORMAL_FAST_FLOOR
            ));
        }
    }

    #[test]
    fn rounded_slow_and_fast_are_not_exact_real_comparisons() {
        let u = 1.0 + f64::EPSILON;
        let eff = 1.0 - f64::EPSILON;
        let (m, e) = frexp_pos(eff);
        assert_eq!(u * eff, 1.0);
        assert!(cancellation_exceeds(2.0f64.powi(49), 2, u, m, e, 0.25).is_none());
        assert!(normal_cancellation_passes(
            2.0f64.powi(49),
            2.0f64.powi(-49),
            u * eff,
            true
        ));
    }

    #[test]
    fn overflowing_opposite_products_exercise_scaled_branch() {
        let a = 2.0f64.powi(600);
        let b = 2.0f64.powi(500);
        assert!((a * b).is_infinite());
        let (eta, d) = row_componentwise_residual_fast(&[a, -a], &[b, b], 0.0, 1.0e-14);
        assert_eq!(eta, Some(0.0));
        assert!(matches!(
            d,
            RowDenom::Scaled {
                mant: 1.0,
                exp: 1101
            }
        ));
    }

    #[test]
    fn nonfinite_has_priority_over_an_earlier_zero_pencil_row() {
        for n in [2usize, 64, 65, 180] {
            let mut m = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = 1.;
            }
            m[n + 1] = f64::MAX;
            let mut c = MassDenseLuClient::new(n, &m).unwrap();
            c.jacobian.as_mut_slice()[0] = 2.;
            let mut wc = WorkCounters::default();
            assert!(c.factor(2., &mut wc).is_err());
            let d = c.last_defect().unwrap();
            assert_eq!(d.kind, MassArithmeticDefectKind::AssemblyNonFinite);
            assert_eq!((d.row, d.col), (Some(1), Some(1)));
            assert!(c.solve_in_place(&mut vec![1.; n], &mut wc).is_err());
        }
    }

    // PLU first computes 1 - (1 - q), dropping the 2^-55 bit.
    // Test both LU implementations, then poison the assembly bound on purpose.
    #[test]
    fn diagonal_refinement_rechecks_original_rhs_bounds_and_counts_solves() {
        for n in [2, 65] {
            let mut m = vec![0.; n * n];
            for i in 0..n {
                m[i * n + i] = 1.;
            }
            let mut c = MassDenseLuClient::new(n, &m).unwrap();
            c.jacobian.as_mut_slice()[0] = 0.5;
            c.jacobian.as_mut_slice()[n] = -1.;
            c.configure_step_scales(1e-7, &[], 0., &vec![0.; n]);
            let mut wc = WorkCounters::default();
            c.factor(1., &mut wc).unwrap();
            let q = 2f64.powi(-26) + 2f64.powi(-55);
            let mut b = vec![0.; n];
            b[0] = q / 2.;
            b[1] = 1.;
            let original = b.clone();
            c.solve_in_place(&mut b, &mut wc).unwrap();
            assert_eq!(b[0], q);
            assert_eq!(wc.direct_solve_calls, 2);
            let mut easy = vec![0.; n];
            easy[1] = 1.;
            c.solve_in_place(&mut easy, &mut wc).unwrap();
            assert_eq!(wc.direct_solve_calls, 3);
            assert_eq!(easy[1], 1.);
            let mut bound = vec![0.; n];
            bound[0] = 1e30;
            c.observe_stage_rhs_assembly(&bound);
            assert!(c.solve_in_place(&mut original.clone(), &mut wc).is_err());
            assert_eq!(
                c.last_defect().unwrap().kind,
                MassArithmeticDefectKind::StageRhsCancellationLoss
            );
            assert!(c.solve_in_place(&mut easy, &mut wc).is_err());
        }
    }

    #[test]
    fn offdiagonal_singleton_reaches_the_postsolve_gate() {
        let mut c = MassDenseLuClient::new(3, &[0., 0., 0., 0., 1., 0., 0., 0., 1.]).unwrap();
        c.jacobian
            .as_mut_slice()
            .copy_from_slice(&[0., -1., 0., -1., 1., 0., 0., 0., 0.]);
        c.configure_step_scales(1., &[], 0., &[0.; 3]);
        c.factor(1., &mut WorkCounters::default()).unwrap();
        let cn = c.n;
        c.f64_slab[9 * cn..10 * cn].copy_from_slice(&[0., 0., 1.]);
        let (d, inv) = c
            .check_post_solve_safety(&[0., 1e-30, 1.], false)
            .unwrap_err();
        assert_eq!(
            d.kind,
            MassArithmeticDefectKind::ComponentwiseResidualExceeded
        );
        assert_eq!(d.row, Some(0));
        assert!(inv);
    }

    #[test]
    fn slice_all_finite_simd_and_scan_jacobian_exact_boundary() {
        let finite_edges = [
            0.0,
            -0.0,
            f64::from_bits(1),
            -f64::from_bits(1),
            f64::MIN_POSITIVE,
            -f64::MIN_POSITIVE,
            f64::MAX,
            -f64::MAX,
            1.0,
            -1.0,
        ];
        assert!(slice_all_finite_simd(&finite_edges));
        for bad in [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            f64::from_bits(0x7ff0_0000_0000_0001),
            f64::from_bits(0xfff8_0000_0000_0001),
        ] {
            for pos in 0..11 {
                let mut v = vec![0.0; 11];
                v[pos] = bad;
                assert!(!slice_all_finite_simd(&v));
                assert_eq!(find_first_nonfinite(&v).map(|(i, _)| i), Some(pos));
            }
        }
        let n = 19usize;
        let mut jac = vec![0.0; n * n];
        jac[0 * n + 17] = -1.0;
        jac[5 * n + 3] = 2.0;
        jac[5 * n + 11] = -3.0;
        jac[18 * n + 0] = -0.0;
        let mut ext = vec![(0, 0); n];
        assert!(scan_jacobian_finite_and_extents(n, &jac, &mut ext));
        assert_eq!(ext[0], (17, 18));
        assert_eq!(ext[5], (3, 12));
        assert_eq!(ext[18], (0, 0));
        jac[12 * n + 9] = f64::NEG_INFINITY;
        assert!(!scan_jacobian_finite_and_extents(n, &jac, &mut ext));
    }

    #[test]
    fn coupled_lu_factor_indexing_reconstructs_pw_in_place_and_faer() {
        for n in [8usize, 65usize] {
            let mut m = vec![0.0; n * n];
            let mut j = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = -1e-6 * ((i % 5 + 1) as f64);
                j[i * n + i] = 0.001 + 0.01 * ((i % 3) as f64);
            }
            // Coupled rank-deficient 2x2 capacitor blocks
            m[0 * n + 0] = -1e-6;
            m[0 * n + 1] = 1e-6;
            m[1 * n + 0] = 1e-6;
            m[1 * n + 1] = -1e-6;
            // Force non-trivial row pivoting in column 1
            j[2 * n + 1] = -25.0;
            j[2 * n + 2] = 25.0;
            j[1 * n + 1] = 0.25;
            j[1 * n + 2] = -0.25;

            let mut c = MassDenseLuClient::new(n, &m).unwrap();
            c.jacobian.as_mut_slice().copy_from_slice(&j);
            let mut wc = WorkCounters::default();
            let ihg = 4.0e4;
            c.factor(ihg, &mut wc).unwrap();

            // Verify P * W == L * U entrywise using exact same indexing as coupled_schur_residual_accurate
            let perm = if c.in_place {
                c.perm_small()
            } else {
                c.faer_in_place.as_ref().unwrap().perm_forward.as_slice()
            };
            for k in 0..n {
                let orig = perm[k];
                for col in 0..n {
                    let w_orig = m[orig * n + col] * ihg - j[orig * n + col];
                    let mut lu_val = 0.0_f64;
                    if c.in_place {
                        let ws = c.w.as_slice();
                        let row_end = c.row_end();
                        let l_start = c.l_start();
                        if col >= k && col <= row_end[k] {
                            lu_val += ws[k * n + col];
                        }
                        for r in l_start[k]..k {
                            if col >= r && col <= row_end[r] {
                                lu_val += ws[k * n + r] * ws[r * n + col];
                            }
                        }
                    } else {
                        let lu = &c.faer_in_place.as_ref().unwrap().lu;
                        if col >= k {
                            lu_val += lu[(k, col)];
                        }
                        for r in 0..k {
                            if col >= r {
                                lu_val += lu[(k, r)] * lu[(r, col)];
                            }
                        }
                    }
                    let scale = w_orig.abs().max(lu_val.abs()).max(1.0);
                    assert!(
                        (w_orig - lu_val).abs() <= 1e-12 * scale,
                        "P*W != L*U at n={n} k={k} orig={orig} col={col}: w={w_orig} lu={lu_val}"
                    );
                }
            }
        }
    }

    #[test]
    fn tridiag_exact_transitions_cleanly_and_preserves_solve_nonfinite_priority() {
        for n in [6usize, 65usize] {
            let mut m = vec![0.0; n * n];
            let mut j_tri = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = 1.0;
                j_tri[i * n + i] = -2.0;
                if i > 0 {
                    j_tri[i * n + (i - 1)] = 0.5;
                }
                if i + 1 < n {
                    j_tri[i * n + (i + 1)] = 0.5;
                }
            }
            let mut c = MassDenseLuClient::new(n, &m).unwrap();
            c.configure_step_scales(1e-8, &[], 1e-6, &vec![1.0; n]);
            c.jacobian.as_mut_slice().copy_from_slice(&j_tri);
            let mut wc = WorkCounters::default();
            c.factor(4.0, &mut wc).unwrap();
            assert_eq!(
                c.tridiag_prefix, n,
                "tridiagonal W at n={n} should set tridiag_prefix == n"
            );

            // Exact solution passes fast tridiagonal path.
            let mut rhs = vec![1.0; n];
            c.solve_in_place(&mut rhs, &mut wc).unwrap();
            assert_eq!(c.tridiag_prefix, n);

            // Folded SolveNonFinite priority: row 0 simultaneously has wrong finite value
            // (would fail ComponentwiseResidualExceeded) AND b[n-1] is NaN/Inf -> must report SolveNonFinite!
            for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                let mut corrupted = rhs.clone();
                corrupted[0] += 100.0;
                corrupted[n - 1] = bad;
                let (d, inv) = c
                    .check_post_solve_safety_with_base(&corrupted, false, false)
                    .unwrap_err();
                assert_eq!(d.kind, MassArithmeticDefectKind::SolveNonFinite);
                assert_eq!(d.row, Some(n - 1));
                assert!(!inv);
            }

            // Bordered DAE (wide constraint in row n-1 only): tridiag_prefix == n - 1.
            let mut j_bordered = j_tri.clone();
            j_bordered[(n - 1) * n] = -0.5;
            c.jacobian.as_mut_slice().copy_from_slice(&j_bordered);
            c.factor(4.0, &mut wc).unwrap();
            assert_eq!(
                c.tridiag_prefix,
                n - 1,
                "bordered DAE at n={n} should set tridiag_prefix == n - 1"
            );
            let mut rhs_bordered = vec![1.0; n];
            c.solve_in_place(&mut rhs_bordered, &mut wc).unwrap();
            let mut corrupted_b = rhs_bordered.clone();
            corrupted_b[0] += 100.0;
            corrupted_b[n - 1] = f64::INFINITY;
            let (d_b, inv_b) = c
                .check_post_solve_safety_with_base(&corrupted_b, false, false)
                .unwrap_err();
            assert_eq!(d_b.kind, MassArithmeticDefectKind::SolveNonFinite);
            assert_eq!(d_b.row, Some(n - 1));
            assert!(!inv_b);

            // Refactor with a non-tridiagonal entry in row 0 (col n-1): tridiag_prefix must turn 0!
            let mut j_wide = j_tri.clone();
            j_wide[n - 1] = -0.25;
            c.jacobian.as_mut_slice().copy_from_slice(&j_wide);
            c.factor(4.0, &mut wc).unwrap();
            assert_eq!(
                c.tridiag_prefix, 0,
                "wide support W in row 0 at n={n} must clear tridiag_prefix"
            );
            let mut rhs_wide = vec![1.0; n];
            c.solve_in_place(&mut rhs_wide, &mut wc).unwrap();
            // Late NaN still wins over row-0 finite residual failure on general path too!
            let mut corrupted = rhs_wide.clone();
            corrupted[0] += 100.0;
            corrupted[n - 1] = f64::NAN;
            let (d, inv) = c
                .check_post_solve_safety_with_base(&corrupted, false, false)
                .unwrap_err();
            assert_eq!(d.kind, MassArithmeticDefectKind::SolveNonFinite);
            assert_eq!(d.row, Some(n - 1));
            assert!(!inv);
        }
    }

    #[test]
    fn safe_lu_in_place_band_prefix_matches_full_scan_bit_for_bit() {
        let n = 16usize;
        let run_pair = |a_init: &[f64], prefix_len: usize| {
            let mut row_end_a = vec![0usize; n];
            let mut w_row_norm = vec![0.0_f64; n];
            for i in 0..n {
                let row = &a_init[i * n..(i + 1) * n];
                let (_, hi) = residual_extent(row);
                row_end_a[i] = hi.saturating_sub(1).max(i);
                w_row_norm[i] = row.iter().fold(0.0_f64, |acc, v| acc.max(v.abs()));
            }
            let mut a1 = a_init.to_vec();
            let mut piv1 = vec![0usize; n];
            let mut perm1 = vec![0usize; n];
            let mut re1 = row_end_a.clone();
            let mut ls1 = vec![n; n];
            let r1 = safe_lu_in_place(
                &mut a1,
                n,
                &mut piv1,
                &mut perm1,
                &mut re1,
                &mut ls1,
                &w_row_norm,
                prefix_len,
            );

            let mut a0 = a_init.to_vec();
            let mut piv0 = vec![0usize; n];
            let mut perm0 = vec![0usize; n];
            let mut re0 = row_end_a;
            let mut ls0 = vec![n; n];
            let r0 = safe_lu_in_place(
                &mut a0,
                n,
                &mut piv0,
                &mut perm0,
                &mut re0,
                &mut ls0,
                &w_row_norm,
                0,
            );

            assert_eq!(r1.is_ok(), r0.is_ok());
            match (&r1, &r0) {
                (Ok(()), Ok(())) => {
                    let bits1: Vec<u64> = a1.iter().map(|v| v.to_bits()).collect();
                    let bits0: Vec<u64> = a0.iter().map(|v| v.to_bits()).collect();
                    assert_eq!(bits1, bits0, "LU factor bits must match full scan exactly");
                    assert_eq!(piv1, piv0);
                    assert_eq!(perm1, perm0);
                    assert_eq!(re1, re0);
                    assert_eq!(ls1, ls0);
                }
                (Err(d1), Err(d0)) => {
                    assert_eq!(d1.kind, d0.kind);
                    assert_eq!(d1.row, d0.row);
                    assert_eq!(d1.col, d0.col);
                }
                _ => unreachable!(),
            }
        };

        // 1. Pure tridiagonal (prefix_len = n) with partial pivoting inside prefix (`p == k + 1`)
        let mut a_tri = vec![0.0_f64; n * n];
        for i in 0..n {
            a_tri[i * n + i] = if i % 3 == 0 { 0.5 } else { 4.0 };
            if i > 0 {
                a_tri[i * n + (i - 1)] = -2.0;
            }
            if i + 1 < n {
                a_tri[i * n + (i + 1)] = -1.0;
            }
        }
        run_pair(&a_tri, n);

        // 2. Bordered PDE-DAE (prefix_len = n - 1), no border pivot
        let mut a_border = a_tri.clone();
        a_border[(n - 1) * n] = -0.5;
        a_border[(n - 1) * n + (n - 2)] = -0.5;
        a_border[(n - 1) * n + (n - 1)] = 1.0;
        run_pair(&a_border, n - 1);

        // 3. Bordered PDE-DAE forcing pivot from border row (`p == n - 1 >= prefix_len`) at k = 0
        let mut a_border_piv = a_border.clone();
        a_border_piv[(n - 1) * n] = 20.0;
        a_border_piv[(n - 1) * n + 5] = -3.0;
        run_pair(&a_border_piv, n - 1);

        // 4. Singular tridiagonal prefix + subnormal pivot defect identity
        let mut a_sing = a_border.clone();
        a_sing[4 * n + 4] = 0.0;
        a_sing[5 * n + 4] = 0.0;
        a_sing[3 * n + 4] = 0.0;
        run_pair(&a_sing, n - 1);
    }

    #[test]
    fn h22_coupled_schur_3x3_counterexample_refused_unpermuted_and_permuted_and_64_65() {
        let eps = 2.0_f64.powi(-24);
        let delta = 2.0_f64.powi(-45);
        // Embed the exact Section 4.2 3x3 block (optionally row-permuted so P != I) into size n.
        for &(n, swap_rows_0_1) in &[
            (3usize, false),
            (3, true),
            (64, false),
            (65, false),
            (65, true),
        ] {
            let mut mass = vec![0.0_f64; n * n];
            for i in 0..n {
                mass[i * n + i] = 1.0;
            }
            let r0 = if swap_rows_0_1 { 1 } else { 0 };
            let r1 = if swap_rows_0_1 { 0 } else { 1 };
            let r2 = 2;
            mass[r0 * n + 0] = 1.0;
            mass[r0 * n + 1] = 1.0;
            mass[r0 * n + 2] = 0.0;
            mass[r1 * n + 0] = 0.5;
            mass[r1 * n + 1] = 0.0;
            mass[r1 * n + 2] = 1.0;
            mass[r2 * n + 0] = 0.0;
            mass[r2 * n + 1] = 0.25;
            mass[r2 * n + 2] = -0.5 + eps;

            let mut client = MassDenseLuClient::new(n, &mass).unwrap();
            let problem = OdeProblem::new(
                "h22_schur_3x3",
                n,
                std::sync::Arc::new(|_t: f64, _y: &[f64], out: &mut [f64]| {
                    out.fill(0.0);
                    Ok(())
                }),
                None,
                Some(std::sync::Arc::new(move |_t: f64, _y: &[f64]| {
                    Ok(DenseMatrix::zeros(n, n))
                })),
                None,
                None,
                true,
                None,
                None,
            )
            .unwrap();
            let mut counters = WorkCounters::default();
            let y0 = vec![0.0_f64; n];
            client.linearize(&problem, 0.0, &y0, &mut counters).unwrap();
            client.factor(1.0, &mut counters).unwrap();
            client.configure_step_scales(1.0e-7, &[], 0.0, &y0);

            // Mock x_hat = [0, 1, 0, 0, ...] with b = [1, delta, 1/4, 0, ...] (row-permuted to match W)
            let mut b = vec![0.0_f64; n];
            b[r0] = 1.0;
            b[r1] = delta;
            b[r2] = 0.25;
            let mut x_hat = vec![0.0_f64; n];
            x_hat[1] = 1.0;
            client.f64_slab[9 * n..10 * n].copy_from_slice(&b);
            let eta_tol = RESIDUAL_TOL_FACTOR * ((n + 1) as f64) * U_MACH;

            // Predicate challenge MUST refuse x_hat (true WRMS = 4.129530487142016 >> 0.25)
            assert!(
                !client.coupled_schur_forward_error_certified(&x_hat, eta_tol),
                "H22 certifier must reject 3x3 Schur amplification counterexample (n={n}, swap={swap_rows_0_1})"
            );

            // Also verify direct check_post_solve_safety rejects mock x_hat
            let err = client
                .check_post_solve_safety(&x_hat, false)
                .expect_err("post-solve safety must refuse 3x3 mock x_hat");
            assert_eq!(
                err.0.kind,
                MassArithmeticDefectKind::ComponentwiseResidualExceeded
            );

            // Separately verify actual Rust solve_in_place on W x = b (exact LU solve has residual ~ 0)
            let mut x_actual = b.clone();
            let actual_res = client.solve_in_place(&mut x_actual, &mut counters);
            assert!(
                actual_res.is_ok(),
                "actual exact LU solve on well-represented 3x3 system should succeed (n={n}, swap={swap_rows_0_1}): {actual_res:?}"
            );
            let z3 = delta / (2.0 * eps);
            let z2 = 2.0 * (z3 - delta);
            let z1 = -z2;
            assert!((x_actual[0] - z1).abs() < 1e-13);
            assert!((x_actual[1] - (1.0 + z2)).abs() < 1e-13);
            assert!((x_actual[2] - z3).abs() < 1e-13);
        }
    }

    #[test]
    fn h22_observe_rhs_copy_elision_state_machine_safe_across_all_call_orders() {
        let n = 4usize;
        let mut mass = vec![0.0_f64; n * n];
        for i in 0..n {
            mass[i * n + i] = 1.0;
        }
        let problem = OdeProblem::new(
            "h22_observe_order",
            n,
            std::sync::Arc::new(|_t: f64, _y: &[f64], out: &mut [f64]| {
                out.fill(0.0);
                Ok(())
            }),
            None,
            Some(std::sync::Arc::new(move |_t: f64, _y: &[f64]| {
                Ok(DenseMatrix::zeros(n, n))
            })),
            None,
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let y0 = [0.0; 4];

        // Repro 2A-i: stale leak / false rejection after observe -> set_auxiliary_rhs_scale -> solve
        let mut c1 = MassDenseLuClient::new(n, &mass).unwrap();
        let mut counters = WorkCounters::default();
        c1.linearize(&problem, 0.0, &y0, &mut counters).unwrap();
        c1.factor(1.0, &mut counters).unwrap();
        c1.configure_step_scales(1.0, &[], 0.0, &y0);
        c1.observe_stage_rhs_assembly(&[1.0e30; 4]);
        let mut b1 = [1.0; 4];
        assert!(c1.solve_in_place(&mut b1, &mut counters).is_err());
        c1.factor(1.0, &mut counters).unwrap();
        c1.observe_stage_rhs_assembly(&[1.0; 4]);
        c1.set_auxiliary_rhs_scale(0.99);
        let mut b2 = [1.0; 4];
        assert!(
            c1.solve_in_place(&mut b2, &mut counters).is_ok(),
            "Repro 2A-i must not falsely reject safe bq after aux update"
        );

        // Repro 2A-ii: silent bypass via observe -> set_auxiliary_rhs_scale(1e-20) -> solve
        let mut c2 = MassDenseLuClient::new(n, &mass).unwrap();
        c2.linearize(&problem, 0.0, &y0, &mut counters).unwrap();
        c2.factor(1.0, &mut counters).unwrap();
        c2.configure_step_scales(1.0, &[], 0.0, &y0);
        c2.observe_stage_rhs_assembly(&[1.0e10; 4]);
        c2.set_auxiliary_rhs_scale(1.0e-20);
        let mut b3 = [0.0; 4];
        assert!(
            c2.solve_in_place(&mut b3, &mut counters).is_err(),
            "Repro 2A-ii must refuse StageRhsCancellationLoss after tightening aux"
        );

        // Repro 2B: silent bypass via observe -> configure_step_scales(1e-20) -> solve
        let mut c3 = MassDenseLuClient::new(n, &mass).unwrap();
        c3.linearize(&problem, 0.0, &y0, &mut counters).unwrap();
        c3.factor(1.0, &mut counters).unwrap();
        c3.configure_step_scales(1.0, &[], 0.0, &y0);
        c3.observe_stage_rhs_assembly(&[1.0e10; 4]);
        c3.configure_step_scales(1.0e-20, &[], 0.0, &y0);
        let mut b4 = [0.0; 4];
        assert!(
            c3.solve_in_place(&mut b4, &mut counters).is_err(),
            "Repro 2B must refuse StageRhsCancellationLoss after tightening step scales"
        );
    }
}
