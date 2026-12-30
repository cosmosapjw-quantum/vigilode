//! Research examples, separate physical contracts. No change in solver defaults.
mod periodic;
mod polar;
mod positive;
mod thomson;
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("periodic") => periodic::run(false),
        Some("periodic8") => periodic::run(true),
        Some("polar") => polar::run(),
        Some("positive") => positive::run(),
        Some("thomson") => thomson::run(),
        _ => {
            eprintln!(
                "expected polar | periodic | periodic8 | positive | thomson (positive writes fields in the current directory)"
            );
            std::process::exit(2);
        }
    }
}
