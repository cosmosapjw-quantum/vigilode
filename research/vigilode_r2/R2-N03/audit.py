"""Independent exact stage and achieved-error, measured cost audit."""
from pathlib import Path
import json,hashlib,math,struct,statistics as S,collections,random,sys,zipfile,time
from fractions import Fraction as F
N=Path(__file__).resolve().parent;root=N.parents[2]
def rd(p):return json.loads(Path(p).read_text())
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def digest(x):return hashlib.sha256(json.dumps(x,sort_keys=True,separators=(',',':'),ensure_ascii=False).encode()).hexdigest()
checks=collections.Counter()
def ck(x,k):
 assert x,k
 checks[k]+=1
def get(p,tag):return [json.loads(l.split(tag+' ',1)[1]) for l in Path(p).read_text().splitlines() if tag+' ' in l]
q=lambda x:F.from_float(float(x))
def bit(x):return struct.unpack('>Q',struct.pack('>d',float(x)))[0]
def frombit(x):return struct.unpack('>d',struct.pack('>Q',x))[0]
def lo(x):
 v=float(x);return math.nextafter(v,-math.inf) if q(v)>x else v
def hi(x):
 v=float(x);return math.nextafter(v,math.inf) if q(v)<x else v
def box(z):return [lo(z[0]),hi(z[1])]
def dot(a,b):return sum((x*y for x,y in zip(a,b)),F(0))
def contains(z,x):return q(z[0])<=x<=q(z[1])
def norm(x,s):return max(abs(a)/b for a,b in zip(x,s))
def solve(D,b):
 n=len(b);x=[F(0)]*n
 for i in range(n-1,-1,-1):x[i]=(b[i]-dot(D[i][i+1:],x[i+1:]))/D[i][i]
 return x
for stage in ['red01','green01','profile01','final01']:
 ex=rd(N/stage/'EXECUTION.json');ck(ex['status']=='PASS_EXECUTION' and ex['inputs_unchanged'],'source-bound execution')
 for p,h in ex['outputs'].items():ck(sha(N/stage/p)==h,'raw log identity')
