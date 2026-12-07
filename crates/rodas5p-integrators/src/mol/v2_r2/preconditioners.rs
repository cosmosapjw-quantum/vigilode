//! Positive-definite line preconditioners for fourth-order (`r = 2`) operators and
//! [`StagePreconditioner`] adapters for [`crate::Rodas5pMfFastWorkspace`].
//!
//! Naive tridiagonal truncation of an `r = 2` operator (dropping the `i +- 2` entries of
//! `[-1, 16, -30, 16, -1] / 12`) loses diagonal dominance and becomes **indefinite** whenever
//! `shift < D / (6 h^2)`. This module provides two unconditionally safe alternatives:
//!
//! * [`LinePentadiagonalPreconditioner`]: extracts the full 5-diagonal line stencil
//!   `(p - 2, p - 1, p, p + 1, p + 2)` of `s I - J` along `axis` and factors it exactly
//!   (band-2 LU for non-periodic lines, exact `(m - 2) + 2` block Schur complement for periodic
//!   lines with `m >= 5`, and stack `[f64; 16]` pivoted LU for periodic lines with `m <= 4`).
//! * [`LineLowOrderSpdPreconditioner`]: builds the exact conservative flux-consistent
//!   second-order (`r = 1`) tridiagonal line operator `s I - H^{-1} S_{r=1, axis}` (+ optional
//!   other-axis `r = 1` diagonal), provably `H`-SPD for every `s > 0` with uniform spectral
//!   equivalence `kappa <= 4/3` in 1D.
//!
//! Both preconditioners perform **zero heap allocations** in `update` and `apply`.

use rodas5p_core::{CoreError, CoreResult, Preconditioner, PreconditionerSide};

use super::cartesian_sbp::{
    CartesianLaplacian4Sbp, DirichletSmallGridPolicy, axis_1d_r1_conductances,
};
use super::sphere_fv4::SphereLaplacian4Fv;
use crate::StagePreconditioner;
use crate::mol::{
    CartesianGrid, LineLayout, MolOperator, OperatorStructure, SparsityPattern, check_len, invalid,
};

const NONE: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PentaMode {
    NonPeriodic,
    CyclicSchur,
    CyclicSmallDense,
}

/// Exact line-pentadiagonal right preconditioner for `s I - J` along one grid axis.
///
/// Allocates all buffers once in [`Self::new`]; [`Self::update`], [`Self::update_from_values`],
/// and [`Preconditioner::apply`] perform zero heap allocations.
#[derive(Clone, Debug)]
pub struct LinePentadiagonalPreconditioner {
    layout: LineLayout,
    pattern: SparsityPattern,
    n: usize,
    mode: PentaMode,
    /// Scratch buffer for Jacobian CSC values (`pattern.nnz()`).
    values: Vec<f64>,
    /// Line-major CSC positions for band-2 block (`count * band_len`, where `band_len = m` for
    /// non-periodic and `m - 2` for `CyclicSchur`, empty for `CyclicSmallDense`).
    pos_m2: Vec<usize>,
    pos_m1: Vec<usize>,
    pos_0: Vec<usize>,
    pos_p1: Vec<usize>,
    pos_p2: Vec<usize>,
    /// Band-2 LU factors (`count * band_len`).
    l2: Vec<f64>,
    l1: Vec<f64>,
    inv_d: Vec<f64>,
    u1: Vec<f64>,
    u2: Vec<f64>,
    /// `CyclicSchur` (`m >= 5`) border CSC positions and Schur-complement factors.
    m12_pos: Vec<[usize; 6]>,
    m21_pos: Vec<[usize; 6]>,
    m22_pos: Vec<[usize; 4]>,
    m21_vals: Vec<[f64; 6]>,
    inv_s22: Vec<[f64; 4]>,
    z0: Vec<f64>,
    z1: Vec<f64>,
    /// `CyclicSmallDense` (`m <= 4`) positions and stack-sized `4 x 4` pivoted LU factors.
    small_pos: Vec<[usize; 16]>,
    small_lu: Vec<[f64; 16]>,
    small_piv: Vec<[usize; 4]>,
    ready: bool,
}

