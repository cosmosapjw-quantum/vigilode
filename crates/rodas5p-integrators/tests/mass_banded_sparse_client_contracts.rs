//! Contracts for RL-N10: opt-in mass-matrix hook (`StageMass::{Diagonal, Banded, SparseCsc}`)
//! on `BandedTightStageLu`, `BandedTwoWayStageLu`, and `SparseLuStageClient`.

use std::sync::Arc;

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::assembly::SparsityPattern;
use rodas5p_integrators::stage_clients::{
    BandedTightStageLu, BandedTwoWayStageLu, MassDenseLuClient, SparseLuPath, SparseLuStageClient,
    StageMass, TwoWayExecution,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, BandedJacobian, FastInteriorControl, OdeProblem, OutputSchedule,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    integrate_rodas5p_fast_client_observed_with_atol,
};

fn cfg(rtol: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        rtol,
        atol: rtol * 1.0e-3,
        initial_step: 1.0e-3,
        max_attempts: 200_000,
        ..AdaptiveStepConfig::default()
    }
}

fn max_rel_err(a: &[f64], b: &[f64]) -> f64 {
    let denom = a
        .iter()
        .chain(b.iter())
        .map(|x| x.abs())
        .fold(1.0f64, f64::max);
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0f64, f64::max)
        / denom
}

/// 1D P1-FEM heat equation `M y' = K y + q(t)` with tridiagonal consistent mass
/// `M = (dx/6) * tridiag(1, 4, 1)` and stiffness `K = -(1/dx) * tridiag(-1, 2, -1)`.
fn fem_heat_problem(n: usize) -> (OdeProblem, BandedJacobian, Vec<f64>, Vec<f64>, Vec<f64>) {
    let dx = 1.0 / (n as f64 + 1.0);
    let inv_dx = 1.0 / dx;
    let m_diag = 4.0 * dx / 6.0;
    let m_off = dx / 6.0;

    // Row-major band (lower=1, upper=1): width=3, row i -> [i-1, i, i+1]
    let mut mass_band = vec![0.0; n * 3];
    let mut mass_dense = vec![0.0; n * n];
    for i in 0..n {
        mass_band[i * 3 + 1] = m_diag;
        mass_dense[i * n + i] = m_diag;
        if i > 0 {
            mass_band[i * 3] = m_off;
            mass_dense[i * n + (i - 1)] = m_off;
        }
        if i + 1 < n {
            mass_band[i * 3 + 2] = m_off;
            mass_dense[i * n + (i + 1)] = m_off;
        }
    }

    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let x = (i as f64 + 1.0) * dx;
            (std::f64::consts::PI * x).sin() + 0.3 * (2.0 * std::f64::consts::PI * x).sin()
        })
        .collect();

    let rhs = Arc::new(
        move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let yl = if i > 0 { y[i - 1] } else { 0.0 };
                let yr = if i + 1 < n { y[i + 1] } else { 0.0 };
                let x = (i as f64 + 1.0) * dx;
                let forcing = dx * (0.5 * (-t).exp() * (std::f64::consts::PI * x).sin());
                out[i] = inv_dx * (yl - 2.0 * y[i] + yr) + forcing;
            }
            Ok(())
        },
    );

    let jvp = Arc::new(
        move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let vl = if i > 0 { v[i - 1] } else { 0.0 };
                let vr = if i + 1 < n { v[i + 1] } else { 0.0 };
                out[i] = inv_dx * (vl - 2.0 * v[i] + vr);
            }
            Ok(())
        },
    );

    let dense_jac = Arc::new(move |_t: f64, _y: &[f64]| -> CoreResult<DenseMatrix> {
        let mut m = DenseMatrix::zeros(n, n);
        let s = m.as_mut_slice();
        for i in 0..n {
            s[i * n + i] = -2.0 * inv_dx;
            if i > 0 {
                s[i * n + (i - 1)] = inv_dx;
            }
            if i + 1 < n {
                s[i * n + (i + 1)] = inv_dx;
            }
        }
        Ok(m)
    });

    let partial_t = Arc::new(
        move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for (i, slot) in out.iter_mut().enumerate().take(n) {
                let x = (i as f64 + 1.0) * dx;
                *slot = -dx * (0.5 * (-t).exp() * (std::f64::consts::PI * x).sin());
            }
            Ok(())
        },
    );

    let prob = OdeProblem::new(
        "fem_heat_1d",
        n,
        rhs,
        None,
        Some(dense_jac),
        Some(jvp),
        Some(partial_t),
        false,
        None,
        None,
    )
    .expect("problem");

    let band = BandedJacobian {
        lower: 1,
        upper: 1,
        fill: Arc::new(move |_t, _y, out: &mut [f64]| {
            for i in 0..n {
                if i > 0 {
                    out[i * 3] = inv_dx;
                }
                out[i * 3 + 1] = -2.0 * inv_dx;
                if i + 1 < n {
                    out[i * 3 + 2] = inv_dx;
                }
            }
            Ok(())
        }),
    };

    (prob, band, mass_band, mass_dense, y0)
}

