//! Optional heap allocation counter hooks.
//!
//! `rust_bench` leaves the callbacks unregistered (zero allocator overhead on timed runs).
//! `rust_bench_alloc` registers a `GlobalAlloc` wrapper strictly for `--mode alloc` audits.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);

pub fn mark_installed() {
    INSTALLED.store(true, Ordering::SeqCst);
}

pub fn is_installed() -> bool {
    INSTALLED.load(Ordering::SeqCst)
}

#[inline]
pub fn record_alloc(bytes: usize) {
    if ACTIVE.load(Ordering::Relaxed) {
        CALLS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

pub fn reset_and_start() {
    CALLS.store(0, Ordering::SeqCst);
    BYTES.store(0, Ordering::SeqCst);
    ACTIVE.store(true, Ordering::SeqCst);
}

pub fn stop_and_read() -> (u64, u64) {
    ACTIVE.store(false, Ordering::SeqCst);
    (CALLS.load(Ordering::SeqCst), BYTES.load(Ordering::SeqCst))
}
