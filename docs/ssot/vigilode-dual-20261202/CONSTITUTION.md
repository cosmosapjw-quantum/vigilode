# VIGILODE-DUAL-v1.0: prospective research contract (2026-12-02 KST)

Owner mandate: structure-aware backend routing and original Jacobian-free G0
in parallel; a finite non-growing DAG, per-node R1–R10/C1–C10 contracts and
sketches, project-specific coevolving MathHarness, Git publication and handoff.
The plan is executable design, not completed physics or software research.

## Authority and objective

DUAL_SSOT.json is the active pointer on research/vigilode-dual-track-20261202.
DAG.json, VALIDATION.md, CORPUS.json, this contract and exact node JSONs are
the immutable initial contract; EXECUTION_STATE.json is the mutable coordinator
state. Node Markdown is the human-readable rendering. Source lock records
actual immutable historical commits. AGENTS.md routes this new line first.
SSOT.json, R2_SSOT.json, old validation locks, audit, release tags and all
historic evidence remain unchanged; this is not R2-N08 or a retroactive PASS.

A: minimize complete work-precision cost of selecting a supported backend
for a specified physical semidiscrete IVP, including the cost of the selector.
Correct declared pattern/JVP, mass, boundary and output semantics are mandatory.
Explicit Jacobian assembly is permitted on A. Never count it as G0 success.
Abstaining to a supported route is a legitimate outcome, not a failure unless
the requested problem cannot be solved or the measured economics are poor.

G: retain the original 2026-08-11 G0 question, protected sequential matrix-free
RODAS5P, same achieved external global error and output, no assembled J and no
Newton iterations on primary fast lane, complete paid speculative/fallback work.
Historical targets: median critical common-W batch depth <=8 (<8 preferred),
p95 <=6 target, fallback <=0.10, observed global order >=4.8, median wall speedup
>=1.15 and accepted steps <=1.2 times protected JF on original generic holdout.
These describe the final original mission, not admission rules for individual
research experiments. Record exact original cohort availability; a new proxy
cohort cannot requalify G0 by itself. Jacobian-free is not derivative-free;
RHS-only and declared exact JVP/AD are separate permission arms. Never silently
evaluate a derivative in an RHS-only arm. General nonnormal, oscillatory and
nonlinear stiff cases remain central; no restriction to diffusion or affine.
Historical BDF/Radau internal reference-only paths are not rewritten or
presented as leading external competitor implementations.

## Scientific and computational priorities

For an identity-mass U-form attempt:
W_h=I-h gamma J(t_n,y_n), b_i=h gamma f(t_n+c_i h,y_n+sum A_ij U_j)
+gamma sum C_ij U_j+h^2 gamma gamma_i f_t. Preserve actual coefficients,
units, signs, requested output, embedded-error/control and state/epoch
identity. A new method uses its own mathematically justified equations
and must not claim to solve the original raw-U equations if it does not.
General DAE, event/dense/adjoint extensions are out of scope unless already
supported and selected as a precise bounded ablation; no global goal-only
accuracy substitution. Explicit physical IC/BC, real timestep, error scale
and true residual checks are required in the domain claimed.

Zero allocation, low memory, reduced callback counts, reduced depth, and
fewer Arnoldi columns are independent optimization objectives, not mandatory
research or release filters. Report trade-offs and actual resource exhaustion.
Continuum spatial order >=1.9 is only a gate for a continuum claim; separate
semidiscrete temporal accuracy. 1.15 is a practical economy target and the
historical G0 success criterion, not an excuse to discard useful scoped results.
A prior negative attempt is preserved with its exact assumptions. No universal
no-go from one family, failed run, source mismatch, timeout or untested proof.
A typed mathematical counterexample, code defect, reference insufficiency,
numerical instability, resource failure and unauthorized access are distinct.

## Fixed graph and execution

Exactly ten nodes B0, A1–A4, G1–G4, Z1 and ten directed edges. B0 shared baseline
and calibration; then two independent chains A1->A2->A3->A4 and G1->G2->G3->G4.
Z1 joins terminal evidence. No implicit cross-track dependencies; no additional
nodes, retry DAGs, review chains, auto-extensions or second cycle. A1 and G1 are
ready after B0. A bare research-node request runs one ready node unless owner
explicitly requests a parallel wave. A parallel wave executes at most one
ready node per track, with independent worktrees/targets. Initial wave B0 only;
then A1/G1, A2/G2, A3/G3, A4/G4, finally Z1. No later wave auto-starts. A request
for a named stage runs only that stage. Whole-node authorization includes its
R1–R10 then C1–C10; reuse verified prerequisites, do actual relevant work.
The twenty contracts are a science map, not twenty documents or mandatory
no-change ledger events. A genuinely infeasible candidate may yield a bounded
negative result with affected stages NOT_APPLICABLE/NOT_RUN and exact reason.

