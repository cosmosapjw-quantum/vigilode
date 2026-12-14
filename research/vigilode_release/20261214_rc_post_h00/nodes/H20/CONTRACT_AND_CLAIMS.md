# H20 Contract, R1–R10 / C1–C10 Mapping, and Claim Matrix

## Scope & Gate
- **Node**: `H20` (`mode: dev`, `artifact: assembly`, depends on `H10`, authorized under `H00` digest `0133b030b84636b93a9a81749b4340c413004ebda7f4fec226430ea156074c9e`).
- **Gate**: `원본 W와 대각 상쇄·NaN·피벗·실패 재사용 회귀 0` (zero safety regressions, zero false successes, zero production-default mutations, `OQ-6` locked).

## R1–R10 / C1–C10 Execution Map
- **R1–R5 (Formal Proofs — `derived`)**:
  1. `slice_all_finite_simd` & `copy_and_check_finite_simd`: `x * 0.0 == ±0.0` iff `x` is finite in IEEE-754 binary64; `±Inf`/`NaN` yields `NaN` which propagates to `acc != 0.0`.
  2. `dot_and_abs_sum_fast4` on `0.5 * eta_tol`: `|sum4 - sum_seq| <= (n+1) u abs_sum <= (1/64) eta_tol den_comp`, so `|bi - sum_seq| <= (0.5 + 1/64) eta_tol den_comp = 0.515625 eta_tol den_comp < eta_tol den_comp`.
  3. `safe_lu_in_place` `band_active` induction over `0..prefix_len`: for `k + 2 < prefix_len`, every `i in (k+2)..prefix_len` satisfies `a[i*n+k] == ±0.0` untouched by steps `0..k`; strict `v > max` (`max >= 0`) never selects `±0.0` and `aik == 0.0` skips it; `p >= prefix_len` sets `band_active = false`, guaranteeing 100% bit-for-bit identical `L`, `U`, `pivots`, `perm_small`, `row_end`, `l_start`, and defects.
  4. `observe_stage_rhs_assembly` `rhs_bq_all_safe_base` elision: monotonic `eff_k = max(base_k * aux, rtol * |b_k|) >= base_k * aux` for every finite `b_k` guarantees `StageRhsCancellationLoss` cannot fire once base bounds pass (with `0.5 * aux` margin when `aux != 1.0`).
  5. `coupled_schur_residual_accurate` (`MAJOR-Q10-SAFE-MASS-COUPLED-DAE` repair): Higham Thm 9.4 `|b_i - (Wx)_i| <= eta_tol * (|b_i| + (|L||U||x|)_k)` combined with dual local WRMS forward-uncertainty certificates `|r_i| / |U_kk| <= 0.25 eff_k` and `u_mach den_lu / |U_kk| <= 0.25 eff_k`.
- **R6–R10 & C1–C10 (`numerically_checked` / `implementation_verified`)**:
  - `79/79` Cargo unit & integration tests pass (`mass_dense::tests` 13/13 including `safe_lu_in_place_band_prefix_matches_full_scan_bit_for_bit`, `mass_dense_alloc_contracts` 2/2, `mass_banded_sparse_client_contracts` 3/3, `default_path_golden` 11/11, `epoch_v3_mass_default_witness` 3/3, `mass_cost_contracts` 8/8, `mass_fast_contracts` 4/4, `mass_range_regression` 4/4, `mass_residual_extent` 4/4, `mass_safe_regression` 6/6, `rc_dag_h20_assembly_and_coupled_dae` 4/4, `rc_dag_h40_mass_safety_contracts` 7/7, `rc_dag_m20_order_contracts` 6/6, `rc_dag_s02_numerical_contracts` 4/4).
  - Isolated 8-block × 3-rep solo CPU-8 Williams ablation (`h20_factorial_ablation_raw.json`):
    - `n = 64`: `guard = 244.29 us`, `h1_baseline = 2.2833x`, `h20_client_only = 1.1063x`, `final = 270.24 us (1.1027x)`
    - `n = 65`: `guard = 583.10 us`, `h1_baseline = 1.3791x`, `h20_client_only = 1.1103x`, `final = 646.91 us (1.1099x)`
    - `n = 180`: `guard = 5337.54 us`, `h1_baseline = 1.3159x`, `h20_client_only = 1.0687x`, `final = 5763.10 us (1.0760x)`
  - Direct & steady allocations: `0 req / 0 B` across all runs; `100%` witness & counter bit-identity; `0` `mass_dense.rs` Clippy warnings; `120/120` Epoch v3 pins intact; `protected_on_disk == 0`.
