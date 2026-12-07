//! Weighted self-adjointness and negative-semidefiniteness (NSD) certification for wide-stencil
//! (`r = 2`) linear [`MolOperator`]s.
//!
//! Legacy Gershgorin row-dominance checks ([`crate::mol::certify_weighted_self_adjoint`]) fail on
//! fourth-order `r = 2` stencils because the distance-2 coefficients have opposite sign to the
//! nearest-neighbor coefficients, breaking `|S_{ii}| >= sum_{j != i} |S_{ij}|` even though
//! `-S = -(H L + (H L)^T) / 2` is positive semidefinite.
//!
//! This module provides three complementary, mathematically exact certificates:
//!
//! * [`certify_weighted_self_adjoint_nsd`]: checks exact CSC weighted symmetry (`<= 64 * EPSILON`)
//!   and certifies `-S >= 0` by banded or dense symmetric `LDL^T` factorization of the shifted
//!   matrix `K(sigma) = -S + sigma H` with `sigma = 64 * EPSILON * ||S||_inf / min_i w_i`.
//! * [`certify_separable_axis_nsd`]: certifies arbitrarily large [`CartesianLaplacian4Sbp`] grids
//!   via Kronecker-sum per-axis 1D weighted symmetry and `LDL^T` factorization.
//! * [`certify_pair_conductance_nsd`] and [`certify_sphere_fv4_nsd`]: proves `-S_theta >= 0`
//!   in `O(N_t)` via the algebraic sum-of-squares bound
//!   `c_tilde_k = c1_k + 2 min(0, c2_{k-1}) + 2 min(0, c2_k) >= 0`.

use super::cartesian_sbp::{Axis1dR2, CartesianLaplacian4Sbp, axis_1d_r2_row};
use super::sphere_fv4::SphereLaplacian4Fv;
use crate::mol::{Boundary, MolOperator};

/// Relative weighted symmetry tolerance matching [`crate::mol::certify_weighted_self_adjoint`].
const SYMMETRY_TOLERANCE: f64 = 64.0 * f64::EPSILON;

/// Maximum matrix dimension allowed for dense `LDL^T` factorization (`2048 x 2048 ~ 32 MiB`).
const MAX_DENSE_FACTOR_DIM: usize = 2048;

/// Maximum half-bandwidth eligible for fast banded `LDL^T` storage.
const MAX_BANDED_HALF_WIDTH: usize = 256;

/// Maximum number of `f64` entries in banded storage (`4 Mi entries = 32 MiB`).
const MAX_BANDED_STORAGE: usize = 4_194_304;

/// Certification algorithm used to witness `-H L >= 0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NsdCertificationMethod {
    /// Banded symmetric `LDL^T` factorization of `K(sigma) = -S + sigma H`.
    BandedLdlT,
    /// Dense symmetric `LDL^T` factorization of `K(sigma) = -S + sigma H`.
    DenseLdlT,
    /// Separable Kronecker-sum per-axis 1D weighted symmetry and `LDL^T` certification.
    SeparableAxisKronecker,
    /// Algebraic sum-of-squares pair-conductance certification in `O(N_t)`.
    PairConductanceSos,
}

/// Weighted self-adjointness and negative-semidefiniteness certificate for a linear operator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StructureNsdCertificate {
    /// Largest relative symmetry defect `|w_i L_ij - w_j L_ji| / max(|w_i L_ij|, |w_j L_ji|)`.
    pub symmetry_defect: f64,
    /// Relative symmetry tolerance (`64 * f64::EPSILON`).
    pub symmetry_tolerance: f64,
    /// Shift `sigma >= 0` applied to `K(sigma) = -S + sigma H` (`0.0` for algebraic SOS proofs).
    pub shift_sigma: f64,
    /// Minimum pivot `D_i` across factorizations, or minimum effective conductance `c_tilde_k`.
    pub min_pivot: f64,
    /// Certification method that produced this witness.
    pub method: NsdCertificationMethod,
}

