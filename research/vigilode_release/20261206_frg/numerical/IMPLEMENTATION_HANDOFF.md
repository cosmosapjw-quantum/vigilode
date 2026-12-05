# Router correction applied; native validation belongs to parent

Date: 2026-12-06 Asia/Seoul. Base commit: 472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a.

The child owner applied router_test_proposal.patch only to crates/vigilode/tests/imex_frg_router_contracts.rs. Exact separable dense interpolation now explicitly requests InteriorError::Off. The other dense branches retain their existing options. Default policy, Unsupported guard, error threshold, callback-refusal contracts and all production sources are unchanged.

This corrects the positive test's request to the supported API contract. It does not implement separable interior-error enforcement. REVIEW_KO.md is the preserved read-only primary-pass analysis; APPLY_RECEIPT.json records the later authorized application. Native status is NOT_RUN_PARENT_SINGLE_OWNER until the coordinator records real commands and results.

## Required native checks

Working directory: /home/cosmosapjw/worktrees/vigilode-frg-release-20261206. Parent chooses and records the shared Cargo environment/target, finite timeout and resource caps. Execute sequentially under the parent's single native-execution owner.

```sh
cargo test --locked -p vigilode --test imex_frg_router_contracts -- --exact d_a2_frg_pencil_selects_s04_dc1_on_mild_periodic_2d_and_supports_dense_output --nocapture
cargo test --locked -p vigilode --test prepared_sparse_interior_contracts -- --exact separable_dense_router_refuses_unsupported_control_before_callbacks --nocapture
```

The positive test retains its external dense-error <1e-3 assertion. The refusal test must still reject both WFilteredEnforce and Enforce before any callback and must still run Off successfully. Do not call this implemented/verified until both native results exist.

## Preserved release blockers

The three frozen MOL convergence tests remain FAIL release blockers. Their acceptance threshold, ladder, sampled observable, source and original logs were not edited. Newly derived and independently calculated results explain the failures without relabelling them as passing. Source SHA256 values are recorded in source_identity.json and independently re-read after patch application in MOL_PRESERVATION.json.

The attached FRG/HoTT consumer-identity principle prevents substituting the continuous-band observable q for the mesh-indexed sampled maximum q_n. Such a substitution changes the consumer and the numerical claim. The continuous-band calculation in run_001/result.json is diagnostic only. Dense interpolation and enforced interior error are likewise separate consumers; enabling an interpolation readout does not establish an ODE error enclosure.

## Preserved independent evidence

check_discrete_models.py, contract.json, original_observations.json and run_001 were copied byte-for-byte from the scratch analysis root. APPLY_RECEIPT.json records every transferred hash. This Mathbox run occurred in the recorded scratch environment, not on the native remote workstation. Its manifest is unchanged, including original source locations and software identity. No rerun was performed during transfer.

skill_context_used: physmath-research-loop1.3.0/C1-C3/POLICY_INTEGRATION; Mathbox computation-audit4.0.0 runner v2; attached IMPLEMENTATION_CONTRACTS and DECISIONS; current AGENTS.md and RELEASE_SSOT. No additional agent or reviewer was spawned.
