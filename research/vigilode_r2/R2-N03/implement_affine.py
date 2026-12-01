from pathlib import Path
def edit(p,f):
 p=Path(p);s=p.read_text();p.write_text(f(s))
def one(s,a,b):
 assert s.count(a)==1,(a,s.count(a));return s.replace(a,b,1)
# Target-only ownership: no manufactured witness and no lognorm setup that
# the bidiagonal proof never uses. Dense declaration, exact shifted identity.
def core(s):
 at=s.index('\nfn setup_shifted_2x2(')
 body='''
/// R2-N03 target-only exact shifted storage. No inverse or gain is implied.
/// Like ShiftedWitnessWorkspace, exclusively refresh or refuse; owned old
/// tokens prevent mutating their descriptor. No arbitrary proof injection.
#[derive(Debug)]
pub struct ShiftedTargetWorkspace {
    target: LinearTargetId,
}
impl ShiftedTargetWorkspace {
    pub fn new(n:usize)->Result<Self,WitnessRejection>{
        if n==0||n>8{return Err(WitnessRejection::TargetMismatch);}
        let metric=FrozenMetric::new(&[1.;8][..n])?;
        Ok(Self{target:LinearTargetId::shifted(&vec![vec![0.;n];n],0.,1.,metric,None,AssemblyUncertainty::Exact,DeclaredStructure::Dense)?})
    }
    pub fn refresh(&mut self,j:&[[f64;8]],h:f64,gamma:f64,metric:FrozenMetric,epoch:Option<u64>)
        ->Result<&LinearTargetId,WitnessRejection>{
        use WitnessRejection as E;
        let n=self.target.dim();
        if j.len()!=n||metric.len()!=n{return Err(E::TargetMismatch);}
        if !h.is_finite()||!gamma.is_finite()||j.iter().any(|r|r[..n].iter().any(|x|!x.is_finite())){return Err(E::NonfiniteMatrix);}
        if h<0.||gamma<0.{return Err(E::NegativeShift);}
        let d=Arc::get_mut(&mut self.target.operator).ok_or(E::TargetMismatch)?;
        let mut flat=[0.;66];
        for i in 0..n{flat[i*n..(i+1)*n].copy_from_slice(&j[i][..n]);}
        flat[n*n]=h;flat[n*n+1]=gamma;
        let digest=sha256_f64_slice_bytes(&flat[..n*n+2]);
        if let OperatorKind::Shifted{jacobian,h:th,gamma:tg}=&mut d.operator_kind{
            for i in 0..n{jacobian[i].copy_from_slice(&j[i][..n]);}
            *th=h;*tg=gamma;
        }else{unreachable!("target workspace shifted constructor")}
        d.operator_digest=digest;d.model_epoch=epoch;
        self.target.metric=metric;
        Ok(&self.target)
    }
}
'''
 return s[:at]+body+s[at:]
