use std::cell::Cell;

use rodas5p_core::{CoreError, CoreResult, WorkCounters, safe_l2};

thread_local! {
    /// Whether the reassociated kernels are active on this thread
    /// ([`FastKernelScope`]). Off by default: every solver then runs the
    /// strict-order kernels below, bit for bit as before the switch existed.
    static FAST_KERNELS: Cell<bool> = const { Cell::new(false) };
}

/// Scoped opt-in to the reassociated Krylov kernels on the current thread
/// (referee loop 2026-12-07, node RL-C6).
///
/// The strict-order kernels sum one product at a time ([`dot`]) and take the
/// overflow-safe scaled norm of every Arnoldi column, and
/// [`two_pass_mgs_into`] always runs both passes. On the matrix-free
/// RODAS5P route of the adversarial benchmark (case D7, `n = 4096`) a
/// profile attributed 54% of the run to that orthogonalization and 14% to
/// the scaled norm, against 20% for the operator itself. While a scope
/// lives, the Arnoldi step uses
///
/// * an eight-accumulator dot product (reassociated, so it vectorizes),
/// * one modified Gram-Schmidt pass, and a second pass only when the first
///   one removed more than half of the squared norm (the criterion of
///   Daniel, Gragg, Kaufman and Stewart with `eta^2 = 1/2`),
/// * the plain root of the sum of squares for the column norm, with the
///   scaled norm as the fallback outside `[1e-280, 1e280]`.
///
/// The results differ from the strict-order ones in rounding, so no default
/// path enters a scope and no golden record is produced under one. Scopes
/// nest; dropping one restores the state it found. The switch is per thread:
/// work that a solver hands to other threads keeps the strict kernels.
#[must_use = "the reassociated kernels are active only while the scope lives"]
pub struct FastKernelScope {
    previous: bool,
}

impl FastKernelScope {
    /// Activate the reassociated kernels on this thread until the returned
    /// scope is dropped.
    pub fn enter() -> Self {
        Self {
            previous: FAST_KERNELS.with(|flag| flag.replace(true)),
        }
    }
}

impl Drop for FastKernelScope {
    fn drop(&mut self) {
        FAST_KERNELS.with(|flag| flag.set(self.previous));
    }
}

/// Whether a [`FastKernelScope`] is active on this thread.
pub fn fast_kernels_enabled() -> bool {
    FAST_KERNELS.with(Cell::get)
}

/// Eight-accumulator dot product. The summation order differs from
/// [`dot`]'s, which is what lets the loop vectorize.
fn dot_reassociated(x: &[f64], y: &[f64]) -> f64 {
    let mut acc = [0.0_f64; 8];
    let mut xs = x.chunks_exact(8);
    let mut ys = y.chunks_exact(8);
    for (a, b) in (&mut xs).zip(&mut ys) {
        for k in 0..8 {
            acc[k] += a[k] * b[k];
        }
    }
    let tail: f64 = xs
        .remainder()
        .iter()
        .zip(ys.remainder())
        .map(|(a, b)| a * b)
        .sum();
    ((acc[0] + acc[4]) + (acc[2] + acc[6])) + ((acc[1] + acc[5]) + (acc[3] + acc[7])) + tail
}

/// The Euclidean norm of an Arnoldi column after its orthogonalization: the
/// scaled [`safe_l2`] by default, bit for bit; under a [`FastKernelScope`]
/// the root of the reassociated sum of squares when that sum is in the
/// range where it neither overflowed nor lost its low bits to underflow.
pub(crate) fn column_norm(w: &[f64]) -> f64 {
    if fast_kernels_enabled() {
        let squares = dot_reassociated(w, w);
        if (1.0e-280..=1.0e280).contains(&squares) {
            return squares.sqrt();
        }
    }
    safe_l2(w)
}

