#[path = "vr4c_support/screen.rs"]
mod screen;
#[cfg(test)]
mod tests {
    use super::*;
    use rodas5p_integrators::{
        AdaptiveStepConfig, FastArenaPlan, FastDenseCapture, FastFlatOutputArena, OdeProblem,
        OutputSchedule, ReusableFastClientWorkspace,
        stage_clients::krylov::{
            KrylovPreconditioner, KrylovStageClient, PerStageGmresOptions, StageStoppingRule,
        },
    };
    use std::sync::Arc;
    use vigilode::spatial::{DiffusionGrid, SpatialRows};
    #[test]
    fn sufficient_raw_bound_skips_moments_on_actual_packet() {
        let g = DiffusionGrid::periodic_box([4, 4], [4., 4.], [0.125, 0.25]).unwrap();
        let a = g.clone();
        let b = g.clone();
        let p = OdeProblem::new(
            "screen test",
            16,
            Arc::new(move |_, y, o| {
                a.apply(y, o, SpatialRows::Serial)
                    .map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))
            }),
            None,
            None,
            Some(Arc::new(move |_, _, v, o| {
                b.apply(v, o, SpatialRows::Serial)
                    .map_err(|e| rodas5p_core::CoreError::InvalidInput(e.to_string()))
            })),
            None,
            true,
            None,
            None,
        )
        .unwrap();
        let client = KrylovStageClient::per_stage(
            16,
            StageStoppingRule::protected_production().unwrap(),
            PerStageGmresOptions::baseline(),
            KrylovPreconditioner::None,
        )
        .unwrap();
        let mut ws = ReusableFastClientWorkspace::new(Box::new(client)).unwrap();
        let mut arena = FastFlatOutputArena::new(16, 2).unwrap();
        let mut capture = FastDenseCapture::new(16, 32).unwrap();
        let t = 0.03125;
        let schedule = OutputSchedule::new(vec![0., t]).unwrap();
        let y = (0..16)
            .map(|i| [1., 0., -1., 0.][i % 4])
            .collect::<Vec<_>>();
        let cfg = AdaptiveStepConfig {
            rtol: 1e-5,
            atol: 1e-8,
            initial_step: t,
            ..Default::default()
        };
        let r = ws
            .solve_flat_dense_into(
                &p,
                (0., t),
                &y,
                &cfg,
                &schedule,
                &[1e-8; 16],
                FastArenaPlan::Legacy,
                &mut arena,
                &mut capture,
            )
            .unwrap();
        assert!(r.receipt.success);
        let mut g = screen::Guard::new(&g).unwrap();
        let s = capture.segments();
        let q = g.bound(s, 0, 3, Some(1.)).unwrap();
        let e = g.bound(s, 0, 3, None).unwrap();
        assert_eq!(q.evaluated, 0);
        assert_eq!(q.best, e.raw);
        let q = g.bound(s, 0, 3, Some(0.)).unwrap();
        assert_eq!(q.best, e.best);
        assert_eq!(q.evaluated, 3);
    }
}
fn main() {}