edit('crates/rodas5p-core/src/residual_gain.rs',core)
def enclosure(s):
 s=one(s,'    ShiftedNormTransport,\n}', '    ShiftedNormTransport,\n    /// Exact current upper-bidiagonal comparison bound, not VerifiedCorrection.\n    PreparedBidiagonal,\n}')
 s=one(s,'    pub shifted_gain_operations: u64,\n}', '''    pub shifted_gain_operations: u64,
    #[serde(skip_serializing_if = "zero_count")]
    pub prepared_interval_operations: u64,
}
fn zero_count(x:&u64)->bool{*x==0}''')
 at=s.index('\nfn scalar_target(')
 body='''
// R2-N03: fixed affine current-target proof, exact-real represented entries.
// No old candidate, witness, or zero-stage surrogate is accepted as evidence.
#[derive(Debug)]
pub struct AffinePrepared<'p,'a,'b>{
    problem:&'p AnalyticProblem<'a,'b>,
    hj_diag:[Interval;MAX_DIMENSION],
    hj_upper:[Interval;MAX_DIMENSION],
    d_diag:[Interval;MAX_DIMENSION],
    d_upper:[Interval;MAX_DIMENSION],
    base:[Interval;MAX_DIMENSION],
    mix:[[Interval;MAX_STAGES];MAX_STAGES],
    beta:[[f64;MAX_STAGES];MAX_STAGES],
    gains:[f64;MAX_STAGES],
}
fn checked_interval(r:Result<Interval,CoreError>)->Result<Interval,FailureReason>{
    let v=arithmetic(r)?;
    if v.lo.is_finite()&&v.hi.is_finite()&&v.lo<=v.hi{Ok(v)}else{Err(FailureReason::ArithmeticOverflow)}
}
fn pa(a:Interval,b:Interval,w:&mut EnclosureWork)->Result<Interval,FailureReason>{
    w.prepared_interval_operations+=1;checked_interval(a.add(b))
}
fn ps(a:Interval,b:Interval,w:&mut EnclosureWork)->Result<Interval,FailureReason>{
    w.prepared_interval_operations+=1;checked_interval(a.sub(b))
}
fn pm(a:Interval,b:Interval,w:&mut EnclosureWork)->Result<Interval,FailureReason>{
    w.prepared_interval_operations+=1;checked_interval(a.mul(b))
}
fn midpoint(x:Interval,ops:&mut u64)->f64{*ops+=3;0.5*x.lo+0.5*x.hi}
fn nonzero(x:Interval)->bool{x.lo!=0.||x.hi!=0.}
impl<'p,'a,'b> AffinePrepared<'p,'a,'b>{
    pub fn new(problem:&'p AnalyticProblem<'a,'b>,current:&AttemptContext<'_>,work:&mut EnclosureWork)->Result<Self,FailureReason>{
        let ctx=problem.context;
        ctx.validate_current(current).map_err(FailureReason::Context)?;
        check_binary64_environment().map_err(|_|FailureReason::ArithmeticEnvironment)?;
        problem.check_binding()?;
        if ctx.state_metric()!=ctx.equation_metric(){return Err(FailureReason::NormTransportUnavailable);}
        let Field::Affine{jacobian:j,offset:c}=problem.field else{return Err(FailureReason::TargetCouplingMismatch);};
        let OperatorKind::Shifted{jacobian:stored,..}=ctx.target().operator_kind() else{return Err(FailureReason::TargetCouplingMismatch);};
        // Exact structural gate: no approximate sparsity, no L!=J, no other mass.
        let n=ctx.dimension();let s=ctx.tableau().stages();
        if !matches!(ctx.target().declared_structure(),rodas5p_core::residual_gain::DeclaredStructure::Dense){
            return Err(FailureReason::TargetCouplingMismatch);
        }
        for i in 0..n{for k in 0..n{
            if j[i][k].to_bits()!=stored[i][k].to_bits()||
                (k!=i&&k!=i+1&&j[i][k]!=0.){return Err(FailureReason::TargetCouplingMismatch);}
        }}
        let mut p=Self{problem,hj_diag:[ZERO;MAX_DIMENSION],hj_upper:[ZERO;MAX_DIMENSION],d_diag:[ZERO;MAX_DIMENSION],
            d_upper:[ZERO;MAX_DIMENSION],base:[ZERO;MAX_DIMENSION],mix:[[ZERO;MAX_STAGES];MAX_STAGES],
            beta:[[0.;MAX_STAGES];MAX_STAGES],gains:[0.;MAX_STAGES]};
        let h=point(ctx.h())?;let gamma=point(ctx.tableau().gamma)?;
        let scales=ctx.state_metric().scales();let mut norm=0.0_f64;
        for i in 0..n{
            p.hj_diag[i]=pm(h,point(j[i][i])?,work)?;
            p.d_diag[i]=ps(point(1.)?,pm(gamma,p.hj_diag[i],work)?,work)?;
            if p.d_diag[i].contains_zero(){return Err(FailureReason::MissingInverseGain);}
            let mut base=pa(point(c[i])?,pm(point(j[i][i])?,point(ctx.y0()[i])?,work)?,work)?;
            let mut row=p.hj_diag[i].mag();
            if i+1<n&&j[i][i+1]!=0.{
                p.hj_upper[i]=pm(h,point(j[i][i+1])?,work)?;
                p.d_upper[i]=-pm(gamma,p.hj_upper[i],work)?;
                base=pa(base,pm(point(j[i][i+1])?,point(ctx.y0()[i+1])?,work)?,work)?;
                let z=upper_mul(p.hj_upper[i].mag(),scales[i+1],work)?;
                row=upper_add(row,finite_nonnegative(div_up(z,scales[i]))?,work)?;
            }
            p.base[i]=pm(h,base,work)?;
            norm=norm.max(row);
        }
        // |D^{-1}|s comparison recurrence for upper bidiagonal D.
        let mut v=0.;let mut gain=0.0_f64;
        for i in (0..n).rev(){
            let term=upper_mul(p.d_upper[i].mag(),v,work)?;
            let top=upper_add(scales[i],term,work)?;
            work.nonnegative_bound_operations+=2;
            v=finite_nonnegative(div_up(top,p.d_diag[i].mig()))?;
            gain=gain.max(finite_nonnegative(div_up(v,scales[i]))?);
        }
        p.gains[..s].fill(gain);
        work.derivative_interval_evaluations+=1; // one constant affine derivative
        work.shifted_gain_calls+=1;
        for i in 0..s{for k in 0..i{
            p.mix[i][k]=pa(point(ctx.tableau().alpha[(i,k)])?,point(ctx.tableau().gamma_matrix[(i,k)])?,work)?;
            work.beta_blocks+=1;
            p.beta[i][k]=upper_mul(p.mix[i][k].mag(),norm,work)?;
        }}
        Ok(p)
    }
    pub fn context(&self)->&AttemptContext<'b>{self.problem.context}
    pub fn gains(&self)->&[f64]{&self.gains[..self.context().tableau().stages()]}
    pub fn beta(&self,i:usize)->Option<&[f64]>{(i<self.gains().len()).then(||&self.beta[i][..i])}
    /// Direct point proposal; independent interval residual is always required.
    /// Previous increments are read, never silently taken from a stale stage.
    pub fn solve_point(&self,i:usize,previous:&[Vec<f64>],out:&mut[f64],ops:&mut u64)->Result<(),FailureReason>{
        let n=self.context().dimension();
        if i>=self.gains().len()||previous.len()!=i||out.len()!=n||previous.iter().any(|r|r.len()!=n||r.iter().any(|x|!x.is_finite())){return Err(FailureReason::DimensionMismatch);}
        let mut q=[0.;MAX_DIMENSION];
        for k in 0..i{if nonzero(self.mix[i][k]){
            let a=midpoint(self.mix[i][k],ops);
            for r in 0..n{q[r]+=a*previous[k][r];*ops+=2;}
        }}
        for r in (0..n).rev(){
            let mut b=midpoint(self.base[r],ops)+midpoint(self.hj_diag[r],ops)*q[r];*ops+=2;
            if r+1<n&&nonzero(self.hj_upper[r]){
                b+=midpoint(self.hj_upper[r],ops)*q[r+1];*ops+=2;
                b-=midpoint(self.d_upper[r],ops)*out[r+1];*ops+=2;
            }
            let d=midpoint(self.d_diag[r],ops);
            out[r]=b/d;*ops+=1;
            if !out[r].is_finite(){return Err(FailureReason::ArithmeticOverflow);}
        }
        Ok(())
    }
    pub(crate) fn matches_enclosure(&self,e:&StageEnclosure<'_,'_,'_>)->bool{
        std::ptr::eq(self.problem,e.problem)&&
        e.gain_origins().iter().all(|x|*x==GainOrigin::PreparedBidiagonal)&&
        e.gains()==self.gains()&&(0..e.stages).all(|i|e.beta(i)==self.beta(i))
    }
    /// Actual true residual for the fused affine block equation. The old
    /// witness_rhs field records the lower RHS endpoint for diagnostics only;
    /// original_evidence is deliberately None. GainOrigin identifies the new
    /// direct proof, not an invented core VerifiedCorrection.
    pub fn enclose<'k>(&'k self,current:&AttemptContext<'_>,candidates:&'k[StageVector],work:&mut EnclosureWork)
        ->Result<StageEnclosure<'k,'a,'b>,FailureReason>{
        let ctx=self.context();ctx.validate_current(current).map_err(FailureReason::Context)?;
        check_binary64_environment().map_err(|_|FailureReason::ArithmeticEnvironment)?;
        let n=ctx.dimension();let s=self.gains().len();
        if candidates.len()!=s||candidates.iter().any(|r|r[..n].iter().any(|x|!x.is_finite())){return Err(FailureReason::DimensionMismatch);}
        let mut out=StageEnclosure{
            problem:self.problem,candidates,mode:BetaMode::DirectBlock,stages:s,
            arguments:[[ZERO;MAX_DIMENSION];MAX_STAGES],tubes:[[ZERO;MAX_DIMENSION];MAX_STAGES],
            rhs:[[ZERO;MAX_DIMENSION];MAX_STAGES],witness_rhs:[[0.;MAX_DIMENSION];MAX_STAGES],
            residuals:[[ZERO;MAX_DIMENSION];MAX_STAGES],residual_norms:[0.;MAX_STAGES],
            argument_radii:[0.;MAX_STAGES],radii:[0.;MAX_STAGES],beta:self.beta,gains:self.gains,
            gain_origins:[GainOrigin::PreparedBidiagonal;MAX_STAGES],original_evidence:std::array::from_fn(|_|None),
            work:EnclosureWork::default(),
        };
        let scales=ctx.state_metric().scales();let tableau=ctx.tableau();
        for i in 0..s{
            let mut q=[ZERO;MAX_DIMENSION];let mut rad=0.;
            for k in 0..i{
                rad=upper_add(rad,upper_mul(tableau.alpha[(i,k)].abs(),out.radii[k],work)?,work)?;
                if nonzero(self.mix[i][k]){
                    for r in 0..n{q[r]=pa(q[r],pm(self.mix[i][k],point(candidates[k][r])?,work)?,work)?;}
                }
            }
            out.argument_radii[i]=rad;
            work.rhs_interval_evaluations+=1;
            for r in 0..n{
                let mut a=point(ctx.y0()[r])?;
                for k in 0..i{if tableau.alpha[(i,k)]!=0.{
                    a=pa(a,pm(point(tableau.alpha[(i,k)])?,point(candidates[k][r])?,work)?,work)?;
                }}
                out.arguments[i][r]=a;
                let u=upper_mul(rad,scales[r],work)?;
                out.tubes[i][r]=pa(a,Interval{lo:-u,hi:u},work)?;
                let mut rhs=pa(self.base[r],pm(self.hj_diag[r],q[r],work)?,work)?;
                if r+1<n&&nonzero(self.hj_upper[r]){
                    rhs=pa(rhs,pm(self.hj_upper[r],q[r+1],work)?,work)?;
                }
                out.rhs[i][r]=rhs;out.witness_rhs[i][r]=rhs.lo;
                let mut z=ps(rhs,pm(self.d_diag[r],point(candidates[i][r])?,work)?,work)?;
                if r+1<n&&nonzero(self.d_upper[r]){
                    z=ps(z,pm(self.d_upper[r],point(candidates[i][r+1])?,work)?,work)?;
                }
                out.residuals[i][r]=z;
                out.residual_norms[i]=out.residual_norms[i].max(finite_nonnegative(div_up(z.mag(),scales[r]))?);
            }
            let mut total=out.residual_norms[i];
            for k in 0..i{total=upper_add(total,upper_mul(self.beta[i][k],out.radii[k],work)?,work)?;}
            out.radii[i]=upper_mul(self.gains[i],total,work)?;
        }
        out.work=*work;Ok(out)
    }
}
'''
 return s[:at]+body+s[at:]
