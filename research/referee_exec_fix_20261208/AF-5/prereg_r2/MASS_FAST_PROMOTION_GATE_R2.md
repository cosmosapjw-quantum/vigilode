# PREREG-AF5-MASS-FAST-DEFAULT-R2-20261208 (FROZEN — Attempt 2)

- **Status**: `FROZEN` (committed and pushed prior to creating `confirmatory/` or generating any confirmatory instance or reference)
- **Unit**: `VIGILODE-REFEREE-EXEC-FIX-20261208`
- **Owner Authorization**: `research/referee_exec_fix_20261208/OWNER_DECISIONS_20261208_FOLLOWUP.json` (`OQ-1`, `OQ-2`, `OQ-5`, `OQ-6`, decided 2026-12-08T11:53:05+09:00)
- **Governance (unchanged)**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.
- **Supersedes**: `RL-N18` Attempt 1 (`FAIL` on `G-MF-5` at `CM4b` `n = 256`; `INCONCLUSIVE` on `G-MF-4` under `Q5`).

## 1. Candidate Change Evaluated

For any constant-mass problem admitted by the fast mass route (explicit or finite-difference Jacobian, no events, no shift-`h/2` interior control), compare `VigilODE::solve_mass_fast` (`MassDenseLuClient` with preallocated `FaerInPlaceLu` above `n = 64` per `AF-5`) against the unchanged baseline `Rodas5p::solve`. A `PASS` of this gate qualifies correctness, zero hot-loop allocation, and counted-work non-regression (`CORRECTNESS_ALLOCATION_AND_WORK_NONREGRESSION_QUALIFIED`); it does **not** edit `crates/vigilode/src/solve.rs` and changes no production default.

## 2. Disjoint Fresh Confirmatory Corpus (8 Pre-Fold × 6 Tolerances = 48 Cells + 6 Impasse Cells)

Strictly disjoint from `RL-N18` (`CM1..CM6`, `CM6I`; seeds `2026120702`, `2026120703`), calibration cases `E1..E3`, and `AF-5a` synthetic problems (`0xAF50202612080001`, `n in {65, 128, 256}`):

| Instance | Kind | `n` | Mass Path | `t_span` | Reference Method |
|---|---|---:|---|---|---|
| `CM1R2_pendulum_idx1` | `cm1_pendulum_idx1` | 5 | `<= 64` diag singular | `[0, 2.2]` | Dual external (`DOP853`, `Radau`) |
| `CM2R2_linear_semiexplicit_s2` | `cm2_linear_dae` | 30 | `<= 64` diag singular | `[0, 1.1]` | Closed-form `expm` vs `Radau` |
| `CM3R2_left_transformed_s2` | `cm3_linear_dae_transformed` | 30 | `<= 64` dense singular | `[0, 1.1]` | Left-invariance `T2.1` (`CM2R2`) |
| `CM4R2a_rd_dirichlet_alg_n48` | `cm4_rd_dirichlet_alg` | 48 | `<= 64` diag singular | `[0, 0.45]` | Dual external (`Radau`, `BDF`) |
| `CM4R2b_rd_dirichlet_alg_n96` | `cm4_rd_dirichlet_alg` | 96 | **`> 64` `FaerInPlaceLu` diag** | `[0, 0.45]` | Dual external (`Radau`, `BDF`) |
| `CM4R2c_rd_dirichlet_alg_n192` | `cm4_rd_dirichlet_alg` | 192 | **`> 64` `FaerInPlaceLu` diag** | `[0, 0.45]` | Dual external (`Radau`, `BDF`) |
| `CM5R2_p1fem_heat_multimode_n79` | `cm5_p1fem_heat` | 79 | **`> 64` `FaerInPlaceLu` dense consistent** | `[0, 0.45]` | Closed-form generalized eigen vs `Radau` |
| `CM6R2_vdp_reduced_prefold` | `cm6_vdp_reduced` | 2 | `<= 64` diag singular | `[0, 0.90]` | Dual external (`DOP853`, `Radau`) |
| `CM6R2I_vdp_reduced_impasse` | `cm6_vdp_reduced` | 2 | Impasse (`t_fold = 1.1315`) | `[0, 2.0]` | Impasse failure expected (`G-MF-8`) |

