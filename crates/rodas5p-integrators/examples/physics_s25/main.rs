//! VigilODE S25 opt-in research examples. No changes to solver defaults or S24 examples.
mod a1_choose_audit;
mod a2_rigorous_choose;
mod a3_error_decomposition;
mod b1_timedep_nu;
mod b2_bianchi_i_derivation;
mod b3_shear_contractivity;
mod b4_residual_adjoint_bound;
mod b5_bianchi_rodas5p;
mod c1_unknown_tail;
mod c2_conditional_eta;
mod c3_tail_gain;
mod d1_sphere_barrier;
mod d2_polar_contract;
mod d3_sphere_fct;
mod d4_sphere_suite;
mod e1_moment_obstruction;
mod e2_periodic_regimes;
mod e3_consumer_cost;
mod f1_integration_gate;
mod g1_bianchi_damped_closure;
mod g2_sphere_fct_rk4;
mod g3_brr_real_tail_bounds;
mod rec_band;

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
        "b4" => b4_residual_adjoint_bound::run_cli(),
        "b5" => b5_bianchi_rodas5p::run_cli(),
        "c1" => c1_unknown_tail::run_cli(),
        "c2" => c2_conditional_eta::run_cli(),
        "c3" => c3_tail_gain::run_cli(),
        "d1" => d1_sphere_barrier::run_cli(),
        "d2" => d2_polar_contract::run_cli(),
        "d3" => d3_sphere_fct::run_cli(),
        "d4" => d4_sphere_suite::run_cli(),
        "e1" => e1_moment_obstruction::run_cli(),
        "e2" => e2_periodic_regimes::run_cli(),
        "e3" => e3_consumer_cost::run_cli(),
        "f1" => f1_integration_gate::run_cli(),
        "g1" => g1_bianchi_damped_closure::run_cli(),
        "g2" => g2_sphere_fct_rk4::run_cli(),
        "g3" => g3_brr_real_tail_bounds::run_cli(),
        "rec-band" => rec_band::run_cli(),
        _ => {
            eprintln!(
                "expected subcommand: a1 | a2 | a3 | b1 | b2 | b3 | b4 | b5 | c1 | c2 | c3 | d1 | d2 | d3 | d4 | e1 | e2 | e3 | f1 | g1 | g2 | g3 | rec-band NEW_OUTPUT_DIRECTORY"
            );
            std::process::exit(2);
        }
    }
}
