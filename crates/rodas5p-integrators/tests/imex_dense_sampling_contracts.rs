//! Requested-only dense storage contracts; existing full-retention path stays the oracle.
use std::sync::{Arc, Mutex};

use rodas5p_core::sparse_direct::SparseLuPath;
use rodas5p_core::{CoreResult, WorkCounters};
use rodas5p_integrators::imex_rosenbrock::ImexShiftReuseMode;
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexDenseSegments, ImexRosenbrockConfig, ImexRosenbrockResult,
    ImexRosenbrockWorkspace, ImexSplitProblem, ImexStiffLinear, MatrixFreeKrylovImexLinear,
    OutputSchedule, SparseDirectImexLinear, SparseLinearPart,
};
use rodas5p_krylov::GmresConfig;
use serde_json::{Value, json};

type Trace = Arc<Mutex<Vec<(u64, u64)>>>;
struct RecordedLinear {
    inner: Box<dyn ImexStiffLinear>,
    trace: Trace,
}
impl ImexStiffLinear for RecordedLinear {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }
    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        out: &mut [f64],
        c: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.inner.apply_l(t, y, out, c)
    }
    fn prepare_shifted(&mut self, t: f64, shift: f64, c: &mut WorkCounters) -> CoreResult<()> {
        self.trace
            .lock()
            .unwrap()
            .push((t.to_bits(), shift.to_bits()));
        self.inner.prepare_shifted(t, shift, c)
    }
    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        u: &mut [f64],
        tol: f64,
        c: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.inner.solve_shifted_into(rhs, u, tol, c)
    }
    fn is_time_independent(&self) -> bool {
        self.inner.is_time_independent()
    }
}
fn problem(n: usize) -> (ImexSplitProblem, Vec<f64>) {
    let problem = ImexSplitProblem::new(
        "dense-storage-contract",
        n,
        false,
        Arc::new(move |t, y, out| {
            for i in 0..n {
                out[i] = 0.13 * y[(i + 1) % n].powi(2) + 0.03 * t.sin();
            }
            Ok(())
        }),
    )
    .unwrap();
    (problem, (0..n).map(|i| 0.5 + 0.025 * i as f64).collect())
}
fn backend(n: usize, mode: &str) -> (RecordedLinear, Trace) {
    let diagonal: Vec<f64> = (0..n).map(|i| -(2.0 + i as f64)).collect();
    let inner: Box<dyn ImexStiffLinear> = if mode == "direct" {
        let lp =
            SparseLinearPart::new(n, n, (0..=n).collect(), (0..n).collect(), diagonal).unwrap();
        Box::new(SparseDirectImexLinear::new(&lp, SparseLuPath::FlopThreshold).unwrap())
    } else {
        let k = MatrixFreeKrylovImexLinear::new(
            n,
            true,
            Arc::new(move |_, y, out| {
                for i in 0..n {
                    out[i] = diagonal[i] * y[i];
                }
                Ok(())
            }),
            GmresConfig {
                restart: n,
                max_arnoldi: n * 4,
                rtol: 1e-10,
                atol: 1e-14,
            },
        )
        .unwrap();
        Box::new(if mode == "transport" {
            k.with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)
                .unwrap()
        } else {
            k
        })
    };
    let trace = Arc::new(Mutex::new(Vec::new()));
    (
        RecordedLinear {
            inner,
            trace: trace.clone(),
        },
        trace,
    )
}
fn adaptive(max_step: f64) -> AdaptiveStepConfig {
    AdaptiveStepConfig {
        atol: 1e-10,
        rtol: 1e-8,
        initial_step: 0.1_f64.min(max_step),
        max_step,
        max_attempts: 20_000,
        ..Default::default()
    }
}
fn requests() -> OutputSchedule {
    OutputSchedule::new(vec![
        0.0, 0.0031, 0.007, 0.017, 0.041, 0.093, 0.137, 0.211, 0.347, 0.513, 0.777, 1.0,
    ])
    .unwrap()
}
fn full(mode: &str, a: &AdaptiveStepConfig) -> (ImexRosenbrockResult, ImexDenseSegments, Trace) {
    let (p, y0) = problem(8);
    let (mut linear, trace) = backend(8, mode);
    let mut ws = ImexRosenbrockWorkspace::new(8).unwrap();
    let endpoints = OutputSchedule::new(vec![0.0, 1.0]).unwrap();
    let (result, segments) = ws
        .integrate_dense_observed(
            &p,
            &mut linear,
            (0.0, 1.0),
            &y0,
            a,
            &endpoints,
            &ImexRosenbrockConfig::default(),
        )
        .unwrap();
    (result, segments, trace)
}
fn bits(x: &[f64]) -> Vec<u64> {
    x.iter().map(|v| v.to_bits()).collect()
}
fn capture(mode: &str, a: &AdaptiveStepConfig) -> Value {
    let (r, s, trace) = full(mode, a);
    assert!(r.observed.success);
    let values: Vec<_> = requests()
        .times()
        .iter()
        .map(|&t| {
            let mut row = vec![0.0; s.dimension()];
            s.evaluate_into(t, &mut row).unwrap();
            bits(&row)
        })
        .collect();
    json!({"mode":mode,"attempts":r.attempts,"accepted":r.accepted_steps,"rejected":r.rejected_steps,
        "work":r.observed.counters,"requested_time_bits":bits(requests().times()),"requested_state_bits":values,
        "accepted_time_bits":bits(s.times()),"prepare_trace":*trace.lock().unwrap()})
}
fn write_evidence(name: &str, value: &Value) {
    if let Ok(dir) = std::env::var("VIGILODE_STORAGE_EVIDENCE") {
        let path = std::path::Path::new(&dir).join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let text = serde_json::to_string_pretty(value).unwrap() + "\n";
        std::fs::write(path, text).unwrap();
    }
}
#[test]
fn full_retention_baseline() {
    let rows: Vec<_> = ["direct", "reset", "transport"]
        .into_iter()
        .map(|mode| capture(mode, &adaptive(0.05)))
        .collect();
    write_evidence("full_retention.json", &json!(rows));
    assert!(rows.iter().all(|r| r["rejected"].as_u64().unwrap() > 0));
}

