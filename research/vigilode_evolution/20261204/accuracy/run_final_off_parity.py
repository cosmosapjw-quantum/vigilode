#!/usr/bin/env python3
"""Final immutable-source Off witness; not a cross-toolchain timing comparison."""
from pathlib import Path
import datetime,hashlib,json,os,resource,subprocess,time
root=Path(__file__).resolve().parents[4];base=Path(__file__).resolve().parent
oldroot=root.parent/'vigilode-profile-policy-20261204'
out=base/'off_parity_final';out.mkdir(exist_ok=False)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
inputs=set(json.loads((base/'GREEN_003/RESULT.json').read_text())['inputs_after'])
inputs.update(['Cargo.lock','Cargo.toml','crates/vigilode/examples/rdi_profile.rs','crates/vigilode/examples/rdi_profile/consumer.rs','crates/vigilode/examples/rdi_profile/models.rs'])
before={p:sha(root/p) for p in sorted(inputs)}
env=os.environ.copy();env.update({k:'1' for k in ['OMP_NUM_THREADS','OPENBLAS_NUM_THREADS','MKL_NUM_THREADS','RAYON_NUM_THREADS']});env['CARGO_TARGET_DIR']=str(root/'target')
cmd=['cargo','build','--offline','--profile','measurement','-j','2','-p','vigilode','--example','rdi_profile']
t=time.monotonic();b=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=600)
(out/'build.log').write_text(b.stdout+b.stderr)
result={'build':{'argv':cmd,'exit_code':b.returncode,'wall_s':time.monotonic()-t},
'versions':{p:subprocess.check_output([p,'--version'],cwd=root,text=True).strip() for p in ['rustc','cargo']},
'old_toolchain_note':'Prior native baseline ENVIRONMENT records Rust 1.99.0; current is 1.94.1. Compare numeric/semantic bits only, not timings.',
'source_before':before,'native':[]}
assert b.returncode==0,b.stderr
def limits():resource.setrlimit(resource.RLIMIT_AS,(8*1024**3,8*1024**3))
for label,home in [('old',oldroot),('new',root)]:
    binary=home/'target/measurement/examples/rdi_profile'
    cmd=[str(binary),'run','H01','rodas-prepared-full','1e-8','12','plain','fresh']
    t=time.monotonic();run=subprocess.run(cmd,cwd=home,env=env,capture_output=True,text=True,timeout=120,preexec_fn=limits)
    (out/f'{label}.stdout.json').write_text(run.stdout);(out/f'{label}.stderr').write_text(run.stderr)
    result['native'].append({'label':label,'argv':cmd,'exit_code':run.returncode,'wall_s':time.monotonic()-t,'binary_sha256':sha(binary),'stdout_sha256':sha(out/f'{label}.stdout.json'),'wall_cap_s':120,'address_space_cap_bytes':8*1024**3})
    assert run.returncode==0,run.stderr
result['source_after']={p:sha(root/p) for p in sorted(inputs)}
result['source_changed']=[p for p in before if result['source_after'][p]!=before[p]]
result['utc']=datetime.datetime.now(datetime.timezone.utc).isoformat()
(out/'RUN.json').write_text(json.dumps(result,indent=2)+'\n')
cmd=['python3',str(base/'compare_off_parity.py'),'--directory',str(out),'--output','COMPARISON.json']
check=subprocess.run(cmd,cwd=root,capture_output=True,text=True,timeout=120)
(out/'compare.log').write_text(check.stdout+check.stderr)
print(json.dumps({'source_changed':result['source_changed'],'build_exit':b.returncode,'native_exit':[x['exit_code'] for x in result['native']],'compare_exit':check.returncode,'comparison':json.loads((out/'COMPARISON.json').read_text())}),flush=True)
assert check.returncode==0 and not result['source_changed']
