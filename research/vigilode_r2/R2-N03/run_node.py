import subprocess as S, pathlib as P, os, json, hashlib, time, resource, signal, sys
root=P.Path.cwd();N=P.Path('research/vigilode_r2/R2-N03');out=N/sys.argv[1];out.mkdir(exist_ok=False)
mode=sys.argv[2];assert mode in ('red','green','profile','final','core')
target=P.Path('/home/cosmosapjw/.cargo-targets/vigilode-r2-n03-20261201')
if mode=='red':assert not target.exists()
def sha(p):return hashlib.sha256(P.Path(p).read_bytes()).hexdigest()
paths=S.check_output(['git','ls-files','--','crates/rodas5p-core','crates/rodas5p-krylov','crates/rodas5p-integrators','Cargo.lock','Cargo.toml','rust-toolchain.toml','tools/cargo-offline.sh'],text=True).splitlines()
tests={'red':['r2_affine_contracts'],'green':['r2_affine_contracts'],'profile':['r2_affine_profile'],'final':['r2_affine_contracts','r2_affine_pilot','frg_stage_enclosure','frg_stage_dual','frg_guard_contract','frg_inner_budget','r2_workspace_contracts'],'core':['frg_shifted_gain_transport','residual_gain_contract']}[mode]
package='rodas5p-core' if mode=='core' else 'rodas5p-integrators'
for t in tests:paths.append(f'crates/{package}/tests/{t}.rs')
paths.append(str(N/'run_node.py'))
paths=sorted(set(paths))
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
argv=['bash','tools/cargo-offline.sh','--vendor-dir','/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor','test','--frozen','-p',package,'--profile','measurement','-j','4']
for t in tests:argv+=['--test',t]
argv+=['--no-run','--message-format=json']
r={'node':'R2-N03','mode':mode,'source_commit':S.check_output(['git','rev-parse','HEAD'],text=True).strip(),'cwd':str(root),'target':str(target),'rustc':S.check_output(['rustc','-vV'],text=True),'cpu':cpu,'inputs_before':before,'status':'RUNNING','tests':[]}
def save():(out/'EXECUTION.json').write_text(json.dumps(r,indent=2)+'\n')
save()
try:
 r['build']=run(argv,'build',600);save()
 if r['build']['exit']==0:
  arts=[json.loads(l) for l in (out/'build.stdout').read_text().splitlines() if l.startswith('{')]
  native=[x for x in arts if x.get('reason')=='compiler-artifact' and x['target']['name'] in ('rodas5p_core','rodas5p_krylov','rodas5p_integrators')]
  assert len(native)==(1 if mode=='core' else 3) and all(x['manifest_path'].startswith(str(root)+'/') for x in native)
  if mode=='red':assert all(not x['fresh'] for x in native)
  if mode in ('green','profile','final'):assert not next(x for x in native if x['target']['name']=='rodas5p_integrators')['fresh']
  r['native_artifacts']=[{'target':x['target']['name'],'fresh':x['fresh'],'manifest_path':x['manifest_path']} for x in native]
  for name in tests:
   a=[x for x in arts if x.get('reason')=='compiler-artifact' and x['target']['name']==name and x.get('executable')]
   assert len(a)==1 and not a[0]['fresh'] and a[0]['manifest_path'].startswith(str(root)+'/')
   exe=a[0]['executable'];h=sha(exe)
   calls=[('red',['--exact','affine_no_zero_predictor_and_direct_current_solve'])] if mode=='red' else [(name,[])]
   for label,extra in calls:
    v=run([exe,'--test-threads=1','--nocapture',*extra],label,180,limit);v.update(name=label,binary_sha256=h,expected_exit=101 if label=='red' else 0)
    assert sha(exe)==h;r['tests'].append(v);save()
finally:
 r['inputs_after']={p:sha(p) for p in before};r['inputs_unchanged']=r['inputs_before']==r['inputs_after']
 r['outputs']={p.name:sha(p) for p in out.iterdir() if p.name!='EXECUTION.json'}
 r['status']='PASS_EXECUTION' if r.get('build',{}).get('exit')==0 and len(r['tests'])==len(tests) and all(t['exit']==t['expected_exit'] for t in r['tests']) and r['inputs_unchanged'] else 'FAILED'
 save();print(r['status'],r.get('build'),r['tests'],flush=True)
