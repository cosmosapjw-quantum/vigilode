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
fn off_and_observation_preserve_native_stage_result_and_work() {
    let p = Pilot::new(1).unwrap();
    let mut ws = BudgetWorkspace::new(1).unwrap();
    let mut base = WorkCounters::default();
    let r = p.baseline(0., p.initial(), 0.001, 1e-4, &mut base).unwrap();
    for mode in [
        FrgMode::Off,
        FrgMode::Observational {
            replay_permission: false,
        },
        FrgMode::Observational {
            replay_permission: true,
        },
    ] {
        let mut w = WorkCounters::default();
        let mut bw = BudgetWork::default();
        let v = ws
            .attempt(&p, 0., p.initial(), 0.001, 1e-4, mode, 1, &mut w, &mut bw)
            .unwrap();
        assert_eq!(&v.next[..1], r.y_new.as_slice());
        assert_eq!(v.error.to_bits(), r.error_norm.to_bits());
        assert_eq!(v.accepted, r.accepted);
        assert_eq!(w, base);
        if mode == FrgMode::Off {
            assert_eq!(v.status, Status::Native);
            assert_eq!(bw.enclosures, 0);
        }
        if mode
            == (FrgMode::Observational {
                replay_permission: false,
            })
        {
            assert_eq!(v.status, Status::Unavailable(Reason::NoPermission));
            assert_eq!(bw.enclosures, 0);
        }
        println!(
            "N11_MODE {}",
            json!({"mode":mode,"receipt":v,"work":w,"budget_work":bw})
        );
    }
}
#[test]
fn actual_budget_caps_and_same_candidate_guard_or_explicit_fallback() {
    let p = Pilot::new(1).unwrap();
    let mut ws = BudgetWorkspace::new(1).unwrap();
    let mut w = WorkCounters::default();
    let mut bw = BudgetWork::default();
    let r = ws
        .attempt(
            &p,
            0.,
            p.initial(),
            0.01,
            1e-4,
            FrgMode::Certified { signed: false },
            1,
            &mut w,
            &mut bw,
        )
        .unwrap();
    assert_eq!(r.status, Status::CertifiedForward, "{r:?}");
    assert!(r.residuals.iter().zip(r.caps).all(|(&x, y)| x <= y));
    assert!(r.main_bound.unwrap() <= r.budget[0] && r.embedded_bound.unwrap() <= r.budget[1]);
    assert_eq!(r.guard, Some("PreservedAccept"));
    assert_eq!(bw.candidate_attempts, 1);
    assert_eq!(absolute_target(0., 0.), Ok(0.));
    assert_eq!(absolute_target(0., 1.), Err(Reason::Floor));
    assert_eq!(absolute_target(f64::NAN, 1.), Err(Reason::InvalidInput));
    let u = Pilot::new(10).unwrap();
    let mut ws = BudgetWorkspace::new(2).unwrap();
    let r = ws
        .attempt(
            &u,
            0.,
            u.initial(),
            0.001,
            1e-4,
            FrgMode::Certified { signed: true },
            1,
            &mut w,
            &mut bw,
        )
        .unwrap();
    assert_eq!(r.status, Status::Fallback(Reason::MissingModel));
    println!(
        "N11_CERT {}",
        json!({"work":w,"budget_work":bw,"missing_model":r})
    );
}
#[test]
fn capacity_and_failed_callbacks_are_explicit_and_counted() {
    let p = Pilot::new(2).unwrap();
    let mut ws = BudgetWorkspace::new(1).unwrap();
    let mut w = WorkCounters::default();
    let mut bw = BudgetWork::default();
    assert_eq!(
        ws.raw_attempt(
            &p,
            0.,
            p.initial(),
            0.001,
            1e-4,
            [1e-10; 8],
            &mut w,
            &mut bw
        )
        .unwrap_err(),
        Reason::Capacity
    );
    assert_eq!(w.rhs_calls, 0);
    for fault in [Fault::Retryable, Fault::Fatal] {
        let f = Pilot::with_fault(1, fault).unwrap();
        let mut w = WorkCounters::default();
        let mut bw = BudgetWork::default();
        let err = ws
            .attempt(
                &f,
                0.,
                f.initial(),
                0.001,
                1e-4,
                FrgMode::Certified { signed: true },
                1,
                &mut w,
                &mut bw,
            )
            .unwrap_err();
        assert_eq!(w.rhs_calls, 1);
        assert_eq!(bw.native_attempts, 1);
        assert_eq!(bw.candidate_attempts, 0);
        match fault {
            Fault::Retryable => assert!(matches!(err, CoreError::LinearSolve(_))),
            Fault::Fatal => assert!(matches!(err, CoreError::FatalCallback(_))),
            _ => unreachable!(),
        }
    }
}
#[test]
fn allocation_probes_complete_paths_include_setup_and_fallback() {
    let (v, cal) = measured(|| {
        let v = vec![42u64; 123];
        std::hint::black_box(&v);
        drop(v);
    });
    let _ = v;
    assert!(cal.alloc > 0 && cal.dealloc > 0);
    println!("N11_ALLOC_CAL {}", json!(cal));
    let p = Pilot::new(1).unwrap();
    let (ws, setup) = measured(|| BudgetWorkspace::new(1).unwrap());
    let mut ws = ws;
    println!(
        "N11_ALLOC_SETUP {}",
        json!({"counts":setup,"krylov_bytes":ws.retained_krylov_bytes()})
    );
    let mut w = WorkCounters::default();
    let mut bw = BudgetWork::default();
    // Warm actual full-dimension kernel.
    ws.raw_attempt(&p, 0., p.initial(), 0.01, 1e-4, [1e-10; 8], &mut w, &mut bw)
        .unwrap();
    for (name, mode, h) in [
        ("raw_success", FrgMode::Off, 0.01),
        (
            "certified_success",
            FrgMode::Certified { signed: false },
            0.01,
        ),
        ("raw_reject", FrgMode::Off, 1.),
        ("native_off", FrgMode::Off, 0.01),
        ("certified_reject", FrgMode::Certified { signed: false }, 1.),
    ] {
        let mut w = WorkCounters::default();
        let mut bw = BudgetWork::default();
        let mut accepted = 0;
        let mut unavailable = 0;
        let (_, counts) = measured(|| {
            for i in 0..100 {
                let r = if name.starts_with("raw") {
                    ws.raw_attempt(&p, 0., p.initial(), h, 1e-8, [1e-12; 8], &mut w, &mut bw)
                        .unwrap()
                } else {
                    ws.attempt(
                        &p,
                        0.,
                        p.initial(),
                        h,
                        if name == "certified_reject" {
                            1e-8
                        } else {
                            1e-4
                        },
                        mode,
                        i,
                        &mut w,
                        &mut bw,
                    )
                    .unwrap()
                };
                accepted += usize::from(r.accepted);
                unavailable += usize::from(matches!(
                    r.status,
                    Status::Fallback(_) | Status::Unavailable(_)
                ));
            }
        });
        if name == "raw_reject" {
            assert_eq!(accepted, 0);
        }
        if name == "raw_success" || name == "native_off" {
            assert_eq!(accepted, 100);
        }
        println!(
            "N11_ALLOC {}",
            json!({"path":name,"probes":100,"accepted":accepted,"unavailable":unavailable,"counts":counts,"work":w,"budget_work":bw,"retained_krylov_bytes":ws.retained_krylov_bytes()})
        );
    }
    for (name, fault) in [("retryable", Fault::Retryable), ("fatal", Fault::Fatal)] {
        let p = Pilot::with_fault(1, fault).unwrap();
        let mut w = WorkCounters::default();
        let mut bw = BudgetWork::default();
        let (_, counts) = measured(|| {
            for i in 0..100 {
                let r = ws.attempt(
                    &p,
                    0.,
                    p.initial(),
                    0.01,
                    1e-4,
                    FrgMode::Certified { signed: true },
                    i,
                    &mut w,
                    &mut bw,
                );
                assert!(r.is_err());
                drop(r);
            }
        });
        assert_eq!(w.rhs_calls, 100);
        println!(
            "N11_ALLOC {}",
            json!({"path":name,"probes":100,"counts":counts,"work":w,"budget_work":bw})
        );
    }
    let p = Pilot::new(10).unwrap();
    let mut ws = BudgetWorkspace::new(2).unwrap();
    let mut w = WorkCounters::default();
    let mut bw = BudgetWork::default();
    let (_, counts) = measured(|| {
        for i in 0..100 {
            let r = ws
                .attempt(
                    &p,
                    0.,
                    p.initial(),
                    0.001,
                    1e-4,
                    FrgMode::Certified { signed: false },
                    i,
                    &mut w,
                    &mut bw,
                )
                .unwrap();
            assert_eq!(r.status, Status::Fallback(Reason::MissingModel));
        }
    });
    println!(
        "N11_ALLOC {}",
        json!({"path":"missing_model_fallback","probes":100,"counts":counts,"work":w,"budget_work":bw})
    );
}
#[test]
fn registered_108_configurations_actual_adaptive_pilot() {
    for id in 1..=12 {
        let p = Pilot::new(id).unwrap();
        for tol in [1e-4, 1e-6, 1e-8] {
            for (policy, mode) in [
                (0, FrgMode::Off),
                (1, FrgMode::Certified { signed: false }),
                (2, FrgMode::Certified { signed: true }),
            ] {
                let mut ws = BudgetWorkspace::new(p.dimension()).unwrap();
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
                    let r = match ws.attempt(&p, t, &y, trial, tol, mode, attempts, &mut w, &mut bw)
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
                            "N11_ADMITTED {}",
                            json!({"id":id,"tol":tol,"policy":policy,"attempt":attempts,"t":t,"h":trial,"receipt":r})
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
                    "N11_PILOT {}",
                    json!({"id":id,"dimension":p.dimension(),"tol":tol,"policy":policy,"mode":mode,"outcome":result,"failure":failure,
      "t":t,"initial":p.initial(),"matrix":p.matrix(),"offset":p.offset(),"endpoint":y,"attempts":attempts,"committed":committed,"rejected":rejected,
      "last_error":last_error,"max_main":max_main,"max_embedded":max_emb,"status_counts":status,
      "work":w,"budget_work":bw,"elapsed_seconds":start.elapsed().as_secs_f64(),"retained_krylov_bytes":ws.retained_krylov_bytes()})
                );
            }
        }
    }
}
