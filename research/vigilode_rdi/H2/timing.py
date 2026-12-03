from pathlib import Path
import json,os,subprocess,statistics,hashlib
p=Path(__file__).resolve().parent;root=p.parents[2]
a=json.loads((p/'ANALYSIS.json').read_text());allp=[r for r in a['strict_matches'] if r['pair']]
# Deterministic error-only pairing, case/control priority set before reading timings.
order=[('IMEX-6','fine','rodas'),('IMEX-5','fine','ark548'),('NL2','fine','composite'),('PR2','fine','rodas'),('NC2','fine','dopri5'),('IMEX-6','fine','ark548'),('IMEX-5','fine','ark43'),('NL2','rich','ark548'),('NC2','rich','ark43')]
chosen=[];seen=set()
for c,ca,b in order:
 for target in [1e-6,1e-4,1e-8]:
  r=next((r for r in allp if (r['case'],r['candidate'],r['control'],r['target'])==(c,ca,b,target)),None)
  if r:
   q=r['pair'];key=(c,ca,b,q['candidate']['rtol'],q['control']['rtol'])
   if key not in seen:chosen.append(r);seen.add(key);break
 if len(chosen)==3:break
(p/'TIMING_PLAN.json').write_text(json.dumps({'pairs':chosen,'rule':'error-only strict pairs, fixed priority independent of timing','warmups':2,'paired_blocks':7,'cpu':0},indent=2)+'\n')
binary=Path(os.environ['CARGO_TARGET_DIR'])/'measurement/examples/rdi_h2'
env=dict(os.environ,RAYON_NUM_THREADS='1',OPENBLAS_NUM_THREADS='1',OMP_NUM_THREADS='1')
def call(r):
 cmd=['prlimit','--as=8589934592:8589934592','--','taskset','-c','0','timeout','120s',str(binary),'adaptive',r['case'],r['arm'],str(r['rtol'])]
 j=json.loads(subprocess.check_output(cmd,cwd=root,env=env,timeout=125))
 assert j['status']=='success' and j['error']==r['error'] and j['work']['linear_solves']==r['work']['solves']
 return {'wall_seconds':j['wall_seconds'],'error':j['error'],'work':j['work'],'extra':j['extra'],'peak_rss_kib':j['peak_rss_kib']}
out=[]
for r in chosen:
 x,b=r['pair']['candidate'],r['pair']['control']
 for _ in range(2):call(x);call(b)
 samples=[]
 for i in range(7):
  if i%2:v=call(b);u=call(x)
  else:u=call(x);v=call(b)
  samples.append({'block':i,'candidate':u,'control':v,'ratio':u['wall_seconds']/max(v['wall_seconds'],1e-30)})
 out.append({'pair':r,'samples':samples,'median_ratio':statistics.median(s['ratio'] for s in samples)})
 print(r['case'],r['candidate'],r['control'],r['target'],out[-1]['median_ratio'],flush=True)
(p/'TIMING.json').write_text(json.dumps({'binary_sha256':hashlib.sha256(binary.read_bytes()).hexdigest(),'comparisons':out,'qualification':'H2 diagnostic only; not V2'},indent=2)+'\n')
