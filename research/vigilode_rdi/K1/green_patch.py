from pathlib import Path
p=Path('crates/rodas5p-integrators/src/current_w_projection.rs')
s=p.read_text();a=s.index('    /// K1 attempt-local rebase seam');b=s.index('    pub(crate) fn candidate(',a)
s=s[:a]+'''    /// Retain physical columns and re-orthogonalize their *current* image.
    /// A ratio is only admissible under the caller's immutable-J contract;
    /// the resulting images are proposals, never termination authority.
    pub(crate) fn rebase_shift(
        &mut self, w: &dyn LinearOperator, ratio: Option<f64>,
        retain: usize, max_amp: f64, ctr: &mut WorkCounters,
    ) -> CoreResult<usize> {
        if w.dimension()!=self.n || ratio.is_some_and(|x|!x.is_finite()||!(0.25..=4.).contains(&x)) {
            self.reset();
            return Err(CoreError::InvalidInput("invalid rebase target or shift ratio".into()));
        }
        let old=self.k.min(retain);
        self.k=0;
        // Reuse preallocated scratch. k<=i ensures insertion cannot overwrite
        // a source column that has not yet been copied.
        let mut v=std::mem::take(&mut self.x);
        let mut c=std::mem::take(&mut self.wx);
        let result=(|| -> CoreResult<()> {
            for i in 0..old {
                let off=i*self.n;
                v.copy_from_slice(&self.v[off..off+self.n]);
                if let Some(q)=ratio {
                    for j in 0..self.n {
                        c[j]=(1.-q)*v[j]+q*self.c[off+j];
                    }
                    ctr.orthogonalization_vector_updates+=2;
                } else {
                    apply_counted(w,&v,&mut c,ctr,ApplyCategory::Refresh)?;
                }
                self.insert_known_image_guarded(&v,&c,max_amp,ctr);
            }
            Ok(())
        })();
        self.x=v;self.wx=c;
        if let Err(e)=result {self.reset();return Err(e);}
        Ok(self.k)
    }

    pub(crate) fn retain_prefix(&mut self, retain:usize)->usize {
        self.k=self.k.min(retain);self.k
    }

    pub(crate) fn rank(&self)->usize {self.k}
'''+s[b:]
p.write_text(s)
p=Path('crates/rodas5p-integrators/src/imex_rosenbrock.rs');s=p.read_text()
needle='/// Matrix-free Krylov backend for `(I - shift * L(t)) u = rhs` using'
assert s.count(needle)==1
s=s.replace(needle,'''/// Experimental cross-prepare reuse for a caller-declared immutable linear
/// operator in fixed physical Euclidean coordinates. Default remains reset.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum ImexShiftReuseMode {
    Refresh,
    Transport,
}

#[derive(Clone,Copy,Debug,Default,Serialize)]
pub struct ImexShiftReuseStats {
    pub prepares:u64,
    pub rebase_calls:u64,
    pub transported_columns:u64,
    pub refreshed_columns:u64,
    pub retained_same_shift:u64,
    pub periodic_resets:u64,
    pub ratio_resets:u64,
    pub invalidations:u64,
    pub max_rank:usize,
}

'''+needle)
start=s.index('pub struct MatrixFreeKrylovImexLinear')
end=s.index('/// Partitioned nonlinear callback specification',start)
pre,sec,post=s[:start],s[start:end],s[end:]
assert sec.count('    prepared_ready: bool,')==1
sec=sec.replace('    prepared_ready: bool,','    prepared_ready: bool,\n    shift_reuse:Option<ImexShiftReuseMode>,\n    shift_reuse_stats:ImexShiftReuseStats,\n    shift_reuse_age:u64,')
assert sec.count('            prepared_ready: false,')==1
sec=sec.replace('            prepared_ready: false,','            prepared_ready: false,\n            shift_reuse:None,\n            shift_reuse_stats:ImexShiftReuseStats::default(),\n            shift_reuse_age:0,')
needle='    pub fn with_projection_guards('
assert sec.count(needle)==1
sec=sec.replace(needle,'''    /// Explicitly opt in to K1. Caller promises unchanged L and physical
    /// coordinates/metric within an epoch; invalidate before any such change.
    /// No preconditioner is used by this backend.
    pub fn with_fixed_operator_shift_reuse(mut self, mode:ImexShiftReuseMode)->CoreResult<Self>{
        if !self.time_independent || self.dimension>8192 {
            return Err(CoreError::InvalidInput("K1 needs fixed L and n<=8192".into()));
        }
        self.shift_reuse=Some(mode);
        self.invalidate_shift_reuse();
        self.shift_reuse_stats=ImexShiftReuseStats::default();
        Ok(self)
    }

    /// Drop retained images, old shift authority and active projection.
    pub fn invalidate_shift_reuse(&mut self){
        self.projection.reset();self.prepared_ready=false;self.shift_reuse_age=0;
        self.shift_reuse_stats.invalidations+=1;
    }

    pub fn shift_reuse_stats(&self)->ImexShiftReuseStats{self.shift_reuse_stats}
    pub fn shift_reuse_retained_bytes(&self)->(usize,usize){
        (self.projection.bytes(),self.staged.retained_bytes())
    }

'''+needle)
a=sec.index('    fn prepare_shifted(');b=sec.index('    fn solve_shifted_into(',a)
orig=sec[a:b];assert 'self.projection.reset();' in orig
sec=sec[:a]+'''    fn prepare_shifted(
        &mut self,t:f64,shift:f64,counters:&mut WorkCounters,
    )->CoreResult<()>{
        if !t.is_finite()||!shift.is_finite()||shift<0.{
            if self.shift_reuse.is_some(){self.invalidate_shift_reuse();}
            return Err(CoreError::InvalidInput("MatrixFreeKrylovImexLinear::prepare_shifted requires finite t and shift >= 0".into()));
        }
        let old_ready=self.prepared_ready;
        let old_shift=self.prepared_shift;
        self.prepared_ready=false;
        self.prepared_t=t;self.prepared_shift=shift;self.prepared_token=next_operator_token();
        if let Some(mode)=self.shift_reuse {
            self.shift_reuse_stats.prepares+=1;
            self.shift_reuse_age+=1;
            let age=self.shift_reuse_age;
            if !old_ready||shift==0.||old_shift==0.||self.projection.rank()==0{
                self.projection.reset();
            }else if age%16==0 {
                self.projection.reset();self.shift_reuse_stats.periodic_resets+=1;
            }else if shift.to_bits()==old_shift.to_bits(){
                self.shift_reuse_stats.retained_same_shift+=self.projection.retain_prefix(4) as u64;
            }else{
                let ratio=shift/old_shift;
                if !ratio.is_finite()||!(0.25..=4.).contains(&ratio){
                    self.projection.reset();self.shift_reuse_stats.ratio_resets+=1;
                }else{
                    let op=ShiftedImexOp{dimension:self.dimension,t,shift,apply_l:&*self.apply_l_fn,token:self.prepared_token};
                    let algebraic=mode==ImexShiftReuseMode::Transport && age%8!=0;
                    self.shift_reuse_stats.rebase_calls+=1;
                    counters.recycle_cross_operator_refreshes+=1;
                    let kept=self.projection.rebase_shift(&op,if algebraic{Some(ratio)}else{None},4,self.max_basis_amplification,counters)?;
                    if algebraic{self.shift_reuse_stats.transported_columns+=kept as u64;}
                    else{self.shift_reuse_stats.refreshed_columns+=kept as u64;}
                }
            }
        }else{
            self.projection.reset();
        }
        self.prepared_ready=true;
        Ok(())
    }

'''+sec[b:]
needle='        self.projection.insert_known_image_guarded(\n            u,\n            self.staged.last_operator_output(),\n            self.max_basis_amplification,\n            counters,\n        );'
assert sec.count(needle)==1
sec=sec.replace(needle,needle+'''
        if self.shift_reuse.is_some() {
            self.shift_reuse_stats.max_rank=self.shift_reuse_stats.max_rank.max(self.projection.rank());
        }''')
p.write_text(pre+sec+post)
# Existing module is public, so use qualified import, no facade change.
