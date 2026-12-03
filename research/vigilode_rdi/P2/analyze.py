from pathlib import Path
import json,hashlib,statistics,math,collections
import numpy as np
p=Path(__file__).resolve().parent;root=p.parents[2]
plan=json.loads((p/'PLAN.json').read_text());rr=json.loads((p/'RUN_RECEIPT.json').read_text())
raw=(p/'RUNS.jsonl').read_bytes();assert hashlib.sha256(raw).hexdigest()==rr['raw_sha256']
rows=[json.loads(l) for l in raw.splitlines()]
assert len(rows)==rr['planned']==144 and len({(x['case'],x['arm'],x['rtol']) for x in rows})==144
hist=json.loads((root/'research/vigilode_rdi/H0/REFERENCES.json').read_text())['cases']
good=[];norm_dis=0.;by_arm={}
for r in rows:
 if r['status']!='success':continue
 y=np.array(r['observations']);c=r['case'];n=r['n']
 if c in hist:
  ref=np.array(hist[c]['reference']);assert r['reference_proxy']==hist[c]['proxy']
 else:
  ref=1+0.2*np.sin(2*np.linspace(0,0.5,11)[:,None]+0.1*np.arange(n)[None,:])
 assert y.shape==ref.shape==(11,n)
 e=np.linalg.norm(y-ref,axis=1)/np.maximum(np.linalg.norm(ref,axis=1),1e-30)
 dis=max(abs(float(e.max())-r['error']),abs(float(e[-1])-r['endpoint']))
 norm_dis=max(norm_dis,dis);assert dis<2e-14
 good.append(r)
 if r['supported']:
  b=r['budget'];assert b['budget_attempts']+b['fallback_attempts']==r['attempts']
  assert b['max_partial_budget_ratio']<=1.+1e-10 and b['min_tol_ratio']<=1.
  assert b['true_residual_checks']<=r['work']['linear_matvecs']
 if r['fallback_original']:assert r['budget']['budget_attempts']==r['budget']['tightened_stages']==0
for arm in plan['arms']:
 a=[x for x in rows if x['arm']==arm];g=[x for x in good if x['arm']==arm];s=[x for x in g if x['supported']]
 by_arm[arm]={'planned':len(a),'statuses':dict(collections.Counter(x['status'] for x in a)),'supported_success':len(s),'fallback_success':sum(x['fallback_original'] for x in g),'iterations':sum(x['work']['linear_iterations'] for x in g),'matvecs':sum(x['work']['linear_matvecs'] for x in g),'budget_attempts':sum(x['budget']['budget_attempts'] for x in g),'budget_fallback_attempts':sum(x['budget']['fallback_attempts'] for x in g),'tightened_stages':sum(x['budget']['tightened_stages'] for x in g),'residual_checks':sum(x['budget']['true_residual_checks'] for x in g),'residual_rejections':sum(x['budget']['residual_rejections'] for x in g),'witness_setup_flops':sum(x['budget']['witness_setup_flops'] for x in g),'max_partial_budget_ratio':max((x['budget']['max_partial_budget_ratio'] for x in s),default=0.),'min_tol_ratio':min((x['budget']['min_tol_ratio'] for x in s),default=1.)}
def small(x):
 return {k:x[k] for k in ('case','arm','rtol','error','endpoint','reference_proxy','wall_seconds','accepted','rejected','supported','fallback_original')}|{'iterations':x['work']['linear_iterations'],'matvecs':x['work']['linear_matvecs'],'linear_solves':x['work']['linear_solves'],'factorizations':x['work']['direct_factorizations'],'budget':x['budget']}
same=[]
for c in plan['cases']:
 for t in plan['rtols']:
  b=next((x for x in good if x['case']==c and x['arm']=='baseline' and x['rtol']==t),None)
  if b is None:continue
  for arm in ['uniform','weighted']:
   x=next((x for x in good if x['case']==c and x['arm']==arm and x['rtol']==t),None)
   if x:
    if x['fallback_original']:
     assert all(x[k]==b[k] for k in ('error','endpoint','observations','accepted','rejected','work'))
    same.append({'case':c,'rtol':t,'arm':arm,'supported':x['supported'],'error_ratio':x['error']/max(b['error'],1e-300),'iterations_delta':x['work']['linear_iterations']-b['work']['linear_iterations'],'matvec_delta':x['work']['linear_matvecs']-b['work']['linear_matvecs'],'time_ratio':x['wall_seconds']/max(b['wall_seconds'],1e-30),'accepted_delta':x['accepted']-b['accepted'],'rejected_delta':x['rejected']-b['rejected']})
front=[];pairs=[]
for c in plan['cases']:
 for target in plan['targets']:
  pool=[x for x in good if x['case']==c and x['error']+x['reference_proxy']<=target and x['reference_proxy']<=target/100]
  for arm in plan['arms']:
   ar=[x for x in pool if x['arm']==arm]
   front.append({'case':c,'target':target,'arm':arm,'best':small(min(ar,key=lambda x:x['wall_seconds'])) if ar else None,'timing':'single sample, not a strict-match claim'})
  for arm in ['uniform','weighted']:
   for ctrl in ['baseline','direct']:
    candidates=[]
    for x in [q for q in pool if q['arm']==arm]:
     for b in [q for q in pool if q['arm']==ctrl]:
      lo=min(x['error']-x['reference_proxy'],b['error']-b['reference_proxy'])
      hi=max(x['error']+x['reference_proxy'],b['error']+b['reference_proxy'])
      if lo>0 and hi/lo<=1.25:candidates.append((-lo,hi/lo,x['rtol'],b['rtol'],x,b))
    select=min(candidates,key=lambda q:q[:4]) if candidates else None
    pairs.append({'case':c,'target':target,'candidate':arm,'control':ctrl,'pair':{'ratio':select[1],'candidate':small(select[4]),'control':small(select[5])} if select else None})
supported_pairs=[x for x in pairs if x['pair'] and x['pair']['candidate']['supported']]
out={'status':'PASS_FINITE_ASSERTIONS','planned_rows':len(rows),'statuses':rr['statuses'],'metric_rechecks':len(good),'max_metric_disagreement':norm_dis,'by_arm':by_arm,'same_nominal':same,'strict_pairs':pairs,'strict_count':sum(x['pair'] is not None for x in pairs),'supported_strict_count':len(supported_pairs),'best_under_ceiling':front,'limitations':['No relaxation relative to original tolerance, bound is absolute and deliberately conservative.','True-residual check ordinary floating arithmetic, not roundoff-enclosed.','Historical nonlinear rows are deterministic fallback, not candidate effectiveness.','Timing single sample except selected paired diagnostic.','No holdout; no general stiff qualification.']}
(p/'ANALYSIS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('counts',out['statuses'],'metric',norm_dis,'strict',out['strict_count'],'supported',len(supported_pairs))
print(json.dumps(by_arm,indent=2))
for arm in ('uniform','weighted'):
 s=[x for x in same if x['supported'] and x['arm']==arm]
 print(arm,'supported nominal',len(s),'matvec delta median',statistics.median(x['matvec_delta'] for x in s),'time median',statistics.median(x['time_ratio'] for x in s),'iteration lower',sum(x['iterations_delta']<0 for x in s),'error lower',sum(x['error_ratio']<1 for x in s))
for x in supported_pairs:
 q=x['pair'];a,b=q['candidate'],q['control']
 print('PAIR',x['case'],x['target'],x['candidate'],x['control'],a['rtol'],b['rtol'],a['error'],b['error'],a['matvecs'],b['matvecs'],a['wall_seconds']/max(b['wall_seconds'],1e-30))
