"""Initial authored node contracts. Rendering is deterministic; not a research run."""
from pathlib import Path
import json
P=Path(__file__).resolve().parent
nodes=[]
def node(id,track,title,deps,hours,proposals,ports,scope,files,rs,cs,stop):
 assert len(rs)==len(cs)==10
 z={'id':id,'track':track,'title':title,'depends_on':deps,'limits':{'wall_hours':hours,'max_native_new_candidates':proposals,'max_theory_recipes':24 if id=='G2' else 12 if proposals else 0},'scope':scope,'code_seams':files,'output_ports':ports,'termination':stop,'stages':{k:[{'id':f'{k}{i+1}','contract':a,'sketch':b,'evidence':c}for i,(a,b,c) in enumerate(st)]for k,st in [('R',rs),('C',cs)]}}
 nodes.append(z)
node('B0','shared','Common work-precision baseline and consumed-math map',[],4,0,
 ['baseline_bundle','frozen_corpus','asset_map','benchmark_contract'],
 'Actual protected and released baseline pilots; bind new source/reference definitions and historical denominators. Do not run new holdout candidates or train on their outputs.',
 ['research/structured_routing/S04/actual01/RESULTS.json','research/vigilode_v03/N13/QUALIFICATION_MATRIX.json','crates/vigilode/examples/vr1a_matched_error.rs','crates/vigilode/examples/vr5a_mol_switch.rs','crates/vigilode/tests/uc_sphere_problems/mod.rs','docs/vigilode_vr0_original_mission_reset_20261129/MODULE_INVENTORY.json','research/vigilode_dual/nodes/B0/ (new)'],
 [
 ('Recover physical and algorithmic objective','Read original G0 lock, audit, S01–S04; distinguish U-form/R-JF and A assembly permission; keep original claims distinct.','One scope and comparator matrix.'),
 ('Authenticate references and reusable math','Bind exact source-lock files; map current consumer symbols for shared_basis, resolvent_transport, residual_gain, polynomial_action, peer and adjoint.','Asset map with present/missing, native consumer, actual prior ablation.'),
 ('Define common error and timing','E=max_{i,k}|u-u_ref|/(a_k+|u_ref|); d proxy; match interval and output schedule, wall vs CPU, causal depth vs throughput.','Executable metric definitions and no hidden tolerance equivalence.'),
 ('Design discriminating training','Use only existing S01–S04 and specified B0 pilots; include exact/weak/nonlinear/nonnormal and strong baseline.','Locked training list, no holdout outcomes.'),
 ('Derive model/reference identities','Construct face incidence A=-B^TGB-rho I, exact exponential for linear G rows; manufacture known state for order control, independent nonlinear reference.','Equations, IC/BC, units and source representation.'),
 ('Check indexing and derivative permissions','Backward-scaled matrix action, boundary/seam, exact same input, RHS-only vs JVP/AD; no explicit J in G candidate.','Independent small action/reference check.'),
 ('Run lightweight reference and metric check','Verify existing archive reference arrays and calculate test pair error bands; inspect old original G0 corpus availability.','Actual numeric check, missing authority explicitly named.'),
 ('Freeze admissible comparison scopes','Set baseline function, output, derivative/host/limits and whether historical original G0 can be executed.','No row removed, new vs observed data separated.'),
 ('Specify consumer and work ledger','Use same native entry across arms when possible; classify setup/teardown, cache, speculation and fallback.','Shared JSON benchmark contract.'),
 ('Close theory scope','Freeze all descriptor/source inputs and candidate-independent metric.','frozen_corpus with exact generator and seed; unresolved reference listed.')
 ],
 [
 ('Run baseline preflight','Same Rust source/toolchain, fresh target or verified rebuild, record actual host cores and limits; baseline no mutation.','Build/command receipt.'),
 ('Map actual callable seams','Locate protected sequential JF and current P2/PC; trace source not names. Connect exact released supported banded path for A.','Symbol→consumer map.'),
 ('Implement benchmark wrapper','Export real endpoint/output and counters, stage depth if measured; independent reference path; return typed statuses.','Runnable script and structured records.'),
 ('Freeze work partitions','Separate training/reference/holdout; create per-node immutable handoff; two tracks cannot write same output.','Corpus and run manifest.'),
 ('Execute specified baseline pilots','B0 registered S04 controls and analytic pilots; actual work-precision ladder on protected and relevant released paths.','Raw outcomes with caps, no candidate runs.'),
 ('Check wrapper correctness','Known analytic solution, intentional wrong derivative/pattern diagnostic, same requested clock, finite error.','Focused tests and command exits.'),
 ('Validate physical references','Compare independent action and reference ladder, keep unqualified proxy cases unresolved.','Reference residual/error evidence.'),
 ('Extract bottleneck measurements','Time actual phases if low overhead; report counter and time separately; no forced profile repeated if existing exact evidence.','Training cost table with measured context.'),
 ('Bounded review','Verify actual source and no unapproved feature/permission changes; inspect known audit failure modes.','Concrete findings resolved or recorded.'),
 ('Publish baseline ports','Commit and push B0; coordinator reads exact result; set A1 and G1 ready even if optional baselines absent.','baseline_bundle, frozen_corpus, asset_map, benchmark_contract.')
 ],'Cap or unresolved baseline: preserve actual pilots, mark affected downstream comparisons censored; do not reopen historical audits.')
