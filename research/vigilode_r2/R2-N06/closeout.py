"""Terminal disposition only after actual campaign and independent audit finish."""
from pathlib import Path
import json,hashlib,copy,subprocess as S,datetime,collections
N=Path(__file__).resolve().parent;ROOT=N.parents[2];R=N.parent;P=ROOT/'docs/ssot/vigilode-r2-20261201';O=N/'campaign01'
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def digest(v):return hashlib.sha256(json.dumps(v,sort_keys=True,separators=(',',':'),ensure_ascii=False).encode()).hexdigest()
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
def rel(p):return str(Path(p).relative_to(ROOT))
f=rd(N/'FROZEN_SCOPE.json');pr=rd(N/'PROTOCOL.json');e=rd(O/'RESULTS.json');a=rd(N/'INDEPENDENT_AUDIT.json')
assert e['status']=='CAMPAIGN_FINISHED' and a['status']=='PASS_SCOPED_AUDIT'
assert e['calibration_invocations']==12 and a['calibration_cases']==12 and len(a['warm_factor_counterexamples'])==6
assert f['scope']=='uc_sphere' and sha(N/'FROZEN_SCOPE.json')==rd(N/'INPUT_LOCK.json')['scope_sha256']
assert all(v['allocation']['alloc']>0 for v in a['warm_factor_counterexamples'])
d=rd(N/'REFERENCE_REFUSAL_DIAGNOSTICS.json');assert d['status']=='ORIGINAL_REFUSAL_RETAINED' and d['no_new_integration']
assert not e['reference_summary'] and sum(r['kind']=='reference' and r['exit']==1 for r in e['records'])==6
assert e['timed_invocations']==e['warmup_invocations']==0
# The candidate has a confirmed negative mandatory allocation condition.
rows=copy.deepcopy(f['rows']);actual={(x['nt'],x['np'],x['target']):x for x in e['rows']}
for row in rows:
 if row['cohort']!='uc_sphere':continue
 q=row['locked'];r=actual[q['nt'],q['np'],q['target']]
 matched_all=all(v['matched'] for v in r['comparisons'].values())
 timed_all=all(v.get('timing_status')=='COMPLETE' for v in r['comparisons'].values())
 row.update(status='NOT_QUALIFIED_ALLOCATION' if matched_all and timed_all else 'UNMATCHED_OR_INCOMPLETE_COMPARISON',
  reason='warm numeric factor has positive allocation; full scope never promoted',actual=r,allocation_gate='FAIL_WARM_FACTOR_COUNTEREXAMPLE',
  matched_all_comparators=matched_all,timed_all_comparators=timed_all,qualification=False)
assert len(rows)==91
qual=[x for x in rows if x['cohort']!='general_fine_diagnostic'];diag=[x for x in rows if x['cohort']=='general_fine_diagnostic']
assert len(qual)==70 and len(diag)==21
counts=collections.Counter(x['status']for x in qual)
orig=rd(ROOT/'research/vigilode_v03/N12/G0_STATUS.json')
g0={'status':'NOT_REQUALIFIED','production':'HOLD','targets':orig['targets'],'original_spatial_gate':'FAIL_RETAINED','historical_min_orders':orig['historical_min_orders'],
 'allocation':'FAIL_ACTUAL_WARM_FACTOR','same_error_speedup':'NOT_QUALIFIED' if not all(s['timed_complete']==4 for s in e['summary'].values()) else 'MEASURED_BUT_NOT_RELEASE_ELIGIBLE',
 'temporal_order':'NOT_REQUALIFIED_NO_NEW_FIXED_H_LADDER','depth':'structural native eight sequential stages; no new measured distribution, p95=6 target not established',
 'candidate_fallback_fraction':0.0 if all(r['arms']['candidate'].get('counters',{}).get('fallback_steps')==0 for r in e['rows']) else None,
 'accepted_step_ratio':'per-returned-comparator calibration only, not promotion unless matched'}
put(N/'QUALIFICATION.json',{'status':'NO_ELIGIBLE_RELEASE_CANDIDATE','candidate':'sparse-old','scope':'uc_sphere','frozen_scope_sha256':sha(N/'FROZEN_SCOPE.json'),
 'protocol_sha256':sha(N/'PROTOCOL.json'),'campaign_sha256':sha(O/'RESULTS.json'),'denominator':70,'qualified_rows':0,'disposition_counts':dict(counts),
 'qualification_rows':qual,'diagnostic_rows':diag,'summary':e['summary'],'g0':g0,'native_tests':a['native_tests'],'actual_invocations':e['total_invocations'],
 'calibration_invocations':e['calibration_invocations'],'timed_invocations':e['timed_invocations'],'warmup_invocations':e['warmup_invocations'],
 'reference_status':'ALL_SIX_REFUSED_BEFORE_INTEGRATION','reference_diagnostics_sha256':sha(N/'REFERENCE_REFUSAL_DIAGNOSTICS.json'),
 'scope_limits':'No posthoc row deletion, no matching by same input tolerance alone, no performance inference from timeout, no new continuum support'})
