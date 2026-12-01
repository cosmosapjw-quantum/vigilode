"""Independent analytic, allocation and actual paired-training audit for R2-N02."""
from pathlib import Path
import hashlib,json,math,struct,statistics as S,collections,random,zipfile,sys,time
from fractions import Fraction as F
N=Path(__file__).resolve().parent;root=N.parents[2]; start=time.monotonic()
def rd(p):return json.loads(Path(p).read_text())
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def digest(x):return hashlib.sha256(json.dumps(x,sort_keys=True,separators=(',',':'),ensure_ascii=False).encode()).hexdigest()
checks=collections.Counter()
def ck(x,name):
 assert x,name
 checks[name]+=1
def get(p,tag):return [json.loads(l.split(tag+' ',1)[1]) for l in Path(p).read_text().splitlines() if tag+' ' in l]
for stage in ('bridge01','green01','final01'):
 e=rd(N/stage/'EXECUTION.json');ck(e['status']=='PASS_EXECUTION' and e['inputs_unchanged'],'run status')
 for p,h in e['outputs'].items():ck(sha(N/stage/p)==h,'raw hashes')
red=rd(N/'bridge01/EXECUTION.json')
ck(red['tests'][0]['exit']==0 and red['tests'][1]['exit']==101,'observed red')
# The focused behavioral test body stays byte-identical despite additional tests.
def red_body(p):return Path(p).read_text().split('#[test]fn complete_reused_certified_attempt_has_no_heap_requests(){',1)[1]
ck(red_body(N/'bridge_red_test.rs.txt')==red_body(N/'green_profile_test.rs.txt'),'unchanged focused red body')
ck(get(N/'bridge01/red.stdout','R2_RED_COUNT')==[[10,0,10,576]],'red counts')
ck(get(N/'green01/r2_attempt_profile.stdout','R2_RED_COUNT')==[[0,0,0,0]],'green counts')
old=N.parent/'R2-N01'
baseline=get(old/'attempt01/profile.stdout','R2_PROFILE')
bridge=get(N/'bridge01/bridge.stdout','R2_PROFILE')
new=get(N/'green01/r2_attempt_profile.stdout','R2_PROFILE')
key=lambda r:(r['id'],r['h'],r['tol'],r['policy'],r['fault'])
idx={key(r):r for r in baseline}
ck(len(bridge)==4 and {key(r) for r in bridge}=={(i,.01,1e-4,1,'None') for i in (1,4,8,10)},'bridge keys')
for r in bridge:
 ck(r['sample']==idx[key(r)]['sample'],'bridge sample parity')
 ck(r['counts']==idx[key(r)]['counts'],'bridge allocation parity')
ck(len(new)==74 and {key(r) for r in new}==set(idx),'profile keys')
for r in new:ck(r['sample']==idx[key(r)]['sample'],'historical profile parity')
phases=rd(old/'PROFILE_PROTOCOL.json')['phases']
def norm(v):
 z=sum(v);return [x/z for x in v] if z>0 else None