node('A1','routing','Mechanism-aware structural features and falsifiable cost models',['B0'],3,2,
 ['feature_contract','routing_candidates','training_costs'],
 'Build useful low-cost selection features from actual graph and backend work, not a refit of S03 to its observed failures. Compare fixed, simple, and abstaining policies on training only.',
 ['crates/vigilode/src/spatial.rs','crates/vigilode/src/spatial/preconditioner.rs','crates/rodas5p-core/src/sparse_direct.rs','crates/vigilode/src/unified/mod.rs','research/structured_routing/S01–S04/','research/vigilode_dual/nodes/A1/ (new)'],
 [
 ('State actual A decision problem','Domain=(mass, geometry, pattern permission, declared PC, output). Select supported arm minimizing complete cost, not merely dimension.','Finite arm set incl banded/sparse/P2/PC-reuse/S04 and abstain.'),
 ('Reuse prior evidence without relabeling','Audit sphere banded vs sparse 6.9–13.2x; S03 complex selector failed; S04 exact wins, weak mixed. Read actual counters.','Training evidence and limits; no reuse as independent trials.'),
 ('Separate mathematical and economic features','Graph separator fill proxy not actual faer fill; K spectrum bounds state/shift-dependent; measure transform/JVP time; distinguish symbolic vs numeric factor.','Feature definitions and data availability.'),
 ('Generate actual policy alternatives','Simple K=1/dimension; two-stage legality + cost range abstention; feature model from actual work and optional one cheap action.','At most 12 recipes, <=2 native consumers; no generic complex-selector resurrection.'),
 ('Derive cost inequalities','C_sparse=C_sym+N_att(C_assembly+C_factor+8C_tri), C_PC=C_setup+sum stage(N_J C_J+N_P C_P+C_orth); include rejection, probes and warm/cold.','Predicted break-even and uncertainty intervals.'),
 ('Check failure of simplistic predictors','Same n different graph, strong reaction despite K=1, nonnormality and h changing; counterexample where cheap feature is not informative.','Source-grounded falsification, exact scope.'),
 ('Run measured-feature calibration','On B0 training, compare actual symbolic fill if exposed, cheap separator, coefficient stats, operator/PC sample cost; no holdout.','Actual feature costs and prediction residuals.'),
 ('Select bounded search','Use MathHarness actual scarce candidate selection only when >budget; compare to simple rule with charged cost, keep abstention.','Frozen recipes or null with reason.'),
 ('Specify policy computation','Predicted interval cost [L,U], select only if U_a+probe < L_baseline by material margin; otherwise baseline.','Input/output and permission contract, explicit baseline.'),
 ('Close model selection','Bind training IDs and feature map; no look-ahead from A4 or G.','feature_contract/routing_candidates ready.')
 ],
 [
 ('Baseline arm matrix','Use B0 and exact historical supported arm comparison; include simple route and strongest fixed feasible arm.','Comparator identity.'),
 ('Trace native costs','Use sparse_direct symbolic/numeric reports and stage PC counter. If unavailable, instrument minimal scoped counter.','Actual consumed fields, no fabricated fill.'),
 ('Implement feature extraction','Proposed A1 research module derives dimension, bandwidth, geometry, coefficient variance, shift, setup/callback cost; invalid declarations refuse.','Runnable cheap extractor.'),
 ('Budget training','Fixed max 12 recipes and 2 native variants, group by geometry, include cost of extraction.','Frozen training protocol.'),
 ('Implement selection candidates','Use measured ranges plus abstain; no dynamic facade default, no actual holdout yet.','Real example consumes result.'),
 ('Test legality and cost ties','Bad/missing pattern, unsupported PC, zero norm, insufficient features -> valid fallback, not panic or fake speedup.','Red/green or actual focused tests.'),
 ('Compare measured physical routes','Use same physical model/action and outputs; check candidate numerical parity or achieved error.','Matched training rows.'),
 ('Assess economy','Paired CPU/wall, feature overhead, worst-case regret vs simple and strongest fixed.','All observations incl censored, no class penalty.'),
 ('Review causality','No training on held-out inputs/outcomes; feature available at decision time; actual comparator supported.','One risk review.'),
 ('Publish ports','Commit tested extractor and candidate specs, no default change.','feature_contract, routing_candidates, training_costs.')
 ],'If feature model gives no material incremental utility, preserve simple/abstain; A2 uses actual backend economics rather than adding complexity.')
