//! Native C8 runner for VIGILODE-EVO-v1.0 wave06 (historical train/diagnostic + generic JSON `run-spec`).
//!
//! Enforces `max_attempts = 10_000`, `timing_authority = diagnostic_only`, zero hardcoded holdout
//! case names or dimensions, and zero JSON allocations inside `Phase::Integration`.
#![allow(clippy::needless_range_loop, clippy::type_complexity)]

use std::{f64::consts::PI, fs, sync::Arc, time::Instant};

use rodas5p_core::{
    CoreResult, LinearMethod, LinearSolverConfig, PreconditionerKind, WorkCounters,
    sparse_direct::SparseLuPath,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexSplitProblem, ImexStiffLinear, OdeProblem, OutputSchedule,
    SparseDirectImexLinear, SparseLinearPart, evo_wave01::SplitTimeDerivativeFn,
    evo_wave02::ShiftedStructureBandLinear, integrate_rodas5p_mf_fast_observed,
};
use serde::Deserialize;
use serde_json::{Value, json};
use vigilode::{
    evo_wave04::{CheckedPeriodicDeclaration, ShiftedStructureCheckedPeriodicLinear},
    evo_wave05::{CausalAffineChartConfig, CausalAffineChartWorkspace},
    evo_wave06::{
        ComposedJvpDiscreteQuinticConfig, ComposedJvpDiscreteQuinticWorkspace,
        ComposedPeriodicAffineImexConfig, ComposedPeriodicAffineImexWorkspace,
        ComposedResidualQuinticConfig, ComposedResidualQuinticWorkspace,
    },
};

use crate::{
    instrumentation::{self, Callback, CallbackTimers, Phase, TimedLinear},
    models,
};

type R<T> = Result<T, Box<dyn std::error::Error>>;
type RhsCallback = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
type JvpCallback = Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;

const H2_REFS: &str = include_str!("../../../../research/vigilode_rdi/H2/REFERENCES.json");
const MAX_ATTEMPTS: usize = 10_000;

struct Measurement {
    seconds: f64,
    allocation: Value,
}

impl Measurement {
    fn value(&self) -> Value {
        json!({ "seconds": self.seconds, "rust_allocation": self.allocation })
    }
}

fn measure<T>(phase: Phase, audit: bool, f: impl FnOnce() -> R<T>) -> R<(T, Measurement)> {
    let before = instrumentation::allocation_snapshot(phase);
    let guard = instrumentation::enter(phase);
    let t0 = Instant::now();
    let out = f();
    let seconds = t0.elapsed().as_secs_f64();
    drop(guard);
    let allocation = instrumentation::allocation_delta(phase, before, audit);
    Ok((
        out?,
        Measurement {
            seconds,
            allocation,
        },
    ))
}

fn mat2_mv(m: [[f64; 2]; 2], x: &[f64]) -> [f64; 2] {
    [
        m[0][0] * x[0] + m[0][1] * x[1],
        m[1][0] * x[0] + m[1][1] * x[1],
    ]
}

struct CaseSpec {
    name: String,
    split: String,
    n: usize,
    tf: f64,
    y0: Vec<f64>,
    times: Vec<f64>,
    lp: SparseLinearPart,
    periodic_decl: Option<CheckedPeriodicDeclaration>,
    band_supported: bool,
    imex: ImexSplitProblem,
    full: OdeProblem,
    df_dt: Option<SplitTimeDerivativeFn>,
    fixed_l_supported: bool,
    unsupported_reason: Option<String>,
}

fn explicit_historical_periodic_decl(name: &str) -> Option<CheckedPeriodicDeclaration> {
    match name {
        // IMEX-5: 1D periodic diffusion (n=512, D=0.05, dx=1/512 -> rate=0.05*512^2=13107.2)
        "IMEX-5" => Some(CheckedPeriodicDeclaration {
            cells: vec![512],
            rates: vec![0.05 / ((1.0 / 512.0) * (1.0 / 512.0))],
        }),
        // H07: 1D periodic diffusion (n=192, a=0.04*192^2)
        "H07" => Some(CheckedPeriodicDeclaration {
            cells: vec![192],
            rates: vec![0.04 * (192.0 * 192.0)],
        }),
        // H08: 2D periodic diffusion (i = x*36 + z -> axis 0 fastest is z=36, axis 1 is x=28)
        "H08" => Some(CheckedPeriodicDeclaration {
            cells: vec![36, 28],
            rates: vec![0.025 * (36.0 * 36.0), 0.025 * (28.0 * 28.0)],
        }),
        _ => None,
    }
}

fn build_synthetic_train(name: &str) -> R<CaseSpec> {
    let l = match name {
        "NC2" => [[-5.0, 1.0], [0.0, -3.0]],
        "NL2" => [[-4.0, 1.0], [0.4, -6.0]],
        "PR2" => [[-400.0, 20.0], [0.0, -1600.0]],
        _ => return Err("unknown synthetic train case".into()),
    };
    let a = [[-1.0, 0.4], [0.7, -2.0]];
    let q = [0.1, -0.08];
    let nc = name == "NC2";
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let gp_fn = |t: f64| [0.6 * (3.0 * t).cos(), -0.2 * (2.0 * t).sin()];
    let gpp_fn = |t: f64| [-1.8 * (3.0 * t).sin(), -0.4 * (2.0 * t).cos()];

    let lp = SparseLinearPart::new(
        2,
        2,
        vec![0, 2, 4],
        vec![0, 1, 0, 1],
        vec![l[0][0], l[1][0], l[0][1], l[1][1]],
    )?;
    let rhs_n: RhsCallback = Arc::new(move |t, y, o| {
        if nc {
            o.copy_from_slice(&mat2_mv(a, y));
            return Ok(());
        }
        let gt = g_fn(t);
        let gd = gp_fn(t);
        let lg = mat2_mv(l, &gt);
        let e = [y[0] - gt[0], y[1] - gt[1]];
        let ae = mat2_mv(a, &e);
        for i in 0..2 {
            o[i] = gd[i] - lg[i] + ae[i] + q[i] * e[i] * e[i];
        }
        Ok(())
    });
    let jn: JvpCallback = Arc::new(move |t, y, v, o| {
        let av = mat2_mv(a, v);
        let gt = g_fn(t);
        for i in 0..2 {
            o[i] = av[i]
                + if nc {
                    0.0
                } else {
                    2.0 * q[i] * (y[i] - gt[i]) * v[i]
                };
        }
        Ok(())
    });
    let rn = rhs_n.clone();
    let jnn = jn.clone();
    let rhs_full: RhsCallback = Arc::new(move |t, y, o| {
        rn(t, y, o)?;
        let ly = mat2_mv(l, y);
        o[0] += ly[0];
        o[1] += ly[1];
        Ok(())
    });
    let jvp_full: JvpCallback = Arc::new(move |t, y, v, o| {
        jnn(t, y, v, o)?;
        let lv = mat2_mv(l, v);
        o[0] += lv[0];
        o[1] += lv[1];
        Ok(())
    });
    let ft_fn: SplitTimeDerivativeFn = Arc::new(move |t, y, o| {
        if nc {
            o.fill(0.0);
            return Ok(());
        }
        let gt = g_fn(t);
        let gd = gp_fn(t);
        let gdd = gpp_fn(t);
        let lg = mat2_mv(l, &gd);
        let ag = mat2_mv(a, &gd);
        for i in 0..2 {
            o[i] = gdd[i] - lg[i] - ag[i] - 2.0 * q[i] * (y[i] - gt[i]) * gd[i];
        }
        Ok(())
    });
    let imex = ImexSplitProblem::new(name, 2, nc, rhs_n)?.with_nonlinear_jvp(jn);
    let full = OdeProblem::new(
        name,
        2,
        rhs_full,
        None,
        None,
        Some(jvp_full),
        Some(ft_fn.clone()),
        nc,
        None,
        None,
    )?;
    let rr: Value = serde_json::from_str(H2_REFS)?;
    let y0: Vec<f64> = serde_json::from_value(rr["cases"][name]["initial"].clone())?;
    let tf = 0.5;
    let times: Vec<f64> = (0..=10).map(|k| tf * (k as f64) / 10.0).collect();
    let band_supported = ShiftedStructureBandLinear::from_sparse_tridiagonal(&lp).is_ok();
    Ok(CaseSpec {
        name: name.into(),
        split: "train".into(),
        n: 2,
        tf,
        y0,
        times,
        lp,
        periodic_decl: None,
        band_supported,
        imex,
        full,
        df_dt: if nc { None } else { Some(ft_fn) },
        fixed_l_supported: true,
        unsupported_reason: None,
    })
}

