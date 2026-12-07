//! Fourth-order (`r = 2`) diagonal-norm SBP Cartesian Laplacian (1D, 2D, 3D, anisotropic box).
//!
//! For each axis `a` with `N_a` cells, length `L_a`, cell width `h_a = L_a / N_a`, and
//! diffusivity `D_a >= 0` (`rate_a = D_a / h_a^2`):
//!
//! * [`Boundary::Periodic`] (`N_a >= 2`): uniform weights `w_i = h_a` and exact polynomial
//!   closure `A_a = rate_a * (M - M^2 / 12)` (`[-1, 16, -30, 16, -1] / 12` in the interior).
//! * [`Boundary::NeumannZero`] (`N_a >= 2`): uniform weights `w_i = h_a` and conservative
//!   symmetric closure `A_a = rate_a * (M - M^2 / 12)`.
//! * [`Boundary::DirichletZero`] (`N_a >= 4`): diagonal-norm SBP weights
//!   `w_rel = [25/24, 23/24, 1, ..., 1, 23/24, 25/24]`, `w_i = h_a * w_rel[i]` (summing to
//!   `L_a`), and symmetric integer stiffness matrix `S` (`S[i, i] = -30`, `S[i, i +- 1] = 16`,
//!   `S[i, i +- 2] = -1`, with boundary corners `S[0, 0] = S[N-1, N-1] = -55`,
//!   `S[0, 1] = S[1, 0] = S[N-1, N-2] = S[N-2, N-1] = 20`, `S[1, 1] = S[N-2, N-2] = -31`,
//!   preserving `S[0, 2] = S[2, 0] = S[N-1, N-3] = S[N-3, N-1] = -1`), giving
//!   `A_{i, j} = (rate_a / 12) * S_{i, j} / w_rel[i]`.
//! * [`Boundary::DirichletZero`] (`N_a < 4`): refused by default
//!   ([`DirichletSmallGridPolicy::RefuseUnsupported`]) because non-overlapping 2-cell boundary
//!   weights cannot fit; explicit opt-in [`DirichletSmallGridPolicy::FallbackUniformWPoly`]
//!   selects `w_i = h_a`, `A_a = rate_a * (M - M^2 / 12)`, discloses
//!   [`AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4`], and downgrades
//!   [`OperatorStructure::order`] to [`SpatialOrder::Second`].

use rayon::prelude::*;
use rodas5p_core::CoreResult;

use super::SpatialExecMode;
use crate::mol::{
    Boundary, CartesianGrid, Declarations, MolOperator, OperatorStructure, SpatialOrder,
    StructureBuilder, check_len, invalid,
};

/// Policy for [`Boundary::DirichletZero`] axes with fewer than 4 cells (`N < 4`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DirichletSmallGridPolicy {
    /// Refuse construction with [`rodas5p_core::CoreError::InvalidInput`] (default).
    #[default]
    RefuseUnsupported,
    /// Fall back to uniform weights `w_i = h` and `A = rate * (M - M^2 / 12)`, disclosing
    /// [`AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4`] and downgrading
    /// [`OperatorStructure::order`] to [`SpatialOrder::Second`].
    FallbackUniformWPoly,
}

/// Exact per-axis discretization identity chosen by `r = 2` Cartesian operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisDiscretizationIdentity {
    /// Fourth-order periodic central stencil `rate * (M - M^2 / 12)` with uniform weights `h`.
    FourthOrderPeriodic,
    /// Fourth-order zero-flux Neumann stencil `rate * (M - M^2 / 12)` with uniform weights `h`.
    FourthOrderNeumann,
    /// Fourth-order diagonal-norm SBP Dirichlet closure (`N >= 4`) with boundary weights
    /// `[25/24, 23/24, 1, ..., 1, 23/24, 25/24] * h`.
    FourthOrderDirichletSbp24,
    /// Explicit fallback for `DirichletZero` when `N < 4`: uniform weights `h` and
    /// `rate * (M - M^2 / 12)`.
    FallbackDirichletUniformWPolyNlt4,
}

/// Compact representation of one row of a 1D `r = 2` operator (at most 5 distinct columns).
///
/// Slot `0` always stores the diagonal `(row_index, diag_coeff)`. Slots `1..len` store distinct
/// off-diagonal column entries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AxisRow5 {
    pub(crate) len: usize,
    pub(crate) cols: [usize; 5],
    pub(crate) coeffs: [f64; 5],
    pub(crate) wall_coeff: f64,
}

impl AxisRow5 {
    #[inline]
    fn from_diag(row: usize) -> Self {
        Self {
            len: 1,
            cols: [row; 5],
            coeffs: [0.0; 5],
            wall_coeff: 0.0,
        }
    }

    #[inline]
    fn add_entry(&mut self, col: usize, coeff: f64) {
        for (&existing, slot) in self.cols[..self.len]
            .iter()
            .zip(&mut self.coeffs[..self.len])
        {
            if existing == col {
                *slot += coeff;
                return;
            }
        }
        debug_assert!(self.len < 5);
        self.cols[self.len] = col;
        self.coeffs[self.len] = coeff;
        self.len += 1;
    }