ck(get(N/'red01/red.stdout','R3_RED')==[{'direct_solves':0,'enclosures':2,'witness_calls':16}],'red actual counts')
ck(get(N/'green01/r2_affine_contracts.stdout','R3_RED')==[{'direct_solves':8,'enclosures':1,'witness_calls':0}],'green actual counts')
ck((N/'contract_test_snapshot.rs.txt').read_text().startswith((N/'red_test.rs.txt').read_text()),'same focused behavior test')
# Exact proof fixture: independent direct solve of ORIGINAL (not fused) stage equation.
path=N/'final01/r2_affine_contracts.stdout'
table=get(path,'R3_TABLEAU');ck(len(table)==1,'actual tableau')
t=table[0];alpha=[list(map(q,r)) for r in t['alpha']];Gamma=[list(map(q,r)) for r in t['Gamma']];gamma=q(t['gamma']);b=list(map(q,t['b']));bt=list(map(q,t['btilde']));dense=[list(map(q,r)) for r in t['dense']]
rows=get(path,'R3_EXACT');ck(len(rows)==12 and {(z['n'],z['variant']) for z in rows}=={(n,v) for n in [1,2,4,8] for v in range(3)},'fixture keys')
exact=[]
for r in rows:
 n=r['n'];h=q(r['h']);J=[list(map(q,row[:n])) for row in r['j'][:n]];y=list(map(q,r['y']));c=list(map(q,r['offset']));s=list(map(q,r['scales']));K=[list(map(q,z[:n])) for z in r['candidate']]
 D=[[F(i==j)-h*gamma*J[i][j] for j in range(n)] for i in range(n)]
 ck(all(D[i][i]!=0 for i in range(n)),'nonzero exact diagonal')
 inv=[solve(D,[F(k==i) for k in range(n)]) for i in range(n)]
 g=max(sum(abs(inv[j][i])*s[j] for j in range(n))/s[i] for i in range(n))
 ck(all(q(v)>=g for v in r['gain']),'exact weighted inverse norm')
 Hnorm=max(sum(abs(h*J[i][j])*s[j] for j in range(n))/s[i] for i in range(n))
 def rhs(i,ks):
  a=[y[k]+sum(alpha[i][j]*ks[j][k] for j in range(i)) for k in range(n)]
  f=[dot(J[k],a)+c[k] for k in range(n)]
  return [h*f[k]+h*sum(Gamma[i][j]*dot(J[k],ks[j]) for j in range(i)) for k in range(n)]
 exactK=[];actual_eta=[]
 for i in range(8):
  exactK.append(solve(D,rhs(i,exactK)))
  rr=rhs(i,K);res=[rr[k]-dot(D[k],K[i]) for k in range(n)]
  for k in range(n):
   ck(contains(r['rhs'][i][k],rr[k]),'original rhs containment')
   ck(contains(r['residual'][i][k],res[k]),'true residual containment')
  eta=norm(res,s);actual_eta.append(eta);ck(q(r['eta'][i])>=eta,'weighted residual')
  err=[exactK[i][k]-K[i][k] for k in range(n)]
  ck(norm(err,s)<=q(r['radii'][i]),'exact stage error')
  argerr=[sum(alpha[i][j]*(exactK[j][k]-K[j][k]) for j in range(i)) for k in range(n)]
  ck(norm(argerr,s)<=q(r['argument_radii'][i]),'exact argument radius')
  for j in range(i):ck(q(r['beta'][i][j])>=abs(alpha[i][j]+Gamma[i][j])*Hnorm,'coupling bound')
 th=F(1,2);dc=[th*b[i]+th*(1-th)*(dense[0][i]+th*(dense[1][i]+th*dense[2][i])) for i in range(8)]
 for row,name in [(b,'main'),(bt,'embedded'),(dc,'dense')]:
  err=[sum(row[i]*(exactK[i][k]-K[i][k]) for i in range(8)) for k in range(n)]
  ck(norm(err,s)<=q(r[name]),'exact output bound '+name)
 for t0,row in enumerate([b,bt]):
  w=[F(0)]*8
  for i in range(7,-1,-1):w[i]=q(r['gain'][i])*(abs(row[i])*s[0]+sum(q(r['beta'][j][i])*w[j] for j in range(i+1,8)))
  ck(q(r['actual_majorants'][t0])>=dot(w,list(map(q,r['eta']))),'actual majorant bound')
  ck(q(r['cap_majorants'][t0])>=dot(w,list(map(q,r['caps']))),'cap majorant bound')
  if r['admitted']:ck(q(r['actual_majorants'][t0])<=q([.01,.001][t0]) and q(r['cap_majorants'][t0])<=q([.01,.001][t0]),'admitted budgets')
 if r['variant']==1:ck(not r['admitted'],'deliberate perturbation rejected')
 ck(r['setup_work']['beta_blocks']==28 and r['setup_work']['derivative_interval_evaluations']==1,'one preparation')
 ck(r['actual_work']['rhs_interval_evaluations']==8 and r['actual_work']['beta_blocks']==r['actual_work']['target_witness_calls']==0,'one actual residual path')
 exact.append({'n':n,'variant':r['variant'],'gain_exact':str(g),'gain_upper':r['gain'][0],'max_actual_eta':hi(max(actual_eta)),'max_error_bound':max(r['radii']),'admitted':r['admitted'],'setup_work':r['setup_work'],'actual_work':r['actual_work'],'point_ops':r['point_ops']})
