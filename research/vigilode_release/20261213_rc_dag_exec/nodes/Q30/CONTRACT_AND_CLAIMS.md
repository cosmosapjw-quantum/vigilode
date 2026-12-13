# Node Q30 — 회귀 실행기 보수 (Coverage Plan, Exact-Match Sharding & CI Audit)

- **Node ID**: `Q30` (`mode: dev`, `deps: ["S02"]`, `artifact: coverage_plan`, `attempt_cap: 3`)
- **Release Posture**: `0.3.0-exp.2 HOLD`, `OQ-6 LOCKED` (0 protected files on disk, 0 opened), zero existing worktree files modified, zero `cargo` invocations during static Q30 audit.

## R1–R10 / C1–C10 Contract Correspondence

| Stage | Scope in `Q30` | Evidence / Verification |
|---|---|---|
| R1–R2 | Audit `.github/workflows/production.yml`, `.github/workflows/ignored-tests.yml`, `tools/ci/select_tests.py`, `tools/check_ignored_tests_in_ci.py`, and `research/vigilode_release/20261205_full_gate/FULL_RELEASE_GATE_RESULT.json` (all 5 SHA-256 pinned). | `coverage_plan.json#audited_ci_and_gate_files` |
| R3–R4 | Statically tokenize and module-tree parse all `#[test]` and `#[ignore]` functions across the **5 production normal crates** (`rodas5p-core`, `rodas5p-krylov`, `rodas5p-integrators`, `vigilode`, `vigilode-coupled`) and **7 ignored-tests CI crates** (+ `rodas5p-fair-ab`, `rodas5p-cli`), including `sample_test!` macro expansion (`8` tests) and multi-target `#[path]` re-inclusions (`stiff_benchmark.rs` × 7 targets, `fd.rs` × 2 targets). | `build_coverage_plan.py`, `coverage_plan.json#static_inventory` |
| R5–R6 | Prove **zero regex-prefix/substring collisions under mandatory `--exact`**: detect all **2 prefix** and **7 substring** collisions within identical target binaries without `--exact` (`alg01_coupled_stage_target::export_base`/`_alg03`, `export_runs`/`_alg03`, `dae_*::training`/`audited_training`, `dae_resource_baseline_contracts::refusals`/`bounded_affine_source_refusals_and_cancellation`, `physical_event_contracts::holdout`/`precision_holdout`), and verify 0 collateral matches for both `ignored-tests.yml` `--skip` filters. | `coverage_plan.json#collision_audit` |
| R7–R8 | Enforce strict `OQ-6` quarantine: verify 0 protected files on disk and 0 opened; record `171` repo-wide / `10` crate-level (`8` test targets + `2` examples) sparse-excluded paths strictly via `git ls-tree --name-only` metadata; flag all **61** on-disk test functions mentioning `holdout` or `confirmatory` as `OQ6_DEFERRED_UNTIL_OWNER_OPENING` and segregate all **69** (`61 + 8`) into `post_oq6_only` (`argv: null`, `executable_before_oq6: false`). | `coverage_plan.json#oq6_isolation`, `shard_plan.jsonl.gz` |
| R9–R10 | Verify both CI negative-control gates from pre-captured read-only logs (`q30_neg_kill_gate.log`, `q30_neg_merged_hook.log`, `q30_exits.txt`: exit `101`, exact panic signatures, `0 passed; 1 failed`), reconcile `q30_check_ignored.log` (`173/173` reachable, `0` excluded) with static unique ignored definitions (`173`), and map all historical exact failure IDs (`B1..B7`, `mol_cartesian::c1`, `mol_reaction::c7`, `mol_sphere::c2`, `ppsw1_6b::g3`, `ptsw2b::h2`, `imex_frg_router::d_a2`, `c5_measured_crossover_paired_interleaved` n=800, `spatial_adjoint_contracts` 58-test dev timeout, `vigilode-bench` MSRV 1.99.0 mismatch, 4 tracked-file mutators). | `coverage_plan.json#precaptured_ci_and_negative_control_verification`, `#historical_failure_mapping` |
| C1–C5 | Emit deterministic, resumable `--exact` shard plan (`shard_plan.jsonl.gz`, `4,263` shards, gzip `mtime=0`) and run non-destructive `select_tests.py` `self-test` + full-mode selector audit (5-crate normal & 7-crate ignored, zero `cargo` calls, outputs strictly in `$RUN`), documenting 5 structural selector defects (`SEL-DEFECT-01..05`). | `shard_plan.jsonl.gz`, `$RUN/selector_full_mode_audit.json` |
| C6–C10 | Execute `build_coverage_plan.py` twice with assertions enabled (`python3 -B`) confirming byte-identical deterministic digests across runs, 4 distinct non-empty JSON SHA-256 digests (`coverage_plan.json`, `raw_manifest.json`, `validation.json`, `review.json`), zero existing `$WT` modifications, and self-review sign-off. | `raw_manifest.json`, `validation.json`, `review.json` |

