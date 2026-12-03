"""Diagnostic repeated timing for error-selected IMEX-6 pairs, no new search."""
from pathlib import Path
import os,json,subprocess,statistics,time,hashlib
p=Path(__file__).resolve().parent;root=p.parents[2]
an=json.loads((p/'ANALYSIS.json').read_text())
selection=[(1e-4,'ark43'),(1e-4,'rodas'),(1e-8,'rodas')]
pairs=[]
for target,control in selection:
 r=next(r for r in an['strict_pairs'] if r['case']=='IMEX-6' and r['candidate']=='full' and r['control']==control and r['target']==target)
 assert r['pair'] is not None
 pairs.append(r)
plan={'selection_rule':'SSOT strict error-pair rule, three named comparisons; no timing-based selection','pairs':pairs,'warmups_per_arm':2,'paired_blocks':7,'cpu':0,'threads':1,'call_cap_s':120,'address_space_bytes':8589934592,'scope':'diagnostic T2, not V2 bootstrap or release benchmark'}
(p/'TIMING_PLAN.json').write_text(json.dumps(plan,indent=2)+'\n')
binary=Path(os.environ['CARGO_TARGET_DIR'])/'measurement/examples/rdi_t2'
env=dict(os.environ,RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1')
def call(a):
 cmd=['prlimit','--as=8589934592:8589934592','--','taskset','-c','0','timeout','120s',str(binary),'IMEX-6',a['arm'],str(a['parameter'])]
 r=subprocess.run(cmd,cwd=root,env=env,capture_output=True,text=True,timeout=125)
 r.check_returncode();j=json.loads(r.stdout);assert j['status']=='success'
 assert j['error']==a['error'] and j['work']['linear_solves']==a['solves']
 return {k:j[k] for k in ['error','endpoint','wall_seconds','accepted','rejected','work']}
out=[]
for r in pairs:
 c,b=r['pair']['candidate'],r['pair']['control']
 for _ in range(2):call(c);call(b)
 samples=[]
 for j in range(7):
  if j%2: x=call(b);y=call(c)
  else: y=call(c);x=call(b)
  samples.append({'block':j,'order':'control-first' if j%2 else 'candidate-first','candidate':y,'control':x,'candidate_over_control':y['wall_seconds']/x['wall_seconds']})
 out.append({'target':r['target'],'control':r['control'],'pair':r['pair'],'samples':samples,'median_ratio':statistics.median(x['candidate_over_control'] for x in samples),'median_candidate_seconds':statistics.median(x['candidate']['wall_seconds'] for x in samples),'median_control_seconds':statistics.median(x['control']['wall_seconds'] for x in samples)})
(p/'TIMING.json').write_text(json.dumps({'binary_sha256':hashlib.sha256(binary.read_bytes()).hexdigest(),'pairs':out,'qualification':'diagnostic only'},indent=2)+'\n')
for r in out: print(r['target'],r['control'],r['median_ratio'],r['median_candidate_seconds'],r['median_control_seconds'])
