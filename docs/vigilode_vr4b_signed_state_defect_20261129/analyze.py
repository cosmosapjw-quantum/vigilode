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
source=rd('native.log','VR4B_SOURCE');runs=rd('native.log','VR4B_RUN');steps=rd('native.log','VR4B_STEP');alloc=rd('native.log','VR4B_ALLOC');fwd=rd('native.log','VR4B_FORWARD');joint=rd('joint.log','VR4J_RUN')
setup={x['case']:x for x in rd('native.log','VR4B_SETUP')}
assert len(source)==3 and len(runs)==216 and len(steps)==748 and len(alloc)==72 and len(fwd)==144 and len(joint)==144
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
refs={c['case']:Ref(c)for c in source};gn={'mix':2,'local':3}
def grouped(r,keys):
 d=collections.defaultdict(list)
 for x in r:d[tuple(x[k]for k in keys)].append(x)
 return d
def contains(iv,value,p):return iv[0]<=value+p and iv[1]>=value-p
keys=['case','ic','goal','gb','sb','arm'];groups=grouped(runs,keys);jg=grouped(joint,keys);fg=grouped(fwd,['case','ic','rtol','arm'])
def check_reps(v):
 assert len(v)==3 and {x['rep']for x in v}=={0,1,2}
 return all(x.get('parity',True)for x in v if x['rep'])
def med(v,k):return S.median(x[k]for x in v)
checks=collections.Counter();bad=[];p=[];jp=[];fp=[]
def check(ok,kind,key,observed,bound,proxy):
 checks[kind]+=1
 if not ok:bad.append({'kind':kind,'key':key,'observed':observed,'bound':bound,'proxy':proxy})
for key,v in groups.items():
 case,ic,goal,gb,sb,arm=key;assert all(x['ok']for x in v)and check_reps(v)
 x=v[0]['result'];a=refs[case].macro(ic,x['states'],gn[goal])
 assert x['signed']['signed_end']<=x['raw']['raw_end']
 for j in range(1,5):
  e=a['macro_error'][j];pr=a['macro_proxy'][j];b=x['signed']['macro_prefix'][j-1]
  check(e<=b+pr,'macro_state',key,e,b,pr)
 for k in ['original_signed','modal_signed']:
  check(contains(x[k],a['goal_error'],a['goal_proxy']),'terminal_goal',key,a['goal_error'],x[k],a['goal_proxy'])
 for k in ['original_defects','modal_defects']:
  for iv,(e,pr) in zip(x[k],a['defects']):
   check(contains(iv,e,pr),'local_signed_goal',key,e,iv,pr)
 q=dict(zip(keys,key));q.update(result={k:v for k,v in x.items()if k not in ['states']},oracle=a,ns=med(v,'native_ns')+med(v,'setup_ns')+med(v,'signed_ns')+setup[case]['guard_ns'],raw_ns=med(v,'native_ns')+med(v,'setup_ns')+med(v,'raw_ns')+setup[case]['guard_ns'],guard_ratio=med(v,'signed_ns')/med(v,'raw_ns'),modal_query_ns=med(v,'modal_ns'))
 p.append(q)
for x in steps:
 r=refs[x['case']];u=np.array(x['y0']);y=np.array(x['y1']);m=np.array(x['ym']);u0=r.u[x['ic']];anc=(float(min(u0))+float(max(u0)))*.5
 key=[x[k]for k in ['case','ic','goal','gb','arm','cell','k']]
 # Each local defect from the actual prior state, not exact-history injection.
 v,pr=r.apply(x['t1']-x['t0'],u,anc);e=float(max(abs(v-(y-anc))));b=x['bound']['best']
 check(e<=b+pr,'native_local_state',key,e,b,pr)
 v,pr=r.apply(x['t1'],u0,anc);e=float(max(abs(v-(y-anc))))
 check(e<=x['prefix']+pr,'native_prefix_state',key,e,x['prefix'],pr)
 v,pr=r.apply(x['tm'],u0,anc);e=float(max(abs(v-(m-anc))))
 check(e<=x['continuous']+pr,'floating_midpoint_sample',key,e,x['continuous'],pr)
for key,v in jg.items():
 case,ic,goal,gb,sb,arm=key;assert check_reps(v)
 x=v[0]['result'];fin=x['final'];assert fin is not None
 a=refs[case].macro(ic,fin['states'],gn[goal]);j=fin['joint']
 check(a['state_error']<=j['state_upper']+a['state_proxy'],'joint_state',key,a['state_error'],j['state_upper'],a['state_proxy'])
 check(contains(j['goal_interval'],a['goal_error'],a['goal_proxy']),'joint_goal',key,a['goal_error'],j['goal_interval'],a['goal_proxy'])
 assert x['accepted']==(j['ledger_ok'] and j['state_upper']<=sb and j['goal_upper']<=gb)
 q=dict(zip(keys,key));q.update(result={k:v for k,v in x.items()if k!='final'},final=j,oracle=a,ns=med(v,'ns')+setup[case]['guard_ns']);jp.append(q)
