//! Public opt-in sphere endpoint consumer with analytic constant-state reaction.
use vigilode::spatial::{DiffusionGrid, SpatialRows};
use vigilode::{Atol, Jacobian, Options, Problem, SparseLuPath, VigilODE};
use vigilode::{MethodOutputGrid, MethodParams};
fn main() {
    assert_eq!(env!("CARGO_PKG_VERSION"), "0.3.0-exp.1");
    let _migration = MethodParams {
        peer: None,
        lawson_flow: None,
        ..Default::default()
    };
    let _grid_description = match MethodOutputGrid::Endpoints {
        MethodOutputGrid::Endpoints => "endpoints",
        _ => "other grid",
    };
    let grid = DiffusionGrid::sphere(8, 16, 1., 1.).unwrap();
    let n = grid.dimension();
    let pattern = grid.sparsity_pattern().unwrap();
    let a = grid.clone();
    let b = grid.clone();
    let p = Problem::new(n, move |_, y, o| {
        a.apply(y, o, SpatialRows::Serial)?;
        for (v, &x) in o.iter_mut().zip(y) {
            *v += 1.5 * x * (1. - x);
        }
        Ok(())
    })
    .jacobian(Jacobian::sparse_jvp(pattern, move |_, y, v, o| {
        b.apply(v, o, SpatialRows::Serial)?;
        for ((z, &x), &w) in o.iter_mut().zip(y).zip(v) {
            *z += 1.5 * (1. - 2. * x) * w;
        }
        Ok(())
    }))
    .autonomous();
    let initial = vec![0.3; n];
    let tol = 1e-7;
    let opts = Options {
        rtol: tol,
        atol: Atol::Scalar(tol * 1e-3),
        h0: 1e-4,
        ..Default::default()
    };
    let sol = VigilODE::solve_sparse(&p, (0., 0.2), &initial, &opts, SparseLuPath::FlopThreshold)
        .unwrap();
    assert!(sol.is_success());
    assert_eq!(sol.t.last(), Some(&0.2));
    let truth = 1. / (1. + (1. / 0.3 - 1.) * (-0.3_f64).exp());
    let error = sol
        .final_state()
        .unwrap()
        .iter()
        .map(|x| (x - truth).abs() / (0.001 + truth.abs()))
        .fold(0., f64::max);
    assert!(error <= tol);
    println!("R2_PREVIEW_QUICKSTART_OK n={n} E={error:.17e}");
}
