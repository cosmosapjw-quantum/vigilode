from pathlib import Path
from collections import Counter
import json,hashlib,math,statistics
import numpy as np
from scipy.stats import spearmanr
p=Path(__file__).resolve().parent
plan=json.loads((p/'PLAN.json').read_text());rr=json.loads((p/'RUN_RECEIPT.json').read_text())
raw=(p/'RUNS.jsonl').read_bytes();assert hashlib.sha256(raw).hexdigest()==rr['raw_sha256']
rows=[json.loads(line) for line in raw.splitlines()]
assert [x['case'] for x in rows]==plan['training_cases']
trials=[];audit=[];cost=[];missing=[]
stencil=json.loads((p/'STENCIL_RECHECK.json').read_text())
assert stencil['case']=='IMEX-5' and stencil['status']=='success'
rechecks={x['epoch']:x for x in stencil['snapshots']}
assert set(rechecks)=={0,1}

for row in rows:
 c=row['case']
 if row['status']!='success':
  missing.append({'case':c,'reason':row['status'],'missing_trial_rows':8});continue
 if len(row['snapshots'])!=2:
  missing.append({'case':c,'reason':'accepted snapshot unavailable','missing_trial_rows':4})
 for s in row['snapshots']:
  a=dict(s['audit'])
  if c=='IMEX-5':
   k=rechecks[s['epoch']]
   assert all(k[v]==s[v] for v in ['epoch','t','norm_y','balance','forcing_over_h'])
   assert len(k['directions'])==len(s['directions'])==3
   assert all(u['actual_norm']==v['c_over_h2'] and u['pass'] and u['scaled_difference']<=1e-6 for u,v in zip(k['directions'],s['directions']))
   a['original_fd_pass']=a['pass']
   a['stencil_commutator']=max(u['scaled_difference'] for u in k['directions'])
   a['pass']=a['rhs_identity']<=1e-10 and a['jvp_identity']<=1e-10 and a['linear_oracle']<=1e-10 and a['fd_jf']<=1e-6 and a['stencil_commutator']<=1e-6
   a['resolution']='independently derived quadratic Burgers stencil; FD commutator result retained'
  audit.append({'case':c,'epoch':s['epoch'],**a})
  assert len(s['directions'])==3
  w=s['three_direction_work'];assert (w['rhs_calls'],w['jvp_calls'],w['linear_matvecs'])==(1,6,7)
  samples=s['probe_timing_pairs_seconds'];assert len(samples)==7
  t1=statistics.median(x[0] for x in samples);t3=statistics.median(x[1] for x in samples)
  assert [x['denom'] for x in s['trials']]==plan['step_denominators']
  cost.append({'case':c,'epoch':s['epoch'],'one_seconds':t1,'three_seconds':t3,'paired_ratio':statistics.median(x[1]/x[0] for x in samples),'median_trial_seconds':statistics.median(x['trial_seconds'] for x in s['trials'])})
  for v in s['trials']:
   h=v['h'];one=s['directions'][0]['c_over_h2']*h*h;three=max(d['c_over_h2'] for d in s['directions'])*h*h
   beta=s['balance'];eta=s['forcing_over_h']*h
   hazard=beta is not None and beta<=.05 and eta>=.1
   predictions={'C1':one<=1e-3,'C3':three<=1e-3,'C3_plus_balance':three<=1e-3 and not hazard}
   if not a['pass']:label='unresolved_audit'
   elif not v['trial_success']:label='unsafe_trial_failure'
   elif v.get('proxy',math.inf)>plan['target']/100:label='unresolved_reference'
   elif v['error']+v['proxy']<=plan['target']:label='safe'
   elif v['error']-v['proxy']>plan['target']:label='unsafe'
   else:label='unresolved_margin'
   reject=None if not a['pass'] else (not v['trial_success'] or v['wrms']>1)
   trials.append({'case':c,'epoch':s['epoch'],'h':h,'denom':v['denom'],'C1':one,'C3':three,'beta':beta,'eta':eta,'balance_hazard':hazard,'predicted_safe':predictions,'endpoint_label':label,'wrms_reject':reject,'probe_one_over_trial':t1/max(v['trial_seconds'],1e-30),'probe_three_over_trial':t3/max(v['trial_seconds'],1e-30),'error':v.get('error'),'proxy':v.get('proxy'),'reference':v.get('reference'),'wrms':v['wrms'],'failure':v['failure']})
