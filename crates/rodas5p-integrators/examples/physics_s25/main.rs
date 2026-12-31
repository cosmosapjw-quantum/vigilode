//! VigilODE S25 opt-in research examples. No changes to solver defaults or S24 examples.
mod a1_choose_audit;
mod a2_rigorous_choose;
mod a3_error_decomposition;
mod b1_timedep_nu;
mod b2_bianchi_i_derivation;
mod b3_shear_contractivity;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("");
    match mode {
        "a1" => a1_choose_audit::run_cli(),
        "a2" => a2_rigorous_choose::run_cli(),
        "a3" => a3_error_decomposition::run_cli(),
        "b1" => b1_timedep_nu::run_cli(),
        "b2" => b2_bianchi_i_derivation::run_cli(),
        "b3" => b3_shear_contractivity::run_cli(),
        _ => {
            eprintln!("expected subcommand: a1 | a2 | a3 | b1 | b2 | b3");
            std::process::exit(2);
        }
    }
}
