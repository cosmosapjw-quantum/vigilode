"""Frozen holdout evaluation of real auto and fixed routes, charged process CPU."""
from pathlib import Path
import os,sys,json,hashlib,time,signal,resource,subprocess as S,statistics,itertools,gzip,math,platform,collections
import numpy as np
N=Path(__file__).resolve().parent;R=N.parents[2];O=N/'actual01';O.mkdir(exist_ok=False)
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def put(p,v):Path(p).write_text(json.dumps(v,indent=2,allow_nan=False)+'\n')
p=rd(N/'PROTOCOL.json');policy=rd(N/'POLICY.json')
assert int((N/'BUILD.exit').read_text())==0
arts=[json.loads(l)for l in (N/'BUILD.stdout').read_text().splitlines()if l.startswith('{')]
native=[a for a in arts if a.get('reason')=='compiler-artifact'and a['target']['name']in ['rodas5p_core','rodas5p_krylov','rodas5p_integrators','vigilode']and 'lib'in a['target']['kind']]
assert len(native)==4 and all(not a['fresh'] and a['manifest_path'].startswith(str(R)+'/')for a in native)
a=[x for x in arts if x.get('reason')=='compiler-artifact'and x['target']['name']=='structured_routing_s02'and x.get('executable')]
assert len(a)==1 and not a[0]['fresh']and a[0]['manifest_path'].startswith(str(R)+'/')
exe=Path(a[0]['executable']);exe_sha=sha(exe)
tracked=['Cargo.toml','Cargo.lock','rust-toolchain.toml','crates/vigilode/examples/structured_routing_s02.rs']+[str((N/f).relative_to(R))for f in ('PROTOCOL.json','POLICY.json','TRAINING.json','train.py','reference.py','campaign.py')]
inputs={k:sha(R/k)for k in tracked}
assert not S.check_output(['git','diff','--name-only',p['base'],'--','crates','Cargo.toml','Cargo.lock'],cwd=R,text=True).strip().replace('crates/vigilode/examples/structured_routing_s02.rs','').strip()
assert sha(R/'research/structured_routing/S01/actual01/RESULTS.json')==policy['training_sha256']
cpu=min(os.sched_getaffinity(0));start=time.monotonic();deadline=start+p['limits']['campaign_wall_s'];load0=os.getloadavg()
env=os.environ.copy();env.update(RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',OMP_NUM_THREADS='1',PYTHONDONTWRITEBYTECODE='1')
records=[];rows=[];raw=O/'RAW.jsonl.gz';arms=p['arms']
def record(z):
 with gzip.open(raw,'at',encoding='utf-8')as f:f.write(json.dumps(z,allow_nan=False)+'\n')
def call(case,kind,arm,tol,rep=0,cmd=None,cap=12):
 if cmd is None:cmd=[str(exe),'x'.join(map(str,case['shape'])),str(case['K']),case['law'],arm,str(tol)]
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
 z.update(status='RETURNED'if rc==0 else'TIMEOUT'if rc==124 else'PROCESS_FAILURE',exit=rc,cpu_s=cpu_s,wall_s=dt,maxrss_children_cumulative_kib=v.ru_maxrss,stdout_sha256=hashlib.sha256(so).hexdigest(),stderr_sha256=hashlib.sha256(se).hexdigest())
 data=None
 if rc==0:
  try:data=json.loads(so)
  except Exception as e:z.update(status='PARSE_FAILURE',error=str(e))
 record({**z,'stdout':so.decode(errors='replace'),'stderr':se.decode(errors='replace')});records.append(z)
 return z,data
def complete(x,n):
 if x is None:return False
 y=x.get('result',{})
 return y.get('success',False)and y.get('end_t')==.2 and y['attempts']==y['accepted']+y['rejected'] and len(y['endpoint'])==n and all(math.isfinite(v)for v in y['endpoint'])
def proc_info(z):return {k:v for k,v in z.items()if k not in ('argv',)}
for case in p['cases']:
 r={**case,'n':math.prod(case['shape']),'status':'STARTED'};rows.append(r);n=r['n']
 # Independent choice before any new full endpoint solve or reference.
 z,choice=call(case,'predict','predict',1e-6)
 r['prediction_process']=proc_info(z)
 if choice is None:r['status']='PREDICT_UNAVAILABLE';continue
 r['choice']=choice['choice'];r['features']=choice['features'];r['predict_selector_ns']=choice['selector_ns']
 assert r['choice'] in arms and r['choice']==min(choice['features']['cost'],key=choice['features']['cost'].get)
 z,source=call(case,'source','source',1e-6)
 if source is None:r['status']='SOURCE_UNAVAILABLE';continue
 f=O/('source_'+case['id']+'.json')
 f.write_text(json.dumps(source,allow_nan=False))
 z,ref=call(case,'reference','reference',None,cmd=[sys.executable,str(N/'reference.py'),str(f)],cap=40)
 r['reference_process']=proc_info(z)
 # source is duplicated in raw, and the reference input is preserved exactly
 # as this JSON file for reproducibility.
 if ref is None:r['status']='REFERENCE_UNAVAILABLE';print(case['id'],r['status'],z['status'],flush=True);continue
 r['reference']={k:v for k,v in ref.items()if k!='endpoints'};d=ref['proxy'];y=np.array(ref['endpoints'][1]);scale=.001+np.abs(y)
 if d>p['target']/100:r['status']='REFERENCE_PROXY_TOO_LARGE';continue
 cal={}
 for t in p['rtols']:
  for a in arms:
   z,x=call(case,'calibration',a,t)
   er=float(np.max(np.abs(np.array(x['result']['endpoint'])-y)/scale))if complete(x,n)else None
   cal[a,t]=(z,x,er)
 r['calibration']=[{'arm':a,'rtol':t,'status':z['status'],'E':er,'CPU_s':z.get('cpu_s'),'success':complete(x,n),'accepted':x['result'].get('accepted')if x else None,'rejected':x['result'].get('rejected')if x else None}for (a,t),(z,x,er)in cal.items()]
 matches=[]
 for ts in itertools.product(p['rtols'],repeat=3):
  es=[cal[a,t][2]for a,t in zip(arms,ts)]
  if any(e is None for e in es):continue
  lo=min(es)-d;hi=max(es)+d
  if lo>0 and hi<=p['target'] and hi/lo<=1.25:matches.append((-lo,hi/lo,ts))
 if not matches:
  r['status']='UNMATCHED';print(case['id'],'UNMATCHED',r['choice'],flush=True);continue
 _,ratio,ts=min(matches);r['matched_rtols']=dict(zip(arms,ts));r['matched_ratio']=ratio;r['matched_errors']={a:cal[a,t][2]for a,t in zip(arms,ts)}
 r['steps']={a:{k:cal[a,t][1]['result'][k]for k in ('accepted','rejected','attempts')}for a,t in zip(arms,ts)}
 r['work']={a:cal[a,t][1]['result']['work']for a,t in zip(arms,ts)}
 timed=arms+['auto'];cpu_times={a:[]for a in timed};wall={a:[]for a in timed};native_walls={a:[]for a in timed};selector=[];parity=True
 for rep in range(3):
  for i in range(4):
   a=timed[(i+rep)%4];b=r['choice']if a=='auto'else a;t=r['matched_rtols'][b];z,x=call(case,'timed',a,t,rep)
   if not complete(x,n)or x['executed']!=b or x['result']!=cal[b,t][1]['result'] or z.get('cpu_s',0)<=0:
    parity=False;continue
   if a=='auto':
    assert x['selection']==r['features'] and x['selector_ns']>0
    selector.append(x['selector_ns'])
   cpu_times[a].append(z['cpu_s']);wall[a].append(z['wall_s']);native_walls[a].append(x['native_wall_ns']/1e9)
 r['repeat_CPU_s']=cpu_times;r['repeat_wall_s']=wall;r['repeat_native_wall_s']=native_walls;r['selector_ns']=selector;r['parity']=parity
 if not parity or not all(len(v)==3 for v in cpu_times.values()):
  r['status']='INCOMPLETE_TIMING';continue
 c={a:statistics.median(v)for a,v in cpu_times.items()};r['CPU_median_s']=c
 r['native_wall_median_s']={a:statistics.median(v)for a,v in native_walls.items()}
 best=min(arms,key=lambda a:c[a]);r['oracle']=best
 dim='sparse'if len(case['shape'])==2 else'p2'
 sep='pc'if case['K']==1 else dim
 r['regret']={a:c[a]/c[best]for a in timed};r['regret'].update(dimension=c[dim]/c[best],separability=c[sep]/c[best],predicted_route_uncharged=c[r['choice']]/c[best])
 r['actual_auto_vs_dimension']=c[dim]/c['auto'];r['actual_auto_vs_separability']=c[sep]/c['auto'];r['auto_cost_vs_direct_selected']=c['auto']/c[r['choice']]
 r['status']='MATCHED_DIAGNOSTIC'
 print(case['id'],case['shape'],case['K'],case['law'],'choice',r['choice'],'oracle',best,'ms',{a:round(v*1e3,3)for a,v in c.items()},'auto_regret',round(r['regret']['auto'],4),flush=True)
 put(O/'PROGRESS.json',rows)
assert sha(exe)==exe_sha and all(sha(R/k)==v for k,v in inputs.items())
matched=[x for x in rows if x['status']=='MATCHED_DIAGNOSTIC']
summ={}
for k in ('sparse','p2','pc','auto','dimension','separability','predicted_route_uncharged'):
 v=[x['regret'][k]for x in matched]
 if v:summ[k]={'cases':len(v),'median':statistics.median(v),'max':max(v),'mean':statistics.mean(v),'geometric_mean':math.exp(statistics.mean(math.log(z)for z in v))}
result={'status':'BOUNDED_EXECUTION_COMPLETE','population':len(rows),'matched_timed':len(matched),'actual_choices_correct':sum(x['choice']==x['oracle']for x in matched),'rows':rows,'regret':summ,'actual_auto_vs_dimension_median':statistics.median([x['actual_auto_vs_dimension']for x in matched])if matched else None,'actual_auto_vs_separability_median':statistics.median([x['actual_auto_vs_separability']for x in matched])if matched else None,'calls':len(records),'calls_by_kind':dict(collections.Counter(x['kind']for x in records)),'process_statuses':dict(collections.Counter(x['status']for x in records)),'elapsed_s':time.monotonic()-start,'cpu':cpu,'load_before':load0,'load_after':os.getloadavg(),'python':sys.version,'numpy':np.__version__,'platform':platform.platform(),'rustc':S.check_output(['rustc','-vV'],text=True),'binary_sha256':exe_sha,'build_stdout_sha256':sha(N/'BUILD.stdout'),'build_stderr_sha256':sha(N/'BUILD.stderr'),'inputs_before_after':inputs,'raw_sha256':sha(raw),'scope':'8 frozen held-out cases; actual charged auto timing, empirical same-achieved-error comparison; no default selection or release qualification'}
put(O/'RESULTS.json',result)
print('RESULT',result['matched_timed'],'/',len(rows),'correct',result['actual_choices_correct'],'calls',len(records),'elapsed',result['elapsed_s'],'regret',summ,flush=True)
