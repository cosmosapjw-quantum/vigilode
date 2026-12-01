"""Independent represented error matching, work accounting and actual U-stage residual checks."""
from pathlib import Path
from fractions import Fraction as F
import collections,gzip,hashlib,itertools,json,math,statistics as st,subprocess
import numpy as np
from scipy.sparse import coo_matrix
N=Path(__file__).resolve().parent;R=N.parents[2];O=N/'actual01'
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
p=rd(N/'PROTOCOL.json');r=rd(O/'RESULTS.json')
assert r['status']=='BOUNDED_EXECUTION_COMPLETE' and r['population']==len(p['cases'])==8
assert sha(O/'RAW.jsonl.gz')==r['raw_sha256']
assert sha(N/'BUILD.stdout')==r['build_stdout_sha256'] and sha(N/'BUILD.stderr')==r['build_stderr_sha256']
assert all(sha(R/k)==v for k,v in r['inputs_before_after'].items())
raw=[json.loads(l)for l in gzip.open(O/'RAW.jsonl.gz','rt')]
assert len(raw)==r['calls'];assert dict(collections.Counter(x['kind']for x in raw))==r['calls_by_kind']
rec={}
for x in raw:
 if x['exit'] is not None:
  for k in ('stdout','stderr'):assert hashlib.sha256(x[k].encode()).hexdigest()==x[k+'_sha256']
 key=(x['case'],x['kind'],x['arm'],x['tol'],x['rep']);assert key not in rec
 rec[key]=(x,json.loads(x['stdout'])if x['status']=='RETURNED'else None)
f=lambda a:F.from_float(float(a))
def E(y,ref):
 assert len(y)==len(ref)
 return max(abs(f(a)-f(b))/(f(.001)+abs(f(b)))for a,b in zip(y,ref))
def near(a,b):return math.isclose(float(a),float(b),rel_tol=3e-12,abs_tol=1e-17)
def good(x,c):
 if x is None:return False
 y=x['result'];return y.get('success')and y.get('end_t')==c['T']and len(y['endpoint'])==math.prod(c['shape'])and y['attempts']==y['accepted']+y['rejected']and all(math.isfinite(v)for v in y['endpoint'])
def work(x):
 c=x['result']['work'];q=x['defect'];a=x['pc_work']
 assert c['jvp_calls']==x['actual_jvp'] and c['rhs_calls']==x['actual_rhs']
 assert c['preconditioner_apps']==a['applications']==c.get('preconditioner_vectors',0)
 assert c['linear_solves']==x['stage_solves']['completed_solves']
 assert q['trials']==sum(q['admitted'])+q['warm_fallbacks']+q['cold_fallbacks']
 assert q['applications']==q['residual_checks']<=c['preconditioner_apps']
 assert q['trials']==(c['linear_solves']if x['arm']in ('dc1','dc2')else 0)
 if x['arm']in ('dc1','dc2'):
  cap=2 if x['arm']=='dc1'else 3
  assert q['applications']==sum((i+1)*v for i,v in enumerate(q['admitted']))+cap*(q['warm_fallbacks']+q['cold_fallbacks'])
  assert not any(q['admitted'][cap:])
