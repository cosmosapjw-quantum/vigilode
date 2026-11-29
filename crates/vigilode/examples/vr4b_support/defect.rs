use rodas5p_core::{CoreResult,directed::Interval as Iv};
pub const Z:Iv=Iv{lo:0.,hi:0.};
pub fn moments(_r:&[Iv;5],_j:usize)->CoreResult<Iv>{Ok(Z)}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]
 fn signed_residual_moments_retain_cancellation(){
  // r=1-2s has zero ordinary integral, but first weighted moment 1/6.
  let r=[Iv::point(1.).unwrap(),Iv::point(-2.).unwrap(),Z,Z,Z];
  assert!(moments(&r,0).unwrap().contains_zero());
  let a=moments(&r,1).unwrap();assert!(a.contains(1./6.)&&a.mag()>0.16&&a.mag()<0.17);
  let r=[Iv::point(3.).unwrap(),Z,Z,Z,Z];
  assert!(moments(&r,0).unwrap().contains(3.));
  assert!(moments(&r,2).unwrap().contains(0.5));
 }
}
