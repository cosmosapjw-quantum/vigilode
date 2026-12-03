from pathlib import Path
import json,hashlib,statistics,math,collections
import numpy as np
from scipy.sparse import csc_matrix
p=Path(__file__).resolve().parent;root=p.parents[2]
plan=json.loads((p/'PLAN.json').read_text());rr=json.loads((p/'RUN_RECEIPT.json').read_text())
raw=(p/'RUNS.jsonl').read_bytes();assert hashlib.sha256(raw).hexdigest()==rr['raw_sha256']
rows=[json.loads(l) for l in raw.splitlines()]
assert len(rows)==rr['planned']==99
assert len({(x['mode'],x['case'],x['arm'],x.get('rtol')) for x in rows})==99
hist=json.loads((root/'research/vigilode_rdi/H0/REFERENCES.json').read_text())['cases']
def norm(v):return float(np.linalg.norm(v))
def work(r):
 w=r['work'];return {'jvp':w['jvp_calls'],'matvecs':w['linear_matvecs']+w.get('recycle_refresh_matvecs',0)+w.get('diagnostic_matvecs',0),'refresh_matvecs':w.get('recycle_refresh_matvecs',0),'pc_apps':w['preconditioner_apps'],'direct_calls':w['direct_solve_calls'],'diagnostic_matvecs':w.get('diagnostic_matvecs',0),'explicit_jacobian_products':w.get('jacobian_matvecs',0),'iterations':w['linear_iterations'],'solves':w['linear_solves'],'factors':w['direct_factorizations'],'orthogonalization_dots':w['orthogonalization_inner_products'],'orthogonalization_updates':w['orthogonalization_vector_updates']}
seq=[];ivp=[];ivp_good=[];max_ivp_dis=0.;seq_audit=[]
for r in rows:
 if r['mode']=='sequence':
  if r['status']!='completed':
   seq.append({'case':r['case'],'arm':r['arm'],'status':r['status'],'planned':100,'success':0});continue
  n=r['n'];c=r['csc'];L=csc_matrix((c['values'],c['row_idx'],c['col_ptr']),shape=(n,n)).tocsr()
  assert len(r['rows'])==100
  assert [(x['shift_index'],x['rhs_index']) for x in r['rows']]==[(k,j) for k in range(20) for j in range(5)]
  counts=collections.Counter();max_ratio=0.;max_error=0.;max_d=0.;max_rhs_replay=0.
  for q in r['rows']:
   counts[q['status']]+=1
   if q['status']!='success':continue
   k,j=q['shift_index'],q['rhs_index'];sigma=q['shift'];assert sigma==plan['shift_sequence'][k]
   x=np.array(q['solution']);b=np.array(q['rhs']);xe=np.array(q['exact_x'])
   i=np.arange(1,n+1);oracle_x=np.sin(.11*i+.02*k)+.2*np.cos(.31*i+.08*j)+.01*j*np.sin(.7*i)
   assert x.shape==xe.shape==b.shape==(n,) and norm(oracle_x-xe)<=1e-13*max(norm(xe),1.)
   le=L@xe;ly=L@x
   rb=xe-sigma*le
   rhs_dis=norm(rb-b)
   margin=64*np.finfo(float).eps*(norm(b)+norm(x)+sigma*norm(ly))
   assert rhs_dis<=64*np.finfo(float).eps*(norm(b)+norm(xe)+sigma*norm(le))
   resid=norm(b-(x-sigma*ly));err=norm(x-xe)/max(norm(xe),1e-30)
   assert abs(err-q['relative_solution_error'])<=2e-14
   dis=abs(resid-q['residual_l2']);assert dis<=margin+q['roundoff_margin']
   max_d=max(max_d,dis);max_ratio=max(max_ratio,resid/q['tol']);max_error=max(max_error,err);max_rhs_replay=max(max_rhs_replay,rhs_dis)
   counts['native_strict']+=int(q['strict'])
   counts['independent_strict']+=int(resid<=q['tol'])
   counts['within_margin']+=int(resid<=q['tol']+margin)
   if resid>q['tol']:seq_audit.append({'case':r['case'],'arm':r['arm'],'shift_index':k,'rhs_index':j,'ratio':resid/q['tol'],'within_margin':resid<=q['tol']+margin})
  t=r['telemetry'];stats=t['reuse']
  if stats and r['arm'] in ('adaptive','transport'):
   assert stats['prepares']==20 and stats['max_rank']<=8 and stats['ratio_resets']>=1
  seq.append({'case':r['case'],'arm':r['arm'],'status':r['status'],'planned':100,**dict(counts),'max_residual_over_tol':max_ratio,'max_relative_solution_error':max_error,'max_residual_disagreement':max_d,'max_rhs_replay_disagreement':max_rhs_replay,'work':work(r),'telemetry':t,'kernel_seconds':r['kernel_seconds'],'setup_seconds':r['setup_seconds'],'wall_seconds':r['wall_seconds'],'peak_rss_kib':r['peak_rss_kib']})
 else:
  ivp.append(r)
  if r['status']!='success':continue
  y=np.array(r['observations']);ref=np.array(hist[r['case']]['reference'])
  assert y.shape==ref.shape==(11,r['n']) and r['reference_proxy']==hist[r['case']]['proxy']
  e=np.linalg.norm(y-ref,axis=1)/np.maximum(np.linalg.norm(ref,axis=1),1e-30)
  dis=max(abs(float(e.max())-r['error']),abs(float(e[-1])-r['endpoint']))
  max_ivp_dis=max(max_ivp_dis,dis);assert dis<2e-14
  ivp_good.append(r)
