use rodas5p_core::CoreResult;
use vigilode::autosim_evolution::{UnifiedRdiProblem, UnifiedRdiTableau, UnifiedRdiWorkspace};

fn main() {
    let system = UnifiedRdiProblem {
        dim: 2,
        mass: Some(&[1., 0., 0., 0.]),
        f_exp: &|_, _, v| {
            v.fill(0.);
            Ok(())
        },
        f_imp: &|t, x, v| {
            v[0] = x[1] - 2. * x[0];
            v[1] = x[1] - x[0] - (-t).exp();
            Ok(())
        },
        jac_imp: Some(&|_, _, v| {
            v.copy_from_slice(&[-2., 1., -1., 1.]);
            Ok(())
        }),
        df_dt: Some(&|t, _, v| -> CoreResult<()> {
            v[0] = 0.;
            v[1] = (-t).exp();
            Ok(())
        }),
    };
    println!("method,steps,endpoint,restart_peak,constraint_end,restart_constraint_peak,solves");
    for (id, tab) in [
        ("F02", UnifiedRdiTableau::f02_kutta38_rosw43l()),
        ("F03_off", UnifiedRdiTableau::f03_rosimex_lstable_sa(false)),
        ("F03_on", UnifiedRdiTableau::f03_rosimex_lstable_sa(true)),
    ] {
        for n in [20, 40, 80, 160, 320] {
            let mut ws = UnifiedRdiWorkspace::new(2, tab.stages);
            let r = ws
                .integrate_fixed(&tab, &system, (0., 1.), &[1., 2.], n, false)
                .unwrap();
            assert!(r.success && r.t == [0., 1.] && r.accepted_steps == n);
            let err = |t: f64, y: &[f64]| {
                assert!(y.len() == 2 && y.iter().all(|v| v.is_finite()));
                let e = (-t).exp();
                let a = (1. + t) * e;
                let b = (2. + t) * e;
                (
                    ((y[0] - a).abs() / (1. + a)).max((y[1] - b).abs() / (1. + b)),
                    (y[1] - y[0] - e).abs(),
                )
            };
            let (endpoint, cend) = err(1., r.y.last().unwrap());
            let (mut peak, mut cpeak) = (0_f64, 0_f64);
            let mut x = vec![1., 2.];
            for i in 1..=n {
                let t = i as f64 / n as f64;
                let step = ws
                    .integrate_fixed(&tab, &system, ((i - 1) as f64 / n as f64, t), &x, 1, false)
                    .unwrap();
                assert!(step.success && step.t.last() == Some(&t));
                x = step.y.last().unwrap().clone();
                let (e, c) = err(t, &x);
                peak = peak.max(e);
                cpeak = cpeak.max(c);
            }
            println!(
                "{id},{n},{endpoint:e},{peak:e},{cend:e},{cpeak:e},{}",
                r.linear_solves
            );
        }
    }
}
