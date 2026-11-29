"""Independent represented-source state/goal/step oracle; numerical proxy, not rigorous reference."""
from pathlib import Path
from fractions import Fraction as F
import json,math,statistics as S,collections,gzip
import numpy as np
import scipy
from scipy.sparse import csr_matrix
from scipy.sparse.linalg import expm_multiply
from scipy.linalg import expm
P=Path(__file__).resolve().parent
def rd(file,tag):
 path=P/file;data=path.read_text() if path.is_file() else gzip.open(str(path)+'.gz','rt').read()
 return [json.loads(l.split(' ',1)[1])for l in data.splitlines()if l.startswith(tag+' ')]
eps=np.finfo(float).eps
class Ref:
 def __init__(self,c):
  n=c['n'];a=np.zeros((n,n));ec=0
  for i,row in enumerate(c['rows']):
   r=collections.defaultdict(F)
   for j,v in row:
    x=F.from_float(v);assert x>=0;ec+=1
    if i!=j:r[j]+=x;r[i]-=x
   assert sum(r.values())==0
   for j,v in r.items():a[i,j]=float(v)
  self.n=n;self.t=c['duration'];self.a=a;self.s=csr_matrix(a);self.cache={};self.u=np.array(c['initial']).reshape(2,n);self.c=np.array(c['goals']);self.ec=ec
  self.rhs=float(np.max(abs(a@np.array(c['direction'])-c['rhs']))/max(1,np.max(abs(a@np.array(c['direction'])))))
  assert self.rhs<=1e-12
  self.max_proxy=0.;self.ref_calls=0
 def apply(self,t,u,anchor):
  v=u-anchor
  if t not in self.cache:self.cache[t]=expm(t*self.a)
  x=expm_multiply(t*self.s,v);y=self.cache[t]@v
  proxy=float(np.max(abs(x-y))+64*eps*max(1.,float(np.max(abs(u))),float(np.max(abs(x))),float(np.max(abs(y)))))
  self.ref_calls+=1;self.max_proxy=max(self.max_proxy,proxy)
  return x,proxy
 def macro(self,ic,states,goal):
  u=self.u[ic];s0=(float(min(u))+float(max(u)))*.5
  ys=np.array(states).reshape(5,self.n);e=[];er=[];pro=[];go=self.c[goal];l1=float(sum(abs(go)))
  for j,y in enumerate(ys):
   x,p=self.apply(self.t*j/4,u,s0);v=y-s0;delta=x-v
   e.append(float(max(abs(delta))));er.append(p)
   if j==4:ge=float(go@delta);gp=p*l1
   z,q=self.apply(self.t*(4-j)/4,y,s0);pro.append((float(go@z),q*l1))
  ds=[(pro[i][0]-pro[i+1][0],pro[i][1]+pro[i+1][1])for i in range(4)]
  return dict(state_error=max(e),state_proxy=max(er),macro_error=e,macro_proxy=er,goal_error=ge,goal_proxy=gp,defects=ds)
def groups(rows,keys):
 d=collections.defaultdict(list)
 for x in rows:d[tuple(x[k]for k in keys)].append(x)
 return d
def contains(iv,v,p):return iv[0]<=v+p and iv[1]>=v-p
src=rd('native.log','VR4C_SOURCE')
assert src==rd('stress.log','VR4S_SOURCE')
refs={c['case']:Ref(c)for c in src}
gn={'mix':2,'local':3};checks=collections.Counter();bad=[]
def chk(ok,kind,key,val,bound,proxy=0):
 checks[kind]+=1
 if not ok:bad.append(dict(kind=kind,key=key,value=val,bound=bound,proxy=proxy))
