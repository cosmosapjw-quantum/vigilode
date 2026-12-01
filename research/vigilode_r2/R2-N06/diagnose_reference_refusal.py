"""Read-only arithmetic diagnosis of original source-check failure.
No new endpoint reference, tolerance relaxation, or qualification rerun."""
from pathlib import Path
import json,hashlib,math,numpy as np
from scipy.sparse import coo_matrix,diags
N=Path(__file__).resolve().parent
O=N/'campaign01'
rows=[]
for nt,np0 in [(64,128),(96,192)]:
 src=O/f'source_candidate_{nt}.stdout'
 a=json.loads(src.read_text()); n=nt*np0;ix=np.arange(n);row=ix//np0;col=ix%np0
 dt=math.pi/nt;dp=math.tau/np0;y=np.array(a['y0']);area=np.array(a['area'])
 theta=(row+.5)*dt;phi=col*dp
 coef=1+.8*np.sin(2*phi+1)*np.sin(theta)+.15*np.cos(3*theta)
 east=row*np0+(col+1)%np0;si=ix[row+1<nt];sj=si+np0
 eg=.5*(coef+coef[east])*dt/(np.sin(theta)*dp)
 sg=.5*(coef[si]+coef[sj])*np.sin((row[si]+1)*dt)*dp/dt
 i=np.concatenate([ix,si]);j=np.concatenate([east,sj]);g=np.concatenate([eg,sg])
 A=coo_matrix((np.concatenate([-g/area[i],g/area[i],g/area[j],-g/area[j]]),(np.concatenate([i,i,j,j]),np.concatenate([i,j,i,j]))),shape=(n,n)).tocsc()
 A.sum_duplicates();A.sort_indices()
 J=A+diags(1.5*(1-2*y),format='csc')
 def rel(x,z):return float(np.max(np.abs(x-z))/max(1.,float(np.max(np.abs(x)))))
 rhs=A@y+1.5*y*(1-y);jn=[J@np.array(v)for v in a['directions']]
 re=rel(rhs,np.array(a['rhs']));je=[rel(x,np.array(z))for x,z in zip(jn,a['jvps'])]
 K=diags(area)@A;skew=K-K.T
 sk=float(np.max(np.abs(skew.data)))if skew.nnz else 0.
 mass=float(np.max(np.abs(area@A)));null=float(np.max(np.abs(A@np.ones(n))))
 actual={'rhs_rel':re,'jvp_rel_max':max(je),'skew':sk,'mass':mass,'null':null}
 limits={'rhs_rel':5e-10,'jvp_rel_max':5e-12,'skew':1e-11,'mass':1e-10,'null':1e-7}
 failed=[k for k in actual if not actual[k]<limits[k]]
 assert failed
 # Independent flux form evaluates differences before dividing by area;
 # no cancellation of separately rounded large diagonal/offdiagonal terms.
 def flux(v):
  out=np.zeros(n);z=g*(v[i]-v[j]);np.add.at(out,i,-z/area[i]);np.add.at(out,j,z/area[j]);return out
 def absolute(x,z):return float(np.max(np.abs(x-z)))
 rflux=flux(y)+1.5*y*(1-y)
 jflux=[flux(np.array(v))+1.5*(1-2*y)*np.array(v)for v in a['directions']]
 # Residual relative to componentwise matrix action scale: diagnostic only.
 absJ=abs(J);absA=abs(A)
 mat_scale=float(np.max(absA@np.abs(y)+np.abs(1.5*y*(1-y))))
 j_scale=[float(np.max(absJ@np.abs(v)))for v in a['directions']]
 out={'nt':nt,'np':np0,'original_checks':actual,'original_limits':limits,'failed_original_checks':failed,'matrix_rhs_max_abs':absolute(rhs,a['rhs']),'matrix_jvp_abs':[absolute(x,z)for x,z in zip(jn,a['jvps'])],'matrix_jvp_rel':je,'flux_rhs_rel':rel(rflux,np.array(a['rhs'])),'flux_jvp_rel':[rel(x,np.array(z))for x,z in zip(jflux,a['jvps'])],'matrix_vs_flux_rhs_abs':absolute(rhs,rflux),'matrix_vs_flux_jvp_abs':[absolute(x,z)for x,z in zip(jn,jflux)],'matrix_action_scale_rhs':mat_scale,'matrix_action_scale_jvp':j_scale,'matrix_action_backward_scaled_jvp':[absolute(x,z)/max(1,s)for x,z,s in zip(jn,a['jvps'],j_scale)],'source_sha256':hashlib.sha256(src.read_bytes()).hexdigest(),'scope':'diagnostic only; original reference refusal retained; no new reference solver run or match'}
 rows.append(out);print(json.dumps(out,indent=2),flush=True)
(N/'REFERENCE_REFUSAL_DIAGNOSTICS.json').write_text(json.dumps({'status':'ORIGINAL_REFUSAL_RETAINED','rows':rows,'no_new_integration':True},indent=2)+'\n')
