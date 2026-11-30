//! Contracts of `rodas5p_core::resolvent_transport` (research run
//! `research/unified_combination_referee_20261201`, theory T1 to T3).
//!
//! Every matrix below has `J + J^T <= 0` by construction, the hypothesis of the
//! contraction statements. Tolerances next to a bound are rounding allowances of the
//! reference solves (condition numbers up to about 1e6), not slack in the bound.

use rodas5p_core::resolvent_transport::{
    CayleyTransport, complex_shift_contraction, optimal_real_stored_shift,
};
use rodas5p_core::{CoreError, DenseMatrix, LuFactorization};

/// Deterministic values in `[-1, 1)`.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1_u64 << 52) as f64 - 1.0
    }
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    /// Symmetric: a stiff 1D diffusion stencil.
    Diffusion,
    /// Normal with a spectrum next to the imaginary axis: skew part plus damping.
    Rotation,
    /// Strongly nonnormal: a large strictly upper part, shifted by a Gershgorin bound of
    /// its symmetric part.
    Nonnormal,
}

fn dissipative(n: usize, kind: Kind, seed: u64) -> DenseMatrix {
    let mut rng = Lcg(seed);
    let mut j = DenseMatrix::zeros(n, n);
    match kind {
        Kind::Diffusion => {
            let c = 1.0e4;
            for i in 0..n {
                j[(i, i)] = -2.0 * c;
                if i + 1 < n {
                    j[(i, i + 1)] = c;
                    j[(i + 1, i)] = c;
                }
            }
        }
        Kind::Rotation => {
            for i in 0..n {
                for k in (i + 1)..n {
                    let v = 50.0 * rng.next();
                    j[(i, k)] = v;
                    j[(k, i)] = -v;
                }
                j[(i, i)] = -2.5 * (1.0 + rng.next());
            }
        }
        Kind::Nonnormal => {
            for i in 0..n {
                for k in 0..n {
                    j[(i, k)] = 20.0 * rng.next() + if k > i { 200.0 * rng.next() } else { 0.0 };
                }
            }
            // lambda_max((J + J^T)/2) <= max_i sum_k |(J + J^T)_ik| / 2.
            let mut bound = 0.0_f64;
            for i in 0..n {
                let row: f64 = (0..n).map(|k| 0.5 * (j[(i, k)] + j[(k, i)]).abs()).sum();
                bound = bound.max(row);
            }
            for i in 0..n {
                j[(i, i)] -= bound;
            }
        }
    }
    j
}

/// `z I - J`.
fn shifted(j: &DenseMatrix, z: f64) -> DenseMatrix {
    let n = j.nrows();
    let mut w = j.scale(-1.0);
    for i in 0..n {
        w[(i, i)] += z;
    }
    w
}

fn norm2(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y) * (x - y))
        .sum::<f64>()
        .sqrt()
}

fn rhs(n: usize, seed: u64) -> Vec<f64> {
    let mut rng = Lcg(seed);
    (0..n).map(|_| rng.next()).collect()
}

#[test]
fn parameters_follow_the_formulas() {
    let t = CayleyTransport::new(3.0, 1.0).expect("positive shifts");
    assert_eq!(t.omega(), 0.5);
    assert_eq!(t.kappa(), 0.5);
    assert_eq!(t.contraction(), 0.5);
    assert_eq!(t.stored_shift(), 1.0);
    assert!(!t.is_identity());

    // z = 1/(h gamma): omega = 2 h/(h + h_p), kappa = (h_p - h)/(h_p + h).
    let (h, h_p, gamma) = (0.03, 0.05, 0.211_937_563_194_290_14);
    let s = CayleyTransport::from_steps(h, h_p, gamma).expect("positive steps");
    let z = CayleyTransport::new(1.0 / (h * gamma), 1.0 / (h_p * gamma)).expect("positive shifts");
    assert!((s.omega() - z.omega()).abs() <= 4.0 * f64::EPSILON);
    assert!((s.kappa() - z.kappa()).abs() <= 4.0 * f64::EPSILON);
    assert_eq!(s.stored_shift(), z.stored_shift());
    assert!((s.omega() - 2.0 * h / (h + h_p)).abs() <= 2.0 * f64::EPSILON);
    assert!((s.kappa() - (h_p - h) / (h_p + h)).abs() <= 2.0 * f64::EPSILON);

    let same = CayleyTransport::from_steps(0.25, 0.25, gamma).expect("positive steps");
    assert!(same.is_identity());
    assert_eq!(same.omega(), 1.0);

    for (a, b) in [
        (0.0, 1.0),
        (1.0, -1.0),
        (f64::NAN, 1.0),
        (1.0, f64::INFINITY),
    ] {
        assert!(matches!(
            CayleyTransport::new(a, b),
            Err(CoreError::InvalidInput(_))
        ));
    }
    assert!(matches!(
        CayleyTransport::from_steps(1.0, 1.0, 0.0),
        Err(CoreError::InvalidInput(_))
    ));
}

