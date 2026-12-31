//! VigilODE S25 opt-in research examples. No changes to solver defaults or S24 examples.
mod a1_choose_audit;
mod a2_rigorous_choose;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("");
    match mode {
        "a1" => a1_choose_audit::run_cli(),
        "a2" => a2_rigorous_choose::run_cli(),
        _ => {
            eprintln!("expected subcommand: a1 | a2");
            std::process::exit(2);
        }
    }
}
