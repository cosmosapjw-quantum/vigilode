//! N03 finite analytic contracts. Independent Fraction block solve is the oracle.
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
fn assert_covers(enclosure: &StageEnclosure<'_, '_, '_>, case: &Value, mode: BetaMode) {
    let upper = &case["upper_f64"];
    let key = if mode == BetaMode::DirectBlock {
        "radii_direct"
    } else {
        "radii_triangle"
    };
    for i in 0..enclosure.stage_radii().len() {
        assert!(
            enclosure.stage_radii()[i] >= upper["stage_errors_inf"][i].as_f64().unwrap(),
            "actual stage error not covered: {} stage{}",
            case["id"],
            i
        );
        assert!(
            enclosure.stage_radii()[i] >= upper[key][i].as_f64().unwrap(),
            "independent ideal recurrence not covered: {} stage{}",
            case["id"],
            i
        );
        assert!(enclosure.residual_norms()[i] >= upper["residual_inf"][i].as_f64().unwrap());
        assert!(enclosure.original_evidence(i).unwrap().is_verified());
    }
    let ctx = enclosure.context();
    for (label, output) in [
        ("main", enclosure.main(ctx).unwrap()),
        ("embedded", enclosure.embedded(ctx).unwrap()),
    ] {
        assert!(output.bound() >= upper["outputs"][label]["error_inf"].as_f64().unwrap());
        let bound_key = if mode == BetaMode::DirectBlock {
            "bound_direct"
        } else {
            "bound_triangle"
        };
        assert!(output.bound() >= upper["outputs"][label][bound_key].as_f64().unwrap());
        assert_eq!(
            output.candidates().as_ptr(),
            enclosure.candidates().as_ptr()
        );
        assert!(std::ptr::eq(output.context(), ctx));
    }
    for expected in upper["outputs"]["dense"].as_array().unwrap() {
        let theta = expected["theta"].as_f64().unwrap();
        let output = enclosure
            .dense(ctx, ThetaDomain::new(theta, theta).unwrap())
            .unwrap();
        assert!(output.bound() >= expected["error_inf"].as_f64().unwrap());
    }
}

#[test]
fn actual_tableau_is_the_exported_binary64_input() {
    let c = load_rodas5p_coefficients().unwrap();
    let v: Value = serde_json::from_str(include_str!(
        "../../../research/vigilode_v03/N03/ACTUAL_TABLEAU.json"
    ))
    .unwrap();
    assert_eq!(c.gamma.to_bits(), v["gamma"].as_f64().unwrap().to_bits());
    for i in 0..8 {
        for (name, row) in [
            ("alpha", c.alpha.row(i)),
            ("gamma_matrix", c.gamma_matrix.row(i)),
        ] {
            for j in 0..8 {
                assert_eq!(
                    row[j].to_bits(),
                    v[name][i][j].as_f64().unwrap().to_bits(),
                    "{} {} {}",
                    name,
                    i,
                    j
                );
            }
        }
        assert_eq!(c.b[i].to_bits(), v["b"][i].as_f64().unwrap().to_bits());
        assert_eq!(
            c.btilde[i].to_bits(),
            v["btilde"][i].as_f64().unwrap().to_bits()
        );
    }
    for i in 0..3 {
        for j in 0..8 {
            assert_eq!(
                c.dense_d[(i, j)].to_bits(),
                v["dense_d"][i][j].as_f64().unwrap().to_bits()
            );
        }
    }
}

