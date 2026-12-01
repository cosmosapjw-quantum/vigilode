"""S01: bounded independent reference, calibration and charged routing probes."""
from pathlib import Path
import os,sys,subprocess as S,time,resource,signal,json,gzip,hashlib,itertools,math,statistics,platform
import numpy as np
import scipy
from scipy.sparse import coo_matrix,eye
from scipy.sparse.linalg import expm_multiply,splu
from scipy.fft import dstn,idstn
N=Path(__file__).resolve().parent;R=N.parents[2]
protocol=json.loads((N/'PROTOCOL.json').read_text())
out=N/'actual01';out.mkdir(exist_ok=False)
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,allow_nan=False)+'\n')
build_exit=int((N/'BUILD.exit').read_text());assert build_exit==0
arts=[json.loads(l)for l in (N/'BUILD.stdout').read_text().splitlines()if l.startswith('{')]
native=[a for a in arts if a.get('reason')=='compiler-artifact'and a['target']['name']in ['rodas5p_core','rodas5p_krylov','rodas5p_integrators','vigilode']and 'lib'in a['target']['kind']]
assert len(native)==4 and all(not a['fresh'] and a['manifest_path'].startswith(str(R)+'/')for a in native)
a=[x for x in arts if x.get('reason')=='compiler-artifact'and x['target']['name']=='structured_routing_s01'and x.get('executable')]
assert len(a)==1 and not a[0]['fresh']and a[0]['manifest_path'].startswith(str(R)+'/')
exe=Path(a[0]['executable']);binary_sha=sha(exe)
tracked=['Cargo.toml','Cargo.lock','rust-toolchain.toml','crates/vigilode/examples/structured_routing_s01.rs',str((N/'PROTOCOL.json').relative_to(R)),str(Path(__file__).relative_to(R))]
inputs={k:sha(R/k)for k in tracked}
# All existing production files are the published source. The unique fresh
# target and native compiler artifact records are separately verified.
assert not S.check_output(['git','diff','--name-only',protocol['base'],'--','crates','Cargo.toml','Cargo.lock'],cwd=R,text=True).strip().replace('crates/vigilode/examples/structured_routing_s01.rs','').strip()
cpu=min(os.sched_getaffinity(0));start=time.monotonic();deadline=start+protocol['limits']['campaign_wall_s']
env=os.environ.copy();env.update(OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1',RAYON_NUM_THREADS='1',MKL_NUM_THREADS='1',PYTHONDONTWRITEBYTECODE='1')
arms=['sparse','p2','pc'];tols=protocol['calibration_rtols'];target=protocol['error_target']
rec=[];results=[];records_path=out/'RAW.jsonl.gz'
def write_record(z):
 with gzip.open(records_path,'at',encoding='utf-8')as f:f.write(json.dumps(z,allow_nan=False)+'\n')
def run(shape,k,arm,tol,kind,rep=0):
 cmd=[str(exe),'x'.join(map(str,shape)),str(k),arm,str(tol)]
 lim=min(protocol['limits']['native_per_call_s'],max(0.,deadline-time.monotonic()))
 z={'kind':kind,'shape':shape,'contrast':k,'arm':arm,'tol':tol,'rep':rep,'argv':cmd,'cpu_affinity':cpu}
 if lim<=0:
  z.update(status='CAP_NOT_RUN',exit=None);rec.append(z);write_record(z);return z,None
 def limit():
  os.sched_setaffinity(0,{cpu});resource.setrlimit(resource.RLIMIT_AS,(2048*1024**2,)*2);resource.setrlimit(resource.RLIMIT_CPU,(12,12))
 u=resource.getrusage(resource.RUSAGE_CHILDREN);t0=time.monotonic()
 p=S.Popen(cmd,cwd=R,env=env,stdout=S.PIPE,stderr=S.PIPE,start_new_session=True,preexec_fn=limit)
 try:so,se=p.communicate(timeout=lim);rc=p.returncode
 except S.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);so,se=p.communicate();rc=124
 wall=time.monotonic()-t0;v=resource.getrusage(resource.RUSAGE_CHILDREN);cpu_s=v.ru_utime+v.ru_stime-u.ru_utime-u.ru_stime
 z.update(exit=rc,status='RETURNED'if rc==0 else 'TIMEOUT'if rc==124 else'PROCESS_FAILURE',wall_s=wall,cpu_s=cpu_s,stdout_sha256=hashlib.sha256(so).hexdigest(),stderr_sha256=hashlib.sha256(se).hexdigest())
 data=None
 if rc==0:
  try:data=json.loads(so)
  except Exception as e:z.update(status='PARSE_FAILURE',error=str(e))
 write_record({**z,'stdout':so.decode(errors='replace'),'stderr':se.decode(errors='replace')})
 rec.append(z)
 return z,data
