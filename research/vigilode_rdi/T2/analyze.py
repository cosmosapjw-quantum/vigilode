"""Independent analytic affine-map oracle and same-observation error/work analysis."""
from pathlib import Path
import json,hashlib,math
from collections import defaultdict,Counter
import numpy as np
from scipy.linalg import eigh_tridiagonal
import mpmath as mp
p=Path(__file__).resolve().parent;root=p.parents[2]
plan=json.loads((p/'PLAN.json').read_text())
rows=[json.loads(s) for s in (p/'RUNS.jsonl').read_text().splitlines()]
receipt=json.loads((p/'RUN_RECEIPT.json').read_text())
assert len(rows)==receipt['planned'] and len({(r['case'],r['arm'],r['parameter']) for r in rows})==len(rows)
assert hashlib.sha256((p/'RUNS.jsonl').read_bytes()).hexdigest()==receipt['raw_sha256']
ts=np.arange(11)*.05
wh=[-1/6,4,-13.5,32/3]
ref6=np.array(json.loads((root/'research/vigilode_rdi/H0/REFERENCES.json').read_text())['cases']['IMEX-6']['reference'])
def ref(c):
 if c=='IMEX-6':return ref6
 if c.startswith('constant'):return np.ones((11,1))
 if c.startswith('smooth'):return (1+np.sin(ts))[:,None]
 if c=='matrix':return np.stack((1+np.sin(ts),2+np.cos(ts)),axis=1)
 n=int(c[8:]);x=np.arange(1,n+1)/(n+1);return np.exp(ts)[:,None]*(1+x+x*x)[None,:]
def err(y,r):return np.linalg.norm(y-r,axis=1)/np.maximum(np.linalg.norm(r,axis=1),1e-30)
# Analytic exact scalar affine macro map for constant + harmonic forcing.
# Use 65 decimal digits, independent of Rust sequential substep iteration.
mp.mp.dps=65
def scalar_oracle(c,N,a):
 h=mp.mpf('0.5')/N
 lam=-10/h if c.endswith('fixed_z') else mp.mpf(-100)
 aa=mp.mpf(str(a)); w=[-mp.mpf(1)/6,mp.mpf(4),-mp.mpf(27)/2,mp.mpf(32)/3]
 R=mp.mpf(0);C=mp.mpf(0);H=mp.mpc(0)
 for m,wm in enumerate(w,1):
  d=h/m;s=d*lam;r=1/(1-s);u=r*d*(1+(aa-1)*s)
  R+=wm*r**m
  C+=wm*u*(-lam)*sum(r**(m-1-j) for j in range(m))
  H+=wm*u*(1j-lam)*sum(r**(m-1-j)*mp.exp(1j*j*d) for j in range(m))
 q=mp.exp(1j*h)
 out=[]
 for j in range(11):
  k=j*N//10; rk=R**k
  y=rk+C*(1-rk)/(1-R)
  if c.startswith('smooth'):y+=mp.im(H*(q**k-rk)/(q-R))
  out.append(float(y))
 return np.array(out)[:,None]
# Independent spectral evaluation for exact-boundary semidiscrete heat equation.
def boundary_oracle(c,N,a):
 n=int(c[8:]);x=np.arange(1,n+1)/(n+1);g0=1+x+x*x
 k=(n+1)**2;lam,V=eigh_tridiagonal(np.full(n,-2.*k),np.full(n-1,float(k)))
 coeff=V.T@g0;h=.5/N;R=np.zeros(n);C=np.zeros(n)
 for m,w in enumerate(wh,1):
  d=h/m;s=d*lam;r=1/(1-s);u=r*d*(1+(a-1)*s)
  R+=w*r**m
  C+=w*u*(1-lam)*sum(r**(m-1-j)*np.exp(j*d) for j in range(m))
 q=np.exp(h);out=[]
 for j in range(11):
  steps=j*N//10;rk=R**steps
  out.append(V@(coeff*(rk+C*(q**steps-rk)/(q-R))))
 return np.array(out)
