"""Frozen-table fixed-step diagnostic. No coefficient rebuild or search at runtime."""
from pathlib import Path
import json,math,time,numpy as np,scipy.linalg as la
import sys
name=sys.argv[1];assert name=='D6'
P=Path(__file__).resolve().parent
refs=json.loads((P.parent/'vigilode_vr3a_causal_depth_20261129'/'REFERENCES.json').read_text())['cases']
tab=json.loads((P/(name+'_TABLE.json')).read_text())
A=np.array(tab['alpha'],float);G=np.array(tab['Gamma'],float);b=np.array(tab['b']);bh=np.array(tab['bhat']);gam=tab['gamma'];n=len(b)
lev=np.repeat(np.arange(len(tab['widths'])),tab['widths']);ls=[np.flatnonzero(lev==k) for k in range(len(tab['widths']))]
assert n==16 and np.all(A[lev[:,None]<=lev[None,:]]==0)
def model(c):
 name=c['id'];dim=c['n']
 if name=='stiff':J=np.diag(c['rates'])
 elif name=='osc':
  J=np.zeros((dim,dim))
  for j,(d,w) in enumerate(zip(c['damp'],c['freq'])):J[2*j:2*j+2,2*j:2*j+2]=[[-d,-w],[w,-d]]
 elif name=='nonnormal':J=-c['decay']*np.eye(dim)+c['coupling']*np.eye(dim,k=1)
 else:
  l=c['lambda']
  def f(y):
   x,v,s=y;return np.array([l*(x-np.cos(s))-np.sin(s)+v*v,(x-1)*v,1.])
  def jac(y):
   x,v,s=y;return np.array([[l,2*v,l*np.sin(s)-np.cos(s)],[v,x-1.,0.],[0.,0.,0.]])
  return f,jac
 return lambda y:J@y,lambda y:J
rows=[]
with np.errstate(over='ignore',invalid='ignore'):
 for c in refs:
  f,jac=model(c);y0=np.array(c['y0']);ref=np.array(c['reference']);tf=c['tf'];dim=len(y0)
  assert np.max(abs(f(y0)-c['rhs0']))<=1e-11*max(1,np.max(np.abs(c['rhs0'])))
  for mode in ['exact','theta08','noncommuting']+(['zero'] if c['id']=='coupled' else []):
   for steps in [10,20,40,80,160]:
    h=tf/steps;y=y0.copy();completed=0;peak=0.;mr=0.;me=0.;start=time.monotonic();reason=None
    try:
     for _ in range(steps):
      J=jac(y);T=J if mode=='exact' else .8*J if mode=='theta08' else np.zeros_like(J) if mode=='zero' else J+.01*np.roll(np.eye(dim),1,axis=0)
      W=np.eye(dim)-h*gam*T;lu=la.lu_factor(W,check_finite=False)
      K=np.zeros((n,dim))
      for ids in ls:
       args=y+A[ids]@K;rhs=h*np.array([f(v) for v in args])+h*(G[ids]@K)@T.T
       K[ids]=la.lu_solve(lu,rhs.T,check_finite=False).T
       if not np.isfinite(K[ids]).all() or np.max(abs(K[ids]))>1e100:raise ArithmeticError('nonfinite or magnitude cap')
       rr=rhs-K[ids]@W.T;mr=max(mr,float(np.max(abs(rr)/(1+abs(rhs)))))
      u=y+b@K;uh=y+bh@K;me=max(me,float(np.max(abs(u-uh)/(1+abs(u)))))
      peak=max(peak,float(np.max(abs(K))))
      if not np.isfinite(u).all() or np.max(abs(u))>1e100:raise ArithmeticError('nonfinite or magnitude cap')
      y=u;completed+=1
    except (ArithmeticError,ValueError,la.LinAlgError) as e:reason=str(e)
    ok=completed==steps;err=float(np.max(abs(y-ref)/(1+abs(ref)))) if ok else None
    row=dict(case=c['id'],T=mode,N=steps,completed=completed,success=ok,error=err,peak_stage_increment=peak,max_scaled_linear_residual=mr,max_embedded_defect=me,seconds=time.monotonic()-start,stop=reason)
    rows.append(row);print(row,flush=True)
(P/(name+'_PROTOTYPE_RESULTS.json')).write_text(json.dumps({'scope':'diagnostic fixed-step dense research only, frozen f64 table','rows':rows},indent=2,allow_nan=False)+'\n')
