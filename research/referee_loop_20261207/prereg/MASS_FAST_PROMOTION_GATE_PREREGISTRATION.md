# Pre-registration (DRAFT, not frozen): promotion gate for the fast mass route

- **Id:** `PREREG-RL-N11-MASS-FAST-DEFAULT-20261207`
- **Status:** `DRAFT_NOT_FROZEN`. No confirmatory run may start. Machine-readable twin:
  `MASS_FAST_PROMOTION_GATE.json`.
- **Authority:** owner decision OD-R3 of 2026-12-07, in the owner's words "사전 등록"
  (`../OWNER_DECISIONS_20261207.json`). The decision is to pre-register. It is not a
  decision to promote.
- **Governance:** unchanged. `production_default_changed = false` before, during and after
  this gate.

## 1. The change the gate would inform

Today `Rodas5p::solve` sends every problem with a mass matrix to the sequential driver
(`crates/vigilode/src/solve.rs`, `sequential_route`). The candidate: a problem with a
constant mass matrix that the fast mass route admits — an explicit or finite-difference
Jacobian, no events, no shift-h/2 interior control — runs the fast client driver with
`MassDenseLuClient`; every other request is unchanged. A PASS is evidence for an owner
decision. The change itself needs that decision and an epoch whose scope includes
`solve.rs`; neither is authorized here.

## 2. What is already known — calibration, excluded from the verdict

- E1 Robertson, E2 Akzo Nobel, E3 transistor amplifier at `rtol = 1e-4 … 1e-9`
  (`../data/e_mass_interleaved_owner_host.tsv`): same-process speed-ups 8.2–9.1, 6.4–7.1,
  6.1–6.9; accepted steps equal on 17 of 17 rungs, rejected steps on 16 (E3 at 1e-8: 155
  against 156); largest relative error difference 1.4%.
- The problems of `mass_fast_client_contracts.rs` and `mass_fast_contracts.rs`.

These data shaped the route and this text. They are calibration data
(`docs/HOLDOUT_HYGIENE.md`, rule 4) and decide nothing below. Two conditions of revision 1
are withdrawn for that reason: "identical accepted and rejected steps" (the calibration
data already contradicts it) and "errors within 2%" (chosen after seeing 1.4%).

## 3. Confirmatory corpus — proposal, to be fixed by the owner (Q4)

Index at most 1, constant mass matrix, consistent initial values, each with a reference
that does not come from VigilODE. None has been run on the fast route.

| id | problem | mass matrix | n | reference |
|---|---|---|---|---|
| CM1 | pendulum in its index-1 form (multiplier from the acceleration constraint) | diagonal, singular | 5 | multiplier eliminated; ODE by two external solvers |
| CM2 | linear stiff semi-explicit DAE `M y' = A y + b(t)`, `A22` nonsingular, reduced spectrum in `[−1e4, −1e−1]`, seeded | `diag(I_16, 0_8)` | 24 | closed form through the reduced matrix |
| CM3 | CM2 with `(M, f)` multiplied from the left by a seeded nonsingular dense matrix | dense, singular | 24 | CM2's closed form (invariance T2.1) |
| CM4 | reaction–diffusion on a line, both Dirichlet rows kept as algebraic equations with smooth time-dependent data | `diag(0, 1, …, 1, 0)` | 64, 256 | boundary values substituted; ODE by two external solvers |
| CM5 | heat equation, P1 finite elements, consistent mass, single-mode forcing | tridiagonal SPD, stored dense | 63 | generalized eigen-decomposition |
| CM6 | van der Pol reduced problem on its stable branch, stopped before the fold | `diag(0, 1)` | 2 | scalar ODE on the branch |
| CM6-I | the same, integrated past the fold | `diag(0, 1)` | 2 | none: both routes must report a failure (G-MF-8) |

