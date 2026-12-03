from pathlib import Path
import json,hashlib,math,statistics,collections
import numpy as np
from scipy.linalg import expm
p=Path(__file__).resolve().parent;root=p.parents[2]
plan=json.loads((p/'PLAN.json').read_text());rr=json.loads((p/'RUN_RECEIPT.json').read_text())
raw=(p/'RUNS.jsonl').read_bytes();assert hashlib.sha256(raw).hexdigest()==rr['raw_sha256']
rows=[json.loads(l) for l in raw.splitlines()]
assert len(rows)==rr['planned']==258 and len({(x['mode'],x['case'],x['arm'],x.get('rtol'),x.get('steps')) for x in rows})==258
ref=json.loads((p/'REFERENCES.json').read_text())['cases'];hist=json.loads((root/'research/vigilode_rdi/H0/REFERENCES.json').read_text())['cases']
def err(y,ref):
 return np.linalg.norm(y-ref,axis=1)/np.maximum(np.linalg.norm(ref,axis=1),1e-30)
def exact(c,t):
 t=np.array(t)
 if c=='NC2':
  A=np.array(ref[c]['A']);L=np.array(ref[c]['L']);y=np.array(ref[c]['initial']);return np.array([expm((A+L)*s)@y for s in t])
 return np.column_stack([1+.2*np.sin(3*t),.7+.1*np.cos(2*t)])
def work(r):
 w=r['work'];return {'rhs':w['rhs_calls'],'jvp':w['jvp_calls'],'operator_actions':w['linear_matvecs']+w.get('recycle_refresh_matvecs',0)+w.get('diagnostic_matvecs',0),'solves':w['linear_solves'],'factors':w['direct_factorizations'],'iterations':w['linear_iterations'],'pc':w['preconditioner_apps']}
fixed=[];good=[];maxdis=0.;invalid=[]
for r in rows:
 if r['status']!='success':invalid.append({k:r.get(k) for k in ['mode','case','arm','rtol','steps','status','message','attempts','accepted','rejected']});continue
 if r['mode']=='fixed':
  t=np.array(r['times']);y=np.array(r['observations']);tl=np.array(r['local_times']);yl=np.array(r['local_observations'])
  assert len(t)==12 and len(tl)==3 and y.shape==(12,2) and yl.shape==(3,2)
  e=err(y,exact(r['case'],t));el=err(yl,exact(r['case'],tl))
  assert r['accepted']==r['steps'] and r['graph']['completed_graphs']==r['steps']
  assert r['work']['rhs_calls']==17*r['steps'] and r['work']['linear_solves']==15*r['steps']
  assert r['graph']['residual_checks']==15*r['steps'] and r['graph']['residual_refusals']==0
  fixed.append({'case':r['case'],'arm':r['arm'],'steps':r['steps'],'h':r['h'],'global_error':float(e.max()),'endpoint':float(e[-1]),'offgrid':float(e[1:-1].max()),'local_endpoint':float(el[-1]),'local_dense':float(el[1]),'work':work(r),'graph':r['graph']})
 else:
  v=(ref|hist)[r['case']];y=np.array(r['observations']);x=np.array(v['reference']);assert y.shape==x.shape==(11,r['n'])
  e=err(y,x);delta=max(abs(float(e.max())-r['error']),abs(float(e[-1])-r['endpoint']));maxdis=max(maxdis,delta);assert delta<2e-14 and r['reference_proxy']==v['proxy']
  if r['arm'] in ['rich','fine']:
   g=r['extra']['graph'];assert g['completed_graphs']>=r['accepted'];assert g['max_residual_over_target']<=1.
   assert g['residual_checks']<=r['work']['linear_matvecs']
   assert g['completed_graphs']*15<=g['residual_checks'] and g['completed_graphs']*17<=r['work']['rhs_calls']
   assert g['shared_start_reuses']>=g['completed_graphs']
   assert r['times'][-1]==r['extra']['final_time'] and r['observations'][-1]==r['extra']['final_state']
  good.append(r)
ladders=[]
for c in ['NC2','NL2','PR2']:
 for a in ['rich','fine']:
  x=sorted([r for r in fixed if r['case']==c and r['arm']==a],key=lambda r:r['steps'])
  assert len(x)==6
  slopes={}
  for k in ['global_error','endpoint','offgrid','local_endpoint','local_dense']:
   slopes[k]=[math.log2(u[k]/v[k]) if min(u[k],v[k])>1e-30 else None for u,v in zip(x,x[1:])]
  ladders.append({'case':c,'arm':a,'points':x,'slopes':slopes})
