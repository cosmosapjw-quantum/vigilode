//! K1 actual native shifted solve and ARK43 IVP training, fixed L only.
#[path = "imex_adversarial_bench/cases.rs"]
mod cases;
#[path = "imex_adversarial_bench/peers.rs"]
mod peers;
use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{WorkCounters, safe_l2};
use rodas5p_integrators::imex_rosenbrock::ImexShiftReuseMode;
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, MatrixFreeKrylovImexLinear, OutputSchedule, SparseDirectImexLinear,
    SparseLinearPart,
};
use rodas5p_krylov::GmresConfig;
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};
type R<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const SHIFTS: [f64; 20] = [
    0.00025, 0.0005, 0.001, 0.002, 0.002, 0.001, 0.0005, 0.00025, 0.003, 0.0015, 0.00075, 0.0015,
    0.002, 0.002, 0.002, 0.001, 0.0005, 0.001, 0.002, 0.001,
];
const REF: &str = include_str!("../../../research/vigilode_rdi/H0/REFERENCES.json");
enum Backend {
    Mf(MatrixFreeKrylovImexLinear),
    Direct(SparseDirectImexLinear),
}
impl Backend {
    fn linear(&mut self) -> &mut dyn ImexStiffLinear {
        match self {
            Self::Mf(x) => x,
            Self::Direct(x) => x,
        }
    }
    fn telemetry(&self) -> Value {
        match self {
            Self::Mf(x) => {
                let (p, g) = x.shift_reuse_retained_bytes();
                json!({"reuse":x.shift_reuse_stats(),"projection_bytes":p,"gmres_bytes":g})
            }
            Self::Direct(_) => json!({"reuse":null,"projection_bytes":null,"gmres_bytes":null}),
        }
    }
}
fn gmres() -> GmresConfig {
    GmresConfig {
        restart: 40,
        max_arnoldi: 400,
        rtol: 1e-8,
        atol: 1e-12,
    }
}
fn lapply(lp: &SparseLinearPart, x: &[f64], o: &mut [f64]) {
    o.fill(0.);
    for (j, &xj) in x.iter().enumerate() {
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            o[lp.row_idx[k]] += lp.values[k] * xj;
        }
    }
}
fn backend(lp: &SparseLinearPart, n: usize, arm: &str) -> R<Backend> {
    if arm == "direct" {
        return Ok(Backend::Direct(SparseDirectImexLinear::new(
            lp,
            SparseLuPath::FlopThreshold,
        )?));
    }
    let l = lp.clone();
    let b = MatrixFreeKrylovImexLinear::new(
        n,
        true,
        Arc::new(move |_, v, o| {
            lapply(&l, v, o);
            Ok(())
        }),
        gmres(),
    )?;
    let b = match arm {
        "baseline" => b,
        "refresh" => b.with_fixed_operator_shift_reuse(ImexShiftReuseMode::Refresh)?,
        "transport" => b.with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)?,
        _ => return Err("unknown arm".into()),
    };
    Ok(Backend::Mf(b))
}
fn from_case(c: &cases::ImexBenchCase) -> R<SparseLinearPart> {
    let (cp, ri, va) = c.csc_slices();
    Ok(SparseLinearPart::new(
        c.n,
        c.n,
        cp.iter().map(|x| *x as usize).collect(),
        ri.iter().map(|x| *x as usize).collect(),
        va.to_vec(),
    )?)
}
fn history(name: &str) -> R<cases::ImexBenchCase> {
    cases::build_all_cases()
        .into_iter()
        .find(|c| c.id == name)
        .ok_or_else(|| "unknown historical case".into())
}
fn synthetic(name: &str) -> R<(usize, SparseLinearPart)> {
    let n = match name {
        "diag32" | "nonnormal32" => 32,
        "diffusion64" => 64,
        "diffusion256" => 256,
        _ => return Err("unknown synthetic case".into()),
    };
    let mut cp = vec![0];
    let mut ri = vec![];
    let mut va = vec![];
    let rate = 0.04 * (n * n) as f64;
    for j in 0..n {
        for i in 0..n {
            let v = match name {
                "diag32" => {
                    if i == j {
                        -1. - 3. * i as f64
                    } else {
                        0.
                    }
                }
                "nonnormal32" => {
                    if i == j {
                        -20. - 0.25 * i as f64
                    } else if j == i + 1 {
                        200.
                    } else {
                        0.
                    }
                }
                _ => {
                    if i == j {
                        -2. * rate
                    } else if i == (j + 1) % n || i == (j + n - 1) % n {
                        rate
                    } else {
                        0.
                    }
                }
            };
            if i == j || v != 0. {
                ri.push(i);
                va.push(v);
            }
        }
        cp.push(ri.len());
    }
    Ok((n, SparseLinearPart::new(n, n, cp, ri, va)?))
}
fn rel(a: &[f64], b: &[f64]) -> f64 {
    safe_l2(&a.iter().zip(b).map(|(a, b)| a - b).collect::<Vec<_>>()) / safe_l2(b).max(1e-30)
}
fn row_l(lp: &SparseLinearPart, n: usize) -> Vec<Vec<(usize, f64)>> {
    let mut rows = vec![vec![]; n];
    for j in 0..n {
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            rows[lp.row_idx[k]].push((j, lp.values[k]));
        }
    }
    rows
}
fn row_apply(rows: &[Vec<(usize, f64)>], x: &[f64], out: &mut [f64]) {
    for (r, y) in rows.iter().zip(out) {
        *y = r.iter().map(|(j, v)| v * x[*j]).sum();
    }
}
fn sequence(name: &str, arm: &str) -> R<Value> {
    let start = Instant::now();
    let (n, lp) = if name.starts_with("IMEX-") {
        let c = history(name)?;
        (c.n, from_case(&c)?)
    } else {
        synthetic(name)?
    };
    let rows = row_l(&lp, n);
    let mut b = backend(&lp, n, arm)?;
    let mut w = WorkCounters::default();
    let mut results = Vec::new();
    let mut raw_solution = vec![0.; n];
    let mut oracle = vec![0.; n];
    let mut x = vec![0.; n];
    let mut rhs = vec![0.; n];
    let mut prep = 0.;
    let mut solve = 0.;
    let setup = start.elapsed().as_secs_f64();
    for (k, sigma) in SHIFTS.iter().copied().enumerate() {
        let st = Instant::now();
        let prepared = b.linear().prepare_shifted(k as f64, sigma, &mut w);
        prep += st.elapsed().as_secs_f64();
        if let Err(e) = prepared {
            for j in 0..5 {
                results.push(json!({"shift_index":k,"rhs_index":j,"shift":sigma,"status":"prepare_failure","message":e.to_string()}));
            }
            continue;
        }
        for j in 0..5 {
            for (i, slot) in x.iter_mut().enumerate().take(n) {
                let z = (i + 1) as f64;
                *slot = (0.11 * z + 0.02 * k as f64).sin()
                    + 0.2 * (0.31 * z + 0.08 * j as f64).cos()
                    + 0.01 * j as f64 * (0.7 * z).sin();
            }
            row_apply(&rows, &x, &mut rhs);
            for i in 0..n {
                rhs[i] = x[i] - sigma * rhs[i];
            }
            let tol = 1e-10 * safe_l2(&rhs).max(1e-30);
            let st = Instant::now();
            let rr = b
                .linear()
                .solve_shifted_into(&rhs, &mut raw_solution, tol, &mut w);
            solve += st.elapsed().as_secs_f64();
            if let Err(e) = rr {
                results.push(json!({"shift_index":k,"rhs_index":j,"shift":sigma,"status":"solve_failure","message":e.to_string(),"tol":tol}));
                continue;
            }
            row_apply(&rows, &raw_solution, &mut oracle);
            let ln = safe_l2(&oracle);
            for i in 0..n {
                oracle[i] = rhs[i] - (raw_solution[i] - sigma * oracle[i]);
            }
            let r = safe_l2(&oracle);
            let margin = 64. * f64::EPSILON * (safe_l2(&rhs) + safe_l2(&raw_solution) + sigma * ln);
            if !r.is_finite() || !margin.is_finite() {
                return Err("nonfinite oracle".into());
            }
            results.push(json!({"shift_index":k,"rhs_index":j,"shift":sigma,"status":"success","tol":tol,"residual_l2":r,"roundoff_margin":margin,"strict":r<=tol,"within_roundoff_margin":r<=tol+margin,"relative_solution_error":rel(&raw_solution,&x),"rhs":rhs,"exact_x":x,"solution":raw_solution}));
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    Ok(
        json!({"mode":"sequence","case":name,"arm":arm,"n":n,"status":"completed","csc":{"col_ptr":lp.col_ptr,"row_idx":lp.row_idx,"values":lp.values},"rows":results,"work":w,"telemetry":b.telemetry(),"setup_seconds":setup,"prepare_seconds":prep,"solve_seconds":solve,"kernel_seconds":prep+solve,"wall_seconds":elapsed}),
    )
}
fn ivp(name: &str, arm: &str, rtol: f64) -> R<Value> {
    let start = Instant::now();
    let c = history(name)?;
    let n = c.n;
    let lp = from_case(&c)?;
    let mut b = backend(&lp, n, arm)?;
    let p: ImexSplitProblem = c.build_imex_problem(&cases::WallCapGuard::new(105.));
    let j: Value = serde_json::from_str(REF)?;
    let r = &j["cases"][name];
    let refs: Vec<Vec<f64>> = serde_json::from_value(r["reference"].clone())?;
    if refs.len() != 11 || rel(&refs[0], &c.y0) > 2e-15 {
        return Err("reference IC mismatch".into());
    }
    let mut ws = ImexRosenbrockWorkspace::new(n)?;
    let a = AdaptiveStepConfig {
        atol: 0.01 * rtol,
        rtol,
        initial_step: 1e-4,
        max_attempts: 10000,
        ..Default::default()
    };
    let sched = OutputSchedule::new(vec![0., c.tf])?;
    let setup = start.elapsed().as_secs_f64();
    let st = Instant::now();
    let result = ws.integrate_dense_observed(
        &p,
        b.linear(),
        (0., c.tf),
        &c.y0,
        &a,
        &sched,
        &ImexRosenbrockConfig::default(),
    );
    let solve = st.elapsed().as_secs_f64();
    let mut row = match result {
        Err(e) => json!({"status":"typed_failure","message":e.to_string()}),
        Ok((out, segs)) => {
            let mut r = json!({"status":if out.observed.success{"success"}else{"incomplete"},"message":out.observed.message,"attempts":out.attempts,"accepted":out.accepted_steps,"rejected":out.rejected_steps,"work":out.observed.counters});
            if out.observed.success {
                let mut observations = vec![];
                let mut max = 0.0_f64;
                let mut ep = 0.;
                for (k, reference) in refs.iter().enumerate().take(11) {
                    let mut y = vec![0.; n];
                    segs.evaluate_into(c.tf * k as f64 / 10., &mut y)?;
                    let e = rel(&y, reference);
                    if !e.is_finite() {
                        return Err("nonfinite metric".into());
                    }
                    max = max.max(e);
                    ep = e;
                    observations.push(y);
                }
                r["error"] = json!(max);
                r["endpoint"] = json!(ep);
                r["observations"] = json!(observations);
            }
            r
        }
    };
    row["mode"] = json!("ivp");
    row["case"] = json!(name);
    row["arm"] = json!(arm);
    row["rtol"] = json!(rtol);
    row["n"] = json!(n);
    row["reference_proxy"] = r["proxy"].clone();
    row["telemetry"] = b.telemetry();
    row["setup_seconds"] = json!(setup);
    row["solve_seconds"] = json!(solve);
    row["wall_seconds"] = json!(start.elapsed().as_secs_f64());
    Ok(row)
}
fn main() -> R<()> {
    let args: Vec<_> = std::env::args().collect();
    let row = match args.get(1).map(String::as_str) {
        Some("sequence") if args.len() == 4 => sequence(&args[2], &args[3])?,
        Some("ivp") if args.len() == 5 => ivp(&args[2], &args[3], args[4].parse()?)?,
        _ => return Err("usage: rdi_k1 sequence CASE ARM | ivp CASE ARM RTOL".into()),
    };
    println!("{}", serde_json::to_string(&row)?);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    #[test]
    fn fixed_operator_permission_and_epoch_invalidation() {
        let rate = Arc::new(AtomicU64::new(2f64.to_bits()));
        let r = rate.clone();
        let cb: rodas5p_integrators::LinearJvpFn = Arc::new(move |_, x, o| {
            let k = f64::from_bits(r.load(Ordering::SeqCst));
            for (y, x) in o.iter_mut().zip(x) {
                *y = -k * x
            }
            Ok(())
        });
        assert!(
            MatrixFreeKrylovImexLinear::new(2, false, cb.clone(), gmres())
                .unwrap()
                .with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)
                .is_err()
        );
        let mut b = MatrixFreeKrylovImexLinear::new(2, true, cb, gmres())
            .unwrap()
            .with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)
            .unwrap();
        let mut w = WorkCounters::default();
        let mut u = [0.; 2];
        b.prepare_shifted(0., 0.25, &mut w).unwrap();
        b.solve_shifted_into(&[1., 3.], &mut u, 1e-12, &mut w)
            .unwrap();
        let bytes = b.shift_reuse_retained_bytes();
        b.prepare_shifted(1., 0.5, &mut w).unwrap();
        b.solve_shifted_into(&[1., 3.], &mut u, 1e-12, &mut w)
            .unwrap();
        assert!(rel(&u, &[0.5, 1.5]) < 1e-12);
        assert!(b.shift_reuse_stats().transported_columns > 0);
        b.invalidate_shift_reuse();
        rate.store(4f64.to_bits(), Ordering::SeqCst);
        assert!(
            b.solve_shifted_into(&[1., 3.], &mut u, 1e-12, &mut w)
                .is_err()
        );
        b.prepare_shifted(2., 0.5, &mut w).unwrap();
        b.solve_shifted_into(&[1., 3.], &mut u, 1e-12, &mut w)
            .unwrap();
        assert!(rel(&u, &[1. / 3., 1.]) < 1e-12);
        b.solve_shifted_into(&[0., 0.], &mut u, 1e-12, &mut w)
            .unwrap();
        assert_eq!(u, [0., 0.]);
        assert_eq!(bytes, b.shift_reuse_retained_bytes());
        assert!(b.prepare_shifted(3., f64::NAN, &mut w).is_err());
        assert!(
            b.solve_shifted_into(&[1., 3.], &mut u, 1e-12, &mut w)
                .is_err()
        );
    }
    #[test]
    fn bad_shift_ratio_resets_then_recovers() {
        let (n, lp) = synthetic("diag32").unwrap();
        let mut b = backend(&lp, n, "transport").unwrap();
        let mut w = WorkCounters::default();
        let mut u = vec![0.; n];
        let rhs = vec![1.; n];
        b.linear().prepare_shifted(0., 1e-5, &mut w).unwrap();
        b.linear()
            .solve_shifted_into(&rhs, &mut u, 1e-10, &mut w)
            .unwrap();
        b.linear().prepare_shifted(1., 0.001, &mut w).unwrap();
        b.linear()
            .solve_shifted_into(&rhs, &mut u, 1e-10, &mut w)
            .unwrap();
        assert_eq!(b.telemetry()["reuse"]["ratio_resets"], 1);
        let mut r = vec![0.; n];
        lapply(&lp, &u, &mut r);
        for i in 0..n {
            r[i] = rhs[i] - u[i] + 0.001 * r[i];
        }
        assert!(safe_l2(&r) <= 1e-10);
    }
    #[test]
    fn stale_proposal_cannot_skip_current_residual() {
        // Deliberate contract mutation: change J without invalidate. The live
        // residual guard still prevents false exact exit in this finite example.
        let rate = Arc::new(AtomicU64::new(2f64.to_bits()));
        let r = rate.clone();
        let cb: rodas5p_integrators::LinearJvpFn = Arc::new(move |_, x, o| {
            let k = f64::from_bits(r.load(Ordering::SeqCst));
            for (y, x) in o.iter_mut().zip(x) {
                *y = -k * x
            }
            Ok(())
        });
        let mut b = MatrixFreeKrylovImexLinear::new(2, true, cb, gmres())
            .unwrap()
            .with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)
            .unwrap();
        let mut w = WorkCounters::default();
        let mut u = [0.; 2];
        b.prepare_shifted(0., 0.25, &mut w).unwrap();
        b.solve_shifted_into(&[1., 3.], &mut u, 1e-12, &mut w)
            .unwrap();
        rate.store(40f64.to_bits(), Ordering::SeqCst);
        b.prepare_shifted(1., 0.25, &mut w).unwrap();
        b.solve_shifted_into(&[1., 3.], &mut u, 1e-12, &mut w)
            .unwrap();
        assert!(rel(&u, &[1. / 11., 3. / 11.]) < 1e-12);
    }
}
