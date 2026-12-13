use vigilode::{Atol, CallbackError, InteriorError, Jacobian, Options, Problem, Rodas5p};
fn rd_dirichlet_alg_case(n: usize) -> (Problem, Vec<f64>) {
    let diff = 0.04;
    let react = 1.5;
    let omega = 2.0;
    let dx = 1.0 / ((n - 1) as f64);
    let inv_dx2 = diff / (dx * dx);
    let mut mass = vec![0.0; n * n];
    for i in 1..n - 1 {
        mass[i * n + i] = 1.0;
    }
    let mut y0 = vec![0.0; n];
    y0[0] = 0.2;
    y0[n - 1] = 0.5;
    for (i, slot) in y0.iter_mut().enumerate().take(n - 1).skip(1) {
        let x = i as f64 * dx;
        *slot = 0.2 + 0.3 * x + 0.1 * (std::f64::consts::PI * x).sin();
    }

    let facade = Problem::new(n, move |t, y, dy| {
        dy[0] = y[0] - (0.2 + 0.1 * (omega * t).sin());
        for i in 1..n - 1 {
            dy[i] = inv_dx2 * (y[i - 1] - 2.0 * y[i] + y[i + 1]) + react * y[i] * (1.0 - y[i]);
        }
        dy[n - 1] = y[n - 1] - (0.4 + 0.1 * (omega * t).cos());
        Ok::<(), CallbackError>(())
    })
    .jacobian(Jacobian::dense(move |_t, y, j| {
        j.fill(0.0);
        j[0] = 1.0;
        for i in 1..n - 1 {
            j[i * n + (i - 1)] = inv_dx2;
            j[i * n + i] = -2.0 * inv_dx2 + react * (1.0 - 2.0 * y[i]);
            j[i * n + (i + 1)] = inv_dx2;
        }
        j[(n - 1) * n + (n - 1)] = 1.0;
        Ok(())
    }))
    .time_derivative(move |t, _y, out| {
        out.fill(0.0);
        out[0] = -0.1 * omega * (omega * t).cos();
        out[n - 1] = 0.1 * omega * (omega * t).sin();
        Ok(())
    })
    .mass(mass.clone());

    (facade, y0)
}
fn main() {
    let (p, y) = rd_dirichlet_alg_case(180);
    for dense_output in [false, true] {
        let o = Options {
            rtol: 1e-5,
            atol: Atol::Scalar(1e-7),
            h0: 1e-3,
            max_steps: 50000,
            dense_output,
            interior_error: InteriorError::WFilteredEnforce,
            ..Options::default()
        };
        let s = Rodas5p::solve(&p, (0., 0.5), &y, &o).unwrap();
        let mut bits = vec![];
        for (t, x) in s.t.iter().zip(&s.y) {
            bits.push(t.to_bits());
            bits.extend(x.iter().map(|v| v.to_bits()));
        }
        if dense_output && s.is_success() {
            for i in 0..=128 {
                bits.extend(s.at(i as f64 / 256.).unwrap().iter().map(|v| v.to_bits()));
            }
        }
        println!(
            "{}",
            serde_json::json!({"dense":dense_output,"ok":s.is_success(),"last":s.t.last(),"attempts":s.stats.attempts,"rejected":s.stats.rejected_steps,"bits":bits,"counters":s.stats.counters})
        );
    }
}
