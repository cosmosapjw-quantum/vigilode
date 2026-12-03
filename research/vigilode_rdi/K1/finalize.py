from pathlib import Path
import json,hashlib,subprocess,statistics
p=Path(__file__).resolve().parent;root=p.parents[2];prefix=str(p.relative_to(root))
parent='cd5b293330b238322ab49acca40497a537f6d3e7';coord='3e2dce26d9b96b93d6897f5d47c2a3000d55d418'
def read(n):return json.loads((p/n).read_text())
def sha(b):return hashlib.sha256(b).hexdigest()
def digest(q):return sha(Path(q).read_bytes())
def write(n,v):(p/n).write_text(json.dumps(v,indent=2,ensure_ascii=False)+'\n')
def git(*a):return subprocess.check_output(['git',*a],cwd=root)
a,r,plan,t,ex=[read(n) for n in ['ANALYSIS.json','RUN_RECEIPT.json','PLAN.json','TIMING.json','EXACT.json']]
assert a['planned_processes']==72 and a['statuses']=={'sequence:completed':24,'ivp:success':44,'ivp:incomplete':4}
assert a['independent_residual_rechecks']==a['independent_strict']==a['independent_within_margin']==2400
assert a['ivp_rechecks']==44 and a['strict_count']==20
assert len(t['comparisons'])==3 and all(len(x['samples'])==7 for x in t['comparisons'])
assert r['raw_sha256']==digest(p/'RUNS.jsonl')
assert (p/'build.exit').read_text().strip()=='0'
assert (p/'RED.exit').read_text().strip()=='101' and (p/'GREEN.exit').read_text().strip()=='0'
assert '0 passed; 2 failed' in (p/'RED.log').read_text() and '2 passed; 0 failed' in (p/'GREEN.log').read_text()
assert '3 passed; 0 failed' in (p/'TESTS.log').read_text()
assert '4 passed; 0 failed' in (p/'PROJECTION_TESTS.log').read_text()
assert 'Ran 24 tests' in (p/'HARNESS_TESTS.log').read_text() and 'OK' in (p/'HARNESS_TESTS.log').read_text()
binpath=Path('/home/cosmosapjw/.cargo-targets/vigilode-rdi-k1-20261203/measurement/examples/rdi_k1')
assert digest(binpath)==r['binary_sha256']==t['binary_sha256']
pins=[]
for q in r['inputs']:
 b=git('show',r['source_head']+':'+q['path'])
 assert sha(b)==q['before']==q['after']==digest(root/q['path'])
 pins.append({'commit':r['source_head'],'path':q['path'],'sha256':q['before'],'bytes':len(b),'git_blob':git('rev-parse',r['source_head']+':'+q['path']).decode().strip()})
for name in ['research/vigilode_rdi/H1/UNIFIED_STAGE_ALGEBRA.md','research/vigilode_rdi/H1/LIMIT_MAP.json','crates/rodas5p-integrators/src/current_w_projection.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs','crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs','crates/rodas5p-integrators/src/rodas5p_lagged.rs','crates/rodas5p-integrators/src/stage_clients/krylov.rs','crates/rodas5p-krylov/src/shared_basis.rs','crates/rodas5p-krylov/src/gmres_staged.rs','crates/rodas5p-core/src/resolvent_transport.rs','crates/vigilode/examples/imex_adversarial_bench/peers.rs']:
 b=git('show',parent+':'+name)
 if name not in ['crates/rodas5p-integrators/src/current_w_projection.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs']:assert b==(root/name).read_bytes()
 pins.append({'commit':parent,'path':name,'sha256':sha(b),'bytes':len(b),'git_blob':git('rev-parse',parent+':'+name).decode().strip()})
for v in plan['consumed_ports'].values():assert digest(root/v['path'])==v['sha256']
write('SOURCE_PINS.json',{'files':pins,'execution_source':r['source_head'],'binary_sha256':r['binary_sha256'],'pre_post_hashes':'RUN_RECEIPT.json','changed_source_seams':['crates/rodas5p-integrators/src/current_w_projection.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs'],'baseline_source_parent':parent})
seq=a['sequence_summaries'];totals={}
for arm in plan['arms']:
 xs=[x for x in seq if x['arm']==arm];assert len(xs)==6
 totals[arm]={k:sum(x['work'][k] for x in xs) for k in ('jvp','matvecs','refresh_matvecs','iterations','pc_apps','solves','factors','orthogonalization_dots','orthogonalization_updates')}
 if arm!='direct':
  totals[arm].update({k:sum(x['telemetry']['reuse'][k] for x in xs) for k in ('prepares','rebase_calls','transported_columns','refreshed_columns','retained_same_shift','periodic_resets','ratio_resets')})
