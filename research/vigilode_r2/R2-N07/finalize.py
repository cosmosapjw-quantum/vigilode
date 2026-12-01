"""Close the existing seven-node graph from observed terminal release evidence."""
from pathlib import Path
import json,hashlib,subprocess as S,shutil,datetime,collections,math
N=Path(__file__).resolve().parent;R=N.parent;ROOT=N.parents[2]
D=Path('/home/cosmosapjw/vigilode-preserved/20261202-r2-n07-preview')
base='6dc321626720806ff659edc54bd583ee52dae460'
def rd(p):return json.loads(Path(p).read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def put(p,x):Path(p).write_text(json.dumps(x,indent=2,ensure_ascii=False,allow_nan=False)+'\n')
def rel(p):return str(Path(p).relative_to(ROOT))
def git(*args):return S.check_output(['git','-C',str(ROOT),*args],text=True).strip()
assert git('rev-parse','HEAD')==base
assert not git('diff','--name-only','--','crates','Cargo.toml','Cargo.lock','rust-toolchain.toml','docs/ssot','research/vigilode_r2/POLICY_STATE.json')
e=rd(D/'offline01/EXECUTION.json')
assert e['status'] in ('PASS_SCOPED','INCOMPLETE_OR_FAIL'),e['status']
a=rd(N/'BUILD_1.json');b=rd(N/'BUILD_2.json')
assert sha(a['archive'])==sha(b['archive'])==a['archive_sha256']==b['archive_sha256']
assert rd(N/'INTEGRITY_RESULTS.json')['restored']
assert rd(N/'CANDIDATE_REMOTE.json')['status']=='VERIFIED_SOURCE_BRANCH'
O=N/'offline01';assert not O.exists();shutil.copytree(D/'offline01',O)
for c in e['commands']:
 if 'stdout_sha256' in c:
  assert sha(O/(c['label']+'.stdout'))==c['stdout_sha256']
  assert sha(O/(c['label']+'.stderr'))==c['stderr_sha256']
spec=rd(N/'overlay/TEST_INVENTORY.json')['binaries'];assert len(spec)==31
expected={(x['crate'],x['target']):x for x in spec};got={}
for t in e['tests']:
 k=(t['crate'],t['target']);assert k in expected and k not in got
 got[k]=t
rows=[]
for k,x in expected.items():
 t=got.get(k,{**x,'status':'NOT_RUN','exit':None})
 rows.append(t)
tests={x['target']:x for x in rows}
good=[t for t in rows if t['status']=='PASS']
bad=[{'crate':t['crate'],'target':t['target'],'status':t['status'],'exit':t.get('exit'),'summary':t.get('summary')}for t in rows if t['status']!='PASS']
inherited=[t for t in rows if t['classification']=='inherited_scoped_package']
frg=[t for t in rows if t['classification']=='new_scoped_FRG']
assert len(inherited)==6 and len(frg)==12
rr=[]
p=O/'test_r2_preview_sphere_regression.stdout'
if p.is_file():
 rr=[json.loads(l.split('PREVIEW_REGRESSION ',1)[1])for l in p.read_text().splitlines()if 'PREVIEW_REGRESSION 'in l]
 if tests['r2_preview_sphere_regression']['status']=='PASS':
  assert len(rr)==4 and {(x['nt'],x['np'],x['rtol'])for x in rr}=={(a,b,t)for a,b in [(64,128),(96,192)]for t in [1e-4,1e-6]}
  for r in rr:
   d=r['reference_proxy'];t=r['rtol'];x=r['E_sparse'];y=r['E_banded'];z=r['E_RC2_audit']
   assert d<=t/100 and max(x+d,y+d)<=t and min(x,y,z)>d
   for q,w in [(x,y),(x,z),(y,z)]:assert (q-d)/(w+d)>=.8 and (q+d)/(w-d)<=1.25
   assert r['rejected']==0
required=['r2_preview_sphere_regression','uc_sparse_route_contracts','uc_sphere_sparse_contracts','uc_mf_preconditioner_contracts','uc_p3_front_door_adapters','uc_sparse_lu_path_contracts','uc_sparse_lu_client_contracts','uc_mf_preconditioner_slot_contracts']
examples_ok=len(e['examples'])==2 and all(x['exit']==0 and x['success_marker']for x in e['examples'])
scoped_ok=examples_ok and len(rr)==4 and all(tests[n]['status']=='PASS'for n in required) and all(t['status']=='PASS'for t in inherited) and e.get('inputs_unchanged') and e.get('verify_after_exit')==0
# This is readiness for owner review of exact experimental scope, not RC2
# replacement, general performance promotion, or automatic permission to ship.
decision='SCOPED_PREVIEW_TESTED_AWAIT_OWNER_APPROVAL' if scoped_ok and not bad else 'CONDITIONAL_PREVIEW_REVIEW_REMAINING_TESTS'
if not scoped_ok:decision='PREVIEW_PREPARED_NOT_READY_FOR_PUBLICATION'
totals=e.get('totals',{})
put(N/'PACKAGE_EXECUTION_SUMMARY.json',{'status':e['status'],'profile':e['profile'],'examples':e['examples'],'totals':totals,'registered_binaries':31,'passed_binaries':len(good),'nonpassing_or_unrun':bad,'inherited_scoped_binaries_passed':sum(x['status']=='PASS'for x in inherited),'FRG_binaries_passed':sum(x['status']=='PASS'for x in frg),'scope_relevant_passed':scoped_ok,'sphere_rows':rr,'input_immutable':e.get('inputs_unchanged'),'verify_after_exit':e.get('verify_after_exit'),'actual_execution_sha256':sha(O/'EXECUTION.json'),'elapsed_seconds':e['elapsed_seconds'],'scope':'actual package release profile; selected contracts, not full workspace/all features/platforms, not new matched timing'})
st=rd(R/'POLICY_STATE.json');assert st==rd(N/'POLICY_BEFORE.json')
h=hashlib.sha256(json.dumps(st,sort_keys=True,separators=(',',':'),ensure_ascii=False).encode()).hexdigest()
put(N/'MATHHARNESS_DISPOSITION.json',{'initial_state_sha256':h,'final_state_sha256':h,'historical_events':120,'new_observation_updates':0,'new_beta_updates':0,'reason':'release packaging and accuracy regression are not optimization trials; no singleton UCT or artificial no-change events','future_policy':rel(N/'POLICY_CORRECTION.md'),'audit_proposal':rel(N/'FUTURE_WEIGHT_PROPOSAL.json'),'audit_proposal_sha256':sha(N/'FUTURE_WEIGHT_PROPOSAL.json'),'state_unchanged':True})
src=rd(N/'SOURCE_AND_AUDIT.json')
put(N/'RELEASE_CANDIDATE.json',{'status':'UNPUBLISHED_EXPERIMENTAL_CANDIDATE','version':'0.3.0-exp.1','source_branch':'research/r2-v0.3.0-exp.1-candidate-20261202','source_commit':src['source_commit'],'source_tree':src['source_tree'],'archive':a['archive'],'bytes':a['archive_bytes'],'archive_sha256':a['archive_sha256'],'manifest_sha256':a['manifest_sha256'],'archive_file_count':a['envelope_file_count'],'offline_execution':rel(N/'PACKAGE_EXECUTION_SUMMARY.json'),'offline_execution_sha256':sha(N/'PACKAGE_EXECUTION_SUMMARY.json'),'scope':'opt-in sparse direct and separable preconditioning for explicitly supported semidiscrete sphere endpoint models, declared patterns; no generalized solver qualification','default_routing_changed':False,'allocation_free_required':False,'new_solver_runtime_code':False})
put(N/'RELEASE_DECISION.json',{'decision':decision,'publication':'NOT_AUTHORIZED_NOT_PERFORMED','candidate':rel(N/'RELEASE_CANDIDATE.json'),'candidate_sha256':sha(N/'RELEASE_CANDIDATE.json'),'policy':rel(N/'POLICY_CORRECTION.md'),'policy_sha256':sha(N/'POLICY_CORRECTION.md'),'historical_N06_qualification':'UNCHANGED_0_OF_70_0_OF_4_MATCHED','N06_allocation_rejection_reason':'WITHDRAWN_AS_MANDATORY_BLOCKER','N05_six_colour':'PROCEDURE_ERROR_PERFORMANCE_INCONCLUSIVE','original_G0':'NOT_REQUALIFIED','stable_release':'INCONCLUSIVE','RC2':'RETAIN_EXISTING_RELEASE_NO_REPLACEMENT_CLAIM','independent_audit':src['audit_commit'],'new_performance_claim':False,'scoped_regression_tests':scoped_ok,'remaining_nonpassing_tests':bad,'owner_approval_required':True,'limitations':['correct full-domain structural pattern and exact deterministic linear JVP required; finite diagnostics are not proof of correctness','numeric sparse LU may allocate after warmup','audit performance single host and problem; no new paired timing, no G0/continuum/3D/general/external-solver superiority','not full workspace/all-features/all-platform or entire RC2 performance regression'],'next_action':'owner review exact version/scope/archive and explicit publication approval only if remaining actual issues resolved; no new DAG node or automatic tag'})
s=rd(R/'EXECUTION_STATE.json');p=rd(ROOT/'R2_SSOT.json')
assert s['next_node']=='R2-N07' and s['nodes'][6]['execution_state']=='ready'
put(N/'DAG_CLOSEOUT.json',{'status':'TERMINAL_SCOPED_PREVIEW_PREPARATION','nodes':[{'id':r['id'],'outcome':r['outcome'],'record':r.get('record')}for r in s['nodes'][:6]]+[{'id':'R2-N07','outcome':'qualified_limited','record':rel(N/'NODE_CLOSEOUT.json')}],'node_count':7,'completed_count':7,'new_nodes':0,'next_node':None,'ready_nodes':[],'original_G0':'NOT_REQUALIFIED','production':'HOLD','decision':decision,'mathharness_historical_state_preserved':True})
ports={'release_candidate':'RELEASE_CANDIDATE.json','release_decision':'RELEASE_DECISION.json','dag_closeout':'DAG_CLOSEOUT.json'}
put(N/'NODE_CLOSEOUT.json',{'node':'R2-N07','execution_state':'completed','outcome':'qualified_limited','base_commit':base,'output_ports':ports,'evidence':{'package':rel(N/'PACKAGE_EXECUTION_SUMMARY.json'),'policy':rel(N/'POLICY_CORRECTION.md'),'independent_audit':src['audit_commit']},'acceptance':{'actual_archive_integrity':'PASS','source_version_docs':'PASS_SCOPED','release_profile_scope_tests':'PASS_SCOPED'if scoped_ok else 'NOT_FULLY_ESTABLISHED','all_registered_binaries':'PASS_SCOPED'if not bad else 'INCOMPLETE_OR_FAIL','release_publication':'NOT_AUTHORIZED'},'next_node':None,'next_node_executed':False,'publication':{'status':'PENDING_RESEARCH_EVIDENCE'}})
s['nodes'][6].update(execution_state='completed',outcome='qualified_limited',record=rel(N/'NODE_CLOSEOUT.json'),outputs={k:{'path':rel(N/v),'sha256':sha(N/v),'availability':'available','scope':'terminal preview preparation evidence; no official release'}for k,v in ports.items()})
s.update(next_node=None,ready_nodes=[],updated_at_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),effective_policy=rel(N/'POLICY_CORRECTION.md'),release_decision=rel(N/'RELEASE_DECISION.json'))
put(R/'EXECUTION_STATE.json',s)
p.update(status='CLOSED_SEPARATE_R2',next_node=None,last_completed_node='R2-N07',effective_policy=rel(N/'POLICY_CORRECTION.md'),release_decision=rel(N/'RELEASE_DECISION.json'),candidate_source=src['source_commit'])
put(ROOT/'R2_SSOT.json',p)
(ROOT/'R2_SSOT.md').write_text('# VigilODE R2 economy research: terminal\n\nAll seven nodes N01–N07 are closed (qualified_limited); next_node=null, no N08 or automatic research cycle. The original graph, locks, N01–N06 results and MathHarness ledger remain historical evidence. The owner correction and independent audit 3f274dca govern N07 through [POLICY_CORRECTION.md](research/vigilode_r2/R2-N07/POLICY_CORRECTION.md). Allocation is an optimization objective, not a mandatory release rejection. N06 historical 0/70 and unmatched 0/4 remain. Original Jacobian-free G0 NOT_REQUALIFIED, continuum failures retained. Separate versioned 0.3.0-exp.1 candidate at '+src['source_commit']+'; '+decision+'. No actual solver release, tag, main merge or crates.io publication authorized or performed. Read [RELEASE_DECISION.json](research/vigilode_r2/R2-N07/RELEASE_DECISION.json). Existing RC2 retained unchanged.\n')
print(decision,'passed',len(good),'nonpassing',bad,'sphere rows',len(rr),'totals',totals)