impl LinePentadiagonalPreconditioner {
    /// Allocates all buffers for the lines of `axis` of `structure`. Nothing allocates afterwards.
    pub fn new(structure: &OperatorStructure, axis: usize) -> CoreResult<Self> {
        let layout = *structure
            .lines()
            .iter()
            .find(|l| l.axis == axis)
            .ok_or_else(|| invalid("the operator declares no line layout for this axis"))?;
        let n = structure.dimension();
        let m = layout.length;
        if m == 0 || layout.count * m != n {
            return Err(invalid("line layout does not cover the state"));
        }
        let pattern = structure.pattern();
        let mode = if !layout.periodic {
            PentaMode::NonPeriodic
        } else if m >= 5 {
            PentaMode::CyclicSchur
        } else {
            PentaMode::CyclicSmallDense
        };

        let count = layout.count;
        let band_len = match mode {
            PentaMode::NonPeriodic => m,
            PentaMode::CyclicSchur => m - 2,
            PentaMode::CyclicSmallDense => 0,
        };
        let band_total = count * band_len;
        let mut pos_m2 = vec![NONE; band_total];
        let mut pos_m1 = vec![NONE; band_total];
        let mut pos_0 = vec![NONE; band_total];
        let mut pos_p1 = vec![NONE; band_total];
        let mut pos_p2 = vec![NONE; band_total];

        let mut m12_pos = Vec::new();
        let mut m21_pos = Vec::new();
        let mut m22_pos = Vec::new();
        let mut small_pos = Vec::new();

        match mode {
            PentaMode::NonPeriodic => {
                for line in 0..count {
                    let base = line * m;
                    for p in 0..m {
                        let idx = base + p;
                        let row = layout.index(line, p);
                        pos_0[idx] = pattern.diagonal_positions()[row];
                        if p >= 2 {
                            pos_m2[idx] = pattern
                                .position(row, layout.index(line, p - 2))
                                .unwrap_or(NONE);
                        }
                        if p >= 1 {
                            pos_m1[idx] = pattern
                                .position(row, layout.index(line, p - 1))
                                .unwrap_or(NONE);
                        }
                        if p + 1 < m {
                            pos_p1[idx] = pattern
                                .position(row, layout.index(line, p + 1))
                                .unwrap_or(NONE);
                        }
                        if p + 2 < m {
                            pos_p2[idx] = pattern
                                .position(row, layout.index(line, p + 2))
                                .unwrap_or(NONE);
                        }
                    }
                }
            }
            PentaMode::CyclicSchur => {
                let k = m - 2;
                m12_pos.reserve_exact(count);
                m21_pos.reserve_exact(count);
                m22_pos.reserve_exact(count);
                for line in 0..count {
                    let base = line * k;
                    for p in 0..k {
                        let idx = base + p;
                        let row = layout.index(line, p);
                        pos_0[idx] = pattern.diagonal_positions()[row];
                        if p >= 2 {
                            pos_m2[idx] = pattern
                                .position(row, layout.index(line, p - 2))
                                .unwrap_or(NONE);
                        }
                        if p >= 1 {
                            pos_m1[idx] = pattern
                                .position(row, layout.index(line, p - 1))
                                .unwrap_or(NONE);
                        }
                        if p + 1 < k {
                            pos_p1[idx] = pattern
                                .position(row, layout.index(line, p + 1))
                                .unwrap_or(NONE);
                        }
                        if p + 2 < k {
                            pos_p2[idx] = pattern
                                .position(row, layout.index(line, p + 2))
                                .unwrap_or(NONE);
                        }
                    }
                    let i0 = layout.index(line, 0);
                    let i1 = layout.index(line, 1);
                    let ikm2 = layout.index(line, k - 2);
                    let ikm1 = layout.index(line, k - 1);
                    let ik = layout.index(line, k);
                    let ikp1 = layout.index(line, k + 1);
                    let pos = |r, c| pattern.position(r, c).unwrap_or(NONE);
                    m12_pos.push([
                        pos(i0, ik),
                        pos(ikm2, ik),
                        pos(ikm1, ik),
                        pos(i0, ikp1),
                        pos(i1, ikp1),
                        pos(ikm1, ikp1),
                    ]);
                    m21_pos.push([
                        pos(ik, i0),
                        pos(ik, ikm2),
                        pos(ik, ikm1),
                        pos(ikp1, i0),
                        pos(ikp1, i1),
                        pos(ikp1, ikm1),
                    ]);
                    m22_pos.push([
                        pattern.diagonal_positions()[ik],
                        pos(ik, ikp1),
                        pos(ikp1, ik),
                        pattern.diagonal_positions()[ikp1],
                    ]);
                }
            }
            PentaMode::CyclicSmallDense => {
                small_pos.reserve_exact(count);
                for line in 0..count {
                    let mut pmat = [NONE; 16];
                    for p in 0..m {
                        let row = layout.index(line, p);
                        for q in 0..m {
                            let col = layout.index(line, q);
                            pmat[p * 4 + q] = if p == q {
                                pattern.diagonal_positions()[row]
                            } else {
                                pattern.position(row, col).unwrap_or(NONE)
                            };
                        }
                    }
                    small_pos.push(pmat);
                }
            }
        }

        let is_schur = mode == PentaMode::CyclicSchur;
        let is_small = mode == PentaMode::CyclicSmallDense;

        Ok(Self {
            layout,
            pattern: pattern.clone(),
            n,
            mode,
            values: vec![0.0; pattern.nnz()],
            pos_m2,
            pos_m1,
            pos_0,
            pos_p1,
            pos_p2,
            l2: vec![0.0; band_total],
            l1: vec![0.0; band_total],
            inv_d: vec![0.0; band_total],
            u1: vec![0.0; band_total],
            u2: vec![0.0; band_total],
            m12_pos,
            m21_pos,
            m22_pos,
            m21_vals: if is_schur {
                vec![[0.0; 6]; count]
            } else {
                Vec::new()
            },
            inv_s22: if is_schur {
                vec![[0.0; 4]; count]
            } else {
                Vec::new()
            },
            z0: if is_schur {
                vec![0.0; band_total]
            } else {
                Vec::new()
            },
            z1: if is_schur {
                vec![0.0; band_total]
            } else {
                Vec::new()
            },
            small_pos,
            small_lu: if is_small {
                vec![[0.0; 16]; count]
            } else {
                Vec::new()
            },
            small_piv: if is_small {
                vec![[0; 4]; count]
            } else {
                Vec::new()
            },
            ready: false,
        })
    }

    /// The line layout inverted by this preconditioner.
    pub fn layout(&self) -> LineLayout {
        self.layout
    }

    /// Evaluates the operator Jacobian at `(t, u)` and factors the pentadiagonal line operator
    /// for `shift = s = 1 / (h gamma)`. Zero heap allocations.
    pub fn update(
        &mut self,
        op: &dyn MolOperator,
        t: f64,
        u: &[f64],
        shift: f64,
    ) -> CoreResult<()> {
        self.ready = false;
        self.validate_structure(op.structure())?;
        op.jacobian_values_into(t, u, &mut self.values)?;
        self.factor(shift)
    }

