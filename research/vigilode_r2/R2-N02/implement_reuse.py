from pathlib import Path
def edit(path,f):
 p=Path(path);s=p.read_text();p.write_text(f(s))
def once(s,a,b):
 assert s.count(a)==1,(a,s.count(a));return s.replace(a,b,1)
def nonnormal(s):
 s=once(s,'''    let mut l = vec![vec![Interval::point(0.0)?; n]; n];
    for k in 0..n {''','''    let mut l = vec![vec![Interval::point(0.0)?; n]; n];
    interval_cholesky_feasible_into(mu, s, &mut l)
}
#[allow(clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)]
fn interval_cholesky_feasible_into<S,L>(mu:f64,s:&[S],l:&mut[L])->CoreResult<bool>
where S:std::ops::Index<usize,Output=Interval>, L:std::ops::IndexMut<usize,Output=Interval>{
    let n=s.len();
    for k in 0..n {''')
 s=once(s,'''    let n = m.len();
    let mut a = m.to_vec();
    for _ in 0..100 {''','''    let mut a = m.to_vec();
    jacobi_max_eigenvalue_inplace(&mut a)
}
#[allow(clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)]
fn jacobi_max_eigenvalue_inplace<R:std::ops::IndexMut<usize,Output=f64>>(a:&mut[R])->f64{
    let n=a.len();
    for _ in 0..100 {''')
 a=s.index('pub fn symmetric_part_upper(');b=s.index('\n/// The stepped certificate',a)
 fixed=s[a:b].replace('pub fn symmetric_part_upper(b: &[Vec<Interval>])','pub(crate) fn symmetric_part_upper_fixed(b: &[[Interval;8]])',1)
 fixed=once(fixed,'    let n = b.len();','    let n = b.len();\n    if n==0||n>8{return Err(invalid("fixed symmetric part dimension"));}')
 fixed=once(fixed,'    let mut s = vec![vec![Interval::point(0.0)?; n]; n];','    let mut storage=[[Interval::point(0.0)?;8];8];\n    let s=&mut storage[..n];')
 fixed=once(fixed,'''    let mid: Vec<Vec<f64>> = s
        .iter()
        .map(|row| row.iter().map(|x| 0.5 * x.lo + 0.5 * x.hi).collect())
        .collect();
    let estimate = jacobi_max_eigenvalue(&mid);''','''    let mut mid=[[0.;8];8];
    for i in 0..n{for j in 0..n{mid[i][j]=0.5*s[i][j].lo+0.5*s[i][j].hi;}}
    let estimate=jacobi_max_eigenvalue_inplace(&mut mid[..n]);
    let mut l=[[Interval::point(0.0)?;8];8];''')
 fixed=once(fixed,'interval_cholesky_feasible(mu, &s)?','interval_cholesky_feasible_into(mu, s, &mut l[..n])?')
 return s[:b]+'\n/// Fixed-capacity equivalent of the same search for the admitted small shifted target.\n#[allow(clippy::needless_range_loop, clippy::neg_cmp_op_on_partial_ord)]\n'+fixed+s[b:]
