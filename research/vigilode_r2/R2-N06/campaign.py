"""Frozen N06 selected cohort; bounded source controls, calibration and pairs.
Actual return/timeout records retained, no tuning or retry. Append-only records."""
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor,as_completed
import os,sys,json,hashlib,subprocess as S,time,signal,resource,statistics as stats
import numpy as np
N=Path(__file__).resolve().parent;R=N.parents[2];out=N/'campaign01';out.mkdir(exist_ok=False)
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,allow_nan=False,ensure_ascii=False)+'\n')
freeze=rd(N/'FROZEN_SCOPE.json');pr=rd(N/'PROTOCOL.json')
assert freeze['protocol_sha256']==sha(N/'PROTOCOL.json')
br={r:rd(N/('build_'+r)/'EXECUTION.json')for r in ('rc2','current')}
for r,e in br.items():
 assert e['status']=='PASS_EXECUTION' and e['inputs_unchanged'] and sha(e['exe'])==e['binary_sha256']
 assert e['commit']==pr['rc2' if r=='rc2' else 'base']
 for p,h in e['outputs'].items():assert sha(N/('build_'+r)/p)==h
 assert all(sha(Path(e['worktree'])/p)==h for p,h in e['input_hashes'].items())
assert br['rc2']['target']!=br['current']['target'] and br['rc2']['binary_sha256']!=br['current']['binary_sha256']
env=os.environ.copy()
env.update(RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1',MKL_NUM_THREADS='1',PYTHONDONTWRITEBYTECODE='1')
aff=sorted(os.sched_getaffinity(0));cpu0=aff[0];core0=Path(f'/sys/devices/system/cpu/cpu{cpu0}/topology/core_id').read_text()
cpu1=next(c for c in aff if Path(f'/sys/devices/system/cpu/cpu{c}/topology/core_id').read_text()!=core0)
start=time.monotonic();deadline=start+pr['limits']['node_total_wall_cap_s']
records=[];grid=[(64,128),(96,192)];cases=[(nt,np0,t)for nt,np0 in grid for t in (1e-4,1e-6)]
def call(label,cmd,cpu,kind,meta):
 o=out/(label+'.stdout');e=out/(label+'.stderr')
 assert not o.exists() and not e.exists()
 def limit():
  os.sched_setaffinity(0,{cpu});resource.setrlimit(resource.RLIMIT_AS,(4096*1024**2,)*2);resource.setrlimit(resource.RLIMIT_CPU,(120,120))
 before=time.monotonic()
 limit_s=min(120,max(0,deadline-before))
 if limit_s<=0:return {'label':label,'kind':kind,'meta':meta,'status':'NODE_CAP_NOT_RUN','exit':None}
 with o.open('xb')as so,e.open('xb')as se:
  p=S.Popen(cmd,cwd=R,env=env,start_new_session=True,stdout=so,stderr=se,preexec_fn=limit)
  try:rc=p.wait(timeout=limit_s)
  except S.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait();rc=124
 status='RETURNED' if rc==0 else 'TIMEOUT' if rc==124 else 'PROCESS_FAILURE'
 res={'label':label,'kind':kind,'meta':meta,'argv':cmd,'cpu':cpu,'exit':rc,'status':status,'wall_seconds':time.monotonic()-before,'stdout':o.name,'stderr':e.name,'stdout_sha256':sha(o),'stderr_sha256':sha(e)}
 if rc==0:
  try:res['data']=rd(o)
  except Exception as ex:res.update(status='OUTPUT_INVALID',parse_error=str(ex))
 return res
def add(r):
 # Save actual raw log hashes and results separately; no overwriting previous logs.
 records.append(r)
 with (out/'RUNS.jsonl').open('a')as f:f.write(json.dumps({k:v for k,v in r.items()if k!='data'},allow_nan=False)+'\n')
 print(r['label'],r['status'],round(r.get('wall_seconds',0),4),flush=True)
 return r
def native(arm,nt,np0,tol,mode,cpu,label,kind):
 role='rc2' if arm=='RC2' else 'current';e=br[role]
 assert sha(e['exe'])==e['binary_sha256']
 r=call(label,[e['exe'],str(nt),str(np0),str(tol),arm,mode],cpu,kind,{'arm':arm,'nt':nt,'np':np0,'rtol':tol,'mode':mode,'commit':e['commit'],'binary_sha256':e['binary_sha256']})
 assert sha(e['exe'])==e['binary_sha256']
 return r
sources={};cal={};alloc={};factor={}
# First actual current and RC2 source probes. Equality checked before baseline
# comparison and independent reference generation.
for nt,np0 in grid:
 for arm in ['candidate','RC2']:
  r=add(native(arm,nt,np0,1e-4,'source',cpu0,f'source_{arm}_{nt}','source'))
  sources[(nt,arm)]=r
 if any(sources[nt,a]['status']!='RETURNED'for a in ('candidate','RC2')):raise RuntimeError('source probe unavailable')
 assert sources[nt,'candidate']['data']==sources[nt,'RC2']['data'],'actual source parity'
# Candidate all four nominal rows, with separate full-call allocation probe.
for nt,np0,t in cases:
 k=(nt,np0,t);s=f'{nt}_{t:.0e}'
 cal[k,'candidate']=add(native('candidate',nt,np0,t,'solve',cpu0,f'cal_candidate_{s}','calibration'))
 alloc[k]=add(native('candidate',nt,np0,t,'alloc',cpu0,f'alloc_candidate_{s}','allocation'))
for nt,np0 in grid:factor[nt]=add(native('candidate',nt,np0,1e-4,'factor',cpu0,f'factor_candidate_{nt}','allocation_factor'))
# Two independent one-core queues, never concurrent paired timing. Baseline
# timeout is a terminal missing comparator for that row. Reference calls
# run on the same queue, each independently capped at 120s.
def queue(cpu,arm):
 z=[]
 for nt,np0,t in cases:
  r=native(arm,nt,np0,t,'solve',cpu,f'cal_{arm}_{nt}_{t:.0e}','calibration')
  # Write receipt immediately even while the other queue runs; use separate file.
  z.append(r)
  with (out/('queue_'+arm+'.jsonl')).open('a')as f:f.write(json.dumps({k:v for k,v in r.items()if k!='data'},allow_nan=False)+'\n')
  print(r['label'],r['status'],round(r.get('wall_seconds',0),4),flush=True)
 return z
with ThreadPoolExecutor(max_workers=2) as ex:
 futures=[ex.submit(queue,cpu0,'RC2'),ex.submit(queue,cpu1,'P1')]
 for future in as_completed(futures):
  for r in future.result():
   records.append(r);m=r['meta'];cal[(m['nt'],m['np'],m['rtol']),m['arm']]=r
# No more baseline calibration. Independent reference calls, two separate
# CPUs, 3 calls per grid; no timing overlap because this is calibration.
refcalls={}
def refqueue(nt,np0,cpu):
 rr=[]
 for i,(method,tol) in enumerate([('Radau',1e-11),('Radau',1e-12),('BDF',1e-12)]):
  r=call(f'ref_{nt}_{i}',[sys.executable,str(N/'reference_worker.py'),str(out/sources[nt,'candidate']['stdout']),str(out/sources[nt,'RC2']['stdout']),method,str(tol)],cpu,'reference',{'nt':nt,'np':np0,'method':method,'rtol':tol,'slot':i})
  rr.append(r)
  with (out/f'queue_ref_{nt}.jsonl').open('a')as f:f.write(json.dumps({k:v for k,v in r.items()if k!='data'},allow_nan=False)+'\n')
  print(r['label'],r['status'],round(r.get('wall_seconds',0),4),flush=True)
 return nt,rr
with ThreadPoolExecutor(max_workers=2)as ex:
 futures=[ex.submit(refqueue,*grid[i],cpu)for i,cpu in enumerate([cpu0,cpu1])]
 for f in as_completed(futures):
  nt,rr=f.result();refcalls[nt]=rr;records.extend(rr)
refs={}
for nt,np0 in grid:
 rr=refcalls[nt]
 if all(z['status']=='RETURNED'for z in rr):
  y=np.array(rr[1]['data']['endpoint']);s=.001+np.abs(y);d=max(float(np.max(np.abs(np.array(z['data']['endpoint'])-y)/s))for z in rr)
  refs[nt]={'y':y,'scale':s,'proxy':d,'records':[z['label']for z in rr]}
def endpoint(r,k):
 if r['status']!='RETURNED':return None,r['status']
 z=r['data']['result']
 if not z.get('success'):return None,'DRIVER_STOP_OR_REFUSAL'
 if z['t'][-1]!=.2 or len(z['endpoint'])!=k[0]*k[1]:return None,'INCOMPLETE_ENDPOINT'
 if z['attempts']!=z['accepted']+z['rejected']:return None,'WORK_LEDGER_MISMATCH'
 if z['callback_rhs']!=z['counters']['rhs_calls']or z['callback_jvp']!=z['counters']['jvp_calls']:return None,'CALLBACK_COUNTER_MISMATCH'
 return z,None
def band(z,ref):
 v=float(np.max(np.abs(np.array(z['endpoint'])-ref['y'])/ref['scale']));d=ref['proxy'];return v,[max(0,v-d),v+d]
def match(c,b,t,d):
 if b[0]<=0:return False,None
 q=[c[0]/b[1],c[1]/b[0]]
 return q[0]>=.8 and q[1]<=1.25 and max(c[1],b[1])<=t and d<=t/100,q
decisions=[]
for k in cases:
 nt,np0,t=k;row={'nt':nt,'np':np0,'target':t,'arms':{},'comparisons':{},'reference_proxy':refs.get(nt,{}).get('proxy')}
 for arm in ['candidate','RC2','P1']:
  r=cal[k,arm];z,fail=endpoint(r,k)
  q={'calibration':r['label'],'process_status':r['status'],'failure':fail}
  if z:
   q.update({'accepted':z['accepted'],'rejected':z['rejected'],'attempts':z['attempts'],'counters':z['counters'],'route':z['route'],'callback_rhs':z['callback_rhs'],'callback_jvp':z['callback_jvp'],'calibration_wall_ns':r['data']['wall_ns']})
   if nt in refs:q['error'],q['band']=band(z,refs[nt])
  row['arms'][arm]=q
 row['allocation_call']=alloc[k]['label'];row['allocation_status']=alloc[k]['status']
 if alloc[k]['status']=='RETURNED':row['allocation']=alloc[k]['data']['allocation']
 for arm in ['RC2','P1']:
  c,b=row['arms']['candidate'],row['arms'][arm];d=row['reference_proxy']
  if c['failure']or b['failure']:q={'status':'UNMATCHED_COMPARATOR_OR_CANDIDATE_FAILURE','matched':False,'reason':{'candidate':c['failure'],'baseline':b['failure']}}
  elif d is None:q={'status':'UNMATCHED_REFERENCE_UNAVAILABLE','matched':False,'reason':'one or more of three bounded reference runs unavailable'}
  else:
   yes,ratio=match(c['band'],b['band'],t,d)
   q={'status':'MATCHED_EMPIRICAL_PROXY'if yes else 'UNMATCHED_ERROR_RATIO_OR_CEILING','matched':yes,'ratio_interval':ratio,'accepted_ratio':c['accepted']/b['accepted'] if b['accepted'] else None}
  row['comparisons'][arm]=q
 decisions.append(row)
put(out/'CALIBRATION_DECISIONS.json',{'rows':decisions,'scope':'nominal tolerance once per arm; no posthoc calibration','calls':12,'reference_controls':6})
# Actual 30 paired repetitions only if both endpoints and reference passed
# the frozen matching. Keep all raw blocks if an execution terminates.
for r in decisions:
 nt,np0,t=r['nt'],r['np'],r['target'];k=(nt,np0,t)
 for arm,q in r['comparisons'].items():
  if not q['matched']:continue
  expected={a:cal[k,a]['data']['result']for a in ('candidate',arm)}
  warm=[];blocks=[];stop=None
  for rep in range(33):
   if stop:break
   b0={}
   for a in ([arm,'candidate']if rep%2==0 else ['candidate',arm]):
    z=add(native(a,nt,np0,t,'solve',cpu0,f'pair_{nt}_{t:.0e}_{arm}_{rep:02}_{a}','warmup'if rep<3 else 'timed'))
    v,fail=endpoint(z,k)
    if fail or v!=expected[a]:
     stop={'rep':rep,'arm':a,'reason':fail or 'RESULT_OR_WORK_CHANGED'};break
    b0[a]=z['data']['wall_ns']
   if stop:break
   (warm if rep<3 else blocks).append(b0)
  q.update({'timing_warmups':warm,'timing_blocks':blocks,'timing_status':'COMPLETE' if len(blocks)==30 else 'INCOMPLETE','timing_stop':stop})
  if len(blocks)==30:q['paired_median_speedup']=float(np.median([v[arm]/v['candidate']for v in blocks]))
# Scope-wide intervals only when all four locked rows have complete matched timings.
rng=np.random.default_rng(20261201);summ={}
for arm in ('RC2','P1'):
 qs=[r['comparisons'][arm]for r in decisions];eligible=[q for q in qs if q.get('timing_status')=='COMPLETE']
 s={'matched':sum(q['matched']for q in qs),'timed_complete':len(eligible),'denominator':4}
 if len(eligible)==4:
  mat=np.array([[b[arm]/b['candidate']for b in q['timing_blocks']]for q in qs]);vals=[]
  for _ in range(10000):
   v=mat[np.arange(4)[:,None],rng.integers(0,30,(4,30))];m=np.median(v,axis=1);vals.append(float(np.median(m[rng.integers(0,4,4)])))
  s.update(median=float(np.median(np.median(mat,axis=1))),lower95=float(np.quantile(vals,.025)),upper95=float(np.quantile(vals,.975)))
 else:s.update(scope_ci='UNAVAILABLE_INCOMPLETE_FROZEN_COHORT')
 summ[arm]=s
factor_rows={str(nt):{'status':r['status'],'record':r.get('data'),'label':r['label']}for nt,r in factor.items()}
# Source and result hashes verified, exact freeze identity remains.
for role,e in br.items():assert sha(e['exe'])==e['binary_sha256'] and all(sha(Path(e['worktree'])/p)==h for p,h in e['input_hashes'].items())
assert freeze['protocol_sha256']==sha(N/'PROTOCOL.json')
full={'status':'CAMPAIGN_FINISHED','rows':decisions,'summary':summ,'factor_diagnostics':factor_rows,'reference_summary':{str(nt):{'proxy':x['proxy'],'records':x['records']}for nt,x in refs.items()},'wall_seconds':time.monotonic()-start,'cpu':[cpu0,cpu1],'reference_scope':'empirical Radau/BDF proxy only','allocation_scope':'actual full call through returned Solution, excludes result destruction despite planned drop; factor diagnostic separately measures required numeric factor after warmup; not all-worker complete positive certificate','total_invocations':len(records),'calibration_invocations':sum(r['kind']=='calibration'for r in records),'timed_invocations':sum(r['kind']=='timed'for r in records),'warmup_invocations':sum(r['kind']=='warmup'for r in records),'records':[ {k:v for k,v in r.items()if k!='data'}for r in records]}
put(out/'RESULTS.json',full)
print(json.dumps({'summary':summ,'factor':{nt:r['status']for nt,r in factor_rows.items()},'reference':full['reference_summary'],'invocations':len(records),'wall_seconds':full['wall_seconds']},indent=2),flush=True)