put(N/'EXACT_RESULTS.json',{'status':'PASS_SCOPED','fixture_count':12,'stage_count':96,'actual_tableau_sha256':digest(t),'scope':'exact original stage equation, rational backsolve, true residual, weighted gain, all stage and readout errors, caps; includes perturbed and positive diagonal cases','rows':exact})
# Independently reproduce N02 analytic reference using exact rational exp bracket.
Dgrid=2**320
def outward(a,b):return F((a*Dgrid).__floor__(),Dgrid),F((b*Dgrid).__ceil__(),Dgrid)
def expneg(k):
 p=0
 while F(k,2**p)>1:p+=1
 x=F(k,2**p);v=F(1);a=v
 for i in range(1,46):
  v*=x/i;a+=(-1)**i*v
  if i==44:b=a
 a,b=outward(a,b);ck(0<=a<=b<=1,'rational exp')
 for _ in range(p):a,b=outward(a*a,b*b)
 return a,b
exps={k:expneg(k) for k in [1,10,100,1000]}
def refs(r):
 i=r['id'];n=len(r['initial']);y=list(map(q,r['initial']));c=list(map(q,r['offset']));J=r['matrix']
 ck(n=={1:1,2:2,3:4,4:8,5:2,6:2,7:4,8:8,9:1,10:2,11:4,12:8}[i],'registry dimension')
 if 5<=i<=8:
  K={5:4,6:16,7:4,8:2}[i];ck(y==[0]*(n-1)+[1] and c==[0]*n,'Jordan source')
  for j in range(n):
   for k in range(n):ck(q(J[j][k])==(-1 if j==k else K if k==j+1 else 0),'Jordan matrix')
  return [(F(K**(n-1-j),math.factorial(n-1-j))*exps[1][0],F(K**(n-1-j),math.factorial(n-1-j))*exps[1][1]) for j in range(n)]
 out=[]
 for j in range(n):
  lam=10**(j%4)
  for k in range(n):ck(q(J[j][k])==(-lam if j==k else 0),'diagonal matrix')
  if i<=4:
   ck(y[j]==q(1/(j+1)) and c[j]==q(lam/(j+2)),'affine source')
   z=c[j]/lam;v=[z+(y[j]-z)*e for e in exps[lam]]
  else:
   ck(y[j]==q(1/(4*(j+1))) and c[j]==0 and 0<=y[j]<lam,'quadratic source')
   v=[y[j]*e/(1-y[j]/lam*(1-e)) for e in exps[lam]]
  out.append((min(v),max(v)))
 return out
def error(y,r):
 z=[(max(F(0),a-q(x),q(x)-b),max(abs(q(x)-a),abs(q(x)-b))) for x,(a,b) in zip(y,r)]
 return max(a for a,b in z),max(b for a,b in z)
p=N/'final01/r2_affine_pilot.stdout';old=N.parent/'R2-N02';hist=get(old/'final01/r2_workspace_pilot.stdout','R2_PILOT');control=get(N/'final01/frg_inner_budget.stdout','N11_PILOT')
k=lambda r:(r['id'],r['tol'],r['policy'])
ci0={k(r):r for r in control};hi0={k(r):r for r in hist}
oldfields=['endpoint','attempts','committed','rejected','status_counts','work','budget_work','last_error','max_main','max_embedded','t']
ck(len(control)==len(hist)==108 and set(ci0)==set(hi0),'controls keys')
for kk,r in ci0.items():ck(all(r[f]==hi0[kk][f] for f in oldfields),'protected current baseline unchanged')
pilot=get(p,'R3_PILOT');adm=get(p,'R3_ADMITTED')
ck(len(pilot)==216 and {(r['variant'],*k(r)) for r in pilot}=={(v,*kk) for v in [0,1] for kk in hi0},'216 planned pilot keys')
counts=collections.Counter();erows=[];pidx={};maxwidth=F(0)
for r in pilot:
 v=r['variant'];kk=k(r);pidx[(v,*kk)]=r
 ck(r['outcome']=='completed' and r['t']==1 and r['failure'] is None,'actual endpoint completed')
 ck(r['attempts']==r['committed']+r['rejected']==sum(r['status_counts'].values()),'attempt ledger')
 if r['policy']==0 or r['id']>=9:
  ck(all(r[f]==hi0[kk][f] for f in oldfields),'off/nonaffine full old parity');counts['old_parity']+=1
 rr=refs(r);w=max(b-a for a,b in rr);maxwidth=max(w,maxwidth)
 e=error(r['endpoint'],rr);ck(w<=q(r['tol'])/100 and e[1]<=q(r['tol']),'actual endpoint error target')
 erows.append({'variant':v,'id':r['id'],'tol':r['tol'],'policy':r['policy'],'error_interval':box(e),'endpoint':r['endpoint'],'status_counts':r['status_counts'],'work':r['work'],'budget_work':r['budget_work'],'committed':r['committed'],'rejected':r['rejected']})
