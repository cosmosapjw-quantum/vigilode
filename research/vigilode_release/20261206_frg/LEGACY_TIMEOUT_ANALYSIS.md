# Legacy full-gate timeout diagnosis

Source-bound inspection only until explicit process probes are added. The full normal gate stopped at r2_preview_sphere_regression, a test documented for release profile. It evaluates four (grid,tolerance) cases on 64x128 and96x192 grids with both banded and sparse paths, up to1,000,000 steps, and compares against archived independent references. A dev coverage timeout does not establish numerical failure.

The ignored c5 crossover performs6 dimensions x6 arms x9 integrations=324 full integrations (2 warmups and7 retained per arm), including6-thread arms. Its local run loop has no attempt limit or progress guard and emits progress only after a complete dimension block. Repeated rejected steps or extreme step shrinkage can therefore consume an unbounded in-test number of attempts; the prior external19670s timeout is a coverage failure, not a completed performance result. This source fact does not establish which arm caused the observed stall. Use the existing c7_single_arm_process_metrics entry point under an external finite timeout to isolate an arm before changing method/threshold/workload. Original c5 dimensions/repeats and failure evidence are preserved.

```rust
fn run(
    p: &OdeProblem,
    y0: &[f64],
    t_end: f64,
    tol: f64,
    backend: &LinearBackend,
    threads: usize,
) -> Run {
    let clock = Instant::now();
    let mut sw = WorkCounters::default();
    let bound = ppsw1::jacobian_norm_bound(p, 0.0, y0, &mut sw).unwrap();
    let h0 = ppsw1::select_h0(bound, t_end / 100.0).unwrap();
    let s0 = start_with_policy(p, 0.0, y0, h0, StarterPolicy::default(), &mut sw).unwrap();
    let mut sess = Session::new(
        p,
        s0,
        Config::default(),
        ParallelExecution::rayon(threads).unwrap(),
    )
    .unwrap()
    .with_linear_backend(backend.clone())
    .unwrap();
    let tols = Tolerances {
        atol: tol * 1e-4,
        rtol: tol,
    };
    let mut h = h0;
    let mut status = "ok".to_string();
    while sess.state().t < t_end {
        let hh = h.min(t_end - sess.state().t);
        match sess.try_step(hh, &tols) {
            Ok(Decision::Accepted { next_ratio, .. })
            | Ok(Decision::Rejected { next_ratio, .. }) => h = hh * next_ratio,
            Err(e) => {
                status = format!("t={:.4e}: {e:?}", sess.state().t);
                break;
            }
        }
    }
    Run {
        y: sess.state().y[5].clone(),
        status,
        startup: sw,
        steps: sess.counters(),
        seconds: clock.elapsed().as_secs_f64(),
    }
}

```

## Executed bounded probes in this unit

FOCUSED_r2_preview_sphere_regression completed in measurement profile: exit0,14.733049410s. This is one full named suite over its four grid/tolerance cases and banded/sparse consumers, not a completed normal full gate.

The existing c7_single_arm_process_metrics at n25 completed for dense (solver0.008735585s/process0.015598780s), mf_independent_seq (solver0.302279250s/process0.314048233s), mf_block (solver0.029959928s/process0.031654345s). Each reported status ok,271accepted,0rejected. These small-arm probes do not identify which large c5 arm caused the historical timeout or complete its324integrations.

The broad spatial_adjoint_contracts run timed out after300.002s, exit-15. Four affected exact selectors subsequently passed. The full broad coverage remains incomplete. The complete175,918,504byte stdout is losslessly retained through native/LOSSLESS_LOG_BUNDLE.json.