node('A2','routing','Structure-conditioned backend economy and bounded reusable probes',['A1'],6,2,
 ['backend_candidates','cost_surface','native_probe_contract'],
 'Test real backend internals on structurally distinct training problems; optimize one/two concrete mechanisms, not extra classifier parameters. A4 untouched.',
 ['crates/vigilode/src/spatial/separable.rs','crates/vigilode/src/spatial/longitude.rs','crates/vigilode/src/spatial/preconditioner.rs','crates/rodas5p-integrators/src/stage_clients/sparse_lu.rs','crates/rodas5p-core/src/sparse_direct.rs','crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs'],
 [
 ('Choose cost mechanism','A1 determines one/two seams: symbolic/numeric factor reuse vs source-aware exact separable fast exit or bounded one-stage probe.','Measured motivation, no blanket zero heap.'),
 ('Reuse correct structured algorithms','Read UC-C3/C5/C6 and S04; inspect existing line solver, periodic Fourier/sphere separable, coloring and pattern contract.','Actual source consumer and applicability.'),
 ('Bind shift and graph','W=zI-J, numeric factor depends on shift/J; symbolic graph reuse only fixed correct pattern. PC accuracy depends on current W and state.','Exact reuse/invalidation conditions.'),
 ('Construct candidate variants','Actual graph-informed sparse path or cached fixed-symbolic assembly; one live stage probe with reusable result vs no probe. Prefer existing modules.','<=12 screened structures, <=2 native candidates.'),
 ('Derive cost of reuse','C_saved=repeat setup minus recheck+storage; probe charged even if refusal. Residual r=b-Wx at current shift, no stale numeric authority.','Concrete cost and residual equations.'),
 ('Check adverse domains','Pattern alias/incorrect JVP, changing h/epoch, nonseparable reaction, pole/seam, invalid PC shift.','Negative controls with typed distinctions.'),
 ('Pilot actual stage economics','Use A1 training and B0 controls, not A holdout; separate prep, apply, assembly, actual action and fallback.','Actual work counters and timings.'),
 ('Select only useful mechanisms','Use contextual paired vectors; if no candidate beats strong route keep original; no forced code changes.','Scoped choice or null.'),
 ('Specify reusable state','Immutable source/pattern, attempt-local numeric state, stage receipt and actual residual. Define memory cost/invalidations.','native_probe_contract.'),
 ('Close theory','Keep mathematical admissibility and measured utility separate.','Computational handoff to C stages.')
 ],
 [
 ('Freeze ablation baseline','Old sparse greedy + current path; P2/PC-reuse and S04 exact route as applicable; use identical model.','Exact native arm list.'),
 ('Map backend code','Locate symbolic prepare/factor/apply and actual separable inverse; do not duplicate already working modules.','Source seams and affected tests.'),
 ('Design reusable probe','At most one charged live stage action, retain valid numerical result only for exact attempt; no three cold prefix solves.','Data and error ownership.'),
 ('Set experiment caps','Pilot shapes from S01–04 and existing UC small grids; resource-bound; all declared cases retained.','Locked calibration, caps.'),
 ('Implement one/two candidates','Native consumer with actual shift checks, accounting and baseline fallback; no default change.','Runnable path or diagnosed no-candidate.'),
 ('Verify native behavior','Focused existing sparse/PC contracts, stale h/epoch and wrong dimension; exact matched source action.','Actual build/tests.'),
 ('Check physics','Periodic/Dirichlet/sphere conservation or decay, reference outputs; no false continuum claim.','Independent numerical comparisons.'),
 ('Measure full economics','Full adaptive including probes/setup/fallback; compare old/new and strongest feasible arm.','Cost surface and scoped Pareto.'),
 ('Review actual use','Confirm optimization called in measured binary; memory/accuracy trade-off documented.','One source+result review.'),
 ('Publish ports','Retain winners and useful negative evidence; do not change A4 lock.','backend_candidates, cost_surface, native_probe_contract.')
 ],'If no economic benefit, native candidate null and A3 uses tested existing backend plus simple policy; no new node.')
node('A3','routing','Explicit causal routing consumer and transaction-safe abstention',['A2'],4,2,
 ['router_candidate','route_contract','router_regressions'],
 'Implement a minimal opt-in public/research routing consumer; only legal supported arms, charge decision and fallback. No published default change.',
 ['crates/vigilode/src/unified/mod.rs','crates/vigilode/src/solve.rs','crates/vigilode/src/selection/frontend.rs','crates/vigilode/src/spatial.rs','crates/vigilode/tests/uc_p3_front_door_adapters.rs'],
 [
 ('Define user-visible semantics','Opt-in policy receives Problem, options, descriptor, output; returns route and reason or supported fallback; caller declaration contract explicit.','Interface decision.'),
 ('Inspect existing adapter','UC-P3 release endpoint/switching adapters and unsupported surface; versioned preview migration.','Exact supported entries.'),
 ('Causal decision boundary','No reference or future endpoint used for choosing, no silently assembled J in JVP-only declaration; output semantics unchanged.','Permission table and actual feature availability.'),
 ('Explore minimal selection','Static feature range, optional one reusable probe from A2; abstain if ambiguous; no complex fit without training value.','One/two native designs.'),
 ('Derive switching economics','C_policy=C_feat+C_probe+C_setup+sum C_attempt+C_rollback; same output clock and accepted-state transaction; restart cost explicit.','Cost conservation identity.'),
 ('Audit contract','Wrong pattern/JVP is caller violation, finite checks not proof; reject unsupported mass/BC/events; no accepted history overwritten.','Adversarial test cases.'),
 ('Check model handoff','Replay A2 training with policy inputs only; verify selector choice and exact fallback disposition.','Actual deterministic selection results.'),
 ('Choose smallest viable consumer','Opt-in accepted if semantics and actual economy in scoped training; otherwise retain fixed-route explicit consumer.','Frozen A4 candidate or null.'),
 ('Finalize interface sketch','RoutingDecision{arm,reason,feature_cost,permission}; return ordinary Solution and work; preserve typed failures.','Route contract.'),
 ('Close theory','Separate endpoint support from dense/events; no claim of global routing.','A4 candidate source/input contract.')
 ],
 [
 ('Freeze strongest controls','Fixed simple rule, released supported route, P2/PC-reuse/sparse as applicable; no unfair opaque RC2 comparator.','Baseline list.'),
 ('Map public flow','Use existing unified registry/solve adapters, explicit entry, not a duplicate facade.','Files/signatures and affected contracts.'),
 ('Implement transaction logic','Validate declarations before callbacks; probe belongs to current attempt; on fallback restart from valid accepted state and charge all.','Minimal algorithm.'),
 ('Lock training runs','No A4 rows; scope and exact candidate identity before measurement.','Bounded input list.'),
 ('Add actual route consumer','Opt-in builder/method only if justified; otherwise explicit research example; no default routing mutation.','Runnable Rust consumer.'),
 ('Test refusal and parity','Missing/invalid pattern, unsupported preconditioner, bad shift, identical output clock, cold/retained fallback.','Focused red-green and affected adapter tests.'),
 ('Verify model outputs','Independent reference and stage residual where changed; same accepted/output semantics across backend.','Numerical correctness scoped.'),
 ('Compare charged policy','Measure actual policy path, not simulate oracle; compare simple and best fixed; retain failures.','Training report and fixed candidate.'),
 ('Review interface','No public stability promise, no wrong JVP detection theorem, no default promotion.','One review and migration notes if relevant.'),
 ('Publish ports','Pin candidate build/source/config for A4, no new training after holdout starts.','router_candidate, route_contract, router_regressions.')
 ],'If no candidate, freeze existing best explicit route/simple baseline, A4 records no new router rather than manufacturing a positive result.')
