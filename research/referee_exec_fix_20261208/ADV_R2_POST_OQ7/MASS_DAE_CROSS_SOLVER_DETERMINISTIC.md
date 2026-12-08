# Post-OQ-7(a) 5-Ecosystem R2 Deterministic Parity & 9-Arm Mass-DAE Audit

- **Unit**: `VIGILODE-REFEREE-EXEC-FIX-20261208`
- **Timestamp (KST)**: `2026-12-08T15:17:21+09:00`
- **Scope**: `LOAD_INDEPENDENT_DETERMINISTIC_ACCURACY_WORK_ALLOC_ONLY` (no wall-clock speed rankings under load; quiet-host rotated timing is gated separately in `run_quiet_mass_adversarial_timing.py`)
- **Governance**: `official_release=HOLD`, `original_G0_achieved=false`, `production_default_changed=false`, `no_wave07=true`, `timing_authority=diagnostic_only`, `external_wins_substitute_for_G0=false`

## 1. Post-OQ-7(a) R2 Selftest & 5-Ecosystem Model Parity

| Check | Status | Headline |
| --- | --- | --- |
| `D-01` Frozen trees byte-identical | `PASS` | 3/3 frozen trees unchanged |
| `D-02` Frozen anchor state parity (`<= 1e-12`) | `PASS` | 8/8 anchor arms match frozen baseline |
| `D-05` `linear_solves` single-count | `PASS` | 8/8 arms verified |
| `D-06` Allocator + Suite-E `1e-6` end-to-end alloc reduction | `PASS` | `prepared_sparse` OK; `mass_fast` reduces end-to-end calls `64.9x–252.5x` vs default |
| `B6` Registered `L2_structured` arms | `PASS` | 3/3 arms `COMPLETE_OK` |
| `B4` 5-ecosystem model parity (`<= 1e-12`) | `PASS` | 34 cases; max `f(y0)`=2.60e-14, `f(probe)`=2.82e-14, `Jv`=5.31e-16 |

## 2. 9-Arm Cross-Ecosystem Mass-DAE Completion Summary (`12` cells = `E1–E3` × `rtol 1e-4..1e-10`)

> Python `SciPy`/`Diffrax` return `UNSUPPORTED` on singular constant mass-matrix DAEs $M y' = f(t,y)$ in R2. All 9 compiled/JIT arms span Rust, C SUNDIALS, Fortran Hairer, and Julia SciML.

| Arm | Ecosystem | League | `COMPLETE_OK` / 12 |
| --- | --- | --- | ---: |
| `vigilode_reg_mass_fast` | `rust_vigilode` | `L2_structured` | 12/12 |
| `vigilode_rodas5p_mass` | `rust_vigilode` | `L1_blackbox` | 12/12 |
| `diffsol_bdf_mass` | `rust_diffsol` | `L1_blackbox` | 8/12 |
| `ida_dense` | `c` | `L1_blackbox` | 10/12 |
| `radau5_mass` | `fortran` | `L1_blackbox` | 12/12 |
| `rodas_mass` | `fortran` | `L1_blackbox` | 12/12 |
| `julia_rodas5p_mass` | `julia` | `L1_blackbox` | 12/12 |
| `julia_radauiia5_mass` | `julia` | `L1_blackbox` | 11/12 |
| `julia_fbdf_mass` | `julia` | `L1_blackbox` | 9/12 |

## 3. `vigilode_reg_mass_fast` vs `vigilode_rodas5p_mass` Parity, Work Savings & End-to-End Allocations

> **Allocation scope note**: `rust_bench_alloc` wraps full end-to-end `build_problem_dense` + `MethodRegistry::route_with` + `MethodRegistry::solve(dense_output=true)` + `extract_states_from_solution` (which includes per-accepted-step `Solution`/`DenseSegment` trajectory storage). Steady-step stage-client hot-loop `0/0` zero-allocation is verified separately by `AF-5/prereg_r3/VERDICT_R3.json` (`G-MF-5` `8/8 PASS`) and `AF-5/FAER_RAYON_UNIFIED_ZERO_ALLOC_RECEIPT.json`.

