//! Finite source-to-source dense-row cache diagnostic; no solver promotion.
#[allow(dead_code)]
#[path = "rdi_profile/instrumentation.rs"]
mod instrumentation;
#[path = "frg_dense_cache_probe_support/mod.rs"]
mod support;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    support::main(false)
}