    #[inline]
    pub(crate) fn apply_strided(&self, u: &[f64], base: usize, stride: usize) -> f64 {
        let u0 = u[base + self.cols[0] * stride];
        let mut acc = self.wall_coeff * u0;
        for (&col, &coeff) in self.cols[1..self.len].iter().zip(&self.coeffs[1..self.len]) {
            acc += coeff * (u[base + col * stride] - u0);
        }
        acc
    }

    #[inline]
    pub(crate) fn apply_contiguous(&self, u: &[f64]) -> f64 {
        let u0 = u[self.cols[0]];
        let mut acc = self.wall_coeff * u0;
        for (&col, &coeff) in self.cols[1..self.len].iter().zip(&self.coeffs[1..self.len]) {
            acc += coeff * (u[col] - u0);
        }
        acc
    }
}

/// Exact 1D `r = 2` axis discretization.
#[derive(Clone, Debug)]
pub(crate) struct Axis1dR2 {
    pub(crate) len: usize,
    pub(crate) boundary: Boundary,
    pub(crate) identity: AxisDiscretizationIdentity,
    pub(crate) rate: f64,
    pub(crate) w_rel: Vec<f64>,
    pub(crate) weights: Vec<f64>,
    /// Interior 5-point stencil ordered as `[i - 2, i - 1, i, i + 1, i + 2]`.
    pub(crate) interior_coeffs: [f64; 5],
    pub(crate) rows: Vec<AxisRow5>,
}

/// Exact conservative 1D `r = 1` tridiagonal positive-semidefinite operator `-H^{-1} S_{r=1}`
/// sharing the same diagonal norm `H` as the corresponding `r = 2` axis.
#[derive(Clone, Debug)]
pub(crate) struct Axis1dR1 {
    /// Coupling `(i, i - 1)` of `-L_{r=1}` (and `(0, len - 1)` at index 0 when cyclic with `len >= 3`).
    pub(crate) sub: Vec<f64>,
    /// Diagonal `(i, i)` of `-L_{r=1}` (always `>= 0`).
    pub(crate) diag: Vec<f64>,
    /// Coupling `(i, i + 1)` of `-L_{r=1}` (and `(len - 1, 0)` at index `len - 1` when cyclic with `len >= 3`).
    pub(crate) sup: Vec<f64>,
}

/// Species-slot descriptor for [`set_r2_neighbour_slots`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpeciesSlotSpec {
    pub(crate) first_slot: usize,
    pub(crate) species: usize,
    pub(crate) field: usize,
}

/// Exact integer row of the dimensionless `r = 1` 3-point stencil matrix `M`.
fn r1_int_row(n: usize, i: usize, boundary: Boundary) -> (usize, [(usize, i64); 3]) {
    let mut cols = [i; 3];
    let mut vals = [-2i64, 0, 0];
    let mut len = 1usize;

    let mut add = |col: usize, delta: i64| {
        for (&existing, slot) in cols[..len].iter().zip(&mut vals[..len]) {
            if existing == col {
                *slot += delta;
                return;
            }
        }
        cols[len] = col;
        vals[len] = delta;
        len += 1;
    };

    if i > 0 {
        add(i - 1, 1);
    } else {
        match boundary {
            Boundary::Periodic => add(n - 1, 1),
            Boundary::NeumannZero => add(i, 1),
            Boundary::DirichletZero => add(i, -1),
        }
    }

    if i + 1 < n {
        add(i + 1, 1);
    } else {
        match boundary {
            Boundary::Periodic => add(0, 1),
            Boundary::NeumannZero => add(i, 1),
            Boundary::DirichletZero => add(i, -1),
        }
    }

    (
        len,
        [(cols[0], vals[0]), (cols[1], vals[1]), (cols[2], vals[2])],
    )
}

