from pathlib import Path
import json,subprocess as S,hashlib,os,sys,shutil,resource,signal,time
N=Path(__file__).resolve().parent;R=N.parents[2]; lock=json.loads((N/'INPUT_LOCK.json').read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def git(*a,cwd=R):return S.check_output(['git',*a],cwd=cwd,text=True).strip()
def write(p,x):p.write_text(json.dumps(x,indent=2)+'\n')
role=sys.argv[1];assert role in ('rc2','current')
commit=lock['rc2' if role=='rc2' else 'base']
wd=Path('/home/cosmosapjw/worktrees/vigilode-r2-n06-'+role+'-20261201')
target=Path('/home/cosmosapjw/.cargo-targets/vigilode-r2-n06-'+role+'-20261201')
out=N/('build_'+role);out.mkdir(exist_ok=False)
assert not wd.exists() and not target.exists()
S.run(['git','worktree','add','--detach',str(wd),commit],cwd=R,check=True)
assert git('rev-parse','HEAD',cwd=wd)==commit and not git('status','--porcelain',cwd=wd)
fixture=Path('crates/vigilode/tests/uc_sphere_problems/mod.rs')
(wd/fixture).parent.mkdir(exist_ok=True)
if (wd/fixture).exists():assert (wd/fixture).read_bytes()==(R/fixture).read_bytes()
else:shutil.copyfile(R/fixture,wd/fixture)
common=(N/'sphere_runner.rs.txt').read_text()
if role=='current':
 dispatch='''match arm{
 "candidate"=>VigilODE::solve_sparse(&counted(op.problem(Some(grid.sparsity_pattern()?)),rc,jc),SPAN,y,&opts,vigilode::SparseLuPath::FlopThreshold),
 "P1"=>VigilODE::solve_matrix_free(&counted(op.problem(None),rc,jc),SPAN,y,&opts,MfStageSolvePolicy::ColumnTested),
 _=>panic!("unknown current arm"),
 }'''
 factor=(N/'factor_diag.rs.txt').read_text()
else:
 dispatch='''let _=grid;assert_eq!(arm,"RC2");
 let p=counted(op.problem(None),rc,jc);
 use vigilode::release_endpoint::{EndpointOutcome,EndpointPolicy,ReleaseEndpoint};
 let pol=EndpointPolicy{derivatives:vigilode::DerivativeFallback::ProvidedOnly,regime:vigilode::ProblemRegime::Stiff,..Default::default()};
 match ReleaseEndpoint::solve(&p,SPAN,y,&opts,pol)?{EndpointOutcome::Implicit(s)=>Ok(s),_=>panic!("RC2 nonimplicit route")}'''
 factor='panic!("factor diagnostic only candidate");'
src=Path('crates/vigilode/examples/r2_n06_sphere.rs')
(wd/src).write_text(common.replace('/* ARM_DISPATCH */',dispatch).replace('/* FACTOR_DIAGNOSTIC */',factor))
# All tracked solver sources are still byte-identical to the commit.
assert not git('diff','--name-only',cwd=wd)
tracked=git('ls-files','--','crates','fixtures','Cargo.toml','Cargo.lock','rust-toolchain.toml','tools/cargo-offline.sh',cwd=wd).splitlines()
inputs={p:sha(wd/p)for p in sorted(set(tracked+[str(src),str(fixture)])) if (wd/p).is_file()}
env=os.environ.copy()
for k in ['RUSTFLAGS','RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','CARGO_ENCODED_RUSTFLAGS']:env.pop(k,None)
env.update(CARGO_TARGET_DIR=str(target),CARGO_INCREMENTAL='0',RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',MKL_NUM_THREADS='1',OMP_NUM_THREADS='1',PYTHONDONTWRITEBYTECODE='1')
vendor='/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor'
# One cargo test build with example and applicable tests; no release LTO.
cmd=['bash','tools/cargo-offline.sh','--vendor-dir',vendor,'test','--frozen','-p','vigilode','--profile','measurement','-j','2','--example','r2_n06_sphere','--no-run','--message-format=json']
tests=['uc_p3_front_door_adapters','unified_frontend_contracts','uc_sparse_route_contracts','release_endpoint_contracts','switching_contracts','uc_sphere_sparse_contracts'] if role=='current' else ['release_endpoint_contracts']
for t in tests:cmd+=['--test',t]
# cargo test --example produces a test harness by default; build normal
# executable separately after compiling the tests in the same source target.
cmd.remove('--example');cmd.remove('r2_n06_sphere')
rec={'role':role,'commit':commit,'tree':git('rev-parse','HEAD^{tree}',cwd=wd),'worktree':str(wd),'target':str(target),'rustc':S.check_output(['rustc','-vV'],cwd=wd,text=True),'input_hashes':inputs,'status':'RUNNING','builds':[],'tests':[]}
def save():write(out/'EXECUTION.json',rec)
def run(cmd,name,timeout,aff=False):
 t=time.monotonic()
 def lim():
  os.sched_setaffinity(0,{min(os.sched_getaffinity(0))});resource.setrlimit(resource.RLIMIT_AS,(4096*1024**2,)*2);resource.setrlimit(resource.RLIMIT_CPU,(120,120))
 with (out/(name+'.stdout')).open('xb')as so,(out/(name+'.stderr')).open('xb')as se:
  p=S.Popen(cmd,cwd=wd,env=env,start_new_session=True,stdout=so,stderr=se,preexec_fn=lim if aff else None)
  try:rc=p.wait(timeout=timeout)
  except S.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait();rc=124
 return {'argv':cmd,'exit':rc,'seconds':time.monotonic()-t,'label':name}
def arts(name):return [json.loads(x)for x in (out/(name+'.stdout')).read_text().splitlines()if x.startswith('{')]
save()
try:
 b=run(cmd,'tests_build',600);rec['builds'].append(b);save()
 if b['exit']!=0:raise RuntimeError("test build failed")
 ar=arts('tests_build');native=[x for x in ar if x.get('reason')=='compiler-artifact' and x['target']['name'] in ['rodas5p_core','rodas5p_krylov','rodas5p_integrators','vigilode']]
 assert len(native)==4 and all(not x['fresh'] and x['manifest_path'].startswith(str(wd)+'/')for x in native)
 rec['fresh_native_artifacts']=[{'name':x['target']['name'],'fresh':x['fresh'],'manifest_path':x['manifest_path']}for x in native]
 for t in tests:
  a=[x for x in ar if x.get('reason')=='compiler-artifact' and x['target']['name']==t and x.get('executable')];assert len(a)==1 and not a[0]['fresh']
  e=a[0]['executable'];h=sha(e);z=run([e,'--test-threads=1','--nocapture'],t,120,True);z['binary_sha256']=h;assert sha(e)==h;rec['tests'].append(z);save()
 b=run(['bash','tools/cargo-offline.sh','--vendor-dir',vendor,'build','--frozen','-p','vigilode','--profile','measurement','-j','2','--example','r2_n06_sphere','--message-format=json'],'example_build',600);rec['builds'].append(b);save()
 if b['exit']!=0:raise RuntimeError("example build failed")
 ar=arts('example_build');a=[x for x in ar if x.get('reason')=='compiler-artifact' and x['target']['name']=='r2_n06_sphere' and x.get('executable')]
 assert len(a)==1 and not a[0]['fresh'] and a[0]['manifest_path'].startswith(str(wd)+'/')
 rec['exe']=a[0]['executable'];rec['binary_sha256']=sha(rec['exe'])
 rec['status']='PASS_EXECUTION' if all(t['exit']==0 for t in rec['tests'])else 'TEST_FAILURE'
finally:
 rec['inputs_unchanged']=all(sha(wd/p)==h for p,h in inputs.items()) and not git('diff','--name-only',cwd=wd)
 rec['outputs']={p.name:sha(p)for p in out.iterdir()if p.name!='EXECUTION.json'}
 save();print(role,rec['status'],rec.get('exe'),rec.get('tests'),flush=True)
