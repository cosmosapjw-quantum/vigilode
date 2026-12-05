# Completed all-target Clippy inventory and next bounded batches

B2 all-target status remains **FAIL**. This report preserves the remaining engineering work; it does not promote release qualification. No production source, frozen coefficient, numerical threshold, test assertion, or lint policy was modified during this inventory.

## Recorded run and exact counting rules

ENGINEERING_CLIPPY_INVENTORY completed with exit 101 after 40.334031 seconds, without timeout or source mutation during the run. It selected cargo clippy -p vigilode -p rodas5p-core --all-targets --locked --keep-going --no-deps -- -D warnings. The keep-going flag exposes additional independent failures without changing the selected packages and targets.

Input: native/logs/ENGINEERING_CLIPPY_INVENTORY.stderr.log, 189593 bytes, SHA-256 8c8766dc3053978ed9666ffca97458c36acbc86e466e24c2a40e7e6535b3f8ec. The source manifest SHA-256 is 87c4bfb9ece1db4f148a510b98eafe3d5e0b95571ae94cc78b11a3f2012def48. The parser checks both identities against the completed command receipt before classifying anything.

The completed log contains **459 error headers = 389 actual rendered diagnostic blocks + 70 compilation-failure summary headers**. An earlier count from an in-progress log is not the final count.

Lexically normalizing source paths yields **323 unique (file, line, lint) entries across 69 files**. Including columns yields **326 unique entries**. Thus 63 rendered occurrences repeat an identical canonical span/lint, while 3 more entries share a line/lint but have distinct columns. The overall reduction from 389 to 323 is not entirely repeated compiler work.

The 70 failed-target summaries sum to 1937 reported errors. Shared source is compiled under multiple targets, and rendered diagnostics are not a complete per-target multiplicity listing; **1937 is not a unique defect count** and must not be added to 389. This log contains zero compiler E-code diagnostic blocks and zero unclassified blocks. That observation is not a successful-build claim.

## Source and target scope

| Source scope | Printed diagnostics | Unique file/line/lint |
|---|---:|---:|
| example_source | 333 | 267 |
| integration_test_source | 35 | 35 |
| benchmark_source_included_by_example | 20 | 20 |
| library_test_configuration | 1 | 1 |

The one library-source diagnostic is crates/vigilode/src/solve.rs:2993, clippy::items_after_test_module, triggered in the library test configuration. It is separate from the parent's ordinary --lib proof.

The 20 benchmark-source diagnostics are files included by examples from the independent vigilode-bench crate. That standalone benchmark workspace is not selected by -p vigilode -p rodas5p-core. No actual benches-target diagnostic occurs here. Another 58 rendered diagnostics use example code through integration-test include paths; canonical source grouping correctly assigns them to the example source.

Failed targets comprise 59 examples, 10 integration tests, and 1 library test configuration. The full selected target set still fails.

## Highest-count lint groups

| Lint group | Printed diagnostics | Unique file/line/lint |
|---|---:|---:|
| dead_code | 85 | 84 |
| clippy::needless_range_loop | 83 | 79 |
| clippy::excessive_precision | 96 | 45 |
| clippy::too_many_arguments | 26 | 22 |
| unused_imports | 21 | 21 |
| clippy::type_complexity | 24 | 20 |
| unused_assignments | 12 | 12 |
| clippy::collapsible_if | 11 | 9 |
| clippy::large_enum_variant | 4 | 4 |
| clippy::nonminimal_bool | 4 | 4 |

Rustc repeats neither every explanatory lint note nor every include-path spelling. When a note is absent, the parser records explicit message-based classification for unused_imports, unused_assignments, unused_variables, or dead_code. A value assigned but never read is classified as unused_assignments, not dead_code. Every row records its lint identity source.

## Highest-concentration source files

| Source | Unique file/line/lint |
|---|---:|
| crates/vigilode/examples/imex_adversarial_bench/peers.rs | 51 |
| crates/vigilode/examples/vr3a_step_alloc.rs | 15 |
| crates/vigilode/examples/vr2c_cache_parity.rs | 14 |
| crates/vigilode/tests/spatial_adjoint_contracts.rs | 14 |
| crates/vigilode/examples/vr4a_support/modal.rs | 11 |
| crates/vigilode/examples/vr5a_mol_switch.rs | 11 |
| crates/vigilode/examples/vr5c_mol.rs | 11 |
| crates/vigilode/examples/dual_b0_baseline.rs | 9 |
| crates/vigilode/examples/vr3e_peer_common_w.rs | 9 |
| crates/vigilode-bench/src/spatial_grid.rs | 8 |
| crates/vigilode/examples/rdi_validation.rs | 8 |
| crates/vigilode/examples/vr4b_joint_retry.rs | 8 |

