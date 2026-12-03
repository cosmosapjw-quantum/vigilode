from pathlib import Path
import hashlib,json,subprocess,statistics
p=Path(__file__).resolve().parent;root=p.parents[2];prefix=str(p.relative_to(root))
parent='8385a8ac26143b13b7f7be6299196b1351f7f6e3';coord='ad998aaeed74e024b3f7fa84305c048279a9df8c'
def read(n):return json.loads((p/n).read_text())
def sha(b):return hashlib.sha256(b).hexdigest()
def digest(q):return sha(Path(q).read_bytes())
def write(n,v):(p/n).write_text(json.dumps(v,indent=2,ensure_ascii=False)+'\n')
def git(*a):return subprocess.check_output(['git',*a],cwd=root)
a,r,plan,t,ex,reg=[read(n) for n in ['ANALYSIS.json','RUN_RECEIPT.json','PLAN.json','TIMING.json','EXACT.json','K1_REGRESSION.json']]
assert a['planned_processes']==99 and a['statuses']=={'sequence:completed':33,'ivp:success':61,'ivp:incomplete':5}
assert a['independent_residual_rechecks']==a['independent_strict']==a['independent_within_margin']==3300
assert a['ivp_rechecks']==61 and a['strict_count']==36 and len(a['strict_matches'])==42
assert len(t['comparisons'])==4 and all(len(x['samples'])==7 for x in t['comparisons'])
assert r['raw_sha256']==digest(p/'RUNS.jsonl') and reg['count']==54 and reg['status']=='PASS'
assert (p/'build.exit').read_text().strip()==(p/'TESTS.exit').read_text().strip()=='0'
for n,count in [('BORDERED_TESTS.log',4),('PROJECTION_TESTS.log',4),('TESTS.log',1)]:
 assert f'{count} passed; 0 failed' in (p/n).read_text()
assert 'Ran 24 tests' in (p/'HARNESS_TESTS.log').read_text() and 'OK' in (p/'HARNESS_TESTS.log').read_text()
assert 'error[E0600]' in (p/'TESTS_INITIAL.log').read_text()
binpath=Path('/home/cosmosapjw/.cargo-targets/vigilode-rdi-k2-20261203/measurement/examples/rdi_k2')
assert digest(binpath)==r['binary_sha256']==t['binary_sha256']
test_head=git('rev-parse','HEAD').decode().strip()
assert test_head=='2e7de80d0909f4da161cc1b3eb7349dc71e9a912'
pins=[]
example='crates/vigilode/examples/rdi_k2.rs'
for q in r['inputs']:
 name=q['path'];b=git('show',r['source_head']+':'+name)
 assert sha(b)==q['before']==q['after']
 if name==example:
  # Only the test-only unsigned negation repair differs from execution source.
  assert b.decode().replace('o[i] = -(i + 1) as f64 * x[i];','o[i] = -((i + 1) as f64) * x[i];')==(root/name).read_text()
 else:assert sha(b)==digest(root/name)
 pins.append({'commit':r['source_head'],'path':name,'sha256':q['before'],'bytes':len(b),'git_blob':git('rev-parse',r['source_head']+':'+name).decode().strip()})
b=git('show',test_head+':'+example);assert b==(root/example).read_bytes()
pins.append({'commit':test_head,'path':example,'sha256':sha(b),'bytes':len(b),'git_blob':git('rev-parse',test_head+':'+example).decode().strip(),'purpose':'test-only repair'})
for name in ['research/vigilode_rdi/K1/SHARED_RESOLVENT.json','research/vigilode_rdi/K1/CACHE_CONTRACT.json','crates/rodas5p-core/src/polynomial_action.rs','crates/rodas5p-core/src/invariant_module.rs','crates/rodas5p-core/src/low_rank_bordered.rs','crates/rodas5p-core/src/bordered.rs','crates/rodas5p-integrators/src/polynomial_resolvent.rs','crates/vigilode/src/low_rank_endpoint.rs','crates/rodas5p-integrators/src/mol/line.rs','crates/vigilode/src/imex_spatial.rs','crates/vigilode/src/spatial/separable.rs','crates/rodas5p-integrators/src/current_w_projection.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs','crates/rodas5p-krylov/src/gmres_staged.rs','crates/vigilode/examples/imex_adversarial_bench/peers.rs']:
 b=git('show',parent+':'+name)
 if name not in ['crates/rodas5p-integrators/src/current_w_projection.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs']:assert b==(root/name).read_bytes()
 pins.append({'commit':parent,'path':name,'sha256':sha(b),'bytes':len(b),'git_blob':git('rev-parse',parent+':'+name).decode().strip()})
