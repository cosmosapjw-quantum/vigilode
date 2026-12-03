"""Execute the frozen training matrix. Per-process cap 120 s; campaign cap 240 s."""
from pathlib import Path
import json,os,subprocess,time,hashlib,sys
p=Path(__file__).resolve().parent; root=p.parents[2]
plan=json.loads((p/'PLAN.json').read_text())
binary=Path(os.environ['CARGO_TARGET_DIR'])/'measurement/examples/rdi_t2'
assert binary.is_file()
cases=['constant_fixed_z','smooth_fixed_z','constant_fixed_lambda','smooth_fixed_lambda','matrix','boundary31','boundary127','IMEX-6']
steps=plan['fixed_steps']
arms=['half','full','ark43','ark548']
rtols=[1e-4,1e-5,1e-6,1e-7,1e-8,1e-9]
# Interleave cases by increasing step count so a cap preserves lower-level coverage.
jobs=[]
for i,k in enumerate(steps):
 for j,c in enumerate(cases):
  off=(i+j)%len(arms)
  jobs.extend((c,a,k) for a in arms[off:]+arms[:off])
for t in rtols:
 for c in cases:
  if not c.endswith('fixed_z'):jobs.append((c,'rodas',t))
# For actual IMEX6 put adaptive baseline at each tolerance early enough to observe it.
early=[j for j in jobs if j[1]=='rodas']
jobs=jobs[:len(cases)*4*3]+early+jobs[len(cases)*4*3:len(jobs)-len(early)]
assert len(jobs)==len(set(jobs))
env=dict(os.environ,RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1')
t0=time.monotonic(); n=0; statuses={}
with (p/'RUNS.jsonl').open('w') as f:
 for c,a,k in jobs:
  remaining=240-(time.monotonic()-t0)
  base={'case':c,'arm':a,'parameter':k}
  if remaining<=0:
   row=dict(base,status='campaign_cap_not_run')
  else:
   cmd=['prlimit','--as=8589934592:8589934592','--','taskset','-c','0','timeout',str(min(120,max(1,int(remaining))))+'s',str(binary),c,a,str(k)]
   start=time.monotonic()
   try:
    r=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=min(125,max(2,remaining+1)))
    if r.returncode:
     row=dict(base,status='timeout' if r.returncode==124 else 'process_failure',exit_code=r.returncode,stderr=r.stderr[-3000:])
    else:
     row=json.loads(r.stdout)
     assert row['case']==c and row['arm']==a and row['parameter']==k
    row['process_wall_seconds']=time.monotonic()-start
   except subprocess.TimeoutExpired:
    row=dict(base,status='timeout',process_wall_seconds=time.monotonic()-start)
   except Exception as e:
    row=dict(base,status='runner_error',error_message=str(e))
   row['argv']=cmd
  f.write(json.dumps(row,allow_nan=False)+'\n');f.flush()
  n+=1;statuses[row['status']]=statuses.get(row['status'],0)+1
  if n%32==0:print(n,len(jobs),statuses,flush=True)
receipt={'binary_sha256':hashlib.sha256(binary.read_bytes()).hexdigest(),'source_tree_head':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'argv':sys.argv,'planned':len(jobs),'statuses':statuses,'seconds':time.monotonic()-t0,'raw_sha256':hashlib.sha256((p/'RUNS.jsonl').read_bytes()).hexdigest(),'campaign_cap_seconds':240,'per_process_cap_seconds':120,'heldout_calls':0}
(p/'RUN_RECEIPT.json').write_text(json.dumps(receipt,indent=2)+'\n')
print(receipt,flush=True)