/// Singular index-1 MOL DAE: 1D reaction-diffusion with Dirichlet boundaries kept
/// as algebraic equations `0 = y_0 - g_L(t)` and `0 = y_{n-1} - g_R(t)`,
/// mass matrix `M = diag(0, 1, ..., 1, 0)`.
fn singular_mol_rd_dae(n: usize) -> (OdeProblem, BandedJacobian, Vec<f64>, Vec<f64>, Vec<f64>) {
    let dx = 1.0 / ((n - 1) as f64);
    let diff = 0.05 / (dx * dx);
    let mut diag = vec![1.0; n];
    diag[0] = 0.0;
    diag[n - 1] = 0.0;
    let mut mass_dense = vec![0.0; n * n];
    for i in 1..n - 1 {
        mass_dense[i * n + i] = 1.0;
    }
    let y0: Vec<f64> = (0..n)
        .map(|i| {
            let x = (i as f64) * dx;
            0.2 + 0.3 * x + 0.25 * (std::f64::consts::PI * x).sin()
        })
        .collect();

    let rhs = Arc::new(
        move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            out[0] = y[0] - (0.2 + 0.1 * (2.0 * t).sin());
            for i in 1..n - 1 {
                out[i] = diff * (y[i - 1] - 2.0 * y[i] + y[i + 1]) + 2.0 * y[i] * (1.0 - y[i]);
            }
            out[n - 1] = y[n - 1] - (0.5 + 0.1 * ((3.0 * t).cos() - 1.0));
            Ok(())
        },
    );

    let jvp = Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            out[0] = v[0];
            for i in 1..n - 1 {
                out[i] =
                    diff * (v[i - 1] - 2.0 * v[i] + v[i + 1]) + 2.0 * (1.0 - 2.0 * y[i]) * v[i];
            }
            out[n - 1] = v[n - 1];
            Ok(())
        },
    );

    let dense_jac = Arc::new(move |_t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
        let mut m = DenseMatrix::zeros(n, n);
        let s = m.as_mut_slice();
        s[0] = 1.0;
        for i in 1..n - 1 {
            s[i * n + (i - 1)] = diff;
            s[i * n + i] = -2.0 * diff + 2.0 * (1.0 - 2.0 * y[i]);
            s[i * n + (i + 1)] = diff;
        }
        s[(n - 1) * n + (n - 1)] = 1.0;
        Ok(m)
    });

    let partial_t = Arc::new(
        move |t: f64, _y: &[f64], out: &mut [f64]| -> CoreResult<()> {
            out.fill(0.0);
            out[0] = -0.2 * (2.0 * t).cos();
            out[n - 1] = 0.3 * (3.0 * t).sin();
            Ok(())
        },
    );

    let prob = OdeProblem::new(
        "singular_mol_rd_dae",
        n,
        rhs,
        None,
        Some(dense_jac),
        Some(jvp),
        Some(partial_t),
        false,
        None,
        None,
    )
    .expect("problem");

    let band = BandedJacobian {
        lower: 1,
        upper: 1,
        fill: Arc::new(move |_t, y: &[f64], out: &mut [f64]| {
            out.fill(0.0);
            out[1] = 1.0;
            for i in 1..n - 1 {
                out[i * 3] = diff;
                out[i * 3 + 1] = -2.0 * diff + 2.0 * (1.0 - 2.0 * y[i]);
                out[i * 3 + 2] = diff;
            }
            out[(n - 1) * 3 + 1] = 1.0;
            Ok(())
        }),
    };

    (prob, band, diag, mass_dense, y0)
}

