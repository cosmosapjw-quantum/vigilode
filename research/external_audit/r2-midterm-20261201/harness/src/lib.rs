//! Audit harness helpers. Nothing here changes the audited crates.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering::Relaxed};

/// System allocator with optional counting, plus an optional bump arena (no free) used only inside one measured region.
pub struct Audit;
pub static COUNT: AtomicBool = AtomicBool::new(false);
pub static ARENA: AtomicBool = AtomicBool::new(false);
pub static NALLOC: AtomicU64 = AtomicU64::new(0);
pub static NDEALLOC: AtomicU64 = AtomicU64::new(0);
pub static NREALLOC: AtomicU64 = AtomicU64::new(0);
pub static BYTES: AtomicU64 = AtomicU64::new(0);
pub static LIVE: AtomicI64 = AtomicI64::new(0);
pub static PEAK: AtomicI64 = AtomicI64::new(0);
const ARENA_BYTES: usize = 1 << 30;
struct Arena(UnsafeCell<Option<&'static mut [u8]>>);
unsafe impl Sync for Arena {}
static POOL: Arena = Arena(UnsafeCell::new(None));
static OFF: AtomicUsize = AtomicUsize::new(0);
/// Allocate and touch the arena once (outside any measured region).
pub fn arena_init() {
    let v = vec![0u8; ARENA_BYTES].leak();
    for i in (0..v.len()).step_by(4096) { v[i] = 1; }
    unsafe { *POOL.0.get() = Some(v); }
}
pub fn arena_reset() { OFF.store(0, Relaxed); }
fn bump(size: usize, align: usize) -> *mut u8 {
    let mut cur = OFF.load(Relaxed);
    loop {
        let base = unsafe { (*POOL.0.get()).as_mut().expect("arena").as_mut_ptr() as usize };
        let start = ((base + cur + align - 1) & !(align - 1)) - base;
        if start + size > ARENA_BYTES { return std::ptr::null_mut(); }
        match OFF.compare_exchange(cur, start + size, Relaxed, Relaxed) { Ok(_) => return (base + start) as *mut u8, Err(c) => cur = c }
    }
}
fn in_arena(p: *mut u8) -> bool {
    unsafe { match (*POOL.0.get()).as_ref() { None => false, Some(s) => { let b = s.as_ptr() as usize; let a = p as usize; a >= b && a < b + s.len() } } }
}
unsafe impl GlobalAlloc for Audit {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if ARENA.load(Relaxed) { let p = bump(l.size(), l.align()); if !p.is_null() { if COUNT.load(Relaxed) { NALLOC.fetch_add(1, Relaxed); BYTES.fetch_add(l.size() as u64, Relaxed); } return p; } }
        let p = unsafe { System.alloc(l) };
        if COUNT.load(Relaxed) { NALLOC.fetch_add(1, Relaxed); BYTES.fetch_add(l.size() as u64, Relaxed); let v = LIVE.fetch_add(l.size() as i64, Relaxed) + l.size() as i64; PEAK.fetch_max(v, Relaxed); }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if in_arena(p) { if COUNT.load(Relaxed) { NDEALLOC.fetch_add(1, Relaxed); } return; }
        if COUNT.load(Relaxed) { NDEALLOC.fetch_add(1, Relaxed); LIVE.fetch_sub(l.size() as i64, Relaxed); }
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if in_arena(p) {
            if COUNT.load(Relaxed) { NREALLOC.fetch_add(1, Relaxed); }
            let q = bump(n, l.align());
            if !q.is_null() { unsafe { std::ptr::copy_nonoverlapping(p, q, l.size().min(n)); } return q; }
            let q = unsafe { System.alloc(Layout::from_size_align_unchecked(n, l.align())) }; unsafe { std::ptr::copy_nonoverlapping(p, q, l.size().min(n)); } return q;
        }
        if COUNT.load(Relaxed) { NREALLOC.fetch_add(1, Relaxed); BYTES.fetch_add(n as u64, Relaxed); LIVE.fetch_sub(l.size() as i64, Relaxed); let v = LIVE.fetch_add(n as i64, Relaxed) + n as i64; PEAK.fetch_max(v, Relaxed); }
        unsafe { System.realloc(p, l, n) }
    }
}
pub fn count_begin() { for a in [&NALLOC, &NDEALLOC, &NREALLOC, &BYTES] { a.store(0, Relaxed); } LIVE.store(0, Relaxed); PEAK.store(0, Relaxed); COUNT.store(true, Relaxed); }
pub fn count_end() -> (u64, u64, u64, u64, i64) { COUNT.store(false, Relaxed); (NALLOC.load(Relaxed), NDEALLOC.load(Relaxed), NREALLOC.load(Relaxed), BYTES.load(Relaxed), PEAK.load(Relaxed)) }
/// On-CPU nanoseconds of this thread.
pub fn cpu_ns() -> u64 {
    let s = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    s.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0)
}
pub const SPAN: (f64, f64) = (0.0, 0.2);
