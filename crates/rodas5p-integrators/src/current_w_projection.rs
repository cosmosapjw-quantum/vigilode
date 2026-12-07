//! Research-only rank-limited image projection. No solver termination authority.
use rodas5p_core::{
    ApplyCategory, CoreError, CoreResult, LinearOperator, WorkCounters, apply_counted, safe_l2,
};
use serde::Serialize;

/// Opt-in configuration for Dual-Track G3 current-W projection and gated
/// polynomial defect correction.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct G3CurrentWConfig {
    pub projection_dim: usize,
    pub min_projection_cosine: f64,
    pub poly_degree: usize,
    pub contraction_gate: f64,
}

impl Default for G3CurrentWConfig {
    fn default() -> Self {
        Self {
            projection_dim: 8,
            min_projection_cosine: 0.25,
            poly_degree: 2,
            contraction_gate: 0.5,
        }
    }
}

impl G3CurrentWConfig {
    pub fn validate(self) -> CoreResult<()> {
        if self.projection_dim > 16 {
            return Err(CoreError::InvalidInput(
                "G3 current-W projection_dim must be <= 16".into(),
            ));
        }
        if !self.min_projection_cosine.is_finite()
            || !(0.0..=1.0).contains(&self.min_projection_cosine)
        {
            return Err(CoreError::InvalidInput(
                "G3 current-W min_projection_cosine must lie in [0.0, 1.0]".into(),
            ));
        }
        if !(1..=4).contains(&self.poly_degree) {
            return Err(CoreError::InvalidInput(
                "G3 current-W poly_degree must lie in 1..=4".into(),
            ));
        }
        if !(self.contraction_gate.is_finite()
            && self.contraction_gate > 0.0
            && self.contraction_gate < 1.0)
        {
            return Err(CoreError::InvalidInput(
                "G3 current-W contraction_gate must lie in (0.0, 1.0)".into(),
            ));
        }
        Ok(())
    }
}

/// Opt-in configuration for FRG CurrentW v2 projection with conditioning guard,
/// preconditioned physical warm-start guard, and transpose-weighted outer-coupled
/// stage tolerances.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FrgCurrentWConfig {
    pub projection_dim: usize,
    pub min_projection_cosine: f64,
    pub max_basis_amplification: f64,
    pub transpose_adaptive_tol: bool,
    pub stage_safety: f64,
    pub poly_degree: usize,
    pub contraction_gate: f64,
}

impl Default for FrgCurrentWConfig {
    fn default() -> Self {
        Self {
            projection_dim: 8,
            min_projection_cosine: 0.20,
            max_basis_amplification: 500.0,
            transpose_adaptive_tol: true,
            stage_safety: 5.0e-4,
            poly_degree: 2,
            contraction_gate: 0.5,
        }
    }
}

impl FrgCurrentWConfig {
    pub fn validate(self) -> CoreResult<()> {
        if self.projection_dim > 16 {
            return Err(CoreError::InvalidInput(
                "FRG current-W projection_dim must be <= 16".into(),
            ));
        }
        if !self.min_projection_cosine.is_finite()
            || !(0.0..=1.0).contains(&self.min_projection_cosine)
        {
            return Err(CoreError::InvalidInput(
                "FRG current-W min_projection_cosine must lie in [0.0, 1.0]".into(),
            ));
        }
        if !self.max_basis_amplification.is_finite() || self.max_basis_amplification < 1.0 {
            return Err(CoreError::InvalidInput(
                "FRG current-W max_basis_amplification must be finite and >= 1.0".into(),
            ));
        }
        if !(self.stage_safety.is_finite() && self.stage_safety > 0.0 && self.stage_safety < 1.0) {
            return Err(CoreError::InvalidInput(
                "FRG current-W stage_safety must lie in (0.0, 1.0)".into(),
            ));
        }
        if !(1..=4).contains(&self.poly_degree) {
            return Err(CoreError::InvalidInput(
                "FRG current-W poly_degree must lie in 1..=4".into(),
            ));
        }
        if !(self.contraction_gate.is_finite()
            && self.contraction_gate > 0.0
            && self.contraction_gate < 1.0)
        {
            return Err(CoreError::InvalidInput(
                "FRG current-W contraction_gate must lie in (0.0, 1.0)".into(),
            ));
        }
        Ok(())
    }
}