    /// Factors the pentadiagonal line operator from assembled Jacobian CSC values on the
    /// operator's pattern. Zero heap allocations.
    pub fn update_from_values(&mut self, values: &[f64], shift: f64) -> CoreResult<()> {
        self.ready = false;
        check_len(
            self.values.len(),
            values.len(),
            "pentadiagonal preconditioner values",
        )?;
        self.values.copy_from_slice(values);
        self.factor(shift)
    }

    fn validate_structure(&self, structure: &OperatorStructure) -> CoreResult<()> {
        check_len(
            self.n,
            structure.dimension(),
            "pentadiagonal preconditioner operator",
        )?;
        if structure.pattern() != &self.pattern || !structure.lines().contains(&self.layout) {
            return Err(invalid(
                "pentadiagonal preconditioner operator pattern or layout changed",
            ));
        }
        Ok(())
    }

    #[inline]
    fn entry(&self, pos: usize) -> f64 {
        if pos == NONE { 0.0 } else { self.values[pos] }
    }

    fn singular(line: usize) -> CoreError {
        CoreError::LinearSolve(format!(
            "pentadiagonal line preconditioner: zero or non-finite pivot on line {line}"
        ))
    }

    /// Factors the non-periodic band-2 pentadiagonal block of length `len` starting at `base`.
    fn factor_band2_block(
        &mut self,
        line: usize,
        base: usize,
        len: usize,
        shift: f64,
    ) -> CoreResult<()> {
        for p in 0..len {
            let idx = base + p;
            let e = if p >= 2 {
                -self.entry(self.pos_m2[idx])
            } else {
                0.0
            };
            let a = if p >= 1 {
                -self.entry(self.pos_m1[idx])
            } else {
                0.0
            };
            let d = shift - self.entry(self.pos_0[idx]);
            let c = if p + 1 < len {
                -self.entry(self.pos_p1[idx])
            } else {
                0.0
            };
            let f = if p + 2 < len {
                -self.entry(self.pos_p2[idx])
            } else {
                0.0
            };

            let l2_p = if p >= 2 { e * self.inv_d[idx - 2] } else { 0.0 };
            let l1_p = if p >= 1 {
                let carry = if p >= 2 { l2_p * self.u1[idx - 2] } else { 0.0 };
                (a - carry) * self.inv_d[idx - 1]
            } else {
                0.0
            };
            let u0_p = d
                - if p >= 2 { l2_p * self.u2[idx - 2] } else { 0.0 }
                - if p >= 1 { l1_p * self.u1[idx - 1] } else { 0.0 };

            if !u0_p.is_finite() || u0_p == 0.0 {
                return Err(Self::singular(line));
            }
            let inv_p = 1.0 / u0_p;
            let u1_p = c - if p >= 1 { l1_p * self.u2[idx - 1] } else { 0.0 };
            let u2_p = f;

            if !(l2_p.is_finite()
                && l1_p.is_finite()
                && inv_p.is_finite()
                && u1_p.is_finite()
                && u2_p.is_finite())
            {
                return Err(Self::singular(line));
            }

            self.l2[idx] = l2_p;
            self.l1[idx] = l1_p;
            self.inv_d[idx] = inv_p;
            self.u1[idx] = u1_p;
            self.u2[idx] = u2_p;
        }
        Ok(())
    }

    /// In-place solve `L U v = v` on a contiguous slice `v[0..len]` using factors at `base`.
    #[inline]
    fn solve_band2_contiguous(
        l2: &[f64],
        l1: &[f64],
        inv_d: &[f64],
        u1: &[f64],
        u2: &[f64],
        base: usize,
        v: &mut [f64],
    ) {
        let len = v.len();
        let mut w_m2 = 0.0;
        let mut w_m1 = 0.0;
        for (p, slot) in v.iter_mut().enumerate() {
            let idx = base + p;
            let w_p = *slot - l2[idx] * w_m2 - l1[idx] * w_m1;
            *slot = w_p;
            w_m2 = w_m1;
            w_m1 = w_p;
        }
        let mut s_p1 = 0.0;
        let mut s_p2 = 0.0;
        for p in (0..len).rev() {
            let idx = base + p;
            let s_p = (v[p] - u1[idx] * s_p1 - u2[idx] * s_p2) * inv_d[idx];
            v[p] = s_p;
            s_p2 = s_p1;
            s_p1 = s_p;
        }
    }

