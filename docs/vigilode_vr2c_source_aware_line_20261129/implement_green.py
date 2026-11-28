from pathlib import Path
d=Path('docs/vigilode_vr2c_source_aware_line_20261129')
assert (d/'red.exit').read_text().strip()=='101'
assert 'selector must choose the stiff second axis' in (d/'red.log').read_text()
assert 'exact direct path must skip Arnoldi' in (d/'red.log').read_text()
p=Path('crates/rodas5p-integrators/src/mol/line.rs');s=p.read_text()
a='    /// The lines this preconditioner inverts.'
assert s.count(a)==1
s=s.replace(a,'''    /// For a CSC entry, does this exact tridiagonal/cyclic factor retain it?
    pub(crate) fn retains_entry(&self, row: usize, pos: usize) -> bool {
        self.diag_pos[row] == pos || self.prev_pos[row] == pos || self.next_pos[row] == pos
    }

'''+a)
p.write_text(s)
p=Path('crates/rodas5p-integrators/src/stage_clients/krylov.rs');s=p.read_text()
def rep(a,b):
 global s
 assert s.count(a)==1,(a,s.count(a));s=s.replace(a,b,1)
rep('''    policy_bound: bool,
}''','''    policy_bound: bool,
    line_direct_attempts: u64,
    line_direct_accepts: u64,
    line_direct_refusals: u64,
}''')
rep('''struct MolLineState {
    op: Arc<dyn MolOperator>,
    pc: LineTridiagonalPreconditioner,
    values: Vec<f64>,
}''','''struct LineProfile {
    kept: Vec<f64>,
    dropped: Vec<f64>,
    exact: bool,
}
struct MolLineState {
    op: Arc<dyn MolOperator>,
    pcs: Vec<LineTridiagonalPreconditioner>,
    values: Vec<f64>,
    scratch_values: Vec<f64>,
    profiles: Vec<LineProfile>,
    active: Option<usize>,
    selector: Option<LineAxisPolicy>,
    direct: bool,
    reuse: bool,
    // Only the most recently prepared factor is reusable. Source object and
    // full CSC pattern are fixed; every refresh compares the full value vector.
    key: Option<(usize,u64)>,
}
impl MolLineState {
    fn active_pc(&self) -> Option<&LineTridiagonalPreconditioner> {
        self.active.map(|a| &self.pcs[a])
    }
    fn refresh(&mut self,t:f64,y:&[f64],stats:&mut KrylovStats)->CoreResult<()> {
        let old_key=self.key.take();
        for pc in &self.pcs {pc.validate_structure(self.op.structure())?;}
        stats.line_value_evaluations+=1;
        if self.reuse {
            self.op.jacobian_values_into(t,y,&mut self.scratch_values)?;
            let mut same=true;
            for (a,b) in self.values.iter().zip(&self.scratch_values) {
                stats.line_value_comparisons+=1;
                same &= a.to_bits()==b.to_bits();
            }
            std::mem::swap(&mut self.values,&mut self.scratch_values);
            if same {self.key=old_key;}
        }else{
            self.op.jacobian_values_into(t,y,&mut self.values)?;
        }
        if self.selector.is_some() {
            let pat=self.op.structure().pattern();
            for (pc,prof) in self.pcs.iter().zip(&mut self.profiles) {
                prof.kept.fill(0.);prof.dropped.fill(0.);prof.exact=true;
                for col in 0..pat.dimension() {
                    for pos in pat.col_ptr()[col]..pat.col_ptr()[col+1] {
                        stats.line_row_entries+=1;
                        let row=pat.row_idx()[pos];
                        let x=self.values[pos];
                        if !x.is_finite() {
                            self.key=None;
                            return Err(CoreError::NonFinite("line selector CSC value is nonfinite".into()));
                        }
                        if row==col {continue;}
                        if pc.retains_entry(row,pos) {prof.kept[row]+=x.abs();}
                        else {prof.dropped[row]+=x.abs();prof.exact &= x==0.;}
                    }
                }
            }
        }
        Ok(())
    }
    fn select(&mut self,shift:f64,stats:&mut KrylovStats) {
        let Some(policy)=self.selector else {self.active=Some(0);return;};
        stats.line_selections+=1;
        let diag=self.op.structure().pattern().diagonal_positions();
        let mut best:Option<(f64,usize,usize)>=None;
        for (i,(pc,p)) in self.pcs.iter().zip(&self.profiles).enumerate() {
            let mut q=0.0_f64;let mut ok=true;
            for (row,&dp) in diag.iter().enumerate(){
                stats.line_row_entries+=1;
                let margin=(shift-self.values[dp]).abs()-p.kept[row];
                let v=p.dropped[row]/margin;
                if !(margin.is_finite()&&margin>0.&&v.is_finite()&&v>=0.) {ok=false;}
                else{q=q.max(v);}
            }
            if !ok||q>=1. {continue;}
            let layout=pc.layout();
            let score=match policy {
                LineAxisPolicy::MinBound=>q,
                LineAxisPolicy::CostAware=>{
                    let m=if q==0. {1.}else{(1e-10_f64.ln()/q.ln()).ceil().clamp(1.,200.)};
                    let pc_cost=0.5*(1.+f64::from(layout.stride>1)+f64::from(layout.periodic&&layout.length>=3));
                    8.*(m*(1.+pc_cost)+0.05*m*(m+1.))+(2.+pc_cost)
                }
            };
            if best.is_none_or(|(b,axis,_)| score<b||(score==b&&layout.axis<axis)){
                best=Some((score,layout.axis,i));
            }
        }
        self.active=best.map(|(_,_,i)|i);
    }
    fn exact_direct(&self)->bool{
        self.direct && self.active.is_some_and(|i|self.pcs[i].layout().count==1&&self.profiles[i].exact)
    }
}''')
# f64::from(bool) is not available on all Rust versions, use explicit conversion.
s=s.replace('f64::from(layout.stride>1)','(if layout.stride>1 {1.}else{0.})').replace('f64::from(layout.periodic&&layout.length>=3)','(if layout.periodic&&layout.length>=3 {1.}else{0.})')
rep('''        client.line = Some(MolLineState { op, pc, values });''','''        client.line = Some(MolLineState { op, pcs:vec![pc], values, scratch_values:Vec::new(), profiles:Vec::new(), active:Some(0), selector:None, direct:false,reuse:false,key:None });''')
rep('''        options: PerStageGmresOptions, _policy: LineAxisPolicy,
        _direct: bool, _reuse: bool,
    ) -> CoreResult<Self> {
        Self::per_stage_line(op,0,rule,options)
    }''','''        options: PerStageGmresOptions, policy: LineAxisPolicy,
        direct: bool, reuse: bool,
    ) -> CoreResult<Self> {
        let n=op.dimension();
        let nnz=op.structure().pattern().nnz();
        let pcs:Vec<_>=op.structure().lines().iter().map(|l|LineTridiagonalPreconditioner::new(op.structure(),l.axis)).collect::<CoreResult<_>>()?;
        if pcs.is_empty(){return Err(CoreError::InvalidInput("no line layout declared".into()));}
        let profiles=pcs.iter().map(|_|LineProfile{kept:vec![0.;n],dropped:vec![0.;n],exact:false}).collect();
        let mut client=Self::per_stage(n,rule,options,KrylovPreconditioner::None)?;
        client.line=Some(MolLineState{op,pcs,values:vec![0.;nnz],scratch_values:if reuse{vec![0.;nnz]}else{Vec::new()},profiles,active:None,selector:Some(policy),direct,reuse,key:None});
        Ok(client)
    }''')