edit('crates/rodas5p-core/src/nonnormal_certificate.rs',nonnormal)
def residual(s):
 s=once(s,'nonnormal_certificate::symmetric_part_upper,','nonnormal_certificate::{symmetric_part_upper,symmetric_part_upper_fixed},')
 s=once(s,'fn setup_shifted_2x2(\n    jacobian: &[Vec<f64>],','fn setup_shifted_2x2(\n    jacobian: &[impl std::ops::Index<usize,Output=f64>],')
 a=s.index('fn setup_lognorm(');b=s.index('\nfn validate_block_partition',a);old=s[a:b]
 x=old.index('    let mut flops');y=old.index('    Ok((\n        LognormPrecomputed')
 body=old[x:y]
 body=once(body,'    let mut interval_j = vec![vec![Interval { lo: 0.0, hi: 0.0 }; n]; n];\n','')
 body=once(body,'    let mut b = vec![vec![Interval { lo: 0.0, hi: 0.0 }; n]; n];\n','')
 body=once(body,'symmetric_part_upper(&b)','upper(b)')
 helper='''fn setup_lognorm_fields<J,I,B>(
    jacobian:&[J], h:f64,gamma:f64,scales:&[f64],uncertainty:AssemblyUncertainty,
    interval_j:&mut[I],b:&mut[B],upper:impl FnOnce(&[B])->CoreResult<(f64,&'static str)>
)->Result<(f64,&'static str,f64,f64,u64),WitnessRejection>
where J:std::ops::Index<usize,Output=f64>,I:std::ops::IndexMut<usize,Output=Interval>,B:std::ops::IndexMut<usize,Output=Interval>{
'''+body+'''    Ok((mu_up,mu_source,denom_down,sqrt_n_down,flops))
}
'''
 wrap=old[:x]+'''    let n=jacobian.len();
    let mut interval_j=vec![vec![Interval{lo:0.,hi:0.};n];n];
    let mut b=vec![vec![Interval{lo:0.,hi:0.};n];n];
    let (mu_up,mu_source,denom_down,sqrt_n_down,flops)=setup_lognorm_fields(
        jacobian,h,gamma,scales,uncertainty,&mut interval_j,&mut b,symmetric_part_upper)?;
    Ok((LognormPrecomputed{mu_up,mu_source,denom_down,sqrt_n_down,interval_j},flops))
}
'''
 s=s[:a]+wrap+'\n'+helper+s[b:]
 insert='''
/// R2-N02 exact shifted-target storage. Fixed dimension, dense or singleton
/// isolated blocks. Reuses allocation, not numerical inverse/gain. The only
/// witness accessor is a successful exclusive refresh; no Deserialize/Clone.
/// Old owned authority tokens pin their allocation and force refusal.
#[derive(Debug)]
pub struct ShiftedWitnessWorkspace{
    witness:ResidualGainWitness,
    isolated:bool,
}
impl ShiftedWitnessWorkspace{
    pub fn new(n:usize,isolated:bool)->Result<Self,WitnessRejection>{
        if n==0||n>8{return Err(WitnessRejection::TargetMismatch);}
        let metric=FrozenMetric::new(&[1.;8][..n])?;
        let j=vec![vec![0.;n];n];
        let structure=if isolated{DeclaredStructure::IsolatedBlocks((0..n).map(|i|(i,i+1)).collect())}else{DeclaredStructure::Dense};
        let target=LinearTargetId::shifted(&j,0.,1.,metric,None,AssemblyUncertainty::Exact,structure)?;
        Ok(Self{witness:ResidualGainWitness::new(target)?,isolated})
    }
    /// Rebuild every numerical witness field from current represented entries.
    /// On failure no new authority is returned; previous descriptor unchanged.
    pub fn refresh(&mut self,j:&[[f64;8]],h:f64,gamma:f64,metric:FrozenMetric,epoch:Option<u64>)
        ->Result<&ResidualGainWitness,WitnessRejection>{
        use WitnessRejection as E;
        crate::directed::check_binary64_environment().map_err(|_|E::ArithmeticOverflow)?;
        let n=self.witness.target.dim();
        if j.len()!=n||metric.len()!=n{return Err(E::TargetMismatch);}
        if !h.is_finite()||!gamma.is_finite()||j.iter().any(|r|r[..n].iter().any(|x|!x.is_finite())){return Err(E::NonfiniteMatrix);}
        if h<0.||gamma<0.{return Err(E::NegativeShift);}
        if self.isolated&&(0..n).any(|i|(0..n).any(|k|k!=i&&j[i][k]!=0.)){return Err(E::OffBlockCoupling);}
        // Never clone-on-write. No mutation before all arithmetic succeeds.
        let d=Arc::get_mut(&mut self.witness.target.operator).ok_or(E::TargetMismatch)?;
        let mut inv=None;let mut det=None;let mut flops=0;
        let mut tmp=[[Interval{lo:0.,hi:0.};8];8];
        let mut log=None;
        if !self.isolated{
            if n==2{
                let (i,t,f)=setup_shifted_2x2(j,h,gamma,AssemblyUncertainty::Exact)?;
                inv=Some(i);det=Some(t);flops=f;
            }else{
                let mut b=[[Interval{lo:0.,hi:0.};8];8];
                let (mu,source,denom,sqrt_n,f)=setup_lognorm_fields(j,h,gamma,metric.scales(),AssemblyUncertainty::Exact,
                    &mut tmp[..n],&mut b[..n],symmetric_part_upper_fixed)?;
                log=Some((mu,source,denom,sqrt_n));flops=f;
            }
        }
        let mut flat=[0.;66];for i in 0..n{flat[i*n..(i+1)*n].copy_from_slice(&j[i][..n]);}
        flat[n*n]=h;flat[n*n+1]=gamma;
        let digest=sha256_f64_slice_bytes(&flat[..n*n+2]);
        if let OperatorKind::Shifted{jacobian,h:th,gamma:tg}=&mut d.operator_kind{
            for i in 0..n{jacobian[i].copy_from_slice(&j[i][..n]);}
            *th=h;*tg=gamma;
        }else{unreachable!("workspace shifted constructor")}
        d.operator_digest=digest;d.model_epoch=epoch;
        self.witness.target.metric=metric;
        self.witness.setup_flops=flops;self.witness.inverse_2x2=inv;self.witness.determinant_2x2=det;
        self.witness.scaled_residual_gain_inf_upper=None;
        if let Some((mu,source,denom,sqrt_n))=log{
            let l=self.witness.lognorm_precomputed.as_mut().expect("dense workspace lognorm");
            l.mu_up=mu;l.mu_source=source;l.denom_down=denom;l.sqrt_n_down=sqrt_n;
            for i in 0..n{l.interval_j[i].copy_from_slice(&tmp[i][..n]);}
        }
        Ok(&self.witness)
    }
}
'''
 pos=s.index('\nfn setup_shifted_2x2(')
 return s[:pos]+insert+s[pos:]