for key,v in fg.items():
 case,ic,tol,arm=key;assert len(v)==3 and all(x['ok'] for x in v)
 x=v[0];assert all(y['states']==x['states']and y['work']==x['work']for y in v)
 q=dict(zip(['case','ic','rtol','arm'],key));q.update(ns=med(v,'ns'),work=x['work'],oracles={g:refs[case].macro(ic,x['states'],j)for g,j in gn.items()})
 fp.append(q)
matches=[]
for key in sorted({tuple(x[k]for k in keys[:-1])for x in p}):
 case,ic,goal,gb,sb=key
 direct={}
 for x in p+jp:
  if tuple(x[k]for k in keys[:-1])!=key:continue
  ok=x['result'].get('joint',x['result'].get('accepted',False))
  if ok:direct[x['arm']]={'ns':x['ns'],'state_bound':x['result']['signed']['signed_end']if 'signed'in x['result']else x['final']['state_upper']}
 fw={}
 for a in ['P1','FFT']:
  z=[x for x in fp if x['case']==case and x['ic']==ic and x['arm']==a and x['oracles'][goal]['state_error']+x['oracles'][goal]['state_proxy']<=sb and abs(x['oracles'][goal]['goal_error'])+x['oracles'][goal]['goal_proxy']<=gb]
  fw[a]=min(z,key=lambda x:x['ns'])if z else None
 matches.append(dict(zip(keys[:-1],key),direct=direct,forward=fw))
summary={}
for a in ['UNIFORM','SIGNED','TIGHT','UNCTR','CTR']:
 q=[x for x in p+jp if x['arm']==a];ok=[x for x in q if x['result'].get('joint',x['result'].get('accepted',False))]
 z=[m for m in matches if a in m['direct']and m['forward']['FFT']];zz=[m for m in matches if a in m['direct']and m['forward']['P1']]
 s={'groups':len(q),'joint_accepted':len(ok),'matched_fft':len(z),'median_speedup_fft':S.median(m['forward']['FFT']['ns']/m['direct'][a]['ns']for m in z)if z else None,'matched_p1':len(zz),'median_speedup_p1':S.median(m['forward']['P1']['ns']/m['direct'][a]['ns']for m in zz)if zz else None}
 if a in ['UNIFORM','SIGNED','TIGHT']:
  s.update(goal_accepted=sum(x['result']['goal_accepted']for x in q),raw_joint=sum(x['result']['raw_joint']for x in q),continuous_joint=sum(x['result']['continuous_joint']for x in q),modal_goal=sum(x['result']['modal_goal_accepted']for x in q),median_bound_ratio=S.median(x['result']['raw']['raw_end']/x['result']['signed']['signed_end']for x in q),median_guard_time_ratio=S.median(x['guard_ratio']for x in q))
 else:s.update(trials=sum(len(x['result']['trials'])for x in q),rhs=sum(x['result']['work']['rhs_calls']for x in q),actions=sum(x['result']['certificate_actions']for x in q))
 summary[a]=s;print(a,s,flush=True)
for a in ['P1','FFT']:print('FORWARD',a,sum(m['forward'][a]is not None for m in matches),flush=True)
print('CHECKS',dict(checks),'bad',len(bad),bad[:2],flush=True)
print('SOURCE',[(c,r.ec,r.rhs,r.ref_calls,len(r.cache),r.max_proxy)for c,r in refs.items()],flush=True)
z=[x for x in jp if x['arm']=='CTR' and len(x['result']['trials'])>1]
print('CTR RETRIES',len(z),'max restoration',max(x['final']['restoration_error']for x in z),'max initial',max(x['final']['initial_error']for x in z),flush=True)
out={'scope':'exact represented interval state/goal certificates, numerical independent oracle comparisons; forward state+goal only numerical proxy; timing diagnostic_only','counts':{'main_timed':len(runs),'main_groups':len(p),'native_steps':len(steps),'guard_modal_alloc_probes':len(alloc),'both_zero':sum(x['guard']['requests']==0 and x['modal']['requests']==0 for x in alloc),'forward_timed':len(fwd),'forward_groups':len(fp),'joint_timed':len(joint),'joint_groups':len(jp)},'summary':summary,'checks':dict(checks),'mismatches':bad,'sources':[{'case':c,'edges':r.ec,'rhs_relative':r.rhs,'ref_calls':r.ref_calls,'unique_exponentials':len(r.cache),'max_proxy':r.max_proxy}for c,r in refs.items()],'main_points':p,'joint_points':jp,'forward_points':fp,'matches':matches,'versions':{'numpy':np.__version__,'scipy':scipy.__version__}}
(P/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