edit('crates/rodas5p-integrators/src/frg_stage_enclosure.rs',enclosure)
def dual(s):
 s=one(s,'MAX_DIMENSION as N, MAX_STAGES as S, StageEnclosure, StageVector,','MAX_DIMENSION as N, MAX_STAGES as S, StageEnclosure, StageVector, AffinePrepared,')
 # Use the very same outward recurrence as existing forward weights.
 a=s.index('fn propagate(');b=s.index('\nfn weighted_sum',a);old=s[a:b]
 new='''fn propagate(e:&StageEnclosure<'_,'_,'_>,c:[f64;S],work:&mut DualWork)->G<[f64;S]>{
    propagate_from(e.gains(),|j,i|e.beta(j).map(|r|r[i]),c,work)
}
fn propagate_from(gains:&[f64],beta:impl Fn(usize,usize)->Option<f64>,c:[f64;S],work:&mut DualWork)->G<[f64;S]>{
    let s=gains.len();let mut w=[0.;S];
    for i in (0..s).rev(){let mut v=c[i];
        for j in i+1..s{work.budget_edges+=1;v=up(v,times(beta(j,i).ok_or(DualError::MissingLeaf)?,w[j])?)?;}
        w[i]=times(gains[i],v)?;
    }
    Ok(w)
}
'''
 s=s[:a]+new+s[b:]
 s+='''
/// Forward budget bound to one immutable prepared affine problem. The
/// backward weights are candidate-independent; actual residuals and both
/// majorants are still checked. No signed or nonlinear extension.
pub struct PreparedBudget<'g,'p,'a,'b>{
    source:&'g AffinePrepared<'p,'a,'b>,
    goals:[Goal;2],
    weights:[[f64;S];2],
    targets:[f64;S],
    pub planning_work:[DualWork;2],
}
impl<'g,'p,'a,'b> PreparedBudget<'g,'p,'a,'b>{
    pub fn propose(source:&'g AffinePrepared<'p,'a,'b>,goals:[Goal;2])->G<Self>{
        ar(check_binary64_environment())?;
        let ctx=source.context();let s=source.gains().len();
        let mut cap=f64::MAX;let mut weights=[[0.;S];2];let mut planning_work=[DualWork::default();2];
        for (i,g) in goals.iter().enumerate(){
            g.check(ctx.dimension())?;let mut gn=0.;
            for j in 0..ctx.dimension(){gn=up(gn,times(g.covector[j].abs(),ctx.state_metric().scales()[j])?)?;}
            let mut c=[0.;S];for (j,&v) in g.row(ctx).iter().enumerate(){c[j]=times(v.abs(),gn)?;}
            weights[i]=propagate_from(source.gains(),|j,k|source.beta(j).map(|r|r[k]),c,&mut planning_work[i])?;
            let sum=weights[i][..s].iter().try_fold(0.,|t,&v|up(t,v))?;
            if sum>0.{cap=cap.min(finite(ar(div_down(g.tolerance,sum))?)?.max(0.));}
        }
        if cap==f64::MAX{cap=0.;}
        let mut targets=[0.;S];targets[..s].fill(finite(ar(div_down(cap,2.))?)?.max(0.));
        Ok(Self{source,goals,weights,targets,planning_work})
    }
    pub fn targets(&self)->&[f64]{&self.targets[..self.source.gains().len()]}
    pub fn recheck(&self,e:&StageEnclosure<'_,'_,'_>)->G<BudgetCheck>{
        ar(check_binary64_environment())?;
        self.source.context().validate_current(e.context()).map_err(|_|DualError::Context)?;
        if !self.source.matches_enclosure(e){return Err(DualError::Context);}
        let s=self.source.gains().len();let mut actual=[0.;2];let mut target=[0.;2];let mut budgets=true;
        for i in 0..2{
            actual[i]=weighted_sum(&self.weights[i][..s],e.residual_norms())?;
            target[i]=weighted_sum(&self.weights[i][..s],self.targets())?;
            budgets &= actual[i]<=self.goals[i].tolerance&&target[i]<=self.goals[i].tolerance;
        }
        let met=e.residual_norms().iter().zip(self.targets()).all(|(&x,&t)|x<=t);
        Ok(BudgetCheck{actual_majorants:actual,target_majorants:target,targets_met:met,budgets_met:budgets,
            admitted:met&&budgets,work:[DualWork::default();2]})
    }
}
'''
 return s