def small(r):
 return {k:r[k] for k in ('case','arm','rtol','error','endpoint','reference_proxy','wall_seconds','solve_seconds','setup_seconds','accepted','rejected','telemetry','peak_rss_kib')}|{'work':work(r)}
seq_pairs=[]
for c in plan['shift_cases']:
 for a in ('adaptive','bordered'):
  q=next(x for x in seq if (x['case'],x['arm'])==(c,a))
  for ctrl in ['baseline','transport','direct']+(['spectral'] if c in plan['spectral_supported'] else []):
   base=next(x for x in seq if (x['case'],x['arm'])==(c,ctrl))
   if base.get('success')!=100 or q.get('success')!=100:continue
   if a=='adaptive' and ctrl in ('baseline','transport'):
    assert q['telemetry']['projection_bytes']==base['telemetry']['projection_bytes'] and q['telemetry']['gmres_bytes']==base['telemetry']['gmres_bytes']
   seq_pairs.append({'case':c,'arm':a,'control':ctrl,'jvp_ratio':q['work']['jvp']/max(base['work']['jvp'],1),'matvec_ratio':q['work']['matvecs']/max(base['work']['matvecs'],1),'kernel_time_ratio':q['kernel_seconds']/max(base['kernel_seconds'],1e-30),'wall_ratio':q['wall_seconds']/max(base['wall_seconds'],1e-30),'max_solution_error':q['max_relative_solution_error'],'baseline_max_solution_error':base['max_relative_solution_error'],'strict_success':q.get('independent_strict',0),'within_margin':q.get('within_margin',0),'peak_rss_ratio':q['peak_rss_kib']/max(base['peak_rss_kib'],1)})
