//! Measurement-profile cost, allocation, and peak-RSS probe for VIGILODE-RC-SAFE-MASS (C8).
//!
//! Invoked by `run_c8_latin.py` in balanced Latin-square order across 12 blocks x 4 arms
//! (`unchanged_control`, `guard`, `candidate_a`, `candidate_b`) at `n in {64, 65, 180}`.
//! CLI: `cost_bench <arm> <n> <block_idx>`

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::MassDenseLuClient;
use rodas5p_integrators::{
    AcceptControl, AcceptedStepView, AdaptiveStepConfig, OdeProblem, OutputSchedule,
    StageLinearSystem, integrate_rodas5p_fast_client_observed_with_atol_and_control,
};
use serde_json::json;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;
#[cfg(not(guard_baseline))]
use vigilode::mass_scaling::RowScaledMassWorkspace;
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p};

struct CountingAlloc;

static ALLOC_ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn read_vm_hwm_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let num = rest.split_whitespace().next()?;
            return num.parse::<u64>().ok();
        }
    }
    None
}

fn measure_allocs<T>(f: impl FnOnce() -> T) -> (T, u64, u64) {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    ALLOC_ACTIVE.store(true, Ordering::SeqCst);
    let out = f();
    ALLOC_ACTIVE.store(false, Ordering::SeqCst);
    (
        out,
        ALLOC_COUNT.load(Ordering::SeqCst),
        ALLOC_BYTES.load(Ordering::SeqCst),
    )
}