keys=['case','ic','goal','gb','sb','arm'];out={}
for phase,file,tag in [('main','native.log','VR4C'),('stress','stress.log','VR4S')]:
 runs=rd(file,tag+'_RUN');steps=rd(file,tag+'_STEP');alloc=rd(file,tag+'_ALLOC')
 g=groups(runs,keys);assert len(runs)==288 and len(g)==96 and len(alloc)==96
 points=[]
 for k,v in sorted(g.items()):
  assert len(v)==3 and all(x['parity'] for x in v if x['rep']) and all(x['result']==v[0]['result'] for x in v)
  r=v[0]['result'];case,ic,goal,gb,sb,arm=k;assert r['complete'] and r['accepted']
  ref=refs[case];o=ref.macro(ic,r['states'],gn[goal]);j=r['last']
  chk(o['state_error']<=j['state']+o['state_proxy'],'macro_state',k,o['state_error'],j['state'],o['state_proxy'])
  chk(contains(j['goal'],o['goal_error'],o['goal_proxy']),'goal',k,o['goal_error'],j['goal'],o['goal_proxy'])
  assert j['ledger_ok'] and j['state']<=sb and j['goal_upper']<=gb
  # Exact dyadic check of final outward state budget and goal radius.
  for i,t in enumerate(r['trials']):
   start,scales,cells,jj=t
   e=F.from_float(r['initial_error'])+sum(F.from_float(c['end']) for c in cells)+max(F.from_float(c['restore'])for c in cells)
   assert e<=F.from_float(jj['state'])
   assert max(map(abs,map(F.from_float,jj['goal'])))<=F.from_float(jj['goal_upper'])
   assert jj['accepted']==(jj['ledger_ok'] and jj['state']<=sb and jj['goal_upper']<=gb)
   if i:
    prior=r['trials'][i-1]
    assert cells[:start]==prior[2][:start]
    assert scales[:start]==prior[1][:start]
    assert all(scales[z]==prior[1][z]/16 for z in range(start,4))
  assert r['calls']==sum(4-t[0]for t in r['trials'])
  assert r['prefix_cells_reused']==sum(t[0]for t in r['trials'][1:])
  assert r['certificate']['packets']==sum(c['steps']for t in r['trials'] for c in t[2][t[0]:])
  assert r['certificate']['actions']==sum(c['actions']for t in r['trials'] for c in t[2][t[0]:])
  if phase=='stress':assert r['checked_prefix_cells']==r['prefix_cells_reused']
  q=dict(zip(keys,k));q.update(ns=S.median(x['ns']for x in v),goal_ns=S.median(x['goal_ns']for x in v),solve_ns=S.median(x['solve_ns']for x in v),result={a:b for a,b in r.items()if a!='states'},oracle=o)
  points.append(q)
 # Actual accepted native packets from final trajectory, local and prefix errors.
 for x in steps:
  ref=refs[x['case']];u=np.array(x['y0']);y=np.array(x['y1']);m=np.array(x['ym']);u0=ref.u[x['ic']];anc=x['anchor'];k=[x[a]for a in ['case','ic','goal','gb','arm','cell','k']]
  v,pr=ref.apply(x['t1']-x['t0'],u,0.);e=float(max(abs(v-y)));b=x['bound']['best']
  chk(e<=b+pr,'local_state',k,e,b,pr)
  v,pr=ref.apply(x['t1'],u0,anc);e=float(max(abs(v-y)))
  chk(e<=x['prefix']+pr,'prefix_state',k,e,x['prefix'],pr)
  v,pr=ref.apply(x['tm'],u0,anc);e=float(max(abs(v-m)))
  chk(e<=x['continuous']+pr,'midpoint_sample',k,e,x['continuous'],pr)
  b=x['bound'];assert b['best']<=b['raw'] and b['evaluated'] in range(4) and b['order']<=b['evaluated']
 assert len(steps)==sum(sum(c['steps']for c in p['result']['trials'][-1][2])for p in points)
 assert all(x['allocation']['requests']==0 for x in alloc)
 summary={};by={tuple(p[k]for k in keys):p for p in points}
 for a in ['GE','GS','SE','SS']:
  q=[p for p in points if p['arm']==a];b=[by[tuple(p[k]for k in keys[:-1])+('GE',)] for p in q];gs=[by[tuple(p[k]for k in keys[:-1])+('GS',)] for p in q]
  pairs=list(zip(q,b))
  retried=[(x,y)for x,y in pairs if len(y['result']['trials'])>1]
  s={'groups':len(q),'admitted':sum(p['result']['accepted']for p in q),'continuous':sum(p['result']['last']['continuous']<=p['sb']for p in q),'calls':sum(p['result']['calls']for p in q),'retries':sum(len(p['result']['trials'])-1 for p in q),'prefix_reused':sum(p['result']['prefix_cells_reused']for p in q),'rhs':sum(p['result']['work']['rhs_calls']for p in q),'jvp':sum(p['result']['work']['jvp_calls']for p in q),'cert_actions':sum(p['result']['certificate']['actions']for p in q),'evaluated':list(map(sum,zip(*(p['result']['certificate']['evaluated'] for p in q)))),'median_speedup_ge':S.median(y['ns']/x['ns']for x,y in pairs),'median_speedup_gs':S.median(y['ns']/x['ns']for x,y in zip(q,gs)),'retry_subset_speedup_ge':S.median(y['ns']/x['ns']for x,y in retried) if retried else None,'retry_subset_speedup_gs':S.median(y['ns']/x['ns']for x,y in zip(q,gs)if len(by[tuple(x[k]for k in keys[:-1])+('GE',)]['result']['trials'])>1)if retried else None,'goal_routes':dict(collections.Counter(p['result']['goal_reference']['route']for p in q))}
  summary[a]=s;print(phase,a,s,flush=True)
 out[phase]={'timed':len(runs),'groups':len(g),'retained_steps':len(steps),'zero_alloc':len(alloc),'summary':summary,'points':points}
print('CHECKS',dict(checks),'mismatches',len(bad),bad[:2],flush=True)
print('SOURCE',[(c,r.ec,r.rhs,r.ref_calls,len(r.cache),r.max_proxy)for c,r in refs.items()],flush=True)
out.update(checks=dict(checks),mismatches=bad,sources=[{'case':c,'edges':r.ec,'rhs_relative':r.rhs,'ref_calls':r.ref_calls,'unique_exponentials':len(r.cache),'max_proxy':r.max_proxy}for c,r in refs.items()],scope='same certified endpoint and terminal goal output across four arms; continuous exact reconstruction diagnostic separate; numerical proxy independent not rigorous reference; timing diagnostic_only',versions={'numpy':np.__version__,'scipy':scipy.__version__})
(P/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
