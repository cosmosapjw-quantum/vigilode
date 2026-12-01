//! E9 supplement (post-registration, see the change log of PREREGISTRATION.md): what a correct and a wrong sparsity declaration do to the
//! result, on both routes that read it (opt-in sparse direct and the shipped default), and two constant-coefficient smoke problems.
//! Errors are max |y - y_ref| / (atol + rtol |y_ref|) ("tolerance units") at the end point; references: dense default route at rtol 1e-11
//! (small problems) or the exact semidiscrete solution (box).
use serde_json::json;
use vigilode::coloring::SparsityPattern;
use vigilode::spatial::{DiffusionGrid, SpatialRows};
use vigilode::{Atol, CallbackError, Jacobian, Options, Problem, Rodas5p, SparseLuPath, VigilODE};
const N: usize = 50;
fn heat(y: &[f64], dy: &mut [f64]) { let n = y.len(); for i in 0..n { let l = if i > 0 { y[i - 1] } else { 0.0 }; let r = if i + 1 < n { y[i + 1] } else { 0.0 }; dy[i] = 400.0 * (l - 2.0 * y[i] + r); } }
fn coupled(y: &[f64], dy: &mut [f64]) { heat(y, dy); for i in 0..y.len() { let j = i + 3; if j < y.len() { dy[i] += 800.0 * (y[j] - y[i]); } } }
fn tri(n: usize) -> Vec<Vec<usize>> { (0..n).map(|i| { let mut r = vec![]; if i > 0 { r.push(i - 1) }; r.push(i); if i + 1 < n { r.push(i + 1) }; r }).collect() }
fn tri3(n: usize) -> Vec<Vec<usize>> { tri(n).into_iter().enumerate().map(|(i, mut r)| { if i + 3 < n { r.push(i + 3) }; r }).collect() }
fn pat(n: usize, rows: &[Vec<usize>]) -> SparsityPattern { SparsityPattern::from_rows(n, rows).unwrap() }
type Op = fn(&[f64], &mut [f64]);
fn linear(n: usize, op: Op, rows: &[Vec<usize>], sign: f64) -> Problem {
    Problem::new(n, move |_t, y, dy| { op(y, dy); Ok::<(), CallbackError>(()) })
        .jacobian(Jacobian::sparse_jvp(pat(n, rows), move |_t, _y, v, out| { op(v, out); for o in out.iter_mut() { *o *= sign; } Ok(()) })).autonomous()
}
fn dense(n: usize, op: Op) -> Problem { Problem::new(n, move |_t, y, dy| { op(y, dy); Ok::<(), CallbackError>(()) }).autonomous() }
fn opts(rtol: f64) -> Options { Options { rtol, atol: Atol::Scalar(1e-3 * rtol), h0: 1e-6, max_steps: 1_000_000, ..Options::default() } }
fn units(a: &[f64], b: &[f64], rtol: f64) -> f64 { a.iter().zip(b).map(|(x, r)| (x - r).abs() / (1e-3 * rtol + rtol * r.abs())).fold(0.0, f64::max) }
fn emit(case: &str, rtol: f64, p: &Problem, span: (f64, f64), y0: &[f64], reference: &[f64]) {
    for route in ["sparse_direct", "default"] {
        let r = if route == "sparse_direct" { VigilODE::solve_sparse(p, span, y0, &opts(rtol), SparseLuPath::FlopThreshold) } else { Rodas5p::solve(p, span, y0, &opts(rtol)) };
        match r {
            Ok(s) => println!("{}", json!({"case": case, "route": route, "driver": s.stats.route.driver_id, "rtol": rtol, "success": s.is_success(), "accepted": s.stats.accepted_steps, "rejected": s.stats.rejected_steps, "error_in_tolerance_units": units(s.final_state().unwrap(), reference, rtol)})),
            Err(e) => println!("{}", json!({"case": case, "route": route, "rtol": rtol, "typed_error": e.to_string()})),
        }
    }
}
fn main() {
    let y: Vec<f64> = (0..N).map(|i| (i as f64 * 0.13).sin()).collect();
    for rtol in [1e-4, 1e-6] {
        let span = (0.0, 0.05);
        let rh = Rodas5p::solve(&dense(N, heat), span, &y, &opts(1e-11)).unwrap().final_state().unwrap().to_vec();
        emit("tridiagonal operator, correct declaration", rtol, &linear(N, heat, &tri(N), 1.0), span, &y, &rh);
        let mut missing = tri(N); missing[10] = vec![9, 10];
        emit("tridiagonal operator, one entry (10,11) not declared", rtol, &linear(N, heat, &missing, 1.0), span, &y, &rh);
        emit("tridiagonal operator, JVP with the wrong sign", rtol, &linear(N, heat, &tri(N), -1.0), span, &y, &rh);
        let rc = Rodas5p::solve(&dense(N, coupled), span, &y, &opts(1e-11)).unwrap().final_state().unwrap().to_vec();
        emit("operator with (i,i+3) coupling, full declaration", rtol, &linear(N, coupled, &tri3(N), 1.0), span, &y, &rc);
        emit("operator with (i,i+3) coupling, tridiagonal declaration", rtol, &linear(N, coupled, &tri(N), 1.0), span, &y, &rc);
        // constant-coefficient box: exact solution of the semidiscrete system
        let (nx, ny) = (16usize, 16usize); let g = DiffusionGrid::periodic_box([nx, ny], [1.0, 1.0], [1.0, 1.0]).unwrap();
        let (gr, gj) = (g.clone(), g.clone());
        let pb = Problem::new(nx * ny, move |_t, u, du| gr.apply(u, du, SpatialRows::Serial)).jacobian(Jacobian::sparse_jvp(g.sparsity_pattern().unwrap(), move |_t, _u, v, out| gj.apply(v, out, SpatialRows::Serial))).autonomous();
        let tau = std::f64::consts::TAU; let t1 = 0.02;
        let shape = |fx: f64, fy: f64| -> Vec<f64> { (0..nx * ny).map(|k| { let (i, j) = (k % nx, k / nx); 2.0 + fx * (tau * i as f64 / nx as f64).cos() + fy * 0.5 * (tau * 2.0 * j as f64 / ny as f64).sin() }).collect() };
        let lam = |k: f64, n: f64| 4.0 * n * n * (std::f64::consts::PI * k / n).sin().powi(2);
        let (l1, l2) = (lam(1.0, nx as f64), lam(2.0, ny as f64));
        emit("2D periodic box heat, constant coefficients, exact reference", rtol, &pb, (0.0, t1), &shape(1.0, 1.0), &shape((-l1 * t1).exp(), (-l2 * t1).exp()));
        // constant-coefficient sphere: dense reference
        let g = DiffusionGrid::sphere(12, 24, 1.0, 1.0).unwrap(); let n = g.dimension();
        let (gr, gj, gd) = (g.clone(), g.clone(), g.clone());
        let ps = Problem::new(n, move |_t, u, du| gr.apply(u, du, SpatialRows::Serial)).jacobian(Jacobian::sparse_jvp(g.sparsity_pattern().unwrap(), move |_t, _u, v, out| gj.apply(v, out, SpatialRows::Serial))).autonomous();
        let y0: Vec<f64> = (0..n).map(|i| { let th = std::f64::consts::PI * ((i / 24) as f64 + 0.5) / 12.0; let ph = tau * (i % 24) as f64 / 24.0; 1.0 + 0.4 * th.cos() + 0.3 * th.sin() * (ph + 0.3).cos() }).collect();
        let rs = Rodas5p::solve(&Problem::new(n, move |_t, u, du| gd.apply(u, du, SpatialRows::Serial)).autonomous(), (0.0, 0.1), &y0, &opts(1e-11)).unwrap().final_state().unwrap().to_vec();
        emit("sphere 12x24 heat, constant coefficients, dense reference", rtol, &ps, (0.0, 0.1), &y0, &rs);
    }
}