fn sampled(
    mode: &str,
    a: &AdaptiveStepConfig,
    output: &OutputSchedule,
) -> (
    ImexRosenbrockResult,
    rodas5p_integrators::ImexDenseSamplingStats,
    Trace,
) {
    let (p, y0) = problem(8);
    let (mut linear, trace) = backend(8, mode);
    let mut ws = ImexRosenbrockWorkspace::new(8).unwrap();
    let (result, stats) = ws
        .integrate_sampled_dense_observed(
            &p,
            &mut linear,
            (0.0, 1.0),
            &y0,
            a,
            output,
            &ImexRosenbrockConfig::default(),
        )
        .unwrap();
    (result, stats, trace)
}
fn equal_work(a: &ImexRosenbrockResult, b: &ImexRosenbrockResult) {
    assert_eq!(
        (
            a.attempts,
            a.accepted_steps,
            a.rejected_steps,
            a.defect_sweeps_applied
        ),
        (
            b.attempts,
            b.accepted_steps,
            b.rejected_steps,
            b.defect_sweeps_applied
        )
    );
    assert_eq!(
        serde_json::to_value(&a.observed.counters).unwrap(),
        serde_json::to_value(&b.observed.counters).unwrap()
    );
}
fn equal_requested(s: &ImexDenseSegments, r: &ImexRosenbrockResult) {
    for (&t, got) in r.observed.t.iter().zip(&r.observed.y) {
        let mut expected = vec![0.0; s.dimension()];
        s.evaluate_into(t, &mut expected).unwrap();
        assert_eq!(bits(got), bits(&expected), "dense mismatch at {t:e}");
    }
}
#[test]
fn requested_samples_match_full_bits_mesh_and_work_all_backends() {
    let output = requests();
    let mut rows = Vec::new();
    for mode in ["direct", "reset", "transport"] {
        let (full, segments, ft) = full(mode, &adaptive(0.05));
        let (sampled, stats, st) = sampled(mode, &adaptive(0.05), &output);
        assert!(full.observed.success && sampled.observed.success);
        assert_eq!(bits(&sampled.observed.t), bits(output.times()));
        equal_work(&full, &sampled);
        equal_requested(&segments, &sampled);
        assert_eq!(
            *ft.lock().unwrap(),
            *st.lock().unwrap(),
            "attempt time/shift trace changed for {mode}"
        );
        assert_eq!(sampled.observed.output_clipped_steps, 0);
        assert_eq!(stats.accepted_intervals, full.accepted_steps);
        assert_eq!(stats.emitted_samples, output.times().len());
        assert_eq!(stats.retained_segments, 0);
        assert!(stats.coefficient_builds <= output.times().len() - 2);
        rows.push(json!({"mode":mode,"full_storage":segments.storage_stats(),"sampling":stats,"bitwise_values":true,"all_attempt_clock_shift_trace_equal":true,"all_work_counters_equal":true}));
    }
    write_evidence("sampled_parity.json", &json!(rows));
}
#[test]
fn inserted_requests_do_not_change_attempts_or_common_samples() {
    let sparse = requests();
    let mut extra = sparse.times().to_vec();
    extra.extend([0.001, 0.002, 0.004, 0.005, 0.006, 0.1, 0.4, 0.8]);
    extra.sort_by(f64::total_cmp);
    let dense = OutputSchedule::new(extra).unwrap();
    let (a, sa, ta) = sampled("transport", &adaptive(0.05), &sparse);
    let (b, sb, tb) = sampled("transport", &adaptive(0.05), &dense);
    equal_work(&a, &b);
    assert_eq!(*ta.lock().unwrap(), *tb.lock().unwrap());
    for (&t, y) in a.observed.t.iter().zip(&a.observed.y) {
        let k = b.observed.t.iter().position(|&s| s == t).unwrap();
        assert_eq!(bits(y), bits(&b.observed.y[k]));
    }
    assert!(sb.peak_pending_samples > 1);
    assert!(sb.observation_capacity_bytes > sa.observation_capacity_bytes);
}
#[test]
fn exact_boundaries_skip_coefficients_and_copy_accepted_states() {
    let (reference, segments, _) = full("direct", &adaptive(0.05));
    let schedule = OutputSchedule::new(segments.times().to_vec()).unwrap();
    let (result, stats, _) = sampled("direct", &adaptive(0.05), &schedule);
    equal_work(&reference, &result);
    assert_eq!(stats.coefficient_builds, 0);
    for (k, row) in result.observed.y.iter().enumerate() {
        assert_eq!(bits(row), bits(segments.state(k)));
    }
}
#[test]
fn incomplete_solve_exposes_only_accepted_requested_prefix() {
    let mut a = adaptive(0.01);
    a.atol = 1.0;
    a.rtol = 1.0;
    a.max_attempts = 3;
    let (full, segments, ft) = full("direct", &a);
    let (sampled, stats, st) = sampled("direct", &a, &requests());
    assert!(!full.observed.success && !sampled.observed.success);
    equal_work(&full, &sampled);
    assert_eq!(*ft.lock().unwrap(), *st.lock().unwrap());
    let last = *segments.times().last().unwrap();
    let expected: Vec<f64> = requests()
        .times()
        .iter()
        .copied()
        .filter(|&t| t <= last)
        .collect();
    assert_eq!(bits(&sampled.observed.t), bits(&expected));
    assert!(sampled.observed.t.last().unwrap() < &1.0);
    equal_requested(&segments, &sampled);
    assert_eq!(stats.emitted_samples, expected.len());
    write_evidence(
        "incomplete_prefix.json",
        &json!({"last_accepted_time":last,"emitted_times":sampled.observed.t,"stats":stats,"success":sampled.observed.success,"work_equal":true}),
    );
}

