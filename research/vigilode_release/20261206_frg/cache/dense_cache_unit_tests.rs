
#[cfg(test)]
mod dense_cache_regressions {
    use super::*;
    use rodas5p_integrators::evo_wave02::ShiftedStructureBandLinear;
    use rodas5p_integrators::SparseLinearPart;
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

    const TEST_H: f64 = 1.0 / 32.0;

    fn problems(fail_midpoint: Arc<AtomicBool>) -> (ImexSplitProblem, OdeProblem, SparseLinearPart) {
        let fail_split = fail_midpoint.clone();
        let split = ImexSplitProblem::new("dense-cache-unit", 4, true, Arc::new(
            move |t: f64, y: &[f64], out: &mut [f64]| {
                if fail_split.load(Ordering::Relaxed) && t.to_bits() == (0.5*TEST_H).to_bits() {
                    return Err(CoreError::FatalCallback("midpoint after cache build".into()));
                }
                for (o,&v) in out.iter_mut().zip(y) {*o=-0.1*v*v;}
                Ok(())
            },
        )).unwrap().with_nonlinear_jvp(Arc::new(
            |_:f64,y:&[f64],v:&[f64],out:&mut[f64]| {
                for ((o,&yi),&vi) in out.iter_mut().zip(y).zip(v) {*o=-0.2*yi*vi;}
                Ok(())
            },
        ));
        let full=OdeProblem::new("dense-cache-unit",4,Arc::new(
            move |t:f64,y:&[f64],out:&mut[f64]| {
                if fail_midpoint.load(Ordering::Relaxed) && t.to_bits()==(0.5*TEST_H).to_bits() {
                    return Err(CoreError::FatalCallback("midpoint after cache build".into()));
                }
                for (i,(o,&v)) in out.iter_mut().zip(y).enumerate() {*o=-(4.0+i as f64)*v-0.1*v*v;}
                Ok(())
            }),None,None,Some(Arc::new(
                |_:f64,y:&[f64],v:&[f64],out:&mut[f64]| {
                    for (i,((o,&yi),&vi)) in out.iter_mut().zip(y).zip(v).enumerate() {
                        *o=(-(4.0+i as f64)-0.2*yi)*vi;
                    }
                    Ok(())
                })),None,true,None,None).unwrap();
        let linear=SparseLinearPart::new(4,4,vec![0,1,2,3,4],vec![0,1,2,3],vec![-4.0,-5.0,-6.0,-7.0]).unwrap();
        (split,full,linear)
    }

    fn config(h:f64, adaptive:bool)->AdaptiveStepConfig {
        AdaptiveStepConfig {rtol:if adaptive{1e-9}else{1.0},atol:if adaptive{1e-12}else{1.0},
            initial_step:h,min_step:if adaptive{1e-10}else{h},max_step:h,max_attempts:2000,
            ..AdaptiveStepConfig::default()}
    }

    fn queries(m:usize,h:f64)->Vec<f64> {
        (0..=m+1).map(|i|h*i as f64/(m+1) as f64).collect()
    }

    fn assert_bits(left:&[f64],right:&[f64]) {
        assert_eq!(left.iter().map(|x|x.to_bits()).collect::<Vec<_>>(),right.iter().map(|x|x.to_bits()).collect::<Vec<_>>());
    }