def meanvec(v):return [S.mean(x) for x in zip(*v)]
def family(i):return 'affine_diagonal' if i<=4 else 'nonnormal_affine' if i<=8 else 'quadratic'
def profiles(rows,path):
 by=collections.defaultdict(list);allrows=[];excl=[]
 for r in rows:
  ck(r['alloc_reps']==20 and r['timing_reps']==30 and len(r['timing'])==len(r['disabled_elapsed_ns'])==30,'profile reps')
  rec=r['sample']['receipt'];st=rec['status'] if rec else r['sample']['error_kind']
  g='certified' if st in ('CertifiedForward','CertifiedSigned') else 'native' if st=='Native' else 'fallback' if isinstance(st,dict) else 'fault'
  ck(len(r['counts'])==10 and all(len(c)==4 and all(isinstance(a,int) and a>=0 for a in c) for c in r['counts']),'profile counts')
  A=[sum(c[:2]) for c in r['counts']];B=[c[3] for c in r['counts']]
  ck(all(len(ns)==10 and all(v>=0 for v in ns) and sum(ns)>0 and el>0 for ns,el in r['timing']) and min(r['disabled_elapsed_ns'])>0,'positive timers')
  ts=norm([S.median(v[i] for v in [norm(ns) for ns,el in r['timing']]) for i in range(10)])
  over=S.median(el for ns,el in r['timing'])/S.median(r['disabled_elapsed_ns']);valid=over<=1.2
  if not valid:excl.append({'key':key(r),'ratio':over})
  b=norm(B);use=[v for v in [ts if valid else None,b] if v is not None];obs=meanvec(use) if use else None
  if obs is not None:by[(g,family(r['id']))].append(obs)
  if rec and g=='certified':
   ck(rec['guard']==('PreservedAccept' if rec['accepted'] else 'PreservedReject'),'certified guard')
   ck(all(0<=u<=v for u,v in zip(rec['residuals'],rec['caps'])),'certified cap')
   ck(all(0<=u<=v for u,v in zip(rec['actual_majorants'],rec['budget'])),'certified budget')
  if g=='fallback':ck(r['sample']['budget_work']['fallback_attempts']==1,'fallback accounting')
  if g=='fault':ck(r['sample']['work']['rhs_calls']==1,'fault no replay')
  allrows.append({'key':key(r),'group':g,'status':st,'accepted':rec['accepted'] if rec else None,'requests_per_call':[x/20 for x in A],'bytes_per_call':[x/20 for x in B],'dealloc_per_call':[c[2]/20 for c in r['counts']],'realloc_per_call':[c[1]/20 for c in r['counts']],'phase_time_share':ts,'profile_overhead_ratio':over,'valid_timing':valid})
 obs={}
 for g in sorted({k[0] for k in by}):
  f={k[1]:meanvec(v) for k,v in by.items() if k[0]==g}
  obs[g]={'observed':dict(zip(phases,norm(meanvec(list(f.values()))))),'family_counts':{k:len(by[(g,k)]) for k in f}}
 stats={}
 for g in sorted({x['group'] for x in allrows}):
  rs=[x for x in allrows if x['group']==g];vs=[x for x in rs if x['valid_timing']]
  stats[g]={'cells':len(rs),'requests_per_call_min_max':[min(sum(x['requests_per_call']) for x in rs),max(sum(x['requests_per_call']) for x in rs)],'phase_requests_total':{p:sum(x['requests_per_call'][i]*20 for x in rs) for i,p in enumerate(phases)},'phase_bytes_total':{p:sum(x['bytes_per_call'][i]*20 for x in rs) for i,p in enumerate(phases)},'phase_dealloc_total':{p:sum(x['dealloc_per_call'][i]*20 for x in rs) for i,p in enumerate(phases)},'valid_cells':len(vs),'median_pred_actual_share_valid':S.median(x['phase_time_share'][2]+x['phase_time_share'][5] for x in vs) if vs else None}
 return {'raw_sha256':sha(path),'rows':allrows,'groups':stats,'opportunity_observations':obs,'timing_exclusions':excl}