fn tridiag_csc(n: usize, diag: f64, off: f64) -> (Vec<usize>, Vec<usize>, Vec<f64>) {
    let mut col_ptr = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::with_capacity(3 * n);
    let mut vals = Vec::with_capacity(3 * n);
    col_ptr.push(0);
    for j in 0..n {
        if j > 0 {
            row_idx.push(j - 1);
            vals.push(off);
        }
        row_idx.push(j);
        vals.push(diag);
        if j + 1 < n {
            row_idx.push(j + 1);
            vals.push(off);
        }
        col_ptr.push(row_idx.len());
    }
    (col_ptr, row_idx, vals)
}

fn tridiag_pattern(n: usize) -> SparsityPattern {
    let rows: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            let mut r = Vec::with_capacity(3);
            if i > 0 {
                r.push(i - 1);
            }
            r.push(i);
            if i + 1 < n {
                r.push(i + 1);
            }
            r
        })
        .collect();
    SparsityPattern::from_rows(n, &rows).expect("pattern")
}

#[test]
fn banded_and_sparse_tridiag_consistent_mass_matches_mass_dense_and_interior_dense() {
    let n = 20;
    let (prob, band, mass_band, mass_dense, y0) = fem_heat_problem(n);
    let span = (0.0, 0.25);
    let rtol = 1.0e-8;
    let adaptive = cfg(rtol);
    let schedule = OutputSchedule::new(vec![0.0, 0.25]).unwrap();
    let atol = vec![adaptive.atol; n];

    let ref_client = MassDenseLuClient::new(n, &mass_dense).expect("dense mass");
    let (ref_res, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(ref_client),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .expect("ref run");
    assert!(ref_res.observed.success);
    let y_ref = ref_res.observed.y.last().unwrap();

    // 1. BandedTightStageLu with StageMass::Banded
    let tight = BandedTightStageLu::new(n, &band)
        .unwrap()
        .with_mass(StageMass::Banded {
            lower: 1,
            upper: 1,
            values: &mass_band,
        })
        .expect("tight with_mass");
    let (tight_res, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(tight),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .expect("tight run");
    assert!(tight_res.observed.success);
    let err_tight = max_rel_err(tight_res.observed.y.last().unwrap(), y_ref);
    assert!(err_tight <= 1.0e-9, "tight banded mass err {err_tight:e}");

    // 2. BandedTwoWayStageLu (two fronts active since n=20 >= 6) with StageMass::Banded
    let twoway = BandedTwoWayStageLu::new(n, &band, TwoWayExecution::Serial)
        .unwrap()
        .with_mass(StageMass::Banded {
            lower: 1,
            upper: 1,
            values: &mass_band,
        })
        .expect("twoway with_mass");
    assert!(twoway.uses_two_fronts());
    let (tw_res, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(twoway),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .expect("twoway run");
    assert!(tw_res.observed.success);
    let err_tw = max_rel_err(tw_res.observed.y.last().unwrap(), y_ref);
    assert!(err_tw <= 1.0e-9, "twoway banded mass err {err_tw:e}");

    // 3. SparseLuStageClient with StageMass::SparseCsc
    let dx = 1.0 / (n as f64 + 1.0);
    let (cp, ri, vals) = tridiag_csc(n, 4.0 * dx / 6.0, dx / 6.0);
    let pat = tridiag_pattern(n);
    let sparse = SparseLuStageClient::with_path(&pat, SparseLuPath::default())
        .unwrap()
        .with_mass(StageMass::SparseCsc {
            col_ptr: &cp,
            row_idx: &ri,
            values: &vals,
        })
        .expect("sparse with_mass");
    let (sp_res, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(sparse),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .expect("sparse run");
    assert!(sp_res.observed.success);
    let err_sp = max_rel_err(sp_res.observed.y.last().unwrap(), y_ref);
    assert!(err_sp <= 1.0e-9, "sparse csc mass err {err_sp:e}");

    // 4. Dense output + WFilteredEnforce interior control on BandedTight & SparseLu
    let ref_dense = MassDenseLuClient::new(n, &mass_dense).unwrap();
    let ref_d = integrate_rodas5p_fast_client_dense_observed_with_interior(
        &prob,
        Box::new(ref_dense),
        span,
        &y0,
        &adaptive,
        &atol,
        FastInteriorControl::WFilteredEnforce,
    )
    .expect("ref dense");
    let sp_dense = SparseLuStageClient::with_path(&pat, SparseLuPath::default())
        .unwrap()
        .with_mass(StageMass::SparseCsc {
            col_ptr: &cp,
            row_idx: &ri,
            values: &vals,
        })
        .unwrap();
    let sp_d = integrate_rodas5p_fast_client_dense_observed_with_interior(
        &prob,
        Box::new(sp_dense),
        span,
        &y0,
        &adaptive,
        &atol,
        FastInteriorControl::WFilteredEnforce,
    )
    .expect("sparse dense");
    assert!(ref_d.fast.observed.success && sp_d.fast.observed.success);
    let mut yr = vec![0.0; n];
    let mut ys = vec![0.0; n];
    for frac in [0.25, 0.5, 0.75, 1.0] {
        let t = span.0 + frac * (span.1 - span.0);
        ref_d.segments.evaluate_into(t, &mut yr).expect("ref eval");
        sp_d.segments.evaluate_into(t, &mut ys).expect("sp eval");
        let e = max_rel_err(&ys, &yr);
        assert!(e <= 1.0e-9, "dense interior t={t} err {e:e}");
    }
}

#[test]
fn singular_index1_mol_dae_on_banded_and_sparse_clients() {
    let n = 24;
    let (prob, band, diag, mass_dense, y0) = singular_mol_rd_dae(n);
    let span = (0.0, 0.4);
    let adaptive = cfg(1.0e-7);
    let schedule = OutputSchedule::new(vec![0.0, 0.4]).unwrap();
    let atol = vec![adaptive.atol; n];

    let ref_client = MassDenseLuClient::new(n, &mass_dense).unwrap();
    let (ref_res, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(ref_client),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .expect("ref singular");
    assert!(ref_res.observed.success);
    let y_ref = ref_res.observed.y.last().unwrap();

    // BandedTight with Diagonal singular mass
    let tight = BandedTightStageLu::new(n, &band)
        .unwrap()
        .with_mass(StageMass::Diagonal(&diag))
        .unwrap();
    let (r_t, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(tight),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .expect("tight singular");
    assert!(r_t.observed.success);
    assert!(max_rel_err(r_t.observed.y.last().unwrap(), y_ref) <= 1.0e-9);

    // BandedTwoWay with Diagonal singular mass
    let tw = BandedTwoWayStageLu::new(n, &band, TwoWayExecution::Serial)
        .unwrap()
        .with_mass(StageMass::Diagonal(&diag))
        .unwrap();
    let (r_tw, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(tw),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .expect("twoway singular");
    assert!(r_tw.observed.success);
    assert!(max_rel_err(r_tw.observed.y.last().unwrap(), y_ref) <= 1.0e-9);

    // SparseLu with Diagonal singular mass
    let pat = tridiag_pattern(n);
    let sp = SparseLuStageClient::with_path(&pat, SparseLuPath::default())
        .unwrap()
        .with_mass(StageMass::Diagonal(&diag))
        .unwrap();
    let (r_sp, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(sp),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .expect("sparse singular");
    assert!(r_sp.observed.success);
    assert!(max_rel_err(r_sp.observed.y.last().unwrap(), y_ref) <= 1.0e-9);
}

#[test]
fn default_off_identity_diagonal_bit_identical_and_malformed_refusals() {
    let n = 16;
    let (prob, band, _, _, y0) = fem_heat_problem(n);
    let span = (0.0, 0.2);
    let adaptive = cfg(1.0e-6);
    let schedule = OutputSchedule::new(vec![0.0, 0.2]).unwrap();
    let atol = vec![adaptive.atol; n];
    let eye = vec![1.0; n];

    // BandedTight: None vs Diagonal(1) bit-identical
    let base_t = BandedTightStageLu::new(n, &band).unwrap();
    let mass_t = BandedTightStageLu::new(n, &band)
        .unwrap()
        .with_mass(StageMass::Diagonal(&eye))
        .unwrap();
    let (rb, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(base_t),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .unwrap();
    let (rm, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(mass_t),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .unwrap();
    assert_eq!(rb.accepted_steps, rm.accepted_steps);
    assert_eq!(rb.rejected_steps, rm.rejected_steps);
    for (a, b) in rb
        .observed
        .y
        .last()
        .unwrap()
        .iter()
        .zip(rm.observed.y.last().unwrap())
    {
        assert_eq!(a.to_bits(), b.to_bits());
    }

    // SparseLu: None vs Diagonal(1) bit-identical
    let pat = tridiag_pattern(n);
    let base_s = SparseLuStageClient::with_path(&pat, SparseLuPath::default()).unwrap();
    let mass_s = SparseLuStageClient::with_path(&pat, SparseLuPath::default())
        .unwrap()
        .with_mass(StageMass::Diagonal(&eye))
        .unwrap();
    let (rsb, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(base_s),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .unwrap();
    let (rsm, _, _) = integrate_rodas5p_fast_client_observed_with_atol(
        &prob,
        Box::new(mass_s),
        span,
        &y0,
        &adaptive,
        &schedule,
        &atol,
    )
    .unwrap();
    assert_eq!(rsb.accepted_steps, rsm.accepted_steps);
    for (a, b) in rsb
        .observed
        .y
        .last()
        .unwrap()
        .iter()
        .zip(rsm.observed.y.last().unwrap())
    {
        assert_eq!(a.to_bits(), b.to_bits());
    }

    // Refusals: mass wider than client band, out-of-pattern sparse entry, NaN
    assert!(
        BandedTightStageLu::new(n, &band)
            .unwrap()
            .with_mass(StageMass::Banded {
                lower: 2,
                upper: 1,
                values: &vec![0.0; n * 4],
            })
            .is_err()
    );
    let mut bad_diag = vec![1.0; n];
    bad_diag[3] = f64::NAN;
    assert!(
        BandedTightStageLu::new(n, &band)
            .unwrap()
            .with_mass(StageMass::Diagonal(&bad_diag))
            .is_err()
    );
    // Out-of-pattern nonzero entry (row 5, col 0) in tridiagonal sparse client
    let mut cp = vec![0usize; n + 1];
    cp[1] = 1;
    for slot in &mut cp[2..] {
        *slot = 1;
    }
    let ri = vec![5usize];
    let mv = vec![1.0f64];
    assert!(
        SparseLuStageClient::with_path(&pat, SparseLuPath::default())
            .unwrap()
            .with_mass(StageMass::SparseCsc {
                col_ptr: &cp,
                row_idx: &ri,
                values: &mv,
            })
            .is_err()
    );
    let _ = WorkCounters::default();
}
