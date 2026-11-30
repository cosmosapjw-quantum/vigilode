//! N02 finite contracts: algebraic fixture != a new method/order result.
//! Run single-threaded, n<=2, four canonical operator cases, no random inputs.
use rodas5p_core::{
    CoreError, LinearMethod, LinearSolverConfig, PreconditionerKind, Rodas5pCoefficients,
    WorkCounters, load_rodas5p_coefficients,
    residual_gain::{
        AssemblyUncertainty, DeclaredStructure, FrozenMetric, GainEvidence, LinearTargetId,
        ResidualGainWitness,
    },
};
use rodas5p_integrators::{
    OdeProblem, StageSolveAccounting, frg_attempt::*, scalar_linear_problem,
    sequential_matrix_free_step_with_inner_forcing,
    sequential_matrix_free_step_with_inner_forcing_and_frg_observer,
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}
struct Counter;
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        COUNTING.with(|v| {
            if v.get() {
                ALLOCATIONS.with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        COUNTING.with(|v| {
            if v.get() {
                ALLOCATIONS.with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        COUNTING.with(|v| {
            if v.get() {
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
    COUNTING.with(|v| v.set(true));
    let out = f();
    COUNTING.with(|v| v.set(false));
    (out, ALLOCATIONS.with(Cell::get))
}
fn identity(epoch: Option<u64>) -> AttemptIdentity {
    AttemptIdentity {
        source: [3; 32],
        run: 1,
        attempt: 2,
        model: 3,
        mass: 4,
        state_space: 5,
        equation_space: 6,
        callback_domain: 7,
        epoch,
    }
}
fn rational(s: &str) -> f64 {
    match s.split_once('/') {
        Some((a, b)) => a.parse::<f64>().unwrap() / b.parse::<f64>().unwrap(),
        None => s.parse().unwrap(),
    }
}
fn oracle() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../research/vigilode_v03/N02/EXACT_RESULTS.json"
    ))
    .unwrap()
}
fn vector(v: &serde_json::Value) -> [f64; 2] {
    [
        rational(v[0].as_str().unwrap()),
        rational(v[1].as_str().unwrap()),
    ]
}
fn matrix(v: &serde_json::Value) -> [[f64; 2]; 2] {
    [vector(&v[0]), vector(&v[1])]
}
fn multiply(a: [[f64; 2]; 2], v: [f64; 2]) -> [f64; 2] {
    [
        a[0][0] * v[0] + a[0][1] * v[1],
        a[1][0] * v[0] + a[1][1] * v[1],
    ]
}
fn subtract(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    std::array::from_fn(|i| std::array::from_fn(|j| a[i][j] - b[i][j]))
}
fn target(
    metric: FrozenMetric,
    epoch: Option<u64>,
    assembly: AssemblyUncertainty,
) -> LinearTargetId {
    LinearTargetId::represented(
        &vec![vec![19.0 / 8.0, 13.0 / 48.0], vec![-1.0 / 32.0, 1.0 / 4.0]],
        metric,
        epoch,
        assembly,
        DeclaredStructure::Dense,
    )
    .unwrap()
}
fn synthetic_tableau() -> Rodas5pCoefficients {
    // Only an algebraic stage-row fixture, NOT a proposed or order-tested method.
    let mut c = load_rodas5p_coefficients().unwrap();
    c.gamma = 0.5;
    c.gamma_rows[1] = 0.75;
    c.gamma_matrix[(1, 0)] = -2.0 / 3.0;
    c
}
fn context<'a>(
    t: &'a LinearTargetId,
    c: &'a Rodas5pCoefficients,
    q: &'a FrozenMetric,
    y: &'a [f64],
) -> AttemptContext<'a> {
    AttemptContext::bind(
        identity(t.model_epoch()),
        t,
        c,
        q,
        0.0,
        0.25,
        y,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .unwrap()
}
fn close(a: f64, b: f64) {
    assert!(
        (a - b).abs() <= 4e-15 * (1.0 + a.abs().max(b.abs())),
        "{a} != {b}"
    );
}

#[test]
fn target_used_all_five_ports_match_independent_rational_oracle() {
    let o = oracle();
    let i = &o["inputs"];
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let q = FrozenMetric::new(&[5.0, 7.0]).unwrap();
    let t = target(m, Some(1), AssemblyUncertainty::Exact);
    let y = [0.0; 2];
    let ctx = context(&t, &c, &q, &y);
    let dl = subtract(matrix(&i["L_target"]), matrix(&i["L_used"]));
    let dm = subtract(matrix(&i["M_target"]), matrix(&i["M_used"]));
    let k0 = vector(&i["k_previous"]);
    let ki = vector(&i["k_candidate"]);
    let df =
        std::array::from_fn::<_, 2, _>(|j| vector(&i["f_target"])[j] - vector(&i["f_used"])[j]);
    let dft =
        std::array::from_fn::<_, 2, _>(|j| vector(&i["ft_target"])[j] - vector(&i["ft_used"])[j]);
    let dl0 = multiply(dl, k0);
    let dli = multiply(dl, ki);
    let dmi = multiply(dm, ki);
    let actions: [&[f64]; 2] = [&dl0, &dli];
    let used = vector(&o["used_residual"]);
    let mut owner = DefectOwner::new(&ctx, 1).unwrap();
    let out = target_residual_from_point_defects(
        &ctx,
        1,
        &used,
        ResidualSign::RhsMinusLhs,
        PointDefects {
            delta_f: &df,
            delta_ft: &dft,
            delta_l_actions: &actions,
            delta_m_action: &dmi,
        },
        &mut owner,
    )
    .unwrap();
    let expected = vector(&o["target_residual"]);
    let d = matrix(&o["target_pencil"]);
    let rhs = vector(&o["target_rhs"]);
    let dk = multiply(d, ki);
    for j in 0..2 {
        close(out.values()[j], expected[j]);
        close(out.values()[j], rhs[j] - dk[j]);
    }
    for (port, key) in [
        (DefectPort::Model, "model"),
        (DefectPort::TimeDerivative, "time_derivative"),
        (DefectPort::PriorOperator, "operator_offdiagonal"),
        (DefectPort::DiagonalOperator, "operator_diagonal"),
        (DefectPort::Mass, "mass"),
    ] {
        let expected = vector(&o["defect_terms"][key]);
        for j in 0..2 {
            close(out.term(port)[j], expected[j]);
        }
    }
    assert_eq!(out.context().identity(), ctx.identity());
    assert_eq!(out.stage(), 1);
    assert_eq!(
        out.enclosure_unavailable(),
        MissingWitness::PointDefectEnclosure
    );
    assert!(
        out.term(DefectPort::DiagonalOperator)
            .iter()
            .any(|v| v.abs() > 0.01)
    );
    assert!(out.term(DefectPort::Mass).iter().any(|v| v.abs() > 0.1));
}

#[test]
fn same_target_is_identity_and_duplicate_injection_is_rejected() {
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let t = target(m, None, AssemblyUncertainty::Exact);
    let y = [0.0; 2];
    let ctx = context(&t, &c, &m, &y);
    let z = [0.0; 2];
    let acts: [&[f64]; 1] = [&z];
    let used = [0.125, -0.75];
    let mut owner = DefectOwner::new(&ctx, 0).unwrap();
    let make = || PointDefects {
        delta_f: &z,
        delta_ft: &z,
        delta_l_actions: &acts,
        delta_m_action: &z,
    };
    let out = target_residual_from_point_defects(
        &ctx,
        0,
        &used,
        ResidualSign::RhsMinusLhs,
        make(),
        &mut owner,
    )
    .unwrap();
    assert_eq!(out.values(), used);
    assert_eq!(
        target_residual_from_point_defects(
            &ctx,
            0,
            &used,
            ResidualSign::RhsMinusLhs,
            make(),
            &mut owner
        )
        .unwrap_err(),
        ContextError::DuplicateDefect
    );
}

#[test]
fn wrong_sign_needs_explicit_adapter() {
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let t = target(m, None, AssemblyUncertainty::Exact);
    let y = [0.0; 2];
    let ctx = context(&t, &c, &m, &y);
    let z = [0.0; 2];
    let acts: [&[f64]; 1] = [&z];
    let raw = [0.125, -0.75];
    let mut owner = DefectOwner::new(&ctx, 0).unwrap();
    let make = || PointDefects {
        delta_f: &z,
        delta_ft: &z,
        delta_l_actions: &acts,
        delta_m_action: &z,
    };
    assert_eq!(
        target_residual_from_point_defects(
            &ctx,
            0,
            &raw,
            ResidualSign::LhsMinusRhs,
            make(),
            &mut owner
        )
        .unwrap_err(),
        ContextError::WrongResidualSign
    );
    let mut canonical = [0.0; 2];
    canonicalize_residual_into(&raw, ResidualSign::LhsMinusRhs, &mut canonical).unwrap();
    let out = target_residual_from_point_defects(
        &ctx,
        0,
        &canonical,
        ResidualSign::RhsMinusLhs,
        make(),
        &mut owner,
    )
    .unwrap();
    assert_eq!(out.values(), [-0.125, 0.75]);
}

#[test]
fn mismatched_epoch_operator_metrics_tableau_and_domain_have_specific_errors() {
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let t = target(m, Some(1), AssemblyUncertainty::Exact);
    let y = [0.0; 2];
    let ctx = context(&t, &c, &m, &y);
    let epoch = target(m, Some(2), AssemblyUncertainty::Exact);
    let stale = context(&epoch, &c, &m, &y);
    assert_eq!(ctx.validate_current(&stale), Err(ContextError::StaleEpoch));
    let other = LinearTargetId::represented(
        &[
            vec![29.0 / 16.0, 19.0 / 120.0],
            vec![-1.0 / 40.0, 17.0 / 48.0],
        ],
        m,
        Some(1),
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .unwrap();
    assert_eq!(
        ctx.validate_current(&context(&other, &c, &m, &y)),
        Err(ContextError::OperatorMismatch)
    );
    let q = FrozenMetric::new(&[5.0, 7.0]).unwrap();
    assert_eq!(
        ctx.validate_current(&context(&t, &c, &q, &y)),
        Err(ContextError::MetricMismatch)
    );
    let mut changed = c.clone();
    changed.btilde[0] += 1.0;
    assert_eq!(
        ctx.validate_current(&context(&t, &changed, &m, &y)),
        Err(ContextError::TableauMismatch)
    );
    let mut id = identity(Some(1));
    id.callback_domain += 1;
    let domain = AttemptContext::bind(
        id,
        &t,
        &c,
        &m,
        0.0,
        0.25,
        &y,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .unwrap();
    assert_eq!(
        ctx.validate_current(&domain),
        Err(ContextError::DomainMismatch)
    );
    id = identity(Some(1));
    id.attempt += 1;
    let attempt = AttemptContext::bind(
        id,
        &t,
        &c,
        &m,
        0.0,
        0.25,
        &y,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .unwrap();
    assert_eq!(
        ctx.validate_current(&attempt),
        Err(ContextError::AttemptMismatch)
    );
}

#[test]
fn complete_target_assembly_and_structure_are_checked_before_core_witness() {
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let exact = target(m, None, AssemblyUncertainty::Exact);
    let uncertain = target(m, None, AssemblyUncertainty::EntrywiseAbs(0.01));
    let witness = ResidualGainWitness::new(exact).unwrap();
    let y = [0.0; 2];
    let ctx = context(&uncertain, &c, &m, &y);
    assert_eq!(
        ctx.certify_stage(&ctx, 0, &witness, &[1.0, 1.0], &[0.0, 0.0])
            .unwrap_err(),
        ContextError::AssemblyMismatch
    );
    let altered = LinearTargetId::represented(
        &vec![vec![19.0 / 8.0, 13.0 / 48.0], vec![-1.0 / 32.0, 1.0 / 4.0]],
        m,
        None,
        AssemblyUncertainty::Exact,
        DeclaredStructure::IsolatedBlocks(vec![(0, 2)]),
    )
    .unwrap();
    let ctx = context(&altered, &c, &m, &y);
    assert_eq!(
        ctx.certify_stage(&ctx, 0, &witness, &[1.0, 1.0], &[0.0, 0.0])
            .unwrap_err(),
        ContextError::StructureMismatch
    );
}

#[test]
fn current_rhs_candidate_recomputed_and_retained_without_stale_gain_reuse() {
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let t = target(m, None, AssemblyUncertainty::Exact);
    let witness = ResidualGainWitness::new(t.clone()).unwrap();
    let y = [0.0; 2];
    let ctx = context(&t, &c, &m, &y);
    let a = [1.0, 1.0];
    let b = [2.0, -1.0];
    let zero = [0.0; 2];
    let first = ctx.certify_stage(&ctx, 0, &witness, &a, &zero).unwrap();
    let second = ctx.certify_stage(&ctx, 0, &witness, &b, &zero).unwrap();
    assert!(first.evidence().is_verified());
    assert!(second.evidence().is_verified());
    assert_eq!(second.rhs(), b);
    assert_eq!(second.candidate(), zero);
    assert!(std::ptr::eq(second.context(), &ctx));
    let f = first.evidence().as_verified().unwrap();
    let s = second.evidence().as_verified().unwrap();
    assert_ne!(f.correction_intervals(), s.correction_intervals());
    assert_ne!(f.wrms_upper(), s.wrms_upper());
}

#[test]
fn mass_representation_shifted_identity_and_singular_target_are_distinct() {
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let t = target(m, None, AssemblyUncertainty::Exact);
    let y = [0.0; 2];
    let ctx = context(&t, &c, &m, &y);
    assert_eq!(ctx.pencil_semantics(), PencilSemantics::RepresentedMatrix);
    // Reuse the native scalar shifted operator: no fifth operator dataset.
    let native_c = load_rodas5p_coefficients().unwrap();
    let native_m = FrozenMetric::new(&[1.0]).unwrap();
    let shifted = native_target(&native_c, native_m, None);
    let native_y = [1.0];
    let shifted_ctx = context(&shifted, &native_c, &native_m, &native_y);
    assert_eq!(
        shifted_ctx.pencil_semantics(),
        PencilSemantics::ShiftedIdentityMass
    );
    let witness = ResidualGainWitness::new(shifted.clone()).unwrap();
    assert_eq!(
        ctx.certify_stage(&ctx, 0, &witness, &[1.0; 2], &[0.0; 2])
            .unwrap_err(),
        ContextError::TargetKindMismatch
    );
    // A pencil can be regular as a polynomial but singular at the current shift.
    let singular = LinearTargetId::represented(
        &[vec![1.0, 0.0], vec![0.0, 0.0]],
        m,
        None,
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .unwrap();
    assert!(ResidualGainWitness::new(singular).is_err());
    // The singular M in the independent fixture is NOT a singular D.
    assert!(ResidualGainWitness::new(t).is_ok());
}

#[test]
fn invalid_bounds_inputs_and_forward_step_are_rejected() {
    assert_eq!(validate_bound(-1.0), Err(ContextError::NegativeBound));
    for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(validate_bound(x), Err(ContextError::NonfiniteBound));
    }
    assert_eq!(validate_bound(0.0), Ok(()));
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let t = target(m, None, AssemblyUncertainty::Exact);
    let y = [0.0; 2];
    for h in [0.0, -0.25, f64::INFINITY] {
        assert_eq!(
            AttemptContext::bind(
                identity(None),
                &t,
                &c,
                &m,
                0.0,
                h,
                &y,
                ArithmeticSemantics::RepresentedBinary64
            )
            .unwrap_err(),
            ContextError::InvalidStep
        );
    }
    assert_eq!(
        AttemptContext::bind(
            identity(None),
            &t,
            &c,
            &m,
            f64::NAN,
            0.25,
            &y,
            ArithmeticSemantics::RepresentedBinary64
        )
        .unwrap_err(),
        ContextError::InvalidTime
    );
}

#[test]
fn nonfinite_translation_does_not_consume_owner_or_clamp_bound() {
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let t = target(m, None, AssemblyUncertainty::Exact);
    let y = [0.0; 2];
    let ctx = context(&t, &c, &m, &y);
    let z = [0.0; 2];
    let acts: [&[f64]; 1] = [&z];
    let huge = [f64::MAX; 2];
    let mut owner = DefectOwner::new(&ctx, 0).unwrap();
    let bad = PointDefects {
        delta_f: &z,
        delta_ft: &z,
        delta_l_actions: &acts,
        delta_m_action: &[-f64::MAX; 2],
    };
    assert_eq!(
        target_residual_from_point_defects(
            &ctx,
            0,
            &huge,
            ResidualSign::RhsMinusLhs,
            bad,
            &mut owner
        )
        .unwrap_err(),
        ContextError::NonfiniteBound
    );
    let good = PointDefects {
        delta_f: &z,
        delta_ft: &z,
        delta_l_actions: &acts,
        delta_m_action: &z,
    };
    assert!(
        target_residual_from_point_defects(
            &ctx,
            0,
            &z,
            ResidualSign::RhsMinusLhs,
            good,
            &mut owner
        )
        .is_ok()
    );
}

#[test]
fn point_evidence_is_not_promoted_and_distinct_norm_gain_is_unavailable() {
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let q = FrozenMetric::new(&[5.0, 7.0]).unwrap();
    let t = target(m, None, AssemblyUncertainty::Exact);
    let witness = ResidualGainWitness::new(t.clone()).unwrap();
    let y = [0.0; 2];
    let ctx = context(&t, &c, &q, &y);
    let rhs = [1.0; 2];
    let candidate = [0.0; 2];
    let checked = ctx
        .certify_stage(&ctx, 0, &witness, &rhs, &candidate)
        .unwrap();
    assert!(checked.evidence().is_verified());
    assert_eq!(
        checked.inverse_gain_inf(),
        Err(MissingWitness::NormTransportUnavailable)
    );
    let same = context(&t, &c, &m, &y);
    assert!(
        same.certify_stage(&same, 0, &witness, &rhs, &candidate)
            .unwrap()
            .inverse_gain_inf()
            .unwrap()
            > 0.0
    );
    let points = AttemptContext::bind(
        identity(None),
        &t,
        &c,
        &m,
        0.0,
        0.25,
        &y,
        ArithmeticSemantics::PointCallbacks,
    )
    .unwrap();
    assert_eq!(
        points
            .certify_stage(&points, 0, &witness, &rhs, &candidate)
            .unwrap_err(),
        ContextError::ArithmeticUnverified
    );
    let undeclared = target(m, None, AssemblyUncertainty::Undeclared);
    let estimate_witness = ResidualGainWitness::new(undeclared.clone()).unwrap();
    let estimate_ctx = context(&undeclared, &c, &m, &y);
    let estimate = estimate_ctx
        .certify_stage(&estimate_ctx, 0, &estimate_witness, &rhs, &candidate)
        .unwrap();
    assert!(matches!(estimate.evidence(), GainEvidence::Estimated(_)));
}

fn config() -> LinearSolverConfig {
    LinearSolverConfig {
        method: LinearMethod::Gmres,
        restart: 2,
        maxiter: 8,
        preconditioner: PreconditionerKind::None,
        ..LinearSolverConfig::default()
    }
}
fn native_target(c: &Rodas5pCoefficients, m: FrozenMetric, epoch: Option<u64>) -> LinearTargetId {
    LinearTargetId::shifted(
        &[vec![-2.0]],
        0.25,
        c.gamma,
        m,
        epoch,
        AssemblyUncertainty::Undeclared,
        DeclaredStructure::Dense,
    )
    .unwrap()
}

#[test]
fn native_observer_receives_actual_inputs_survives_finish_and_preserves_work() {
    let (problem, y) = scalar_linear_problem(-2.0, 1.0);
    let c = load_rodas5p_coefficients().unwrap();
    let m = FrozenMetric::new(&[1.0]).unwrap();
    let t = native_target(&c, m, None);
    let ctx = context(&t, &c, &m, &y);
    let mut observer = NativeAttemptObserver::new(&ctx, &problem);
    let mut base_work = WorkCounters::default();
    let base = sequential_matrix_free_step_with_inner_forcing(
        &problem,
        0.0,
        &y,
        0.25,
        &config(),
        None,
        1e-8,
        1e-4,
        true,
        &mut base_work,
    )
    .unwrap();
    let mut observed_work = WorkCounters::default();
    let observed = sequential_matrix_free_step_with_inner_forcing_and_frg_observer(
        &problem,
        0.0,
        &y,
        0.25,
        &config(),
        None,
        1e-8,
        1e-4,
        true,
        StageSolveAccounting::default(),
        &mut observer,
        &mut observed_work,
    )
    .unwrap();
    assert_eq!(observer.error(), None);
    assert!(observer.completed());
    assert!(observer.accepted());
    assert_eq!(observed.step.y_new, base.step.y_new);
    assert_eq!(observed.step.stages, base.step.stages);
    assert_eq!(observed.step.error_vector, base.step.error_vector);
    assert_eq!(observed_work, base_work);
    assert_eq!(observer.work(), observed_work);
    assert_eq!(observer.records().len(), observed.stage_forcing.len());
    for (row, forcing) in observer.records().iter().zip(&observed.stage_forcing) {
        assert_eq!(row.stage, forcing.stage_index);
        assert_eq!(row.refinement_pass, forcing.refinement_pass);
        assert_eq!(row.reported_residual_wrms, forcing.achieved_residual_wrms);
        assert_eq!(row.target_witness, MissingWitness::NativeTargetUnbound);
        assert!(row.iteration_scales[0] > 0.0);
        if row.refinement_pass == observed.stage_forcing.last().unwrap().refinement_pass {
            assert_eq!(row.candidate[0], observed.step.stages[row.stage][0]);
        }
    }
    assert!(observer.epoch_reads() >= 2);
    assert_eq!(
        observer.residual_enclosure_unavailable(),
        MissingWitness::NativeResidualVectorUnavailable
    );
    assert_eq!(observed_work.jacobian_builds, 0);
    assert_eq!(observed_work.direct_factorizations, 0);
    println!(
        "N02_NATIVE_WORK {}",
        serde_json::to_string(&observed_work).unwrap()
    );
    println!("N02_NATIVE_RECORDS {}", observer.records().len());
}

#[test]
fn native_stale_epoch_and_wrong_tableau_fail_diagnostic_without_changing_solver() {
    let epoch = Arc::new(AtomicU64::new(1));
    let e = epoch.clone();
    let (problem, y) = scalar_linear_problem(-2.0, 1.0);
    let problem = problem.with_model_epoch(Arc::new(move || e.load(Ordering::Relaxed)));
    let c = load_rodas5p_coefficients().unwrap();
    let m = FrozenMetric::new(&[1.0]).unwrap();
    let t = native_target(&c, m, Some(1));
    let ctx = context(&t, &c, &m, &y);
    epoch.store(2, Ordering::Relaxed);
    let mut observer = NativeAttemptObserver::new(&ctx, &problem);
    let mut w = WorkCounters::default();
    let out = sequential_matrix_free_step_with_inner_forcing_and_frg_observer(
        &problem,
        0.0,
        &y,
        0.25,
        &config(),
        None,
        1e-8,
        1e-4,
        true,
        StageSolveAccounting::default(),
        &mut observer,
        &mut w,
    )
    .unwrap();
    assert!(out.step.accepted);
    assert_eq!(observer.error(), Some(ContextError::StaleEpoch));
    assert!(observer.records().is_empty());
    epoch.store(1, Ordering::Relaxed);
    let mut altered = c.clone();
    altered.b[0] += 1.0;
    let ctx = context(&t, &altered, &m, &y);
    let mut observer = NativeAttemptObserver::new(&ctx, &problem);
    let out = sequential_matrix_free_step_with_inner_forcing_and_frg_observer(
        &problem,
        0.0,
        &y,
        0.25,
        &config(),
        None,
        1e-8,
        1e-4,
        true,
        StageSolveAccounting::default(),
        &mut observer,
        &mut w,
    )
    .unwrap();
    assert!(out.step.accepted);
    assert_eq!(observer.error(), Some(ContextError::TableauMismatch));
}

#[test]
fn native_failed_callback_keeps_actual_attempt_work() {
    let calls = Arc::new(AtomicUsize::new(0));
    let j = calls.clone();
    let problem = OdeProblem::new(
        "bounded-failure",
        1,
        Arc::new(|_, y, out| {
            out[0] = -2.0 * y[0];
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |_, _, v, out| {
            if j.fetch_add(1, Ordering::Relaxed) >= 3 {
                return Err(CoreError::NonFinite("declared test failure".into()));
            }
            out[0] = -2.0 * v[0];
            Ok(())
        })),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let c = load_rodas5p_coefficients().unwrap();
    let m = FrozenMetric::new(&[1.0]).unwrap();
    let t = native_target(&c, m, None);
    let y = [1.0];
    let ctx = context(&t, &c, &m, &y);
    let mut observer = NativeAttemptObserver::new(&ctx, &problem);
    let mut w = WorkCounters::default();
    let out = sequential_matrix_free_step_with_inner_forcing_and_frg_observer(
        &problem,
        0.0,
        &y,
        0.25,
        &config(),
        None,
        1e-8,
        1e-4,
        true,
        StageSolveAccounting::default(),
        &mut observer,
        &mut w,
    );
    assert!(out.is_err());
    assert!(!observer.completed());
    assert!(!observer.accepted());
    assert_eq!(observer.work(), w);
    assert!(w.jvp_calls > 0);
    assert_eq!(w.jvp_calls, calls.load(Ordering::Relaxed) as u64);
    println!("N02_FAILURE_WORK {}", serde_json::to_string(&w).unwrap());
}

#[test]
fn new_hot_algebra_and_verified_witness_allocate_zero_observer_adds_zero() {
    let c = synthetic_tableau();
    let m = FrozenMetric::new(&[2.0, 3.0]).unwrap();
    let t = target(m, None, AssemblyUncertainty::Exact);
    let witness = ResidualGainWitness::new(t.clone()).unwrap();
    let y = [0.0; 2];
    let ctx = context(&t, &c, &m, &y);
    let rhs = [1.0; 2];
    let z = [0.0; 2];
    let acts: [&[f64]; 1] = [&z];
    let mut owner = DefectOwner::new(&ctx, 0).unwrap();
    let (result, count) = allocations(|| {
        let a = ctx.certify_stage(&ctx, 0, &witness, &rhs, &z).unwrap();
        let b = target_residual_from_point_defects(
            &ctx,
            0,
            &rhs,
            ResidualSign::RhsMinusLhs,
            PointDefects {
                delta_f: &z,
                delta_ft: &z,
                delta_l_actions: &acts,
                delta_m_action: &z,
            },
            &mut owner,
        )
        .unwrap();
        (a, b)
    });
    assert!(result.0.evidence().is_verified());
    assert_eq!(count, 0);
    let (p, y) = scalar_linear_problem(-2.0, 1.0);
    let c = load_rodas5p_coefficients().unwrap();
    let m = FrozenMetric::new(&[1.0]).unwrap();
    let t = native_target(&c, m, None);
    let ctx = context(&t, &c, &m, &y);
    let mut observer = NativeAttemptObserver::new(&ctx, &p);
    let mut a = WorkCounters::default();
    let mut b = WorkCounters::default();
    let cfg = config();
    // Coefficients and providers are initialized before the two measured calls.
    let (base, base_alloc) = allocations(|| {
        sequential_matrix_free_step_with_inner_forcing(
            &p, 0.0, &y, 0.25, &cfg, None, 1e-8, 1e-4, true, &mut a,
        )
        .unwrap()
    });
    let (observed, observed_alloc) = allocations(|| {
        sequential_matrix_free_step_with_inner_forcing_and_frg_observer(
            &p,
            0.0,
            &y,
            0.25,
            &cfg,
            None,
            1e-8,
            1e-4,
            true,
            StageSolveAccounting::default(),
            &mut observer,
            &mut b,
        )
        .unwrap()
    });
    assert_eq!(base.step.y_new, observed.step.y_new);
    assert_eq!(base_alloc, observed_alloc);
    println!(
        "N02_ALLOCATIONS algebra_and_verified={} baseline={} observed={} incremental={}",
        count,
        base_alloc,
        observed_alloc,
        observed_alloc - base_alloc
    );
}
