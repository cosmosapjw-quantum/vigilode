//! Actual API timing entry: standard allocator; plain mode installs no callback wrappers.
#[path = "rdi_profile/consumer.rs"]
mod consumer;
#[path = "rdi_profile/instrumentation.rs"]
mod instrumentation;
#[path = "imex_adversarial_bench/peers.rs"]
mod peers;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    consumer::main(false)
}
