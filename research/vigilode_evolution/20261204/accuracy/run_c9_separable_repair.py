from pathlib import Path
import datetime,gzip,hashlib,json,os,resource,subprocess,time
root=Path('/home/cosmosapjw/worktrees/vigilode-coevolution-20261204')
base=root/'research/vigilode_evolution/20261204/accuracy'
test=root/'crates/vigilode/tests/prepared_sparse_interior_contracts.rs'
s=test.read_text()
a='DiffusionGrid::periodic_box::<1>([8], [1.0], [0.03])'
b='DiffusionGrid::periodic_box::<2>([4, 4], [1.0, 1.0], [0.03, 0.03])'
assert s.count(a)==1
s=s.replace(a,b)
a='matches!(result, Err(vigilode::SolveError::Unsupported(_))),'
b='matches!(result, Err(vigilode::SolveError::Unsupported(vigilode::Unsupported::SeparableDenseInteriorControl))),'
assert s.count(a)==1
test.write_text(s.replace(a,b))
fmt=subprocess.run(['rustfmt','--edition','2021',str(test)],cwd=root,capture_output=True,text=True,timeout=60)
assert fmt.returncode==0,fmt.stderr
p=root/'crates/vigilode/src/solve.rs'; original=p.read_text()
guard='''        if opts.interior_error != InteriorError::Off {
            return Err(SolveError::Unsupported(
                Unsupported::SeparableDenseInteriorControl,
            ));
        }
'''
assert original.count(guard)==1
env=os.environ.copy();env.update({k:'1' for k in ['OMP_NUM_THREADS','OPENBLAS_NUM_THREADS','MKL_NUM_THREADS','RAYON_NUM_THREADS']});env['CARGO_TARGET_DIR']=str(root/'target')
def limits():resource.setrlimit(resource.RLIMIT_AS,(8*1024**3,8*1024**3))
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run_phase(name,filtered):
    out=base/name;out.mkdir(exist_ok=False)
    inputs={'crates/vigilode/src/solve.rs':digest(p),'crates/vigilode/tests/prepared_sparse_interior_contracts.rs':digest(test)}
    (out/'SOURCE.json.gz').write_bytes(gzip.compress(json.dumps({str(x.relative_to(root)):x.read_text() for x in [p,test]}).encode(),mtime=0))
    cmd=['cargo','test','--profile','measurement','-p','vigilode','--test','prepared_sparse_interior_contracts','--offline','--locked','-j','2','--no-run','--message-format=json']
    started=time.monotonic()
    build=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=600)
    (out/'build.stdout').write_text(build.stdout);(out/'build.stderr').write_text(build.stderr)
    result={'utc':datetime.datetime.now(datetime.timezone.utc).isoformat(),'build_command':cmd,'build_exit':build.returncode,'build_wall_s':time.monotonic()-started,'source_sha256':inputs}
    if build.returncode==0:
        binaries=[x['executable'] for l in build.stdout.splitlines() if (x:=json.loads(l)).get('reason')=='compiler-artifact' and x.get('executable') and x.get('target',{}).get('name')=='prepared_sparse_interior_contracts']
        assert len(binaries)==1,binaries
        binary=Path(binaries[0]);cmd=[str(binary)]
        if filtered:cmd+=['separable_dense_router_refuses_unsupported_control_before_callbacks','--exact']
        cmd+=['--nocapture','--test-threads=1']
        started=time.monotonic();run=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=120,preexec_fn=limits)
        text=run.stdout+run.stderr;(out/'native.log').write_text(text)
        result.update({'native_command':cmd,'native_exit':run.returncode,'native_wall_s':time.monotonic()-started,'native_wall_cap_s':120,'address_space_cap_bytes':8*1024**3,'binary_sha256':digest(binary),'log_sha256':digest(out/'native.log'),'semantic_red':run.returncode!=0 and 'separable dense silently ignored WFilteredEnforce' in text,'passed_13': '13 passed; 0 failed' in text})
    result['inputs_changed']=[f for f,h in inputs.items() if digest(root/f)!=h]
    (out/'RESULT.json').write_text(json.dumps(result,indent=2)+'\n')
    print(json.dumps({'phase':name,**{k:v for k,v in result.items() if k in ['build_exit','native_exit','semantic_red','passed_13','inputs_changed']}}),flush=True)
    return result
try:
    p.write_text(original.replace(guard,''))
    red=run_phase('C9_RED_002',True)
finally:
    assert p.read_text()==original.replace(guard,'')
    p.write_text(original)
assert red.get('semantic_red') and red['native_exit']==101,red
green=run_phase('C9_GREEN_001',False)
assert green.get('passed_13') and green['native_exit']==0,green
print('ACCURACY_GUARD_TESTS_DONE',flush=True)