- Tolerance ladder: `[1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]`, `atol = max(1e-12, 1e-2 * rtol)`.
- Reference dispute rule (`REF-DISPUTE`): every non-impasse reference must satisfy `dispute <= 1e-9` and `dispute <= 0.01 * min_rtol = 1e-11`.

## 3. Gate Items (`G-MF-1` .. `G-MF-10`) & Evidence-Based `G-MF-4` Resolution (`OQ-1`)

- **`G-MF-1`**: Exact status parity in both directions across all 48 pre-fold cells.
- **`G-MF-2`**: `max(fast_err, 1e-15) / max(seq_err, 1e-15) <= 1.25` on every cell.
- **`G-MF-3`**: `fast_attempts / seq_attempts <= 1.20` on every cell.
- **`G-MF-4` (Deterministic Work Non-Regression + Diagnostic Wall Timing)**:
  - Confirmatory gate criterion: `fast_work_ir / seq_work_ir <= 1.05` on every pre-fold cell where both routes succeed (`WorkModel V2` counted-work non-regression guard, immune to background workstation load).
  - Diagnostic wall-time metrics (median speedup, 95% bootstrap LCL, `n <= 64` vs `n > 64` median speedups, `/proc/loadavg`) are recorded strictly under `timing_authority = diagnostic_only`.
  - Companion quiet-host paired timing protocol: `QUIET_PAIRED_TIMING_PROTOCOL.json` (`S = 8` independent OS process sessions × `C = 5` representative mass cells × `P = 21` seeded AB/BA pairs after 2 warmups on `taskset -c 2`, aligned with `docs/TIMING_DESIGN_CONTRACT.md` and `L-0025`, executing strictly when `load_1m < 0.5` and `CPU 2`/`CPU 14 < 5.0%` busy at start and end of every session).
- **`G-MF-5`**: `0` heap allocation requests and `0` bytes across the prewarmed hot loop on all 8 pre-fold instances, explicitly covering `n = 79`, `96`, and `192` (`> 64`).
- **`G-MF-6`**: All 9 declared mass keys in `default_path_golden` obey `G-MF-2` against references; non-mass golden keys stay bit-identical.
- **`G-MF-7`**: Refused requests (`Events`, `InteriorEnforce`, `NeedsExplicitJacobian`) stay bit-identical to `Rodas5p::solve` with typed refusal reasons.
- **`G-MF-8`**: All 6 impasse cells of `CM6R2I_vdp_reduced_impasse` fail in both routes.
- **`G-MF-9`**: Both test-only mutants (`stage_mass_term_removed` and `interior_mass_defect_removed`) break `>= 1` confirmatory cell on `G-MF-2`.
- **`G-MF-10`**: Frozen script SHA-256 hashes verified before computing `VERDICT_R2.json`; `confirmatory/` did not exist at freeze; `verdict_mass_gate_r2.py` executes immediately after `rl_n11_mass_gate` before any inspection of `CONFIRMATORY_RUNS.jsonl`.

## 4. Frozen Script SHA-256 Manifest

- `generate_confirmatory_corpus_r2.py`: `f3d1959f2f78225b9be8c70fdfffb4aa5702868ae2c737eeeca3530e8a071445`
- `generate_references_r2.py`: `fe2e5b3dcdb51c13b409b31805430832ea9d1d28b6b682bfa143b54247f2754a`
- `verdict_mass_gate_r2.py`: `7e465baf27bdb1fa3f9b2cce26479664b0bc12879a2642dec4242a88a7c2fe1a`
- `list_declared_mass_golden_keys_r2.py`: `3887e618ee62c9fa10aace9d979d999d496bcc0546cc4a3b7f803ec368bee6a8`
- `run_af5_quiet_paired_timing.py`: `575ae07b61f2c9f335624ef6a139f6c0aa533ddde17757ee3b657133f0550a99`
