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
//! driver's own summation order; with the identity diagonal the run is bit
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

/// Componentwise backward-error estimate with a row-local exponent fallback.
/// An unrelated large solution component must not mask a residual in this row.
/// The fallback truncates terms >100 binary orders below the largest term,
/// and is an estimate, not an exact accumulator or a forward-error certificate.
fn row_componentwise_residual(w_row: &[f64], x: &[f64], bi: f64) -> (f64, f64, i32) {
    let mut sum = 0.0_f64;
    let mut abs_sum = 0.0_f64;
    let mut any_nonzero_pair = false;
    for (&w_ij, &x_j) in w_row.iter().zip(x.iter()) {
        if w_ij != 0.0 && x_j != 0.0 {
            any_nonzero_pair = true;
            let p = w_ij * x_j;
            sum += p;
            abs_sum += p.abs();
        }
    }
    let den_comp = bi.abs() + abs_sum;
    let comp_safe = den_comp >= MIN_SAFE_SCALE || (bi == 0.0 && !any_nonzero_pair);
    if sum.is_finite() && den_comp.is_finite() && comp_safe {
        let eta = if den_comp == 0.0 {
            0.0
        } else {
            (bi - sum).abs() / den_comp
        };
        let (dm, de) = if den_comp == 0.0 {
            (0.0, 0)
        } else {
            frexp_pos(den_comp)
        };
        return (eta, dm, de);
    }

    // Exponent-split rescaling for extreme overflow or subnormal underflow rows.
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

/// Bit-identical partial-pivoting LU for `n <= RODAS5P_FAST_SMALL_LU_MAX` with
/// explicit Candidate A checks (non-finite, underflow pivot, multiplier loss) and
/// row-permutation tracking `perm_small`.
fn safe_lu_in_place(
    a: &mut [f64],
    n: usize,
    pivots: &mut [usize],
    perm_small: &mut [usize],
    row_end: &mut [usize],
    l_start: &mut [usize],
    w_row_norm: &[f64],
) -> Result<(), MassArithmeticDefect> {
    for (i, slot) in perm_small.iter_mut().enumerate() {
        *slot = i;
    }
    for k in 0..n {
        let mut p = k;
        let first = a[k * n + k];
        if !first.is_finite() {
            return Err(MassArithmeticDefect {
                kind: MassArithmeticDefectKind::EliminationNonFinite,
                row: Some(perm_small[k]),
                col: Some(k),
                metric: first,
                threshold: f64::MAX,
            });
        }
        let mut max = first.abs();
        for i in k + 1..n {
            let entry = a[i * n + k];
            if !entry.is_finite() {
                return Err(MassArithmeticDefect {
                    kind: MassArithmeticDefectKind::EliminationNonFinite,
                    row: Some(perm_small[i]),
                    col: Some(k),
                    metric: entry,
                    threshold: f64::MAX,
                });
            }
            let v = entry.abs();
            if v > max {
                max = v;
                p = i;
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
        }
        let pivot_end = row_end[k];
        let (top, bottom) = a.split_at_mut((k + 1) * n);
        let pivot_row = &top[k * n + k..k * n + pivot_end + 1];
        let pivot = pivot_row[0];
        let u_off_max = pivot_row[1..]
            .iter()
            .fold(0.0_f64, |acc, v| acc.max(v.abs()));
        for (offset, row) in bottom.chunks_exact_mut(n).enumerate() {
            let aik = row[k];
            if aik == 0.0 {
                continue;
            }
            let i = k + 1 + offset;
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
                if schur_update_significant(aik.abs(), u_off_max, pivot.abs(), w_row_norm[orig_row])
                {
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
                if (!recon_err.is_finite() || recon_err > limit)
                    && schur_update_significant(
                        aik.abs(),
                        u_off_max,
                        pivot.abs(),
                        w_row_norm[orig_row],
                    )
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
                    *bq = (0.25 * m.abs()) * v.abs();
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
                    *o += m * v;
                    *bq += (0.25 * m.abs()) * v.abs();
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
        w_assembled: &mut [f64],
        w_row_norm: &mut [f64],
        span: &mut [(usize, usize)],
    ) -> Result<(), MassArithmeticDefect> {
        self.factored = false;
        let jac = jacobian.as_slice();
        match mass {
            MassStore::Diagonal(d) => {
                for (j, &diag_m) in d.iter().enumerate() {
                    let col = self.lu.col_as_slice_mut(j);
                    for (i, w_ij) in col.iter_mut().enumerate() {
                        *w_ij = -jac[i * n + j];
                    }
                    col[j] += diag_m * inv_h_gamma;
                }
            }
            MassStore::Dense(m) => {
                for j in 0..n {
                    let col = self.lu.col_as_slice_mut(j);
                    for (i, w_ij) in col.iter_mut().enumerate() {
                        let idx = i * n + j;
                        *w_ij = m[idx] * inv_h_gamma - jac[idx];
                    }
                }
            }
            MassStore::Banded { .. } | MassStore::SparseCsc { .. } => {
                unreachable!("MassDenseLuClient stores Diagonal or Dense mass only");
            }
        }

        if safety_mode == MassSafetyMode::SafeDefault {
            // Copy assembled W into row-major storage and run entry/row range checks.
            for j in 0..n {
                let col = self.lu.col_as_slice(j);
                for (i, &w_ij) in col.iter().enumerate() {
                    if !w_ij.is_finite() {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::AssemblyNonFinite,
                            row: Some(i),
                            col: Some(j),
                            metric: w_ij,
                            threshold: f64::MAX,
                        });
                    }
                    w_assembled[i * n + j] = w_ij;
                }
            }
            validate_assembled_rows(n, mass, jac, inv_h_gamma, w_assembled, w_row_norm, span)?;
        } else {
            for j in 0..n {
                for (i, &x) in self.lu.col_as_slice(j).iter().enumerate() {
                    if !x.is_finite() {
                        return Err(MassArithmeticDefect {
                            kind: MassArithmeticDefectKind::AssemblyNonFinite,
                            row: Some(i),
                            col: Some(j),
                            metric: x,
                            threshold: f64::MAX,
                        });
                    }
                }
            }
        }

        faer_lu_factor::lu_in_place(
            self.lu.as_mut(),
            &mut self.perm_forward,
            &mut self.perm_inverse,
            self.par,
            MemStack::new(&mut self.factor_scratch),
            Default::default(),
        );

        for j in 0..n {
            let col = self.lu.col_as_slice(j);
            for (i, &x) in col.iter().enumerate() {
                if !x.is_finite() {
                    return Err(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::EliminationNonFinite,
                        row: Some(self.perm_forward[i]),
                        col: Some(j),
                        metric: x,
                        threshold: f64::MAX,
                    });
                }
            }
            let piv = col[j].abs();
            let min_piv = if safety_mode == MassSafetyMode::SafeDefault {
                MIN_SAFE_SCALE
            } else {
                0.0
            };
            if piv == 0.0 || (safety_mode == MassSafetyMode::SafeDefault && piv < min_piv) {
                return Err(MassArithmeticDefect {
                    kind: MassArithmeticDefectKind::ZeroOrUnderflowPivot,
                    row: Some(self.perm_forward[j]),
                    col: Some(j),
                    metric: piv,
                    threshold: min_piv,
                });
            }
        }

        if safety_mode == MassSafetyMode::SafeDefault {
            // Check column-0 elimination multipliers directly against assembled W,
            // gated by Higham's Schur-complement significance condition.
            let pivot0 = self.lu[(0, 0)];
            let mut u0_off_max = 0.0_f64;
            for j in 1..n {
                u0_off_max = u0_off_max.max(self.lu[(0, j)].abs());
            }
            for i in 1..n {
                let orig_row = self.perm_forward[i];
                let w_i0 = w_assembled[orig_row * n];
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
            for k in 1..n {
                let col = self.lu.col_as_slice(k);
                let mut has_subnormal = false;
                for &l_ik in col.iter().skip(k + 1) {
                    if l_ik != 0.0 && l_ik.abs() < f64::MIN_POSITIVE {
                        has_subnormal = true;
                        break;
                    }
                }
                if !has_subnormal {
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

        self.factored = true;
        Ok(())
    }

    fn solve_in_place(&mut self, n: usize, b: &mut [f64]) -> CoreResult<()> {
        if !self.factored {
            return Err(not_factored());
        }
        if !b.iter().all(|x| x.is_finite()) {
            return Err(CoreError::NonFinite("LU RHS contains NaN/Inf".into()));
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
        if b.iter().all(|v| v.is_finite()) {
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

/// Validate mass entry range, shifted mass range, and row cancellation on assembled `W`,
/// recording `w_row_norm[i] = max_j |W_ij|`.
fn validate_assembled_rows(
    n: usize,
    mass: &MassStore,
    jac: &[f64],
    inv_h_gamma: f64,
    w_assembled: &[f64],
    w_row_norm: &mut [f64],
    span: &mut [(usize, usize)],
) -> Result<(), MassArithmeticDefect> {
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
                let w_row = &w_assembled[i * n..(i + 1) * n];
                let mut row_max_w = 0.0_f64;
                // Only the diagonal can cancel J for diagonal M. Elsewhere
                // W = -J, so zeros outside this interval cannot change either max.
                let (lo, hi) = residual_extent(w_row);
                span[i] = (lo, hi);
                row_max_op = row_max_op.max(j_row[i].abs());
                for &v in &w_row[lo..hi] {
                    row_max_w = row_max_w.max(v.abs());
                }
                // Off-diagonal magnitudes are identical in J and W.
                for &v in &j_row[lo..hi] {
                    row_max_op = row_max_op.max(v.abs());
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
                w_row_norm[i] = row_max_w;
            }
        }
        MassStore::Dense(m) => {
            for i in 0..n {
                let m_row = &m[i * n..(i + 1) * n];
                let j_row = &jac[i * n..(i + 1) * n];
                let w_row = &w_assembled[i * n..(i + 1) * n];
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
                span[i] = residual_extent(w_row);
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
    pivots: Vec<usize>,
    row_end: Vec<usize>,
    l_start: Vec<usize>,
    in_place: bool,
    in_place_factored: bool,
    faer_in_place: Option<FaerInPlaceLu>,
    /// Preallocated Candidate A buffers (zero hot-loop heap allocations).
    w_assembled: Vec<f64>,
    w_row_norm: Vec<f64>,
    // Half-open bounds in original (not LU-permuted) row order. Rebuilt on
    // every successful factor, independent of the Jacobian's advertised band.
    residual_span: Vec<(usize, usize)>,
    perm_small: Vec<usize>,
    rhs_saved: Vec<f64>,
    rhs_abs_bound_quarter: Vec<f64>,
    step_base_scale: Vec<f64>,
    step_rtol: f64,
    step_scale_configured: bool,
    aux_rhs_scale: f64,
    rhs_bound_valid: bool,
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
            MassStore::from_report(
                n,
                StageMass::Diagonal(&(0..n).map(|i| mass[i * n + i]).collect::<Vec<_>>()),
            )?
        } else {
            MassStore::from_report(n, StageMass::Dense(mass))?
        };
        let in_place = n <= RODAS5P_FAST_SMALL_LU_MAX;
        let extents = if in_place { n } else { 0 };
        let safe = safety_mode == MassSafetyMode::SafeDefault;
        Ok(Self {
            n,
            mass: store,
            safety_mode,
            jacobian: DenseMatrix::zeros(n, n),
            w: DenseMatrix::zeros(extents, extents),
            pivots: vec![0; extents],
            row_end: vec![0; extents],
            l_start: vec![n; extents],
            in_place,
            in_place_factored: false,
            faer_in_place: (!in_place).then(|| FaerInPlaceLu::new(n)),
            w_assembled: if safe { vec![0.0; n * n] } else { Vec::new() },
            w_row_norm: if safe { vec![0.0; n] } else { Vec::new() },
            residual_span: if safe { vec![(0, 0); n] } else { Vec::new() },
            perm_small: if safe && in_place {
                (0..n).collect()
            } else {
                Vec::new()
            },
            rhs_saved: if safe { vec![0.0; n] } else { Vec::new() },
            rhs_abs_bound_quarter: if safe { vec![0.0; n] } else { Vec::new() },
            step_base_scale: if safe { vec![0.0; n] } else { Vec::new() },
            step_rtol: 0.0,
            step_scale_configured: false,
            aux_rhs_scale: 1.0,
            rhs_bound_valid: false,
            last_defect: None,
        })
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
        self.rhs_bound_valid = false;
        self.aux_rhs_scale = 1.0;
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
            if let Some((idx, &val)) = self
                .jacobian
                .as_slice()
                .iter()
                .enumerate()
                .find(|(_, v)| !v.is_finite())
            {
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
                if let Some((idx, &val)) = target.iter().enumerate().find(|(_, v)| !v.is_finite()) {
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
                self.w_assembled.copy_from_slice(target);
                if let Err(defect) = validate_assembled_rows(
                    n,
                    &self.mass,
                    self.jacobian.as_slice(),
                    inv_h_gamma,
                    &self.w_assembled,
                    &mut self.w_row_norm,
                    &mut self.residual_span,
                ) {
                    return Err(self.record_defect(defect, false));
                }
                for (i, &(_, end)) in self.residual_span.iter().enumerate() {
                    let last = end - 1; // zero rows were rejected above
                    self.row_end[i] = last.max(i);
                    self.l_start[i] = n;
                }
                if let Err(defect) = safe_lu_in_place(
                    target,
                    n,
                    &mut self.pivots,
                    &mut self.perm_small,
                    &mut self.row_end,
                    &mut self.l_start,
                    &self.w_row_norm,
                ) {
                    return Err(self.record_defect(defect, false));
                }
            } else {
                for (i, row) in target.chunks_exact(n).enumerate() {
                    let last = row.iter().rposition(|v| *v != 0.0).unwrap_or(0);
                    self.row_end[i] = last.max(i);
                    self.l_start[i] = n;
                }
                lu_research::zero_skipping(
                    target,
                    n,
                    &mut self.pivots,
                    &mut self.row_end,
                    &mut self.l_start,
                )?;
            }
            if self.safety_mode == MassSafetyMode::SafeDefault && self.step_scale_configured {
                for k in 0..n {
                    let u_kk = self.w.as_slice()[k * n + k].abs();
                    let s_k = self.step_base_scale[k];
                    if u_kk > 0.0 && u_kk.is_finite() && s_k > 0.0 && s_k.is_finite() {
                        let (_, eu) = frexp_pos(u_kk);
                        let (_, es) = frexp_pos(s_k);
                        if eu + es < MIN_SAFE_EXP {
                            return Err(self.record_defect(
                                MassArithmeticDefect {
                                    kind: MassArithmeticDefectKind::StageRhsQuantizationRisk,
                                    row: Some(self.perm_small[k]),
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
        } else if let Some(faer) = self.faer_in_place.as_mut() {
            if let Err(defect) = faer.assemble_and_factor(
                n,
                &self.mass,
                &self.jacobian,
                inv_h_gamma,
                self.safety_mode,
                &mut self.w_assembled,
                &mut self.w_row_norm,
                &mut self.residual_span,
            ) {
                return Err(self.record_defect(defect, false));
            }
            if self.safety_mode == MassSafetyMode::SafeDefault && self.step_scale_configured {
                for k in 0..n {
                    let u_kk = faer.lu[(k, k)].abs();
                    let s_k = self.step_base_scale[k];
                    if u_kk > 0.0 && u_kk.is_finite() && s_k > 0.0 && s_k.is_finite() {
                        let (_, eu) = frexp_pos(u_kk);
                        let (_, es) = frexp_pos(s_k);
                        if eu + es < MIN_SAFE_EXP {
                            faer.factored = false;
                            let orig_row = faer.perm_forward[k];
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
        }
        Ok(())
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        let n = self.n;
        if b.len() != n {
            self.rhs_bound_valid = false;
            return Err(CoreError::Dimension(
                "mass stage solve shape mismatch".into(),
            ));
        }
        counters.direct_solve_calls += 1;
        let rhs_bound_valid = self.rhs_bound_valid;
        self.rhs_bound_valid = false;

        let factored = if self.in_place {
            self.in_place_factored
        } else {
            self.faer_in_place.as_ref().is_some_and(|f| f.factored)
        };
        if !factored {
            return Err(not_factored());
        }

        if let Some((i, &val)) = b.iter().enumerate().find(|(_, v)| !v.is_finite()) {
            if self.safety_mode == MassSafetyMode::SafeDefault {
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
            return Err(CoreError::NonFinite("LU RHS contains NaN/Inf".into()));
        }

        let safe = self.safety_mode == MassSafetyMode::SafeDefault;
        if safe {
            self.rhs_saved.copy_from_slice(b);
        }

        if self.in_place {
            lu_research::solve(
                self.w.as_slice(),
                n,
                &self.pivots,
                &self.row_end,
                &self.l_start,
                b,
            );
            if let Some((i, &val)) = b.iter().enumerate().find(|(_, v)| !v.is_finite()) {
                if safe {
                    return Err(self.record_defect(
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
                return Err(CoreError::LinearSolve("LU produced NaN/Inf".into()));
            }
        } else {
            let Some(faer) = self.faer_in_place.as_mut() else {
                return Err(not_factored());
            };
            if let Err(err) = faer.solve_in_place(n, b) {
                if safe {
                    self.last_defect = Some(MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::SolveNonFinite,
                        row: None,
                        col: None,
                        metric: f64::INFINITY,
                        threshold: f64::MAX,
                    });
                }
                return Err(err);
            }
        }

        if !safe {
            return Ok(());
        }

        let eta_tol = RESIDUAL_TOL_FACTOR * ((n + 1) as f64) * U_MACH;
        let check_cancel = self.step_scale_configured;
        for k in 0..n {
            let (orig_row, u_kk) = if self.in_place {
                (self.perm_small[k], self.w.as_slice()[k * n + k].abs())
            } else {
                let faer = self.faer_in_place.as_ref().expect("faer");
                (faer.perm_forward[k], faer.lu[(k, k)].abs())
            };
            let (start, end) = self.residual_span[orig_row];
            let w_row = &self.w_assembled[orig_row * n + start..orig_row * n + end];
            let (eta, den_mant, den_exp) =
                row_componentwise_residual(w_row, &b[start..end], self.rhs_saved[orig_row]);
            // A singleton algebraic equation has a direct solution. Near a
            // zero boundary a tiny absolute LU error can have unit relative
            // residual. Require BOTH the old normwise gate and a local
            // forward check. Never use this exception on coupled equations.
            let fails = !eta.is_finite() || eta > eta_tol;
            let checked_boundary = fails
                && eta.is_finite()
                && check_cancel
                && start == orig_row
                && end == start + 1
                && matches!(&self.mass, MassStore::Diagonal(d) if d[orig_row]==0.0)
                && self.singleton_accurate(orig_row, w_row[0], b, eta_tol);
            if fails && !checked_boundary {
                self.invalidate_factors();
                return Err(self.record_defect(
                    MassArithmeticDefect {
                        kind: MassArithmeticDefectKind::ComponentwiseResidualExceeded,
                        row: Some(orig_row),
                        col: Some(k),
                        metric: eta,
                        threshold: eta_tol,
                    },
                    false,
                ));
            }
            if check_cancel {
                let (eff_mant, eff_exp) = self.effective_scale_frexp(k, b[k].abs());
                if let Some(ratio) = cancellation_exceeds(
                    den_mant,
                    den_exp,
                    u_kk,
                    eff_mant,
                    eff_exp,
                    CANCELLATION_TOL,
                ) {
                    return Err(self.record_defect(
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
                if rhs_bound_valid {
                    let bq = self.rhs_abs_bound_quarter[orig_row];
                    if bq != 0.0 {
                        let (bm, be) = if bq.is_finite() {
                            let (m, e) = frexp_pos(bq);
                            (m, e + 2)
                        } else {
                            (f64::INFINITY, 0)
                        };
                        if let Some(ratio) =
                            cancellation_exceeds(bm, be, u_kk, eff_mant, eff_exp, CANCELLATION_TOL)
                        {
                            return Err(self.record_defect(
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
                }
            }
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
        if atol_vector.len() == self.n {
            for (slot, (&ai, &yi)) in self
                .step_base_scale
                .iter_mut()
                .zip(atol_vector.iter().zip(y.iter()))
            {
                *slot = ai + self.step_rtol * yi.abs();
            }
        } else {
            for (slot, &yi) in self.step_base_scale.iter_mut().zip(y.iter()) {
                *slot = atol + self.step_rtol * yi.abs();
            }
        }
        self.step_scale_configured = true;
    }

    fn set_auxiliary_rhs_scale(&mut self, scale: f64) {
        self.aux_rhs_scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
    }

    fn observe_stage_rhs_assembly(&mut self, rhs_abs_bound_quarter: &[f64]) {
        if self.safety_mode != MassSafetyMode::SafeDefault || rhs_abs_bound_quarter.len() != self.n
        {
            self.rhs_bound_valid = false;
            return;
        }
        self.rhs_abs_bound_quarter
            .copy_from_slice(rhs_abs_bound_quarter);
        self.rhs_bound_valid = true;
    }
}

impl MassDenseLuClient {
    fn singleton_accurate(&self, i: usize, w: f64, x: &[f64], tol: f64) -> bool {
        let rhs = self.rhs_saved[i];
        let direct = rhs / w;
        let scale = self.step_base_scale[i] * self.aux_rhs_scale;
        let bound = tol * scale;
        if !(bound.is_normal()
            && bound > 0.0
            && (rhs == 0.0 || direct.is_normal())
            && (direct - x[i]).abs() <= bound)
        {
            return false;
        }
        let x_max = x.iter().fold(0.0_f64, |a, v| a.max(v.abs()));
        let denom = rhs.abs() + w.abs() * x_max;
        denom.is_finite() && denom >= MIN_SAFE_SCALE && (rhs - w * x[i]).abs() / denom <= tol
    }

    /// Overflow/underflow-safe normalized `(mant, exp)` of
    /// `max(aux_rhs_scale * step_base_scale[k], step_rtol * x_abs)`.
    fn effective_scale_frexp(&self, k: usize, x_abs: f64) -> (f64, i32) {
        let base = self.step_base_scale[k];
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
}
