//! Separate allocator diagnostic for the identical finite dense-cache cases.
#[allow(dead_code)]
#[path = "rdi_profile/instrumentation.rs"]
mod instrumentation;
#[path = "frg_dense_cache_probe_support/mod.rs"]
mod support;

#[global_allocator]
static ALLOCATOR: instrumentation::CountingAllocator = instrumentation::CountingAllocator;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    support::main(true)
}
