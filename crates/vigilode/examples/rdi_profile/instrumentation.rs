//! Diagnostic-only callback timers and a separate-binary Rust allocator audit.
use rodas5p_core::{CoreResult, WorkCounters};
use rodas5p_integrators::ImexStiffLinear;
use serde_json::{Value, json};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

#[derive(Clone, Copy)]
#[repr(usize)]
pub enum Phase {
    Outside = 0,
    Model = 1,
    Setup = 2,
    Integration = 3,
    Output = 4,
    Validation = 5,
}
const PHASES: usize = 6;
const FIELDS: usize = 8;
static ACTIVE_PHASE: AtomicUsize = AtomicUsize::new(Phase::Outside as usize);
static ALLOCATION: [[AtomicU64; FIELDS]; PHASES] =
    [const { [const { AtomicU64::new(0) }; FIELDS] }; PHASES];

pub struct PhaseGuard(usize);
impl Drop for PhaseGuard {
    fn drop(&mut self) {
        ACTIVE_PHASE.store(self.0, Ordering::Relaxed);
    }
}
pub fn enter(phase: Phase) -> PhaseGuard {
    PhaseGuard(ACTIVE_PHASE.swap(phase as usize, Ordering::Relaxed))
}
pub fn allocation_snapshot(phase: Phase) -> [u64; FIELDS] {
    std::array::from_fn(|i| ALLOCATION[phase as usize][i].load(Ordering::Relaxed))
}
pub fn allocation_delta(phase: Phase, before: [u64; FIELDS], enabled: bool) -> Value {
    if !enabled {
        let _allocator_surface: (CountingAllocator, fn(usize, u64)) = (CountingAllocator, add);
        return Value::Null;
    }
    let after = allocation_snapshot(phase);
    let d: [u64; FIELDS] = std::array::from_fn(|i| after[i].saturating_sub(before[i]));
    json!({"alloc_calls":d[0],"alloc_zeroed_calls":d[1],"realloc_calls":d[2],
        "allocated_requested_bytes":d[3],"reallocated_old_bytes":d[4],"reallocated_new_bytes":d[5],
        "dealloc_calls":d[6],"allocation_failures":d[7],
        "scope":"Rust GlobalAlloc calls during this caller phase; foreign malloc unavailable; not peak/live bytes"})
}
fn add(field: usize, value: u64) {
    let phase = ACTIVE_PHASE.load(Ordering::Relaxed);
    if phase != Phase::Outside as usize {
        ALLOCATION[phase][field].fetch_add(value, Ordering::Relaxed);
    }
}
pub struct CountingAllocator;
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if p.is_null() {
            add(7, 1);
        } else {
            add(0, 1);
            add(3, layout.size() as u64);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if p.is_null() {
            add(7, 1);
        } else {
            add(1, 1);
            add(3, layout.size() as u64);
        }
        p
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, size) };
        if p.is_null() {
            add(7, 1);
        } else {
            add(2, 1);
            add(4, layout.size() as u64);
            add(5, size as u64);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        add(6, 1);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[derive(Clone, Copy)]
#[repr(usize)]
pub enum Callback {
    ExplicitRhs = 0,
    FullRhs = 1,
    LApply = 2,
    Prepare = 3,
    Solve = 4,
    Jvp = 5,
    PartialT = 6,
}
const CALLBACKS: usize = 7;
pub struct CallbackTimers {
    ns: [AtomicU64; CALLBACKS],
    calls: [AtomicU64; CALLBACKS],
    failures: [AtomicU64; CALLBACKS],
}
impl Default for CallbackTimers {
    fn default() -> Self {
        Self {
            ns: std::array::from_fn(|_| AtomicU64::new(0)),
            calls: std::array::from_fn(|_| AtomicU64::new(0)),
            failures: std::array::from_fn(|_| AtomicU64::new(0)),
        }
    }
}
impl CallbackTimers {
    pub fn reset(&self) {
        for field in [&self.ns, &self.calls, &self.failures] {
            for x in field {
                x.store(0, Ordering::Relaxed);
            }
        }
    }
    pub fn measure<T, E>(&self, kind: Callback, f: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        let start = Instant::now();
        let out = f();
        let ns = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        self.ns[kind as usize].fetch_add(ns, Ordering::Relaxed);
        self.calls[kind as usize].fetch_add(1, Ordering::Relaxed);
        if out.is_err() {
            self.failures[kind as usize].fetch_add(1, Ordering::Relaxed);
        }
        out
    }
    pub fn report(&self, api_seconds: f64, kind: &str) -> Value {
        let names = [
            "explicit_rhs",
            "full_rhs",
            "top_level_l_apply",
            "prepare_shifted",
            "solve_shifted",
            "full_jvp",
            "partial_time_rhs",
        ];
        let measured = if kind == "imex" {
            vec![0, 2, 3, 4]
        } else {
            vec![1, 5, 6]
        };
        let mut values = serde_json::Map::new();
        let mut total = 0.0;
        for (i, name) in names.iter().enumerate() {
            if measured.contains(&i) {
                let seconds = self.ns[i].load(Ordering::Relaxed) as f64 * 1e-9;
                total += seconds;
                values.insert((*name).into(), json!({"seconds":seconds,"calls":self.calls[i].load(Ordering::Relaxed),"failures":self.failures[i].load(Ordering::Relaxed)}));
            } else {
                values.insert((*name).into(), Value::Null);
            }
        }
        let residual = api_seconds - total;
        json!({"scope":"diagnostic wrappers; not used for performance ratios", "callbacks":values,
            "exclusive_callback_seconds":total,"integration_api_seconds":api_seconds,
            "driver_and_observer_residual_seconds":if residual >= 0.0 { Some(residual) } else { None },
            "exclusive_accounting_valid":residual >= 0.0,
            "residual_contains":["API-internal initialization","stage/vector assembly","norm/controller","dense observer/storage","instrumentation overhead"],
            "linear_suboperations":"Krylov matvec/orthogonalization nested inside solve; not added a second time; facade internal factorization/solve timers unavailable"})
    }
}
pub struct TimedLinear {
    pub inner: Box<dyn ImexStiffLinear>,
    pub timers: Arc<CallbackTimers>,
}
impl ImexStiffLinear for TimedLinear {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }
    fn is_time_independent(&self) -> bool {
        self.inner.is_time_independent()
    }
    fn apply_l(
        &mut self,
        t: f64,
        y: &[f64],
        out: &mut [f64],
        c: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.timers
            .measure(Callback::LApply, || self.inner.apply_l(t, y, out, c))
    }
    fn prepare_shifted(&mut self, t: f64, shift: f64, c: &mut WorkCounters) -> CoreResult<()> {
        self.timers.measure(Callback::Prepare, || {
            self.inner.prepare_shifted(t, shift, c)
        })
    }
    fn solve_shifted_into(
        &mut self,
        rhs: &[f64],
        out: &mut [f64],
        tol: f64,
        c: &mut WorkCounters,
    ) -> CoreResult<()> {
        self.timers.measure(Callback::Solve, || {
            self.inner.solve_shifted_into(rhs, out, tol, c)
        })
    }
}