    fn factor(&mut self, shift: f64) -> CoreResult<()> {
        if !shift.is_finite() {
            return Err(CoreError::NonFinite(
                "pentadiagonal preconditioner shift is not finite".into(),
            ));
        }
        let count = self.layout.count;
        let m = self.layout.length;
        match self.mode {
            PentaMode::NonPeriodic => {
                for line in 0..count {
                    self.factor_band2_block(line, line * m, m, shift)?;
                }
            }
            PentaMode::CyclicSchur => {
                let k = m - 2;
                for line in 0..count {
                    let base = line * k;
                    self.factor_band2_block(line, base, k, shift)?;

                    let m12p = self.m12_pos[line];
                    let m21p = self.m21_pos[line];
                    let m22p = self.m22_pos[line];

                    let m12_c0 = [
                        -self.entry(m12p[0]),
                        -self.entry(m12p[1]),
                        -self.entry(m12p[2]),
                    ];
                    let m12_c1 = [
                        -self.entry(m12p[3]),
                        -self.entry(m12p[4]),
                        -self.entry(m12p[5]),
                    ];
                    let m21 = [
                        -self.entry(m21p[0]),
                        -self.entry(m21p[1]),
                        -self.entry(m21p[2]),
                        -self.entry(m21p[3]),
                        -self.entry(m21p[4]),
                        -self.entry(m21p[5]),
                    ];
                    let m22 = [
                        shift - self.entry(m22p[0]),
                        -self.entry(m22p[1]),
                        -self.entry(m22p[2]),
                        shift - self.entry(m22p[3]),
                    ];

                    {
                        let z0 = &mut self.z0[base..base + k];
                        z0.fill(0.0);
                        z0[0] = m12_c0[0];
                        z0[k - 2] = m12_c0[1];
                        z0[k - 1] = m12_c0[2];
                        Self::solve_band2_contiguous(
                            &self.l2,
                            &self.l1,
                            &self.inv_d,
                            &self.u1,
                            &self.u2,
                            base,
                            z0,
                        );
                    }
                    {
                        let z1 = &mut self.z1[base..base + k];
                        z1.fill(0.0);
                        z1[0] = m12_c1[0];
                        z1[1] = m12_c1[1];
                        z1[k - 1] = m12_c1[2];
                        Self::solve_band2_contiguous(
                            &self.l2,
                            &self.l1,
                            &self.inv_d,
                            &self.u1,
                            &self.u2,
                            base,
                            z1,
                        );
                    }

                    let z0 = &self.z0[base..base + k];
                    let z1 = &self.z1[base..base + k];
                    let s00 = m22[0] - (m21[0] * z0[0] + m21[1] * z0[k - 2] + m21[2] * z0[k - 1]);
                    let s01 = m22[1] - (m21[0] * z1[0] + m21[1] * z1[k - 2] + m21[2] * z1[k - 1]);
                    let s10 = m22[2] - (m21[3] * z0[0] + m21[4] * z0[1] + m21[5] * z0[k - 1]);
                    let s11 = m22[3] - (m21[3] * z1[0] + m21[4] * z1[1] + m21[5] * z1[k - 1]);

                    let det = s00 * s11 - s01 * s10;
                    if !det.is_finite() || det == 0.0 {
                        return Err(Self::singular(line));
                    }
                    let inv_det = 1.0 / det;
                    let inv_s = [s11 * inv_det, -s01 * inv_det, -s10 * inv_det, s00 * inv_det];
                    if !inv_s.iter().all(|v| v.is_finite()) {
                        return Err(Self::singular(line));
                    }
                    self.m21_vals[line] = m21;
                    self.inv_s22[line] = inv_s;
                }
            }
            PentaMode::CyclicSmallDense => {
                for line in 0..count {
                    let pos = self.small_pos[line];
                    let mut a = [0.0f64; 16];
                    for p in 0..m {
                        for q in 0..m {
                            let val = self.entry(pos[p * 4 + q]);
                            a[p * 4 + q] = if p == q { shift - val } else { -val };
                        }
                    }
                    let mut piv = [0usize, 1, 2, 3];
                    for col in 0..m {
                        let mut best_row = col;
                        let mut best_abs = a[col * 4 + col].abs();
                        for r in (col + 1)..m {
                            let v = a[r * 4 + col].abs();
                            if v > best_abs {
                                best_abs = v;
                                best_row = r;
                            }
                        }
                        if !best_abs.is_finite() || best_abs == 0.0 {
                            return Err(Self::singular(line));
                        }
                        if best_row != col {
                            piv.swap(col, best_row);
                            for c in 0..m {
                                a.swap(col * 4 + c, best_row * 4 + c);
                            }
                        }
                        let diag = a[col * 4 + col];
                        if !diag.is_finite() || diag == 0.0 {
                            return Err(Self::singular(line));
                        }
                        for r in (col + 1)..m {
                            let mult = a[r * 4 + col] / diag;
                            if !mult.is_finite() {
                                return Err(Self::singular(line));
                            }
                            a[r * 4 + col] = mult;
                            for c in (col + 1)..m {
                                a[r * 4 + c] -= mult * a[col * 4 + c];
                            }
                        }
                    }
                    if !a.iter().all(|v| v.is_finite()) {
                        return Err(Self::singular(line));
                    }
                    self.small_lu[line] = a;
                    self.small_piv[line] = piv;
                }
            }
        }
        self.ready = true;
        Ok(())
    }
}

impl Preconditioner for LinePentadiagonalPreconditioner {
    fn dimension(&self) -> usize {
        self.n
    }

