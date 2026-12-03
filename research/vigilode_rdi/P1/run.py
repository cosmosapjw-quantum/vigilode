from pathlib import Path
import datetime as dt, hashlib,json,os,platform,subprocess,time,sys
p=Path(__file__).resolve().parent;root=p.parents[2]
plan=json.loads((p/'PLAN.json').read_text())
binary=Path(os.environ['CARGO_TARGET_DIR'])/'measurement/examples/rdi_p1'
def sha(q):return hashlib.sha256(q.read_bytes()).hexdigest()
sources=['Cargo.lock','crates/vigilode/examples/rdi_p1.rs','crates/vigilode/examples/rdi_p1/probe.rs','crates/vigilode/examples/imex_adversarial_bench/cases.rs','crates/vigilode/examples/imex_adversarial_bench/peers.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs','crates/vigilode/src/imex_spatial.rs','crates/vigilode/src/routing_a3.rs','research/vigilode_rdi/H0/REFERENCES.json','research/vigilode_rdi/H1/LIMIT_MAP.json','research/vigilode_rdi/P1/PLAN.json','research/vigilode_rdi/P1/run.py']
pins=[{'path':q,'sha256':sha(root/q)} for q in sources]
env=dict(os.environ,RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1')
t0=time.monotonic();started=dt.datetime.now(dt.timezone.utc).isoformat()
receipt={'source_head':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'binary_sha256':sha(binary),'start':started,'inputs':pins,'planned':plan['training_cases'],'cpu':0,'cap_seconds_per_case':120,'address_space_bytes':8589934592,'heldout_calls':0}
(p/'RUN_PLAN.json').write_text(json.dumps(receipt,indent=2)+'\n')
statuses={}
with (p/'RUNS.jsonl').open('w') as f:
 for c in plan['training_cases']:
  cmd=['prlimit','--as=8589934592:8589934592','--','taskset','-c','0','timeout','120s',str(binary),c]
  st=time.monotonic()
  try:
   r=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=125)
   if r.returncode:row={'case':c,'status':'timeout' if r.returncode==124 else 'process_failure','exit_code':r.returncode,'stderr':r.stderr[-3000:]}
   else:
    row=json.loads(r.stdout);assert row['case']==c
  except subprocess.TimeoutExpired:row={'case':c,'status':'timeout'}
  except Exception as e:row={'case':c,'status':'runner_error','message':str(e)}
  row['argv']=cmd;row['process_seconds']=time.monotonic()-st
  f.write(json.dumps(row,allow_nan=False)+'\n');f.flush()
  statuses[row['status']]=statuses.get(row['status'],0)+1
  print(c,row['status'],len(row.get('snapshots',[])),round(row['process_seconds'],3),flush=True)
for q in pins:
 q['sha256_after']=sha(root/q['path'])
 assert q['sha256']==q['sha256_after'],q
assert receipt['binary_sha256']==sha(binary)
receipt.update({'statuses':statuses,'runtime_seconds':time.monotonic()-t0,'end':dt.datetime.now(dt.timezone.utc).isoformat(),'raw_sha256':sha(p/'RUNS.jsonl'),'input_hashes_unchanged':True})
(p/'RUN_RECEIPT.json').write_text(json.dumps(receipt,indent=2)+'\n')
print(statuses,receipt['runtime_seconds'],flush=True)