/// Why weighted NSD certification refused an operator.
#[derive(Clone, Debug, PartialEq)]
pub enum StructureNsdRefusal {
    /// The operator is nonlinear; no state-independent certificate exists.
    Nonlinear,
    /// Jacobian evaluation failed or produced non-finite / out-of-range weighted values.
    Evaluation(String),
    /// Weighted symmetry `w_i L_ij = w_j L_ji` failed beyond `64 * f64::EPSILON`.
    Asymmetric {
        /// Offending row index.
        row: usize,
        /// Offending column index.
        col: usize,
        /// Relative symmetry defect.
        defect: f64,
    },
    /// The shifted symmetric matrix `K(sigma) = -S + sigma H` failed positivity (nonpositive
    /// pivot), or an effective pair conductance was negative.
    Indefinite {
        /// Pivot index (or face index for pair-conductance checks).
        pivot_index: usize,
        /// Nonpositive pivot or conductance value.
        pivot_value: f64,
    },
    /// Operator dimension exceeds the direct dense/banded factorization guard; use
    /// [`certify_separable_axis_nsd`] or [`certify_sphere_fv4_nsd`] for large structured grids.
    DimensionExceedsFactorLimit {
        /// Operator dimension.
        dimension: usize,
        /// Direct dense factorization dimension limit.
        limit: usize,
    },
}

#[inline]
fn weighted_entry(weight: f64, value: f64) -> Result<f64, StructureNsdRefusal> {
    let prod = weight * value;
    if !prod.is_finite() || (value != 0.0 && prod == 0.0) {
        return Err(StructureNsdRefusal::Evaluation(
            "weighted entry outside binary64 range".into(),
        ));
    }
    Ok(prod)
}

/// Unpivoted symmetric banded `LDL^T` factorization on lower half-band storage.
///
/// Column `j` stores entries `(i, j)` for `j <= i <= min(n - 1, j + band)` at
/// `ab[j * (band + 1) + (i - j)]`. Returns `Ok(min_pivot)` iff every pivot `D_j > 0` and finite.
fn banded_ldlt_min_pivot(n: usize, band: usize, ab: &mut [f64]) -> Result<f64, (usize, f64)> {
    let stride = band + 1;
    let mut min_pivot = f64::INFINITY;
    for j in 0..n {
        let j_base = j * stride;
        let d_j = ab[j_base];
        if !d_j.is_finite() || d_j <= 0.0 {
            return Err((j, d_j));
        }
        min_pivot = min_pivot.min(d_j);
        let inv_d = 1.0 / d_j;
        let i_max = (j + band).min(n - 1);
        for i in (j + 1)..=i_max {
            let v_i = ab[j_base + (i - j)];
            if v_i == 0.0 {
                continue;
            }
            let l_ij = v_i * inv_d;
            let i_base = i * stride;
            for k in i..=i_max {
                ab[i_base + (k - i)] -= l_ij * ab[j_base + (k - j)];
            }
        }
    }
    Ok(min_pivot)
}

