from pathlib import Path
import json
p=Path(__file__).resolve().parent
nodes=[]
def add(id,dep,title,hours,recipes,native,ports,seams,r,c,stop):
    rs=r.strip().split('\n');cs=c.strip().split('\n')
    assert len(rs)==len(cs)==10,(id,len(rs),len(cs))
    z=dict(id=id,depends_on=dep,title=title,limits=dict(wall_hours=hours,math_recipes=recipes,native_candidates=native),output_ports=ports.split(),code_seams=seams.split(),termination=stop,stages={k:[dict(id=f'{k}{i+1}',contract=s)for i,s in enumerate(a)]for k,a in [('R',rs),('C',cs)]})
    nodes.append(z)
add('H0',[],'Common baseline, corpus and consumed math',4,0,0,'BASELINE_LOCK ASSET_MAP CORPUS_LOCK','crates/vigilode/examples/imex_frg_unified_suite.rs crates/vigilode/examples/imex_adversarial_bench/main.rs research/imex_frg_20261202 research/imex_adversarial_20261203',"""
Authenticate latest IMEX-FRG commit/tree and closed dual-track state; preserve historical evidence.
Read actual internal/external benchmark source, summary and raw rows; literature scope for ARK order reduction.
Distinguish strict achieved-error interval matching from error-ceiling frontier; endpoint vs dense; derivative permissions.
Freeze independent new model descriptors and historical training cases before candidate runs.
Derive normalized trajectory error, uncertainty proxy and cost comparison; no tolerance equivalence.
Check dense-output failures and G0-8 ratios, compare commutator action independently.
Recompute historical representative raw ratios and execute independent reference checks.
Choose strong comparators per support, distinguish diagnostic timing and qualified claim.
Bind actual reference, source, output, work and resource contracts; preserve missing original cohort.
Close common baseline, no new method or heldout candidate runs.
""","""
Pin current solver and toolchain, immutable source and actual native comparison scope.
Trace native IMEX, DOPRI, RODAS, FRG, shared math consumers and exact code seams.
Implement bounded baseline pilot and independent reference with actual trajectories.
Freeze pilot ladder, repetitions, caps, CPU, memory and no new candidate.
Execute actual native baseline pilot; historical cases only.
Run focused metric/identity tests and affected build; distinguish failure from not run.
Compare independent reference and physical operator action, including nonzero PR deviation.
Recompute actual matched and ceiling results; preserve all missing/unmatched rows.
Review split, output, comparison and limitations once; no claim from hash checks alone.
Publish H0 ports, verified backup and next H1 only.
""",'Close with actual baseline evidence or explicit unavailable scope; no new solver.')
add('H1',['H0'],'Unified partitioned stage algebra',5,12,1,'UNIFIED_STAGE_ALGEBRA LIMIT_MAP','crates/rodas5p-core/src/frg_imex_algebra.rs crates/rodas5p-integrators/src/imex_rosenbrock.rs crates/rodas5p-integrators/src/dopri5.rs crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs',"""
Define regular identity-mass ODE y'=F+G and derivative permissions; autonomous and time-augmented cases.
Read primary GARK/partitioned Rosenbrock-W, ARK and DOPRI sources and existing exact coefficients.
Distinguish common K-stage ansatz from partition increments K_i^q, A^{qr}, Gamma^{qr}, b^q; exact J vs arbitrary W.
Explore shared-stage and partitioned DAG; avoid assuming W=0 implies DOPRI or W=J_G implies ARK.
Derive (I-h gamma_ii W_q)K_i^q=h f_q(t+c_i^q h,y+sum A_ij^{qr}K_j^r)+h W_q sum Gamma_ij^{qr}K_j^r; implicit ARK stages may require a separate stage type; linear G elimination only under stated assumptions.
Check h scaling, time augmentation, consistent abscissae, diagonal solves, zero partition and mass exclusion.
Compute rational small tableaux and exact linear noncommuting action; verify special-case coefficient maps.
Choose smallest graph IR capable of representing actual baseline methods; if exact maps fail, retain distinct typed nodes.
Define main/embedded/dense weights, residual and graph semantics; no invented order theorem.
Publish algebra and exact limit map to all three branches.
""","""
Pin DOPRI5, RODAS5P, ARK43 as baseline controls.
Map raw U convention and actual ARK stage representation to proposed IR.
Design typed StageKind explicit, linearly implicit, additive linear solve, output weights; proposed rdi_algebra.rs.
Lock one research evaluator, no public/default change.
Implement IR/evaluator with actual baseline coefficient import and explicit unsupported cases.
Test exact rational scalar, zero partition, malformed/cyclic graph, nonautonomous rejection and known coefficient maps.
Compare independent 2x2 noncommuting stage results and actual baseline outputs.
Measure evaluator overhead, stage counts and graph depth; no claim of new method.
Review units and semantic equivalence, preserve gaps.
Publish exact maps and executable evaluator.
""",'If one representation cannot express all methods, use typed graph variants, not false equivalence.')
add('T1',['H1'],'Construct mixed colored-tree tableaux',8,32,2,'TABLEAU_CANDIDATES ORDER_CERTIFICATES','crates/rodas5p-core/src/frg_imex_algebra.rs tools/mathharness_vigilode fixtures/rodas5p_coefficients_snapshot.json',"""
Set constructive goal p=4 then p=5 only if justified; no mandatory fifth-order success.
Read existing two-colored verifier and G2 negative, primary partitioned ROW/GARK conditions.
Separate exact-J colored trees from W trees with fat nodes; include time augmentation and embedded order.
Mutate actual A/Gamma/b/edges and common shift; enumerate at most 32 recipes, not method labels.
Derive mixed rooted-tree residuals through claimed order, independent W conditions and scalar noncommuting word checks.
Verify necessary vs sufficient conditions; exact rational or bounded numerical coefficients; reject unsupported stability claim.
Run finite CAS/MathHarness construction, including independent mixed-tree checks.
Choose <=2 admissible native candidates; null allowed; no repeat of killed G2 family.
Specify coefficients, estimator and actual causal graph; identify remaining proof obligations.
Pass candidate(s) and failed equations to T2.
""","""
Freeze ARK43/548, DOPRI and RODAS controls.
Extend actual frg_imex_algebra and MathHarness 0.2.0 only where necessary; new version on real code change.
Implement tree enumeration and coefficient residuals with independent fixtures.
Freeze recipe/implementation cap and training-only cases.
Implement selected coefficient evaluator/native stage consumer.
Test known coefficients, mixed condition corruption, exact W vs approximate W and malformed graphs.
Measure nonlinear/time-dependent manufactured order and noncommuting linear word expansion.
Record stage counts, solves, cost and proof gaps.
Review no scalar-only general order claim.
Publish candidate or null and exact evidence.
""",'Stop at finite recipe budget; retain partial equations, no additional search node.')
add('T2',['T1'],'Stiff stability and order reduction',6,16,2,'STIFF_TABLEAU STABILITY_REPORT','crates/rodas5p-integrators/src/imex_rosenbrock.rs crates/rodas5p-core/src/frg_imex_algebra.rs',"""
Use T1 candidate or existing ARK43 if null; target IMEX-6 weakness.
Read ARK stage order, weak stage order and PR primary literature.
Derive scalar R(z_E,z_I), stiff limits and distinguish matrix amplification.
Explore weak stage order, stiff accuracy, boundary forcing and bounded defect correction.
Derive PR defect using y'=lambda(y-g)+g' and noncommuting matrix analog; distinguish classical and uniform stiff order.
Check poles, imaginary axis, nonnormal amplification, boundary compatibility; sample is not A-stability proof.
Run independent lambda/h ladder, including fixed lambda and fixed h lambda regimes.
Choose correction only if error/work improves; <=2 native candidates.
Freeze main/embedded/dense formulas and stability scope.
Publish exact limitations to H2.
""","""
Pin ARK43/548 and sparse RODAS.
Map actual ImexRosenbrockWorkspace attempt and dense output.
Design bounded correction or WSO tableau; charge additional solves.
Freeze training PR and boundary ladders, no new holdout.
Implement selected native variant or existing baseline diagnostic.
Test singular shift, rejection atomicity, zero forcing, wrong coefficients.
Check PR and boundary PDE time convergence against independent reference.
Compare same-error work and wall; record stiff order vs classical.
Review no sampled stability theorem or hidden extra solves.
Publish stiff candidate or negative result.
""",'Do not add correction depth without evidence; null retains best existing method.')
add('P1',['H1'],'Partition geometry and noncommuting operators',5,16,2,'PARTITION_CONTRACT COMMUTATOR_PROBES','crates/vigilode/src/imex_spatial.rs crates/rodas5p-integrators/src/imex_rosenbrock.rs crates/vigilode/src/routing_a3.rs',"""
Define F+G=f exactly, fixed L+N vs nonlinear stiff partition and permissions.
Read pencil router and separable adapter, large sphere and 3D losses.
Define directional commutator h^2||[J_F,J_G]v||/||v||, numerical range and stiffness; not rigorous norm bound.
Explore fixed split, invariant/low-rank split, sampled action; no automatic partition from opaque RHS.
Derive preservation of sum and derivative/linearization consistency, including t dependence.
Check nonnormal counterexample, changing partition, near-zero direction and nonseparable operator.
Compute actual small matrix and PDE probes with measured cost.
Choose cheap diagnostic or abstain; do not infer legality from small sample.
Bind accepted-state epoch and invalidation, exact action permission.
Publish partition contract to P2/H2.
""","""
Pin existing declared split and pencil routing.
Trace ImexSplitProblem and nonlinear JVP, spatial adapters.
Design partition descriptor and charged probe, no hidden J assembly.
Freeze training cases and max 2 native variants.
Implement actual split consumer/probe; fallback original supported split.
Test missing derivative, wrong dimension, invalid declaration and zero norm.
Check F+G against original RHS and independent operator action.
Measure predictive value, false admission and total overhead.
Review sampled bound vs certified bound and physical conservation.
Publish usable probe or null.
""",'If probes fail economic test keep declared split, no new selector.')
add('P2',['P1'],'Defect propagation and transpose error budget',5,16,2,'DEFECT_CONTROLLER ERROR_BUDGET','crates/rodas5p-core/src/frg_imex_algebra.rs crates/rodas5p-core/src/residual_gain.rs crates/rodas5p-integrators/src/imex_rosenbrock.rs',"""
Define stage residual, partition error, local truncation and interpolation separately.
Read transpose stage sensitivity and actual defect sweep consumer.
For triangular stage linearization T delta=r, output error B delta=B T^-1 r; distinguish nonlinear remainder.
Explore uniform, weighted full-state budget and optional goal-only diagnostic.
Derive dual T^T z=B^T ell and sum z_i^T r_i; bound only under known norms/remainder.
Check stale W, nonnormal amplification, zero sensitivity and sign.
Compute independent small exact stage system and actual training residual.
Select correction/budget with measured total benefit, no forced adjoint.
Bind separate main/embedded/dense budget and fallback on unavailable bound.
Publish computational controller contract.
""","""
Pin existing linear tolerance and DC sweep.
Trace allocate_transpose_stage_tolerances and actual residual gain.
Design attempt-local budgets and true residual check.
Freeze max 2 native variants, correction cap and training inputs.
Implement actual adaptive stage budget consumer.
Test stale shift, zero sensitivity, invalid tolerance, fallback and output transaction.
Compare independent full-state error vs estimated residual contribution.
Measure extra transpose/JVP/solve and full IVP work-precision.
Review no goal-only substitute for full-state accuracy.
Publish controller or explicit null.
""",'No extra correction if no economic benefit; keep valid original tolerances.')
add('K1',['H1'],'Shared resolvent and physical stage space',5,16,2,'SHARED_RESOLVENT CACHE_CONTRACT','crates/rodas5p-core/src/resolvent_transport.rs crates/rodas5p-krylov/src/shared_basis.rs crates/rodas5p-krylov/src/gmres_staged.rs crates/rodas5p-integrators/src/imex_rosenbrock.rs',"""
Define W_sigma=I-sigma J and physical basis under right PC.
Read Current-W v2, physical GMRES, resolvent transport and actual consumers.
Distinguish common J/shift, invariant Krylov span and reusable inverse; no stale numeric authority.
Explore shared physical Z, shifted projection, polynomial action.
Derive R_sigma-R_tau=(sigma-tau)R_sigma J R_tau; for changed J use general inverse identity; recompute current images/residual.
Check variable preconditioner destroys naive shift invariance, nonnormal and singular cases.
Compute exact rational matrix and actual shifted training systems.
Select reuse with valid current operator identity and low overhead.
Specify epoch/shift/metric/PC/permission and memory lifetime.
Publish shared resolvent contract to K2.
""","""
Pin Current-W v2 and MatrixFreeKrylovImexLinear.
Trace shared_basis, gmres_staged and resolvent_transport actual call sites.
Design physical basis and current-W image refresh; proposed shared_resolvent.rs only if existing seam insufficient.
Freeze basis dimensions, max memory and <=2 variants.
Implement reusable workspace and current residual confirmation.
Test stale h/J/PC/epoch, rank breakdown, exact inverse and zero RHS.
Reconstruct true residual independently.
Measure actual JVP/PC applies, setup, memory and time.
Review no hidden assembly or stale authority.
Publish module and scoped reuse.
""",'If reuse fails keep current workspace; no repeat of same failed scheme.')
add('K2',['K1'],'Native kernel and backend economics',6,16,2,'KERNEL_CANDIDATE MODULE_ABLATIONS','crates/rodas5p-core/src/polynomial_action.rs crates/rodas5p-core/src/low_rank_bordered.rs crates/rodas5p-integrators/src/current_w_projection.rs crates/vigilode/src/imex_spatial.rs',"""
Choose measured bottleneck from K1.
Read polynomial, low-rank, invariant and separable actual consumer evidence.
Separate setup/apply/refresh/fallback and memory costs.
Mutate projection dimension, recurrence, restart or batched action.
Derive break-even C_saved>C_refresh+C_probe and true-residual condition.
Check wrong structure, poor PC and nonnormal counterexample.
Run actual stage and full-IVP training pilots.
Select <=2 useful kernels using actual MathHarness budget if alternatives exceed cap.
Bind backend-independent residual and source/shift invalidation.
Publish actual ablations to H2.
""","""
Pin sparse, spectral, PC reuse and Current-W v2.
Trace actual hot path and duplicate transforms.
Design minimal kernel change, reuse existing modules first.
Freeze candidate and training cap; no holdout.
Implement selected native consumer and explicit opt-in.
Test exact inverse, ill conditioning, nonnormal, poor PC and fallback.
Compare independent stage residual and trajectory.
Measure matched full-IVP work/peak/time; allocation diagnostic only.
Review actual call and no hidden work.
Publish winner or null and ablations.
""",'Do not activate dormant math solely because it exists.')
add('H2',['T2','P2','K2'],'Integrated adaptive RDI algorithm',8,16,2,'RDI_NATIVE_SOLVER FROZEN_CANDIDATE','crates/rodas5p-integrators/src/imex_exponential_fastlane.rs crates/rodas5p-integrators/src/imex_rosenbrock.rs crates/vigilode/src/imex_spatial.rs',"""
Consume actual three-track results including nulls; preserve independent scopes.
Read existing FrgCompositeWorkspace as switching control.
Define common state, time, partition, stage and error contracts.
Explore actual mixed stage graph and safe specialization; wrapper-only not novel algorithm.
Derive mixed step map, embedded/dense estimator and actual stage error propagation.
Check FSAL validity only for identical derivative/time/state/partition; rejected step invalidation and variable-step order.
Compute independent nonlinear/nonautonomous and noncommuting training examples.
Select simplest admissible integrated candidate or null.
Freeze accepted-state transaction, fallback and exact output semantics.
Lock one source/config before V1/V2; no holdout tuning.
""","""
Pin current DOPRI/RODAS/ARK43/548/composite.
Map actual facade and stage paths; proposed rdi_stage_engine.rs/rdi_adaptive.rs only if needed.
Design transaction and common engine with explicit permissions.
Freeze <=2 integrated training variants and one final candidate.
Implement actual mixed native step and adaptive driver, opt-in only.
Test rejection, FSAL invalidation, partition/shift change, dense output and fallback.
Verify independent trajectories and current residual.
Measure full cost vs simple switching and component ablations.
Review real mixed operation and scientific semantics.
Publish one frozen candidate or null.
""",'If no mixed method admissible, publish narrower kernel result; no false novelty.')
add('V1',['H2'],'Scientific validation',8,0,0,'SCIENTIFIC_VALIDATION SUPPORT_DOMAIN','research/vigilode_rdi/H2 docs/ssot/vigilode-rdi-20261203/CORPUS.json',"""
Authenticate frozen H2 source and scope.
Read proof status and existing order ladders.
Separate classical/stiff/dense order and spatial discretization.
Use all fixed new cases and registered historical regressions.
Derive exact linear/manufactured references and independent nonlinear reference ladder.
Check invariants, boundaries, nonnormal amplification and false success.
Execute independent reference and fixed-step ladders.
Classify observed vs proven order and reference floor.
State support domain and failures without posthoc tuning.
Close scientific decision.
""","""
Verify exact candidate and reference inputs.
Trace actual outputs, residuals and derivative counts.
Implement independent error and slope computation.
Freeze cases, h ladder and caps; no candidate change.
Execute fixed-step and adaptive science tests.
Check missing outputs, false success, singular shifts and numerical failure.
Evaluate stiff/dense order and conservation in declared scope.
Separate roundoff/reference floor from asymptotic regime.
Review claims once.
Publish all dispositions and support.
""",'No new search; retain unsupported and censored rows.')
add('V2',['H2'],'Adversarial work-precision',8,0,0,'WORK_PRECISION ECONOMY_VERDICT','research/imex_adversarial_20261203 tools/benchmarks/imex_adversarial crates/vigilode/examples/imex_adversarial_bench/main.rs',"""
Lock actual candidate and comparator scope.
Read 57-arm results, strongest native ARK548/SBDF3 and supported external peers.
Separate strict match and error ceiling; identical output clock.
Use same-backend comparisons first, external cross-backend separately.
Derive paired log ratio and hierarchical bootstrap, coverage and worst harm.
Check JIT/setup/thread/output and derivative fairness.
Verify independent reference and calibration ladder.
Freeze decision, no silent deletion of failed cases.
Preserve original G0 metrics and distinguish new corpus.
Close evaluation plan before runs.
""","""
Pin ARK548/SBDF3/ARK43/Current-W/composite and sparse as legal.
Authenticate SUNDIALS/Fortran/KenCarp versions; unavailable explicit.
Implement timing wrapper and independent strict matching.
Freeze 15 paired blocks, 3 warmups, caps and CPU isolation.
Execute candidate and strongest feasible controls, no retuning.
Preserve all failures, timeout, OOM and unsupported.
Verify full trajectory error and same physical problem.
Report wall/CPU/work/peak/depth/fallback and CI with coverage.
Review selection bias and timing authority.
Publish scoped economy verdict.
""",'No new candidate; incomplete coverage explicitly reported.')
add('Z1',['V1','V2'],'Finite integration and closure',3,0,0,'FINAL_DECISION REPRODUCIBLE_HANDOFF','research/vigilode_rdi/V1 research/vigilode_rdi/V2',"""
Read exact V1/V2 terminal results.
Compare with IMEX-FRG and original G0.
Distinguish new method, kernel and switching improvement.
Synthesize scoped positives, negatives and unresolved.
Explain measured cost mechanism without multiplying independent gains.
Remove unproved novelty/stability claims.
Check final comparison semantics.
Decide scoped outcome, no automatic release.
Bind reproducible handoff and support.
Terminate next=null.
""","""
Verify terminal commits and source.
Check native implementation and math correspondence.
Prepare support and reproduction commands.
No new large experiment or candidate.
Integrate compatible evidence only, no forced merge.
Run focused regressions only for changed code.
Publish claim/evidence matrix.
Preserve actual MathHarness version and ablations.
One practical final review.
Push, readback, backup, safe cleanup and close.
""",'Terminal, no automatic node addition or release.')
edges=[dict(source=d,target=n['id'])for n in nodes for d in n['depends_on']]
assert len(nodes)==12 and len(edges)==14
for n in nodes:
    (p/'nodes'/f"{n['id']}.json").write_text(json.dumps(n,indent=2)+'\n')
    t=[f"# {n['id']} | {n['title']}",'',f"Dependencies: {n['depends_on']}; limits: {n['limits']}",'','Code seams: '+', '.join(n['code_seams']),'','Ports: '+', '.join(n['output_ports'])]
    for k in ['R','C']:
        t+=['','## '+k+'1–'+k+'10','']+[f"- **{x['id']}** {x['contract']}"for x in n['stages'][k]]
    t+=['','## Termination','',n['termination'],'']
    (p/'nodes'/f"{n['id']}.md").write_text('\n'.join(t))
dag=dict(id='VIGILODE-RDI-v1.0',frozen=True,allow_new_nodes=False,node_count=12,edge_count=14,stage_count={'R':120,'C':120},waves=[['H0'],['H1'],['T1','P1','K1'],['T2','P2','K2'],['H2'],['V1','V2'],['Z1']],nodes=[{k:v for k,v in n.items() if k!='stages'}for n in nodes],edges=edges)
(p/'DAG.json').write_text(json.dumps(dag,indent=2)+'\n')