assert totals['baseline']['jvp']==24478 and totals['refresh']['jvp']==10829 and totals['transport']['jvp']==10517
assert totals['transport']['refresh_matvecs']==24 and totals['refresh']['refresh_matvecs']==336
timing=[]
for x in t['comparisons']:
 q=x['pair'];u,b=q['pair']['candidate'],q['pair']['control']
 timing.append({'case':q['case'],'candidate_arm':q['candidate'],'control_arm':q['control'],'target':q['target'],'attained_error_ratio':q['pair']['ratio'],'candidate':u,'control':b,'median_time_ratio':x['median_ratio'],'median_solve_ratio':x['median_solve_ratio']})
assert timing[0]['median_time_ratio']<1. and timing[1]['median_time_ratio']>1. and timing[2]['median_time_ratio']>1.
maxres=max(q['max_residual_over_tol'] for q in seq);maxerr=max(q['max_relative_solution_error'] for q in seq);maxd=max(q['max_residual_disagreement'] for q in seq)
limitations=['Only declared fixed L and identity PC; variable PC and changed J are theory/counterexample only; no automatic model epoch inference.','Transported images are approximate in f64; current residual is checked, not a certified forward-error bound.','Rank prefix retention may impair new directions, especially IMEX5; no posthoc tuning.','Four IMEX6 rtol 1e-9 rows censored at 10000 attempts, all arms.','Shift sequences intentionally correlated RHS and do not establish general IVP economics.','Same-host diagnostic timings, no V2, no G0 or release claim; sparse direct remains stronger on IMEX6.','Native subagent NOT_RUN, serial source review and independent exact/CSR checks; full workspace tests not run.','Initial PC rank witness selected accidentally collinear spans; corrected exact witness; initial example build missing peers import, repaired; logs preserved.']
cache={'node':'K1','status':'FIXED_L_RESEARCH_OPT_IN_ONLY','owner_contract':'explicit with_fixed_operator_shift_reuse; fixed L callback and physical coordinates within epoch; call invalidate_shift_reuse before operator/metric/PC/owner change','cache_key':['operator owner and epoch','physical coordinates and Euclidean metric','positive shift and current token','identity right PC','dimension'],'reset':['changed epoch (explicit invalidate)','nonfinite shift','zero shift','ratio outside [0.25,4]','every 16th prepare when populated','failed current image action'],'retention':'first min(rank,4) columns; cap8; n<=8192; transport periodically live refreshes on changed shift when age multiple of 8; same shift retains prefix; no cross-object storage','authority':'prior C=W_old V approximate; transport only proposal; actual live current W candidate and residual confirm exact exit/warm start; full native GMRES remaining tolerance unchanged; no forward error certificate','memory':'uses existing V/C/x/wx; no new vector buffers; fixed-size metadata added; observed retained projection and GMRES bytes unchanged in all six tested families','right_pc':'identity only in native K1; physical Z=P^-1 Q can survive PC change only with current image refresh and valid physical identity; coordinates Q alone not reusable','scope':'no automatic production activation; old default reset path remains; K2 may consume fixed-L opt-in and cache contract','limitations':limitations}
write('CACHE_CONTRACT.json',cache)
shared={'node':'K1','status':'AVAILABLE_SCOPED_FIXED_L_REUSE','source':'crates/rodas5p-integrators/src/imex_rosenbrock.rs','projection':'crates/rodas5p-integrators/src/current_w_projection.rs','exact':'EXACT.json','analysis':'ANALYSIS.json','timing':'TIMING.json','contract':'CACHE_CONTRACT.json','identities':{'resolvent':'R_s-R_t=(s-t)R_s J R_t','changed_J':'R_new(s)-R_old(t)=R_new(s)(sJ_new-tJ_old)R_old(t)','image':'C_s=(1-s/t)V+(s/t)C_t','qr':'C_s=QH, V_new=V H^-1, C_new=Q','projection':'x=V_new Q^T b; live residual mandatory'},'variants':['Refresh','Transport'],'counts':{'sequence_solves':2400,'strict_independent_residual':2400,'ivp_runs':48,'ivp_success':44,'ivp_incomplete':4,'strict_matches':20,'heldout_calls':0},'sequence_totals':totals,'sequence_pairs':a['sequence_pairs'],'max_independent_residual_over_tolerance':maxres,'max_relative_solution_error':maxerr,'max_independent_residual_disagreement':maxd,'max_ivp_metric_disagreement':a['max_ivp_metric_disagreement'],'timing':timing,'decision':'Transport (and live Refresh comparison) yields valid fixed-L reuse: all 6 correlated shift sequences reduce total JVP and single-sample kernel time; actual IMEX6 same-error GMRES economy improves. IMEX5 can lose, sparse direct wins IMEX6. Deliver optional research path to K2, no general promotion or G0 claim.'}
write('SHARED_RESOLVENT.json',shared)
report=f"""# K1 terminal report: shared physical stage space and scoped-positive reuse

Exact H1 parent {parent}, both H1 ports checked. No P/T branch consumption.
Fixed DAG unchanged. Two opt-in variants (live Refresh, affine Transport)
in actual MatrixFreeKrylovImexLinear and CurrentWProjection. Baseline
still resets each prepare. No main/default/routing/release change.
THEORY.md covers resolvent identities, physical basis/image distinction,
variable right-PC counterexample, nonnormal and singular cases, Cayley
factor comparison. Exact witness script initially chose a PC whose span
accidentally coincided; corrected finite witness, preserved failure note.

## Implementation and verification
Use old physical V and current image: C_s=(1-s/t)V+(s/t)C_t for immutable
fixed J, then reorthogonalize (V,C) jointly. Live refresh alternative
charges every W application. Only current true residual gives exact
exit/warm start, native GMRES remains final authority. Retain first four
rank columns, cap eight, ratio [1/4,4], periodic reset16, changed-shift
live refresh at age multiple of 8 in transport. Explicit invalidate
on any changed model/metric/coordinates; no automatic epoch detection.
Identity right PC only, no new preconditioner or hidden assembly.
No extra vector buffers, existing scratch reused. Existing
SharedBasis and CayleyTransport remain unchanged; actual consumers traced.
RED stub tests 0/2 then GREEN 2/2 using same native command.
Final projection suite 4/4, example tests 3/3 (permission, invalidation,
stale image mutation, zero RHS, bad shift ratio), MathHarness 24/24.
Other warnings preexisting; initial example import failure repaired.
No full workspace qualification. Native subagent not available; serial
source review plus independently implemented exact and CSR checks.

## Actual shifted-system experiment
Six families, twenty shift preparations, five RHS per shift, four arms:
2400/2400 successful and independently strict residual <= original tol.
Maximum residual/target {maxres:.9g}, max relative solution error {maxerr:.5e},
max independent CSR-vs-native row residual disagreement {maxd:.5e}.
Total JVP baseline {totals['baseline']['jvp']}, live refresh {totals['refresh']['jvp']},
transport {totals['transport']['jvp']}. Refresh actions 336 vs 24;
transported columns 312, same shift retained columns 72. Both variants
9193 Arnoldi iterations vs 22638 baseline. All six cases lower JVP and
single-sample kernel time vs baseline; actual PC calls zero. Retained
projection and GMRES vector bytes exactly same per case as baseline.
No end-to-end claim from correlated sequence alone.

## Adaptive IVP
Original IMEX5/6 RHS and independent H0 reference, same native ARK43
with original tolerances, 11 common dense outputs and endpoint.
48 runs, 44 success, four IMEX6 rtol=1e-9 incomplete at 10000 attempts
(9997 accepted, 3 rejected per arm). All failures retained; no widening.
44/44 independent relative L2 metric rechecks, max discrepancy
{a['max_ivp_metric_disagreement']:.5e}. Strict proxy-based same attained
error 20/24 comparisons. IMEX6 transport JVP reduced across all five
completed nominal tolerance rows; IMEX5 can lose. Strict pairing chosen
by attained errors only; best-under-ceiling kept separately.
Three paired comparisons, 2 warmups and 7 alternating blocks:
"""
for x in timing:
 report+=f"- {x['case']} {x['candidate_arm']}/{x['control_arm']}, target {x['target']}: time ratio {x['median_time_ratio']:.6f}, solve ratio {x['median_solve_ratio']:.6f}, JVP {x['candidate']['work']['jvp']}/{x['control']['work']['jvp']}, attained E ratio {x['attained_error_ratio']:.8f}.\n"
