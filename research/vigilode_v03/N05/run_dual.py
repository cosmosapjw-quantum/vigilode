#!/usr/bin/env python3
from pathlib import Path
import subprocess,resource,os,sys,hashlib,json,time,datetime
root=Path(__file__).resolve().parents[3];os.chdir(root)
node=Path('research/vigilode_v03/N05');out=node/sys.argv[1];out.mkdir(exist_ok=False)
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
files=['Cargo.lock','rust-toolchain.toml','crates/rodas5p-core/src/norms.rs','crates/rodas5p-core/src/directed.rs',
'crates/rodas5p-integrators/src/frg_stage_dual.rs','crates/rodas5p-integrators/src/frg_guard.rs','crates/rodas5p-core/src/matrix.rs','crates/rodas5p-integrators/tests/frg_guard_contract.rs','research/vigilode_v03/N05/EXACT_RESULTS.json','research/vigilode_v03/N03/ACTUAL_TABLEAU.json','crates/rodas5p-integrators/src/integrate.rs','crates/rodas5p-integrators/src/lib.rs','crates/rodas5p-integrators/src/output.rs','crates/rodas5p-integrators/src/problem.rs','crates/rodas5p-integrators/src/adaptive.rs','crates/rodas5p-integrators/src/frg_stage_enclosure.rs','crates/rodas5p-integrators/src/frg_attempt.rs','crates/rodas5p-integrators/tests/frg_stage_dual.rs','crates/rodas5p-integrators/tests/frg_stage_enclosure.rs','research/vigilode_v03/N03/EXACT_RESULTS.json',str(node/'run_dual.py')]
before={p:sha(p) for p in files}
env=os.environ.copy()
env['CARGO_TARGET_DIR']='/home/cosmosapjw/.cargo-targets/vigilode-stage-lattice-20261124/kschain'
for k in ['RAYON_NUM_THREADS','OMP_NUM_THREADS','OPENBLAS_NUM_THREADS']:env[k]='1'
argv=['bash','tools/cargo-offline.sh','--vendor-dir','/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor','test','--frozen','-p','rodas5p-integrators','--profile','measurement','-j','2','--test','frg_stage_dual','--test','frg_stage_enclosure','--test','frg_guard_contract','--no-run','--message-format=json']
def limits():
 resource.setrlimit(resource.RLIMIT_AS,(512*1024**2,512*1024**2));resource.setrlimit(resource.RLIMIT_CPU,(80,80))
r={'node':'V03-N05','base':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'cwd':str(root),
 'rustc':subprocess.check_output(['rustc','--version'],text=True).strip(),'cargo':subprocess.check_output(['cargo','--version'],text=True).strip(),
 'started':datetime.datetime.now(datetime.timezone.utc).isoformat(),'inputs_before':before,'build_argv':argv,
 'limits':{'build_timeout':600,'build_jobs':2,'test_threads':1,'address_space_mib':512,'suite_timeout_seconds':30,'cpu_seconds_per_suite':80,'max_dimension':8,'max_attempts_per_trace':32,'max_fixtures':12,'max_scalar_goals':2,'max_budget_candidates':4}}
t=time.monotonic()
try:
 b=subprocess.run(argv,env=env,capture_output=True,text=True,timeout=600)
 (out/'build.stdout').write_text(b.stdout);(out/'build.stderr').write_text(b.stderr)
 r['build_exit']=b.returncode;r['build_seconds']=time.monotonic()-t
 r['tests']=[]
 if b.returncode==0:
  bins={}
  for l in b.stdout.splitlines():
   try:j=json.loads(l)
   except ValueError:continue
   if j.get('reason')=='compiler-artifact' and j.get('executable'):bins[j['target']['name']]=j['executable']
  for name in ['frg_stage_dual','frg_stage_enclosure','frg_guard_contract']:
   exe=bins[name];args=[exe,'--test-threads=1','--nocapture']
   t=time.monotonic()
   z=subprocess.run(args,env=env,capture_output=True,text=True,timeout=30,preexec_fn=limits)
   (out/(name+'.stdout')).write_text(z.stdout);(out/(name+'.stderr')).write_text(z.stderr)
   r['tests'].append({'name':name,'argv':args,'exit':z.returncode,'seconds':time.monotonic()-t,'binary_sha256':sha(exe)})
   print(name,z.returncode,z.stdout[-2500:],z.stderr[-1800:],flush=True)
 else:print(b.stderr[-7000:],flush=True)
finally:
 r['inputs_after']={p:sha(p) for p in files};r['inputs_unchanged']=r['inputs_before']==r['inputs_after']
 r['status']='PASS' if r.get('build_exit')==0 and len(r.get('tests',[]))==3 and all(t['exit']==0 for t in r['tests']) and r['inputs_unchanged'] else 'FAIL'
 r['finished']=datetime.datetime.now(datetime.timezone.utc).isoformat()
 (out/'EXECUTION.json').write_text(json.dumps(r,indent=2)+'\n')
 print(json.dumps({k:v for k,v in r.items() if k not in ['inputs_before','inputs_after']},indent=2),flush=True)
sys.exit(0 if r['status']=='PASS' else 1)