node('A4','routing','Frozen routing work-precision and support-scope decision',['A3'],8,0,
 ['routing_holdout','support_scope','routing_verdict'],
 'Actual fixed policy evaluation on all 8 new models x2 targets and applicable historical regression rows; no candidate retuning.',
 ['docs/ssot/vigilode-dual-20261202/CORPUS.json','research/vigilode_dual/nodes/A3/RESULT.json','crates/vigilode/examples/vr5a_mol_switch.rs','crates/vigilode/tests/uc_sphere_problems/mod.rs'],
 [
 ('Lock candidate and hypothesis','Use A3 exact candidate or null, all new A rows, historical regression distinct.','Immutable run identity.'),
 ('Confirm strong comparators','Use RC2 supported banded path where legal, published preview sparse and current P2/PC-reuse; simple actual policy.','Comparable arm set.'),
 ('Define supported output scope','Endpoint and schedule subset, declare unavailable instead of silently changing output.','Per-row support matrix.'),
 ('Freeze uncertainty method','Match band, calibration ladder, paired repeats, per-family coverage and regret; no posthoc selection.','Fixed analysis code.'),
 ('Derive economic estimands','Log paired ratios, per-case median, cohort median/geomean, max harm; reference proxy uncertainty and censoring.','Explicit estimands.'),
 ('Check references independently','Source face action, exact linear eigenmode/independent nonlinear integration and boundary weights.','Authority or refusal per row.'),
 ('Execute small consistency check','Only already locked candidate/controls; no using results to change recipe.','Calibration diagnostic.'),
 ('Set decision rules','Report practical gain with uncertainty and support/nonregression; no universal threshold for research.','Claim-specific admission.'),
 ('Bind full campaign','Same hosts, wall and CPU, setup, fallback; no hidden allocation requirement.','Complete fixed protocol.'),
 ('Close theory','No future outcomes altered by plan; no extra node.','A4 execution specification.')
 ],
 [
 ('Verify exact candidate','Authenticate A3 and B0 locks, no source changes other than pure runner if needed.','Source and binary identity.'),
 ('Map all rows','A new 16 rows, historical 24 MOL+6 general+4 sphere where supported; retain missing, 21 diagnostic separate.','Denominators.'),
 ('Build independent reference','Tightened ladder and physically correct action; existing certified/historical data reused if identical.','Reference status/bytes.'),
 ('Allocate bounded runs','Up to 7 nominal tolerances, 15 paired blocks, 3 warmups, predeclared caps.','Run manifest.'),
 ('Execute locked arms','Actual native paths, record all successes/failures and charged work.','Raw runs.'),
 ('Check source and outputs','Independent metrics, baseline semantics, no stale binary or hidden work.','Actual test/log check.'),
 ('Evaluate physics','Mass/decay, boundaries, time vs space error; no promotion of original spatial failure.','Scoped scientific results.'),
 ('Compute work-precision','Matched paired ratios and coverage, compare simple/strong baseline; censored not evidence.','Routing holdout table and uncertainty.'),
 ('Review release scope','Separate experimental support, real defects, unresolved RC2 regression and performance claim.','One verdict review.'),
 ('Publish terminal A ports','No default/release, send all results to Z1 including nulls.','routing_holdout, support_scope, routing_verdict.')
 ],'Close positive/negative/inconclusive with all rows; no tuning or follow-on node after A4.')