fn build_poly_r2_row(n: usize, i: usize, boundary: Boundary, scale_12: f64) -> AxisRow5 {
    let mut cols = [i; 5];
    let mut int_vals = [0i64; 5];
    let mut len = 1usize;

    let mut add_int = |col: usize, delta: i64| {
        for (&existing, slot) in cols[..len].iter().zip(&mut int_vals[..len]) {
            if existing == col {
                *slot += delta;
                return;
            }
        }
        debug_assert!(len < 5);
        cols[len] = col;
        int_vals[len] = delta;
        len += 1;
    };

    let (m_len, m_entries) = r1_int_row(n, i, boundary);
    for &(k, m_ik) in m_entries.iter().take(m_len) {
        add_int(k, 12 * m_ik);
        let (k_len, k_entries) = r1_int_row(n, k, boundary);
        for &(j, m_kj) in k_entries.iter().take(k_len) {
            add_int(j, -(m_ik * m_kj));
        }
    }

    // Order off-diagonal entries deterministically by column offset `[-2, -1, +1, +2]`.
    let int_row_sum: i64 = int_vals[..len].iter().sum();
    let mut row = AxisRow5::from_diag(i);
    row.coeffs[0] = (int_vals[0] as f64) * scale_12;
    row.wall_coeff = (int_row_sum as f64) * scale_12;

    let lookup = |target: usize| -> Option<i64> {
        cols[1..len]
            .iter()
            .zip(&int_vals[1..len])
            .find(|&(&c, _)| c == target)
            .map(|(_, &v)| v)
    };

    let candidates: [Option<usize>; 4] = if boundary == Boundary::Periodic {
        [
            Some((i + n - (2 % n)) % n),
            Some((i + n - 1) % n),
            Some((i + 1) % n),
            Some((i + 2) % n),
        ]
    } else {
        [
            i.checked_sub(2),
            i.checked_sub(1),
            (i + 1 < n).then_some(i + 1),
            (i + 2 < n).then_some(i + 2),
        ]
    };

    for cand in candidates.into_iter().flatten() {
        if cand != i
            && let Some(v) = lookup(cand)
            && !row.cols[1..row.len].contains(&cand)
        {
            row.add_entry(cand, (v as f64) * scale_12);
        }
    }

    row
}

fn build_dirichlet_sbp24_row(n: usize, i: usize, scale_12: f64, w_rel_i: f64) -> AxisRow5 {
    let mut s_diag = -30.0;
    let s_m2 = if i >= 2 { -1.0 } else { 0.0 };
    let mut s_m1 = if i >= 1 { 16.0 } else { 0.0 };
    let mut s_p1 = if i + 1 < n { 16.0 } else { 0.0 };
    let s_p2 = if i + 2 < n { -1.0 } else { 0.0 };

    if i == 0 {
        s_diag = -55.0;
        s_p1 = 20.0;
    } else if i == 1 {
        s_m1 = 20.0;
        s_diag = -31.0;
    }

    if i + 2 == n {
        s_diag = -31.0;
        s_p1 = 20.0;
    } else if i + 1 == n {
        s_m1 = 20.0;
        s_diag = -55.0;
    }

    let factor = scale_12 / w_rel_i;
    let exact_row_sum = s_diag + s_m2 + s_m1 + s_p1 + s_p2;
    let mut row = AxisRow5::from_diag(i);
    row.coeffs[0] = s_diag * factor;
    row.wall_coeff = exact_row_sum * factor;
    if i >= 2 {
        row.add_entry(i - 2, s_m2 * factor);
    }
    if i >= 1 {
        row.add_entry(i - 1, s_m1 * factor);
    }
    if i + 1 < n {
        row.add_entry(i + 1, s_p1 * factor);
    }
    if i + 2 < n {
        row.add_entry(i + 2, s_p2 * factor);
    }
    row
}

impl Axis1dR2 {
    pub(crate) fn build(
        cells: usize,
        length: f64,
        diffusivity: f64,
        boundary: Boundary,
        policy: DirichletSmallGridPolicy,
    ) -> CoreResult<Self> {
        if cells < 2 {
            return Err(invalid("each Cartesian axis needs at least two cells"));
        }
        let h = length / cells as f64;
        if !length.is_finite() || length <= 0.0 || !h.is_finite() || h <= 0.0 {
            return Err(invalid("Cartesian axis length must be positive and finite"));
        }
        let rate = diffusivity / h / h;
        if !diffusivity.is_finite()
            || diffusivity < 0.0
            || !rate.is_finite()
            || (diffusivity > 0.0 && rate == 0.0)
        {
            return Err(invalid(
                "diffusivities must be finite and nonnegative with a representable rate",
            ));
        }
        let scale_12 = rate / 12.0;
        if !scale_12.is_finite() || (rate > 0.0 && scale_12 == 0.0) {
            return Err(invalid("fourth-order rate/12 is outside binary64 range"));
        }

        let (identity, w_rel) = match boundary {
            Boundary::Periodic => (
                AxisDiscretizationIdentity::FourthOrderPeriodic,
                vec![1.0; cells],
            ),
            Boundary::NeumannZero => (
                AxisDiscretizationIdentity::FourthOrderNeumann,
                vec![1.0; cells],
            ),
            Boundary::DirichletZero => {
                if cells >= 4 {
                    let mut w_rel = vec![1.0; cells];
                    w_rel[0] = 25.0 / 24.0;
                    w_rel[1] = 23.0 / 24.0;
                    w_rel[cells - 2] = 23.0 / 24.0;
                    w_rel[cells - 1] = 25.0 / 24.0;
                    (AxisDiscretizationIdentity::FourthOrderDirichletSbp24, w_rel)
                } else {
                    match policy {
                        DirichletSmallGridPolicy::RefuseUnsupported => {
                            return Err(invalid(
                                "fourth-order DirichletZero SBP requires at least 4 cells per axis; \
                                 pass DirichletSmallGridPolicy::FallbackUniformWPoly to opt into \
                                 the N < 4 polynomial fallback",
                            ));
                        }
                        DirichletSmallGridPolicy::FallbackUniformWPoly => (
                            AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4,
                            vec![1.0; cells],
                        ),
                    }
                }
            }
        };

        let weights: Vec<f64> = w_rel.iter().map(|&wr| h * wr).collect();
        if !weights.iter().all(|w| w.is_finite() && *w > 0.0) {
            return Err(invalid("axis quadrature weight is outside binary64 range"));
        }

        let mut rows = Vec::with_capacity(cells);
        for (i, &wr) in w_rel.iter().enumerate() {
            let row = match identity {
                AxisDiscretizationIdentity::FourthOrderDirichletSbp24 => {
                    build_dirichlet_sbp24_row(cells, i, scale_12, wr)
                }
                AxisDiscretizationIdentity::FourthOrderPeriodic
                | AxisDiscretizationIdentity::FourthOrderNeumann
                | AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4 => {
                    build_poly_r2_row(cells, i, boundary, scale_12)
                }
            };
            if !row.coeffs[..row.len].iter().all(|c| c.is_finite()) {
                return Err(invalid("axis stencil entry is outside binary64 range"));
            }
            rows.push(row);
        }

        let interior_coeffs = [
            -scale_12,
            16.0 * scale_12,
            -30.0 * scale_12,
            16.0 * scale_12,
            -scale_12,
        ];

        Ok(Self {
            len: cells,
            boundary,
            identity,
            rate,
            w_rel,
            weights,
            interior_coeffs,
            rows,
        })
    }

