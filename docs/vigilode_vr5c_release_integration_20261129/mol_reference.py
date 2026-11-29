from pathlib import Path
import json,runpy,numpy as np,scipy
from scipy import sparse
from scipy.linalg import eigh
from scipy.sparse.linalg import expm_multiply
from scipy.integrate import solve_ivp
P=Path(__file__).resolve().parent
old=P.parent/'vigilode_vr1a_matched_error_20261129'
matrix=runpy.run_path(str(old/'reference.py'))['matrix']
cases=[
 dict(id='line_p129',cells=[41],lengths=[1.2],D=[.008],bc=['P'],tf=.12),
 dict(id='line_d97',cells=[131],lengths=[1.3],D=[.48],bc=['D'],tf=.12),
 dict(id='aspect_x',cells=[26,21],lengths=[1.,1.3],D=[.24,.035],bc=['P','N'],tf=.08),
 dict(id='aspect_y',cells=[19,25],lengths=[1.3,1.],D=[.035,.24],bc=['N','P'],tf=.08),
 dict(id='periodic3',cells=[9,8,7],lengths=[1.3,1.,.8],D=[.08,.05,.12],bc=['P','P','P'],tf=.12),
 dict(id='mixed3',cells=[12,7,6],lengths=[1.1,.8,.9],D=[.44,.006,.011],bc=['P','N','D'],tf=.12),
 dict(id='sphere',cells=[15,34],radius=1.2,D=[.14],tf=.12),
 dict(id='allen',cells=[105],lengths=[1.],D=[.058],bc=['N'],tf=.25),
]
rows=[]
for c in cases:
 A,w=matrix(c);n=len(w);k=np.arange(n,dtype=float)
 y=.45+.18*np.sin(.151*k)+.12*np.cos(1.49*k)+.03*np.sin(2.27*k)
 v=np.cos(.329*k)-.23*np.sin(1.51*k)
 tf=c['tf']
 if c['id']=='allen':
  y=.82*np.sin(.151*k)+.08*np.cos(1.49*k)
  f=lambda t,u:A@u+u-u**3
  jac=lambda t,u:A+sparse.diags(1-3*u*u)
  a=solve_ivp(f,(0,tf),y,method='Radau',jac=jac,rtol=2.5e-13,atol=1e-15,t_eval=[tf])
  b=solve_ivp(f,(0,tf),y,method='DOP853',rtol=2.5e-13,atol=1e-15,t_eval=[tf])
  assert a.success and b.success
  ref=a.y[:,-1];other=b.y[:,-1];rhs=f(0,y);jvp=jac(0,y)@v;methods=['Radau','DOP853']
 else:
  ref=expm_multiply(tf*A,y)
  root=np.sqrt(w);S=root[:,None]*A.toarray()/root[None,:]
  assert np.max(abs(S-S.T))<=1e-9
  lam,Q=eigh((S+S.T)/2);other=(Q@(np.exp(tf*lam)*(Q.T@(root*y))))/root
  rhs=A@y;jvp=A@v;methods=['expm_multiply','weighted_eigh']
 u=float(np.max(abs(ref-other)/(1+abs(ref))))
 assert u<=1e-10,(c['id'],u)
 rows.append({**c,'n':n,'y0':y.tolist(),'direction':v.tolist(),'rhs0':rhs.tolist(),'jvp0':jvp.tolist(),'weights':w.tolist(),'reference':ref.tolist(),'reference_uncertainty_proxy':u,'reference_methods':methods,'conservative':c['id'] not in ['line_d97','mixed3','allen']})
 print(c['id'],n,u,flush=True)
(Path(__import__('sys').argv[1])).write_text(json.dumps({'numpy':np.__version__,'scipy':scipy.__version__,'cases':rows},allow_nan=False,separators=(',',':'))+'\n')