fn build_well_scaled_dae(n: usize) -> (Vec<f64>, Problem, OdeProblem, Vec<f64>, Vec<Option<f64>>) {
    let dx = 1.0 / ((n - 1) as f64);
    let diff = 0.04 / (dx * dx);
    let mut mass = vec![0.0; n * n];
    for i in 0..n - 1 {
        mass[i * n + i] = 1.0;
    }
    let mut hints = vec![None; n];
    hints[n - 1] = Some(1.0);
    let mut y0 = vec![0.0; n];
    for (i, slot) in y0.iter_mut().enumerate().take(n - 1) {
        let x = (i as f64) * dx;
        *slot = 0.4 + 0.3 * (std::f64::consts::PI * x).sin() + 0.1 * x;
    }
    y0[n - 1] = 0.5 * y0[0] + 0.5 * y0[n - 2];

    let fill_rhs = move |y: &[f64], out: &mut [f64]| {
        for i in 0..n - 1 {
            let yl = if i > 0 { y[i - 1] } else { y[0] };
            let yr = if i + 1 < n - 1 { y[i + 1] } else { y[n - 1] };
            out[i] = diff * (yl - 2.0 * y[i] + yr) - 0.5 * y[i] * (1.0 + 0.2 * y[i]);
        }
        out[n - 1] = y[n - 1] - 0.5 * y[0] - 0.5 * y[n - 2];
    };
    let fill_jac = move |y: &[f64], s: &mut [f64]| {
        s.fill(0.0);
        for i in 0..n - 1 {
            let row = &mut s[i * n..(i + 1) * n];
            let reac_d = -0.5 * (1.0 + 0.4 * y[i]);
            if i == 0 {
                row[0] = -diff + reac_d;
                row[1] = diff;
            } else {
                row[i - 1] = diff;
                row[i] = -2.0 * diff + reac_d;
                row[i + 1] = diff;
            }
        }
        let last = &mut s[(n - 1) * n..n * n];
        last[0] = -0.5;
        last[n - 2] = -0.5;
        last[n - 1] = 1.0;
    };

    let p = Problem::new(n, move |_, y, out| {
        fill_rhs(y, out);
        Ok(())
    })
    .autonomous()
    .mass(mass.clone())
    .jacobian(Jacobian::dense(move |_, y, jac| {
        fill_jac(y, jac);
        Ok(())
    }));

    let ode = OdeProblem::new(
        format!("c8_dae_{n}"),
        n,
        Arc::new(move |_, y, out| {
            fill_rhs(y, out);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_, y| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(n, n);
            fill_jac(y, m.as_mut_slice());
            Ok(m)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap()
    .with_jacobian_into(Arc::new(move |_, y, out: &mut DenseMatrix| {
        fill_jac(y, out.as_mut_slice());
        Ok(())
    }));

    (mass, p, ode, y0, hints)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arm = args.get(1).expect("arm arg").as_str();
    let n: usize = args.get(2).expect("n arg").parse().expect("parse n");
    let block: usize = args
        .get(3)
        .expect("block arg")
        .parse()
        .expect("parse block");

    let (mass, problem, ode, y0, hints) = build_well_scaled_dae(n);
    let direct_reps: usize = 64;

    // 1. Direct prewarmed client benchmark (factor_ns, solve_ns, 0 allocs)
    let mut client = MassDenseLuClient::new(n, &mass).expect("client");
    let mut wc = WorkCounters::default();
    let rhs_template: Vec<f64> = (0..n).map(|i| 0.1 + ((i % 7) as f64) * 0.05).collect();
    let mut rhs = rhs_template.clone();

    // Warmup
    client.linearize(&ode, 0.0, &y0, &mut wc).unwrap();
    client.factor(50.0, &mut wc).unwrap();
    client.solve_in_place(&mut rhs, &mut wc).unwrap();

    let mut factor_ns_total = 0u128;
    let mut solve_ns_total = 0u128;
    let ((_, _), direct_alloc_reqs, direct_alloc_bytes) = measure_allocs(|| {
        for k in 0..direct_reps {
            let ihg = 40.0 + (k as f64) * 0.75;
            let t0 = Instant::now();
            client.factor(ihg, &mut wc).unwrap();
            factor_ns_total += t0.elapsed().as_nanos();
            let t1 = Instant::now();
            for _ in 0..8 {
                rhs.copy_from_slice(&rhs_template);
                client.solve_in_place(&mut rhs, &mut wc).unwrap();
            }
            solve_ns_total += t1.elapsed().as_nanos();
        }
        (factor_ns_total, solve_ns_total)
    });

    // 2. Full ODE/DAE solve benchmark (wf dense output)
    let opts = Options {
        h0: 1.0e-3,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        rtol: 1.0e-6,
        atol: Atol::Scalar(1.0e-8),
        max_steps: 20_000,
        ..Options::default()
    };

    // Warmup once
    #[cfg(not(guard_baseline))]
    let mut ws = RowScaledMassWorkspace::new();

    #[cfg(not(guard_baseline))]
    if arm == "candidate_b" {
        let _ = ws
            .solve_mass_fast(&problem, (0.0, 0.25), &y0, &opts, Some(&hints))
            .unwrap();
    } else {
        let _ = Rodas5p::solve(&problem, (0.0, 0.25), &y0, &opts).unwrap();
    }
    #[cfg(guard_baseline)]
    {
        let _ = &hints;
        let _ = Rodas5p::solve(&problem, (0.0, 0.25), &y0, &opts).unwrap();
    }

    // Measure full solve + total allocs (setup + run)
    let t_solve0 = Instant::now();
    let (sol, full_alloc_reqs, full_alloc_bytes) = measure_allocs(|| {
        #[cfg(not(guard_baseline))]
        {
            if arm == "candidate_b" {
                Rodas5p::solve_row_scaled_with_hints(
                    &problem,
                    (0.0, 0.25),
                    &y0,
                    &opts,
                    Some(&hints),
                )
                .unwrap()
            } else {
                Rodas5p::solve(&problem, (0.0, 0.25), &y0, &opts).unwrap()
            }
        }
        #[cfg(guard_baseline)]
        {
            Rodas5p::solve(&problem, (0.0, 0.25), &y0, &opts).unwrap()
        }
    });
    let total_solve_ns = t_solve0.elapsed().as_nanos();
    assert!(sol.is_success());

    // Measure steady-state per-step hot-loop allocations on direct endpoint integration
    let adaptive = AdaptiveStepConfig {
        rtol: 1.0e-6,
        atol: 1.0e-8,
        initial_step: 1.0e-3,
        max_attempts: 20_000,
        ..AdaptiveStepConfig::default()
    };
    let atol_vec = vec![1.0e-8; n];
    let sched = OutputSchedule::new(vec![0.0, 0.25]).unwrap();
    let mut readings: Vec<(u64, u64)> = Vec::with_capacity(1024);
    let mut ctrl = |_v: &AcceptedStepView<'_>| {
        if readings.len() < 1024 {
            readings.push((
                ALLOC_COUNT.load(Ordering::Relaxed),
                ALLOC_BYTES.load(Ordering::Relaxed),
            ));
        }
        AcceptControl::Continue
    };
    let c_steady = Box::new(MassDenseLuClient::new(n, &mass).unwrap());
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    ALLOC_ACTIVE.store(true, Ordering::SeqCst);
    let (res_steady, _, _) = integrate_rodas5p_fast_client_observed_with_atol_and_control(
        &ode,
        c_steady,
        (0.0, 0.25),
        &y0,
        &adaptive,
        &sched,
        &atol_vec,
        &mut ctrl,
    )
    .unwrap();
    ALLOC_ACTIVE.store(false, Ordering::SeqCst);
    assert!(res_steady.observed.success);
    let between: Vec<(u64, u64)> = readings
        .windows(2)
        .map(|p| (p[1].0 - p[0].0, p[1].1 - p[0].1))
        .collect();
    let steady_slice = if between.len() > 2 {
        &between[1..between.len() - 1]
    } else {
        &between[..]
    };
    let steady_max_reqs = steady_slice.iter().map(|&(r, _)| r).max().unwrap_or(0);
    let steady_max_bytes = steady_slice.iter().map(|&(_, b)| b).max().unwrap_or(0);

    // Optional workspace-cached Candidate B timing
    #[cfg(not(guard_baseline))]
    let ws_cached_solve_ns: Option<u128> = if arm == "candidate_b" {
        let tw0 = Instant::now();
        let sw = ws
            .solve_mass_fast(&problem, (0.0, 0.25), &y0, &opts, Some(&hints))
            .unwrap();
        assert!(sw.is_success());
        Some(tw0.elapsed().as_nanos())
    } else {
        None
    };
    #[cfg(guard_baseline)]
    let ws_cached_solve_ns: Option<u128> = None;

    let peak_rss_kb = read_vm_hwm_kb().unwrap_or(0);
    assert_eq!(sol.t.last(), Some(&0.25));
    assert!(!steady_slice.is_empty() && readings.len() < 1024);
    let mut bits = Vec::new();
    for (t, y) in sol.t.iter().zip(&sol.y) {
        assert!(t.is_finite() && y.len() == n && y.iter().all(|v| v.is_finite()));
        bits.push(t.to_bits());
        bits.extend(y.iter().map(|v| v.to_bits()));
    }
    for i in 0..=128 {
        let y = sol.at(0.25 * (i as f64 / 128.)).unwrap();
        assert!(y.len() == n && y.iter().all(|v| v.is_finite()));
        bits.extend(y.iter().map(|v| v.to_bits()));
    }
    let raw: Vec<_> = bits.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(
        std::env::var("WITNESS").unwrap_or_else(|_| "probe.bits".into()),
        raw,
    )
    .unwrap();
    let final_bits = sol.final_state().unwrap()[0].to_bits();
    println!(
        "{}",
        json!({
            "block": block,
            "arm": arm,
            "n": n,
            "direct_reps": direct_reps,
            "factor_ns_per_call": (factor_ns_total as f64) / (direct_reps as f64),
            "solve_ns_per_8stages": (solve_ns_total as f64) / (direct_reps as f64),
            "direct_alloc_requests": direct_alloc_reqs,
            "direct_alloc_bytes": direct_alloc_bytes,
            "total_solve_ns": total_solve_ns as u64,
            "ws_cached_solve_ns": ws_cached_solve_ns.map(|v| v as u64),
            "full_alloc_requests": full_alloc_reqs,
            "full_alloc_bytes": full_alloc_bytes,
            "steady_max_alloc_requests": steady_max_reqs,
            "steady_max_alloc_bytes": steady_max_bytes,
            "sampled_intervals": steady_slice.len(),
            "accepted_steps": sol.stats.accepted_steps,
            "rejected_steps": sol.stats.rejected_steps,
            "attempts": sol.stats.attempts,
            "counters": sol.stats.counters,
            "peak_rss_kb": peak_rss_kb,
            "y0_bits": final_bits
        })
    );
}
