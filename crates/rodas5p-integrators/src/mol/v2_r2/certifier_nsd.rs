//! Structure-based weighted self-adjointness and spectral negative-semidefiniteness
//! certification for linear [`MolOperator`]s, including radius-2 operators whose positive
//! off-diagonal entries violate row-wise Gershgorin dominance despite exact spectral NSD.
//!
//! Three certification routes are attempted in order:
//!
//! 1. [`NsdCertificateMethod::ZeroRowSumLineDecomposition`]: partitions every nonzero
//!    off-diagonal of `S = (W L + (W L)^T) / 2` onto unique declared [`LineLayout`] axes,
//!    verifies the diagonal remainder, and certifies every unique normalized line block via
//!    `faer` symmetric eigenvalues (reusing nearby normalized lines rigorously via Weyl's
//!    `||E||_inf` perturbation bound). Covers [`super::SphereLaplacian4Fv`], closed Cartesian
//!    (`Periodic` / `NeumannZero`), and radius-1 operators in `O(nnz + sum m_a^3)`.
//! 2. [`NsdCertificateMethod::SeparableTensorLineDecomposition`]: verifies exact tensor-product
//!    weights `W = prod_a W_a` and Kronecker-sum structure `L = kronecker_sum(A_a)` against every
//!    entry of `W` and CSC `L`, then certifies `sum_a lambda_max(W_a^{1/2} A_a W_a^{-1/2}) <= tol`.
//!    Covers 1D/2D/3D Cartesian `DirichletZero` SBP operators (whose Row 1 has positive signed
//!    row sum) without `O(N^3)` dense eigensolves.
//! 3. [`NsdCertificateMethod::DirectSmallSymmetric`]: direct `faer` symmetric eigensolve on
//!    `W^{1/2} L W^{-1/2}` for small custom linear operators (`dimension <= 512`).

use faer::{Mat, Side};

use crate::mol::{LineLayout, MolOperator, SparsityPattern};

/// Maximum dimension allowed for the direct dense eigensolve fallback.
const DIRECT_EIGENSOLVE_MAX_DIM: usize = 512;

/// Relative symmetry tolerance matching [`crate::mol::certify_weighted_self_adjoint`].
const SYMMETRY_TOLERANCE: f64 = 64.0 * f64::EPSILON;

/// Relative spectral nonpositivity tolerance accounting for symmetric eigensolver rounding.
const SPECTRAL_TOLERANCE: f64 = 1024.0 * f64::EPSILON;

/// Method used by [`certify_weighted_self_adjoint_nsd`] to prove negative semidefiniteness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NsdCertificateMethod {
    /// Decomposed `S = W L` onto unique line axes with a checked diagonal remainder
    /// (covers sphere FV4 and closed Cartesian `Periodic`/`NeumannZero` operators).
    ZeroRowSumLineDecomposition,
    /// Verified `W = prod_a W_a` and `L = kronecker_sum(A_a)` and summed the exact 1D
    /// symmetric largest eigenvalues (covers 1D/2D/3D Cartesian `DirichletZero` SBP).
    SeparableTensorLineDecomposition,
    /// Direct symmetric eigensolve of `W^{1/2} L W^{-1/2}` for small custom operators (`n <= 512`).
    DirectSmallSymmetric,
}

/// Weighted self-adjointness and negative-semidefiniteness certificate for a linear operator `L`
/// with positive quadrature weights `W = diag(w)`: `W L = (W L)^T` and `x^T W L x <= 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeightedNsdCertificate {
    /// Largest `|w_i L_ij - w_j L_ji| / max(|w_i L_ij|, |w_j L_ji|)` across all stored pairs.
    pub symmetry_defect: f64,
    /// Certified upper bound on `lambda_max(W^{1/2} L W^{-1/2})`.
    pub max_eigenvalue_upper_bound: f64,
    /// Spectral scale `||W^{1/2} L W^{-1/2}||_2` (or decomposition scale) used to normalize
    /// the nonpositivity check.
    pub spectral_scale: f64,
    /// Relative tolerance applied to the spectral NSD check (`1024 * f64::EPSILON`).
    pub tolerance: f64,
    /// Certification route that proved negative semidefiniteness.
    pub method: NsdCertificateMethod,
}

