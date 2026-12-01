import subprocess as S, pathlib as P, os, json, hashlib, time, resource, signal, sys
root=P.Path.cwd();N=P.Path('research/vigilode_r2/R2-N01');out=N/sys.argv[1];out.mkdir(exist_ok=False)
target=P.Path('/home/cosmosapjw/.cargo-targets/vigilode-r2-profile-20261201');assert not target.exists() if sys.argv[1]=='attempt01' else target.exists()
def sha(p):return hashlib.sha256(P.Path(p).read_bytes()).hexdigest()
paths=S.check_output(['git','ls-files','--','crates/rodas5p-core','crates/rodas5p-krylov','crates/rodas5p-integrators','Cargo.lock','Cargo.toml','rust-toolchain.toml','tools/cargo-offline.sh'],text=True).splitlines()
paths=sorted(set(paths+['crates/rodas5p-integrators/tests/r2_attempt_profile.rs',str(N/'PROFILE_PROTOCOL.json'),str(N/'run_profile.py')]))
before={p:sha(p) for p in paths if P.Path(p).is_file()}
env=os.environ.copy()
for k in ['RUSTFLAGS','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','CARGO_ENCODED_RUSTFLAGS']:env.pop(k,None)
env.update(CARGO_TARGET_DIR=str(target),CARGO_INCREMENTAL='0',RAYON_NUM_THREADS='1',OMP_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1')
cpu=min(os.sched_getaffinity(0))
def limit():
 os.sched_setaffinity(0,{cpu});resource.setrlimit(resource.RLIMIT_AS,(1024*1024**2,)*2);resource.setrlimit(resource.RLIMIT_CPU,(180,180))
def run(cmd,name,timeout,pre=None):
 t=time.monotonic()
 with (out/(name+'.stdout')).open('xb') as so,(out/(name+'.stderr')).open('xb') as se:
  proc=S.Popen(cmd,env=env,stdout=so,stderr=se,start_new_session=True,preexec_fn=pre)
  try:rc=proc.wait(timeout=timeout)
  except S.TimeoutExpired:
   os.killpg(proc.pid,signal.SIGKILL);proc.wait();rc=124
 return {'argv':cmd,'exit':rc,'seconds':time.monotonic()-t}
argv=['bash','-x','tools/cargo-offline.sh','--vendor-dir','/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor','test','--frozen','-p','rodas5p-integrators','--profile','measurement','-j','4','--test','r2_attempt_profile','--no-run','--message-format=json']
r={'node':'R2-N01','source_commit':S.check_output(['git','rev-parse','HEAD'],text=True).strip(),'instrumented':True,'cwd':str(root),'target':str(target),'rustc':S.check_output(['rustc','-vV'],text=True),'cpu':cpu,'cpu_model':next(x.split(':',1)[1].strip() for x in P.Path('/proc/cpuinfo').read_text().splitlines() if x.startswith('model name')),'inputs_before':before,'status':'RUNNING'}
def save(): (out/'EXECUTION.json').write_text(json.dumps(r,indent=2)+'\n')
save()
try:
 r['build']=run(argv,'build',600);save()
 if r['build']['exit']==0:
  arts=[json.loads(l) for l in (out/'build.stdout').read_text().splitlines() if l.startswith('{')]
  a=[x for x in arts if x.get('reason')=='compiler-artifact' and x['target']['name']=='r2_attempt_profile' and x.get('executable')]
  assert len(a)==1 and not a[0]['fresh'] and a[0]['manifest_path'].startswith(str(root)+'/')
  native=[x for x in arts if x.get('reason')=='compiler-artifact' and x['target']['name'] in ('rodas5p_core','rodas5p_krylov','rodas5p_integrators')]
  assert len(native)==3 and all(not x['fresh'] and x['manifest_path'].startswith(str(root)+'/') for x in native)
  r['binary_sha256']=sha(a[0]['executable']);r['native_artifacts']=[{'target':x['target']['name'],'fresh':x['fresh'],'manifest_path':x['manifest_path']} for x in native]
  r['test']=run([a[0]['executable'],'--test-threads=1','--nocapture'],'profile',180,limit)
  assert sha(a[0]['executable'])==r['binary_sha256']
finally:
 r['inputs_after']={p:sha(p) for p in before}
 r['inputs_unchanged']=r['inputs_before']==r['inputs_after']
 r['outputs']={p.name:sha(p) for p in out.iterdir() if p.name!='EXECUTION.json'}
 r['status']='PASS_EXECUTION' if r.get('build',{}).get('exit')==0 and r.get('test',{}).get('exit')==0 and r['inputs_unchanged'] else 'FAILED'
 save();print(r['status'],r.get('build'),r.get('test'),flush=True)
