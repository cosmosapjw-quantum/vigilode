use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

use rodas5p_core::{CoreError, CoreResult, WorkCounters, safe_l2};

const MAX_PAR_CHUNKS: usize = 32;
const STACK_DOT_CAP: usize = 8 * 64;

/// Safe parallel chunk runner over a shared slice: invokes
/// `body(chunk_idx, row_offset, sub_slice)` once per disjoint chunk (`chunk_idx < chunks`).
pub type ParallelChunkRefFn = fn(&[f64], usize, &(dyn Fn(usize, usize, &[f64]) + Sync));

/// Safe parallel chunk runner over a mutable slice: invokes
/// `body(chunk_idx, row_offset, sub_slice)` once per disjoint chunk (`chunk_idx < chunks`).
pub type ParallelChunkMutFn = fn(&mut [f64], usize, &(dyn Fn(usize, usize, &mut [f64]) + Sync));

#[derive(Clone, Copy)]
struct ParallelKernelConfig {
    threads: usize,
    min_dim: usize,
    run_ref: ParallelChunkRefFn,
    run_mut: ParallelChunkMutFn,
}

fn std_chunk_ref(slice: &[f64], chunks: usize, body: &(dyn Fn(usize, usize, &[f64]) + Sync)) {
    let n = slice.len();
    let t = chunks.clamp(1, MAX_PAR_CHUNKS).min(n.max(1));
    if t <= 1 || n == 0 {
        body(0, 0, slice);
        return;
    }
    let chunk_len = n.div_ceil(t);
    std::thread::scope(|s| {
        for (idx, part) in slice.chunks(chunk_len).enumerate() {
            let offset = idx * chunk_len;
            s.spawn(move || body(idx, offset, part));
        }
    });
}

fn std_chunk_mut(
    slice: &mut [f64],
    chunks: usize,
    body: &(dyn Fn(usize, usize, &mut [f64]) + Sync),
) {
    let n = slice.len();
    let t = chunks.clamp(1, MAX_PAR_CHUNKS).min(n.max(1));
    if t <= 1 || n == 0 {
        body(0, 0, slice);
        return;
    }
    let chunk_len = n.div_ceil(t);
    std::thread::scope(|s| {
        for (idx, part) in slice.chunks_mut(chunk_len).enumerate() {
            let offset = idx * chunk_len;
            s.spawn(move || body(idx, offset, part));
        }
    });
}

thread_local! {
    /// Whether the reassociated kernels are active on this thread
    /// ([`FastKernelScope`]). Off by default: every solver then runs the
    /// strict-order kernels below, bit for bit as before the switch existed.
    static FAST_KERNELS: Cell<bool> = const { Cell::new(false) };

    /// Optional thread-local parallel Krylov kernel configuration
    /// ([`ParallelKernelScope`], RL-N13). Off by default (`None`).
    static PARALLEL_KERNELS: Cell<Option<ParallelKernelConfig>> = const { Cell::new(None) };
}

/// Scoped opt-in to width-parallel Krylov vector kernels on the current thread
/// (RL-N13). Off by default: when inactive, every kernel executes bit-for-bit
/// identically to the serial path.
#[must_use = "parallel Krylov kernels are active only while the scope lives"]
pub struct ParallelKernelScope {
    previous: Option<ParallelKernelConfig>,
}

impl ParallelKernelScope {
    /// Activate parallel Krylov kernels using `std::thread::scope` for vectors of
    /// length `>= min_dim` across `threads` chunks.
    pub fn enter(threads: usize, min_dim: usize) -> Self {
        Self::enter_with_runners(threads, min_dim, std_chunk_ref, std_chunk_mut)
    }

    /// Activate parallel Krylov kernels using caller-supplied chunk runners
    /// (for example, zero-spawn recursive `rayon::join` on a warm thread pool).
    pub fn enter_with_runners(
        threads: usize,
        min_dim: usize,
        run_ref: ParallelChunkRefFn,
        run_mut: ParallelChunkMutFn,
    ) -> Self {
        let cfg = if threads >= 2 {
            Some(ParallelKernelConfig {
                threads: threads.min(MAX_PAR_CHUNKS),
                min_dim: min_dim.max(1),
                run_ref,
                run_mut,
            })
        } else {
            None
        };
        Self {
            previous: PARALLEL_KERNELS.with(|slot| slot.replace(cfg)),
        }
    }
}

impl Drop for ParallelKernelScope {
    fn drop(&mut self) {
        PARALLEL_KERNELS.with(|slot| slot.set(self.previous));
    }
}

/// Whether a [`ParallelKernelScope`] is active on this thread.
pub fn parallel_kernels_enabled() -> bool {
    PARALLEL_KERNELS.with(|slot| slot.get().is_some())
}

fn active_parallel_config(n: usize) -> Option<ParallelKernelConfig> {
    PARALLEL_KERNELS.with(|slot| {
        slot.get()
            .filter(|cfg| cfg.threads >= 2 && n >= cfg.min_dim)
    })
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
    if let Some(cfg) = active_parallel_config(w.len()) {
        let partials = [const { AtomicU64::new(0) }; MAX_PAR_CHUNKS];
        (cfg.run_ref)(w, cfg.threads, &|cid, _off, part| {
            let s = dot_reassociated(part, part);
            partials[cid].store(s.to_bits(), AtomicOrdering::Relaxed);
        });
        let mut squares = 0.0_f64;
        for slot in &partials[..cfg.threads] {
            squares += f64::from_bits(slot.load(AtomicOrdering::Relaxed));
        }
        if (1.0e-280..=1.0e280).contains(&squares) {
            return squares.sqrt();
        }
        return safe_l2(w);
    }
    if fast_kernels_enabled() {
        let squares = dot_reassociated(w, w);
        if (1.0e-280..=1.0e280).contains(&squares) {
            return squares.sqrt();
        }
    }
    safe_l2(w)
}

