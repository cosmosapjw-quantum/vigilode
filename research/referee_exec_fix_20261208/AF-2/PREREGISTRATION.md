# Pre-registration — `AF-2` (`L2Coupled`: `D6`/`D7` Errors, `ALG01`/`ALG04` Lineage Reproduction, and Decision)

- **Unit**: `VIGILODE-REFEREE-EXEC-FIX-20261208`
- **Audit Item**: `AF-2` (from `research/referee_exec_audit_20261208/FIX_PLAN.json`)
- **Base Commit**: `af020d3eff7fa82bec8a1bbcf1e7403a71171d83` (`AF-1` head `acc350c135e2785ddc260000f172b24697f3a839`)
- **Governance**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Runtime Estimate
- **`L-0090` / `L-0093` (`ALG01`, `research/alg01_coupled_stage_target_20261008/`)**: `StageTargetPolicy::L2Coupled` failed the `semilin64` ladder slope item and item 2 (`<= 1.5x` dense twin on `VIG` cells), and showed `33x–987x` LU error inflation on `diagpr128` at budget `20,000`.
- **`L-0094` (`ALG04`, `research/alg04_coupled_target_v2_20261010/`)**: `StageTargetPolicy::L2Coupled` failed `would_pass` items `2_accuracy = false`, `3_ladders = false`, and `4_robustness = false` (while passing `5_target_gain` and `6_small_n`).
- **`RL-N16` (`research/referee_exec_20261207/RL-N16/`)**: `L2Coupled` passed VR1-B 32 cells (`0/32 > 1.5x` twin, max `1.0037x P1`) and `cusp1d` (`8 <= 11` exhausted), and reduced JVPs on `D7` (`0.828x`) and `D6` (`0.244x`), **but `D6` and `D7` errors were not measured** and the `ALG01`/`ALG04` failure lineage was not reproduced.
- **Runtime estimate (pre-run check against 3-hour stop threshold)**:
  - `ALG04` recorded export (`export_runs_alg04`) took `167 s` (`~2.8 min`, per `research/alg04_coupled_target_v2_20261010/PREREGISTRATION.md`), well below `3 hours` (`10,800 s`).
  - `D6`/`D7` error run in `rl_n16_stage_eval_r2` takes `~1.5–2 min` (`<< 3 hours`).

## 2. Scope & Allowed Edits
- `StageTargetPolicy::L2Coupled` lives in the pinned `crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs`; **no solver code is edited**.
- Extend `benchmarks/adversarial_r2/rust_runner/src/bin/rl_n16_stage_eval_r2.rs` (keeping 3-arg `AF-1` invocation unchanged) to compute `D6_c5_fisher_kpp_n200` and `D7_adr_2d_mf_n4096` endpoint errors (`vr1b_err` and `rel_l2_err`) at `rtol in {1e-4, 1e-6}` against read-only `research/vigilode_release/20261206_adversarial_bench/raw_evidence/REFERENCES.json.xz` (decompressed to a temporary directory and cleaned up immediately). Missing references are marked `O`; never synthesized.
- Add new ignored release test `crates/rodas5p-integrators/tests/af2_l2coupled_lineage.rs` reusing `mod alg01_common;` (leaving `alg01_coupled_stage_target.rs` and `alg04_alg06.rs` untouched), exporting the exact `ALG04` schema and evaluating with unmodified `tools/alg04_coupled_target_v2_check.py --base research/alg01_coupled_stage_target_20261008/BASE.json`.

## 3. Arms, Cells, and Rules
- **Arms (`D6`/`D7` table)**: all 15 `r2` arms (`S`, `P1`, `P2`, `RL_N2_REG`, `ProjL2`, `L2Coupled`, `Coupled`, `CoupledGuarded`, `CoupledGuarded2`, `CoupledGuarded2_ALG06`, `DupFix`, `FRG_CurrentW`, `G3_CurrentW`, `StepTied_Client`, `P1_plus_CoupledGuarded2`) plus the dense twin on `D6_c5_fisher_kpp_n200` (`n = 200`; `D7_adr_2d_mf_n4096` at `n = 4096` is matrix-free-only with no dense twin).
- **Arms (`ALG04` lineage)**: all 6 `ALG04` arms (`legacy`, `dup_fix`, `proj_l2`, `l2_coupled`, `coupled_guarded`, `coupled_guarded2`) + dense twins + LU ladder rungs as required by `tools/alg04_coupled_target_v2_check.py`.
- **Rules**:
  - `error <= 1.5x` dense twin where a twin exists (`ALG01`, `L-0090`/`L-0093`/`L-0094`).
  - Same-tolerance `error <= 3x P1` (`VR2-A`).
  - `attempts <= 1.2x P1` (`VR2-A`).
  - `cusp1d` budget-exhausted `<= 11` (`L-0335`).
  - `ALG04` items `2_accuracy`, `3_ladders` (`diagpr128`/`semilin128` budget `20,000` + `semilin64` slope), and `4_robustness` as defined in `research/alg04_coupled_target_v2_20261010/PREREGISTRATION.md` and `tools/alg04_coupled_target_v2_check.py`.

## 4. Decision Table (Pre-registered)
1. **Any recorded `L2Coupled` failure reproduces** (`ALG04` items 2, 3, or 4 fail, or `ALG01` `semilin64` slope / `VIG` item 2 fails): `L2Coupled` is **`N`** for registration (`lineage-consistent`); append correction of `RL-N16-C1` (`CORR-AF2-RL-N16-C1`) to `CORRECTIONS.json`; stop `AF-2` (do **not** draft a confirmation pre-registration).
2. **`D6`/`D7` error rule broken**: `L2Coupled` is **`N`** on that cell; append correction to `CORRECTIONS.json`.
3. **Zero recorded failures reproduce AND `D6`/`D7` meet every rule**: draft (`DRAFT_NOT_FROZEN`) a confirmation pre-registration on a fresh corpus and stop for the owner (`OQ-3`). Registration of `L2Coupled` requires a new owner decision in every case (`OD-R1` named three variants only).
