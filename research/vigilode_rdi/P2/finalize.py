"""Close the finite scientific node only after the recorded checks exist."""
from pathlib import Path
import json,hashlib,subprocess,statistics
p=Path(__file__).resolve().parent;root=p.parents[2];prefix=str(p.relative_to(root))
parent='941bc2b09fccdeed5dc5f402c0d52832d4a482a1';coord='2208566a4d2f96fcc55da2e74ec64a579f463d14'
def read(n):return json.loads((p/n).read_text())
def sha(b):return hashlib.sha256(b).hexdigest()
def digest(q):return sha(Path(q).read_bytes())
def write(n,v):(p/n).write_text(json.dumps(v,indent=2,ensure_ascii=False)+'\n')
def git(*a):return subprocess.check_output(['git',*a],cwd=root)
a,r,plan,o,t=[read(n) for n in ['ANALYSIS.json','RUN_RECEIPT.json','PLAN.json','ORACLE.json','TIMING.json']]
assert a['planned_rows']==144 and a['statuses']=={'success':140,'incomplete':4}
assert a['metric_rechecks']==140 and a['supported_strict_count']==48
assert o['status']=='PASS_FINITE_ASSERTIONS' and (p/'oracle.exit').read_text().strip()=='0'
assert len(t['comparisons'])==3 and all(len(x['samples'])==7 for x in t['comparisons'])
assert r['raw_sha256']==digest(p/'RUNS.jsonl')
assert (p/'build.exit').read_text().strip()=='0'
assert '6 passed; 0 failed' in (p/'TESTS.log').read_text()
assert 'Ran 24 tests' in (p/'HARNESS_TESTS.log').read_text() and 'OK' in (p/'HARNESS_TESTS.log').read_text()
binpath=Path('/home/cosmosapjw/.cargo-targets/vigilode-rdi-p2-20261203/measurement/examples/rdi_p2')
assert digest(binpath)==r['binary_sha256']==t['binary_sha256']
pins=[]
for q in r['inputs']:
 b=git('show',r['source_head']+':'+q['path'])
 assert sha(b)==q['before']==q['after']==digest(root/q['path'])
 pins.append({'commit':r['source_head'],'path':q['path'],'sha256':q['before'],'bytes':len(b),'git_blob':git('rev-parse',r['source_head']+':'+q['path']).decode().strip()})
for name in ['research/vigilode_rdi/P1/COMMUTATOR_PROBES.json','research/vigilode_rdi/P1/PARTITION_CONTRACT.json','research/vigilode_rdi/H1/UNIFIED_STAGE_ALGEBRA.md','crates/rodas5p-integrators/src/frg_stage_dual.rs','crates/rodas5p-integrators/src/frg_inner_budget.rs','crates/rodas5p-integrators/src/frg_attempt.rs','crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs','crates/rodas5p-core/src/frg_imex_algebra.rs','crates/rodas5p-core/src/residual_gain.rs','crates/rodas5p-integrators/src/imex_rosenbrock.rs']:
 b=git('show',parent+':'+name);assert b==(root/name).read_bytes()
 pins.append({'commit':parent,'path':name,'sha256':sha(b),'bytes':len(b),'git_blob':git('rev-parse',parent+':'+name).decode().strip()})
for v in plan['consumed_ports'].values():assert digest(root/v['path'])==v['sha256']
write('SOURCE_PINS.json',{'files':pins,'execution_source':r['source_head'],'binary_sha256':r['binary_sha256'],'pre_post_hashes':'RUN_RECEIPT.json'})
v=[z for c in o['cases'] for run in c['records'] for z in run['readouts'].values()]
oracle_stats={'cases':2,'traces':4,'readouts':len(v),'max_reconstructed_disagreement':max(z['oracle_disagreement'] for z in v),'max_native_disagreement':max(z['native_disagreement'] for z in v if z['native_disagreement'] is not None)}
stats={}
for arm in ['uniform','weighted']:
 xs=[x for x in a['same_nominal'] if x['arm']==arm and x['supported']]
 stats[arm]={'supported_nominal_pairs':len(xs),'matvecs_not_increased':sum(x['matvec_delta']<=0 for x in xs),'iterations_decreased':sum(x['iterations_delta']<0 for x in xs),'matvec_delta_min':min(x['matvec_delta'] for x in xs),'matvec_delta_max':max(x['matvec_delta'] for x in xs),'single_sample_median_time_ratio':statistics.median(x['time_ratio'] for x in xs)}
 assert stats[arm]['matvecs_not_increased']==stats[arm]['iterations_decreased']==0
 assert a['by_arm'][arm]['supported_success']==24 and a['by_arm'][arm]['residual_rejections']==0
