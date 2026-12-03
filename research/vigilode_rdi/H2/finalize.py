from pathlib import Path
import hashlib,json,subprocess,statistics
p=Path(__file__).resolve().parent;root=p.parents[2];prefix=str(p.relative_to(root))
def read(n):return json.loads((p/n).read_text())
def sha(b):return hashlib.sha256(b).hexdigest()
def digest(q):return sha(Path(q).read_bytes())
def write(n,v):(p/n).write_text(json.dumps(v,indent=2,ensure_ascii=False)+'\n')
def git(*a):return subprocess.check_output(['git',*a],cwd=root)
a,r,plan,t,ex,o,k=[read(n) for n in ['ANALYSIS.json','RUN_RECEIPT.json','PLAN.json','TIMING.json','EXACT.json','ORACLE.json','K1_HANDOFF_CHECK.json']]
assert a['statuses']=={'fixed:success':36,'adaptive:success':214,'adaptive:incomplete':8}
assert r['planned']==258 and a['fixed_rechecks']==36 and a['adaptive_rechecks']==214
assert a['strict_count']==26 and a['strict_opportunities']==162
assert o['status']=='PASS_FINITE_ASSERTIONS' and o['stage_residual_count']==45 and o['readout_count']==24
assert ex['rich_not_A_stable'] and ex['fine_inherits_scalar_A_L_stability_ideal']
assert k['matches']==12 and len(k['rows'])==12
assert len(t['comparisons'])==3 and all(len(x['samples'])==7 and x['median_ratio']>1 for x in t['comparisons'])
assert r['raw_sha256']==digest(p/'RUNS.jsonl')
assert (p/'build.exit').read_text().strip()==(p/'TESTS.exit').read_text().strip()==(p/'oracle.exit').read_text().strip()=='0'
assert '4 passed; 0 failed' in (p/'TESTS.log').read_text()
assert 'Ran 24 tests' in (p/'HARNESS_TESTS.log').read_text() and 'OK' in (p/'HARNESS_TESTS.log').read_text()
assert 'AssertionError' in (p/'EXACT_INITIAL.log').read_text() and 'KeyError' in (p/'ORACLE_INITIAL.log').read_text()
binpath=Path('/home/cosmosapjw/.cargo-targets/vigilode-rdi-h2-20261203/measurement/examples/rdi_h2')
assert digest(binpath)==r['binary_sha256']==t['binary_sha256']
test_head=git('rev-parse','HEAD').decode().strip()
assert test_head=='e506c9f135ea55e9366c81523ed6124ff717d626'
example='crates/vigilode/examples/rdi_h2.rs'
pins=[]
for q in r['inputs']:
 name=q['path'];b=git('show',r['source_head']+':'+name)
 assert sha(b)==q['before']==q['after']
 if name==example:
  # Added tests only, exact non-test section byte-identical.
  assert b.split(b'#[cfg(test)]')[0]==(root/name).read_bytes().split(b'#[cfg(test)]')[0]
 else:assert sha(b)==digest(root/name)
 pins.append({'commit':r['source_head'],'path':name,'sha256':q['before'],'bytes':len(b),'git_blob':git('rev-parse',r['source_head']+':'+name).decode().strip()})
b=git('show',test_head+':'+example);assert b==(root/example).read_bytes()
pins.append({'commit':test_head,'path':example,'sha256':sha(b),'bytes':len(b),'git_blob':git('rev-parse',test_head+':'+example).decode().strip(),'purpose':'test-only additions'})
for node,rec in plan['consumed_ports'].items():
 name=f'research/vigilode_rdi/{node}/RESULT.json'
 b=git('show',rec['commit']+':'+name)
 assert sha(b)==rec['result_sha256']==digest(root/name)
 subprocess.check_call(['git','merge-base','--is-ancestor',rec['commit'],test_head],cwd=root)
 for port,v in rec['ports'].items():
  if v['availability']=='available':
   b=git('show',rec['commit']+':'+v['path']);assert sha(b)==v['sha256']==digest(root/v['path'])
   pins.append({'commit':rec['commit'],'path':v['path'],'sha256':sha(b),'bytes':len(b),'git_blob':git('rev-parse',rec['commit']+':'+v['path']).decode().strip()})
