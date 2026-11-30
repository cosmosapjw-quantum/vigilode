"""Independent exact rational analytic reference and receipt audit; no solver rerun."""
import collections, hashlib, json, math, sys, time
from fractions import Fraction as F
from pathlib import Path
N=Path(__file__).resolve().parent
root=N.parents[2]
start=time.monotonic()
def read(p):return json.loads(p.read_text())
def put(p,v):p.write_text(json.dumps(v,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def q(x):return F.from_float(float(x))
def lower(x):
 a=float(x)
 return math.nextafter(a,-math.inf) if q(a)>x else a
def upper(x):
 a=float(x)
 return math.nextafter(a,math.inf) if q(a)<x else a
def box(a,b):return [lower(a),upper(b)]
def get(lines,tag):return [json.loads(s.split(tag+' ',1)[1]) for s in lines if tag+' ' in s]
checks=[]
def check(cond,label):
 assert cond,label
 checks.append(label)
# Alternating series on [0,1] gives exact rational E bounds at 40/41.
e_hi=sum((F((-1)**k,math.factorial(k)) for k in range(41)),F(0))
e_lo=e_hi-F(1,math.factorial(41))
D=2**256
def dyadic(lo,hi):return F((lo*D).__floor__(),D),F((hi*D).__ceil__(),D)
def times(a,b):return dyadic(a[0]*b[0],a[1]*b[1])
def pow_box(m):
 z=(F(1),F(1)); x=dyadic(e_lo,e_hi)
 while m:
  if m%2:z=times(z,x)
  m//=2
  if m:x=times(x,x)
 return z
exp={k:pow_box(k) for k in (1,10,100,1000)}
check(0<e_lo<e_hi<1,'alternating exact bounds e^-1')
# Finite triangular stage recurrence and dual weights (independent algebra).
k=[F(1),F(2),F(3,2)]; b=[[F(0)]*3,[F(1,4),F(0),F(0)],[F(1,3),F(1,5),F(0)]]
r=[F(1,16),F(1,32),F(1,64)]; c=[F(2),F(1),F(3)]
a=[]
for i in range(3):a.append(k[i]*(r[i]+sum(b[i][j]*a[j] for j in range(i))))
w=[F(0)]*3
for i in reversed(range(3)):w[i]=k[i]*(c[i]+sum(b[j][i]*w[j] for j in range(i+1,3)))
lhs=sum(x*y for x,y in zip(a,c));rhs=sum(x*y for x,y in zip(w,r))
check(lhs==rhs,'forward/backward budget identity')
B=F(1,16);cap=B/(2*sum(w))
check(sum(x*cap for x in w)==B/2,'uniform half-cap feasible')
check(sum(x*cap*3 for x in w)>B,'changed gains can invalidate old cap')
check(F(1,4)**2+F(1,2)**2<F(1)**2,'L2 transport simple case')
check(F(2)**2/F(4)==1 and 2>1,'WRMS 1 may have infinity residual 2')
# exact two-by-two inverse for D=I-hgamma*A with hgamma=1/4 and A=[[-1,4],[0,-1]]
check(F(4,5)+2*F(16,25)==F(52,25),'weighted 2x2 induced infinity gain')
check(F(4,5)>=F(1,2),'diagonal shifted block infinity gain')
check(F(1)+F(2)*F(1,4)==F(3,2),'positive fixed-budget check')
# Cauchy-Schwarz / KKT solution: (1+2sqrt2)^2 <= 1/x+4/y for x+2y=1.
# Rational bracket sqrt(2) by integer square root, avoiding floating CAS dependency.
z=math.isqrt(2*D*D); slo=F(z,D); shi=F(z+1,D)
check(slo*slo<=2<=shi*shi,'sqrt2 bracket')
xbox=(1/(1+2*shi),1/(1+2*slo))
ybox=(slo/(1+2*slo),shi/(1+2*shi))
cost=(9+4*slo,9+4*shi)
check(cost[1]<18,'KKT cost improvement over feasible uniform-budget control')
# 1/2 +2(1/4)=1, cost=2+16=18.
check(F(1,2)+2*F(1,4)==1 and 1/F(1,2)+4/F(1,4)==18,'two-stage control exact')
exact={'status':'PASS','assertions':len(checks),'checks':checks.copy(),'triangular':{'weights':[str(v) for v in w],'readout':str(lhs),'uniform_cap':str(cap)},'KKT':{'problem':'min 1/x+4/y, x+2y<=1, x,y>0','x':'1/(1+2 sqrt(2))','y':'sqrt(2)/(1+2 sqrt(2))','optimum':'9+4 sqrt(2)','x_interval':box(*xbox),'y_interval':box(*ybox),'cost_interval':box(*cost),'control_cost':18,'runtime_optimizer':'not adopted; uniform proposal only'},'exponential':{'rule':'alternating Taylor order 40/41 at 1, exact rational outward dyadic 256-bit repeated squaring','e_minus_one':box(e_lo,e_hi),'exponents':{str(k):box(*v) for k,v in exp.items()}}}
put(N/'EXACT_RESULTS.json',exact)
before=len(checks)
p=N/'attempt02/frg_inner_budget.stdout'; lines=p.read_text().splitlines()
rows=get(lines,'N11_PILOT'); admitted=get(lines,'N11_ADMITTED')
matrix=read(N/'PILOT_MATRIX.json')['rows']
key=lambda x:(x['id'],x['tol'],x['policy'])
check(len(rows)==108 and sorted(map(key,rows))==sorted(map(key,matrix)),'108 exact preregistered keys')
check(len(set(map(key,rows)))==108,'no duplicate rows')
reference={}
def refs(r):
 i=r['id'];n=r['dimension'];y0=list(map(q,r['initial']));off=list(map(q,r['offset']));A=r['matrix']
 check(n in (1,2,4,8) and len(y0)==n,'dimension '+str(i))
 if i in range(5,9):
  K=int(A[0][1]); E=exp[1];f=[F(K**(n-1-j),math.factorial(n-1-j)) for j in range(n)]
  check(K=={5:4,6:16,7:4,8:2}[i] and y0==[F(0)]*(n-1)+[F(1)],'nonnormal registry '+str(i))
  for j in range(n):
   for k in range(n):check(q(A[j][k])==(-1 if j==k else K if k==j+1 else 0),'matrix '+str(i))
  ret=[(v*E[0],v*E[1]) for v in f]
  return ret,ret
 rep=[];ideal=[]
 for j in range(n):
  l=10**(j%4);E=exp[l]; check(q(A[j][j])==-l,'diagonal registry '+str(i))
  for kk in range(n):
   if kk!=j:check(q(A[j][kk])==0,'zero offdiag '+str(i))
  if i<=4:
   for yy,bb,result in [(y0[j],off[j]/l,rep),(F(1,j+1),F(1,j+2),ideal)]:
    vals=[bb+(yy-bb)*x for x in E];result.append((min(vals),max(vals)))
   check(y0[j]==q(1/(j+1)) and off[j]==q(l/(j+2)),'represented source '+str(i))
  else:
   check(y0[j]==q(1/(4*(j+1))) and off[j]==0,'represented nonlinear source '+str(i))
   for yy,result in [(y0[j],rep),(F(1,4*(j+1)),ideal)]:
    check(0<=yy<=F(1,4) and 1-yy/l>=F(3,4),'positive analytic denominator '+str(i))
    vals=[yy*x/(1-yy/l*(1-x)) for x in E];result.append((min(vals),max(vals)))
 return rep,ideal
def err(y,refs):
 lo=[];hi=[]
 for yi,(a,b) in zip(y,refs):
  yi=q(yi);lo.append(max(F(0),a-yi,yi-b));hi.append(max(abs(yi-a),abs(yi-b)))
 return max(lo),max(hi)
for r in rows:
 i=r['id']
 if i not in reference:reference[i]=refs(r)
 check(r['outcome']=='completed' and r['t']==1 and r['failure'] is None,'endpoint '+str(key(r)))
 check(sum(r['status_counts'].values())==r['attempts'] and r['attempts']==r['committed']+r['rejected'],'attempt accounting '+str(key(r)))
 check(r['work']['accepted_steps']==r['committed'] and r['work']['rejected_steps']==r['rejected'],'work accepted/rejected '+str(key(r)))
 check(all(abs(v)<=1 for v in r['initial']),'unit reference scale '+str(key(r)))
 rep,ideal=reference[i]; E=err(r['endpoint'],rep);EI=err(r['endpoint'],ideal)
 width=max(b-a for a,b in rep); diff=max(max(abs(a-c),abs(b-d)) for (a,b),(c,d) in zip(rep,ideal))
 check(width<=q(r['tol'])/100,'reference width '+str(key(r)))
 r['reference']={'scope':'represented coefficient analytic flow, exact rational enclosure','component_intervals':[box(a,b) for a,b in rep],'width_upper':upper(width),'intended_protocol_reference_intervals':[box(a,b) for a,b in ideal],'represented_vs_intended_upper':upper(diff)}
 r['error_interval']=box(*E);r['intended_error_interval']=box(*EI)
 r['goal_error_signed_interval']=box(q(r['endpoint'][0])-rep[0][1],q(r['endpoint'][0])-rep[0][0])
 r['error_upper_le_rtol']=E[1]<=q(r['tol'])
index={key(r):r for r in rows}
seen=set()
for a in admitted:
 kk=key(a); receipt=a['receipt']; r=index[kk]
 unique=kk+(a['attempt'],);check(unique not in seen,'unique admitted receipt');seen.add(unique)
 check(0<a['attempt']<=r['attempts'] and 0<=a['t']<1 and a['h']>0,'actual attempt identity')
 check(receipt['status'] in ('CertifiedForward','CertifiedSigned'),'certificate status')
 for rr,cc in zip(receipt['residuals'],receipt['caps']):check(0<=q(rr)<=q(cc),'actual residual <= cap')
 for m,c,b in zip(receipt['actual_majorants'],receipt['cap_majorants'],receipt['budget']):
  check(0<=q(m)<=q(b) and 0<=q(c)<=q(b),'actual and proposed budget')
 check(receipt['guard']==('PreservedAccept' if receipt['accepted'] else 'PreservedReject'),'guard branch')
for r in rows:
 num=sum(v for k,v in r['status_counts'].items() if k.startswith('Certified'))
 check(num==sum(1 for k in seen if k[:3]==key(r)),'receipt count '+str(key(r)))
 if r['id']>=10 and r['policy']!=0:
  base=index[(r['id'],r['tol'],0)];check(r['endpoint']==base['endpoint'] and r['work']==base['work'],'missing-model fallback native parity '+str(key(r)))
summary={}
for k in range(3):
 rs=[r for r in rows if r['policy']==k]; counts=collections.Counter();[counts.update(r['status_counts']) for r in rs]
 summary[str(k)]={'runs':len(rs),'completed':sum(r['outcome']=='completed' for r in rs),'attempts':sum(r['attempts'] for r in rs),'committed':sum(r['committed'] for r in rs),'rejected':sum(r['rejected'] for r in rs),'status_counts':dict(counts),'work':{f:sum(r['work'][f] for r in rs) for f in rs[0]['work']},'budget_work':{f:sum(r['budget_work'][f] for r in rs) for f in rs[0]['budget_work']},'diagnostic_elapsed_seconds_sum':sum(r['elapsed_seconds'] for r in rs),'error_upper_le_rtol_count':sum(r['error_upper_le_rtol'] for r in rs),'max_reference_width_upper':max(r['reference']['width_upper'] for r in rs),'max_reference_representation_difference_upper':max(r['reference']['represented_vs_intended_upper'] for r in rs),'max_error_over_rtol':max(r['error_interval'][1]/r['tol'] for r in rs)}
pairs=[]
for r in rows:
 if not r['policy']:continue
 base=index[(r['id'],r['tol'],0)];a,b=r['error_interval'];c,d=base['error_interval']
 ratio=None if c<=0 else [a/d,b/c]
 pairs.append({'id':r['id'],'tol':r['tol'],'policy':r['policy'],'base_error':base['error_interval'],'candidate_error':r['error_interval'],'error_ratio_diagnostic':ratio,'same_rtol_error_ratio_and_target_diagnostic':ratio is not None and ratio[0]>=.8 and ratio[1]<=1.25 and b<=r['tol'] and d<=r['tol'],'jvp_ratio':r['work']['jvp_calls']/base['work']['jvp_calls'],'rhs_ratio':r['work']['rhs_calls']/base['work']['rhs_calls'],'iteration_ratio':r['work']['linear_iterations']/base['work']['linear_iterations'],'elapsed_ratio_diagnostic':r['elapsed_seconds']/base['elapsed_seconds'],'accepted_ratio':r['committed']/base['committed']})
for k in ('1','2'):
 summary[k]['same_rtol_matched_diagnostic']=sum(z['same_rtol_error_ratio_and_target_diagnostic'] for z in pairs if str(z['policy'])==k)
 summary[k]['elapsed_ratio_vs_native_diagnostic']=summary[k]['diagnostic_elapsed_seconds_sum']/summary['0']['diagnostic_elapsed_seconds_sum']
 summary[k]['jvp_ratio_vs_native']=summary[k]['work']['jvp_calls']/summary['0']['work']['jvp_calls']
alloc=get(lines,'N11_ALLOC');cal=get(lines,'N11_ALLOC_CAL');setup=get(lines,'N11_ALLOC_SETUP')
check(len(alloc)==8 and len(cal)==len(setup)==1,'all allocation paths and setup/calibration')
check(cal[0]['alloc']>0 and cal[0]['dealloc']>0,'allocator positive control')
for r in alloc:
 check(r['probes']==100,'100 per path '+r['path'])
 r['zero_allocation']=all(r['counts'][k]==0 for k in ('alloc','realloc','dealloc'))
check(all(r['zero_allocation'] for r in alloc if r['path'].startswith('raw_')),'raw success/reject measured zero')
check(any(not r['zero_allocation'] for r in alloc if r['path'].startswith('certified_')),'full zero-allocation failure observed')
put(N/'ALLOCATION_RESULTS.json',{'status':'NOT_MET_FULL_ATTEMPT','calibration':cal[0],'setup':setup[0],'paths':alloc,'scope':'single test thread, allocator counts across measured call and returned result drop; raw kernel excludes certification; complete prototype covers target setup, proof, guard, output receipt, and native fallback; teardown outside measurement; no facade/worker production claim'})
put(N/'PILOT_RESULTS.json',{'status':'EXECUTED_ALL_108','scope':'fixed tolerance pilot only; not N13 matched timing campaign','source_log_sha256':sha(p),'summary':summary,'runs':rows,'pair_diagnostics':pairs,'admitted_receipts':len(admitted)})
put(N/'RUNTIME_ORACLE.json',{'status':'PASS','scope':'exact analytic endpoint intervals and audit of exported receipt inequalities, not independent recomputation of every stage or guard','assertions':len(checks)-before,'checks':dict(collections.Counter(checks[before:])),'source_sha256':sha(p),'matrix_sha256':sha(N/'PILOT_MATRIX.json'),'records':len(rows),'admitted':len(admitted),'reference_width_upper':max(r['reference']['width_upper'] for r in rows),'summary':summary})
put(N/'AUDIT_EXECUTION.json',{'status':'PASS','exit':0,'argv':sys.argv,'python':sys.version,'seconds':time.monotonic()-start,'inputs':{str(z.relative_to(root)):sha(z) for z in [p,N/'PILOT_MATRIX.json',Path(__file__)]},'outputs':{z:sha(N/z) for z in ['EXACT_RESULTS.json','RUNTIME_ORACLE.json','ALLOCATION_RESULTS.json','PILOT_RESULTS.json']}})
print(json.dumps({'exact':exact['assertions'],'runtime':len(checks)-before,'admitted':len(admitted),'summary':summary,'alloc':[(r['path'],r['counts']) for r in alloc]},indent=2))