pairs=[];front=[];same=[]
for c in plan['ivp_cases']:
 for t in plan['rtols']:
  b=next((x for x in ivp_good if (x['case'],x['arm'],x['rtol'])==(c,'baseline',t)),None)
  if b is None:continue
  for arm in ('adaptive','bordered'):
   x=next((x for x in ivp_good if (x['case'],x['arm'],x['rtol'])==(c,arm,t)),None)
   if x:
    same.append({'case':c,'rtol':t,'arm':arm,'jvp_ratio':work(x)['jvp']/max(work(b)['jvp'],1),'matvec_ratio':work(x)['matvecs']/max(work(b)['matvecs'],1),'time_ratio':x['wall_seconds']/max(b['wall_seconds'],1e-30),'solve_time_ratio':x['solve_seconds']/max(b['solve_seconds'],1e-30),'error_ratio':x['error']/max(b['error'],1e-300),'accepted_delta':x['accepted']-b['accepted'],'rejected_delta':x['rejected']-b['rejected']})
 for target in plan['targets']:
  pool=[x for x in ivp_good if x['case']==c and x['error']+x['reference_proxy']<=target and x['reference_proxy']<=target/100]
  for arm in plan['arms']+(['spectral'] if c in plan['spectral_supported'] else []):
   q=[x for x in pool if x['arm']==arm]
   front.append({'case':c,'target':target,'arm':arm,'best':small(min(q,key=lambda x:x['wall_seconds'])) if q else None})
  for a in ('adaptive','bordered'):
   for ctrl in ['baseline','transport','direct']+(['spectral'] if c in plan['spectral_supported'] else []):
    options=[]
    for x in [q for q in pool if q['arm']==a]:
     for b in [q for q in pool if q['arm']==ctrl]:
      lo=min(x['error']-x['reference_proxy'],b['error']-b['reference_proxy'])
      hi=max(x['error']+x['reference_proxy'],b['error']+b['reference_proxy'])
      if lo>0 and hi/lo<=1.25:options.append((-lo,hi/lo,x['rtol'],b['rtol'],x,b))
    sel=min(options,key=lambda q:q[:4]) if options else None
    pairs.append({'case':c,'target':target,'candidate':a,'control':ctrl,'pair':{'ratio':sel[1],'candidate':small(sel[4]),'control':small(sel[5])} if sel else None})
out={'status':'PASS_FINITE_ASSERTIONS','statuses':rr['statuses'],'planned_processes':99,'planned_shift_solves':3300,'sequence_summaries':seq,'sequence_pairs':seq_pairs,'independent_residual_rechecks':sum(x.get('success',0) for x in seq),'independent_strict':sum(x.get('independent_strict',0) for x in seq),'independent_within_margin':sum(x.get('within_margin',0) for x in seq),'non_strict_rows':seq_audit,'ivp_rechecks':len(ivp_good),'max_ivp_metric_disagreement':max_ivp_dis,'same_nominal_ivp':same,'strict_matches':pairs,'strict_count':sum(x['pair'] is not None for x in pairs),'best_under_ceiling':front,'scope':'fixed L, declared CSC for bordered, identity PC for adaptive, finite training only. Independent row/CSR residuals ordinary f64, no certified forward bound. Full IVP proxy-based same attained error. Timing diagnostic.'}
(p/'ANALYSIS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('counts',rr['statuses'],'independent residuals',out['independent_residual_rechecks'],out['independent_strict'],out['independent_within_margin'],'IVP',len(ivp_good),'strict',out['strict_count'])
for q in seq_pairs:print('SEQ',q['case'],q['arm'],q.get('control','baseline'),'jvp',q['jvp_ratio'],'matvec',q['matvec_ratio'],'kernel',q['kernel_time_ratio'],'strict',q['strict_success'])
for q in same:print('IVP',q['case'],q['arm'],q['rtol'],'jvp',q['jvp_ratio'],'time',q['time_ratio'],'solve',q['solve_time_ratio'],'error',q['error_ratio'])
for q in pairs:
 if q['pair']:
  x,b=q['pair']['candidate'],q['pair']['control']
  print('PAIR',q['case'],q['target'],q['candidate'],q['control'],x['rtol'],b['rtol'],'jvp',x['work']['jvp'],b['work']['jvp'],'time',x['wall_seconds']/max(b['wall_seconds'],1e-30),'E',q['pair']['ratio'])
