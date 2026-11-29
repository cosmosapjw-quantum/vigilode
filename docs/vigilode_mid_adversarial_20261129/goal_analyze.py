"""Independent numeric oracle on exact native edge-row inputs; not an interval reference."""
from pathlib import Path
import json,math,collections,statistics as S
import numpy as np,scipy
from scipy.sparse import csr_matrix
from scipy.sparse.linalg import expm_multiply
from scipy.linalg import expm
P=Path(__file__).resolve().parent
def read(tag):return [json.loads(l.split(' ',1)[1]) for l in (P/'mid_goal_stress.log').read_text().splitlines() if l.startswith(tag+' ')]
sources=read('VR4A_SOURCE');runs=read('VR4A_RUN');setup=read('VR4A_SETUP');alloc=read('VR4A_ALLOC');forward=read('VR4A_FORWARD')
assert len(sources)==3
names=['mass','mode','mix','local'];ref={};sourcechecks=[]
for c in sources:
 n=c['n'];a=np.zeros((n,n))
 for i,edges in enumerate(c['rows']):
  for j,r in edges:
   assert r>=0
   if i!=j:a[i,j]+=r;a[i,i]-=r
 v=np.array(c['direction']);got=a@v;err=np.max(abs(got-c['rhs']))/max(1,np.max(abs(got)))
 assert err<=1e-12
 u=np.array(c['initial']).reshape(8,n).T;goal=np.array(c['goals']);t=c['duration']
 # Two independently implemented matrix exponential algorithms.
 y=expm_multiply(csr_matrix(t*a),u);d=expm(t*a)@u
 z=goal@y;zz=goal@d
 # conservative discrepancy proxy: direct goal diff plus scaled state diff and dot roundoff allowance
 proxy=abs(z-zz)+abs(goal)@abs(y-d)+32*np.finfo(float).eps*(abs(goal)@np.maximum(abs(y),abs(d)))
 ref[c['case']]=(z,proxy)
 sourcechecks.append({'case':c['case'],'rhs_relative':float(err),'reference_state_maxdiff':float(np.max(abs(y-d))),'goal_proxy_max':float(np.max(proxy)),'reference_goals':z.tolist(),'proxy':proxy.tolist()})
def groups(rows,keys):
 d=collections.defaultdict(list)
 for r in rows:d[tuple(r[k]for k in keys)].append(r)
 return d
gs=groups(runs,['case','goal','k','budget','arm']);fa=groups(forward,['case','ic','rtol','arm'])
setup={r['case']:r for r in setup};alloc={tuple(x[k]for k in ['case','goal','k','budget','arm']):x for x in alloc}
pts=[];overlap=0;checks=0;bad=[]
for key,v in sorted(gs.items()):
 case,goal,k,budget,arm=key;ok=len(v)==3 and all(x['ok']for x in v);parity=ok and all(x['parity']for x in v[1:])
 q=dict(zip(['case','goal','k','budget','arm'],key));q.update(ok=ok,parity=parity,median_ns=S.median(x['ns']for x in v),allocation=alloc[key])
 if ok:
  r=v[0];q.update(receipt=r['receipt'],intervals=r['intervals'],mid_bound=r['mid_bound'],all_admitted=r['receipt']['accepted']==k)
  z,u=ref[case];j=names.index(goal);err=[]
  for b,(iv,(m,e)) in enumerate(zip(r['intervals'],r['mid_bound'])):
   actual=float(z[j,b]);proxy=float(u[j,b]);yes=iv[0]<=actual+proxy and iv[1]>=actual-proxy
   checks+=1;overlap+=yes
   if not yes:bad.append((key,b,iv,actual,proxy))
   err.append(abs(m-actual))
   assert e>=0 and math.isfinite(e)
  q['oracle_error_max']=max(err)
  q['cold_conservative_ns']=q['median_ns']+setup[case]['combined_setup_ns']
 pts.append(q)
