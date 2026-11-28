from pathlib import Path
import json,runpy,numpy as np,scipy
from scipy.linalg import eigh
from scipy.sparse.linalg import expm_multiply
P=Path(__file__).resolve().parent
old=P.parent/'vigilode_vr1a_matched_error_20261129'
prior=json.loads((old/'REFERENCES.json').read_text())
matrix=runpy.run_path(str(old/'reference.py'))['matrix']
cases=[
 dict(id='line1',cells=[96],lengths=[1.],D=[.2],bc=['P'],tf=.12),
 dict(id='aniso_x',cells=[48,16],lengths=[1.,1.],D=[1.,.001],bc=['P','N'],tf=.12),
 dict(id='aniso_y',cells=[16,48],lengths=[1.,1.],D=[.001,1.],bc=['P','N'],tf=.12),
]
rows=list(prior['cases'])
for c in cases:
 A,w=matrix(c);n=len(w);k=np.arange(n,dtype=float)
 y=.5+.2*np.sin(.137*k)+.15*np.cos(1.73*k)+.04*np.sin(2.71*k)
 v=np.cos(.317*k)-.2*np.sin(1.83*k)
 ref=expm_multiply(c['tf']*A,y)
 S=A.toarray();assert np.max(abs(S-S.T))<=1e-10
 lam,Q=eigh(S);other=Q@(np.exp(c['tf']*lam)*(Q.T@y))
 u=float(np.max(abs(ref-other)/(1+abs(ref))))
 assert u<=1e-10,(c['id'],u)
 rows.append({**c,'n':n,'y0':y.tolist(),'direction':v.tolist(),'rhs0':(A@y).tolist(),'jvp0':(A@v).tolist(),'weights':w.tolist(),'reference':ref.tolist(),'reference_uncertainty_proxy':u,'reference_methods':['expm_multiply','dense_eigh'],'conservative':True})
 print(c['id'],n,u,flush=True)
(P/'REFERENCES.json').write_text(json.dumps({'numpy':np.__version__,'scipy':scipy.__version__,'cases':rows},allow_nan=False,separators=(',',':'))+'\n')