bp=profiles(bridge,N/'bridge01/bridge.stdout');gp=profiles(new,N/'green01/r2_attempt_profile.stdout')
cert=[x for x in gp['rows'] if x['group']=='certified'];ck(len(cert)==20 and sum(x['accepted'] for x in cert)==14,'certified accept reject cells')
ck(all(sum(x['requests_per_call'])==sum(x['bytes_per_call'])==sum(x['dealloc_per_call'])==0 for x in cert),'zero entire certified measured boundary')
setup=get(N/'final01/r2_workspace_pilot.stdout','R2_SETUP')
ck(len(setup)==8 and {(r['n'],r['arm']) for r in setup}=={(n,a) for n in (1,2,4,8) for a in (0,1)},'setup accounting')
put(N/'ALLOCATION_DISPOSITION.json',{'status':'SCOPED_CERTIFIED_WARM_ZERO_FALLBACK_NOT_MET','bridge':bp,'candidate_profile':gp,'setup_and_drop':setup,'calling_thread_only':True,'full_production_zero_allocation':False,'scope':'20 certified initial-attempt cells x20 probes; 14 accept and 6 reject. All other paths separately measured. Workspace setup/drop excluded from warm profile, measured separately. No all-worker/facade proof.'})
# Independent analytic flow of represented binary64 input.
q=lambda x:F.from_float(float(x))
D=2**320
def outward(a,b):return F((a*D).__floor__(),D),F((b*D).__ceil__(),D)
def expneg(k):
 power=0
 while F(k,2**power)>1:power+=1
 x=F(k,2**power);v=F(1);s=v
 for i in range(1,46):
  v*=x/i;s+=(-1)**i*v
  if i==44:hi=s
 lo,hi=outward(s,hi)
 ck(0<=lo<=hi<=1,'rational exp')
 for _ in range(power):lo,hi=outward(lo*lo,hi*hi)
 return lo,hi
exp={k:expneg(k) for k in (1,10,100,1000)}
def refs(r):
 i=r['id'];n=len(r['initial']);y=list(map(q,r['initial']));b=list(map(q,r['offset']));A=r['matrix']
 ck(n=={1:1,2:2,3:4,4:8,5:2,6:2,7:4,8:8,9:1,10:2,11:4,12:8}[i],'registry dimension')
 if 5<=i<=8:
  K={5:4,6:16,7:4,8:2}[i];ck(y==[0]*(n-1)+[1] and b==[0]*n,'Jordan source')
  for j in range(n):
   for k in range(n):ck(q(A[j][k])==(-1 if j==k else K if k==j+1 else 0),'Jordan matrix')
  return [(F(K**(n-1-j),math.factorial(n-1-j))*exp[1][0],F(K**(n-1-j),math.factorial(n-1-j))*exp[1][1]) for j in range(n)]
 out=[]
 for j in range(n):
  lam=10**(j%4)
  for k in range(n):ck(q(A[j][k])==(-lam if j==k else 0),'diagonal matrix')
  if i<=4:
   ck(y[j]==q(1/(j+1)) and b[j]==q(lam/(j+2)),'affine source')
   z=b[j]/lam;v=[z+(y[j]-z)*e for e in exp[lam]]
  else:
   ck(y[j]==q(1/(4*(j+1))) and b[j]==0 and 0<=y[j]<lam,'quadratic source')
   v=[y[j]*e/(1-y[j]/lam*(1-e)) for e in exp[lam]]
  out.append((min(v),max(v)))
 return out
def error(y,r):
 z=[(max(F(0),a-q(x),q(x)-b),max(abs(q(x)-a),abs(q(x)-b))) for x,(a,b) in zip(y,r)]
 return max(a for a,b in z),max(b for a,b in z)
def lo(x):
 z=float(x);return math.nextafter(z,-math.inf) if q(z)>x else z
def hi(x):
 z=float(x);return math.nextafter(z,math.inf) if q(z)<x else z
