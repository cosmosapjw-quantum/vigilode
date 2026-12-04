# VIGILODE-EVO-v1.0 Wave 04 — C9 Independent Adversarial Audit & Single Surgical Fix Pass

- **Auditor**: Independent read-only `research` subagent (`48c80cb6-1af7-4a60-842d-b6b05062c162`, strictly offline)
- **Audited `EXEC_SHA`**: `5a9b17086db5d7c347f43f42ed3e329e1b753cb7`
- **Initial Verdict**: `BLOCKED` (`0 BLOCKER`, `6 MAJOR`, `6 MINOR`, `3 INFO`)
- **Post-Fix Verdict**: **`RESOLVED_FOR_C10_AFTER_SINGLE_FIX_PASS`**

## 1. Verified Sound Foundations
- `R10_THEORY_FREEZE.json`: **17/17** SHA-256 digests matched exact on disk; `PREFLIGHT.json`: **82/82** source pins matched exact on disk.
- Protected paths untouched (`0` diffs in `Cargo.toml`, `Cargo.lock`, `EVOLUTION_SSOT.*`, `crates/rodas5p-integrators/**`, `wave01..wave03`, `vigilode_rdi`; `crates/vigilode/src/lib.rs` strictly `+2` additive lines).
- Zero `unsafe` code, `#![forbid(unsafe_code)]` & `#![warn(missing_docs)]` clean, **0** wave04 clippy diagnostics.
- `C8` campaign & external comparison integrity: **120/120** timed paired cells `parity_ok=true`, **240/240** `exclusive_accounting_valid=true`, 100% official seed `contract_metadata` equality, 100% `H08` marked `not_fresh_holdout: true` & `eligible_learning: false`, `timing_authority: "diagnostic_only"`, `unavailable_wins_counted: 0`, and 16/16 external rows verified against `MEASUREMENTS.jsonl.gz`.

## 2. Single Surgical Fix Pass Summary (`6 MAJOR`, `6 MINOR`, `1 INFO`)
1. **`C9-W4-MAJOR-01` (Short-span rejection spin loop)**: Unified rejection break guard `if step_h <= h_min { break; }` and passed `(h_min, h_max)` into `propose_next_step` in both `SourceSpatial1dWorkspace` and `CausalChartWorkspace`.
2. **`C9-W4-MAJOR-02` (Clock-progress & R3-TIME-01 represented step)**: Added unified endpoint-landing snap residue `(64*eps*max(|t|,|tf|)).min(h/1024)`, represented step `step_h = t_next - t`, and clean exit on `!(t_next > t && step_h > 0.0 && step_h.is_finite())`.
3. **`C9-W4-MAJOR-03` (Swallowed contract errors)**: Restricted retries to `CoreError::NonFinite | LinearSolve | NonlinearSolve` via `is_retryable_step_error`; immediately propagate `InvalidInput`, `Dimension`, `FatalCallback`, etc.
4. **`C9-W4-MAJOR-04` (Atomic dense emission & full `Interval` Horner enclosure)**: Replaced `outward_sum_bound` with zero-allocation `outward_horner_reconstruction_bound` enclosing cubic Horner evaluation of both `c_n(theta)` and `z_n(theta)` via `rodas5p_core::directed::Interval`, and verified all due dense outputs + bounds before committing `next_sample`, `t`, `self.y`, and `stats`.
5. **`C9-W4-MAJOR-05` (Cyclic Sherman–Morrison hardening)**: Added `try_factor_shifted` with full `inv_denom`/`c_prime`/`sm_z` finiteness validation, sign-aware `sm_gamma = 0.5*b0` for opposite-sign skew-periodic corners (`r = sqrt(2)`), and Neumann-mode-preserving `sm_gamma = -alpha` fallback when `|sm_denom| <= 1e-10` on diagonally dominant symmetric periodic operators (`r = 1e11, 1e15`).
6. **`C9-W4-MAJOR-06` (`CC-11` chart & `/ step_h` finiteness)**: Validated `yn0`, `c0..c3`, `r_imp`, `cn_tmp`, `rhs`, `gz_stage`, and `fz_stage` finiteness before every callback/solve.
7. **`C9-W4-MINOR-01..06` & `INFO-01`**: Moved `serde_json::json!` metadata assembly outside `Phase::Integration` (`rdi_evo_wave04_alloc` reuse integration now reports exact `(0, 0)` allocs on `sp-03` and `cc-11`), enforced non-empty `requested_times` ending at `tf`, populated typed `WorkCounters` failure counters & gated `chart_rollbacks` on `pass1_ran`, added `prepared: bool` to `ShiftedStructureCheckedPeriodicLinear`, expanded `VG-1` alloc tests to 1D/2D `SS-04` inside `ImexRosenbrockWorkspace` and fresh/reuse `CC-*`, aligned `WAVE_WALL_CAP_S` & stripped `nonlinear_jvp`/`df_dt` on forbidden arms, and added `h08_policy` to `C8_EXTERNAL_COMPARISON.json`.

## 3. Post-Fix Verification & Parity vs `EXEC_SHA`
- `rustfmt --edition 2024 --check`: clean; `cargo clippy`: **0** wave04 diagnostics.
- `evo_wave04_contracts`: **6/6** passed (including `c9_regression_major_and_minor_hardening`).
- `evo_wave04_alloc_contracts -- --test-threads=1`: **3/3** passed (`(0, 0)` hot-loop allocations across all candidates and seeds, fresh & reuse).
- Rebuilt `--profile measurement` parity across 6 representative C8 cells:
  - `ss-04` (`IMEX-5@1e-6`, `H08@1e-6`): **bit-for-bit identical** (`vector_sha_match = true`, `rel_diff = 0.0`, exact `WorkCounters`).
  - `sp-03` (`IMEX-6@1e-6`, `PR2@1e-8`, `H07@1e-6`) & `cc-11` (`IMEX-6@1e-6`): **100% identical** `accepted`, `rejected`, `rhs_calls`, `linear_matvecs`, `direct_factorizations`, and `direct_solve_calls`; global errors match `EXEC_SHA` to **8–12 significant digits** (`rel_diff = 1.92e-12 .. 1.01e-8`), solely reflecting the `0..1 ULP` `R3-TIME-01` represented-step refinement `step_h = t_next - t`; reuse `Phase::Integration` allocations in `rdi_evo_wave04_alloc` are exact `(0, 0)`. `C8_CALIBRATION_FREEZE.json` and `C8_CAMPAIGN_SUMMARY.json` remain truthfully anchored to `EXEC_SHA`.