/// Why [`certify_weighted_self_adjoint_nsd`] refused to issue a certificate.
#[derive(Clone, Debug, PartialEq)]
pub enum NsdCertificateRefusal {
    /// The operator is nonlinear; no state-independent certificate exists.
    Nonlinear,
    /// Evaluating the Jacobian or weights failed or produced non-finite / out-of-range values.
    Evaluation(String),
    /// `w_i L_ij != w_j L_ji` beyond `64 * f64::EPSILON`.
    Asymmetric {
        /// Row of the offending entry.
        row: usize,
        /// Column of the offending entry.
        col: usize,
        /// Relative symmetry defect.
        defect: f64,
    },
    /// The certified upper bound on `lambda_max(W^{1/2} L W^{-1/2})` exceeds the tolerance.
    PositiveEigenmode {
        /// Certified upper bound (exact for separable and direct routes).
        upper_bound: f64,
        /// Allowed nonpositivity threshold (`tolerance * spectral_scale`).
        tolerance: f64,
        /// Human-readable diagnostic detail.
        detail: String,
    },
    /// The operator exceeds the direct eigensolve size limit and matches neither structured
    /// decomposition route.
    UnsupportedStructure(String),
}

#[inline]
fn locate_on_line(layout: LineLayout, idx: usize) -> (usize, usize) {
    let inner = idx % layout.stride;
    let q = idx / layout.stride;
    let pos = q % layout.length;
    let outer = q / layout.length;
    (inner + outer * layout.stride, pos)
}

fn symmetric_eigen_bounds(mat: &Mat<f64>) -> Result<(f64, f64), NsdCertificateRefusal> {
    let eigs = mat.self_adjoint_eigenvalues(Side::Lower).map_err(|e| {
        NsdCertificateRefusal::Evaluation(format!("symmetric eigensolve failed: {e:?}"))
    })?;
    if eigs.is_empty() || !eigs.iter().all(|v| v.is_finite()) {
        return Err(NsdCertificateRefusal::Evaluation(
            "symmetric eigensolve returned empty or non-finite eigenvalues".into(),
        ));
    }
    let min_eig = eigs.iter().copied().fold(f64::INFINITY, f64::min);
    let max_eig = eigs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Ok((min_eig, max_eig))
}

enum RouteAResult {
    Certified(WeightedNsdCertificate),
    NotApplicable,
    NotCertified { upper_bound: f64, scale: f64 },
}

enum RouteBResult {
    Certified(WeightedNsdCertificate),
    NotApplicable,
    PositiveEigenmode {
        exact_max: f64,
        threshold: f64,
        detail: String,
    },
}

struct PreparedCsc<'a> {
    n: usize,
    pattern: &'a SparsityPattern,
    values: &'a [f64],
    weights: &'a [f64],
    sqrt_w: &'a [f64],
    lines: &'a [LineLayout],
    l_diag: &'a [f64],
    signed_row_sum: &'a [f64],
    symmetry_defect: f64,
}

