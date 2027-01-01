//! Opt-in S25 REC v2 replay. Uses the B2 hierarchy on the G3 e-fold clock.
//! The primary background is the recorded FLRW history. A prescribed shear
//! is a transfer stress test, with no feedback into REC or the metric.
use crate::b2_bianchi_i_derivation::{BianchiIGenerator, BianchiStateParams};
use crate::g3_brr_real_tail_bounds::{C_LIGHT_MS, REC_V2_KNOTS as REC, RecKnot, SIGMA_T_M2};
use rodas5p_integrators::{
    AdaptiveStepConfig, BandedJacobian, BandedKernel, MfStageSolvePolicy,
    ObservedIntegrationResult, OdeProblem, OutputSchedule, RoutingOptions,
    integrate_rodas5p_fast_banded_observed_with_kernel,
    integrate_rodas5p_mf_fast_observed_with_stage_solve_policy,
};
use std::io::{BufWriter, Write};
use std::sync::Arc;
use std::time::Instant;

const MPC_METRES: f64 = 3.085_677_581_491_367e22;
const LAST: usize = REC.len() - 1;

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    k_mpc: f64,
    shear: f64,
}
const CASES: [Case; 4] = [
    Case {
        name: "flrw",
        k_mpc: 0.001,
        shear: 0.0,
    },
    Case {
        name: "flrw_short",
        k_mpc: 0.003,
        shear: 0.0,
    },
    Case {
        name: "reversal",
        k_mpc: 0.001,
        shear: 0.01,
    },
    Case {
        name: "collision",
        k_mpc: 0.,
        shear: 0.0,
    },
];

