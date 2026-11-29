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
 dict(id='line_p129',cells=[33],lengths=[1.2],D=[.02],bc=['P'],tf=.12),
 dict(id='line_d97',cells=[121],lengths=[1.3],D=[.35],bc=['D'],tf=.12),
 dict(id='aspect_x',cells=[25,17],lengths=[1.,1.3],D=[.16,.025],bc=['P','N'],tf=.08),
 dict(id='aspect_y',cells=[15,27],lengths=[1.3,1.],D=[.025,.17],bc=['N','P'],tf=.08),
 dict(id='periodic2',cells=[25,21],lengths=[1.3,1.],D=[.07,.07],bc=['P','P'],tf=.12),
 dict(id='mixed3',cells=[10,9,5],lengths=[1.1,.8,.9],D=[.13,.09,.12],bc=['P','N','D'],tf=.12),
 dict(id='sphere',cells=[16,32],radius=1.2,D=[.18],tf=.12),
 dict(id='allen',cells=[93],lengths=[1.],D=[.045],bc=['N'],tf=.25),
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