fn try_zero_row_sum_line_decomposition(
    csc: &PreparedCsc<'_>,
) -> Result<RouteAResult, NsdCertificateRefusal> {
    if csc.lines.is_empty() {
        return Ok(RouteAResult::NotApplicable);
    }
    let d = csc.lines.len();
    for layout in csc.lines {
        if layout.length == 0 || layout.stride == 0 || layout.count * layout.length != csc.n {
            return Ok(RouteAResult::NotApplicable);
        }
    }

    // Partition every nonzero off-diagonal (row, col) onto a unique line axis.
    // Store symmetric off-diagonal S_ij = 0.5 * (w_i L_ij + w_j L_ji).
    let mut per_axis: Vec<Vec<(usize, usize, usize, f64)>> = vec![Vec::new(); d];
    for col in 0..csc.n {
        for k in csc.pattern.col_ptr()[col]..csc.pattern.col_ptr()[col + 1] {
            let row = csc.pattern.row_idx()[k];
            if row == col {
                continue;
            }
            let a = csc.weights[row] * csc.values[k];
            let b = match csc.pattern.position(col, row) {
                Some(p) => csc.weights[col] * csc.values[p],
                None => 0.0,
            };
            let s_ij = 0.5 * (a + b);
            if s_ij == 0.0 {
                continue;
            }
            let mut found: Option<(usize, usize, usize, usize)> = None;
            for (axis_idx, &layout) in csc.lines.iter().enumerate() {
                let (line_r, pos_r) = locate_on_line(layout, row);
                let (line_c, pos_c) = locate_on_line(layout, col);
                if line_r == line_c {
                    if found.is_some() {
                        return Ok(RouteAResult::NotApplicable);
                    }
                    found = Some((axis_idx, line_r, pos_r, pos_c));
                }
            }
            let Some((axis_idx, line, pos_r, pos_c)) = found else {
                return Ok(RouteAResult::NotApplicable);
            };
            per_axis[axis_idx].push((line, pos_r, pos_c, s_ij));
        }
    }

    let mut max_rem = f64::NEG_INFINITY;
    let mut max_rem_abs = 0.0f64;
    for (&s_row, &w_i) in csc.signed_row_sum.iter().zip(csc.weights) {
        let r_i = s_row / w_i;
        if !r_i.is_finite() {
            return Err(NsdCertificateRefusal::Evaluation(
                "non-finite diagonal remainder in line decomposition".into(),
            ));
        }
        max_rem = max_rem.max(r_i);
        max_rem_abs = max_rem_abs.max(r_i.abs());
    }

    let mut sum_axis_max_eig = 0.0f64;
    let mut sum_axis_scale = 0.0f64;

    for (axis_idx, entries) in per_axis.iter_mut().enumerate() {
        let layout = csc.lines[axis_idx];
        let m = layout.length;
        if entries.is_empty() {
            continue;
        }
        entries.sort_unstable_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));

        let mut axis_max_eig = f64::NEG_INFINITY;
        let mut axis_scale = 0.0f64;
        type CachedLineRef = (Vec<(usize, usize, f64)>, f64, f64);
        // Cached normalized sparse line matrix (sorted (row, col, val)) + (min_eig, max_eig)
        // for rigorous Weyl ||E||_inf reuse across identical or near-identical scaled lines.
        let mut cached_ref: Option<CachedLineRef> = None;
        let mut diag_sum = vec![0.0f64; m];
        let mut sparse_line: Vec<(usize, usize, f64)> = Vec::new();
        let mut row_diff = vec![0.0f64; m];

        let mut cursor = 0usize;
        for line in 0..layout.count {
            let start = cursor;
            while cursor < entries.len() && entries[cursor].0 == line {
                cursor += 1;
            }
            if start == cursor {
                axis_max_eig = axis_max_eig.max(0.0);
                continue;
            }
            diag_sum.fill(0.0);
            for &(_, pr, _, s_ij) in &entries[start..cursor] {
                diag_sum[pr] -= s_ij;
            }
            sparse_line.clear();
            let mut line_entry_scale = 0.0f64;
            for (p, &d_p) in diag_sum.iter().enumerate() {
                let idx_p = layout.index(line, p);
                let val = d_p / csc.weights[idx_p];
                line_entry_scale = line_entry_scale.max(val.abs());
                sparse_line.push((p, p, val));
            }
            for &(_, pr, pc, s_ij) in &entries[start..cursor] {
                let idx_r = layout.index(line, pr);
                let idx_c = layout.index(line, pc);
                let val = s_ij / (csc.sqrt_w[idx_r] * csc.sqrt_w[idx_c]);
                line_entry_scale = line_entry_scale.max(val.abs());
                sparse_line.push((pr, pc, val));
            }
            if line_entry_scale == 0.0 {
                axis_max_eig = axis_max_eig.max(0.0);
                continue;
            }
            sparse_line.sort_unstable_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
            for (_, _, v) in &mut sparse_line {
                *v /= line_entry_scale;
            }

            let mut reused_bound: Option<(f64, f64)> = None;
            if let Some((ref ref_entries, ref_spec, ref_max)) = cached_ref
                && ref_entries.len() == sparse_line.len()
            {
                row_diff.fill(0.0);
                let mut same_pattern = true;
                for (&(r0, c0, v0), &(r1, c1, v1)) in ref_entries.iter().zip(&sparse_line) {
                    if r0 != r1 || c0 != c1 {
                        same_pattern = false;
                        break;
                    }
                    row_diff[r1] += (v1 - v0).abs();
                }
                if same_pattern {
                    let err_inf = row_diff.iter().copied().fold(0.0f64, f64::max);
                    // By Weyl's theorem and ||E||_2 <= ||E||_inf for symmetric E:
                    // lambda_max(M_norm) <= ref_max + err_inf.
                    if err_inf <= 64.0 * f64::EPSILON
                        && ref_max + err_inf <= SPECTRAL_TOLERANCE * ref_spec.max(1.0)
                    {
                        reused_bound = Some((ref_max + err_inf, ref_spec + err_inf));
                    }
                }
            }

            let (norm_max_ub, norm_spec) = if let Some(pair) = reused_bound {
                pair
            } else {
                let mut dense = Mat::<f64>::zeros(m, m);
                for &(pr, pc, val) in &sparse_line {
                    if pr >= pc {
                        dense[(pr, pc)] = val;
                    }
                }
                let (min_e, max_e) = symmetric_eigen_bounds(&dense)?;
                let spec = min_e.abs().max(max_e.abs());
                cached_ref = Some((sparse_line.clone(), spec, max_e));
                (max_e, spec)
            };

            axis_max_eig = axis_max_eig.max(line_entry_scale * norm_max_ub);
            axis_scale = axis_scale.max(line_entry_scale * norm_spec);
        }

        sum_axis_max_eig += axis_max_eig;
        sum_axis_scale += axis_scale;
    }

    let upper_bound = max_rem + sum_axis_max_eig;
    let spectral_scale = sum_axis_scale.max(max_rem_abs);
    if upper_bound <= SPECTRAL_TOLERANCE * spectral_scale {
        Ok(RouteAResult::Certified(WeightedNsdCertificate {
            symmetry_defect: csc.symmetry_defect,
            max_eigenvalue_upper_bound: upper_bound,
            spectral_scale,
            tolerance: SPECTRAL_TOLERANCE,
            method: NsdCertificateMethod::ZeroRowSumLineDecomposition,
        }))
    } else {
        Ok(RouteAResult::NotCertified {
            upper_bound,
            scale: spectral_scale,
        })
    }
}