for v in plan['consumed_ports'].values():assert digest(root/v['path'])==v['sha256']
write('SOURCE_PINS.json',{'files':pins,'execution_source':r['source_head'],'test_source':test_head,'binary_sha256':r['binary_sha256'],'pre_post_hashes':'RUN_RECEIPT.json','test_only_repair':'one cfg(test) unary minus cast; original executable retained, no new campaign'})
seq=a['sequence_summaries'];totals={}
for arm in ['baseline','transport','adaptive','direct','bordered','spectral']:
 xs=[x for x in seq if x['arm']==arm]
 totals[arm]={'cases':len(xs),'solves_passed':sum(x['success'] for x in xs),**{k:sum(x['work'][k] for x in xs) for k in ('jvp','matvecs','refresh_matvecs','iterations','pc_apps','solves','direct_calls','factors','diagnostic_matvecs','explicit_jacobian_products','orthogonalization_dots','orthogonalization_updates')},'peak_rss_kib_by_case':{x['case']:x['peak_rss_kib'] for x in xs}}
 if arm in ['transport','adaptive']:totals[arm]['reuse']={k:sum(x['telemetry']['reuse'].get(k,0) for x in xs) for k in ('transported_columns','refreshed_columns','weak_inherited_resets','strong_inherited_uses')}
 if arm=='bordered':totals[arm]['bordered']={k:sum(x['telemetry']['bordered'].get(k,0) for x in xs) for k in ('factor_attempts','factor_successes','factor_refusals','direct_attempts','residual_checks','direct_passes','direct_refusals','fallback_solves','fallback_passes','fallback_refusals')}
assert totals['baseline']['jvp']==24478 and totals['transport']['jvp']==10517 and totals['adaptive']['jvp']==18685
rows=list(map(json.loads,(p/'RUNS.jsonl').open()))
bs=[x for x in rows if x['mode']=='ivp' and x['arm']=='bordered']
bt={k:sum(x['telemetry']['bordered'][k] for x in bs) for k in ('factor_attempts','factor_successes','factor_refusals','direct_attempts','direct_passes','residual_checks','direct_refusals','fallback_builds','fallback_solves','fallback_passes','fallback_refusals')}
assert bt['direct_passes']==bt['residual_checks']==91905 and bt['fallback_solves']==0
timing=[]
for x in t['comparisons']:
 q=x['pair'];u,b=q['pair']['candidate'],q['pair']['control']
 timing.append({'case':q['case'],'candidate_arm':q['candidate'],'control_arm':q['control'],'target':q['target'],'attained_error_ratio':q['pair']['ratio'],'candidate':u,'control':b,'median_time_ratio':x['median_ratio'],'median_solve_ratio':x['median_solve_ratio'],'median_candidate_peak_rss_kib':statistics.median(v['candidate']['peak_rss_kib'] for v in x['samples']),'median_control_peak_rss_kib':statistics.median(v['control']['peak_rss_kib'] for v in x['samples'])})
