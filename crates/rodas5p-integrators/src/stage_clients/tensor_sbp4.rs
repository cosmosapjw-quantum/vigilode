//! Opt-in tensor fast-diagonalization stage client and right preconditioner for
//! fourth-order Cartesian SBP Laplacians (`RL-N9`).
//!
//! For each axis `a in 0..dims` of a 1D, 2D, or 3D [`CartesianGrid`] with
//! `Periodic`, `NeumannZero`, or `DirichletZero` (`N >= 4`) boundaries, builds
//! the exact 1D unit-diffusivity SBP4 operator `A_a` and diagonal quadrature
//! weights `W_a` from [`CartesianLaplacian4Sbp`], symmetrizes
//! `S_a = W_a^{1/2} A_a W_a^{-1/2}`, and computes the real symmetric
//! eigendecomposition `S_a = Q_a diag(lambda_a) Q_a^T` once at construction.
//!
//! Subsequent stage solves `(alpha * I - c_s * I - sum_a d_{s,a} A_a)^{-1}` run
//! with zero hot-loop heap allocations via 1D mode contractions and spectral
//! diagonal division, implementing both [`StageLinearSystem`] and
//! [`StagePreconditioner`].

use faer::{Mat, Side};
use rodas5p_core::{CoreError, CoreResult, WorkCounters};

use crate::mol::v2_r2::CartesianLaplacian4Sbp;
use crate::mol::{CartesianGrid, MolOperator};
use crate::{OdeProblem, StageLinearSystem, StagePreconditioner};

/// Identifier reported by [`StagePreconditioner::id`].
pub const TENSOR_SBP4_PRECONDITIONER_ID: &str = "tensor-sbp4-fast-diag";

fn invalid(msg: &str) -> CoreError {
    CoreError::InvalidInput(format!("tensor_sbp4: {msg}"))
}

/// Linear diffusion + scalar shift specification for one interleaved state species.
#[derive(Clone, Debug)]
pub struct TensorSbp4Species {
    /// Diffusivity per Cartesian axis (length `grid.dims()`).
    pub diffusivities: Vec<f64>,
    /// Constant diagonal linear reaction shift `c_s` in `J_0 = sum_a d_{s,a} A_a + c_s I`
    /// (for example `-decay` on `D1` Helmholtz or `-feed` on `D3` Gray-Scott).
    pub linear_shift: f64,
}

#[derive(Clone, Debug)]
struct AxisEigen1d {
    /// `fwd[k * n + j] = Q[j, k] * sqrt(w[j])` (row-major `n x n`).
    fwd: Vec<f64>,
    /// `bwd[j * n + k] = Q[j, k] / sqrt(w[j])` (row-major `n x n`).
    bwd: Vec<f64>,
    /// Real eigenvalues `lambda[k] <= 0`.
    eigs: Vec<f64>,
}

