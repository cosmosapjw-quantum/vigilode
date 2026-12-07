use rodas5p_core::{WorkCounters, safe_l2};
use rodas5p_krylov::{
    FastKernelScope, ParallelKernelScope, fast_kernels_enabled, linear_combination_into,
    parallel_kernels_enabled, two_pass_mgs_into,
};

fn build_orthonormal_basis(n: usize, k: usize) -> Vec<Vec<f64>> {
    let mut out: Vec<Vec<f64>> = Vec::new();
    let mut counters = WorkCounters::default();
    for j in 0..k {
        let mut v: Vec<f64> = (0..n)
            .map(|i| ((i * (j + 5) + 13 * j + 3) as f64 * 0.29).sin() + 0.02 * (j as f64))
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
fn rl_n13_parallel_scope_off_by_default_nests_and_bit_identical() {
    assert!(!parallel_kernels_enabled());
    assert!(!fast_kernels_enabled());

    let (n, k) = (2048, 12);
    let basis = build_orthonormal_basis(n, k);
    let w0: Vec<f64> = (0..n)
        .map(|i| (i as f64 * 0.17).cos() + 3.0 * basis[2][i] - 1.5 * basis[7][i])
        .collect();

    let (mut w_a, mut w_b) = (w0.clone(), w0.clone());
    let (mut h_a, mut h_b) = (vec![0.0; k], vec![0.0; k]);
    let (mut c_a, mut c_b) = (WorkCounters::default(), WorkCounters::default());
    two_pass_mgs_into(&mut w_a, &basis, &mut h_a, &mut c_a).unwrap();
    {
        let _outer = ParallelKernelScope::enter(6, 1024);
        assert!(parallel_kernels_enabled());
        {
            let _inner = ParallelKernelScope::enter(2, 512);
            assert!(parallel_kernels_enabled());
        }
        assert!(parallel_kernels_enabled());
    }
    assert!(!parallel_kernels_enabled());
    two_pass_mgs_into(&mut w_b, &basis, &mut h_b, &mut c_b).unwrap();

    assert_eq!(w_a, w_b);
    assert_eq!(h_a, h_b);
    assert_eq!(
        c_a.orthogonalization_inner_products,
        c_b.orthogonalization_inner_products
    );
    assert_eq!(
        c_a.orthogonalization_vector_updates,
        c_b.orthogonalization_vector_updates
    );
}

#[test]
fn rl_n13_parallel_6t_matches_fast_1t_to_rounding_and_counters() {
    let (n, k) = (4096, 18);
    let basis = build_orthonormal_basis(n, k);

    let heavy: Vec<f64> = (0..n)
        .map(|i| 1.0e3 * (basis[0][i] + basis[6][i] - basis[15][i]) + (i as f64 * 0.013).sin())
        .collect();
    let light: Vec<f64> = (0..n).map(|i| (i as f64 * 0.0171).cos()).collect();

    for w0 in [heavy, light] {
        let scale = safe_l2(&w0);
        let (mut w_1t, mut w_6t) = (w0.clone(), w0.clone());
        let (mut h_1t, mut h_6t) = (vec![0.0; k], vec![0.0; k]);
        let (mut c_1t, mut c_6t) = (WorkCounters::default(), WorkCounters::default());

        {
            let _fast = FastKernelScope::enter();
            two_pass_mgs_into(&mut w_1t, &basis, &mut h_1t, &mut c_1t).unwrap();
        }
        {
            let _fast = FastKernelScope::enter();
            let _par = ParallelKernelScope::enter(6, 1024);
            two_pass_mgs_into(&mut w_6t, &basis, &mut h_6t, &mut c_6t).unwrap();
        }

        assert_eq!(
            c_1t.orthogonalization_inner_products,
            c_6t.orthogonalization_inner_products
        );
        assert_eq!(
            c_1t.orthogonalization_vector_updates,
            c_6t.orthogonalization_vector_updates
        );

        for j in 0..k {
            assert!(
                (h_1t[j] - h_6t[j]).abs() <= 1.0e-12 * scale,
                "coeff {j} mismatch"
            );
            let orth: f64 = basis[j].iter().zip(&w_6t).map(|(a, b)| a * b).sum();
            assert!(orth.abs() <= 1.0e-12 * scale, "orthogonality {j}: {orth:e}");
        }
        let diff_sq: f64 = w_1t.iter().zip(&w_6t).map(|(a, b)| (a - b) * (a - b)).sum();
        assert!(
            diff_sq.sqrt() <= 1.0e-12 * scale,
            "vector parity error: {:e}",
            diff_sq.sqrt() / scale
        );
    }

    // Parallel linear_combination_into parity check.
    let coeffs: Vec<f64> = (0..k).map(|j| ((j + 1) as f64 * 0.41).sin()).collect();
    let (mut out_1t, mut out_6t) = (vec![0.0; n], vec![0.0; n]);
    linear_combination_into(&basis, &coeffs, &mut out_1t).unwrap();
    {
        let _par = ParallelKernelScope::enter(6, 1024);
        linear_combination_into(&basis, &coeffs, &mut out_6t).unwrap();
    }
    let scale = safe_l2(&out_1t).max(1.0);
    let max_diff = out_1t
        .iter()
        .zip(&out_6t)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(max_diff <= 1.0e-13 * scale, "lincomb diff {max_diff:e}");
}