for r in adm:
 x=r['receipt'];ck(all(0<=a<=b for a,b in zip(x['residuals'],x['caps'])),'actual caps')
 ck(all(0<=a<=b for a,b in zip(x['actual_majorants'],x['budget'])) and all(0<=a<=b for a,b in zip(x['cap_majorants'],x['budget'])),'actual budgets')
 ck(x['guard']==('PreservedAccept' if x['accepted'] else 'PreservedReject'),'actual guard')
groups={}
for v in (0,1):
 rs=[r for r in pilot if r['variant']==v and r['policy']!=0]
 groups[str(v)]={'cases':len(rs),'attempts':sum(r['attempts'] for r in rs),'accepted':sum(r['committed'] for r in rs),'rejected':sum(r['rejected'] for r in rs),'certified':sum(sum(val for k,val in r['status_counts'].items() if k.startswith('Certified')) for r in rs),'fallback':sum(sum(val for k,val in r['status_counts'].items() if k.startswith('Fallback')) for r in rs),'work':{k:sum(r['work'].get(k,0) for r in rs) for k in sorted(set().union(*(r['work'] for r in rs)))},'proof_work':{k:sum(r['budget_work'].get(k,0) for r in rs) for k in sorted(set().union(*(r['budget_work'] for r in rs)))}}
put(N/'ADAPTIVE_RESULTS.json',{'status':'PASS_SCOPED_216','pilot_rows':216,'admitted_receipts':len(adm),'old_parity_rows':counts['old_parity'],'reference_width_upper':hi(maxwidth),'reference':'represented exact analytic endpoint, scaled alternating Taylor 44/45, outward 320-bit repeated squaring','groups':groups,'rows':erows})
# Profile populations separate by variant, no extrapolation to production.
pr=N/'profile01/r2_affine_profile.stdout';pro=get(pr,'R3_PROFILE');ck(len(pro)==148,'profile population')
phases=rd(N.parent/'R2-N01/PROFILE_PROTOCOL.json')['phases']
def normal(v):
 z=sum(v);return [x/z for x in v] if z>0 else None