#[test]
fn affine_full_block_oracle_is_enclosed_across_fixed_sweep() {
    for id in [
        "affine_h_half",
        "affine_h_quarter",
        "affine_h_eighth",
        "conditioning_q_one",
        "conditioning_q_sixteenth",
        "candidate_perturbation",
    ] {
        with_affine(id, |case, model, k, witness| {
            let direct = model
                .enclose(model.context(), k, witness, BetaMode::DirectBlock)
                .unwrap();
            let triangle = model
                .enclose(model.context(), k, witness, BetaMode::Triangle)
                .unwrap();
            assert_covers(&direct, case, BetaMode::DirectBlock);
            assert_covers(&triangle, case, BetaMode::Triangle);
            assert!(
                direct
                    .gain_origins()
                    .iter()
                    .all(|g| *g == GainOrigin::ExistingWitness)
            );
            println!(
                "N03_CASE {}",
                serde_json::json!({"id":id,"h":model.context().h(),
                "gain":direct.gains()[0],"eta0":direct.residual_norms()[0],
                "stage_radii_direct":direct.stage_radii(),"stage_radii_triangle":triangle.stage_radii(),
                "main_error":case["upper_f64"]["outputs"]["main"]["error_inf"],
                "main_bound_direct":direct.main(model.context()).unwrap().bound(),
                "main_bound_triangle":triangle.main(model.context()).unwrap().bound(),
                "work":direct.work()})
            );
        });
    }
}

#[test]
fn nonlinear_binary64_and_original_rational_fixtures_are_distinguished() {
    let root = oracle();
    let original = selected(&root, "nonlinear_original_q");
    assert_eq!(original["exact"]["radii_triangle"][0], "1/360");
    assert_ne!(
        original["exact"]["radii_triangle"][0],
        selected(&root, "nonlinear_binary64")["exact"]["radii_triangle"][0]
    );
    with_quadratic(polynomial_domain(), false, |case, model, k, witness| {
        let direct = model
            .enclose(model.context(), k, witness, BetaMode::DirectBlock)
            .unwrap();
        let triangle = model
            .enclose(model.context(), k, witness, BetaMode::Triangle)
            .unwrap();
        assert_covers(&direct, case, BetaMode::DirectBlock);
        assert_covers(&triangle, case, BetaMode::Triangle);
        assert!(
            direct
                .gain_origins()
                .iter()
                .all(|g| *g == GainOrigin::ScalarTargetInverse)
        );
        assert!(direct.gains().iter().all(|g| *g == 0.5));
        println!(
            "N03_POLYNOMIAL {}",
            serde_json::json!({"stage_radii_direct":direct.stage_radii(),"stage_radii_triangle":triangle.stage_radii(),
            "main_bound_direct":direct.main(model.context()).unwrap().bound(),"embedded_bound_direct":direct.embedded(model.context()).unwrap().bound(),
            "work":direct.work()})
        );
    });
}

#[test]
fn direct_blocks_retain_affine_cancellation() {
    with_affine("affine_h_quarter", |_, model, k, witness| {
        let direct = model
            .enclose(model.context(), k, witness, BetaMode::DirectBlock)
            .unwrap();
        let triangle = model
            .enclose(model.context(), k, witness, BetaMode::Triangle)
            .unwrap();
        assert!(direct.beta(1).unwrap()[0] < triangle.beta(1).unwrap()[0]);
        assert!(
            direct.main(model.context()).unwrap().bound()
                < triangle.main(model.context()).unwrap().bound()
        );
    });
}

#[test]
fn main_embedded_and_dense_rows_have_no_extra_h_or_redifferencing() {
    with_affine("affine_h_quarter", |_, model, k, witness| {
        let out = model
            .enclose(model.context(), k, witness, BetaMode::DirectBlock)
            .unwrap();
        let ctx = model.context();
        let c = ctx.tableau();
        out.check_row(ctx, OutputKind::Main, &c.b).unwrap();
        out.check_row(ctx, OutputKind::Embedded, &c.btilde).unwrap();
        let wrong_h: Vec<_> = c.b.iter().map(|x| ctx.h() * x).collect();
        let wrong_bt: Vec<_> = c.b.iter().zip(&c.btilde).map(|(a, b)| a - b).collect();
        assert_eq!(
            out.check_row(ctx, OutputKind::Main, &wrong_h),
            Err(FailureReason::ReadoutRowMismatch)
        );
        assert_eq!(
            out.check_row(ctx, OutputKind::Embedded, &wrong_bt),
            Err(FailureReason::ReadoutRowMismatch)
        );
        let main = out.main(ctx).unwrap();
        let embedded = out.embedded(ctx).unwrap();
        assert_ne!(main.coefficients(), embedded.coefficients());
        let zero = out.dense(ctx, ThetaDomain::new(0.0, 0.0).unwrap()).unwrap();
        let one = out.dense(ctx, ThetaDomain::new(1.0, 1.0).unwrap()).unwrap();
        assert_eq!(zero.bound(), 0.0);
        assert_eq!(one.coefficients(), main.coefficients());
        assert_eq!(one.bound(), main.bound());
    });
}