/// Certifies weighted self-adjointness (`H L = L^T H`) and negative semidefiniteness
/// (`-H L >= 0`) of any linear [`MolOperator`] via shifted symmetric `LDL^T` factorization of
/// `K(sigma) = -S + sigma H`.
///
/// Allocates; intended as an offline/setup diagnostic, not a step-loop call.
pub fn certify_weighted_self_adjoint_nsd(
    op: &dyn MolOperator,
) -> Result<StructureNsdCertificate, StructureNsdRefusal> {
    let structure = op.structure();
    if !structure.is_linear() {
        return Err(StructureNsdRefusal::Nonlinear);
    }
    let n = structure.dimension();
    if n == 0 {
        return Ok(StructureNsdCertificate {
            symmetry_defect: 0.0,
            symmetry_tolerance: SYMMETRY_TOLERANCE,
            shift_sigma: 0.0,
            min_pivot: 0.0,
            method: NsdCertificationMethod::BandedLdlT,
        });
    }

    let pattern = structure.pattern();
    let w = structure.weights();
    let w_min = w.iter().copied().fold(f64::INFINITY, f64::min);
    if !w_min.is_finite() || w_min <= 0.0 {
        return Err(StructureNsdRefusal::Evaluation(
            "quadrature weights must be positive and finite".into(),
        ));
    }

    let mut values = vec![0.0; pattern.nnz()];
    let zero = vec![0.0; n];
    op.jacobian_values_into(0.0, &zero, &mut values)
        .map_err(|e| StructureNsdRefusal::Evaluation(e.to_string()))?;
    if !values.iter().all(|v| v.is_finite()) {
        return Err(StructureNsdRefusal::Evaluation(
            "non-finite Jacobian value".into(),
        ));
    }

    let mut symmetry_defect = 0.0f64;
    let mut row_abs_sum = vec![0.0; n];
    for col in 0..n {
        for k in pattern.col_ptr()[col]..pattern.col_ptr()[col + 1] {
            let row = pattern.row_idx()[k];
            let a = weighted_entry(w[row], values[k])?;
            if row == col {
                row_abs_sum[row] += a.abs();
                continue;
            }
            let b = match pattern.position(col, row) {
                Some(pos) => weighted_entry(w[col], values[pos])?,
                None => 0.0,
            };
            let scale = a.abs().max(b.abs());
            if scale > 0.0 {
                let defect = (a - b).abs() / scale;
                if defect > SYMMETRY_TOLERANCE {
                    return Err(StructureNsdRefusal::Asymmetric { row, col, defect });
                }
                symmetry_defect = symmetry_defect.max(defect);
            }
            let s_rc = 0.5 * a + 0.5 * b;
            row_abs_sum[row] += s_rc.abs();
            if !row_abs_sum[row].is_finite() {
                return Err(StructureNsdRefusal::Evaluation(
                    "weighted row norm outside binary64 range".into(),
                ));
            }
        }
    }

    let s_inf = row_abs_sum.iter().copied().fold(0.0f64, f64::max);
    if !s_inf.is_finite() {
        return Err(StructureNsdRefusal::Evaluation(
            "matrix infinity norm outside binary64 range".into(),
        ));
    }
    if s_inf == 0.0 {
        return Ok(StructureNsdCertificate {
            symmetry_defect,
            symmetry_tolerance: SYMMETRY_TOLERANCE,
            shift_sigma: 0.0,
            min_pivot: 0.0,
            method: NsdCertificationMethod::BandedLdlT,
        });
    }

    let sigma = SYMMETRY_TOLERANCE * s_inf / w_min;
    if !sigma.is_finite() || sigma <= 0.0 {
        return Err(StructureNsdRefusal::Evaluation(
            "shift sigma outside binary64 range".into(),
        ));
    }

    let (lower, upper) = structure.bandwidth();
    let band = lower.max(upper).min(n - 1);
    let method =
        if band <= MAX_BANDED_HALF_WIDTH && n.saturating_mul(band + 1) <= MAX_BANDED_STORAGE {
            NsdCertificationMethod::BandedLdlT
        } else if n <= MAX_DENSE_FACTOR_DIM {
            NsdCertificationMethod::DenseLdlT
        } else {
            return Err(StructureNsdRefusal::DimensionExceedsFactorLimit {
                dimension: n,
                limit: MAX_DENSE_FACTOR_DIM,
            });
        };

    let stride = band + 1;
    let mut ab = vec![0.0; n * stride];
    for (j, &wj) in w.iter().enumerate() {
        ab[j * stride] = sigma * wj;
    }

    for col in 0..n {
        for k in pattern.col_ptr()[col]..pattern.col_ptr()[col + 1] {
            let row = pattern.row_idx()[k];
            if row < col {
                continue;
            }
            let a = weighted_entry(w[row], values[k])?;
            if row == col {
                ab[col * stride] -= a;
            } else {
                let b = match pattern.position(col, row) {
                    Some(pos) => weighted_entry(w[col], values[pos])?,
                    None => 0.0,
                };
                let s_rc = 0.5 * a + 0.5 * b;
                ab[col * stride + (row - col)] = -s_rc;
            }
        }
    }

    let min_pivot =
        banded_ldlt_min_pivot(n, band, &mut ab).map_err(|(pivot_index, pivot_value)| {
            StructureNsdRefusal::Indefinite {
                pivot_index,
                pivot_value,
            }
        })?;

    Ok(StructureNsdCertificate {
        symmetry_defect,
        symmetry_tolerance: SYMMETRY_TOLERANCE,
        shift_sigma: sigma,
        min_pivot,
        method,
    })
}

