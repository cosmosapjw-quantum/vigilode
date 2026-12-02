# VigilODE IMEX-FRG Unified Evaluation Report (`WS-5` / Pre-Push Fix Re-Run)

- **Harness**: [`imex_frg_unified_suite.rs`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/crates/vigilode/examples/imex_frg_unified_suite.rs)
- **Measurement Mode**: `--release` binary pinned with `taskset -c 0 env RAYON_NUM_THREADS=1`, interleaved paired blocks (`warmups = 2`, `blocks = 7`)
- **Timing Authority**: `"diagnostic_only"` across all wall-time / speedup metrics (`STATISTICAL_AUTHORITY_HOLD` — deterministic `WorkCounters` and `solver_hot_loop_allocations` are authoritative).
- **Policy**: Pure evaluation pass with un-widened `G0-8 <= 1.20` gate thresholds and explicit PASS/FAIL reporting.

## Artifacts
- Summary: [`SUMMARY.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/SUMMARY.json)
- Track A Non-Regression: [`track_a_nonregression.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/track_a_nonregression.json)
- Track G Non-Regression: [`track_g_nonregression.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/track_g_nonregression.json)
- Stiff IMEX PDE Suite: [`imex_pde_suite.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/imex_pde_suite.json)
- Expanded Order Ladders: [`order_ladders_expanded.json`](file:///home/cosmosapjw/worktrees/vigilode-imex-frg-20261202/research/imex_frg_20261202/order_ladders_expanded.json)

---

## 1. Track A Evaluation (`frg_imex_pencil_tx`)

- **Matched rows**: **20 / 20** (`A-H1..A-H8` at `[1e-4, 1e-6]`, `UC_S1_64x128` and `UC_S1_96x192` at `[1e-3, 1e-5]`).
- **Diagnostic Core-0 Speedups (`frg_imex_pencil_tx` vs comparator — median first)**:
  | Comparator | Median Speedup | Geomean Speedup | Notes |
  | :--- | ---: | ---: | :--- |
  | `a3_cand1_static_tx` | `1.025x` | `1.892x` | **1.024x–1.041x** on 3D Dirichlet `A-H4` (`p2_frg_current_w`), **15.69x–15.72x** on `UC_S1_64x128`, **25.06x–25.47x** on `UC_S1_96x192`; **caveat**: **0.843x–0.857x** on 3D periodic `A-H6` (`s04_dc1` vs `a3_cand1_static_tx` `p2`) |
  | `sparse_lu_sym_reuse` | `1.041x` | `1.974x` | **2.95x–3.02x** (`A-H4`), **11.14x** (3D `A-H6`) |
  | `s04_dc1` | `1.094x` | `1.137x` | Probe screen (`<= 0.45` safe chamber inside `< 0.50`) avoids slow mismatched PC on `UC_S1` |
  | `rc2_banded` | `10.766x` | `12.588x` | All 20/20 rows faster |
- **Caveats & Probe Outcomes**:
  - **3D Periodic `A-H6` (`n=3840`)**: `frg_imex_pencil_tx` probe-admitted `S04Dc1` (`theta_sep_hi = 0.224 <= 0.45`), yielding **11.14x** speedup vs `sparse_lu_sym_reuse` but **`0.843x–0.857x`** vs `a3_cand1_static_tx` (`p2`).
  - **3D Dirichlet `A-H4` (`18x14x10`, `n=2520`)**: delegates fill/sparsity selection to `A2CandidatePolicy::cand1_symreuse_sep()`, avoids 3D LU fill, and upgrades `P2 -> p2_frg_current_w` (**1.024x–1.041x** vs `a3_cand1_static_tx`, **2.95x–3.02x** vs `sparse_lu_sym_reuse`).
  - **Variable-Diffusivity Spheres (`UC_S1_64x128`, `UC_S1_96x192`)**: 1-JVP `theta_lon_hi` sampled directional screen (`17.07`, `38.40`) refuses `longitude_pc_reuse` and selects `sparse_lu_sym_reuse` (**15.7x** and **25.1x–25.5x** vs `a3_cand1_static_tx`).
- **Dense-Output `Uniform(11)` Verification across ALL 20 / 20 Track A rows** (`at_into_allocs = 0` on all 20 rows):
  | Case ID | `n` | Target | Selected Arm | `Uniform(11)` Max Rel L2 Err | `at_into` Allocs |
  | :--- | ---: | ---: | :--- | ---: | ---: |
  | `A-H1` | 1584 | `1e-4` / `1e-6` | `s04_dc1` | `9.044e-6` / `9.044e-6` | `0` |
  | `A-H2` | 1584 | `1e-4` / `1e-6` | `sparse_lu_sym_reuse` | `7.753e-6` / `3.133e-6` | `0` |
  | `A-H3` | 1920 | `1e-4` / `1e-6` | `s04_dc1` (`theta_sep=0.351`) | `2.485e-6` / `2.485e-6` | `0` |
  | `A-H4` | 2520 | `1e-4` / `1e-6` | `p2_frg_current_w` | `1.153e-4` / `2.349e-5` | `0` |
  | `A-H5` | 3840 | `1e-4` / `1e-6` | `sparse_lu_sym_reuse` | `1.069e-5` / `1.069e-5` | `0` |
  | `A-H6` | 3840 | `1e-4` / `1e-6` | `s04_dc1` (`theta_sep=0.224`) | `5.844e-5` / `3.579e-5` | `0` |
  | `A-H7` | 4608 | `1e-4` / `1e-6` | `separable_verified_paired` | `8.539e-10` / `8.539e-10` | `0` |
  | `A-H8` | 12800 | `1e-4` / `1e-6` | `sparse_lu_sym_reuse` (`theta_lon=0.799`) | `1.996e-6` / `1.996e-6` | `0` |
  | `UC_S1_64x128` | 8192 | `1e-3` / `1e-5` | `sparse_lu_sym_reuse` (`theta_lon=17.07`) | `6.182e-6` / `6.182e-6` | `0` |
  | `UC_S1_96x192` | 18432 | `1e-3` / `1e-5` | `sparse_lu_sym_reuse` (`theta_lon=38.40`) | `6.198e-6` / `6.198e-6` | `0` |

---

## 2. Track G Evaluation (`frg_current_w_v2` & `frg_composite_fastlane`)

- **Matched Counts**:
  - `G_holdout` (36 rows, `uniform11`, `atol = 0.01 * rtol`):
    - `frg_composite_fastlane`: **36/36** (`12/12` reaching `<= 1e-8`)
    - `frg_current_w_v2`: **36/36** (`12/12` reaching `<= 1e-8`)
    - `p2_reuse`: **36/36** (`12/12` at `<= 1e-8`)
    - `protected_jf`: **36/36** (`12/12` at `<= 1e-8`)
    - `g3_cand2_composite_fastlane`: **35/36** (`11/12` at `<= 1e-8`)
    - `g3_cand1_current_w_poly`: **33/36** (`9/12` at `<= 1e-8`)
  - `P1..P12` (36 rows): `frg_current_w_v2` **36/36**, `frg_composite_fastlane` **36/36** (vs `35/36` for `g3_cand1` / `g3_cand2`).
  - `IG3` (12 rows): **12/12** matched for all 6 arms.

### Explicit `G0-8` Gate Table (`accepted_steps / protected_jf.accepted_steps <= 1.20` — Un-Widened Threshold)

> [!WARNING]
> **Track G `G0-8` Gate Status**: **`FAIL`** for `frg_current_w_v2` (**6 / 36** rows > `1.20`, max `1.439`) and **`FAIL`** for `frg_composite_fastlane` (**12 / 36** rows > `1.20`, max `4.388`). Only `p2_reuse` passes `G0-8` (`0 / 36` > `1.20`, max `1.130`). No tolerance widening is applied.

| Arm | `G0-8` Status | Rows Passed / 36 | Rows Failed / 36 | Median Ratio | Max Ratio | Exceeding / Unmatched Rows |
| :--- | :---: | ---: | ---: | ---: | ---: | :--- |
| `p2_reuse` | **PASS** | 36 | 0 | `1.000` | `1.130` | *(none)* |
| `frg_current_w_v2` | **FAIL** | 30 | 6 | `1.000` | `1.439` | `G-H1@1e-8` (`93/77 = 1.208`), `G-H3@1e-6` (`216/153 = 1.412`), `G-H3@1e-8` (`435/346 = 1.257`), `G-H4@1e-6` (`709/556 = 1.275`), `G-H4@1e-8` (`1653/1149 = 1.439`), `G-H6@1e-8` (`89/71 = 1.254`) |
| `frg_composite_fastlane` | **FAIL** | 24 | 12 | `1.000` | `4.388` | `G-H1@1e-8` (`1.208`), `G-H3@1e-6` (`1.412`), `G-H3@1e-8` (`1.257`), `G-H4@1e-4` (`498/272 = 1.831`), `G-H4@1e-6` (`1045/556 = 1.879`), `G-H4@1e-8` (`2161/1149 = 1.881`), `G-H6@1e-4` (`35/20 = 1.750`), `G-H6@1e-6` (`79/38 = 2.079`), `G-H6@1e-8` (`189/71 = 2.662`), `G-H11@1e-4` (`68/18 = 3.778`), `G-H11@1e-6` (`135/32 = 4.219`), `G-H11@1e-8` (`294/67 = 4.388`) |
| `g3_cand2_composite_fastlane` | **FAIL** | 31 | 5 | `1.000` | `2.273` | `G-H1@1e-8` (`2.273`), `G-H3@1e-6` (`1.412`), `G-H3@1e-8` (`1.584`), `G-H5@1e-8` (unmatched), `G-H12@1e-8` (`1.583`) |
| `g3_cand1_current_w_poly` | **FAIL** | 27 | 9 | `1.000` | `2.273` | `G-H1@1e-8` (`2.273`), `G-H2@1e-8` (`2.110`), `G-H3@1e-6` (`1.412`), `G-H3@1e-8` (`1.584`), `G-H4@1e-6` (`1.437`), `G-H4@1e-8` (unmatched), `G-H5@1e-8` (unmatched), `G-H6@1e-8` (unmatched), `G-H12@1e-8` (`1.583`) |

- **Diagnostic Core-0 Speedups on `G_holdout` (`median` / `geomean`, median first)**:
  | Arm | vs `protected_jf` | vs `p2_reuse` | vs `g3_cand1` | vs `g3_cand2` | `G0-8` Step Ratio (`med` / `max` / Status) |
  | :--- | ---: | ---: | ---: | ---: | :--- |
  | `frg_current_w_v2` | `12.78x` / `12.97x` | `1.19x` / `1.13x` | `0.99x` / `1.01x` | `0.99x` / `1.10x` | `1.00` / `1.439` (**FAIL**: 6/36) |
  | `frg_composite_fastlane` | `13.96x` / `23.66x` | `1.22x` / `2.06x` | `1.00x` / `1.65x` | `1.00x` / `2.05x` | `1.00` / `4.388` (**FAIL**: 12/36) |
- **`n >= 128` Autonomous Subset (`G-H2, G-H4, G-H6, G-H11`)**:
  - `frg_composite_fastlane` vs `protected_jf`: **`191.68x` median / `104.03x` geomean** (`4.85x` to `385.45x`).
  - `frg_composite_fastlane` vs `p2_reuse`: **`9.73x` median / `6.85x` geomean** (`1.14x–1.38x` on `G-H2`, `12.78x–21.05x` on `G-H4`, `10.84x–25.70x` on `G-H6`, `5.02x–8.45x` on `G-H11`).
  - `phase_switch_fallback_fraction`: **`0.0`** across all 12 rows (`h_rep` heuristic screen routes stiff `G-H2` directly to `RouteDirectCurrentWv2` and admits nonstiff `G-H4`/`G-H6`/`G-H11` to zero-alloc FSAL DOPRI5).
- **Zero-Allocation Audit (Solver vs Callback Attribution, Cold & Prewarmed)**:
  - `frg_current_w_v2`: **`solver_hot_loop_allocations = 0`** AND **`cold_hot_loop_solver_allocations = 0`** across **all 84 / 84** Track G rows (`36/36 G_holdout`, `36/36 P1..P12`, `12/12 IG3`), with `callback_hot_loop_allocations = 0` everywhere except `IG3_ADV_DIFF` (`159` callback-side allocations inside the problem fixture).
  - `frg_composite_fastlane`: **`solver_hot_loop_allocations = 0`** AND **`cold_hot_loop_solver_allocations = 0`** across **all 84 / 84** Track G rows (including `G-H2` after pre-reserving `StagedGmresWorkspace` and preallocating `JvpOperator` in `Rodas5pMfFastWorkspace::new`), with `callback_hot_loop_allocations = 0` everywhere except `IG3_ADV_DIFF` (`219` callback-side allocations inside the problem fixture).

---

## 3. Stiff IMEX PDE Suite (`IMEX-1..IMEX-6`, `uniform11`)

- **Matched**: **18 / 18** rows for all 4 arms (`ros_imex_ark43`, `frg_current_w_v2`, `p2_reuse`, `sparse_lu_sym_reuse`).
- **`ros_imex_ark43` (`ARK4(3)6L[2]SA`)**: `critical_depth = 5`, **`hot_loop_allocations = 0`** across all 6 models.
- **Diagnostic Core-0 Speedups (`ros_imex_ark43` vs comparators across 18 rows — median first)**:
  - vs `frg_current_w_v2`: **25.89x** median / **28.26x** geomean (up to **90.2x** on Sphere `IMEX-4` and **149.8x** on `IMEX-6` `1e-4`)
  - vs `p2_reuse`: **34.10x** median / **34.89x** geomean (up to **121.3x** on Sphere `IMEX-4` and **248.9x** on `IMEX-6` `1e-4`)
  - vs `sparse_lu_sym_reuse`: **9.49x** median / **3.48x** geomean:
    - 2D/Sphere PDEs (`IMEX-1..IMEX-4`): `ros_imex_ark43` is **5.46x–25.74x faster**.
    - 1D Tridiagonal `IMEX-5` (`n=512`): `sparse_lu_sym_reuse` (`O(n)` LU) is faster (`0.57x–0.81x`).
    - Noncommuting Stiff Prothero–Robinson `IMEX-6` (`n=256`, `L ~ 2e5`): `sparse_lu_sym_reuse` is faster (`0.017x–0.21x`) due to stiff order reduction at tight tolerances.

---

## 4. Expanded Order Ladders (`Endpoints` + Non-Nodal Dense Timestamps)

- **`frg_current_w_v2` (order ~5 / superconvergent 5–6; fixed-step grid-node evaluation — `Rodas5pMfFastWorkspace` has no polynomial dense interpolant)**:
  - `G-H1` (`n=32`, `ref_proxy=5.23e-13`): `Endpoints` `[5.36, 5.69]`, `Grid-Node Uniform(11)` `[8.49, 7.32, 4.52, 5.32]` (pre-asymptotic cancellation on coarse `n_steps = 10..20`)
  - `G-H5` (`n=64`, `ref_proxy=1.30e-12`): `Endpoints` `[5.72, 5.81, 5.90]`, `Grid-Node Uniform(11)` `[6.93, 5.29, 5.35, 5.67]`
  - `G-H12` (`n=32`, `ref_proxy=1.49e-12`): `Endpoints` `[5.91, 5.92]`, `Grid-Node Uniform(11)` `[5.91, 5.92]`
  - `G-H12-N16` (`n=16`, `ref_proxy=6.16e-12`): `Endpoints` `[5.91, 5.94, -2.74]`, `Grid-Node Uniform(11)` `[5.91, 5.94, -2.74]` (hits reference/roundoff floor at finest step)
  - `G-H4` (`n=128`, `ref_proxy=2.90e-11`): `Endpoints` `[5.73, 6.00, 6.01, 6.00]`, `Grid-Node Uniform(11)` `[5.74, 6.00, 6.01, 6.00]`
- **`ros_imex_ark43` (`ARK4(3)6L[2]SA`, 4th-order step / 3rd-order cubic dense output evaluated at non-nodal timestamps `0.0 + [tf * (k + 0.371) / 10.0 for k=0..10] + tf`)**:
  - Noncommuting nonlinear PDE (`n=16`, `ref_proxy=2.22e-13`): `Endpoints` `[3.84, 3.91, 3.95]`, `Non-Nodal Dense` `[4.21, 4.36, 5.35]`
  - Noncommuting nonlinear PDE (`n=128`, `ref_proxy=1.60e-12`): `Endpoints` `[3.95, 3.94, 3.96]`, `Non-Nodal Dense` `[3.25, 5.75, 4.82]`
  - Stiff Prothero–Robinson (`lambda = -1e4`, `stage_order = 2`, `direct_lu_ref_err = 5.20e-13`):
    - Strictly monotonic error decrease on both `Endpoints` and `Non-Nodal Dense`.
    - Explicit observed stiff order-reduction slopes across `n_steps = [20, 40, 80, 160, 320]` (`lambda * h = [-500, -250, -125, -62.5, -31.25]`): `Endpoints` `[1.45, 1.15, 1.08, 1.16]`, `Non-Nodal Dense` `[0.86, 4.12, 1.27, 1.59]`.
    - Adaptive `1e-6` error vs exact `2.35e-7` (`2.35e-7` diff vs Direct-LU).
