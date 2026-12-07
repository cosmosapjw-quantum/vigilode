fn main() {
    if let Err(e) = adv_r2_runner::cli_main(false) {
        eprintln!("rust_bench error: {e}");
        std::process::exit(1);
    }
}
