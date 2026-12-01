"""S03: descriptor-frozen crossover, actual auto vs actual simple, charged."""
from pathlib import Path
import os,sys,json,hashlib,time,signal,resource,subprocess as S,statistics as st,itertools,gzip,math,platform,collections,random
import numpy as np
N=Path(__file__).resolve().parent;R=N.parents[2];O=N/'actual01';O.mkdir(exist_ok=False)
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def put(p,v):Path(p).write_text(json.dumps(v,indent=2,allow_nan=False)+'\n')
p=rd(N/'PROTOCOL.json');cases=rd(N/'CASES.json');policy=R/'research/structured_routing/S02/POLICY.json'
assert sha(policy)==cases['source_policy_sha256']
assert int((N/'BUILD.exit').read_text())==0
arts=[json.loads(l)for l in (N/'BUILD.stdout').read_text().splitlines()if l.startswith('{')]
native=[a for a in arts if a.get('reason')=='compiler-artifact'and a['target']['name']in ['rodas5p_core','rodas5p_krylov','rodas5p_integrators','vigilode']and 'lib'in a['target']['kind']]
assert len(native)==4 and all(not a['fresh'] and a['manifest_path'].startswith(str(R)+'/')for a in native)
a=[x for x in arts if x.get('reason')=='compiler-artifact'and x['target']['name']=='structured_routing_s03'and x.get('executable')]
assert len(a)==1 and not a[0]['fresh']and a[0]['manifest_path'].startswith(str(R)+'/')
exe=Path(a[0]['executable']);exe_sha=sha(exe)
tracked=['Cargo.toml','Cargo.lock','rust-toolchain.toml','crates/vigilode/examples/structured_routing_s03.rs',str(policy.relative_to(R))]+[str((N/f).relative_to(R))for f in ('PROTOCOL.json','CASES.json','design.py','reference.py','campaign.py')]
inputs={k:sha(R/k)for k in tracked}
assert S.check_output(['git','diff','--name-only',p['base'],'--','crates','Cargo.toml','Cargo.lock'],cwd=R,text=True).strip()=='crates/vigilode/examples/structured_routing_s03.rs'
cpu=min(os.sched_getaffinity(0));start=time.monotonic();deadline=start+p['limits']['campaign_s'];load0=os.getloadavg()
env=os.environ.copy();env.update(RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',OMP_NUM_THREADS='1',PYTHONDONTWRITEBYTECODE='1')
records=[];rows=[];raw=O/'RAW.jsonl.gz';arms=p['arms'];policies=p['policies'];rng=random.Random(20261202)
def record(z):
 with gzip.open(raw,'at',encoding='utf-8')as f:f.write(json.dumps(z,allow_nan=False)+'\n')
def call(case,kind,arm,tol,rep=0,cmd=None,cap=12):
 if cmd is None:cmd=[str(exe),'x'.join(map(str,case['shape'])),str(case['K']),str(case['D']),str(case['T']),str(case['q_scale']),arm,str(tol)]
 limit=min(cap,max(0.,deadline-time.monotonic()))
 z={'case':case['id'],'kind':kind,'arm':arm,'tol':tol,'rep':rep,'argv':cmd,'cpu_affinity':cpu}
 if limit<=0:
  z.update(status='CAP_NOT_RUN',exit=None);records.append(z);record(z);return z,None
 def limits():
  os.sched_setaffinity(0,{cpu});resource.setrlimit(resource.RLIMIT_AS,(2048*1024**2,)*2);resource.setrlimit(resource.RLIMIT_CPU,(cap,cap))
 u=resource.getrusage(resource.RUSAGE_CHILDREN);t0=time.monotonic()
 pr=S.Popen(cmd,cwd=R,env=env,stdout=S.PIPE,stderr=S.PIPE,start_new_session=True,preexec_fn=limits)
 try:so,se=pr.communicate(timeout=limit);rc=pr.returncode
 except S.TimeoutExpired:os.killpg(pr.pid,signal.SIGKILL);so,se=pr.communicate();rc=124
 v=resource.getrusage(resource.RUSAGE_CHILDREN);dt=time.monotonic()-t0;cpu_s=v.ru_utime+v.ru_stime-u.ru_utime-u.ru_stime
 z.update(status='RETURNED'if rc==0 else'TIMEOUT'if rc==124 else'PROCESS_FAILURE',exit=rc,cpu_s=cpu_s,wall_s=dt,stdout_sha256=hashlib.sha256(so).hexdigest(),stderr_sha256=hashlib.sha256(se).hexdigest())
 data=None
 if rc==0:
  try:data=json.loads(so)
  except Exception as e:z.update(status='PARSE_FAILURE',error=str(e))
 record({**z,'stdout':so.decode(errors='replace'),'stderr':se.decode(errors='replace')});records.append(z)
 return z,data
def complete(x,c):
 if x is None:return False
 y=x.get('result',{})
 return y.get('success',False)and y.get('end_t')==c['T'] and y['attempts']==y['accepted']+y['rejected'] and len(y['endpoint'])==math.prod(c['shape']) and all(math.isfinite(v)for v in y['endpoint'])
def meta(z):return {k:v for k,v in z.items()if k!='argv'}
# All descriptor predictions are obtained and validated before ANY holdout solve.
for case in cases['rows']:
 r={**case,'status':'STARTED'};rows.append(r)
 z,x=call(case,'predict','predict',1e-6)
 r['prediction_process']=meta(z)
 if x is None:r['status']='PREDICT_UNAVAILABLE';continue
 assert x['choice']==case['descriptor']['choice'] and x['simple']==case['descriptor']['simple']
 assert all(math.isclose(x['features']['cost'][a],case['descriptor']['predicted_cost'][a],rel_tol=1e-12)for a in arms)
 r['choices']={'auto':x['choice'],'simple':x['simple']};r['features']=x['features'];r['prediction_selector_ns']=x['selector_ns']
put(O/'CHOICES_BEFORE_SOLVES.json',[{k:r[k]for k in ('id','status','descriptor','choices','features')if k in r}for r in rows])
for r in rows:
 if r['status']!='STARTED':continue
 case=r
 z,source=call(case,'source','source',1e-6)
 if source is None:r['status']='SOURCE_UNAVAILABLE';continue
 f=O/('source_'+case['id']+'.json');f.write_text(json.dumps(source,allow_nan=False))
 z,ref=call(case,'reference','reference',None,cmd=[sys.executable,str(N/'reference.py'),str(f)],cap=40)
 r['reference_process']=meta(z)
 if ref is None:r['status']='REFERENCE_UNAVAILABLE';print(case['id'],r['status'],z['status'],flush=True);continue
 r['reference']={k:v for k,v in ref.items()if k!='endpoints'};d=ref['proxy'];y=np.array(ref['endpoints'][1]);scale=.001+np.abs(y)
 if d>p['target']/100:r['status']='REFERENCE_PROXY_TOO_LARGE';continue
 cal={}
 for t in p['rtols']:
  for a in arms:
   z,x=call(case,'calibration',a,t)
   er=float(np.max(np.abs(np.array(x['result']['endpoint'])-y)/scale))if complete(x,case)else None
   cal[a,t]=(z,x,er)
 r['calibration']=[{'arm':a,'rtol':t,'status':z['status'],'E':er,'CPU_s':z.get('cpu_s'),'success':complete(x,case),'accepted':x['result'].get('accepted')if x else None,'rejected':x['result'].get('rejected')if x else None}for (a,t),(z,x,er)in cal.items()]
 matches=[]
 for ts in itertools.product(p['rtols'],repeat=3):
  es=[cal[a,t][2]for a,t in zip(arms,ts)]
  if any(e is None for e in es):continue
  lo=min(es)-d;hi=max(es)+d
  if lo>0 and hi<=p['target'] and hi/lo<=1.25:matches.append((-lo,hi/lo,ts))
 if not matches:
  r['status']='UNMATCHED';print(case['id'],'UNMATCHED',r['choices'],flush=True);continue
 _,ratio,ts=min(matches);r['matched_rtols']=dict(zip(arms,ts));r['matched_ratio']=ratio;r['matched_errors']={a:cal[a,t][2]for a,t in zip(arms,ts)}
 r['steps']={a:{k:cal[a,t][1]['result'][k]for k in ('accepted','rejected','attempts')}for a,t in zip(arms,ts)}
 r['work']={a:cal[a,t][1]['result']['work']for a,t in zip(arms,ts)}
 timed=arms+policies;order0=timed.copy();rng.shuffle(order0)
 blocks=[];orders=[];sel={a:[]for a in policies};parity=True;native_wall={a:[]for a in timed}
 for rep in range(5):
  order=order0[rep:]+order0[:rep];orders.append(order);b0={}
  for a in order:
   b=r['choices'].get(a,a);t=r['matched_rtols'][b];z,x=call(case,'timed',a,t,rep)
   if not complete(x,case)or x['executed']!=b or x['result']!=cal[b,t][1]['result']or z.get('cpu_s',0)<=0:
    parity=False;continue
   if a=='auto':assert x['selection']==r['features']
   if a in policies:sel[a].append(x['selector_ns'])
   b0[a]=z['cpu_s'];native_wall[a].append(x['native_wall_ns']/1e9)
  blocks.append(b0)
 r.update(blocks=blocks,orders=orders,selector_ns=sel,repeat_parity=parity,repeat_native_wall_s=native_wall)
 if not parity or not all(set(b)==set(timed)for b in blocks):
  r['status']='INCOMPLETE_TIMING';continue
 c={a:st.median([b[a]for b in blocks])for a in timed};r['CPU_median_s']=c
 r['native_wall_median_s']={a:st.median(v)for a,v in native_wall.items()}
 best=min(arms,key=c.get);r['oracle']=best
 r['regret']={a:c[a]/c[best]for a in timed}
 r['paired_speedups']=[b['simple']/b['auto']for b in blocks];r['median_paired_speedup']=st.median(r['paired_speedups'])
 r['status']='MATCHED_DIAGNOSTIC'
 print(case['id'],case['shape'],case['K'],case['q_scale'],r['choices'],'oracle',best,'CPU ms',{a:round(v*1e3,3)for a,v in c.items()},'paired S',round(r['median_paired_speedup'],5),flush=True)
 put(O/'PROGRESS.json',rows)
assert sha(exe)==exe_sha and all(sha(R/k)==v for k,v in inputs.items())
groups={}
for name,cond in [('all',lambda x:True),('disagreement',lambda x:x['descriptor']['disagreement']),('control',lambda x:not x['descriptor']['disagreement'])]:
 full=[x for x in rows if cond(x)];m=[x for x in full if x['status']=='MATCHED_DIAGNOSTIC']
 s={'denominator':len(full),'matched':len(m)}
 if m:
  q=[x['median_paired_speedup']for x in m];s.update(auto_correct=sum(x['choices']['auto']==x['oracle']for x in m),simple_correct=sum(x['choices']['simple']==x['oracle']for x in m),paired_speedup_median=st.median(q),paired_speedup_geomean=math.exp(st.mean(math.log(z)for z in q)),paired_speedup_min=min(q),paired_speedup_max=max(q),auto_regret_max=max(x['regret']['auto']for x in m),simple_regret_max=max(x['regret']['simple']for x in m),sum_median_CPU_s={a:sum(x['CPU_median_s'][a]for x in m)for a in arms+policies})
 groups[name]=s
result={'status':'BOUNDED_EXECUTION_COMPLETE','population':len(rows),'groups':groups,'rows':rows,'calls':len(records),'calls_by_kind':dict(collections.Counter(x['kind']for x in records)),'process_statuses':dict(collections.Counter(x['status']for x in records)),'elapsed_s':time.monotonic()-start,'cpu':cpu,'load_before':load0,'load_after':os.getloadavg(),'python':sys.version,'numpy':np.__version__,'platform':platform.platform(),'rustc':S.check_output(['rustc','-vV'],text=True),'binary_sha256':exe_sha,'build_stdout_sha256':sha(N/'BUILD.stdout'),'build_stderr_sha256':sha(N/'BUILD.stderr'),'inputs_before_after':inputs,'raw_sha256':sha(raw),'scope':'descriptor-selected crossover and controls; empirical same-error matched, actual charged policy comparisons, no general population inference'}
put(O/'RESULTS.json',result)
print('RESULT',json.dumps(groups),'calls',len(records),'elapsed',result['elapsed_s'],flush=True)