edit('crates/rodas5p-core/src/residual_gain.rs',residual)
def norms(s):
 a=s.index('pub fn error_scale(');b=s.index('\n/// Weighted RMS',a);old=s[a:b]
 i=old.index('    if y0.len()');j=old.index('    let mut out = Vec::with_capacity');k=old.index('    for i in 0..y0.len()');l=old.index('    Ok(out)')
 validate=old[i:j];loop=old[k:l].replace('        out.push(s);','        out[i] = s;')
 new=old[:i]+'''    validate_scale_inputs(y0,y1,atol,rtol)?;
    let mut out=vec![0.;y0.len()];
    fill_scale(y0,y1,atol,rtol,&mut out)?;
    Ok(out)
}
/// Same represented scale, caller-provided exact length storage. Output may
/// be partially written on arithmetic overflow; no result then carries authority.
pub fn error_scale_into(y0:&[f64],y1:&[f64],atol:&[f64],rtol:f64,out:&mut[f64])->CoreResult<()> {
    if out.len()!=y0.len(){return Err(CoreError::Dimension("error-scale shape mismatch".into()));}
    validate_scale_inputs(y0,y1,atol,rtol)?;
    fill_scale(y0,y1,atol,rtol,out)
}
fn validate_scale_inputs(y0:&[f64],y1:&[f64],atol:&[f64],rtol:f64)->CoreResult<()>{
'''+validate+'''    Ok(())
}
fn fill_scale(y0:&[f64],y1:&[f64],atol:&[f64],rtol:f64,out:&mut[f64])->CoreResult<()>{
'''+loop+'''    Ok(())
}
'''
 return s[:a]+new+s[b:]
edit('crates/rodas5p-core/src/norms.rs',norms)
edit('crates/rodas5p-core/src/lib.rs',lambda s:once(s,'pub use norms::{error_scale,','pub use norms::{error_scale, error_scale_into,'))
def guard(s):
 s=once(s,'    error_scale, step_error_wrms,','    error_scale, error_scale_into, step_error_wrms,')
 a=s.index('pub fn evaluate_boxes(');b=s.index('    ar(check_binary64_environment())?;',a);sig=s[a:b]
 args='y0,observed_y,observed_e,report_accepted,atol,rtol,exact_y,exact_e,machine_y,machine_e'
 inner=sig.replace('pub fn evaluate_boxes(','fn evaluate_boxes_impl(',1).replace(') -> G<GuardResult> {','    reuse_scale:bool,\n) -> G<GuardResult> {',1)
 s=s[:a]+sig+'    evaluate_boxes_impl('+args+',false)\n}\n'+inner+s[b:]
 s=once(s,'    let sh = error_scale(y0, observed_y, atol, rtol).map_err(|_| GuardError::InvalidInput)?;\n    let eh = ar(step_error_wrms(observed_e, &sh))?;',
 '''    let mut stack=[0.;8];let owned;
    let sh:&[f64]=if reuse_scale {
        error_scale_into(y0,observed_y,atol,rtol,&mut stack[..n]).map_err(|_|GuardError::InvalidInput)?;
        &stack[..n]
    }else{
        owned=error_scale(y0,observed_y,atol,rtol).map_err(|_|GuardError::InvalidInput)?;
        &owned
    };
    let eh = ar(step_error_wrms(observed_e, sh))?;''')
 a=s.index("pub fn certify<'g");b=s.index('    ar(check_binary64_environment())?;',a);sig=s[a:b]
 inner=sig.replace("pub fn certify<'g","fn certify_impl<'g",1).replace(") -> G<BoundGuard<'g, 'p, 'a, 'b>> {","    reuse_scale:bool,\n) -> G<BoundGuard<'g, 'p, 'a, 'b>> {",1)
 s=s[:a]+sig+'    certify_impl(enclosure,current,report,atol,rtol,false)\n}\n/// Same N04 proof with fixed-capacity scale scratch.\n'+sig.replace("pub fn certify<'g","pub fn certify_reusing_scale<'g",1)+'    certify_impl(enclosure,current,report,atol,rtol,true)\n}\n'+inner+s[b:]
 s=once(s,'    let out = evaluate_boxes(\n        ctx.y0(),','    let out = evaluate_boxes_impl(\n        ctx.y0(),')
 s=once(s,'        &me[..n],\n    )?;', '        &me[..n],\n        reuse_scale,\n    )?;')
 return s
