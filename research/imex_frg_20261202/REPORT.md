# VigilODE IMEX-FRG Unified Evaluation Report (`WS-5` / Post-Step-6 Re-Run)

- **Harness**: [`imex_frg_unified_suite.rs`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/crates/vigilode/examples/imex_frg_unified_suite.rs)
- **Measurement Mode**: `--release` binary pinned with `taskset -c 0 env RAYON_NUM_THREADS=1`, interleaved paired blocks (`warmups = 2`, `blocks = 7`)
- **Timing Authority**: `"diagnostic_only"` across all wall-time / speedup metrics (`STATISTICAL_AUTHORITY_HOLD` — deterministic `WorkCounters` and `hot_loop_allocations` are authoritative).
- **Policy**: Pure, honest evaluation pass with zero post-inspection parameter or threshold tuning.

## Artifacts
- Summary: [`SUMMARY.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/SUMMARY.json)
- Track A Non-Regression: [`track_a_nonregression.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/track_a_nonregression.json)
- Track G Non-Regression: [`track_g_nonregression.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/track_g_nonregression.json)
- Stiff IMEX PDE Suite: [`imex_pde_suite.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/imex_pde_suite.json)
- Expanded Order Ladders: [`order_ladders_expanded.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/order_ladders_expanded.json)

---

## 1. Track A Non-Regression (`frg_imex_pencil_tx`)

- **Matched rows**: **20 / 20** (`A-H1..A-H8` at `[1e-4, 1e-6]`, `UC_S1_64x128` and `UC_S1_96x192` at `[1e-3, 1e-5]`).
- **Diagnostic Core-0 Speedups (`frg_imex_pencil_tx` vs comparator)**:
  | Comparator | Median Speedup | Geomean Speedup | Notes |
  | :--- | ---: | ---: | :--- |
  | `a3_cand1_static_tx` | `1.018x` | `1.890x` | **1.027x–1.039x** on 3D Dirichlet `A-H4` (`p2_frg_current_w`), **15.6x–16.1x** on `UC_S1_64x128`, **25.2x–25.3x** on `UC_S1_96x192` |
  | `sparse_lu_sym_reuse` | `1.030x` | `1.968x` | **2.98x–3.08x** (`A-H4`), **4.24x–4.31x** (`A-H1`), **6.55x** (`A-H7`), **11.04x–11.05x** (3D `A-H6`) |
  | `s04_dc1` | `1.129x` | `1.163x` | **1.32x–1.36x** (`A-H4`), **1.54x–1.83x** on `UC_S1` |
  | `rc2_banded` | `10.776x` | `12.628x` | Non-regression preserved across all 20 rows |
- **Key Fix 1 Outcomes**:
  - **3D Dirichlet `A-H4`** (`18x14x10`, `n=2520`): `decide_frg_imex_pencil` delegates fill/sparsity selection to `A2CandidatePolicy::cand1_symreuse_sep()` (`base_arm = P2`), avoids the JVP probe and 3D LU fill, and upgrades `P2 -> p2_frg_current_w` (`23.87–24.63 ms` vs `~73 ms` sparse LU; **1.027x–1.039x** vs `a3_cand1_static_tx`, **2.98x–3.08x** vs `sparse_lu_sym_reuse`).
  - **Variable-Diffusivity Spheres (`UC_S1_64x128`, `UC_S1_96x192`)**: 1-JVP `theta_lon_hi` guard (`17.07`, `38.40`) refuses `longitude_pc_reuse` and selects `sparse_lu_sym_reuse` (**15.6x–16.1x** and **25.2x–25.3x** vs `a3_cand1_static_tx`).
- **Dense-Output `Uniform(11)` Verification (`rtol = 1e-5, atol = 1e-8`)**:
  - `A-H1` (`n=1584`, `s04_dc1`): `max_rel_l2 = 1.08e-7`, `at_into_allocs = 0`
  - `A-H3` (`n=1920`, `s04_dc1`, `theta_sep_hi = 0.351`): `max_rel_l2 = 9.11e-8`, `at_into_allocs = 0`
  - `A-H8` (`n=12800`, `sparse_lu_sym_reuse`, `theta_lon_hi = 0.799`, `theta_sep_hi = 0.163`): `max_rel_l2 = 8.82e-8`, `at_into_allocs = 0`
  - `UC_S1_64x128` (`n=8192`, `sparse_lu_sym_reuse`, `theta_lon_hi = 17.07`, `theta_sep_hi = 0.383`): `max_rel_l2 = 3.44e-7`, `at_into_allocs = 0`

---

## 2. Track G Non-Regression (`frg_current_w_v2` & `frg_composite_fastlane`)

- **Matched Counts (100% across all groups for both FRG arms)**:
  - `G_holdout` (36 rows, `uniform11`, `atol = 0.01 * rtol`, quarter-decade symmetric ladder):
    - `frg_composite_fastlane`: **36/36** (`12/12` reaching `<= 1e-8`)
    - `frg_current_w_v2`: **36/36** (`12/12` reaching `<= 1e-8`; `G-H4` `1e-8` reached `6.52e-9`)
    - `p2_reuse`: **36/36** (`12/12` at `<= 1e-8`)
    - `protected_jf`: **36/36** (`12/12` at `<= 1e-8`)
    - `g3_cand2_composite_fastlane`: **35/36** (`11/12` at `<= 1e-8`)
    - `g3_cand1_current_w_poly`: **33/36** (`9/12` at `<= 1e-8`)
  - `P1..P12` (36 rows): `frg_current_w_v2` **36/36** and `frg_composite_fastlane` **36/36** (`P8` `1e-8` reached `6.67e-9`), vs `35/36` for `g3_cand1` / `g3_cand2`.
  - `IG3` (12 rows): **12/12** matched for all 6 arms.
- **Diagnostic Core-0 Speedups on `G_holdout` (`median` / `geomean`)**:
  | Arm | vs `protected_jf` | vs `p2_reuse` | vs `g3_cand1` | vs `g3_cand2` | `G0-8` Step Ratio (`med` / `max`) |
  | :--- | ---: | ---: | ---: | ---: | ---: |
  | `frg_current_w_v2` | `12.98x` / `13.15x` | `1.21x` / `1.15x` | `0.99x` / `1.01x` | `1.00x` / `1.11x` | `1.00` / `1.439` |
  | `frg_composite_fastlane` | `14.21x` / `20.43x` | `1.22x` / `1.78x` | `0.99x` / `1.42x` | `0.99x` / `1.74x` | `1.00` / `4.388` |
- **`n >= 128` Autonomous Subset (`G-H2, G-H4, G-H6, G-H11`)**:
  - `frg_composite_fastlane` vs `protected_jf`: **`96.51x` median / `66.00x` geomean** (`4.88x` to `303.66x`).
  - `frg_composite_fastlane` vs `p2_reuse`: **`4.92x` median / `4.37x` geomean** (`1.15x–1.37x` on `G-H2`, `11.53x–15.00x` on `G-H4`, `7.13x–10.65x` on `G-H6`, `2.33x–2.70x` on `G-H11`).
  - `phase_switch_fallback_fraction`: **`0.0`** across all 12 rows (`h_rep` admission cleanly routes stiff `G-H2` directly to `RouteDirectCurrentWv2` and admits nonstiff `G-H4`/`G-H6`/`G-H11` to zero-alloc FSAL DOPRI5).
- **Zero-Allocation Audit & Step-Ratio Notes**:
  - `frg_current_w_v2` achieved **0 hot-loop allocations** on ALL `G_holdout` (`36/36`) and `P1..P12` (`36/36`) rows (and `IG3` except `IG3_ADV_DIFF` whose test-fixture callback allocates `159` times).
  - `frg_composite_fastlane` achieved **0 hot-loop allocations** on all `n < 128` rows, non-autonomous `n=128` rows, AND `G-H4`, `G-H6`, `G-H11`, `G-H2 (1e-8)` (down from `20,826–120,377`); on `G-H2 (1e-4, 1e-6)` under `RouteDirectCurrentWv2`, `62` lazy Krylov basis growth allocations occurred in `rodas_ws.staged` relative to the `0.1 * tf` warmup span.
  - `G0-8` accepted step ratio max for `frg_current_w_v2` dropped from `2.365` to **`1.439`** (exceeding `1.2` on `6/36` `G_holdout` rows); `frg_composite_fastlane` has median `1.00` and max `4.388` on `G-H11 1e-8` where the admitted explicit FSAL DOPRI5 path trades cheap explicit steps for 0 Krylov/JVP solves.

---

## 3. Stiff IMEX PDE Suite (`IMEX-1..IMEX-6`, `uniform11`)

- **Matched**: **18 / 18** rows for all 4 arms (`ros_imex_ark43`, `frg_current_w_v2`, `p2_reuse`, `sparse_lu_sym_reuse`).
- **`ros_imex_ark43` (`ARK4(3)6L[2]SA`)**: `critical_depth = 5`, **`hot_loop_allocations = 0`** across all 6 models.
- **Diagnostic Core-0 Speedups (`ros_imex_ark43` vs comparators across 18 rows)**:
  - vs `frg_current_w_v2`: **31.07x** median / **33.63x** geomean (up to **107.5x** on Sphere `IMEX-4` and **151.6x** on `IMEX-6` `1e-4`)
  - vs `p2_reuse`: **37.94x** median / **41.82x** geomean (up to **145.0x** on Sphere `IMEX-4` and **252.8x** on `IMEX-6` `1e-4`)
  - vs `sparse_lu_sym_reuse`: **11.86x** median / **4.14x** geomean:
    - 2D/Sphere PDEs (`IMEX-1..IMEX-4`): `ros_imex_ark43` is **6.61x–33.98x faster**.
    - 1D Tridiagonal `IMEX-5` (`n=512`): `sparse_lu_sym_reuse` (`O(n)` LU) is faster (`0.62x–0.87x`).
    - Noncommuting Stiff Prothero–Robinson `IMEX-6` (`n=256`, `L ~ 2e5`): `sparse_lu_sym_reuse` is faster (`0.017x–0.21x`) due to stiff order reduction at tight tolerances.

---

## 4. Expanded Order Ladders (`Endpoints` and `Uniform(11)`)

- **`frg_current_w_v2` (order ~5 / superconvergent 5–6)**:
  - `G-H1` (`n=32`): `Endpoints` `[5.36, 5.69]`, `Uniform(11)` `[8.49, 7.32, 4.52, 5.32]`
  - `G-H5` (`n=64`): `Endpoints` `[5.72, 5.81, 5.90]`, `Uniform(11)` `[6.93, 5.29, 5.35, 5.67]`
  - `G-H12` (`n=32`): `Endpoints` `[5.91, 5.92]`, `Uniform(11)` `[5.91, 5.92]` (asymptotic roundoff floor reached at fine steps)
  - `G-H4` (`n=128`): `Endpoints` `[5.73, 6.00, 6.01, 6.00]`, `Uniform(11)` `[5.74, 6.00, 6.01, 6.00]`
- **`ros_imex_ark43` (order ~4)**:
  - Noncommuting nonlinear PDE (`n=16`): `Endpoints` `[3.84, 3.91, 3.95]`, `Uniform(11)` `[3.95, 3.96, 3.98]`
  - Noncommuting nonlinear PDE (`n=128`): `Endpoints` `[3.95, 3.94, 3.96]`, `Uniform(11)` `[4.03, 4.01, 4.00]`
  - Stiff Prothero–Robinson (`lambda = -1e4`): strictly monotonic error decrease on both `Endpoints` and `Uniform(11)`; adaptive `1e-6` error vs exact `2.39e-7` (`2.40e-7` diff vs Direct-LU).