impl AxisEigen1d {
    fn from_axis(n: usize, length: f64, bc: crate::mol::Boundary) -> CoreResult<Self> {
        let g1 = CartesianGrid::new(&[n], &[length], &[bc])?;
        let op1 = CartesianLaplacian4Sbp::new(g1, &[1.0])?;
        let weights = op1.structure().weights();
        if weights.len() != n || weights.iter().any(|&w| !w.is_finite() || w <= 0.0) {
            return Err(invalid(
                "1D SBP4 quadrature weights must be positive finite",
            ));
        }
        let sqrt_w: Vec<f64> = weights.iter().map(|&w| w.sqrt()).collect();
        let inv_sqrt_w: Vec<f64> = sqrt_w.iter().map(|&s| 1.0 / s).collect();

        // Extract exact 1D unit-diffusivity operator A by column probing.
        let mut e_j = vec![0.0; n];
        let mut col = vec![0.0; n];
        let mut a_cols = vec![0.0; n * n]; // a_cols[j * n + i] = A[i, j]
        for j in 0..n {
            e_j[j] = 1.0;
            op1.apply_into(0.0, &e_j, &mut col)?;
            e_j[j] = 0.0;
            a_cols[j * n..(j + 1) * n].copy_from_slice(&col);
        }

        // Symmetrize S = W^{1/2} A W^{-1/2} and verify W-self-adjointness.
        let mut sym = Mat::<f64>::zeros(n, n);
        let mut max_entry = 0.0_f64;
        let mut max_asym = 0.0_f64;
        for i in 0..n {
            for j in 0..n {
                let sij = sqrt_w[i] * a_cols[j * n + i] * inv_sqrt_w[j];
                let sji = sqrt_w[j] * a_cols[i * n + j] * inv_sqrt_w[i];
                max_entry = max_entry.max(sij.abs());
                max_asym = max_asym.max((sij - sji).abs());
                sym[(i, j)] = 0.5 * (sij + sji);
            }
        }
        if max_asym > 1.0e-11 * max_entry.max(1.0) {
            return Err(invalid(
                "1D SBP4 operator failed W-symmetrization tolerance",
            ));
        }

        let eig = sym.self_adjoint_eigen(Side::Lower).map_err(|_| {
            CoreError::LinearSolve("1D SBP4 symmetric eigendecomposition failed".into())
        })?;
        let s_diag = eig.S().column_vector();
        let q = eig.U();

        let mut eigs = Vec::with_capacity(n);
        let mut fwd = vec![0.0; n * n];
        let mut bwd = vec![0.0; n * n];
        for k in 0..n {
            let lam = s_diag[k];
            if !lam.is_finite() {
                return Err(CoreError::LinearSolve("nonfinite SBP4 eigenvalue".into()));
            }
            eigs.push(lam);
            for j in 0..n {
                let qjk = q[(j, k)];
                fwd[k * n + j] = qjk * sqrt_w[j];
                bwd[j * n + k] = qjk * inv_sqrt_w[j];
            }
        }
        Ok(Self { fwd, bwd, eigs })
    }
}

/// Apply `M` (`n x n` row-major) along axis `axis` (`0, 1, or 2`) of a `cells`
/// tensor (`axis 0` fastest) from `src` into `dst` with zero allocations.
fn contract_axis(cells: [usize; 3], axis: usize, mat: &[f64], src: &[f64], dst: &mut [f64]) {
    let n0 = cells[0];
    let n1 = cells[1];
    let n2 = cells[2];
    match axis {
        0 => {
            let lines = n1 * n2;
            for line in 0..lines {
                let base = line * n0;
                let s = &src[base..base + n0];
                let d = &mut dst[base..base + n0];
                for (r, out_val) in d.iter_mut().enumerate() {
                    let row = &mat[r * n0..(r + 1) * n0];
                    let mut sum = 0.0;
                    for c in 0..n0 {
                        sum += row[c] * s[c];
                    }
                    *out_val = sum;
                }
            }
        }
        1 => {
            let plane = n0 * n1;
            for k in 0..n2 {
                let zbase = k * plane;
                for r in 0..n1 {
                    let dst_row = &mut dst[zbase + r * n0..zbase + (r + 1) * n0];
                    dst_row.fill(0.0);
                    let mrow = &mat[r * n1..(r + 1) * n1];
                    for (c, &mrc) in mrow.iter().enumerate() {
                        let src_row = &src[zbase + c * n0..zbase + (c + 1) * n0];
                        for i in 0..n0 {
                            dst_row[i] += mrc * src_row[i];
                        }
                    }
                }
            }
        }
        2 => {
            let plane = n0 * n1;
            for r in 0..n2 {
                let dst_plane = &mut dst[r * plane..(r + 1) * plane];
                dst_plane.fill(0.0);
                let mrow = &mat[r * n2..(r + 1) * n2];
                for (c, &mrc) in mrow.iter().enumerate() {
                    let src_plane = &src[c * plane..(c + 1) * plane];
                    for idx in 0..plane {
                        dst_plane[idx] += mrc * src_plane[idx];
                    }
                }
            }
        }
        _ => unreachable!("CartesianGrid has at most 3 axes"),
    }
}