#[test]
fn dense_intervals_are_bound_to_the_declared_theta_domain() {
    with_affine("affine_h_quarter", |case, model, k, witness| {
        let out = model
            .enclose(model.context(), k, witness, BetaMode::DirectBlock)
            .unwrap();
        for (lo, hi) in [(0.0, 1.0), (0.0, 0.5), (0.5, 1.0), (0.25, 0.75)] {
            let domain = ThetaDomain::new(lo, hi).unwrap();
            let b = out.dense(model.context(), domain).unwrap();
            b.covers(domain).unwrap();
            assert_eq!(b.dense_coefficient_interval_operations(), 72);
            for x in case["upper_f64"]["outputs"]["dense"].as_array().unwrap() {
                let theta = x["theta"].as_f64().unwrap();
                if theta >= lo && theta <= hi {
                    assert!(b.bound() >= x["error_inf"].as_f64().unwrap());
                }
            }
        }
        let b = out
            .dense(model.context(), ThetaDomain::new(0.0, 0.5).unwrap())
            .unwrap();
        assert_eq!(
            b.covers(ThetaDomain::new(0.75, 0.75).unwrap()),
            Err(FailureReason::ThetaDomainMismatch)
        );
        for (lo, hi) in [(-0.1, 0.5), (0.0, 1.1), (0.7, 0.5), (f64::NAN, 0.5)] {
            assert_eq!(
                ThetaDomain::new(lo, hi),
                Err(FailureReason::InvalidThetaDomain)
            );
        }
    });
}

#[test]
fn missing_tube_reports_first_stage_and_actual_partial_work() {
    with_quadratic(None, false, |_, model, k, witness| {
        let fail = model
            .enclose(model.context(), k, witness, BetaMode::DirectBlock)
            .unwrap_err();
        assert_eq!(fail.stage, Some(0));
        assert_eq!(fail.reason, FailureReason::MissingTube);
        assert_eq!(fail.work.derivative_interval_evaluations, 1);
        assert_eq!(fail.work.rhs_interval_evaluations, 0);
        assert_eq!(fail.work.target_witness_calls, 0);
        assert_eq!(fail.work.l_applications, 2);
    });
}

#[test]
fn tube_uses_prior_radii_and_exact_argument_assembly() {
    with_quadratic(
        Some(Interval::new(1.0 / 3.0 - 0.0001, 1.0 / 3.0 + 0.0001).unwrap()),
        false,
        |_, model, k, witness| {
            let fail = model
                .enclose(model.context(), k, witness, BetaMode::DirectBlock)
                .unwrap_err();
            assert_eq!(fail.stage, Some(1));
            assert_eq!(fail.reason, FailureReason::TubeOutsideDomain);
            assert_eq!(fail.work.rhs_interval_evaluations, 1);
            assert_eq!(fail.work.target_witness_calls, 1);
        },
    );
    with_quadratic(polynomial_domain(), false, |_, model, k, witness| {
        let out = model
            .enclose(model.context(), k, witness, BetaMode::DirectBlock)
            .unwrap();
        assert_eq!(out.argument_radii()[0], 0.0);
        for i in 0..3 {
            let argument = out.argument(i).unwrap()[0];
            let tube = out.tube(i).unwrap()[0];
            assert!(tube.lo <= argument.lo && tube.hi >= argument.hi);
        }
        assert!(out.argument(2).unwrap()[0].lo < out.argument(2).unwrap()[0].hi);
    });
}