cf=rd(R/'fixtures/rodas5p_coefficients_snapshot.json')
gamma=float(cf['gamma']);AA=np.array(cf['A'],float);CC=np.array(cf['C'],float)
# Independent difference-first face action and magnitude scales, not the
# driver's row-sum arithmetic. Compare with explicit roundoff diagnostic.
def stage_check(c,s,x):
 sh=c['shape'];n=math.prod(sh);ids=np.arange(n)
 coords=[(ids//math.prod(sh[:a]))%m for a,m in enumerate(sh)]
 a=np.where(sum(v>=m//2 for v,m in zip(coords,sh))%2==0,2/(c['K']+1),2*c['K']/(c['K']+1))
 q=c['q_scale']*np.where(coords[0]<sh[0]//2,1.125,1.875)
 ii=[];jj=[];gg=[];wall=np.zeros(n)
 for k,m in enumerate(sh):
  rate=c['D']*(m+1)**2;i=ids[coords[k]+1<m];j=i+math.prod(sh[:k]);ii.append(i);jj.append(j);gg.append(rate*(a[i]+a[j])/2)
  wall+=rate*a*((coords[k]==0).astype(float)+(coords[k]==m-1))
 i=np.concatenate(ii);j=np.concatenate(jj);g=np.concatenate(gg)
 A=coo_matrix((np.concatenate([-g,g,g,-g,-wall-.5]),(np.concatenate([i,i,j,j,ids]),np.concatenate([i,j,i,j,ids]))),shape=(n,n)).tocsc()
 A.sum_duplicates();A.sort_indices();absA=abs(A)
 def diffuse(v):
  z=g*(v[i]-v[j]);o=-(wall+.5)*v
  np.add.at(o,i,-z);np.add.at(o,j,z);return o
 y=np.array(s['y0']);U=np.array(x['result']['stages']);assert U.shape==(8,n)
 hg=x['h']*gamma;records=x['result']['stage_records'];assert len(records)==8
 worst=0.;worst_slack=0.;worst_native=0.
 for k in range(8):
  v=y.copy();vabs=abs(y).copy();b_mix=np.zeros(n);mix_abs=np.zeros(n)
  for l in range(k):
   v+=AA[k,l]*U[l];vabs+=abs(AA[k,l])*abs(U[l])
   b_mix+=gamma*CC[k,l]*U[l];mix_abs+=abs(gamma*CC[k,l])*abs(U[l])
  b=hg*(diffuse(v)+q*v*(1-v))+b_mix
  jv=diffuse(U[k])+q*(1-2*y)*U[k]
  residual=b-(U[k]-hg*jv)
  # A scale-based diagnostic allowance (not rigorous floating enclosure).
  scale=abs(hg)*(absA@vabs+abs(q)*vabs*(1+vabs)+absA@abs(U[k])+abs(q)*(1+2*abs(y))*abs(U[k]))+mix_abs+abs(U[k])
  slack=512*np.finfo(float).eps*np.linalg.norm(scale)
  rr=float(np.linalg.norm(residual));target=max(abs(gamma)*1e-14,1e-10*float(np.linalg.norm(b)))
  assert records[k]['stage']==k and records[k]['residual_norm']<=records[k]['threshold']
  assert abs(target-records[k]['threshold'])<=1e-10*slack+1e-28
  assert rr<=target+slack,(c['id'],x['arm'],x['h'],k,rr,target,slack)
  worst=max(worst,rr/target);worst_slack=max(worst_slack,slack/target);worst_native=max(worst_native,records[k]['residual_norm']/records[k]['threshold'])
 return worst,worst_slack,worst_native
arms=p['arms'];out=[];diag=[];references=0
for row,c in zip(r['rows'],p['cases']):
 assert all(row[k]==v for k,v in c.items())
 i=c['id'];s=rec.get((i,'source','source',1e-6,0),(None,None))[1];ref=rec.get((i,'reference','reference',None,0),(None,None))[1]
 if s is None or ref is None:
  assert row['status']in ('SOURCE_UNAVAILABLE','REFERENCE_UNAVAILABLE');continue
 assert rd(O/('source_'+i+'.json'))==s
 assert all(s[k]==c[k]==ref[k]for k in ('shape','K','D','T','q_scale'))
 assert max(ref['native_action_backward_scaled'])<1e-13 and len(ref['runs'])==3
 references+=len(ref['runs']);y=ref['endpoints'][1];d=max(E(v,y)for v in ref['endpoints']);assert near(d,ref['proxy'])
 if d>f(p['target'])/100:assert row['status']=='REFERENCE_PROXY_TOO_LARGE';continue
 for h,a in itertools.product([1e-6,.01,.04],arms):
  _,x=rec[i,'stage',a+'@'+str(h),1e-6,0]
  stored=next(z for z in row['stage_diagnostics']if z['arm']==a and z['h']==h)
  assert stored['success']==bool(x and x['result']['success'])
  if stored['success']:
   work(x);worst,slack,native=stage_check(c,s,x)
   diag.append({'case':i,'arm':a,'h':h,'max_external_residual_ratio':worst,'max_roundoff_allowance_ratio':slack,'max_native_ratio':native,'defect':x['defect'],'work':x['result']['work']})
 cal={}
 for a,t in itertools.product(arms,p['rtols']):
  _,v=rec[i,'calibration',a,t,0];er=E(v['result']['endpoint'],y)if good(v,c)else None
  if er is not None:work(v)
  cal[a,t]=(er,v);stored=next(q for q in row['calibration']if q['arm']==a and q['rtol']==t)
  assert (er is None and stored['E']is None)or near(er,stored['E'])
 combos=[]
 for ts in itertools.product(p['rtols'],repeat=len(arms)):
  es=[cal[a,t][0]for a,t in zip(arms,ts)]
  if any(e is None for e in es):continue
  lo=min(es)-d;hi=max(es)+d
  if lo>0 and hi<=f(p['target'])and hi/lo<=F(5,4):combos.append((-lo,hi/lo,ts))
 if not combos:assert row['status']=='UNMATCHED';continue
 _,ratio,ts=min(combos);assert dict(zip(arms,ts))==row['matched_rtols'] and near(ratio,row['matched_ratio'])
 if row['status']=='INCOMPLETE_TIMING':continue
 assert row['status']=='MATCHED_DIAGNOSTIC'
 blocks=[];order0=row['orders'][0]
 for j in range(5):
  assert row['orders'][j]==order0[j:]+order0[:j]
  b={}
  for a in arms:
   tol=row['matched_rtols'][a];x,v=rec[i,'timed',a,tol,j];assert good(v,c);work(v)
   assert all(v[k]==cal[a,tol][1][k]for k in ('result','defect','pc_work','stage_solves','actual_rhs','actual_jvp'))
   b[a]=x['cpu_s'];assert b[a]>0
  assert b==row['blocks'][j];blocks.append(b)
 med={a:st.median(b[a]for b in blocks)for a in arms};assert med==row['CPU_median_s']
 for a in ('dc1','dc2'):
  for base in ('p2','pc','pc_reuse'):assert near(st.median(b[base]/b[a]for b in blocks),row['paired_speedup'][a][base])
 out.append({'id':i,'family':c['family'],'ratio':float(ratio),'reference_proxy':float(d),'paired_speedup':row['paired_speedup']})
for name,z in r['groups'].items():
 a=[x for x in out if name=='all'or x['family']==name];assert len(a)==z['matched']
 if a:
  for m in ('dc1','dc2'):
   for base in ('p2','pc','pc_reuse'):
    q=[x['paired_speedup'][m][base]for x in a]
    assert near(st.median(q),z['speedup'][m][base]['median']) and near(math.exp(st.mean(math.log(x)for x in q)),z['speedup'][m][base]['geomean'])
data={'status':'PASS_SCOPED_REPLAY','records':len(raw),'matched_cases':out,'stage_diagnostics':diag,'independent_stage_checks':8*len(diag),'reference_integrations':references,'scope':'External difference-first reconstruction of all actual U-stage residuals with explicit scaled roundoff allowance, exact represented endpoint metrics, callback/work and paired timing replay. No rigorous floating-point certificate.'}
(N/'AUDIT.json').write_text(json.dumps(data,indent=2)+'\n')
print('PASS_SCOPED_REPLAY',len(raw),'records',len(out),'matched cases',len(diag)*8,'external stage checks',references,'reference integrations')