timing_summary=[{'case':x['pair']['case'],'candidate_arm':x['pair']['candidate'],'control_arm':x['pair']['control'],'target':x['pair']['target'],'error_ratio':x['pair']['pair']['ratio'],'candidate':x['pair']['pair']['candidate'],'control_data':x['pair']['pair']['control'],'median_time_ratio':x['median_ratio']} for x in t['comparisons']]
# Preserve labels, not duplicate the complete 21 timing blocks.
for item,x in zip(timing_summary,t['comparisons']):
 item['candidate_arm']=x['pair']['candidate'];item['control_arm']=x['pair']['control']
summary={'node':'P2','status':'FINITE_AFFINE_BUDGET_VERIFIED_CONTROLLER_NOT_PROMOTED','scope':'Fixed L, affine F, declared norm bounds; no nonlinear remainder or binary64 roundoff enclosure. Research only.','algebra':{'residual':'r=p_hat-(I-h gamma L)U_hat','delta_U':'R(delta_p+r)','delta_I':'(R-I)delta_p/gamma+Rr/gamma = h L delta_U+r/gamma','delta_E':'h A delta_U','block':'T delta_U=M r; M_ii=I, M_ij=aI_ij/gamma I','readout':'delta_y_nu=B_nu T^-1 M r+C_nu r','dual':'T^T z=B_nu^T ell, goal=z^T M r+ell^T C_nu r','majorant':'q_i <= sum beta_ij q_j + g ||r_i||2; beta=(d/gamma+h a k) max(abs(aI),abs(aE)); g=k(1/gamma+h a); omega_j=g backward_readout_weight_j','metric':'absolute L2 budget .05 sqrt(n) atol, lower bound on native component error scale; dense polynomial absolute coefficient envelope all theta','readouts':['main','embedded','signed defect','dense'],'allocation':'uniform and equal-cost weighted, min(original request, allocated cap); no relaxation; true residual check with current L; fallback if unavailable'},'oracle':oracle_stats,'runs':{'planned':144,'statuses':a['statuses'],'reference_rechecks':140,'supported_success':48,'historical_fallback_success':22,'strict_matches':a['strict_count'],'supported_strict_matches':48,'heldout_calls':0},'work':a['by_arm'],'same_nominal_comparison':stats,'timing':timing_summary,'decision':'Both candidate budgets produce no decrease in matvecs or iterations on any supported same-nominal pair; no same-error improvement over baseline and direct in measured representative comparisons. Retain original tolerances, no extra correction, no promotion. This is a bounded negative economic result, not a no-go theorem for looser or tighter gain formulations.','handoff':'H2 may consume exact raw recovery and direct residual term, readout-specific budget and scope. K1/K2 can address action/solve economy independently. Do not consume as activated controller.'}
write('ERROR_BUDGET.json',summary)
report=f"""# P2 terminal report: scoped-negative controller economy, constructive residual algebra

Consumed exact P1 parent and both ports. Original H1 stage map retained.
No production source modified, no release/default/routing change, no holdout.
The previous plan commit 0b666011 is consumed rather than overwritten.
The node executes two native research variants, uniform and weighted;
baseline original ARK43 with Current-W GMRES, and sparse direct reference arm.
DC sweep disabled because it changes equations. Actual adaptive native
driver, including accepted/rejected steps and dense interpolation, reused.

## Theory and independent check
THEORY.md derives native displacement residual feedthrough:
delta I=h L delta U+r/gamma. T delta U=M r, output=B T^-1 M r+C r.
Goal dual is T^T z=B^T ell; signed pairing includes z^T M r+ell^T C r.
No goal-only substitute for full-state error. Real arithmetic affine
majorant uses k>=||R||2, d>=||R-I||2, a>=||A||2 and backward q recurrence.
Dissipative L yields k<=1,d<=1; small nonnormal uses directed
ResidualGainWitness gain converted to L2. Reuses actual
allocate_transpose_stage_tolerances for four distinct readout weights,
including polynomial dense envelope. Existing RODAS heuristic eta weights,
sealed FRG witness/goal contexts, and inner budget native fallback traced.
Neither sampled commutator nor stale witness is accepted as authority.
ORACLE.json independent exact dyadic 10x10 block algebra on actual native
stage traces and deliberately injected residual. {len(v)} readouts from
four traces, exact goal pairings; maximum disagreement in reconstructed
readout {oracle_stats['max_reconstructed_disagreement']:.5e}, native
main/dense max {oracle_stats['max_native_disagreement']:.5e}.
Direct recovery term is required. Exact witness R=[[1/2,25],[0,1/2]]
illustrates nonnormal amplification; zero scalar goal can hide state error.

## Implementation and tests
Research example crates/vigilode/examples/rdi_p2.rs wraps existing
ImexStiffLinear only for the declared affine training models, calls native
MatrixFreeKrylovImexLinear at capped absolute tolerances, recomputes true
residual with current L (charged), and rejects if residual or total
budget exceeds threshold. On missing bound, original backend/tolerance.
No extra correction sweep. Stamp from stage-zero current application and
prepare_shifted; no cached gain across attempts. No arbitrary nonlinear or
time-dependent split. Ordinary binary64 residual and majorant, margin,
not a complete directed interval enclosure. The shifted 2x2 witness itself
uses existing directed arithmetic. The source is a research example,
not exposed as a production API.
Focused tests 6/6 (zero sensitivity, invalid tolerance, stale stamp/epoch,
fallback, rejected trial input unchanged and subsequent clean attempt),
MathHarness regression 24/24. Tests were written with implementation,
not observed RED->GREEN; no full workspace qualification. Existing
library warnings retained. Native subagent not available, serial
source review and independent exact reconstruction.

## Actual full-IVP results
144 runs, 140 success, 4 incomplete. All four incomplete are historical
IMEX-6 at rtol 1e-9, all arms reach predeclared-in-code max attempts
10000 (9997 accepted, 3 rejected); censored, no candidate-only failure.
48/48 supported candidate runs, 22 completed historical fallback rows,
fallback values match original baseline at same tolerance. 140/140
reference norm rechecks, max metric discrepancy {a['max_metric_disagreement']:.5e}.
Original H0 empirical reference proxy for IMEX5/6, exact manufactured
g(t) for affine/diffusion, 11 native dense observations, endpoint separate.
Uniform and weighted each 4989 budget attempts, 24945 current residual
checks, zero residual-check rejections. Max partial budget ratio
{a['by_arm']['uniform']['max_partial_budget_ratio']:.6f} and
{a['by_arm']['weighted']['max_partial_budget_ratio']:.6f}.
Tightened stages {a['by_arm']['uniform']['tightened_stages']} and
{a['by_arm']['weighted']['tightened_stages']}. No iterations or matvec
decrease in any 24 same-nominal supported comparison per arm.
Strict match 68/72 overall, 48/48 supported; 20 fallback matches do not
establish new candidate benefit. Strict selected by error only; best
under ceiling separate. Work includes new L actions and native GMRES
counters; witness setup flops separately recorded.
Three error-selected diagnostic paired timing comparisons, two warmups
per arm and seven alternating blocks; no V2 performance claim:
"""
for x in t['comparisons']:
 q=x['pair'];report+=f"- {q['case']} {q['candidate']} / {q['control']}, target {q['target']}: median ratio {x['median_ratio']:.6f}, attained E ratio {q['pair']['ratio']:.6f}.\n"
