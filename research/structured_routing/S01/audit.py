"""Independent replay of actual population, represented errors and cost statistics."""
from pathlib import Path
from fractions import Fraction as F
import gzip,json,math,statistics,itertools,hashlib,collections
N=Path(__file__).resolve().parent;O=N/'actual01';R=N.parents[2]
r=json.loads((O/'RESULTS.json').read_text());p=json.loads((N/'PROTOCOL.json').read_text())
sha=lambda x:hashlib.sha256(Path(x).read_bytes()).hexdigest()
assert sha(O/'RAW.jsonl.gz')==r['raw_sha256']
assert sha(N/'BUILD.stdout')==r['build_stdout_sha256'] and sha(N/'BUILD.stderr')==r['build_stderr_sha256']
assert all(sha(R/k)==v for k,v in r['inputs'].items())
raw=[json.loads(l)for l in gzip.open(O/'RAW.jsonl.gz','rt')]
assert len(raw)==184
runs={};refs={};errors=[]
for x in raw:
 if x['kind']=='reference':
  y=x['data'];k=(tuple(y['shape']),y['contrast']);assert k not in refs;refs[k]=y;continue
 assert x['exit']==0 and x['status']=='RETURNED'
 for key in ('stdout','stderr'):assert hashlib.sha256(x[key].encode()).hexdigest()==x[key+'_sha256']
 k=(tuple(x['shape']),x['contrast'],x['kind'],x['arm'],x['tol'],x['rep'])
 assert k not in runs;runs[k]=(x,json.loads(x['stdout']))
assert len(runs)==176 and len(refs)==8
f=lambda x:F.from_float(float(x))
def E(x,y):
 assert len(x)==len(y)
 return max(abs(f(a)-f(b))/(f(.001)+abs(f(b)))for a,b in zip(x,y))
def close(a,b,tol=1e-14):return math.isclose(float(a),float(b),rel_tol=tol,abs_tol=1e-18)
cases=[]
for row in r['rows']:
 s=tuple(row['shape']);k=row['contrast'];key=(s,k);v=refs[key];y=v['endpoint']
 assert len(y)==math.prod(s) and v['n']==math.prod(s)
 d=E(v['uniformization_endpoint'],y)
 assert float(d)<=v['reference_disagreement_proxy']*(1+1e-14)+1e-18
 d=f(v['reference_disagreement_proxy'])
 cal={}
 for a,t in itertools.product(('sparse','p2','pc'),p['calibration_rtols']):
  x,o=runs[s,k,'calibration',a,t,0];z=o['result']
  assert z['success'] and z['end_t']==.2 and z['attempts']==z['accepted']+z['rejected']
  e=E(z['endpoint'],y);cal[a,t]=(e,z)
  stored=next(a0 for a0 in row['calibration'] if a0['arm']==a and a0['rtol']==t)
  assert close(e,stored['E'])
 feasible=[]
 for ts in itertools.product(p['calibration_rtols'],repeat=3):
  e=[cal[a,t][0]for a,t in zip(('sparse','p2','pc'),ts)];lo=min(e)-d;hi=max(e)+d
  if lo>0 and hi<=f(p['error_target']) and hi/lo<=F(5,4):feasible.append((-lo,hi/lo,ts))
 assert feasible
 _,ratio,ts=min(feasible)
 assert dict(zip(('sparse','p2','pc'),ts))==row['matched_rtols'] and close(ratio,row['matched_ratio'])
 c={}
 for a,t in zip(('sparse','p2','pc'),ts):
  cc=[]
  for i in range(3):
   x,o=runs[s,k,'timed',a,t,i]
   assert o['result']==cal[a,t][1] and x['cpu_s']>0
   cc.append(x['cpu_s'])
  c[a]=statistics.median(cc);assert c[a]==row['CPU_median_s'][a]
  assert row['work'][a]==cal[a,t][1]['work']
 pref={}
 for a in ('sparse','p2','pc'):
  x,o=runs[s,k,'prefix','prefix-'+a,1e-6,0];assert o['result']['success'] and o['result']['end_t']==.01
  pref[a]=x['cpu_s']
 assert min(pref,key=pref.get)==row['prefix_choice']
 best=min(c,key=c.get);assert best==row['best_measured']
 for name,q in row['rules'].items():
  charge=sum(pref.values())if name=='prefix'else 0
  assert close((c[q['arm']]+charge)/c[best],q['charged_regret'])
 cases.append({'shape':s,'contrast':k,'reference_disagreement':float(d),'ratio':float(ratio),'best':best})
assert len(cases)==8
for name in r['rule_regret']:
 vals=[x['rules'][name]['charged_regret']for x in r['rows']]
 assert close(statistics.median(vals),r['rule_regret'][name]['median']) and close(max(vals),r['rule_regret'][name]['max'])
out={'status':'PASS_SCOPED_REPLAY','cases':cases,'actual_native_calls':len(runs),'independent_reference_rows':len(refs),'scope':'Exact Fraction replay of represented endpoint errors, all calibration combinations, identity of repeated result/work, medians and charged regret. Does not certify CPU timing accuracy beyond the recorded experiment, floating reference enclosure or general routing.'}
(N/'AUDIT.json').write_text(json.dumps(out,indent=2)+'\n')
print('PASS_SCOPED_REPLAY: 8 cases, 72 calibration and 72 timing records, 24 prefix records, 8 native source probes; exact represented error selection and work parity.')