node('G1','g0','Physical-coordinate Krylov economy and exact separable fast exit',['B0'],6,2,
 ['native_kernel_candidates','stage_economy','krylov_contract'],
 'Carry S04 exact fast exit forward, test S05 physical-coordinate GMRES accumulation on generic stiff and separable/nonseparable training; preserve JVP-only and original stage thresholds.',
 ['crates/rodas5p-krylov/src/gmres_staged.rs','crates/rodas5p-krylov/src/gmres_into.rs','crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs','crates/rodas5p-integrators/tests/s04_defect_contracts.rs','crates/rodas5p-integrators/tests/uc_mf_preconditioner_slot_contracts.rs'],
 [
 ('Target measured work','S04 reduced Arnoldi columns but sometimes increased inverse and JVP work. Target repeated inverse maps at restart/final recovery, not more stationary steps.','Actual operation anatomy from S04.'),
 ('Reuse existing arithmetic','Read ReuseConfirmed and native column-tested GMRES, current-W projection, shared basis; preserve S04 exact fast exit as comparator.','Call trace and shared data structures.'),
 ('Bind right coordinate','q_j Arnoldi direction, z_j=P_h^-1 q_j, W_h z_j; physical U and right v correspond for fixed linear P_h^-1.','Explicit scaling/current attempt assumptions.'),
 ('Construct alternatives','Store physical Z basis, accumulate physical update directly; alternatively fused batched Z updates or bounded memory reuse. Keep <=2 native variants.','Candidate recipes with actual operations.'),
 ('Derive true residual contract','U_new=U_start+Z y, r=b-W_h U_new; exact linear equivalence to P_h^-1(v_start+Qy), floating not bitwise. Savings per restart/final inverse, cost n*m storage/updates.','Proof and cost formula.'),
 ('Adversarial mathematical checks','Wrong shift, changing P, zero RHS, nonnormal W, rank breakdown; exact residual always original threshold, no recycled stale images.','Counterexamples and fallback semantics.'),
 ('Pilot exact arithmetic','Small rational W,P,b and ill-conditioned fixture; compare both coordinate forms and actual rounded residual.','Independent numeric/algebraic evidence.'),
 ('Select bounded proposals','Use MathHarness internal genome: physical accumulation, retained basis size, confirmation accounting. Use actual budgeted choice if distinct alternatives >2.','Frozen candidate(s), no fake UCT reward.'),
 ('Specify native seam','Staged GMRES accepts physical image from counted right PC apply; cache Z once, reconstruct U and recheck live W. Keep original kernels as controls.','Exact field and callback contract.'),
 ('Close theory','Choose memory cap before data; no assumed zero heap; exact fast path vs nonseparable benefit separated.','krylov_contract.')
 ],
 [
 ('Freeze native controls','P2, PC, PC-reuse, S04 DC1/DC2 and proposed kernel(s); equal threshold, same controller.','Pinned comparator build/config.'),
 ('Trace actual loops','gmres_staged column/cycle correction, RightPreconditionedOperator state and preconditioner counters; identify current duplicated applies.','Minimal affected path.'),
 ('Design storage and restart','Retain Z vectors of actually performed applications; reuse only current prepared shift/operator; charge allocation and fallback.','Workspace lifetime and exact work accounting.'),
 ('Budget training','S04 cases plus B0 generic pilot; two candidate implementations max, no G4 holdout.','Frozen finite protocol.'),
 ('Implement candidate','Opt-in native workspace/kernel, direct physical accumulation and actual residual, original zero-start/cold fallback.','Real consumer, no new default.'),
 ('Test native behavior','Red test on repeated PC count; exact inverse, nonnormal/poor PC, zero RHS, changed h/state/clone, actual callback refusal.','Focused red-green and UC regressions.'),
 ('Validate actual stage/trajectory','Independent raw-U residual reconstruction; reference and temporal output check, no relaxed tolerance.','Finite scientific validation.'),
 ('Measure actual cost','Paired matched full ODE and stage counts; compare against strongest native arm not only old PC; memory trade-off.','stage_economy with failures.'),
 ('Review scope','Confirm no assembly/Newton, exact current operator, no hidden extra transformations, original report semantics.','One risk review.'),
 ('Publish ports','Retain meaningful exact fast exit and any scoped kernel; otherwise null; G2 independent of positive result.','native_kernel_candidates, stage_economy, krylov_contract.')
 ],'Do not repeatedly increase defect-correction depth; stop if actual transform/work economy not improved, retain scoped asset.')
