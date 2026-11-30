//! N05 finite signed readout contracts. Independent full block-transpose Fraction oracle.
use rodas5p_core::{
    DenseMatrix, Rodas5pCoefficients,
    directed::Interval,
    load_rodas5p_coefficients,
    residual_gain::{
        AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,
    },
};
use rodas5p_integrators::{
    frg_attempt::{ArithmeticSemantics, AttemptContext, AttemptIdentity, ContextError},
    frg_stage_dual::*,
    frg_stage_enclosure::*,
};
use serde_json::Value;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}
struct Counter;
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNTING.with(|on| {
            if on.get() {
                ALLOCATIONS.with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        COUNTING.with(|on| {
            if on.get() {
                ALLOCATIONS.with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        COUNTING.with(|on| {
            if on.get() {
                ALLOCATIONS.with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counter = Counter;
fn allocations<T>(f: impl FnOnce() -> T) -> (T, usize) {
    ALLOCATIONS.with(|n| n.set(0));
    COUNTING.with(|n| n.set(true));
    let result = f();
    COUNTING.with(|n| n.set(false));
    (result, ALLOCATIONS.with(Cell::get))
}
fn oracle() -> Value {
    serde_json::from_str(include_str!(
        "../../../research/vigilode_v03/N03/EXACT_RESULTS.json"
    ))
    .unwrap()
}
fn selected<'a>(root: &'a Value, id: &str) -> &'a Value {
    root["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap()
}
fn q(v: &Value) -> f64 {
    // Input numerators fit exactly in binary64; huge exact result strings are never parsed.
    let text = v.as_str().unwrap();
    match text.split_once('/') {
        Some((a, b)) => a.parse::<f64>().unwrap() / b.parse::<f64>().unwrap(),
        None => text.parse::<f64>().unwrap(),
    }
}
fn input_vector(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(q).collect()
}
fn input_matrix(v: &Value) -> DenseMatrix {
    DenseMatrix::from_vec_rows(v.as_array().unwrap().iter().map(input_vector).collect()).unwrap()
}
fn target(v: &Value, metric: FrozenMetric, epoch: Option<u64>) -> LinearTargetId {
    let rows: Vec<Vec<f64>> = v.as_array().unwrap().iter().map(input_vector).collect();
    let structure = if rows.len() == 1 {
        DeclaredStructure::IsolatedBlocks(vec![(0, 1)])
    } else {
        DeclaredStructure::Dense
    };
    LinearTargetId::represented(&rows, metric, epoch, AssemblyUncertainty::Exact, structure)
        .unwrap()
}
fn identity(epoch: Option<u64>) -> AttemptIdentity {
    AttemptIdentity {
        source: [3; 32],
        run: 1,
        attempt: 3,
        model: 4,
        mass: 5,
        state_space: 6,
        equation_space: 7,
        callback_domain: 8,
        epoch,
    }
}
fn context<'a>(
    target: &'a LinearTargetId,
    c: &'a Rodas5pCoefficients,
    metric: &'a FrozenMetric,
    h: f64,
    y: &'a [f64],
) -> AttemptContext<'a> {
    AttemptContext::bind(
        identity(target.model_epoch()),
        target,
        c,
        metric,
        0.0,
        h,
        y,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .unwrap()
}
fn candidates(v: &Value) -> Vec<StageVector> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let mut k = [0.0; 8];
            for (dst, x) in k.iter_mut().zip(row.as_array().unwrap()) {
                *dst = q(x);
            }
            k
        })
        .collect()
}
fn with_affine(
    id: &str,
    body: impl FnOnce(&Value, &AnalyticProblem<'_, '_>, &[StageVector], &ResidualGainWitness),
) {
    let root = oracle();
    let case = selected(&root, id);
    let input = &case["input"];
    let c = load_rodas5p_coefficients().unwrap();
    let metric = FrozenMetric::new(&[1.0, 1.0]).unwrap();
    let target = target(&input["D"], metric, Some(2));
    let witness = ResidualGainWitness::new(target.clone()).unwrap();
    let y = input_vector(&input["y0"]);
    let k = candidates(&input["khat"]);
    let ctx = context(&target, &c, &metric, q(&input["h"]), &y);
    let model = AnalyticProblem::affine(
        &ctx,
        &input_matrix(&input["J"]),
        &input_matrix(&input["L"]),
        &input_vector(&input["offset"]),
    )
    .unwrap();
    body(case, &model, &k, &witness);
}
fn polynomial_tableau(input: &Value) -> Rodas5pCoefficients {
    let mut c = load_rodas5p_coefficients().unwrap();
    c.gamma = 1.0;
    c.c = vec![0.0; 3];
    c.alpha = input_matrix(&input["alpha"]);
    c.gamma_matrix = input_matrix(&input["gamma_matrix"]);
    c.b = input_vector(&input["b"]);
    c.btilde = input_vector(&input["btilde"]);
    c.gamma_rows = vec![1.0, 4.0 / 3.0, 19.0 / 20.0];
    c.dense_d = input_matrix(&input["dense_d"]);
    c
}
fn with_quadratic(
    domain: Option<Interval>,
    shifted: bool,
    body: impl FnOnce(&Value, &AnalyticProblem<'_, '_>, &[StageVector], &ResidualGainWitness),
) {
    let root = oracle();
    let case = selected(&root, "nonlinear_binary64");
    let input = &case["input"];
    let c = polynomial_tableau(input);
    let metric = FrozenMetric::new(&[1.0]).unwrap();
    let target = if shifted {
        LinearTargetId::shifted(
            &[vec![-2.0]],
            0.5,
            1.0,
            metric,
            Some(2),
            AssemblyUncertainty::Exact,
            DeclaredStructure::Dense,
        )
        .unwrap()
    } else {
        target(&input["D"], metric, Some(2))
    };
    let witness = ResidualGainWitness::new(target.clone()).unwrap();
    let y = input_vector(&input["y0"]);
    let k = candidates(&input["khat"]);
    let ctx = context(&target, &c, &metric, 0.5, &y);
    let model = AnalyticProblem::quadratic(&ctx, 1.0, 0.0, 0.0, -2.0, domain).unwrap();
    body(case, &model, &k, &witness);
}
fn polynomial_domain() -> Option<Interval> {
    Some(Interval::new(-2.0, 2.0).unwrap())
}

fn dual_oracle() -> Value {
    serde_json::from_str(include_str!(
        "../../../research/vigilode_v03/N05/EXACT_RESULTS.json"
    ))
    .unwrap()
}
fn goal(row: Row, n: usize, tolerance: f64) -> Goal {
    let mut ell = [0.; 8];
    ell[0] = 1.;
    if n == 2 {
        ell[1] = -0.5;
    }
    Goal {
        row,
        covector: ell,
        tolerance,
    }
}
fn cover(out: &SignedReadout<'_, '_, '_, '_>, case: &str, row: Row, shift: &str) {
    let o = dual_oracle();
    let label = match row {
        Row::Main => "b",
        Row::Embedded => "btilde",
    };
    let v = &o["cases"][case][format!("{label}_{shift}")];
    let lo = v["actual_lo"].as_f64().unwrap();
    let hi = v["actual_hi"].as_f64().unwrap();
    assert!(
        out.interval.lo <= lo && out.interval.hi >= hi,
        "{case} {label} {shift}: [{},{}] expected [{lo},{hi}]",
        out.interval.lo,
        out.interval.hi
    );
    assert!(out.weighted_majorant >= lo.abs().max(hi.abs()));
    assert!(out.pairing_radius >= 0. && out.dual_radius >= 0. && out.nonlinear_radius >= 0.);
}
#[test]
fn native_affine_full_transpose_oracle_and_perturbed_dual() {
    with_affine("affine_h_quarter", |_, m, k, w| {
        let e = m.enclose(m.context(), k, w, BetaMode::DirectBlock).unwrap();
        for (shift, label) in [(0., "0"), (0.125, "1/8")] {
            let d = DualSystem::new(&e, e.context(), shift).unwrap();
            for row in [Row::Main, Row::Embedded] {
                let g = goal(row, 2, 0.2);
                let exactish = d.solve(&g).unwrap();
                cover(&exactish, "affine_h_quarter", row, label);
                assert_eq!(exactish.work.factorization_setups, 1);
                assert_eq!(exactish.work.transpose_solves, 8);
                assert_eq!(exactish.work.transpose_block_products, 28);
                assert_eq!(exactish.work.residual_block_products, 36);
                assert_eq!(exactish.hessian, [0.; 8]);
                let mut pert = exactish.psi;
                for i in 0..8 {
                    pert[i][0] += 1. / 64.;
                    pert[i][1] -= 1. / 64.;
                }
                let approximate = d.evaluate(&g, &pert).unwrap();
                cover(&approximate, "affine_h_quarter", row, label);
                assert!(approximate.dual_radius > 0.);
                if shift > 0. {
                    assert!(approximate.nonlinear_radius > 0.);
                }
                assert_eq!(approximate.origin, DualOrigin::SuppliedPoint);
                println!(
                    "N05_AFFINE {:?} shift={} forward={} signed={} center={} radius={} perturbed_radius={} work={}",
                    row,
                    shift,
                    exactish.forward_bound,
                    exactish.absolute_bound,
                    exactish.center,
                    exactish.radius,
                    approximate.radius,
                    serde_json::to_string(&exactish.work).unwrap()
                );
            }
        }
    });
}
#[test]
fn nonlinear_binary64_hessian_and_inexact_jacobian_are_enclosed() {
    with_quadratic(polynomial_domain(), false, |_, m, k, w| {
        let e = m.enclose(m.context(), k, w, BetaMode::DirectBlock).unwrap();
        for (shift, label) in [(0., "0"), (0.125, "1/8")] {
            let d = DualSystem::new(&e, e.context(), shift).unwrap();
            for row in [Row::Main, Row::Embedded] {
                let g = goal(row, 1, 0.005);
                let r = d.solve(&g).unwrap();
                cover(&r, "nonlinear_binary64", row, label);
                assert_eq!(r.hessian[0], 2.);
                assert!(r.nonlinear_radius > 0.);
                if shift > 0. {
                    assert!(r.jacobian_defect[1] >= 0.125);
                }
                let mut pert = r.psi;
                for i in 0..3 {
                    pert[i][0] += if i % 2 == 0 { 1. / 64. } else { -1. / 64. };
                }
                let q = d.evaluate(&g, &pert[..3]).unwrap();
                cover(&q, "nonlinear_binary64", row, label);
                assert!(q.dual_radius > 0.);
                println!(
                    "N05_QUADRATIC {:?} shift={} center={} radius={} nonlinear={} dual={} pairing={} forward={} signed={} majorant={} perturbed_radius={} work={}",
                    row,
                    shift,
                    r.center,
                    r.radius,
                    r.nonlinear_radius,
                    r.dual_radius,
                    r.pairing_radius,
                    r.forward_bound,
                    r.absolute_bound,
                    r.weighted_majorant,
                    q.radius,
                    serde_json::to_string(&r.work).unwrap()
                );
            }
        }
    });
}
#[test]
fn omission_discriminators_fail_without_required_terms() {
    with_quadratic(polynomial_domain(), false, |_, m, k, w| {
        let e = m.enclose(m.context(), k, w, BetaMode::DirectBlock).unwrap();
        let d = DualSystem::new(&e, e.context(), 0.).unwrap();
        let g = goal(Row::Main, 1, 0.001);
        let r = d.solve(&g).unwrap();
        let actual = dual_oracle()["cases"]["nonlinear_binary64"]["b_0"]["actual_lo"]
            .as_f64()
            .unwrap();
        // Removing the Taylor remainder causes actual containment failure.
        assert!((actual - r.center).abs() > r.dual_radius + r.pairing_radius);
        assert!(r.interval.contains(actual));
        let mut pp = r.psi;
        pp[0][0] += 1. / 64.;
        pp[1][0] -= 1. / 64.;
        pp[2][0] += 1. / 64.;
        let q = d.evaluate(&g, &pp[..3]).unwrap();
        assert!((actual - q.center).abs() > q.nonlinear_radius + q.pairing_radius);
        assert!(q.interval.contains(actual));
        let j = DualSystem::new(&e, e.context(), 0.125)
            .unwrap()
            .solve(&g)
            .unwrap();
        // If epsilon_J is suppressed, the original Hessian-only envelope is inadequate.
        assert!((actual - j.center).abs() > r.nonlinear_radius + j.dual_radius + j.pairing_radius);
        // Pairing uncertainty must be retained even when residual data are interval-valued.
        assert!(r.pairing_radius > 0.);
    });
}
#[test]
fn same_goal_policy_preserves_forward_fallback_and_reports_work() {
    with_quadratic(polynomial_domain(), false, |_, m, k, w| {
        let e = m.enclose(m.context(), k, w, BetaMode::DirectBlock).unwrap();
        let easy = goal(Row::Main, 1, 0.01);
        let hard = goal(Row::Main, 1, 0.0002);
        let f = select_policy(&e, e.context(), &easy, Some(0.)).unwrap();
        assert_eq!(f.policy, Policy::ForwardOnly);
        assert!(f.signed.is_none());
        let no = select_policy(&e, e.context(), &hard, None).unwrap();
        assert_eq!(no.policy, Policy::Unresolved);
        assert_eq!(no.unavailable, Some(DualError::MissingLeaf));
        assert_eq!(no.forward, f.forward);
        let yes = select_policy(&e, e.context(), &hard, Some(0.)).unwrap();
        assert_eq!(yes.policy, Policy::SignedRefinement);
        let out = yes.signed.unwrap();
        assert!(out.absolute_bound <= hard.tolerance);
        let fail = select_policy(&e, e.context(), &hard, Some(f64::NAN)).unwrap();
        assert!(fail.unavailable.is_some());
        assert_eq!(fail.forward, f.forward);
        println!(
            "N05_POLICY same_candidate same_goal tolerance={} forward={} signed={} common_work={} extra_work={}",
            hard.tolerance,
            yes.forward,
            out.absolute_bound,
            serde_json::to_string(&e.work()).unwrap(),
            serde_json::to_string(&out.work).unwrap()
        );
    });
}
#[test]
fn ill_conditioned_affine_signed_enclosure_remains_valid() {
    with_affine("conditioning_q_sixteenth", |_, m, k, w| {
        let e = m.enclose(m.context(), k, w, BetaMode::DirectBlock).unwrap();
        let d = DualSystem::new(&e, e.context(), 0.).unwrap();
        for row in [Row::Main, Row::Embedded] {
            let r = d.solve(&goal(row, 2, 10.)).unwrap();
            cover(&r, "conditioning_q_sixteenth", row, "0");
            println!(
                "N05_CONDITIONING {:?} forward={} signed={} radius={}",
                row, r.forward_bound, r.absolute_bound, r.radius
            );
        }
    });
}
#[test]
fn residual_budget_rechecks_changed_candidate_and_both_goals() {
    with_quadratic(polynomial_domain(), false, |case, m, k, w| {
        let e = m.enclose(m.context(), k, w, BetaMode::DirectBlock).unwrap();
        let g = [goal(Row::Main, 1, 0.001), goal(Row::Embedded, 1, 0.001)];
        // Exactly two plans, each rechecked on original and improved candidate.
        let exact: Vec<StageVector> = case["f64"]["exact_stages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                let mut v = [0.; 8];
                v[0] = x[0].as_f64().unwrap();
                v
            })
            .collect();
        let improved = m
            .enclose(m.context(), &exact, w, BetaMode::DirectBlock)
            .unwrap();
        for mode in [
            BudgetMode::Forward,
            BudgetMode::Signed { diagonal_shift: 0. },
        ] {
            let p = BudgetCandidate::propose(&e, &g, mode).unwrap();
            let first = p.recheck(&e).unwrap();
            assert!(!first.admitted);
            let last = p.recheck(&improved).unwrap();
            assert!(last.admitted, "{last:?}");
            assert!(
                last.actual_majorants[0] <= g[0].tolerance
                    && last.actual_majorants[1] <= g[1].tolerance
            );
            println!(
                "N05_BUDGET {:?} targets={:?} original={:?} improved={:?}",
                mode,
                p.targets(),
                first,
                last
            );
        }
    });
}
#[test]
fn weighted_dual_norm_is_not_euclidean_norm() {
    with_quadratic(polynomial_domain(), false, |case, m, k, _| {
        let root = oracle();
        let input = &case["input"];
        let c = polynomial_tableau(input);
        let metric = FrozenMetric::new(&[2.]).unwrap();
        let target = target(&input["D"], metric, Some(2));
        let w = ResidualGainWitness::new(target.clone()).unwrap();
        let ctx = context(&target, &c, &metric, 0.5, m.context().y0());
        let p = AnalyticProblem::quadratic(&ctx, 1., 0., 0., -2., polynomial_domain()).unwrap();
        let e = p.enclose(&ctx, k, &w, BetaMode::DirectBlock).unwrap();
        let r = DualSystem::new(&e, &ctx, 0.125)
            .unwrap()
            .solve(&goal(Row::Main, 1, 0.01))
            .unwrap();
        assert_eq!(r.hessian[0], 4.);
        cover(&r, "nonlinear_binary64", Row::Main, "1/8");
        drop(root);
    });
}
#[test]
fn missing_tube_nonfinite_and_stale_context_cannot_promote() {
    with_quadratic(None, false, |_, m, k, w| {
        assert_eq!(
            m.enclose(m.context(), k, w, BetaMode::DirectBlock)
                .unwrap_err()
                .reason,
            FailureReason::MissingTube
        );
    });
    with_affine("affine_h_quarter", |case, m, k, w| {
        let e = m.enclose(m.context(), k, w, BetaMode::DirectBlock).unwrap();
        let g = goal(Row::Main, 2, 1.);
        let d = DualSystem::new(&e, e.context(), 0.).unwrap();
        let mut bad = [[0.; 8]; 8];
        bad[0][0] = f64::NAN;
        assert_eq!(d.evaluate(&g, &bad).unwrap_err(), DualError::Nonfinite);
        let invalid = Goal {
            tolerance: f64::INFINITY,
            ..g
        };
        assert!(d.solve(&invalid).is_err());
        let c = m.context();
        let metric = *c.state_metric();
        let new_target = target(&case["input"]["D"], metric, Some(7));
        let stale = context(&new_target, c.tableau(), &metric, c.h(), c.y0());
        assert_eq!(
            DualSystem::new(&e, &stale, 0.).err(),
            Some(DualError::Context)
        );
    });
}
#[test]
fn supplied_dual_evaluation_has_no_heap_allocations_after_setup() {
    with_quadratic(polynomial_domain(), false, |_, m, k, w| {
        let e = m.enclose(m.context(), k, w, BetaMode::DirectBlock).unwrap();
        let d = DualSystem::new(&e, e.context(), 0.).unwrap();
        let g = goal(Row::Main, 1, 1.);
        let r = d.solve(&g).unwrap();
        let (out, count) = allocations(|| d.evaluate(&g, &r.psi[..3]).unwrap());
        assert_eq!(count, 0);
        cover(&out, "nonlinear_binary64", Row::Main, "0");
        println!("N05_ALLOC supplied_dual_evaluation={count}");
    });
}

#[test]
fn actual_native_candidate_both_policies_meet_same_goal_with_all_solver_work() {
    use rodas5p_core::{LinearMethod, LinearSolverConfig, PreconditionerKind, WorkCounters};
    use rodas5p_integrators::{
        scalar_linear_problem, sequential_matrix_free_step_with_inner_forcing,
    };
    let (problem, y) = scalar_linear_problem(-2., 1.);
    let lin = LinearSolverConfig {
        method: LinearMethod::Gmres,
        restart: 2,
        maxiter: 8,
        preconditioner: PreconditionerKind::None,
        ..Default::default()
    };
    let h = 0.125;
    let mut native = WorkCounters::default();
    let step = sequential_matrix_free_step_with_inner_forcing(
        &problem,
        0.,
        &y,
        h,
        &lin,
        None,
        1e-6,
        1e-3,
        false,
        &mut native,
    )
    .unwrap()
    .step;
    assert!(step.accepted);
    let c = load_rodas5p_coefficients().unwrap();
    let m = FrozenMetric::new(&[1.]).unwrap();
    let target = LinearTargetId::shifted(
        &[vec![-2.]],
        h,
        c.gamma,
        m,
        None,
        AssemblyUncertainty::Exact,
        DeclaredStructure::IsolatedBlocks(vec![(0, 1)]),
    )
    .unwrap();
    let w = ResidualGainWitness::new(target.clone()).unwrap();
    let ctx = context(&target, &c, &m, h, &y);
    let j = DenseMatrix::from_vec_rows(vec![vec![-2.]]).unwrap();
    let model = AnalyticProblem::affine(&ctx, &j, &j, &[0.]).unwrap();
    let stages: Vec<StageVector> = step
        .stages
        .iter()
        .map(|x| {
            let mut v = [0.; 8];
            v[0] = x[0];
            v
        })
        .collect();
    let (e, common_alloc) = allocations(|| {
        model
            .enclose(&ctx, &stages, &w, BetaMode::DirectBlock)
            .unwrap()
    });
    let g = goal(Row::Main, 1, 1e-10);
    let (f, forward_alloc) = allocations(|| forward_bound(&e, &ctx, &g).unwrap());
    let (r, dual_alloc) = allocations(|| DualSystem::new(&e, &ctx, 0.).unwrap().solve(&g).unwrap());
    assert!(f <= g.tolerance && r.absolute_bound <= g.tolerance);
    assert!(std::ptr::eq(r.enclosure(), &e));
    assert_eq!(r.goal(), g);
    assert_eq!(
        select_policy(&e, &ctx, &g, Some(0.)).unwrap().policy,
        Policy::ForwardOnly
    );
    println!(
        "N05_NATIVE same_goal_tol={} forward={} signed={} common_alloc={} forward_alloc={} signed_alloc={} native_work={} common_work={} extra_work={}",
        g.tolerance,
        f,
        r.absolute_bound,
        common_alloc,
        forward_alloc,
        dual_alloc,
        serde_json::to_string(&native).unwrap(),
        serde_json::to_string(&e.work()).unwrap(),
        serde_json::to_string(&r.work).unwrap()
    );
}