def meanvec(v):return [S.mean(x) for x in zip(*v)]
def family(i):return 'affine_diagonal' if i<=4 else 'nonnormal_affine' if i<=8 else 'quadratic'
prof={}
for v in (0,1):
 rr=[r for r in pro if r['variant']==v];keys={(r['id'],r['h'],r['tol'],r['policy'],r['fault']) for r in rr}
 ck(len(rr)==74 and keys=={(i,h,t,p,'None') for i in range(1,13) for h,t in [(.01,1e-4),(1.,1e-8)] for p in range(3)}|{(1,.01,1e-4,2,f) for f in ['Retryable','Fatal']},'profile exact keys')
 by=collections.defaultdict(list);rows=[];exclude=[]
 for r in rr:
  rec=r['sample']['receipt'];st=rec['status'] if rec else r['sample']['error_kind'];g='certified' if st in ('CertifiedForward','CertifiedSigned') else 'native' if st=='Native' else 'fallback' if isinstance(st,dict) else 'fault'
  ck(r['alloc_reps']==20 and r['timing_reps']==30 and len(r['timing'])==len(r['disabled_elapsed_ns'])==30,'profile repetitions')
  ck(all(len(t[0])==10 and sum(t[0])>0 and t[1]>0 for t in r['timing']) and min(r['disabled_elapsed_ns'])>0,'timing ledger')
  A=[sum(c[:2]) for c in r['counts']];B=[c[3] for c in r['counts']]
  if g=='certified':ck(all(c==[0,0,0,0] for c in r['counts']),'cert warm zero')
  if g=='fault':ck(r['sample']['work']['rhs_calls']==1 and r['sample']['budget_work'].get('prepared_plans',0)==0,'fault callback once')
  if g=='fallback':ck(r['sample']['budget_work']['fallback_attempts']==1,'explicit fallback')
  ts=normal([S.median(z[i] for z in [normal(ns) for ns,el in r['timing']]) for i in range(10)])
  ov=S.median(el for ns,el in r['timing'])/S.median(r['disabled_elapsed_ns']);good=ov<=1.2
  if not good:exclude.append({'key':[r['id'],r['h'],r['policy'],r['fault']],'ratio':ov})
  use=[x for x in [ts if good else None,normal(B)] if x is not None]
  if use:by[(g,family(r['id']))].append(meanvec(use))
  rows.append({'key':[r['id'],r['h'],r['tol'],r['policy'],r['fault']],'group':g,'status':st,'accepted':rec['accepted'] if rec else None,'requests_per_call':[x/20 for x in A],'bytes_per_call':[x/20 for x in B],'phase_time_share':ts,'valid_timing':good,'overhead':ov,'wall_ns_median':S.median(r['disabled_elapsed_ns'])})
 obs={};stats={}
 for g in sorted({z['group'] for z in rows}):
  fam={k[1]:meanvec(a) for k,a in by.items() if k[0]==g}
  if fam:obs[g]={'observed':dict(zip(phases,normal(meanvec(list(fam.values()))))),'family_counts':{f:len(by[(g,f)]) for f in fam}}
  z=[a for a in rows if a['group']==g];good=[a for a in z if a['valid_timing']]
  stats[g]={'cells':len(z),'requests_total':sum(sum(a['requests_per_call'])*20 for a in z),'bytes_total':sum(sum(a['bytes_per_call'])*20 for a in z),'valid_timing_cells':len(good),'median_preparation_plus_actual_share':S.median(a['phase_time_share'][2]+a['phase_time_share'][5] for a in good) if good else None}
 prof[str(v)]={'rows':rows,'groups':stats,'observed':obs,'excluded_timing':exclude}