/// Cumulative statistics of Dual-Track G3 current-W projection and gated
/// polynomial defect correction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct G3CurrentWStats {
    pub projection_checks: u64,
    pub projection_skips: u64,
    pub projection_exact_exits: u64,
    pub projection_warm_starts: u64,
    pub projection_rejected: u64,
    pub poly_steps: u64,
    pub poly_exits: u64,
    pub basis_inserts: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum G3ProjectionOutcome {
    Skipped,
    ExactExit { residual_norm: f64 },
    WarmStart { residual_norm: f64 },
    Rejected,
}

/// Each active column pair obeys C approximately W V and C^T C approximately I.
/// The driver resets before every attempt, so W and its callback epoch are fixed.
#[derive(Clone)]
pub(crate) struct CurrentWProjection {
    n: usize,
    cap: usize,
    eta: f64,
    k: usize,
    v: Vec<f64>,
    c: Vec<f64>,
    x: Vec<f64>,
    wx: Vec<f64>,
    image: Vec<f64>,
    alpha: Vec<f64>,
}
impl CurrentWProjection {
    pub(crate) fn new(n: usize, cap: usize, eta: f64) -> Self {
        let cap = cap.min(n);
        Self {
            n,
            cap,
            eta,
            k: 0,
            v: vec![0.; n * cap],
            c: vec![0.; n * cap],
            x: vec![0.; n],
            wx: vec![0.; n],
            image: vec![0.; n],
            alpha: vec![0.; cap],
        }
    }
    pub(crate) fn bytes(&self) -> usize {
        (self.v.capacity()
            + self.c.capacity()
            + self.x.capacity()
            + self.wx.capacity()
            + self.image.capacity()
            + self.alpha.capacity())
            * size_of::<f64>()
    }
    pub(crate) fn reset(&mut self) {
        self.k = 0;
    }
    /// Retain physical columns and re-orthogonalize their *current* image.
    /// A ratio is only admissible under the caller's immutable-J contract;
    /// the resulting images are proposals, never termination authority.
    pub(crate) fn rebase_shift(
        &mut self,
        w: &dyn LinearOperator,
        ratio: Option<f64>,
        retain: usize,
        max_amp: f64,
        ctr: &mut WorkCounters,
    ) -> CoreResult<usize> {
        if w.dimension() != self.n
            || ratio.is_some_and(|x| !x.is_finite() || !(0.25..=4.).contains(&x))
        {
            self.reset();
            return Err(CoreError::InvalidInput(
                "invalid rebase target or shift ratio".into(),
            ));
        }
        let old = self.k.min(retain);
        self.k = 0;
        // Reuse preallocated scratch. k<=i ensures insertion cannot overwrite
        // a source column that has not yet been copied.
        let mut v = std::mem::take(&mut self.x);
        let mut c = std::mem::take(&mut self.wx);
        let result = (|| -> CoreResult<()> {
            for i in 0..old {
                let off = i * self.n;
                v.copy_from_slice(&self.v[off..off + self.n]);
                if let Some(q) = ratio {
                    for j in 0..self.n {
                        c[j] = (1. - q) * v[j] + q * self.c[off + j];
                    }
                    ctr.orthogonalization_vector_updates += 2;
                } else {
                    apply_counted(w, &v, &mut c, ctr, ApplyCategory::Refresh)?;
                }
                self.insert_known_image_guarded(&v, &c, max_amp, ctr);
            }
            Ok(())
        })();
        self.x = v;
        self.wx = c;
        if let Err(e) = result {
            self.reset();
            return Err(e);
        }
        Ok(self.k)
    }

    pub(crate) fn retain_prefix(&mut self, retain: usize) -> usize {
        self.k = self.k.min(retain);
        self.k
    }

    pub(crate) fn rank(&self) -> usize {
        self.k
    }
    pub(crate) fn candidate(&self) -> &[f64] {
        &self.x
    }
    pub(crate) fn operator_output(&self) -> &[f64] {
        &self.wx
    }
    pub(crate) fn residual(&self) -> &[f64] {
        &self.image
    }
    /// Insert an already-computed `(u, wu = W_h u)` pair into `(V_k, C_k)`
    /// using 2-pass MGS on `C_k` with matching column updates on `V_k`,
    /// spending zero extra JVPs. Returns `true` if inserted.
    pub(super) fn insert_known_image(
        &mut self,
        u: &[f64],
        wu: &[f64],
        ctr: &mut WorkCounters,
    ) -> bool {
        self.insert_known_image_inner(u, wu, None, ctr)
    }

