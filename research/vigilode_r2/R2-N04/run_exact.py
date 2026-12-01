from pathlib import Path
import os,sys,subprocess as S,resource,signal,time,hashlib,json,platform
N=Path(__file__).resolve().parent;R=N.parents[2]
out=N/'exact01';out.mkdir(exist_ok=False)
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
lock=json.loads((N/'INPUT_LOCK.json').read_text());paths=[R/x['path']for x in lock['files']]+[N/x for x in ['PROTOCOL.json','run_exact.py','sturm_exact.py','construct_tables.py']]
before={str(p.relative_to(R)):sha(p)for p in paths}
assert all(before[x['path']]==x['sha256']for x in lock['files'])
cpu=min(os.sched_getaffinity(0));env=os.environ.copy();env.update(OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1',MKL_NUM_THREADS='1',PYTHONDONTWRITEBYTECODE='1')
def limit():
 os.sched_setaffinity(0,{cpu});resource.setrlimit(resource.RLIMIT_AS,(1024*1024**2,)*2);resource.setrlimit(resource.RLIMIT_CPU,(120,120))
r={'base_commit':lock['base'],'base_tree':lock['tree'],'cwd':str(R),'python':sys.version,'platform':platform.platform(),'cpu':cpu,'inputs_before':before,'status':'RUNNING','runs':[]}
def save():(out/'EXECUTION.json').write_text(json.dumps(r,indent=2)+'\n')
save()
try:
 for name in ['sturm_exact','construct_tables']:
  cmd=[sys.executable,str(N/(name+'.py'))];start=time.monotonic()
  with (out/(name+'.stdout')).open('xb')as so,(out/(name+'.stderr')).open('xb')as se:
   p=S.Popen(cmd,cwd=R,env=env,start_new_session=True,preexec_fn=limit,stdout=so,stderr=se)
   try:rc=p.wait(timeout=120)
   except S.TimeoutExpired:os.killpg(p.pid,signal.SIGKILL);p.wait();rc=124
  r['runs'].append({'argv':cmd,'exit':rc,'seconds':time.monotonic()-start});save()
  if rc:break
finally:
 after={str(p.relative_to(R)):sha(p)for p in paths};r['inputs_after']=after;r['inputs_unchanged']=before==after
 outputs=list(out.glob('*.stdout'))+list(out.glob('*.stderr'))+[N/f for f in ['STURM_CERTIFICATE.json','PROPOSALS.json','TABLE_RESULTS.json'] if (N/f).is_file()]+list((N/'tables').glob('*.json'))
 r['outputs']={str(p.relative_to(R)):sha(p)for p in outputs}
 r['status']='PASS_EXECUTION'if len(r['runs'])==2 and all(x['exit']==0 for x in r['runs'])and r['inputs_unchanged']else'FAILED'
 save();print(r['status'],r['runs'],flush=True)