# Noncommuting affine matrix macrostep, independent matrix multiplication.
def matrix_oracle(N,a):
 h=.5/N;I=np.eye(2);L=np.array([[-100.,350.],[0.,-100.]])
 B=np.array([[0.,2.],[-1.,0.]])
 assert np.max(abs(L@B-B@L))>0
 mat=[]
 for m,w in enumerate(wh,1):
  d=h/m;P=np.linalg.inv(I-d*L);Q=P@(I+(a-1)*d*L)*d
  M=P+Q@B
  mat.append((m,w,M,Q))
 y=np.array([1.,3.]); out=[y.copy()]
 for k in range(N):
  t=k*h;v=np.zeros(2)
  for m,w,M,Q in mat:
   u=y.copy()
   for j in range(m):
    tj=t+j*h/m;g=np.array([1+np.sin(tj),2+np.cos(tj)]);gd=np.array([np.cos(tj),-np.sin(tj)])
    u=M@u+Q@(gd-(L+B)@g)
   v+=w*u
  y=v
  if (k+1)%(N//10)==0:out.append(y.copy())
 return np.array(out)
checks=[];successful=[];groups=defaultdict(list)
for r in rows:
 if r['status']!='success':continue
 c,a,N=r['case'],r['arm'],r['parameter']
 ys=np.array(r['observations']);rs=ref(c)
 e=err(ys,rs);assert np.isfinite(e).all()
 assert abs(e.max()-r['error'])<2e-12*(1+e.max())
 assert abs(e[-1]-r['endpoint'])<2e-12*(1+e[-1])
 if a in ('half','full'):
  assert N==int(N)
  N=int(N)
  assert r['work']['linear_solves']==10*N
  assert r['work']['rhs_calls']==10*N
  assert r['work']['linear_matvecs']==20*N
  assert r['extra']['max_scaled_true_residual']<=1e-9
  oracle=None;aa=.5 if a=='half' else 1.
  if c.startswith(('constant','smooth')):oracle=scalar_oracle(c,N,aa)
  elif c.startswith('boundary') and N in (10,80,640,5120):oracle=boundary_oracle(c,N,aa)
  elif c=='matrix' and N in (10,80,640):oracle=matrix_oracle(N,aa)
  if oracle is not None:
   e_oracle=float(err(ys,oracle).max())
   checks.append({'case':c,'arm':a,'steps':N,'relative_max_difference':e_oracle,'threshold':2e-8,'pass':e_oracle<2e-8})
 successful.append(r);groups[c,a].append(r)
# Preserve all individual rows; slopes are descriptive only, explicitly show floors.
ladders=[]
for (c,a),r in sorted(groups.items()):
 r=sorted(r,key=lambda r:r['parameter'])
 if a=='rodas':continue
 curve=[]
 for i,v in enumerate(r):
  prev=r[i-1] if i else None
  slope=None
  if prev and prev['error']>0 and v['error']>0:slope=math.log(prev['error']/v['error'])/math.log(v['parameter']/prev['parameter'])
  curve.append({'steps':v['parameter'],'error':v['error'],'endpoint':v['endpoint'],'slope':slope,'wall_seconds':v['wall_seconds'],'solves':v['work']['linear_solves'],'factorizations':v['work']['direct_factorizations']})
 ladders.append({'case':c,'arm':a,'regime':'fixed_h_lambda_changing_IVP' if c.endswith('fixed_z') else 'fixed_IVP','curve':curve})
# Strict match uses same observations and errors only. Fixed-z rows explicitly excluded.
def compact(r):
 return {k:r[k] for k in ('arm','parameter','error','endpoint','reference_proxy','wall_seconds','accepted','rejected','mode')}|{'solves':r['work']['linear_solves'],'factorizations':r['work']['direct_factorizations'],'rhs':r['work']['rhs_calls']}
match=[];frontiers=[]
for c in sorted(set(r['case'] for r in rows)):
 if c.endswith('fixed_z'):continue
 for target in plan['targets']:
  pool=[r for r in successful if r['case']==c and r['error']+r['reference_proxy']<=target and r['reference_proxy']<=target/100]
  for arm in ('half','full','ark43','ark548','rodas'):
   arows=[r for r in pool if r['arm']==arm]
   fast=min(arows,key=lambda r:r['wall_seconds']) if arows else None
   frontiers.append({'case':c,'target':target,'arm':arm,'best_under_ceiling':compact(fast) if fast else None,'timing':'one measured whole-call sample; not a speed claim'})
  for cand in ('half','full'):
   for ctrl in ('ark43','ark548','rodas'):
    eligible=[]
    for a in [r for r in pool if r['arm']==cand]:
     for b in [r for r in pool if r['arm']==ctrl]:
      lo=min(a['error']-a['reference_proxy'],b['error']-b['reference_proxy'])
      hi=max(a['error']+a['reference_proxy'],b['error']+b['reference_proxy'])
      if lo>0 and hi/lo<=1.25:eligible.append((-lo,hi/lo,a['parameter'],b['parameter'],a,b))
    selected=min(eligible,key=lambda q:q[:4]) if eligible else None
    match.append({'case':c,'target':target,'candidate':cand,'control':ctrl,'pair':{'ratio':selected[1],'candidate':compact(selected[4]),'control':compact(selected[5])} if selected else None})
out={'status':'PASS_FINITE_ASSERTIONS' if all(c['pass'] for c in checks) and checks else 'FAIL_ORACLE','native_rows':len(rows),'statuses':dict(Counter(r['status'] for r in rows)),'failure_rows':[{k:r.get(k) for k in ('case','arm','parameter','status','error_message','exit_code','stderr')} for r in rows if r['status']!='success'],'reference_recheck':len(successful),'oracle_checks':checks,'oracle_passed':sum(c['pass'] for c in checks),'oracle_max':max((c['relative_max_difference'] for c in checks),default=None),'ladders':ladders,'strict_pairs':match,'best_under_ceiling':frontiers,'strict_match_count':sum(r['pair'] is not None for r in match),'heldout_calls':0,'notes':['Fixed-z changes IVP, excluded from work matches.','T1 candidates do not provide dense interpolation; common observations only.','RODAS observations use native dense interpolation, not a T1 dense comparison.','Single-sample wall diagnostic includes solver setup and observations; excludes shared model construction. Candidate true-residual matvecs charged; synthetic F callbacks allocate.','Exact g diagnostic independent of native stages; H0 historical independent reference used for actual IMEX-6.']}
(p/'ANALYSIS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('statuses',out['statuses'],'independent oracle',out['oracle_passed'],'/',len(checks),'max',out['oracle_max'],'strict matches',out['strict_match_count'])
for c in ('constant_fixed_z','smooth_fixed_z','smooth_fixed_lambda','matrix','boundary127','IMEX-6'):
 for l in [r for r in ladders if r['case']==c]:
  print(c,l['arm'],[(q['steps'],round(q['error'],12),None if q['slope'] is None else round(q['slope'],3)) for q in l['curve'][::3]])
for r in frontiers:
 if r['case']=='IMEX-6':print('IMEX6',r['target'],r['arm'],r['best_under_ceiling'])
assert out['status']=='PASS_FINITE_ASSERTIONS'