/// Certifies a single 1D `r = 2` Cartesian axis operator `(H_a, A_a)`.
fn certify_axis_1d(axis: &Axis1dR2) -> Result<(f64, f64, f64), StructureNsdRefusal> {
    let n = axis.len;
    let w = &axis.weights;
    let w_min = w.iter().copied().fold(f64::INFINITY, f64::min);
    if !w_min.is_finite() || w_min <= 0.0 {
        return Err(StructureNsdRefusal::Evaluation(
            "1D axis weights must be positive and finite".into(),
        ));
    }

    let mut sym_defect = 0.0f64;
    let mut s_inf = 0.0f64;
    for i in 0..n {
        let row_i = axis_1d_r2_row(axis, i);
        let mut row_sum = 0.0;
        for (&j, &c_ij) in row_i.cols[..row_i.len]
            .iter()
            .zip(&row_i.coeffs[..row_i.len])
        {
            let a = weighted_entry(w[i], c_ij)?;
            if i == j {
                row_sum += a.abs();
                continue;
            }
            let row_j = axis_1d_r2_row(axis, j);
            let c_ji = row_j.cols[..row_j.len]
                .iter()
                .zip(&row_j.coeffs[..row_j.len])
                .find_map(|(&col, &val)| (col == i).then_some(val))
                .unwrap_or(0.0);
            let b = weighted_entry(w[j], c_ji)?;
            let scale = a.abs().max(b.abs());
            if scale > 0.0 {
                let defect = (a - b).abs() / scale;
                if defect > SYMMETRY_TOLERANCE {
                    return Err(StructureNsdRefusal::Asymmetric {
                        row: i,
                        col: j,
                        defect,
                    });
                }
                sym_defect = sym_defect.max(defect);
            }
            row_sum += (0.5 * a + 0.5 * b).abs();
        }
        s_inf = s_inf.max(row_sum);
    }

    if s_inf == 0.0 {
        return Ok((sym_defect, 0.0, 0.0));
    }

    // For large periodic 1D axes exceeding dense factorization guard, verify via exact cyclic
    // pair-conductance sum-of-squares: c1 + 4 * min(0, c2) = rate * h > 0.
    if axis.boundary == Boundary::Periodic && n > MAX_DENSE_FACTOR_DIM {
        let row0 = axis_1d_r2_row(axis, 0);
        let c1 = w[0]
            * row0.cols[..row0.len]
                .iter()
                .zip(&row0.coeffs[..row0.len])
                .find_map(|(&col, &val)| (col == 1).then_some(val))
                .unwrap_or(0.0);
        let c2 = w[0]
            * row0.cols[..row0.len]
                .iter()
                .zip(&row0.coeffs[..row0.len])
                .find_map(|(&col, &val)| (col == 2).then_some(val))
                .unwrap_or(0.0);
        let c_eff = c1 + 4.0 * c2.min(0.0);
        if !c_eff.is_finite() || c_eff < 0.0 {
            return Err(StructureNsdRefusal::Indefinite {
                pivot_index: 0,
                pivot_value: c_eff,
            });
        }
        return Ok((sym_defect, 0.0, c_eff));
    }

    let sigma = SYMMETRY_TOLERANCE * s_inf / w_min;
    if !sigma.is_finite() || sigma <= 0.0 {
        return Err(StructureNsdRefusal::Evaluation(
            "1D axis shift sigma outside binary64 range".into(),
        ));
    }

    let band = if axis.boundary == Boundary::Periodic {
        n - 1
    } else {
        2.min(n - 1)
    };
    let stride = band + 1;
    let mut ab = vec![0.0; n * stride];
    for (j, &wj) in w.iter().enumerate() {
        ab[j * stride] = sigma * wj;
    }

    for i in 0..n {
        let row_i = axis_1d_r2_row(axis, i);
        for (&j, &c_ij) in row_i.cols[..row_i.len]
            .iter()
            .zip(&row_i.coeffs[..row_i.len])
        {
            if i < j {
                continue;
            }
            let a = weighted_entry(w[i], c_ij)?;
            if i == j {
                ab[j * stride] -= a;
            } else {
                let row_j = axis_1d_r2_row(axis, j);
                let c_ji = row_j.cols[..row_j.len]
                    .iter()
                    .zip(&row_j.coeffs[..row_j.len])
                    .find_map(|(&col, &val)| (col == i).then_some(val))
                    .unwrap_or(0.0);
                let b = weighted_entry(w[j], c_ji)?;
                ab[j * stride + (i - j)] = -(0.5 * a + 0.5 * b);
            }
        }
    }

    let min_pivot =
        banded_ldlt_min_pivot(n, band, &mut ab).map_err(|(pivot_index, pivot_value)| {
            StructureNsdRefusal::Indefinite {
                pivot_index,
                pivot_value,
            }
        })?;
    Ok((sym_defect, sigma, min_pivot))
}

/// Certifies a [`CartesianLaplacian4Sbp`] of arbitrary grid size in `O(sum_a N_a)` via
/// separable Kronecker-sum per-axis weighted symmetry and 1D `LDL^T` factorization.
///
/// Since `H = tensor_prod_a H_a` (`H_a > 0`) and `L = kronecker_sum_a A_a`, the full operator
/// satisfies `H L = L^T H` and `-H L >= 0` iff every 1D axis satisfies `H_a A_a = A_a^T H_a`
/// and `-H_a A_a >= 0`.
pub fn certify_separable_axis_nsd(
    op: &CartesianLaplacian4Sbp,
) -> Result<StructureNsdCertificate, StructureNsdRefusal> {
    let mut max_sym = 0.0f64;
    let mut max_sigma = 0.0f64;
    let mut min_pivot = f64::INFINITY;
    for axis in op.axes() {
        let (sym, sigma, pivot) = certify_axis_1d(axis)?;
        max_sym = max_sym.max(sym);
        max_sigma = max_sigma.max(sigma);
        min_pivot = min_pivot.min(pivot);
    }
    Ok(StructureNsdCertificate {
        symmetry_defect: max_sym,
        symmetry_tolerance: SYMMETRY_TOLERANCE,
        shift_sigma: max_sigma,
        min_pivot: if min_pivot.is_finite() {
            min_pivot
        } else {
            0.0
        },
        method: NsdCertificationMethod::SeparableAxisKronecker,
    })
}