    /// `y = M^{-1} x`, line by line. Zero heap allocations.
    fn apply(&self, x: &[f64], y: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.n || y.len() != self.n {
            return Err(CoreError::Dimension(
                "pentadiagonal preconditioner/state length mismatch".into(),
            ));
        }
        if !self.ready {
            return Err(CoreError::LinearSolve(
                "pentadiagonal preconditioner has no factors".into(),
            ));
        }
        let count = self.layout.count;
        let m = self.layout.length;
        match self.mode {
            PentaMode::NonPeriodic => {
                for line in 0..count {
                    let base = line * m;
                    let mut w_m2 = 0.0;
                    let mut w_m1 = 0.0;
                    for p in 0..m {
                        let idx = base + p;
                        let row = self.layout.index(line, p);
                        let w_p = x[row] - self.l2[idx] * w_m2 - self.l1[idx] * w_m1;
                        y[row] = w_p;
                        w_m2 = w_m1;
                        w_m1 = w_p;
                    }
                    let mut s_p1 = 0.0;
                    let mut s_p2 = 0.0;
                    for p in (0..m).rev() {
                        let idx = base + p;
                        let row = self.layout.index(line, p);
                        let s_p =
                            (y[row] - self.u1[idx] * s_p1 - self.u2[idx] * s_p2) * self.inv_d[idx];
                        y[row] = s_p;
                        s_p2 = s_p1;
                        s_p1 = s_p;
                    }
                }
            }
            PentaMode::CyclicSchur => {
                let k = m - 2;
                for line in 0..count {
                    let base = line * k;
                    let mut w_m2 = 0.0;
                    let mut w_m1 = 0.0;
                    for p in 0..k {
                        let idx = base + p;
                        let row = self.layout.index(line, p);
                        let w_p = x[row] - self.l2[idx] * w_m2 - self.l1[idx] * w_m1;
                        y[row] = w_p;
                        w_m2 = w_m1;
                        w_m1 = w_p;
                    }
                    let mut s_p1 = 0.0;
                    let mut s_p2 = 0.0;
                    for p in (0..k).rev() {
                        let idx = base + p;
                        let row = self.layout.index(line, p);
                        let s_p =
                            (y[row] - self.u1[idx] * s_p1 - self.u2[idx] * s_p2) * self.inv_d[idx];
                        y[row] = s_p;
                        s_p2 = s_p1;
                        s_p1 = s_p;
                    }

                    let y0 = y[self.layout.index(line, 0)];
                    let y1 = y[self.layout.index(line, 1)];
                    let ykm2 = y[self.layout.index(line, k - 2)];
                    let ykm1 = y[self.layout.index(line, k - 1)];
                    let row_k = self.layout.index(line, k);
                    let row_kp1 = self.layout.index(line, k + 1);

                    let m21 = self.m21_vals[line];
                    let r2_0 = x[row_k] - (m21[0] * y0 + m21[1] * ykm2 + m21[2] * ykm1);
                    let r2_1 = x[row_kp1] - (m21[3] * y0 + m21[4] * y1 + m21[5] * ykm1);

                    let inv_s = self.inv_s22[line];
                    let x2_0 = inv_s[0] * r2_0 + inv_s[1] * r2_1;
                    let x2_1 = inv_s[2] * r2_0 + inv_s[3] * r2_1;
                    y[row_k] = x2_0;
                    y[row_kp1] = x2_1;

                    let z0 = &self.z0[base..base + k];
                    let z1 = &self.z1[base..base + k];
                    for (p, (&z0p, &z1p)) in z0.iter().zip(z1).enumerate() {
                        let row = self.layout.index(line, p);
                        y[row] -= z0p * x2_0 + z1p * x2_1;
                    }
                }
            }
            PentaMode::CyclicSmallDense => {
                for line in 0..count {
                    let a = self.small_lu[line];
                    let piv = self.small_piv[line];
                    let mut b = [0.0f64; 4];
                    for (bp, &orig) in b.iter_mut().zip(&piv).take(m) {
                        *bp = x[self.layout.index(line, orig)];
                    }
                    for i in 1..m {
                        let mut sum = b[i];
                        for j in 0..i {
                            sum -= a[i * 4 + j] * b[j];
                        }
                        b[i] = sum;
                    }
                    for i in (0..m).rev() {
                        let mut sum = b[i];
                        for j in (i + 1)..m {
                            sum -= a[i * 4 + j] * b[j];
                        }
                        b[i] = sum / a[i * 4 + i];
                    }
                    for (p, &val) in b.iter().enumerate().take(m) {
                        y[self.layout.index(line, p)] = val;
                    }
                }
            }
        }
        Ok(())
    }

    fn side(&self) -> PreconditionerSide {
        PreconditionerSide::Right
    }
}

/// Strictly `H`-SPD conservative flux-consistent second-order (`r = 1`) tridiagonal line
/// preconditioner `M_1(s) = s I - H^{-1} S_{r=1, axis} (+ D_{other, r=1})`.
///
/// Provably strictly positive definite in the `r = 2` operator's quadrature norm `H` for every
/// shift `s > 0`, with spectral equivalence `kappa(M_1(s)^{-1} (s I - L_{r=2})) <= 4/3` in 1D.
/// Allocates all buffers once at construction; [`Self::update`] and [`Preconditioner::apply`]
/// perform zero heap allocations.
#[derive(Clone, Debug)]
pub struct LineLowOrderSpdPreconditioner {
    layout: LineLayout,
    n: usize,
    cyclic: bool,
    /// Line-major `-L_{r=1}` subdiagonal (`sub[line*m]` is corner `(0, m-1)` if cyclic).
    base_sub: Vec<f64>,
    /// Line-major `-L_{r=1}` nonnegative diagonal (+ optional other-axes `r = 1` diagonal).
    base_diag: Vec<f64>,
    /// Line-major `-L_{r=1}` superdiagonal (`sup[line*m + m - 1]` is corner `(m-1, 0)` if cyclic).
    base_sup: Vec<f64>,
    /// Thomas / cyclic Sherman-Morrison factor storage (line-major).
    lower: Vec<f64>,
    inv_pivot: Vec<f64>,
    upper: Vec<f64>,
    z: Vec<f64>,
    corner_ratio: Vec<f64>,
    corner_denominator: Vec<f64>,
    ready: bool,
}

impl LineLowOrderSpdPreconditioner {
    fn from_base_tridiagonal(
        layout: LineLayout,
        base_sub: Vec<f64>,
        base_diag: Vec<f64>,
        base_sup: Vec<f64>,
    ) -> CoreResult<Self> {
        let m = layout.length;
        let n = layout.count * m;
        if m == 0 || base_sub.len() != n || base_diag.len() != n || base_sup.len() != n {
            return Err(invalid("low-order SPD preconditioner line buffer mismatch"));
        }
        let cyclic = layout.periodic && m >= 3;
        Ok(Self {
            layout,
            n,
            cyclic,
            base_sub,
            base_diag,
            base_sup,
            lower: vec![0.0; n],
            inv_pivot: vec![0.0; n],
            upper: vec![0.0; n],
            z: if cyclic { vec![0.0; n] } else { Vec::new() },
            corner_ratio: vec![0.0; if cyclic { layout.count } else { 0 }],
            corner_denominator: vec![0.0; if cyclic { layout.count } else { 0 }],
            ready: false,
        })
    }