/// Parallel CGS-DGKS orthogonalization with 2 barriers per pass (RL-N13).
fn cgs_dgks_parallel_into(
    w: &mut [f64],
    basis: &[Vec<f64>],
    coefficients: &mut [f64],
    counters: &mut WorkCounters,
    cfg: ParallelKernelConfig,
) -> CoreResult<()> {
    let k = basis.len();
    let t = cfg.threads;
    coefficients[..k].fill(0.0);

    let stack_dots = [const { AtomicU64::new(0) }; STACK_DOT_CAP];
    let heap_dots: Vec<AtomicU64> = if t * k > STACK_DOT_CAP {
        (0..(t * k)).map(|_| AtomicU64::new(0)).collect()
    } else {
        Vec::new()
    };
    let dots: &[AtomicU64] = if heap_dots.is_empty() {
        &stack_dots[..(t * k)]
    } else {
        &heap_dots
    };
    let norms = [const { AtomicU64::new(0) }; MAX_PAR_CHUNKS];
    let mut h_stack = [0.0_f64; 64];
    let mut h_heap = if k > 64 { vec![0.0_f64; k] } else { Vec::new() };
    let h_pass: &mut [f64] = if h_heap.is_empty() {
        &mut h_stack[..k]
    } else {
        &mut h_heap
    };

    // Pass 1 Barrier 1: ||w||^2 and all k projections V_j^T w in one pass over w.
    (cfg.run_ref)(w, t, &|cid, off, w_part| {
        let end = off + w_part.len();
        norms[cid].store(
            dot_reassociated(w_part, w_part).to_bits(),
            AtomicOrdering::Relaxed,
        );
        let base = cid * k;
        for (j, col) in basis.iter().enumerate() {
            let d = dot_reassociated(&col[off..end], w_part);
            dots[base + j].store(d.to_bits(), AtomicOrdering::Relaxed);
        }
    });
    let mut before = 0.0_f64;
    for slot in &norms[..t] {
        before += f64::from_bits(slot.load(AtomicOrdering::Relaxed));
    }
    for j in 0..k {
        let mut s = 0.0_f64;
        for cid in 0..t {
            s += f64::from_bits(dots[cid * k + j].load(AtomicOrdering::Relaxed));
        }
        h_pass[j] = s;
        coefficients[j] = s;
    }
    counters.orthogonalization_inner_products += k as u64;

    // Pass 1 Barrier 2: fused w -= sum_j h_j V_j and post-norm squared.
    for slot in &norms[..t] {
        slot.store(0, AtomicOrdering::Relaxed);
    }
    (cfg.run_mut)(w, t, &|cid, off, w_part| {
        let end = off + w_part.len();
        for (j, col) in basis.iter().enumerate() {
            let neg_h = -h_pass[j];
            for (wi, &vi) in w_part.iter_mut().zip(&col[off..end]) {
                *wi += neg_h * vi;
            }
        }
        norms[cid].store(
            dot_reassociated(w_part, w_part).to_bits(),
            AtomicOrdering::Relaxed,
        );
    });
    counters.orthogonalization_vector_updates += k as u64;

    let mut after = 0.0_f64;
    for slot in &norms[..t] {
        after += f64::from_bits(slot.load(AtomicOrdering::Relaxed));
    }

    // DGKS criterion: run re-orthogonalization pass iff after <= 0.5 * before (or NaN).
    if after.partial_cmp(&(0.5 * before)) != Some(std::cmp::Ordering::Greater) {
        for slot in dots {
            slot.store(0, AtomicOrdering::Relaxed);
        }
        (cfg.run_ref)(w, t, &|cid, off, w_part| {
            let end = off + w_part.len();
            let base = cid * k;
            for (j, col) in basis.iter().enumerate() {
                let d = dot_reassociated(&col[off..end], w_part);
                dots[base + j].store(d.to_bits(), AtomicOrdering::Relaxed);
            }
        });
        for j in 0..k {
            let mut s = 0.0_f64;
            for cid in 0..t {
                s += f64::from_bits(dots[cid * k + j].load(AtomicOrdering::Relaxed));
            }
            h_pass[j] = s;
            coefficients[j] += s;
        }
        counters.orthogonalization_inner_products += k as u64;

        (cfg.run_mut)(w, t, &|_cid, off, w_part| {
            let end = off + w_part.len();
            for (j, col) in basis.iter().enumerate() {
                let neg_h = -h_pass[j];
                for (wi, &vi) in w_part.iter_mut().zip(&col[off..end]) {
                    *wi += neg_h * vi;
                }
            }
        });
        counters.orthogonalization_vector_updates += k as u64;
    }

    Ok(())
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
    if let Some(cfg) = active_parallel_config(n)
        && columns.len() >= 2
    {
        (cfg.run_mut)(out, cfg.threads, &|_cid, off, out_part| {
            let end = off + out_part.len();
            out_part.fill(0.0);
            for (column, &coefficient) in columns.iter().zip(coeff) {
                for (oi, &ci) in out_part.iter_mut().zip(&column[off..end]) {
                    *oi += coefficient * ci;
                }
            }
        });
        return Ok(());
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
    if let Some(cfg) = active_parallel_config(n) {
        return cgs_dgks_parallel_into(w, basis, coefficients, counters, cfg);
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