fn build_historical_case(name: &str) -> R<CaseSpec> {
    if matches!(name, "NC2" | "NL2" | "PR2") {
        return build_synthetic_train(name);
    }
    let m = models::make_model(name, MAX_ATTEMPTS)?;
    let (split, times) = if name.starts_with("IMEX-") {
        (
            "train".to_string(),
            (0..=10).map(|k| m.tf * (k as f64) / 10.0).collect(),
        )
    } else {
        (
            "diagnostic".to_string(),
            models::OFF.iter().map(|&q| q * m.tf).collect(),
        )
    };
    let df_dt = if m.full.autonomous {
        None
    } else {
        Some(m.ft.clone())
    };
    let unsupported_reason = if name == "H06" {
        Some("time-dependent stiff operator L(t) violates fixed-L contract".to_string())
    } else if name == "H10" {
        Some("nonlinear stiff operator G(y) violates fixed-L contract".to_string())
    } else {
        None
    };
    let band_supported = ShiftedStructureBandLinear::from_sparse_tridiagonal(&m.lp).is_ok();
    Ok(CaseSpec {
        name: name.into(),
        split,
        n: m.n,
        tf: m.tf,
        y0: m.y,
        times,
        lp: m.lp,
        periodic_decl: explicit_historical_periodic_decl(name),
        band_supported,
        imex: m.imex,
        full: m.full,
        df_dt,
        fixed_l_supported: m.supported,
        unsupported_reason,
    })
}

// ============================================================================
// Generic JSON-parameterized spec loader (`run-spec`, zero hardcoded holdouts)
// ============================================================================

#[derive(Deserialize)]
struct GenericSpecJson {
    name: String,
    split: String,
    family: String,
    tf: f64,
    times: Vec<f64>,
    amp: f64,
    omega: f64,
    alpha_nl: f64,
    beta_nl: f64,
    phase_shift: f64,
    #[serde(default)]
    cells: Vec<usize>,
    #[serde(default)]
    rates: Vec<f64>,
    #[serde(default)]
    n: usize,
    #[serde(default)]
    rate: f64,
    #[serde(default)]
    nx: usize,
    #[serde(default)]
    ny: usize,
    #[serde(default)]
    rate_x: f64,
    #[serde(default)]
    rate_y: f64,
    #[serde(default)]
    var_amp: f64,
    #[serde(default)]
    mod_amp: f64,
    #[serde(default)]
    mod_omega: f64,
}

fn build_periodic_box_csc(cells: &[usize], rates: &[f64]) -> R<SparseLinearPart> {
    let nd = cells.len();
    let n: usize = cells.iter().product();
    let mut strides = vec![1_usize; nd];
    for a in 1..nd {
        strides[a] = strides[a - 1] * cells[a - 1];
    }
    let mut col_ptrs = vec![0_usize; n + 1];
    let mut row_indices = Vec::new();
    let mut values = Vec::new();
    let mut entries: Vec<(usize, f64)> = Vec::new();
    for j in 0..n {
        entries.clear();
        let mut coords = vec![0_usize; nd];
        for a in 0..nd {
            coords[a] = (j / strides[a]) % cells[a];
        }
        let mut diag = 0.0_f64;
        for a in 0..nd {
            let r = rates[a];
            diag -= 2.0 * r;
            let prev = (coords[a] + cells[a] - 1) % cells[a];
            let next = (coords[a] + 1) % cells[a];
            let idx_prev = j - coords[a] * strides[a] + prev * strides[a];
            let idx_next = j - coords[a] * strides[a] + next * strides[a];
            entries.push((idx_prev, r));
            entries.push((idx_next, r));
        }
        entries.push((j, diag));
        entries.sort_by_key(|&(row, _)| row);
        let mut merged: Vec<(usize, f64)> = Vec::new();
        for (row, val) in &entries {
            if let Some(last) = merged.last_mut()
                && last.0 == *row
            {
                last.1 += *val;
                continue;
            }
            merged.push((*row, *val));
        }
        for (row, val) in merged {
            if val != 0.0 {
                row_indices.push(row);
                values.push(val);
            }
        }
        col_ptrs[j + 1] = row_indices.len();
    }
    Ok(SparseLinearPart::new(n, n, col_ptrs, row_indices, values)?)
}

fn build_tridiag_csc(n: usize, rate: f64) -> R<SparseLinearPart> {
    let mut col_ptrs = vec![0_usize; n + 1];
    let mut row_indices = Vec::new();
    let mut values = Vec::new();
    for j in 0..n {
        if j > 0 {
            row_indices.push(j - 1);
            values.push(rate);
        }
        row_indices.push(j);
        values.push(-2.0 * rate);
        if j + 1 < n {
            row_indices.push(j + 1);
            values.push(rate);
        }
        col_ptrs[j + 1] = row_indices.len();
    }
    Ok(SparseLinearPart::new(n, n, col_ptrs, row_indices, values)?)
}