    /// Builds the low-order SPD line preconditioner along `axis` for [`CartesianLaplacian4Sbp`],
    /// including the nonnegative `r = 1` diagonal of the remaining axes in 2D/3D.
    pub fn for_cartesian(op: &CartesianLaplacian4Sbp, axis: usize) -> CoreResult<Self> {
        Self::for_cartesian_with_other_axes_diag(op, axis, true)
    }

    /// Builds the low-order SPD line preconditioner along `axis` for [`CartesianLaplacian4Sbp`],
    /// with optional inclusion of the nonnegative `r = 1` diagonal from other axes.
    pub fn for_cartesian_with_other_axes_diag(
        op: &CartesianLaplacian4Sbp,
        axis: usize,
        include_other_axes_diag: bool,
    ) -> CoreResult<Self> {
        let grid = op.grid();
        let dims = grid.dims();
        if axis >= dims {
            return Err(invalid("low-order SPD preconditioner axis out of range"));
        }
        let layout = grid.lines(1)[axis];
        let policy = op.dirichlet_policy();
        let mut r1_axes = Vec::with_capacity(dims);
        for a in 0..dims {
            r1_axes.push(axis_1d_r1_conductances(
                grid.cells()[a],
                grid.lengths()[a],
                op.diffusivity()[a],
                grid.boundaries()[a],
                policy,
            )?);
        }

        let m = layout.length;
        let n = grid.count();
        let mut base_sub = vec![0.0; n];
        let mut base_diag = vec![0.0; n];
        let mut base_sup = vec![0.0; n];

        for line in 0..layout.count {
            let base = line * m;
            let other_diag = if include_other_axes_diag {
                let first_cell = layout.index(line, 0);
                let coords = grid.coordinates(first_cell);
                let mut sum = 0.0;
                for (b, r1_b) in r1_axes.iter().enumerate() {
                    if b != axis {
                        sum += r1_b.diag[coords[b]];
                    }
                }
                sum
            } else {
                0.0
            };
            let r1_a = &r1_axes[axis];
            base_sub[base..base + m].copy_from_slice(&r1_a.sub);
            base_sup[base..base + m].copy_from_slice(&r1_a.sup);
            for (dst, &d) in base_diag[base..base + m].iter_mut().zip(&r1_a.diag) {
                *dst = d + other_diag;
            }
        }

        Self::from_base_tridiagonal(layout, base_sub, base_diag, base_sup)
    }

    /// Builds a multi-species low-order SPD diffusion line preconditioner along `axis` on a
    /// Cartesian grid (for example for [`super::GrayScott4Sbp`], [`super::Brusselator4Sbp`], or
    /// [`super::AllenCahn4Sbp`]).
    pub fn for_cartesian_species(
        grid: &CartesianGrid,
        species_diffusivities: &[f64],
        policy: DirichletSmallGridPolicy,
        axis: usize,
    ) -> CoreResult<Self> {
        let species = species_diffusivities.len();
        let dims = grid.dims();
        if species == 0 || axis >= dims {
            return Err(invalid(
                "low-order SPD species preconditioner requires at least one species and valid axis",
            ));
        }
        let layout = grid.lines(species)[axis];
        let mut r1_by_species = Vec::with_capacity(species);
        for &d in species_diffusivities {
            let mut per_axis = Vec::with_capacity(dims);
            for a in 0..dims {
                per_axis.push(axis_1d_r1_conductances(
                    grid.cells()[a],
                    grid.lengths()[a],
                    d,
                    grid.boundaries()[a],
                    policy,
                )?);
            }
            r1_by_species.push(per_axis);
        }

        let m = layout.length;
        let n = grid.count() * species;
        let mut base_sub = vec![0.0; n];
        let mut base_diag = vec![0.0; n];
        let mut base_sup = vec![0.0; n];

        for line in 0..layout.count {
            let base = line * m;
            let first_unknown = layout.index(line, 0);
            let s = first_unknown % species;
            let first_cell = first_unknown / species;
            let coords = grid.coordinates(first_cell);
            let per_axis = &r1_by_species[s];
            let mut other_diag = 0.0;
            for (b, r1_b) in per_axis.iter().enumerate() {
                if b != axis {
                    other_diag += r1_b.diag[coords[b]];
                }
            }
            let r1_a = &per_axis[axis];
            base_sub[base..base + m].copy_from_slice(&r1_a.sub);
            base_sup[base..base + m].copy_from_slice(&r1_a.sup);
            for (dst, &d) in base_diag[base..base + m].iter_mut().zip(&r1_a.diag) {
                *dst = d + other_diag;
            }
        }

        Self::from_base_tridiagonal(layout, base_sub, base_diag, base_sup)
    }