put(N/'SUPPORT_SCOPE.json',{'status':'NO_RELEASE_ADMISSION','qualified_new_scopes':[],'candidate':'sparse-old','candidate_disposition':'REJECT_RELEASE_MANDATORY_WARM_ALLOCATION',
 'current_research_scope':'UC-S1 semidiscrete sphere endpoint diagnostics; exact source and actual callbacks, no new release qualification',
 'existing_rc2':'PRESERVE_EXACT_TAG_AND_PACKAGE','uc_p3':'PINNED_SCOPED_CONTRACTS_PASS_RETAIN_EXPLICIT_API_ONLY_IMPLEMENTED_UNQUALIFIED',
 'uncertainty':'Independent endpoint and empirical proxy unavailable: six pre-integration source-check refusals, cancellation diagnosis retained, no new global error bound. Timeout or SIGKILL remains resource-inconclusive, not numerical failure.',
 'G0':'NOT_REQUALIFIED','production':'HOLD','next_node':'R2-N07','next_action':'NO_RELEASE decision and preserve research snapshot/RC2; no new solver or tuning, no release/tag/main/crates.io publication',
 'qualification_sha256':sha(N/'QUALIFICATION.json')})
before=rd(N/'POLICY_BEFORE.json');state=rd(R/'POLICY_STATE.json');assert before==state
h=digest(state)
# If full matched timing exists, its negative allocation is an eligible terminal
# trial; otherwise no positive/negative performance posterior inferred.
full=all(s['timed_complete']==4 for s in e['summary'].values())
assert not full,'If full timing actually completed, review terminal Beta separately; do not silently censor.'
put(N/'MATHHARNESS_UPDATE.json',{'initial_state_sha256':h,'final_state_sha256':h,'state':state,'updates':[],'opportunity_updates':0,'proposal_beta_updates':0,
 'disposition':'CENSORED_INCOMPLETE_FROZEN_COHORT','scope':'terminal evidence only: mandatory allocation FAIL separate from no complete same-error scope timing; no new q/Beta, no heldout retuning',
 'selection':rd(N/'FIXED_SELECTION.json'),'qualification_sha256':sha(N/'QUALIFICATION.json')})
events=[]
steps=[
('R1','INPUT_LOCK.json','Consume N02–N05 terminal decisions and exact source','EXECUTED'),
('R2','RC2_ARCHIVE_CHECK.json','Authenticate RC2 release archive and exact tag source','EXECUTED'),
('R3','THEORY_AND_METHOD.md','Fixed norm and ratio argument, separate empirical reference proxy','EXECUTED'),
('R4','FIXED_SELECTION.json','One legal candidate, actual singleton UCT, no new search','EXECUTED'),
('R5','FROZEN_SCOPE.json','Freeze complete 70+21 population and scope before data','EXECUTED'),
('R6','INDEPENDENT_AUDIT.json','Actual represented source parity and independent reference checks','EXECUTED_SCOPED'),
('R7','campaign01/RESULTS.json','Actual calibration and bounded reference, no q for incompatible whole-call phases','EXECUTED_SCOPED'),
('R8','QUALIFICATION.json','Retain allocation counterexample and incomplete matched comparison, original G0','EXECUTED'),
('R9','SUPPORT_SCOPE.json','No eligible release scope','EXECUTED'),
('R10','REPORT_KO.md','Close no-release qualification, no tuning','EXECUTED'),
('C1','RC2_ARCHIVE_CHECK.json','Authenticate actual pinned RC2 source and build','EXECUTED'),
('C2','build_current/EXECUTION.json','Actual UC-P3 parity/refusal and affected tests on pinned Rust','EXECUTED'),
('C3','FROZEN_SCOPE.json','Freeze exact N05 candidate source and scope','EXECUTED'),
('C4','PROTOCOL.json','Register bounded runner and comparison criteria','EXECUTED'),
('C5','campaign01/RESULTS.json','All twelve nominal calibration attempts, four candidate endpoints','EXECUTED'),
('C6','INDEPENDENT_AUDIT.json','Independent exact represented error and counter audit','EXECUTED'),
('C7','campaign01/RESULTS.json','Paired timing only for matching rows; no invented complete cohort','EXECUTED_SCOPED' if e['timed_invocations'] else 'NOT_RUN_NO_MATCHED_ROWS'),
('C8','QUALIFICATION.json','No eligible full performance trial, terminal censored posterior','EXECUTED'),
('C9','REVIEW.md','Direct scope review, no N06 retune; original failures and all row identities retained','EXECUTED_SCOPED'),
('C10','MATHHARNESS_UPDATE.json','Preserve state and next pointer; no N07 execution','EXECUTED')]
for st,p0,reason,status in steps:
 path=N/p0
 events.append({'node':'R2-N06','stage':st,'execution_status':status,'evidence':rel(path),'evidence_sha256':sha(path),'before_state_sha256':h,'after_state_sha256':h,'disposition':'CENSORED' if st=='C8'else'NO_NEW_WEIGHT_EVIDENCE','observations':[],'reason':reason})
