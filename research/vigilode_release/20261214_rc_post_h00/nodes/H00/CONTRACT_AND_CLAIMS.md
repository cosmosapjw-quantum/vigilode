# Node H00 — Owner Cost & Repair Scope Authorization (`cost_scope`)

- **Node ID**: `H00` (`mode: owner`, `deps: ["S02"]`, `artifact: cost_scope`, `attempt_cap: 1`)
- **Authorizing Owner**: `owner-cosmosapjw-approved-20261214`
- **Authorization Timestamp (KST)**: `2026-12-14T07:54:27+09:00`
- **Verbatim User Authorization**:
  > `"ctxc는 직접 수정을 허가할게. 그리고 나머지 사항들은 권장하는 안들을 승인할게. 이어서 진행해줘."`
- **Bound Input Checkpoint**:
  - Branch: `research/vigilode-rc-dag-exec-20261213`
  - Commit: `eeef8f42141296a608c1843a7a0bb7646af6f7e2`
  - External Closeout Receipt: `/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/PUBLISHED_CLOSEOUT.json` (`SHA-256: f1285c044274991b8a670fd47f5895bef5be38595367ca3d2d258bc3c79fcdfb`)
  - Ledger Head at Authorization: `f601bb7d075f895c1f5dc7696977a03c712fa9d2e24c117c293eebacc7bc44f7` (`records: 19`)

## Authorized Scope (3 Approved `OWNER_REVIEW_QUEUE` Recommendations)

1. **`H00` (`H0 + nonfinite` Fusion & Strict `< 1.20` Historical Cost Target)**:
   - Authorize `H10 -> H20 -> H30` cost isolation and single-pass `H0 + nonfinite` assembly/layout fusion on `MassDenseLuClient` (`crates/rodas5p-integrators/src/stage_clients/mass_dense.rs`) atop frozen `H1`.
   - Preserve the historical strict `< 1.20` `final/guard` C8 cost target across `n in {64, 65, 180}` without post-hoc relaxation; any remaining miss must be reported honestly as `speed_target = false`.
   - Maintain `0` false successes, `0 req / 0 B` direct & steady-state hot-loop allocations, full-matrix `AssemblyNonFinite` error priority over earlier-row defects, factor invalidation on failure, `faer` factor bit-identity, and Candidate B explicit opt-in status.
2. **`MAJOR-Q10-SAFE-MASS-COUPLED-DAE` Repair Scope**:
   - Authorize minimal mathematically exact repair in `MassDenseLuClient::check_post_solve_safety` for non-diagonal coupled singular-mass DAE blocks (such as `E3_transistor_amplifier_dae`), using Higham Theorem 9.4 LU-factor backward stability plus local WRMS forward-uncertainty bounds on the cold fallback path (`0.00 ns` hot-path cost) while maintaining `0` false successes across all 255 + ADV + 48 mask + 108 producer + 18 oracle + 377 H40 + coupled-DAE adversarial tests.
3. **`MAJOR-S02-PREDICATE` Hardened Verifier Posture**:
   - Keep frozen parent `20261213_rc_mass_cost/verify.py` immutable and enforce `20261213_rc_dag_exec/harness/hardened_verify.py` (`20/20` negative controls) for all post-`H00` C8/oracle evidence.

## Explicitly Unapproved / Still-Locked Gates

- **`J20` (`mode: owner`)**: Candidate scope, production default routing (`crates/vigilode/src/solve.rs` stays untouched), version string, Epoch migration, `r=1` MOL / `c5 n=800` support scope, and `L-0025` timing authority remain **LOCKED** until independent `J10` audit completes.
- **`OQ6` (`mode: owner`)**: **STRICTLY LOCKED** — zero opening, checkout, generation, or build-input use of any `*holdout*` or `*confirmatory*` file; `V10..V15` remain blocked.
- **`R00` (`mode: owner`)**: Official release `0.3.0-exp.2` remains **`HOLD`**; no official tag, package publish, or `wave07`.
- **Epoch v3 120-Pin Invariance**: All 120 files in `research/epoch_v3_mass_fast_20261209/SELECTED_EPOCH_V3_BASELINE.json` remain untouched (`pins.py`: `119 byte_verified + 1 metadata_only`).

## Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| Owner explicitly authorized `H0+nonfinite` fusion, strict `< 1.20` historical target retention, `MAJOR-Q10-SAFE-MASS-COUPLED-DAE` coupled-DAE repair, and `MAJOR-S02-PREDICATE` hardened verifier posture on 2026-12-14T07:54:27+09:00 KST. | `owner_authorized` | `cost_scope.json`, `review.json` |
| Downstream owner gates `J20`, `OQ6`, and `R00`, official release `0.3.0-exp.2 HOLD`, `original_G0_achieved = false`, `timing_authority = diagnostic_only`, and Epoch v3 120-file pins remain strictly locked. | `governance_bound` | `cost_scope.json`, `validation.json` |
