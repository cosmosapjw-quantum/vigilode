from pathlib import Path
import os,sys,subprocess as S,resource,signal,time,hashlib,json,platform
R=Path.cwd();N=Path('research/vigilode_r2/R2-N05');mode=sys.argv[1];assert mode in ['red','green','final','repair']
out=N/(mode+'01');out.mkdir(exist_ok=False)
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
tests=['r2_sphere_coloring'] if mode in ['red','green'] else ['r2_sphere_coloring','uc_sphere_sparse_contracts','uc_sparse_route_contracts','r2_sphere_crossover']
paths=set(S.check_output(['git','ls-files','--','crates/rodas5p-core','crates/rodas5p-krylov','crates/rodas5p-integrators','crates/vigilode','Cargo.lock','Cargo.toml','rust-toolchain.toml','tools/cargo-offline.sh'],text=True).splitlines())
paths.update('crates/vigilode/tests/'+t+'.rs' for t in tests);paths.update(str(N/p) for p in ['run_node.py','PROTOCOL.json'])
before={p:sha(p)for p in sorted(paths) if Path(p).is_file()}
env=os.environ.copy()
for k in ['RUSTFLAGS','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','CARGO_ENCODED_RUSTFLAGS']:env.pop(k,None)
target='/home/cosmosapjw/.cargo-targets/vigilode-r2-n03-20261201'
env.update(CARGO_TARGET_DIR=target,CARGO_INCREMENTAL='0',RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',OMP_NUM_THREADS='1',PYTHONDONTWRITEBYTECODE='1')
cpu=min(os.sched_getaffinity(0))
def limit():
 os.sched_setaffinity(0,{cpu});resource.setrlimit(resource.RLIMIT_AS,(2048*1024**2,)*2);resource.setrlimit(resource.RLIMIT_CPU,(180,180))
def run(cmd,name,timeout,pre=None):
 start=time.monotonic()
 with (out/(name+'.stdout')).open('xb')as so,(out/(name+'.stderr')).open('xb')as se:
  proc=S.Popen(cmd,cwd=R,env=env,stdout=so,stderr=se,start_new_session=True,preexec_fn=pre)
  try:rc=proc.wait(timeout=timeout)
  except S.TimeoutExpired:os.killpg(proc.pid,signal.SIGKILL);proc.wait();rc=124
 return {'argv':cmd,'exit':rc,'seconds':time.monotonic()-start}
cmd=['bash','tools/cargo-offline.sh','--vendor-dir','/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor','test','--frozen','-p','vigilode','--profile','measurement','-j','4']
for t in tests:cmd+=['--test',t]
cmd+=['--no-run','--message-format=json']
r={'node':'R2-N05','mode':mode,'source_commit':S.check_output(['git','rev-parse','HEAD'],text=True).strip(),'cwd':str(R),'target':target,'cache_scope':'same canonical worktree N03 target, not independent qualification build','rustc':S.check_output(['rustc','-vV'],text=True),'cpu':cpu,'platform':platform.platform(),'cpu_model':next(x.split(':',1)[1].strip() for x in Path('/proc/cpuinfo').read_text().splitlines() if x.startswith('model name')),'inputs_before':before,'status':'RUNNING','tests':[]}
def save():(out/'EXECUTION.json').write_text(json.dumps(r,indent=2)+'\n')
save()
try:
 r['build']=run(cmd,'build',600);save()
 if r['build']['exit']==0:
  arts=[json.loads(l)for l in (out/'build.stdout').read_text().splitlines() if l.startswith('{')]
  native=[x for x in arts if x.get('reason')=='compiler-artifact' and x['target']['name'] in ['vigilode','rodas5p_core','rodas5p_krylov','rodas5p_integrators']]
  assert len(native)==4 and all(x['manifest_path'].startswith(str(R)+'/')for x in native)
  r['native_artifacts']=[{'target':x['target']['name'],'fresh':x['fresh'],'manifest_path':x['manifest_path']}for x in native]
  for t in tests:
   a=[x for x in arts if x.get('reason')=='compiler-artifact' and x['target']['name']==t and x.get('executable')];assert len(a)==1 and a[0]['manifest_path'].startswith(str(R)+'/')
   e=a[0]['executable'];h=sha(e)
   args=[e,'--test-threads=1','--nocapture']
   if mode in ['red','green']:args+=['--exact','actual_sphere_six_colour_assembly_preserves_endpoint']
   v=run(args,t,180,limit);v.update(name=t,expected_exit=101 if mode=='red' else 0,binary_sha256=h,fresh=a[0]['fresh']);assert sha(e)==h
   r['tests'].append(v);save()
finally:
 r['inputs_after']={p:sha(p)for p in before};r['inputs_unchanged']=r['inputs_before']==r['inputs_after']
 r['outputs']={p.name:sha(p)for p in out.iterdir()if p.name!='EXECUTION.json'}
 r['status']='PASS_EXECUTION'if r.get('build',{}).get('exit')==0 and len(r['tests'])==len(tests) and all(x['exit']==x['expected_exit']for x in r['tests']) and r['inputs_unchanged']else'FAILED'
 save();print(r['status'],r.get('build'),r['tests'],flush=True)
