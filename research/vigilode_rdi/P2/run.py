from pathlib import Path
import datetime as dt,hashlib,json,os,subprocess,time,collections
p=Path(__file__).resolve().parent; root=p.parents[2]
plan=json.loads((p/'PLAN.json').read_text())
binary=Path(os.environ['CARGO_TARGET_DIR'])/'measurement/examples/rdi_p2'
def sha(q):return hashlib.sha256(q.read_bytes()).hexdigest()
names=['Cargo.lock','crates/vigilode/examples/rdi_p2.rs','crates/rodas5p-core/src/frg_imex_algebra.rs','crates/rodas5p-core/src/residual_gain.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs','crates/vigilode/examples/imex_adversarial_bench/cases.rs','research/vigilode_rdi/H0/REFERENCES.json','research/vigilode_rdi/P1/PARTITION_CONTRACT.json','research/vigilode_rdi/P2/PLAN.json','research/vigilode_rdi/P2/run.py']
pins=[{'path':n,'before':sha(root/n)} for n in names]
env=dict(os.environ,RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1')
t0=time.monotonic()
receipt={'source_head':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'binary_sha256':sha(binary),'start':dt.datetime.now(dt.timezone.utc).isoformat(),'inputs':pins,'campaign_cap_s':240,'case_cap_s':120,'heldout_calls':0}
jobs=[]
for k,tol in enumerate(plan['rtols']):
 for j,c in enumerate(plan['cases']):
  arms=plan['arms'];off=(k+j)%4
  jobs.extend((c,a,tol) for a in arms[off:]+arms[:off])
statuses=collections.Counter()
with (p/'RUNS.jsonl').open('w') as f:
 for i,(c,a,tol) in enumerate(jobs):
  base={'case':c,'arm':a,'rtol':tol}
  remaining=240-(time.monotonic()-t0)
  if remaining<1:row=dict(base,status='campaign_cap_not_run')
  else:
   cmd=['prlimit','--as=8589934592:8589934592','--','taskset','-c','0','timeout',str(max(1,min(120,int(remaining))))+'s',str(binary),c,a,str(tol)]
   st=time.monotonic()
   try:
    r=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=max(2,min(125,remaining+1)))
    if r.returncode:row=dict(base,status='timeout' if r.returncode==124 else 'process_failure',exit_code=r.returncode,stderr=r.stderr[-3000:])
    else:
     row=json.loads(r.stdout);assert all(row[k]==v for k,v in base.items())
   except subprocess.TimeoutExpired:row=dict(base,status='timeout')
   except Exception as e:row=dict(base,status='runner_error',message=str(e))
   row['process_seconds']=time.monotonic()-st;row['argv']=cmd
  f.write(json.dumps(row,allow_nan=False)+'\n');f.flush();statuses[row['status']]+=1
  if i%12==11:print(i+1,len(jobs),dict(statuses),flush=True)
for q in pins:q['after']=sha(root/q['path']);assert q['after']==q['before']
assert receipt['binary_sha256']==sha(binary)
receipt.update({'planned':len(jobs),'statuses':dict(statuses),'raw_sha256':sha(p/'RUNS.jsonl'),'runtime_seconds':time.monotonic()-t0,'end':dt.datetime.now(dt.timezone.utc).isoformat()})
(p/'RUN_RECEIPT.json').write_text(json.dumps(receipt,indent=2)+'\n')
print(receipt,flush=True)
