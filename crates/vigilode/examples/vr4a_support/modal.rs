use rodas5p_core::{CoreError,CoreResult,directed::Interval as Iv};
use vigilode::spatial::DiffusionGrid;
pub const Z:Iv=Iv{lo:0.,hi:0.};
pub fn midpoint_bound(v:Iv)->CoreResult<(f64,f64)>{
 let m=0.5*v.lo+0.5*v.hi;Ok((m,v.sub(Iv::point(m)?)?.mag()))
}
pub struct ModePlan;
impl ModePlan{
 pub fn new(_g:&DiffusionGrid,_basis:&[Vec<f64>;3],_t:f64)->CoreResult<Self>{Ok(Self)}
 pub fn solve(&mut self,_c:&[f64],_initial:&[f64],_out:&mut[Iv])->CoreResult<f64>{Err(CoreError::InvalidInput("modal proposal not implemented".into()))}
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]
 fn two_modes_exact_source_and_remainder(){
  let g=DiffusionGrid::periodic_box([4,4],[4.,4.],[0.125,0.25]).unwrap();
  let q=[vec![1./16.;16],(0..16).map(|i|[1.,0.,-1.,0.][i%4]/16.).collect(),(0..16).map(|i|[1.,0.,-1.,0.][i/4]/16.).collect()];
  let c=(0..16).map(|i|q[0][i]+0.5*q[1][i]-0.25*q[2][i]).collect::<Vec<_>>();
  let y=(0..16).map(|i|2.+[1.,0.,-1.,0.][i%4]+[1.,0.,-1.,0.][i/4]).collect::<Vec<_>>();
  let t=0.5;let mut p=ModePlan::new(&g,&q,t).unwrap();let mut out=[Z];p.solve(&c,&y,&mut out).unwrap();
  let exact=2.+0.25*(-0.25_f64*t).exp()-0.125*(-0.5_f64*t).exp();
  let (m,e)=midpoint_bound(out[0]).unwrap();assert!((m-exact).abs()<1e-13 && e<1e-12);
  // Arbitrary remainder is covered, not silently discarded.
  let mut bad=c.clone();bad[0]+=0.01;let r=p.solve(&bad,&y,&mut out).unwrap();assert!(r>0.);assert!(midpoint_bound(out[0]).unwrap().1>1e-4);
 }
}
