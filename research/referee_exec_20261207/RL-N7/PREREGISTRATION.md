# RL-N7 Preregistration — DOP853 as an Explicit-Only Registry Method

- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Node**: `RL-N7` (`order_index: 13` in `PLAN.json["order"]`)
- **Governance**: `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts
- `research/LEDGER.jsonl` references to `DOP853` (`L-0197`, `L-0198`, `L-0200`) are external SciPy reference integrations only; no native VigilODE DOP853 implementation previously existed.
- Frozen adversarial benchmark (`20261206-adversarial-bench/raw_runs/RAW_RUNS.jsonl`) on `A10_kreiss_nonnormal_zerocross` (`n = 16`, `t in [0, 10]`, 12-point `dense_trajectory`):
  - At `rtol = 1e-8`: `julia_vern7` median `0.9767 ms` (`rel_err = 5.26e-10`, `13,202` RHS), `diffrax_tsit5_jit` `1.0095 ms` (`9.91e-9`), `diffsol_tsit45` `1.3101 ms` (`4.67e-9`, `16,388` RHS), `vigilode_dopri5_dense` `1.7433 ms` (`1.57e-8`, `15,589` RHS), `scipy_dop853` (`9,350` RHS).

## 2. Scope & Invariants
- **New unpinned module**: `crates/vigilode/src/dop853.rs` (exported from `crates/vigilode/src/lib.rs`), implementing Hairer–Nørsett–Wanner Table 5.2 **DOP853** 12-stage 8(5,3) explicit RK, combined `(err_5, err_3)` error estimator, HNW step controller, preallocated stage workspace, and genuine 16-stage 7th-order dense continuous extension (4 extra stages evaluated ONLY when `dense_output == true` or observation interpolation is requested).
- **Explicit-only registry entry**: Register `METHOD_ID_DOP853 = "dop853"` in `crates/vigilode/src/selection/frontend.rs` (re-exported in `crates/vigilode/src/selection.rs`) with `MethodQualification::ImplementedUnqualified` and `MethodAccess::ExplicitOnly`. `General` and `Auto` selection refuse it with `ExplicitChoiceOnly` and produce identical decisions to baseline (`default_path_golden` 11/11, `I2`).

## 3. Arms, Corpus & Thresholds (`PLAN.json` Revision 2)
- **Smooth order test (`DESIGN_RULE`, value `8`)**: Fixed-step convergence test on smooth harmonic/nonlinear IVP verifying observed classical order `~8` (`>= 7.7`) and dense-output interior order `~7` (`>= 6.8`).
- **Benchmark corpus**: `A10_kreiss_nonnormal_zerocross` (`t in [0, 10]`, 12-point `t_eval`, `REFERENCES.json` reference trajectory) across `rtol in {1e-5, 1e-6, 1e-7, 1e-8, 1e-9}` comparing native `Dop853` vs native `Dopri5` (same-process min of two passes) and against frozen `RAW_RUNS.jsonl` best external arm (`julia_vern7`, `diffsol_tsit45`, `scipy_dop853`).
- **Matched-error ratio (`<= 1.25`, `REPO_PRECEDENT`)**: Checked on `A10` at the `1e-8` target; timing remains `diagnostic_only` under `timing_authority = "diagnostic_only"`.
- **Kill criterion**: `none` in `PLAN.json`.