report+="""\n## Decision
DEFECT_CONTROLLER unavailable; ERROR_BUDGET available. No measured
economic support for either new controller at this scope. The conservative
absolute budget and no-relaxation design are intentional; this is not a
general theorem that output-sensitive budgets cannot improve economics.
Retain existing valid tolerance policy. The exact algebra and reusable
budget evidence are delivered to H2; no automatic new correction.
No K1/K2/H2/V1/V2 execution. All raw failures preserved.
"""
(p/'REPORT.md').write_text(report)
(p/'REPRODUCE.md').write_text("""# Reproduction
Primary native source 8a87e9b337df92eada4aecb7282ff6dec3e5bcb6.
Use isolated checkout, Rust 1.94.1, existing vendor and Cargo.lock.
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-p2-20261203
vendor=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_p2
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p vigilode --example rdi_p2 -- --test-threads=1
Run executable --diagnostic affine2 and --diagnostic nonnormal2 under CPU0,
8 GiB address-space, 120s; save DIAG_*.json. Python oracle.py, run.py,
analyze.py and timing.py in research/vigilode_rdi/P2. Single-thread env.
PYTHONPATH=tools/mathharness_vigilode python3 -m unittest discover -s tools/mathharness_vigilode/tests -v
run.py records actual pre/post inputs, executable hash, command and statuses.
Use disposable checkout: scripts regenerate outputs. Compare deterministic
numerical/status/work fields, not wall/process time or absolute paths.
""")
stages={'R1':'THEORY.md exact-stage contamination vs other errors and scope','R2':'THEORY.md and SOURCE_PINS.json actual allocator, raw recovery, witness, existing FRG goal and inner budget consumers','R3':'THEORY.md T/M/B/C block derivation; ORACLE.json','R4':'THEORY.md uniform/weighted and optional signed goal, separate readouts','R5':'THEORY.md dual and norm recurrence; exact rational goal checks','R6':'ORACLE.json nonnormal and zero-goal witness; TESTS.log stale epoch','R7':'DIAG_*.json, ORACLE.json and RUNS.jsonl actual residual data','R8':'ERROR_BUDGET.json selects null controller by work and timing','R9':'THEORY.md and rdi_p2.rs attempt-local caps all readouts, fallback','R10':'ERROR_BUDGET.json and REPORT.md H2 transfer','C1':'SOURCE_PINS.json locks ARK43, raw recovery, DC and witness','C2':'THEORY.md actual native source mapping; existing allocator and residual witness calls','C3':'rdi_p2.rs budget/caps/true residual, no relaxation, no extra corrections','C4':'PLAN.json pre-existing commit, 2 variants, caps and 6 cases','C5':'rdi_p2.rs compiled and actual adaptive native consumer, RUN_RECEIPT.json','C6':'TESTS.log 6/6 and HARNESS_TESTS.log 24/24; no RED/GREEN claimed','C7':'ORACLE.json 28 readouts; ANALYSIS.json 140 reference norm checks','C8':'ANALYSIS.json strict/ceiling and TIMING.json three paired comparisons','C9':'REPORT.md serial source/math review, no scalar-goal substitute; finite scope','C10':'RESULT.json, REPRODUCE.md, artifact manifest; backup receipt separate'}
limitations=['Affine F and fixed L with owner-declared analytical norm bounds only; no nonlinear remainder enclosure.','Ordinary floating-point true residual and scalar majorant; not complete binary64 interval certification.','Conservative absolute budget capped by original request; no loosening or new correction tested.','Four IMEX6 rows censored at 10000 attempts; historical nonlinear fallback is not candidate effectiveness.','Timing diagnostic one host, seven paired blocks, not V2.','Tests after implementation; no observed red-green cycle. Native subagent not run; serial review and independent oracle. No full workspace or release qualification.']
write('RESULT.json',{'node':'P2','outcome':'COMPLETED_NEGATIVE_SCOPED','consumed_nodes':{'P1':parent},'scope':'Actual native affine stage residual budget; exact block oracle and bounded work-precision comparison; retain original tolerances.','stages':{k:{'status':'DONE','evidence':v} for k,v in stages.items()},'ports':{'DEFECT_CONTROLLER':{'availability':'unavailable','reason':'No economy benefit on supported finite comparisons, and nonlinear/roundoff certification outside scope. Retain original native tolerance. Diagnostic implementation preserved.'},'ERROR_BUDGET':{'availability':'available','path':prefix+'/ERROR_BUDGET.json','sha256':digest(p/'ERROR_BUDGET.json')}},'limits':{'recipes':4,'native_candidates':2,'holdout_calls':0},'limitations':limitations,'actual_commands':['offline frozen cargo build/test --profile measurement -j4 -p vigilode --example rdi_p2','rdi_p2 --diagnostic affine2/nonnormal2','python3 research/vigilode_rdi/P2/oracle.py','python3 research/vigilode_rdi/P2/run.py','python3 research/vigilode_rdi/P2/analyze.py','python3 research/vigilode_rdi/P2/timing.py','python3 -m unittest discover -s tools/mathharness_vigilode/tests -v'],'next_ready_after_record':['K1'],'automatic_execution':False})
write('COMPUTATION_MANIFEST.json',{'schema':'project-evidence','execution':r,'source_pins':'SOURCE_PINS.json','environment':'BUILD_ENV.txt','oracle':oracle_stats,'outputs':{n:{'sha256':digest(p/n),'bytes':(p/n).stat().st_size} for n in ['ORACLE.json','DIAG_affine2.json','DIAG_nonnormal2.json','RUNS.jsonl','ANALYSIS.json','TIMING.json','TESTS.log','HARNESS_TESTS.log']},'limitations':limitations})
files=[q for q in p.iterdir() if q.is_file() and q.name!='ARTIFACT_MANIFEST.json']+[root/'crates/vigilode/examples/rdi_p2.rs']
write('ARTIFACT_MANIFEST.json',{'base':parent,'coordinator_base':coord,'source_commit':r['source_head'],'files':{str(q.relative_to(root)):{'bytes':q.stat().st_size,'sha256':digest(q)} for q in sorted(files)}})
print('FINALIZE_OK',len(files),'artifacts',len(pins),'pins')
