//! Fixed source-bound work-precision diagnostics, no runtime modifications.
use serde_json::{Value, json};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};
use vigilode::spatial::{
    BoxTransform, DiffusionGrid, SeparableStages,
    mol::{
        self, AllenCahn, Boundary, CartesianGrid, CartesianLaplacian, MolOperator, SphereGrid,
        SphereLaplacian,
    },
};
use vigilode::{
    Atol, CallbackError, Jacobian, Options, Problem, Rodas5p, Solution, SolveError, VigilODE,
};
struct Count;
static TRACK: AtomicBool = AtomicBool::new(false);
static ALLOC: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static CALLBACK_ALLOC: AtomicU64 = AtomicU64::new(0);
fn record(n: usize) {
    if TRACK.load(Ordering::Relaxed) {
        ALLOC.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(n as u64, Ordering::Relaxed);
    }
}
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        record(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        record(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        record(n);
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static GLOBAL: Count = Count;
fn measure<T>(f: impl FnOnce() -> T) -> (T, Value) {
    ALLOC.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
    CALLBACK_ALLOC.store(0, Ordering::Relaxed);
    TRACK.store(true, Ordering::SeqCst);
    let v = f();
    TRACK.store(false, Ordering::SeqCst);
    (
        v,
        json!({"requests":ALLOC.load(Ordering::Relaxed),"requested_bytes":BYTES.load(Ordering::Relaxed),"callback_interval_requests":CALLBACK_ALLOC.load(Ordering::Relaxed)}),
    )
}
fn call<T>(f: impl FnOnce() -> T) -> T {
    if !TRACK.load(Ordering::Relaxed) {
        return f();
    }
    let n = ALLOC.load(Ordering::Relaxed);
    let r = f();
    CALLBACK_ALLOC.fetch_add(ALLOC.load(Ordering::Relaxed) - n, Ordering::Relaxed);
    r
}
fn cb(e: rodas5p_core::CoreError) -> CallbackError {
    match e {
        rodas5p_core::CoreError::NonFinite(x) => CallbackError::Recoverable(x),
        x => CallbackError::Fatal(x.to_string()),
    }
}
fn floats(c: &Value, k: &str) -> Vec<f64> {
    c[k].as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}
fn ints(c: &Value, k: &str) -> Vec<usize> {
    c[k].as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect()
}
fn op(c: &Value) -> Arc<dyn MolOperator> {
    let id = c["id"].as_str().unwrap();
    let n = ints(c, "cells");
    let d = floats(c, "D");
    if id == "sphere" {
        return Arc::new(
            SphereLaplacian::new(
                SphereGrid::new(n[0], n[1], c["radius"].as_f64().unwrap()).unwrap(),
                d[0],
            )
            .unwrap(),
        );
    }
    let l = floats(c, "lengths");
    let bc: Vec<_> = c["bc"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| match x.as_str().unwrap() {
            "P" => Boundary::Periodic,
            "N" => Boundary::NeumannZero,
            "D" => Boundary::DirichletZero,
            _ => panic!(),
        })
        .collect();
    let g = CartesianGrid::new(&n, &l, &bc).unwrap();
    if id == "allen" {
        Arc::new(AllenCahn::new(g, d[0]).unwrap())
    } else {
        Arc::new(CartesianLaplacian::new(g, &d).unwrap())
    }
}
fn prepare(c: &Value, arm: &str) -> (Problem, Option<SeparableStages>) {
    let o = op(c);
    let rhs = o.clone();
    let n = o.dimension();
    let p = Problem::new(n, move |t, y, out| {
        call(|| rhs.apply_into(t, y, out).map_err(cb))
    })
    .jacobian(Jacobian::jvp(move |t, y, v, out| {
        call(|| o.jvp_into(t, y, v, out).map_err(cb))
    }))
    .autonomous();
    if arm == "protected" {
        return (p, None);
    }
    let cells = ints(c, "cells");
    let d = floats(c, "D");
    let g = match c["id"].as_str().unwrap() {
        "box2" => DiffusionGrid::periodic_box::<2>(
            cells.try_into().unwrap(),
            floats(c, "lengths").try_into().unwrap(),
            d.try_into().unwrap(),
        )
        .unwrap(),
        "box3" => DiffusionGrid::periodic_box::<3>(
            cells.try_into().unwrap(),
            floats(c, "lengths").try_into().unwrap(),
            d.try_into().unwrap(),
        )
        .unwrap(),
        "sphere" => {
            DiffusionGrid::sphere(cells[0], cells[1], c["radius"].as_f64().unwrap(), d[0]).unwrap()
        }
        _ => panic!("unsupported"),
    };
    let tr = if arm == "fourier-complex" {
        BoxTransform::Complex
    } else {
        BoxTransform::PairedReal
    };
    (
        p,
        Some(g.separable_stages(0.).unwrap().with_box_transform(tr)),
    )
}
fn solve(
    p: &Problem,
    s: &Option<SeparableStages>,
    y: &[f64],
    tf: f64,
    o: &Options,
) -> Result<Solution, SolveError> {
    match s {
        None => Rodas5p::solve(p, (0., tf), y, o),
        Some(s) => VigilODE::solve_separable(p, (0., tf), y, o, s),
    }
}
fn error(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs() / (1. + b.abs()))
        .fold(0., f64::max)
}
fn normdiff(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f64::max)
        / b.iter().map(|v| v.abs()).fold(1., f64::max)
}
fn row(sol: Result<Solution, SolveError>, c: &Value, y: &[f64], rf: &[f64]) -> Value {
    match sol {
        Ok(s) => {
            let ok = s.is_success()
                && s.t.last() == Some(&c["tf"].as_f64().unwrap())
                && s.final_state()
                    .is_some_and(|x| x.len() == rf.len() && x.iter().all(|v| v.is_finite()));
            let e = if ok {
                Some(error(s.final_state().unwrap(), rf))
            } else {
                None
            };
            let mass = if ok && c["conservative"].as_bool().unwrap() {
                let w = floats(c, "weights");
                let a = y.iter().zip(&w).map(|(x, w)| x * w).sum::<f64>();
                let b = s
                    .final_state()
                    .unwrap()
                    .iter()
                    .zip(&w)
                    .map(|(x, w)| x * w)
                    .sum::<f64>();
                Some((b - a).abs() / a.abs())
            } else {
                None
            };
            json!({"success":ok,"error":e,"mass_defect":mass,"final_time":s.t.last(),"attempts":s.stats.attempts,"accepted_steps":s.stats.accepted_steps,"rejected_steps":s.stats.rejected_steps,"route":s.stats.route,"counters":s.stats.counters,"driver_work":s.stats.driver_work,"callback_work":s.stats.callbacks,"stop":s.stats.stop})
        }
        Err(e) => json!({"success":false,"error":null,"refusal":e.to_string()}),
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data: Value = serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let (v, control) = measure(|| black_box(vec![7u64; 16]));
    assert!(control["requests"].as_u64().unwrap() >= 1);
    black_box(v);
    println!("VR1_CONTROL {}", control);
    for c in data["cases"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let y = floats(c, "y0");
        let r = floats(c, "reference");
        let dir = floats(c, "direction");
        let tf = c["tf"].as_f64().unwrap();
        let m = op(c);
        let mut out = vec![0.; y.len()];
        m.apply_into(0., &y, &mut out).unwrap();
        let rhs = normdiff(&out, &floats(c, "rhs0"));
        m.jvp_into(0., &y, &dir, &mut out).unwrap();
        let jvp = normdiff(&out, &floats(c, "jvp0"));
        assert!(rhs <= 1e-12 && jvp <= 1e-12);
        assert!(normdiff(m.structure().weights(), &floats(c, "weights")) <= 1e-12);
        println!(
            "VR1_SOURCE {}",
            json!({"case":id,"n":y.len(),"rhs_relative":rhs,"jvp_relative":jvp})
        );
        let arms: Vec<&str> = match id {
            "box2" | "box3" => vec!["protected", "fourier-paired", "fourier-complex"],
            "sphere" => vec!["protected", "fourier-paired"],
            _ => vec!["protected"],
        };
        if arms.len() == 1 {
            println!(
                "VR1_UNSUPPORTED {}",
                json!({"case":id,"arm":"fourier","reason":"not exact supported separable constant diffusion geometry"})
            );
        }
        for tol in [1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9] {
            let opts = Options {
                rtol: tol,
                atol: Atol::Scalar(tol * 1e-3),
                h0: 0.02,
                max_steps: 10_000,
                ..Default::default()
            };
            for rep in 0..3 {
                for i in 0..arms.len() {
                    let arm = arms[(i + rep) % arms.len()];
                    let st = Instant::now();
                    let (p, s) = prepare(c, arm);
                    let setup = st.elapsed().as_nanos() as u64;
                    for phase in ["first", "repeat"] {
                        let t = Instant::now();
                        let sol = solve(&p, &s, &y, tf, &opts);
                        let ns = t.elapsed().as_nanos() as u64;
                        let data = row(sol, c, &y, &r);
                        println!(
                            "VR1_RUN {}",
                            json!({"case":id,"arm":arm,"rtol":tol,"rep":rep,"phase":phase,"setup_ns":setup,"solve_ns":ns,"timing_authority":"diagnostic_only","result":data})
                        );
                    }
                }
            }
            for arm in &arms {
                let ((p, s), setup) = measure(|| prepare(c, arm));
                let (sol, run) = measure(|| solve(&p, &s, &y, tf, &opts));
                println!(
                    "VR1_ALLOC {}",
                    json!({"case":id,"arm":arm,"rtol":tol,"setup":setup,"solve":run,"result":row(sol,c,&y,&r)})
                );
            }
        }
    }
}