// Shape-preserving piecewise cubic Hermite interpolation of each table field.
// The endpoint rule clips the one-sided quadratic derivative at a sign change.
fn edge(h: f64, k: f64, d: f64, e: f64) -> f64 {
    let a = ((2. * h + k) * d - h * e) / (h + k);
    if a * d <= 0. {
        0.
    } else if d * e < 0. && a.abs() > 3. * d.abs() {
        3. * d
    } else {
        a
    }
}
#[derive(Clone, Copy)]
struct Polynomial {
    y: f64,
    b: f64,
    c: f64,
    d: f64,
}
impl Polynomial {
    fn columns(get: fn(RecKnot) -> f64) -> Vec<Self> {
        let y = REC.map(get);
        let h: Vec<_> = REC.windows(2).map(|w| w[1].s - w[0].s).collect();
        let d: Vec<_> = y
            .windows(2)
            .zip(&h)
            .map(|(w, h)| (w[1] - w[0]) / h)
            .collect();
        let mut b = [0.; REC.len()];
        b[0] = edge(h[0], h[1], d[0], d[1]);
        b[LAST] = edge(h[LAST - 1], h[LAST - 2], d[LAST - 1], d[LAST - 2]);
        for i in 1..LAST {
            if d[i - 1] * d[i] > 0. {
                let u = 2. * h[i] + h[i - 1];
                let v = h[i] + 2. * h[i - 1];
                b[i] = (u + v) / (u / d[i - 1] + v / d[i]);
            }
        }
        (0..LAST)
            .map(|i| Self {
                y: y[i],
                b: b[i],
                c: (3. * d[i] - 2. * b[i] - b[i + 1]) / h[i],
                d: (b[i] + b[i + 1] - 2. * d[i]) / (h[i] * h[i]),
            })
            .collect()
    }
    fn eval(self, x: f64) -> (f64, f64) {
        (
            self.y + x * (self.b + x * (self.c + x * self.d)),
            self.b + x * (2. * self.c + x * 3. * self.d),
        )
    }
}
struct History {
    xe: Vec<Polynomial>,
    nh: Vec<Polynomial>,
    h: Vec<Polynomial>,
    case: Case,
}
impl History {
    fn new(case: Case) -> Self {
        Self {
            xe: Polynomial::columns(|r| r.x_e),
            nh: Polynomial::columns(|r| r.n_h_m3),
            h: Polynomial::columns(|r| r.h_s_inv),
            case,
        }
    }
    /// N = ln(a/a_ref), dN = H dt. All three rates and derivatives below
    /// are dimensionless in this clock. The spectral k is comoving in 1/Mpc.
    fn params(&self, n: f64) -> (BianchiStateParams, BianchiStateParams) {
        assert!((REC[0].s..=REC[LAST].s).contains(&n), "outside REC v2");
        let i = (REC.partition_point(|r| r.s <= n) - 1).min(LAST - 1);
        let u = n - REC[i].s;
        let (xe, dx) = self.xe[i].eval(u);
        let (nh, dn) = self.nh[i].eval(u);
        let (h, dh) = self.h[i].eval(u);
        let nu = xe * nh * SIGMA_T_M2 * C_LIGHT_MS / h;
        let (sin, cos) = (2. * n).sin_cos();
        let shear = self.case.shear * cos;
        let a_par = (n + 0.5 * self.case.shear * sin).exp() / (1. + REC[0].z);
        let k = self.case.k_mpc * C_LIGHT_MS / (MPC_METRES * a_par * h);
        (
            BianchiStateParams {
                k_phys: k,
                sigma_par: shear,
                nu,
            },
            BianchiStateParams {
                k_phys: -k * (1. + shear + dh / h),
                sigma_par: -2. * self.case.shear * sin,
                nu: nu * (dx / xe + dn / nh - dh / h),
            },
        )
    }
}
// Reverse I only. In this basis I2 and Q2 are three slots apart.
// The other couplings have distance 1 (streaming) or 2 (shear).
fn action(op: &BianchiIGenerator, p: BianchiStateParams, y: &[f64], z: &mut [f64]) {
    let l = op.top;
    let mut tmp = [0.; 128];
    tmp[..2 * l].copy_from_slice(y);
    tmp[..=l].reverse();
    op.apply(p, &tmp[..2 * l], z);
    z[..=l].reverse();
}
fn packed(op: &BianchiIGenerator, p: BianchiStateParams) -> Vec<f64> {
    // One-hot per band color; group columns whose support cannot overlap.
    let n = op.dim();
    let mut data = vec![0.; n * 7];
    let mut y = [0.; 128];
    let mut z = [0.; 128];
    for c in 0..7 {
        y[..n].fill(0.);
        for j in (c..n).step_by(7) {
            y[j] = 1.;
        }
        action(op, p, &y[..n], &mut z[..n]);
        for i in 0..n {
            let b = (c + 3 + 7 - i % 7) % 7;
            if i + b >= 3 && i + b < n + 3 {
                data[i * 7 + b] = z[i];
            }
        }
    }
    data
}
const K: BianchiStateParams = BianchiStateParams {
    k_phys: 1.,
    sigma_par: 0.,
    nu: 0.,
};
const S: BianchiStateParams = BianchiStateParams {
    k_phys: 0.,
    sigma_par: 1.,
    nu: 0.,
};
const C: BianchiStateParams = BianchiStateParams {
    k_phys: 0.,
    sigma_par: 0.,
    nu: 1.,
};

fn schedule() -> Vec<f64> {
    let mut times: Vec<_> = REC.iter().map(|v| v.s).collect();
    times.extend(REC.windows(2).map(|w| 0.5 * (w[0].s + w[1].s)));
    times.extend(
        [
            0.01, 0.03, 0.1, 0.2, 0.5, 0.75, 1., 1.5, 2., 3., 4., 6., 8., 10., 15., 20., 30., 50.,
            100.,
        ]
        .map(|x| x / REC[0].nu_tilde),
    );
    times.sort_by(f64::total_cmp);
    times.dedup();
    times
}

