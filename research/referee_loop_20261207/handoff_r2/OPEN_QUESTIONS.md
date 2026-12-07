# OPEN_QUESTIONS — for the owner

Each question has a proposed answer. Where a default can be taken without harm it is marked
"default applies if unanswered"; the others block the node named.

**Q1** (OD-R1, RL-N2). The matrix-free variant to register is the column-tested policy with
reassociated kernels at the routed inner tolerance; the loosened tolerance stays an
unregistered research parameter, and `MfCoupledOptions::default()` stops loosening.
Reason: on the VR1-B corpus the factor 0.01 puts 8 of 32 cells above 1.5× the dense twin
(P1: 2); the proposed configuration adds none and is 7.2× faster than the shipped policy on
D7 (container), against 9.8× with the loosening.
*Proposed: yes. Default applies if unanswered.*

**Q2** (OD-R2, RL-N16). The epoch is opened only if RL-N16 finds a driver change that no
existing configuration can express and that passes the registered rules. If it finds none,
no epoch is opened and RL-N5 / RL-N17 close as negative results.
Reason: the driver already holds the coupled stage targets, the FRG stage tolerances and
two current-W projections as opt-ins, with FAIL or baseline-retained verdicts; revision 1
asked for the epoch without them.
*Proposed: yes. Default applies if unanswered.*

**Q3** (OD-R2, RL-N17). Scope and pin policy of Epoch v3.
(a) Scope: `rodas5p_matrix_free_fast.rs`, plus `lib.rs` only for an unavoidable export.
`crates/vigilode/src/solve.rs` joins only if a promotion has been decided before Commit 1.
(b) Pin policy: the Epoch-v3 baseline is the Epoch-v2 baseline with the scope entries
replaced (minimal), rather than a re-pin of every `crates/**` file changed since the
Epoch-v2 baseline commit, which would freeze the opt-in files still in work.
(c) After the cutover `epoch_v2_source_baseline_contracts` and the 2026-12-06
`verify_immutable_pins.py` fail on the scope files by construction and are reported as
`HISTORICAL_EPOCH_V2_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V3_20261207`.
*Proposed: (a) as written, (b) minimal, (c) accepted. Blocks RL-N17 only.*

**Q4** (OD-R3, RL-N18). Confirmatory corpus, ladder and references of the promotion gate.
Proposed corpus (none of it run on the fast route so far): CM1 index-1 pendulum; CM2 linear
stiff semi-explicit DAE with a closed form; CM3 the same under a dense left transformation
of `(M, f)`; CM4 reaction–diffusion with Dirichlet rows as algebraic equations, n = 64 and
256, non-autonomous; CM5 P1 finite elements with a consistent mass matrix; CM6 the reduced
van der Pol problem before its fold, and one impasse cell past it. Ladder 1e-4 … 1e-9.
References: closed forms where they exist; otherwise the index-reduced ODE integrated by
two external solvers, with the frozen dispute rule.
*Proposed: as listed (8 instances × 6 tolerances, plus the impasse cells). Blocks RL-N18.*

**Q5** (OD-R3, RL-N18). Cost evidence of the gate: the paired design of
`docs/TIMING_DESIGN_CONTRACT.md` with the required speed-up 1.15 (needs a quiet host and a
design the timing authority registry admits), with instruction counts recorded alongside;
if no admissible design is available the cost item is INCONCLUSIVE and there is no PASS.
*Proposed: yes. Blocks RL-N18.*

**Q6** (OD-R3, RL-N18). Keep "zero allocations in the prewarmed hot loop" as a gate item
even if the sequential route it would replace allocates.
*Proposed: yes. Blocks RL-N18.*

**Q7** (OD-R4, RL-N12). (a) Names: unit `VIGILODE-ADV-BENCH-R2-<run date>`, directory
`benchmarks/adversarial_r2/`. (b) League: explicit-only variants run as `L2_structured`
arms. (c) Model-cost bound across ecosystems: revision 1 said 1.2× without a source.
*Proposed: (a), (b) as written; (c) 1.25 by analogy with the matched-error bound, cells
outside it flagged and kept out of league summaries. (a), (b) default if unanswered; (c) is
provisional until confirmed.*

**Q8** (RL-N1). Quiet-host rule. Revision 1 said "load below 0.5, frozen arms within 5%"
without a source.
*Proposed: record the host state with every block and call a block quotable when the frozen
arms rerun in it fall inside the frozen record's own range of seven repeats. Provisional
until confirmed.*

**Q9** Provisional thresholds of backlog nodes (class UNGROUNDED or ANALOGY in PLAN.json):
RL-N3 "4 of 6 cells", "2× the factorizations of FBDF"; RL-N6 "within 3× of the sampled
locator", "90% of steps"; RL-N8 "order ≥ 3.9" (analogy), "kill below 3.5"; RL-N9 "≤ 3
columns", "10 steps"; RL-N15 "≥ 1.5" (analogy).
*Proposed: each node's PREREGISTRATION.md restates its numbers with a source or asks again;
until then the node reports numbers, not a PASS.*
