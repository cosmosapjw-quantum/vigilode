use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p};
fn main() {
    println!("n,units,mode,ok,reached,attempts,actual,abs_error");
    let h = 2f64.powi(-16);
    for n in [1usize, 64, 65, 180] {
        for u in [1u64, 2, 3, 4, 8, 16, 32, 256, 4096] {
            let a = f64::from_bits(u);
            let mut m = vec![0.; n * n];
            for i in 0..n {
                m[n * i + i] = a;
            }
            let p = Problem::new(n, move |_, _, f| {
                f.fill(a);
                Ok(())
            })
            .autonomous()
            .mass(m)
            .jacobian(Jacobian::dense(|_, _, j| {
                j.fill(0.);
                Ok(())
            }));
            for (mode, dense_output, interior_error) in [
                ("end", false, InteriorError::Off),
                ("off", true, InteriorError::Off),
                ("wf", true, InteriorError::WFilteredEnforce),
            ] {
                let o = Options {
                    h0: h,
                    rtol: 1e-6,
                    atol: Atol::Scalar(1e-12),
                    max_steps: 8,
                    dense_output,
                    interior_error,
                    ..Options::default()
                };
                let s = Rodas5p::solve(&p, (0., h), &vec![0.; n], &o).unwrap();
                let v = s.final_state().unwrap();
                let reached = s.t.last() == Some(&h);
                let e = if reached {
                    v.iter()
                        .map(|x| (x - h).abs())
                        .fold(0f64, f64::max)
                        .to_string()
                } else {
                    "NA".to_string()
                };
                println!(
                    "{n},{u},{mode},{},{},{},{:e},{}",
                    s.is_success(),
                    reached,
                    s.stats.attempts,
                    v[0],
                    e
                );
            }
        }
    }
}