/// Modified Gram-Schmidt with a DGKS-triggered second pass (see
/// [`FastKernelScope`]). The counters are charged per product and per
/// update, as in the strict kernel; the two norms of the criterion are not
/// inner products of the orthogonalization and are not charged.
fn mgs_dgks_into(
    w: &mut [f64],
    basis: &[Vec<f64>],
    coefficients: &mut [f64],
    counters: &mut WorkCounters,
) -> CoreResult<()> {
    let before = dot_reassociated(w, w);
    for (j, vector) in basis.iter().enumerate() {
        let coefficient = dot_reassociated(vector, w);
        counters.orthogonalization_inner_products += 1;
        coefficients[j] = coefficient;
        axpy(-coefficient, vector, w, counters)?;
    }
    let after = dot_reassociated(w, w);
    // An unordered comparison (a norm that is not a number) also takes the
    // second pass.
    if after.partial_cmp(&(0.5 * before)) != Some(std::cmp::Ordering::Greater) {
        for (j, vector) in basis.iter().enumerate() {
            let coefficient = dot_reassociated(vector, w);
            counters.orthogonalization_inner_products += 1;
            coefficients[j] += coefficient;
            axpy(-coefficient, vector, w, counters)?;
        }
    }
    Ok(())
}

pub fn dot(x: &[f64], y: &[f64], counters: &mut WorkCounters) -> CoreResult<f64> {
    if x.len() != y.len() {
        return Err(CoreError::Dimension("dot-product shape mismatch".into()));
    }
    counters.orthogonalization_inner_products += 1;
    Ok(x.iter().zip(y).map(|(a, b)| a * b).sum())
}

pub fn axpy(alpha: f64, x: &[f64], y: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
    if x.len() != y.len() {
        return Err(CoreError::Dimension("axpy shape mismatch".into()));
    }
    for (yi, xi) in y.iter_mut().zip(x) {
        *yi += alpha * xi;
    }
    counters.orthogonalization_vector_updates += 1;
    Ok(())
}

pub fn scale(alpha: f64, x: &mut [f64]) {
    for v in x {
        *v *= alpha;
    }
}

pub fn linear_combination_into(
    columns: &[Vec<f64>],
    coeff: &[f64],
    out: &mut [f64],
) -> CoreResult<()> {
    if columns.len() != coeff.len() {
        return Err(CoreError::Dimension(
            "linear-combination column mismatch".into(),
        ));
    }
    let n = columns.first().map_or(out.len(), Vec::len);
    if out.len() != n || columns.iter().any(|column| column.len() != n) {
        return Err(CoreError::Dimension("ragged columns".into()));
    }
    out.fill(0.0);
    for (column, &coefficient) in columns.iter().zip(coeff) {
        for i in 0..n {
            out[i] += coefficient * column[i];
        }
    }
    Ok(())
}

pub fn two_pass_mgs_into(
    w: &mut [f64],
    basis: &[Vec<f64>],
    coefficients: &mut [f64],
    counters: &mut WorkCounters,
) -> CoreResult<()> {
    if coefficients.len() < basis.len() {
        return Err(CoreError::Dimension(
            "MGS coefficient scratch mismatch".into(),
        ));
    }
    if basis.is_empty() {
        return Ok(());
    }
    let n = w.len();
    if basis.iter().any(|vector| vector.len() != n) {
        return Err(CoreError::Dimension("MGS basis shape mismatch".into()));
    }
    if fast_kernels_enabled() {
        return mgs_dgks_into(w, basis, coefficients, counters);
    }
    coefficients[..basis.len()].fill(0.0);
    for _ in 0..2 {
        for (j, vector) in basis.iter().enumerate() {
            let coefficient = dot(vector, w, counters)?;
            coefficients[j] += coefficient;
            axpy(-coefficient, vector, w, counters)?;
        }
    }
    Ok(())
}

/// Two-pass Classical Gram–Schmidt orthogonalization (CGS2).
///
/// Computes `h1 = V^T w`, `w = w - V h1`, followed by `h2 = V^T w`, `w = w - V h2`.
/// Delivers level-2 BLAS gemv structure while matching MGS2 numerical orthogonality
/// and preserving identical WorkCounters (WP-08).
#[allow(dead_code)]
pub fn two_pass_cgs_into(
    w: &mut [f64],
    basis: &[Vec<f64>],
    coefficients: &mut [f64],
    counters: &mut WorkCounters,
) -> CoreResult<()> {
    if coefficients.len() < basis.len() {
        return Err(CoreError::Dimension(
            "CGS coefficient scratch mismatch".into(),
        ));
    }
    if basis.is_empty() {
        return Ok(());
    }
    let n = w.len();
    if basis.iter().any(|vector| vector.len() != n) {
        return Err(CoreError::Dimension("CGS basis shape mismatch".into()));
    }

    let j = basis.len();
    coefficients[..j].fill(0.0);

    // Pass 1: Project w onto basis
    for k in 0..j {
        let alpha = dot(&basis[k], w, counters)?;
        coefficients[k] += alpha;
    }
    for k in 0..j {
        axpy(-coefficients[k], &basis[k], w, counters)?;
    }

    // Pass 2: Re-orthogonalize w against basis
    for k in 0..j {
        let alpha = dot(&basis[k], w, counters)?;
        coefficients[k] += alpha;
        axpy(-alpha, &basis[k], w, counters)?;
    }

    Ok(())
}