put(N/'ALLOCATION_PROFILE.json',{'status':'PASS_SCOPED','raw_sha256':sha(pr),'variants':prof,'cells':148,'actual_calls':148*84,'setup_drop':get(p,'R3_SETUP'),'nonclaim':'warm calling-thread only; phase2 now constant preparation on affine path, legacy predictor otherwise; native/fallback/fault and setup allocate'})
# Paired training, no row removal or tolerance tuning.
tr=get(p,'R3_TRAIN');ck(len(tr)==12 and {(r['id'],r['tol']) for r in tr}=={(i,t) for i in [1,3,6,8,9,10] for t in [1e-4,1e-8]},'training population')
prs=[]
for r in tr:
 i,t=r['id'],r['tol'];rr=refs(r);ends=r['endpoints'];ck(len(ends)==4 and len(r['time_ns'])==30 and all(len(z)==4 and min(z)>0 for z in r['time_ns']),'paired protocol')
 E=[error([frombit(x) for x in z['endpoint'][:z['dimension']]],rr) for z in ends]
 for arm,z in enumerate(ends):
  oldr=hi0[(i,t,0 if arm==0 else 1)] if arm<2 else pidx[(arm-2,i,t,1)]
  ck(z['endpoint'][:z['dimension']]==[bit(x) for x in oldr['endpoint']],'training pilot bits')
  ck(z['work']==oldr['work'] and z['budget_work']==oldr['budget_work'],'training pilot work')
 ck(all(e[1]<=q(t) for e in E),'training ceiling')
 match={}
 for a in [2,3]:
  for base in [0,1]:
   c,d=E[base];x,y=E[a];ratio=None if c<=0 else (x/d,y/c)
   match[f'{base}_{a}']={'match':ratio is not None and ratio[0]>=F(4,5) and ratio[1]<=F(5,4) and max(b-a for a,b in rr)<=q(t)/100,'ratio':None if ratio is None else box(ratio)}
 prs.append({'id':i,'tol':t,'error_intervals':[box(x) for x in E],'match':match,'medians':{f'{b}_{a}':S.median(z[b]/z[a] for z in r['time_ns']) for a in [2,3] for b in [0,1]},'fallback':[z['fallback'] for z in ends],'attempts':[z['attempts'] for z in ends],'accepted':[z['accepted'] for z in ends],'allocations':r['allocations'],'work':[z['work'] for z in ends],'proof_work':[z['budget_work'] for z in ends]})
import numpy as np
rng=np.random.default_rng(20261201)
res={}
for a in (2,3):
 out={}
 for b in (0,1):
  ratios=np.array([[z[b]/z[a] for z in r['time_ns']] for r in tr])
  matches=[x['match'][f'{b}_{a}']['match'] for x in prs]
  med=np.median(ratios,axis=1);vals=[]
  for _ in range(10000):
   sm=ratios[np.arange(12)[:,None],rng.integers(0,30,size=(12,30))]
   cm=np.median(sm,axis=1);vals.append(float(np.median(cm[rng.integers(0,12,size=12)])))
  out[str(b)]={'matched':sum(matches),'total':12,'median':float(np.median(med)),'lower_95':float(np.quantile(vals,.025)),'upper_95':float(np.quantile(vals,.975)),'matched_only_median':float(np.median(med[matches])) if any(matches) else None,'all_case_ci_is_qualified':all(matches),'scope':'all-case diagnostic if any unmatched; not held-out qualification'}
 fb=sum(x['fallback'][a] for x in prs)/sum(x['attempts'][a] for x in prs)
 acc=max(x['accepted'][a]/x['accepted'][0] for x in prs)
 # Existing complete-path zero requirement: only warm certified passes,
 # fallback and setup measured nonzero; do not conflate with full production.
 out['fallback_fraction']=fb;out['max_accepted_ratio']=acc
 out['decision']='CENSORED_UNMATCHED' if out['0']['matched']!=12 else 'VALID_NEGATIVE_TRAINING' if out['0']['lower_95']<1.15 or fb>.1 or acc>1.2 else 'POSITIVE_TRAINING_SCOPE_ONLY'
 res[str(a-2)]=out
