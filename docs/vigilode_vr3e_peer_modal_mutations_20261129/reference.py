from pathlib import Path
import json,math
import numpy as np,scipy
from scipy.linalg import expm
from scipy.integrate import solve_ivp
P=Path(__file__).resolve().parent
rows=[]
for name in ['stiff','osc','nonnormal','coupled','stiff_coupled']:
 n=128 if name in ['stiff','osc','nonnormal'] else 3
 k=np.arange(n,dtype=float)
 y=.5+.2*np.sin(.137*k)+.15*np.cos(1.73*k)
 v=np.cos(.317*k)-.2*np.sin(1.83*k)
 if name=='stiff':
  rates=-np.geomspace(.1,1e4,n);A=np.diag(rates);tf=.15
  exact=lambda t:np.exp(t*rates)*y
  params={'rates':rates.tolist()}
 elif name=='osc':
  damp=np.linspace(.5,5,n//2);freq=np.linspace(1,120,n//2);A=np.zeros((n,n))
  for j,(a,w) in enumerate(zip(damp,freq)):A[2*j:2*j+2,2*j:2*j+2]=[[-a,-w],[w,-a]]
  tf=.5
  def exact(t):
   z=(y[::2]+1j*y[1::2])*np.exp((-damp+1j*freq)*t)
   r=np.empty(n);r[::2]=z.real;r[1::2]=z.imag;return r
  params={'damp':damp.tolist(),'freq':freq.tolist()}
 elif name=='nonnormal':
  a,b=3.,30.;A=-a*np.eye(n)+b*np.eye(n,k=1);tf=.25;y=np.zeros(n);y[-1]=1.
  def exact(t):
   v=np.zeros(n);v[-1]=1.
   for k in range(1,n):v[-1-k]=v[-k]*b*t/k
   return math.exp(-a*t)*v
  params={'decay':a,'coupling':b}
 else:
  lam=-1. if name=='coupled' else -1e4;tf=1. if name=='coupled' else .1
  y=np.array([1.,.5,0.])
  def f(t,y):
   u,v,s=y;return np.array([lam*(u-np.cos(s))-np.sin(s)+v*v,(u-1)*v,1.])
  def jac(t,y):
   u,v,s=y;return np.array([[lam,2*v,lam*np.sin(s)-np.cos(s)],[v,u-1,0.],[0.,0.,0.]])
  a=solve_ivp(f,(0,tf),y,method='Radau',jac=jac,rtol=2.5e-13,atol=1e-15,t_eval=[tf])
  b=solve_ivp(f,(0,tf),y,method='DOP853',rtol=2.5e-13,atol=1e-15,t_eval=[tf])
  assert a.success and b.success
  ref=a.y[:,-1];other=b.y[:,-1];rhs=f(0,y);jvp=jac(0,y)@v;gain=None;methods=['Radau','DOP853'];params={'lambda':lam}
 if name in ['stiff','osc','nonnormal']:
  ref=exact(tf);other=expm(tf*A)@y;rhs=A@y;jvp=A@v
  gain=max(np.linalg.norm(exact(t))/np.linalg.norm(y) for t in np.linspace(0,tf,101))
  methods=['closed_form','scipy_expm']
 u=float(np.max(abs(ref-other)/(1+abs(ref))))
 assert u<=1e-10,(name,u)
 rows.append(dict(id=name,n=n,tf=tf,y0=y.tolist(),direction=v.tolist(),rhs0=rhs.tolist(),jvp0=jvp.tolist(),reference=ref.tolist(),reference_uncertainty_proxy=u,reference_methods=methods,sampled_state_l2_gain=None if gain is None else float(gain),**params))
 print(name,n,u,gain,flush=True)
(P/'REFERENCES.json').write_text(json.dumps({'numpy':np.__version__,'scipy':scipy.__version__,'cases':rows},allow_nan=False,separators=(',',':'))+'\n')