report+="""\n## Decision
COMPLETED_POSITIVE_SCOPED: both ports available for fixed-L K2 research.
Do not enable by default. Transport improves actual JVP economy on IMEX6
vs existing GMRES but is slower than sparse direct; IMEX5 is adverse.
No general solver improvement, G0 or V2 qualification. Only this
finite K1 node; no K2 or heldout execution.
"""
(p/'REPORT.md').write_text(report)
(p/'REPRODUCE.md').write_text(f"""# Reproduce K1
Native source {r['source_head']}; binary sha256 {r['binary_sha256']}.
Use isolated worktree, Rust 1.94.1, existing vendor and Cargo.lock.
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-k1-20261203
vendor=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_k1
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p rodas5p-integrators --lib current_w_projection::tests -- --test-threads=1
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p vigilode --example rdi_k1 -- --test-threads=1
PYTHONPATH=tools/mathharness_vigilode python3 -m unittest discover -s tools/mathharness_vigilode/tests -v
Python exact.py, run.py, analyze.py, timing.py from research/vigilode_rdi/K1.
Single-thread env, CPU0 and 8GiB/120s per process (run.py records argv
and pre/post source hashes). Use disposable checkout to avoid modifying
published evidence. Compare deterministic outputs/work, not timing fields.
""")
stages={'R1':'THEORY.md fixed W, physical space and PC convention','R2':'THEORY.md and SOURCE_PINS.json actual Current-W, physical GMRES, SharedBasis and Cayley consumers','R3':'THEORY.md separate shift invariance, image and inverse identity','R4':'THEORY.md live refresh, affine transport, optional Cayley polynomial action','R5':'EXACT.json rational identities, THEORY.md QR projection and live residual','R6':'EXACT.json nonnormal/singular/changed-J/PC counterexamples, stale mutation tests','R7':'RUNS.jsonl actual shifted and full IVP results; ANALYSIS.json independent CSR checks','R8':'SHARED_RESOLVENT.json finite positive fixed-L scope and negative comparator results','R9':'CACHE_CONTRACT.json explicit epoch/shift/metric/PC/memory lifetime','R10':'REPORT.md two ports for K2','C1':'SOURCE_PINS.json exact original Current-W and native IMEX identities','C2':'THEORY.md traced actual existing consumers and staged GMRES','C3':'current_w_projection.rs in-place rebase; no new vector buffers','C4':'PLAN.json pre-run 51454a47; rank8, retain4, 2 variants','C5':'imex_rosenbrock.rs actual opt-in and rdi_k1.rs full native integration','C6':'RED/GREEN logs, PROJECTION_TESTS.log 4/4, TESTS.log 3/3, HARNESS_TESTS.log 24/24','C7':'ANALYSIS.json 2400 independent strict residual checks, 44 IVP metric checks','C8':'ANALYSIS.json and TIMING.json charged JVP, PC, memory, setup, timing','C9':'CACHE_CONTRACT.json and REPORT.md serial review; immutable fixed-L contract and current residual','C10':'RESULT.json, REPRODUCE.md, artifact manifest; delivery separate'}
write('RESULT.json',{'node':'K1','outcome':'COMPLETED_POSITIVE_SCOPED','consumed_nodes':{'H1':parent},'scope':'Actual fixed-L identity-PC cross-prepare physical projection reuse, two finite native variants; valid current residual and scoped JVP/time gain; no general promotion.','stages':{k:{'status':'DONE','evidence':v} for k,v in stages.items()},'ports':{k:{'availability':'available','path':prefix+'/'+k+'.json','sha256':digest(p/(k+'.json'))} for k in ['SHARED_RESOLVENT','CACHE_CONTRACT']},'limits':{'recipes':4,'native_candidates':2,'holdout_calls':0},'limitations':limitations,'actual_commands':['python3 research/vigilode_rdi/K1/exact.py','offline frozen cargo test --profile measurement -j4 -p rodas5p-integrators --lib current_w_projection::tests::k1_ (RED/GREEN); final full projection test filter','offline frozen cargo build/test --profile measurement -j4 -p vigilode --example rdi_k1','python3 research/vigilode_rdi/K1/run.py','python3 research/vigilode_rdi/K1/analyze.py','python3 research/vigilode_rdi/K1/timing.py','python3 -m unittest discover -s tools/mathharness_vigilode/tests -v'],'next_ready_after_record':['K2'],'automatic_execution':False})
write('COMPUTATION_MANIFEST.json',{'schema':'project-evidence','execution':r,'source_pins':'SOURCE_PINS.json','environment':'BUILD_ENV.txt','checks':{'strict_residuals':2400,'ivp_metric_rechecks':44,'projection_tests':4,'example_tests':3,'harness_tests':24},'outputs':{n:{'sha256':digest(p/n),'bytes':(p/n).stat().st_size} for n in ['EXACT.json','RUNS.jsonl','ANALYSIS.json','TIMING.json','RED.log','GREEN.log','TESTS.log','PROJECTION_TESTS.log','HARNESS_TESTS.log']},'limitations':limitations})
files=[q for q in p.iterdir() if q.is_file() and q.name!='ARTIFACT_MANIFEST.json']+[root/'crates/vigilode/examples/rdi_k1.rs',root/'crates/rodas5p-integrators/src/current_w_projection.rs',root/'crates/rodas5p-integrators/src/imex_rosenbrock.rs']
write('ARTIFACT_MANIFEST.json',{'base':parent,'coordinator_base':coord,'source_commit':r['source_head'],'files':{str(q.relative_to(root)):{'bytes':q.stat().st_size,'sha256':digest(q)} for q in sorted(files)}})
print('FINALIZE_OK',len(files),'artifacts',len(pins),'pins')
