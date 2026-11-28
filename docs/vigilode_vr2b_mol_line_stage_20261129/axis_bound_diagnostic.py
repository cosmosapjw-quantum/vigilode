"""Post-measurement structural diagnostic, not a validated selector."""
import json,pathlib,runpy,numpy as np
from scipy import sparse
P=pathlib.Path(__file__).resolve().parent
matrix=runpy.run_path(str(P.parent/'vigilode_vr1a_matched_error_20261129'/'reference.py'))['matrix']
data=json.loads((P/'REFERENCES.json').read_text())
spectra=json.loads((P/'LINE_SPECTRUM.json').read_text())
s=spectra['shift'];rows=[]
for c in data['cases']:
 A,_=matrix(c);n=A.shape[0];y=np.array(c['y0'])
 if c['id']=='allen':A=A+sparse.diags(1-3*y*y)
 W=(s*sparse.eye(n)-A).tocoo()
 cells=c['cells'][::-1] if c['id']=='sphere' else c['cells']
 diag=abs(W.diagonal())
 for ax,m in enumerate(cells):
  stride=int(np.prod(cells[:ax]));i=W.row;j=W.col
  within=(i-(i//stride%m)*stride)==(j-(j//stride%m)*stride)
  off=(i!=j)
  kept=np.bincount(i[within&off],weights=abs(W.data[within&off]),minlength=n)
  dropped=np.bincount(i[~within&off],weights=abs(W.data[~within&off]),minlength=n)
  margin=diag-kept
  q=float(max(dropped/margin)) if min(margin)>0 else None
  e=next(x for x in spectra['rows'] if x['case']==c['id'] and x['axis']==ax)
  assert q is not None and e['max_abs_lambda_minus_one']<=q+1e-10
  rows.append(dict(case=c['id'],axis=ax,strict_diagonal_dominance_margin=float(min(margin)),row_bound=q,spectral_radius_defect=e['max_abs_lambda_minus_one']))
out={'scope':'post-measurement initial state/h0; exact-arithmetic bound of M^-1 E from represented rows; finite numerical cross-check, not certified rounding or validated router','rows':rows,'proposed_axis':{c['id']:min((r for r in rows if r['case']==c['id']),key=lambda r:r['row_bound'])['axis'] for c in data['cases']}}
(P/'AXIS_BOUND.json').write_text(json.dumps(out,indent=2)+'\n')
print('all',len(rows),'bounds checked; proposal',out['proposed_axis'])
for r in rows: print(r)
