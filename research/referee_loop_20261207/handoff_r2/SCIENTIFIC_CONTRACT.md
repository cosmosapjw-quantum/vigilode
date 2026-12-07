# SCIENTIFIC_CONTRACT — handoff revision 2

Claim status tags as in THEORY.md: D derived, I imported, A assumed, T tested here,
N negative, P planned, C conjecture, O open.

## 1. Conventions

**Method.** RODAS5P, eight stages, in the transformed variables of the fast drivers:

    W = M/(h γ) − J,      γ = 0.21193756319429014,
    W u_i = f(t + c_i h, y + Σ_{j<i} a_ij u_j) + M Σ_{j<i} (c_ij/h) u_j + h γ_i f_t,
    y_new = y + Σ_j b_j u_j,      err = u_8.

Coefficients: `fixtures/rodas5p_coefficients_snapshot.json`. `M = I` unless a mass matrix is
declared; `M` is constant and may be singular (index at most 1; the caller supplies
consistent initial values).

**Residual sign.** `r = b − W x` (right-hand side minus left-hand side), as in V03-N02.

**Stage solve of the matrix-free route.** Routed configuration
`RoutingOptions::default().matrix_free`: relative 1e-10, absolute 1e-14, restart 40, at
most 200 columns. An iterate is accepted only on a true residual formed with one operator
application; a projected residual alone never accepts. Arms: **S** = `Shipped` (every
cycle runs the restart length), **P1** = `ColumnTested`, **P2** = `ColumnTestedDoubling`.

**Dense twin.** The same problem, controller and tolerances with exact stage solves; the
denominator of the 1.5 rule. In `vr1b_lineage_probe` it is `Rodas5p::solve` with the
Jacobian assembled from the JVP column by column.

**Error metrics.** One per corpus; they are never mixed in one ratio.

| corpus | metric |
|---|---|
| VR1-B (8 cases, references of `docs/vigilode_vr1b_adaptive_krylov_20261129/REFERENCES.json`) | `max_i |y_i − ref_i| / (1 + |ref_i|)` on the end state |
| frozen adversarial benchmark | `max_k max_i |u − u_ref| / max(1, max|u|, max|u_ref|)` over the case grid; the end-point variant on the last state |
| promotion-gate corpus | the frozen campaign's metric over each case grid |

**Controller settings of the VR1-B corpus.** `atol = 1e-3 rtol`, first step 0.02, 10,000
attempts, tolerances 1e-3, 1e-5, 1e-7, 1e-9.

**Counters.** Right-hand sides; JVP applications; Arnoldi columns (`linear_iterations`);
stage and interior solves (`linear_solves`, the driver's count — never added to
`direct_solve_calls`).

**Cost.** Wall time is diagnostic: same-process ratios, host state stated. A cost claim that
is to count uses instruction units (WorkModel V2) or the paired design of
`docs/TIMING_DESIGN_CONTRACT.md`.

**Leagues.** `L1_blackbox` and `L2_structured` as in the frozen protocol manifest. An
explicit-only variant is an `L2_structured` arm.

## 2. Invariants

| id | invariant | how it is checked |
|---|---|---|
| I1 | With every new option off, states and counters are bit-identical to the base. | a test per option; `mf_adaptive_shipped_bits`; VR1-B totals of S |
| I2 | Defaults do not change: what a caller gets without naming a variant is unchanged. | `default_path_golden`; registry plan tests |
| I3 | The catalog is truthful: the executed route of every solution maps to a variant whose support flags cover the features the problem used. | a property test over the catalog corpus |
| I4 | Each registered variant equals its direct entry bit for bit. | adapter parity tests |
| I5 | Every accepted Krylov iterate passed a true-residual test. | the drivers' own audit counters; no new accept path |
| I6 | Mass form: the stage vectors for `(M, f)` and `(P M, P f)` coincide for nonsingular `P` (T2.1, D); for nonsingular `M` the route agrees with RODAS5P on `y' = M⁻¹ f`. | `mass_fast_client_contracts` |
| I7 | An impasse point (the pencil `M/(hγ) − J` singular on the trajectory) ends in a failure status. | T2.4; gate item G-MF-8 |
| I8 | Pins and labels: Epoch-v1 and Epoch-v2 artefacts are never edited; g3/h2 are `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`. | `verify_immutable_pins.py`; the contract tests; reports |
| I9 | Calibration data is never confirmatory. | `docs/HOLDOUT_HYGIENE.md`; the verdict script reads the confirmatory directory only |
| I10 | Governance flags are unchanged in every machine-readable file. | `verify_run.py` |

## 3. Limits and tolerances

| quantity | value | class | source |
|---|---|---|---|
| error of an inexact-stage arm against the dense twin, every cell | ≤ 1.5 | REPO_PRECEDENT | ledger L-0090, L-0093, L-0094 |
| same-tolerance error against P1, every cell | ≤ 3 | REPO_PRECEDENT | VR2-A pre-registration |
| attempts ratio | ≤ 1.2 | REPO_PRECEDENT | VR2-A pre-registration; original G0 gate |
| budget-exhausted stage solves on the cusp1d replay | ≤ the shipped policy's (11) | REPO_PRECEDENT | ledger L-0335; VR1-B report |
| same-error work gain that counts as a gain | ≥ 1.15 | REPO_PRECEDENT | timing design contract; original G0 gate |
| matched-error ratio between two arms | ≤ 1.25 | REPO_PRECEDENT | frozen protocol manifest, `lens_a_max_err_ratio` |
| model value parity across ecosystems | 1e-12 | REPO_PRECEDENT | frozen protocol manifest, `parity_tolerance` |
| reference dispute | absolute cap 1e-9, target ratio 0.01 | REPO_PRECEDENT | frozen protocol manifest |
| six-thread speed-up, every qualifying problem | ≥ 1.5 | REPO_PRECEDENT | ledger L-0331 |
| prewarmed hot-loop allocations | 0 | REPO_PRECEDENT | `epoch_v2_constructor_delta_contracts.rs`; AGENTS.md VG1 |
| observed order of a fourth-order operator | ≥ 3.9 | ANALOGY | the 1.9 rule of the r = 1 contracts (Q9) |
| model cost bound across ecosystems | TBD | UNGROUNDED | Q7 |
| quiet-host numbers | TBD | UNGROUNDED | Q8 |
| remaining thresholds of RL-N3, N6, N8, N9, N15 | provisional | UNGROUNDED / ANALOGY | Q9 |
| confirmatory corpus, ladder, references, cost authority of the promotion gate | TBD | — | Q4–Q6 |

