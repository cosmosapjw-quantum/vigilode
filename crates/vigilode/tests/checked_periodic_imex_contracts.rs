use rodas5p_core::{WorkCounters, sparse_direct::SparseLuPath};
use rodas5p_integrators::{ImexStiffLinear, SparseDirectImexLinear, SparseLinearPart};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::BTreeMap;
use vigilode::{SeparableImexLinear, spatial::SpatialRows};

thread_local! {
    static COUNT: Cell<bool> = const { Cell::new(false) };
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
}
struct Audit;
unsafe impl GlobalAlloc for Audit {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        COUNT.with(|on| {
            if on.get() {
                ALLOCS.with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        COUNT.with(|on| {
            if on.get() {
                ALLOCS.with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        COUNT.with(|on| {
            if on.get() {
                ALLOCS.with(|x| x.set(x.get() + 1));
            }
        });
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOCATOR: Audit = Audit;
fn lp(cells: &[usize], rates: &[f64]) -> SparseLinearPart {
    let n: usize = cells.iter().product();
    let mut cp = vec![0];
    let mut ri = vec![];
    let mut va = vec![];
    for j in 0..n {
        let mut row = BTreeMap::new();
        let mut stride = 1;
        let mut diag = 0.;
        for (&m, &r) in cells.iter().zip(rates) {
            let x = (j / stride) % m;
            let start = j - x * stride;
            for k in [(x + m - 1) % m, (x + 1) % m] {
                *row.entry(start + k * stride).or_insert(0.) += r;
                diag -= r;
            }
            stride *= m;
        }
        row.insert(j, diag);
        for (i, v) in row {
            ri.push(i);
            va.push(v);
        }
        cp.push(ri.len());
    }
    SparseLinearPart::new(n, n, cp, ri, va).unwrap()
}
fn checked(a: &SparseLinearPart, cells: &[usize], rates: &[f64]) -> SeparableImexLinear {
    SeparableImexLinear::from_checked_sparse_periodic_diffusion(
        a,
        cells,
        rates,
        SpatialRows::Serial,
    )
    .unwrap()
}
fn norm(x: &[f64]) -> f64 {
    x.iter().map(|x| x * x).sum::<f64>().sqrt()
}
#[test]
fn all_dimensions_match_original_csc_residual_and_sparse_lu() {
    let cases: Vec<(Vec<usize>, Vec<f64>)> = vec![
        (vec![2], vec![0.125]),
        (vec![5], vec![0.1]),
        (vec![2, 3], vec![0.125, 0.25]),
        (vec![5, 3], vec![0.125, 0.5]),
        (vec![4, 3, 2], vec![0.125, 0.25, 0.5]),
        (vec![36, 28], vec![32.4, 19.6]),
    ];
    for (cells, rates) in cases {
        let a = lp(&cells, &rates);
        let n = a.nrows;
        let mut fft = checked(&a, &cells, &rates);
        let mut direct = SparseDirectImexLinear::new(&a, SparseLuPath::FlopThreshold).unwrap();
        let rhs: Vec<f64> = (0..n)
            .map(|i| (0.7 * (i + 1) as f64).sin() + 0.2 * (0.31 * i as f64).cos())
            .collect();
        let mut out = vec![0.; n];
        let mut reference = vec![0.; n];
        let mut lout = vec![0.; n];
        let mut err = vec![0.; n];
        let mut c = WorkCounters::default();
        let mut dc = WorkCounters::default();
        for shift in [0., 1e-6, 0.2, 10.] {
            fft.prepare_shifted(0., shift, &mut c).unwrap();
            direct.prepare_shifted(0., shift, &mut dc).unwrap();
            fft.solve_shifted_into(&rhs, &mut out, 1e-12, &mut c)
                .unwrap();
            direct
                .solve_shifted_into(&rhs, &mut reference, 1e-12, &mut dc)
                .unwrap();
            a.matvec(&out, &mut lout).unwrap();
            for i in 0..n {
                err[i] = rhs[i] - (out[i] - shift * lout[i]);
            }
            assert!(
                norm(&err) / norm(&rhs) < 2e-11,
                "residual {cells:?}, shift={shift}"
            );
            for i in 0..n {
                err[i] = out[i] - reference[i];
            }
            assert!(
                norm(&err) / norm(&rhs) < 2e-11,
                "LU parity {cells:?}, shift={shift}"
            );
            if shift == 0. {
                assert_eq!(out, rhs);
            }
            let mass_error = (out.iter().sum::<f64>() - rhs.iter().sum::<f64>()).abs();
            assert!(mass_error < 2e-10 * norm(&rhs), "mass {cells:?}");
        }
    }
}
#[test]
fn rejects_one_ulp_coefficient_drift() {
    let mut a = lp(&[5, 3], &[0.125, 0.5]);
    let k = a.values.iter().position(|x| *x > 0.).unwrap();
    a.values[k] = f64::from_bits(a.values[k].to_bits() + 1);
    assert!(
        SeparableImexLinear::from_checked_sparse_periodic_diffusion(
            &a,
            &[5, 3],
            &[0.125, 0.5],
            SpatialRows::Serial
        )
        .is_err()
    );
}
#[test]
fn rejects_wrong_layout() {
    let a = lp(&[5, 3], &[0.125, 0.5]);
    assert!(
        SeparableImexLinear::from_checked_sparse_periodic_diffusion(
            &a,
            &[3, 5],
            &[0.125, 0.5],
            SpatialRows::Serial
        )
        .is_err()
    );
}
#[test]
fn rejects_off_stencil_nonzero_and_missing_neighbor() {
    let mut a = lp(&[5, 3], &[0.125, 0.5]);
    let k = a.col_ptr[0] + 1;
    a.row_idx[k] = 2;
    assert!(a.validate().is_ok());
    assert!(
        SeparableImexLinear::from_checked_sparse_periodic_diffusion(
            &a,
            &[5, 3],
            &[0.125, 0.5],
            SpatialRows::Serial
        )
        .is_err()
    );
}
#[test]
fn refuses_rounded_diagonal_that_changes_constant_mode() {
    let a = lp(&[5, 3], &[0.1, 0.2]);
    assert!(
        SeparableImexLinear::from_checked_sparse_periodic_diffusion(
            &a,
            &[5, 3],
            &[0.1, 0.2],
            SpatialRows::Serial
        )
        .is_err()
    );
}
#[test]
fn refuses_malformed_or_unsupported_declarations() {
    let a = lp(&[5], &[0.125]);
    for (cells, rates) in [
        (vec![], vec![]),
        (vec![5], vec![]),
        (vec![1, 5], vec![0.125, 0.]),
        (vec![5], vec![-0.125]),
        (vec![5], vec![f64::NAN]),
        (vec![5], vec![f64::INFINITY]),
        (vec![2, 2, 2, 2], vec![0.125; 4]),
        (vec![usize::MAX, 2], vec![0.125, 0.25]),
    ] {
        assert!(
            SeparableImexLinear::from_checked_sparse_periodic_diffusion(
                &a,
                &cells,
                &rates,
                SpatialRows::Serial
            )
            .is_err()
        );
    }
    let mut bad = a.clone();
    bad.col_ptr[1] = usize::MAX;
    assert!(
        SeparableImexLinear::from_checked_sparse_periodic_diffusion(
            &bad,
            &[5],
            &[0.125],
            SpatialRows::Serial
        )
        .is_err()
    );
}
#[test]
fn omitted_and_explicit_zero_entries_have_same_semantics() {
    let a = lp(&[5, 3], &[0., 0.]);
    let _ = checked(&a, &[5, 3], &[0., 0.]);
    let b = SparseLinearPart::new(15, 15, vec![0; 16], vec![], vec![]).unwrap();
    let mut fft = checked(&b, &[5, 3], &[0., 0.]);
    let mut c = WorkCounters::default();
    let rhs = vec![1.; 15];
    let mut out = vec![0.; 15];
    fft.prepare_shifted(0., 0.1, &mut c).unwrap();
    fft.solve_shifted_into(&rhs, &mut out, 1e-12, &mut c)
        .unwrap();
    assert!(out.iter().all(|x| (*x - 1.).abs() < 2e-14));
}
#[test]
fn unchanged_shift_reuses_preparation_and_changed_shift_refreshes() {
    let a = lp(&[5, 3], &[0.125, 0.5]);
    let mut fft = checked(&a, &[5, 3], &[0.125, 0.5]);
    let mut c = WorkCounters::default();
    for shift in [0.1, 0.1, 0.2, 0.2, 0., 0.] {
        fft.prepare_shifted(0., shift, &mut c).unwrap();
    }
    assert_eq!(c.direct_factorizations, 3);
    assert!(fft.prepare_shifted(0., -1., &mut c).is_err());
    assert!(fft.prepare_shifted(0., f64::NAN, &mut c).is_err());
}
#[test]
fn backend_hot_loop_has_no_rust_heap_requests() {
    let a = lp(&[36, 28], &[32.4, 19.6]);
    let mut fft = checked(&a, &[36, 28], &[32.4, 19.6]);
    let mut c = WorkCounters::default();
    let rhs = vec![1.; 1008];
    let mut out = vec![0.; 1008];
    ALLOCS.with(|n| n.set(0));
    COUNT.with(|x| x.set(true));
    for shift in [0., 1e-6, 0.1, 0.1, 0.2, 10.] {
        fft.apply_l(0., &rhs, &mut out, &mut c).unwrap();
        fft.prepare_shifted(0., shift, &mut c).unwrap();
        fft.solve_shifted_into(&rhs, &mut out, 1e-12, &mut c)
            .unwrap();
    }
    COUNT.with(|x| x.set(false));
    assert_eq!(ALLOCS.with(|x| x.get()), 0);
}
