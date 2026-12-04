//! Isolated CountingAllocator audit consumer for VIGILODE-EVO-v1.0 wave01.
#![allow(dead_code, unused_imports)]
#[path = "rdi_profile/instrumentation.rs"]
mod instrumentation;
#[path = "rdi_profile/models.rs"]
mod models;
#[path = "imex_adversarial_bench/peers.rs"]
mod peers;
#[path = "rdi_evo_wave01_support/mod.rs"]
mod support;

#[global_allocator]
static ALLOCATOR: instrumentation::CountingAllocator = instrumentation::CountingAllocator;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    support::main(true)
}
