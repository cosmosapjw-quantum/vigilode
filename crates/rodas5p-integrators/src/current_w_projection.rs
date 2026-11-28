//! Research-only rank-limited image projection. No solver termination authority.
use rodas5p_core::{
    ApplyCategory, CoreResult, LinearOperator, WorkCounters, apply_counted, safe_l2,
};

/// Each active column pair obeys C approximately W V and C^T C approximately I.
/// The driver resets before every attempt, so W and its callback epoch are fixed.
#[derive(Clone)]
pub(super) struct CurrentWProjection {
    n: usize,
    cap: usize,
    eta: f64,
    k: usize,
    v: Vec<f64>,
    c: Vec<f64>,
    x: Vec<f64>,
    image: Vec<f64>,
}
impl CurrentWProjection {
    pub(super) fn new(n: usize, cap: usize, eta: f64) -> Self {
        let cap = cap.min(n);
        Self {
            n,
            cap,
            eta,
            k: 0,
            v: vec![0.; n * cap],
            c: vec![0.; n * cap],
            x: vec![0.; n],
            image: vec![0.; n],
        }
    }
    pub(super) fn bytes(&self) -> usize {
        (self.v.capacity() + self.c.capacity() + self.x.capacity() + self.image.capacity())
            * size_of::<f64>()
    }
    pub(super) fn reset(&mut self) {
        self.k = 0;
    }
    pub(super) fn candidate(&self) -> &[f64] {
        &self.x
    }
    /// Build an actual W image, then orthogonalize the image and its paired vector
    /// with the same coefficient. Numerical rank loss is a proposal refusal.
    pub(super) fn insert(
        &mut self,
        w: &dyn LinearOperator,
        u: &[f64],
        ctr: &mut WorkCounters,
    ) -> CoreResult<()> {
        if self.k >= self.cap || safe_l2(u) == 0. {
            return Ok(());
        }
        let off = self.k * self.n;
        let (vs, vt) = self.v.split_at_mut(off);
        let (cs, ct) = self.c.split_at_mut(off);
        let vv = &mut vt[..self.n];
        let cc = &mut ct[..self.n];
        vv.copy_from_slice(u);
        apply_counted(w, u, cc, ctr, ApplyCategory::Krylov)?;
        let initial = safe_l2(cc);
        if !(initial.is_finite() && initial > 0.) {
            ctr.recycle_dropped_vectors += 1;
            return Ok(());
        }
        for _ in 0..2 {
            for (v, c) in vs.chunks_exact(self.n).zip(cs.chunks_exact(self.n)) {
                let a = c.iter().zip(cc.iter()).map(|(a, b)| a * b).sum::<f64>();
                ctr.orthogonalization_inner_products += 1;
                for j in 0..self.n {
                    cc[j] -= a * c[j];
                    vv[j] -= a * v[j];
                }
                ctr.orthogonalization_vector_updates += 2;
            }
        }
        let norm = safe_l2(cc);
        if !(norm.is_finite() && norm > 64. * f64::EPSILON * initial && norm > f64::MIN_POSITIVE) {
            ctr.recycle_dropped_vectors += 1;
            return Ok(());
        }
        for j in 0..self.n {
            cc[j] /= norm;
            vv[j] /= norm;
        }
        if !vv.iter().chain(cc.iter()).all(|x| x.is_finite()) {
            ctr.recycle_dropped_vectors += 1;
            return Ok(());
        }
        self.k += 1;
        ctr.recycle_updates += 1;
        ctr.recycle_vectors_selected += 1;
        Ok(())
    }
    /// Approximate minimum-residual start, checked by actual W application.
    /// The original P1 true residual and full unchanged Arnoldi budget apply afterwards.
    pub(super) fn propose(
        &mut self,
        w: &dyn LinearOperator,
        b: &[f64],
        ctr: &mut WorkCounters,
    ) -> CoreResult<bool> {
        let bnorm = safe_l2(b);
        if self.k == 0 || !(bnorm.is_finite() && bnorm > 0.) {
            return Ok(false);
        }
        ctr.recycle_projection_calls += 1;
        self.x.fill(0.);
        for (v, c) in self.v[..self.k * self.n]
            .chunks_exact(self.n)
            .zip(self.c[..self.k * self.n].chunks_exact(self.n))
        {
            let a = c.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
            ctr.orthogonalization_inner_products += 1;
            for (x, v) in self.x.iter_mut().zip(v) {
                *x += a * v;
            }
            ctr.orthogonalization_vector_updates += 1;
        }
        if !self.x.iter().all(|x| x.is_finite()) {
            return Ok(false);
        }
        apply_counted(w, &self.x, &mut self.image, ctr, ApplyCategory::Diagnostic)?;
        for (r, b) in self.image.iter_mut().zip(b) {
            *r = *b - *r;
        }
        let rnorm = safe_l2(&self.image);
        if rnorm.is_finite() && rnorm <= self.eta * bnorm {
            ctr.recycle_same_operator_uses += 1;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}