fn try_separable_tensor_line_decomposition(
    csc: &PreparedCsc<'_>,
) -> Result<RouteBResult, NsdCertificateRefusal> {
    let d = csc.lines.len();
    if d == 0 {
        return Ok(RouteBResult::NotApplicable);
    }

    // Verify canonical tensor-product strides: axis a has stride = prod_{b < a} length_b.
    let mut dims = Vec::with_capacity(d);
    let mut strides = Vec::with_capacity(d);
    let mut expected_stride = 1usize;
    for a in 0..d {
        let Some(layout) = csc.lines.iter().find(|l| l.axis == a) else {
            return Ok(RouteBResult::NotApplicable);
        };
        if layout.length == 0
            || layout.stride != expected_stride
            || layout.count * layout.length != csc.n
        {
            return Ok(RouteBResult::NotApplicable);
        }
        dims.push(layout.length);
        strides.push(layout.stride);
        expected_stride = match expected_stride.checked_mul(layout.length) {
            Some(s) => s,
            None => return Ok(RouteBResult::NotApplicable),
        };
    }
    if expected_stride != csc.n {
        return Ok(RouteBResult::NotApplicable);
    }

    // 1. Extract and exhaustively verify tensor-product weights W = prod_a W_a.
    let w00 = csc.weights[0];
    let mut w_axes: Vec<Vec<f64>> = Vec::with_capacity(d);
    for a in 0..d {
        let m = dims[a];
        let s = strides[a];
        let mut wa = Vec::with_capacity(m);
        for p in 0..m {
            let wp = if a == 0 {
                csc.weights[p * s]
            } else {
                csc.weights[p * s] / w00
            };
            if !wp.is_finite() || wp <= 0.0 {
                return Ok(RouteBResult::NotApplicable);
            }
            wa.push(wp);
        }
        w_axes.push(wa);
    }
    for idx in 0..csc.n {
        let mut expected_w = 1.0;
        let mut rem = idx;
        for a in 0..d {
            let c = rem % dims[a];
            rem /= dims[a];
            expected_w *= w_axes[a][c];
        }
        if (csc.weights[idx] - expected_w).abs() > SYMMETRY_TOLERANCE * csc.weights[idx] {
            return Ok(RouteBResult::NotApplicable);
        }
    }

    // 2. Recover shifted 1D factors tilde_A^(a) along coordinate lines through the origin.
    let d0 = csc.l_diag[0];
    let mut tilde_diag: Vec<Vec<f64>> = Vec::with_capacity(d);
    let mut tilde_off: Vec<Vec<(usize, usize, f64)>> = vec![Vec::new(); d];
    for a in 0..d {
        let m = dims[a];
        let s = strides[a];
        let mut diag_a = Vec::with_capacity(m);
        for p in 0..m {
            let idx = p * s;
            diag_a.push(if a == 0 {
                csc.l_diag[idx]
            } else {
                csc.l_diag[idx] - d0
            });
        }
        tilde_diag.push(diag_a);

        for q in 0..m {
            let col = q * s;
            for k in csc.pattern.col_ptr()[col]..csc.pattern.col_ptr()[col + 1] {
                let row = csc.pattern.row_idx()[k];
                if row == col {
                    continue;
                }
                if row.is_multiple_of(s) && (row / s) < m {
                    let p = row / s;
                    let val = csc.values[k];
                    if val != 0.0 {
                        tilde_off[a].push((p, q, val));
                    }
                }
            }
        }
        tilde_off[a].sort_unstable_by(|x, y| (x.0, x.1).cmp(&(y.0, y.1)));
    }

    // 3a. Exhaustively verify every diagonal of L equals sum_a tilde_A^(a)[c_a, c_a].
    for idx in 0..csc.n {
        let mut expected = 0.0;
        let mut abs_sum = d0.abs();
        let mut rem = idx;
        for a in 0..d {
            let c = rem % dims[a];
            rem /= dims[a];
            let v = tilde_diag[a][c];
            expected += v;
            abs_sum += v.abs();
        }
        let scale = abs_sum.max(csc.l_diag[idx].abs());
        if (csc.l_diag[idx] - expected).abs() > SYMMETRY_TOLERANCE * scale {
            return Ok(RouteBResult::NotApplicable);
        }
    }

    // 3b. Exhaustively verify every stored off-diagonal of L matches a unique 1D factor entry.
    for col in 0..csc.n {
        for k in csc.pattern.col_ptr()[col]..csc.pattern.col_ptr()[col + 1] {
            let row = csc.pattern.row_idx()[k];
            if row == col {
                continue;
            }
            let val = csc.values[k];
            if val == 0.0 {
                continue;
            }
            let mut diff_axis: Option<(usize, usize, usize)> = None;
            let mut r_rem = row;
            let mut c_rem = col;
            for (a, &m) in dims.iter().enumerate() {
                let cr = r_rem % m;
                let cc = c_rem % m;
                r_rem /= m;
                c_rem /= m;
                if cr != cc {
                    if diff_axis.is_some() {
                        return Ok(RouteBResult::NotApplicable);
                    }
                    diff_axis = Some((a, cr, cc));
                }
            }
            let Some((a, p, q)) = diff_axis else {
                return Ok(RouteBResult::NotApplicable);
            };
            let expected = tilde_off[a]
                .binary_search_by(|&(rp, rq, _)| (rp, rq).cmp(&(p, q)))
                .map(|idx| tilde_off[a][idx].2)
                .unwrap_or(0.0);
            let scale = val.abs().max(expected.abs());
            if (val - expected).abs() > SYMMETRY_TOLERANCE * scale {
                return Ok(RouteBResult::NotApplicable);
            }
        }
    }

    // 3c. Exhaustively verify no nonzero 1D off-diagonal is missing on any non-origin line.
    for (a, off_a) in tilde_off.iter().enumerate().take(d) {
        let layout = csc
            .lines
            .iter()
            .find(|l| l.axis == a)
            .expect("axis validated above");
        for &(p, q, expected) in off_a {
            for line in 0..layout.count {
                let row = layout.index(line, p);
                let col = layout.index(line, q);
                let actual = csc
                    .pattern
                    .position(row, col)
                    .map(|pos| csc.values[pos])
                    .unwrap_or(0.0);
                let scale = actual.abs().max(expected.abs());
                if (actual - expected).abs() > SYMMETRY_TOLERANCE * scale {
                    return Ok(RouteBResult::NotApplicable);
                }
            }
        }
    }

    // 4. Form each 1D symmetric similarity matrix M^(a) = W_a^{1/2} tilde_A^(a) W_a^{-1/2}
    //    and sum the exact 1D extreme eigenvalues.
    let mut exact_max = 0.0f64;
    let mut exact_min = 0.0f64;
    for a in 0..d {
        let m = dims[a];
        let mut mat = Mat::<f64>::zeros(m, m);
        for (p, &dp) in tilde_diag[a].iter().enumerate() {
            mat[(p, p)] = dp;
        }
        let sw: Vec<f64> = w_axes[a].iter().map(|w| w.sqrt()).collect();
        for &(p, q, val) in &tilde_off[a] {
            if p > q {
                let a_sym = val * (sw[p] / sw[q]);
                let b_val = tilde_off[a]
                    .binary_search_by(|&(rp, rq, _)| (rp, rq).cmp(&(q, p)))
                    .map(|idx| tilde_off[a][idx].2)
                    .unwrap_or(0.0);
                let b_sym = b_val * (sw[q] / sw[p]);
                mat[(p, q)] = 0.5 * (a_sym + b_sym);
            }
        }
        let (min_e, max_e) = symmetric_eigen_bounds(&mat)?;
        exact_min += min_e;
        exact_max += max_e;
    }

    let spectral_scale = exact_max.abs().max(exact_min.abs());
    let threshold = SPECTRAL_TOLERANCE * spectral_scale;
    if exact_max <= threshold {
        Ok(RouteBResult::Certified(WeightedNsdCertificate {
            symmetry_defect: csc.symmetry_defect,
            max_eigenvalue_upper_bound: exact_max,
            spectral_scale,
            tolerance: SPECTRAL_TOLERANCE,
            method: NsdCertificateMethod::SeparableTensorLineDecomposition,
        }))
    } else {
        Ok(RouteBResult::PositiveEigenmode {
            exact_max,
            threshold,
            detail: format!(
                "exact Kronecker-sum largest eigenvalue {exact_max:e} exceeds threshold {threshold:e}"
            ),
        })
    }
}

