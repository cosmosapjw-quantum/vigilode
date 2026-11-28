use mol::{Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid, SphereLaplacian};
use std::{f64::consts::PI, sync::Arc};
use vigilode::spatial::{DiffusionGrid, SpatialRows, autonomous_mol_problem, mol};
use vigilode::work_model::dense_fd_break_even_length;
use vigilode::{Atol, Options, Rodas5p, Status};

#[test]
fn dense_break_even_bound_is_minimal_and_checked() {
    for n in [1, 2, 3, 4, 8, 10, 64, 512, 100_000] {
        let b = dense_fd_break_even_length(n).unwrap() as u128;
        let n = n as u128;
        let callback = n + 11;
        let arithmetic = 2 * n * n + 54 * n + 384;
        assert!(6 * b >= callback && 156 * b >= arithmetic);
        assert!(6 * (b - 1) < callback || 156 * (b - 1) < arithmetic);
    }
    assert_eq!(dense_fd_break_even_length(64), Some(78));
    assert_eq!(dense_fd_break_even_length(0), None);
    assert_eq!(dense_fd_break_even_length(usize::MAX), None);
}

#[test]
fn recovered_operators_match_existing_diffusion_kernels() {
    let pairs: Vec<(Box<dyn MolOperator>, DiffusionGrid)> = vec![
        (
            Box::new(
                CartesianLaplacian::rectangle(
                    [4, 5],
                    [1., 2.],
                    [0.1, 0.2],
                    [Boundary::Periodic; 2],
                )
                .unwrap(),
            ),
            DiffusionGrid::periodic_box([4, 5], [1., 2.], [0.1, 0.2]).unwrap(),
        ),
        (
            Box::new(
                CartesianLaplacian::cuboid(
                    [4, 5, 6],
                    [1., 2., 3.],
                    [0.1, 0.2, 0.3],
                    [Boundary::Periodic; 3],
                )
                .unwrap(),
            ),
            DiffusionGrid::periodic_box([4, 5, 6], [1., 2., 3.], [0.1, 0.2, 0.3]).unwrap(),
        ),
        (
            Box::new(SphereLaplacian::new(SphereGrid::new(6, 8, 1.3).unwrap(), 0.15).unwrap()),
            DiffusionGrid::sphere(6, 8, 1.3, 0.15).unwrap(),
        ),
        (
            Box::new(SphereLaplacian::new(SphereGrid::new(2, 2, 1.).unwrap(), 0.3).unwrap()),
            DiffusionGrid::sphere(2, 2, 1., 0.3).unwrap(),
        ),
    ];
    for (op, g) in pairs {
        let n = op.dimension();
        let y: Vec<f64> = (0..n).map(|i| (0.313 * i as f64).sin()).collect();
        let mut a = vec![0.; n];
        let mut b = vec![0.; n];
        op.apply_into(0., &y, &mut a).unwrap();
        g.apply(&y, &mut b, SpatialRows::Serial).unwrap();
        let diff = a
            .iter()
            .zip(&b)
            .map(|(x, y)| (x - y).abs())
            .fold(0., f64::max);
        let scale = a.iter().map(|x| x.abs()).fold(1., f64::max);
        assert!(diff <= 64. * f64::EPSILON * scale, "{} {diff:e}", op.name());
        for i in 0..n {
            let w = op.structure().weights()[i];
            assert!((w - g.cell_measure(i).unwrap()).abs() <= 8. * f64::EPSILON * w);
        }
        println!(
            "VR0B_PARITY {} n={n} relative_difference={:.3e}",
            op.name(),
            diff / scale
        );
    }
}

#[test]
fn facade_solves_new_nonperiodic_boundary_path_without_jacobian_build() {
    let n = 24;
    let op: Arc<dyn MolOperator> =
        Arc::new(CartesianLaplacian::line(n, 1., 0.1, Boundary::DirichletZero).unwrap());
    let p = autonomous_mol_problem(op);
    let y: Vec<f64> = (0..n)
        .map(|i| (PI * (i as f64 + 0.5) / n as f64).sin())
        .collect();
    let tf = 0.1;
    let sol = Rodas5p::solve(
        &p,
        (0., tf),
        &y,
        &Options {
            rtol: 1e-7,
            atol: Atol::Scalar(1e-9),
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(sol.status, Status::Success);
    let lambda = -4. * 0.1 * (n as f64).powi(2) * (PI / (2. * n as f64)).sin().powi(2);
    let err = sol
        .final_state()
        .unwrap()
        .iter()
        .zip(&y)
        .map(|(a, b)| (a - b * (lambda * tf).exp()).abs())
        .fold(0., f64::max);
    let c = &sol.stats.counters;
    assert!(
        err < 3e-7 && c.jvp_vectors > 0 && c.jacobian_builds == 0 && c.direct_factorizations == 0
    );
    println!(
        "VR0B_FACADE n={n} error={err:.3e} jvp_vectors={} jacobian_builds={} factor={}",
        c.jvp_vectors, c.jacobian_builds, c.direct_factorizations
    );
}

#[test]
fn facade_consumes_nonlinear_mol_jvp_on_nonconstant_state() {
    let grid = CartesianGrid::new(
        &[5, 4],
        &[1., 1.],
        &[Boundary::Periodic, Boundary::NeumannZero],
    )
    .unwrap();
    let op: Arc<dyn MolOperator> = Arc::new(mol::AllenCahn::new(grid, 0.02).unwrap());
    let y: Vec<f64> = (0..op.dimension())
        .map(|i| 0.2 + 0.1 * (0.7 * i as f64).sin())
        .collect();
    let p = autonomous_mol_problem(op.clone());
    let tf = 0.03;
    let sol = Rodas5p::solve(
        &p,
        (0., tf),
        &y,
        &Options {
            rtol: 1e-8,
            atol: Atol::Scalar(1e-10),
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(sol.status, Status::Success);
    // Independent time integration: fixed-step explicit RK4 on the same semidiscrete source.
    let n = y.len();
    let mut x = y.clone();
    let h = tf / 256.;
    let mut a = vec![0.; n];
    let mut b = a.clone();
    let mut c = a.clone();
    let mut d = a.clone();
    let mut z = a.clone();
    for k in 0..256 {
        let t = k as f64 * h;
        op.apply_into(t, &x, &mut a).unwrap();
        for i in 0..n {
            z[i] = x[i] + 0.5 * h * a[i];
        }
        op.apply_into(t + 0.5 * h, &z, &mut b).unwrap();
        for i in 0..n {
            z[i] = x[i] + 0.5 * h * b[i];
        }
        op.apply_into(t + 0.5 * h, &z, &mut c).unwrap();
        for i in 0..n {
            z[i] = x[i] + h * c[i];
        }
        op.apply_into(t + h, &z, &mut d).unwrap();
        for i in 0..n {
            x[i] += h * (a[i] + 2. * b[i] + 2. * c[i] + d[i]) / 6.;
        }
    }
    let err = sol
        .final_state()
        .unwrap()
        .iter()
        .zip(&x)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f64::max);
    assert!(
        err < 1e-7 && sol.stats.counters.jvp_vectors > 0 && sol.stats.counters.jacobian_builds == 0
    );
    println!("VR0B_NONLINEAR n={n} endpoint_error={err:.3e}");
}
