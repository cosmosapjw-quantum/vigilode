from pathlib import Path
import subprocess as S,os,hashlib,json,time,resource,signal
N=Path('research/vigilode_r2/R2-N05');d=N/'lu01';d.mkdir(exist_ok=False)
R=Path.cwd();vendor=Path('/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor')
sha=lambda p:hashlib.sha256(Path(p).read_bytes()).hexdigest()
paths=['crates/rodas5p-core/examples/r2_sphere_lu_storage.rs','crates/rodas5p-core/src/sparse_direct.rs','Cargo.lock','rust-toolchain.toml',str(vendor/'faer-0.24.4/src/sparse/linalg/lu.rs'),str(N/'LU_INPUTS.json'),str(N/'run_lu_probe.py')]
before={p:sha(p)for p in paths}
env=os.environ.copy()
for k in ['RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER']:env.pop(k,None)
env.update(CARGO_TARGET_DIR='/home/cosmosapjw/.cargo-targets/vigilode-r2-n03-20261201',CARGO_INCREMENTAL='0',RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1')
def lim():
 os.sched_setaffinity(0,{min(os.sched_getaffinity(0))});resource.setrlimit(resource.RLIMIT_AS,(2048*1024**2,)*2);resource.setrlimit(resource.RLIMIT_CPU,(60,60))
def run(cmd,name,timeout,pre=None):
 t=time.monotonic()
 with (d/(name+'.stdout')).open('xb')as so,(d/(name+'.stderr')).open('xb')as se:
  p=S.Popen(cmd,env=env,start_new_session=True,preexec_fn=pre,stdout=so,stderr=se)
  try:rc=p.wait(timeout=timeout)
  except S.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait();rc=124
 return {'argv':cmd,'exit':rc,'seconds':time.monotonic()-t}
b=run(['bash','tools/cargo-offline.sh','--vendor-dir',str(vendor),'build','--frozen','-p','rodas5p-core','--profile','measurement','-j','4','--example','r2_sphere_lu_storage','--message-format=json'],'build',600)
r={'build':b,'status':'FAILED','inputs_before':before}
if b['exit']==0:
 arts=[json.loads(l)for l in (d/'build.stdout').read_text().splitlines()if l.startswith('{')]
 a=[x for x in arts if x.get('reason')=='compiler-artifact' and x['target']['name']=='r2_sphere_lu_storage' and x.get('executable')]
 assert len(a)==1 and not a[0]['fresh'] and a[0]['manifest_path'].startswith(str(R)+'/')
 exe=a[0]['executable'];h=sha(exe);r['binary_sha256']=h
 r['run']=run([exe,str(N/'LU_INPUTS.json')],'probe',60,lim);assert sha(exe)==h
 if r['run']['exit']==0:
  rows=[json.loads(l.split('R5_LU ',1)[1])for l in (d/'probe.stdout').read_text().splitlines()if 'R5_LU ' in l]
  assert len(rows)==4 and {(x['nt'],x['np'],x['h'])for x in rows}=={(a,b,h)for a,b in [(16,32),(32,64)]for h in [1e-6,.01]}
  (N/'LU_STORAGE.json').write_text(json.dumps({'status':'PASS_SCOPED_DIAGNOSTIC_REPLAY','rows':rows,'limits':'Actual selected faer branch replay on exact same pattern/parameters, numeric vector lengths at two initial shifts only; not all trajectory, not logical factor nnz or memory capacity.'},indent=2)+'\n')
  r['status']='PASS_EXECUTION'
r['inputs_after']={p:sha(p)for p in paths};r['inputs_unchanged']=before==r['inputs_after'];assert r['inputs_unchanged']
r['outputs']={str(p):sha(p)for p in list(d.glob('*.stdout'))+list(d.glob('*.stderr'))+[N/'LU_STORAGE.json']if p.is_file()}
(d/'EXECUTION.json').write_text(json.dumps(r,indent=2)+'\n');print(r['status'],r.get('build'),r.get('run'));print((d/'probe.stdout').read_text()if (d/'probe.stdout').exists()else(d/'build.stderr').read_text())

