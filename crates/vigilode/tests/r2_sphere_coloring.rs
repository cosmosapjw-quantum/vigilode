mod uc_sphere_problems;
use uc_sphere_problems::{Variable, field};
use vigilode::spatial::DiffusionGrid;
use vigilode::{Atol, DriverWork, Options, SparseLuPath, VigilODE};
#[test]
fn actual_sphere_six_colour_assembly_preserves_endpoint() {
    let grid = DiffusionGrid::sphere(16, 32, 1., 1.).unwrap();
    let op = Variable::new(&grid, 16, 32, 0., 1.5);
    let p = op.problem(Some(grid.sparsity_pattern().unwrap()));
    let y = field(&grid, 32);
    let opts = Options {
        rtol: 1e-6,
        atol: Atol::Scalar(1e-9),
        h0: 1e-6,
        ..Default::default()
    };
    let old = VigilODE::solve_sparse(&p, (0., 0.2), &y, &opts, SparseLuPath::default()).unwrap();
    let colors = grid.sphere_sparse_coloring().unwrap();
    let new =
        VigilODE::solve_sparse_coloured(&p, (0., 0.2), &y, &opts, SparseLuPath::default(), &colors)
            .unwrap();
    assert!(old.is_success() && new.is_success());
    let DriverWork::SparseClient { colours: a, .. } = old.stats.driver_work else {
        panic!("old route")
    };
    let DriverWork::SparseClient { colours: b, .. } = new.stats.driver_work else {
        panic!("new route")
    };
    println!(
        "R5_RED_GREEN {}",
        serde_json::json!({"old_colours":a,"new_colours":b,"old_jvp":old.stats.counters.jvp_calls,"new_jvp":new.stats.counters.jvp_calls})
    );
    assert_eq!(
        b, 6,
        "actual client must use six structurally orthogonal groups"
    );
    assert_eq!(old.stats.accepted_steps, new.stats.accepted_steps);
    assert_eq!(old.stats.rejected_steps, new.stats.rejected_steps);
    assert_eq!(
        old.y, new.y,
        "compressed exact JVP assembly must reconstruct identical Jacobian"
    );
    assert_eq!(
        new.stats.counters.jvp_calls * a as u64,
        old.stats.counters.jvp_calls * b as u64
    );
}

#[test]
fn periodic_colour_plan_and_invalid_inputs_are_checked() {
    for nt in [2, 3, 7, 16, 32] {
        for np in [4, 6, 8, 10, 12, 16, 30, 32, 64] {
            let grid = DiffusionGrid::sphere(nt, np, 1., 1.).unwrap();
            let c = grid.sphere_sparse_coloring().unwrap();
            let p = grid.sparsity_pattern().unwrap();
            assert_eq!(c.len(), p.n());
            assert!(c.iter().all(|&x| x < 6));
            assert!(vigilode::coloring::coloring_is_valid(&p, &c));
        }
    }
    for np in [2, 3, 5, 7] {
        assert!(
            DiffusionGrid::sphere(4, np, 1., 1.)
                .unwrap()
                .sphere_sparse_coloring()
                .is_none()
        );
    }
    assert!(
        DiffusionGrid::periodic_box([4, 6], [1., 1.], [1., 1.])
            .unwrap()
            .sphere_sparse_coloring()
            .is_none()
    );
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use vigilode::{CallbackError, Jacobian, Problem};
    let grid = DiffusionGrid::sphere(4, 8, 1., 1.).unwrap();
    let n = grid.dimension();
    let calls = Arc::new(AtomicUsize::new(0));
    let a = calls.clone();
    let b = calls.clone();
    let p = Problem::new(n, move |_, _, o| {
        a.fetch_add(1, Ordering::Relaxed);
        o.fill(0.);
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::sparse_jvp(
        grid.sparsity_pattern().unwrap(),
        move |_, _, _, o| {
            b.fetch_add(1, Ordering::Relaxed);
            o.fill(0.);
            Ok::<(), CallbackError>(())
        },
    ))
    .autonomous();
    let y = vec![1.; n];
    let valid = grid.sphere_sparse_coloring().unwrap();
    let bads = [
        vec![0; n],
        vec![0; n - 1],
        vec![usize::MAX; n],
        valid.iter().map(|&v| v + 1).collect(),
    ];
    for bad in bads {
        assert!(
            VigilODE::solve_sparse_coloured(
                &p,
                (0., 0.1),
                &y,
                &Options::default(),
                SparseLuPath::default(),
                &bad
            )
            .is_err()
        );
        assert_eq!(calls.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn pure_diffusion_preserves_weighted_mass_and_variable_wind_contract() {
    for (nt, np, wind, rho) in [
        (8, 16, 0., 0.),
        (16, 32, 0., 0.),
        (8, 12, 3., 0.),
        (8, 16, 0., 1.5),
    ] {
        let grid = DiffusionGrid::sphere(nt, np, 1., 1.).unwrap();
        let p =
            Variable::new(&grid, nt, np, wind, rho).problem(Some(grid.sparsity_pattern().unwrap()));
        let y = field(&grid, np);
        let color = grid.sphere_sparse_coloring().unwrap();
        let opts = Options {
            rtol: 1e-7,
            atol: Atol::Scalar(1e-10),
            h0: 1e-6,
            ..Default::default()
        };
        let a = VigilODE::solve_sparse(&p, (0., 0.2), &y, &opts, SparseLuPath::default()).unwrap();
        let b = VigilODE::solve_sparse_coloured(
            &p,
            (0., 0.2),
            &y,
            &opts,
            SparseLuPath::default(),
            &color,
        )
        .unwrap();
        assert!(a.is_success() && b.is_success());
        assert_eq!(a.t, b.t);
        assert_eq!(a.y, b.y);
        if rho == 0. {
            let mass = |x: &[f64]| {
                x.iter()
                    .enumerate()
                    .map(|(i, v)| v * grid.cell_measure(i).unwrap())
                    .sum::<f64>()
            };
            let drift = (mass(b.final_state().unwrap()) - mass(&y)).abs() / mass(&y).abs();
            assert!(drift <= 1e-13, "mass drift {drift}");
            println!(
                "R5_MASS {}",
                serde_json::json!({"nt":nt,"np":np,"wind":wind,"drift":drift})
            );
        }
    }
}