| Case | `rtol` | Ref Status | `fast` vs `default` max rel diff | Work `G-MF-3/4` (RHS / Jac delta, att ratio) | `fast` end-to-end (calls / B) | `default` end-to-end (calls / B) | Call / Byte reduction |
| --- | --- | --- | ---: | --- | ---: | ---: | ---: |
| `E1_robertson_dae` | `1e-04` | `NON_DISPUTED` | `5.98e-13` | `PASS` (`-2` / `-2`, `1.0000x`) | `204 / 54650` | `12827 / 732211` | `62.9x` / `13.4x` |
| `E1_robertson_dae` | `1e-06` | `NON_DISPUTED` | `3.20e-13` | `PASS` (`-2` / `-2`, `1.0000x`) | `255 / 87546` | `24675 / 1398939` | `96.8x` / `16.0x` |
| `E1_robertson_dae` | `1e-08` | `NON_DISPUTED` | `8.37e-12` | `PASS` (`-4` / `-4`, `1.0000x`) | `399 / 162170` | `58964 / 3328844` | `147.8x` / `20.5x` |
| `E1_robertson_dae` | `1e-10` | `REFERENCE_QUARANTINED_TARGET` | `2.44e-15` | `PASS` (`-4` / `-4`, `1.0000x`) | `956 / 549210` | `196052 / 11128669` | `205.1x` / `20.3x` |
| `E2_akzo_nobel_dae` | `1e-04` | `NON_DISPUTED` | `5.00e-16` | `PASS` (`+0` / `+0`, `1.0000x`) | `179 / 54891` | `5974 / 487520` | `33.4x` / `8.9x` |
| `E2_akzo_nobel_dae` | `1e-06` | `NON_DISPUTED` | `8.88e-16` | `PASS` (`+0` / `+0`, `1.0000x`) | `214 / 87147` | `13885 / 1132800` | `64.9x` / `13.0x` |
| `E2_akzo_nobel_dae` | `1e-08` | `NON_DISPUTED` | `4.30e-16` | `PASS` (`+0` / `+0`, `1.0000x`) | `325 / 255371` | `40081 / 3299358` | `123.3x` / `12.9x` |
| `E2_akzo_nobel_dae` | `1e-10` | `REFERENCE_QUARANTINED_TARGET` | `9.99e-16` | `PASS` (`+0` / `+0`, `1.0000x`) | `642 / 536411` | `117399 / 9591737` | `182.9x` / `17.9x` |
| `E3_transistor_amplifier_dae` | `1e-04` | `REFERENCE_DISPUTED` | `1.94e-10` | `PASS` (`-286` / `-286`, `1.0000x`) | `1597 / 2488693` | `418204 / 42183324` | `261.9x` / `16.9x` |
| `E3_transistor_amplifier_dae` | `1e-06` | `REFERENCE_DISPUTED` | `7.49e-11` | `PASS` (`-295` / `-295`, `1.0000x`) | `4618 / 9757717` | `1166111 / 118353196` | `252.5x` / `12.1x` |
| `E3_transistor_amplifier_dae` | `1e-08` | `REFERENCE_DISPUTED` | `1.07e-09` | `PASS` (`-164` / `-156`, `0.9999x`) | `14246 / 21560597` | `3510219 / 353280963` | `246.4x` / `16.4x` |
| `E3_transistor_amplifier_dae` | `1e-10` | `REFERENCE_DISPUTED` | `3.63e-11` | `PASS` (`+569` / `-213`, `1.0022x`) | `44686 / 78746165` | `11041243 / 1115908887` | `247.1x` / `14.2x` |

## 4. Non-Disputed Accuracy & Canonical Work Counters (`E1`, `E2` at `rtol in {1e-4, 1e-6, 1e-8}`)

> `E3_transistor_amplifier_dae` is quarantined across all targets (`REF_DISPUTE_LEDGER.json`: dual-ref dispute `2.720e-8 > 1e-9`) and `E1`/`E2` at `rtol = 1e-10` are target-quarantined (`dispute > 0.01 * 1e-10`). Full raw diagnostics for all 108 runs are in `MASS_DAE_CROSS_SOLVER_DETERMINISTIC.json`.

