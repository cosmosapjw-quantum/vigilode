use vigilode::{
    Atol, CallbackError, CapabilitySet, Jacobian, Options, PeerMatrixFreeOptions, PeerOde,
    PeerSolveError, PeerSolveOptions, Problem, Rodas5p,
};

fn stiff_diffusion_1d_jvp(n: usize) -> Problem {
    let dx = 1.0 / (n as f64 + 1.0);
    let c = 0.25 / (dx * dx);
    Problem::new(n, move |_t, y, dy| -> Result<(), CallbackError> {
        for i in 0..n {
            let u = y[i];
            let ul = if i > 0 { y[i - 1] } else { 0.0 };
            let ur = if i + 1 < n { y[i + 1] } else { 0.0 };
            dy[i] = c * (ul - 2.0 * u + ur) + 2.0 * u * (1.0 - u);
        }
        Ok(())
    })
    .jacobian(Jacobian::jvp(
        move |_t, y, v, jv| -> Result<(), CallbackError> {
            for i in 0..n {
                let vl = if i > 0 { v[i - 1] } else { 0.0 };
                let vr = if i + 1 < n { v[i + 1] } else { 0.0 };
                jv[i] = c * (vl - 2.0 * v[i] + vr) + 2.0 * (1.0 - 2.0 * y[i]) * v[i];
            }
            Ok(())
        },
    ))
    .autonomous()
}

#[test]
fn rl_n15_peer_matrix_free_refusals_and_default_peer_untouched() {
    let n = 16;
    let p_jvp = stiff_diffusion_1d_jvp(n);
    let y0: Vec<f64> = (0..n)
        .map(|i| ((i as f64 + 1.0) * std::f64::consts::PI / (n as f64 + 1.0)).sin())
        .collect();

    // Refused before callback when provided_jvp is disallowed.
    let mut mf = PeerMatrixFreeOptions::default();
    mf.peer.threads = 2;
    let err = PeerOde::solve_matrix_free(&p_jvp, (0.0, 0.2), &y0, &mf, CapabilitySet::NONE)
        .unwrap_err();
    assert!(matches!(err, PeerSolveError::Refused(_)));

    // Refused when problem has FiniteDifference instead of Jvp.
    let p_fd = Problem::new(2, |_t, y, dy| {
        dy[0] = -y[0];
        dy[1] = -2.0 * y[1];
        Ok(())
    })
    .autonomous();
    let all_caps = CapabilitySet {
        provided_jvp: true,
        finite_difference: true,
        automatic_differentiation: true,
        explicit_jacobian: true,
        dense_matrix: true,
        newton: true,
    };
    let err_fd = PeerOde::solve_matrix_free(&p_fd, (0.0, 0.2), &[1.0, 1.0], &mf, all_caps)
        .unwrap_err();
    assert!(matches!(err_fd, PeerSolveError::UnsupportedJacobian));

    // Existing PeerOde::solve remains untouched on small dense problem.
    let p_dense = Problem::new(2, |_t, y, dy| {
        dy[0] = -2.0 * y[0] + y[1];
        dy[1] = y[0] - 5.0 * y[1];
        Ok(())
    })
    .jacobian(Jacobian::dense(|_t, _y, j| {
        j.copy_from_slice(&[-2.0, 1.0, 1.0, -5.0]);
        Ok(())
    }))
    .autonomous();
    let sol_orig = PeerOde::solve(
        &p_dense,
        (0.0, 0.5),
        &[1.0, 0.5],
        &PeerSolveOptions {
            rtol: 1.0e-6,
            atol: 1.0e-9,
            ..Default::default()
        },
        all_caps,
    )
    .unwrap();
    assert!(sol_orig.success);
}

#[test]
fn rl_n15_peer_matrix_free_1t_vs_6t_parity_and_accuracy() {
    let n = 32;
    let p = stiff_diffusion_1d_jvp(n);
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.5 * ((i as f64 + 1.0) * std::f64::consts::PI / (n as f64 + 1.0)).sin())
        .collect();
    let span = (0.0, 0.15);

    let mut opt_1t = PeerMatrixFreeOptions::default();
    opt_1t.peer.rtol = 1.0e-6;
    opt_1t.peer.atol = 1.0e-9;
    opt_1t.peer.threads = 1;
    opt_1t.peer.h0 = Some(2.0e-3);

    let mut opt_6t = opt_1t;
    opt_6t.peer.threads = 6;

    let allowed = CapabilitySet {
        provided_jvp: true,
        ..CapabilitySet::NONE
    };
    let s1 = PeerOde::solve_matrix_free(&p, span, &y0, &opt_1t, allowed).unwrap();
    let s6 = PeerOde::solve_matrix_free(&p, span, &y0, &opt_6t, allowed).unwrap();
    assert!(s1.success, "1T failed: {:?}", s1.failure);
    assert!(s6.success, "6T failed: {:?}", s6.failure);
    assert_eq!(s1.t.len(), s6.t.len());
    assert_eq!(s1.step_work.accepted_steps, s6.step_work.accepted_steps);
    assert_eq!(s1.step_work.jvp_calls, s6.step_work.jvp_calls);

    let y1 = s1.y.last().unwrap();
    let y6 = s6.y.last().unwrap();
    let mut diff_sq = 0.0_f64;
    let mut ref_sq = 0.0_f64;
    for (&a, &b) in y1.iter().zip(y6.iter()) {
        diff_sq += (a - b) * (a - b);
        ref_sq += a * a;
    }
    let rel_parity = diff_sq.sqrt() / ref_sq.sqrt().max(1.0);
    assert!(
        rel_parity <= 1.0e-12,
        "1T vs 6T state parity mismatch: {rel_parity:e}"
    );

    // Cross-check accuracy against Rodas5p::solve on the same JVP problem.
    let rod = Rodas5p::solve(
        &p,
        span,
        &y0,
        &Options {
            rtol: 1.0e-8,
            atol: Atol::Scalar(1.0e-11),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(rod.is_success());
    let yr = rod.final_state().unwrap();
    let mut err_sq = 0.0_f64;
    let mut yr_sq = 0.0_f64;
    for (&a, &b) in y6.iter().zip(yr.iter()) {
        err_sq += (a - b) * (a - b);
        yr_sq += b * b;
    }
    let rel_err = err_sq.sqrt() / yr_sq.sqrt().max(1.0);
    assert!(rel_err <= 1.0e-5, "Peer MF error vs RODAS5P: {rel_err:e}");
}