fn solve(case: Case, l: usize, p: i32, times: &[f64], band: bool) -> ObservedIntegrationResult {
    assert!((2..=64).contains(&l));
    let op = Arc::new(BianchiIGenerator::new(l));
    let hist = Arc::new(History::new(case));
    let apply =
        move |op: &BianchiIGenerator, params: BianchiStateParams, u: &[f64], z: &mut [f64]| {
            if band {
                action(op, params, u, z);
            } else {
                op.apply(params, u, z);
            }
        };
    let (r, j, der) = (op.clone(), op.clone(), op.clone());
    let (hr, hj, hd) = (hist.clone(), hist.clone(), hist.clone());
    let ode = OdeProblem::new(
        case.name,
        2 * l,
        Arc::new(move |t, u, z| {
            apply(&r, hr.params(t).0, u, z);
            Ok(())
        }),
        None,
        None,
        Some(Arc::new(move |t, _, u, z| {
            apply(&j, hj.params(t).0, u, z);
            Ok(())
        })),
        Some(Arc::new(move |t, u, z| {
            apply(&der, hd.params(t).1, u, z);
            Ok(())
        })),
        false,
        None,
        None,
    )
    .unwrap();
    let mut y0 = vec![0.; 2 * l];
    y0[0] = 1.;
    y0[2] = -0.5 / 5f64.sqrt();
    let rtol = 10.0_f64.powi(-p);
    let ad = AdaptiveStepConfig {
        rtol,
        atol: rtol * 1e-3,
        initial_step: 0.002,
        max_attempts: 40_000,
        ..Default::default()
    };
    let sched = OutputSchedule::new(times.to_vec()).unwrap();
    let span = (REC[0].s, REC[LAST].s);
    if !band {
        return integrate_rodas5p_mf_fast_observed_with_stage_solve_policy(
            &ode,
            span,
            &y0,
            &RoutingOptions::default().matrix_free,
            &ad,
            &sched,
            MfStageSolvePolicy::ColumnTestedDoubling,
            false,
        )
        .unwrap()
        .observed;
    }
    y0[..=l].reverse();
    let (bc, bs, bk) = (packed(&op, C), packed(&op, S), packed(&op, K));
    let jac = BandedJacobian {
        lower: 3,
        upper: 3,
        fill: Arc::new(move |t, _, out| {
            let b = hist.params(t).0;
            for (((v, c), s), k) in out.iter_mut().zip(&bc).zip(&bs).zip(&bk) {
                *v = b.nu * c + b.sigma_par * s + b.k_phys * k;
            }
            Ok(())
        }),
    };
    let mut result = integrate_rodas5p_fast_banded_observed_with_kernel(
        &ode,
        &jac,
        span,
        &y0,
        &ad,
        &sched,
        BandedKernel::Slices,
    )
    .unwrap()
    .fast
    .observed;
    for row in &mut result.y {
        row[..=l].reverse();
    }
    result
}
/// Print separate CSV files under a fresh output directory. Each condition
/// has a warm-up pair and eight timed pairs in alternating order.
pub fn run_cli() {
    let dir = std::path::PathBuf::from(
        std::env::args_os()
            .nth(2)
            .expect("rec-band NEW_OUTPUT_DIRECTORY"),
    );
    std::fs::create_dir(&dir).expect("need a fresh REC output directory");
    let file = |name: &str| BufWriter::new(std::fs::File::create(dir.join(name)).unwrap());
    let (mut times, mut traj, mut coeff) = (file("time.csv"), file("traj.csv"), file("coeff.csv"));
    writeln!(
        times,
        "case,l,p,arm,rep,first,ns,ok,accepted,rejected,rhs,iterations,solves,jvp,clipped"
    )
    .unwrap();
    writeln!(traj, "case,l,p,arm,n,state").unwrap();
    writeln!(coeff, "case,n,k,shear,nu,dk,dshear,dnu").unwrap();
    let grid = schedule();
    for case in CASES {
        let history = History::new(case);
        for &n in &grid {
            let (b, d) = history.params(n);
            writeln!(
                coeff,
                "{},{n},{},{},{},{},{},{}",
                case.name, b.k_phys, b.sigma_par, b.nu, d.k_phys, d.sigma_par, d.nu
            )
            .unwrap();
        }
        for l in [14, 32] {
            for p in [6, 7, 8, 9] {
                for rep in 0..=8 {
                    for order in 0..=1 {
                        let band = (order + rep) % 2 == 1;
                        let arm = if band { "band" } else { "mf" };
                        let start = Instant::now();
                        let r = std::hint::black_box(solve(case, l, p, &grid, band));
                        let ns = start.elapsed().as_nanos();
                        let ok = r.success
                            && r.t == grid
                            && r.y.len() == grid.len()
                            && r.y.iter().flatten().all(|v| v.is_finite());
                        let c = &r.counters;
                        writeln!(
                            times,
                            "{},{l},{p},{arm},{rep},{order},{ns},{ok},{},{},{},{},{},{},{}",
                            case.name,
                            c.accepted_steps,
                            c.rejected_steps,
                            c.rhs_calls,
                            c.linear_iterations,
                            c.direct_solve_calls,
                            c.jvp_calls,
                            r.output_clipped_steps
                        )
                        .unwrap();
                        if rep == 0 {
                            if !ok {
                                eprintln!("{} L={l} p={p} {arm} failed: {}", case.name, r.message);
                            }
                            for (n, y) in r.t.iter().zip(&r.y) {
                                write!(traj, "{},{l},{p},{arm},{n}", case.name).unwrap();
                                for x in y {
                                    write!(traj, ",{x:e}").unwrap();
                                }
                                writeln!(traj).unwrap();
                            }
                        }
                    }
                }
            }
        }
    }
    for sink in [&mut times, &mut traj, &mut coeff] {
        sink.flush().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn band_matches_dense_for_all_three_operators() {
        for l in [2, 3, 4, 6, 14, 32, 64] {
            let op = BianchiIGenerator::new(l);
            for p in [K, S, C] {
                let data = packed(&op, p);
                let all = op.dense_matrix(p);
                let n = op.dim();
                let rev = |i: usize| if i <= l { l - i } else { i };
                for i in 0..n {
                    for j in 0..n {
                        let expected = all[rev(i) * n + rev(j)];
                        let have = if i.abs_diff(j) <= 3 {
                            data[i * 7 + j + 3 - i]
                        } else {
                            0.
                        };
                        assert_eq!(have, expected);
                    }
                }
            }
        }
    }
    #[test]
    fn matches_rec_knots_and_interval_derivatives() {
        let h = History::new(CASES[2]);
        for r in REC {
            assert!((h.params(r.s).0.nu / r.nu_tilde - 1.).abs() < 1e-13);
        }
        for w in REC.windows(2) {
            let t = 0.5 * (w[1].s + w[0].s);
            let dt = 1e-4 * (w[1].s - w[0].s);
            let a = h.params(t - dt).0;
            let b = h.params(t + dt).0;
            let der = h.params(t).1;
            for (u, v, d) in [
                (a.k_phys, b.k_phys, der.k_phys),
                (a.sigma_par, b.sigma_par, der.sigma_par),
                (a.nu, b.nu, der.nu),
            ] {
                assert!(((v - u) / (2. * dt) - d).abs() < 1e-6 * (1. + d.abs()));
            }
        }
    }
    #[test]
    #[should_panic(expected = "outside REC v2")]
    fn refuses_late_extrapolation() {
        History::new(CASES[0]).params(REC[LAST].s + 1e-6);
    }
    #[test]
    fn variable_collision_preserves_monopole() {
        for band in [false, true] {
            let r = solve(CASES[3], 14, 6, &schedule(), band);
            assert!(r.success && r.y.iter().all(|row| row[0] == 1.));
        }
    }
}