    #[inline]
    pub(crate) fn is_fallback(&self) -> bool {
        self.identity == AxisDiscretizationIdentity::FallbackDirichletUniformWPolyNlt4
    }
}

/// Returns the compact 5-entry row descriptor for cell `idx` of a 1D `r = 2` axis.
#[inline]
pub(crate) fn axis_1d_r2_row(axis: &Axis1dR2, idx: usize) -> AxisRow5 {
    axis.rows[idx]
}

/// Builds the exact conservative `r = 1` tridiagonal positive-semidefinite line operator
/// `-H^{-1} S_{r=1}` sharing the diagonal norm `H` of the `r = 2` axis.
pub(crate) fn axis_1d_r1_conductances(
    cells: usize,
    length: f64,
    diffusivity: f64,
    boundary: Boundary,
    policy: DirichletSmallGridPolicy,
) -> CoreResult<Axis1dR1> {
    let r2 = Axis1dR2::build(cells, length, diffusivity, boundary, policy)?;
    let rate = r2.rate;
    let mut sub = vec![0.0; cells];
    let mut diag = vec![0.0; cells];
    let mut sup = vec![0.0; cells];
    let cyclic = boundary == Boundary::Periodic && cells >= 3;

    for (i, &wr) in r2.w_rel.iter().enumerate() {
        let inv_w = 1.0 / wr;
        let (m_len, m_entries) = r1_int_row(cells, i, boundary);
        for &(col, val) in m_entries.iter().take(m_len) {
            let entry = -(val as f64) * rate * inv_w;
            if col == i {
                diag[i] = entry;
            } else if i > 0 && col == i - 1 {
                sub[i] = entry;
            } else if i + 1 < cells && col == i + 1 {
                sup[i] = entry;
            } else if cyclic && i == 0 && col == cells - 1 {
                sub[0] = entry;
            } else if cyclic && i + 1 == cells && col == 0 {
                sup[cells - 1] = entry;
            }
        }
    }

    Ok(Axis1dR1 { sub, diag, sup })
}

pub(crate) fn build_axes_for_grid(
    grid: &CartesianGrid,
    diffusivity: &[f64],
    policy: DirichletSmallGridPolicy,
) -> CoreResult<Vec<Axis1dR2>> {
    let dims = grid.dims();
    if diffusivity.len() != dims {
        return Err(invalid("one diffusivity per grid axis is required"));
    }
    let mut axes = Vec::with_capacity(dims);
    for (a, &d) in diffusivity.iter().enumerate() {
        axes.push(Axis1dR2::build(
            grid.cells()[a],
            grid.lengths()[a],
            d,
            grid.boundaries()[a],
            policy,
        )?);
    }
    Ok(axes)
}

pub(crate) fn tensor_weights(
    grid: &CartesianGrid,
    axes: &[Axis1dR2],
    species: usize,
) -> CoreResult<Vec<f64>> {
    let mut weights = vec![0.0; grid.count() * species];
    grid.for_each_cell(|cell, coords| {
        let mut w = 1.0;
        for (a, ax) in axes.iter().enumerate() {
            w *= ax.weights[coords[a]];
        }
        let base = species * cell;
        weights[base..base + species].fill(w);
    });
    if !weights.iter().all(|w| w.is_finite() && *w > 0.0) {
        return Err(invalid(
            "tensor-product quadrature weights are outside binary64 range",
        ));
    }
    Ok(weights)
}