node('G2','g0','Constructive low-depth stage and tableau mutation',['G1'],8,2,
 ['tableau_candidates','order_stability_evidence','causal_graph'],
 'Revisit original 8-stage causal depth with genuinely new algebraic candidates; no repeat of killed fixed D6 family. Low-depth methods must be scientifically justified before claiming order.',
 ['fixtures/rodas5p_coefficients_snapshot.json','crates/rodas5p-integrators/src/w5_frozen.rs','crates/rodas5p-integrators/src/exponential.rs','crates/rodas5p-integrators/src/adaptive_exponential.rs','crates/vigilode/src/selection/peer.rs','docs/vigilode_vr3e_peer_modal_mutations_20261129/RESULTS.json','research/vigilode_r2/R2-N04/'],
 [
 ('Recover original depth question','Unchanged raw U graph has depth 8. A new method or mathematically justified evaluation reuse is needed, not batched independent trajectories.','Causal dependency vs measured span.'),
 ('Read actual prior candidates','R2-N04 D6 restricted negative, VR3b/c/e, UC-W1, pexprb54s4 and Peer conditions; source and assumption match.','Nonrepetition inventory and reusable exact lemmas.'),
 ('Define method families','Autonomous Rosenbrock-W, independent approximate W, exact-J, multivalue/Peer and exponential routes distinguished. Common-W depth>=order for explicit W=0 scalar necessary limit only.','Typed family and legal derivative requirements.'),
 ('Mutate actual algorithm genes','Graph edge deletion/grouping, gamma and row coefficients, output/embedded weights or stage representation; enumerate at most 24 mathematical recipes, reject exact duplicate/previous killed scope.','Versioned recipes and changed mathematical objects.'),
 ('Derive order/stability constraints','For raw autonomous scalar U_i=gamma z(1+sum A_ij U_j)+gamma sum C_ij U_j over 1-gamma w; check b^TU expansion exp(z), w independent for W-method. Derive full colored trees or equivalent order conditions, embedded error and R(z) poles/imag axis for chosen family.','Exact rational/CAS conditions and unresolved equations, not scalar-only proof.'),
 ('Verify algebraic candidates','Check rooted trees through p=5, time derivative/nonautonomous if claimed, stiff limit and nonnormal counterexamples, real coefficient conversion; preserve exact source.','Proof status by necessary/sufficient property.'),
 ('Execute finite symbolic/numeric search','Use MathHarness actual mutation/selection budget, exact screen and CAS; sample stability only diagnostic. Compare to existing viable 8-stage and pexprb route.','Evaluated candidates and solver-independent failures.'),
 ('Choose native candidates','At most two promising mathematically admissible exploratory designs; if no fifth-order method proven, no fifth-order claim. Can test useful sub-order scoped methods as distinct, not G0.','Constructive selected candidates or null.'),
 ('Bind computation','Actual batch schedule, method tableau, main/embedded/continuous-output definitions, controller and fallback.','causal_graph and numeric coefficient contract.'),
 ('Close theory','Record new assumptions and failed branches exactly; do not generalize restricted no-go.','order_stability_evidence.')
 ],
 [
 ('Freeze comparison','Protected R-JF, same native G1 candidate, existing pexprb54s4 when permission allows, published method family.','Baseline/source identity.'),
 ('Map mathematical tableau','Use existing raw_stage_target, w5_frozen, Peer and adaptive_exponential interfaces; explicit variant, not mutate released coefficients.','New recipe→code mapping.'),
 ('Design actual stage schedule','Topological levels, batch dependencies, mass/time scaling and error estimator; record executed depth including fallback.','Executable schedule.'),
 ('Cap native work','At most two implementations, small training order/stiff stability ladders, finite wall caps; no G4.','Pre-run protocol.'),
 ('Implement full method consumer','One complete adaptive native driver/opt-in path with correct estimator and fallback; if mathematical candidate absent, test existing low-depth asset only as baseline.','Runnable feature or documented null.'),
 ('Test equations','Exact scalar order fixtures, independent nonlinear rooted conditions, correct main vs embedded outputs, step changes and finite failures.','Actual tests.'),
 ('Verify actual order','Manufactured nonlinear/time-dependent, oscillatory and nonnormal examples; step-size ladder, report observed range and order.','No inference from unit tests alone.'),
 ('Measure causal economy','Actual stage depths, vector counts, accepted/rejected, full matched wall vs protected; charge all fallback.','Training evidence, no G0 certification.'),
 ('Review constructive limits','Distinguish new method vs original-stage solution, proof gaps and scope, reject mislabeled order.','One review.'),
 ('Publish ports','Freeze chosen tableau/source or null and exact causal graph; G3 can use G1 even when G2 negative.','tableau_candidates, order_stability_evidence, causal_graph.')
 ],'At candidate budget end preserve partial algebraic solutions; no automatically added low-depth search cycle.')
node('G3','g0','Actual mathematical-module consumers and composite fast path',['G2'],6,2,
 ['g0_candidate','consumer_ablations','integration_contract'],
 'Select at most two scientifically useful compositions or internal variants from G1/G2 and dormant native modules; actual full adaptive consumer required. Original J-free/Newton-free permission.',
 ['crates/rodas5p-krylov/src/shared_basis.rs','crates/rodas5p-krylov/src/secant_preconditioner.rs','crates/rodas5p-core/src/resolvent_transport.rs','crates/rodas5p-core/src/low_rank_bordered.rs','crates/rodas5p-core/src/invariant_module.rs','crates/rodas5p-core/src/polynomial_action.rs','crates/rodas5p-core/src/residual_gain.rs','crates/rodas5p-integrators/src/current_w_projection.rs','crates/rodas5p-integrators/src/adaptive_exponential.rs'],
 [
 ('Select scientific bottleneck','Use actual G1/G2 work and B0 time-only profile, not code module count. Choose one reuse/phi mechanism and optional composition.','Motivated scope.'),
 ('Inventory active consumers','For each shortlisted math asset read definition, exact assumptions, actual invocation and prior failure. Include shared_basis, shifted transport, polynomial phi, low-rank and adjoint only where valid.','Module→actual consumer and baseline.'),
 ('Define reuse identity','At W_new=W_old+E, old inverse gives x0; current residual is authoritative. Reuse spans only with exact state/shift/operator/metric identity or recompute images.','Algebra and ownership.'),
 ('Construct internal variants','Vary shared-subspace projection dimension, current-W image refresh, polynomial action recurrence or fused phi continuation; mutate real parameters not only method labels.','Finite recipe set <=12, <=2 native.'),
 ('Derive error/work model','Neumann correction bound q<1 only if known; residual verification otherwise. For phi action use exact series/contour or verified error monitor; charge remainder and restart. Adjoint optional goal diagnostic cannot replace full-state.','Computational equations and cost savings.'),
 ('Check adversarial conditions','Stale operator, nonnormal amplification, near singular/low rank, nonautonomous events, exact zero RHS; ensure no silent assembled Jacobian/Newton.','Proof scope and failure checks.'),
 ('Run discriminating pilots','Actual current target and existing pexprb/Peer/RODAS controls on B0 training; independent reference and minimal measured ablation.','Candidate-specific observations.'),
 ('Decide final fast lane','MathHarness selects a nontrivial candidate budget and use matched training; retain robust default/fallback. No force-composition if no benefit.','One frozen best candidate or null.'),
 ('Bind full adaptive consumer','Same requested output, accepted/rejected bookkeeping and phase transition; every speculative prefix and rollback paid.','integration_contract and fallback.'),
 ('Close theory','Separate useful general/structured/goal scopes and what will be tested at G4.','g0_candidate handoff.')
 ],
 [
 ('Lock comparator','Protected sequential R-JF, stronger P2/G1, existing E-K/other supported baselines with exact derivative permissions.','Source/tolerance lock.'),
 ('Map consumer code','Use actual native call sites; no dead exports count as benefit.','Implementation/consumer map.'),
 ('Design bounded mutation and ablation','With/without each used module, same model, compare matched accuracy and work; no mixing unvalidated math.','Ablation contract.'),
 ('Freeze training plan','Max 2 native variants, actual relevant training rows, no G4 outcomes.','Run caps.'),
 ('Implement real adaptive path','Use existing workspace/driver plus one meaningful new internal algorithm, correct residual and typed fallback.','Executable Rust consumer.'),
 ('Run tests','Exact shift/epoch, current residual, error target, rollback/reentry, correct output times; unchanged protected path.','Focused pass/fail logs.'),
 ('Scientific validation','Analytic, nonlinear, stiff oscillatory/non-normal training references; distinct goal/full-state claims.','Measured errors and order.'),
 ('Compare cost','Full matched wall/CPU, calls, peak if measured, depth, fallback; report no-benefit modules rather than forced activation.','consumer_ablations.'),
 ('Review actual semantics','Check same method, actual executed consumer, no uncharged discarded work or implicit derivative.','Bounded review.'),
 ('Publish frozen candidate','Pick one actual artifact for G4 or explicit null; keep original G0 open if no candidate.','g0_candidate, consumer_ablations, integration_contract.')
 ],'If no feasible new candidate, select a proven native research asset only with explicit narrower scope; G4 records no general candidate rather than retuning.')