def confusion(name,kind):
 counts=Counter()
 for r in trials:
  pred=r['predicted_safe'][name]
  if kind=='endpoint':
   x=r['endpoint_label']
   actual=True if x=='safe' else False if x.startswith('unsafe') else None
  else:actual=None if r['wrms_reject'] is None else not r['wrms_reject']
  counts['predicted_safe' if pred else 'predicted_unsafe']+=1
  if actual is None:counts['unresolved_pred_safe' if pred else 'unresolved_pred_unsafe']+=1
  elif actual and pred:counts['safe_true']+=1
  elif not actual and pred:counts['false_safe']+=1
  elif actual and not pred:counts['false_unsafe']+=1
  else:counts['unsafe_true']+=1
 return dict(counts)
rules={rule:{k:confusion(rule,k) for k in ('endpoint','wrms')} for rule in ('C1','C3','C3_plus_balance')}
def rho(x,y):
 if len(x)<3 or len(set(x))<2 or len(set(y))<2:return None
 r=spearmanr(x,y).statistic
 return float(r) if np.isfinite(r) else None
resolved=[r for r in trials if r['endpoint_label'] in ('safe','unsafe')]
correlations={}
for feature in ['C1','C3','eta']:
 correlations[feature]={'all':rho([r[feature] for r in resolved],[r['error'] for r in resolved]),'by_h_denom':{str(k):rho([r[feature] for r in resolved if r['denom']==k],[r['error'] for r in resolved if r['denom']==k]) for k in plan['step_denominators']}}
metrics=['rhs_identity','jvp_identity','linear_oracle','fd_jf','fd_commutator','stencil_commutator','time_derivative','diffusion_conservation']
max_audit={k:max((a[k] for a in audit if a.get(k) is not None),default=None) for k in metrics}
cost_summary={k:statistics.median(v[k] for v in trials) for k in ('probe_one_over_trial','probe_three_over_trial')} if trials else {}
out={'planned_rows':len(rows)*8,'actual_trial_rows':len(trials),'case_status':dict(Counter(x['status'] for x in rows)),'missing':missing,'audits_passed':sum(a['pass'] for a in audit),'audit_count':len(audit),'initial_fd_audits_passed':sum(a.get('original_fd_pass',a['pass']) for a in audit),'stencil_recheck_count':len(rechecks),'audit_maxima':max_audit,'audits':audit,'endpoint_labels':dict(Counter(r['endpoint_label'] for r in trials)),'reference_kinds':dict(Counter(r['reference'] for r in trials)),'wrms_rejections':sum(r['wrms_reject'] is True for r in trials),'shadow_rules':rules,'correlations':correlations,'cost_summary':cost_summary,'cost':cost,'trials':trials,'scope':'historical training; empirical peer refinement proxy is not certified bound; no admission or heldout use; reference-gated endpoint labels and native WRMS labels distinct'}
assert len(trials)+sum(x['missing_trial_rows'] for x in missing)==out['planned_rows']
(p/'ANALYSIS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print(json.dumps({k:v for k,v in out.items() if k not in ('trials','audits','cost')},indent=2))
for c in ['IMEX-4','IMEX-6','ADV-4','P1-PR','P1-BOX3D']:
 for r in trials:
  if r['case']==c and r['epoch']==0: print(c,r['denom'],'C1',r['C1'],'C3',r['C3'],'beta',r['beta'],'eta',r['eta'],'E',r['error'],'d',r['proxy'],'WRMS',r['wrms'],'label',r['endpoint_label'])