    /// Builds the conservative area-weighted low-order SPD line preconditioner for
    /// [`SphereLaplacian4Fv`] along `axis` (`0` = periodic longitude lines, `1` = pole-to-pole
    /// colatitude lines).
    pub fn for_sphere(op: &SphereLaplacian4Fv, axis: usize) -> CoreResult<Self> {
        let grid = op.grid();
        if axis >= 2 {
            return Err(invalid(
                "sphere low-order SPD preconditioner expects axis 0 or 1",
            ));
        }
        let layout = grid.lines()[axis];
        let nt = grid.rings();
        let np = grid.longitudes();
        let dt = grid.dtheta();
        let pref = op.meridional_prefactor();

        // Conservative r = 1 meridional pair conductances `c1_r1[k] = pref * sin((k+1) * dt) >= 0`.
        let c1_r1: Vec<f64> = (0..nt - 1)
            .map(|k| pref * ((k + 1) as f64 * dt).sin())
            .collect();

        let n = grid.count();
        let mut base_sub = vec![0.0; n];
        let mut base_diag = vec![0.0; n];
        let mut base_sup = vec![0.0; n];

        if axis == 0 {
            // Periodic longitude lines: line = ring, p = longitude index.
            for ring in 0..nt {
                let area = grid.ring_area(ring);
                let az = op.azimuth_rate(ring);
                let n1 = if ring >= 1 {
                    c1_r1[ring - 1] / area
                } else {
                    0.0
                };
                let s1 = if ring + 1 < nt {
                    c1_r1[ring] / area
                } else {
                    0.0
                };
                let other_diag = n1 + s1;
                let base = ring * np;
                if np == 2 {
                    base_diag[base] = 2.0 * az + other_diag;
                    base_sup[base] = -2.0 * az;
                    base_sub[base + 1] = -2.0 * az;
                    base_diag[base + 1] = 2.0 * az + other_diag;
                } else {
                    base_sub[base..base + np].fill(-az);
                    base_diag[base..base + np].fill(2.0 * az + other_diag);
                    base_sup[base..base + np].fill(-az);
                }
            }
        } else {
            // Non-periodic meridional lines: line = longitude, p = ring index.
            for lon in 0..np {
                let base = lon * nt;
                for ring in 0..nt {
                    let area = grid.ring_area(ring);
                    let n1 = if ring >= 1 {
                        c1_r1[ring - 1] / area
                    } else {
                        0.0
                    };
                    let s1 = if ring + 1 < nt {
                        c1_r1[ring] / area
                    } else {
                        0.0
                    };
                    let az_diag = 2.0 * op.azimuth_rate(ring);
                    base_sub[base + ring] = if ring >= 1 { -n1 } else { 0.0 };
                    base_diag[base + ring] = n1 + s1 + az_diag;
                    base_sup[base + ring] = if ring + 1 < nt { -s1 } else { 0.0 };
                }
            }
        }

        Self::from_base_tridiagonal(layout, base_sub, base_diag, base_sup)
    }

    /// The line layout inverted by this preconditioner.
    pub fn layout(&self) -> LineLayout {
        self.layout
    }

    /// Factors `s I - L_{r=1, axis}` for a strictly positive shift `s > 0`. Zero heap allocations.
    pub fn update(&mut self, shift: f64) -> CoreResult<()> {
        self.factor_inner(shift, None)
    }

    /// Factors `s I + diag(nonneg_extra_diag) - L_{r=1, axis}` for `s > 0` and nonnegative extra
    /// diagonal entries (for example clamped reaction diagonals). Zero heap allocations.
    pub fn update_with_diag_shift(
        &mut self,
        shift: f64,
        nonneg_extra_diag: &[f64],
    ) -> CoreResult<()> {
        check_len(
            self.n,
            nonneg_extra_diag.len(),
            "low-order SPD extra diagonal",
        )?;
        if !nonneg_extra_diag.iter().all(|v| v.is_finite() && *v >= 0.0) {
            return Err(invalid(
                "low-order SPD extra diagonal entries must be finite and nonnegative",
            ));
        }
        self.factor_inner(shift, Some(nonneg_extra_diag))
    }

    fn singular(line: usize) -> CoreError {
        CoreError::LinearSolve(format!(
            "low-order SPD line preconditioner: non-positive or non-finite pivot on line {line}"
        ))
    }

    fn factor_inner(&mut self, shift: f64, extra_diag: Option<&[f64]>) -> CoreResult<()> {
        self.ready = false;
        if !shift.is_finite() || shift <= 0.0 {
            return Err(CoreError::InvalidInput(
                "low-order SPD preconditioner requires a finite strictly positive shift".into(),
            ));
        }
        let m = self.layout.length;
        for line in 0..self.layout.count {
            let base = line * m;
            let extra0 = extra_diag.map_or(0.0, |d| d[self.layout.index(line, 0)]);
            let b0 = shift + self.base_diag[base] + extra0;
            let (alpha, beta, gamma) = if self.cyclic {
                (self.base_sub[base], self.base_sup[base + m - 1], -b0)
            } else {
                (0.0, 0.0, 0.0)
            };

            let mut prev_upper = 0.0;
            for p in 0..m {
                let idx = base + p;
                let extra_p = extra_diag.map_or(0.0, |d| d[self.layout.index(line, p)]);
                let mut b = shift + self.base_diag[idx] + extra_p;
                let a = if p == 0 { 0.0 } else { self.base_sub[idx] };
                let c = if p + 1 == m { 0.0 } else { self.base_sup[idx] };
                if self.cyclic {
                    if p == 0 {
                        b -= gamma;
                    }
                    if p + 1 == m {
                        b -= alpha * beta / gamma;
                    }
                }
                let pivot = b - a * prev_upper;
                if !pivot.is_finite() || pivot <= 0.0 {
                    return Err(Self::singular(line));
                }
                let inv = 1.0 / pivot;
                self.lower[idx] = a;
                self.inv_pivot[idx] = inv;
                self.upper[idx] = c * inv;
                prev_upper = self.upper[idx];
                if !(self.upper[idx].is_finite() && inv.is_finite()) {
                    return Err(Self::singular(line));
                }
            }

            if self.cyclic {
                let z = &mut self.z[base..base + m];
                let mut prev = 0.0;
                for (p, z_slot) in z.iter_mut().enumerate() {
                    let idx = base + p;
                    let rhs = if p == 0 {
                        gamma
                    } else if p + 1 == m {
                        beta
                    } else {
                        0.0
                    };
                    prev = (rhs - self.lower[idx] * prev) * self.inv_pivot[idx];
                    *z_slot = prev;
                }
                for p in (0..m - 1).rev() {
                    z[p] -= self.upper[base + p] * z[p + 1];
                }
                let ratio = alpha / gamma;
                let denominator = 1.0 + z[0] + ratio * z[m - 1];
                if !denominator.is_finite() || denominator <= 0.0 || !ratio.is_finite() {
                    return Err(Self::singular(line));
                }
                self.corner_ratio[line] = ratio;
                self.corner_denominator[line] = denominator;
            }
        }
        self.ready = true;
        Ok(())
    }
}

