#!/usr/bin/env python3
"""Single C9 arithmetic repair: preserve observed red, then bounded final N03 run."""
from pathlib import Path
import datetime,hashlib,json,os,resource,subprocess,time,sys
ROOT=Path(__file__).resolve().parents[4]
os.chdir(ROOT)
phase=sys.argv[1]
assert phase in ('red','final')
OUT=Path(__file__).resolve().parent/('attempt02_red' if phase=='red' else 'attempt03_final')
OUT.mkdir(exist_ok=False)
module='crates/rodas5p-integrators/src/frg_stage_enclosure.rs'
if phase=='red':
 (OUT/'frg_stage_enclosure.before.rs').write_bytes(Path(module).read_bytes())
inputs=[module,'crates/rodas5p-integrators/tests/frg_stage_enclosure.rs',
'crates/rodas5p-integrators/src/frg_attempt.rs','crates/rodas5p-integrators/src/lib.rs',
'research/vigilode_v03/N03/EXACT_RESULTS.json','research/vigilode_v03/N03/ACTUAL_TABLEAU.json',
'research/vigilode_v03/N02/EXACT_RESULTS.json','crates/rodas5p-integrators/tests/frg_attempt_contract.rs','Cargo.lock',
'research/vigilode_v03/N03/implementation_evidence/run_review_repair.py',
'research/vigilode_v03/N03/implementation_evidence/RUN_CONTRACT.json',
'crates/rodas5p-core/src/directed.rs','crates/rodas5p-core/src/residual_gain.rs']
def hashes():return {p:hashlib.sha256(Path(p).read_bytes()).hexdigest() for p in inputs}
def tool(*a):return subprocess.run(a,capture_output=True,text=True,check=True).stdout.strip()
record={'node':'V03-N03','phase':phase,'cwd':str(ROOT),'base_commit':tool('git','rev-parse','HEAD'),
'started_at_utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),
'runner_argv':sys.argv,'rustc':tool('rustc','--version'),'cargo':tool('cargo','--version'),
'input_sha256_before':hashes(),
'runtime_limits':{'threads':1,'address_space_mib':512,'cpu_seconds':300,'suite_timeout_seconds':30,
'max_dimension':8,'tested_dimensions':[1,2],'max_stage_count':16,'implemented_stage_capacity':8,
'registered_n03_test_functions':14,'exact_oracle_cases':8,'dense_parameter_intervals':4},
'build_limits':{'jobs':2,'timeout_seconds':600,'excluded_from_numerical_pilot':True}}
env=os.environ.copy();env['CARGO_TARGET_DIR']='/home/cosmosapjw/.cargo-targets/vigilode-stage-lattice-20261124/kschain'
for k in ['RAYON_NUM_THREADS','OMP_NUM_THREADS','OPENBLAS_NUM_THREADS']:env[k]='1'
build=['bash','tools/cargo-offline.sh','--vendor-dir','/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor',
'test','--frozen','-p','rodas5p-integrators','--profile','measurement','-j','2',
'--test','frg_stage_enclosure','--no-run','--message-format=json']
t=time.monotonic()
r=subprocess.run(build,capture_output=True,text=True,env=env,timeout=600)
(OUT/'build.stdout').write_text(r.stdout);(OUT/'build.stderr').write_text(r.stderr)
record['build']={'argv':build,'exit_code':r.returncode,'elapsed_seconds':time.monotonic()-t,
'stdout':'build.stdout','stderr':'build.stderr'}
tests=[]
if r.returncode==0:
 bins={}
 for line in r.stdout.splitlines():
  try:j=json.loads(line)
  except ValueError:continue
  if j.get('reason')=='compiler-artifact' and j.get('executable'):
   bins[j['target']['name']]=j['executable']
 def limits():
  resource.setrlimit(resource.RLIMIT_AS,(512*1024*1024,512*1024*1024))
  resource.setrlimit(resource.RLIMIT_CPU,(300,300))
 binary=bins['frg_stage_enclosure']
 argv=[binary]
 if phase=='red':
  argv+=['finite_readout_overflow_after_outward_adjustment_is_rejected','--exact']
 argv+=['--test-threads=1','--nocapture']
 t=time.monotonic()
 rr=subprocess.run(argv,capture_output=True,text=True,env=env,timeout=30,preexec_fn=limits)
 (OUT/'frg_stage_enclosure.stdout').write_text(rr.stdout);(OUT/'frg_stage_enclosure.stderr').write_text(rr.stderr)
 tests.append({'name':'frg_stage_enclosure','argv':argv,'exit_code':rr.returncode,'elapsed_seconds':time.monotonic()-t,
 'executable_sha256':hashlib.sha256(Path(binary).read_bytes()).hexdigest(),
 'stdout':'frg_stage_enclosure.stdout','stderr':'frg_stage_enclosure.stderr'})
record['tests']=tests
record['input_sha256_after']=hashes()
record['inputs_unchanged']=record['input_sha256_before']==record['input_sha256_after']
record['finished_at_utc']=datetime.datetime.now(datetime.timezone.utc).isoformat()
if phase=='red':
 record['status']='EXPECTED_RED_REVIEW_REGRESSION' if r.returncode==0 and len(tests)==1 and tests[0]['exit_code']==101 and 'observed readout bound before finite-result check: inf' in (OUT/'frg_stage_enclosure.stderr').read_text() and record['inputs_unchanged'] else 'UNEXPECTED_RESULT'
else:
 old=json.loads((OUT.parent/'attempt01'/'EXECUTION.json').read_text())
 relevant=['crates/rodas5p-integrators/src/frg_attempt.rs','crates/rodas5p-integrators/src/lib.rs','crates/rodas5p-integrators/tests/frg_attempt_contract.rs','research/vigilode_v03/N02/EXACT_RESULTS.json','Cargo.lock']
 unchanged={p:record['input_sha256_after'][p]==old['input_sha256_after'][p] for p in relevant}
 record['n02_regression_reuse']={'execution_record':'../attempt01/EXECUTION.json',
 'execution_sha256':hashlib.sha256((OUT.parent/'attempt01'/'EXECUTION.json').read_bytes()).hexdigest(),
 'relevant_input_unchanged':unchanged,'baseline_test_exit_code':next(t['exit_code'] for t in old['tests'] if t['name']=='frg_attempt_contract'),
 'basis':'Only the independent N03 finite-result wrappers and its new regression changed after attempt01; no N02/core code change.'}
 record['status']='PASS' if r.returncode==0 and len(tests)==1 and tests[0]['exit_code']==0 and record['inputs_unchanged'] and all(unchanged.values()) else 'FAIL'
(OUT/'EXECUTION.json').write_text(json.dumps(record,indent=2)+'\n')
print(json.dumps({'status':record['status'],'build':record['build'],'tests':tests,'inputs_unchanged':record['inputs_unchanged']},indent=2))
if r.returncode:print(r.stderr)
for test in tests:
 print((OUT/test['stdout']).read_text())
 print((OUT/test['stderr']).read_text())