    /// Insert an already-computed `(u, wu = W_h u)` pair into `(V_k, C_k)`
    /// with a conditioning amplification guard `||V_new||_2 <= max_amp * (||u||_2 / ||C_new||_2)`.
    /// Stops `kappa(W_h)` rounding drift from polluting `V_k` at tight tolerances.
    pub(crate) fn insert_known_image_guarded(
        &mut self,
        u: &[f64],
        wu: &[f64],
        max_amp: f64,
        ctr: &mut WorkCounters,
    ) -> bool {
        self.insert_known_image_inner(u, wu, Some(max_amp), ctr)
    }

    fn insert_known_image_inner(
        &mut self,
        u: &[f64],
        wu: &[f64],
        max_amp: Option<f64>,
        ctr: &mut WorkCounters,
    ) -> bool {
        if self.k >= self.cap || u.len() != self.n || wu.len() != self.n {
            return false;
        }
        if !u.iter().all(|v| v.is_finite()) || !wu.iter().all(|v| v.is_finite()) {
            ctr.recycle_dropped_vectors += 1;
            return false;
        }
        let u_norm = safe_l2(u);
        if !(u_norm.is_finite() && u_norm > 0.0) {
            return false;
        }
        let initial = safe_l2(wu);
        if !(initial.is_finite() && initial > 0.0) {
            ctr.recycle_dropped_vectors += 1;
            return false;
        }
        let off = self.k * self.n;
        let (vs, vt) = self.v.split_at_mut(off);
        let (cs, ct) = self.c.split_at_mut(off);
        let vv = &mut vt[..self.n];
        let cc = &mut ct[..self.n];
        vv.copy_from_slice(u);
        cc.copy_from_slice(wu);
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
        if !(norm.is_finite() && norm > 64.0 * f64::EPSILON * initial && norm > f64::MIN_POSITIVE) {
            ctr.recycle_dropped_vectors += 1;
            return false;
        }
        for j in 0..self.n {
            cc[j] /= norm;
            vv[j] /= norm;
        }
        if !vv.iter().chain(cc.iter()).all(|x| x.is_finite()) {
            ctr.recycle_dropped_vectors += 1;
            return false;
        }
        if let Some(max_amp) = max_amp {
            let v_norm_after = safe_l2(vv);
            let expected_v_norm = u_norm / norm;
            if !(v_norm_after.is_finite()
                && expected_v_norm.is_finite()
                && v_norm_after <= max_amp * expected_v_norm)
            {
                ctr.recycle_dropped_vectors += 1;
                return false;
            }
        }
        self.k += 1;
        ctr.recycle_updates += 1;
        ctr.recycle_vectors_selected += 1;
        true
    }
    /// Project `b` onto `C_k` with a zero-JVP Pythagorean cosine guard before
    /// spending 1 live `ApplyCategory::Krylov` JVP to verify `r = b - W_h x`.
    pub(crate) fn project_with_guard(
        &mut self,
        w: &dyn LinearOperator,
        b: &[f64],
        threshold: f64,
        min_cosine: f64,
        ctr: &mut WorkCounters,
    ) -> CoreResult<G3ProjectionOutcome> {
        let bnorm = safe_l2(b);
        if self.k == 0 || !bnorm.is_finite() || bnorm == 0.0 {
            return Ok(G3ProjectionOutcome::Skipped);
        }
        ctr.recycle_projection_calls += 1;
        for (j, c) in self.c[..self.k * self.n].chunks_exact(self.n).enumerate() {
            let a = c.iter().zip(b).map(|(ci, bi)| ci * bi).sum::<f64>();
            ctr.orthogonalization_inner_products += 1;
            self.alpha[j] = a;
        }
        let alpha_norm = safe_l2(&self.alpha[..self.k]);
        if !alpha_norm.is_finite() || alpha_norm <= min_cosine * bnorm {
            return Ok(G3ProjectionOutcome::Skipped);
        }
        self.x.fill(0.0);
        for (v, &a) in self.v[..self.k * self.n]
            .chunks_exact(self.n)
            .zip(&self.alpha[..self.k])
        {
            for (xi, vi) in self.x.iter_mut().zip(v) {
                *xi += a * vi;
            }
            ctr.orthogonalization_vector_updates += 1;
        }
        if !self.x.iter().all(|v| v.is_finite()) {
            return Ok(G3ProjectionOutcome::Rejected);
        }
        apply_counted(w, &self.x, &mut self.wx, ctr, ApplyCategory::Krylov)?;
        for ((ri, bi), wxi) in self.image.iter_mut().zip(b).zip(&self.wx) {
            *ri = *bi - *wxi;
        }
        let rnorm = safe_l2(&self.image);
        if !rnorm.is_finite() {
            return Ok(G3ProjectionOutcome::Rejected);
        }
        if rnorm <= threshold {
            ctr.recycle_same_operator_uses += 1;
            return Ok(G3ProjectionOutcome::ExactExit {
                residual_norm: rnorm,
            });
        }
        if rnorm < bnorm {
            ctr.recycle_same_operator_uses += 1;
            return Ok(G3ProjectionOutcome::WarmStart {
                residual_norm: rnorm,
            });
        }
        Ok(G3ProjectionOutcome::Rejected)
    }