/// Proves `-S >= 0` in `O(N_t)` for a symmetric band-2 pair-conductance graph with nearest-pair
/// conductances `c1` (length `N_t - 1`) and distance-2 conductances `c2` (length `N_t - 2`).
///
/// Using `(u_{i+2} - u_i)^2 <= 2 (u_{i+2} - u_{i+1})^2 + 2 (u_{i+1} - u_i)^2`, the quadratic
/// form satisfies
/// `u^T (-S) u >= sum_{k=0}^{N_t - 2} c_tilde_k (u_{k+1} - u_k)^2`,
/// where `c_tilde_k = c1[k] + 2 min(0, c2[k-1]) + 2 min(0, c2[k])`.
/// Nonnegativity of every `c_tilde_k` is a sufficient algebraic sum-of-squares proof of NSD.
pub fn certify_pair_conductance_nsd(
    c1: &[f64],
    c2: &[f64],
) -> Result<StructureNsdCertificate, StructureNsdRefusal> {
    if c1.is_empty() && c2.is_empty() {
        return Ok(StructureNsdCertificate {
            symmetry_defect: 0.0,
            symmetry_tolerance: SYMMETRY_TOLERANCE,
            shift_sigma: 0.0,
            min_pivot: 0.0,
            method: NsdCertificationMethod::PairConductanceSos,
        });
    }
    if c2.len() + 1 != c1.len() {
        return Err(StructureNsdRefusal::Evaluation(format!(
            "pair conductance length mismatch: c1={}, c2={}",
            c1.len(),
            c2.len()
        )));
    }
    if !c1.iter().all(|v| v.is_finite()) || !c2.iter().all(|v| v.is_finite()) {
        return Err(StructureNsdRefusal::Evaluation(
            "non-finite pair conductance value".into(),
        ));
    }

    let mut min_eff = f64::INFINITY;
    for (k, &c1_k) in c1.iter().enumerate() {
        let left_neg = if k >= 1 { c2[k - 1].min(0.0) } else { 0.0 };
        let right_neg = if k < c2.len() { c2[k].min(0.0) } else { 0.0 };
        let c_eff = c1_k + 2.0 * (left_neg + right_neg);
        if !c_eff.is_finite() {
            return Err(StructureNsdRefusal::Evaluation(
                "effective pair conductance outside binary64 range".into(),
            ));
        }
        if c_eff < 0.0 {
            return Err(StructureNsdRefusal::Indefinite {
                pivot_index: k,
                pivot_value: c_eff,
            });
        }
        min_eff = min_eff.min(c_eff);
    }

    Ok(StructureNsdCertificate {
        symmetry_defect: 0.0,
        symmetry_tolerance: SYMMETRY_TOLERANCE,
        shift_sigma: 0.0,
        min_pivot: min_eff,
        method: NsdCertificationMethod::PairConductanceSos,
    })
}

/// Certifies a [`SphereLaplacian4Fv`] of arbitrary size in `O(N_t)` by combining the exact
/// meridional sum-of-squares pair-conductance certificate with positivity of ring areas and
/// nonnegativity of the fourth-order periodic azimuthal operator (`M1 - M1^2 / 12 <= 0`).
pub fn certify_sphere_fv4_nsd(
    op: &SphereLaplacian4Fv,
) -> Result<StructureNsdCertificate, StructureNsdRefusal> {
    let grid = op.grid();
    for ring in 0..grid.rings() {
        let area = grid.ring_area(ring);
        let az = op.azimuth_rate(ring);
        if !area.is_finite() || area <= 0.0 || !az.is_finite() || az < 0.0 {
            return Err(StructureNsdRefusal::Evaluation(
                "sphere ring area or azimuthal rate is invalid".into(),
            ));
        }
    }
    let (c1, c2) = op.pair_conductances();
    certify_pair_conductance_nsd(c1, c2)
}