rep('''        stats.policy_bound_solves += u64::from(tally.policy_bound);''','''        stats.policy_bound_solves += u64::from(tally.policy_bound);
        stats.line_direct_attempts += tally.line_direct_attempts;
        stats.line_direct_accepts += tally.line_direct_accepts;
        stats.line_direct_refusals += tally.line_direct_refusals;''')
rep('''            line: self.line.as_ref().map(|l| &l.pc),''','''            line: self.line.as_ref().and_then(MolLineState::active_pc),''')
rep('''        if let Some(shared) = self.shared.as_mut() {
            // The zero iterate is accepted''','''        if self.line.as_ref().is_some_and(MolLineState::exact_direct) {
            if b_norm<=tau {
                b.fill(0.);
                tally.zero_accept=true;
                return Ok(());
            }
            let pc=op.line.expect("direct line factor");
            tally.line_direct_attempts+=1;
            counters.direct_solve_calls+=1;
            pc.apply(b,&mut self.gmres.x)?;
            tally.residual_jvps+=1;
            let r=stage_true_residual(jacobian,self.inv,b,&self.gmres.x,&mut self.gmres.res,counters,ApplyCategory::Diagnostic)?;
            if r.is_finite() && r<=tau && self.gmres.x.iter().all(|x|x.is_finite()) {
                b.copy_from_slice(&self.gmres.x);
                tally.line_direct_accepts+=1;
                return Ok(());
            }
            tally.line_direct_refusals+=1;
            // Never commit a refused proposal; GMRES starts from zero.
        }
        if let Some(shared) = self.shared.as_mut() {
            // The zero iterate is accepted''')
rep('''            line.pc.validate_structure(line.op.structure())?;
            self.stats.line_value_evaluations += 1;
            let outcome = line.op.jacobian_values_into(t, y, &mut line.values);''','''            let outcome = line.refresh(t,y,&mut self.stats);''')
rep('''            self.stats.line_factorizations += 1;
            counters.direct_factorizations += 1;
            let outcome = line.pc.update_from_values(&line.values, inv_h_gamma);
            self.publish();
            outcome?;''','''            line.select(inv_h_gamma,&mut self.stats);
            self.stats.line_last_axis=line.active_pc().map(|pc|pc.layout().axis);
            if let Some(i)=line.active{
                let axis=line.pcs[i].layout().axis;
                if axis<self.stats.line_axis_attempts.len(){self.stats.line_axis_attempts[axis]+=1;}
                self.stats.line_factor_requests+=1;
                let key=(i,inv_h_gamma.to_bits());
                if line.reuse && line.key==Some(key){
                    self.stats.line_factor_reuses+=1;
                }else{
                    line.key=None;
                    self.stats.line_factorizations+=1;
                    counters.direct_factorizations+=1;
                    let outcome=line.pcs[i].update_from_values(&line.values,inv_h_gamma);
                    if outcome.is_ok()&&line.reuse{line.key=Some(key);}
                    if let Err(error)=outcome{self.publish();return Err(error);}
                }
            }else{
                line.key=None;
            }
            self.publish();''')
# Make selection eligibility use finite, positive margin before division.
s=s.replace('''                let v=p.dropped[row]/margin;
                if !(margin.is_finite()&&margin>0.&&v.is_finite()&&v>=0.) {ok=false;}
                else{q=q.max(v);}''','''                if !(margin.is_finite()&&margin>0.){ok=false;continue;}
                let v=p.dropped[row]/margin;
                if !(v.is_finite()&&v>=0.){ok=false;}else{q=q.max(v);}''')
p.write_text(s)
