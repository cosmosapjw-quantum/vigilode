#!/usr/bin/env python3
"""N13 independent baseline calibration audit; absent candidate stays unmatched."""
from pathlib import Path
from fractions import Fraction as F
import argparse,json,math,hashlib,struct,collections,time
N=Path(__file__).resolve().parent;root=N.parents[2]
p=argparse.ArgumentParser();p.add_argument('--matrix',required=True);p.add_argument('--input',required=True);p.add_argument('--output',required=True);args=p.parse_args()
matrix=Path(args.matrix);raw=Path(args.input);out=Path(args.output);out.mkdir(parents=True,exist_ok=False)
start=time.monotonic()
def read(p):return json.loads(Path(p).read_text())
def put(p,v):Path(p).write_text(json.dumps(v,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def q(x):return F.from_float(float(x))
def bits(x):return struct.unpack('>Q',struct.pack('>d',x))[0]
def frombits(x):return struct.unpack('>d',struct.pack('>Q',x))[0]
def fl(x):
 a=float(x);return math.nextafter(a,-math.inf) if q(a)>x else a
def fu(x):
 a=float(x);return math.nextafter(a,math.inf) if q(a)<x else a
def box(a,b):return [fl(a),fu(b)]
checks=collections.Counter()
def ck(v,label):
 assert bool(v),label
 checks[label]+=1
m=read(matrix);r=read(raw/'RUN_MANIFEST.json');ck(m['frozen_candidate'] is None,'no frozen candidate');ck(sha(matrix)==r['matrix_sha256'],'matrix identity')
ck(len(m['cases'])==36 and len(m['calibration_runs'])==168,'frozen denominator')
ck(r['status']=='EXECUTED' and r['repair']['invalid_current_records']==84 and r['repair']['actual_executions_including_invalid']==252,'cache repair disposition')
for arm in ('rc2_control','current_native_control'):
 a=r['arms'][arm]
 ck(a['build_exit']==0 and len(a['build_freshness'])==4 and not any(a['build_freshness'].values()),'source-specific nonfresh compilation')
 # Confirm the logged compiler artifact actually originates in that arm.
 records=[json.loads(l) for l in (raw/arm/'build.stdout').read_text().splitlines() if l.startswith('{')]
 for name in ('rodas5p_core','rodas5p_krylov','rodas5p_integrators','frg_n13_native_control'):
  matches=[v for v in records if v.get('reason')=='compiler-artifact' and v['target']['name']==name]
  ck(len(matches)==1 and not matches[0]['fresh'] and matches[0]['manifest_path'].startswith(a['cwd']+'/'),'compiler manifest origin')
ck(r['arms']['rc2_control']['binary_sha256']!=r['arms']['current_native_control']['binary_sha256'],'distinct source-bound test binaries')
ck(r['arms']['rc2_control']['executable']!=r['arms']['current_native_control']['executable'],'separate executable paths')

ck(r['harness_sha256']==sha(root/'crates/rodas5p-integrators/tests/frg_n13_native_control.rs'),'same harness bytes')
# Independent rational exponential enclosure: directly evaluate x/2^k
# with x/2^k<=1 using alternating Taylor 48/49, then square outward on
# a dyadic 384-bit grid; not N11's e^-1 exponentiation algorithm.
D=2**384
def roundbox(a,b):return F((a*D).__floor__(),D),F((b*D).__ceil__(),D)
def expneg(l):
 n=0
 while F(l,2**n)>1:n+=1
 x=F(l,2**n);s=F(1);t=F(1)
 for j in range(1,50):
  t*=x/j;s+=(-1)**j*t
  if j==48:hi=s
 lo=s;ck(0<lo<=hi<=1,'alternating bracket')
 lo,hi=roundbox(lo,hi)
 for _ in range(n):lo,hi=roundbox(lo*lo,hi*hi)
 return lo,hi
exp={l:expneg(l) for l in (1,10,100,1000)}
def ref(v):
 i=v['id'];n=v['dimension'];y=list(map(q,v['initial']));off=list(map(q,v['offset']));A=v['matrix']
 ck(n=={1:1,2:2,3:4,4:8,5:2,6:2,7:4,8:8,9:1,10:2,11:4,12:8}[i],'registry dimension')
 ck(len(y)==len(off)==n and len(A)==8 and all(len(a)==8 for a in A),'registry shape')
 if 5<=i<=8:
  k={5:4,6:16,7:4,8:2}[i];ck(y==[0]*(n-1)+[1] and off==[0]*n,'Jordan initial/offset')
  for j in range(8):
   for z in range(8):ck(q(A[j][z])==(-1 if j==z and j<n else k if z==j+1 and z<n else 0),'Jordan matrix')
  return [(F(k**(n-1-j),math.factorial(n-1-j))*exp[1][0],F(k**(n-1-j),math.factorial(n-1-j))*exp[1][1]) for j in range(n)]
 res=[]
 for j in range(8):
  for z in range(8):ck(q(A[j][z])==(-10**(j%4) if j==z and j<n else 0),'diagonal matrix')
 for j in range(n):
  l=10**(j%4);lo,hi=exp[l]
  if i<=4:
   ck(y[j]==q(1/(j+1)) and off[j]==q(l/(j+2)),'affine registered source')
   b=off[j]/l;vals=[b+(y[j]-b)*e for e in (lo,hi)]
  else:
   ck(y[j]==q(1/(4*(j+1))) and off[j]==0,'quadratic registered source')
   ck(0<=y[j]<l,'positive analytic denominator')
   vals=[y[j]*e/(1-y[j]/l*(1-e)) for e in (lo,hi)]
  res.append((min(vals),max(vals)))
 return res
def error(y,rs):
 e=[(max(F(0),a-q(z),q(z)-b),max(abs(q(z)-a),abs(q(z)-b))) for z,(a,b) in zip(y,rs)]
 return max(x[0] for x in e),max(x[1] for x in e)
def ratio(new,old):
 return None if old[0]<=0 else (new[0]/old[1],new[1]/old[0])
def match(new,old,target,width):
 z=ratio(new,old)
 return z is not None and width<=target/100 and new[1]<=target and old[1]<=target and z[0]>=F(4,5) and z[1]<=F(5,4)
# Negative controls for exact match semantics.
for name,got,expected in [('identical',match((F(1,10),F(1,10)),(F(1,10),F(1,10)),F(1),F(0)),True),('wide interval',match((F(1,10),F(1,5)),(F(1,10),F(1,10)),F(1),F(0)),False),('zero denom',match((F(0),F(1,100)),(F(0),F(1,100)),F(1),F(0)),False),('large uncertainty',match((F(1,10),F(1,10)),(F(1,10),F(1,10)),F(1),F(1,50)),False),('above target',match((F(2),F(2)),(F(2),F(2)),F(1),F(0)),False),('lower edge',match((F(4,5),F(4,5)),(F(1),F(1)),F(1),F(0)),True)]:
 ck(got==expected,'matching discriminator '+name)
n11=root/'research/vigilode_v03/N11';n12=root/'research/vigilode_v03/N12'
pol=read(n11/'POLICY_DECISION.json');ck(pol['status']=='BASELINE_RETAINED' and pol['frozen_candidate'] is None,'N11 decision')
audit=read(n11/'AUDIT_EXECUTION.json')
for f,h in audit['inputs'].items():ck(sha(root/f)==h,'N11 raw audit input')
for f,h in audit['outputs'].items():ck(sha(n11/f)==h,'N11 raw audit output')
old=read(n11/'PILOT_RESULTS.json');oldidx={(v['id'],v['tol']):v for v in old['runs'] if v['policy']==0}
ck(len(oldidx)==36,'N11 baseline denominator')
runs=[];refs={};errs={};rawidx={}
for arm in ('rc2_control','current_native_control'):
 a=r['arms'][arm];ck(a['commit']==(m['rc2'] if arm=='rc2_control' else m['base']),'arm source commit')
 ck(a['inputs_unchanged'] and a['inputs_before']==a['inputs_after'],'arm source identity')
 ck(a['inputs_before']['crates/rodas5p-integrators/tests/frg_n13_native_control.rs']==r['harness_sha256'],'arm harness identity')
 for f,h in a['build_log_hashes'].items():ck(sha(raw/arm/f)==h,'build log identity')
 for c in a['cases']:
  k=(arm,c['id'],c['tol']);ck(k not in rawidx,'unique actual case')
  for x in ('stdout','stderr'):ck(sha(raw/arm/c[x])==c[x+'_sha256'],'raw stdout/stderr identity')
  rr=[json.loads(l.split('N13_CONTROL ',1)[1]) for l in (raw/arm/c['stdout']).read_text().splitlines() if 'N13_CONTROL ' in l]
  v=c['record'];ck((rr==[v]) if v is not None else len(rr)!=1,'manifest record equals raw')
  rawidx[k]=v
  row={'arm':arm,'id':c['id'],'tol':c['tol'],'exit':c['exit'],'status':c['status'],'outcome':None if v is None else v['outcome'],'error_interval':None,'reference':None,'goal_error_signed_interval':None,'work':None,'trace_sha256':None}
  if v and c['exit']==0 and v['outcome']=='completed':
   ck(v['id']==c['id'] and v['tol']==c['tol'] and v['t']==1 and v['failure'] is None,'actual case identity/end')
   ck(v['endpoint_bits']==[bits(z) for z in v['endpoint']],'endpoint bit roundtrip')
   ck(v['attempts']==len(v['trace'])==v['committed']+v['rejected'],'attempt ledger')
   ck(v['work']['accepted_steps']==v['committed'] and v['work']['rejected_steps']==v['rejected'],'native work step accounting')
   t=0.;acc=rej=0;last=[bits(z) for z in v['initial']]
   for z in v['trace']:
    h=frombits(z['h_bits']);e=frombits(z['error_bits'])
    ck(z['t_bits']==bits(t) and h>0 and t+h>t and h<=1-t,'trace grid')
    ck(not z['accepted'] or (math.isfinite(e) and e<=1),'accepted branch')
    if z['accepted']:
     acc+=1;t=1. if h==1-t else t+h;last=z['endpoint_bits']
    else:rej+=1
   ck(t==1 and acc==v['committed'] and rej==v['rejected'] and last==v['endpoint_bits'],'trace commit parity')
   refkey=v['id'];rs=ref(v)
   if refkey in refs:ck(refs[refkey]==rs,'reference same problem')
   refs[refkey]=rs;E=error(v['endpoint'],rs);errs[k]=E;w=max(b-a for a,b in rs)
   row.update(error_interval=box(*E),reference={'component_intervals': [box(*z) for z in rs],'rational_width_upper':fu(w),'exact_width':str(w)},goal_error_signed_interval=box(q(v['endpoint'][0])-rs[0][1],q(v['endpoint'][0])-rs[0][0]),work=v['work'],trace_sha256=hashlib.sha256(json.dumps(v['trace'],sort_keys=True,separators=(',',':')).encode()).hexdigest(),accepted=v['committed'],rejected=v['rejected'],fallback_trace_count=sum(z['fallback'] for z in v['trace']),error_upper_le_input_tolerance=E[1]<=q(c['tol']))
  runs.append(row)
# All keys, including genuinely unrun rows, preserved.
planned={(z['arm'],z['id'],z['tol']) for z in m['calibration_runs']}
ck(set(rawidx)<=planned,'no unregistered runs')
for k in sorted(planned-set(rawidx)):runs.append({'arm':k[0],'id':k[1],'tol':k[2],'status':'not_run','outcome':None,'error_interval':None})
ck(len(runs)==168,'all 168 controls enumerated')
index={(x['arm'],x['id'],x['tol']):x for x in runs}
pairs=[];prior=[]
for i in range(1,13):
 for tol in m['calibration_grid']:
  a=('rc2_control',i,tol);b=('current_native_control',i,tol);u=rawidx.get(a);v=rawidx.get(b)
  ok=a in errs and b in errs
  pair={'id':i,'tol':tol,'both_completed':ok,'endpoint_bit_equal':False,'trace_equal':False,'work_equal':False}
  if ok:
   pair.update(endpoint_bit_equal=u['endpoint_bits']==v['endpoint_bits'],trace_equal=u['trace']==v['trace'],work_equal=u['work']==v['work'])
  pairs.append(pair)
  if (i,tol) in oldidx and b in errs:
   o=oldidx[(i,tol)];prior.append({'id':i,'tol':tol,'endpoint_bit_equal': [bits(z) for z in o['endpoint']]==v['endpoint_bits'],'work_equal':o['work']==v['work']})
case_rows=[]
for x in m['cases']:
 i=x['id'];delta=q(x['target']);row=dict(x)
 width=max((b-a for a,b in refs.get(i,[])),default=F(1))
 candidates=[]
 for tol in m['calibration_grid']: # declared largest-to-smallest order
  a=('rc2_control',i,tol);b=('current_native_control',i,tol)
  if a in errs and b in errs and match(errs[b],errs[a],delta,width):candidates.append(tol)
 # Baseline controls only: deterministic largest allowed tolerance, NOT a selected candidate.
 if candidates:
  tol=candidates[0];a=('rc2_control',i,tol);b=('current_native_control',i,tol);z=ratio(errs[b],errs[a])
  row.update(control_pair={'status':'matched_baseline_control_only','tol':tol,'old_error':box(*errs[a]),'current_error':box(*errs[b]),'ratio':box(*z),'reference_width_upper':fu(width),'accepted_step_ratio':index[b]['accepted']/index[a]['accepted'],'trace_equal':rawidx[a]['trace']==rawidx[b]['trace'],'work_equal':rawidx[a]['work']==rawidx[b]['work']})
 else:row['control_pair']={'status':'unmatched_or_reference_floor','reason':'no jointly passing control calibration'}
 row.update(candidate_status='unmatched',reason='NO_FROZEN_CANDIDATE',candidate_error=None,paired_timing=None,speedup=None)
 case_rows.append(row)
# N08/N09 already executed oracle checks: retain distinct semantics, no new global certification.
contain=[]
for node,key,actual,bound in [('N08','native','goal_exact_or_bracket','global_bound'),('N09','cases','actual_goal_bracket','interval')]:
 f=root/'research/vigilode_v03'/node/'RUNTIME_ORACLE.json';o=read(f)
 for j,v in enumerate(o[key]):
  a=v[actual];b=v[bound];ck(b[0]<=a[0]<=a[1]<=b[1],'archived goal bracket containment')
  contain.append({'node':node,'case':j,'reference':v.get('reference','continuous exact ODE'),'id':v.get('id'),'oracle_report_sha256':sha(f),'reported_bracket':a,'reported_enclosure':b,'status':'historical_scoped_containment_not_new_adaptive_certificate'})
summary={'planned_control_runs':168,'completed_control_runs':len(errs),'control_pairs':len(pairs),'endpoint_bit_equal_pairs':sum(x['endpoint_bit_equal'] for x in pairs),'trace_equal_pairs':sum(x['trace_equal'] for x in pairs),'work_equal_pairs':sum(x['work_equal'] for x in pairs),'n11_control_comparisons':len(prior),'n11_endpoint_bit_equal':sum(x['endpoint_bit_equal'] for x in prior),'n11_work_equal':sum(x['work_equal'] for x in prior),'control_target_matches':sum(x['control_pair']['status']=='matched_baseline_control_only' for x in case_rows),'candidate_matches':0,'candidate_unmatched':36,'new_global_certificates':0,'archived_native_oracle_containment_rows':len(contain),'max_reference_rational_width':max((fu(b-a) for rs in refs.values() for a,b in rs),default=None),'all_control_error_le_input_tolerance':sum(x.get('error_upper_le_input_tolerance',False) for x in runs)}
for arm in ('rc2_control','current_native_control'):
 a=[x for x in runs if x['arm']==arm and x['error_interval'] is not None]
 summary[arm]={'completed':len(a),'attempts':sum(x['accepted']+x['rejected'] for x in a),'accepted':sum(x['accepted'] for x in a),'rejected':sum(x['rejected'] for x in a),'work':{k:sum(x['work'][k] for x in a) for k in a[0]['work']} if a else {},'max_error_over_input_tolerance':max((x['error_interval'][1]/x['tol'] for x in a),default=None)}
put(out/'MATCHED_ERRORS.json',{'status':'BASELINE_CONTROL_ONLY_CANDIDATE_UNMATCHED','summary':summary,'cases':case_rows,'control_runs':runs,'control_pair_parity':pairs,'N11_replay_parity':prior,'scope':'new baseline controls; no selected optimized arm; no global certificate'})
put(out/'ACCURACY_AND_ORDER_EVIDENCE.json',{'reference_method':'alternating Taylor 48/49 at scaled x, outward 384-bit dyadic repeated squaring; represented input exact rational analytic formula; absolute endpoint infinity norm','exp_brackets':{str(k):box(*v) for k,v in exp.items()},'archived_containment':contain,'temporal_order':'NOT_REQUALIFIED; adaptive tolerance calibration not fixed-h order','spatial':'original FAIL retained','scope':'new endpoint analytic reference; archived goal containment cross-check only'})
put(out/'HARNESS_TEST_RESULTS.json',{'status':'PASS','assertions':sum(checks.values()),'checks':dict(checks),'summary':summary,'scope':'baseline-only control; exact interval matching negative controls, actual raw trace, work, analytic references; no timing or allocator rerun'})
put(out/'ANALYSIS_EXECUTION.json',{'exit':0,'seconds':time.monotonic()-start,'inputs':{str(z):sha(z) for z in [matrix,raw/'RUN_MANIFEST.json',Path(__file__)]},'outputs':{z.name:sha(z) for z in out.glob('*.json')}})
print(json.dumps(summary,indent=2),flush=True)
print('assertions',sum(checks.values()),flush=True)
