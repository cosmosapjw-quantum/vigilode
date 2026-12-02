//! Track A1 feature extraction, symbolic report, probe, and legality contracts.

use std::f64::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rodas5p_core::{SparseDirectSolver, SparseLuPath};
use vigilode::coloring::SparsityPattern;
use vigilode::routing_a1::{
    A1Arm, A1CostModel, A1Declaration, A1FillFeature, A1Geometry, A1PolicyKind, A1ProbeInput,
    A1ProbeMode, extract_features, validate_declaration,
};
use vigilode::spatial::{DiffusionGrid, SeparablePreconditioner};
use vigilode::{CallbackError, SolveError};

const DECAY: f64 = 0.5;

struct TestGrid {
    shape: Vec<usize>,
    n: usize,
    periodic: bool,
    rows: Vec<Vec<(usize, f64)>>,
    diag: Vec<f64>,
    q: Vec<f64>,
    y0: Vec<f64>,
    diff: f64,
}

impl TestGrid {
    fn new(shape: Vec<usize>, k: f64, diff: f64, q_scale: f64, periodic: bool) -> Self {
        let n: usize = shape.iter().product();
        let d = shape.len();
        let stride: Vec<usize> = (0..d)
            .map(|a| shape[..a].iter().product::<usize>())
            .collect();
        let coord = |i: usize, a: usize| (i / stride[a]) % shape[a];
        let coeff = |i: usize| {
            if (0..d).filter(|&a| coord(i, a) >= shape[a] / 2).count() % 2 == 0 {
                2.0 / (k + 1.0)
            } else {
                2.0 * k / (k + 1.0)
            }
        };
        let mut rows = Vec::with_capacity(n);
        let mut diag = Vec::with_capacity(n);
        let mut y0 = Vec::with_capacity(n);
        let mut q = Vec::with_capacity(n);
        for i in 0..n {
            let mut row: Vec<(usize, f64)> = Vec::new();
            let mut total = DECAY;
            let mut bump = 1.0;
            let mut parity = 0usize;
            for a in 0..d {
                let j = coord(i, a);
                let h = if periodic {
                    1.0 / shape[a] as f64
                } else {
                    1.0 / (shape[a] + 1) as f64
                };
                let rate = diff / (h * h);
                if periodic {
                    bump *= (TAU * j as f64 / shape[a] as f64).cos();
                } else {
                    bump *= (PI * (j + 1) as f64 * h).sin();
                }
                parity += j;
                for side in [-1i32, 1] {
                    if !periodic && ((side < 0 && j == 0) || (side > 0 && j + 1 == shape[a])) {
                        total += rate * coeff(i);
                    } else {
                        let nj = if side < 0 {
                            (j + shape[a] - 1) % shape[a]
                        } else {
                            (j + 1) % shape[a]
                        };
                        let o = i + nj * stride[a] - j * stride[a];
                        let f = rate * 0.5 * (coeff(i) + coeff(o));
                        total += f;
                        if let Some(entry) = row.iter_mut().find(|(col, _)| *col == o) {
                            entry.1 += f;
                        } else {
                            row.push((o, f));
                        }
                    }
                }
            }
            row.sort_by_key(|x| x.0);
            rows.push(row);
            diag.push(-total);
            let amp = if periodic { 0.25 * bump } else { bump };
            y0.push(
                0.1 + amp
                    + if parity.is_multiple_of(2) {
                        0.03
                    } else {
                        -0.03
                    },
            );
            q.push(if q_scale == 0.0 {
                0.0
            } else if coord(i, 0) < shape[0] / 2 {
                q_scale * 1.125
            } else {
                q_scale * 1.875
            });
        }
        Self {
            shape,
            n,
            periodic,
            rows,
            diag,
            q,
            y0,
            diff,
        }
    }