edit('crates/rodas5p-integrators/src/frg_guard.rs',guard)
def budget(s):
 s=once(s,'AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness,','AssemblyUncertainty, DeclaredStructure, FrozenMetric, LinearTargetId, ResidualGainWitness, ShiftedWitnessWorkspace,')
 s=once(s,'pub struct BudgetWorkspace {','''struct ReusableTargets{
    dense:ShiftedWitnessWorkspace,
    diagonal:ShiftedWitnessWorkspace,
    matrix:DenseMatrix,
}
pub struct BudgetWorkspace {''')
 s=once(s,'    report: StepResult,\n}', '    report: StepResult,\n    reuse:Option<ReusableTargets>,\n}')
 s=once(s,'''    /// Temporary red scaffold: still uses legacy allocating path.
    pub fn new_reusing(n:usize)->CoreResult<Self>{Self::new(n)}''','''    /// R2-N02 opt-in, fixed dimension. Preallocate both structural slots so
    /// the same workspace may switch between admitted models of equal dimension.
    pub fn new_reusing(n:usize)->CoreResult<Self>{
        let mut w=Self::new(n)?;
        let make=|isolated|ShiftedWitnessWorkspace::new(n,isolated).map_err(|_|CoreError::InvalidInput("FRG reusable target setup".into()));
        w.reuse=Some(ReusableTargets{dense:make(false)?,diagonal:make(true)?,matrix:DenseMatrix::zeros(n,n)});
        Ok(w)
    }''')
 s=once(s,'            report,\n        })','            report,\n            reuse:None,\n        })')
 a=s.index('        let rows = (0..n).map',s.index('    fn certified_candidate('));b=s.index('        let problem = analytic(',a)
 new='''        let reuse=self.reuse.is_some();
        let dense_route=(5..=8).contains(&p.index);
        bw.target_setups+=1;
        let old_witness;let old_dense;
        let (witness,dense)=if let Some(storage)=self.reuse.as_mut(){
            let slot=if dense_route{&mut storage.dense}else{&mut storage.diagonal};
            let witness=slot.refresh(&j[..n],h,c.gamma,metric,None).map_err(witness_reason)?;
            for i in 0..n{storage.matrix.as_mut_slice()[i*n..(i+1)*n].copy_from_slice(&j[i][..n]);}
            (witness,&storage.matrix)
        }else{
            let rows=(0..n).map(|i|j[i][..n].to_vec()).collect::<Vec<_>>();
            let structure=if dense_route{DeclaredStructure::Dense}else{DeclaredStructure::IsolatedBlocks((0..n).map(|i|(i,i+1)).collect())};
            let target=LinearTargetId::shifted(&rows,h,c.gamma,metric,None,AssemblyUncertainty::Exact,structure).map_err(|_|Reason::Witness)?;
            old_witness=ResidualGainWitness::new(target).map_err(witness_reason)?;
            old_dense=DenseMatrix::new(n,n,rows.iter().flatten().copied().collect()).map_err(|_|Reason::Witness)?;
            (&old_witness,&old_dense)
        };
        bw.target_setup_flops+=witness.setup_flops();
        let ctx=bind(p,c,witness.target(),&metric,t,y,h,attempt)?;
'''
 s=s[:a]+new+s[b:]
 s=once(s,'let problem = analytic(p, &ctx, &dense, j[0][0])?;','let problem = analytic(p, &ctx, dense, j[0][0])?;')
 s=once(s,'let pred = enclose(&problem, &ctx, &zero, &witness, bw)?;','let pred = enclose(&problem, &ctx, &zero, witness, bw)?;')
 s=once(s,'let e = enclose(&problem, &ctx, &actual, &witness, bw)?;','let e = enclose(&problem, &ctx, &actual, witness, bw)?;')
 s=once(s,'''            let g = frg_guard::certify(&e, &ctx, &self.report, tol * 1e-3, tol)
                .map_err(|_| Reason::Guard)?;''','''            let g = if reuse {frg_guard::certify_reusing_scale(&e,&ctx,&self.report,tol*1e-3,tol)}
                else {frg_guard::certify(&e,&ctx,&self.report,tol*1e-3,tol)}.map_err(|_|Reason::Guard)?;''')
 return s
edit('crates/rodas5p-integrators/src/frg_inner_budget.rs',budget)