impl Preconditioner for LineLowOrderSpdPreconditioner {
    fn dimension(&self) -> usize {
        self.n
    }

    /// `y = M_1^{-1} x`, line by line. Zero heap allocations.
    fn apply(&self, x: &[f64], y: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.n || y.len() != self.n {
            return Err(CoreError::Dimension(
                "low-order SPD preconditioner/state length mismatch".into(),
            ));
        }
        if !self.ready {
            return Err(CoreError::LinearSolve(
                "low-order SPD preconditioner has no factors".into(),
            ));
        }
        let m = self.layout.length;
        for line in 0..self.layout.count {
            let base = line * m;
            let mut last = 0.0;
            for p in 0..m {
                let idx = base + p;
                let row = self.layout.index(line, p);
                last = (x[row] - self.lower[idx] * last) * self.inv_pivot[idx];
                y[row] = last;
            }
            for p in (0..m - 1).rev() {
                let idx = base + p;
                let row = self.layout.index(line, p);
                y[row] -= self.upper[idx] * y[self.layout.index(line, p + 1)];
            }
            if self.cyclic {
                let first = self.layout.index(line, 0);
                let end = self.layout.index(line, m - 1);
                let factor =
                    (y[first] + self.corner_ratio[line] * y[end]) / self.corner_denominator[line];
                let z = &self.z[base..base + m];
                for (p, &zp) in z.iter().enumerate() {
                    let row = self.layout.index(line, p);
                    y[row] -= factor * zp;
                }
            }
        }
        Ok(())
    }

    fn side(&self) -> PreconditionerSide {
        PreconditionerSide::Right
    }
}

/// [`StagePreconditioner`] adapter wrapping [`LinePentadiagonalPreconditioner`] for
/// [`crate::Rodas5pMfFastWorkspace::set_stage_preconditioner`] and
/// [`crate::integrate_rodas5p_mf_fast_observed_preconditioned`].
///
/// For linear operators the frozen Jacobian `J(t_0, u_0)` is exact at every step; for nonlinear
/// operators it supplies a declared constant approximation `J_0 = J(t_0, u_0)` while the driver
/// checks every stage against the true JVP residual. Zero allocations in `prepare` and `apply`.
#[derive(Clone, Debug)]
pub struct LinePentadiagonalStagePreconditioner {
    pc: LinePentadiagonalPreconditioner,
    frozen_values: Vec<f64>,
    scratch: Vec<f64>,
}

impl LinePentadiagonalStagePreconditioner {
    /// Evaluates `J(t0, u0)` once and prepares a reusable [`StagePreconditioner`] along `axis`.
    pub fn new(op: &dyn MolOperator, axis: usize, t0: f64, u0: &[f64]) -> CoreResult<Self> {
        let structure = op.structure();
        check_len(
            structure.dimension(),
            u0.len(),
            "stage pentadiagonal preconditioner state",
        )?;
        let pc = LinePentadiagonalPreconditioner::new(structure, axis)?;
        let mut frozen_values = vec![0.0; structure.pattern().nnz()];
        op.jacobian_values_into(t0, u0, &mut frozen_values)?;
        let scratch = vec![0.0; structure.dimension()];
        Ok(Self {
            pc,
            frozen_values,
            scratch,
        })
    }
}

impl StagePreconditioner for LinePentadiagonalStagePreconditioner {
    fn dimension(&self) -> usize {
        self.pc.dimension()
    }

    fn id(&self) -> &'static str {
        "mol-v2-r2-line-pentadiagonal"
    }

    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.pc.update_from_values(&self.frozen_values, shift)
    }

    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        check_len(
            self.scratch.len(),
            x.len(),
            "stage pentadiagonal preconditioner vector",
        )?;
        self.scratch.copy_from_slice(x);
        self.pc.apply(&self.scratch, x)
    }

    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}

/// [`StagePreconditioner`] adapter wrapping [`LineLowOrderSpdPreconditioner`] for
/// [`crate::Rodas5pMfFastWorkspace::set_stage_preconditioner`] and
/// [`crate::integrate_rodas5p_mf_fast_observed_preconditioned`].
///
/// Zero allocations in `prepare` and `apply`.
#[derive(Clone, Debug)]
pub struct LineLowOrderSpdStagePreconditioner {
    pc: LineLowOrderSpdPreconditioner,
    scratch: Vec<f64>,
}

impl LineLowOrderSpdStagePreconditioner {
    /// Wraps a [`LineLowOrderSpdPreconditioner`] with a preallocated in-place scratch vector.
    pub fn new(pc: LineLowOrderSpdPreconditioner) -> Self {
        let n = pc.dimension();
        Self {
            pc,
            scratch: vec![0.0; n],
        }
    }
}

impl StagePreconditioner for LineLowOrderSpdStagePreconditioner {
    fn dimension(&self) -> usize {
        self.pc.dimension()
    }

    fn id(&self) -> &'static str {
        "mol-v2-r2-line-low-order-spd"
    }

    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.pc.update(shift)
    }

    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        check_len(
            self.scratch.len(),
            x.len(),
            "stage low-order SPD preconditioner vector",
        )?;
        self.scratch.copy_from_slice(x);
        self.pc.apply(&self.scratch, x)
    }

    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}