#[inline]
pub(crate) fn cell_strides(grid: &CartesianGrid) -> [usize; 3] {
    let cells = grid.cells();
    let sx = 1;
    let sy = cells[0];
    let sz = cells[0] * cells.get(1).copied().unwrap_or(1);
    [sx, sy, sz]
}

/// Sets the up-to-`4 * dims` off-diagonal neighbour slots for one species on a Cartesian grid.
pub(crate) fn set_r2_neighbour_slots(
    grid: &CartesianGrid,
    axes: &[Axis1dR2],
    builder: &mut StructureBuilder,
    row: usize,
    spec: SpeciesSlotSpec,
    cell: usize,
    coords: [usize; 3],
) {
    let strides = cell_strides(grid);
    for (axis, ax) in axes.iter().enumerate() {
        let r = axis_1d_r2_row(ax, coords[axis]);
        let stride = strides[axis];
        let c0 = coords[axis];
        for (offset, &target_col) in r.cols[1..r.len].iter().enumerate() {
            let neighbor_cell = cell - c0 * stride + target_col * stride;
            builder.set(
                row,
                spec.first_slot + 4 * axis + offset,
                spec.field + spec.species * neighbor_cell,
            );
        }
    }
}

/// Computes `(diag_coeff, off_diag_coeffs[..4 * dims])` matching [`set_r2_neighbour_slots`].
#[inline]
pub(crate) fn laplacian_r2_row(axes: &[Axis1dR2], coords: [usize; 3]) -> (f64, [f64; 12]) {
    let mut centre = 0.0;
    let mut off = [0.0; 12];
    for (axis, ax) in axes.iter().enumerate() {
        let r = axis_1d_r2_row(ax, coords[axis]);
        centre += r.coeffs[0];
        for (offset, &coeff) in r.coeffs[1..r.len].iter().enumerate() {
            off[4 * axis + offset] = coeff;
        }
    }
    (centre, off)
}

/// Evaluates a contiguous range `[start .. start + out.len())` of a 1D `r = 2` axis operator.
#[inline]
pub(crate) fn eval_1d_scalar_range(axis_x: &Axis1dR2, u: &[f64], start: usize, out: &mut [f64]) {
    let nx = axis_x.len;
    let end = start + out.len();
    let [cm2, cm1, _c0, _cp1, _cp2] = axis_x.interior_coeffs;

    let int_lo = start.max(2);
    let int_hi = end.min(nx.saturating_sub(2));

    if int_lo < int_hi {
        for (local, dst) in out[..int_lo - start].iter_mut().enumerate() {
            *dst = axis_x.rows[start + local].apply_contiguous(u);
        }
        let interior_out = &mut out[int_lo - start..int_hi - start];
        let u_m2 = &u[int_lo - 2..int_hi - 2];
        let u_m1 = &u[int_lo - 1..int_hi - 1];
        let u_0 = &u[int_lo..int_hi];
        let u_p1 = &u[int_lo + 1..int_hi + 1];
        let u_p2 = &u[int_lo + 2..int_hi + 2];
        for (dst, ((((&um2, &um1), &u0), &up1), &up2)) in interior_out
            .iter_mut()
            .zip(u_m2.iter().zip(u_m1).zip(u_0).zip(u_p1).zip(u_p2))
        {
            *dst = cm1 * ((um1 - u0) + (up1 - u0)) + cm2 * ((um2 - u0) + (up2 - u0));
        }
        for (offset, dst) in out[int_hi - start..].iter_mut().enumerate() {
            *dst = axis_x.rows[int_hi + offset].apply_contiguous(u);
        }
    } else {
        for (local, dst) in out.iter_mut().enumerate() {
            *dst = axis_x.rows[start + local].apply_contiguous(u);
        }
    }
}

