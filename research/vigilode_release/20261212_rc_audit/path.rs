//! Standalone development probe. One process and one solving thread.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::{StageLinearSystem, stage_clients::MassDenseLuClient};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize as A, Ordering::Relaxed};
use vigilode::{
    Atol, InteriorError, Jacobian, Options, Problem, Rodas5p, VigilODE, coloring::SparsityPattern,
};

struct Counter;
static COUNT: A = A::new(0);
static BYTES: A = A::new(0);
static VISITS: A = A::new(0);
static LAST_COUNT: A = A::new(0);
static LAST_BYTES: A = A::new(0);
static MIN_COUNT: A = A::new(usize::MAX);
static MIN_BYTES: A = A::new(usize::MAX);
fn charge(n: usize) {
    COUNT.fetch_add(1, Relaxed);
    BYTES.fetch_add(n, Relaxed);
}
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        charge(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        charge(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        charge(n);
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static GLOBAL: Counter = Counter;
fn mark() {
    let c = COUNT.load(Relaxed);
    let b = BYTES.load(Relaxed);
    let dc = c - LAST_COUNT.swap(c, Relaxed);
    let db = b - LAST_BYTES.swap(b, Relaxed);
    if VISITS.fetch_add(1, Relaxed) > 0 {
        MIN_COUNT.fetch_min(dc, Relaxed);
        MIN_BYTES.fetch_min(db, Relaxed);
    }
}
fn memory(n: usize, band: bool) {
    let mut m = vec![0.; n * n];
    for i in 0..n {
        m[i * n + i] = 1.;
    }
    let p = Problem::new(n, |_, y, f| {
        for (out, x) in f.iter_mut().zip(y) {
            *out = -x * x;
        }
        Ok(())
    })
    .mass(m)
    .autonomous();
    let j = if band {
        Jacobian::banded(1, 1, |_, y, j| {
            mark();
            j.fill(0.);
            for (i, x) in y.iter().enumerate() {
                j[3 * i + 1] = -2. * x;
            }
            Ok(())
        })
    } else {
        Jacobian::dense(move |_, y, j| {
            mark();
            j.fill(0.);
            for (i, x) in y.iter().enumerate() {
                j[n * i + i] = -2. * x;
            }
            Ok(())
        })
    };
    VISITS.store(0, Relaxed);
    MIN_COUNT.store(usize::MAX, Relaxed);
    MIN_BYTES.store(usize::MAX, Relaxed);
    let s = Rodas5p::solve(
        &p.jacobian(j),
        (0., 1.),
        &vec![1.; n],
        &Options {
            rtol: 1e-8,
            max_steps: 300,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(s.is_success() && VISITS.load(Relaxed) > 1);
    let err = s
        .final_state()
        .unwrap()
        .iter()
        .map(|x| (x - 0.5).abs())
        .fold(0., f64::max);
    eprintln!(
        "allocation n={n} band={band} visits={} min_requests={} min_bytes={} err={err:e}",
        VISITS.load(Relaxed),
        MIN_COUNT.load(Relaxed),
        MIN_BYTES.load(Relaxed)
    );
}
fn stale(n: usize) {
    let mut m = vec![0.; n * n];
    for i in 0..n {
        m[i * n + i] = 2f64.powi(1010);
    }
    let mut c = MassDenseLuClient::new(n, &m).unwrap();
    let mut wc = WorkCounters::default();
    c.factor(1., &mut wc).unwrap();
    let bad = c.factor(2f64.powi(18), &mut wc).is_ok();
    let reuse = c.solve_in_place(&mut vec![1.; n], &mut wc).is_ok();
    c.factor(1., &mut wc).unwrap();
    let mut b = vec![2f64.powi(1010); n];
    c.solve_in_place(&mut b, &mut wc).unwrap();
    assert!(b.iter().all(|v| *v == 1.));
    let mut zero = MassDenseLuClient::new(n, &vec![0.; n * n]).unwrap();
    let singular = zero.factor(1., &mut wc).is_ok();
    eprintln!(
        "refactor n={n} overflow_accepted={bad} invalid_solve_allowed={reuse} normal_recovery=true singular_factor_ok={singular}"
    );
}
fn main() {
    println!("jac,mode,rtol,driver,attempts,end_err,max_err,constraint,alias_bits");
    let n = 4;
    for kind in ["dense", "band", "fd", "band_fd", "sparse_band"] {
        let p = Problem::new(n, |_, y, f| {
            for i in [0, 2] {
                f[i] = -y[i];
                f[i + 1] = y[i] * y[i] - y[i + 1];
            }
            Ok(())
        })
        .mass(vec![
            1., 0., 0., 0., 0., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 0.,
        ])
        .autonomous();
        let p = match kind {
            "dense" => p.jacobian(Jacobian::dense(|_, y, j| {
                j.fill(0.);
                for i in [0, 2] {
                    j[5 * i] = -1.;
                    j[5 * i + 4] = 2. * y[i];
                    j[5 * i + 5] = -1.;
                }
                Ok(())
            })),
            "band" => p.jacobian(Jacobian::banded(1, 0, |_, y, j| {
                j.fill(0.);
                for i in [0, 2] {
                    j[2 * i + 1] = -1.;
                    j[2 * i + 2] = 2. * y[i];
                    j[2 * i + 3] = -1.;
                }
                Ok(())
            })),
            "fd" => p,
            "band_fd" => p.banded(1, 0),
            _ => p.jacobian(Jacobian::sparse_jvp(
                SparsityPattern::from_rows(4, &[vec![0], vec![0, 1], vec![2], vec![2, 3]]).unwrap(),
                |_, y, v, z| {
                    for i in [0, 2] {
                        z[i] = -v[i];
                        z[i + 1] = 2. * y[i] * v[i] - v[i + 1];
                    }
                    Ok(())
                },
            )),
        };
        for (mode, dense_output, interior_error) in [
            ("end", false, InteriorError::Off),
            ("off", true, InteriorError::Off),
            ("wf", true, InteriorError::WFilteredEnforce),
        ] {
            for rtol in [1e-4, 1e-6, 1e-8] {
                let opt = Options {
                    rtol,
                    atol: Atol::Scalar(1e-4 * rtol),
                    dense_output,
                    interior_error,
                    max_steps: 1000,
                    ..Options::default()
                };
                let y0 = [1., 1., 2., 4.];
                let s = Rodas5p::solve(&p, (0., 2.), &y0, &opt).unwrap();
                let f = VigilODE::solve_mass_fast(&p, (0., 2.), &y0, &opt).unwrap();
                assert!(
                    s.is_success()
                        && f.is_success()
                        && s.t.last() == Some(&2.)
                        && f.t.last() == Some(&2.)
                );
                let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
                let mut same = s.stats.route.driver_id == f.stats.route.driver_id
                    && s.stats.route.entry_point == f.stats.route.entry_point
                    && s.stats.counters == f.stats.counters
                    && bits(&s.t) == bits(&f.t)
                    && s.y.len() == f.y.len()
                    && s.y.iter().zip(&f.y).all(|(a, b)| bits(a) == bits(b));
                let (mut max, mut con, mut end) = (0f64, 0f64, 0f64);
                for k in if dense_output { 0..=128 } else { 128..=128 } {
                    let t = (k as f64) / 64.;
                    let v = s.at(t).unwrap();
                    let w = f.at(t).unwrap();
                    assert_eq!(v.len(), 4);
                    assert!(v.iter().all(|x| x.is_finite()));
                    same &= bits(&v) == bits(&w);
                    let x = (-t).exp();
                    let exact = [x, x * x, 2. * x, 4. * x * x];
                    end = v
                        .iter()
                        .zip(exact)
                        .map(|(a, b)| (a - b).abs())
                        .fold(0., f64::max);
                    max = max.max(end);
                    for i in [0, 2] {
                        con = con.max((v[i + 1] - v[i] * v[i]).abs());
                    }
                }
                println!(
                    "{kind},{mode},{rtol:e},{},{},{end:e},{max:e},{con:e},{same}",
                    s.stats.route.driver_id, s.stats.attempts
                );
            }
        }
    }
    for n in [64, 65, 180] {
        stale(n);
        for band in [false, true] {
            memory(n, band);
        }
    }
}
