//! Behavioral regression and allocation tests for the recovered MOL operators.
use rodas5p_core::{InitialGuess, LinearMethod, LinearSolverConfig, Preconditioner};
use rodas5p_integrators::{
    AdaptiveStepConfig, OutputSchedule, StageTargetOptions, StageTargetPolicy,
    conservative_remap::ConservativeRemapWorkspace,
    integrate_rodas5p_mf_fast_observed_with_stage_target,
    integrate_rodas5p_mf_fast_observed_with_stage_telemetry,
    mol::{
        self, Boundary, Brusselator, CartesianGrid, CartesianLaplacian,
        LineTridiagonalPreconditioner, MolOperator, SphereGrid, SphereLaplacian, UpwindAdvection,
        certify_weighted_self_adjoint,
    },
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::Arc,
};

struct Counting;
thread_local! { static COUNT: Cell<Option<usize>> = const { Cell::new(None) }; }
fn count() {
    let _ = COUNT.try_with(|c| {
        if let Some(n) = c.get() {
            c.set(Some(n + 1));
        }
    });
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOC: Counting = Counting;

#[test]
fn refuses_different_pattern_even_when_dimension_and_nnz_match() {
    let a = CartesianLaplacian::new(
        CartesianGrid::new(
            &[4, 4],
            &[1., 1.],
            &[Boundary::Periodic, Boundary::NeumannZero],
        )
        .unwrap(),
        &[1., 2.],
    )
    .unwrap();
    let b = CartesianLaplacian::new(
        CartesianGrid::new(
            &[4, 4],
            &[1., 1.],
            &[Boundary::NeumannZero, Boundary::Periodic],
        )
        .unwrap(),
        &[1., 2.],
    )
    .unwrap();
    assert_eq!(a.dimension(), b.dimension());
    assert_eq!(a.structure().pattern().nnz(), b.structure().pattern().nnz());
    assert_ne!(a.structure().pattern(), b.structure().pattern());
    let mut pc = LineTridiagonalPreconditioner::new(a.structure(), 0).unwrap();
    let y = [0.; 16];
    let mut out = [0.; 16];
    pc.update(&a, 0., &y, 1.).unwrap();
    assert!(
        pc.update(&b, 0., &y, 1.).is_err(),
        "same-sized but different CSC accepted"
    );
    assert!(
        pc.apply(&[1.; 16], &mut out).is_err(),
        "refused update must invalidate factors"
    );
}

#[test]
fn weighted_symmetry_diagnostic_refuses_overflow() {
    let a = CartesianLaplacian::line(3, 4.5, 1.6e308, Boundary::Periodic).unwrap();
    let mut vals = vec![0.; a.structure().pattern().nnz()];
    a.jacobian_values_into(0., &[0.; 3], &mut vals).unwrap();
    assert!(vals.iter().all(|x| x.is_finite()));
    assert!(vals.iter().any(|x| (1.5 * x).is_infinite()));
    assert!(
        certify_weighted_self_adjoint(&a).is_err(),
        "overflow must not be certified"
    );
}

#[test]
fn prepared_operator_and_line_calls_allocate_nothing() {
    let ops: Vec<Box<dyn MolOperator>> = vec![
        Box::new(CartesianLaplacian::line(16, 1., 0.1, Boundary::NeumannZero).unwrap()),
        Box::new(
            CartesianLaplacian::rectangle(
                [8, 7],
                [1., 2.],
                [0.1, 0.3],
                [Boundary::Periodic, Boundary::NeumannZero],
            )
            .unwrap(),
        ),
        Box::new(
            CartesianLaplacian::cuboid(
                [4, 5, 6],
                [1., 2., 3.],
                [0.1, 0.2, 0.3],
                [Boundary::Periodic; 3],
            )
            .unwrap(),
        ),
        Box::new(SphereLaplacian::new(SphereGrid::new(8, 12, 1.).unwrap(), 0.1).unwrap()),
        Box::new(
            Brusselator::new(
                CartesianGrid::new(&[6, 5], &[1., 1.], &[Boundary::Periodic; 2]).unwrap(),
                1.,
                3.4,
                0.01,
                0.02,
            )
            .unwrap(),
        ),
        Box::new(
            UpwindAdvection::new(
                CartesianGrid::new(&[8], &[1.], &[Boundary::Periodic]).unwrap(),
                &[1.],
            )
            .unwrap(),
        ),
    ];
    for op in ops {
        let n = op.dimension();
        let y = vec![1.; n];
        let v = vec![0.25; n];
        let mut out = vec![0.; n];
        let mut vals = vec![0.; op.structure().pattern().nnz()];
        let mut pc = LineTridiagonalPreconditioner::new(op.structure(), 0).unwrap();
        COUNT.with(|c| c.set(Some(0)));
        for _ in 0..16 {
            op.apply_into(0., &y, &mut out).unwrap();
            op.jvp_into(0., &y, &v, &mut out).unwrap();
            op.jacobian_values_into(0., &y, &mut vals).unwrap();
            pc.update(op.as_ref(), 0., &y, 100.).unwrap();
            pc.apply(&v, &mut out).unwrap();
        }
        let count = COUNT.with(|c| c.replace(None).unwrap());
        assert_eq!(count, 0, "{}", op.name());
        println!("VR0B_ALLOC {} calls=80 allocations={count}", op.name());
    }
}

#[test]
fn recovered_mol_consumes_existing_native_telemetry() {
    let op: Arc<dyn MolOperator> =
        Arc::new(CartesianLaplacian::line(12, 1., 0.1, Boundary::Periodic).unwrap());
    let p = mol::ode_problem(op.clone()).unwrap();
    let n = p.dimension;
    let y: Vec<f64> = (0..n)
        .map(|j| 1. + 0.1 * (std::f64::consts::TAU * j as f64 / n as f64).cos())
        .collect();
    let span = (0., 0.1);
    let a = AdaptiveStepConfig {
        rtol: 1e-7,
        atol: 1e-9,
        initial_step: 0.005,
        ..Default::default()
    };
    let l = LinearSolverConfig {
        method: LinearMethod::Gmres,
        rtol: 1e-11,
        atol: 1e-13,
        restart: 20,
        maxiter: 100,
        x0_strategy: InitialGuess::Zero,
        ..Default::default()
    };
    let o = OutputSchedule::new(vec![span.0, span.1]).unwrap();
    let policy = StageTargetOptions::new(StageTargetPolicy::ProjL2);
    let off =
        integrate_rodas5p_mf_fast_observed_with_stage_target(&p, span, &y, &l, &a, &o, policy)
            .unwrap();
    let on =
        integrate_rodas5p_mf_fast_observed_with_stage_telemetry(&p, span, &y, &l, &a, &o, policy)
            .unwrap();
    assert!(off.result.observed.success && on.result.observed.success);
    assert_eq!(off.result.observed.t, on.result.observed.t);
    assert_eq!(off.result.observed.y, on.result.observed.y);
    assert_eq!(off.result.observed.counters, on.result.observed.counters);
    assert!(!on.telemetry.stage_records.is_empty());
    assert_eq!(on.telemetry.attempt_records.len(), on.result.attempts);
    let lambda = -4. * 0.1 * (n as f64).powi(2) * (std::f64::consts::PI / n as f64).sin().powi(2);
    let actual = on.result.observed.y.last().unwrap();
    let error = actual
        .iter()
        .zip(&y)
        .map(|(a, b)| (a - (1. + (b - 1.) * (lambda * span.1).exp())).abs())
        .fold(0., f64::max);
    assert!(error < 3e-7, "{error}");
    println!(
        "VR0B_TELEMETRY attempts={} records={} jvp={} endpoint_error={error:.3e}",
        on.result.attempts,
        on.telemetry.stage_records.len(),
        on.result.observed.counters.jvp_calls
    );
    // Use existing conservative remap on actual accepted positive cell integrals,
    // not a new mesh-adaptive time driver.
    let e0: Vec<f64> = (0..=n).map(|i| i as f64 / n as f64).collect();
    let m = 2 * n;
    let e1: Vec<f64> = (0..=m).map(|i| i as f64 / m as f64).collect();
    let src: Vec<f64> = actual
        .iter()
        .zip(op.structure().weights())
        .map(|(u, w)| u * w)
        .collect();
    let mut dst = vec![0.; m];
    let mut remap = ConservativeRemapWorkspace::new(m).unwrap();
    let report = remap.remap(&e0, &src, &e1, &mut dst, 1e-13).unwrap();
    assert!(report.relative_mass_defect < 1e-13 && dst.iter().all(|x| *x > 0.));
    println!(
        "VR0B_REMAP defect={:.3e} reconstruction_change={:.3e}",
        report.relative_mass_defect, report.reconstruction_change_l1
    );
}
