# RDI common validation and finite execution contract

Research goal: genuinely mixed stage algorithm, not merely selecting existing
solvers. H0/H1 establish baseline and algebra; T/P/K branches independent;
H2 consumes actual ports, V1/V2 evaluate frozen source, Z1 closes. All 12 nodes,
14 dependency edges, 240 stage contracts immutable. Terminal marker is not an
edge. Only selected node or explicitly authorized parallel wave executes.

Identity mass, regular ODE, exact F+G=f. Separate explicit/RHS-only, declared L,
JVP/AD and explicit assembly permissions. No automatic original G0 success.
For fixed linear G the existing ARK is additive RK with exact shifted linear
solve, not automatically a general Rosenbrock-W method. H1 must prove actual
coefficient maps and type distinctions. For time dependent problems include
correct time derivatives or augmentation. Do not assume general nonlinear
order from scalar or 2-colored ARK verifier. No automatic novelty claim.

Metric: E=max over requested times ||y-y_ref||_2/max(||y_ref||_2,1e-30).
Endpoint and dense output separate; optional component-scaled norm diagnostic.
Empirical reference proxy d=max independent tightened-reference differences.
Strict match requires both E+d<=target, d<=target/100, min(E-d)>0 and
max(E+d)/min(E-d)<=1.25. This is a proxy-based interval, not a rigorous bound.
Select pair by errors only (largest minimum lower error, then smallest ratio,
then deterministic parameter order). No time-based selection of strict pairs.
Separately report best-under-ceiling frontier with actual errors and coverage.
Do not conflate the two. Calibration up to 15 nominal rtols 1e-2..1e-9
(1,3 per decade, endpoints) or fixed step counts 10..10240 powers of two;
freeze exact list per arm before heldout run. No posthoc widening. Missing
reference or match, timeout, OOM, unsupported remain in denominator.
For V2 3 warmups, 15 alternating paired blocks, same core and profile, record
complete setup/probe/reject/rollback/output costs; cold and warm distinct.
Use paired log time ratios, case median and 10000 seeded hierarchical
bootstrap (seed 20261203), family coverage and worst harm; no host pooling.
Timing only diagnostic if insufficient repeat/host control. Compare strongest
supported fixed native arm and existing composite, not just protected JF.
External same-backend separately from cross-backend; include JIT/setup and
language/library version. No external dependency installation without permission.

Each node has wall cap and finite recipe/native caps in DAG. At most one
unchanged retry; productive repair inside scope. Default native call 120s,
8 GiB address-space cap per process, <=4 build jobs, single-thread timing;
V1/V2 may predeclare longer call cap up to 300s for known expensive baseline,
within node total wall cap. Cap is censoring, not negative scientific result.
No automatic extra node. Original G0 targets retained as final evaluation only;
zero heap allocation, stage depth, work and step economy optimization metrics
not universal research blockers. Actual memory resource limits distinct.
No solver release, main/default changes, force push or tag without owner approval.

MathHarness 0.2.0 current; use actual mutation and contextual observations,
not simulated rewards. Proposed 0.3.0-RDI only after meaningful tested code
change; no forced version bump. Heldout outcomes never train. Preserve old
raw evidence and upstream proof authority. Native subagents if available;
otherwise explicit serial provenance. One useful review, no gate inflation.

Every node R1–R10 then C1–C10, actual evidence and typed null/negative results.
Stage-level checkpoint on material work; node boundary publish normal push,
verify remote exact commit and key bytes, backup incremental bundle + manifest
and restore prerequisite. Clean only superseded owned worktrees with verified
remote/backup, no untracked/ignored data or active process; never force remove.
Keep source refs, historical backups, dirty/unrelated worktrees. Next ready
node(s) reported automatically; no automatic execution.