/// Evaluates one `x`-line `(j, k)` for a scalar field (`species == 1`).
#[inline]
pub(crate) fn eval_scalar_x_line(
    axes: &[Axis1dR2],
    u: &[f64],
    line_idx: usize,
    out_line: &mut [f64],
) {
    let dims = axes.len();
    let nx = axes[0].len;
    let ny = if dims >= 2 { axes[1].len } else { 1 };
    let j = if dims >= 2 { line_idx % ny } else { 0 };
    let k = if dims == 3 { line_idx / ny } else { 0 };
    let base = line_idx * nx;
    let ux = &u[base..base + nx];

    eval_1d_scalar_range(&axes[0], ux, 0, out_line);

    if dims >= 2 {
        let row_y = &axes[1].rows[j];
        let plane_base = k * ny * nx;
        if row_y.wall_coeff != 0.0 {
            let wc = row_y.wall_coeff;
            for (dst, &u0) in out_line.iter_mut().zip(ux) {
                *dst += wc * u0;
            }
        }
        for (&col_y, &c) in row_y.cols[1..row_y.len]
            .iter()
            .zip(&row_y.coeffs[1..row_y.len])
        {
            let src_start = plane_base + col_y * nx;
            let src = &u[src_start..src_start + nx];
            for ((dst, &val), &u0) in out_line.iter_mut().zip(src).zip(ux) {
                *dst += c * (val - u0);
            }
        }
    }

    if dims == 3 {
        let row_z = &axes[2].rows[k];
        let plane_stride = ny * nx;
        let row_off = j * nx;
        if row_z.wall_coeff != 0.0 {
            let wc = row_z.wall_coeff;
            for (dst, &u0) in out_line.iter_mut().zip(ux) {
                *dst += wc * u0;
            }
        }
        for (&col_z, &c) in row_z.cols[1..row_z.len]
            .iter()
            .zip(&row_z.coeffs[1..row_z.len])
        {
            let src_start = col_z * plane_stride + row_off;
            let src = &u[src_start..src_start + nx];
            for ((dst, &val), &u0) in out_line.iter_mut().zip(src).zip(ux) {
                *dst += c * (val - u0);
            }
        }
    }
}

/// Applies the `r = 2` Cartesian operator to one interleaved species `in_species` of `u` and
/// writes the result into species slot `out_species` of `out` (`species` interleaved channels).
///
/// Zero heap allocations; [`SpatialExecMode::Serial`] and [`SpatialExecMode::RayonParallel`]
/// execute identical per-cell arithmetic and are bit-for-bit identical.
pub(crate) fn apply_species_into(
    axes: &[Axis1dR2],
    exec_mode: SpatialExecMode,
    u: &[f64],
    out: &mut [f64],
    species: usize,
    in_species: usize,
    out_species: usize,
) {
    let dims = axes.len();
    let nx = axes[0].len;
    let ny = if dims >= 2 { axes[1].len } else { 1 };
    let nz = if dims == 3 { axes[2].len } else { 1 };
    let total_cells = nx * ny * nz;
    let parallel = exec_mode.should_parallelize(total_cells);

    if species == 1 {
        if dims == 1 {
            if parallel {
                let chunk_len = (nx / rayon::current_num_threads().max(1)).max(256);
                out.par_chunks_mut(chunk_len)
                    .enumerate()
                    .for_each(|(chunk_idx, chunk)| {
                        eval_1d_scalar_range(&axes[0], u, chunk_idx * chunk_len, chunk);
                    });
            } else {
                eval_1d_scalar_range(&axes[0], u, 0, out);
            }
        } else if parallel {
            out.par_chunks_exact_mut(nx)
                .enumerate()
                .for_each(|(line_idx, out_line)| {
                    eval_scalar_x_line(axes, u, line_idx, out_line);
                });
        } else {
            for (line_idx, out_line) in out.chunks_exact_mut(nx).enumerate() {
                eval_scalar_x_line(axes, u, line_idx, out_line);
            }
        }
        return;
    }

    let line_width = species * nx;
    if dims == 1 {
        let eval_1d_species = |start_cell: usize, out_chunk: &mut [f64]| {
            let chunk_cells = out_chunk.len() / species;
            let [cm2, cm1, _c0, _cp1, _cp2] = axes[0].interior_coeffs;
            for local in 0..chunk_cells {
                let i = start_cell + local;
                let val = if i >= 2 && i + 2 < nx {
                    let u0 = u[in_species + species * i];
                    let um2 = u[in_species + species * (i - 2)];
                    let um1 = u[in_species + species * (i - 1)];
                    let up1 = u[in_species + species * (i + 1)];
                    let up2 = u[in_species + species * (i + 2)];
                    cm1 * ((um1 - u0) + (up1 - u0)) + cm2 * ((um2 - u0) + (up2 - u0))
                } else {
                    axes[0].rows[i].apply_strided(u, in_species, species)
                };
                out_chunk[out_species + species * local] = val;
            }
        };
        if parallel {
            let chunk_cells = (nx / rayon::current_num_threads().max(1)).max(256);
            out.par_chunks_mut(chunk_cells * species)
                .enumerate()
                .for_each(|(chunk_idx, chunk)| {
                    eval_1d_species(chunk_idx * chunk_cells, chunk);
                });
        } else {
            eval_1d_species(0, out);
        }
        return;
    }

    let eval_interleaved_line = |line_idx: usize, out_line: &mut [f64]| {
        let j = line_idx % ny;
        let k = if dims == 3 { line_idx / ny } else { 0 };
        let base_in = in_species + line_idx * line_width;
        let [cm2, cm1, _c0, _cp1, _cp2] = axes[0].interior_coeffs;

        for i in 0..nx {
            let val = if i >= 2 && i + 2 < nx {
                let u0 = u[base_in + species * i];
                let um2 = u[base_in + species * (i - 2)];
                let um1 = u[base_in + species * (i - 1)];
                let up1 = u[base_in + species * (i + 1)];
                let up2 = u[base_in + species * (i + 2)];
                cm1 * ((um1 - u0) + (up1 - u0)) + cm2 * ((um2 - u0) + (up2 - u0))
            } else {
                axes[0].rows[i].apply_strided(u, base_in, species)
            };
            out_line[out_species + species * i] = val;
        }

        let row_y = &axes[1].rows[j];
        let plane_base = k * ny * line_width + in_species;
        if row_y.wall_coeff != 0.0 {
            let wc = row_y.wall_coeff;
            for i in 0..nx {
                out_line[out_species + species * i] += wc * u[base_in + species * i];
            }
        }
        for (&col_y, &c) in row_y.cols[1..row_y.len]
            .iter()
            .zip(&row_y.coeffs[1..row_y.len])
        {
            let src_base = plane_base + col_y * line_width;
            for i in 0..nx {
                out_line[out_species + species * i] +=
                    c * (u[src_base + species * i] - u[base_in + species * i]);
            }
        }

        if dims == 3 {
            let row_z = &axes[2].rows[k];
            let plane_stride = ny * line_width;
            let row_off = j * line_width + in_species;
            if row_z.wall_coeff != 0.0 {
                let wc = row_z.wall_coeff;
                for i in 0..nx {
                    out_line[out_species + species * i] += wc * u[base_in + species * i];
                }
            }
            for (&col_z, &c) in row_z.cols[1..row_z.len]
                .iter()
                .zip(&row_z.coeffs[1..row_z.len])
            {
                let src_base = col_z * plane_stride + row_off;
                for i in 0..nx {
                    out_line[out_species + species * i] +=
                        c * (u[src_base + species * i] - u[base_in + species * i]);
                }
            }
        }
    };

    if parallel {
        out.par_chunks_exact_mut(line_width)
            .enumerate()
            .for_each(|(line_idx, out_line)| {
                eval_interleaved_line(line_idx, out_line);
            });
    } else {
        for (line_idx, out_line) in out.chunks_exact_mut(line_width).enumerate() {
            eval_interleaved_line(line_idx, out_line);
        }
    }
}