#[test]
fn transport_reproduces_the_direct_solve_within_the_bound() {
    let n = 24;
    let mut checked = 0;
    for (kind, seed) in [
        (Kind::Diffusion, 11),
        (Kind::Rotation, 12),
        (Kind::Nonnormal, 13),
    ] {
        let j = dissipative(n, kind, seed);
        for z_p in [0.05, 1.0, 400.0] {
            let stored = LuFactorization::new(&shifted(&j, z_p)).expect("stored factor");
            for ratio in [0.4, 0.8, 1.25, 2.5] {
                // ratio = h / h_p = z_p / z
                let z = z_p / ratio;
                let transport = CayleyTransport::new(z, z_p).expect("positive shifts");
                let b = rhs(n, 1000 + seed);
                let direct = LuFactorization::new(&shifted(&j, z))
                    .expect("direct factor")
                    .solve(&b)
                    .expect("direct solve");
                let scale = norm2(&direct);
                let mut term = vec![0.0; n];
                let mut work = vec![0.0; n];
                for m in 0..=8 {
                    let mut x = b.clone();
                    let applications = transport
                        .apply(m, &mut x, &mut term, &mut work, |v| {
                            stored.solve_in_place(v)
                        })
                        .expect("transported solve");
                    assert_eq!(applications, m + 1);
                    let bound = transport.contraction().powi(m as i32 + 1);
                    let error = distance(&x, &direct) / scale;
                    assert!(
                        error <= bound * (1.0 + 1e-9) + 1e-8,
                        "{kind:?} z_p={z_p} ratio={ratio} m={m}: error {error} > bound {bound}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 3 * 3 * 4 * 9);
}

#[test]
fn equal_shifts_are_one_application_of_the_stored_factor() {
    let n = 12;
    let j = dissipative(n, Kind::Rotation, 5);
    let stored = LuFactorization::new(&shifted(&j, 2.0)).expect("stored factor");
    let transport = CayleyTransport::new(2.0, 2.0).expect("positive shifts");
    let b = rhs(n, 77);
    let expected = stored.solve(&b).expect("direct solve");
    let mut x = b.clone();
    let (mut term, mut work) = (vec![0.0; n], vec![0.0; n]);
    let applications = transport
        .apply(5, &mut x, &mut term, &mut work, |v| {
            stored.solve_in_place(v)
        })
        .expect("transported solve");
    assert_eq!(applications, 1);
    assert_eq!(x, expected);
}

#[test]
fn relaxed_iteration_contracts_where_the_unrelaxed_one_diverges() {
    // Step cut to a quarter: z = 4 z_p. On the nonstiff part of the spectrum the unrelaxed
    // iteration matrix is 1 - z/z_p = -3; the relaxed one is bounded by kappa = 0.6.
    let n = 16;
    let mut j = DenseMatrix::zeros(n, n);
    for i in 0..n {
        j[(i, i)] = -(10.0_f64).powf(-3.0 + 6.0 * i as f64 / (n - 1) as f64);
    }
    let (z_p, z) = (1.0, 4.0);
    let stored = LuFactorization::new(&shifted(&j, z_p)).expect("stored factor");
    let w = shifted(&j, z);
    let transport = CayleyTransport::new(z, z_p).expect("positive shifts");
    assert!((transport.contraction() - 0.6).abs() < 1e-15);
    let b = rhs(n, 3);
    let exact = LuFactorization::new(&w)
        .expect("direct factor")
        .solve(&b)
        .expect("direct solve");

    let iterate = |omega: f64, sweeps: usize| -> Vec<f64> {
        let mut x = stored.solve(&b).expect("stored solve");
        for v in &mut x {
            *v *= omega;
        }
        let mut errors = vec![distance(&x, &exact)];
        for _ in 0..sweeps {
            let wx = w.matvec(&x).expect("matvec");
            let mut r: Vec<f64> = b.iter().zip(&wx).map(|(c, y)| c - y).collect();
            stored.solve_in_place(&mut r).expect("stored solve");
            for (xi, ri) in x.iter_mut().zip(&r) {
                *xi += omega * ri;
            }
            errors.push(distance(&x, &exact));
        }
        errors
    };

    let relaxed = iterate(transport.omega(), 10);
    for pair in relaxed.windows(2) {
        assert!(pair[1] <= transport.contraction() * pair[0] * (1.0 + 1e-9) + 1e-13);
    }
    // The start x_0 = omega P^{-1} b already has the error (-kappa C) x.
    assert!(relaxed[0] <= transport.contraction() * norm2(&exact) * (1.0 + 1e-9));

    let unrelaxed = iterate(1.0, 10);
    assert!(
        unrelaxed[10] > 1.0e3 * unrelaxed[0],
        "the unrelaxed stale-factor iteration must diverge here: {unrelaxed:?}"
    );
}

#[test]
fn drift_bound_holds_with_a_frobenius_norm() {
    let n = 20;
    let j = dissipative(n, Kind::Rotation, 21);
    let (z_p, z) = (3.0, 2.0);
    let stored = LuFactorization::new(&shifted(&j, z_p)).expect("stored factor");
    let transport = CayleyTransport::new(z, z_p).expect("positive shifts");
    // A drift of the Jacobian after the factor was built.
    let mut rng = Lcg(99);
    let mut drift = DenseMatrix::zeros(n, n);
    for i in 0..n {
        for k in 0..n {
            drift[(i, k)] = 0.02 * rng.next();
        }
    }
    // ||P^{-1} dJ||_2 <= ||P^{-1} dJ||_F.
    let mut frobenius = 0.0;
    for k in 0..n {
        let mut column: Vec<f64> = (0..n).map(|i| drift[(i, k)]).collect();
        stored.solve_in_place(&mut column).expect("stored solve");
        frobenius += column.iter().map(|v| v * v).sum::<f64>();
    }
    let bound = transport.contraction_with_drift(frobenius.sqrt());
    assert!(bound < 1.0, "the test case must be a contraction: {bound}");
    assert!(
        (bound - (transport.contraction() + transport.omega() * frobenius.sqrt())).abs() < 1e-15
    );
    let w = shifted(&j.add(&drift).expect("same shape"), z);
    for seed in 0..8 {
        let e = rhs(n, 500 + seed);
        let mut step = w.matvec(&e).expect("matvec");
        stored.solve_in_place(&mut step).expect("stored solve");
        let image: Vec<f64> = e
            .iter()
            .zip(&step)
            .map(|(x, y)| x - transport.omega() * y)
            .collect();
        assert!(norm2(&image) <= bound * norm2(&e) * (1.0 + 1e-9));
    }
}

#[test]
fn term_count_is_the_smallest_that_meets_the_target() {
    let transport = CayleyTransport::from_steps(0.12, 0.1, 0.25).expect("positive steps");
    let q = transport.contraction();
    for delta in [1e-1, 1e-3, 1e-6, 1e-10] {
        let m = transport.terms_for(delta, 64).expect("reachable target");
        assert!(q.powi(m as i32 + 1) <= delta);
        if m > 0 {
            assert!(q.powi(m as i32) > delta);
        }
    }
    assert_eq!(transport.terms_for(0.0, 64), None);
    assert_eq!(transport.terms_for(1.0, 64), None);
    assert_eq!(transport.terms_for(f64::NAN, 64), None);
    assert_eq!(transport.terms_for(1e-300, 3), None);
    let same = CayleyTransport::new(1.0, 1.0).expect("positive shifts");
    assert_eq!(same.terms_for(1e-12, 0), Some(0));
}

#[test]
fn complex_shift_contraction_is_minimal_at_equal_modulus() {
    // The complex pair of the three-stage Radau IIA method: eigenvalues
    // 2.6811 +- 3.0504 i of the inverse coefficient matrix (to the digits shown).
    let (re, im) = (2.6811, 3.0504);
    let best = optimal_real_stored_shift(re, im);
    assert!((best - (re * re + im * im).sqrt()).abs() < 1e-15);
    let at_best = complex_shift_contraction(re, im, best).expect("valid input");
    let half_angle = (im / re).atan() / 2.0;
    assert!((at_best - half_angle.tan()).abs() < 1e-14);
    assert!(at_best > 0.45 && at_best < 0.46);
    for factor in [0.25, 0.5, 0.9, 1.1, 2.0, 4.0] {
        let other = complex_shift_contraction(re, im, factor * best).expect("valid input");
        assert!(other > at_best);
        assert!(other < 1.0);
    }
    // A real target reduces to |kappa|.
    let real = complex_shift_contraction(3.0, 0.0, 1.0).expect("valid input");
    assert_eq!(
        real,
        CayleyTransport::new(3.0, 1.0)
            .expect("positive shifts")
            .contraction()
    );
    assert_eq!(complex_shift_contraction(-1.0, 1.0, 1.0), None);
    assert_eq!(complex_shift_contraction(1.0, 1.0, 0.0), None);
    assert_eq!(complex_shift_contraction(f64::NAN, 1.0, 1.0), None);
}

#[test]
fn scratch_lengths_are_checked_and_solver_errors_propagate() {
    let transport = CayleyTransport::new(2.0, 1.0).expect("positive shifts");
    let mut b = vec![1.0; 4];
    let mut short = vec![0.0; 3];
    let mut work = vec![0.0; 4];
    assert!(matches!(
        transport.apply(1, &mut b, &mut short, &mut work, |_| Ok(())),
        Err(CoreError::Dimension(_))
    ));
    let mut term = vec![0.0; 4];
    let mut calls = 0;
    let failed = transport.apply(3, &mut b, &mut term, &mut work, |_| {
        calls += 1;
        if calls == 2 {
            Err(CoreError::LinearSolve("injected".into()))
        } else {
            Ok(())
        }
    });
    assert!(matches!(failed, Err(CoreError::LinearSolve(_))));
    assert_eq!(calls, 2);
    let mut bad = vec![f64::NAN; 4];
    assert!(matches!(
        transport.apply(0, &mut bad, &mut term, &mut work, |_| Ok(())),
        Err(CoreError::NonFinite(_))
    ));
}