def small(r):
 return {k:r[k] for k in ['case','arm','rtol','error','endpoint','reference_proxy','wall_seconds','accepted','rejected','peak_rss_kib','extra']}|{'work':work(r)}
pairs=[];front=[];same=[]
for c in plan['training_cases']:
 controls=plan['controls']+(['k1'] if c.startswith('IMEX-') else [])
 for t in plan['rtols']:
  for arm in ['rich','fine']:
   x=next((q for q in good if (q['case'],q['arm'],q['rtol'])==(c,arm,t)),None)
   b=next((q for q in good if (q['case'],q['arm'],q['rtol'])==(c,'ark43',t)),None)
   if x and b:same.append({'case':c,'arm':arm,'rtol':t,'time_ratio':x['wall_seconds']/max(b['wall_seconds'],1e-30),'error_ratio':x['error']/max(b['error'],1e-300),'solves_ratio':work(x)['solves']/max(work(b)['solves'],1)})
 for target in plan['targets']:
  pool=[x for x in good if x['case']==c and x['error']+x['reference_proxy']<=target and x['reference_proxy']<=target/100]
  for arm in ['rich','fine']+controls:
   xx=[x for x in pool if x['arm']==arm]
   front.append({'case':c,'target':target,'arm':arm,'best':small(min(xx,key=lambda r:r['wall_seconds'])) if xx else None})
  for a in ['rich','fine']:
   for ctrl in controls:
    sel=[]
    for x in [q for q in pool if q['arm']==a]:
     for b in [q for q in pool if q['arm']==ctrl]:
      lo=min(x['error']-x['reference_proxy'],b['error']-b['reference_proxy'])
      hi=max(x['error']+x['reference_proxy'],b['error']+b['reference_proxy'])
      if lo>0 and hi/lo<=1.25:sel.append((-lo,hi/lo,x['rtol'],b['rtol'],x,b))
    s=min(sel,key=lambda q:q[:4]) if sel else None
    pairs.append({'case':c,'target':target,'candidate':a,'control':ctrl,'pair':{'ratio':s[1],'candidate':small(s[4]),'control':small(s[5])} if s else None})
byarm={}
for arm in ['rich','fine','ark43','ark548','rodas','composite','dopri5','k1']:
 xs=[x for x in rows if x['mode']=='adaptive' and x['arm']==arm]
 byarm[arm]={'statuses':dict(collections.Counter(x['status'] for x in xs)),'work':{k:sum(work(x)[k] for x in xs if 'work' in x) for k in work(next(q for q in good if q['arm']==arm))}}
 if arm in ['rich','fine']:
  byarm[arm]['graph_totals']={k:sum(x['extra']['graph'].get(k,0) for x in xs if 'extra' in x) for k in ['completed_graphs','shared_start_reuses','residual_checks','residual_refusals','discarded_trials']}
  byarm[arm]['max_residual_over_target']=max(x['extra']['graph']['max_residual_over_target'] for x in xs if 'extra' in x)
out={'status':'PASS_FINITE_ASSERTIONS','statuses':rr['statuses'],'fixed_rechecks':len(fixed),'adaptive_rechecks':len(good),'max_metric_disagreement':maxdis,'ladders':ladders,'strict_matches':pairs,'strict_count':sum(x['pair'] is not None for x in pairs),'strict_opportunities':len(pairs),'best_under_ceiling':front,'same_nominal':same,'byarm':byarm,'incomplete':invalid}
(p/'ANALYSIS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('status',rr['statuses'],'metric',maxdis,'strict',out['strict_count'],len(pairs))
for x in ladders:print('LADDER',x['case'],x['arm'],x['slopes'])
for arm,x in byarm.items():print('ARM',arm,x)
for x in invalid:print('INCOMPLETE',x)
for q in pairs:
 if q['pair']:
  x,b=q['pair']['candidate'],q['pair']['control'];print('PAIR',q['case'],q['target'],q['candidate'],q['control'],x['rtol'],b['rtol'],'E ratio',q['pair']['ratio'],'time',x['wall_seconds']/max(b['wall_seconds'],1e-30),'solves',x['work']['solves'],b['work']['solves'])