write('SOURCE_PINS.json',{'files':pins,'execution_source':r['source_head'],'test_source':test_head,'binary_sha256':r['binary_sha256'],'pre_post_hashes':'RUN_RECEIPT.json','test_only_addition':'explicit caller fallback and fatal callback prefix test, no native source change'})
timing=[]
for x in t['comparisons']:
 q=x['pair'];u,b=q['pair']['candidate'],q['pair']['control']
 timing.append({'case':q['case'],'candidate_arm':q['candidate'],'control_arm':q['control'],'target':q['target'],'attained_error_ratio':q['pair']['ratio'],'candidate':u,'control':b,'median_time_ratio':x['median_ratio'],'median_candidate_peak_rss_kib':statistics.median(v['candidate']['peak_rss_kib'] for v in x['samples']),'median_control_peak_rss_kib':statistics.median(v['control']['peak_rss_kib'] for v in x['samples'])})
graph={arm:a['byarm'][arm]['graph_totals'] for arm in ['rich','fine']}
assert sum(q['residual_checks'] for q in graph.values())==191085
assert sum(q['residual_refusals'] for q in graph.values())==0
front=[]
for c in plan['training_cases']:
 for tar in plan['targets']:
  eligible=[x for x in a['best_under_ceiling'] if x['case']==c and x['target']==tar and x['best']]
  if eligible:
   win=min(eligible,key=lambda q:q['best']['wall_seconds'])
   front.append({'case':c,'target':tar,'arm':win['arm'],'error':win['best']['error'],'single_sample_seconds':win['best']['wall_seconds']})