node('G4','g0','Frozen original-mission and generic holdout work-precision',['G3'],8,0,
 ['g0_holdout','original_G0_decision','generic_support'],
 'Evaluate exact locked candidate on original authenticated generic cohort if available and new 12-model x3-target holdout; no new search, no release. Historical G0 metrics preserved.',
 ['research/generic_vectorized_jf_v1/00_SCOPE_LOCK_KO.md (historical commit)','docs/ssot/vigilode-dual-20261202/CORPUS.json','research/vigilode_dual/nodes/G3/RESULT.json','crates/vigilode/examples/vr1a_matched_error.rs','crates/rodas5p-integrators/src/adaptive_exponential.rs'],
 [
 ('Recover frozen original mission','Original G0 strict J-free/Newton-free, causal depth/step economy/order/median wall/fallback; new corpus distinct.','Exact criterion and authority list.'),
 ('Verify strong baseline','Actual protected sequential matrix-free RODAS5P same derivative permissions and output; compare P2/current best as secondary.','Comparator identities.'),
 ('Fix science definitions','Observed order at valid asymptotic ladder, all requested times, error metric and true residual; no solver-only residual claims.','Fixed error and depth estimands.'),
 ('Lock hypotheses and cohort','One candidate source and fixed recipe, original cohort if authenticated, 36 new G rows, historical analytic regression.','No new proposals.'),
 ('Derive statistics','Paired ratios, per-family coverage and exact denominator; accepted-step ratio and fallback defined with attempted work.','Analysis equations.'),
 ('Check edge cases','False success, rejected outputs, failed references, nonnormal cases and source/permission mismatch; preserve all.','Typed failure classification.'),
 ('Reference preflight','Independent exact linear exponential, nonlinear reference ladder, original historical source parity.','Reference authority or unresolved.'),
 ('Predefine final judgement','Original G0 criteria exactly, distinct p95 target vs mandatory depth; partial narrower success allowed.','Claim matrix without new conditions.'),
 ('Freeze execution contract','Same host/profile, up to 15 pairs; no tuning after lock; resource limits justified by real prior cost.','Final campaign specification.'),
 ('Close theory','No alternative dataset substitution for original, no release claims.','G4 immutable inputs.')
 ],
 [
 ('Authenticate exact native artifact','G3 output or null, protected baseline, frozen corpus.','Source/binary identities.'),
 ('Map row eligibility','Original holdout and new 36 rows plus 36 historical analytic regression; no silent row deletion.','Denominators and permissions.'),
 ('Build/verify references','Reuse exact prior bytes only under same model; independent reference for new rows; unqualified empirical proxy labeled.','Actual reference records.'),
 ('Execute finite calibration','At most 7 tolerances/arm, no tuning of method; keep every failed or unmatched row.','Calibration data.'),
 ('Run matched full integration','Actual output, paid speculation/fallback and setup, paired timings on identical host.','Native outputs and logs.'),
 ('Check correctness','Independent achieved error, output grid, exact counts of J assembly/Newton, true residual and actual executed depth.','Verification of claimed metrics.'),
 ('Measure order','Fixed step ladder in resolved error regime with full-output reference; distinguish time/space/roundoff.','Observed slopes and invalid regions.'),
 ('Evaluate original mission','Report each original metric, median speedup and uncertainty, accepted ratio/fallback; new holdout results separate.','original_G0_decision and g0_holdout.'),
 ('Review claims','No G0 requalification when original cohort incomplete, no output/derivative mismatch, no selective omission.','Bounded review.'),
 ('Publish terminal G ports','Preserve actual positive/negative/inconclusive, scoped asset and generic support; send to Z1.','g0_holdout, original_G0_decision, generic_support.')
 ],'No method change after holdout; terminate within cap with explicit incomplete denominator or no-candidate.')