    /// Zero-JVP residual-derived projection start (referee loop RL-N4): projects `b`
    /// onto `C_k` (where columns satisfy `C_k = W V_k` from earlier true residuals
    /// `W u = b - r`), forming `x0 = V_k (C_k^T b)` in `self.candidate()` and predicted
    /// residual `r0 = b - C_k (C_k^T b)` in `self.residual()` with zero operator applications.
    /// Returns `Some(r0_norm)` when `r0_norm <= reduction_gate * bnorm` and finite.
    pub(crate) fn project_residual_derived(
        &mut self,
        b: &[f64],
        bnorm: f64,
        reduction_gate: f64,
        ctr: &mut WorkCounters,
    ) -> Option<f64> {
        if self.k == 0 || !bnorm.is_finite() || bnorm == 0.0 {
            return None;
        }
        ctr.recycle_projection_calls += 1;
        for (j, c) in self.c[..self.k * self.n].chunks_exact(self.n).enumerate() {
            let a = c.iter().zip(b).map(|(ci, bi)| ci * bi).sum::<f64>();
            ctr.orthogonalization_inner_products += 1;
            self.alpha[j] = a;
        }
        self.image.copy_from_slice(b);
        for (c, &a) in self.c[..self.k * self.n]
            .chunks_exact(self.n)
            .zip(&self.alpha[..self.k])
        {
            for (ri, &ci) in self.image.iter_mut().zip(c) {
                *ri -= a * ci;
            }
            ctr.orthogonalization_vector_updates += 1;
        }
        let r_pred = safe_l2(&self.image);
        if !(r_pred.is_finite() && r_pred <= reduction_gate * bnorm) {
            return None;
        }
        self.x.fill(0.0);
        for (v, &a) in self.v[..self.k * self.n]
            .chunks_exact(self.n)
            .zip(&self.alpha[..self.k])
        {
            for (xi, &vi) in self.x.iter_mut().zip(v) {
                *xi += a * vi;
            }
            ctr.orthogonalization_vector_updates += 1;
        }
        if !self.x.iter().all(|v| v.is_finite()) {
            return None;
        }
        ctr.recycle_same_operator_uses += 1;
        Some(r_pred)
    }
    /// Exact-exit-only projection for the preconditioned path: forms the exact-arithmetic
    /// orthogonal complement `r_pred = b - C_k (C_k^T b)` (0 JVPs, avoiding subtractive
    /// cancellation in `||b||^2 - ||alpha||^2`) and spends 1 live `W_h` JVP ONLY when
    /// `||r_pred||_2 <= 4 * threshold` (predicted 0-PC exact exit). Preserves 1-JVP S04
    /// exact fast exit when `b` lies outside `span(C_k)`.
    pub(super) fn project_exact_only_with_guard(
        &mut self,
        w: &dyn LinearOperator,
        b: &[f64],
        threshold: f64,
        ctr: &mut WorkCounters,
    ) -> CoreResult<G3ProjectionOutcome> {
        self.project_complement_inner(w, b, threshold, None, ctr)
    }

    /// Guarded projection for preconditioned FRG CurrentW v2: computes `alpha = C_k^T b`
    /// and orthogonal complement `r_pred = b - C_k alpha` (0 JVPs), then spends 1 live
    /// `ApplyCategory::Krylov` JVP if `r_pred <= 4 * threshold` OR `r_pred <= warm_ratio * bnorm`.
    /// Otherwise returns `Skipped` with 0 JVPs spent.
    pub(crate) fn project_physical_with_guard(
        &mut self,
        w: &dyn LinearOperator,
        b: &[f64],
        threshold: f64,
        warm_ratio: f64,
        ctr: &mut WorkCounters,
    ) -> CoreResult<G3ProjectionOutcome> {
        self.project_complement_inner(w, b, threshold, Some(warm_ratio), ctr)
    }