assert len(front)==15 and all(x['arm'] not in ['rich','fine'] for x in front)
limitations=['Fixed declared L, real regular identity-mass IVP, smooth explicit F; no nonlinear/time-dependent implicit claim.','Classical endpoint 5/4 ideal order, cubic piecewise dense; compiled coefficient drift and finite stiff order reduction. Rich exact strict-LHP counterexample excludes general stiff promotion.','Current residual ordinary binary64, not a certified global error or nonlinear remainder enclosure; added live checks charged.','Both mixed candidates lose strongest observed native controls; 26/162 strict matches, no posthoc widening. Best-under-ceiling single-sample separate from same-error.','Eight historical comparator rows incomplete at attempt cap; no omitted failures.','Repeated timing diagnostic only, no V2/G0 claim. VmHWM whole process, not allocator proof; no full workspace qualification.','Native subagent NOT_RUN; serial source review and independent 80-digit oracle. Tests after implementation, no TDD claim. Initial exact positivity assertion too strong, comparator WorkRecord conversion, and oracle key repaired; logs preserved.','Fallback explicit caller selection only, not automatic; tested unsupported declaration on a constant L with time-dependent interface flag and fatal prefix. No cross-attempt FSAL.']
# Freeze a narrower *existing* K1 path, not an integrated solver; actual H2
# campaign reran it, and the twelve deterministic rows agree with K1.
source=r['source_head'];candidate_paths=['Cargo.lock','crates/rodas5p-integrators/src/imex_rosenbrock.rs','crates/rodas5p-integrators/src/current_w_projection.rs','crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs','crates/rodas5p-krylov/src/gmres_staged.rs','crates/rodas5p-core/src/frg_imex_algebra.rs','crates/vigilode/examples/rdi_h2.rs']
frozen={'node':'H2','status':'FROZEN_NARROWER_K1_FIXED_L_ONLY','candidate_id':'RDI-K1-ARK43-TRANSPORT-FIXED-L','kind':'existing ARK43 additive method with K1 physical-image transport backend, NOT new mixed integrator','source_commit':source,'source_tree':git('rev-parse',source+'^{tree}').decode().strip(),'candidate_source_pins':[{ 'path':name,'sha256':sha(git('show',source+':'+name)),'git_blob':git('rev-parse',source+':'+name).decode().strip()} for name in candidate_paths],'source_predecessor':'8385a8ac26143b13b7f7be6299196b1351f7f6e3','actual_training_driver':example,'actual_training_arm':'k1','actual_training_binary_sha256':r['binary_sha256'],'actual_training_regression':'K1_HANDOFF_CHECK.json','configuration':{'integrator':'ImexRosenbrockWorkspace native ARK4(3)6L2SA','linear':'MatrixFreeKrylovImexLinear::with_fixed_operator_shift_reuse(ImexShiftReuseMode::Transport)','gmres':{'restart':40,'max_arnoldi':400,'rtol':1e-8,'atol':1e-12},'imex':{'linear_rtol_factor':0.005,'enable_ros_defect_sweep':False},'shift_reuse':'K1 cap8 prefix4, ratio [0.25,4], periodic reset16, live refresh8, true residual, fixed source epoch','output':'native ARK43 cubic dense, exact requested schedule; endpoint separate','adaptive':'existing native adaptive controller, atol=.01 rtol, initial_step=1e-4; V1/V2 use predeclared evaluation caps and tolerance grid per SSOT, no tuning of candidate settings','mass':'identity','permissions':'declared immutable homogeneous linear L, fixed physical Euclidean coordinates, identity PC, dimension<=8192; nonlinear/nonautonomous F legal; no hidden Jacobian assembly; invalidate on source/coordinate/epoch change'},'evaluation_contract':'V1/V2 evaluate frozen narrower candidate only. Add independent observation/benchmark harnesses without modifying candidate code or parameters; compare same f and requested times; retain unsupported rows including time-varying/nonlinear G when no exact legal representation; original G0 JVP-only scope distinct. No replacement with Rich/Fine/Adaptive/Bordered or automatic promotion. Heldout descriptors not evaluated by H2.','reason':'No admissible economical new mixed readout. K1 had real fixed-L native JVP benefit against same-backend reset GMRES on IMEX6 and correlated shift sequences; K2 alternatives not promoted. Twelve H2 K1 training rows exactly reproduce prior deterministic fields. Narrower scope permitted by H2 termination, still not evidence of strongest-control advantage or G0.'}
write('FROZEN_CANDIDATE.json',frozen)
summary={'node':'H2','status':'MIXED_GRAPH_TESTED_NOT_PROMOTED_NARROWER_K1_FROZEN','exact':ex,'oracle_summary':{'readouts':24,'stage_residuals':45,'max_readout_disagreement':max(x['max_oracle_disagreement'] for x in o['cases']),'max_residual_over_tol':max(x['max_residual_over_tol'] for x in o['cases'])},'campaign':{'planned':258,'statuses':a['statuses'],'new_mixed_completed':96,'adaptive_graphs':graph,'max_metric_disagreement':a['max_metric_disagreement'],'strict_matches':26,'strict_opportunities':162,'heldout_calls':0},'timing':timing,'best_under_ceiling_winners':front,'decision':'No integrated mixed solver admitted: Rich fails pure implicit A-stability exactly; Fine has no measured economic benefit over strongest controls and stiff order reduction. Preserve both implementations as research. Freeze existing narrower K1 fixed-L backend path only for V1/V2, not a novel method or G0 claim.','limitations':limitations}
write('H2_SUMMARY.json',summary)
report=f"""# H2 terminal report: mixed graph constructed and tested; narrower freeze

Join exact T2/P2/K2 published commits in PLAN.json; consume all available
and unavailable ports without promotion. No DAG change. No default route,
release or holdout execution. H2 native mixed graph is an actual shared-start
additive Richardson construction, not merely a switching wrapper.
Two candidate readouts Rich5 and Fine4; fixed L, no DC, native stage
tolerance, current live residual checks. See THEORY.md for derivation and
P2 residual feedthrough. 17 RHS and 15 shifted solves per complete graph,
shifted critical depth 10 theoretically, actual execution serialized.
Dense piecewise cubic with endpoint correction, not order5 dense.
Adaptive defect (S-C)/15 scales O(h^5) under smooth fixed-IVP asymptotics.

## Theory and validation
EXACT.json: ideal base and Fine scalar A/L stable, poles positive, imaginary
gap y^6(9y^4-64y^2+512) nonnegative by negative discriminant.
Rich scalar |R(-.001+10i)|^2={ex['rich_abs_squared']:.15g}>1, exact
rational strict left half plane witness, no general stiff promotion.
Classical order by smooth composition, not uniform stiff order.
Independent reference ladder on three synthetic training cases, NC2 exact
expm and tightened Radau/BDF; NL2/PR2 nonlinear nonautonomous with nonzero
IC deviation; exact manufactured tracking only fixed-step controls.
Historical H0 references for IMEX5/6. ORACLE.json 80-digit independent
state-form stage reconstruction of three cases, 24 readouts,
45 independent current residuals below original tolerance, max readout
difference {summary['oracle_summary']['max_readout_disagreement']:.5e}.
All 36 fixed-step runs complete. NC2/NL2 Rich endpoint approx order5 before
roundoff, Fine approx order4; local off-grid approx h^4, PR2 order reduction
in tested stiff regime, no uniform convergence claim. All ladder data
preserved, including roundoff nonmonotonicity.

## Native verification and economics
222 adaptive runs, 214 success, 8 censored comparator rows: IMEX6
DOPRI5 six tolerance settings, ARK43/K1 at 1e-9; all at 10000 attempts.
Both new arms 30/30 adaptive success plus 18/18 fixed cases each.
Adaptive live residual checks Rich 95430, Fine 95655; zero refusals;
191085 total. Actual charged solves, RHS, factor and operator work.
214 independent trajectory metric rechecks max disagreement
{a['max_metric_disagreement']:.5e}. 26/162 strict matches; error-only
pair selection, best-under-ceiling separate (15/15 fastest single sample
existing controls). Repeated 2 warmups/7 alternating blocks:
"""
for x in timing:
 report+=f"- {x['case']} {x['candidate_arm']}/{x['control_arm']}, target {x['target']}: time ratio {x['median_time_ratio']:.6f}, attained E ratio {x['attained_error_ratio']:.8f}, solves {x['candidate']['work']['solves']}/{x['control']['work']['solves']}.\n"