| Case | `rtol` | Arm | State | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `E1_robertson_dae` | `1e-04` | `vigilode_reg_mass_fast` | `COMPLETE_OK` | `7.19e-06` | 50/2 | 464 | 50 | 52 | 466 |
| `E1_robertson_dae` | `1e-04` | `vigilode_rodas5p_mass` | `COMPLETE_OK` | `7.19e-06` | 50/2 | 466 | 52 | 52 | 466 |
| `E1_robertson_dae` | `1e-04` | `diffsol_bdf_mass` | `COMPLETE_OK` | `2.48e-05` | 180/7 | 314 | 41 | 41 | 311 |
| `E1_robertson_dae` | `1e-04` | `ida_dense` | `COMPLETE_OK` | `6.40e-05` | 254/6 | 382 | 37 | 37 | 382 |
| `E1_robertson_dae` | `1e-04` | `radau5_mass` | `COMPLETE_OK` | `1.29e-05` | 59/1 | 404 | 55 | 59 | 115 |
| `E1_robertson_dae` | `1e-04` | `rodas_mass` | `COMPLETE_OK` | `1.31e-05` | 68/0 | 408 | 68 | 68 | 408 |
| `E1_robertson_dae` | `1e-04` | `julia_rodas5p_mass` | `COMPLETE_OK` | `9.78e-07` | 84/0 | 674 | 84 | 84 | 672 |
| `E1_robertson_dae` | `1e-04` | `julia_radauiia5_mass` | `COMPLETE_OK` | `1.99e-06` | 59/1 | 681 | 13 | 67 | 472 |
| `E1_robertson_dae` | `1e-04` | `julia_fbdf_mass` | `COMPLETE_OK` | `4.12e-05` | 195/7 | 564 | 5 | 81 | 561 |
| `E1_robertson_dae` | `1e-06` | `vigilode_reg_mass_fast` | `COMPLETE_OK` | `4.31e-07` | 98/2 | 896 | 98 | 100 | 898 |
| `E1_robertson_dae` | `1e-06` | `vigilode_rodas5p_mass` | `COMPLETE_OK` | `4.31e-07` | 98/2 | 898 | 100 | 100 | 898 |
| `E1_robertson_dae` | `1e-06` | `diffsol_bdf_mass` | `COMPLETE_OK` | `7.39e-07` | 362/7 | 607 | 53 | 53 | 604 |
| `E1_robertson_dae` | `1e-06` | `ida_dense` | `COMPLETE_OK` | `5.54e-07` | 556/4 | 728 | 46 | 46 | 728 |
| `E1_robertson_dae` | `1e-06` | `radau5_mass` | `COMPLETE_OK` | `7.39e-08` | 107/2 | 758 | 100 | 109 | 217 |
| `E1_robertson_dae` | `1e-06` | `rodas_mass` | `COMPLETE_OK` | `2.35e-07` | 182/1 | 1097 | 182 | 183 | 1098 |
| `E1_robertson_dae` | `1e-06` | `julia_rodas5p_mass` | `COMPLETE_OK` | `2.85e-08` | 151/0 | 1210 | 151 | 151 | 1208 |
| `E1_robertson_dae` | `1e-06` | `julia_radauiia5_mass` | `COMPLETE_OK` | `2.86e-07` | 107/2 | 1207 | 11 | 110 | 839 |
| `E1_robertson_dae` | `1e-06` | `julia_fbdf_mass` | `COMPLETE_OK` | `6.04e-07` | 404/15 | 1018 | 4 | 118 | 1015 |
| `E1_robertson_dae` | `1e-08` | `vigilode_reg_mass_fast` | `COMPLETE_OK` | `2.77e-09` | 235/4 | 2143 | 235 | 239 | 2147 |
| `E1_robertson_dae` | `1e-08` | `vigilode_rodas5p_mass` | `COMPLETE_OK` | `2.77e-09` | 235/4 | 2147 | 239 | 239 | 2147 |
| `E1_robertson_dae` | `1e-08` | `diffsol_bdf_mass` | `COMPLETE_OK` | `9.20e-09` | 735/6 | 1329 | 54 | 54 | 1326 |
| `E1_robertson_dae` | `1e-08` | `ida_dense` | `COMPLETE_OK` | `1.62e-08` | 1176/17 | 1630 | 67 | 67 | 1630 |
| `E1_robertson_dae` | `1e-08` | `radau5_mass` | `COMPLETE_OK` | `1.70e-08` | 212/2 | 1493 | 190 | 204 | 427 |
| `E1_robertson_dae` | `1e-08` | `rodas_mass` | `COMPLETE_OK` | `2.61e-09` | 549/1 | 3299 | 549 | 550 | 3300 |
| `E1_robertson_dae` | `1e-08` | `julia_rodas5p_mass` | `COMPLETE_OK` | `8.14e-10` | 347/0 | 2778 | 347 | 347 | 2776 |
| `E1_robertson_dae` | `1e-08` | `julia_radauiia5_mass` | `COMPLETE_OK` | `1.89e-08` | 213/3 | 2223 | 12 | 201 | 1552 |
| `E1_robertson_dae` | `1e-08` | `julia_fbdf_mass` | `COMPLETE_OK` | `6.36e-09` | 849/21 | 1859 | 5 | 134 | 1856 |
| `E2_akzo_nobel_dae` | `1e-04` | `vigilode_reg_mass_fast` | `COMPLETE_OK` | `2.90e-06` | 24/0 | 216 | 24 | 24 | 216 |
| `E2_akzo_nobel_dae` | `1e-04` | `vigilode_rodas5p_mass` | `COMPLETE_OK` | `2.90e-06` | 24/0 | 216 | 24 | 24 | 216 |
| `E2_akzo_nobel_dae` | `1e-04` | `diffsol_bdf_mass` | `COMPLETE_OK` | `9.97e-06` | 88/1 | 174 | 20 | 20 | 171 |
| `E2_akzo_nobel_dae` | `1e-04` | `ida_dense` | `COMPLETE_OK` | `2.06e-05` | 101/6 | 158 | 21 | 21 | 158 |
| `E2_akzo_nobel_dae` | `1e-04` | `radau5_mass` | `COMPLETE_OK` | `3.12e-06` | 27/0 | 231 | 22 | 29 | 68 |
| `E2_akzo_nobel_dae` | `1e-04` | `rodas_mass` | `COMPLETE_OK` | `3.13e-05` | 29/0 | 174 | 29 | 29 | 174 |
| `E2_akzo_nobel_dae` | `1e-04` | `julia_rodas5p_mass` | `COMPLETE_OK` | `3.40e-07` | 45/0 | 362 | 45 | 45 | 360 |
| `E2_akzo_nobel_dae` | `1e-04` | `julia_radauiia5_mass` | `COMPLETE_OK` | `5.21e-06` | 25/1 | 311 | 9 | 29 | 214 |
| `E2_akzo_nobel_dae` | `1e-04` | `julia_fbdf_mass` | `COMPLETE_OK` | `6.30e-06` | 77/0 | 252 | 3 | 25 | 249 |
| `E2_akzo_nobel_dae` | `1e-06` | `vigilode_reg_mass_fast` | `COMPLETE_OK` | `8.36e-08` | 56/0 | 504 | 56 | 56 | 504 |
| `E2_akzo_nobel_dae` | `1e-06` | `vigilode_rodas5p_mass` | `COMPLETE_OK` | `8.36e-08` | 56/0 | 504 | 56 | 56 | 504 |
| `E2_akzo_nobel_dae` | `1e-06` | `diffsol_bdf_mass` | `COMPLETE_OK` | `3.16e-07` | 157/6 | 315 | 27 | 27 | 312 |
| `E2_akzo_nobel_dae` | `1e-06` | `ida_dense` | `COMPLETE_OK` | `4.38e-07` | 220/1 | 321 | 25 | 25 | 321 |
| `E2_akzo_nobel_dae` | `1e-06` | `radau5_mass` | `COMPLETE_OK` | `1.82e-07` | 46/0 | 403 | 39 | 46 | 119 |
| `E2_akzo_nobel_dae` | `1e-06` | `rodas_mass` | `COMPLETE_OK` | `8.62e-07` | 80/0 | 480 | 80 | 80 | 480 |
| `E2_akzo_nobel_dae` | `1e-06` | `julia_rodas5p_mass` | `COMPLETE_OK` | `1.14e-08` | 92/0 | 738 | 92 | 92 | 736 |
| `E2_akzo_nobel_dae` | `1e-06` | `julia_radauiia5_mass` | `COMPLETE_OK` | `2.70e-07` | 44/1 | 522 | 8 | 44 | 361 |
| `E2_akzo_nobel_dae` | `1e-06` | `julia_fbdf_mass` | `COMPLETE_OK` | `8.24e-08` | 156/3 | 460 | 2 | 34 | 457 |
| `E2_akzo_nobel_dae` | `1e-08` | `vigilode_reg_mass_fast` | `COMPLETE_OK` | `2.81e-10` | 162/0 | 1458 | 162 | 162 | 1458 |
| `E2_akzo_nobel_dae` | `1e-08` | `vigilode_rodas5p_mass` | `COMPLETE_OK` | `2.81e-10` | 162/0 | 1458 | 162 | 162 | 1458 |
| `E2_akzo_nobel_dae` | `1e-08` | `diffsol_bdf_mass` | `COMPLETE_OK` | `6.56e-09` | 321/11 | 533 | 44 | 44 | 530 |
| `E2_akzo_nobel_dae` | `1e-08` | `ida_dense` | `COMPLETE_OK` | `2.57e-09` | 422/4 | 536 | 38 | 38 | 536 |
| `E2_akzo_nobel_dae` | `1e-08` | `radau5_mass` | `COMPLETE_OK` | `1.04e-08` | 87/0 | 771 | 80 | 86 | 228 |
| `E2_akzo_nobel_dae` | `1e-08` | `rodas_mass` | `COMPLETE_OK` | `6.37e-09` | 305/0 | 1830 | 305 | 305 | 1830 |
| `E2_akzo_nobel_dae` | `1e-08` | `julia_rodas5p_mass` | `COMPLETE_OK` | `5.54e-11` | 235/0 | 1882 | 235 | 235 | 1880 |
| `E2_akzo_nobel_dae` | `1e-08` | `julia_radauiia5_mass` | `COMPLETE_OK` | `1.13e-08` | 87/1 | 901 | 7 | 81 | 628 |
| `E2_akzo_nobel_dae` | `1e-08` | `julia_fbdf_mass` | `COMPLETE_OK` | `1.26e-09` | 348/5 | 942 | 2 | 51 | 939 |