pub fn two_pass_mgs(
    w: &mut [f64],
    basis: &[Vec<f64>],
    counters: &mut WorkCounters,
) -> CoreResult<Vec<f64>> {
    if basis.is_empty() {
        return Ok(Vec::new());
    }
    let n = w.len();
    if basis.iter().any(|v| v.len() != n) {
        return Err(CoreError::Dimension("MGS basis shape mismatch".into()));
    }
    let mut h = vec![0.0; basis.len()];
    for _ in 0..2 {
        for (j, v) in basis.iter().enumerate() {
            let a = dot(v, w, counters)?;
            h[j] += a;
            axpy(-a, v, w, counters)?;
        }
    }
    Ok(h)
}

pub fn normalize(v: &mut [f64]) -> CoreResult<f64> {
    let n = safe_l2(v);
    if !n.is_finite() {
        return Err(CoreError::NonFinite(
            "cannot normalize non-finite vector".into(),
        ));
    }
    if n > f64::MIN_POSITIVE {
        scale(1.0 / n, v);
    }
    Ok(n)
}

#[cfg(test)]
mod cgs2_tests {
    use super::*;

    #[test]
    fn test_two_pass_cgs_into_orthogonality_and_counter_parity() {
        let mut counters_mgs = WorkCounters::default();
        let mut counters_cgs = WorkCounters::default();

        let v1 = vec![1.0, 0.0, 0.0, 0.0];
        let v2 = vec![0.0, 1.0, 0.0, 0.0];
        let basis = vec![v1, v2];

        let mut w_mgs = vec![1.0, 2.0, 3.0, 4.0];
        let mut w_cgs = w_mgs.clone();
        let mut coeff_mgs = [0.0; 2];
        let mut coeff_cgs = [0.0; 2];

        two_pass_mgs_into(&mut w_mgs, &basis, &mut coeff_mgs, &mut counters_mgs).unwrap();
        two_pass_cgs_into(&mut w_cgs, &basis, &mut coeff_cgs, &mut counters_cgs).unwrap();

        // Check work counter parity
        assert_eq!(
            counters_mgs.orthogonalization_inner_products,
            counters_cgs.orthogonalization_inner_products
        );
        assert_eq!(
            counters_mgs.orthogonalization_vector_updates,
            counters_cgs.orthogonalization_vector_updates
        );
        assert_eq!(counters_cgs.orthogonalization_inner_products, 4); // 2 passes * 2 vectors
        assert_eq!(counters_cgs.orthogonalization_vector_updates, 4);

        // Check numerical orthogonality: V^T w < 1e-15
        for v in &basis {
            let mut c = WorkCounters::default();
            assert!(dot(v, &w_cgs, &mut c).unwrap().abs() < 1e-15);
        }
    }
}

#[cfg(test)]
mod fast_kernel_tests {
    use super::*;

    fn basis(n: usize, k: usize) -> Vec<Vec<f64>> {
        // Orthonormalize k deterministic vectors with the strict kernel.
        let mut out: Vec<Vec<f64>> = Vec::new();
        let mut counters = WorkCounters::default();
        for j in 0..k {
            let mut v: Vec<f64> = (0..n)
                .map(|i| ((i * (j + 3) + 7 * j + 1) as f64 * 0.37).sin() + 0.01 * j as f64)
                .collect();
            let mut h = vec![0.0; out.len()];
            two_pass_mgs_into(&mut v, &out, &mut h, &mut counters).expect("mgs");
            let norm = safe_l2(&v);
            v.iter_mut().for_each(|x| *x /= norm);
            out.push(v);
        }
        out
    }