fn build_varcoeff_periodic_2d_csc(
    nx: usize,
    ny: usize,
    rate_x: f64,
    rate_y: f64,
    var_amp: f64,
) -> R<SparseLinearPart> {
    let n = nx * ny;
    let dx_face = |i: usize, j: usize| -> f64 {
        let xf = (i as f64 + 0.5) / (nx as f64);
        let yv = (j as f64) / (ny as f64);
        rate_x * (1.0 + var_amp * (2.0 * PI * xf).sin() * (2.0 * PI * yv).cos())
    };
    let dy_face = |i: usize, j: usize| -> f64 {
        let xv = (i as f64) / (nx as f64);
        let yf = (j as f64 + 0.5) / (ny as f64);
        rate_y * (1.0 + var_amp * (2.0 * PI * xv).cos() * (2.0 * PI * yf).sin())
    };
    let mut col_ptrs = vec![0_usize; n + 1];
    let mut row_indices = Vec::new();
    let mut values = Vec::new();
    let mut entries: Vec<(usize, f64)> = Vec::new();
    for col in 0..n {
        entries.clear();
        let i = col % nx;
        let j = col / nx;
        let im = (i + nx - 1) % nx;
        let ip = (i + 1) % nx;
        let jm = (j + ny - 1) % ny;
        let jp = (j + 1) % ny;
        let dp_x = dx_face(i, j);
        let dm_x = dx_face(im, j);
        let dp_y = dy_face(i, j);
        let dm_y = dy_face(i, jm);
        let diag = -(dp_x + dm_x + dp_y + dm_y);
        entries.push((im + j * nx, dm_x));
        entries.push((ip + j * nx, dp_x));
        entries.push((i + jm * nx, dm_y));
        entries.push((i + jp * nx, dp_y));
        entries.push((col, diag));
        entries.sort_by_key(|&(row, _)| row);
        let mut merged: Vec<(usize, f64)> = Vec::new();
        for (row, val) in &entries {
            if let Some(last) = merged.last_mut()
                && last.0 == *row
            {
                last.1 += *val;
                continue;
            }
            merged.push((*row, *val));
        }
        for (row, val) in merged {
            if val != 0.0 {
                row_indices.push(row);
                values.push(val);
            }
        }
        col_ptrs[col + 1] = row_indices.len();
    }
    Ok(SparseLinearPart::new(n, n, col_ptrs, row_indices, values)?)
}