#[test]
fn nonfinite_and_overflow_are_specific_failures() {
    with_affine("affine_h_quarter", |_, model, k, witness| {
        let mut bad = k.to_vec();
        bad[0][0] = f64::NAN;
        assert_eq!(
            model
                .enclose(model.context(), &bad, witness, BetaMode::DirectBlock)
                .unwrap_err()
                .reason,
            FailureReason::NonfiniteInput
        );
        bad[0][0] = f64::MAX;
        assert_eq!(
            model
                .enclose(model.context(), &bad, witness, BetaMode::DirectBlock)
                .unwrap_err()
                .reason,
            FailureReason::ArithmeticOverflow
        );
    });
}

#[test]
fn current_context_and_norm_mismatches_do_not_reuse_evidence() {
    with_affine("affine_h_quarter", |case, model, k, witness| {
        let ctx = model.context();
        let metric = *ctx.state_metric();
        let changed_target = target(&case["input"]["D"], metric, Some(3));
        let changed = context(&changed_target, ctx.tableau(), &metric, ctx.h(), ctx.y0());
        assert_eq!(
            model
                .enclose(&changed, k, witness, BetaMode::DirectBlock)
                .unwrap_err()
                .reason,
            FailureReason::Context(ContextError::StaleEpoch)
        );
        let out = model
            .enclose(ctx, k, witness, BetaMode::DirectBlock)
            .unwrap();
        assert_eq!(
            out.main(&changed).unwrap_err(),
            FailureReason::Context(ContextError::StaleEpoch)
        );
        let equation = FrozenMetric::new(&[2.0, 3.0]).unwrap();
        let badctx = context(ctx.target(), ctx.tableau(), &equation, ctx.h(), ctx.y0());
        let badmodel = AnalyticProblem::affine(
            &badctx,
            &input_matrix(&case["input"]["J"]),
            &input_matrix(&case["input"]["L"]),
            &input_vector(&case["input"]["offset"]),
        )
        .unwrap();
        let fail = badmodel
            .enclose(&badctx, k, witness, BetaMode::DirectBlock)
            .unwrap_err();
        assert_eq!(fail.reason, FailureReason::NormTransportUnavailable);
        assert_eq!(fail.work, EnclosureWork::default());
    });
}

#[test]
fn arbitrary_point_or_uncertain_target_is_not_promoted() {
    with_affine("affine_h_quarter", |case, model, _, _| {
        let ctx = model.context();
        let pointctx = AttemptContext::bind(
            ctx.identity(),
            ctx.target(),
            ctx.tableau(),
            ctx.equation_metric(),
            ctx.t(),
            ctx.h(),
            ctx.y0(),
            ArithmeticSemantics::PointCallbacks,
        )
        .unwrap();
        let j = input_matrix(&case["input"]["J"]);
        let l = input_matrix(&case["input"]["L"]);
        let offset = input_vector(&case["input"]["offset"]);
        assert_eq!(
            AnalyticProblem::affine(&pointctx, &j, &l, &offset).unwrap_err(),
            FailureReason::Context(ContextError::ArithmeticUnverified)
        );
        let rows: Vec<Vec<f64>> = case["input"]["D"]
            .as_array()
            .unwrap()
            .iter()
            .map(input_vector)
            .collect();
        let uncertain = LinearTargetId::represented(
            &rows,
            *ctx.state_metric(),
            ctx.identity().epoch,
            AssemblyUncertainty::EntrywiseAbs(1e-12),
            DeclaredStructure::Dense,
        )
        .unwrap();
        let uctx = context(
            &uncertain,
            ctx.tableau(),
            ctx.equation_metric(),
            ctx.h(),
            ctx.y0(),
        );
        assert_eq!(
            AnalyticProblem::affine(&uctx, &j, &l, &offset).unwrap_err(),
            FailureReason::UncertainTarget
        );
    });
}

