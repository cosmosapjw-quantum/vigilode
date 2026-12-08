# Pre-registration — `AF-1` (`RL-N16` Harness Facade Callback Contract Fix & Rerun)

- **Unit**: `VIGILODE-REFEREE-EXEC-FIX-20261208`
- **Audit Item**: `AF-1` (from `research/referee_exec_audit_20261208/FIX_PLAN.json`)
- **Base Commit**: `af020d3eff7fa82bec8a1bbcf1e7403a71171d83`
- **Governance**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan Summary
- **`L-0090` / `L-0093` (`ALG01`, `2026-10-08`)** & **`L-0094` (`ALG04`, `2026-10-10`)**: established the `<= 1.5x` dense-twin accuracy rule for matrix-free stage-target variants and documented `L2Coupled` failures on `ALG01`/`ALG04`.
- **`L-0335` (`VR1-B` / `cusp1d`, `2026-11-29`)**: established the shipped `cusp1d(400)` budget-exhausted baseline (`11` exhausted solves for shipped `S` and `P1`, `13` for `P2`, threshold `<= 11`).
- **`VR2-A`**: same-tolerance error `<= 3x P1`; attempt ratio `<= 1.2`.
- **`VIGILODE-REFEREE-EXEC-AUDIT-20261208` (`AF-1`, `cusp1d_audit`)**: demonstrated that the facade callback contract (`crates/vigilode/src/fd.rs:100-135`, `crates/vigilode/src/error.rs:5-30`) treats an `Ok(())` callback with non-finite outputs as terminal (`NonFiniteCallback`), whereas retryable trial states must return `Err(CallbackError::Recoverable(...))`. With `Recoverable`, all five facade arms succeed on `cusp1d(400)` (`547` accepted, `306` rejected; `RL_N2_REG` uses `161,454` JVPs vs `P1`'s `161,462`).

## 2. Contract & Scope
- Facade (`crates/vigilode/src/{fd,error}.rs`) and committed `benchmarks/adversarial_r2/rust_runner/src/bin/rl_n16_stage_eval.rs` stay **unchanged**.
- Copy `rl_n16_stage_eval.rs` -> `rl_n16_stage_eval_r2.rs` (one `[[bin]]` entry in `benchmarks/adversarial_r2/rust_runner/Cargo.toml`; `Cargo.lock` unchanged).
- Change **only**:
  - (a) Every facade closure (`to_facade_mf` and `to_facade_dense_twin`): return `Err(CallbackError::Recoverable(...))` when any RHS, JVP, or dense Jacobian output entry is non-finite.
  - (b) `schema`, `node_id`, and default `out_path` pointing to `research/referee_exec_fix_20261208/AF-1/STAGE_EVAL_SUMMARY_R2.json`.
- Commit `diff -u` as `research/referee_exec_fix_20261208/AF-1/data/rl_n16_r2_vs_r1.diff`.
- Companion driver-level probe test (`crates/rodas5p-integrators/tests/af1_cusp1d_reg_exhausted_probe.rs`): executes `RL_N2_REG`'s exact underlying driver configuration (`FastKernelScope::enter()`, `ls_workspace = true`, `MfStageSolvePolicy::ColumnTested`, `linear.rtol = 1e-10`) on `cusp1d(400)`, verifies exact counter identity (`547` accepted, `306` rejected, `161,454` JVPs) with `RL_N2_REG`, and reports `stage_solve_policy_statistics().budget_exhausted_solves` directly (since `vigilode::Solution` does not carry `budget_exhausted_solves`).

## 3. Inputs & Thresholds (Unchanged from `RL-N16`)
- `VR1-B` references: `docs/vigilode_vr1b_adaptive_krylov_20261129/REFERENCES.json` (32 cells).
- Frozen adversarial fixtures: `/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json`, required SHA-256 `26c788ed94c721374563574ff4259628f31831cd3ed61bc52ddec10460c72a9a` (verified prior to run).
- Registered rules:
  - `VR1-B`: `ok_cells == 32`, `> 1.5x dense twin` subset of `P1` (`ALG01`, `L-0090`/`L-0093`/`L-0094`), `> 3x P1` count == `0` (`VR2-A`), `max_attempts_over_p1 <= 1.2` (`VR2-A`).
  - `cusp1d(400)`: `cusp1d_ok == true`, `budget_exhausted_solves <= 11` (`L-0335`).

## 4. Acceptance & Stop Criteria
- Every driver-level arm (`14` non-`RL_N2_REG` arms) equals `research/referee_exec_20261207/RL-N16/STAGE_EVAL_SUMMARY.json` **field for field**. Any driver-level difference -> **STOP and report**.
- `RL_N2_REG` equals `RL-N16` on all `VR1-B`, `D6`, and `D7` fields and now achieves `cusp1d_ok == true`, `cusp1d_jvps == 161,454` (`0.99995x` of `P1`'s `161,462`), underlying `budget_exhausted_solves <= 11`, and `passes_all_registered_accuracy_and_budget == true`.
- Full scan of every facade-built `Problem::new` / `.jacobian(...)` closure in `benchmarks/adversarial_r2/rust_runner` and `benchmarks/referee_20261207/runner` recorded in `AF-1/FACADE_CALLBACK_SCAN.json`; rerun nothing else unless a committed record carries the failure signature.