    fn pattern(&self) -> SparsityPattern {
        let rows: Vec<Vec<usize>> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let mut cols: Vec<usize> = row.iter().map(|v| v.0).collect();
                cols.push(i);
                cols.sort_unstable();
                cols
            })
            .collect();
        SparsityPattern::from_rows(self.n, &rows).expect("valid pattern")
    }

    fn rhs(&self, y: &[f64], out: &mut [f64]) {
        for i in 0..self.n {
            let mut v = self.diag[i] * y[i];
            for &(j, a) in &self.rows[i] {
                v += a * y[j];
            }
            out[i] = v + self.q[i] * y[i] * (1.0 - y[i]);
        }
    }

    fn jvp(&self, y: &[f64], v: &[f64], out: &mut [f64]) {
        for i in 0..self.n {
            let mut val = self.diag[i] * v[i];
            for &(j, a) in &self.rows[i] {
                val += a * v[j];
            }
            out[i] = val + self.q[i] * (1.0 - 2.0 * y[i]) * v[i];
        }
    }

    fn preconditioner(&self) -> SeparablePreconditioner {
        let potential_mean: f64 = (0..self.n)
            .map(|i| -self.q[i] * (1.0 - 2.0 * self.y0[i]))
            .sum::<f64>()
            / self.n as f64;
        let rate = -DECAY - potential_mean;
        if self.periodic {
            DiffusionGrid::periodic_box::<2>(
                [self.shape[0], self.shape[1]],
                [1.0, 1.0],
                [self.diff, self.diff],
            )
            .unwrap()
            .separable_stages(rate)
            .unwrap()
            .as_preconditioner()
        } else if self.shape.len() == 2 {
            let h = [
                1.0 / (self.shape[0] + 1) as f64,
                1.0 / (self.shape[1] + 1) as f64,
            ];
            SeparablePreconditioner::dirichlet_box::<2>(
                [self.shape[0], self.shape[1]],
                h,
                [self.diff, self.diff],
                rate,
            )
            .unwrap()
        } else {
            let h = [
                1.0 / (self.shape[0] + 1) as f64,
                1.0 / (self.shape[1] + 1) as f64,
                1.0 / (self.shape[2] + 1) as f64,
            ];
            SeparablePreconditioner::dirichlet_box::<3>(
                [self.shape[0], self.shape[1], self.shape[2]],
                h,
                [self.diff, self.diff, self.diff],
                rate,
            )
            .unwrap()
        }
    }
}

