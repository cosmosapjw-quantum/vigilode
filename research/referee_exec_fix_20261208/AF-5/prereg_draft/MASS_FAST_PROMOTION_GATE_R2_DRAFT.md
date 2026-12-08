# DRAFT (NOT FROZEN) — Second Promotion Gate Pre-registration for `MassDenseLuClient` (`mass-fast`)

> **STATUS: `DRAFT_NOT_FROZEN`**
> **DO NOT GENERATE A CORPUS, DO NOT FREEZE, AND DO NOT RUN THIS GATE WITHOUT EXPLICIT OWNER ANSWERS TO `OQ-1` AND `OQ-2` AND OWNER APPROVAL OF THIS DRAFT.**

- **Pre-registration ID**: `PREREG-AF5-MASS-FAST-DEFAULT-R2-20261208-DRAFT`
- **Unit**: `VIGILODE-REFEREE-EXEC-FIX-20261208` (`AF-5e`)
- **Governance**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.
- **Standing review-blocker rule (`OQ-6`)**: *A BLOCKER or MAJOR finding of an independent review that bears on an owner approval goes back to the owner before any holdout corpus is generated or read.*

## 1. Why a Second Attempt Exists
Attempt 1 (`research/referee_exec_20261207/RL-N18/`) failed `G-MF-5` at `CM4b` (`n = 256`: `7` allocation requests, `1,579,048 B` per steady interval) because `MassDenseLuClient::factor` constructed a new `faer::PartialPivLu` per factorization above `n = 64`, and returned `INCONCLUSIVE` on `G-MF-4` under `Q5` because the compiled timing authority registry holds zero admissible quiet-host timing designs.

In `AF-5`, `MassDenseLuClient` now preallocates all `faer` LU storage, permutations, aligned RHS buffer, and scratch in `MassDenseLuClient::new`, achieving `0` requests / `0` bytes at `n in {65, 128, 256}` with bit-for-bit identity of factors, permutations, solutions, final states, and `WorkCounters` against the pre-edit path.

Because the 48 confirmatory cells of `CM1..CM6` (and 6 `CM6I` impasse cells) from Attempt 1 have been generated and read, they are **spent** and serve as diagnostics only.

## 2. Gate Items (`G-MF-1` .. `G-MF-10`)

| Item | Requirement | Threshold | Class | Operative Source |
|---|---|---|---|---|
| `G-MF-1` | Status parity on every confirmatory cell, both directions | No success/failure flip; no refusal becomes acceptance | `DESIGN_RULE` | Frozen gate |
| `G-MF-2` | Error of fast route vs sequential route (campaign metric) | `<= 1.25` on every cell | `REPO_PRECEDENT` | `PROTOCOL_MANIFEST.json lens_a_max_err_ratio` |
| `G-MF-3` | Attempts ratio | `<= 1.2` on every cell | `REPO_PRECEDENT` | Original `G0`; `VR2-A` `PREREGISTRATION.md` |
| `G-MF-4` | Cost | LCL of corpus speed-up `>= 1.15` under a design admitted by the timing authority registry; else `INCONCLUSIVE` | `REPO_PRECEDENT` | `docs/TIMING_DESIGN_CONTRACT.md`; **blocked by `OQ-1` (default `(a)`)** |
| `G-MF-5` | Prewarmed hot-loop allocations | `0` requests, `0` bytes | `REPO_PRECEDENT` | `crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs`; owner decision `Q6` (`"keep strict"`) — *(replaces non-existent `AGENTS.md VG1` citation noted in `AF-7e`)* |
| `G-MF-6` | Default-path golden oracle | All non-mass keys bit-identical; no added/removed keys; mass keys obey `G-MF-2` | `REPO_PRECEDENT` | `crates/vigilode/tests/default_path_golden.rs`; `L-0313` |
| `G-MF-7` | Refused requests (`events`, `shift-h/2`, JVP-only) | Bit-identical to sequential base with typed refusal | `DESIGN_RULE` | Frozen gate |
| `G-MF-8` | Impasse points | Both routes report failure; neither integrates through | `DESIGN_RULE` | `THEORY.md T2.4` |
| `G-MF-9` | Power of the gate | Removing stage mass term OR interior mass defect breaks `G-MF-2` on `>= 1` cell | `DESIGN_RULE` | Mutation validation check |
| `G-MF-10` | Verdict | Computed by committed script whose SHA-256 is frozen before corpus generation, on unread confirmatory rows | `REPO_PRECEDENT` | `docs/HOLDOUT_HYGIENE.md` rules 1, 2, 4 |

## 3. Excluded Spent & Synthetic Data
Any fresh confirmatory corpus generated after owner approval MUST be strictly disjoint from:
1. All 48 `CM1..CM6` cells and 6 `CM6I` impasse cells from `RL-N18` (`research/referee_exec_20261207/prereg/confirmatory/`).
2. Calibration cases `E1_robertson_dae`, `E2_akzo_nobel_dae`, `E3_transistor_amplifier_dae`.
3. Every synthetic problem and seeded random pencil in `research/referee_exec_fix_20261208/AF-5/SYNTHETIC_TEST_EXCLUSIONS.json` (dimensions `65, 128, 256` with seed `0xAF50202612080001`, `syn_diag_dae_*`, `syn_dense_dae_*`).
4. Contract test problems in `mass_fast_client_contracts.rs`, `mass_dense_alloc_contracts.rs`, and `mass_fast_contracts.rs`.

## 4. Proposed Fresh Corpus Specification (Unexecuted Draft)
`draft_generate_confirmatory_corpus_r2.py` specifies a fresh seed domain and disjoint dimensions/parameter ranges across the same 6 mass families (including dense mass orders strictly above `n = 64` such as `n = 96` and `n = 192` — disjoint from both `CM4b`'s `256` and `AF-5a`'s `{65, 128, 256}` — to exercise the post-`AF-5` in-place `faer` LU path without touching spent dimensions). The script refuses execution unless explicitly invoked after owner answers to `OQ-1` and `OQ-2` and draft freeze.

## 5. Owner Decisions Required Before Any Freeze or Run
- **`OQ-1`**: Choose `(a)`, `(b)`, `(c)`, or `(d)` for `G-MF-4` (under default `(a)`, nothing of Attempt 2 runs until an admissible quiet-host timing design exists).
- **`OQ-2`**: Approve generating the fresh confirmatory corpus with a new seed and disjoint parameters.
- **Draft freeze**: Approve freezing this text and recording SHA-256 hashes of the generator and verdict scripts before any corpus generation.
