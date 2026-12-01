//! E9: user-style smoke and failure-input probes of the sparse direct facade. arg: scenario id. One JSON line per run; a crash shows as a non-zero exit code.
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use vigilode::coloring::SparsityPattern;
use vigilode::{Atol, CallbackError, Jacobian, Options, Problem, SparseLuPath, VigilODE};
const N: usize = 50;
fn heat_rhs(y: &[f64], dy: &mut [f64]) { let n = y.len(); for i in 0..n { let l = if i > 0 { y[i - 1] } else { 0.0 }; let r = if i + 1 < n { y[i + 1] } else { 0.0 }; dy[i] = 400.0 * (l - 2.0 * y[i] + r); } }
fn heat_jvp(v: &[f64], out: &mut [f64]) { heat_rhs(v, out) }
fn tri(n: usize) -> Vec<Vec<usize>> { (0..n).map(|i| { let mut r = vec![]; if i > 0 { r.push(i - 1) }; r.push(i); if i + 1 < n { r.push(i + 1) }; r }).collect() }
fn pat(n: usize, rows: &[Vec<usize>]) -> Result<SparsityPattern, String> { SparsityPattern::from_rows(n, rows) }
fn prob(pattern: SparsityPattern, n: usize, badjvp: bool) -> Problem {
    Problem::new(n, move |_t, y, dy| { heat_rhs(y, dy); Ok::<(), CallbackError>(()) }).jacobian(Jacobian::sparse_jvp(pattern, move |_t, _y, v, out| { if badjvp { heat_jvp(v, out); for o in out.iter_mut() { *o = f64::NAN; } Ok(()) } else { heat_jvp(v, out); Ok(()) } })).autonomous()
}
fn opts(rtol: f64, atol: f64) -> Options { Options { rtol, atol: Atol::Scalar(atol), h0: 1e-6, max_steps: 200_000, ..Options::default() } }
fn report(id: &str, r: Result<vigilode::Solution, vigilode::SolveError>) { match r {
    Ok(s) => println!("{}", json!({"id": id, "outcome": "ok", "is_success": s.is_success(), "status": s.status, "stop": s.stats.stop, "t_end": s.t.last(), "finite": s.final_state().map(|y| y.iter().all(|x| x.is_finite())), "accepted": s.stats.accepted_steps, "rejected": s.stats.rejected_steps})),
    Err(e) => println!("{}", json!({"id": id, "outcome": "typed_error", "error": e.to_string()})),
} }
fn main() {
    let id = std::env::args().nth(1).unwrap_or_default(); let y0: Vec<f64> = (0..N).map(|i| (i as f64 * 0.13).sin()).collect(); let y = y0.clone();
    let good = || prob(pat(N, &tri(N)).unwrap(), N, false);
    let solve = |p: &Problem, span: (f64, f64), y0: &[f64], o: &Options| VigilODE::solve_sparse(p, span, y0, o, SparseLuPath::FlopThreshold);
    match id.as_str() {
        "ok_heat" => { let p = good(); report(&id, solve(&p, (0.0, 0.1), &y, &opts(1e-6, 1e-9))); }
        "vs_dense" => { let p = good(); let a = solve(&p, (0.0, 0.1), &y, &opts(1e-9, 1e-12)).unwrap(); let pd = Problem::new(N, |_t, y, dy| { heat_rhs(y, dy); Ok::<(), CallbackError>(()) }).autonomous(); let b = vigilode::Rodas5p::solve(&pd, (0.0, 0.1), &y, &opts(1e-9, 1e-12)).unwrap(); let d = a.final_state().unwrap().iter().zip(b.final_state().unwrap()).map(|(x, z)| (x - z).abs()).fold(0.0, f64::max); println!("{}", json!({"id": id, "outcome": "ok", "max_diff_vs_dense_route": d})); }
        "pattern_missing" => { let mut rows = tri(N); rows[10] = vec![9, 10]; let p = prob(pat(N, &rows).unwrap(), N, false); report(&id, solve(&p, (0.0, 0.1), &y, &opts(1e-6, 1e-9))); }
        "pattern_unsorted" => { println!("{}", json!({"id": id, "outcome": if pat(N, &vec![vec![2, 1], vec![0]]).is_err() { "typed_error" } else { "accepted" }})); }
        "pattern_wrong_n" => { let p = prob(pat(N + 1, &tri(N + 1)).unwrap(), N, false); report(&id, solve(&p, (0.0, 0.1), &y, &opts(1e-6, 1e-9))); }
        "y0_short" => { let p = good(); report(&id, solve(&p, (0.0, 0.1), &y[..N - 1], &opts(1e-6, 1e-9))); }
        "y0_nan" => { let p = good(); let mut z = y.clone(); z[3] = f64::NAN; report(&id, solve(&p, (0.0, 0.1), &z, &opts(1e-6, 1e-9))); }
        "jvp_nan" => { let p = prob(pat(N, &tri(N)).unwrap(), N, true); report(&id, solve(&p, (0.0, 0.1), &y, &opts(1e-6, 1e-9))); }
        "rhs_fatal" => { let p = Problem::new(N, |t, y, dy| { heat_rhs(y, dy); if t > 0.02 { Err(CallbackError::Fatal("probe".into())) } else { Ok(()) } }).jacobian(Jacobian::sparse_jvp(pat(N, &tri(N)).unwrap(), |_t, _y, v, out| { heat_jvp(v, out); Ok(()) })).autonomous(); report(&id, solve(&p, (0.0, 0.1), &y, &opts(1e-6, 1e-9))); }
        "rhs_recoverable_then_ok" => { let c = Arc::new(AtomicUsize::new(0)); let cc = c.clone(); let p = Problem::new(N, move |_t, y, dy| { heat_rhs(y, dy); if cc.fetch_add(1, Ordering::Relaxed) == 2 { Err(CallbackError::Recoverable("once".into())) } else { Ok(()) } }).jacobian(Jacobian::sparse_jvp(pat(N, &tri(N)).unwrap(), |_t, _y, v, out| { heat_jvp(v, out); Ok(()) })).autonomous(); report(&id, solve(&p, (0.0, 0.1), &y, &opts(1e-6, 1e-9))); }
        "rtol_zero" => { let p = good(); report(&id, solve(&p, (0.0, 0.1), &y, &opts(0.0, 0.0))); }
        "rtol_nan" => { let p = good(); report(&id, solve(&p, (0.0, 0.1), &y, &opts(f64::NAN, 1e-9))); }
        "span_reverse" => { let p = good(); report(&id, solve(&p, (0.1, 0.0), &y, &opts(1e-6, 1e-9))); }
        "span_zero" => { let p = good(); report(&id, solve(&p, (0.1, 0.1), &y, &opts(1e-6, 1e-9))); }
        "span_inf" => { let p = good(); report(&id, solve(&p, (0.0, f64::INFINITY), &y, &opts(1e-6, 1e-9))); }
        "n1" => { let p = Problem::new(1, |_t, y, dy| { dy[0] = -1000.0 * (y[0] - 1.0); Ok::<(), CallbackError>(()) }).jacobian(Jacobian::sparse_jvp(pat(1, &vec![vec![0]]).unwrap(), |_t, _y, v, out| { out[0] = -1000.0 * v[0]; Ok(()) })).autonomous(); report(&id, solve(&p, (0.0, 0.1), &[0.0], &opts(1e-6, 1e-9))); }
        "h0_zero" => { let p = good(); let mut o = opts(1e-6, 1e-9); o.h0 = 0.0; report(&id, solve(&p, (0.0, 0.1), &y, &o)); }
        "h0_negative" => { let p = good(); let mut o = opts(1e-6, 1e-9); o.h0 = -1.0; report(&id, solve(&p, (0.0, 0.1), &y, &o)); }
        "max_steps_zero" => { let p = good(); let mut o = opts(1e-6, 1e-9); o.max_steps = 0; report(&id, solve(&p, (0.0, 0.1), &y, &o)); }
        "wrong_sign_jacobian" => { let p = Problem::new(N, |_t, y, dy| { heat_rhs(y, dy); Ok::<(), CallbackError>(()) }).jacobian(Jacobian::sparse_jvp(pat(N, &tri(N)).unwrap(), |_t, _y, v, out| { heat_jvp(v, out); for o in out.iter_mut() { *o = -*o; } Ok(()) })).autonomous(); report(&id, solve(&p, (0.0, 0.1), &y, &opts(1e-6, 1e-9))); }
        "jvp_error_typed" => { let p = Problem::new(N, |_t, y, dy| { heat_rhs(y, dy); Ok::<(), CallbackError>(()) }).jacobian(Jacobian::sparse_jvp(pat(N, &tri(N)).unwrap(), |_t, _y, _v, _out| Err(CallbackError::Fatal("jvp".into())))).autonomous(); report(&id, solve(&p, (0.0, 0.1), &y, &opts(1e-6, 1e-9))); }
        "atol_negative" => { let p = good(); report(&id, solve(&p, (0.0, 0.1), &y, &opts(1e-6, -1.0))); }
        // declared pattern is tridiagonal but the true operator also couples i -> i+3 (one entry outside the pattern): which route detects it, and how wrong is the result?
        "undeclared_sparse" | "undeclared_default" => {
            let f = |y: &[f64], dy: &mut [f64]| { heat_rhs(y, dy); for i in 0..N { let j = i + 3; if j < N { dy[i] += 800.0 * (y[j] - y[i]); } } };
            let jv = move |v: &[f64], out: &mut [f64]| { heat_jvp(v, out); for i in 0..N { let j = i + 3; if j < N { out[i] += 800.0 * (v[j] - v[i]); } } };
            let p = Problem::new(N, move |_t, y, dy| { f(y, dy); Ok::<(), CallbackError>(()) }).jacobian(Jacobian::sparse_jvp(pat(N, &tri(N)).unwrap(), move |_t, _y, v, out| { jv(v, out); Ok(()) })).autonomous();
            let dense = Problem::new(N, move |_t, y, dy| { let mut d2 = vec![0.0; N]; let g = |y: &[f64], dy: &mut [f64]| { heat_rhs(y, dy); for i in 0..N { let j = i + 3; if j < N { dy[i] += 800.0 * (y[j] - y[i]); } } }; g(y, &mut d2); dy.copy_from_slice(&d2); Ok::<(), CallbackError>(()) }).autonomous();
            let r = vigilode::Rodas5p::solve(&dense, (0.0, 0.05), &y, &opts(1e-10, 1e-13)).unwrap().final_state().unwrap().to_vec();
            let sol = if id.ends_with("sparse") { VigilODE::solve_sparse(&p, (0.0, 0.05), &y, &opts(1e-6, 1e-9), SparseLuPath::FlopThreshold) } else { vigilode::Rodas5p::solve(&p, (0.0, 0.05), &y, &opts(1e-6, 1e-9)) };
            match sol { Ok(s) => { let e = s.final_state().unwrap().iter().zip(&r).map(|(a, b)| (a - b).abs() / (1e-9 + 1e-6 * b.abs())).fold(0.0, f64::max); println!("{}", json!({"id": id, "outcome": "ok", "is_success": s.is_success(), "accepted": s.stats.accepted_steps, "rejected": s.stats.rejected_steps, "weighted_error_in_tolerance_units": e, "route": s.stats.route.driver_id})); } Err(e) => println!("{}", json!({"id": id, "outcome": "typed_error", "error": e.to_string()})) }
        }
        other => println!("{}", json!({"id": other, "outcome": "unknown scenario"})),
    }
    let _ = y0;
}