#[test]
fn contract_1_refuses_bad_declarations_and_wrong_pc_dim_pre_callback() {
    let g = TestGrid::new(vec![8, 10], 1.0, 0.03, 0.0, false);
    let pat = g.pattern();
    let wrong_pat = TestGrid::new(vec![6, 6], 1.0, 0.03, 0.0, false).pattern();
    let wrong_pc =
        SeparablePreconditioner::dirichlet_box::<2>([6, 6], [1.0 / 7.0; 2], [0.03; 2], -0.5)
            .unwrap();
    let good_pc = g.preconditioner();

    let rhs_calls = Arc::new(AtomicU64::new(0));
    let jvp_calls = Arc::new(AtomicU64::new(0));
    let rc = rhs_calls.clone();
    let jc = jvp_calls.clone();
    let rhs_cb = |_: f64, y: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
        rc.fetch_add(1, Ordering::Relaxed);
        g.rhs(y, out);
        Ok(())
    };
    let jvp_cb = |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
        jc.fetch_add(1, Ordering::Relaxed);
        g.jvp(y, v, out);
        Ok(())
    };

    // 1a. Mismatched pattern dimension
    let decl_bad_pat = A1Declaration {
        dimension: g.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet { shape: vec![8, 10] },
        pattern: Some(&wrong_pat),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: false,
        declared_contrast: Some(1.0),
        declared_q_scale: Some(0.0),
        representative_h: 0.01,
        t_span_len: 0.2,
    };
    assert!(matches!(
        validate_declaration(&decl_bad_pat),
        Err(SolveError::InvalidInput(_))
    ));
    assert!(matches!(
        extract_features(
            &decl_bad_pat,
            A1FillFeature::Separator,
            A1ProbeMode::OneReusableStage,
            Some(A1ProbeInput {
                t0: 0.0,
                y0: &g.y0,
                rhs: &rhs_cb,
                jvp: Some(&jvp_cb),
                pc: Some(&good_pc),
            }),
        ),
        Err(SolveError::InvalidInput(_))
    ));

    // 1b. Non-identity mass
    let decl_non_id = A1Declaration {
        dimension: g.n,
        identity_mass: false,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet { shape: vec![8, 10] },
        pattern: Some(&pat),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: false,
        declared_contrast: Some(1.0),
        declared_q_scale: Some(0.0),
        representative_h: 0.01,
        t_span_len: 0.2,
    };
    assert!(matches!(
        validate_declaration(&decl_non_id),
        Err(SolveError::InvalidInput(_))
    ));

    // 1c. Wrong PC dimension refuses pre-callback (0 callbacks)
    let decl_ok = A1Declaration {
        dimension: g.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet { shape: vec![8, 10] },
        pattern: Some(&pat),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: false,
        declared_contrast: Some(1.0),
        declared_q_scale: Some(0.0),
        representative_h: 0.01,
        t_span_len: 0.2,
    };
    assert!(matches!(
        extract_features(
            &decl_ok,
            A1FillFeature::Separator,
            A1ProbeMode::OneReusableStage,
            Some(A1ProbeInput {
                t0: 0.0,
                y0: &g.y0,
                rhs: &rhs_cb,
                jvp: Some(&jvp_cb),
                pc: Some(&wrong_pc),
            }),
        ),
        Err(SolveError::InvalidInput(_))
    ));
    assert_eq!(rhs_calls.load(Ordering::Relaxed), 0);
    assert_eq!(jvp_calls.load(Ordering::Relaxed), 0);

    // 1d. Invalid scalar parameters
    let mut bad_h = decl_ok.clone();
    bad_h.representative_h = 0.0;
    assert!(matches!(
        validate_declaration(&bad_h),
        Err(SolveError::InvalidInput(_))
    ));
    let mut bad_k = decl_ok.clone();
    bad_k.declared_contrast = Some(0.5);
    assert!(matches!(
        validate_declaration(&bad_k),
        Err(SolveError::InvalidInput(_))
    ));

    // 1e. OneReusableStage with has_separable_pc && !has_jvp falls back gracefully (0 callbacks)
    let decl_no_jvp = A1Declaration {
        has_jvp: false,
        ..decl_ok
    };
    let feat = extract_features(
        &decl_no_jvp,
        A1FillFeature::Separator,
        A1ProbeMode::OneReusableStage,
        Some(A1ProbeInput {
            t0: 0.0,
            y0: &g.y0,
            rhs: &rhs_cb,
            jvp: None,
            pc: Some(&good_pc),
        }),
    )
    .expect("graceful fallback");
    assert!(!feat.probe_executed);
    assert_eq!(feat.probe_rho_sep, None);
    assert_eq!(rhs_calls.load(Ordering::Relaxed), 0);
    assert_eq!(jvp_calls.load(Ordering::Relaxed), 0);
}

#[test]
fn contract_2_zero_norm_initial_rhs_falls_back_conservatively_without_faking_exact_sep() {
    let g = TestGrid::new(vec![8, 10], 2.0, 0.03, 1.0, false);
    let pat = g.pattern();
    let pc = g.preconditioner();
    let y0_zero = vec![0.0; g.n];
    let decl = A1Declaration {
        dimension: g.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet { shape: vec![8, 10] },
        pattern: Some(&pat),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: false,
        declared_contrast: Some(2.0),
        declared_q_scale: Some(1.0),
        representative_h: 0.01,
        t_span_len: 0.2,
    };
    let rhs_cb = |_: f64, y: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
        g.rhs(y, out);
        Ok(())
    };
    let jvp_cb = |_: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> Result<(), CallbackError> {
        g.jvp(y, v, out);
        Ok(())
    };
    let feat = extract_features(
        &decl,
        A1FillFeature::Separator,
        A1ProbeMode::OneReusableStage,
        Some(A1ProbeInput {
            t0: 0.0,
            y0: &y0_zero,
            rhs: &rhs_cb,
            jvp: Some(&jvp_cb),
            pc: Some(&pc),
        }),
    )
    .expect("zero RHS probe succeeds");
    assert!(feat.probe_executed);
    assert!(feat.probe_zero_rhs);
    assert_eq!(feat.probe_rho_sep, None);
    assert_eq!(feat.probe_rhs_calls, 1);
    assert_eq!(feat.probe_pc_apps, 0);
    assert_eq!(feat.probe_jvp_calls, 0);
    let decision = A1CostModel::default().decide(
        A1PolicyKind::CostAbstention {
            fill_feature: A1FillFeature::Separator,
            probe: A1ProbeMode::OneReusableStage,
            margin: 0.15,
        },
        &decl,
        &feat,
    );
    assert_ne!(
        decision.chosen_arm,
        A1Arm::S04Dc1,
        "non-separable zero-RHS must never fake exact 1-step DC fast-exit pricing"
    );
    assert!(
        decision
            .intervals
            .iter()
            .filter(|iv| iv.legal)
            .all(|iv| iv.low_us.is_finite() && iv.high_us.is_finite())
    );
}

