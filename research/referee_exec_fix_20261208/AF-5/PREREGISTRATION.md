# Pre-registration — `AF-5` (`MassDenseLuClient`: Allocation-Free LU Above `n = 64` & Draft 2nd Gate)

- **Unit**: `VIGILODE-REFEREE-EXEC-FIX-20261208`
- **Audit Item**: `AF-5` (from `research/referee_exec_audit_20261208/FIX_PLAN.json`)
- **Base Commit**: `af020d3eff7fa82bec8a1bbcf1e7403a71171d83` (`AF-2` head `10c75af12ddadd7b415844835ba0ffd84f0925ec`)
- **Governance**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.
- **Operative Owner Defaults**:
  - `OQ-1` default `(a)`: keep `Q5`; do **not** generate/read/run a fresh confirmatory corpus until an admissible quiet-host timing design exists; draft (`DRAFT_NOT_FROZEN`) only.
  - `OQ-2`: no default — blocks confirmatory corpus generation and any confirmatory gate run.
  - Standing review-blocker rule (`OQ-6`): applied in this unit; `AGENTS.md` unchanged.

## 1. Lineage & Root Cause
- **`RL-N18` (`research/referee_exec_20261207/RL-N18/`, `VERDICT.json`)**: `G-MF-5` failed on `CM4b` (`n = 256`) with `7` allocation requests and `1,579,048` bytes per steady interval (`n <= 64` cases were `0/0`). `G-MF-4` was `INCONCLUSIVE` under `Q5` (diagnostic median wall speed-up `3.03x`, LCL `2.75x`, `Ir` ratio `1.007`).
- **Root cause**: `MassDenseLuClient::factor` (`crates/rodas5p-integrators/src/stage_clients/mass_dense.rs`) calls `LuFactorization::new(&self.w)` on every factorization when `n > RODAS5P_FAST_SMALL_LU_MAX` (`64`), allocating a fresh `faer::Mat` and `PartialPivLu` every time.
- **Operative `G-MF-5` source**: `crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs` (`REPO_PRECEDENT`) and owner decision `Q6` (`"keep strict"`): `0` requests, `0` bytes.

## 2. Contract & Steps
1. **`AF-5a` (Pre-edit recording)**: Record bit-exact baseline outputs BEFORE modifying `MassDenseLuClient::factor` into `AF-5/PRE_EDIT_MASS_BASELINE_BITS.json`:
   - `MassDenseLuClient` combined `L\U` factor `u64` bits, `(perm_forward, perm_inverse)`, and `solve_in_place` output `u64` bits across `12` varying `inv_h_gamma` cycles on fixed seeded pencils (`seed = 0xAF50_2026_1208_0001`, diagonal and dense `M`) at `n in {65, 128, 256}`, plus pre-fix steady allocation counts (`> 0`).
   - Full `mass-fast` route (`integrate_rodas5p_fast_client_observed_with_atol`) final state `u64` bits and `WorkCounters` on 6 non-CM synthetic mass problems (`n in {65, 128, 256}`, 3 diagonal-singular DAE and 3 dense-tridiagonal-singular DAE, explicitly documented in `AF-5/SYNTHETIC_TEST_EXCLUSIONS.json` so any future confirmatory corpus excludes them).
2. **`AF-5b` (Zero-alloc in-place `faer` LU for `n > 64`)**:
   - Leave `n <= 64` (`in_place`) path and `LuFactorization` existing behavior 100% untouched.
   - Preallocate `lu: Mat<f64>`, `perm_forward`, `perm_inverse`, `factor_scratch: MemBuffer`, `rhs: Mat<f64>`, `solve_scratch: MemBuffer` in `MassDenseLuClient::new` with `par = faer::get_global_parallelism()`.
   - Assemble `W = M/(h gamma) - J` directly into `lu` with identical IEEE-754 operations and factor/solve in place via `faer::linalg::lu::partial_pivoting::{factor::lu_in_place, solve::solve_in_place_with_conj}`.
3. **`AF-5c` & `AF-5d` (Contracts + `RL-N10` report)**:
   - Dedicated counting-allocator test binary `crates/rodas5p-integrators/tests/mass_dense_alloc_contracts.rs` asserts **`0` requests and `0` bytes** across `12` prewarmed `factor + solve_in_place` cycles and steady prewarmed integration intervals at `n in {65, 128, 256}`, AND **bit-for-bit identity** of factors, permutations, solutions, final states, and `WorkCounters` against `PRE_EDIT_MASS_BASELINE_BITS.json`.
   - Measure and report (without changing `RL-N10` code) steady hot-loop allocations of `BandedTightStageLu`, `BandedTwoWayStageLu` (`Serial`/`Join`), and `SparseLuStageClient` (`Simplicial`/`Supernodal`) in `AF-5/RL_N10_ALLOC_REPORT.json`.
   - Existing tests `mass_fast_client_contracts`, `mass_banded_sparse_client_contracts`, `mass_fast_contracts`, and `default_path_golden` pass; fmt clean; `rodas5p-core` clippy 0 errors; `rodas5p-integrators` lib exact 84 baseline multiset.
4. **`AF-5e` (Draft 2nd Gate — `DRAFT_NOT_FROZEN`, HARD STOP)**:
   - Write `AF-5/prereg_draft/{MASS_FAST_PROMOTION_GATE_R2_DRAFT.json, MASS_FAST_PROMOTION_GATE_R2_DRAFT.md, draft_generate_confirmatory_corpus_r2.py}`.
   - **STOP BEFORE CORPUS GENERATION**: Do **NOT** run the generator, do **NOT** generate/read any confirmatory corpus, do **NOT** freeze, do **NOT** run any confirmatory gate (`OQ-1`, `OQ-2`).

## 3. Stop Rules
- If `0/0` allocation and bit-identity cannot both hold simultaneously: STOP immediately and report the measured trade-off without choosing.
- Always stop before generating or reading any confirmatory corpus (`OQ-1`, `OQ-2`).