def box(v):return [lo(v[0]),hi(v[1])]
def frombits(x):return struct.unpack('>d',struct.pack('>Q',x))[0]
def bit(x):return struct.unpack('>Q',struct.pack('>d',float(x)))[0]
path=N/'final01/r2_workspace_pilot.stdout';oldpath=N/'final01/frg_inner_budget.stdout'
pilot=get(path,'R2_PILOT');legacy=get(oldpath,'N11_PILOT');adm=get(path,'R2_ADMITTED');oldadm=get(oldpath,'N11_ADMITTED')
k=lambda r:(r['id'],r['tol'],r['policy'])
hist=get(root/'research/vigilode_v03/N11/attempt02/frg_inner_budget.stdout','N11_PILOT')
li={k(r):r for r in legacy};hi0={k(r):r for r in hist}
expected={(i,t,p) for i in range(1,13) for t in (1e-4,1e-6,1e-8) for p in range(3)}
ck(len(pilot)==len(legacy)==len(hist)==108 and set(li)==set(hi0)=={k(r) for r in pilot}==expected,'all pilot keys')
ck(len(adm)==len(oldadm)==794 and adm==oldadm,'actual admission record parity')
errors={};summ=[];max_width=F(0)
for r in pilot:
 kk=k(r);z=li[kk];histrow=hi0[kk]
 ck(r['outcome']=='completed' and r['t']==1 and r['failure'] is None,'actual endpoint completed')
 ck(r['attempts']==r['committed']+r['rejected'] and r['attempts']==sum(r['status_counts'].values()),'attempt ledger')
 fields=['endpoint','attempts','committed','rejected','status_counts','work','budget_work','last_error','max_main','max_embedded','t']
 ck(all(r[f]==z[f]==histrow[f] for f in fields),'same source legacy and historical parity')
 rref=refs(r);E=error(r['endpoint'],rref);width=max(b-a for a,b in rref);max_width=max(width,max_width)
 ck(width<=q(r['tol'])/100 and E[1]<=q(r['tol']),'independent endpoint error')
 errors[kk]=(E,rref)
 summ.append({'id':r['id'],'tol':r['tol'],'policy':r['policy'],'endpoint':r['endpoint'],'error_interval':box(E),'goal_error_signed':box((q(r['endpoint'][0])-rref[0][1],q(r['endpoint'][0])-rref[0][0])),'accepted':r['committed'],'rejected':r['rejected'],'status_counts':r['status_counts'],'work':r['work'],'budget_work':r['budget_work']})
put(N/'ADAPTIVE_RESULTS.json',{'status':'PASS_SCOPED_108','count':len(pilot),'admitted_receipts':len(adm),'same_source_legacy_parity':108,'historical_N11_parity':108,'reference_method':'exact rational represented analytic endpoint, scaled alternating Taylor 44/45, outward dyadic 320-bit squaring','max_reference_width_upper':hi(max_width),'max_error_over_rtol':max(hi(v[0][1])/kk[1] for kk,v in errors.items()),'runs':summ})
# Actual complete-path paired training. No timing interpolation or N06 validation.
training=get(path,'R2_TRAIN');ck(len(training)==12 and {(x['id'],x['tol']) for x in training}=={(i,t) for i in [1,3,6,8,9,10] for t in [1e-4,1e-8]},'training keys')
pairs=[];ratios=[[],[]]
for r in training:
 i,t=r['id'],r['tol'];ck(r['repeats']==30 and r['warmups']==3 and len(r['time_ns'])==30,'paired protocol')
 rr=refs(r);ends=r['endpoints'];ck(ends[1]==ends[2],'legacy candidate endpoint work parity')
 err=[error([frombits(x) for x in z['endpoint'][:z['dimension']]],rr) for z in ends]
 for arm,p in [(0,0),(1,1),(2,1)]:
  ck(ends[arm]['endpoint'][:ends[arm]['dimension']]==[bit(x) for x in li[(i,t,p)]['endpoint']],'training endpoint pilot parity')
  ck(ends[arm]['work']==li[(i,t,p)]['work'],'training work parity')
 ck(all(e[1]<=q(t) for e in err),'all training target')
 match=[];intervals=[]
 for arm in (0,1):
  c,d=err[arm];a,b=err[2];ratio=None if c<=0 else (a/d,b/c)
  ok=ratio is not None and ratio[0]>=F(4,5) and ratio[1]<=F(5,4) and max(b-a for a,b in rr)<=q(t)/100
  match.append(ok);intervals.append(None if ratio is None else box(ratio))
 ck(all(len(x)==3 and min(x)>0 for x in r['time_ns']),'positive paired times')
 rate=[[x[arm]/x[2] for x in r['time_ns']] for arm in (0,1)]
 for a in range(2):ratios[a].append(rate[a])
 pairs.append({'id':i,'tol':t,'matched_native':match[0],'matched_legacy':match[1],'error_intervals':[box(x) for x in err],'ratio_intervals':intervals,'median_speedup_native':S.median(rate[0]),'median_speedup_legacy':S.median(rate[1]),'allocations':r['allocations'],'fallback':ends[2]['fallback'],'accepted':ends[2]['accepted'],'work':ends[2]['work']})
