from pathlib import Path
import datetime as dt,hashlib,json,os,subprocess,time,collections
p=Path(__file__).resolve().parent;root=p.parents[2]
plan=json.loads((p/'PLAN.json').read_text())
binary=Path(os.environ['CARGO_TARGET_DIR'])/'measurement/examples/rdi_k2'
def sha(q):return hashlib.sha256(q.read_bytes()).hexdigest()
names=['Cargo.lock','crates/vigilode/examples/rdi_k2.rs','crates/rodas5p-integrators/src/rdi_bordered_imex.rs','crates/rodas5p-integrators/src/lib.rs','crates/rodas5p-core/src/low_rank_bordered.rs','crates/rodas5p-core/src/bordered.rs','crates/vigilode/src/imex_spatial.rs','crates/vigilode/src/spatial/separable.rs','crates/rodas5p-integrators/src/current_w_projection.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs','crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs','crates/rodas5p-krylov/src/shared_basis.rs','crates/rodas5p-krylov/src/gmres_staged.rs','crates/rodas5p-core/src/resolvent_transport.rs','crates/vigilode/examples/imex_adversarial_bench/cases.rs','research/vigilode_rdi/H0/REFERENCES.json','research/vigilode_rdi/H1/LIMIT_MAP.json','research/vigilode_rdi/K2/PLAN.json','research/vigilode_rdi/K2/run.py']
pins=[{'path':n,'before':sha(root/n)} for n in names]
env=dict(os.environ,RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1')
t0=time.monotonic()
receipt={'source_head':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'binary_sha256':sha(binary),'start':dt.datetime.now(dt.timezone.utc).isoformat(),'inputs':pins,'campaign_cap_s':300,'case_cap_s':120,'heldout_calls':0}
jobs=[]
def arms(c):
 return plan['arms']+(['spectral'] if c in plan['spectral_supported'] else [])
for i,c in enumerate(plan['shift_cases']):
 aa=arms(c);off=i%len(aa)
 for a in aa[off:]+aa[:off]:jobs.append(('sequence',c,a,None))
for i,tol in enumerate(plan['rtols']):
 for j,c in enumerate(plan['ivp_cases']):
  aa=arms(c);off=(i+j)%len(aa)
  for a in aa[off:]+aa[:off]:jobs.append(('ivp',c,a,tol))
assert len(jobs)==99
statuses=collections.Counter()
with (p/'RUNS.jsonl').open('w') as f:
 for i,(m,c,a,tol) in enumerate(jobs):
  base={'mode':m,'case':c,'arm':a}
  if tol is not None:base['rtol']=tol
  remaining=300-(time.monotonic()-t0)
  if remaining<1:row=dict(base,status='campaign_cap_not_run')
  else:
   cmd=['prlimit','--as=8589934592:8589934592','--','taskset','-c','0','timeout',str(max(1,min(120,int(remaining))))+'s',str(binary),m,c,a]+([] if tol is None else [str(tol)])
   st=time.monotonic()
   try:
    r=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=max(2,min(125,remaining+1)))
    if r.returncode:row=dict(base,status='timeout' if r.returncode==124 else 'process_failure',exit_code=r.returncode,stderr=r.stderr[-3000:])
    else:
     row=json.loads(r.stdout);assert all(row[k]==v for k,v in base.items())
   except subprocess.TimeoutExpired:row=dict(base,status='timeout')
   except Exception as e:row=dict(base,status='runner_error',message=str(e))
   row['process_seconds']=time.monotonic()-st;row['argv']=cmd
  f.write(json.dumps(row,allow_nan=False)+'\n');f.flush();statuses[m+':'+row['status']]+=1
  if i%8==7:print(i+1,len(jobs),dict(statuses),flush=True)
for q in pins:q['after']=sha(root/q['path']);assert q['after']==q['before']
assert receipt['binary_sha256']==sha(binary)
receipt.update({'planned':len(jobs),'statuses':dict(statuses),'raw_sha256':sha(p/'RUNS.jsonl'),'runtime_seconds':time.monotonic()-t0,'end':dt.datetime.now(dt.timezone.utc).isoformat()})
(p/'RUN_RECEIPT.json').write_text(json.dumps(receipt,indent=2)+'\n')
print(dict(statuses),receipt['runtime_seconds'],flush=True)
