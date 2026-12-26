//! Audit probe (2026-12-21, scratch, not committed): randomized equation-scaling robustness of the
//! default constant-mass route of `Rodas5p::solve`.
//!
//! Every problem is `M y' = F` with a known exact solution. Left (row) scaling by powers of two is
//! exact in binary64 and does not change the solution, so a correct solver must either return the
//! solution or stop; a success whose state is wrong is a false success.
//!
//! Families
//!   AB   the two published range counterexamples (assembly overflow, elimination overflow)
//!   R    M = D_r M0, J = 0, F = D_r (M0 w): y(t) = t w; M0 integer, strictly diagonally dominant
//!   C    as R with column scaling: M = D_r M0 D_c, v = D_c^{-1} w
//!   D    index-1 linear DAE x' = -x, 0 = x - z with scaled differential and algebraic rows
//!
//! One JSON line per run on stdout. Deterministic (xorshift64* with fixed seeds).
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
}

fn pow2(e: i64) -> f64 {
    2f64.powi(e as i32)
}

const MODES: [(&str, bool, InteriorError); 3] = [
    ("end", false, InteriorError::Off),
    ("dense_off", true, InteriorError::Off),
    ("dense_wf", true, InteriorError::WFilteredEnforce),
];

struct Outcome {
    success: bool,
    t: f64,
    max_scaled_err: f64,
    max_abs_err: f64,
    stop: String,
    steps: usize,
}

#[allow(clippy::too_many_arguments)]
fn run(
    n: usize,
    m: Vec<f64>,
    f: impl Fn(&[f64], &mut [f64]) + Send + Sync + 'static,
    jac: Vec<f64>,
    y0: Vec<f64>,
    t_end: f64,
    h0: f64,
    rtol: f64,
    atol: f64,
    max_steps: usize,
    dense: bool,
    interior: InteriorError,
    exact: &dyn Fn(f64) -> Vec<f64>,
) -> Outcome {
    let p = Problem::new(n, move |_, y, out| {
        f(y, out);
        Ok(())
    })
    .autonomous()
    .mass(m)
    .jacobian(Jacobian::dense(move |_, _, j| {
        j.copy_from_slice(&jac);
        Ok(())
    }));
    let opts = Options {
        h0,
        dense_output: dense,
        interior_error: interior,
        max_steps,
        atol: Atol::Scalar(atol),
        rtol,
        ..Options::default()
    };
    match Rodas5p::solve(&p, (0.0, t_end), &y0, &opts) {
        Err(e) => Outcome {
            success: false,
            t: 0.0,
            max_scaled_err: f64::NAN,
            max_abs_err: f64::NAN,
            stop: format!("refused: {e:?}").chars().take(160).collect(),
            steps: 0,
        },
        Ok(s) => {
            let t = *s.t.last().unwrap();
            let y = s.final_state().unwrap().to_vec();
            let ex = exact(t);
            let mut worst = 0.0f64;
            let mut worst_abs = 0.0f64;
            for (a, b) in y.iter().zip(&ex) {
                let d = if a.is_finite() { (a - b).abs() } else { f64::INFINITY };
                worst_abs = worst_abs.max(d);
                worst = worst.max(d / (atol + rtol * b.abs()));
            }
            Outcome {
                success: s.is_success(),
                t,
                max_scaled_err: worst,
                max_abs_err: worst_abs,
                stop: format!("{:?}", s.stats.stop).chars().take(160).collect(),
                steps: s.t.len().saturating_sub(1),
            }
        }
    }
}

fn emit(family: &str, id: &str, n: usize, mode: &str, params: &str, o: &Outcome, slack: f64, t_end: f64) {
    let class = if o.success {
        if o.t == t_end && o.max_scaled_err <= slack {
            "accurate"
        } else {
            "FALSE_SUCCESS"
        }
    } else {
        "stopped"
    };
    println!(
        "{{\"family\":\"{family}\",\"id\":\"{id}\",\"n\":{n},\"mode\":\"{mode}\",{params},\"class\":\"{class}\",\"success\":{},\"t\":{:e},\"max_scaled_err\":{:e},\"max_abs_err\":{:e},\"steps\":{},\"stop\":{:?}}}",
        o.success, o.t, o.max_scaled_err, o.max_abs_err, o.steps, o.stop
    );
}

