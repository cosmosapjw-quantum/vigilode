# CODE_TASK — VigilODE referee loop, handoff revision 2

Direction: research session → coding session. Date: 2026-12-07 (Asia/Seoul).
Branch: `research/vigilode-referee-loop-20261207`. Revision 1 of this handoff is commit
`b49d3ef3`; this revision supersedes its plan and prompt and leaves its solver code as it was.
Machine-readable companions: `../PLAN.json` (revision 2), `../OWNER_DECISIONS_20261207.json`,
`../prereg/MASS_FAST_PROMOTION_GATE.json`. Contracts: `SCIENTIFIC_CONTRACT.md`. Checks:
`VALIDATION_MATRIX.md`. Questions only the owner can answer: `OPEN_QUESTIONS.md`.

Governance is unchanged and is not part of the task: `official_release = HOLD`,
`original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`,
`timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.

## 1. What the owner decided

| id | question put in revision 1 | owner's words | reading |
|---|---|---|---|
| OD-R1 | Register the three opt-in routes as RODAS5P route variants of `MethodRegistry`? | 등록 | register |
| OD-R2 | New source epoch for the pinned matrix-free driver, or a parallel driver file? | 새 epoch 개시 | changes to the driver go through Epoch v3 |
| OD-R3 | Pre-register a gate for promoting the fast mass route to the default? | 사전 등록 | pre-register; promotion is not decided |
| OD-R4 | Second benchmark identity with cost-equivalent models and corrected counters? | 새 벤치마크 실행기 작성 | write a new runner under a new identity |

Three facts found while writing this revision change how OD-R1 and OD-R2 are carried out.
They are recorded in `OWNER_DECISIONS_20261207.json` (`facts_found_while_writing_the_handoff`)
and the owner is asked to confirm the resulting conditions (Q1, Q2).

1. The pinned matrix-free driver already contains, as opt-ins, the coupled stage targets
   of ALG01–ALG06, the FRG transpose-weighted stage tolerances and two current-W
   projections. Their registered verdicts are FAIL or "not robust" on nonnormal cells, and
   V03-N11 retained the baseline. Revision 1 asked for an epoch without citing them.
2. VR2-A already measured a projection start from completed stage solutions and rejected
   it: fewer columns, and errors two to three orders above P1 on two cases.
3. On the VR1-B corpus the tolerance-coupled route of revision 1, at its default factor,
   breaks the repository's 1.5× dense-twin rule on six cells that the column-tested policy
   passes. At the routed inner tolerance the reassociated kernels add no such cell.

## 2. User-visible outcome

A. **One front door.** A caller reaches the fast mass route, the sparse direct route with
   dense output, and the column-tested matrix-free route with reassociated kernels by
   naming them in the unified entry. A caller who names nothing gets, bit for bit, what
   they get today.
B. **One table for the matrix-free stage solve.** It says which of the stage targets and
   projections that already exist pass the repository's own accuracy rules on one common
   corpus, and whether the driver needs an edit at all. If it does, the edit lands through
   Epoch v3 with the owner's acknowledgement of what changed.
C. **A frozen pre-registration and a verdict.** After the run the owner knows whether the
   fast mass route may be proposed as the default mass route. No default changes here.
D. **A second benchmark runner** under its own identity: equal-cost models in every
   ecosystem, one definition per counter, arms for the registered variants, the frozen
   campaign untouched.

## 3. Scientific purpose

- Separate route gaps from method gaps in the adversarial benchmark (THEORY.md T1) without
  spending the accuracy rules the repository registered for inexact stage solves.
- Test the transported-error idea where the repository already tested it and lost — the
  nonnormal and stiff-diagonal cells — before any new driver code is proposed.
- Make cross-ecosystem cost comparisons identifiable: the same model cost, the same
  counter definitions.

## 4. Scope

| workstream | nodes | in scope | out of scope |
|---|---|---|---|
| A registration | RL-N2 | explicit-only variants, typed fallback, truthful catalog, adapter parity; first step: `MfCoupledOptions::default()` stops loosening (defect D-R2-1) | any change of what `Rodas5p::solve`, `Rodas5p::capabilities`, `MethodChoice::General` or `MethodChoice::Auto` return; a label above implemented-unqualified |
| B stage solve and epoch | RL-N16 → RL-N5 → RL-N17; RL-N4 | evaluation of existing opt-ins without a solver edit; then the itemized driver delta on a candidate branch; then the two-commit cutover | editing the driver before RL-N16 has a verdict; any pinned file other than the scope; writing the owner's acknowledgement |
| C promotion gate | RL-N18 → RL-N11 | freezing the pre-registration with the owner's answers; corpus and reference generators; the verdict script; the run | promotion; touching `crates/vigilode/src/solve.rs`; filling a TBD; reading confirmatory rows before the verdict script |
| D new runner | RL-N12 → RL-N1 | new directory and unit identity; model-cost table; counter mapping; exported builders; arms | any edit under `benchmarks/adversarial_v03_exp2`, `research/vigilode_release/20261206_adversarial_bench`, `crates/vigilode-bench` |
| hygiene | RL-N14 | krylov lint; one suite command under the unit discipline with the labelled red list | editing CLAUDE.md (propose the text) |
| backlog (unchanged content) | RL-N3, N6–N10, N13, N15 | as in PLAN.json | a PASS claim on a threshold of class UNGROUNDED or ANALOGY |

Never in scope: default routes, thresholds of existing gates, G0, tags, releases, wave07,
`research/LEDGER.jsonl` rows other than through the DESIGN.md 13.2 script, re-running
completed units, the g3/h2 sentinels, any Epoch-v1 or Epoch-v2 artefact.

## 5. Behaviour to preserve

1. Default arithmetic: `crates/vigilode/tests/default_path_golden.rs` and its golden files.
2. Plans and catalog answers of the existing registry tests (`unified_*`, `uc_*`,
   `registry_contracts`, `capabilities_contracts`), apart from the label list that gains
   the new variants.
3. The shipped matrix-free policy, bit for bit (`mf_adaptive_shipped_bits`, and the 32
   VR1-B cells: 790,640 columns and 830,174 JVPs in total).
4. Pins: `verify_immutable_pins.py` 60/60 and `epoch_v2_source_baseline_contracts` 3/3,
   except on the candidate branch of RL-N5 and after RL-N17, where they fail on the scope
   files and on nothing else.
5. The frozen benchmark tree, byte for byte.

## 6. Acceptance

Per node, in `PLAN.json` (`contract`, `acceptance`, `kill`, `threshold_basis`,
`prior_results`) and row by row in `VALIDATION_MATRIX.md`. The task as a whole is accepted
when A is done, B has a verdict (either one), C has a frozen pre-registration and a
verdict, D reproduces the frozen arms' states, and `verify_run.py` of the successor unit
passes. A node that meets its kill criterion is accepted as a negative result when its
numbers are recorded.

## 7. Approval boundaries — stop and ask the owner

1. Epoch v3: the acknowledgement of the per-file non-equivalence disclosures. Prepare the
   disclosures from the actual diff, present them, record the owner's words. Never write
   `"acknowledged": true` yourself.
2. The freeze of the pre-registration (Q4–Q6).
3. Any pinned path outside the Epoch-v3 scope; a `DriverWork` or other in-crate change
   that a pinned file's exhaustive match would reject.
4. Anything that changes a default, a gate or a threshold; any step after a PASS of the
   promotion gate.
5. A new dependency; removal or rename of an existing public item.
6. A PASS claim that rests on a threshold of class UNGROUNDED or ANALOGY (Q7–Q9).
7. A ledger row.

## 8. Order

`RL-N14, RL-N2, RL-N18, RL-N12, RL-N1, RL-N16, RL-N10, RL-N11, RL-N5, RL-N17, RL-N4,
RL-N6, RL-N7, RL-N8, RL-N9, RL-N3, RL-N13, RL-N15`. One node per session. Before a node's
first measured run: the lineage scan and a `PREREGISTRATION.md` (PLAN.json constraints).
