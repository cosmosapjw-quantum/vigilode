use rodas5p_core::{CoreError, WorkCounters};
use rodas5p_integrators::{
    AdaptiveControllerState, AdaptiveStepConfig, frg_inner_budget::*, rodas_next_step_after_attempt,
};
use serde_json::json;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::Instant,
};
struct Count;
static TRACK: AtomicBool = AtomicBool::new(false);
static A: AtomicUsize = AtomicUsize::new(0);
static R: AtomicUsize = AtomicUsize::new(0);
static D: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
fn charge(c: &AtomicUsize, b: usize) {
    if TRACK.load(Ordering::Relaxed) {
        c.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(b, Ordering::Relaxed);
    }
}
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        charge(&A, l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        charge(&A, l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        charge(&R, n);
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        charge(&D, 0);
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOC: Count = Count;
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
struct Counts {
    alloc: usize,
    realloc: usize,
    dealloc: usize,
    bytes: usize,
}
fn measured<T>(f: impl FnOnce() -> T) -> (T, Counts) {
    for c in [&A, &R, &D, &BYTES] {
        c.store(0, Ordering::SeqCst);
    }
    TRACK.store(true, Ordering::SeqCst);
    let v = f();
    TRACK.store(false, Ordering::SeqCst);
    (
        v,
        Counts {
            alloc: A.load(Ordering::SeqCst),
            realloc: R.load(Ordering::SeqCst),
            dealloc: D.load(Ordering::SeqCst),
            bytes: BYTES.load(Ordering::SeqCst),
        },
    )
}
#[test]
fn registered_108_per_variant_affine_pilot() {
    for variant in 0..2 {
        for id in 1..=12 {
            let p = Pilot::new(id).unwrap();
            for tol in [1e-4, 1e-6, 1e-8] {
                for (policy, mode) in [
                    (0, FrgMode::Off),
                    (1, FrgMode::Certified { signed: false }),
                    (2, FrgMode::Certified { signed: true }),
                ] {
                    let mut ws =
                        BudgetWorkspace::new_affine_economy(p.dimension(), variant == 1).unwrap();
                    let cfg = AdaptiveStepConfig {
                        atol: tol * 1e-3,
                        rtol: tol,
                        initial_step: 0.001,
                        ..Default::default()
                    };
                    let mut controller = AdaptiveControllerState::default();
                    let mut y = p.initial().to_vec();
                    let mut t = 0.;
                    let mut h = cfg.initial_step;
                    let mut w = WorkCounters::default();
                    let mut bw = BudgetWork::default();
                    let mut status = std::collections::BTreeMap::<String, u64>::new();
                    let mut max_main: f64 = 0.;
                    let mut max_emb: f64 = 0.;
                    let mut last_error = 0.;
                    let mut result = "completed";
                    let mut failure = None::<String>;
                    let mut attempts = 0u64;
                    let mut committed = 0u64;
                    let mut rejected = 0u64;
                    let start = Instant::now();
                    while t < 1. && attempts < 100000 {
                        let requested = h;
                        let trial = h.min(1. - t);
                        if trial <= 0. || t + trial == t {
                            result = "clock_failure";
                            break;
                        }
                        attempts += 1;
                        let r = match ws
                            .attempt(&p, t, &y, trial, tol, mode, attempts, &mut w, &mut bw)
                        {
                            Ok(r) => r,
                            Err(e) => {
                                result = "base_failure";
                                failure = Some(e.to_string());
                                break;
                            }
                        };
                        *status.entry(format!("{:?}", r.status)).or_default() += 1;
                        if matches!(r.status, Status::CertifiedForward | Status::CertifiedSigned) {
                            let a = r.actual_majorants.unwrap();
                            let b = r.cap_majorants.unwrap();
                            assert!(a.iter().zip(r.budget).all(|(&x, y)| x <= y));
                            assert!(b.iter().zip(r.budget).all(|(&x, y)| x <= y));
                            assert!(r.residuals.iter().zip(r.caps).all(|(&x, y)| x <= y));
                            println!(
                                "R3_ADMITTED {}",
                                json!({"variant":variant,"id":id,"tol":tol,"policy":policy,"attempt":attempts,"t":t,"h":trial,"receipt":r})
                            );
                        }
                        if let Some(b) = r.main_bound {
                            max_main = max_main.max(b);
                        }
                        if let Some(b) = r.embedded_bound {
                            max_emb = max_emb.max(b);
                        }
                        last_error = r.error;
                        let accepted = r.accepted
                            && r.error <= 1.
                            && r.next[..p.dimension()].iter().all(|x| x.is_finite());
                        if accepted {
                            y.copy_from_slice(&r.next[..p.dimension()]);
                            t = if trial == 1. - t { 1. } else { t + trial };
                            committed += 1;
                        } else {
                            rejected += 1;
                        }
                        if t == 1. {
                            break;
                        }
                        h = match rodas_next_step_after_attempt(
                            &mut controller,
                            &cfg,
                            requested,
                            trial,
                            r.error,
                            accepted,
                            trial < requested,
                        ) {
                            Ok(h) => h,
                            Err(e) => {
                                result = "controller_failure";
                                failure = Some(e.to_string());
                                break;
                            }
                        };
                    }
                    if t < 1. && result == "completed" {
                        result = "attempt_limit";
                    }
                    println!(
                        "R3_PILOT {}",
                        json!({"variant":variant,"id":id,"dimension":p.dimension(),"tol":tol,"policy":policy,"mode":mode,"outcome":result,"failure":failure,
      "t":t,"initial":p.initial(),"matrix":p.matrix(),"offset":p.offset(),"endpoint":y,"attempts":attempts,"committed":committed,"rejected":rejected,
      "last_error":last_error,"max_main":max_main,"max_embedded":max_emb,"status_counts":status,
      "work":w,"budget_work":bw,"elapsed_seconds":start.elapsed().as_secs_f64(),"retained_krylov_bytes":ws.retained_krylov_bytes()})
                    );
                }
            }
        }
    }
}
#[test]
fn setup_and_drop_allocations_separate() {
    for n in [1, 2, 4, 8] {
        for arm in 0..4 {
            let (ws, setup) = measured(|| match arm {
                0 => BudgetWorkspace::new(n).unwrap(),
                1 => BudgetWorkspace::new_reusing(n).unwrap(),
                2 => BudgetWorkspace::new_affine_economy(n, false).unwrap(),
                _ => BudgetWorkspace::new_affine_economy(n, true).unwrap(),
            });
            let retained = ws.retained_krylov_bytes();
            let stack = std::mem::size_of_val(&ws);
            let (_, drop_counts) = measured(|| drop(ws));
            println!(
                "R3_SETUP {}",
                json!({"n":n,"arm":arm,"setup":setup,"drop":drop_counts,"retained_krylov_bytes":retained,"workspace_inline_bytes":stack})
            );
        }
    }
}
#[derive(Debug, serde::Serialize, PartialEq)]
struct Endpoint {
    endpoint: [u64; 8],
    dimension: usize,
    work: WorkCounters,
    budget_work: serde_json::Value,
    accepted: u64,
    rejected: u64,
    attempts: u64,
    certified: u64,
    fallback: u64,
}
fn adaptive(p: &Pilot, tol: f64, arm: usize) -> EndpointRaw {
    let mut ws = match arm {
        0 => BudgetWorkspace::new(p.dimension()).unwrap(),
        1 => BudgetWorkspace::new_reusing(p.dimension()).unwrap(),
        2 => BudgetWorkspace::new_affine_economy(p.dimension(), false).unwrap(),
        _ => BudgetWorkspace::new_affine_economy(p.dimension(), true).unwrap(),
    };
    let cfg = AdaptiveStepConfig {
        atol: tol * 1e-3,
        rtol: tol,
        initial_step: 0.001,
        ..Default::default()
    };
    let mode = if arm == 0 {
        FrgMode::Off
    } else {
        FrgMode::Certified { signed: false }
    };
    let mut controller = AdaptiveControllerState::default();
    let mut y = p.initial().to_vec();
    let mut t = 0.;
    let mut h = cfg.initial_step;
    let mut w = WorkCounters::default();
    let mut bw = BudgetWork::default();
    let mut attempts = 0u64;
    let mut accepted = 0u64;
    let mut rejected = 0u64;
    let mut certified = 0u64;
    let mut fallback = 0u64;
    while t < 1. && attempts < 100000 {
        let requested = h;
        let trial = h.min(1. - t);
        assert!(trial > 0. && t + trial > t);
        attempts += 1;
        let r = ws
            .attempt(p, t, &y, trial, tol, mode, attempts, &mut w, &mut bw)
            .unwrap();
        certified += u64::from(matches!(
            r.status,
            Status::CertifiedForward | Status::CertifiedSigned
        ));
        fallback += u64::from(matches!(r.status, Status::Fallback(_)));
        let ok =
            r.accepted && r.error <= 1. && r.next[..p.dimension()].iter().all(|x| x.is_finite());
        if ok {
            y.copy_from_slice(&r.next[..p.dimension()]);
            t = if trial == 1. - t { 1. } else { t + trial };
            accepted += 1;
        } else {
            rejected += 1;
        }
        if t == 1. {
            break;
        }
        h = rodas_next_step_after_attempt(
            &mut controller,
            &cfg,
            requested,
            trial,
            r.error,
            ok,
            trial < requested,
        )
        .unwrap();
    }
    assert_eq!(t, 1.);
    let mut endpoint = [0; 8];
    for (i, x) in y.iter().enumerate() {
        endpoint[i] = x.to_bits();
    }
    // Keep timing path free of logging or JSON serialization. BudgetWork is
    // Copy, but the receipt below serializes only after the measured boundary.
    let out = EndpointRaw {
        endpoint,
        dimension: p.dimension(),
        work: w,
        budget_work: bw,
        accepted,
        rejected,
        attempts,
        certified,
        fallback,
    };
    drop(ws);
    drop(y);
    out
}
#[derive(Clone, Copy)]
struct EndpointRaw {
    endpoint: [u64; 8],
    dimension: usize,
    work: WorkCounters,
    budget_work: BudgetWork,
    accepted: u64,
    rejected: u64,
    attempts: u64,
    certified: u64,
    fallback: u64,
}
impl EndpointRaw {
    fn into_endpoint(self) -> Endpoint {
        Endpoint {
            endpoint: self.endpoint,
            dimension: self.dimension,
            work: self.work,
            budget_work: serde_json::to_value(self.budget_work).unwrap(),
            accepted: self.accepted,
            rejected: self.rejected,
            attempts: self.attempts,
            certified: self.certified,
            fallback: self.fallback,
        }
    }
}
#[test]
fn bounded_paired_training_actual_adaptive_calls() {
    for id in [1, 3, 6, 8, 9, 10] {
        let p = Pilot::new(id).unwrap();
        for tol in [1e-4, 1e-8] {
            let expected = std::array::from_fn::<_, 4, _>(|a| {
                let mut result = None;
                for _ in 0..3 {
                    result = Some(adaptive(&p, tol, a).into_endpoint());
                }
                result.unwrap()
            });
            // Actual direct candidate may differ in represented stage and endpoint bits.
            let mut blocks = Vec::with_capacity(30);
            for k in 0..30 {
                let order = if k % 2 == 0 {
                    [0, 1, 2, 3]
                } else {
                    [3, 2, 1, 0]
                };
                let mut times = [0u128; 4];
                for arm in order {
                    let start = Instant::now();
                    let raw = adaptive(&p, tol, arm);
                    times[arm] = start.elapsed().as_nanos();
                    let v = raw.into_endpoint();
                    assert_eq!(v, expected[arm]);
                }
                blocks.push(times);
            }
            let mut allocations = Vec::new();
            for arm in 0..4 {
                let (r, counts) = measured(|| adaptive(&p, tol, arm));
                assert_eq!(r.into_endpoint(), expected[arm]);
                allocations.push(counts);
            }
            println!(
                "R3_TRAIN {}",
                json!({"id":id,"tol":tol,"initial":p.initial(),"offset":p.offset(),"matrix":p.matrix(),"repeats":30,"warmups":3,"endpoints":expected,"time_ns":blocks,"allocations":allocations})
            );
        }
    }
}