# Within-case paired resampling then resample the fixed training case list;
# descriptive uncertainty only, not held-out performance inference.
import numpy as np
rng=np.random.default_rng(20261201);ci=[]
for arm in range(2):
 a=np.asarray(ratios[arm],dtype=float)
 med=np.median(a,axis=1);values=[]
 for _ in range(10000):
  sample=a[np.arange(12)[:,None],rng.integers(0,30,size=(12,30))]
  cm=np.median(sample,axis=1);values.append(float(np.median(cm[rng.integers(0,12,size=12)])))
 ci.append({'median_case_speedup':float(np.median(med)),'lower_95':float(np.quantile(values,.025)),'upper_95':float(np.quantile(values,.975)),'case_min':float(min(med)),'case_max':float(max(med))})
matched_native=sum(x['matched_native'] for x in pairs);matched_legacy=sum(x['matched_legacy'] for x in pairs)
performance={'status':'VALID_NEGATIVE_TRAINING' if matched_native==12 and matched_legacy==12 and ci[0]['lower_95']<1.15 else 'INELIGIBLE_OR_UNRESOLVED','matched_native':matched_native,'matched_legacy':matched_legacy,'cases':pairs,'native_speedup':ci[0],'legacy_speedup':ci[1],'resamples':10000,'seed':20261201,'numpy':np.__version__,'timed_calls':12*30*3,'warmup_calls':12*3*3,'allocation_calls':12*3,'scope':'single-host fixed training population, complete adaptive calls incl setup/drop; no N06 validation or G0 claim','candidate_production_promoted':False,'workspace_reuse_retained_for_N03':True}
put(N/'TRAINING_RESULTS.json',performance)
# Exact algebra discriminates a changed shift from a reused old inverse.
J=[[-1,4],[0,-1]];x=[F(1),F(2)];b=[F(3),F(4)]
def calc(h):
 a=1+h;c=-4*h;d=a;r=[b[0]-a*x[0]-c*x[1],b[1]-d*x[1]]
 return r,[(r[0]-c*r[1]/d)/a,r[1]/d],a*d
u=calc(F(1,4));v=calc(F(1,2))
ck(u[1]==[F(99,25),F(6,5)] and v[1]==[F(41,9),F(2,3)],'exact changed shift correction')
ck([v[0][i]-u[0][i] for i in range(2)]==[F(7,4),F(-1,2)],'exact changed residual')
put(N/'EXACT_SHIFT_CHECK.json',{'old_h':'1/4','new_h':'1/2','gamma':1,'J':J,'x':['1','2'],'b':['3','4'],'old_correction':[str(z) for z in u[1]],'new_correction':[str(z) for z in v[1]],'old_det':str(u[2]),'new_det':str(v[2]),'residual_change':['7/4','-1/2'],'scope':'independent Fraction and Wolfram exact algebra, not authority for arbitrary callbacks'})
# Actual MathHarness update, not double reward. Source-specific observation IDs.
initial=rd(N/'POLICY_BEFORE.json');state=json.loads(json.dumps(initial));updates=[]
for label,profile,stage in [('bridge',bp,'R7'),('candidate',gp,'C7')]:
 obsid=digest({'source':'8c0ce7ad7d94820a74ef3b5cd8eb2555433bbd17','stage':label,'raw':profile['raw_sha256']})
 ck(obsid not in state['consumed_observations'],'dedup q')
 before=digest(state);delta={}
 for group,o in profile['opportunity_observations'].items():
  q0=state['opportunity'][group].copy();q1={k:.5*q0[k]+.5*o['observed'][k] for k in q0}
  ck(abs(sum(q1.values())-1)<1e-12,'normalized q')
  state['opportunity'][group]=q1
  delta[group]={'before':q0,'observed':o['observed'],'after':q1,'rho':.5,'family_counts':o['family_counts']}
 state['consumed_observations'].append(obsid)
 updates.append({'stage':stage,'kind':'opportunity','observation_id':obsid,'raw_sha256':profile['raw_sha256'],'before_state_sha256':before,'after_state_sha256':digest(state),'changes':delta})