struct CountingAlloc;
thread_local! {
    static COUNT_ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static COUNT_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        let _ = COUNT_ACTIVE.try_with(|f| {
            if f.get() {
                let _ = COUNT_CALLS.try_with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { std::alloc::System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        let _ = COUNT_ACTIVE.try_with(|f| {
            if f.get() {
                let _ = COUNT_CALLS.try_with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        let _ = COUNT_ACTIVE.try_with(|f| {
            if f.get() {
                let _ = COUNT_CALLS.try_with(|n| n.set(n.get() + 1));
            }
        });
        unsafe { std::alloc::System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize) {
    COUNT_CALLS.with(|n| n.set(0));
    COUNT_ACTIVE.with(|f| f.set(true));
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            COUNT_ACTIVE.with(|f| f.set(false));
        }
    }
    let reset = Reset;
    let result = f();
    drop(reset);
    (result, COUNT_CALLS.with(std::cell::Cell::get))
}
#[test]
fn requested_capacity_and_allocations_do_not_grow_with_accepted_steps() {
    let mut evidence = Vec::new();
    for steps in [64, 512] {
        let (p, y0) = problem(8);
        let mut a = adaptive(1.0 / steps as f64);
        a.atol = 1.0;
        a.rtol = 1.0;
        let cfg = ImexRosenbrockConfig::default();
        let output = requests();
        let endpoints = OutputSchedule::new(vec![0.0, 1.0]).unwrap();
        let mut full_linear = backend(8, "direct").0.inner;
        let mut sampled_linear = backend(8, "direct").0.inner;
        let mut fw = ImexRosenbrockWorkspace::new(8).unwrap();
        let mut sw = ImexRosenbrockWorkspace::new(8).unwrap();
        let ((f, seg), full_allocs) = counted(|| {
            fw.integrate_dense_observed(
                &p,
                full_linear.as_mut(),
                (0.0, 1.0),
                &y0,
                &a,
                &endpoints,
                &cfg,
            )
            .unwrap()
        });
        let ((s, stats), sampled_allocs) = counted(|| {
            sw.integrate_sampled_dense_observed(
                &p,
                sampled_linear.as_mut(),
                (0.0, 1.0),
                &y0,
                &a,
                &output,
                &cfg,
            )
            .unwrap()
        });
        assert!(f.observed.success && s.observed.success);
        equal_work(&f, &s);
        equal_requested(&seg, &s);
        assert_eq!(stats.retained_segments, 0);
        assert_eq!(stats.coefficient_scratch_capacity_bytes, 3 * 8 * 8);
        evidence.push(json!({"step_cap":a.max_step,"accepted":f.accepted_steps,"full":seg.storage_stats(),"sampling":stats,"full_api_allocation_calls":full_allocs,"sampled_api_allocation_calls":sampled_allocs}));
    }
    assert!(
        evidence[1]["accepted"].as_u64().unwrap() >= 7 * evidence[0]["accepted"].as_u64().unwrap()
    );
    assert!(
        evidence[1]["full"]["payload_capacity_bytes"]
            .as_u64()
            .unwrap()
            >= 7 * evidence[0]["full"]["payload_capacity_bytes"]
                .as_u64()
                .unwrap()
    );
    for field in [
        "retained_payload_bytes",
        "observation_capacity_bytes",
        "row_metadata_capacity_bytes",
        "coefficient_scratch_capacity_bytes",
    ] {
        assert_eq!(
            evidence[0]["sampling"][field],
            evidence[1]["sampling"][field]
        );
    }
    assert_eq!(
        evidence[0]["sampled_api_allocation_calls"],
        evidence[1]["sampled_api_allocation_calls"]
    );
    write_evidence("storage_scaling.json", &json!(evidence));
}
#[test]
fn zero_duration_keeps_initial_clock_and_state() {
    let (p, y0) = problem(8);
    let (mut linear, trace) = backend(8, "direct");
    let mut ws = ImexRosenbrockWorkspace::new(8).unwrap();
    let output = OutputSchedule::new(vec![0.0]).unwrap();
    let (r, s) = ws
        .integrate_sampled_dense_observed(
            &p,
            &mut linear,
            (0.0, 0.0),
            &y0,
            &adaptive(0.05),
            &output,
            &ImexRosenbrockConfig::default(),
        )
        .unwrap();
    assert!(r.observed.success);
    assert_eq!(r.observed.t, vec![0.0]);
    assert_eq!(bits(&r.observed.y[0]), bits(&y0));
    assert_eq!(s.accepted_intervals, 0);
    assert_eq!(s.emitted_samples, 1);
    assert_eq!(s.coefficient_builds, 0);
    assert!(trace.lock().unwrap().is_empty());
}
