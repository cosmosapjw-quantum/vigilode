//! Separate allocator-audit entry; its elapsed times are not performance estimates.
#[path = "rdi_profile/consumer.rs"]
mod consumer;
#[path = "rdi_profile/instrumentation.rs"]
mod instrumentation;
#[path = "imex_adversarial_bench/peers.rs"]
mod peers;
#[global_allocator]
static GLOBAL: instrumentation::CountingAllocator = instrumentation::CountingAllocator;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    consumer::main(true)
}
