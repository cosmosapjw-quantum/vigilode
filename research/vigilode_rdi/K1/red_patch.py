from pathlib import Path
p=Path('crates/rodas5p-integrators/src/current_w_projection.rs')
s=p.read_text();needle='    pub(crate) fn candidate(&self) -> &[f64] {'
assert s.count(needle)==1
stub='''    /// K1 attempt-local rebase seam (RED fixture: reset is baseline behavior).
    pub(crate) fn rebase_shift(
        &mut self, _w: &dyn LinearOperator, _ratio: Option<f64>,
        _retain: usize, _max_amp: f64, _ctr: &mut WorkCounters,
    ) -> CoreResult<usize> {
        self.reset();
        Ok(0)
    }
'''
s=s.replace(needle,stub+needle)
needle='    #[test]\n    fn insert_known_image_guarded_rejects_amplified_vector_and_preserves_span()'
assert s.count(needle)==1
tests='''    #[test]
    fn k1_rebase_uses_current_image_and_retains_physical_span() {
        // J = [[-2,3],[0,-1]], W_old=I-.25J, W_new=I-.5J.
        let mut w = DenseMatrix::zeros(2,2);
        w[(0,0)]=2.; w[(0,1)]=-1.5; w[(1,1)]=1.5;
        let op = DenseOperator::new(w).unwrap();
        for ratio in [None, Some(2.)] {
            let mut p=CurrentWProjection::new(2,8,1.);
            let mut c=WorkCounters::default();
            assert!(p.insert_known_image_guarded(&[1.,0.], &[1.5,0.],500.,&mut c));
            assert!(p.insert_known_image_guarded(&[0.,1.], &[-0.75,1.25],500.,&mut c));
            assert_eq!(p.rebase_shift(&op,ratio,4,500.,&mut c).unwrap(),2);
            assert_eq!(c.recycle_refresh_matvecs,if ratio.is_none(){2}else{0});
            let r=p.project_with_guard(&op,&[2.,-3.],1e-12,0.2,&mut c).unwrap();
            assert!(matches!(r,G3ProjectionOutcome::ExactExit{..}));
            // independent analytic inverse of W_new
            assert!((p.candidate()[0]+0.5).abs()<1e-12);
            assert!((p.candidate()[1]+2.).abs()<1e-12);
        }
    }

    #[test]
    fn k1_rebase_rank_breakdown_is_not_an_exact_exit() {
        let mut p=CurrentWProjection::new(2,8,1.);
        let mut c=WorkCounters::default();
        assert!(p.insert_known_image_guarded(&[1.,0.], &[1.,0.],500.,&mut c));
        let mut w=DenseMatrix::zeros(2,2); w[(1,1)]=1.;
        let op=DenseOperator::new(w).unwrap();
        assert_eq!(p.rebase_shift(&op,None,4,500.,&mut c).unwrap(),0);
        assert_eq!(c.recycle_refresh_matvecs,1);
        assert_eq!(p.project_with_guard(&op,&[1.,0.],1e-12,0.2,&mut c).unwrap(),G3ProjectionOutcome::Skipped);
    }

'''
s=s.replace(needle,tests+needle);p.write_text(s)
