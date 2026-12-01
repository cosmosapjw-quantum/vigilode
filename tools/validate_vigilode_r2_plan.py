#!/usr/bin/env python3
"""Validate the fixed R2 graph, evidence pointers and weight transition ledger.
Does not establish scientific performance, correctness or release authorization.
"""
from pathlib import Path
import hashlib,json,math,sys,subprocess
ROOT=Path(__file__).resolve().parents[1]; P=ROOT/'docs/ssot/vigilode-r2-20261201'; R=ROOT/'research/vigilode_r2'
def read(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def digest(x):return hashlib.sha256(json.dumps(x,sort_keys=True,separators=(',',':'),ensure_ascii=False).encode()).hexdigest()
g=read(P/'DAG.json');t=read(P/'TOPOLOGY_LOCK.json');s=read(R/'EXECUTION_STATE.json');p=read(ROOT/'R2_SSOT.json')
ids=[f'R2-N{i:02}' for i in range(1,8)]
assert g['node_count']==len(g['nodes'])==7 and [n['id'] for n in g['nodes']]==ids
assert t['node_ids']==ids and t['edges']==sum(len(n['dependencies']) for n in g['nodes'])==9
assert t['sha256']==s['plan_sha256']==sha(P/'DAG.json')
assert [n['id'] for n in s['nodes']]==ids and g['node_order']==s['execution_order']==ids
assert s['next_node']==p['next_node'] and s['canonical_branch']==p['canonical_branch']
assert not g['new_nodes'] and not g['automatic_versions'] and not s['new_nodes'] and not s['automatic_versions']
for i,n in enumerate(g['nodes']):
 assert len(n['theory'])==len(n['coding'])==10 and set(n['dependencies'])<=set(ids[:i])
 assert (P/'nodes'/f"{n['id']}.md").is_file()
assert t['theory_steps']==t['coding_steps']==70
v=read(P/'VALIDATION_LOCK.json')
assert sha(P/'VALIDATION_LOCK.json')==g['validation_lock_sha256']
for f,h in v['sources'].items():assert sha(ROOT/f)==h,f
assert v['qualification_denominator']=={'analytic':36,'mol':24,'general_original':6,'uc_sphere':4,'total':70,'general_fine_diagnostic_not_qualified':21}
assert len(v['analytic_cases'])==36 and len(v['mol_cases'])==24
assert len(v['general_original_cases'])==6 and len(v['uc_sphere_validation'])==4
assert len(v['general_fine_supplement_diagnostic'])==21
assert v['run_limits']['max_unique_calibration_runs']==1470
assert v['run_limits']['max_timed_calls']==9240
for n,row in zip(g['nodes'],s['nodes']):
 if row['execution_state']=='completed':
  c=read(ROOT/row['record']);assert c['node']==n['id'] and c['outcome']==row['outcome']
  assert set(c['output_ports'])==set(n['output_ports'])==set(row['outputs'])
  for k,e in row['outputs'].items():
   assert sha(ROOT/e['path'])==e['sha256']
 if row['execution_state']=='ready':
  assert all(next(z for z in s['nodes'] if z['id']==d)['execution_state']=='completed' for d in n['dependencies'])
# The N01 initial observation is verified against the exact named weight update,
# with no Beta success/failure inferred from diagnostic profiling.
N=R/'R2-N01';state=read(R/'POLICY_INITIAL.json');w=read(N/'MATHHARNESS_WEIGHTS.json')
events=[json.loads(l) for l in (N/'WEIGHT_EVENTS.jsonl').read_text().splitlines()]
assert [e['stage'] for e in events]==[f'{k}{i}' for k in ('R','C') for i in range(1,11)]
for e in events:
 assert e['before_state_sha256']==digest(state) and sha(ROOT/e['evidence'])==e['evidence_sha256']
 if e['disposition']=='OBSERVED':
  assert e['observation_id'] not in state['consumed_observations']
  assert e['observation_id']==w['evidence_id']
  for k,x in w['opportunity'].items():
   assert state['opportunity'][k]==x['before']
   assert abs(sum(x['after'].values())-1)<1e-12
   assert all(math.isclose(x['after'][p],(1-x['rho'])*x['before'][p]+x['rho']*x['observed'][p],rel_tol=1e-12,abs_tol=1e-12) for p in x['after'])
  state['opportunity']={k:x['after'] for k,x in w['opportunity'].items()};state['consumed_observations'].append(e['observation_id'])
 else:assert e['applied_delta'] is None and e['observation_id'] is None
 assert e['after_state_sha256']==digest(state)
assert all(x['a']==x['b']==1 and x['qualified_trials']==0 for x in state['proposal_beta'].values())
assert len(state['consumed_observations'])==1
a=read(N/'PROFILE_ANALYSIS.json');r=read(N/'attempt01/EXECUTION.json')
assert a['registered_cells']==74 and len(a['rows'])==74 and a['actual_attempt_calls']==6216
assert r['status']=='PASS_EXECUTION' and r['inputs_unchanged']
for k,h in r['outputs'].items():assert sha(N/'attempt01'/k)==h
ad=read(N/'UC_SOURCE_ADMISSION.json')
assert ad['development_base']==p['development_base']==g['source']
for x in ad['source_results'].values():assert sha(ROOT/x['path'])==x['sha256']
def historical_sha(commit,path):
 return hashlib.sha256(subprocess.check_output(['git','show',f'{commit}:{path}'],cwd=ROOT)).hexdigest()
for x in ad['unchanged_profile_direct_sources']:
 assert historical_sha(ad['development_base'],x['path'])==x['sha256']
 assert historical_sha(ad['profile_commit'],x['path'])==x['sha256']
event_count=len(events); observation_count=1; beta_count=0
if s['nodes'][1]['execution_state']=='completed':
 N=R/'R2-N02';u=read(N/'MATHHARNESS_UPDATE.json')
 assert state==read(N/'POLICY_BEFORE.json') and digest(state)==u['initial_state_sha256']
 events=[json.loads(l) for l in (N/'WEIGHT_EVENTS.jsonl').read_text().splitlines()]
 assert [e['stage'] for e in events]==[f'{k}{i}' for k in ('R','C') for i in range(1,11)]
 updates={x['stage']:x for x in u['updates']}
 assert len(updates)==len(u['updates'])==3
 for e in events:
  assert e['before_state_sha256']==digest(state) and sha(ROOT/e['evidence'])==e['evidence_sha256']
  if e['stage'] in updates:
   x=updates[e['stage']]
   assert x['before_state_sha256']==digest(state)
   assert e['observation_id']==x['observation_id'] and x['observation_id'] not in state['consumed_observations']
   if x['kind']=='opportunity':
    assert e['disposition']=='OBSERVED' and e['applied_delta']==x['changes']
    for k,vv in x['changes'].items():
     assert state['opportunity'][k]==vv['before']
     assert abs(sum(vv['observed'].values())-1)<1e-12 and abs(sum(vv['after'].values())-1)<1e-12
     assert all(math.isclose(vv['after'][j],(1-vv['rho'])*vv['before'][j]+vv['rho']*vv['observed'][j],rel_tol=1e-12,abs_tol=1e-12) for j in vv['after'])
     state['opportunity'][k]=vv['after']
    observation_count+=1
   else:
    assert x['kind']=='beta' and e['disposition']=='NEGATIVE' and x['success'] is False
    assert e['applied_delta']=={j:x[j] for j in ('arm','before','after','success')}
    b=x['before'];a=x['after']
    assert state['proposal_beta'][x['arm']]==b
    assert a['a']==b['a'] and a['b']==b['b']+1 and a['qualified_trials']==b['qualified_trials']+1
    assert math.isclose(a['mean'],a['a']/(a['a']+a['b']))
    state['proposal_beta'][x['arm']]=a
    beta_count+=1
   state['consumed_observations'].append(x['observation_id'])
   assert x['after_state_sha256']==digest(state)
  else:assert e['applied_delta'] is None and e['observation_id'] is None
  assert e['after_state_sha256']==digest(state)
 assert digest(state)==u['final_state_sha256']
 event_count+=len(events)
 for sub in ('bridge01','green01','final01','core01'):
  ex=read(N/sub/'EXECUTION.json')
  for k,h in ex['outputs'].items():assert sha(N/sub/k)==h
 for x in read(N/'SOURCE_IDENTITIES.json')['actual_uninstrumented_sources']:
  assert historical_sha('3de3c2f5ad67d87bd985844e1409bc24de3a3788',x['path'])==x['sha256']
if s['nodes'][2]['execution_state']=='completed':
 N=R/'R2-N03';u=read(N/'MATHHARNESS_UPDATE.json')
 assert state==read(N/'POLICY_BEFORE.json') and digest(state)==u['initial_state_sha256']
 events=[json.loads(l) for l in (N/'WEIGHT_EVENTS.jsonl').read_text().splitlines()]
 assert [e['stage'] for e in events]==[f'{k}{i}' for k in ('R','C') for i in range(1,11)]
 assert [x for e in events for x in e['observations']]==u['updates']
 assert len(u['updates'])==4
 for e in events:
  assert e['before_state_sha256']==digest(state) and sha(ROOT/e['evidence'])==e['evidence_sha256']
  for x in e['observations']:
   assert x['stage']==e['stage'] and x['before_state_sha256']==digest(state)
   assert x['observation_id'] not in state['consumed_observations']
   if x['kind']=='opportunity':
    assert e['disposition']=='OBSERVED'
    for k,vv in x['changes'].items():
     assert state['opportunity'][k]==vv['before']
     assert abs(sum(vv['observed'].values())-1)<1e-12 and abs(sum(vv['after'].values())-1)<1e-12
     assert all(math.isclose(vv['after'][j],(1-vv['rho'])*vv['before'][j]+vv['rho']*vv['observed'][j],rel_tol=1e-12,abs_tol=1e-12) for j in vv['after'])
     state['opportunity'][k]=vv['after']
    observation_count+=1
   else:
    assert x['kind']=='beta' and e['disposition']=='NEGATIVE' and x['success'] is False
    assert read(N/'ABLATION.json')['variants'][str(x['variant'])]['decision']=='VALID_NEGATIVE_TRAINING'
    b=x['before'];a=x['after']
    assert state['proposal_beta'][x['arm']]==b
    assert a['a']==b['a'] and a['b']==b['b']+1 and a['qualified_trials']==b['qualified_trials']+1
    assert math.isclose(a['mean'],a['a']/(a['a']+a['b']))
    state['proposal_beta'][x['arm']]=a
    beta_count+=1
   state['consumed_observations'].append(x['observation_id'])
   assert x['after_state_sha256']==digest(state)
  if not e['observations']:assert e['disposition']=='NO_NEW_WEIGHT_EVIDENCE'
  assert e['after_state_sha256']==digest(state)
 assert digest(state)==u['final_state_sha256']
 event_count+=len(events)
 for sub in ('red01','green01','profile01','final01','core01'):
  ex=read(N/sub/'EXECUTION.json');assert ex['status']=='PASS_EXECUTION' and ex['inputs_unchanged']
  for k,h in ex['outputs'].items():assert sha(N/sub/k)==h
 for x in read(N/'SOURCE_IDENTITIES.json')['actual_uninstrumented_sources']:
  assert sha(ROOT/x['path'])==x['sha256']
if s['nodes'][3]['execution_state']=='completed':
 N=R/'R2-N04';u=read(N/'MATHHARNESS_UPDATE.json')
 assert state==read(N/'POLICY_BEFORE.json')==u['state']
 assert u['initial_state_sha256']==u['final_state_sha256']==digest(state)
 assert u['updates']==[] and u['opportunity_updates']==u['proposal_beta_updates']==0
 events=[json.loads(l) for l in (N/'WEIGHT_EVENTS.jsonl').read_text().splitlines()]
 assert [e['stage'] for e in events]==[f'{k}{i}' for k in ('R','C') for i in range(1,11)]
 for e in events:
  assert sha(ROOT/e['evidence'])==e['evidence_sha256']
  assert e['before_state_sha256']==e['after_state_sha256']==digest(state)
  assert e['disposition']=='NO_NEW_WEIGHT_EVIDENCE' and not e['observations']
 event_count+=len(events)
 assert read(N/'LOW_DEPTH_DECISION.json')['native_candidates']==0
 assert read(N/'LOW_DEPTH_DECISION.json')['frozen_candidate'] is None
 ex=read(N/'exact01/EXECUTION.json');assert ex['status']=='PASS_EXECUTION' and ex['inputs_unchanged']
 for k,h in ex['outputs'].items():assert sha(ROOT/k)==h
 for x in read(N/'INPUT_LOCK.json')['files']:
  assert historical_sha(ex['base_commit'],x['path'])==x['sha256']
 for x in read(N/'TABLE_RESULTS.json')['rows']:assert sha(ROOT/x['artifact'])==x['sha256']
 assert read(N/'TABLE_RESULTS.json')['count']==8 and read(N/'AUDIT_RESULTS.json')['assertions']==151
if s['nodes'][4]['execution_state']=='completed':
 N=R/'R2-N05';u=read(N/'MATHHARNESS_UPDATE.json')
 assert state==read(N/'POLICY_BEFORE.json') and digest(state)==u['initial_state_sha256']
 events=[json.loads(l) for l in (N/'WEIGHT_EVENTS.jsonl').read_text().splitlines()]
 assert [e['stage'] for e in events]==[f'{k}{i}' for k in ('R','C') for i in range(1,11)]
 assert [x for e in events for x in e['observations']]==u['updates'] and len(u['updates'])==1
 tr=read(N/'TRAINING_RESULTS.json')
 assert tr['actual_timed_calls']==60 and tr['allocation_calls']==12 and len(tr['cases'])==4
 assert all(tr['summary'][k]['matched']==4 for k in ('2_0','2_1','0_1'))
 assert tr['selected_training_candidate']=='sparse-old' and tr['summary']['2_0']['lower95']>=1.15
 assert not tr['allocation_refinement_no_regress'] and tr['summary']['0_1']['lower95']<1.15
 for e in events:
  assert e['before_state_sha256']==digest(state) and sha(ROOT/e['evidence'])==e['evidence_sha256']
  for x in e['observations']:
   assert x['stage']==e['stage']=='C8' and x['kind']=='beta' and x['arm']=='MOL_structured'
   assert e['disposition']=='NEGATIVE' and x['success'] is False and x['decision']=='VALID_NEGATIVE_TRAINING'
   assert x['before_state_sha256']==digest(state) and x['observation_id'] not in state['consumed_observations']
   b=x['before'];a=x['after']
   assert state['proposal_beta'][x['arm']]==b and a['a']==b['a'] and a['b']==b['b']+1 and a['qualified_trials']==b['qualified_trials']+1
   assert math.isclose(a['mean'],a['a']/(a['a']+a['b']))
   state['proposal_beta'][x['arm']]=a;state['consumed_observations'].append(x['observation_id']);beta_count+=1
   assert x['after_state_sha256']==digest(state)
  if not e['observations']:assert e['disposition']=='NO_NEW_WEIGHT_EVIDENCE'
  assert e['after_state_sha256']==digest(state)
 assert digest(state)==u['final_state_sha256'] and state==u['state'] and u['opportunity_updates']==0
 event_count+=len(events)
 for sub in ('red01','green01','final01','reference01','lu01'):
  ex=read(N/sub/'EXECUTION.json');assert ex['status']=='PASS_EXECUTION' and ex['inputs_unchanged']
  for k,h in ex['outputs'].items():assert sha((ROOT/k) if sub in ('reference01','lu01') else (N/sub/k))==h
 lock=read(N/'INPUT_LOCK.json')
 for x in lock['files']:assert historical_sha(lock['base'],x['path'])==x['sha256']
 for x in read(N/'SOURCE_IDENTITIES.json')['actual_uninstrumented_sources']:assert sha(ROOT/x['path'])==x['sha256']
 sp=read(N/'SPATIAL_DISPOSITION.json')
 assert sp['identity_checks']==len(sp['identities'])==14 and not sp['stencil_changed'] and not sp['original_ladder_rerun']
 assert sha(ROOT/sp['source'])==sp['source_sha256']
 for x in sp['identities']:assert sha(ROOT/x['path'])==x['sha256']
 assert read(N/'AUDIT_RESULTS.json')['assertions']==7831 and read(N/'COLOR_EXACT.json')['checks']==50070
 assert read(N/'STRUCTURED_CANDIDATE.json')['training_sha256']==sha(N/'TRAINING_RESULTS.json')
if s['nodes'][5]['execution_state']=='completed':
 N=R/'R2-N06';u=read(N/'MATHHARNESS_UPDATE.json');q=read(N/'QUALIFICATION.json')
 assert state==read(N/'POLICY_BEFORE.json')==u['state']
 assert u['initial_state_sha256']==u['final_state_sha256']==digest(state)
 assert u['updates']==[] and u['opportunity_updates']==u['proposal_beta_updates']==0
 assert u['disposition']=='CENSORED_INCOMPLETE_FROZEN_COHORT'
 events=[json.loads(l) for l in (N/'WEIGHT_EVENTS.jsonl').read_text().splitlines()]
 assert [e['stage'] for e in events]==[f'{k}{i}' for k in ('R','C') for i in range(1,11)]
 for e in events:
  assert sha(ROOT/e['evidence'])==e['evidence_sha256']
  assert e['before_state_sha256']==e['after_state_sha256']==digest(state)
  assert e['disposition']==('CENSORED' if e['stage']=='C8' else 'NO_NEW_WEIGHT_EVIDENCE') and not e['observations']
  if e['stage']=='C7':assert e['execution_status']=='NOT_RUN_NO_MATCHED_ROWS'
 event_count+=len(events)
 f=read(N/'FROZEN_SCOPE.json');lock=read(N/'INPUT_LOCK.json')
 assert sha(N/'FROZEN_SCOPE.json')==lock['scope_sha256']==q['frozen_scope_sha256']
 assert sha(N/'PROTOCOL.json')==lock['protocol_sha256']==q['protocol_sha256']==f['protocol_sha256']
 assert f['validation_lock_sha256']==sha(P/'VALIDATION_LOCK.json')
 assert q['denominator']==70 and q['qualified_rows']==0 and len(q['qualification_rows'])==70 and len(q['diagnostic_rows'])==21
 assert q['disposition_counts']=={'NO_FROZEN_CANDIDATE':66,'UNMATCHED_OR_INCOMPLETE_COMPARISON':4}
 rows={x['id']:x for x in q['qualification_rows']+q['diagnostic_rows']}
 assert len(rows)==91
 for x in f['rows']:
  y=rows[x['id']];assert y['cohort']==x['cohort'] and y['locked']==x['locked']
  if x['cohort']!='uc_sphere':assert y==x
  else:assert y['allocation_gate']=='FAIL_WARM_FACTOR_COUNTEREXAMPLE' and not y['qualification']
 assert sum(x['cohort']=='uc_sphere' for x in f['rows'])==4
 assert q['status']=='NO_ELIGIBLE_RELEASE_CANDIDATE' and q['g0']['allocation']=='FAIL_ACTUAL_WARM_FACTOR'
 e=read(N/'campaign01/RESULTS.json');assert q['campaign_sha256']==sha(N/'campaign01/RESULTS.json')
 assert e['status']=='CAMPAIGN_FINISHED' and e['calibration_invocations']==12 and e['total_invocations']==28 and len(e['records'])==28
 assert e['timed_invocations']==e['warmup_invocations']==0 and not e['reference_summary']
 assert all(x['matched']==x['timed_complete']==0 and x['denominator']==4 for x in e['summary'].values())
 for x in e['records']:
  assert sha(N/'campaign01'/x['stdout'])==x['stdout_sha256'] and sha(N/'campaign01'/x['stderr'])==x['stderr_sha256']
 assert sum(x['kind']=='reference' and x['exit']==1 for x in e['records'])==6
 d=read(N/'REFERENCE_REFUSAL_DIAGNOSTICS.json')
 assert d['status']=='ORIGINAL_REFUSAL_RETAINED' and d['no_new_integration'] and len(d['rows'])==2
 assert q['reference_diagnostics_sha256']==sha(N/'REFERENCE_REFUSAL_DIAGNOSTICS.json')
 for x in d['rows']:assert sha(N/'campaign01'/f"source_candidate_{x['nt']}.stdout")==x['source_sha256']
 a=read(N/'INDEPENDENT_AUDIT.json');assert a['status']=='PASS_SCOPED_AUDIT' and a['assertions']==2678 and a['native_tests']=={'rc2':5,'current':71}
 assert len(a['warm_factor_counterexamples'])==6 and all(x['allocation']['alloc']>0 for x in a['warm_factor_counterexamples'])
 for role in ('rc2','current'):
  sub=N/f'build_{role}';b=read(sub/'EXECUTION.json')
  assert b['status']=='PASS_EXECUTION' and b['inputs_unchanged'] and len(b['fresh_native_artifacts'])==4
  assert all(x['fresh'] is False for x in b['fresh_native_artifacts'])
  for k,h in b['outputs'].items():assert sha(sub/k)==h
  assert sha(N/'ARM_SOURCES'/f'{role}_sphere_runner.rs.txt')==a['builds'][role]['source_sha256']
  assert sha(N/'ARM_SOURCES'/f'{role}_uc_sphere_problems.rs.txt')==a['builds'][role]['fixture_sha256']
  assert b['binary_sha256']==a['builds'][role]['binary_sha256']
 for x in lock['files']:assert historical_sha(lock['base'],x['path'])==x['sha256']
 aa=read(N/'RC2_ARCHIVE_CHECK.json');assert len(aa['checked_files'])==11 and all(x['byte_equal'] for x in aa['checked_files'])
 assert read(N/'SUPPORT_SCOPE.json')['qualified_new_scopes']==[]
if s['nodes'][6]['execution_state']=='completed':
 N=R/'R2-N07';q=read(N/'DAG_CLOSEOUT.json');d=read(N/'RELEASE_DECISION.json')
 u=read(N/'MATHHARNESS_DISPOSITION.json');c=read(N/'RELEASE_CANDIDATE.json')
 e=read(N/'PACKAGE_EXECUTION_SUMMARY.json');raw=read(N/'offline01/EXECUTION.json')
 assert s['next_node'] is None and not s['ready_nodes'] and q['completed_count']==7
 assert q['new_nodes']==0 and all(x['execution_state']=='completed' for x in s['nodes'])
 assert p['effective_policy']==s['effective_policy']==str((N/'POLICY_CORRECTION.md').relative_to(ROOT))
 assert d['publication']=='NOT_AUTHORIZED_NOT_PERFORMED' and d['owner_approval_required']
 assert d['policy_sha256']==sha(N/'POLICY_CORRECTION.md') and d['candidate_sha256']==sha(N/'RELEASE_CANDIDATE.json')
 assert not c['allocation_free_required'] and not c['default_routing_changed']
 assert c['offline_execution_sha256']==sha(N/'PACKAGE_EXECUTION_SUMMARY.json')
 assert e['actual_execution_sha256']==sha(N/'offline01/EXECUTION.json')
 assert u['initial_state_sha256']==u['final_state_sha256']==digest(state) and u['historical_events']==event_count==120
 assert u['new_observation_updates']==u['new_beta_updates']==0 and state==read(N/'POLICY_BEFORE.json')
 assert raw['profile']=='release' and e['registered_binaries']==31
 assert e['passed_binaries']==sum(t['status']=='PASS' for t in raw['tests'])
 assert e['status']==raw['status'] and d['remaining_nonpassing_tests']==e['nonpassing_or_unrun']
 assert read(N/'BUILD_1.json')['archive_sha256']==read(N/'BUILD_2.json')['archive_sha256']==c['archive_sha256']
 assert read(N/'INTEGRITY_RESULTS.json')['restored']
 if d['decision']=='SCOPED_PREVIEW_TESTED_AWAIT_OWNER_APPROVAL':
  assert e['scope_relevant_passed'] and e['passed_binaries']==31 and not e['nonpassing_or_unrun']
  assert len(e['sphere_rows'])==4 and raw['status']=='PASS_SCOPED'
assert state==read(R/'POLICY_STATE.json')
result={'status':'PASS','scope':'Frozen R2 topology, validation denominator, source/evidence identities and completed-node exact weight replay only; not scientific requalification','nodes':7,'edges':9,'theory_steps':70,'coding_steps':70,'planned_validation_rows':70,'diagnostic_rows':21,'N01_cells':74,'weight_events':event_count,'actual_weight_observations':observation_count,'beta_updates':beta_count,'next_node':s['next_node'],'source':g['source'],'profile_source':g['profile_evidence_source']}
print(json.dumps(result,indent=2))