fn build_generic_spec(path: &str) -> R<CaseSpec> {
    let raw = fs::read_to_string(path)?;
    let s: GenericSpecJson = serde_json::from_str(&raw)?;
    let amp = s.amp;
    let omega = s.omega;
    let alpha_nl = s.alpha_nl;
    let beta_nl = s.beta_nl;
    let phase_shift = s.phase_shift;

    match s.family.as_str() {
        "periodic_box_nd" => {
            let lp = build_periodic_box_csc(&s.cells, &s.rates)?;
            let n = lp.nrows;
            let nd = s.cells.len();
            let mut strides = vec![1_usize; nd];
            for a in 1..nd {
                strides[a] = strides[a - 1] * s.cells[a - 1];
            }
            let mut phases = vec![0.0_f64; n];
            let mut y0 = vec![0.0_f64; n];
            for idx in 0..n {
                let mut ph = phase_shift;
                let mut x0 = 0.0;
                let mut xlast = 0.0;
                for a in 0..nd {
                    let xa = ((idx / strides[a]) % s.cells[a]) as f64 / (s.cells[a] as f64);
                    if a == 0 {
                        x0 = xa;
                    }
                    if a + 1 == nd {
                        xlast = xa;
                    }
                    ph += 2.0 * PI * ((a + 1) as f64) * xa;
                }
                phases[idx] = ph;
                y0[idx] = 0.6
                    + 0.25 * (2.0 * PI * x0 + phase_shift).sin()
                    + 0.15 * (2.0 * PI * xlast).cos();
            }
            let ph_arc = Arc::new(phases);
            let ph_r = ph_arc.clone();
            let rhs_n: RhsCallback = Arc::new(move |t, y, out| {
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    out[i] = amp * (omega * t + ph_r[i]).cos()
                        - alpha_nl * yi
                        - beta_nl * (yi * yi) / denom;
                }
                Ok(())
            });
            let jn: JvpCallback = Arc::new(move |_t, y, v, out| {
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    let deriv = -alpha_nl - beta_nl * (2.0 * yi) / (denom * denom);
                    out[i] = deriv * v[i];
                }
                Ok(())
            });
            let ph_ft = ph_arc.clone();
            let ft_fn: SplitTimeDerivativeFn = Arc::new(move |t, _y, out| {
                for i in 0..n {
                    out[i] = -amp * omega * (omega * t + ph_ft[i]).sin();
                }
                Ok(())
            });
            let lp_r = lp.clone();
            let rn = rhs_n.clone();
            let rhs_full: RhsCallback = Arc::new(move |t, y, out| {
                lp_r.matvec(y, out)?;
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    out[i] += amp * (omega * t + ph_arc[i]).cos()
                        - alpha_nl * yi
                        - beta_nl * (yi * yi) / denom;
                }
                let _ = &rn;
                Ok(())
            });
            let lp_j = lp.clone();
            let jvp_full: JvpCallback = Arc::new(move |_t, y, v, out| {
                lp_j.matvec(v, out)?;
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    let deriv = -alpha_nl - beta_nl * (2.0 * yi) / (denom * denom);
                    out[i] += deriv * v[i];
                }
                Ok(())
            });
            let imex = ImexSplitProblem::new(&s.name, n, false, rhs_n)?.with_nonlinear_jvp(jn);
            let full = OdeProblem::new(
                &s.name,
                n,
                rhs_full,
                None,
                None,
                Some(jvp_full),
                Some(ft_fn.clone()),
                false,
                None,
                None,
            )?;
            let decl = CheckedPeriodicDeclaration {
                cells: s.cells,
                rates: s.rates,
            };
            Ok(CaseSpec {
                name: s.name,
                split: s.split,
                n,
                tf: s.tf,
                y0,
                times: s.times,
                lp,
                periodic_decl: Some(decl),
                band_supported: false,
                imex,
                full,
                df_dt: Some(ft_fn),
                fixed_l_supported: true,
                unsupported_reason: None,
            })
        }
        "tridiag_dirichlet_1d" => {
            let n = s.n;
            let lp = build_tridiag_csc(n, s.rate)?;
            let mut env = vec![0.0_f64; n];
            let mut phases = vec![0.0_f64; n];
            let mut y0 = vec![0.0_f64; n];
            for i in 0..n {
                let x = (i + 1) as f64 / (n + 1) as f64;
                env[i] = (PI * x).sin();
                phases[i] = 2.0 * PI * x + phase_shift;
                y0[i] = 0.5 * (PI * x).sin() + 0.2 * (2.0 * PI * x + phase_shift).sin();
            }
            let env_a = Arc::new(env);
            let ph_a = Arc::new(phases);
            let e_r = env_a.clone();
            let p_r = ph_a.clone();
            let rhs_n: RhsCallback = Arc::new(move |t, y, out| {
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    out[i] = amp * e_r[i] * (omega * t + p_r[i]).cos()
                        - alpha_nl * yi
                        - beta_nl * (yi * yi) / denom;
                }
                Ok(())
            });
            let jn: JvpCallback = Arc::new(move |_t, y, v, out| {
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    let deriv = -alpha_nl - beta_nl * (2.0 * yi) / (denom * denom);
                    out[i] = deriv * v[i];
                }
                Ok(())
            });
            let e_ft = env_a.clone();
            let p_ft = ph_a.clone();
            let ft_fn: SplitTimeDerivativeFn = Arc::new(move |t, _y, out| {
                for i in 0..n {
                    out[i] = -amp * omega * e_ft[i] * (omega * t + p_ft[i]).sin();
                }
                Ok(())
            });
            let lp_r = lp.clone();
            let rhs_full: RhsCallback = Arc::new(move |t, y, out| {
                lp_r.matvec(y, out)?;
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    out[i] += amp * env_a[i] * (omega * t + ph_a[i]).cos()
                        - alpha_nl * yi
                        - beta_nl * (yi * yi) / denom;
                }
                Ok(())
            });
            let lp_j = lp.clone();
            let jvp_full: JvpCallback = Arc::new(move |_t, y, v, out| {
                lp_j.matvec(v, out)?;
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    let deriv = -alpha_nl - beta_nl * (2.0 * yi) / (denom * denom);
                    out[i] += deriv * v[i];
                }
                Ok(())
            });
            let imex = ImexSplitProblem::new(&s.name, n, false, rhs_n)?.with_nonlinear_jvp(jn);
            let full = OdeProblem::new(
                &s.name,
                n,
                rhs_full,
                None,
                None,
                Some(jvp_full),
                Some(ft_fn.clone()),
                false,
                None,
                None,
            )?;
            Ok(CaseSpec {
                name: s.name,
                split: s.split,
                n,
                tf: s.tf,
                y0,
                times: s.times,
                lp,
                periodic_decl: None,
                band_supported: true,
                imex,
                full,
                df_dt: Some(ft_fn),
                fixed_l_supported: true,
                unsupported_reason: None,
            })
        }
        "varcoeff_periodic_2d" => {
            let lp = build_varcoeff_periodic_2d_csc(s.nx, s.ny, s.rate_x, s.rate_y, s.var_amp)?;
            let n = lp.nrows;
            let mut phases = vec![0.0_f64; n];
            let mut y0 = vec![0.0_f64; n];
            for col in 0..n {
                let x = (col % s.nx) as f64 / (s.nx as f64);
                let y = (col / s.nx) as f64 / (s.ny as f64);
                phases[col] = 2.0 * PI * (x + 2.0 * y) + phase_shift;
                y0[col] =
                    0.6 + 0.25 * (2.0 * PI * x + phase_shift).sin() + 0.15 * (2.0 * PI * y).cos();
            }
            let ph_a = Arc::new(phases);
            let p_r = ph_a.clone();
            let rhs_n: RhsCallback = Arc::new(move |t, y, out| {
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    out[i] = amp * (omega * t + p_r[i]).cos()
                        - alpha_nl * yi
                        - beta_nl * (yi * yi) / denom;
                }
                Ok(())
            });
            let jn: JvpCallback = Arc::new(move |_t, y, v, out| {
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    let deriv = -alpha_nl - beta_nl * (2.0 * yi) / (denom * denom);
                    out[i] = deriv * v[i];
                }
                Ok(())
            });
            let p_ft = ph_a.clone();
            let ft_fn: SplitTimeDerivativeFn = Arc::new(move |t, _y, out| {
                for i in 0..n {
                    out[i] = -amp * omega * (omega * t + p_ft[i]).sin();
                }
                Ok(())
            });
            let lp_r = lp.clone();
            let rhs_full: RhsCallback = Arc::new(move |t, y, out| {
                lp_r.matvec(y, out)?;
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    out[i] += amp * (omega * t + ph_a[i]).cos()
                        - alpha_nl * yi
                        - beta_nl * (yi * yi) / denom;
                }
                Ok(())
            });
            let lp_j = lp.clone();
            let jvp_full: JvpCallback = Arc::new(move |_t, y, v, out| {
                lp_j.matvec(v, out)?;
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    let deriv = -alpha_nl - beta_nl * (2.0 * yi) / (denom * denom);
                    out[i] += deriv * v[i];
                }
                Ok(())
            });
            let imex = ImexSplitProblem::new(&s.name, n, false, rhs_n)?.with_nonlinear_jvp(jn);
            let full = OdeProblem::new(
                &s.name,
                n,
                rhs_full,
                None,
                None,
                Some(jvp_full),
                Some(ft_fn.clone()),
                false,
                None,
                None,
            )?;
            Ok(CaseSpec {
                name: s.name,
                split: s.split,
                n,
                tf: s.tf,
                y0,
                times: s.times,
                lp,
                periodic_decl: None,
                band_supported: false,
                imex,
                full,
                df_dt: Some(ft_fn),
                fixed_l_supported: true,
                unsupported_reason: None,
            })
        }
        "time_varying_stiff_1d" => {
            let n = s.n;
            let lp0 = build_tridiag_csc(n, s.rate)?;
            let mod_amp = s.mod_amp;
            let mod_omega = s.mod_omega;
            let mut env = vec![0.0_f64; n];
            let mut phases = vec![0.0_f64; n];
            let mut y0 = vec![0.0_f64; n];
            for i in 0..n {
                let x = (i + 1) as f64 / (n + 1) as f64;
                env[i] = (PI * x).sin();
                phases[i] = 2.0 * PI * x + phase_shift;
                y0[i] = 0.5 * (PI * x).sin() + 0.2 * (2.0 * PI * x + phase_shift).sin();
            }
            let env_a = Arc::new(env);
            let ph_a = Arc::new(phases);
            let lp_r = lp0.clone();
            let e_r = env_a.clone();
            let p_r = ph_a.clone();
            let rhs_full: RhsCallback = Arc::new(move |t, y, out| {
                lp_r.matvec(y, out)?;
                let scale = 1.0 + mod_amp * (mod_omega * t).sin();
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    out[i] = scale * out[i] + amp * e_r[i] * (omega * t + p_r[i]).cos()
                        - alpha_nl * yi
                        - beta_nl * (yi * yi) / denom;
                }
                Ok(())
            });
            let lp_j = lp0.clone();
            let jvp_full: JvpCallback = Arc::new(move |t, y, v, out| {
                lp_j.matvec(v, out)?;
                let scale = 1.0 + mod_amp * (mod_omega * t).sin();
                for i in 0..n {
                    let yi = y[i];
                    let denom = 1.0 + 0.5 * yi * yi;
                    let deriv = -alpha_nl - beta_nl * (2.0 * yi) / (denom * denom);
                    out[i] = scale * out[i] + deriv * v[i];
                }
                Ok(())
            });
            let lp_ft = lp0.clone();
            let ft_fn: SplitTimeDerivativeFn = Arc::new(move |t, y, out| {
                lp_ft.matvec(y, out)?;
                let dscale = mod_amp * mod_omega * (mod_omega * t).cos();
                for i in 0..n {
                    out[i] = dscale * out[i] - amp * omega * env_a[i] * (omega * t + ph_a[i]).sin();
                }
                Ok(())
            });
            let dummy_imex = ImexSplitProblem::new(&s.name, n, false, rhs_full.clone())?;
            let full = OdeProblem::new(
                &s.name,
                n,
                rhs_full,
                None,
                None,
                Some(jvp_full),
                Some(ft_fn.clone()),
                false,
                None,
                None,
            )?;
            Ok(CaseSpec {
                name: s.name,
                split: s.split,
                n,
                tf: s.tf,
                y0,
                times: s.times,
                lp: lp0,
                periodic_decl: None,
                band_supported: false,
                imex: dummy_imex,
                full,
                df_dt: Some(ft_fn),
                fixed_l_supported: false,
                unsupported_reason: Some(
                    "time-dependent stiff operator L(t) violates fixed-L contract".into(),
                ),
            })
        }
        other => Err(format!("unknown generic spec family: {other}").into()),
    }
}