def independent(shape,k,source):
 d=len(shape);n=math.prod(shape);ids=np.arange(n)
 strides=np.cumprod([1]+shape[:-1]);coords=[(ids//s)%m for s,m in zip(strides,shape)]
 coef=np.ones(n) if k==1 else np.where(sum(x>=m//2 for x,m in zip(coords,shape))%2==0,.25,1.75)
 assert float(coef.mean())==1.
 # Independent oriented-face assembly, wall penalties. All interior faces
 # are added once. Symmetric K and nonnegative wall killing terms.
 i0=[];j0=[];g0=[];wall=np.zeros(n)
 for x,m,s in zip(coords,shape,strides):
  rate=.03*(m+1)**2
  i=ids[x+1<m];j=i+s
  i0.append(i);j0.append(j);g0.append(rate*(coef[i]+coef[j])/2)
  wall+=(x==0)*rate*coef+(x==m-1)*rate*coef
 i=np.concatenate(i0);j=np.concatenate(j0);g=np.concatenate(g0)
 rr=np.concatenate([i,i,j,j,ids]);cc=np.concatenate([i,j,i,j,ids]);vv=np.concatenate([-g,g,g,-g,-wall-.5])
 A=coo_matrix((vv,(rr,cc)),shape=(n,n)).tocsc();A.sum_duplicates();A.sort_indices()
 assert A.nnz==source['nnz'] and (A-A.T).nnz==0
 y=np.array(source['y0']);z=A@y
 backwards=[]
 for v,o in zip(source['directions'],source['actions']):
  v=np.array(v);o=np.array(o);err=np.max(np.abs(A@v-o));scale=np.max(abs(A)@np.abs(v))
  backwards.append(float(err/max(1.,scale)))
 assert max(backwards)<1e-13
 assert np.max(A@np.ones(n))<=-.5+1e-11
 # Uniformization of the real substochastic generator; analytic tail bound.
 nu=float(max(-A.diagonal()));B=eye(n,format='csc')+A/nu
 B.eliminate_zeros();assert B.data.min()>=0. and np.max(B@np.ones(n))<=1+1e-13
 mu=nu*.2;K=math.ceil(mu+12*math.sqrt(mu+1)+40)
 assert mu<600 and K<1200
 tail=math.exp(-mu+(K+1)*(1+math.log(mu/(K+1))))
 assert tail<1e-16
 w=math.exp(-mu);v=y.copy();q=w*v
 for j0 in range(1,K+1):
  v=B@v;w*=mu/j0;q+=w*v
 r=expm_multiply(A*.2,y,traceA=float(.2*A.diagonal().sum()))
 scale=.001+np.abs(r);proxy=float(np.max(np.abs(q-r)/scale))
 # Third independent spectral calculation for constant coefficients.
 analytic=None
 if k==1:
  # C-order reshape with x fastest.
  lam=np.zeros(tuple(reversed(shape)))
  for axis,m in enumerate(reversed(shape)):
   v=-4*.03*(m+1)**2*np.sin(np.pi*np.arange(1,m+1)/(2*(m+1)))**2
   sh=[1]*d;sh[axis]=m;lam+=v.reshape(sh)
  z=idstn(dstn(y.reshape(tuple(reversed(shape))),type=1,norm='ortho')*np.exp(.2*(lam-.5)),type=1,norm='ortho').ravel()
  analytic=float(np.max(np.abs(z-r)/scale));proxy=max(proxy,analytic)
 assert proxy<1e-9
 # Independent graph/structure diagnostic. SuperLU factor fill is not faer
 # actual storage or runtime. Compare across shapes using one shift.
 F=splu(eye(n,format='csc')*.0-A+eye(n,format='csc')*100.,permc_spec='MMD_AT_PLUS_A')
 def nd(sh):
  if not sh or min(sh)==0:return (0,0)
  if math.prod(sh)<=16:
   m=math.prod(sh);return m*m,m*m*m
  a=max(range(len(sh)),key=lambda a:sh[a]);sep=math.prod(sh)//sh[a];lo=list(sh);hi=list(sh);lo[a]=sh[a]//2;hi[a]=sh[a]-lo[a]-1
  l=nd(lo);h=nd(hi);return sep**2+l[0]+h[0],sep**3+l[1]+h[1]
 mem,flops=nd(list(shape))
 record={'shape':shape,'contrast':k,'n':n,'nnz':int(A.nnz),'nu':nu,'mu':mu,'terms':K+1,'poisson_tail_analytic':tail,'truncation_abs_bound_ideal':tail*float(np.max(np.abs(y))),'reference_disagreement_proxy':proxy,'dst_reference_disagreement':analytic,'action_backward_scaled':backwards,'superlu_factor_slots':int(F.L.nnz+F.U.nnz),'superlu_fill_ratio':float((F.L.nnz+F.U.nnz)/A.nnz),'separator_storage_proxy':mem,'separator_factor_work_proxy':flops,'spectrum_bounds':[1.,1.]if k==1 else[.25,1.75],'endpoint':r.tolist(),'uniformization_endpoint':q.tolist()}
 write_record({'kind':'reference','data':record})
 return r,proxy,{key:value for key,value in record.items()if key not in ('endpoint','uniformization_endpoint')}
def completed(data,T):
 if data is None:return False
 z=data['result'];return z.get('success',False)and z.get('end_t')==T and z['accepted']+z['rejected']==z['attempts'] and all(math.isfinite(x)for x in z['endpoint'])
def cost(z):return z['cpu_s']
def identity(data):return data['result']
for shape,k in itertools.product(protocol['shapes'],protocol['contrasts']):
 row={'shape':shape,'n':math.prod(shape),'contrast':k,'status':'STARTED'}
 results.append(row)
 if time.monotonic()>=deadline:row['status']='CAP_NOT_RUN';continue
 z,source=run(shape,k,'source',1e-6,'source')
 if source is None:row['status']='SOURCE_UNAVAILABLE';continue
 try:r,d,features=independent(shape,k,source)
 except Exception as e:
  row.update(status='REFERENCE_REFUSED',error=repr(e));print(shape,k,row['status'],repr(e),flush=True);continue
 row['features']=features
 # Prefix observations are generated before the full endpoint population.
 pref={}
 for arm in arms:
  z,x=run(shape,k,'prefix-'+arm,1e-6,'prefix')
  pref[arm]={**z,'success':completed(x,.01),'accepted':x['result'].get('accepted')if x else None}
 row['prefix']=pref
 elig=[a for a in arms if pref[a]['success'] and pref[a]['cpu_s']>0]
 row['prefix_choice']=min(elig,key=lambda a:pref[a]['cpu_s'])if elig else None
 row['prefix_total_cpu']=sum(v.get('cpu_s',0)for v in pref.values())
 cal={};scale=.001+np.abs(r)
 for tol in tols:
  for arm in arms:
   z,x=run(shape,k,arm,tol,'calibration')
   er=float(np.max(np.abs(np.array(x['result']['endpoint'])-r)/scale))if completed(x,.2) else None
   cal[arm,tol]=(z,x,er)
 row['calibration']=[{'arm':a,'rtol':t,'status':z['status'],'E':e,'CPU_s':z.get('cpu_s'),'success':completed(x,.2),'accepted':x['result'].get('accepted')if x else None,'rejected':x['result'].get('rejected')if x else None}for (a,t),(z,x,e)in cal.items()]
 matches=[]
 for ts in itertools.product(tols,repeat=3):
  es=[cal[a,t][2]for a,t in zip(arms,ts)]
  if any(e is None for e in es):continue
  lo=min(e-d for e in es);hi=max(e+d for e in es)
  if lo>0 and hi<=target and hi/lo<=1.25:
   matches.append((-lo,hi/lo,ts))
 if not matches:
  row['status']='UNMATCHED';print(shape,k,'UNMATCHED',[(x['arm'],x['rtol'],x['E'])for x in row['calibration']],flush=True);continue
 _,ratio,ts=min(matches);row['matched_rtols']=dict(zip(arms,ts));row['matched_ratio']=ratio
 row['matched_errors']={a:cal[a,t][2]for a,t in zip(arms,ts)}
 times={a:[]for a in arms};walls={a:[]for a in arms};native_walls={a:[]for a in arms};parity=True
 for rep in range(3):
  for i0 in range(3):
   a=arms[(i0+rep)%3];t=row['matched_rtols'][a];z,x=run(shape,k,a,t,'timed',rep)
   if not completed(x,.2)or identity(x)!=identity(cal[a,t][1]) or z.get('cpu_s',0)<=0:parity=False;continue
   times[a].append(cost(z));walls[a].append(z['wall_s']);native_walls[a].append(x['native_wall_ns']/1e9)
 row['repeat_CPU_s']=times;row['repeat_wall_s']=walls;row['repeat_native_wall_s']=native_walls
 row['repeat_parity']=parity
 if not parity or not all(len(x)==3 for x in times.values()):
  row['status']='INCOMPLETE_TIMING';continue
 c={a:statistics.median(v)for a,v in times.items()}
 row['CPU_median_s']=c;row['native_wall_median_s']={a:statistics.median(v)for a,v in native_walls.items()}
 row['work']={a:cal[a,t][1]['result']['work']for a,t in zip(arms,ts)}
 row['steps']={a:{k:cal[a,t][1]['result'][k]for k in ('accepted','rejected','attempts')}for a,t in zip(arms,ts)}
 oracle=min(c,key=c.get)
 rules={'always_sparse':'sparse','always_p2':'p2','always_pc':'pc','dimension':'sparse'if len(shape)==2 else'p2','thin':'sparse'if len(shape)==2 or min(shape)<=4 else'p2','prefix':row['prefix_choice']}
 row['best_measured']=oracle
 row['rules']={k:{'arm':a,'uncharged_regret':c[a]/c[oracle],'charged_regret':(c[a]+(row['prefix_total_cpu']if k=='prefix'else 0))/c[oracle]}for k,a in rules.items()if a is not None}
 row['status']='MATCHED_DIAGNOSTIC'
 print(shape,k,row['status'],c,'choice',oracle,'prefix',row['prefix_choice'],'regret',row['rules']['prefix']['charged_regret']if 'prefix'in row['rules']else None,flush=True)
 put(out/'PROGRESS.json',results)
finish=time.monotonic()
assert sha(exe)==binary_sha and all(sha(R/k)==v for k,v in inputs.items())
matched=[r for r in results if r['status']=='MATCHED_DIAGNOSTIC']
summary={}
for k in ['always_sparse','always_p2','always_pc','dimension','thin','prefix']:
 a=[r['rules'][k]['charged_regret']for r in matched if k in r['rules']]
 if a:summary[k]={'cases':len(a),'median':statistics.median(a),'max':max(a),'mean':statistics.mean(a)}
put(out/'RESULTS.json',{'status':'BOUNDED_EXECUTION_COMPLETE','population':len(results),'matched_timed':len(matched),'rows':results,'rule_regret':summary,'calls':len(rec),'calls_by_kind':{k:sum(x['kind']==k for x in rec)for k in sorted(set(x['kind']for x in rec))},'elapsed_s':finish-start,'cpu_affinity':cpu,'load_after':os.getloadavg(),'python':sys.version,'scipy':scipy.__version__,'numpy':np.__version__,'platform':platform.platform(),'rustc':S.check_output(['rustc','-vV'],text=True),'binary_sha256':binary_sha,'build_stdout_sha256':sha(N/'BUILD.stdout'),'build_stderr_sha256':sha(N/'BUILD.stderr'),'inputs':inputs,'raw_sha256':sha(records_path),'raw_record_count':len(rec)+sum('features'in r for r in results),'scope':'exploratory CPU-inclusive complete-process measurements, not qualification. No predictor promoted from this cohort.'})
print('RESULT',len(matched),'/',len(results),'calls',len(rec),'elapsed',finish-start,summary,flush=True)