assert [x['median_time_ratio']<1 for x in timing]==[False,False,True,False]
maxres=max(q['max_residual_over_tol'] for q in seq);maxerr=max(q['max_relative_solution_error'] for q in seq);maxd=max(q['max_residual_disagreement'] for q in seq)
limitations=['Native adaptive fixed L identity PC only; bordered requires owned declared exact CSC tridiagonal/cyclic, no opaque RHS assembly.','Current residual ordinary binary64, not interval forward-error certificate. Bordered validates every solve, original direct/spectral do not require same internal residual check; native contract comparison, not guard-equalized kernel-only comparison.','Adaptive rank and complement threshold frozen before run; not a proof of optimal retention; no posthoc tuning.','Five IMEX6 rtol 1e-9 rows censored at 10000 attempts, all applicable arms.','VmHWM whole process measured before stdout serialization, includes model/audit buffers, not kernel-only memory. Retained projection vector bytes equal K1. No global allocator audit.','Same-host 7-block diagnostic timing, no V2 or G0 qualification; sparse direct/spectral remain stronger.','Native subagent NOT_RUN, serial review and independent exact/CSR checks; no full workspace qualification.','Test-only unsigned negation compile error repaired and initial log retained; primary execution binary and source unchanged. Tests written after implementation, no RED/GREEN claim.']
summary={'node':'K2','status':'NATIVE_ABLATIONS_AVAILABLE_NO_NEW_KERNEL_PROMOTED','predecessor':parent,'native_variants':plan['variants'],'implementation':{'adaptive':'crates/rodas5p-integrators/src/imex_rosenbrock.rs ImexShiftReuseMode::Adaptive','bordered':'crates/rodas5p-integrators/src/rdi_bordered_imex.rs BorderedImexLinear','driver':'crates/vigilode/examples/rdi_k2.rs'},'theory':'THEORY.md','exact':'EXACT.json','analysis':'ANALYSIS.json','timing':'TIMING.json','regression':'K1_REGRESSION.json','counts':{'shift_sequences':33,'shift_solves':3300,'strict_independent_residual':3300,'ivp_runs':66,'ivp_success':61,'ivp_incomplete':5,'strict_matches':36,'strict_opportunities':42,'K1_regression_rows':54,'heldout_calls':0},'sequence_totals':totals,'bordered_ivp_work':bt,'max_independent_residual_over_tolerance':maxres,'max_relative_solution_error':maxerr,'max_independent_residual_disagreement':maxd,'max_ivp_metric_disagreement':a['max_ivp_metric_disagreement'],'timing':timing,'module_disposition':{'polynomial_action':'not activated; phi/exponential authority not generic shifted inverse','polynomial_resolvent':'not activated; no declared low-degree relation for historical L','invariant_module':'not activated; no validated full-space chart','low_rank_bordered':'actual native consumer, finite exact/residual success, not promoted on economy','separable':'actual control on exact periodic diffusion','CurrentW':'K1 regression 54 rows equal; adaptive variant adverse relative K1 on IMEX6 and sequences'},'decision':'Retain K1 fixed-L research opt-in where legal. K2 adaptive loses K1 benefits on correlated sequences and IMEX6, modest IMEX5 improvement only vs K1 not strongest structured control. Bordered finite exact solve succeeds but repeated same-error comparison loses original sparse direct and spectral. No new kernel selected; H2 consumes negative and constructive evidence, not an activated route.','handoff':'H2 consume T2/P2/K2 exact ports including unavailable values. K1 opt-in source in ancestor remains available as narrower research result. No claim that ARK43 plus backend is a genuinely new mixed stage integrator.','limitations':limitations}
write('MODULE_ABLATIONS.json',summary)
report=f"""# K2 terminal report: native kernel ablations and scoped-negative promotion

Consumed K1 exact parent {parent}, both ports checked. Fixed DAG.
Two new candidates only: Adaptive retained physical projection and exact
declared CSC tridiagonal/cyclic BorderedImexLinear. Existing K1 Transport,
reset GMRES, sparse direct and legal spectral are controls. Existing native
ARK43 driver, F+G, error controller and dense readout unchanged. No new
default/routing/release/holdout. Both new candidates opt-in.

## Theory and module consumption
THEORY.md derives cost inequality, complement screen and rank-2 Woodbury/
augmented Schur identities. EXACT.json proves asymmetric cyclic inverse and
augmented restriction in rational arithmetic; wrong corner, singular Schur,
nonnormal amplification and poor inherited projection witnesses.
Polynomial action/declared polynomial resolvent/invariant modules read
and deliberately not activated (wrong target or missing truthful full-space
relation/chart). Actual LowRankBorderedPreconditioner refactor/apply reused,
spectral declared zero-drift periodic line control, sparse symbolic
reuse and existing Current-W complement guard. No hidden assembly.
Bordered owns immutable CSC, rejects off-band nonzero, same-shift reuse,
current full-space residual before output commit; on factor/solve refusal
lazy same-W original sparse direct, residual verified again or typed failure.
Adaptive retains 2 columns, first RHS complement/live residual guard;
periodic rebase/refresh/reset and original native tolerance retained.

## Verification
Exact rational script passed. Native build succeeded. Four bordered tests
(asymmetric cyclic, zero RHS, wrong structure/stale shift, poor dominance
fallback, singular shift) and four projection tests passed. One adaptive
test passed after fixing test-only unsigned negation compile error; initial
log retained, execution source/binary unchanged. MathHarness 24/24 passed.
Tests after implementation, not RED/GREEN. Native subagent unavailable,
serial source review and independent exact/CSR verification. No whole
workspace release qualification. K1_REGRESSION.json checks 54 common
baseline/transport/direct deterministic process rows including actual
states, work and telemetry against immutable K1 data.

## Native shifted and full IVP ablations
33 sequence processes, 3300/3300 independent strict original-residual
checks, max residual/tol {maxres:.9g}, max relative solution error
{maxerr:.5e}; independent CSR discrepancy {maxd:.5e}.
Six families and 600 solves per primary arm; spectral only three legal
families, 300 solves. JVP totals baseline 24478, K1 transport 10517,
adaptive 18685. Adaptive reduces work vs baseline but loses K1: 16969
Arnoldi iterations vs 9193, half as many refresh actions but substantially
more iterations. Bordered 600/600 structured passes, 102 factor attempts,
600 residual applications, no fallback. Fixed L identity PC on GMRES;
zero actual PC calls, bordered uses factors as direct inverse, not PC
iteration. Original sparse direct and spectral counters do not require
additional true residual check. Same native contracts, not guard-equalized
kernel microbenchmark.
66 full native IVP rows, 61 success, 5 IMEX6 rtol=1e-9 incomplete at 10000
attempts (9997 accepted, 3 rejected per arm); no widening. 61 independent
metric rechecks, max discrepancy {a['max_ivp_metric_disagreement']:.5e}.
Bordered 18381 factor attempts, 91905 direct passes and residual checks
including the incomplete run, no fallback. Contract tests do exercise
fallback. Peak memory VmHWM pre-stdout whole process, not kernel-only
allocator accounting. 36/42 strict attained-error comparisons, best
under ceiling separate. Four error-selected repeat pairs with 2 warmups,
7 alternating blocks. No V2 qualification.
"""
for x in timing:
 report+=f"- {x['case']} {x['candidate_arm']}/{x['control_arm']}: time ratio {x['median_time_ratio']:.6f}, solve ratio {x['median_solve_ratio']:.6f}, attained E ratio {x['attained_error_ratio']:.9f}, peak RSS median KiB {x['median_candidate_peak_rss_kib']}/{x['median_control_peak_rss_kib']}.\n"
