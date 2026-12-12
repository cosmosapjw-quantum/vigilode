//! Copy into crates/vigilode/tests only for an authorized successor. No data files.
use rodas5p_core::WorkCounters;
use rodas5p_integrators::{StageLinearSystem, stage_clients::MassDenseLuClient};
use vigilode::{Atol, InteriorError, Jacobian, Options, Problem, Rodas5p};

fn case(n: usize, block: bool) -> (Vec<f64>, Vec<f64>) {
    let a = 2f64.powi(if block { 1005 } else { 1010 });
    let mut m = vec![0.; n * n];
    for i in 0..n {
        m[i * n + i] = a;
    }
    let mut f = vec![a; n];
    if block {
        m[1] = a;
        m[n] = a;
        m[n + 1] = -a;
        f.fill(0.);
        f[0] = a;
        f[1] = -a;
    }
    (m, f)
}
fn check_public(block: bool) {
    for n in [64usize, 65, 180] {
        let (m, f) = case(n, block);
        let p = Problem::new(n, move |_, _, v| {
            v.copy_from_slice(&f);
            Ok(())
        })
        .autonomous()
        .mass(m)
        .jacobian(Jacobian::dense(|_, _, j| {
            j.fill(0.);
            Ok(())
        }));
        for (dense_output, interior_error) in [
            (false, InteriorError::Off),
            (true, InteriorError::Off),
            (true, InteriorError::WFilteredEnforce),
        ] {
            let h = 2f64.powi(-16);
            let opts = Options {
                h0: h,
                dense_output,
                interior_error,
                max_steps: 8,
                atol: Atol::Scalar(1e-12),
                rtol: 1e-6,
                ..Options::default()
            };
            let s = Rodas5p::solve(&p, (0., h), &vec![0.; n], &opts)
                .expect("valid problem must yield a solution record");
            let t = *s.t.last().unwrap();
            let state = s.final_state().unwrap();
            assert_eq!(state.len(), n);
            assert!(t.is_finite() && (0.0..=h).contains(&t));
            if s.is_success() {
                assert_eq!(t, h);
            } else {
                assert!(s.stats.stop.is_some() && t < h);
            }
            for (i, v) in state.iter().enumerate() {
                let target = if !block || i == 1 { t } else { 0. };
                assert!(
                    v.is_finite() && (v - target).abs() <= 1e-12 + 1e-6 * target.abs(),
                    "n={n}, block={block}, component={i}, t={t:e}, y={v:e}, expected={target:e}"
                );
            }
        }
    }
}
#[test]
fn assembly_cannot_silently_lose_all_motion() {
    check_public(false);
}
#[test]
fn elimination_cannot_silently_change_coordinate() {
    check_public(true);
}
#[test]
fn no_stale_solve_or_false_success_after_bad_refactor() {
    let n = 65;
    let (m, f) = case(n, false);
    let mut c = MassDenseLuClient::new(n, &m).unwrap();
    let mut wc = WorkCounters::default();
    c.factor(1., &mut wc).unwrap();
    let inv = 2f64.powi(18);
    let mut rhs = f.clone();
    if c.factor(inv, &mut wc).is_err() {
        assert!(c.solve_in_place(&mut rhs, &mut wc).is_err());
        assert!(c.faer_factor_bits().is_none());
    } else {
        c.solve_in_place(&mut rhs, &mut wc).unwrap();
        assert!(rhs.iter().all(|x| (x * inv - 1.).abs() < 1e-12));
    }
    c.factor(1., &mut wc).unwrap();
    rhs.copy_from_slice(&f);
    c.solve_in_place(&mut rhs, &mut wc).unwrap();
    assert!(rhs.iter().all(|x| *x == 1.));
}
#[test]
fn zero_pivot_does_not_publish_valid_factors() {
    let n = 65;
    let mut c = MassDenseLuClient::new(n, &vec![0.; n * n]).unwrap();
    let mut wc = WorkCounters::default();
    assert!(c.factor(1., &mut wc).is_err());
    assert!(c.faer_factor_bits().is_none());
    assert!(c.solve_in_place(&mut vec![1.; n], &mut wc).is_err());
}