#[test]
fn contract_7_illegal_baseline_and_invalid_margin_abstain_safely() {
    let g = TestGrid::new(vec![8, 10], 1.5, 0.03, 1.0, false);
    let pat = g.pattern();

    // 7a. RHS-only (!has_jvp) with no pattern: P2 is illegal, so baseline & chosen resolve to Abstain.
    let decl_rhs_only = A1Declaration {
        dimension: g.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::MatrixFreeOnly,
        pattern: None,
        has_jvp: false,
        has_separable_pc: false,
        has_separable_direct: false,
        declared_contrast: None,
        declared_q_scale: None,
        representative_h: 0.01,
        t_span_len: 0.2,
    };
    let feat_rhs = extract_features(
        &decl_rhs_only,
        A1FillFeature::Separator,
        A1ProbeMode::None,
        None,
    )
    .expect("valid rhs-only decl");
    let dec_rhs = A1CostModel::default().decide(
        A1PolicyKind::CostAbstention {
            fill_feature: A1FillFeature::Separator,
            probe: A1ProbeMode::None,
            margin: 0.15,
        },
        &decl_rhs_only,
        &feat_rhs,
    );
    assert_eq!(dec_rhs.baseline_arm, A1Arm::Abstain);
    assert_eq!(dec_rhs.chosen_arm, A1Arm::Abstain);
    assert!(dec_rhs.abstained);

    // 7b. Dense output (!endpoint_only) with no pattern: P2 is illegal, must abstain cleanly.
    let decl_dense = A1Declaration {
        has_jvp: true,
        endpoint_only: false,
        ..decl_rhs_only
    };
    let dec_dense =
        A1CostModel::default().decide(A1PolicyKind::SimpleStructural, &decl_dense, &feat_rhs);
    assert_eq!(dec_dense.baseline_arm, A1Arm::Abstain);
    assert_eq!(dec_dense.chosen_arm, A1Arm::Abstain);

    // 7c. Negative, >=1.0, or NaN margin must safely abstain to baseline.
    let decl_pat = A1Declaration {
        dimension: g.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet { shape: vec![8, 10] },
        pattern: Some(&pat),
        has_jvp: true,
        has_separable_pc: false,
        has_separable_direct: false,
        declared_contrast: Some(1.5),
        declared_q_scale: Some(1.0),
        representative_h: 0.01,
        t_span_len: 0.2,
    };
    let feat_pat = extract_features(&decl_pat, A1FillFeature::Separator, A1ProbeMode::None, None)
        .expect("valid pattern decl");
    for bad_margin in [-0.5, 1.0, 1.5, f64::NAN, f64::INFINITY] {
        let dec_bad = A1CostModel::default().decide(
            A1PolicyKind::CostAbstention {
                fill_feature: A1FillFeature::Separator,
                probe: A1ProbeMode::None,
                margin: bad_margin,
            },
            &decl_pat,
            &feat_pat,
        );
        assert!(dec_bad.abstained, "margin {bad_margin} must abstain");
        assert_eq!(dec_bad.chosen_arm, A1Arm::Rc2Banded);
    }
}

#[test]
fn contract_3_periodic_8x10_is_not_banded_and_prices_shipped_mf_fallback() {
    let g = TestGrid::new(vec![8, 10], 1.5, 0.03, 1.0, true);
    let pat = g.pattern();
    let decl = A1Declaration {
        dimension: g.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianPeriodic { shape: vec![8, 10] },
        pattern: Some(&pat),
        has_jvp: true,
        has_separable_pc: false,
        has_separable_direct: false,
        declared_contrast: Some(1.5),
        declared_q_scale: Some(1.0),
        representative_h: 0.01,
        t_span_len: 0.2,
    };
    let feat = extract_features(&decl, A1FillFeature::Separator, A1ProbeMode::None, None)
        .expect("periodic features");
    assert!(!feat.is_banded);
    assert_eq!(feat.separator_width, 16);

    let model = A1CostModel::default();
    let decision = model.decide(
        A1PolicyKind::CostAbstention {
            fill_feature: A1FillFeature::Separator,
            probe: A1ProbeMode::None,
            margin: 0.15,
        },
        &decl,
        &feat,
    );
    let rc2 = decision
        .intervals
        .iter()
        .find(|iv| iv.arm == A1Arm::Rc2Banded)
        .unwrap();
    let p2 = decision
        .intervals
        .iter()
        .find(|iv| iv.arm == A1Arm::P2)
        .unwrap();
    assert!(rc2.low_us > 5.0 * p2.high_us);
    assert!(!decision.abstained);
    assert_ne!(decision.chosen_arm, A1Arm::Rc2Banded);
}

