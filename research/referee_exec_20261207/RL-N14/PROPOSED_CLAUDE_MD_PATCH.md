# Proposed `CLAUDE.md` Update (NOT applied — `CLAUDE.md` is protected)

Proposed section to append under `## Commands` in `CLAUDE.md` upon owner approval:

```markdown
## Unit-discipline full suite command (RL-N14)
Run the workspace suites single-threaded under the pinned 1.94.1 toolchain so
the allocation-contract binaries (`evo_wave01..04,06_alloc_contracts`) do not
contend across threads, and classify the five immutable expected-red tests with
their official governance labels:

    python3 research/referee_exec_20261207/scripts/run_labeled_suite.py

Environment enforced by the runner:
- `CARGO_BUILD_JOBS=2`
- `RUST_TEST_THREADS=1`
- `RAYON_NUM_THREADS=1`
- `cargo test --locked --release --no-fail-fast`

Official expected-red list (never reported as PASS, never edited or ignored):
- `ppsw1_6b_contracts::g3_protected_sources_are_byte_identical` -> `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`
- `ptsw2b_contracts::h2_protected_sources_are_byte_identical` -> `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`
- `mol_cartesian_contracts` (`c1_*`), `mol_reaction_contracts` (`c7_*`), `mol_sphere_contracts` (`c2_*`) -> `MOL_R1_OPEN` (`mol_r1_closed_by_epoch_v2 = false`)

Lint gates (pinned 1.94.1):
- `cargo clippy --locked -p vigilode --all-targets --release --no-deps -- -D warnings`
- `cargo clippy --locked -p rodas5p-krylov --all-targets --release --no-deps -- -D warnings`
```
