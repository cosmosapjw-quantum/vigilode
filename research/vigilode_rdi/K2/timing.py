from pathlib import Path
import json,os,subprocess,statistics,hashlib
p=Path(__file__).resolve().parent;root=p.parents[2]
a=json.loads((p/'ANALYSIS.json').read_text())
allp=[r for r in a['strict_matches'] if r['pair']]
order=[('IMEX-6','bordered','direct'),('IMEX-5','bordered','spectral'),('IMEX-5','adaptive','transport'),('IMEX-6','adaptive','transport'),('IMEX-5','bordered','direct')]
chosen=[];seen=set()
for c,ca,b in order:
 for t in [1e-6,1e-4,1e-8]:
  r=next((r for r in allp if (r['case'],r['candidate'],r['control'],r['target'])==(c,ca,b,t)),None)
  if r:
   q=r['pair'];key=(c,ca,b,q['candidate']['rtol'],q['control']['rtol'])
   if key not in seen:chosen.append(r);seen.add(key);break
 if len(chosen)==4:break
(p/'TIMING_PLAN.json').write_text(json.dumps({'pairs':chosen,'rule':'deterministic case/arm/target preference; error-selected pairs; no time tuning','warmups':2,'paired_blocks':7,'cpu':0},indent=2)+'\n')
binary=Path(os.environ['CARGO_TARGET_DIR'])/'measurement/examples/rdi_k2'
env=dict(os.environ,RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1')
def call(r):
 cmd=['prlimit','--as=8589934592:8589934592','--','taskset','-c','0','timeout','120s',str(binary),'ivp',r['case'],r['arm'],str(r['rtol'])]
 j=json.loads(subprocess.check_output(cmd,cwd=root,env=env,timeout=125))
 assert j['status']=='success' and j['error']==r['error'] and j['work']['jvp_calls']==r['work']['jvp']
 return {'wall_seconds':j['wall_seconds'],'solve_seconds':j['solve_seconds'],'error':j['error'],'work':j['work'],'telemetry':j['telemetry'],'peak_rss_kib':j['peak_rss_kib']}
out=[]
for r in chosen:
 x,b=r['pair']['candidate'],r['pair']['control']
 for _ in range(2):call(x);call(b)
 samples=[]
 for i in range(7):
  if i%2:v=call(b);u=call(x)
  else:u=call(x);v=call(b)
  samples.append({'block':i,'candidate':u,'control':v,'ratio':u['wall_seconds']/max(v['wall_seconds'],1e-30),'solve_ratio':u['solve_seconds']/max(v['solve_seconds'],1e-30)})
 out.append({'pair':r,'samples':samples,'median_ratio':statistics.median(s['ratio'] for s in samples),'median_solve_ratio':statistics.median(s['solve_ratio'] for s in samples)})
 print(r['case'],r['candidate'],r['control'],r['target'],out[-1]['median_ratio'],out[-1]['median_solve_ratio'],flush=True)
(p/'TIMING.json').write_text(json.dumps({'binary_sha256':hashlib.sha256(binary.read_bytes()).hexdigest(),'comparisons':out,'qualification':'K2 diagnostic only; not V2'},indent=2)+'\n')