#[allow(clippy::large_enum_variant)]
enum ArmEngine {
    PeriodicAffine {
        ws: ComposedPeriodicAffineImexWorkspace,
        out_states: Vec<Vec<f64>>,
        final_state: Vec<f64>,
    },
    SparseAffine {
        ws: CausalAffineChartWorkspace,
        linear: Box<dyn ImexStiffLinear>,
        out_states: Vec<Vec<f64>>,
        final_state: Vec<f64>,
    },
    ResidualQuintic {
        ws: ComposedResidualQuinticWorkspace,
        linear: Box<dyn ImexStiffLinear>,
        out_states: Vec<Vec<f64>>,
        final_state: Vec<f64>,
    },
    JvpDiscreteQuintic {
        ws: ComposedJvpDiscreteQuinticWorkspace,
        out_states: Vec<Vec<f64>>,
        final_state: Vec<f64>,
    },
    RodasMf {
        linear_cfg: LinearSolverConfig,
    },
}

struct Context {
    engine: ArmEngine,
    problem: ImexSplitProblem,
    full: OdeProblem,
    timers: Option<Arc<CallbackTimers>>,
    arm: String,
    derivative_permission: &'static str,
    equations: &'static str,
    arm_equations: &'static str,
    interior_control: &'static str,
    cache_policy: &'static str,
    arm_recipe_id: &'static str,
}

fn check_arm_domain_support(case: &CaseSpec, arm: &str) -> Option<String> {
    if matches!(
        arm,
        "ss-seed"
            | "w6-ss03-only"
            | "w6-cc02-sparse"
            | "w6-ss03-cc02"
            | "rl-seed"
            | "w6-rl02-only"
            | "w6-rl04-control"
            | "w6-rl02-dd12"
            | "w6-rl02-dd12-fourier"
            | "w6-rl02-dd12-band"
    ) && !case.fixed_l_supported
    {
        return Some(
            case.unsupported_reason
                .clone()
                .unwrap_or_else(|| "case violates fixed-L split contract".to_string()),
        );
    }
    if matches!(
        arm,
        "w6-ss03-cc02" | "w6-ss03-only" | "w6-rl02-dd12-fourier"
    ) {
        let Some(decl) = &case.periodic_decl else {
            return Some("no verified constant-coefficient periodic declaration available".into());
        };
        if let Err(err) = ShiftedStructureCheckedPeriodicLinear::new(&case.lp, decl) {
            return Some(format!(
                "checked-periodic TwoSum verification refused: {err}"
            ));
        }
    }
    if arm == "w6-rl02-dd12-band" && !case.band_supported {
        return Some("operator is not a verified tridiagonal band matrix".into());
    }
    if matches!(
        arm,
        "w6-rl02-only"
            | "w6-rl04-control"
            | "w6-rl02-dd12"
            | "w6-rl02-dd12-fourier"
            | "w6-rl02-dd12-band"
    ) && case.imex.nonlinear_jvp.is_none()
    {
        return Some("RESIDUAL_LIFT with sweeps > 0 requires nonlinear JVP callback".into());
    }
    None
}