/// Fourth-order (`r = 2`) diagonal-norm SBP Cartesian Laplacian `u_t = sum_a D_a d_aa u` in
/// 1D, 2D, and 3D with per-axis diffusivities and boundary conditions.
///
/// Conservative whenever no axis is [`Boundary::DirichletZero`]; exact `H`-self-adjoint and
/// negative semidefinite in the tensor-product SBP quadrature norm `H = diag(w)` for every
/// boundary combination.
#[derive(Clone, Debug)]
pub struct CartesianLaplacian4Sbp {
    name: String,
    grid: CartesianGrid,
    diffusivity: [f64; 3],
    rates: [f64; 3],
    axes: Vec<Axis1dR2>,
    identities: [AxisDiscretizationIdentity; 3],
    policy: DirichletSmallGridPolicy,
    exec_mode: SpatialExecMode,
    structure: OperatorStructure,
}

impl CartesianLaplacian4Sbp {
    /// Builds the fourth-order SBP Laplacian using [`DirichletSmallGridPolicy::RefuseUnsupported`]
    /// and [`SpatialExecMode::Serial`].
    pub fn new(grid: CartesianGrid, diffusivity: &[f64]) -> CoreResult<Self> {
        Self::new_with_policy(
            grid,
            diffusivity,
            DirichletSmallGridPolicy::RefuseUnsupported,
            SpatialExecMode::Serial,
        )
    }

    /// Builds the fourth-order SBP Laplacian with explicit small-grid policy and execution mode.
    pub fn new_with_policy(
        grid: CartesianGrid,
        diffusivity: &[f64],
        policy: DirichletSmallGridPolicy,
        exec_mode: SpatialExecMode,
    ) -> CoreResult<Self> {
        let rates = grid.rates(diffusivity)?;
        let axes = build_axes_for_grid(&grid, diffusivity, policy)?;
        let dims = grid.dims();
        let n = grid.count();
        let mut builder = StructureBuilder::new(n, 1 + 4 * dims)?;
        let spec = SpeciesSlotSpec {
            first_slot: 1,
            species: 1,
            field: 0,
        };
        grid.for_each_cell(|cell, coords| {
            set_r2_neighbour_slots(&grid, &axes, &mut builder, cell, spec, cell, coords);
        });
        let weights = tensor_weights(&grid, &axes, 1)?;
        let used_fallback = axes.iter().any(Axis1dR2::is_fallback);
        let order = if used_fallback {
            SpatialOrder::Second
        } else {
            SpatialOrder::Fourth
        };
        let structure = builder.finish(Declarations {
            species: 1,
            weights,
            stencil_radius: 2,
            linear: true,
            conservative: grid.is_closed(),
            order,
            lines: grid.lines(1),
        })?;
        let mut d = [0.0; 3];
        d[..dims].copy_from_slice(diffusivity);
        let mut identities = [AxisDiscretizationIdentity::FourthOrderPeriodic; 3];
        for (slot, ax) in identities.iter_mut().zip(&axes) {
            *slot = ax.identity;
        }
        Ok(Self {
            name: format!("mol-laplacian4-sbp-{}", grid.name()),
            grid,
            diffusivity: d,
            rates,
            axes,
            identities,
            policy,
            exec_mode,
            structure,
        })
    }