node('Z1','join','Evidence integration, scoped support and finite termination',['A4','G4'],3,0,
 ['integrated_decision','support_matrix','handoff_bundle'],
 'Join terminal evidence from independent tracks, no new research/qualification campaign. Separate scoped release preparation recommendation from original G0 and official publication authority.',
 ['DUAL_SSOT.json','research/vigilode_dual/EXECUTION_STATE.json','research/vigilode_dual/nodes/A4/RESULT.json','research/vigilode_dual/nodes/G4/RESULT.json','tools/mathharness_vigilode/'],
 [
 ('Read terminal results','A and G evidence commits independently, all failed/unsupported rows and actual bounds.','Complete evidence map.'),
 ('Synthesize real science','State which structural features and kernels improved, where simple rule wins, which G0 metrics remain open.','Claims with source evidence.'),
 ('Resolve incompatible scope','Sparse assembly not G0; goal/continuum not full state; API and release promises distinct.','Integrated support semantics.'),
 ('Consider minimal combination','Only compatible validated opt-in patches; no untested combined performance claim. Otherwise separate release recommendations.','Explicit integration decision.'),
 ('Derive cost/benefit of joint release','Actual independent speedup not multiplicative; estimate overlap only as hypothesis; no fabricated combined gain.','Reasoned recommendation.'),
 ('Check correctness boundaries','Pattern/JVP and shift/epoch assumptions, original G0 holdout identity, no historical overwrite.','Risk review.'),
 ('Evaluate actual reusable modules','Consumer and ablation evidence from G3/A2, avoid adding modules to claim progress.','Asset disposition.'),
 ('Decide finite closure','Positive scoped, negative or inconclusive; decide no-default/no-release vs request later approval.','Terminal decision.'),
 ('Specify handoff','Exact branch/commit/source/package and commands to reproduce, known defects and support.','handoff_bundle contract.'),
 ('End graph','next=null, no automatic new cycle, original unresolved named.','Integrated decision.')
 ],
 [
 ('Verify both inputs','Read exact published terminal commits and typed output ports; blocked branches preserved.','Source identities.'),
 ('Check patch compatibility','Inspect overlapping source and public API; no forced merge.','Explicit merge/no-merge decision.'),
 ('Prepare integration if justified','Only reviewed compatible code and minimal regression smoke; no new large benchmark.','Research snapshot or separate refs.'),
 ('Freeze package scope','If preparing a package, exact bytes/versions and support; no official release.','Candidate manifest.'),
 ('Assemble handoff','Compact docs and actual results, no repeated raw data duplication, preserve backup chain.','Reproducible bundle.'),
 ('Run relevant verification','Focused integration/structural checks only if changed; report not run otherwise.','Actual logs.'),
 ('Consolidate numerical claims','Use A4/G4 actual measured evidence; avoid conflating candidate scope and qualification.','Support matrix.'),
 ('Close MathHarness state','Derive contextual training/Pareto summaries from actual ledgers; holdout not fed back; preserve prior version.','Version and observations manifest.'),
 ('Review terminal decisions','One practical final review, actual unresolved issues, no new gate chain.','Release recommendation separate.'),
 ('Publish terminal SSOT','Coordinator records both terminal ports and next=null; push readback+backup; no official release without approval.','integrated_decision, support_matrix, handoff_bundle.')
 ],'Terminal. Do not create further nodes. Owner decides separate future release/new mission if desired.')
def render(z):
 t=['# '+z['id']+' | '+z['title'],'','**Track:** '+z['track']+'; **Dependencies:** '+(', '.join(z['depends_on']) or 'none')+'; **Budget:** '+str(z['limits'])+'.','',z['scope'],'','## Native code seams','']
 t+=['- '+x for x in z['code_seams']]
 t+=['','## Output ports','']+['- '+x for x in z['output_ports']]
 for k,title in [('R','이론 연구 계약과 스케치'),('C','코딩 연구 계약과 스케치')]:
  t+=['','## '+title,'']
  for x in z['stages'][k]:
   t += ['### '+x['id']+' '+x['contract'],'',x['sketch'],'','**완료 근거:** '+x['evidence'],'']
 t+=['## 종료 조건','',z['termination'],'']
 return '\n'.join(t)
for z in nodes:
 (P/'nodes'/f"{z['id']}.json").write_text(json.dumps(z,indent=2,ensure_ascii=False)+'\n')
 (P/'nodes'/f"{z['id']}.md").write_text(render(z))
assert len(nodes)==10
edges=[{'from':d,'to':z['id']} for z in nodes for d in z['depends_on']]
assert len(edges)==10
dag={'id':'VIGILODE-DUAL-v1.0','frozen':True,'allow_new_nodes':False,'node_count':10,'edge_count':10,'stage_count':{'R':100,'C':100},'waves':[['B0'],['A1','G1'],['A2','G2'],['A3','G3'],['A4','G4'],['Z1']],'nodes':[{'id':z['id'],'track':z['track'],'title':z['title'],'depends_on':z['depends_on'],'limits':z['limits'],'output_ports':z['output_ports'],'contract':f"nodes/{z['id']}.json"} for z in nodes],'edges':edges}
(P/'DAG.json').write_text(json.dumps(dag,indent=2)+'\n')
print('Generated',len(nodes),'nodes',len(edges),'edges, 200 distinct R/C stage contracts.')
