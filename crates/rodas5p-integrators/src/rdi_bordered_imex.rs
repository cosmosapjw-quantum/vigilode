//! K2 opt-in fixed declared CSC tridiagonal / cyclic IMEX inverse.
//! Uses existing low-rank bordered factors, with same-W sparse fallback.
//! No inferred assembly, no new integration method, no residual relaxation.
use crate::{ImexStiffLinear, SparseDirectImexLinear, SparseLinearPart};
use rodas5p_core::low_rank_bordered::{LowRankApplyWorkspace, LowRankBorderedPreconditioner};
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{CoreError, CoreResult, WorkCounters, safe_l2};
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct BorderedImexStats {
    pub prepare_calls: u64,
    pub factor_attempts: u64,
    pub factor_successes: u64,
    pub factor_refusals: u64,
    pub same_shift_hits: u64,
    pub direct_attempts: u64,
    pub residual_checks: u64,
    pub direct_passes: u64,
    pub direct_refusals: u64,
    pub fallback_builds: u64,
    pub fallback_prepares: u64,
    pub fallback_solves: u64,
    pub fallback_passes: u64,
    pub fallback_refusals: u64,
    pub rank: usize,
}
pub struct BorderedImexLinear {
    l: SparseLinearPart,
    n: usize,
    rank: usize,
    band: Vec<f64>,
    shifted: Vec<f64>,
    corner: [f64; 2],
    u: Vec<f64>,
    v: Vec<f64>,
    factors: LowRankBorderedPreconditioner,
    ws: LowRankApplyWorkspace,
    trial: Vec<f64>,
    resid: Vec<f64>,
    prepared: Option<f64>,
    structured_ready: bool,
    fallback: Option<SparseDirectImexLinear>,
    fallback_ready: bool,
    stats: BorderedImexStats,
}
fn err(s: &str) -> CoreError {
    CoreError::InvalidInput(s.into())
}
impl BorderedImexLinear {
    /// Accept exactly a tridiagonal matrix with optional two cyclic corners.
    /// The declared CSC matrix is owned and immutable for this object's life.
    pub fn new(l: &SparseLinearPart) -> CoreResult<Self> {
        l.validate()?;
        let n = l.nrows;
        if n != l.ncols || !(2..=8192).contains(&n) {
            return Err(err("K2 needs square CSC with 2<=n<=8192"));
        }
        let mut band = vec![0.; 3 * n];
        let mut corner = [0.; 2];
        for j in 0..n {
            for k in l.col_ptr[j]..l.col_ptr[j + 1] {
                let i = l.row_idx[k];
                let x = l.values[k];
                if !x.is_finite() {
                    return Err(err("nonfinite declared CSC"));
                }
                if i.abs_diff(j) <= 1 {
                    band[3 * i + j + 1 - i] = x;
                } else if i == 0 && j == n - 1 {
                    corner[0] = x;
                } else if i == n - 1 && j == 0 {
                    corner[1] = x;
                } else if x != 0. {
                    return Err(err("off-band coupling outside exact cyclic corners"));
                }
            }
        }
        let rank = if corner == [0., 0.] { 0 } else { 2 };
        let mut v = vec![0.; n * rank];
        if rank == 2 {
            v[2 * (n - 1)] = 1.;
            v[1] = 1.;
        }
        Ok(Self {
            l: l.clone(),
            n,
            rank,
            band,
            shifted: vec![0.; 3 * n],
            corner,
            u: vec![0.; n * rank],
            v,
            factors: LowRankBorderedPreconditioner::new(n, 0, rank, 1, 1)?,
            ws: LowRankApplyWorkspace::new(n, 0, rank)?,
            trial: vec![0.; n],
            resid: vec![0.; n],
            prepared: None,
            structured_ready: false,
            fallback: None,
            fallback_ready: false,
            stats: BorderedImexStats {
                rank,
                ..Default::default()
            },
        })
    }
    pub fn stats(&self) -> BorderedImexStats {
        self.stats
    }
    /// Explicit adapter vector storage only, excluding opaque core/fallback factors.
    pub fn adapter_bytes(&self) -> usize {
        8 * (self.band.capacity()
            + self.shifted.capacity()
            + self.u.capacity()
            + self.v.capacity()
            + self.trial.capacity()
            + self.resid.capacity())
    }
    fn source(l: &SparseLinearPart, x: &[f64], o: &mut [f64]) {
        o.fill(0.);
        for (j, &xj) in x.iter().enumerate() {
            for k in l.col_ptr[j]..l.col_ptr[j + 1] {
                o[l.row_idx[k]] += l.values[k] * xj;
            }
        }
    }
    fn prepare_fallback(&mut self, s: f64, c: &mut WorkCounters) -> CoreResult<()> {
        if self.fallback.is_none() {
            self.stats.fallback_builds += 1;
            self.fallback = Some(SparseDirectImexLinear::new(
                &self.l,
                SparseLuPath::FlopThreshold,
            )?);
        }
        if !self.fallback_ready {
            self.stats.fallback_prepares += 1;
            self.fallback.as_mut().unwrap().prepare_shifted(0., s, c)?;
            self.fallback_ready = true;
        }
        Ok(())
    }
    fn check(&mut self, rhs: &[f64], s: f64, tol: f64, c: &mut WorkCounters) -> bool {
        self.stats.residual_checks += 1;
        c.diagnostic_matvecs += 1;
        c.linear_matvec_vectors += 1;
        c.jacobian_matvecs += 1;
        Self::source(&self.l, &self.trial, &mut self.resid);
        for i in 0..self.n {
            self.resid[i] = rhs[i] - (self.trial[i] - s * self.resid[i]);
        }
        let r = safe_l2(&self.resid);
        self.trial.iter().all(|v| v.is_finite())
            && self.resid.iter().all(|v| v.is_finite())
            && r.is_finite()
            && r <= tol
    }
}
impl ImexStiffLinear for BorderedImexLinear {
    fn dimension(&self) -> usize {
        self.n
    }
    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        o: &mut [f64],
        c: &mut WorkCounters,
    ) -> CoreResult<()> {
        if !t.is_finite()
            || y.len() != self.n
            || o.len() != self.n
            || y.iter().any(|x| !x.is_finite())
        {
            return Err(err("K2 invalid original action"));
        }
        c.linear_matvecs += 1;
        c.linear_matvec_vectors += 1;
        c.jacobian_matvecs += 1;
        Self::source(&self.l, y, o);
        if o.iter().any(|x| !x.is_finite()) {
            return Err(CoreError::NonFinite("K2 L action nonfinite".into()));
        }
        Ok(())
    }
    fn prepare_shifted(&mut self, t: f64, s: f64, c: &mut WorkCounters) -> CoreResult<()> {
        self.stats.prepare_calls += 1;
        if !t.is_finite() || !s.is_finite() || s < 0. {
            self.prepared = None;
            self.structured_ready = false;
            self.fallback_ready = false;
            return Err(err("K2 invalid shift"));
        }
        if self.prepared.is_some_and(|x| x.to_bits() == s.to_bits()) {
            self.stats.same_shift_hits += 1;
            return Ok(());
        }
        self.prepared = None;
        self.structured_ready = false;
        self.fallback_ready = false;
        for (a, x) in self.shifted.iter_mut().zip(&self.band) {
            *a = -s * x;
        }
        for i in 0..self.n {
            self.shifted[3 * i + 1] += 1.;
        }
        if self.rank == 2 {
            self.u[0] = -s * self.corner[0];
            self.u[2 * (self.n - 1) + 1] = -s * self.corner[1];
        }
        self.stats.factor_attempts += 1;
        let r = self.factors.refactor(
            self.n,
            0,
            self.rank,
            &self.shifted,
            &[],
            &[],
            &[],
            &self.u,
            &self.v,
        );
        if r.is_ok() {
            self.structured_ready = true;
            self.stats.factor_successes += 1;
            c.direct_factorizations += 1;
        } else {
            self.stats.factor_refusals += 1;
            self.prepare_fallback(s, c)?;
        }
        self.prepared = Some(s);
        Ok(())
    }
    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        out: &mut [f64],
        tol: f64,
        c: &mut WorkCounters,
    ) -> CoreResult<()> {
        let s = self
            .prepared
            .ok_or_else(|| err("K2 no current prepared shift"))?;
        if rhs.len() != self.n
            || out.len() != self.n
            || !tol.is_finite()
            || tol < 0.
            || rhs.iter().any(|x| !x.is_finite())
        {
            return Err(err("K2 invalid solve request"));
        }
        if self.structured_ready {
            self.stats.direct_attempts += 1;
            c.direct_solve_calls += 1;
            if self
                .factors
                .apply_with_workspace(rhs, &mut self.trial, &mut self.ws)
                .is_ok()
                && self.check(rhs, s, tol, c)
            {
                self.stats.direct_passes += 1;
                c.linear_solves += 1;
                out.copy_from_slice(&self.trial);
                return Ok(());
            }
            self.stats.direct_refusals += 1;
            self.structured_ready = false;
        }
        self.prepare_fallback(s, c)?;
        self.stats.fallback_solves += 1;
        self.fallback
            .as_mut()
            .unwrap()
            .solve_shifted_into(rhs, &mut self.trial, tol, c)?;
        if self.check(rhs, s, tol, c) {
            self.stats.fallback_passes += 1;
            out.copy_from_slice(&self.trial);
            Ok(())
        } else {
            self.stats.fallback_refusals += 1;
            Err(CoreError::LinearSolve(
                "K2 same-W fallback residual refused".into(),
            ))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn lp(m: &[&[f64]]) -> SparseLinearPart {
        let n = m.len();
        let mut cp = vec![0];
        let mut ri = vec![];
        let mut v = vec![];
        for j in 0..n {
            for i in 0..n {
                if m[i][j] != 0. || i == j {
                    ri.push(i);
                    v.push(m[i][j]);
                }
            }
            cp.push(ri.len());
        }
        SparseLinearPart::new(n, n, cp, ri, v).unwrap()
    }
    fn solve(
        l: &SparseLinearPart,
        shift: f64,
        x: &[f64],
    ) -> (Vec<f64>, BorderedImexStats, WorkCounters) {
        let mut b = BorderedImexLinear::new(l).unwrap();
        let mut c = WorkCounters::default();
        let mut rhs = vec![0.; x.len()];
        BorderedImexLinear::source(l, x, &mut rhs);
        for i in 0..x.len() {
            rhs[i] = x[i] - shift * rhs[i]
        }
        let mut u = vec![0.; x.len()];
        b.prepare_shifted(0., shift, &mut c).unwrap();
        b.solve_shifted_into(&rhs, &mut u, 1e-12, &mut c).unwrap();
        assert!(u.iter().zip(x).all(|(a, b)| (a - b).abs() < 1e-11));
        (u, b.stats(), c)
    }
    #[test]
    fn k2_exact_asymmetric_corners_and_zero_rhs() {
        let l = lp(&[
            &[-4., 2., 0., 0.5],
            &[1., -3., 2., 0.],
            &[0., 0.5, -4., 1.],
            &[0.75, 0., 1., -3.],
        ]);
        let (_, s, c) = solve(&l, 0.3, &[1., -2., 3., 0.5]);
        assert_eq!(s.rank, 2);
        assert_eq!(s.direct_passes, 1);
        assert_eq!(c.diagnostic_matvecs, 1);
        let (u, s, _) = solve(&l, 0.3, &[0.; 4]);
        assert_eq!(u, vec![0.; 4]);
        assert_eq!(s.direct_passes, 1);
    }
    #[test]
    fn k2_refuse_wrong_structure_and_stale_shift() {
        let l = lp(&[
            &[-1., 0., 2., 0.],
            &[0., -1., 0., 0.],
            &[0., 0., -1., 0.],
            &[0., 0., 0., -1.],
        ]);
        assert!(BorderedImexLinear::new(&l).is_err());
        let l = lp(&[&[-2., 1.], &[1., -3.]]);
        let mut b = BorderedImexLinear::new(&l).unwrap();
        let mut c = WorkCounters::default();
        b.prepare_shifted(0., 0.1, &mut c).unwrap();
        b.prepare_shifted(0., 0.1, &mut c).unwrap();
        assert_eq!(b.stats().same_shift_hits, 1);
        assert!(b.prepare_shifted(0., f64::NAN, &mut c).is_err());
        let mut out = [7., 8.];
        assert!(
            b.solve_shifted_into(&[1., 1.], &mut out, 1e-12, &mut c)
                .is_err()
        );
        assert_eq!(out, [7., 8.]);
    }
    #[test]
    fn k2_poor_dominance_uses_exact_sparse_fallback() {
        let l = lp(&[&[-1., 100.], &[0., -1.]]);
        let (_, s, _) = solve(&l, 1., &[1., 2.]);
        assert_eq!(s.factor_refusals, 1);
        assert_eq!(s.fallback_passes, 1);
    }
    #[test]
    fn k2_singular_refactor_cannot_reuse_old_factors() {
        let l = lp(&[&[1., 0.], &[0., -1.]]);
        let mut b = BorderedImexLinear::new(&l).unwrap();
        let mut c = WorkCounters::default();
        b.prepare_shifted(0., 0.25, &mut c).unwrap();
        let r = b.prepare_shifted(0., 1., &mut c);
        let mut out = [7., 8.];
        assert!(
            r.is_err()
                || b.solve_shifted_into(&[1., 1.], &mut out, 1e-12, &mut c)
                    .is_err()
        );
        assert_eq!(out, [7., 8.]);
    }
}