report+="""Native tests 4/4 and MathHarness 24/24; actual bad residual refusal,
transaction rollback, endpoint and midpoint continuity, no stale FSAL,
explicit native caller fallback on unsupported interface and fatal prefix.
Tests after implementation, no RED/GREEN. Initial exact script overly
strong coefficientwise positivity check repaired with discriminant;
first build WorkRecord conversion, oracle coefficient field key repaired.
Original failure logs retained. Later test-only addition unchanged
non-test bytes and measured executable hash. No whole workspace release
qualification. Native subagent not run, serial review and independent oracle.

## Decision
COMPLETED_NEGATIVE_SCOPED. RDI_NATIVE_SOLVER unavailable. FROZEN_CANDIDATE
available only for narrower K1 fixed-L ARK43+Transport research validation:
all twelve H2 historical K1 deterministic rows exactly match K1. Freeze
source/config at original measured H2 source. The mixed graphs are not
selected; K2 kernels not selected. K1 is an existing method with backend
reuse, not a novel integrated method. V1 and V2 may independently evaluate
this exact narrower candidate; preserve unsupported and censored rows
and original G0 separate. No holdout tuning or automatic execution.
"""
(p/'REPORT.md').write_text(report)
(p/'REPRODUCE.md').write_text(f"""# H2 reproduction
Exact measured source {source}; test source {test_head}; executable SHA256
{r['binary_sha256']}. Use isolated checkout, existing vendor and Cargo.lock.
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-h2-20261203
vendor=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_h2
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p vigilode --example rdi_h2 -- --test-threads=1
PYTHONPATH=tools/mathharness_vigilode python3 -m unittest discover -s tools/mathharness_vigilode/tests -v
Python exact.py, references.py, run.py, analyze.py, timing.py and oracle.py
in research/vigilode_rdi/H2; for oracle run executable diagnostic NC2,
NL2, PR2 saving DIAG_CASE.json. Use exact measured source for native
run; corrected oracle and test-only additions in terminal evidence.
run.py logs commands and pre/post hash; CPU0 single thread 8GiB/120s
each, campaign 360s. Compare numeric/work/status fields not timing/RSS.
FROZEN_CANDIDATE.json selects only existing K1 path for independent
V1/V2 evaluation, not the mixed Rich/Fine implementation.
""")
stages={'R1':'PLAN.json exact join ports incl all unavailable; SOURCE_PINS.json','R2':'THEORY.md actual FrgCompositeWorkspace, ARK/RODAS/DOPRI controls','R3':'THEORY.md common fixed-L state/time/partition contracts','R4':'THEORY.md and rdi_mixed.rs actual shared-start graph 17 nodes','R5':'THEORY.md Richardson composition and residual feedthrough, cubic dense','R6':'EXACT.json strict LHP counterexample and transaction/FSAL scope','R7':'REFERENCES.json and RUNS.jsonl 36 fixed + 222 adaptive; ORACLE.json','R8':'H2_SUMMARY.json no mixed winner; narrower K1 freeze','R9':'THEORY.md and TESTS.log typed rejection, explicit fallback, prefix and output','R10':'FROZEN_CANDIDATE.json exact source/tree/config narrower scope','C1':'SOURCE_PINS.json original native controls and source commit','C2':'THEORY.md native stage and composite mapping','C3':'rdi_mixed.rs actual graph/transaction/permissions','C4':'PLAN.json pre-run two variants and source freeze','C5':'rdi_mixed.rs and rdi_h2.rs actual shared-start additive macro-driver','C6':'TESTS.log 4/4 includes rejection, no stale candidate, explicit fallback, fatal prefix and residual injection','C7':'ORACLE.json 45 stage residual/24 readout and ANALYSIS.json 214 metric rechecks','C8':'ANALYSIS.json and TIMING.json matched and ceiling work/time, all failure rows','C9':'REPORT.md exact/serial source review and scoped no novelty claim','C10':'RESULT.json and FROZEN_CANDIDATE.json narrower path only'}
write('RESULT.json',{'node':'H2','outcome':'COMPLETED_NEGATIVE_SCOPED','consumed_nodes':plan['consumed_nodes'],'scope':'Actual shared-start additive Richardson graph and fine readout verified on finite training; no economical stiff integrated method admitted. Existing K1 fixed-L ARK43 transport frozen as explicitly narrower research candidate.','stages':{k:{'status':'DONE','evidence':v} for k,v in stages.items()},'ports':{'RDI_NATIVE_SOLVER':{'availability':'unavailable','reason':'Rich loses A-stability by exact strict-LHP counterexample; Fine has stiff order reduction and no measured advantage over strongest existing control. No new integrated method admitted.'},'FROZEN_CANDIDATE':{'availability':'available','path':prefix+'/FROZEN_CANDIDATE.json','sha256':digest(p/'FROZEN_CANDIDATE.json')}},'limits':{'recipes':4,'native_candidates':2,'holdout_calls':0},'limitations':limitations,'actual_commands':['python3 research/vigilode_rdi/H2/exact.py; references.py','offline frozen cargo build --profile measurement -j4 -p vigilode --example rdi_h2','rdi_h2 diagnostic NC2/NL2/PR2; python3 oracle.py','python3 research/vigilode_rdi/H2/run.py; analyze.py; timing.py','offline frozen cargo test --profile measurement -j4 -p vigilode --example rdi_h2','python3 -m unittest discover -s tools/mathharness_vigilode/tests -v','K1_HANDOFF_CHECK.json deterministic comparison'],'next_ready_after_record':['V1','V2'],'automatic_execution':False})
write('COMPUTATION_MANIFEST.json',{'schema':'project-evidence','execution':r,'test_source':test_head,'source_pins':'SOURCE_PINS.json','environment':'BUILD_ENV.txt','checks':{'fixed':36,'adaptive':214,'oracle_stage_residuals':45,'oracle_readouts':24,'mixed_adaptive_residual_checks':191085,'K1_regression':12,'rust_tests':4,'harness_tests':24},'outputs':{n:{'sha256':digest(p/n),'bytes':(p/n).stat().st_size} for n in ['EXACT.json','REFERENCES.json','ORACLE.json','RUNS.jsonl','ANALYSIS.json','TIMING.json','K1_HANDOFF_CHECK.json','TESTS.log','HARNESS_TESTS.log','FROZEN_CANDIDATE.json']},'limitations':limitations})
files=[q for q in p.iterdir() if q.is_file() and q.name!='ARTIFACT_MANIFEST.json']+[root/example,root/'crates/rodas5p-integrators/src/rdi_mixed.rs',root/'crates/rodas5p-integrators/src/lib.rs']
write('ARTIFACT_MANIFEST.json',{'consumed_nodes':plan['consumed_nodes'],'coordinator_base':plan['coordinator'],'source_commit':source,'test_source':test_head,'files':{str(q.relative_to(root)):{'bytes':q.stat().st_size,'sha256':digest(q)} for q in sorted(files)}})
print('FINALIZE_OK',len(files),'artifacts',len(pins),'pins')
