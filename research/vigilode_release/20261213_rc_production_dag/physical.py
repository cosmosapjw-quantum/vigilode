"""Build the controlled physical-Krylov extension in a fresh external folder."""
from generate import *
import os
p=Path(sys.argv[1])
s=(HOME/'native.rs').read_text()
def substitute(old,new):
    global s
    require(s.count(old)==1,old)
    s=s.replace(old,new)
substitute('../../../crates/vigilode/examples/rdi_h1/algebra.rs',str(ROOT/'crates/vigilode/examples/rdi_h1/algebra.rs'))
substitute('fn apply(s: f64,',"""
use rodas5p_integrators::{PhysicalKrylovConfig,StagePreconditioner};
use rodas5p_core::CoreResult;
#[derive(Clone)]
struct Diag([f64;12]);
impl StagePreconditioner for Diag {
    fn dimension(&self)->usize{24}
    fn id(&self)->&'static str{"declared-three-quarters-diagonal"}
    fn prepare(&mut self,shift:f64)->CoreResult<()> {
        for (i,v) in self.0.iter_mut().enumerate(){*v=1.0/(shift+0.75*(i+1) as f64);}
        Ok(())
    }
    fn apply(&mut self,x:&mut[f64])->CoreResult<()>{
        for (i,z) in x.iter_mut().enumerate(){*z*=self.0[i/2];}
        Ok(())
    }
    fn fork(&self)->Box<dyn StagePreconditioner>{Box::new(self.clone())}
}
fn apply(s: f64,""")
substitute('w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);',"""
    w.set_residual_accounting(ResidualAccounting::ReuseConfirmed);
    w.set_stage_preconditioner(Some(Box::new(Diag([0.;12]))))?;
    w.set_physical_krylov(Some(PhysicalKrylovConfig{
        exact_exit:job["exact_exit"].as_bool().unwrap(), restart_cap:None}))?;""")
substitute('"stats":w.g3_current_w_statistics()', '"physical":w.physical_krylov_statistics(),"stats":w.g3_current_w_statistics()')
(p/'physical.rs').write_text(s)
with (p/'run/physical_queue.jsonl').open('wb') as f:
    for x in cross():
        for b in (False,True):
            t={k:v for k,v in x.items() if k!='id'}
            t.update(exact_exit=b,coordinate='physical',retain_physical_basis=True,
                     preconditioner='three_quarters_diagonal')
            f.write(canonical(dict(id=identity(t),**t))+b'\n')