/// Tensor fast-diagonalization stage client and right preconditioner for
/// 1D/2D/3D Cartesian SBP4 operators (scalar or interleaved multi-species).
#[derive(Clone, Debug)]
pub struct TensorSbp4StageClient {
    dims: usize,
    cells: [usize; 3],
    grid_count: usize,
    axes: Vec<AxisEigen1d>,
    species: Vec<TensorSbp4Species>,
    /// Precomputed inverse spectral diagonals `[species][grid_count]` for current `shift`.
    inv_diag: Vec<f64>,
    current_shift: Option<f64>,
    buf_a: Vec<f64>,
    buf_b: Vec<f64>,
}

impl TensorSbp4StageClient {
    /// Construct the tensor fast-diagonalization client, computing the 1D
    /// symmetric SBP4 eigendecompositions once.
    pub fn new(grid: &CartesianGrid, species: Vec<TensorSbp4Species>) -> CoreResult<Self> {
        let dims = grid.dims();
        if !(1..=3).contains(&dims) {
            return Err(invalid("grid must have 1 to 3 dimensions"));
        }
        if species.is_empty() {
            return Err(invalid("at least one species must be specified"));
        }
        for sp in &species {
            if sp.diffusivities.len() != dims
                || sp.diffusivities.iter().any(|&d| !d.is_finite() || d < 0.0)
                || !sp.linear_shift.is_finite()
            {
                return Err(invalid("invalid species diffusivity or linear shift"));
            }
        }
        let mut cells = [1usize; 3];
        let mut axes = Vec::with_capacity(dims);
        for (a, slot) in cells.iter_mut().enumerate().take(dims) {
            *slot = grid.cells()[a];
            axes.push(AxisEigen1d::from_axis(
                grid.cells()[a],
                grid.lengths()[a],
                grid.boundaries()[a],
            )?);
        }
        let grid_count = grid.count();
        let total = grid_count * species.len();
        Ok(Self {
            dims,
            cells,
            grid_count,
            axes,
            species,
            inv_diag: vec![0.0; total],
            current_shift: None,
            buf_a: vec![0.0; grid_count],
            buf_b: vec![0.0; grid_count],
        })
    }

    /// Total state vector dimension (`grid.count() * species.len()`).
    pub fn total_dimension(&self) -> usize {
        self.grid_count * self.species.len()
    }

    fn prepare_shift_inner(&mut self, shift: f64) -> CoreResult<()> {
        if !shift.is_finite() || shift <= 0.0 {
            return Err(CoreError::LinearSolve(
                "tensor SBP4 stage shift must be finite positive".into(),
            ));
        }
        if self.current_shift == Some(shift) {
            return Ok(());
        }
        let n0 = self.cells[0];
        let n1 = self.cells[1];
        let n2 = self.cells[2];
        let e0 = &self.axes[0].eigs;
        let e1 = if self.dims >= 2 {
            self.axes[1].eigs.as_slice()
        } else {
            &[0.0][..]
        };
        let e2 = if self.dims >= 3 {
            self.axes[2].eigs.as_slice()
        } else {
            &[0.0][..]
        };

        for (s_idx, sp) in self.species.iter().enumerate() {
            let d0 = sp.diffusivities[0];
            let d1 = if self.dims >= 2 {
                sp.diffusivities[1]
            } else {
                0.0
            };
            let d2 = if self.dims >= 3 {
                sp.diffusivities[2]
            } else {
                0.0
            };
            let base = s_idx * self.grid_count;
            let shift_eff = shift - sp.linear_shift;
            let mut idx = 0usize;
            for &l2 in e2.iter().take(n2) {
                let s2 = shift_eff - d2 * l2;
                for &l1 in e1.iter().take(n1) {
                    let s12 = s2 - d1 * l1;
                    for &l0 in e0.iter().take(n0) {
                        let denom = s12 - d0 * l0;
                        if !denom.is_finite() || denom.abs() <= 1.0e-300 {
                            return Err(CoreError::LinearSolve(
                                "singular tensor SBP4 spectral denominator".into(),
                            ));
                        }
                        self.inv_diag[base + idx] = 1.0 / denom;
                        idx += 1;
                    }
                }
            }
        }
        self.current_shift = Some(shift);
        Ok(())
    }