fn build_context(case: &CaseSpec, arm: &str, mode: &str) -> R<Context> {
    let timers = if mode == "callbacks" {
        Some(Arc::new(CallbackTimers::default()))
    } else {
        None
    };
    let mut problem = case.imex.clone();
    let mut full = case.full.clone();
    if matches!(
        arm,
        "ss-seed" | "w6-ss03-only" | "w6-cc02-sparse" | "w6-ss03-cc02"
    ) {
        problem.nonlinear_jvp = None;
    }
    if let Some(ct) = &timers {
        let orig_nl = problem.nonlinear.clone();
        let c1 = ct.clone();
        problem.nonlinear =
            Arc::new(move |t, y, o| c1.measure(Callback::ExplicitRhs, || orig_nl(t, y, o)));
        if let Some(orig_jvp) = problem.nonlinear_jvp.clone() {
            let cj = ct.clone();
            problem.nonlinear_jvp = Some(Arc::new(move |t, y, v, o| {
                cj.measure(Callback::Jvp, || orig_jvp(t, y, v, o))
            }));
        }
        let orig_full = Arc::new(case.full.clone());
        let f_rhs = orig_full.clone();
        let c_rhs = ct.clone();
        let timed_rhs = Arc::new(move |t: f64, y: &[f64], o: &mut [f64]| {
            c_rhs.measure(Callback::FullRhs, || {
                let mut dc = WorkCounters::default();
                f_rhs.eval_rhs_into(t, y, o, &mut dc)
            })
        });
        let timed_jvp = orig_full.jvp_callback().cloned().map(|jorig| {
            let c_jvp = ct.clone();
            Arc::new(move |t: f64, y: &[f64], v: &[f64], o: &mut [f64]| {
                c_jvp.measure(Callback::Jvp, || jorig(t, y, v, o))
            }) as JvpCallback
        });
        let timed_pt = if orig_full.autonomous {
            None
        } else {
            let f_pt = orig_full.clone();
            let c_pt = ct.clone();
            Some(Arc::new(move |t: f64, y: &[f64], o: &mut [f64]| {
                c_pt.measure(Callback::PartialT, || {
                    let mut dc = WorkCounters::default();
                    f_pt.eval_partial_t_into(t, y, o, &mut dc)
                })
            }) as RhsCallback)
        };
        full = OdeProblem::new(
            &case.name,
            case.n,
            timed_rhs,
            None,
            None,
            timed_jvp,
            timed_pt,
            orig_full.autonomous,
            None,
            None,
        )?;
    }
    let m = case.times.len();
    let n = case.n;

    let wrap_lin = |lin: Box<dyn ImexStiffLinear>| -> Box<dyn ImexStiffLinear> {
        if let Some(ct) = &timers {
            Box::new(TimedLinear {
                inner: lin,
                timers: ct.clone(),
            })
        } else {
            lin
        }
    };

    let (engine, perm, eqs, arm_eqs, ictrl, cache, recipe) = match arm {
        "ss-seed" => {
            let lin = wrap_lin(Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?));
            (
                ArmEngine::SparseAffine {
                    ws: CausalAffineChartWorkspace::new(
                        n,
                        CausalAffineChartConfig::seed_identity(),
                    )?,
                    linear: lin,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "forbidden",
                "fixed_L_split_imex_ark43_requested_dense",
                "ARK4(3)6L[2]SA identity chart + SparseDirect LU (ss-seed)",
                "off",
                "every-change",
                "7b37f0c629f9ccc7a87a5af23c6805075a00451ddf41d2a7fa94ff7a5f2c8f48",
            )
        }
        "w6-cc02-sparse" => {
            let lin = wrap_lin(Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?));
            (
                ArmEngine::SparseAffine {
                    ws: CausalAffineChartWorkspace::new(
                        n,
                        CausalAffineChartConfig::candidate_02_affine(),
                    )?,
                    linear: lin,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "forbidden",
                "fixed_L_split_imex_ark43_requested_dense",
                "ARK4(3)6L[2]SA causal affine CC-02 + SparseDirect LU",
                "off",
                "every-change",
                "0924d3512ed0ee1e90ddaa79ab0567b78f460a71d703c805db882f4007867300",
            )
        }
        "w6-ss03-only" => {
            let decl = case
                .periodic_decl
                .as_ref()
                .ok_or("periodic_decl required")?;
            (
                ArmEngine::PeriodicAffine {
                    ws: ComposedPeriodicAffineImexWorkspace::new(
                        &case.lp,
                        decl,
                        ComposedPeriodicAffineImexConfig::ablation_ss03_only(),
                    )?,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "forbidden",
                "fixed_L_split_imex_ark43_requested_dense",
                "ARK4(3)6L[2]SA identity chart + TwoSum checked-periodic Fourier #03",
                "off",
                "every-change",
                "5dba194f8c88c0bbe1c4e5d5768b0d48fa5cecb018fb738b620e14fef89dc172",
            )
        }
        "w6-ss03-cc02" => {
            let decl = case
                .periodic_decl
                .as_ref()
                .ok_or("periodic_decl required")?;
            (
                ArmEngine::PeriodicAffine {
                    ws: ComposedPeriodicAffineImexWorkspace::new(
                        &case.lp,
                        decl,
                        ComposedPeriodicAffineImexConfig::candidate_w6_c1(),
                    )?,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "forbidden",
                "fixed_L_split_imex_ark43_requested_dense",
                "W6-C1: TwoSum checked-periodic Fourier #03 + causal affine CC-02",
                "off",
                "every-change",
                "5dba194f8c88c0bbe1c4e5d5768b0d48fa5cecb018fb738b620e14fef89dc172",
            )
        }
        "rl-seed" => {
            let lin = wrap_lin(Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?));
            (
                ArmEngine::ResidualQuintic {
                    ws: ComposedResidualQuinticWorkspace::new(
                        n,
                        ComposedResidualQuinticConfig::seed_rl(),
                    )?,
                    linear: lin,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "split_L_plus_nonlinear_jvp",
                "fixed_L_split_imex_rodas5p_requested_dense",
                "RODAS5P W_0 predictor (sweeps=0, quartic dense, rl-seed)",
                "off",
                "every-change",
                "273824dd5f9dd56f77da8a475a13b87ce121ccb19bb8c327557a33c087221cbe",
            )
        }
        "w6-rl02-only" => {
            let lin = wrap_lin(Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?));
            (
                ArmEngine::ResidualQuintic {
                    ws: ComposedResidualQuinticWorkspace::new(
                        n,
                        ComposedResidualQuinticConfig::ablation_rl02_only(),
                    )?,
                    linear: lin,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "split_L_plus_nonlinear_jvp",
                "fixed_L_split_imex_rodas5p_requested_dense",
                "RODAS5P 2-sweep omega=1 residual lift #02 (quartic dense)",
                "off",
                "every-change",
                "af52aafa7e4e8926fba4f723c91f9a37b54ffd1c73ec226d526ac6bc17bde06b",
            )
        }
        "w6-rl04-control" => {
            let lin = wrap_lin(Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?));
            (
                ArmEngine::ResidualQuintic {
                    ws: ComposedResidualQuinticWorkspace::new(
                        n,
                        ComposedResidualQuinticConfig::control_rl06_quintic(),
                    )?,
                    linear: lin,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "split_L_plus_nonlinear_jvp",
                "fixed_L_split_imex_rodas5p_requested_dense",
                "RODAS5P 1-sweep #06 control + lazy W_0 quintic lift #12",
                "off",
                "every-change",
                "e26bcf5ac51fb7c56059105c0c8adf7e85e5cd444b4a260d3d7dd1d0a3dc17e5",
            )
        }
        "w6-rl02-dd12" => {
            let lin = wrap_lin(Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?));
            (
                ArmEngine::ResidualQuintic {
                    ws: ComposedResidualQuinticWorkspace::new(
                        n,
                        ComposedResidualQuinticConfig::candidate_w6_c2(),
                    )?,
                    linear: lin,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "split_L_plus_nonlinear_jvp",
                "fixed_L_split_imex_rodas5p_requested_dense",
                "W6-C2: 2-sweep omega=1 residual lift #02 + lazy W_0 quintic lift #12 (SparseDirect)",
                "off",
                "every-change",
                "af52aafa7e4e8926fba4f723c91f9a37b54ffd1c73ec226d526ac6bc17bde06b",
            )
        }
        "w6-rl02-dd12-fourier" => {
            let decl = case
                .periodic_decl
                .as_ref()
                .ok_or("periodic_decl required")?;
            let lin = wrap_lin(Box::new(ShiftedStructureCheckedPeriodicLinear::new(
                &case.lp, decl,
            )?));
            (
                ArmEngine::ResidualQuintic {
                    ws: ComposedResidualQuinticWorkspace::new(
                        n,
                        ComposedResidualQuinticConfig::candidate_w6_c2(),
                    )?,
                    linear: lin,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "split_L_plus_nonlinear_jvp",
                "fixed_L_split_imex_rodas5p_requested_dense",
                "W6-C2+SS03: 2-sweep #02 + lazy W_0 quintic lift #12 + checked-periodic Fourier #03",
                "off",
                "every-change",
                "af52aafa7e4e8926fba4f723c91f9a37b54ffd1c73ec226d526ac6bc17bde06b",
            )
        }
        "w6-rl02-dd12-band" => {
            let lin = wrap_lin(Box::new(
                ShiftedStructureBandLinear::from_sparse_tridiagonal(&case.lp)?,
            ));
            (
                ArmEngine::ResidualQuintic {
                    ws: ComposedResidualQuinticWorkspace::new(
                        n,
                        ComposedResidualQuinticConfig::candidate_w6_c2(),
                    )?,
                    linear: lin,
                    out_states: vec![vec![0.0; n]; m],
                    final_state: vec![0.0; n],
                },
                "split_L_plus_nonlinear_jvp",
                "fixed_L_split_imex_rodas5p_requested_dense",
                "W6-C2+SS11: 2-sweep #02 + lazy W_0 quintic lift #12 + tridiagonal band #11",
                "off",
                "every-change",
                "af52aafa7e4e8926fba4f723c91f9a37b54ffd1c73ec226d526ac6bc17bde06b",
            )
        }
        "dd-seed-jvp" => (
            ArmEngine::JvpDiscreteQuintic {
                ws: ComposedJvpDiscreteQuinticWorkspace::new(
                    n,
                    ComposedJvpDiscreteQuinticConfig::seed_dd_jvp(),
                )?,
                out_states: vec![vec![0.0; n]; m],
                final_state: vec![0.0; n],
            },
            "full_jvp_only",
            "full_ode_rodas5p_matrix_free_raw_u_requested_dense",
            "JVP-only RODAS5P uniform GMRES + W-filtered midpoint + quartic dense (dd-seed-jvp)",
            "w_filtered_midpoint_1_2",
            "none",
            "6534940c62f43621c7f540dedda47367ae36b480924739c8d10c829e4d06b6f1",
        ),
        "w6-dd12-jvp-uniform" => (
            ArmEngine::JvpDiscreteQuintic {
                ws: ComposedJvpDiscreteQuinticWorkspace::new(
                    n,
                    ComposedJvpDiscreteQuinticConfig::ablation_dd12_uniform(),
                )?,
                out_states: vec![vec![0.0; n]; m],
                final_state: vec![0.0; n],
            },
            "full_jvp_only",
            "full_ode_rodas5p_matrix_free_raw_u_requested_dense",
            "JVP-only RODAS5P uniform GMRES + W-filtered midpoint + lazy quintic lift #12",
            "w_filtered_midpoint_1_2",
            "none",
            "2a805cae622a1b156fc036667eb71ab2cc05d9d28e0ddc9a76ae59a7980a5234",
        ),
        "w6-ddseed-gc06" => (
            ArmEngine::JvpDiscreteQuintic {
                ws: ComposedJvpDiscreteQuinticWorkspace::new(
                    n,
                    ComposedJvpDiscreteQuinticConfig::ablation_ddseed_gc06(),
                )?,
                out_states: vec![vec![0.0; n]; m],
                final_state: vec![0.0; n],
            },
            "full_jvp_only",
            "full_ode_rodas5p_matrix_free_raw_u_requested_dense",
            "JVP-only RODAS5P GC-06 discrete-stage budget + W-filtered midpoint + quartic dense",
            "w_filtered_midpoint_1_2",
            "none",
            "d64002899c49e129ec22636dcc58a7fd1a1906382a9e34ca93a342e700ccd8f1",
        ),
        "w6-dd12-gc06" => (
            ArmEngine::JvpDiscreteQuintic {
                ws: ComposedJvpDiscreteQuinticWorkspace::new(
                    n,
                    ComposedJvpDiscreteQuinticConfig::candidate_w6_c3(),
                )?,
                out_states: vec![vec![0.0; n]; m],
                final_state: vec![0.0; n],
            },
            "full_jvp_only",
            "full_ode_rodas5p_matrix_free_raw_u_requested_dense",
            "W6-C3: JVP-only RODAS5P GC-06 discrete-stage budget + W-filtered midpoint + lazy quintic lift #12",
            "w_filtered_midpoint_1_2",
            "none",
            "2a805cae622a1b156fc036667eb71ab2cc05d9d28e0ddc9a76ae59a7980a5234",
        ),
        "rodas-mf" => (
            ArmEngine::RodasMf {
                linear_cfg: LinearSolverConfig {
                    method: LinearMethod::Gmres,
                    preconditioner: PreconditionerKind::None,
                    restart: 40,
                    maxiter: 200,
                    ..LinearSolverConfig::default()
                },
            },
            "full_jvp_only",
            "full_ode_rodas5p_matrix_free_protected_anchor",
            "Protected matrix-free RODAS5P comparator (original_G0 baseline)",
            "off",
            "none",
            "protected-rodas-mf",
        ),
        other => return Err(format!("unknown wave06 arm: {other}").into()),
    };

    Ok(Context {
        engine,
        problem,
        full,
        timers,
        arm: arm.to_string(),
        derivative_permission: perm,
        equations: eqs,
        arm_equations: arm_eqs,
        interior_control: ictrl,
        cache_policy: cache,
        arm_recipe_id: recipe,
    })
}

fn execute_once(
    case: &CaseSpec,
    ctx: &mut Context,
    rtol: f64,
    audit: bool,
    reuse_reset: bool,
) -> R<Value> {
    if let Some(ct) = &ctx.timers {
        ct.reset();
    }
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol: 0.01 * rtol,
        initial_step: (0.01 * case.tf).min(0.05),
        min_step: 1.0e-14,
        max_step: case.tf,
        max_attempts: MAX_ATTEMPTS,
        ..AdaptiveStepConfig::default()
    };

    if reuse_reset {
        match &mut ctx.engine {
            ArmEngine::PeriodicAffine { ws, .. } => ws.reset_for_reuse(),
            ArmEngine::SparseAffine { ws, .. } => ws.reset_for_reuse(),
            ArmEngine::ResidualQuintic { ws, .. } => ws.reset_for_reuse(),
            ArmEngine::JvpDiscreteQuintic { ws, .. } => ws.reset_for_reuse(),
            ArmEngine::RodasMf { .. } => {}
        }
    }

    let (emitted_count, owned_states, meta, integration) = match &mut ctx.engine {
        ArmEngine::PeriodicAffine {
            ws,
            out_states,
            final_state,
        } => {
            let (res, m) = measure(Phase::Integration, audit, || {
                Ok(ws.integrate_sampled_into(
                    &ctx.problem,
                    (0.0, case.tf),
                    &case.y0,
                    &case.times,
                    &adaptive,
                    out_states,
                    final_state,
                )?)
            })?;
            let (final_t, counters, stats, partial, driver) = res;
            let meta = json!({
                "driver": driver,
                "final_time": final_t,
                "success": partial.is_none(),
                "message": partial.as_ref().map(|p| format!("{:?}", p.reason)).unwrap_or_default(),
                "attempts": stats.chart.attempts,
                "accepted": stats.chart.accepted_steps,
                "rejected": stats.chart.rejected_steps,
                "work": counters,
                "output_clipped_steps": 0,
                "extra": stats,
            });
            (stats.chart.emitted_samples, Vec::new(), meta, m)
        }
        ArmEngine::SparseAffine {
            ws,
            linear,
            out_states,
            final_state,
        } => {
            let (res, m) = measure(Phase::Integration, audit, || {
                Ok(ws.integrate_sampled_into(
                    &ctx.problem,
                    linear.as_mut(),
                    (0.0, case.tf),
                    &case.y0,
                    &case.times,
                    &adaptive,
                    out_states,
                    final_state,
                )?)
            })?;
            let (final_t, counters, stats, partial, driver) = res;
            let meta = json!({
                "driver": driver,
                "final_time": final_t,
                "success": partial.is_none(),
                "message": partial.as_ref().map(|p| format!("{:?}", p.reason)).unwrap_or_default(),
                "attempts": stats.attempts,
                "accepted": stats.accepted_steps,
                "rejected": stats.rejected_steps,
                "work": counters,
                "output_clipped_steps": 0,
                "extra": stats,
            });
            (stats.emitted_samples, Vec::new(), meta, m)
        }
        ArmEngine::ResidualQuintic {
            ws,
            linear,
            out_states,
            final_state,
        } => {
            let df_ref = case
                .df_dt
                .as_ref()
                .map(|f| f.as_ref() as &dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()>);
            let (res, m) = measure(Phase::Integration, audit, || {
                Ok(ws.integrate_sampled_into(
                    &ctx.problem,
                    linear.as_mut(),
                    df_ref,
                    (0.0, case.tf),
                    &case.y0,
                    &case.times,
                    &adaptive,
                    out_states,
                    final_state,
                )?)
            })?;
            let (final_t, counters, stats, partial, driver) = res;
            let meta = json!({
                "driver": driver,
                "final_time": final_t,
                "success": partial.is_none(),
                "message": partial.as_ref().map(|p| format!("{:?}", p.reason)).unwrap_or_default(),
                "attempts": stats.attempts,
                "accepted": stats.accepted_steps,
                "rejected": stats.rejected_steps,
                "work": counters,
                "output_clipped_steps": 0,
                "extra": stats,
            });
            (stats.emitted_samples, Vec::new(), meta, m)
        }
        ArmEngine::JvpDiscreteQuintic {
            ws,
            out_states,
            final_state,
        } => {
            let (res, m) = measure(Phase::Integration, audit, || {
                Ok(ws.integrate_sampled_into(
                    &ctx.full,
                    (0.0, case.tf),
                    &case.y0,
                    &case.times,
                    &adaptive,
                    out_states,
                    final_state,
                )?)
            })?;
            let (final_t, counters, stats, partial, driver) = res;
            let meta = json!({
                "driver": driver,
                "final_time": final_t,
                "success": partial.is_none(),
                "message": partial.as_ref().map(|p| format!("{:?}", p.reason)).unwrap_or_default(),
                "attempts": stats.attempts,
                "accepted": stats.accepted_steps,
                "rejected": stats.rejected_steps,
                "work": counters,
                "output_clipped_steps": 0,
                "extra": stats,
            });
            (stats.emitted_samples, Vec::new(), meta, m)
        }
        ArmEngine::RodasMf { linear_cfg } => {
            let sched = OutputSchedule::new(case.times.clone())?;
            let (res, m) = measure(Phase::Integration, audit, || {
                Ok(integrate_rodas5p_mf_fast_observed(
                    &ctx.full,
                    (0.0, case.tf),
                    &case.y0,
                    linear_cfg,
                    &adaptive,
                    &sched,
                )?)
            })?;
            let acc = res.observed.counters.accepted_steps;
            let rej = res.observed.counters.rejected_steps;
            let meta = json!({
                "driver": "rodas5p-mf-fast-observed",
                "final_time": res.observed.t.last().copied().unwrap_or(0.0),
                "success": res.observed.success,
                "message": res.observed.message,
                "attempts": acc + rej,
                "accepted": acc,
                "rejected": rej,
                "work": res.observed.counters,
                "output_clipped_steps": res.observed.output_clipped_steps,
                "extra": Value::Null,
            });
            (res.observed.t.len(), res.observed.y, meta, m)
        }
    };

    let ((out_t, out_y), output_m) = measure(Phase::Output, audit, || {
        let t_vec = case.times[..emitted_count.min(case.times.len())].to_vec();
        let y_vec = match &ctx.engine {
            ArmEngine::PeriodicAffine { out_states, .. }
            | ArmEngine::SparseAffine { out_states, .. }
            | ArmEngine::ResidualQuintic { out_states, .. }
            | ArmEngine::JvpDiscreteQuintic { out_states, .. } => {
                out_states[..emitted_count.min(out_states.len())].to_vec()
            }
            ArmEngine::RodasMf { .. } => owned_states,
        };
        Ok((t_vec, y_vec))
    })?;

    let callbacks = ctx.timers.as_ref().map_or(Value::Null, |t| {
        if matches!(
            ctx.arm.as_str(),
            "dd-seed-jvp" | "w6-dd12-jvp-uniform" | "w6-ddseed-gc06" | "w6-dd12-gc06" | "rodas-mf"
        ) {
            t.report(integration.seconds, "rodas")
        } else {
            t.report(integration.seconds, "imex")
        }
    });

    Ok(json!({
        "actual_output_times": out_t,
        "states": out_y,
        "native": meta,
        "phases": {
            "integration_api": integration.value(),
            "post_output": output_m.value(),
        },
        "callback_audit": callbacks,
    }))
}

pub fn main(audit: bool) -> R<()> {
    for key in [
        "OMP_NUM_THREADS",
        "OPENBLAS_NUM_THREADS",
        "MKL_NUM_THREADS",
        "RAYON_NUM_THREADS",
    ] {
        if std::env::var(key).ok().as_deref() != Some("1") {
            return Err(format!("{key}=1 required").into());
        }
    }
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 7 || !matches!(args[1].as_str(), "run" | "run-spec") {
        return Err(
            "usage: rdi_evo_wave06 (run <case> | run-spec <spec.json>) <arm> <mode> <lifecycle> <rtol>"
                .into(),
        );
    }
    let subcmd = &args[1];
    let target = &args[2];
    let arm = &args[3];
    let mode = &args[4];
    let lifecycle = &args[5];
    let rtol: f64 = args[6].parse()?;
    if !matches!(mode.as_str(), "plain" | "callbacks" | "allocation") {
        return Err("mode must be plain|callbacks|allocation".into());
    }
    if (mode == "allocation") != audit {
        return Err("allocation mode requires rdi_evo_wave06_alloc binary".into());
    }
    if !matches!(lifecycle.as_str(), "fresh" | "reuse") {
        return Err("lifecycle must be fresh|reuse".into());
    }

    let case = if subcmd == "run" {
        build_historical_case(target)?
    } else {
        build_generic_spec(target)?
    };

    if let Some(reason) = check_arm_domain_support(&case, arm) {
        let doc = json!({
            "schema": "vigilode-evo-wave06-run-v1",
            "status": "unsupported",
            "reason": reason,
            "case": case.name,
            "split": case.split,
            "arm": arm,
            "mode": mode,
            "lifecycle": lifecycle,
            "rtol": rtol,
            "atol": 0.01 * rtol,
            "n": case.n,
            "T": case.tf,
            "allocation_binary": audit,
        });
        println!("{}", serde_json::to_string(&doc)?);
        return Ok(());
    }

    let (mut ctx, setup_m) = measure(Phase::Setup, audit, || build_context(&case, arm, mode))?;
    let prime = if lifecycle == "reuse" {
        Some(execute_once(&case, &mut ctx, rtol, audit, false)?)
    } else {
        None
    };
    let measured = execute_once(&case, &mut ctx, rtol, audit, lifecycle == "reuse")?;
    let int_s = measured["phases"]["integration_api"]["seconds"]
        .as_f64()
        .unwrap_or(0.0);
    let out_s = measured["phases"]["post_output"]["seconds"]
        .as_f64()
        .unwrap_or(0.0);
    let solver_seconds = if lifecycle == "fresh" {
        setup_m.seconds + int_s + out_s
    } else {
        int_s + out_s
    };

    let doc = json!({
        "schema": "vigilode-evo-wave06-run-v1",
        "status": if measured["native"]["success"].as_bool() == Some(true) { "success" } else { "incomplete" },
        "case": case.name,
        "split": case.split,
        "arm": arm,
        "mode": mode,
        "lifecycle": lifecycle,
        "rtol": rtol,
        "atol": 0.01 * rtol,
        "n": case.n,
        "T": case.tf,
        "max_attempts": MAX_ATTEMPTS,
        "allocation_binary": audit,
        "same_backend_and_workspace": lifecycle == "reuse",
        "contract_metadata": {
            "equations": ctx.equations,
            "derivative_permission": ctx.derivative_permission,
            "interior_control": ctx.interior_control,
            "cache_policy": ctx.cache_policy,
            "setup_policy": if lifecycle == "fresh" { "included_fresh" } else { "primed_reuse" },
            "norm": "requested_time_max_rel_l2_floor_1e-30",
            "timing_authority": "diagnostic_only",
        },
        "arm_implementation_metadata": {
            "arm": ctx.arm,
            "arm_equations": ctx.arm_equations,
            "recipe_id": ctx.arm_recipe_id,
        },
        "phases": {
            "caller_setup": setup_m.value(),
            "solver_seconds": solver_seconds,
        },
        "prime": prime,
        "measured": measured,
    });
    println!("{}", serde_json::to_string(&doc)?);
    Ok(())
}