/// Integer, strictly diagonally dominant matrix with off-diagonal entries in {-1, 0, 1}.
fn base_matrix(n: usize, rng: &mut Rng) -> Vec<f64> {
    let mut m0 = vec![0.0; n * n];
    for i in 0..n {
        let mut sum = 0.0;
        for j in 0..n {
            if i != j && rng.next() % 4 == 0 {
                let v = if rng.next() % 2 == 0 { 1.0 } else { -1.0 };
                m0[i * n + j] = v;
                sum += 1.0;
            }
        }
        let d = sum + 1.0 + rng.range(0, 2) as f64;
        m0[i * n + i] = if rng.next() % 2 == 0 { d } else { -d };
    }
    m0
}

fn family_ab() {
    for block in [false, true] {
        for n in [64usize, 65, 180] {
            let a = pow2(if block { 1005 } else { 1010 });
            let mut m = vec![0.0; n * n];
            for i in 0..n {
                m[i * n + i] = a;
            }
            let mut fv = vec![a; n];
            if block {
                m[1] = a;
                m[n] = a;
                m[n + 1] = -a;
                fv.fill(0.0);
                fv[0] = a;
                fv[1] = -a;
            }
            let h = pow2(-16);
            for (mode, dense, interior) in MODES {
                let fv2 = fv.clone();
                let exact = move |t: f64| -> Vec<f64> {
                    (0..n).map(|i| if !block || i == 1 { t } else { 0.0 }).collect()
                };
                let o = run(
                    n,
                    m.clone(),
                    move |_, out| out.copy_from_slice(&fv2),
                    vec![0.0; n * n],
                    vec![0.0; n],
                    h,
                    h,
                    1e-6,
                    1e-12,
                    8,
                    dense,
                    interior,
                    &exact,
                );
                emit("AB", if block { "elimination" } else { "assembly" }, n, mode, "\"R\":0,\"C\":0,\"seed\":0", &o, 100.0, h);
            }
        }
    }
}

fn family_rc(with_cols: bool) {
    let h = pow2(-4);
    let spans: &[(i64, i64)] = if with_cols {
        &[(40, 20), (200, 20), (600, 20), (960, 20)]
    } else {
        &[(0, 0), (40, 0), (200, 0), (600, 0), (980, 0)]
    };
    for &n in &[3usize, 8, 64, 65, 96] {
        for &(r_span, c_span) in spans {
            for seed in 1..=4u64 {
                let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (seed * 7919 + n as u64 * 104_729 + r_span as u64 * 31 + c_span as u64));
                let m0 = base_matrix(n, &mut rng);
                let w: Vec<f64> = (0..n)
                    .map(|_| {
                        let v = rng.range(1, 3) as f64;
                        if rng.next() % 2 == 0 { v } else { -v }
                    })
                    .collect();
                let r: Vec<i64> = (0..n).map(|_| rng.range(-r_span, r_span)).collect();
                let c: Vec<i64> = (0..n).map(|_| rng.range(-c_span, c_span)).collect();
                let mut m = vec![0.0; n * n];
                let mut fv = vec![0.0; n];
                for i in 0..n {
                    let mut acc = 0.0;
                    for j in 0..n {
                        m[i * n + j] = m0[i * n + j] * pow2(r[i] + c[j]);
                        acc += m0[i * n + j] * w[j];
                    }
                    fv[i] = acc * pow2(r[i]);
                }
                assert!(m.iter().chain(fv.iter()).all(|x| x.is_finite() && (*x == 0.0 || x.abs() >= f64::MIN_POSITIVE)));
                let v: Vec<f64> = (0..n).map(|j| w[j] * pow2(-c[j])).collect();
                for (mode, dense, interior) in MODES {
                    for (tag, t_end, max_steps) in [("one", h, 8usize), ("many", 8.0 * h, 64)] {
                        let fv2 = fv.clone();
                        let v2 = v.clone();
                        let exact = move |t: f64| -> Vec<f64> { v2.iter().map(|x| t * x).collect() };
                        // Tolerances relative to the smallest solution component so that the
                        // absolute floor never hides a component.
                        let vmin = v.iter().fold(f64::INFINITY, |a, b| a.min(b.abs()));
                        let atol = 1e-12 * vmin * h;
                        let o = run(
                            n,
                            m.clone(),
                            move |_, out| out.copy_from_slice(&fv2),
                            vec![0.0; n * n],
                            vec![0.0; n],
                            t_end,
                            h,
                            1e-6,
                            atol,
                            max_steps,
                            dense,
                            interior,
                            &exact,
                        );
                        let params = format!("\"R\":{r_span},\"C\":{c_span},\"seed\":{seed},\"span\":\"{tag}\"");
                        emit(if with_cols { "C" } else { "R" }, "lin", n, mode, &params, &o, 100.0, t_end);
                    }
                }
            }
        }
    }
}