    fn apply_in_place_inner(&mut self, x: &mut [f64]) -> CoreResult<()> {
        if self.current_shift.is_none() {
            return Err(CoreError::LinearSolve(
                "tensor SBP4 prepare/factor must be called before apply".into(),
            ));
        }
        let n_sp = self.species.len();
        let gc = self.grid_count;
        if x.len() != gc * n_sp {
            return Err(invalid("tensor SBP4 state length mismatch"));
        }

        for s_idx in 0..n_sp {
            if n_sp == 1 {
                self.buf_a.copy_from_slice(x);
            } else {
                for c in 0..gc {
                    self.buf_a[c] = x[c * n_sp + s_idx];
                }
            }

            // Forward mode contractions along axes 0..dims.
            let mut in_a = true;
            for a in 0..self.dims {
                if in_a {
                    contract_axis(
                        self.cells,
                        a,
                        &self.axes[a].fwd,
                        &self.buf_a,
                        &mut self.buf_b,
                    );
                } else {
                    contract_axis(
                        self.cells,
                        a,
                        &self.axes[a].fwd,
                        &self.buf_b,
                        &mut self.buf_a,
                    );
                }
                in_a = !in_a;
            }

            // Spectral diagonal scaling.
            let diag = &self.inv_diag[s_idx * gc..(s_idx + 1) * gc];
            let active = if in_a {
                &mut self.buf_a
            } else {
                &mut self.buf_b
            };
            for (v, &inv_d) in active.iter_mut().zip(diag.iter()) {
                *v *= inv_d;
            }

            // Backward mode contractions along axes 0..dims.
            for a in 0..self.dims {
                if in_a {
                    contract_axis(
                        self.cells,
                        a,
                        &self.axes[a].bwd,
                        &self.buf_a,
                        &mut self.buf_b,
                    );
                } else {
                    contract_axis(
                        self.cells,
                        a,
                        &self.axes[a].bwd,
                        &self.buf_b,
                        &mut self.buf_a,
                    );
                }
                in_a = !in_a;
            }

            let out = if in_a { &self.buf_a } else { &self.buf_b };
            if n_sp == 1 {
                x.copy_from_slice(out);
            } else {
                for (c, &val) in out.iter().enumerate() {
                    x[c * n_sp + s_idx] = val;
                }
            }
        }
        Ok(())
    }
}

impl StagePreconditioner for TensorSbp4StageClient {
    fn dimension(&self) -> usize {
        self.total_dimension()
    }

    fn id(&self) -> &'static str {
        TENSOR_SBP4_PRECONDITIONER_ID
    }

    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.prepare_shift_inner(shift)
    }

    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        self.apply_in_place_inner(x)
    }

    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}

impl StageLinearSystem for TensorSbp4StageClient {
    fn dimension(&self) -> usize {
        self.total_dimension()
    }

    fn linearize(
        &mut self,
        _problem: &OdeProblem,
        _t: f64,
        _y: &[f64],
        _counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        Ok(())
    }

    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        counters.direct_factorizations += 1;
        self.prepare_shift_inner(inv_h_gamma)
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        counters.direct_solve_calls += 1;
        self.apply_in_place_inner(b)
    }
}
