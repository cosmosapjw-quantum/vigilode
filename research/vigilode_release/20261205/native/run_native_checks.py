#!/usr/bin/env python3
import datetime, hashlib, json, os, pathlib, subprocess, sys, time
root=pathlib.Path('/home/cosmosapjw/worktrees/vigilode-release-prep-20261205')
folder=root/'research/vigilode_release/20261205/native'
phase=sys.argv[1]
args=sys.argv[2:]
package='vigilode'
if args and args[0].startswith('--package='): package=args.pop(0).split('=',1)[1]
names=args or ['release_prep_native_contracts']
env=os.environ.copy()
env.update(CARGO_TARGET_DIR='/home/cosmosapjw/vigilode-preserved/20261205-release-prep/build-target', CARGO_BUILD_JOBS='2', OMP_NUM_THREADS='1', OPENBLAS_NUM_THREADS='1', MKL_NUM_THREADS='1', RAYON_NUM_THREADS='1', RUST_TEST_THREADS='1')
cmd=['cargo','test','--release','--offline','--locked','-p',package,'--no-run','--message-format=json']
for name in names: cmd += ['--test',name]
records={'phase':phase,'utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'cwd':str(root),'base_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'env':{k:env[k] for k in ['CARGO_TARGET_DIR','CARGO_BUILD_JOBS','OMP_NUM_THREADS','OPENBLAS_NUM_THREADS','MKL_NUM_THREADS','RAYON_NUM_THREADS','RUST_TEST_THREADS']},'commands':[],'sources':{}}
for rel in ['Cargo.toml','Cargo.lock','crates/vigilode/src/evo_wave04.rs','crates/vigilode/src/evo_wave05.rs','crates/vigilode/src/evo_wave06.rs','crates/rodas5p-integrators/src/output.rs','crates/rodas5p-integrators/src/lib.rs','crates/vigilode/tests/release_prep_native_contracts.rs']:
 records['sources'][rel]=hashlib.sha256((root/rel).read_bytes()).hexdigest()
def execute(command,label,seconds):
 start=time.monotonic()
 with (folder/(phase+'_'+label+'.stdout.log')).open('w') as out, (folder/(phase+'_'+label+'.stderr.log')).open('w') as err:
  try: code=subprocess.run(command,cwd=root,env=env,stdout=out,stderr=err,timeout=seconds).returncode
  except subprocess.TimeoutExpired: code=124
 row={'command':command,'timeout_seconds':seconds,'exit_code':code,'wall_seconds':time.monotonic()-start}
 records['commands'].append(row)
 (folder/(phase+'_RUN.json')).write_text(json.dumps(records,indent=2)+'\n')
 print(label,json.dumps(row),flush=True)
 return code
if execute(cmd,'compile',900)!=0: sys.exit(1)
executables={}
for line in (folder/(phase+'_compile.stdout.log')).read_text().splitlines():
 try: item=json.loads(line)
 except json.JSONDecodeError: continue
 if item.get('reason')=='compiler-artifact' and item.get('executable'):
  executables[item['target']['name']]=item['executable']
failed=False
for name in names:
 exe=executables[name]
 records.setdefault('binaries',{})[name]={'path':exe,'sha256':hashlib.sha256(pathlib.Path(exe).read_bytes()).hexdigest()}
 code=execute([exe,'--test-threads=1','--nocapture'],name,300)
 failed=failed or code!=0
print('NATIVE_PHASE_COMPLETE',phase,'failed='+str(failed),flush=True)
sys.exit(1 if failed else 0)