A threshold of class UNGROUNDED or ANALOGY is provisional. Its node may report numbers; it
may not report a PASS until the owner confirms or replaces the number.

Known limit of the 1.5 rule: it compares with the twin, not with the tolerance. Every arm
below except factor 1 keeps every VR1-B error under `rtol` (largest error/rtol 0.58–0.63).
The rule is the repository's, registered before these data; this handoff applies it as
registered and does not argue with it.

## 4. Reference cases (all T, this revision unless marked)

**VR1-B corpus, 32 cells** (`data/vr1b_lineage_probe.jsonl`; container, stable toolchain;
identical rows, wall time apart, on the owner host with 1.94.1):

| arm | cells above 1.5× twin | largest ratio to twin | cells above 3× P1 | largest error/rtol | JVP total |
|---|---:|---:|---:|---:|---:|
| S | 0 | 1.01 | 0 | 0.582 | 830,174 |
| P1 | 2 | 22.3 | 0 | 0.582 | 164,026 |
| factor 0.01, reassociated kernels | 8 | 56.1 | 2 | 0.583 | 150,073 |
| factor 0.01, strict kernels | 8 | 51.0 | 2 | 0.583 | 150,090 |
| factor 0.1 | 16 | 485 | 8 | 0.629 | 145,880 |
| factor 1 | 20 | 4,401 | 19 | 1.70 | 144,798 |

- A runner reproduces the corpus when S and P1 give 790,640 / 124,506 columns and
  830,174 / 164,026 JVPs in total — the VR1-B record (I).
- P1's two cells: stiff at 1e-9 (22.3) and nonnormal at 1e-9 (2.18); both in the VR1-B
  report (I).
- Factor 0.01 adds six: allen 1e-3 (2.01); box2 1e-3 (2.35) and 1e-5 (2.06); stiff 1e-3
  (56.1), 1e-5 (5.67), 1e-7 (2.56). Its inner tolerances are 1e-5, 1e-7, 1e-9 and 1e-10 at
  the four tolerances. Median JVP ratio to P1: 0.58, 0.75, 0.94, 1.00.
- At the routed inner tolerance (`data/vr1b_lineage_probe_routed_kernels.jsonl`): the
  coupled entry with strict kernels is identical to P1 on all 32 cells (errors, JVPs,
  attempts); with reassociated kernels the same two cells exceed 1.5, the largest error
  ratio to P1 is 1.13, no cell exceeds 3× P1, 163,999 JVPs.

**D7, rtol 1e-6** (`data/d7_matrix_free_decomposition_container.jsonl`; container, core 1,
minimum of 14 samples; diagnostic): shipped/P1 4.65; strict/reassociated kernels 1.55;
routed/loosened (0.01) 1.35; shipped over P1 with kernels at the routed tolerance 7.24;
shipped over the loosened route 9.80. At 1e-4 the loosening is worth 2.22, at 1e-8 nothing
(the clamp). Owner-host figures of revision 1 for the same arms: 5.03 and 8.42.

**cusp1d replay** (I, VR1-B report): S / P1 / P2 attempts 853 / 853 / 866, budget-exhausted
solves 11 / 11 / 13.

**Mass routes, calibration** (T, revision 1): E1–E3 at six tolerances, 6.1–9.1× in
same-process runs; accepted steps equal on 17 of 17 rungs, rejected on 16; largest relative
error difference 1.4%. Mutation check: stage mass term removed → 4 of 6 driver tests fail;
interior mass defect removed → 2 of 6.

## 5. Failure semantics

- A request outside a route's scope is refused with a typed reason before any callback
  (`Unsupported::*`, `MassFastRefusal::{NoMassMatrix, NeedsExplicitJacobian, Events,
  InteriorEnforce}`). A fallback, where the caller asked for one, runs the shipped route
  and records the reason in the solution.
- A stage solve that exhausts its Krylov budget is a failed attempt as today; counts are
  compared with the shipped policy's (budget rule).
- A kill criterion met: the node closes as N with its table. Nothing is tuned after the
  fact to rescue it; a later attempt is a new node with a new pre-registration.
- A pin check that fails outside the declared scope: revert the change. A pin is never
  regenerated to make a check pass.
- A deviation from a frozen pre-registration is recorded, and the verdict is reported as
  EXPLORATORY.
- Non-finite values, impasse points and step-limit stops are reported with their status;
  no retry with other settings is counted as the same run.

## 6. Not claimed

No statement here is a production qualification, a G0 result, a release statement or a
timing authority. The VR1-B probe gave the same rows on the container's stable toolchain
and on the owner host's pinned toolchain; the D7 decomposition was timed in the container
only. The transported-error bound of T5 is a
derivation with a tested identity, not a tested stopping rule: the repository's tested
stopping rules of that family have the verdicts listed in `LINEAGE.json`
(`revision_2_additions`).