    #[test]
    fn scope_is_off_by_default_nests_and_restores() {
        assert!(!fast_kernels_enabled());
        {
            let _outer = FastKernelScope::enter();
            assert!(fast_kernels_enabled());
            {
                let _inner = FastKernelScope::enter();
                assert!(fast_kernels_enabled());
            }
            assert!(
                fast_kernels_enabled(),
                "the inner scope restores the outer state"
            );
        }
        assert!(!fast_kernels_enabled());
        // Another thread does not see this thread's scope.
        let _scope = FastKernelScope::enter();
        assert!(
            !std::thread::spawn(fast_kernels_enabled)
                .join()
                .expect("thread")
        );
    }

    #[test]
    fn default_kernel_is_the_strict_two_pass_loop_bit_for_bit() {
        let (n, k) = (203, 9);
        let v = basis(n, k);
        let w0: Vec<f64> = (0..n)
            .map(|i| (i as f64 * 0.11).cos() + 2.0 * v[3][i])
            .collect();
        let (mut a, mut b) = (w0.clone(), w0.clone());
        let (mut ha, mut hb) = (vec![0.0; k], vec![0.0; k]);
        let mut counters = WorkCounters::default();
        two_pass_mgs_into(&mut a, &v, &mut ha, &mut counters).expect("kernel");
        for _ in 0..2 {
            for (j, vector) in v.iter().enumerate() {
                let c: f64 = vector.iter().zip(&b).map(|(x, y)| x * y).sum();
                hb[j] += c;
                for (y, x) in b.iter_mut().zip(vector) {
                    *y += -c * x;
                }
            }
        }
        assert_eq!(a, b);
        assert_eq!(ha, hb);
        assert_eq!(column_norm(&a), safe_l2(&a));
        assert_eq!(counters.orthogonalization_inner_products, 2 * k as u64);
    }

    #[test]
    fn fast_kernel_orthogonalizes_and_matches_the_strict_one_to_rounding() {
        let (n, k) = (1031, 12);
        let v = basis(n, k);
        // A column with heavy cancellation (most of it lies in the basis) and
        // one that is nearly orthogonal already: both DGKS branches.
        let heavy: Vec<f64> = (0..n)
            .map(|i| 1.0e3 * (v[0][i] + v[5][i] - v[11][i]) + (i as f64 * 0.013).sin())
            .collect();
        let light: Vec<f64> = (0..n).map(|i| (i as f64 * 0.0171).cos()).collect();
        for (w0, expect_second_pass) in [(heavy, true), (light, false)] {
            let (mut strict, mut fast) = (w0.clone(), w0.clone());
            let (mut hs, mut hf) = (vec![0.0; k], vec![0.0; k]);
            let (mut cs, mut cf) = (WorkCounters::default(), WorkCounters::default());
            two_pass_mgs_into(&mut strict, &v, &mut hs, &mut cs).expect("strict");
            {
                let _scope = FastKernelScope::enter();
                two_pass_mgs_into(&mut fast, &v, &mut hf, &mut cf).expect("fast");
                let norm = column_norm(&fast);
                assert!((norm - safe_l2(&fast)).abs() <= 1.0e-13 * norm);
            }
            let scale = safe_l2(&w0);
            for j in 0..k {
                assert!((hs[j] - hf[j]).abs() <= 1.0e-12 * scale, "coefficient {j}");
                let residual: f64 = v[j].iter().zip(&fast).map(|(a, b)| a * b).sum();
                assert!(
                    residual.abs() <= 1.0e-12 * scale,
                    "orthogonality {j}: {residual:e}"
                );
            }
            for (a, b) in strict.iter().zip(&fast) {
                assert!((a - b).abs() <= 1.0e-12 * scale);
            }
            let passes = cf.orthogonalization_inner_products / k as u64;
            assert_eq!(passes, if expect_second_pass { 2 } else { 1 });
        }
    }

    #[test]
    fn column_norm_falls_back_outside_the_safe_range() {
        let _scope = FastKernelScope::enter();
        let huge = vec![1.0e200; 16];
        let tiny = vec![1.0e-200; 16];
        assert_eq!(column_norm(&huge), safe_l2(&huge));
        assert_eq!(column_norm(&tiny), safe_l2(&tiny));
        assert!(column_norm(&huge).is_finite() && column_norm(&tiny) > 0.0);
        assert_eq!(column_norm(&[0.0; 5]), 0.0);
        assert!(column_norm(&[f64::NAN, 1.0]).is_nan());
    }
}