    #[test]
    fn c2_completed_cache_matches_reference_and_m0_stays_lazy_across_reuse() {
        let (split,_,linear)=problems(Arc::new(AtomicBool::new(false)));
        for lifted in [false,true] {
            let mut cfg=ComposedResidualQuinticConfig::candidate_w6_c2();cfg.enable_quintic_lift=lifted;
            let mut cached=ComposedResidualQuinticWorkspace::new(4,cfg.clone()).unwrap();
            let mut reference=ComposedResidualQuinticWorkspace::new(4,cfg).unwrap();
            reference.dense_rows_reference=true;
            let mut backend=ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
            let mut backend_ref=ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
            for (epoch,m) in [16,0,1,16].into_iter().enumerate() {
                let initial=[1.0+0.1*epoch as f64,1.2,0.7,0.4];
                let times=queries(m,TEST_H);let before=cached.dense_rows_builds;
                let (a,sa)=cached.integrate_sampled_observed(&split,&mut backend,None,(0.0,TEST_H),&initial,&times,&config(TEST_H,false)).unwrap();
                let (b,sb)=reference.integrate_sampled_observed(&split,&mut backend_ref,None,(0.0,TEST_H),&initial,&times,&config(TEST_H,false)).unwrap();
                assert!(a.partial.is_none() && b.partial.is_none());
                assert_eq!(a.stats.accepted_steps,1);
                assert_bits(&a.final_state,&b.final_state);
                assert_eq!(sa.len(),sb.len());
                for (x,y) in sa.iter().zip(&sb) {assert_bits(x,y);}
                assert_eq!(format!("{:?}",a.counters),format!("{:?}",b.counters));
                assert_eq!(format!("{:?}",a.stats),format!("{:?}",b.stats));
                assert_eq!(cached.dense_rows_builds-before,usize::from(m>0));
                assert_eq!(a.stats.lazy_interior_lift_steps,usize::from(lifted && m>0));
                if m>0 {for q in 0..4 {assert_bits(&cached.dense_rows[q],&cached.compute_dense_rows_k(q));}}
            }
        }
    }

    #[test]
    fn c3_completed_cache_matches_reference_after_real_suffix_replay() {
        let (_,full,_)=problems(Arc::new(AtomicBool::new(false)));
        for lifted in [false,true] {
            let mut cfg=ComposedJvpDiscreteQuinticConfig::candidate_w6_c3();cfg.enable_quintic_lift=lifted;
            let mut cached=ComposedJvpDiscreteQuinticWorkspace::new(4,cfg.clone()).unwrap();
            let mut reference=ComposedJvpDiscreteQuinticWorkspace::new(4,cfg).unwrap();
            reference.dense_rows_reference=true;
            for (epoch,m) in [16,0,1,16].into_iter().enumerate() {
                // This private test hook forces the existing real causal suffix-replay code,
                // even when its diagnostic threshold would already accept this easy model.
                cached.force_dense_cache_replay_once=true;
                reference.force_dense_cache_replay_once=true;
                let initial=[1.0+0.1*epoch as f64,1.2,0.7,0.4];
                let times=queries(m,TEST_H);let before=cached.dense_rows_builds;
                let (a,sa)=cached.integrate_sampled_observed(&full,(0.0,TEST_H),&initial,&times,&config(TEST_H,false)).unwrap();
                let (b,sb)=reference.integrate_sampled_observed(&full,(0.0,TEST_H),&initial,&times,&config(TEST_H,false)).unwrap();
                assert!(a.partial.is_none() && b.partial.is_none());
                assert_eq!(a.stats.accepted_steps,1);
                assert_eq!(a.stats.dual_fallback_triggers,1);
                assert!(a.stats.stage_solves>8);
                assert_eq!(cached.dense_rows_builds-before,1);
                assert_bits(&a.final_state,&b.final_state);
                assert_eq!(sa.len(),sb.len());
                for (x,y) in sa.iter().zip(&sb) {assert_bits(x,y);}
                assert_eq!(format!("{:?}",a.counters),format!("{:?}",b.counters));
                assert_eq!(format!("{:?}",a.stats),format!("{:?}",b.stats));
                for q in 0..4 {assert_bits(&cached.dense_rows[q],&cached.compute_dense_rows_u(q));}
            }
        }
    }