#[test]
fn contract_4_one_reusable_stage_separates_exact_from_nonseparable_reaction() {
    let g_exact = TestGrid::new(vec![10, 12, 14], 1.0, 0.03, 0.0, false);
    let g_react = TestGrid::new(vec![10, 12, 14], 1.0, 0.015, 32.0, false);
    let pat_e = g_exact.pattern();
    let pat_r = g_react.pattern();
    let pc_e = g_exact.preconditioner();
    let pc_r = g_react.preconditioner();

    let decl_e = A1Declaration {
        dimension: g_exact.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet {
            shape: vec![10, 12, 14],
        },
        pattern: Some(&pat_e),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: false,
        declared_contrast: Some(1.0),
        declared_q_scale: Some(0.0),
        representative_h: 0.01,
        t_span_len: 0.2,
    };
    let decl_r = A1Declaration {
        dimension: g_react.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet {
            shape: vec![10, 12, 14],
        },
        pattern: Some(&pat_r),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: false,
        declared_contrast: Some(1.0),
        declared_q_scale: Some(32.0),
        representative_h: 0.01,
        t_span_len: 0.1,
    };

    let feat_e = extract_features(
        &decl_e,
        A1FillFeature::Separator,
        A1ProbeMode::OneReusableStage,
        Some(A1ProbeInput {
            t0: 0.0,
            y0: &g_exact.y0,
            rhs: &|_, y, out| {
                g_exact.rhs(y, out);
                Ok(())
            },
            jvp: Some(&|_, y, v, out| {
                g_exact.jvp(y, v, out);
                Ok(())
            }),
            pc: Some(&pc_e),
        }),
    )
    .unwrap();
    let feat_r = extract_features(
        &decl_r,
        A1FillFeature::Separator,
        A1ProbeMode::OneReusableStage,
        Some(A1ProbeInput {
            t0: 0.0,
            y0: &g_react.y0,
            rhs: &|_, y, out| {
                g_react.rhs(y, out);
                Ok(())
            },
            jvp: Some(&|_, y, v, out| {
                g_react.jvp(y, v, out);
                Ok(())
            }),
            pc: Some(&pc_r),
        }),
    )
    .unwrap();

    let rho_e = feat_e.probe_rho_sep.expect("exact rho");
    let rho_r = feat_r.probe_rho_sep.expect("react rho");
    assert!(
        rho_e <= 1.0e-12,
        "expected exact rho <= 1e-12, got {rho_e:e}"
    );
    assert!(rho_r > 1.0e-2, "expected react rho > 1e-2, got {rho_r:e}");

    let policy = A1PolicyKind::CostAbstention {
        fill_feature: A1FillFeature::Separator,
        probe: A1ProbeMode::OneReusableStage,
        margin: 0.15,
    };
    let model = A1CostModel::default();
    let dec_e = model.decide(policy, &decl_e, &feat_e);
    let dec_r = model.decide(policy, &decl_r, &feat_r);
    assert_eq!(dec_e.chosen_arm, A1Arm::S04Dc1);
    assert!(!dec_e.abstained);
    assert_ne!(
        dec_r.chosen_arm,
        A1Arm::S04Dc1,
        "must not falsely route high-q R3 to S04Dc1"
    );
}

