"""Independent Fraction matching and record replay, no new ODE solves."""
from pathlib import Path
from fractions import Fraction as F
import collections,gzip,hashlib,itertools,json,math,statistics as st,subprocess
N=Path(__file__).resolve().parent;R=N.parents[2];O=N/'actual01'
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
p=rd(N/'PROTOCOL.json');cs=rd(N/'CASES.json');r=rd(O/'RESULTS.json')
assert r['status']=='BOUNDED_EXECUTION_COMPLETE' and r['population']==len(cs['rows'])==12
assert sha(O/'RAW.jsonl.gz')==r['raw_sha256']
assert sha(N/'BUILD.stdout')==r['build_stdout_sha256'] and sha(N/'BUILD.stderr')==r['build_stderr_sha256']
assert all(sha(R/k)==v for k,v in r['inputs_before_after'].items())
pol=R/'research/structured_routing/S02/POLICY.json'
assert sha(pol)==cs['source_policy_sha256']
assert pol.read_bytes()==subprocess.check_output(['git','show','0b4a924517e6989c0941f33cbe1e68885b0e88c3:'+str(pol.relative_to(R))])
assert (N/'CASES.json').read_bytes()==subprocess.check_output(['git','show','9477f6a1cf1fe6634eeabb8ad62343bc6a958409:'+str((N/'CASES.json').relative_to(R))])
raw=[json.loads(l)for l in gzip.open(O/'RAW.jsonl.gz','rt')]
assert len(raw)==r['calls'];assert dict(collections.Counter(x['kind']for x in raw))==r['calls_by_kind']
rec={};order=[]
for x in raw:
 if x['exit'] is not None:
  for k in ('stdout','stderr'):assert hashlib.sha256(x[k].encode()).hexdigest()==x[k+'_sha256']
 key=(x['case'],x['kind'],x['arm'],x['tol'],x['rep'])
 assert key not in rec
 rec[key]=(x,json.loads(x['stdout'])if x['status']=='RETURNED'else None);order.append(key)
assert order[:12]==[(c['id'],'predict','predict',1e-6,0)for c in cs['rows']]
f=lambda a:F.from_float(float(a))
def E(y,ref):
 assert len(y)==len(ref)
 return max(abs(f(a)-f(b))/(f(.001)+abs(f(b)))for a,b in zip(y,ref))
def near(a,b):return math.isclose(float(a),float(b),rel_tol=3e-12,abs_tol=1e-17)
def good(x,c):
 if x is None:return False
 y=x['result'];return y.get('success')and y.get('end_t')==c['T']and len(y['endpoint'])==math.prod(c['shape'])and y['attempts']==y['accepted']+y['rejected']and all(math.isfinite(v)for v in y['endpoint'])