assert len(events)==20
(N/'WEIGHT_EVENTS.jsonl').write_text(''.join(json.dumps(v,ensure_ascii=False)+'\n'for v in events))
put(N/'WEIGHT_LEDGER_CHECK.json',{'status':'PASS_SCOPED','events':20,'before':h,'after':h,'opportunity_updates':0,'beta_updates':0,'censored':True})
ports={'qualification':'QUALIFICATION.json','support_scope':'SUPPORT_SCOPE.json','updated_weights':'MATHHARNESS_UPDATE.json'}
close={'node':'R2-N06','execution_state':'completed','outcome':'qualified_limited','base_commit':pr['base'],'output_ports':ports,'stage_ledger':rel(N/'WEIGHT_EVENTS.jsonl'),
 'evidence':{'qualification_denominator':70,'diagnostic_rows':21,'actual_calibration_calls':12,'actual_invocations':e['total_invocations'],'actual_timed_calls':e['timed_invocations'],'reference_attempts':6,'reference_integrations':0,'reference_diagnostics_sha256':sha(N/'REFERENCE_REFUSAL_DIAGNOSTICS.json'),'native_tests':a['native_tests'],'warm_factor_counterexamples':6,'independent_audit_assertions':a['assertions']},
 'acceptance':{'candidate_scope_frozen':'PASS','fresh_source_builds':'PASS_SCOPED','uc_p3_contracts':'PASS_SCOPED','complete_allocation':'FAIL','same_error_qualification':'NOT_MET','original_spatial':'FAIL_RETAINED','new_release_candidate':'NONE','production':'HOLD'},
 'limits':['only entire locked UC sphere cohort selected; other 66 no frozen candidate, 21 fine rows diagnostic','nominal per row, no tolerance search or validation tuning','timeout/process kill or nonmatched error is not speedup evidence','reference source-check refusal in all six calls before integration; original cancellation-sensitive gate retained','actual allocation through return excludes destruction; warm factor counterexample sufficient to reject zero heap','no independent native reviewer, direct and independent arithmetic audit','measurement profile, no complete workspace/release profile or new fixed-h order ladder'],
 'next_node':'R2-N07','next_node_executed':False,'publication':{'status':'PENDING'}}
put(N/'NODE_CLOSEOUT.json',close)
s=rd(R/'EXECUTION_STATE.json');g=rd(P/'DAG.json');assert s['next_node']=='R2-N06' and s['nodes'][5]['execution_state']=='ready'
s['nodes'][5].update(execution_state='completed',outcome='qualified_limited',record=rel(N/'NODE_CLOSEOUT.json'),outputs={k:{'path':rel(N/v),'sha256':sha(N/v),'availability':'available','scope':'actual limited N06 qualification, no new eligible release scope'}for k,v in ports.items()})
assert all(next(x for x in s['nodes']if x['id']==d)['execution_state']=='completed' for d in g['nodes'][6]['dependencies'])
s['nodes'][6]['execution_state']='ready';s.update(next_node='R2-N07',ready_nodes=['R2-N07'],updated_at_utc=datetime.datetime.now(datetime.timezone.utc).isoformat())
put(R/'EXECUTION_STATE.json',s)
p=rd(ROOT/'R2_SSOT.json');p.update(next_node='R2-N07',last_completed_node='R2-N06');put(ROOT/'R2_SSOT.json',p)
p=ROOT/'R2_SSOT.md';s=p.read_text();old='N01 through N05 completed (qualified_limited); N06 is the next selected node.'
assert old in s
p.write_text(s.replace(old,'N01 through N06 completed (qualified_limited); N07 is the next selected node. N06 fixed UC sphere cohort, actual sparse warm numeric factor allocation FAIL and no eligible release scope; retain all 70 qualification rows, 21 separate diagnostics, RC2 and original failures. N07 no-release decision, no new tuning or solver version.'))
put(N/'CHECKPOINT.json',{'node':'R2-N06','status':'completed_scoped_pending_publication','base':pr['base'],'eligible_release_candidate':None,'next_node':'R2-N07','next_node_executed':False})
print('N06 dispositions',dict(counts),'summary',e['summary'],'next R2-N07')