#[test]
fn contract_5_overlapping_cost_tie_abstains_deterministically() {
    let g = TestGrid::new(vec![28, 36], 1.05, 0.03, 1.0, false);
    let pat = g.pattern();
    let pc = g.preconditioner();
    let decl = A1Declaration {
        dimension: g.n,
        identity_mass: true,
        endpoint_only: true,
        scalar_atol: true,
        geometry: A1Geometry::CartesianDirichlet {
            shape: vec![28, 36],
        },
        pattern: Some(&pat),
        has_jvp: true,
        has_separable_pc: true,
        has_separable_direct: false,
        declared_contrast: Some(1.05),
        declared_q_scale: Some(1.0),
        representative_h: 0.01,
        t_span_len: 0.2,
    };
    let feat = extract_features(
        &decl,
        A1FillFeature::Separator,
        A1ProbeMode::OneReusableStage,
        Some(A1ProbeInput {
            t0: 0.0,
            y0: &g.y0,
            rhs: &|_, y, out| {
                g.rhs(y, out);
                Ok(())
            },
            jvp: Some(&|_, y, v, out| {
                g.jvp(y, v, out);
                Ok(())
            }),
            pc: Some(&pc),
        }),
    )
    .unwrap();
    // Large margin forces interval overlap / tie with baseline
    let policy = A1PolicyKind::CostAbstention {
        fill_feature: A1FillFeature::Separator,
        probe: A1ProbeMode::OneReusableStage,
        margin: 0.50,
    };
    let model = A1CostModel::default();
    let dec = model.decide(policy, &decl, &feat);
    assert!(dec.abstained);
    assert_eq!(dec.chosen_arm, dec.baseline_arm);
    assert_eq!(dec.baseline_arm, A1Arm::Rc2Banded);
}

#[test]
fn contract_6_sparse_symbolic_report_is_real_and_non_fabricated() {
    // Small 2D grid (6x6 = 36) -> FlopThreshold selects simplicial; large 2D grid (28x36 = 1008) -> supernodal
    for (shape, expect_threshold_supernodal) in [(vec![6, 6], false), (vec![28, 36], true)] {
        let g = TestGrid::new(shape.clone(), 1.5, 0.03, 1.0, false);
        let pat = g.pattern();
        let n = pat.n();
        let mut columns: Vec<Vec<usize>> = vec![Vec::new(); n];
        for i in 0..n {
            for &j in pat.row(i) {
                columns[j].push(i);
            }
        }
        let mut col_ptr = vec![0usize];
        let mut row_idx = Vec::new();
        for col in &columns {
            row_idx.extend_from_slice(col);
            col_ptr.push(row_idx.len());
        }

        let sim = SparseDirectSolver::try_new_symbolic_with_path(
            n,
            &col_ptr,
            &row_idx,
            SparseLuPath::Simplicial,
        )
        .unwrap()
        .symbolic_report();
        assert!(!sim.selected_supernodal);
        assert!(sim.numeric_scratch_bytes > 0);
        assert!(sim.solve_scratch_bytes > 0);
        assert_eq!(sim.factor_nnz, None);

        let sup = SparseDirectSolver::try_new_symbolic_with_path(
            n,
            &col_ptr,
            &row_idx,
            SparseLuPath::Supernodal,
        )
        .unwrap()
        .symbolic_report();
        assert!(sup.selected_supernodal);
        assert!(sup.numeric_scratch_bytes > sim.numeric_scratch_bytes);
        assert!(sup.solve_scratch_bytes > 0);
        assert_eq!(sup.factor_nnz, None);

        let decl = A1Declaration {
            dimension: n,
            identity_mass: true,
            endpoint_only: true,
            scalar_atol: true,
            geometry: A1Geometry::CartesianDirichlet { shape },
            pattern: Some(&pat),
            has_jvp: true,
            has_separable_pc: false,
            has_separable_direct: false,
            declared_contrast: Some(1.5),
            declared_q_scale: Some(1.0),
            representative_h: 0.01,
            t_span_len: 0.2,
        };
        let feat = extract_features(
            &decl,
            A1FillFeature::ActualSymbolic,
            A1ProbeMode::None,
            None,
        )
        .unwrap();
        let rep = feat.symbolic_report.expect("symbolic report present");
        assert_eq!(rep.dimension, n);
        assert_eq!(rep.requested_path, SparseLuPath::FlopThreshold);
        assert_eq!(rep.selected_supernodal, expect_threshold_supernodal);
        assert!(rep.numeric_scratch_bytes > 0);
        assert!(rep.solve_scratch_bytes > 0);
        assert_eq!(rep.factor_nnz, None);
        assert!(feat.symbolic_setup_ns.is_some());
    }
}