    #[test]
    fn dense_cache_matches_reference_through_rejected_attempts() {
        let (split,full,linear)=problems(Arc::new(AtomicBool::new(false)));
        let initial=[1.0,1.2,0.7,0.4];let h=0.5;let times=queries(16,h);
        let mut c2=ComposedResidualQuinticWorkspace::new(4,ComposedResidualQuinticConfig::candidate_w6_c2()).unwrap();
        let mut r2=ComposedResidualQuinticWorkspace::new(4,ComposedResidualQuinticConfig::candidate_w6_c2()).unwrap();r2.dense_rows_reference=true;
        let mut l2=ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
        let mut lr2=ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
        let (a,sa)=c2.integrate_sampled_observed(&split,&mut l2,None,(0.0,h),&initial,&times,&config(h,true)).unwrap();
        let (b,sb)=r2.integrate_sampled_observed(&split,&mut lr2,None,(0.0,h),&initial,&times,&config(h,true)).unwrap();
        assert!(a.partial.is_none() && b.partial.is_none());assert!(a.stats.rejected_steps>0);
        assert_bits(&a.final_state,&b.final_state);assert_eq!(sa.len(),sb.len());for (x,y) in sa.iter().zip(&sb){assert_bits(x,y);}
        assert_eq!(format!("{:?}",a.stats),format!("{:?}",b.stats));
        assert_eq!(format!("{:?}",a.counters),format!("{:?}",b.counters));
        let mut c3=ComposedJvpDiscreteQuinticWorkspace::new(4,ComposedJvpDiscreteQuinticConfig::candidate_w6_c3()).unwrap();
        let mut r3=ComposedJvpDiscreteQuinticWorkspace::new(4,ComposedJvpDiscreteQuinticConfig::candidate_w6_c3()).unwrap();r3.dense_rows_reference=true;
        let (a,sa)=c3.integrate_sampled_observed(&full,(0.0,h),&initial,&times,&config(h,true)).unwrap();
        let (b,sb)=r3.integrate_sampled_observed(&full,(0.0,h),&initial,&times,&config(h,true)).unwrap();
        assert!(a.partial.is_none() && b.partial.is_none());assert!(a.stats.rejected_steps>0);
        assert_bits(&a.final_state,&b.final_state);assert_eq!(sa.len(),sb.len());for (x,y) in sa.iter().zip(&sb){assert_bits(x,y);}
        assert_eq!(format!("{:?}",a.stats),format!("{:?}",b.stats));
        assert_eq!(format!("{:?}",a.counters),format!("{:?}",b.counters));
    }

    #[test]
    fn dense_cache_midpoint_failure_preserves_outputs_and_next_call_rebuilds() {
        let fail=Arc::new(AtomicBool::new(true));
        let (split,full,linear)=problems(fail.clone());
        let initial=[1.0,1.2,0.7,0.4];let times=queries(3,TEST_H);
        let mut output=vec![vec![42.0;4];times.len()];let mut final_state=vec![42.0;4];
        let mut c2=ComposedResidualQuinticWorkspace::new(4,ComposedResidualQuinticConfig::candidate_w6_c2()).unwrap();
        let mut backend=ShiftedStructureBandLinear::from_sparse_tridiagonal(&linear).unwrap();
        let (_,_,stats,partial,_)=c2.integrate_sampled_into(&split,&mut backend,None,(0.0,TEST_H),&initial,&times,&config(TEST_H,false),&mut output,&mut final_state).unwrap();
        assert!(partial.is_some());assert_eq!(stats.accepted_steps,0);assert_eq!(c2.dense_rows_builds,1);
        assert_bits(&output[0],&initial);assert!(output[1..].iter().flatten().all(|&v|v==42.0));
        assert_bits(&final_state,&initial);
        fail.store(false,Ordering::Relaxed);
        let (a,_)=c2.integrate_sampled_observed(&split,&mut backend,None,(0.0,TEST_H),&initial,&times,&config(TEST_H,false)).unwrap();
        assert!(a.partial.is_none());assert_eq!(c2.dense_rows_builds,2);
        fail.store(true,Ordering::Relaxed);output.iter_mut().for_each(|row|row.fill(42.0));
        let mut c3=ComposedJvpDiscreteQuinticWorkspace::new(4,ComposedJvpDiscreteQuinticConfig::candidate_w6_c3()).unwrap();
        let (_,_,stats,partial,_)=c3.integrate_sampled_into(&full,(0.0,TEST_H),&initial,&times,&config(TEST_H,false),&mut output,&mut final_state).unwrap();
        assert!(partial.is_some());assert_eq!(stats.accepted_steps,0);assert_eq!(c3.dense_rows_builds,1);
        assert_bits(&output[0],&initial);assert!(output[1..].iter().flatten().all(|&v|v==42.0));
        assert_bits(&final_state,&initial);
        fail.store(false,Ordering::Relaxed);
        let (a,_)=c3.integrate_sampled_observed(&full,(0.0,TEST_H),&initial,&times,&config(TEST_H,false)).unwrap();
        assert!(a.partial.is_none());assert_eq!(c3.dense_rows_builds,2);
    }
}