## Static Inventory & Shard Bucket Summary

- **Unique source `#[test]` definitions (7 crates)**: **`4,146`** (`4,139` raw tokenized `#[test]` − `1` `macro_rules! sample_test` body + `8` `sample_test!` expansions; `0` unvisited files with tests).
- **Compiled target-binary test instances (7 crates)**: **`4,250`** (`4,146` + `90` from `crates/rodas5p-cli/src/stiff_benchmark.rs` included via `#[path]` across 7 targets + `14` from `crates/vigilode/src/fd.rs` included in 2 targets).
- **Unique source `#[ignore]` definitions (7 crates)**: **`173`** (`197` compiled instances = `173 + 24` from `stiff_benchmark.rs`'s 4 ignored tests in 6 extra targets), matching `q30_check_ignored.log` (`173 reachable from CI, 0 documented exclusion(s)`) **173/173** (delta vs `176` in `20261205_full_gate` = `3` ignored tests in OQ-6 sparse-excluded holdout files).
- **Shard plan (`shard_plan.jsonl.gz`, `4,263` rows total)**:
  - `pre_oq6_normal_5crate`: **`3,688`** (`--exact`)
  - `pre_oq6_normal_5crate_doc`: **`5`** (`--doc`, one per production library crate)
  - `pre_oq6_ignored_7crate`: **`186`** (`--profile measurement -- --ignored --exact`)
  - `pre_oq6_negative_controls`: **`2`** (`NC-01` kill gate, `NC-02` merged hook; `--profile measurement -- --ignored --exact`)
  - `pre_oq6_explicit_feature_gated`: **`57`** (`--features <...> -- --exact`)
  - `diagnostic_research_cli_normal_2crate`: **`256`** (outside 5-crate `production.yml` normal scope; `--exact`)
  - `post_oq6_only`: **`69`** (`61` on-disk functions mentioning `holdout`/`confirmatory` + `8` sparse-excluded protected test target placeholders; `argv: null`, `executable_before_oq6: false`, locked until owner `OQ6`).

## Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| Without `--exact`, there are 2 prefix collisions and 7 substring collisions within identical target binaries; with mandatory `--exact`, regex-prefix and substring collisions are provably `0`. | `derived_and_implementation_verified` | `coverage_plan.json#collision_audit`, `shard_plan.jsonl.gz` |
| Both CI negative-control gates fail with exit `101` and their exact frozen panic signatures (`KILL GATE: 2.143x ...` and `the merged hook accepted a stage solution with residual`). | `implementation_verified` | `q30_neg_kill_gate.log`, `q30_neg_merged_hook.log`, `q30_exits.txt` |
| `check_ignored_tests_in_ci.py` (`173/173` reachable) reconciles 100% with static module-tree parsing (`173` unique source `#[ignore]` defs, `197` compiled binary instances). | `implementation_verified` | `q30_check_ignored.log`, `coverage_plan.json#static_inventory` |
| `OQ-6` remains strictly locked (`0` protected files on disk, `0` opened, `69` `post_oq6_only` shards quarantined with `argv: null`). | `implementation_verified` | `coverage_plan.json#oq6_isolation`, `validation.json` |
| `tools/ci/select_tests.py` `self-test` and full-mode selection pass, while 5 concrete runner defects (`SEL-DEFECT-01..05`) are documented for `J00`/`V14`. | `implementation_verified` | `$RUN/selector_full_mode_audit.json`, `review.json` |
| Historical blockers `B1..B7` and all exact failure IDs (`c1`, `c7`, `c2`, `g3`, `h2`, `d_a2`, `c5 n=800`, `spatial_adjoint_contracts` 58, `vigilode-bench` MSRV 1.99.0, 4 B7 mutators) are mapped to current `HEAD` status. | `implementation_verified` | `coverage_plan.json#historical_failure_mapping` |
| Frozen `r=1` MOL failures (`c1`, `c7`, `c2`) and `c5 n=800` GMRES(600) exhaustion remain preserved/unresolved pending `P10`/`P11`/`P12`/`P20`; full post-OQ6 CI replay remains blocked until `V14` after owner `OQ6`. | `unresolved` / `blocked` | `validation.json#claim_classifications` |