put(N/'ABLATION.json',{'status':'COMPLETE_TRAINING_NOT_G0','arms':['native','N02 workspace','A prepared GMRES','B prepared direct'],'raw_sha256':sha(p),'cases':prs,'variants':res,'timed_calls':12*30*4,'warmup_calls':12*3*4,'allocation_calls':12*4,'bootstrap_resamples':10000,'seed':20261201,'scope':'single host training; full setup/drop, all fallback work; no N06 tuning; no row deleted','candidate_selection':'NONE if neither variant meets frozen match and speed/fallback/step gates'})
# Actual project policy: update two separate q observations with fresh
# source-bound population IDs in fixed A then B order, and at most one Beta
# update per mechanism and actual completed all-match campaign.
before=rd(N/'POLICY_BEFORE.json');state=json.loads(json.dumps(before));updates=[]
lock=rd(N.parent/'R2-N01/INPUT_LOCK.json');H=Path(lock['mathharness_source']);Z=Path(lock['mathharness_archive']);ck(sha(Z)==lock['mathharness_sha256'],'MathHarness archive')
with zipfile.ZipFile(Z) as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for f,h in m['files'].items():ck(sha(H/f)==h,'MathHarness source')
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import ProposalBandit
bandit=ProposalBandit(list(state['proposal_beta']))
for k,z in state['proposal_beta'].items():bandit.ab[k]=[z['a'],z['b']]
for v in (0,1):
 key=digest({'raw':sha(pr),'variant':v,'protocol':sha(N/'PROTOCOL.json')});ck(key not in state['consumed_observations'],'dedup profile')
 b0=digest(state);change={}
 for group,o in prof[str(v)]['observed'].items():
  oldq=state['opportunity'][group].copy();newq={k:.5*oldq[k]+.5*o['observed'][k] for k in oldq}
  ck(abs(sum(newq.values())-1)<1e-12,'normalized q')
  state['opportunity'][group]=newq;change[group]={'before':oldq,'after':newq,'observed':o['observed'],'rho':.5,'family_counts':o['family_counts']}
 state['consumed_observations'].append(key);updates.append({'stage':'C7','kind':'opportunity','variant':v,'observation_id':key,'before_state_sha256':b0,'after_state_sha256':digest(state),'changes':change})
for v,arm in [(0,'cheap_screen_suffix'),(1,'structured_current_target')]:
 rr=res[str(v)]
 if rr['decision']=='CENSORED_UNMATCHED':continue
 # A positive *training* gate does not automatically prove complete production
 # allocation. A valid negative trial can be credited once.
 success=rr['decision']=='POSITIVE_TRAINING_SCOPE_ONLY'
 if success:continue # no qualification of all-worker complete path here
 key=digest({'raw':sha(p),'variant':v,'protocol':sha(N/'PROTOCOL.json'),'arm':arm});ck(key not in state['consumed_observations'],'dedup beta')
 b0=digest(state);old=state['proposal_beta'][arm].copy();bandit.update(arm,False)
 a,b=bandit.ab[arm];state['proposal_beta'][arm]={'a':a,'b':b,'mean':a/(a+b),'qualified_trials':old['qualified_trials']+1}
 state['consumed_observations'].append(key)
 updates.append({'stage':'C8','kind':'beta','variant':v,'arm':arm,'success':False,'before':old,'after':state['proposal_beta'][arm],'observation_id':key,'before_state_sha256':b0,'after_state_sha256':digest(state)})
put(N/'MATHHARNESS_UPDATE.json',{'initial_state_sha256':digest(before),'final_state_sha256':digest(state),'state':state,'updates':updates,'candidate_dispositions':{v:x['decision'] for v,x in res.items()},'scope':'q separate A then B; beta only for valid negative all-matched trial; unmatched censored, no positive promotion from incomplete allocation or training'})
put(N/'AUDIT_RESULTS.json',{'status':'PASS_SCOPED','assertions':sum(checks.values()),'checks':dict(checks),'inputs':{str(x.relative_to(root)):sha(x) for x in [path,p,pr,N/'PROTOCOL.json',Path(__file__),N/'POLICY_BEFORE.json']},'outputs':{f:sha(N/f) for f in ['EXACT_RESULTS.json','ADAPTIVE_RESULTS.json','ALLOCATION_PROFILE.json','ABLATION.json','MATHHARNESS_UPDATE.json']}})
print(json.dumps({'checks':sum(checks.values()),'pilot_admissions':len(adm),'old_parity':counts['old_parity'],'groups':{v:{k:z[k] for k in ['attempts','certified','fallback','accepted','rejected']} for v,z in groups.items()},'training':res,'profile':{v:z['groups'] for v,z in prof.items()},'weights_certified':state['opportunity']['certified'],'beta':state['proposal_beta']},indent=2))