    /// One-dimensional fourth-order SBP Laplacian on `[0, length]`.
    pub fn line(
        cells: usize,
        length: f64,
        diffusivity: f64,
        boundary: Boundary,
    ) -> CoreResult<Self> {
        Self::new(
            CartesianGrid::new(&[cells], &[length], &[boundary])?,
            &[diffusivity],
        )
    }

    /// Two-dimensional fourth-order SBP Laplacian.
    pub fn rectangle(
        cells: [usize; 2],
        lengths: [f64; 2],
        diffusivity: [f64; 2],
        boundary: [Boundary; 2],
    ) -> CoreResult<Self> {
        Self::new(
            CartesianGrid::new(&cells, &lengths, &boundary)?,
            &diffusivity,
        )
    }

    /// Three-dimensional (anisotropic) box fourth-order SBP Laplacian.
    pub fn cuboid(
        cells: [usize; 3],
        lengths: [f64; 3],
        diffusivity: [f64; 3],
        boundary: [Boundary; 3],
    ) -> CoreResult<Self> {
        Self::new(
            CartesianGrid::new(&cells, &lengths, &boundary)?,
            &diffusivity,
        )
    }

    /// Returns a copy with an updated execution mode (`Serial` or `RayonParallel`).
    pub fn with_exec_mode(mut self, exec_mode: SpatialExecMode) -> Self {
        self.exec_mode = exec_mode;
        self
    }

    /// Current execution mode.
    pub fn exec_mode(&self) -> SpatialExecMode {
        self.exec_mode
    }

    /// Underlying Cartesian grid.
    pub fn grid(&self) -> &CartesianGrid {
        &self.grid
    }

    /// Diffusivity per axis.
    pub fn diffusivity(&self) -> &[f64] {
        &self.diffusivity[..self.grid.dims()]
    }

    /// `D_a / h_a^2` per axis.
    pub fn rates(&self) -> &[f64] {
        &self.rates[..self.grid.dims()]
    }

    /// Exact discretization identity selected on each axis.
    pub fn axis_identities(&self) -> &[AxisDiscretizationIdentity] {
        &self.identities[..self.grid.dims()]
    }

    /// Active small-grid Dirichlet policy.
    pub fn dirichlet_policy(&self) -> DirichletSmallGridPolicy {
        self.policy
    }

    /// Whether any axis fell back to the `N < 4` uniform-weight polynomial closure.
    pub fn used_small_grid_fallback(&self) -> bool {
        self.axes.iter().any(Axis1dR2::is_fallback)
    }

    /// 1D quadrature weights along `axis` (if `axis < dims`).
    pub fn axis_weights(&self, axis: usize) -> Option<&[f64]> {
        self.axes.get(axis).map(|ax| ax.weights.as_slice())
    }

    pub(crate) fn axes(&self) -> &[Axis1dR2] {
        &self.axes
    }
}

impl MolOperator for CartesianLaplacian4Sbp {
    fn name(&self) -> &str {
        &self.name
    }

    fn structure(&self) -> &OperatorStructure {
        &self.structure
    }

    fn apply_into(&self, _t: f64, u: &[f64], out: &mut [f64]) -> CoreResult<()> {
        let n = self.grid.count();
        check_len(n, u.len(), "SBP Laplacian state")?;
        check_len(n, out.len(), "SBP Laplacian output")?;
        apply_species_into(&self.axes, self.exec_mode, u, out, 1, 0, 0);
        Ok(())
    }

    fn jvp_into(&self, t: f64, u: &[f64], v: &[f64], out: &mut [f64]) -> CoreResult<()> {
        check_len(self.grid.count(), u.len(), "SBP Laplacian JVP state")?;
        self.apply_into(t, v, out)
    }

    fn jacobian_values_into(&self, _t: f64, u: &[f64], values: &mut [f64]) -> CoreResult<()> {
        check_len(self.grid.count(), u.len(), "SBP Laplacian Jacobian state")?;
        check_len(
            self.structure.pattern().nnz(),
            values.len(),
            "SBP Laplacian Jacobian values",
        )?;
        values.fill(0.0);
        let width = 1 + 4 * self.grid.dims();
        self.grid.for_each_cell(|cell, coords| {
            let (centre, off) = laplacian_r2_row(&self.axes, coords);
            let mut row = [0.0; 13];
            row[0] = centre;
            row[1..13].copy_from_slice(&off);
            self.structure.scatter(values, cell, &row[..width]);
        });
        Ok(())
    }
}
