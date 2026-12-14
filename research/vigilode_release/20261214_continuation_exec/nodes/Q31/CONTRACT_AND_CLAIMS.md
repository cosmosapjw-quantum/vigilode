# Q31 — External Reference Reconciliation, Fair-AB Authority Boundary, Coverage Keys & Lint Hygiene (`external`)

## R1–R10 / C1–C10 Mapping
- **R1–R3 (Q10 Reference Quarantine Reconciliation)**:
  - Re-verified dual-family exact-manifold SciPy `Radau@1e-13` vs `BDF@1e-13` E3 consensus (`amp=0.1` `4.476e-11` dense / `7.343e-13` endpoint; `amp=0.4` `1.031e-10` dense / `2.623e-12` endpoint), confirming the historical `2.72e-8` E3 dispute arose from degree-3 `CONTR5` / `RadauIIA5` off-manifold dense interpolation rather than VigilODE solver defect.
  - Preserved `E1`/`E2` at `rtol=1e-10` reference quarantine (`REFERENCE_QUARANTINED_TARGET` under historical references) and never substituted unapproved references.
- **C1–C7 (Q20 Fair-AB, Q30 Shard Keys & Lint Hygiene)**:
  - Executed `cargo test --locked --offline -p rodas5p-fair-ab --no-fail-fast`: **17/21** test targets passed 100% (`unit` 10/10, `adaptive_global_error_contracts` 4/4, `fair_ab_contracts` 6/6, `global_error_contracts` 9/9, `output_accuracy_assessment_contracts` 9/9, `packet_benchmark_contracts` 5/5, `paired_timing_contracts` 13/13, `r2_timing_authority_contracts` 5/5, `r2_work_coverage_consumer_contracts` 1/1, `r3_aa_batch_contracts` 1/1, `r3_monte_carlo_gate_contracts` 2/2, `r3_raw_protocol_admission_contracts` 3/3, `r3_timing_design_contracts` 4/4, `r4_statistics_contracts` 5/5, `scientific_validity_v2_campaign_contracts` 2/2, `stable_operator_id_contracts` 3/3, `two_arm_v3_campaign_contracts` 2/2).
  - The 4 remaining `rodas5p-fair-ab` test targets (`external_comparator_contracts` 9/10, `numerical_reference_contracts` 3/6, `numerical_reference_v2_contracts` 3/7, `two_arm_admissibility_contracts` 8/9) failed SOLELY with `Os { code: 2, kind: NotFound }` on historical fixture files intentionally omitted from the OQ-6-safe sparse worktree boundary.
  - Timing authority remains **`diagnostic_only`** (`admissible_registry_count = 0`; `L-0007`, `L-0010`, `L-0025` all `Hold`); zero public superiority claims permitted.
  - `Q30` exact shard inventory preserved untouched (`4,263` `--exact` keys; `69` `post_oq6_only` keys strictly unexecuted under `OQ-6 LOCKED`).
  - `cargo fmt --all -- --check`: `0` formatting diffs across the workspace.
  - 5-crate `cargo clippy --locked --offline`: **`0` incremental warnings** in all modified files (`stage_clients/mass_dense.rs`, `rodas5p_fast_dense.rs` H21 lines, `tests/rc_dag_h20_assembly_and_coupled_dae.rs`). Pre-existing upstream warnings in untouched files are explicitly separated and preserved as non-incremental baseline debt.

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| E3 `2.72e-8` historical dispute resolved via dual-family exact-manifold consensus (`Radau@1e-13` / `BDF@1e-13`) | `numerically_checked` | `e3_independent_oracles.json` + `Q10/reference.json` |
| External timing authority is `diagnostic_only` (`admissible_registry_count = 0`); no official product superiority claim | `implementation_verified` | `Q20/timing.json` + `r2_timing_authority_contracts` 5/5 PASS |
| `rodas5p-fair-ab` 17/21 targets 100% PASS; 4 targets fail solely on sparse-omitted historical fixtures (`NotFound`) | `implementation_verified` | `runs/Q31/fair_ab_tests.log` |
| `0` formatting diffs (`cargo fmt --check`) and `0` incremental Clippy warnings in modified files | `implementation_verified` | `runs/Q31/clippy_integrators_clean.log` & `clippy_h20_test_clean.log` |
| `Q30` `4,263` exact keys preserved; `69` `post_oq6_only` untouched (`OQ-6 LOCKED`) | `implementation_verified` | `Q30/coverage_plan.json` |
