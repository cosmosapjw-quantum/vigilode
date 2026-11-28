"""Supplementary spectrum of the represented exact line splitting, not a GMRES bound."""
import json,pathlib,runpy,numpy as np
from scipy import linalg,sparse
P=pathlib.Path(__file__).resolve().parent
matrix=runpy.run_path(str(P.parent/'vigilode_vr1a_matched_error_20261129'/'reference.py'))['matrix']
cases=json.loads((P/'REFERENCES.json').read_text())['cases']
gamma=.21193756319429014;s=1/(.02*gamma)
rows=[]
for c in cases:
 A,w=matrix(c);n=len(w);y=np.array(c['y0'])
 if c['id']=='allen':A=A+sparse.diags(1-3*y*y)
 W=s*sparse.eye(n)-A;W=W.tocoo()
 cells=c['cells'][::-1] if c['id']=='sphere' else c['cells']
 root=np.sqrt(w);Ws=(root[:,None]*W.toarray())/root[None,:]
 assert np.max(abs(Ws-Ws.T))<=1e-8
 for ax,m in enumerate(cells):
  stride=int(np.prod(cells[:ax]));i=W.row;j=W.col
  mask=(i-(i//stride%m)*stride)==(j-(j//stride%m)*stride)
  M=sparse.coo_matrix((W.data[mask],(i[mask],j[mask])),shape=W.shape).toarray()
  Ms=root[:,None]*M/root[None,:]
  assert np.max(abs(Ms-Ms.T))<=1e-8
  ev=linalg.eigvalsh((Ws+Ws.T)/2,(Ms+Ms.T)/2)
  assert ev[0]>0
  r=dict(case=c['id'],axis=ax,lambda_min=float(ev[0]),lambda_max=float(ev[-1]),eigenvalue_ratio=float(ev[-1]/ev[0]),max_abs_lambda_minus_one=float(max(abs(ev-1))))
  rows.append(r);print(r,flush=True)
(P/'LINE_SPECTRUM.json').write_text(json.dumps(dict(shift=s,scope='initial state/h0 weighted symmetric generalized eigenproblem, not Euclidean GMRES convergence bound',rows=rows),indent=2)+'\n')