edit('crates/rodas5p-integrators/src/frg_stage_dual.rs',dual)
def budget(s):
 s=one(s,'BudgetCandidate, BudgetMode, DualWork, Goal, Row','BudgetCandidate, BudgetMode, DualWork, Goal, Row, PreparedBudget')
 s=one(s,'AnalyticProblem, BetaMode, EnclosureWork, StageVector','AnalyticProblem, BetaMode, EnclosureWork, StageVector, AffinePrepared, FailureReason')
 s=one(s,'        ShiftedWitnessWorkspace,','        ShiftedWitnessWorkspace, ShiftedTargetWorkspace,')
 s=one(s,'    pub ls_workspace_growth: u64,\n}', '''    pub ls_workspace_growth: u64,
    #[serde(skip_serializing_if="zero_count")]
    pub prepared_plans:u64,
    #[serde(skip_serializing_if="zero_count")]
    pub prepared_interval_ops:u64,
    #[serde(skip_serializing_if="zero_count")]
    pub prepared_point_ops:u64,
    #[serde(skip_serializing_if="zero_count")]
    pub prepared_budget_checks:u64,
}
fn zero_count(x:&u64)->bool{*x==0}''')
 s=one(s,'        self.bound_ops += w.nonnegative_bound_operations;\n    }','''        self.bound_ops += w.nonnegative_bound_operations;
        self.prepared_interval_ops+=w.prepared_interval_operations;
    }
    fn prepared_setup(&mut self,w:EnclosureWork){
        self.interval_rhs+=w.rhs_interval_evaluations;
        self.interval_derivative+=w.derivative_interval_evaluations;
        self.shifted_gain_calls+=w.shifted_gain_calls;
        self.beta_blocks+=w.beta_blocks;
        self.bound_ops+=w.nonnegative_bound_operations;
        self.prepared_interval_ops+=w.prepared_interval_operations;
    }''')
 s=one(s,'pub struct BudgetWorkspace {','''struct PreparedTargets{target:ShiftedTargetWorkspace,matrix:DenseMatrix,direct:bool}
pub struct BudgetWorkspace {''')
 s=one(s,'    reuse: Option<ReusableTargets>,\n}', '    reuse: Option<ReusableTargets>,\n    prepared:Option<PreparedTargets>,\n}')
 s=one(s,'''    /// R2-N03 red scaffold: no algorithm change yet.
    pub fn new_affine_economy(n:usize,_direct:bool)->CoreResult<Self>{Self::new_reusing(n)}''','''    /// R2-N03 opt-in. Direct=false keeps existing GMRES; direct=true uses
    /// exact structured target with a point back-substitution proposal.
    pub fn new_affine_economy(n:usize,direct:bool)->CoreResult<Self>{
        let mut w=Self::new_reusing(n)?;
        w.prepared=Some(PreparedTargets{target:ShiftedTargetWorkspace::new(n).map_err(|_|CoreError::InvalidInput("affine target setup".into()))?,
            matrix:DenseMatrix::zeros(n,n),direct});
        Ok(w)
    }''')
 s=one(s,'            reuse: None,\n        })','            reuse: None,\n            prepared:None,\n        })')
 needle='''        if p.model.quadratic && self.n > 1 {
            return Err(Reason::MissingModel);
        }'''
 s=one(s,needle,'''        if !p.model.quadratic&&!signed&&self.prepared.is_some(){
            return self.prepared_candidate(p,t,y,h,tol,attempt,w,bw);
        }
'''+needle)
 pos=s.index('\n    fn certified_candidate(')
 new='''
    fn prepared_candidate(&mut self,p:&Pilot,t:f64,y:&[f64],h:f64,tol:f64,attempt:u64,w:&mut WorkCounters,bw:&mut BudgetWork)->Result<AttemptReceipt,Reason>{
        check_binary64_environment().map_err(|_|Reason::Arithmetic)?;
        let c=&self.c;let n=self.n;let j=p.model.jac(y);
        let metric=FrozenMetric::new(&[1.;N][..n]).map_err(|_|Reason::Witness)?;
        let storage=self.prepared.as_mut().ok_or(Reason::MissingModel)?;
        let direct=storage.direct;
        bw.target_setups+=1;
        let target=storage.target.refresh(&j[..n],h,c.gamma,metric,None).map_err(witness_reason)?;
        for i in 0..n{storage.matrix.as_mut_slice()[i*n..(i+1)*n].copy_from_slice(&j[i][..n]);}
        let ctx=bind(p,c,target,&metric,t,y,h,attempt)?;
        let problem=analytic(p,&ctx,&storage.matrix,j[0][0])?;
        let mut sw=EnclosureWork::default();bw.prepared_plans+=1;
        let prep=AffinePrepared::new(&problem,&ctx,&mut sw);
        bw.prepared_setup(sw);
        let prep=prep.map_err(prepared_reason)?;
        let budgets=budgets(h,tol)?;let mut ell=[0.;N];ell[0]=1.;
        let goals=[Goal{row:Row::Main,covector:ell,tolerance:budgets[0]},Goal{row:Row::Embedded,covector:ell,tolerance:budgets[1]}];
        bw.plans+=1;
        let plan=PreparedBudget::propose(&prep,goals).map_err(|_|Reason::Budget)?;
        for q in plan.planning_work{bw.dual(q);}
        let mut caps=[0.;S];caps.copy_from_slice(plan.targets());
        if caps.iter().any(|x|!x.is_finite()||*x<=0.){return Err(Reason::Budget);}
        bw.candidate_attempts+=1;
        let result=(||{
            if direct{
                let before=*w;
                for i in 0..S{
                    let (prev,rest)=self.report.stages.split_at_mut(i);
                    w.linear_solves+=1;w.direct_solve_calls+=1;
                    prep.solve_point(i,prev,&mut rest[0],&mut bw.prepared_point_ops).map_err(prepared_reason)?;
                }
                self.report.t_old=t;self.report.t_new=t+h;self.report.h=h;self.report.y_old.copy_from_slice(y);
                row(&c.b,&self.report.stages,&mut self.report.y_new);
                for q in 0..n{self.report.y_new[q]=y[q]+self.report.y_new[q];}
                row(&c.btilde,&self.report.stages,&mut self.report.error_vector);
                let mut scale=[0.;N];for q in 0..n{scale[q]=tol*1e-3+tol*y[q].abs().max(self.report.y_new[q].abs());}
                self.report.error_norm=step_error_wrms(&self.report.error_vector,&scale[..n]).map_err(|_|Reason::Guard)?;
                self.report.accepted=self.report.error_norm.is_finite()&&self.report.error_norm<=1.&&self.report.y_new.iter().all(|v|v.is_finite());
                self.report.counters=w.delta(before);
            }else{
                Self::kernel(c,n,&mut self.gm,&mut self.jvp,&mut self.report,p,t,y,h,tol,&caps,w,bw).map_err(KernelFailure::reason)?;
            }
            let actual=stage_array(&self.report,n);let mut ew=EnclosureWork::default();
            let enclosed=prep.enclose(&ctx,&actual,&mut ew);bw.enclosure(ew);
            let e=enclosed.map_err(prepared_reason)?;
            bw.prepared_budget_checks+=1;
            let check=plan.recheck(&e).map_err(|_|Reason::Budget)?;
            if !check.admitted{return Err(Reason::Budget);}
            bw.guard_checks+=1;
            let g=frg_guard::certify_reusing_scale(&e,&ctx,&self.report,tol*1e-3,tol).map_err(|_|Reason::Guard)?;
            if !matches!(g.verdict,Verdict::PreservedAccept|Verdict::PreservedReject){return Err(Reason::Guard);}
            let mut r=receipt(&self.report,Status::CertifiedForward);
            r.caps=caps;r.residuals.copy_from_slice(e.residual_norms());
            r.main_bound=Some(e.main(&ctx).map_err(|_|Reason::Witness)?.bound());
            r.embedded_bound=Some(e.embedded(&ctx).map_err(|_|Reason::Witness)?.bound());
            r.guard=Some(if self.report.accepted{"PreservedAccept"}else{"PreservedReject"});
            r.budget=budgets;r.actual_majorants=Some(check.actual_majorants);r.cap_majorants=Some(check.target_majorants);
            if self.report.accepted{w.accepted_steps+=1;}else{w.rejected_steps+=1;}
            Ok(r)
        })();
        if result.is_err(){bw.discarded_candidates+=1;}
        result
    }
'''
 s=s[:pos]+new+s[pos:]
 pos=s.index('\nfn budgets(')
 s=s[:pos]+'''
fn prepared_reason(e:FailureReason)->Reason{match e{
    FailureReason::Context(_)=>Reason::Context,
    FailureReason::NormTransportUnavailable=>Reason::NormTransport,
    FailureReason::MissingInverseGain=>Reason::MissingInverseGain,
    FailureReason::TargetCouplingMismatch|FailureReason::UncertainTarget=>Reason::MissingModel,
    _=>Reason::Arithmetic,
}}
'''+s[pos:]
 return s
edit('crates/rodas5p-integrators/src/frg_inner_budget.rs',budget)