fn family_dae() {
    // x' = -x (k rows), 0 = x - z (k rows); rows scaled by 2^{r_i} (differential) and 2^{s_i}
    // (algebraic). Exact: x = x0 exp(-t), z = x.
    for &k in &[1usize, 4, 33, 48] {
        let n = 2 * k;
        for &(r_span, s_span) in &[(0i64, 0i64), (60, 60), (300, 300), (900, 900), (0, 900), (900, 0)] {
            for seed in 1..=3u64 {
                let mut rng = Rng(0xD1B5_4A32_D192_ED03 ^ (seed * 6151 + k as u64 * 9973 + r_span as u64 * 17 + s_span as u64 * 131));
                let r: Vec<i64> = (0..k).map(|_| rng.range(-r_span, r_span)).collect();
                let s: Vec<i64> = (0..k).map(|_| rng.range(-s_span, s_span)).collect();
                let x0: Vec<f64> = (0..k).map(|_| rng.range(1, 4) as f64).collect();
                let mut m = vec![0.0; n * n];
                let mut jac = vec![0.0; n * n];
                for i in 0..k {
                    m[i * n + i] = pow2(r[i]);
                    jac[i * n + i] = -pow2(r[i]);
                    jac[(k + i) * n + i] = pow2(s[i]);
                    jac[(k + i) * n + k + i] = -pow2(s[i]);
                }
                let mut y0 = x0.clone();
                y0.extend_from_slice(&x0);
                for (mode, dense, interior) in MODES {
                    let (r2, s2, x02) = (r.clone(), s.clone(), x0.clone());
                    let exact = move |t: f64| -> Vec<f64> {
                        let mut e: Vec<f64> = x02.iter().map(|x| x * (-t).exp()).collect();
                        let z = e.clone();
                        e.extend(z);
                        e
                    };
                    let (rr, ss) = (r2.clone(), s2.clone());
                    let o = run(
                        n,
                        m.clone(),
                        move |y, out| {
                            for i in 0..k {
                                out[i] = -y[i] * pow2(rr[i]);
                                out[k + i] = (y[i] - y[k + i]) * pow2(ss[i]);
                            }
                        },
                        jac.clone(),
                        y0.clone(),
                        1.0,
                        1e-3,
                        1e-8,
                        1e-12,
                        20_000,
                        dense,
                        interior,
                        &exact,
                    );
                    let params = format!("\"R\":{r_span},\"C\":{s_span},\"seed\":{seed},\"span\":\"t1\"");
                    // Global error is not bounded by rtol: allow 1e4 scaled units (1e-4 relative).
                    emit("D", "dae", n, mode, &params, &o, 1.0e4, 1.0);
                }
            }
        }
    }
}

fn main() {
    family_ab();
    family_rc(false);
    family_rc(true);
    family_dae();
}
