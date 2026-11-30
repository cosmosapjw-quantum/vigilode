//! Cayley transport of a stored shifted factor to a neighbouring shift.
//!
//! Research run `research/unified_combination_referee_20261201` (theory T1 to T3; checks
//! in `scripts/e1_cayley_transport.py`). Opt-in; nothing here selects a solver.
//!
//! Every linearly implicit stage of this workspace solves `W(z) x = b` with
//! `W(z) = z I - J`, `z = 1/(h gamma)` in the fast drivers' unscaled convention. A factor
//! of `P = W(z_p)` kept from an earlier attempt is the wrong matrix once the step changes.
//! Because the difference is a multiple of the identity,
//!
//! ```text
//! I - omega P^{-1} W(z) = -kappa C,      omega = 2 z_p / (z + z_p),
//! kappa = (z - z_p) / (z + z_p),          C = 2 z_p P^{-1} - I = (z_p I - J)^{-1} (z_p I + J).
//! ```
//!
//! `C` is the Cayley transform of `J / z_p`. For `J` dissipative in an inner product
//! (`Re <J x, x> <= 0`) it is a contraction in that inner product's norm, so:
//!
//! * the relaxed stale-factor iteration `x <- x + omega P^{-1} (b - W(z) x)` contracts by
//!   `|kappa| = |h - h_p| / (h + h_p) < 1` for every pair of positive steps. The unrelaxed
//!   iteration (`omega = 1`) has the factor `|1 - h_p/h|` on the nonstiff part of the
//!   spectrum and diverges once the step is more than halved;
//! * `W(z)^{-1} b = omega sum_{k >= 0} (-kappa C)^k P^{-1} b`: a series in the stored factor
//!   alone, with no product by `J` and no right-hand side. Truncated after the term `k = m`
//!   its error is `(-kappa C)^(m+1) W(z)^{-1} b`, at most `|kappa|^(m+1)` relative in that
//!   norm ([`CayleyTransport::apply`]);
//! * `omega` is the minimiser of the worst-case scalar contraction over the class (the
//!   spectrum of `P^{-1} W(z)` lies in the disc with diameter `[1, z/z_p]`). The first term
//!   alone is the `2/(1 + gamma ratio)` scaling of the stale Newton matrix in VODE/CVODE.
//!
//! With a Jacobian that drifted by `dJ` since the factor was built the iteration matrix is
//! `-kappa C + omega P^{-1} dJ` ([`CayleyTransport::contraction_with_drift`]).
//!
//! Scope. The contraction statements need dissipativity in a Hilbert norm; the module
//! checks no such hypothesis and returns no certificate. A caller that needs a bound for
//! one solve evaluates the residual of that solve. The kernel never allocates.

use crate::{CoreError, CoreResult};

/// Transport parameters from the stored shift `z_p` to the target shift `z` of
/// `W(z) = z I - J` (module documentation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CayleyTransport {
    omega: f64,
    kappa: f64,
    stored_shift: f64,
}

impl CayleyTransport {
    /// Parameters for the target shift `z` and the stored shift `z_p`; both finite and
    /// positive.
    pub fn new(target_shift: f64, stored_shift: f64) -> CoreResult<Self> {
        let valid = |v: f64| v.is_finite() && v > 0.0;
        if !valid(target_shift) || !valid(stored_shift) {
            return Err(CoreError::InvalidInput(format!(
                "Cayley transport needs finite positive shifts, got target {target_shift} and \
                 stored {stored_shift}"
            )));
        }
        let sum = target_shift + stored_shift;
        if !sum.is_finite() {
            return Err(CoreError::InvalidInput(
                "Cayley transport shift sum overflows".into(),
            ));
        }
        Ok(Self {
            omega: 2.0 * (stored_shift / sum),
            kappa: (target_shift - stored_shift) / sum,
            stored_shift,
        })
    }

    /// Parameters for the fast drivers' shifts `z = 1/(h gamma)` and `z_p = 1/(h_p gamma)`:
    /// `omega = 2 h / (h + h_p)` and `kappa = (h_p - h) / (h_p + h)`. `gamma` cancels in
    /// both and enters only [`Self::stored_shift`].
    pub fn from_steps(h: f64, h_stored: f64, gamma: f64) -> CoreResult<Self> {
        let valid = |v: f64| v.is_finite() && v > 0.0;
        if !valid(h) || !valid(h_stored) || !valid(gamma) {
            return Err(CoreError::InvalidInput(format!(
                "Cayley transport needs finite positive steps and gamma, got h {h}, stored h \
                 {h_stored}, gamma {gamma}"
            )));
        }
        let sum = h + h_stored;
        let stored_shift = 1.0 / (h_stored * gamma);
        if !sum.is_finite() || !stored_shift.is_finite() {
            return Err(CoreError::InvalidInput(
                "Cayley transport step sum or stored shift overflows".into(),
            ));
        }
        Ok(Self {
            omega: 2.0 * (h / sum),
            kappa: (h_stored - h) / sum,
            stored_shift,
        })
    }