report+="""\n## Decision
COMPLETED_NEGATIVE_SCOPED; KERNEL_CANDIDATE unavailable, MODULE_ABLATIONS
available. No new kernel beats the strongest applicable control consistently
or at repeated same-error comparison. Adaptive is slightly faster than K1
on IMEX5 but worse on IMEX6; bordered is correct and fast vs Krylov but
not faster than strongest native direct/spectral in repeated tests.
Keep opt-in code and K1 scoped result, no activation. H2 may consume
constructive algebra and negative evidence. No automatic H2 execution.
"""
(p/'REPORT.md').write_text(report)
(p/'REPRODUCE.md').write_text(f"""# Reproduce K2
Original native execution source {r['source_head']}; executable SHA256
{r['binary_sha256']}. Test-only repair {test_head}. In isolated checkout
with existing vendor and Cargo.lock, Rust 1.94.1:
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-k2-20261203
vendor=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_k2
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p rodas5p-integrators --lib rdi_bordered_imex::tests -- --test-threads=1
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p rodas5p-integrators --lib current_w_projection::tests -- --test-threads=1
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p vigilode --example rdi_k2 -- --test-threads=1
PYTHONPATH=tools/mathharness_vigilode python3 -m unittest discover -s tools/mathharness_vigilode/tests -v
Python exact.py, run.py, analyze.py, timing.py in research/vigilode_rdi/K2.
run.py records actual pre/post source hashes and argv; 8GiB/120s per
process, campaign cap 300s, CPU0 and single-thread environment.
Use disposable checkout; scripts regenerate evidence. For original native
execution checkout exact source; test-only correction has no compiled
non-test change. Compare numerical/status/work fields not timing/RSS.
""")
stages={'R1':'THEORY.md and K1 exact evidence bottleneck','R2':'THEORY.md and SOURCE_PINS.json actual polynomial, invariant, lowrank, line, spectral and sparse consumers','R3':'ANALYSIS.json work/setup/refresh/fallback/peak RSS','R4':'THEORY.md two bounded variants, native adapter','R5':'EXACT.json Woodbury/augmented Schur identity and THEORY.md break-even','R6':'EXACT.json wrong structure, singular Schur, poor inherited space and nonnormal; tests fallback','R7':'RUNS.jsonl 3300 shifted solves and 66 IVP rows','R8':'MODULE_ABLATIONS.json scoped-negative selection; two variants within cap','R9':'THEORY.md and actual immutable CSC/current residual, K1 epoch contract','R10':'REPORT.md handoff to H2','C1':'SOURCE_PINS.json pinned sparse/spectral/PC/current-W','C2':'THEORY.md actual hot path, reused complement guard and lowrank factors','C3':'imex_rosenbrock.rs and rdi_bordered_imex.rs','C4':'PLAN.json pre-run commit 2066e962; two candidates no holdout','C5':'compiled native opt-in consumer and rdi_k2.rs actual full driver','C6':'BORDERED_TESTS.log 4/4, PROJECTION_TESTS.log 4/4, TESTS.log 1/1, HARNESS_TESTS.log 24/24','C7':'ANALYSIS.json 3300 strict residuals, 61 metric checks, K1 regression54','C8':'ANALYSIS.json and TIMING.json matched work/peak/time; native contract difference explicit','C9':'REPORT.md source review and exact permission/current residual, no hidden assembly','C10':'RESULT.json and MODULE_ABLATIONS.json; null kernel and retained evidence'}
write('RESULT.json',{'node':'K2','outcome':'COMPLETED_NEGATIVE_SCOPED','consumed_nodes':{'K1':parent},'scope':'Actual native adaptive physical basis and exact low-rank bordered shifted solves, finite valid numerical results but no new economic winner vs strongest supported native controls.','stages':{k:{'status':'DONE','evidence':v} for k,v in stages.items()},'ports':{'KERNEL_CANDIDATE':{'availability':'unavailable','reason':'Adaptive loses K1 economy on correlated sequences and IMEX6; bordered loses strongest direct/spectral in repeated same-error comparison. No new promotion; preserve K1 opt-in and both ablations.'},'MODULE_ABLATIONS':{'availability':'available','path':prefix+'/MODULE_ABLATIONS.json','sha256':digest(p/'MODULE_ABLATIONS.json')}},'limits':{'recipes':5,'native_candidates':2,'holdout_calls':0},'limitations':limitations,'actual_commands':['python3 research/vigilode_rdi/K2/exact.py','offline frozen cargo build --profile measurement -j4 -p vigilode --example rdi_k2','python3 research/vigilode_rdi/K2/run.py; analyze.py; timing.py','offline frozen cargo test --profile measurement -j4 -p rodas5p-integrators --lib rdi_bordered_imex::tests; current_w_projection::tests','offline frozen cargo test --profile measurement -j4 -p vigilode --example rdi_k2 (initial test compile failure, repaired)','python3 -m unittest discover -s tools/mathharness_vigilode/tests -v','K1 regression deterministic comparison'],'next_ready_after_record':['H2'],'automatic_execution':False})
write('COMPUTATION_MANIFEST.json',{'schema':'project-evidence','execution':r,'test_source':test_head,'source_pins':'SOURCE_PINS.json','environment':'BUILD_ENV.txt','checks':{'strict_residuals':3300,'ivp_metric_rechecks':61,'bordered_ivp_checks':91905,'K1_regression_rows':54,'bordered_tests':4,'projection_tests':4,'adaptive_tests':1,'harness_tests':24},'outputs':{n:{'sha256':digest(p/n),'bytes':(p/n).stat().st_size} for n in ['EXACT.json','RUNS.jsonl','ANALYSIS.json','TIMING.json','K1_REGRESSION.json','BORDERED_TESTS.log','PROJECTION_TESTS.log','TESTS.log','TESTS_INITIAL.log','HARNESS_TESTS.log']},'limitations':limitations})
files=[q for q in p.iterdir() if q.is_file() and q.name!='ARTIFACT_MANIFEST.json']+[root/example]+[root/'crates/rodas5p-integrators/src'/n for n in ['current_w_projection.rs','imex_rosenbrock.rs','lib.rs','rdi_bordered_imex.rs']]
write('ARTIFACT_MANIFEST.json',{'base':parent,'coordinator_base':coord,'source_commit':r['source_head'],'test_source':test_head,'files':{str(q.relative_to(root)):{'bytes':q.stat().st_size,'sha256':digest(q)} for q in sorted(files)}})
print('FINALIZE_OK',len(files),'artifacts',len(pins),'pins')