Node termination: COMPLETED_POSITIVE_SCOPED, COMPLETED_NEGATIVE_SCOPED,
COMPLETED_INCONCLUSIVE, or BLOCKED_EXTERNAL. Negative/inconclusive are valid
terminal research evidence; absence of candidate -> explicit null artifact,
downstream evaluates surviving baseline/alternatives or closes NOT_APPLICABLE.
An external block is recorded and cannot be pretended resolved; independent
track may proceed. Coordinator can close downstream infeasible work with
typed NOT_RUN, not invent success. No new node follows Z1. At most one coherent
repair episode per observed material defect and at most one unchanged diagnostic
retry, within fixed resource limits. No repeated audit to justify itself.
One primary verification and at most one bounded fresh independent review if
available; report native_subagent NOT_RUN otherwise.

## Parallel source and evidence ownership

Coordinator branch: research/vigilode-dual-track-20261202.
B0 branch: research/vigilode-dual-b0-20261202 from the frozen plan commit.
Track branch patterns: research/vigilode-dual-a1-20261202 ... a4,
research/vigilode-dual-g1-20261202 ... g4; each from its own prior completed
payload commit, first from B0. Z1 from coordinator plus explicit reviewed
patches from both tracks; no automatic merge of experimental implementations.
Each node works in a distinct owned worktree and Cargo target; predecessor
branch and published release refs are read-only. Before work record exact base,
tree, input lock and host. Local tools may run two tracks only when resources
permit; do not share cores for timing. Use disjoint CPU sets or serialize timing
windows, record affinity/threads/load; never pool different host timings.
Do not force delete worktrees, owner files or old incremental backup chains.

Each node publishes exactly one result directory research/vigilode_dual/nodes/ID/
with REPORT.md, RESULT.json (execution/outcome/claim scope, consumed and produced
ports, commit/tree/binary/evidence identities, next action), actual scientific
scripts/raw minimal outputs, one node-stage summary, and optional per-node
MathHarness observations.jsonl. An intermediate checkpoint can live there;
no required empty receipts per stage. Coordinator alone updates EXECUTION_STATE
after authenticated remote readback; child workers must not write coordinator
state or another track's ledger. It records evidence commit/path, not a mutable
branch tip. If parallel integration overlaps same source, Z1 compares semantics
and resolves only the accepted patches; if no compatible candidate, report
separate recommendations rather than force merge. No default/routing change
on published tags, main merge, solver release, crate publication or PR unless
explicitly authorized. Research branch pushes are authorized by this request.

## Fixed ceilings (execution caps, not forecasts)

DAG.json records per-node wall-hour ceilings, native proposals and reference
families. Actual host budget may be lower; choose and record before data,
no hidden expansion after an unfavorable observation. Use up to 2 native
implementations per development node (G2 may screen 24 mathematical recipes
and implement at most 2); no candidate search in frozen qualification.
Twelve model families in the G cohort and eight new model families in A
holdout, historical separate; B0 fixes exact source/physical inputs and
feasible resource contract before fitting. At most 7 nominal tolerances per arm
per case, 5 pilot paired blocks or 15 final blocks, 3 warmups. Per-call ceiling
30s for n<=256, 120s for n<=4096, up to 900s for larger declared grids, hard
upper bound subject to total node cap. Resource limits must accommodate known
baseline costs; timeouts censored, not a speedup. Reference integrations up to
3 per case, cap 900s each. Maximum two concurrent native builds (jobs<=4 each);
cap combined memory to min(16GiB, 70% of actually available RAM at start).
Measure memory separately; 2GiB isn't a universal cap. No unbounded search.
For large existing original cohort, if time limit prevents full coverage,
retain missing rows and NOT_REQUALIFIED. No threshold changes on holdout.

## Coevolution

Use tools/mathharness_vigilode as the versioned project-specific extension to
the authenticated MathHarness General 3.1.0 archive. New implementation x
scope x target x comparator x host/profile observations retain actual time
distribution, achieved-error band, work, depth, fallback, peak bytes and
uncertainty. No blanket Beta penalty to a family. Only training evidence
can influence a later proposal within its exact context; holdout is final.
Costs of features/guards/proposals/fallback and setup are paid. Time-only
opportunities may prioritize work; allocation is separately reported.
No artificial UCT call for singleton/mandatory full enumeration; real finite
proposal selection and internal parameter mutation, exact scalar screening,
typed legality, Pareto views and contextual observed utility. Preserve exact
proof kernel upstream; new algorithm recipe, search policy or feature mapping
may evolve as versioned project extension on its own track, with old bytes and
actual semantic evidence retained. A candidate mathematical screen pass is
not a full order/stability proof. See MATHHARNESS.md.
