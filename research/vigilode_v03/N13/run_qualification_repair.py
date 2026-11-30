#!/usr/bin/env python3
"""N13 bounded baseline-only calibration; no fabricated optimized arm or speedup."""
from pathlib import Path
import os,sys,json,subprocess as S,hashlib,time,resource,datetime,argparse,shutil
N=Path(__file__).resolve().parent;root=N.parents[2]
p=argparse.ArgumentParser();p.add_argument('--matrix',required=True);p.add_argument('--output',required=True);p.add_argument('--repair-current-from',required=True);args=p.parse_args()
matrix=Path(args.matrix).resolve();out=Path(args.output).resolve()
m=json.loads(matrix.read_text());assert m['frozen_candidate'] is None and len(m['calibration_runs'])==168
out.mkdir(exist_ok=False,parents=True)
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def put(p,x):p.write_text(json.dumps(x,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
def git(w,*a):return S.check_output(['git','-C',str(w),*a],text=True).strip()
target=Path('/home/cosmosapjw/.cargo-targets/vigilode-v03-n13-current-isolated-20261130');assert not target.exists();target.mkdir()
env=os.environ.copy();env.update(CARGO_TARGET_DIR=str(target),RAYON_NUM_THREADS='1',OMP_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1')
vendor='/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor'
test='crates/rodas5p-integrators/tests/frg_n13_native_control.rs'
rc=Path('/home/cosmosapjw/worktrees/vigilode-v03-n13-rc2-control-20261130')
allowed=sorted(os.sched_getaffinity(0));cpu=allowed[0]
def limit():
 os.sched_setaffinity(0,{cpu})
 resource.setrlimit(resource.RLIMIT_AS,(512*1024**2,)*2)
 resource.setrlimit(resource.RLIMIT_CPU,(30,30))
argv=['bash','tools/cargo-offline.sh','--vendor-dir',vendor,'test','--frozen','-p','rodas5p-integrators','--profile','measurement','-j','2','--test','frg_n13_native_control','--no-run','--message-format=json']
env_keys=['CARGO_TARGET_DIR','RAYON_NUM_THREADS','OMP_NUM_THREADS','OPENBLAS_NUM_THREADS','RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','RUSTC_WRAPPER','CARGO_HOME']
r={'node':'V03-N13','scope':'baseline controls only; process elapsed not used for speedup','matrix_sha256':sha(matrix),'harness_sha256':sha(root/test),'runner_sha256':sha(__file__),'cpu_affinity':[cpu],'host_allowed_affinity':allowed,'cpu_model':next((v.split(':',1)[1].strip() for v in Path('/proc/cpuinfo').read_text().splitlines() if v.startswith('model name')),'unknown'),'kernel':os.uname().release,'env':{k:env.get(k) for k in env_keys},'rustc':S.check_output(['rustc','-vV'],text=True),'cargo':S.check_output(['cargo','--version'],text=True),'vendor_dir':vendor,'build_argv':argv,'limits':m['limits'],'arms':{},'started_utc':datetime.datetime.now(datetime.timezone.utc).isoformat()}
def snap(w):
 paths=git(w,'ls-files','--','Cargo.lock','Cargo.toml','rust-toolchain.toml','crates/rodas5p-core','crates/rodas5p-krylov','crates/rodas5p-integrators','tools/cargo-offline.sh').splitlines()
 # Bound all tracked sources in relevant crates + harness, not only selected paths.
 return {v:sha(w/v) for v in sorted(set(paths+[test])) if (w/v).is_file()}
prior=Path(args.repair_current_from).resolve()
old=json.loads((prior/'RUN_MANIFEST.json').read_text())
assert old['status']=='EXECUTED' and old['matrix_sha256']==r['matrix_sha256'] and old['harness_sha256']==r['harness_sha256']
assert old['arms']['rc2_control']['build_exit']==0 and len(old['arms']['rc2_control']['cases'])==84
def freshness(path):
 return {j['target']['name']:j['fresh'] for l in path.read_text().splitlines() if l.startswith('{') for j in [json.loads(l)] if j.get('reason')=='compiler-artifact' and j['target']['name'] in ('rodas5p_core','rodas5p_krylov','rodas5p_integrators','frg_n13_native_control')}
f_old=freshness(prior/'rc2_control'/'build.stdout');f_bad=freshness(prior/'current_native_control'/'build.stdout')
assert len(f_old)==len(f_bad)==4 and not any(f_old.values()) and all(f_bad.values())
assert old['arms']['rc2_control']['binary_sha256']==old['arms']['current_native_control']['binary_sha256']
assert old['arms']['rc2_control']['inputs_unchanged']
# Reuse only actual independently compiled RC2 arm. The original current
# arm is retained in raw/, excluded from admissible calibration.
shutil.copytree(prior/'rc2_control',out/'rc2_control')
r['arms']['rc2_control']=old['arms']['rc2_control']
r['arms']['rc2_control']['build_freshness']=f_old
r['arms']['rc2_control']['reused_valid_evidence_from']=str(prior/'RUN_MANIFEST.json')
r['repair']={'prior_manifest_sha256':sha(prior/'RUN_MANIFEST.json'),'invalid_current_arm_reason':'shared target cache: all relevant current artifacts fresh=true; binary identical to RC2; source-specific compilation not established','invalid_current_records':84,'admitted_calibration_limit':168,'actual_executions_including_invalid':252,'replacement_only':84,'prior_current_freshness':f_bad,'fresh_isolated_target':str(target)}
for arm,w,commit in [('current_native_control',root,m['base'])]:
 a=out/arm;a.mkdir()
 assert git(w,'rev-parse','HEAD')==commit and not git(w,'diff','--name-only')
 before=snap(w);assert before[test]==r['harness_sha256']
 entry={'commit':commit,'tree':git(w,'rev-parse','HEAD^{tree}'),'cwd':str(w),'inputs_before':before,'build_argv':argv,'cases':[]};r['arms'][arm]=entry
 t=time.monotonic()
 try:
  b=S.run(argv,cwd=w,env=env,capture_output=True,text=True,timeout=600)
  (a/'build.stdout').write_text(b.stdout);(a/'build.stderr').write_text(b.stderr)
  entry.update(build_exit=b.returncode,build_seconds=time.monotonic()-t)
  if b.returncode==0:
   fresh=freshness(a/'build.stdout');entry['build_freshness']=fresh
   assert len(fresh)==4 and not any(fresh.values()),fresh
   bins=[j['executable'] for l in b.stdout.splitlines() if l.startswith('{') for j in [json.loads(l)] if j.get('reason')=='compiler-artifact' and j.get('executable') and j['target']['name']=='frg_n13_native_control']
   assert len(bins)==1
   exe=Path(bins[0]);entry['executable']=str(exe);entry['binary_sha256']=sha(exe)
   for x in [z for z in m['calibration_runs'] if z['arm']==arm]:
    ce=env.copy();ce.update(N13_ID=str(x['id']),N13_TOL=str(x['tol']))
    cmd=[str(exe),'--exact','one_registered_native_control','--test-threads=1','--nocapture']
    t=time.monotonic();name=f"P{x['id']:02}_{x['tol']:.0e}"
    assert sha(exe)==entry['binary_sha256']
    try:
     z=S.run(cmd,cwd=w,env=ce,text=True,capture_output=True,timeout=30,preexec_fn=limit)
     rc0=z.returncode;so=z.stdout;se=z.stderr;status='executed' if rc0==0 else 'failed'
    except S.TimeoutExpired as e:rc0=124;so=(e.stdout or b'').decode();se=(e.stderr or b'').decode();status='timeout'
    (a/(name+'.stdout')).write_text(so);(a/(name+'.stderr')).write_text(se)
    records=[json.loads(l.split('N13_CONTROL ',1)[1]) for l in so.splitlines() if 'N13_CONTROL ' in l]
    if rc0==0 and len(records)!=1:status='invalid'
    record=records[0] if len(records)==1 else None
    entry['cases'].append({**x,'argv':cmd,'env':{'N13_ID':ce['N13_ID'],'N13_TOL':ce['N13_TOL']},'exit':rc0,'status':status,'process_seconds_diagnostic':time.monotonic()-t,'stdout':name+'.stdout','stderr':name+'.stderr','stdout_sha256':sha(a/(name+'.stdout')),'stderr_sha256':sha(a/(name+'.stderr')),'record':record})
   assert sha(exe)==entry['binary_sha256']
  else:print(arm,'BUILD_FAILED',b.stderr[-3500:],flush=True)
 except S.TimeoutExpired as e:
  entry.update(build_exit=124,build_seconds=time.monotonic()-t);(a/'build.stdout').write_bytes(e.stdout or b'');(a/'build.stderr').write_bytes(e.stderr or b'')
 finally:
  after=snap(w);entry['inputs_after']=after;entry['inputs_unchanged']=before==after
  entry['build_log_hashes']={k:sha(a/k) for k in ('build.stdout','build.stderr') if (a/k).exists()}
  put(out/'RUN_MANIFEST.json',r)
  print(arm,entry.get('build_exit'),len(entry['cases']),sum(x['status']=='executed' for x in entry['cases']),flush=True)
r['finished_utc']=datetime.datetime.now(datetime.timezone.utc).isoformat()
r['status']='EXECUTED' if all(x['build_exit']==0 and len(x['cases'])==84 and x['inputs_unchanged'] for x in r['arms'].values()) else 'PARTIAL'
put(out/'RUN_MANIFEST.json',r)
print(r['status'],flush=True)