fn certify_direct_small(
    csc: &PreparedCsc<'_>,
) -> Result<WeightedNsdCertificate, NsdCertificateRefusal> {
    let n = csc.n;
    let mut mat = Mat::<f64>::zeros(n, n);
    for col in 0..n {
        for k in csc.pattern.col_ptr()[col]..csc.pattern.col_ptr()[col + 1] {
            let row = csc.pattern.row_idx()[k];
            if row < col {
                continue;
            }
            if row == col {
                mat[(row, row)] = csc.l_diag[row];
            } else {
                let a = csc.weights[row] * csc.values[k];
                let b = match csc.pattern.position(col, row) {
                    Some(p) => csc.weights[col] * csc.values[p],
                    None => 0.0,
                };
                mat[(row, col)] = 0.5 * (a + b) / (csc.sqrt_w[row] * csc.sqrt_w[col]);
            }
        }
    }
    let (min_e, max_e) = symmetric_eigen_bounds(&mat)?;
    let spectral_scale = max_e.abs().max(min_e.abs());
    let threshold = SPECTRAL_TOLERANCE * spectral_scale;
    if max_e <= threshold {
        Ok(WeightedNsdCertificate {
            symmetry_defect: csc.symmetry_defect,
            max_eigenvalue_upper_bound: max_e,
            spectral_scale,
            tolerance: SPECTRAL_TOLERANCE,
            method: NsdCertificateMethod::DirectSmallSymmetric,
        })
    } else {
        Err(NsdCertificateRefusal::PositiveEigenmode {
            upper_bound: max_e,
            tolerance: threshold,
            detail: format!(
                "direct symmetric largest eigenvalue {max_e:e} exceeds threshold {threshold:e}"
            ),
        })
    }
}

