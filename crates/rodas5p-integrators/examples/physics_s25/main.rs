//! Opt-in research examples of S25. S24 modules are compiled unchanged. No change in solver defaults.
mod audit;
#[allow(dead_code)] // only the order selector is used here, the S24 runs stay in their own example
#[path = "../physics_s24/thomson.rs"]
mod thomson;
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("s24-choose") => audit::run(),
        _ => {
            eprintln!("expected s24-choose (reads cases from standard input, see audit.rs)");
            std::process::exit(2);
        }
    }
}