    fn project_complement_inner(
        &mut self,
        w: &dyn LinearOperator,
        b: &[f64],
        threshold: f64,
        warm_ratio: Option<f64>,
        ctr: &mut WorkCounters,
    ) -> CoreResult<G3ProjectionOutcome> {
        let bnorm = safe_l2(b);
        if self.k == 0 || !bnorm.is_finite() || bnorm == 0.0 {
            return Ok(G3ProjectionOutcome::Skipped);
        }
        ctr.recycle_projection_calls += 1;
        for (j, c) in self.c[..self.k * self.n].chunks_exact(self.n).enumerate() {
            let a = c.iter().zip(b).map(|(ci, bi)| ci * bi).sum::<f64>();
            ctr.orthogonalization_inner_products += 1;
            self.alpha[j] = a;
        }
        self.image.copy_from_slice(b);
        for (c, &a) in self.c[..self.k * self.n]
            .chunks_exact(self.n)
            .zip(&self.alpha[..self.k])
        {
            for (ri, &ci) in self.image.iter_mut().zip(c) {
                *ri -= a * ci;
            }
            ctr.orthogonalization_vector_updates += 1;
        }
        let r_pred = safe_l2(&self.image);
        let allow = r_pred.is_finite()
            && (r_pred <= 4.0 * threshold
                || warm_ratio.is_some_and(|wr| wr.is_finite() && r_pred <= wr * bnorm));
        if !allow {
            return Ok(G3ProjectionOutcome::Skipped);
        }
        self.x.fill(0.0);
        for (v, &a) in self.v[..self.k * self.n]
            .chunks_exact(self.n)
            .zip(&self.alpha[..self.k])
        {
            for (xi, vi) in self.x.iter_mut().zip(v) {
                *xi += a * vi;
            }
            ctr.orthogonalization_vector_updates += 1;
        }
        if !self.x.iter().all(|v| v.is_finite()) {
            return Ok(G3ProjectionOutcome::Rejected);
        }
        apply_counted(w, &self.x, &mut self.wx, ctr, ApplyCategory::Krylov)?;
        for ((ri, bi), wxi) in self.image.iter_mut().zip(b).zip(&self.wx) {
            *ri = *bi - *wxi;
        }
        let rnorm = safe_l2(&self.image);
        if !rnorm.is_finite() {
            return Ok(G3ProjectionOutcome::Rejected);
        }
        if rnorm <= threshold {
            ctr.recycle_same_operator_uses += 1;
            return Ok(G3ProjectionOutcome::ExactExit {
                residual_norm: rnorm,
            });
        }
        if rnorm < bnorm {
            ctr.recycle_same_operator_uses += 1;
            return Ok(G3ProjectionOutcome::WarmStart {
                residual_norm: rnorm,
            });
        }
        Ok(G3ProjectionOutcome::Rejected)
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

#[cfg(test)]
mod tests {
    use super::*;
    use rodas5p_core::{DenseMatrix, DenseOperator};

    #[test]
    fn k1_rebase_uses_current_image_and_retains_physical_span() {
        // J = [[-2,3],[0,-1]], W_old=I-.25J, W_new=I-.5J.
        let mut w = DenseMatrix::zeros(2, 2);
        w[(0, 0)] = 2.;
        w[(0, 1)] = -1.5;
        w[(1, 1)] = 1.5;
        let op = DenseOperator::new(w).unwrap();
        for ratio in [None, Some(2.)] {
            let mut p = CurrentWProjection::new(2, 8, 1.);
            let mut c = WorkCounters::default();
            assert!(p.insert_known_image_guarded(&[1., 0.], &[1.5, 0.], 500., &mut c));
            assert!(p.insert_known_image_guarded(&[0., 1.], &[-0.75, 1.25], 500., &mut c));
            assert_eq!(p.rebase_shift(&op, ratio, 4, 500., &mut c).unwrap(), 2);
            assert_eq!(
                c.recycle_refresh_matvecs,
                if ratio.is_none() { 2 } else { 0 }
            );
            let r = p
                .project_with_guard(&op, &[2., -3.], 1e-12, 0.2, &mut c)
                .unwrap();
            assert!(matches!(r, G3ProjectionOutcome::ExactExit { .. }));
            // independent analytic inverse of W_new
            assert!((p.candidate()[0] + 0.5).abs() < 1e-12);
            assert!((p.candidate()[1] + 2.).abs() < 1e-12);
        }
    }

    #[test]
    fn k1_rebase_rank_breakdown_is_not_an_exact_exit() {
        let mut p = CurrentWProjection::new(2, 8, 1.);
        let mut c = WorkCounters::default();
        assert!(p.insert_known_image_guarded(&[1., 0.], &[1., 0.], 500., &mut c));
        let mut w = DenseMatrix::zeros(2, 2);
        w[(1, 1)] = 1.;
        let op = DenseOperator::new(w).unwrap();
        assert_eq!(p.rebase_shift(&op, None, 4, 500., &mut c).unwrap(), 0);
        assert_eq!(c.recycle_refresh_matvecs, 1);
        assert_eq!(
            p.project_with_guard(&op, &[1., 0.], 1e-12, 0.2, &mut c)
                .unwrap(),
            G3ProjectionOutcome::Skipped
        );
    }

    #[test]
    fn insert_known_image_guarded_rejects_amplified_vector_and_preserves_span() {
        let mut proj = CurrentWProjection::new(2, 4, 1.0);
        let mut ctr = WorkCounters::default();
        // W = diag(1, 1e4): u0 = [1, 1e-4], W u0 = [1, 1]
        assert!(proj.insert_known_image_guarded(&[1.0, 1.0e-4], &[1.0, 1.0], 500.0, &mut ctr));
        assert_eq!(proj.k, 1);
        assert_eq!(ctr.recycle_dropped_vectors, 0);

        // u1 = [0, 1e-3], W u1 = [0, 10] -> MGS subtraction injects ~5.0 along e0 vs ||u1|| = 1e-3 (~5000x).
        assert!(!proj.insert_known_image_guarded(&[0.0, 1.0e-3], &[0.0, 10.0], 500.0, &mut ctr));
        assert_eq!(proj.k, 1);
        assert_eq!(ctr.recycle_dropped_vectors, 1);

        // Orthogonal well-conditioned u2 = [1, -1e-4], W u2 = [1, -1] is accepted cleanly.
        assert!(proj.insert_known_image_guarded(&[1.0, -1.0e-4], &[1.0, -1.0], 500.0, &mut ctr));
        assert_eq!(proj.k, 2);
    }

    #[test]
    fn project_physical_with_guard_tiers_and_zero_jvp_skip() {
        let mut w_mat = DenseMatrix::zeros(3, 3);
        w_mat[(0, 0)] = 2.0;
        w_mat[(1, 1)] = 5.0;
        w_mat[(2, 2)] = 10.0;
        let op = DenseOperator::new(w_mat).unwrap();
        let mut proj = CurrentWProjection::new(3, 4, 1.0);
        let mut ctr = WorkCounters::default();

        // Seed span with e0: u0 = [0.5, 0, 0], W u0 = [1, 0, 0]
        assert!(proj.insert_known_image_guarded(
            &[0.5, 0.0, 0.0],
            &[1.0, 0.0, 0.0],
            500.0,
            &mut ctr
        ));
        let jvp_before = ctr.linear_matvecs;

        // 1. r_pred > 0.75 * bnorm -> Skipped with 0 JVPs spent!
        let out_skip = proj
            .project_physical_with_guard(&op, &[0.1, 1.0, 0.0], 1e-8, 0.75, &mut ctr)
            .unwrap();
        assert_eq!(out_skip, G3ProjectionOutcome::Skipped);
        assert_eq!(ctr.linear_matvecs, jvp_before);

        // 2. 4 * threshold < r_pred <= 0.75 * bnorm -> spends 1 JVP and WarmStarts!
        let out_warm = proj
            .project_physical_with_guard(&op, &[1.0, 0.5, 0.0], 1e-8, 0.75, &mut ctr)
            .unwrap();
        assert!(matches!(out_warm, G3ProjectionOutcome::WarmStart { .. }));
        assert_eq!(ctr.linear_matvecs, jvp_before + 1);

        // 3. r_pred <= 4 * threshold -> spends 1 JVP and ExactExits!
        let out_exact = proj
            .project_physical_with_guard(&op, &[1.0, 0.0, 0.0], 1e-8, 0.75, &mut ctr)
            .unwrap();
        assert!(matches!(out_exact, G3ProjectionOutcome::ExactExit { .. }));
        assert_eq!(ctr.linear_matvecs, jvp_before + 2);
    }
}
