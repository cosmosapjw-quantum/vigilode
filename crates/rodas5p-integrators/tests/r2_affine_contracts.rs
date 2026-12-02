use rodas5p_core::WorkCounters;
use rodas5p_integrators::frg_inner_budget::*;

#[test]
fn affine_no_zero_predictor_and_direct_current_solve() {
    let p = Pilot::new(1).unwrap();
    let mut ws = BudgetWorkspace::new_affine_economy(1, true).unwrap();
    let mut w = WorkCounters::default();
    let mut b = BudgetWork::default();
    let r = ws
        .attempt(
            &p,
            0.,
            p.initial(),
            0.01,
            1e-4,
            FrgMode::Certified { signed: false },
            1,
            &mut w,
            &mut b,
        )
        .unwrap();
    assert_eq!(r.status, Status::CertifiedForward);
    println!(
        "R3_RED {}",
        serde_json::json!({"enclosures":b.enclosures,"direct_solves":w.direct_solve_calls,"witness_calls":b.witness_calls})
    );
    assert_eq!(b.enclosures, 1, "one actual enclosure, no zero predictor");
    assert_eq!(
        w.direct_solve_calls, 8,
        "actual current triangular solve per stage"
    );
    assert_eq!(
        b.witness_calls, 0,
        "direct residual bound provenance, no fictitious witness"
    );
    assert!(r.residuals.iter().zip(r.caps).all(|(&x, y)| x <= y));
}