#[test]
fn scalar_gain_uses_the_actual_shift_and_frozen_coupling() {
    with_quadratic(polynomial_domain(), true, |case, model, k, witness| {
        let out = model
            .enclose(model.context(), k, witness, BetaMode::DirectBlock)
            .unwrap();
        assert_covers(&out, case, BetaMode::DirectBlock);
        assert!(
            out.gain_origins()
                .iter()
                .all(|g| *g == GainOrigin::ScalarTargetInverse)
        );
        assert_eq!(
            AnalyticProblem::quadratic(model.context(), 1.0, 0.0, 0.0, -3.0, polynomial_domain())
                .unwrap_err(),
            FailureReason::TargetCouplingMismatch
        );
    });
}

#[test]
fn represented_current_witness_and_readouts_allocate_zero_with_counted_work() {
    with_affine("affine_h_quarter", |_, model, k, witness| {
        let (out, count) = allocations(|| {
            model
                .enclose(model.context(), k, witness, BetaMode::DirectBlock)
                .unwrap()
        });
        let (_, readout_count) = allocations(|| {
            let _ = out.main(model.context()).unwrap();
            let _ = out.embedded(model.context()).unwrap();
            let _ = out
                .dense(model.context(), ThetaDomain::new(0.0, 1.0).unwrap())
                .unwrap();
        });
        assert_eq!(count, 0);
        assert_eq!(readout_count, 0);
        let w = out.work();
        assert_eq!(w.rhs_interval_evaluations, 8);
        assert_eq!(w.derivative_interval_evaluations, 8);
        assert_eq!(w.l_applications, 7);
        assert_eq!(w.target_witness_calls, 8);
        assert_eq!(w.beta_blocks, 28);
        assert_eq!(w.scalar_inverse_setups, 0);
        println!(
            "N03_ALLOCATIONS stage_enclosure={} readouts={}",
            count, readout_count
        );
        println!("N03_WORK {}", serde_json::to_string(&w).unwrap());
    });
}

#[test]
fn finite_readout_overflow_after_outward_adjustment_is_rejected() {
    let mut c = load_rodas5p_coefficients().unwrap();
    c.gamma = 1.0;
    c.c = vec![0.0; 2];
    c.alpha = DenseMatrix::from_vec_rows(vec![vec![0.0; 2]; 2]).unwrap();
    c.gamma_matrix = DenseMatrix::from_vec_rows(vec![vec![1.0, 0.0], vec![0.0, 1.0]]).unwrap();
    c.b = vec![f64::MAX, 1.0];
    c.btilde = vec![0.0, 1.0];
    c.gamma_rows = vec![1.0; 2];
    c.dense_d = DenseMatrix::from_vec_rows(vec![vec![0.0; 2]; 3]).unwrap();
    let metric = FrozenMetric::new(&[1.0]).unwrap();
    let target = LinearTargetId::represented(
        &[vec![0.5]],
        metric,
        Some(2),
        AssemblyUncertainty::Exact,
        DeclaredStructure::IsolatedBlocks(vec![(0, 1)]),
    )
    .unwrap();
    let witness = ResidualGainWitness::new(target.clone()).unwrap();
    let y = [0.0];
    let ctx = context(&target, &c, &metric, 0.5, &y);
    let zero = DenseMatrix::from_vec_rows(vec![vec![0.0]]).unwrap();
    let model = AnalyticProblem::affine(&ctx, &zero, &zero, &[1.0]).unwrap();
    let k = [[0.0; 8]; 2];
    let enclosure = model
        .enclose(&ctx, &k, &witness, BetaMode::DirectBlock)
        .unwrap();
    // Exact residual = 1/2, inverse gain = 2: the final sum alone crosses MAX.
    assert_eq!(enclosure.stage_radii(), &[1.0, 1.0]);
    let result = enclosure.main(&ctx);
    if let Ok(output) = &result {
        eprintln!(
            "observed readout bound before finite-result check: {}",
            output.bound()
        );
    }
    assert_eq!(result.unwrap_err(), FailureReason::ArithmeticOverflow);
}
