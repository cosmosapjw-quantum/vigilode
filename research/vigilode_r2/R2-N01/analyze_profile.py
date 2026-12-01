"""R2-N01: exact count audit and observed-cost priorities, never performance reward."""
from pathlib import Path
from collections import Counter,defaultdict
import hashlib,json,math,statistics as S,sys,random,zipfile
N=Path(__file__).resolve().parent
def rd(p):return json.loads(Path(p).read_text())
def put(p,v):Path(p).write_text(json.dumps(v,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
protocol=rd(N/'PROFILE_PROTOCOL.json'); phases=protocol['phases']; assert len(phases)==10
exe=rd(N/'attempt01/EXECUTION.json')
assert exe['status']=='PASS_EXECUTION' and exe['inputs_unchanged'] and exe['build']['exit']==exe['test']['exit']==0
for p,h in exe['outputs'].items():assert sha(N/'attempt01'/p)==h,p
assert sha(N/'instrumented_source.rs.txt')==exe['inputs_after']['crates/rodas5p-integrators/src/frg_inner_budget.rs']
assert sha(N/'profile_test.rs.txt')==exe['inputs_after']['crates/rodas5p-integrators/tests/r2_attempt_profile.rs']
raw=(N/'attempt01/profile.stdout').read_text().splitlines()
rows=[json.loads(x.split('R2_PROFILE ',1)[1]) for x in raw if 'R2_PROFILE ' in x]
cal=[json.loads(x.split('R2_CAL ',1)[1]) for x in raw if 'R2_CAL ' in x]
assert len(cal)==1 and cal[0][0][0]>=1 and cal[0][0][2]>=1 and cal[0][0][3]>=123
key=lambda r:(r['id'],r['h'],r['tol'],r['policy'],r['fault'])
expected={(i,h,t,p,'None') for i in range(1,13) for h,t in ((.01,1e-4),(1.,1e-8)) for p in range(3)}|{(1,.01,1e-4,2,f) for f in ('Retryable','Fatal')}
assert len(rows)==len(expected)==74 and {key(r) for r in rows}==expected
def normalized(v):
 total=sum(v)
 return [x/total for x in v] if total>0 else None
def meanvec(v):
 assert v
 return [S.mean(x) for x in zip(*v)]
def family(i):return 'affine_diagonal' if i<=4 else 'nonnormal_affine' if i<=8 else 'quadratic'
by=defaultdict(list);summary=[];time_excluded=[];nchecks=0
for r in rows:
 assert r['alloc_reps']==20 and r['timing_reps']==30 and len(r['timing'])==len(r['disabled_elapsed_ns'])==30
 assert len(r['counts'])==10 and all(len(x)==4 and all(isinstance(q,int) and q>=0 for q in x) for x in r['counts'])
 rec=r['sample']['receipt'];err=r['sample']['error_kind']
 status=rec['status'] if rec else err
 group='certified' if status in ('CertifiedForward','CertifiedSigned') else 'native' if status=='Native' else 'fallback' if isinstance(status,dict) else 'fault'
 # actual complete results; no claim that an equal reported receipt checks all internal state.
 if group=='certified':
  assert rec['guard']==('PreservedAccept' if rec['accepted'] else 'PreservedReject')
  assert all(0<=a<=b for a,b in zip(rec['residuals'],rec['caps']))
  assert all(0<=a<=b for a,b in zip(rec['actual_majorants'],rec['budget']))
  assert all(0<=a<=b for a,b in zip(rec['cap_majorants'],rec['budget']))
  assert r['sample']['budget_work']['native_attempts']==0
 if group=='fallback':assert r['sample']['budget_work']['native_attempts']==1 and r['sample']['budget_work']['fallback_attempts']==1
 if group=='native':assert r['policy']==0 and r['sample']['budget_work']['native_attempts']==1
 if group=='fault':assert r['sample']['work']['rhs_calls']==1 and err==('linear' if r['fault']=='Retryable' else 'fatal')
 # All allocation requests/deallocations were measured in calling thread only;
 # no ownership inferred by subtracting phase counts. Include returned error drop.
 A=[sum(c[:2]) for c in r['counts']]; B=[c[3] for c in r['counts']]
 assert all(sum(ns)>0 and len(ns)==10 and all(t>=0 for t in ns) and elapsed>0 for ns,elapsed in r['timing'])
 assert all(t>0 for t in r['disabled_elapsed_ns'])
 over=S.median(el for ns,el in r['timing'])/S.median(r['disabled_elapsed_ns'])
 # phase clock begins before wall timer and finishes after it. Preserve boundary delta explicitly.
 drift=[sum(ns)-el for ns,el in r['timing']]
 t_share=normalized([S.median(x[i] for x in [normalized(ns) for ns,el in r['timing']]) for i in range(10)])
 b_share=normalized(B)
 # Excess overhead is censoring of timing for priority computation, not candidate failure.
 good=over<=1.2
 if not good:time_excluded.append({'key':key(r),'overhead_ratio':over})
 use=[v for v in [t_share if good else None,b_share] if v is not None]
 v=meanvec(use) if use else None
 row={'key':key(r),'group':group,'family':family(r['id']),'status':status,'accepted':rec['accepted'] if rec else None,
      'alloc_per_call':[x/20 for x in A],'realloc_per_call':[c[1]/20 for c in r['counts']],
      'dealloc_per_call':[c[2]/20 for c in r['counts']],'requested_bytes_per_call':[x/20 for x in B],
      'phase_ns_median':[S.median(ns[i] for ns,el in r['timing']) for i in range(10)],
      'phase_time_share':t_share,'byte_share':b_share,'profile_overhead_ratio':over,'timing_used_for_priority':good,
      'timing_boundary_ns_delta_range':[min(drift),max(drift)],'opportunity_observation':v,
      'disabled_wall_ns_median':S.median(r['disabled_elapsed_ns']),
      'profile_wall_ns_median':S.median(el for ns,el in r['timing'])}
 summary.append(row)
 if v is not None:by[(group,row['family'])].append(v)
 nchecks+=1
initial={p:0.1 for p in phases};weights={}
for group in sorted({g for g,f in by}):
 fam={f:meanvec(v) for (g,f),v in by.items() if g==group}
 obs=normalized(meanvec(list(fam.values())))
 new=[.5*initial[p]+.5*v for p,v in zip(phases,obs)]
 assert abs(sum(new)-1)<1e-12
 weights[group]={'family_cell_counts':{f:len(by[(group,f)]) for f in fam},'observed':dict(zip(phases,obs)),
                  'before':initial.copy(),'after':dict(zip(phases,new)),'rho':.5}
gstats={}
for g in sorted({x['group'] for x in summary}):
 rs=[x for x in summary if x['group']==g]
 gstats[g]={'cells':len(rs),'family_counts':dict(Counter(x['family'] for x in rs)),
  'alloc_per_call_min_max':[min(sum(x['alloc_per_call']) for x in rs),max(sum(x['alloc_per_call']) for x in rs)],
  'phase_requests_total':{p:sum(x['alloc_per_call'][i]*20 for x in rs) for i,p in enumerate(phases)},
  'phase_bytes_total':{p:sum(x['requested_bytes_per_call'][i]*20 for x in rs) for i,p in enumerate(phases)},
  'median_normalized_time_diagnostic':dict(zip(phases,normalized([S.median(x['phase_time_share'][i] for x in rs) for i in range(10)]))),
  'median_overhead_ratio':S.median(x['profile_overhead_ratio'] for x in rs),
  'timing_priority_exclusions':sum(not x['timing_used_for_priority'] for x in rs),
  'median_combined_pred_actual_time_share':S.median(x['phase_time_share'][2]+x['phase_time_share'][5] for x in rs),
  'min_max_combined_pred_actual_time_share':[min(x['phase_time_share'][2]+x['phase_time_share'][5] for x in rs),max(x['phase_time_share'][2]+x['phase_time_share'][5] for x in rs)]}
# Amdahl bounds: phase share is a diagnostic only under frozen work. Use equal cells
# rather than claiming it is a full integration benchmark.
cert=[x for x in summary if x['group']=='certified']; assert len(cert)==20
phase_targets=[sum(x['alloc_per_call'])-x['alloc_per_call'][1]-x['alloc_per_call'][7] for x in cert]
assert all(v==0 for v in phase_targets)
assert all(x['alloc_per_call'][7]==1 for x in cert)
assert all(x['alloc_per_call'][1]>0 for x in cert)
assert all(x['alloc_per_call'][4]==0 for x in cert)
from fractions import Fraction as F
min_share=F(1)-F(20,23);assert min_share==F(3,23)
lock=rd(N/'INPUT_LOCK.json')
H=Path(lock['mathharness_source']); Z=Path(lock['mathharness_archive'])
assert sha(Z)==lock['mathharness_sha256']
with zipfile.ZipFile(Z) as z:
 manifest=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for f,h in manifest['files'].items():assert (H/f).resolve().is_relative_to(H.resolve()) and sha(H/f)==h
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT,ProposalBandit
arms=['owned_workspace','structured_current_target','cheap_screen_suffix','low_depth_W_peer','MOL_structured','spatial_stencil']
bandit=ProposalBandit(arms)
priors={k:{'a':v[0],'b':v[1],'mean':v[0]/sum(v),'qualified_trials':0} for k,v in bandit.ab.items()}
assert all(v['a']==v['b']==1 for v in priors.values())
# Real MathHarness UCT covers six legal storage mutations. Credit is exclusively
# coverage; not Beta speedup successes. N02 compiles at most two strategies.
keys=[('owned_workspace','reuse_flat_rows'),('owned_workspace','fixed_capacity_target'),('owned_workspace','witness_buffer'),
      ('guard','caller_owned_scale'),('proof','shared_predictor_actual_affine_gain'),('fallback','native_workspace_boundary')]
tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==p}) if len(p)<2 else [])
rng=random.Random(20261201);seen=set();trace=[]
for t in range(96):
 k=tuple(tree.propose(rng));assert k in keys
 fresh=k not in seen;seen.add(k);tree.backup(k,float(fresh));trace.append({'proposal':k,'coverage_reward':int(fresh)})
 if len(seen)==len(keys):break