    /// The relaxation factor `omega = 2 z_p / (z + z_p)`, in `(0, 2)`.
    pub fn omega(&self) -> f64 {
        self.omega
    }

    /// The signed ratio `kappa = (z - z_p) / (z + z_p)`, in `(-1, 1)`.
    pub fn kappa(&self) -> f64 {
        self.kappa
    }

    /// `|kappa|`: the contraction factor of the relaxed stale-factor iteration and the ratio
    /// of the transport series, for a dissipative Jacobian equal to the stored one.
    pub fn contraction(&self) -> f64 {
        self.kappa.abs()
    }

    /// The stored shift `z_p`.
    pub fn stored_shift(&self) -> f64 {
        self.stored_shift
    }

    /// The target shift equals the stored one: the stored factor is the factor of `W(z)`.
    pub fn is_identity(&self) -> bool {
        self.kappa == 0.0
    }

    /// The smallest `m <= max_terms` with `|kappa|^(m+1) <= delta`, the truncation bound of
    /// [`Self::apply`]; `None` when `delta` is not in `(0, 1)` or no such `m` exists.
    pub fn terms_for(&self, delta: f64, max_terms: usize) -> Option<usize> {
        if !(delta > 0.0 && delta < 1.0) {
            return None;
        }
        let q = self.contraction();
        let mut bound = q;
        for m in 0..=max_terms {
            if bound <= delta {
                return Some(m);
            }
            bound *= q;
        }
        None
    }

    /// Upper bound `|kappa| + omega * norm` of the iteration matrix `-kappa C + omega
    /// P^{-1} dJ` when the Jacobian of `W(z)` differs from the stored one by `dJ` and
    /// `norm >= ||P^{-1} dJ||` in the norm in which the stored Jacobian is dissipative.
    /// Not a contraction when the value is 1 or more.
    pub fn contraction_with_drift(&self, stored_inverse_times_drift_norm: f64) -> f64 {
        self.contraction() + self.omega * stored_inverse_times_drift_norm
    }

    /// Replace `b` by `omega sum_{k=0}^{terms} (-kappa C)^k P^{-1} b` (module
    /// documentation): the transported solve of `W(z) x = b` from the stored factor.
    ///
    /// `solve_stored` overwrites its argument `v` with `P^{-1} v`. `term` and `work` are
    /// caller scratch of the length of `b`. Returns the number of stored-factor
    /// applications (`terms + 1`, or 1 when the shifts are equal). A non-finite result is a
    /// [`CoreError::NonFinite`]; an error of `solve_stored` is returned unchanged and
    /// leaves `b` undefined.
    pub fn apply<F>(
        &self,
        terms: usize,
        b: &mut [f64],
        term: &mut [f64],
        work: &mut [f64],
        mut solve_stored: F,
    ) -> CoreResult<usize>
    where
        F: FnMut(&mut [f64]) -> CoreResult<()>,
    {
        if term.len() != b.len() || work.len() != b.len() {
            return Err(CoreError::Dimension(format!(
                "Cayley transport scratch lengths {} and {} differ from the right-hand side \
                 length {}",
                term.len(),
                work.len(),
                b.len()
            )));
        }
        solve_stored(b)?;
        let mut applications = 1;
        if !self.is_identity() {
            term.copy_from_slice(b);
            let two_z = 2.0 * self.stored_shift;
            for _ in 0..terms {
                work.copy_from_slice(term);
                solve_stored(work)?;
                applications += 1;
                for ((t, w), x) in term.iter_mut().zip(work.iter()).zip(b.iter_mut()) {
                    *t = -self.kappa * (two_z * w - *t);
                    *x += *t;
                }
            }
            for x in b.iter_mut() {
                *x *= self.omega;
            }
        }
        if b.iter().all(|v| v.is_finite()) {
            Ok(applications)
        } else {
            Err(CoreError::NonFinite(
                "Cayley transport produced NaN/Inf".into(),
            ))
        }
    }
}

/// Contraction `|z - z_p| / |z + z_p|` of the relaxed stale-factor iteration for a complex
/// target shift `z = re + i im` with `re > 0` and a real stored shift `z_p > 0`, for a
/// dissipative real Jacobian (the relaxation is then the complex `2 z_p / (z + z_p)`).
/// Its minimum over `z_p` is `tan(arg(z) / 2)`, attained at `z_p = |z|`
/// ([`optimal_real_stored_shift`]). `None` for a non-finite or non-positive input.
pub fn complex_shift_contraction(re: f64, im: f64, stored_shift: f64) -> Option<f64> {
    if !(re.is_finite() && im.is_finite() && stored_shift.is_finite())
        || re <= 0.0
        || stored_shift <= 0.0
    {
        return None;
    }
    let num = (re - stored_shift).hypot(im);
    let den = (re + stored_shift).hypot(im);
    (den.is_finite() && den > 0.0).then(|| num / den)
}

/// The real stored shift `|z|` that minimises [`complex_shift_contraction`] for the target
/// `z = re + i im`.
pub fn optimal_real_stored_shift(re: f64, im: f64) -> f64 {
    re.hypot(im)
}