lock=rd(old/'INPUT_LOCK.json');H=Path(lock['mathharness_source']);Z=Path(lock['mathharness_archive'])
ck(sha(Z)==lock['mathharness_sha256'],'MathHarness archive')
with zipfile.ZipFile(Z) as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for f,h in m['files'].items():ck(sha(H/f)==h,'MathHarness file')
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import ProposalBandit
bandit=ProposalBandit(list(state['proposal_beta']))
for a,v in state['proposal_beta'].items():bandit.ab[a]=[v['a'],v['b']]
# A valid same-error negative experiment relative to the native path earns
# one negative only. No success for allocation or test counts.
if performance['status']=='VALID_NEGATIVE_TRAINING':
 before=digest(state);arm='owned_workspace';oldbeta=state['proposal_beta'][arm].copy()
 obsid=digest({'source':sha(root/'crates/rodas5p-integrators/src/frg_inner_budget.rs'),'protocol':sha(N/'TRAINING_PROTOCOL.json'),'raw':sha(path),'arm':arm})
 ck(obsid not in state['consumed_observations'],'dedup Beta')
 bandit.update(arm,False)
 a,b=bandit.ab[arm];state['proposal_beta'][arm]={'a':a,'b':b,'mean':a/(a+b),'qualified_trials':oldbeta['qualified_trials']+1}
 state['consumed_observations'].append(obsid)
 updates.append({'stage':'C8','kind':'beta','observation_id':obsid,'before_state_sha256':before,'after_state_sha256':digest(state),'arm':arm,'success':False,'before':oldbeta,'after':state['proposal_beta'][arm],'source':'TRAINING_RESULTS.json'})
put(N/'MATHHARNESS_UPDATE.json',{'initial_state_sha256':digest(initial),'final_state_sha256':digest(state),'updates':updates,'state':state,'proposal_beta_updates':sum(x['kind']=='beta' for x in updates),'scope':'two distinct profile populations; one negative training trial if valid. No N06 tuning.'})
put(N/'AUDIT_RESULTS.json',{'status':'PASS_SCOPED','assertions':sum(checks.values()),'checks':dict(checks),'timing':time.monotonic()-start,'matched_native':matched_native,'matched_legacy':matched_legacy,'inputs':{str(x.relative_to(root)):sha(x) for x in [path,oldpath,N/'bridge01/bridge.stdout',N/'green01/r2_attempt_profile.stdout',N/'TRAINING_PROTOCOL.json',Path(__file__),N/'POLICY_BEFORE.json']},'outputs':{n:sha(N/n) for n in ['ALLOCATION_DISPOSITION.json','ADAPTIVE_RESULTS.json','TRAINING_RESULTS.json','EXACT_SHIFT_CHECK.json','MATHHARNESS_UPDATE.json']}})
print(json.dumps({'assertions':sum(checks.values()),'performance':{k:v for k,v in performance.items() if k!='cases'},'certified_priorities':state['opportunity']['certified'],'beta':state['proposal_beta']['owned_workspace'],'max_endpoint_error_over_rtol':max(hi(v[0][1])/kk[1] for kk,v in errors.items()),'reference_width':hi(max_width)},indent=2))
