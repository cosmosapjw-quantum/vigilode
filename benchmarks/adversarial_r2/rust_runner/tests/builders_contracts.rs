//! External consumer self-test for RL-N12 B7 (`adv_r2_runner::builders` library API).

use std::path::Path;

use adv_r2_runner::builders::{
    PhysModel, build_vigilode_banded, build_vigilode_dense, build_vigilode_events,
    build_vigilode_fd, build_vigilode_jvp, build_vigilode_sparse, load_fixtures,
};

#[test]
fn b7_builders_library_and_c1c2_hoist_bit_identity() {
    let fixtures_path = Path::new(
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json",
    );
    if !fixtures_path.is_file() {
        return;
    }
    let ff = load_fixtures(fixtures_path).expect("load fixtures");
    assert!(ff.cases.len() >= 30);

    for id in [
        "A1_robertson_1e11",
        "B1_midpoint_bubble_prothero",
        "C1_imex6_noncommuting_band_n256",
        "C2_imex6_noncommuting_band_n1024",
        "C3_periodic_burgers_react_n256",
        "C4_brusselator_2d_sparse_n512",
        "D7_adr_2d_mf_n4096",
        "E1_robertson_dae",
        "E4_high_freq_oscillator_events",
    ] {
        let spec = ff
            .cases
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("missing case {id}"));
        let model = PhysModel::from_spec(spec);
        let p_dense = build_vigilode_dense(&model);
        assert_eq!(p_dense.dimension(), model.n);
        let p_fd = build_vigilode_fd(&model, model.is_banded().is_some());
        assert_eq!(p_fd.dimension(), model.n);
        let p_jvp = build_vigilode_jvp(&model);
        assert_eq!(p_jvp.dimension(), model.n);
        if model.is_banded().is_some() {
            let p_band = build_vigilode_banded(&model).expect("banded");
            assert_eq!(p_band.dimension(), model.n);
        }
        if id.starts_with("C3_") || id.starts_with("C4_") {
            let (p_sp, pat) = build_vigilode_sparse(&model).expect("sparse");
            assert_eq!(p_sp.dimension(), model.n);
            assert!(pat.nnz() > 0);
        }
        if id == "E4_high_freq_oscillator_events" {
            let p_ev = build_vigilode_events(&model);
            assert_eq!(p_ev.dimension(), model.n);
        }
        if id.starts_with("C1_") || id.starts_with("C2_") {
            let m_un = PhysModel::from_spec_with_hoist(spec, false);
            let pt = spec.probe_t.unwrap_or(0.0);
            let mut r_hoist = vec![0.0; model.n];
            let mut r_un = vec![0.0; model.n];
            model.rhs(pt, &spec.probe_y, &mut r_hoist);
            m_un.rhs(pt, &spec.probe_y, &mut r_un);
            for (a, b) in r_hoist.iter().zip(&r_un) {
                assert_eq!(a.to_bits(), b.to_bits(), "hoisted C1/C2 rhs must be bit-identical");
            }
            let (ml, mu) = model.is_banded().unwrap();
            let mut j_hoist = vec![0.0; (ml + mu + 1) * model.n];
            let mut j_un = vec![0.0; (ml + mu + 1) * model.n];
            model.jac_banded_row_major(pt, &spec.probe_y, ml, mu, &mut j_hoist);
            m_un.jac_banded_row_major(pt, &spec.probe_y, ml, mu, &mut j_un);
            for (a, b) in j_hoist.iter().zip(&j_un) {
                assert_eq!(a.to_bits(), b.to_bits(), "hoisted C1/C2 jac must be bit-identical");
            }
        }
    }
}
