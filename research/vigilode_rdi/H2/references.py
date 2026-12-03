from pathlib import Path
import json,numpy as np
from scipy.integrate import solve_ivp
from scipy.linalg import expm
p=Path(__file__).resolve().parent
A=np.array([[-1.,.4],[.7,-2.]])
Ls={'NC2':np.array([[-5.,1.],[0.,-3.]]),'NL2':np.array([[-4.,1.],[.4,-6.]]),'PR2':np.array([[-400.,20.],[0.,-1600.]])}
q=np.array([.1,-.08])
def g(t):return np.array([1+.2*np.sin(3*t),.7+.1*np.cos(2*t)])
def gp(t):return np.array([.6*np.cos(3*t),-.2*np.sin(2*t)])
ts=np.linspace(0,.5,11)
def rel(a,b):return float(np.max(np.linalg.norm(a-b,axis=1)/np.maximum(np.linalg.norm(b,axis=1),1e-30)))
out={}
for name,L in Ls.items():
 nc=name=='NC2'; y0=np.array([1.,.7]) if nc else g(0)+np.array([.03,-.02])
 def f(t,y):
  if nc:return (A+L)@y
  e=y-g(t);return gp(t)+(A+L)@e+q*e**2
 def jac(t,y):
  return A+L if nc else A+L+np.diag(2*q*(y-g(t)))
 records={}
 for method in ['Radau','BDF']:
  for tol in [2e-11,3e-14]:
   v=solve_ivp(f,(0,.5),y0,method=method,rtol=tol,atol=tol*.01,jac=jac,t_eval=ts)
   assert v.success and v.y.shape==(2,11)
   records[f'{method}:{tol}']={'values':v.y.T.tolist(),'nfev':v.nfev,'njev':v.njev,'nlu':v.nlu}
 r=np.array(records['Radau:3e-14']['values']);b=np.array(records['BDF:3e-14']['values'])
 ref=np.array([expm((A+L)*t)@y0 for t in ts]) if nc else r
 proxy=max(rel(r,b),rel(r,ref),rel(b,ref),rel(np.array(records['Radau:2e-11']['values']),r),rel(np.array(records['BDF:2e-11']['values']),b))
 # Coarser ladder is diagnostic; empirical proxy uses tight independent disagreement.
 tight_proxy=max(rel(r,b),rel(r,ref),rel(b,ref))
 out[name]={'L':L.tolist(),'A':A.tolist(),'initial':y0.tolist(),'times':ts.tolist(),'reference':ref.tolist(),'proxy':tight_proxy,'coarse_tight_diagnostic':proxy,'records':records,'reference_kind':'exact expm with independent Radau/BDF' if nc else 'tight Radau, cross-check tight BDF'}
 print(name,'proxy',tight_proxy,'ladder',proxy,flush=True)
(p/'REFERENCES.json').write_text(json.dumps({'cases':out,'scope':'three training-only models; not new holdout; proxy empirical'},indent=2)+'\n')