Tolerances: `rtol = 1e-4, 1e-5, …, 1e-9` with the frozen campaign's `atol` rule for its
DAE cases. Output: a grid of the case, with the continuous extension, interior error
control as in the frozen E-suite arms.
Generators (problem data, seeds, references) are committed and hashed before the freeze.
Reference disputes: the frozen rule (absolute cap 1e-9, target ratio 0.01).

## 4. Items

| id | quantity | criterion | class | source |
|---|---|---|---|---|
| G-MF-1 | terminal status, every cell, both directions | no cell changes between success and failure; no refusal of the base becomes an acceptance | DESIGN_RULE | — |
| G-MF-2 | error of the fast route over the error of the sequential route, campaign metric on the case grid | ≤ 1.25 on every cell where both succeed | REPO_PRECEDENT | frozen protocol manifest, `lens_a_max_err_ratio` |
| G-MF-3 | attempts ratio | ≤ 1.2 on every cell | REPO_PRECEDENT | original G0 gate; VR2-A pre-registration |
| G-MF-4 | cost | lower confidence limit of the corpus speed-up ≥ 1.15 under a design the timing authority registry admits; instruction counts recorded alongside | REPO_PRECEDENT | `docs/TIMING_DESIGN_CONTRACT.md` (Q5) |
| G-MF-5 | allocations of the prewarmed hot loop of the fast route | 0 requests, 0 bytes | REPO_PRECEDENT | `epoch_v2_constructor_delta_contracts.rs`; AGENTS.md VG1 (Q6) |
| G-MF-6 | default-path golden oracle under the candidate | every key outside the declared mass set bit-identical; none added or removed; the declared set obeys G-MF-2 against references | REPO_PRECEDENT | `default_path_golden.rs`; ledger L-0313 |
| G-MF-7 | requests the fast route refuses (events, shift-h/2 interior control, JVP-only Jacobian) | bit-identical to the base, typed reason recorded | DESIGN_RULE | — |
| G-MF-8 | impasse cells | both routes report a failure | DESIGN_RULE | THEORY.md T2.4 |
| G-MF-9 | power: the two mutations (stage mass term removed; interior mass defect removed) | each makes at least one confirmatory cell fail G-MF-2 | DESIGN_RULE | revision-1 mutation check |
| G-MF-10 | verdict procedure | computed by the committed verdict script, from rows nobody read before | REPO_PRECEDENT | `docs/HOLDOUT_HYGIENE.md` rules 1, 2, 4 |

The declared mass set of G-MF-6 is produced by a committed script from the golden files
(keys whose problem has a mass matrix and is solved today) and listed in the frozen text.

## 5. Verdict

- **PASS**: every item holds on every cell.
- **FAIL**: any of G-MF-1, 2, 3, 5, 6, 7, 8 fails on any cell, or G-MF-4's limit is below
  1.15 under an admitted design.
- **INCONCLUSIVE**: no admitted timing design (G-MF-4), or G-MF-9 does not detect a
  mutation (the corpus has no power), or a reference dispute exceeds the frozen rule.

No item is dropped, reweighted or re-thresholded after the first confirmatory run. A
deviation is recorded and turns the verdict into EXPLORATORY. A FAIL closes the node as a
negative result; a second attempt is a new pre-registration with a fresh corpus (rule 4).

## 6. Still to decide — owner only

| what | proposal | question |
|---|---|---|
| corpus membership and size | section 3: 8 instances × 6 tolerances, plus the impasse cells | Q4 |
| tolerance ladder and references | section 3 | Q4 |
| cost authority | the paired timing design; otherwise INCONCLUSIVE | Q5 |
| allocation item kept strict | yes | Q6 |
| hashes of the generators and of the verdict script | filled at the freeze | — |

## 7. Freeze procedure (node RL-N18)

1. The owner answers Q4–Q6; the words are recorded verbatim in this file.
2. Generators and verdict script are committed; their SHA-256 values enter this file.
3. `status` becomes `FROZEN` in one commit, here and in the JSON twin. The directory
   `prereg/confirmatory/` does not exist at that commit.
4. Only then does RL-N11 run. The coding agent fills no TBD on its own.