assert seen==set(keys)
q=weights['certified']['after']
rank=[{'mutation':k,'opportunity_score':q[{'reuse_flat_rows':'target_witness_context','fixed_capacity_target':'target_witness_context','witness_buffer':'target_witness_context','caller_owned_scale':'guard','shared_predictor_actual_affine_gain':'actual_enclosure','native_workspace_boundary':'native_or_fallback'}[k[1]]],'state':'proposal_only'} for k in sorted(seen)]
rank.sort(key=lambda x:(-x['opportunity_score'],x['mutation']))
policy={'schema':'vigilode.r2.mathharness-policy.v1','source':'authenticated original MathHarness 3.1.0 ProposalBandit/UCT, project-local opportunity overlay','archive_sha256':sha(Z),
        'phase_order':phases,'evidence_id':exe['outputs']['profile.stdout'],'opportunity':weights,'proposal_beta':priors,'proposal_beta_updates':0,
        'coverage_search':{'seed':20261201,'unique':len(seen),'proposals':len(trace),'trace':trace,'ranking':rank,'scope':'design-only coverage reward; not solver fitness or proof credit'},
        'decisions':{'N02':'target/witness/context ownership first; also caller-owned guard scale. At most two strategies under exact current-target semantics.',
                     'N03':'predictor/actual enclosure cost requires algorithmic shared proof work or conservative screen; target allocation fix alone unlikely sufficient.',
                     'fallback':'native/fallback allocation dominates in separate fallback population; no assumption that native work has certified status.'}}
put(N/'PROFILE_ANALYSIS.json',{'status':'PASS_SCOPED_PROFILE','protocol_sha256':sha(N/'PROFILE_PROTOCOL.json'),'source_commit':exe['source_commit'],'raw_sha256':exe['outputs']['profile.stdout'],
 'registered_cells':74,'actual_attempt_calls':74*(3+1+20+30+30),'receipt_work_equality_assertions_in_test':74*(20+30+30),'independent_cell_ledger_checks':nchecks,
 'groups':gstats,'timing_exclusions':time_excluded,'rows':summary,
 'calibration':cal[0],'ideal_amdahl_required_fraction':'3/23','nonclaims':'No candidate performance comparison or independent full-stage replay. Calling-thread allocation only; phase clocks include edge overhead and diagnostic instrumentation. End-to-end control timings not matched accuracy. Distinct fixed initial conditions only.'})
put(N/'MATHHARNESS_WEIGHTS.json',policy)
print(json.dumps({'groups':gstats,'opportunity_certified':weights['certified']['after'],'opportunity_fallback':weights['fallback']['after'],'timing_excluded':time_excluded,'proposals':rank,'actual_calls':74*84,'receipt_checks':74*80},indent=2))
