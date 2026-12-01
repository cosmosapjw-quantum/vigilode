#!/usr/bin/env python3
"""Validate the fixed R2 graph, evidence pointers and weight transition ledger.
Does not establish scientific performance, correctness or release authorization.
"""
from pathlib import Path
import hashlib,json,math,sys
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
assert state==read(R/'POLICY_STATE.json')
assert all(x['a']==x['b']==1 and x['qualified_trials']==0 for x in state['proposal_beta'].values())
assert len(state['consumed_observations'])==1
a=read(N/'PROFILE_ANALYSIS.json');r=read(N/'attempt01/EXECUTION.json')
assert a['registered_cells']==74 and len(a['rows'])==74 and a['actual_attempt_calls']==6216
assert r['status']=='PASS_EXECUTION' and r['inputs_unchanged']
for k,h in r['outputs'].items():assert sha(N/'attempt01'/k)==h
ad=read(N/'UC_SOURCE_ADMISSION.json')
assert ad['development_base']==p['development_base']==g['source']
for x in ad['source_results'].values():assert sha(ROOT/x['path'])==x['sha256']
for x in ad['unchanged_profile_direct_sources']:assert sha(ROOT/x['path'])==x['sha256']
result={'status':'PASS','scope':'Frozen R2 topology, validation denominator, source/evidence identities and N01 exact weight replay only; not scientific requalification','nodes':7,'edges':9,'theory_steps':70,'coding_steps':70,'planned_validation_rows':70,'diagnostic_rows':21,'N01_cells':74,'weight_events':len(events),'actual_weight_observations':1,'beta_updates':0,'next_node':s['next_node'],'source':g['source'],'profile_source':g['profile_evidence_source']}
print(json.dumps(result,indent=2))
