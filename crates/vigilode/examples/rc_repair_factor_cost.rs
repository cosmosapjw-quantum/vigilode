//! Measures the direct client operation. This is a scan cost diagnostic.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::{StageLinearSystem, stage_clients::MassDenseLuClient};
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Allocator;
static REQUESTS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        REQUESTS.fetch_add(1, Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        REQUESTS.fetch_add(1, Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        REQUESTS.fetch_add(1, Relaxed);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

fn main() {
    println!("n,rep,factors,solves,factor_ns,solve_ns,requests");
    for n in [64_usize, 65, 180] {
        let mut m = vec![0.0; n * n];
        for i in 0..n {
            m[i * n + i] = 2.0;
        }
        let mut stage = MassDenseLuClient::new(n, &m).unwrap();
        let mut rhs = vec![2.0; n];
        let mut counters = WorkCounters::default();
        stage.factor(8.0, &mut counters).unwrap();
        stage.solve_in_place(&mut rhs, &mut counters).unwrap();
        for rep in 0..7 {
            let runs = 64;
            counters = WorkCounters::default();
            let start_count = REQUESTS.load(Relaxed);
            let start = Instant::now();
            for i in 0..runs {
                stage
                    .factor(black_box(8.0 + f64::from(i & 1) * 8.0), &mut counters)
                    .unwrap();
            }
            let factor_ns = start.elapsed().as_nanos();
            let start = Instant::now();
            for _ in 0..runs {
                rhs.fill(2.);
                stage
                    .solve_in_place(black_box(&mut rhs), &mut counters)
                    .unwrap();
                assert_eq!(black_box(rhs[0]), 1.0 / 16.0);
            }
            let solve_ns = start.elapsed().as_nanos();
            let requests = REQUESTS.load(Relaxed) - start_count;
            assert_eq!(requests, 0);
            println!(
                "{n},{rep},{},{},{factor_ns},{solve_ns},{requests}",
                counters.direct_factorizations, counters.direct_solve_calls
            );
        }
    }
}