use rodas5p_core::residual_gain::{
    AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ShiftedTargetWorkspace,
    WitnessRejection,
};
use rodas5p_core::{DenseMatrix, load_rodas5p_coefficients};
use rodas5p_integrators::frg_attempt::{
    ArithmeticSemantics, AttemptContext, AttemptIdentity, ContextError,
};
use rodas5p_integrators::frg_stage_dual::{Goal, PreparedBudget, Row};
use rodas5p_integrators::frg_stage_enclosure::{
    AffinePrepared, AnalyticProblem, EnclosureWork, FailureReason, GainOrigin, StageVector,
    ThetaDomain,
};
use serde_json::json;
fn identity(attempt: u64, epoch: Option<u64>) -> AttemptIdentity {
    AttemptIdentity {
        source: [3; 32],
        run: 1,
        attempt,
        model: 2,
        mass: 1,
        state_space: 1,
        equation_space: 1,
        callback_domain: 1,
        epoch,
    }
}
fn mat(j: &[[f64; 8]], n: usize) -> DenseMatrix {
    DenseMatrix::new(
        n,
        n,
        j.iter().flat_map(|r| r[..n].iter().copied()).collect(),
    )
    .unwrap()
}
fn target(
    j: &[[f64; 8]],
    n: usize,
    h: f64,
    g: f64,
    m: FrozenMetric,
    epoch: Option<u64>,
) -> LinearTargetId {
    LinearTargetId::shifted(
        &j.iter().map(|r| r[..n].to_vec()).collect::<Vec<_>>(),
        h,
        g,
        m,
        epoch,
        AssemblyUncertainty::Exact,
        DeclaredStructure::Dense,
    )
    .unwrap()
}
#[test]
fn actual_prepared_interval_leaf_export_and_exact_scope_discriminators() {
    let c = load_rodas5p_coefficients().unwrap();
    println!(
        "R3_TABLEAU {}",
        json!({"gamma":c.gamma,"alpha":(0..8).map(|i|c.alpha.row(i).to_vec()).collect::<Vec<_>>(),"Gamma":(0..8).map(|i|c.gamma_matrix.row(i).to_vec()).collect::<Vec<_>>(),"b":c.b,"btilde":c.btilde,"dense":(0..3).map(|i|c.dense_d.row(i).to_vec()).collect::<Vec<_>>() })
    );
    for n in [1, 2, 4, 8] {
        for variant in 0..3 {
            let h = 0.125 * (variant + 1) as f64;
            let mut j = [[0.; 8]; 8];
            let mut y = [0.; 8];
            let mut b = [0.; 8];
            let mut scales = [1.; 8];
            for i in 0..n {
                j[i][i] = if variant == 2 {
                    0.25
                } else {
                    -1. - i as f64 / 2.
                };
                if i + 1 < n {
                    j[i][i + 1] = if i % 2 == 0 { 4. } else { -2. };
                }
                y[i] = (i + 1) as f64 / 8.;
                b[i] = -(i as f64) / 16.;
                scales[i] = (i + 1) as f64 / 2.;
            }
            let m = FrozenMetric::new(&scales[..n]).unwrap();
            let mut ws = ShiftedTargetWorkspace::new(n).unwrap();
            let tr = ws.refresh(&j[..n], h, c.gamma, m, Some(1)).unwrap();
            let old = target(&j[..n], n, h, c.gamma, m, Some(1));
            assert_eq!(tr, &old);
            let ctx = AttemptContext::bind(
                identity(1, Some(1)),
                tr,
                &c,
                &m,
                0.,
                h,
                &y[..n],
                ArithmeticSemantics::RepresentedBinary64,
            )
            .unwrap();
            let stale = AttemptContext::bind(
                identity(2, Some(1)),
                tr,
                &c,
                &m,
                0.,
                h,
                &y[..n],
                ArithmeticSemantics::RepresentedBinary64,
            )
            .unwrap();
            let a = mat(&j[..n], n);
            let p = AnalyticProblem::affine(&ctx, &a, &a, &b[..n]).unwrap();
            let mut sw = EnclosureWork::default();
            let prep = AffinePrepared::new(&p, &ctx, &mut sw).unwrap();
            assert!(matches!(
                AffinePrepared::new(&p, &stale, &mut EnclosureWork::default()),
                Err(FailureReason::Context(ContextError::AttemptMismatch))
            ));
            let mut point = vec![vec![0.; n]; 8];
            let mut ops = 0;
            for i in 0..8 {
                let (prev, tail) = point.split_at_mut(i);
                prep.solve_point(i, prev, &mut tail[0], &mut ops).unwrap();
            }
            let mut k = [[0.; 8]; 8];
            for i in 0..8 {
                k[i][..n].copy_from_slice(&point[i]);
            }
            // Deliberate nonzero residual fixture, not merely self-confirming exact candidate.
            if variant == 1 {
                k[0][0] += 0.03125;
                k[3][n - 1] -= 0.015625;
            }
            let mut ew = EnclosureWork::default();
            let e = prep.enclose(&ctx, &k, &mut ew).unwrap();
            assert!(
                e.gain_origins()
                    .iter()
                    .all(|x| *x == GainOrigin::PreparedBidiagonal)
            );
            assert!((0..8).all(|i| e.original_evidence(i).is_none()));
            assert!(matches!(
                prep.enclose(&stale, &k, &mut EnclosureWork::default()),
                Err(FailureReason::Context(ContextError::AttemptMismatch))
            ));
            let mut ell = [0.; 8];
            ell[0] = 1.;
            let plan = PreparedBudget::propose(
                &prep,
                [
                    Goal {
                        row: Row::Main,
                        covector: ell,
                        tolerance: 0.01,
                    },
                    Goal {
                        row: Row::Embedded,
                        covector: ell,
                        tolerance: 0.001,
                    },
                ],
            )
            .unwrap();
            let check = plan.recheck(&e).unwrap();
            if variant == 1 {
                assert!(!check.admitted);
            }
            let intervals = |i: usize| {
                e.residual(i)
                    .unwrap()
                    .iter()
                    .map(|v| v.as_pair())
                    .collect::<Vec<_>>()
            };
            println!(
                "R3_EXACT {}",
                json!({"n":n,"variant":variant,"h":h,"j":j,"y":&y[..n],"offset":&b[..n],"scales":&scales[..n],"candidate":k,"residual":(0..8).map(intervals).collect::<Vec<_>>(),"rhs":(0..8).map(|i|e.rhs_interval(i).unwrap().iter().map(|v|v.as_pair()).collect::<Vec<_>>()).collect::<Vec<_>>(),"radii":e.stage_radii(),"argument_radii":e.argument_radii(),"gain":e.gains(),"beta":(0..8).map(|i|e.beta(i).unwrap().to_vec()).collect::<Vec<_>>(),"eta":e.residual_norms(),"main":e.main(&ctx).unwrap().bound(),"embedded":e.embedded(&ctx).unwrap().bound(),"dense":e.dense(&ctx,ThetaDomain::new(0.5,0.5).unwrap()).unwrap().bound(),"caps":plan.targets(),"actual_majorants":check.actual_majorants,"cap_majorants":check.target_majorants,"admitted":check.admitted,"setup_work":sw,"actual_work":ew,"point_ops":ops})
            );
            let _ = e;
            let _ = prep;
            let _ = p;
            let _ = ctx;
            // Old owned target token pins descriptor, target-only workspace must refuse.
            let retained = tr.clone();
            let snapshot = serde_json::to_value(&retained).unwrap();
            assert!(matches!(
                ws.refresh(&j[..n], 2. * h, c.gamma, m, Some(2)),
                Err(WitnessRejection::TargetMismatch)
            ));
            assert_eq!(serde_json::to_value(&retained).unwrap(), snapshot);
            drop(retained);
            let next = ws.refresh(&j[..n], 2. * h, c.gamma, m, Some(2)).unwrap();
            assert_ne!(next.operator_digest(), old.operator_digest());
        }
    }
    // Exact non-bidiagonal structure is refused, as is different J/L.
    let n = 4;
    let mut j = [[0.; 8]; 4];
    for i in 0..n {
        j[i][i] = -1.;
    }
    j[0][2] = 0.125;
    let m = FrozenMetric::new(&[1.; 4]).unwrap();
    let h = 0.25;
    let y = [1.; 4];
    let a = mat(&j, n);
    let t = target(&j, n, h, c.gamma, m, None);
    let ctx = AttemptContext::bind(
        identity(1, None),
        &t,
        &c,
        &m,
        0.,
        h,
        &y,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .unwrap();
    let p = AnalyticProblem::affine(&ctx, &a, &a, &[0.; 4]).unwrap();
    assert!(matches!(
        AffinePrepared::new(&p, &ctx, &mut EnclosureWork::default()),
        Err(FailureReason::TargetCouplingMismatch)
    ));
    let b = DenseMatrix::identity(n);
    let p = AnalyticProblem::affine(&ctx, &b, &a, &[0.; 4]).unwrap();
    assert!(matches!(
        AffinePrepared::new(&p, &ctx, &mut EnclosureWork::default()),
        Err(FailureReason::TargetCouplingMismatch)
    ));
    let other = FrozenMetric::new(&[2.; 4]).unwrap();
    let ctx2 = AttemptContext::bind(
        identity(1, None),
        &t,
        &c,
        &other,
        0.,
        h,
        &y,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .unwrap();
    let p = AnalyticProblem::affine(&ctx2, &a, &a, &[0.; 4]).unwrap();
    assert!(matches!(
        AffinePrepared::new(&p, &ctx2, &mut EnclosureWork::default()),
        Err(FailureReason::NormTransportUnavailable)
    ));
    let mut c2 = c.clone();
    c2.gamma = 1.;
    let j = [[4., 0., 0., 0., 0., 0., 0., 0.]];
    let m = FrozenMetric::new(&[1.]).unwrap();
    let y = [1.];
    let t = target(&j, 1, 0.25, 1., m, None);
    let ctx = AttemptContext::bind(
        identity(1, None),
        &t,
        &c2,
        &m,
        0.,
        0.25,
        &y,
        ArithmeticSemantics::RepresentedBinary64,
    )
    .unwrap();
    let a = mat(&j, 1);
    let p = AnalyticProblem::affine(&ctx, &a, &a, &[0.]).unwrap();
    assert!(matches!(
        AffinePrepared::new(&p, &ctx, &mut EnclosureWork::default()),
        Err(FailureReason::MissingInverseGain)
    ));
}
#[test]
fn native_and_fault_permissions_preserved() {
    for id in [1, 4, 8, 9, 10] {
        let p = Pilot::new(id).unwrap();
        for mode in [
            FrgMode::Off,
            FrgMode::Observational {
                replay_permission: false,
            },
            FrgMode::Observational {
                replay_permission: true,
            },
        ] {
            let mut a = BudgetWorkspace::new_reusing(p.dimension()).unwrap();
            let mut b = BudgetWorkspace::new_affine_economy(p.dimension(), true).unwrap();
            let mut wa = WorkCounters::default();
            let mut wb = wa;
            let mut ba = BudgetWork::default();
            let mut bb = BudgetWork::default();
            let x = a
                .attempt(&p, 0., p.initial(), 0.01, 1e-4, mode, 1, &mut wa, &mut ba)
                .unwrap();
            let z = b
                .attempt(&p, 0., p.initial(), 0.01, 1e-4, mode, 1, &mut wb, &mut bb)
                .unwrap();
            assert_eq!(
                serde_json::to_value(x).unwrap(),
                serde_json::to_value(z).unwrap()
            );
            assert_eq!(wa, wb);
            assert_eq!(
                serde_json::to_value(ba).unwrap(),
                serde_json::to_value(bb).unwrap()
            );
        }
    }
    for fault in [Fault::Retryable, Fault::Fatal] {
        let p = Pilot::with_fault(1, fault).unwrap();
        let mut ws = BudgetWorkspace::new_affine_economy(1, true).unwrap();
        let mut w = WorkCounters::default();
        let mut b = BudgetWork::default();
        assert!(
            ws.attempt(
                &p,
                0.,
                p.initial(),
                0.01,
                1e-4,
                FrgMode::Certified { signed: true },
                1,
                &mut w,
                &mut b
            )
            .is_err()
        );
        assert_eq!(w.rhs_calls, 1);
        assert_eq!(b.prepared_plans, 0);
    }
}
