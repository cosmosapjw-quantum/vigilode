use vigilode::sphere_across_pole::{
    SphereAcrossPole4, SphereAcrossPoleStageClient, solve_sphere_across_pole_diffusion,
};
use vigilode::{Atol, Options};

fn eval_y10(theta: f64, _phi: f64) -> f64 {
    theta.cos()
}
fn eval_y22(theta: f64, phi: f64) -> f64 {
    theta.sin().powi(2) * (2.0 * phi).cos()
}
fn eval_y32(theta: f64, phi: f64) -> f64 {
    theta.sin().powi(2) * theta.cos() * (2.0 * phi).cos()
}

fn max_truncation_error(nlat: usize, nlon: usize, f: fn(f64, f64) -> f64, eig: f64) -> f64 {
    let op = SphereAcrossPole4::new(nlat, nlon, 1.0, 1.0).unwrap();
    let n = op.len();
    let mut u = vec![0.0; n];
    let mut lu = vec![0.0; n];
    for (c, slot) in u.iter_mut().enumerate().take(n) {
        let (th, ph) = op.centre(c);
        *slot = f(th, ph);
    }
    op.apply_into(&u, &mut lu).unwrap();
    let mut max_err = 0.0_f64;
    for c in 0..n {
        let exact = -eig * u[c];
        max_err = max_err.max((lu[c] - exact).abs());
    }
    max_err
}

#[test]
fn rl_n8_across_pole_fourth_order_max_norm_on_y10_y22_y32() {
    type ModeSpec = (&'static str, fn(f64, f64) -> f64, f64);
    let modes: [ModeSpec; 3] = [
        ("Y10", eval_y10, 2.0),
        ("Y22", eval_y22, 6.0),
        ("Y32", eval_y32, 12.0),
    ];
    for (name, f, eig) in modes {
        let e16 = max_truncation_error(16, 32, f, eig);
        let e32 = max_truncation_error(32, 64, f, eig);
        let e64 = max_truncation_error(64, 128, f, eig);
        let p1 = (e16 / e32).log2();
        let p2 = (e32 / e64).log2();
        assert!(
            p1 >= 3.9 && p2 >= 3.9,
            "{name}: expected L_inf order >= 3.9, got p1={p1:.3}, p2={p2:.3} (errs={e16:e}, {e32:e}, {e64:e})"
        );
    }
}

#[test]
fn rl_n8_separable_stage_solve_exact_and_zero_krylov_iterations() {
    let op = SphereAcrossPole4::new(16, 32, 1.0, 0.2).unwrap();
    let n = op.len();
    let mut client = SphereAcrossPoleStageClient::new(op.clone()).unwrap();

    // Check direct stage solve residual ||(alpha I - D L) x - b||_inf / ||b||_inf < 1e-12.
    let alpha = 40.0_f64;
    let b: Vec<f64> = (0..n)
        .map(|c| {
            let (th, ph) = op.centre(c);
            0.3 + 0.5 * eval_y10(th, ph) + 0.4 * eval_y22(th, ph) - 0.25 * eval_y32(th, ph)
                + 0.1 * th.sin() * ph.sin()
        })
        .collect();
    let mut x = vec![0.0; n];
    client.factor_shift(alpha).unwrap();
    client.solve_direct(&b, &mut x).unwrap();
    let mut lx = vec![0.0; n];
    op.apply_into(&x, &mut lx).unwrap();
    let b_norm = b.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    let res = (0..n)
        .map(|i| (alpha * x[i] - lx[i] - b[i]).abs())
        .fold(0.0_f64, f64::max)
        / b_norm;
    assert!(
        res < 1.0e-12,
        "stage solve relative residual too large: {res:e}"
    );

    // End-to-end RODAS5P diffusion solve on D5 Y10 with 0 Krylov iterations.
    let y0: Vec<f64> = (0..n)
        .map(|c| {
            let (th, _) = op.centre(c);
            1.0 + 0.8 * th.cos()
        })
        .collect();
    let opts = Options {
        rtol: 1.0e-8,
        atol: Atol::Scalar(1.0e-10),
        max_steps: 10_000,
        ..Default::default()
    };
    let run = solve_sphere_across_pole_diffusion(&op, (0.0, 0.25), &y0, &opts).unwrap();
    assert!(run.success);
    assert_eq!(run.krylov_iterations, 0);
    let decay = (-2.0 * 0.2 * 0.25_f64).exp();
    let err_inf = (0..n)
        .map(|c| {
            let (th, _) = op.centre(c);
            let ex = 1.0 + 0.8 * decay * th.cos();
            (run.final_state[c] - ex).abs()
        })
        .fold(0.0_f64, f64::max);
    assert!(
        err_inf < 1.0e-5,
        "D5 Y10 diffusion max error too large: {err_inf:e}"
    );
}