# Actual forward comparison: one endpoint gives all 4 goals. Aggregate k=1 or 8 times,
# min observed per-arm tolerance satisfying numerical proxy (not a certificate).
fpts=[]
for key,v in sorted(fa.items()):
 case,ic,tol,arm=key;ok=len(v)==3 and all(x['ok']for x in v)
 r=v[0];q=dict(zip(['case','ic','rtol','arm'],key));q.update(ok=ok,median_ns=S.median(x['ns']for x in v))
 if ok:
  z,u=ref[case];q.update(goals=r['goals'],errors=(abs(np.array(r['goals'])-z[:,ic])+u[:,ic]).tolist(),work=r['work'],driver=r['driver'],parity=all(x['goals']==r['goals']and x['work']==r['work']for x in v))
 fpts.append(q)
matches=[]
for case,goal,k,budget in sorted({(x['case'],x['goal'],x['k'],x['budget']) for x in pts}):
 p=[x for x in pts if (x['case'],x['goal'],x['k'],x['budget'])==(case,goal,k,budget)]
 selected={x['arm']:x for x in p if x.get('all_admitted') and x['parity']}
 f={}
 for a in ['P1','FFT']:
  good=[]
  for tol in [1e-3,1e-5,1e-7,1e-9]:
   rr=[x for x in fpts if x['case']==case and x['arm']==a and x['rtol']==tol and x['ic']<k]
   if len(rr)==k and all(x['ok'] and x['parity'] and x['errors'][names.index(goal)]<=budget for x in rr):
    good.append({'rtol':tol,'ns':sum(x['median_ns']for x in rr),'max_proxy_error':max(x['errors'][names.index(goal)]for x in rr),'jvp':sum(x['work']['jvp_calls'] for x in rr),'rhs':sum(x['work']['rhs_calls']for x in rr)})
  f[a]=min(good,key=lambda r:r['ns']) if good else None
 matches.append({'case':case,'goal':goal,'k':k,'budget':budget,'direct':{a:{'ns':x['median_ns'],'cold_conservative_ns':x['cold_conservative_ns'],'actions':x['receipt']['actions'],'fallback':x['receipt']['fallback'],'bound':x['receipt']['max_bound']}for a,x in selected.items()},'forward':f})
summary={}
for a in ['SINGLE','POISSON','REPEAT','MULTI','AUTO']:
 q=[x for x in pts if x['arm']==a];accepted=[x for x in q if x.get('all_admitted')];pairs=[(m['direct'][a],m['forward']['FFT'])for m in matches if a in m['direct']and m['forward']['FFT']]
 summary[a]={'groups':len(q),'finite':sum(x['ok']for x in q),'accepted':len(accepted),'parity':sum(x['parity']for x in q),'zero_alloc':sum(x['allocation']['ok']and x['allocation']['allocation']['requests']==0 for x in q),'fallbacks':sum(x.get('receipt',{}).get('fallback',False)for x in q),'matched_fft':len(pairs),'median_speedup_fft':S.median(y['ns']/x['ns']for x,y in pairs)if pairs else None,'median_cold_speedup_fft':S.median(y['ns']/x['cold_conservative_ns']for x,y in pairs)if pairs else None}
 print(a,summary[a])
print('COUNTS',len(runs),len(gs),len(alloc),len(forward),len(fa),'overlap',overlap,checks,'bad',bad[:3])
for m in matches:
 if m['k']==8 and m['budget']==1e-10:print('MATCH',m)
out={'scope':'direct goal interval for represented L; forward and reference proxy numerical only; setup conservatively charged once per independent query group','counts':{'runs':len(runs),'groups':len(gs),'alloc':len(alloc),'forward':len(forward),'forward_groups':len(fa),'overlap':int(overlap),'checks':checks},'sources':sourcechecks,'setups':setup,'summary':summary,'points':pts,'forward_points':fpts,'matches':matches,'reference_mismatches':bad,'versions':{'numpy':np.__version__,'scipy':scipy.__version__}}
(P/'GOAL_RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