All **69 of 69 canonical source files with remaining diagnostics are byte-identical at captured run identity to base commit 472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a**. This supports that the remaining reported source issues lie in unchanged files. It does not assert an earlier compiler version would have produced the same diagnostics, nor independently prove every edited path correct.

## New cache examples

The captured source manifest includes all three new files:

- crates/vigilode/examples/frg_dense_cache_probe.rs
- crates/vigilode/examples/frg_dense_cache_probe_alloc.rs
- crates/vigilode/examples/frg_dense_cache_probe_support/mod.rs

Their current bytes still match the run's captured hashes. There are **zero reported diagnostic spans and zero failed-target summaries** naming these files or targets. This establishes absence of reported issues in this completed inventory. A focused cache-target build/Clippy/test receipt remains the acceptance evidence for the new cache work; this inventory does not substitute for it.

## Next minimal batches — proposed, not executed

### 1. Preserve the already-scoped library proof

Keep the parent's exact --lib result as a separate receipt. A passing library-only result may substantiate the earlier source repair; it must not be labeled an all-target B2 pass. Conversely, failures confined to historical examples must not erase a valid limited library result.

### 2. One library-test layout item

If independently authorized, inspect solve.rs:2993 and move the existing test module after the following implementation without altering code bodies. Validate that library-test target. This is one module-placement issue, not a change to solver arithmetic.

### 3. Two FRG contract test files: seven entries

- rodas5p-core/tests/frg_connection.rs: one indexed loop plus three useless_vec occurrences.
- rodas5p-core/tests/frg_imex_algebra_contracts.rs: three indexed loops.

Keep this a bounded test-only batch. Preserve coefficient arrays, dimensions, arithmetic order, exact comparisons, and all assertions. Run only the corresponding test targets and Clippy selectors first. No test removal or target disabling.

### 4. Small facade tests and spatial tests as separate batches

The small direct-test set contains eight entries across scoped_release_qualification, a2_backend_and_probe_contracts, event_transaction_portfolio, r2_sphere_crossover, and api_policy_contracts. Spatial_adjoint_contracts.rs alone has fourteen entries and merits its own bounded pass. Its existing allocation/measurement helpers must not be deleted simply because their current uses are absent: first determine the relevant benchmark or test path and preserve the intended evidence.

The remaining six direct integration-test entries are in imex_adversarial_peer_contracts.rs. Its imported peer coefficient source has its own much larger shared-source group and must be handled under the frozen-coefficient contract below.

### 5. Example and benchmark utility ownership

For the twenty included-bench rows, determine the exact API each including example uses. Prefer a justified narrow utility boundary when it reduces shared-source lint exposure. Do not delete standalone benchmark public utilities because one example does not call them. These diagnostics do not establish that the separate benchmark crate fails its own build.

For ordinary unused imports, unused assignments, private callback types, and helper arguments, form small owner-scoped batches rather than a repository-wide sweep. Re-run the named example target and preserve source/measurement identity for that batch.

### 6. Frozen coefficient and historical example provenance

imex_adversarial_bench/peers.rs dominates shared failures. There are 45 unique line-level excessive_precision entries overall, many emitted through multiple include paths. Do not apply automatic decimal truncation, rewrite frozen tables, remove reference assertions, or add file-wide/module-wide allowances.

Before any future coefficient edit, preserve the original bytes, identify coefficient authority, establish exact binary64 bit identity for the proposed representation, and run the corresponding order/peer contract evidence. If preserving the original literal is itself the contract, any future item-specific lint expectation needs an explicitly reviewed reason and bounded scope. No such policy or source change was made here.

### 7. Stop at the finite research boundary

Completing every historical-example lint is not a handoff condition for this finite cache study. Preserve the remaining inventory and keep full all-target B2 FAIL. Overall release qualification remains a separate HOLD until its required evidence actually passes. Do not turn this inventory into an unbounded repair or audit loop.

## Reproduction and artifacts

Run python3 research/vigilode_release/20261206_frg/engineering/parse_clippy_inventory.py from the repository. It performs read-only input analysis and rewrites only its derived JSON/CSV outputs. It refuses a mismatched log, missing completion, mutation during the run, or unclassified diagnostic.

- CLIPPY_ALL_TARGET_INVENTORY.json: input identities, every occurrence, canonical unique entries, target summaries, source provenance, and cache-file observations.
- CLIPPY_DIAGNOSTICS.csv: flat list of all 389 printed diagnostic occurrences.
- parse_clippy_inventory.py: deterministic classification and deduplication.
- CLIPPY_NEXT_MINIMAL_BATCHES.md: this bounded interpretation and next-batch proposal.

## Evidence status

The completed command receipt establishes exit status, elapsed time, timeout status, and source stability. Parser execution verifies input hashes, header decomposition, canonical deduplication, complete classification, and base-source identity comparisons. This agent ran no additional Cargo command and made no further production code edit. Numerical behavior, release acceptance, and solver promotion are not conclusions of this inventory.
