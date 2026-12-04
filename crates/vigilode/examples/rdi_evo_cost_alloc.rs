//! Isolated plain/diagnostic consumer for the checked periodic backend.
#![allow(dead_code, unused_imports)]
#[path = "rdi_evo_cost/consumer.rs"]
mod consumer;
#[path = "rdi_profile/instrumentation.rs"]
mod instrumentation;
#[path = "rdi_profile/models.rs"]
mod models;
#[path = "imex_adversarial_bench/peers.rs"]
mod peers;
#[global_allocator]
static ALLOCATOR: instrumentation::CountingAllocator = instrumentation::CountingAllocator;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    consumer::main(true)
}