/// Certifies weighted self-adjointness `W L = (W L)^T` and spectral negative semidefiniteness
/// `x^T W L x <= 0` for a linear [`MolOperator`].
///
/// Unlike [`crate::mol::certify_weighted_self_adjoint`], which tests row-wise Gershgorin
/// dominance and therefore rejects radius-2 operators with positive second-neighbor couplings,
/// this certifier uses exact structured spectral decompositions (with a direct small-matrix
/// fallback) and refuses nonlinear, asymmetric, or indefinite operators fail-closed.
///
/// This is a diagnostic/certification routine and allocates; do not call it inside a step loop.
pub fn certify_weighted_self_adjoint_nsd(
    op: &dyn MolOperator,
) -> Result<WeightedNsdCertificate, NsdCertificateRefusal> {
    let structure = op.structure();
    if !structure.is_linear() {
        return Err(NsdCertificateRefusal::Nonlinear);
    }
    let n = structure.dimension();
    if n == 0 {
        return Err(NsdCertificateRefusal::UnsupportedStructure(
            "cannot certify an empty operator".into(),
        ));
    }
    let pattern = structure.pattern();
    let weights = structure.weights();
    if weights.len() != n || !weights.iter().all(|w| w.is_finite() && *w > 0.0) {
        return Err(NsdCertificateRefusal::Evaluation(
            "quadrature weights must be finite and positive".into(),
        ));
    }
    let sqrt_w: Vec<f64> = weights.iter().map(|w| w.sqrt()).collect();
    if !sqrt_w.iter().all(|s| s.is_finite() && *s > 0.0) {
        return Err(NsdCertificateRefusal::Evaluation(
            "square-root quadrature weights outside binary64 range".into(),
        ));
    }

    let mut values = vec![0.0; pattern.nnz()];
    let zero = vec![0.0; n];
    op.jacobian_values_into(0.0, &zero, &mut values)
        .map_err(|e| NsdCertificateRefusal::Evaluation(e.to_string()))?;
    if !values.iter().all(|v| v.is_finite()) {
        return Err(NsdCertificateRefusal::Evaluation(
            "non-finite Jacobian value".into(),
        ));
    }

    let weighted = |weight: f64, value: f64| -> Result<f64, NsdCertificateRefusal> {
        let prod = weight * value;
        if !prod.is_finite() || (value != 0.0 && prod == 0.0) {
            return Err(NsdCertificateRefusal::Evaluation(
                "weighted entry outside binary64 range".into(),
            ));
        }
        Ok(prod)
    };

    let mut symmetry_defect = 0.0f64;
    let mut l_diag = vec![0.0; n];
    let mut signed_row_sum = vec![0.0; n];

    for col in 0..n {
        for k in pattern.col_ptr()[col]..pattern.col_ptr()[col + 1] {
            let row = pattern.row_idx()[k];
            let a = weighted(weights[row], values[k])?;
            if row == col {
                l_diag[row] = values[k];
                signed_row_sum[row] += a;
                continue;
            }
            let b = match pattern.position(col, row) {
                Some(p) => weighted(weights[col], values[p])?,
                None => 0.0,
            };
            let scale = a.abs().max(b.abs());
            if scale > 0.0 {
                let defect = (a - b).abs() / scale;
                if defect > SYMMETRY_TOLERANCE {
                    return Err(NsdCertificateRefusal::Asymmetric { row, col, defect });
                }
                symmetry_defect = symmetry_defect.max(defect);
            }
            signed_row_sum[row] += 0.5 * (a + b);
            if !signed_row_sum[row].is_finite() {
                return Err(NsdCertificateRefusal::Evaluation(
                    "weighted signed row sum outside binary64 range".into(),
                ));
            }
        }
    }

    let csc = PreparedCsc {
        n,
        pattern,
        values: &values,
        weights,
        sqrt_w: &sqrt_w,
        lines: structure.lines(),
        l_diag: &l_diag,
        signed_row_sum: &signed_row_sum,
        symmetry_defect,
    };

    // Route A: zero/nonpositive row-sum line decomposition.
    let route_a_fallback = match try_zero_row_sum_line_decomposition(&csc)? {
        RouteAResult::Certified(cert) => return Ok(cert),
        RouteAResult::NotApplicable => None,
        RouteAResult::NotCertified { upper_bound, scale } => Some((upper_bound, scale)),
    };

    // Route B: separable tensor-product Kronecker-sum line decomposition.
    match try_separable_tensor_line_decomposition(&csc)? {
        RouteBResult::Certified(cert) => return Ok(cert),
        RouteBResult::PositiveEigenmode {
            exact_max,
            threshold,
            detail,
        } => {
            return Err(NsdCertificateRefusal::PositiveEigenmode {
                upper_bound: exact_max,
                tolerance: threshold,
                detail,
            });
        }
        RouteBResult::NotApplicable => {}
    }

    // Route C: direct small dense symmetric eigensolve.
    if n <= DIRECT_EIGENSOLVE_MAX_DIM {
        return certify_direct_small(&csc);
    }

    if let Some((upper_bound, scale)) = route_a_fallback {
        return Err(NsdCertificateRefusal::PositiveEigenmode {
            upper_bound,
            tolerance: SPECTRAL_TOLERANCE * scale,
            detail: format!(
                "line-decomposition upper bound {upper_bound:e} exceeds threshold {:e}",
                SPECTRAL_TOLERANCE * scale
            ),
        });
    }

    Err(NsdCertificateRefusal::UnsupportedStructure(format!(
        "operator dimension {n} exceeds direct eigensolve limit {DIRECT_EIGENSOLVE_MAX_DIM} and does not match a structured line decomposition"
    )))
}
