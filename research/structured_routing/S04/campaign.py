"""S04 actual native stage and matched adaptive comparisons."""
from pathlib import Path
import os,sys,json,hashlib,time,signal,resource,subprocess as S,statistics as st,itertools,gzip,math,platform,collections,random
import numpy as np
N=Path(__file__).resolve().parent;R=N.parents[2];O=N/'actual01';O.mkdir(exist_ok=False)
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def put(p,v):Path(p).write_text(json.dumps(v,indent=2,allow_nan=False)+'\n')
p=rd(N/'PROTOCOL.json');arms=p['arms'];assert int((N/'BUILD.exit').read_text())==0
arts=[json.loads(l)for l in (N/'BUILD.stdout').read_text().splitlines()if l.startswith('{')]
a=[x for x in arts if x.get('reason')=='compiler-artifact'and x['target']['name']=='structured_routing_s04'and x.get('executable')]
assert len(a)==1 and not a[0]['fresh']and a[0]['manifest_path'].startswith(str(R)+'/')
exe=Path(a[0]['executable']);exe_sha=sha(exe)
inputs={k:sha(R/k)for k in ['Cargo.lock','fixtures/rodas5p_coefficients_snapshot.json','crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs','crates/rodas5p-integrators/src/lib.rs','crates/vigilode/examples/structured_routing_s04.rs']+[str((N/f).relative_to(R))for f in ('PROTOCOL.json','reference.py','campaign.py')]}
cpu=min(os.sched_getaffinity(0));start=time.monotonic();deadline=start+p['limits']['campaign_s'];load0=os.getloadavg()
env=os.environ.copy();env.update(RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',OMP_NUM_THREADS='1',PYTHONDONTWRITEBYTECODE='1')
records=[];rows=[];raw=O/'RAW.jsonl.gz';rng=random.Random(20261202)
def record(z):
 with gzip.open(raw,'at',encoding='utf-8')as f:f.write(json.dumps(z,allow_nan=False)+'\n')
def call(case,kind,arm,tol,rep=0,cmd=None,cap=12):
 if cmd is None:cmd=[str(exe),'x'.join(map(str,case['shape'])),str(case['K']),str(case['D']),str(case['T']),str(case['q_scale']),arm,str(tol)]
 limit=min(cap,max(0.,deadline-time.monotonic()))
 z={'case':case['id'],'kind':kind,'arm':arm,'tol':tol,'rep':rep,'argv':cmd,'cpu_affinity':cpu}
 if limit<=0:z.update(status='CAP_NOT_RUN',exit=None);records.append(z);record(z);return z,None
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
 record({**z,'stdout':so.decode(errors='replace'),'stderr':se.decode(errors='replace')});records.append(z);return z,data
def work_ok(x):
 w=x['result']['work'];d=x['defect'];pc=x['pc_work']
 assert w['jvp_calls']==x['actual_jvp'] and w['rhs_calls']==x['actual_rhs']
 assert w['preconditioner_apps']==pc['applications']==w.get('preconditioner_vectors',0)
 assert w['linear_solves']==x['stage_solves']['completed_solves']
 assert d['trials']==sum(d['admitted'])+d['warm_fallbacks']+d['cold_fallbacks']
 assert d['applications']==d['residual_checks']<=w['preconditioner_apps']
 if x['arm'] in ('dc1','dc2'):assert d['trials']==w['linear_solves']
 else:assert d['trials']==0
def complete(x,c):
 if x is None:return False
 y=x.get('result',{})
 return y.get('success',False)and y.get('end_t')==c['T']and y['attempts']==y['accepted']+y['rejected']and len(y['endpoint'])==math.prod(c['shape'])and all(math.isfinite(v)for v in y['endpoint'])
def parity(x,y):
 return all(x[k]==y[k]for k in ('result','defect','pc_work','stage_solves','actual_rhs','actual_jvp'))
for case in p['cases']:
 r={**case,'status':'STARTED'};rows.append(r)
 z,source=call(case,'source','source',1e-6)
 if source is None:r['status']='SOURCE_UNAVAILABLE';continue
 f=O/('source_'+case['id']+'.json');f.write_text(json.dumps(source,allow_nan=False))
 z,ref=call(case,'reference','reference',None,cmd=[sys.executable,str(N/'reference.py'),str(f)],cap=40)
 if ref is None:r['status']='REFERENCE_UNAVAILABLE';print(case['id'],r['status'],z['status'],flush=True);continue
 r['reference']={k:v for k,v in ref.items()if k!='endpoints'};d=ref['proxy'];y=np.array(ref['endpoints'][1]);scale=.001+np.abs(y)
 if d>p['target']/100:r['status']='REFERENCE_PROXY_TOO_LARGE';continue
 # Stage diagnostic separate from timed integrations. h is actual, not hbar.
 diag=[]
 for h in [1e-6,.01,.04]:
  for a in arms:
   z,x=call(case,'stage',a+'@'+str(h),1e-6)
   q={'arm':a,'h':h,'process':z['status'],'success':bool(x and x['result']['success'])}
   if q['success']:
    work_ok(x)
    rs=x['result']['stage_records'];assert len(rs)==8 and all(v['residual_norm']<=v['threshold']for v in rs)
    q.update(work=x['result']['work'],defect=x['defect'],max_reported_residual_ratio=max(v['residual_norm']/v['threshold']for v in rs),stage_solves=x['stage_solves'])
   diag.append(q)
 r['stage_diagnostics']=diag
 cal={}
 for t in p['rtols']:
  for a in arms:
   z,x=call(case,'calibration',a,t);er=float(np.max(np.abs(np.array(x['result']['endpoint'])-y)/scale))if complete(x,case)else None
   if er is not None:work_ok(x)
   cal[a,t]=(z,x,er)
 r['calibration']=[{'arm':a,'rtol':t,'status':z['status'],'E':er,'CPU_s':z.get('cpu_s'),'success':complete(x,case),'accepted':x['result'].get('accepted')if x else None,'rejected':x['result'].get('rejected')if x else None}for (a,t),(z,x,er)in cal.items()]
 matches=[]
 for ts in itertools.product(p['rtols'],repeat=len(arms)):
  es=[cal[a,t][2]for a,t in zip(arms,ts)]
  if any(e is None for e in es):continue
  lo=min(es)-d;hi=max(es)+d
  if lo>0 and hi<=p['target']and hi/lo<=1.25:matches.append((-lo,hi/lo,ts))
 if not matches:r['status']='UNMATCHED';print(case['id'],'UNMATCHED',flush=True);continue
 _,ratio,ts=min(matches);r['matched_rtols']=dict(zip(arms,ts));r['matched_ratio']=ratio;r['matched_errors']={a:cal[a,t][2]for a,t in zip(arms,ts)}
 r['stats']={a:{k:cal[a,t][1][k]for k in ('defect','pc_work','stage_solves','actual_rhs','actual_jvp')}for a,t in zip(arms,ts)}
 r['work']={a:cal[a,t][1]['result']['work']for a,t in zip(arms,ts)}
 r['steps']={a:{k:cal[a,t][1]['result'][k]for k in ('accepted','rejected','attempts')}for a,t in zip(arms,ts)}
 order0=arms.copy();rng.shuffle(order0);blocks=[];orders=[];native_walls={a:[]for a in arms};ok=True
 for rep in range(5):
  order=order0[rep:]+order0[:rep];orders.append(order);b={}
  for a in order:
   t=r['matched_rtols'][a];z,x=call(case,'timed',a,t,rep)
   if not complete(x,case)or not parity(x,cal[a,t][1])or z.get('cpu_s',0)<=0:ok=False;continue
   work_ok(x);b[a]=z['cpu_s'];native_walls[a].append(x['native_wall_ns']/1e9)
  blocks.append(b)
 r.update(blocks=blocks,orders=orders,repeat_parity=ok,repeat_native_wall_s=native_walls)
 if not ok or not all(set(b)==set(arms)for b in blocks):r['status']='INCOMPLETE_TIMING';continue
 r['CPU_median_s']={a:st.median([b[a]for b in blocks])for a in arms}
 r['native_wall_median_s']={a:st.median(v)for a,v in native_walls.items()}
 r['paired_speedup']={a:{base:st.median(b[base]/b[a]for b in blocks)for base in ('p2','pc','pc_reuse')}for a in ('dc1','dc2')}
 r['status']='MATCHED_DIAGNOSTIC'
 print(case['id'],case['family'],'ms',{a:round(v*1e3,3)for a,v in r['CPU_median_s'].items()},'S vs reuse',{a:r['paired_speedup'][a]['pc_reuse']for a in ('dc1','dc2')},'admit',{a:r['stats'][a]['defect']for a in ('dc1','dc2')},flush=True)
 put(O/'PROGRESS.json',rows)
assert sha(exe)==exe_sha and all(sha(R/k)==v for k,v in inputs.items())
groups={}
for name in ['all','exact','weak','contrast_control','reaction_control']:
 full=[x for x in rows if name=='all'or x['family']==name];m=[x for x in full if x['status']=='MATCHED_DIAGNOSTIC'];s={'denominator':len(full),'matched':len(m)}
 if m:
  s['speedup']={a:{base:{'median':st.median(v['paired_speedup'][a][base]for v in m),'geomean':math.exp(st.mean(math.log(v['paired_speedup'][a][base])for v in m)),'min':min(v['paired_speedup'][a][base]for v in m),'max':max(v['paired_speedup'][a][base]for v in m)}for base in ('p2','pc','pc_reuse')}for a in ('dc1','dc2')}
 groups[name]=s
result={'status':'BOUNDED_EXECUTION_COMPLETE','population':len(rows),'groups':groups,'rows':rows,'calls':len(records),'calls_by_kind':dict(collections.Counter(x['kind']for x in records)),'process_statuses':dict(collections.Counter(x['status']for x in records)),'elapsed_s':time.monotonic()-start,'cpu':cpu,'load_before':load0,'load_after':os.getloadavg(),'python':sys.version,'numpy':np.__version__,'platform':platform.platform(),'rustc':S.check_output(['rustc','-vV'],text=True),'binary_sha256':exe_sha,'build_stdout_sha256':sha(N/'BUILD.stdout'),'build_stderr_sha256':sha(N/'BUILD.stderr'),'inputs_before_after':inputs,'raw_sha256':sha(raw),'scope':'actual native adaptive and fixed-stage comparison; matched empirical reference only; no production qualification'}
put(O/'RESULTS.json',result)
print('RESULT',json.dumps(groups),'calls',len(records),'elapsed',result['elapsed_s'],flush=True)