arms=p['arms'];policies=p['policies'];out=[];mech=[]
for row,c in zip(r['rows'],cs['rows']):
 assert all(row[k]==v for k,v in c.items())
 i=c['id'];pr=rec[i,'predict','predict',1e-6,0][1]
 if pr is None:assert row['status']=='PREDICT_UNAVAILABLE';continue
 assert row['choices']=={'auto':pr['choice'],'simple':pr['simple']}
 assert pr['choice']==min(c['descriptor']['predicted_cost'],key=c['descriptor']['predicted_cost'].get)
 assert pr['simple']==('pc'if c['K']==1 else 'sparse'if len(c['shape'])==2 else'p2')
 assert all(near(pr['features']['cost'][a],c['descriptor']['predicted_cost'][a])for a in arms)
 s=rec.get((i,'source','source',1e-6,0),(None,None))[1]
 ref=rec.get((i,'reference','reference',None,0),(None,None))[1]
 if s is None or ref is None:
  assert row['status'] in ('SOURCE_UNAVAILABLE','REFERENCE_UNAVAILABLE');continue
 assert rd(O/('source_'+i+'.json'))==s
 assert all(s[k]==c[k]==ref[k]for k in ('shape','K','D','T','q_scale'))
 assert max(ref['native_action_backward_scaled'])<1e-13 and len(ref['runs'])==3
 y=ref['endpoints'][1];d=max(E(v,y)for v in ref['endpoints'])
 assert near(d,ref['proxy'])
 if d>f(p['target'])/100:
  assert row['status']=='REFERENCE_PROXY_TOO_LARGE';continue
 cal={}
 for a,t in itertools.product(arms,p['rtols']):
  x,v=rec[i,'calibration',a,t,0]
  er=E(v['result']['endpoint'],y)if good(v,c)else None
  cal[a,t]=(er,v)
  stored=next(q for q in row['calibration']if q['arm']==a and q['rtol']==t)
  assert (er is None and stored['E'] is None)or near(er,stored['E'])
 combos=[]
 for ts in itertools.product(p['rtols'],repeat=3):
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
  for a in arms+policies:
   route=row['choices'].get(a,a);tol=row['matched_rtols'][route];x,v=rec[i,'timed',a,tol,j]
   assert good(v,c)and v['executed']==route and v['result']==cal[route,tol][1]['result']
   b[a]=x['cpu_s'];assert b[a]>0
  assert b==row['blocks'][j];blocks.append(b)
 med={a:st.median(b[a]for b in blocks)for a in arms+policies}
 assert med==row['CPU_median_s']
 paired=st.median(b['simple']/b['auto']for b in blocks)
 assert near(paired,row['median_paired_speedup'])
 best=min(arms,key=med.get);assert best==row['oracle']
 for a in arms+policies:assert near(med[a]/med[best],row['regret'][a])
 w=row['work'];steps=row['steps']
 for a in arms:assert w[a]==cal[a,row['matched_rtols'][a]][1]['result']['work']
 mech.append({'case':i,'contrast':c['K'],'q_scale':c['q_scale'],'predicted_z':c['descriptor']['z'],'predicted_q_pc':pr['features']['predicted_q_pc'],'actual_q_pc':w['pc']['jvp_calls']/steps['pc']['attempts'],'predicted_q_p2':pr['features']['predicted_q_p2'],'actual_q_p2':w['p2']['jvp_calls']/steps['p2']['attempts'],'pc_apps_per_attempt':w['pc']['preconditioner_apps']/steps['pc']['attempts'],'actual_pc_over_sparse':med['pc']/med['sparse'],'actual_pc_over_p2':med['pc']/med['p2'],'steps':steps})
 out.append({'id':i,'model':pr['choice'],'simple':pr['simple'],'oracle':best,'ratio':float(ratio),'reference_proxy':float(d),'median_paired_speedup':paired,'disagreement':c['descriptor']['disagreement']})
for name,cond in [('all',lambda x:True),('disagreement',lambda x:x['disagreement']),('control',lambda x:not x['disagreement'])]:
 a=[x for x in out if cond(x)];z=r['groups'][name];assert len(a)==z['matched']
 if a:
  q=[x['median_paired_speedup']for x in a]
  assert near(st.median(q),z['paired_speedup_median']) and near(math.exp(st.mean(math.log(x)for x in q)),z['paired_speedup_geomean'])
  assert sum(x['model']==x['oracle']for x in a)==z['auto_correct'] and sum(x['simple']==x['oracle']for x in a)==z['simple_correct']
z={'status':'PASS_SCOPED_REPLAY','records':len(raw),'matched_cases':out,'work_mechanism':mech,'reference_integrations':sum(len(v['runs'])for k,(x,v)in rec.items()if k[1]=='reference'and v is not None),'scope':'Independent exact represented error/ratio matching, pre-outcome prediction parity, actual CPU block/endpoint/work replay. Empirical reference disagreement not rigorous bound; no new ODE execution.'}
(N/'AUDIT.json').write_text(json.dumps(z,indent=2)+'\n')
print('PASS_SCOPED_REPLAY',len(raw),'records',len(out),'matched cases',z['reference_integrations'],'reference integrations')
