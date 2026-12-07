# PREREGISTRATION — RL-N14 (Lint debt, and the test protocol with the official labels)

- **Node ID**: `RL-N14`
- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Type**: `hygiene`
- **Base Commit**: `1767df2f130884644b079cd5b91c7aa3756bd510` (`research/vigilode-referee-loop-20261207`)
- **Governance**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts

1. **`research/vigilode_release/20261206_owner_decisions/source_pins/OWNER_DECISION_G_E2_1.json`** (`OD-REL-EPOCH-V2-20261206`):
   - `ppsw1_6b_contracts::g3_protected_sources_are_byte_identical` and `ptsw2b_contracts::h2_protected_sources_are_byte_identical` are immutable Epoch-v1 sentinels that must NEVER be edited, re-pinned, `#[ignore]`d, `#[cfg]`d, renamed, deleted, or reported as `PASS`; they are reported strictly as `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`.
2. **`research/vigilode_release/20261206_owner_decisions/source_pins/SELECTED_EPOCH_V2_BASELINE.json`**:
   - Explicitly records `mol_r1_closed_by_epoch_v2 = false`. The three `r = 1` method-of-lines contracts (`mol_cartesian_contracts` `c1_*`, `mol_reaction_contracts` `c7_*`, `mol_sphere_contracts` `c2_*`) are immutable pre-existing failures labeled `MOL_R1_OPEN`.
3. **`research/referee_loop_20261207/RUN.json` (`validation.owner_host_pinned_toolchain_1.94.1`)**:
   - `rodas5p-krylov` had 1 pre-existing `clippy -D warnings` error (`clippy::large_enum_variant` on `enum ProjectionBuffer` in `crates/rodas5p-krylov/src/gmres_into_triggered.rs:21`).
   - Allocation-contract binaries (`vigilode`: `evo_wave04_alloc_contracts`, `evo_wave06_alloc_contracts`; `rodas5p-integrators`: `evo_wave01_alloc_contracts`, `evo_wave02_alloc_contracts`, `evo_wave03_alloc_contracts`) require single-threaded test execution (`RUST_TEST_THREADS=1`) as documented in their headers and pass single-threaded.
4. **`research/LEDGER.jsonl` scan (`L-0070`, `L-0125`, `L-0335`, etc.)**:
   - Confirms `--locked`, `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1`, and `CARGO_BUILD_JOBS=2` unit discipline; no prior contradictory verdict for `rodas5p-krylov` lint cleanup.

## 2. Restated Contract, Acceptance & Kill

- **Contract**:
  1. `crates/rodas5p-krylov` is `cargo clippy --locked -p rodas5p-krylov --all-targets --release --no-deps -- -D warnings` clean on pinned toolchain `1.94.1` without introducing heap allocations (`#[allow(clippy::large_enum_variant)]` on `ProjectionBuffer`, preserving stack `Inline([f64; 33], usize)`).
  2. One documented command (`python3 research/referee_exec_20261207/scripts/run_labeled_suite.py`) runs the `rodas5p-krylov`, `vigilode`, and `rodas5p-integrators` suites under the unit discipline (`rustc/cargo 1.94.1`, `--locked --release --no-fail-fast`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1`) and prints the expected-red list with the official labels.
  3. `CLAUDE.md` is protected and NOT edited; proposed text is written to `research/referee_exec_20261207/RL-N14/PROPOSED_CLAUDE_MD_PATCH.md`.
- **Acceptance**:
  - `F-01`: `cargo clippy --locked -p rodas5p-krylov --all-targets --release --no-deps -- -D warnings` exits `0` on `1.94.1`; `cargo fmt -p rodas5p-krylov -- --check` exits `0`.
  - `F-02`: `run_labeled_suite.py` exits `0` with expected-red list **exactly**: `ppsw1_6b_contracts::g3_protected_sources_are_byte_identical` and `ptsw2b_contracts::h2_protected_sources_are_byte_identical` (`HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`), and `mol_cartesian_contracts` (`c1_*`), `mol_reaction_contracts` (`c7_*`), `mol_sphere_contracts` (`c2_*`) (`MOL_R1_OPEN`, `mol_r1_closed_by_epoch_v2 = false`); zero other failing tests.
  - Both pin checks (`verify_immutable_pins.py` 60/60, `epoch_v2_source_baseline_contracts` 3/3) pass.
- **Kill**: `none` (unexpected red tests outside the exact 5-test list stop execution for re-planning).

## 3. Threshold Provenance

- None (`threshold_basis = []`; software/protocol exact-match checks only).
