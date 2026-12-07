//! Suite D (`mol::v2_r2`) CSC operator exporter and VigilODE 2x2 factorial / 6T runner.

use std::f64::consts::PI;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use rodas5p_integrators::mol::v2_r2::{
    AllenCahn4Sbp, CartesianLaplacian4Sbp, GrayScott4Sbp, LineLowOrderSpdPreconditioner,
    MolLineStagePreconditioner, SphereLaplacian4Fv,
};
use rodas5p_integrators::mol::{
    AllenCahn, Boundary, CartesianGrid, CartesianLaplacian, GrayScott, MolOperator, SphereGrid,
    SphereLaplacian,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, MfPreconditionedOptions, MfStageSolvePolicy, OutputSchedule,
    RoutingOptions, integrate_rodas5p_mf_fast_observed_preconditioned,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};
use serde_json::{Value, json};
use vigilode::spatial::autonomous_mol_problem;

use crate::{RunRecord, WorkSummary};

fn write_f64_bin(path: &Path, data: &[f64]) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(data.len() * 8);
    for &v in data {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

fn write_i64_bin(path: &Path, data: &[i64]) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(data.len() * 8);
    for &v in data {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

fn cart_factor(b: Boundary, x: f64, l: f64) -> (f64, f64) {
    match b {
        Boundary::Periodic => {
            let k = 2.0 * PI / l;
            let (s, c) = (k * x).sin_cos();
            let g = s.exp();
            (g, k * k * (c * c - s) * g)
        }
        Boundary::NeumannZero => {
            let k = PI / l;
            let (s, c) = (k * x).sin_cos();
            let g = c.exp();
            (g, k * k * (s * s - c) * g)
        }
        Boundary::DirichletZero => {
            let k = PI / l;
            let (s, c) = (k * x).sin_cos();
            let e = (x / l).exp();
            (s * e, e * (-k * k * s + 2.0 * k * c / l + s / (l * l)))
        }
    }
}

fn cart_manufactured(grid: &CartesianGrid, diff: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let dims = grid.dims();
    let mut u = vec![0.0; grid.count()];
    let mut lap = vec![0.0; grid.count()];
    for cell in 0..grid.count() {
        let x = grid.centre(cell);
        let parts: Vec<(f64, f64)> = (0..dims)
            .map(|a| cart_factor(grid.boundaries()[a], x[a], grid.lengths()[a]))
            .collect();
        u[cell] = parts.iter().map(|p| p.0).product();
        lap[cell] = (0..dims)
            .map(|a| {
                let others: f64 = (0..dims).filter(|&b| b != a).map(|b| parts[b].0).product();
                diff[a] * parts[a].1 * others
            })
            .sum();
    }
    (u, lap)
}

fn extract_linear_csc(op: &dyn MolOperator, extra_diag: f64) -> (Vec<i64>, Vec<i64>, Vec<f64>) {
    let n = op.dimension();
    let zero = vec![0.0; n];
    let mut e = vec![0.0; n];
    let mut col = vec![0.0; n];
    let mut col_ptrs = Vec::with_capacity(n + 1);
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    col_ptrs.push(0i64);
    for j in 0..n {
        e[j] = 1.0;
        op.jvp_into(0.0, &zero, &e, &mut col)
            .expect("MOL linear operator jvp_into failed during export");
        e[j] = 0.0;
        col[j] += extra_diag;
        for (i, &val) in col.iter().enumerate() {
            if val != 0.0 {
                row_idx.push(i as i64);
                values.push(val);
            }
        }
        col_ptrs.push(row_idx.len() as i64);
    }
    (col_ptrs, row_idx, values)
}

#[allow(clippy::too_many_arguments)]
fn write_mol_case(
    dir: &Path,
    mol_id: &str,
    base_case: &str,
    radius: usize,
    t0: f64,
    t1: f64,
    reaction_kind: &str,
    params: Value,
    op: &dyn MolOperator,
    extra_diag: f64,
    y0: &[f64],
    forcing: Option<&[f64]>,
    exact: Option<&[f64]>,
) -> Result<(), String> {
    let n = op.dimension();
    let (col_ptrs, row_idx, values) = extract_linear_csc(op, extra_diag);
    let weights = op.structure().weights();
    let probe_y: Vec<f64> = y0
        .iter()
        .enumerate()
        .map(|(i, &v)| 0.85 * v + 0.05 * ((i as f64 + 1.0) * 0.37).sin())
        .collect();
    let probe_v: Vec<f64> = (0..n)
        .map(|i| ((i as f64 + 1.0) * 0.713).cos() / (n as f64).sqrt())
        .collect();

    write_i64_bin(&dir.join(format!("{mol_id}.col_ptrs.i64")), &col_ptrs)?;
    write_i64_bin(&dir.join(format!("{mol_id}.row_idx.i64")), &row_idx)?;
    write_f64_bin(&dir.join(format!("{mol_id}.values.f64")), &values)?;
    write_f64_bin(&dir.join(format!("{mol_id}.y0.f64")), y0)?;
    write_f64_bin(&dir.join(format!("{mol_id}.weights.f64")), weights)?;
    write_f64_bin(&dir.join(format!("{mol_id}.probe_y.f64")), &probe_y)?;
    write_f64_bin(&dir.join(format!("{mol_id}.probe_v.f64")), &probe_v)?;
    if let Some(f) = forcing {
        write_f64_bin(&dir.join(format!("{mol_id}.forcing.f64")), f)?;
    }
    if let Some(ex) = exact {
        write_f64_bin(&dir.join(format!("{mol_id}.exact.f64")), ex)?;
    }
    let meta = json!({
        "id": mol_id,
        "base_case": base_case,
        "radius": radius,
        "n": n,
        "nnz": values.len(),
        "t0": t0,
        "t1": t1,
        "t_eval": [t0, t1],
        "reaction_kind": reaction_kind,
        "params": params,
        "has_forcing": forcing.is_some(),
        "has_exact": exact.is_some(),
    });
    fs::write(
        dir.join(format!("{mol_id}.json")),
        serde_json::to_string_pretty(&meta).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())
}

pub fn export_all_mol_operators(dir: &Path) -> Result<Vec<String>, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut ids = Vec::new();

    // D1: 3D anisotropic [P, N, D] transient forced diffusion:
    //   u_t = L u - decay*u + (decay*u_star - L_exact(u_star))
    // Initial condition u(x,0) = u_star(x) + phi_eig(x), where phi_eig(x) =
    //   0.4 * cos(2*pi*x0/L0) * cos(pi*x1/L1) * sin(pi*x2/L2)
    // is an exact eigenfunction of the continuous [Periodic, NeumannZero, DirichletZero] Laplacian
    // with eigenvalue -mu_eig = -(D0*(2*pi/L0)^2 + D1*(pi/L1)^2 + D2*(pi/L2)^2).
    // Exact closed-form transient PDE truth at t1:
    //   u_exact(x, t1) = u_star(x) + exp(-(mu_eig + decay)*t1) * phi_eig(x).
    let lengths3 = [1.0, 1.2, 0.9];
    let diff3 = [0.15, 0.12, 0.18];
    let bcs3 = [
        Boundary::Periodic,
        Boundary::NeumannZero,
        Boundary::DirichletZero,
    ];
    let decay3 = 1.5;
    let t1_d1 = 0.25;
    let mu_eig = diff3[0] * (2.0 * PI / lengths3[0]).powi(2)
        + diff3[1] * (PI / lengths3[1]).powi(2)
        + diff3[2] * (PI / lengths3[2]).powi(2);
    let eig_decay = (-(mu_eig + decay3) * t1_d1).exp();
    for &(r, m) in &[(1usize, 8usize), (1, 12), (2, 8), (2, 12)] {
        let grid = CartesianGrid::new(&[m, m, m], &lengths3, &bcs3).map_err(|e| e.to_string())?;
        let (u_star, lap_star) = cart_manufactured(&grid, &diff3);
        let forcing: Vec<f64> = u_star
            .iter()
            .zip(&lap_star)
            .map(|(u, lu)| decay3 * u - lu)
            .collect();
        let phi_eig: Vec<f64> = (0..grid.count())
            .map(|c| {
                let x = grid.centre(c);
                0.4 * (2.0 * PI * x[0] / lengths3[0]).cos()
                    * (PI * x[1] / lengths3[1]).cos()
                    * (PI * x[2] / lengths3[2]).sin()
            })
            .collect();
        let y0: Vec<f64> = u_star
            .iter()
            .zip(&phi_eig)
            .map(|(u, p)| u + p)
            .collect();
        let exact: Vec<f64> = u_star
            .iter()
            .zip(&phi_eig)
            .map(|(u, p)| u + eig_decay * p)
            .collect();
        let mol_id = format!("D1_r{r}_{m}x{m}x{m}");
        if r == 1 {
            let op = CartesianLaplacian::new(grid, &diff3).map_err(|e| e.to_string())?;
            write_mol_case(
                dir,
                &mol_id,
                "D1_helmholtz_3d_pnd",
                r,
                0.0,
                t1_d1,
                "linear_forced",
                json!({"m": m, "decay": decay3, "mu_eig": mu_eig}),
                &op,
                -decay3,
                &y0,
                Some(&forcing),
                Some(&exact),
            )?;
        } else {
            let op = CartesianLaplacian4Sbp::new(grid, &diff3).map_err(|e| e.to_string())?;
            write_mol_case(
                dir,
                &mol_id,
                "D1_helmholtz_3d_pnd",
                r,
                0.0,
                t1_d1,
                "linear_forced",
                json!({"m": m, "decay": decay3, "mu_eig": mu_eig}),
                &op,
                -decay3,
                &y0,
                Some(&forcing),
                Some(&exact),
            )?;
        }
        ids.push(mol_id);
    }

    // Fine-grid 2D bilinear periodic interpolation helper for D2 & D3 PDE references (64x64 r=2)
    let interp_2d_periodic = |m_ref: usize, vals: &[f64], stride: usize, comp: usize, x: f64, y: f64| -> f64 {
        let fx = x * (m_ref as f64) - 0.5;
        let fy = y * (m_ref as f64) - 0.5;
        let ix0 = (fx.floor() as isize).rem_euclid(m_ref as isize) as usize;
        let iy0 = (fy.floor() as isize).rem_euclid(m_ref as isize) as usize;
        let ix1 = (ix0 + 1) % m_ref;
        let iy1 = (iy0 + 1) % m_ref;
        let tx = fx - fx.floor();
        let ty = fy - fy.floor();
        let at = |ix: usize, iy: usize| vals[(iy * m_ref + ix) * stride + comp];
        let v00 = at(ix0, iy0);
        let v10 = at(ix1, iy0);
        let v01 = at(ix0, iy1);
        let v11 = at(ix1, iy1);
        (1.0 - tx) * (1.0 - ty) * v00
            + tx * (1.0 - ty) * v10
            + (1.0 - tx) * ty * v01
            + tx * ty * v11
    };

    // D2: 2D Allen-Cahn (Periodic x Periodic, eps = 0.08 -> D = eps^2 = 0.0064)
    let eps = 0.08;
    let d_ac = eps * eps;
    let m_ref_2d = 48usize;
    let ac_ref_grid = CartesianGrid::new(
        &[m_ref_2d, m_ref_2d],
        &[1.0, 1.0],
        &[Boundary::Periodic, Boundary::Periodic],
    )
    .map_err(|e| e.to_string())?;
    let ac_ref_y0: Vec<f64> = (0..ac_ref_grid.count())
        .map(|c| {
            let x = ac_ref_grid.centre(c);
            0.5 * (2.0 * PI * x[0]).sin() * (2.0 * PI * x[1]).cos()
                + 0.25 * (4.0 * PI * x[0]).cos()
        })
        .collect();
    let ac_ref_op: Arc<dyn MolOperator> =
        Arc::new(AllenCahn4Sbp::new(ac_ref_grid.clone(), d_ac).map_err(|e| e.to_string())?);
    let ac_ref_ode = mol_to_ode("D2_ref", Arc::clone(&ac_ref_op))?;
    let ac_ref_pc = MolLineStagePreconditioner::pentadiagonal_linear(ac_ref_op.as_ref(), 0)
        .map_err(|e| e.to_string())?;
    let ref_adaptive = AdaptiveStepConfig {
        rtol: 1.0e-9,
        atol: 1.0e-11,
        max_attempts: 100_000,
        ..AdaptiveStepConfig::default()
    };
    let ac_ref_run = integrate_rodas5p_mf_fast_observed_preconditioned(
        &ac_ref_ode,
        (0.0, 0.5),
        &ac_ref_y0,
        &ref_adaptive,
        &OutputSchedule::new(vec![0.0, 0.5]).map_err(|e| e.to_string())?,
        MfPreconditionedOptions {
            linear: RoutingOptions::default().matrix_free,
            policy: MfStageSolvePolicy::ColumnTestedDoubling,
            preconditioner: Box::new(ac_ref_pc),
        },
    )
    .map_err(|e| e.to_string())?;
    let ac_ref_sol = ac_ref_run.result.observed.y.last().cloned().unwrap_or_default();

    for &(r, m) in &[(1usize, 24usize), (1, 32), (2, 16), (2, 24)] {
        let grid = CartesianGrid::new(
            &[m, m],
            &[1.0, 1.0],
            &[Boundary::Periodic, Boundary::Periodic],
        )
        .map_err(|e| e.to_string())?;
        let y0: Vec<f64> = (0..grid.count())
            .map(|c| {
                let x = grid.centre(c);
                0.5 * (2.0 * PI * x[0]).sin() * (2.0 * PI * x[1]).cos()
                    + 0.25 * (4.0 * PI * x[0]).cos()
            })
            .collect();
        let exact_ref: Vec<f64> = (0..grid.count())
            .map(|c| {
                let x = grid.centre(c);
                interp_2d_periodic(m_ref_2d, &ac_ref_sol, 1, 0, x[0], x[1])
            })
            .collect();
        let mol_id = format!("D2_r{r}_{m}x{m}");
        if r == 1 {
            let lap = CartesianLaplacian::new(grid, &[d_ac, d_ac]).map_err(|e| e.to_string())?;
            write_mol_case(
                dir,
                &mol_id,
                "D2_allen_cahn_2d",
                r,
                0.0,
                0.5,
                "allen_cahn",
                json!({"m": m, "eps": eps, "ref_grid": m_ref_2d}),
                &lap,
                0.0,
                &y0,
                None,
                Some(&exact_ref),
            )?;
        } else {
            let lap = CartesianLaplacian4Sbp::new(grid, &[d_ac, d_ac]).map_err(|e| e.to_string())?;
            write_mol_case(
                dir,
                &mol_id,
                "D2_allen_cahn_2d",
                r,
                0.0,
                0.5,
                "allen_cahn",
                json!({"m": m, "eps": eps, "ref_grid": m_ref_2d}),
                &lap,
                0.0,
                &y0,
                None,
                Some(&exact_ref),
            )?;
        }
        ids.push(mol_id);
    }

    // D3: 2D Gray-Scott (Periodic x Periodic) with 48x48 r=2 PDE reference
    let (du, dv, feed, kill) = (2.0e-4, 1.0e-4, 0.04, 0.06);
    let gs_ref_y0: Vec<f64> = {
        let mut v = vec![0.0; 2 * ac_ref_grid.count()];
        for c in 0..ac_ref_grid.count() {
            let x = ac_ref_grid.centre(c);
            let s = ((x[0] - 0.5).powi(2) + (x[1] - 0.5).powi(2)) / 0.04;
            let bump = (-s).exp();
            v[2 * c] = 1.0 - 0.5 * bump;
            v[2 * c + 1] = 0.25 * bump;
        }
        v
    };
    let gs_ref_op: Arc<dyn MolOperator> = Arc::new(
        GrayScott4Sbp::new(ac_ref_grid.clone(), du, dv, feed, kill).map_err(|e| e.to_string())?,
    );
    let gs_ref_ode = mol_to_ode("D3_ref", Arc::clone(&gs_ref_op))?;
    let gs_ref_pc = MolLineStagePreconditioner::pentadiagonal_linear(gs_ref_op.as_ref(), 0)
        .map_err(|e| e.to_string())?;
    let gs_ref_run = integrate_rodas5p_mf_fast_observed_preconditioned(
        &gs_ref_ode,
        (0.0, 2.0),
        &gs_ref_y0,
        &ref_adaptive,
        &OutputSchedule::new(vec![0.0, 2.0]).map_err(|e| e.to_string())?,
        MfPreconditionedOptions {
            linear: RoutingOptions::default().matrix_free,
            policy: MfStageSolvePolicy::ColumnTestedDoubling,
            preconditioner: Box::new(gs_ref_pc),
        },
    )
    .map_err(|e| e.to_string())?;
    let gs_ref_sol = gs_ref_run.result.observed.y.last().cloned().unwrap_or_default();

    for &(r, m) in &[(1usize, 24usize), (1, 32), (2, 16), (2, 24)] {
        let grid = CartesianGrid::new(
            &[m, m],
            &[1.0, 1.0],
            &[Boundary::Periodic, Boundary::Periodic],
        )
        .map_err(|e| e.to_string())?;
        let mut y0 = vec![0.0; 2 * grid.count()];
        let mut exact_ref = vec![0.0; 2 * grid.count()];
        for c in 0..grid.count() {
            let x = grid.centre(c);
            let s = ((x[0] - 0.5).powi(2) + (x[1] - 0.5).powi(2)) / 0.04;
            let bump = (-s).exp();
            y0[2 * c] = 1.0 - 0.5 * bump;
            y0[2 * c + 1] = 0.25 * bump;
            exact_ref[2 * c] = interp_2d_periodic(m_ref_2d, &gs_ref_sol, 2, 0, x[0], x[1]);
            exact_ref[2 * c + 1] = interp_2d_periodic(m_ref_2d, &gs_ref_sol, 2, 1, x[0], x[1]);
        }
        let mol_id = format!("D3_r{r}_{m}x{m}");
        // Build block-interleaved linear diffusion CSC for GrayScott (du on even, dv on odd)
        let lap_u: Box<dyn MolOperator> = if r == 1 {
            Box::new(CartesianLaplacian::new(grid.clone(), &[du, du]).map_err(|e| e.to_string())?)
        } else {
            Box::new(
                CartesianLaplacian4Sbp::new(grid.clone(), &[du, du]).map_err(|e| e.to_string())?,
            )
        };
        let lap_v: Box<dyn MolOperator> = if r == 1 {
            Box::new(CartesianLaplacian::new(grid.clone(), &[dv, dv]).map_err(|e| e.to_string())?)
        } else {
            Box::new(
                CartesianLaplacian4Sbp::new(grid.clone(), &[dv, dv]).map_err(|e| e.to_string())?,
            )
        };
        let nc = grid.count();
        let (cu, ru, vu) = extract_linear_csc(lap_u.as_ref(), 0.0);
        let (cv, rv, vv) = extract_linear_csc(lap_v.as_ref(), 0.0);
        let mut col_ptrs = Vec::with_capacity(2 * nc + 1);
        let mut row_idx = Vec::with_capacity(ru.len() + rv.len());
        let mut values = Vec::with_capacity(vu.len() + vv.len());
        col_ptrs.push(0i64);
        for c in 0..nc {
            for k in (cu[c] as usize)..(cu[c + 1] as usize) {
                row_idx.push(2 * ru[k]);
                values.push(vu[k]);
            }
            col_ptrs.push(row_idx.len() as i64);
            for k in (cv[c] as usize)..(cv[c + 1] as usize) {
                row_idx.push(2 * rv[k] + 1);
                values.push(vv[k]);
            }
            col_ptrs.push(row_idx.len() as i64);
        }
        let mut w_full = Vec::with_capacity(2 * nc);
        for &w in lap_u.structure().weights() {
            w_full.push(w);
            w_full.push(w);
        }
        let probe_y: Vec<f64> = y0.iter().map(|&v| 0.9 * v + 0.05).collect();
        let probe_v: Vec<f64> = (0..(2 * nc))
            .map(|i| ((i as f64 + 1.0) * 0.51).sin() / ((2 * nc) as f64).sqrt())
            .collect();
        write_i64_bin(&dir.join(format!("{mol_id}.col_ptrs.i64")), &col_ptrs)?;
        write_i64_bin(&dir.join(format!("{mol_id}.row_idx.i64")), &row_idx)?;
        write_f64_bin(&dir.join(format!("{mol_id}.values.f64")), &values)?;
        write_f64_bin(&dir.join(format!("{mol_id}.y0.f64")), &y0)?;
        write_f64_bin(&dir.join(format!("{mol_id}.weights.f64")), &w_full)?;
        write_f64_bin(&dir.join(format!("{mol_id}.exact.f64")), &exact_ref)?;
        write_f64_bin(&dir.join(format!("{mol_id}.probe_y.f64")), &probe_y)?;
        write_f64_bin(&dir.join(format!("{mol_id}.probe_v.f64")), &probe_v)?;
        let meta = json!({
            "id": mol_id,
            "base_case": "D3_gray_scott_2d",
            "radius": r,
            "n": 2 * nc,
            "nnz": values.len(),
            "t0": 0.0,
            "t1": 2.0,
            "t_eval": [0.0, 2.0],
            "reaction_kind": "gray_scott_interleaved",
            "params": {"m": m, "du": du, "dv": dv, "feed": feed, "kill": kill, "ref_grid": m_ref_2d},
            "has_forcing": false,
            "has_exact": true,
        });
        fs::write(
            dir.join(format!("{mol_id}.json")),
            serde_json::to_string_pretty(&meta).unwrap() + "\n",
        )
        .map_err(|e| e.to_string())?;
        ids.push(mol_id);
    }

    // D4 (sectoral Y22 band mode) & D5 (adversarial zonal Y10 mode exposing polar transition-ring L2_W regression!)
    let sphere_diff = 0.2_f64;
    let sphere_t1 = 0.25_f64;
    for &(base, mode, eig) in &[
        ("D4_sphere_diffusion_band_y22", "Y22", 6.0_f64),
        ("D5_sphere_diffusion_zonal_y10_adversarial", "Y10", 2.0_f64),
    ] {
        let prefix = if mode == "Y22" { "D4" } else { "D5" };
        for &(r, nlat, nlon) in &[
            (1usize, 16usize, 32usize),
            (1, 24, 48),
            (2, 16, 32),
            (2, 24, 48),
        ] {
            let grid = SphereGrid::new(nlat, nlon, 1.0).map_err(|e| e.to_string())?;
            let decay = (-eig * sphere_diff * sphere_t1).exp();
            let eval_mode = |scale: f64| -> Vec<f64> {
                (0..grid.count())
                    .map(|c| {
                        let (th, ph) = grid.centre(c);
                        let mval = if mode == "Y22" {
                            th.sin().powi(2) * (2.0 * ph).cos()
                        } else {
                            th.cos()
                        };
                        1.0 + scale * mval
                    })
                    .collect()
            };
            let y0 = eval_mode(0.8);
            let ex = eval_mode(0.8 * decay);
            let mol_id = format!("{prefix}_r{r}_{nlat}x{nlon}");
            if r == 1 {
                let op = SphereLaplacian::new(grid, sphere_diff).map_err(|e| e.to_string())?;
                write_mol_case(
                    dir,
                    &mol_id,
                    base,
                    r,
                    0.0,
                    sphere_t1,
                    "sphere_linear",
                    json!({"nlat": nlat, "nlon": nlon, "diff": sphere_diff, "mode": mode}),
                    &op,
                    0.0,
                    &y0,
                    None,
                    Some(&ex),
                )?;
            } else {
                let op = SphereLaplacian4Fv::new(grid, sphere_diff).map_err(|e| e.to_string())?;
                write_mol_case(
                    dir,
                    &mol_id,
                    base,
                    r,
                    0.0,
                    sphere_t1,
                    "sphere_linear",
                    json!({"nlat": nlat, "nlon": nlon, "diff": sphere_diff, "mode": mode}),
                    &op,
                    0.0,
                    &y0,
                    None,
                    Some(&ex),
                )?;
            }
            ids.push(mol_id);
        }
    }

    fs::write(
        dir.join("index.json"),
        serde_json::to_string_pretty(&json!({"mol_cases": ids})).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(ids)
}

/// Run a VigilODE MOL v2_r2 / r=1 factorial case (supports `vigilode_mol_mf_unprec`,
/// `vigilode_mol_mf_line_penta`, `vigilode_mol_mf_line_spd`).
pub fn run_vigilode_mol_case(
    arm: &str,
    mol_dir: &Path,
    mol_id: &str,
    rtol: f64,
    warmups: usize,
    repeats: usize,
    alloc_mode: bool,
) -> Result<RunRecord, String> {
    let meta: Value = serde_json::from_str(
        &fs::read_to_string(mol_dir.join(format!("{mol_id}.json"))).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let base_case = meta["base_case"].as_str().unwrap_or("");
    let radius = meta["radius"].as_u64().unwrap_or(1) as usize;
    let t0 = meta["t0"].as_f64().unwrap_or(0.0);
    let t1 = meta["t1"].as_f64().unwrap_or(0.25);
    let atol = (rtol * 1.0e-2).max(1.0e-12);
    let read_f64 = |suffix: &str| -> Result<Vec<f64>, String> {
        let bytes = fs::read(mol_dir.join(format!("{mol_id}.{suffix}"))).map_err(|e| e.to_string())?;
        Ok(bytes
            .chunks_exact(8)
            .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
            .collect())
    };
    let y0 = read_f64("y0.f64")?;
    let weights = read_f64("weights.f64")?;
    let exact = if meta["has_exact"].as_bool().unwrap_or(false) {
        Some(read_f64("exact.f64")?)
    } else {
        None
    };

    // Reconstruct the native Rust MolOperator matching `mol_id` exactly!
    let solve_once = || -> Result<(bool, Vec<f64>, WorkSummary, Value), String> {
        let adaptive = AdaptiveStepConfig {
            rtol,
            atol,
            max_attempts: 100_000,
            ..AdaptiveStepConfig::default()
        };
        let sched = OutputSchedule::new(vec![t0, t1]).map_err(|e| e.to_string())?;

        match base_case {
            "D1_helmholtz_3d_pnd" => {
                let m = meta["params"]["m"].as_u64().unwrap() as usize;
                let decay = meta["params"]["decay"].as_f64().unwrap_or(1.5);
                let forcing = read_f64("forcing.f64")?;
                let grid = CartesianGrid::new(
                    &[m, m, m],
                    &[1.0, 1.2, 0.9],
                    &[
                        Boundary::Periodic,
                        Boundary::NeumannZero,
                        Boundary::DirichletZero,
                    ],
                )
                .map_err(|e| e.to_string())?;
                let op: Arc<dyn MolOperator> = if radius == 1 {
                    Arc::new(
                        CartesianLaplacian::new(grid.clone(), &[0.15, 0.12, 0.18])
                            .map_err(|e| e.to_string())?,
                    )
                } else {
                    Arc::new(
                        CartesianLaplacian4Sbp::new(grid.clone(), &[0.15, 0.12, 0.18])
                            .map_err(|e| e.to_string())?,
                    )
                };
                let n = op.dimension();
                let op_r = Arc::clone(&op);
                let op_j = Arc::clone(&op);
                let frc = Arc::new(forcing);
                let ode = rodas5p_integrators::OdeProblem::new(
                    mol_id,
                    n,
                    Arc::new(move |t, y, out| {
                        op_r.apply_into(t, y, out)?;
                        for i in 0..n {
                            out[i] += frc[i] - decay * y[i];
                        }
                        Ok(())
                    }),
                    None,
                    None,
                    Some(Arc::new(move |t, y, v, out| {
                        op_j.jvp_into(t, y, v, out)?;
                        for i in 0..n {
                            out[i] -= decay * v[i];
                        }
                        Ok(())
                    })),
                    None,
                    true,
                    None,
                    None,
                )
                .map_err(|e| e.to_string())?;
                run_mol_mf_driver(arm, op.as_ref(), &ode, (t0, t1), &y0, &adaptive, &sched, Some((&grid, &[0.15, 0.12, 0.18])), None)
            }
            "D2_allen_cahn_2d" => {
                let m = meta["params"]["m"].as_u64().unwrap() as usize;
                let eps = meta["params"]["eps"].as_f64().unwrap_or(0.08);
                let d_ac = eps * eps;
                let grid = CartesianGrid::new(
                    &[m, m],
                    &[1.0, 1.0],
                    &[Boundary::Periodic, Boundary::Periodic],
                )
                .map_err(|e| e.to_string())?;
                let op: Arc<dyn MolOperator> = if radius == 1 {
                    Arc::new(AllenCahn::new(grid.clone(), d_ac).map_err(|e| e.to_string())?)
                } else {
                    Arc::new(AllenCahn4Sbp::new(grid.clone(), d_ac).map_err(|e| e.to_string())?)
                };
                let ode = mol_to_ode(mol_id, Arc::clone(&op))?;
                run_mol_mf_driver(arm, op.as_ref(), &ode, (t0, t1), &y0, &adaptive, &sched, Some((&grid, &[d_ac, d_ac])), None)
            }
            "D3_gray_scott_2d" => {
                let m = meta["params"]["m"].as_u64().unwrap() as usize;
                let du = meta["params"]["du"].as_f64().unwrap_or(2.0e-4);
                let dv = meta["params"]["dv"].as_f64().unwrap_or(1.0e-4);
                let feed = meta["params"]["feed"].as_f64().unwrap_or(0.04);
                let kill = meta["params"]["kill"].as_f64().unwrap_or(0.06);
                let grid = CartesianGrid::new(
                    &[m, m],
                    &[1.0, 1.0],
                    &[Boundary::Periodic, Boundary::Periodic],
                )
                .map_err(|e| e.to_string())?;
                let op: Arc<dyn MolOperator> = if radius == 1 {
                    Arc::new(GrayScott::new(grid.clone(), du, dv, feed, kill).map_err(|e| e.to_string())?)
                } else {
                    Arc::new(GrayScott4Sbp::new(grid.clone(), du, dv, feed, kill).map_err(|e| e.to_string())?)
                };
                let ode = mol_to_ode(mol_id, Arc::clone(&op))?;
                run_mol_mf_driver(arm, op.as_ref(), &ode, (t0, t1), &y0, &adaptive, &sched, None, None)
            }
            "D4_sphere_diffusion_band_y22" | "D5_sphere_diffusion_zonal_y10_adversarial" => {
                let nlat = meta["params"]["nlat"].as_u64().unwrap() as usize;
                let nlon = meta["params"]["nlon"].as_u64().unwrap() as usize;
                let diff = meta["params"]["diff"].as_f64().unwrap_or(0.2);
                let grid = SphereGrid::new(nlat, nlon, 1.0).map_err(|e| e.to_string())?;
                let op: Arc<dyn MolOperator> = if radius == 1 {
                    Arc::new(SphereLaplacian::new(grid.clone(), diff).map_err(|e| e.to_string())?)
                } else {
                    Arc::new(SphereLaplacian4Fv::new(grid.clone(), diff).map_err(|e| e.to_string())?)
                };
                let ode = mol_to_ode(mol_id, Arc::clone(&op))?;
                let sp_op_r2 = if radius == 2 {
                    Some(SphereLaplacian4Fv::new(grid.clone(), diff).map_err(|e| e.to_string())?)
                } else {
                    None
                };
                run_mol_mf_driver(arm, op.as_ref(), &ode, (t0, t1), &y0, &adaptive, &sched, None, Some((&grid, diff, sp_op_r2)))
            }
            other => Err(format!("unknown mol base_case {other}")),
        }
    };

    let t_w = Instant::now();
    for _ in 0..warmups {
        let _ = solve_once()?;
    }
    let warmup_s = t_w.elapsed().as_secs_f64();

    if alloc_mode {
        crate::alloc_hook::reset_and_start();
        let (ok, yf, work, mut diag) = solve_once()?;
        let (calls, bytes) = crate::alloc_hook::stop_and_read();
        if let Some(ref ex) = exact {
            attach_pde_errors(&mut diag, &yf, ex, &weights, &meta);
        }
        return Ok(RunRecord {
            arm: arm.into(),
            language: "rust_vigilode".into(),
            league: "L2_structured".into(),
            case_id: mol_id.into(),
            rtol,
            atol,
            terminal_state: if ok { "COMPLETE_OK" } else { "KRYLOV_EXHAUSTED" }.into(),
            reached_t_end: ok,
            t_reached: if ok { t1 } else { t0 },
            warm_single_solve_seconds: None,
            timed_samples_seconds: Vec::new(),
            warmup_wall_seconds: Some(warmup_s),
            cold_process_seconds: None,
            workspace_reuse_solve_seconds: None,
            states: vec![y0, yf],
            work,
            alloc_calls: Some(calls),
            alloc_bytes: Some(bytes),
            events: None,
            diagnostics: diag,
        });
    }

    let mut samples = Vec::with_capacity(repeats);
    let mut final_ok = true;
    let mut final_yf = Vec::new();
    let mut final_work = WorkSummary::default();
    let mut final_diag = Value::Null;
    for _ in 0..repeats.max(1) {
        let ts = Instant::now();
        let (ok, yf, work, diag) = solve_once()?;
        samples.push(ts.elapsed().as_secs_f64());
        if !ok {
            final_ok = false;
        }
        final_yf = yf;
        final_work = work;
        final_diag = diag;
    }
    if let Some(ref ex) = exact {
        attach_pde_errors(&mut final_diag, &final_yf, ex, &weights, &meta);
    }

    Ok(RunRecord {
        arm: arm.into(),
        language: "rust_vigilode".into(),
        league: "L2_structured".into(),
        case_id: mol_id.into(),
        rtol,
        atol,
        terminal_state: if final_ok {
            "COMPLETE_OK"
        } else {
            "KRYLOV_EXHAUSTED"
        }
        .into(),
        reached_t_end: final_ok,
        t_reached: if final_ok { t1 } else { t0 },
        warm_single_solve_seconds: if final_ok {
            Some(crate::median_f64(&samples))
        } else {
            None
        },
        timed_samples_seconds: samples,
        warmup_wall_seconds: Some(warmup_s),
        cold_process_seconds: None,
        workspace_reuse_solve_seconds: None,
        states: vec![y0, final_yf],
        work: final_work,
        alloc_calls: None,
        alloc_bytes: None,
        events: None,
        diagnostics: final_diag,
    })
}

fn attach_pde_errors(diag: &mut Value, yf: &[f64], ex: &[f64], w: &[f64], meta: &Value) {
    let mut max_err = 0.0f64;
    let mut max_ex = 0.0f64;
    let mut l2_num = 0.0f64;
    let mut l2_den = 0.0f64;
    for ((&a, &b), &wi) in yf.iter().zip(ex).zip(w) {
        max_err = max_err.max((a - b).abs());
        max_ex = max_ex.max(b.abs());
        l2_num += wi * (a - b) * (a - b);
        l2_den += wi * b * b;
    }
    let rel_inf = max_err / max_ex.max(1e-30);
    let rel_l2_w = (l2_num / l2_den.max(1e-30)).sqrt();
    if let Value::Object(map) = diag {
        map.insert("pde_rel_linf_err".into(), json!(rel_inf));
        map.insert("pde_rel_l2_w_err".into(), json!(rel_l2_w));
        map.insert("radius".into(), meta["radius"].clone());
        map.insert("base_case".into(), meta["base_case"].clone());
    }
}

fn mol_to_ode(name: &str, op: Arc<dyn MolOperator>) -> Result<rodas5p_integrators::OdeProblem, String> {
    let n = op.dimension();
    let op_r = Arc::clone(&op);
    let op_j = Arc::clone(&op);
    let _ = autonomous_mol_problem(Arc::clone(&op));
    rodas5p_integrators::OdeProblem::new(
        name,
        n,
        Arc::new(move |t, y, out| op_r.apply_into(t, y, out)),
        None,
        None,
        Some(Arc::new(move |t, y, v, out| op_j.jvp_into(t, y, v, out))),
        None,
        true,
        None,
        None,
    )
    .map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
fn run_mol_mf_driver(
    arm: &str,
    op: &dyn MolOperator,
    ode: &rodas5p_integrators::OdeProblem,
    span: (f64, f64),
    y0: &[f64],
    adaptive: &AdaptiveStepConfig,
    sched: &OutputSchedule,
    cart_spd: Option<(&CartesianGrid, &[f64])>,
    sphere_spd: Option<(&SphereGrid, f64, Option<SphereLaplacian4Fv>)>,
) -> Result<(bool, Vec<f64>, WorkSummary, Value), String> {
    let linear = RoutingOptions::default().matrix_free;
    match arm {
        "vigilode_mol_mf_unprec" => {
            let run = integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
                ode,
                span,
                y0,
                &linear,
                adaptive,
                sched,
                MfStageSolvePolicy::Shipped,
                true,
            )
            .map_err(|e| e.to_string())?;
            let ok = run.observed.success;
            let yf = run.observed.y.last().cloned().unwrap_or_default();
            let c = run.observed.counters;
            let work = WorkSummary {
                accepted_steps: Some(run.accepted_steps as u64),
                rejected_steps: Some(run.rejected_steps as u64),
                rhs_evals: Some(c.rhs_evaluations),
                jac_evals: Some(c.jacobian_builds),
                jvp_evals: Some(c.jvp_calls),
                factorizations: Some(c.direct_factorizations),
                linear_solves: Some(c.linear_solves),
                linear_iters: Some(c.linear_iterations),
                output_clipped_steps: Some(run.observed.output_clipped_steps as u64),
            };
            Ok((ok, yf, work, json!({"driver": run.driver})))
        }
        "vigilode_mol_mf_line_penta" => {
            let pc = MolLineStagePreconditioner::pentadiagonal_linear(op, 0)
                .map_err(|e| e.to_string())?;
            let res = integrate_rodas5p_mf_fast_observed_preconditioned(
                ode,
                span,
                y0,
                adaptive,
                sched,
                MfPreconditionedOptions {
                    linear,
                    policy: MfStageSolvePolicy::ColumnTestedDoubling,
                    preconditioner: Box::new(pc),
                },
            )
            .map_err(|e| e.to_string())?;
            let run = res.result;
            let ok = run.observed.success;
            let yf = run.observed.y.last().cloned().unwrap_or_default();
            let c = run.observed.counters;
            let work = WorkSummary {
                accepted_steps: Some(run.accepted_steps as u64),
                rejected_steps: Some(run.rejected_steps as u64),
                rhs_evals: Some(c.rhs_evaluations),
                jac_evals: Some(c.jacobian_builds),
                jvp_evals: Some(c.jvp_calls),
                factorizations: Some(c.direct_factorizations),
                linear_solves: Some(c.linear_solves),
                linear_iters: Some(c.linear_iterations),
                output_clipped_steps: Some(run.observed.output_clipped_steps as u64),
            };
            Ok((
                ok,
                yf,
                work,
                json!({
                    "driver": run.driver,
                    "preconditioner": "line_pentadiagonal",
                    "preconditioner_preps": res.work.preparations,
                    "preconditioner_apps": res.work.applications
                }),
            ))
        }
        "vigilode_mol_mf_line_spd" => {
            let pc = if let Some((g, diff)) = cart_spd {
                MolLineStagePreconditioner::low_order_spd(
                    LineLowOrderSpdPreconditioner::for_cartesian(
                        g,
                        diff,
                        0,
                        rodas5p_integrators::mol::v2_r2::DirichletSmallNPolicy::FallbackUniformWPoly,
                    )
                    .map_err(|e| e.to_string())?,
                )
            } else if let Some((g, diff, sp_r2)) = sphere_spd {
                let inner = if let Some(ref op2) = sp_r2 {
                    LineLowOrderSpdPreconditioner::for_sphere_op(op2, 0)
                        .map_err(|e| e.to_string())?
                } else {
                    LineLowOrderSpdPreconditioner::for_sphere(g, diff, 0)
                        .map_err(|e| e.to_string())?
                };
                MolLineStagePreconditioner::low_order_spd(inner)
            } else {
                MolLineStagePreconditioner::pentadiagonal_linear(op, 0)
                    .map_err(|e| e.to_string())?
            };
            let res = integrate_rodas5p_mf_fast_observed_preconditioned(
                ode,
                span,
                y0,
                adaptive,
                sched,
                MfPreconditionedOptions {
                    linear,
                    policy: MfStageSolvePolicy::ColumnTestedDoubling,
                    preconditioner: Box::new(pc),
                },
            )
            .map_err(|e| e.to_string())?;
            let run = res.result;
            let ok = run.observed.success;
            let yf = run.observed.y.last().cloned().unwrap_or_default();
            let c = run.observed.counters;
            let work = WorkSummary {
                accepted_steps: Some(run.accepted_steps as u64),
                rejected_steps: Some(run.rejected_steps as u64),
                rhs_evals: Some(c.rhs_evaluations),
                jac_evals: Some(c.jacobian_builds),
                jvp_evals: Some(c.jvp_calls),
                factorizations: Some(c.direct_factorizations),
                linear_solves: Some(c.linear_solves),
                linear_iters: Some(c.linear_iterations),
                output_clipped_steps: Some(run.observed.output_clipped_steps as u64),
            };
            Ok((
                ok,
                yf,
                work,
                json!({
                    "driver": run.driver,
                    "preconditioner": "line_low_order_spd",
                    "preconditioner_preps": res.work.preparations,
                    "preconditioner_apps": res.work.applications
                }),
            ))
        }
        other => Err(format!("unknown mol arm {other}")),
    }
}
