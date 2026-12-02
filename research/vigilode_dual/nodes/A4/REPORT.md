# Track A4 Report — Frozen Routing Holdout Qualification & Support-Scope Decision

- **Node:** `A4` (`track: routing`)
- **Consumed Predecessor:** `A3` (`c1908a63551eae2890e420ef42c09c1c609b4cd4`)
- **Outcome:** `COMPLETED_POSITIVE_SCOPED` (`POSITIVE_SCOPED_OPT_IN_ENDPOINT_CAUSAL_ROUTER`)
- **Source Commit:** `c9262940ccbb6102a31439628c44b311e5522200`
- **Measurement Binary SHA-256:** `217fb2279d62c98940d209f0cf41be33c2c6d0c32fbafb73ee4d6ae68ee06df9`
- **Timing Authority:** `diagnostic_only` (single-core `taskset -c 0`, `RAYON_NUM_THREADS=1`; `A_holdout`: 3 warmups + 15 rotated interleaved warm blocks & 5 in-process cache-cleared cold-workspace blocks; historical MOL/UC-S1: 2 warmups + 5 rotated warm blocks)
- **Zero Retuning:** `max_native_new_candidates = 0`, `max_theory_recipes = 0`; zero default route modifications; Track A explicit Jacobian assembly never counts as G0.

## 1. Frozen Holdout Qualification (`A-H1..A-H8 × [1e-5, 1e-7]`, 16 rows)

- **`a3_cand1_static_tx` (Warm, vs `rc2_banded`):** **12.86×** geomean (n=16, median 10.85×, range 1.43×–79.40×, flat-row bootstrap p05/p50/p95 = 8.01×/12.89×/20.88×)
- **`a3_cand1_static_tx` (Warm, vs `fixed_simple_rule`):** **1.92×** geomean (n=16, median 1.04×, range 0.67×–17.50×, flat-row bootstrap p05/p50/p95 = 1.32×/1.91×/2.99×)
- **`a3_cand1_static_tx` (Warm, vs `sparse_lu_cold_flop`):** **2.43×** geomean (n=16, median 2.07×, range 0.67×–17.24×, flat-row bootstrap p05/p50/p95 = 1.62×/2.43×/3.83×)
- **`a3_cand1_static_tx` (Warm, vs `sparse_lu_sym_reuse`):** **2.36×** geomean (n=16, median 2.01×, range 0.65×–17.27×, flat-row bootstrap p05/p50/p95 = 1.57×/2.36×/3.71×)
- **`a3_cand1_static_tx` Oracle Regret:** 1.14× geomean, worst 1.55× on `A-H3@1e-07`
- **`a3_cand1_static_tx` (Cold, vs `rc2_banded`, `15/16` executed; `NOT_RUN`: `A-H8@1e-07`):** **12.93×** geomean (n=15, median 11.57×, range 1.36×–76.55×, flat-row bootstrap p05/p50/p95 = 7.72×/13.12×/21.45×)
- **`a3_cand2_stage0probe_tx` (Warm, vs `rc2_banded`):** **12.27×** geomean (n=16, median 10.83×, range 1.42×–80.13×, flat-row bootstrap p05/p50/p95 = 7.75×/12.31×/19.85×)
- **`fixed_simple_rule` (Warm, vs `rc2_banded`):** **6.71×** geomean (n=16, median 9.37×, range 0.85×–76.15×, flat-row bootstrap p05/p50/p95 = 3.59×/6.71×/12.61×)

### Per-Row Holdout Table (`a_k = 0.001`)

| Case | Target | Geom | Oracle Arm | `rc2` (ms) | `fixed_simple` (ms) | `a3_cand1` Arm / (ms) | `a3_cand2` Arm / (ms) | `c1` vs `rc2` | `c1` Regret |
| :--- | ---: | :--- | :--- | ---: | ---: | :--- | :--- | ---: | ---: |
| `A-H1` | `1e-05` | `dirichlet` | `s04_dc1` | 31.476 | 22.947 | `s04_dc1` (4.927) | `s04_dc1` (4.948) | 6.39× | 1.11× |
| `A-H1` | `1e-07` | `dirichlet` | `s04_dc1` | 40.078 | 28.809 | `s04_dc1` (6.222) | `s04_dc1` (6.234) | 6.44× | 1.07× |
| `A-H2` | `1e-05` | `dirichlet` | `sparse_lu_sym_reuse` | 29.511 | 21.591 | `sparse_lu_sym_reuse` (20.671) | `sparse_lu_sym_reuse` (20.805) | 1.43× | 0.99× |
| `A-H2` | `1e-07` | `dirichlet` | `sparse_lu_sym_reuse` | 33.878 | 24.581 | `sparse_lu_sym_reuse` (23.665) | `sparse_lu_sym_reuse` (23.882) | 1.43× | 1.01× |
| `A-H3` | `1e-05` | `periodic` | `s04_dc1` | 466.953 | 54.485 | `sparse_lu_sym_reuse` (52.675) | `sparse_lu_sym_reuse` (52.629) | 8.87× | 1.34× |
| `A-H3` | `1e-07` | `periodic` | `s04_dc1` | 894.095 | 101.091 | `sparse_lu_sym_reuse` (100.305) | `sparse_lu_sym_reuse` (99.522) | 8.92× | 1.55× |
| `A-H4` | `1e-05` | `dirichlet` | `p2` | 888.293 | 89.793 | `p2` (28.806) | `pc_reuse` (41.022) | 30.83× | 1.02× |
| `A-H4` | `1e-07` | `dirichlet` | `p2` | 1257.999 | 125.477 | `p2` (38.492) | `pc_reuse` (57.931) | 32.72× | 1.01× |
| `A-H5` | `1e-05` | `dirichlet` | `p2` | 8583.234 | 112.694 | `sparse_lu_sym_reuse` (109.009) | `sparse_lu_sym_reuse` (108.953) | 78.82× | 1.10× |
| `A-H5` | `1e-07` | `dirichlet` | `p2` | 9680.782 | 127.477 | `sparse_lu_sym_reuse` (121.501) | `sparse_lu_sym_reuse` (120.329) | 79.40× | 1.17× |
| `A-H6` | `1e-05` | `periodic` | `p2` | 677.140 | 794.036 | `p2` (53.048) | `p2` (53.418) | 12.79× | 1.01× |
| `A-H6` | `1e-07` | `periodic` | `p2` | 1335.028 | 1522.077 | `p2` (87.214) | `p2` (87.428) | 15.25× | 1.01× |
| `A-H7` | `1e-05` | `sphere` | `separable_verified_paired` | 274.841 | 7.899 | `separable_verified_paired` (7.543) | `separable_verified_paired` (7.635) | 35.21× | 1.04× |
| `A-H7` | `1e-07` | `sphere` | `separable_verified_paired` | 260.995 | 7.560 | `separable_verified_paired` (7.458) | `separable_verified_paired` (7.397) | 35.04× | 1.03× |
| `A-H8` | `1e-05` | `sphere` | `sparse_lu_sym_reuse` | 2269.639 | 208.760 | `longitude_pc_reuse` (304.436) | `longitude_pc_reuse` (303.250) | 7.35× | 1.54× |
| `A-H8` | `1e-07` | `sphere` | `sparse_lu_sym_reuse` | 2293.987 | 209.280 | `longitude_pc_reuse` (303.505) | `longitude_pc_reuse` (304.082) | 7.53× | 1.52× |

## 2. Qualified Historical Regression (34 rows) & Separate Diagnostics (21 + 6)

- **MOL (`24` rows = `8 cases × [1e-5, 1e-7, 1e-9]`):**
  - `a3_cand1_static_tx` vs `rc2_banded`: **4.87×** geomean (n=24, median 5.59×, range 0.86×–68.19×, flat-row bootstrap p05/p50/p95 = 2.97×/4.90×/8.08×)
  - `a3_cand1_static_tx` vs `fixed_simple_rule`: **1.02×** geomean (n=24, median 1.09×, range 0.49×–1.47×, flat-row bootstrap p05/p50/p95 = 0.94×/1.02×/1.11×)
- **UC-S1 Sphere (`4` rows = `64x128, 96x192 × [1e-4, 1e-6]`, `2/4` matched on `UC_S1_64x128`, `0/2` matched on `UC_S1_96x192`):**
  - `a3_cand1_static_tx` vs `rc2_banded`: **0.79×** geomean (n=2, median 0.79×, range 0.77×–0.82×; bootstrap suppressed for small sample n<4 per VALIDATION.md)
  - `a3_cand1_static_tx` vs `fixed_simple_rule`: **0.11×** geomean (n=2, median 0.11×, range 0.11×–0.11×; bootstrap suppressed for small sample n<4 per VALIDATION.md) (**~9.35× slower**)
  - `a3_cand1_static_tx` vs `sparse_lu_sym_reuse`: **0.10×** geomean (n=2, median 0.10×, range 0.10×–0.11×; bootstrap suppressed for small sample n<4 per VALIDATION.md) (**~9.63× slower**)
- **General Original (`6` rows):** Preserved from source-locked `d9748b44` `RESULTS.json` (`sphere-photon-2d`, `sphere-photon-3d`), non-MOL general baseline unchanged.
- **Separate Diagnostics (excluded from qualified denominator):** `21` `general_fine_supplement_diagnostic` + `6` `vr5a_oregonator_disputed_diagnostic`.

## 3. Known Defects, Regressions & Non-Matched Breakdown

- **Variable-Diffusivity Large-Sphere Defect (`routing_a3.rs:1397`):** Frozen `a3_cand1_static_tx` unconditionally upgrades `P2 -> longitude_pc_reuse` on large spheres. On variable-diffusivity/advection spheres this inflates Krylov work:
  - On `UC_S1_64x128` (`2/4` matched, including `UC_S1_64x128@1e-04` matched via `pairwise_extra_bench`), `a3_cand1` is `0.79×` vs `rc2_banded` and **`0.107×` (`9.35×` slower) vs `fixed_simple_rule` / `0.104×` (`9.63×` slower) vs `sparse_lu_sym_reuse`**.
  - On `A-H8` (`80×160` nonlinear variable sphere), `a3_cand1` still beats `rc2_banded` by `7.35×/7.53×`, but suffers `1.54×/1.52×` oracle regret (`0.65×–0.69×` vs `sparse_lu_sym_reuse`/`fixed_simple_rule`).
  - On `UC_S1_96x192` (`0/2` matched), `longitude_pc_reuse` achieved `err = 1.031e-8` at loosest `rtol = 1e-3` and exited calibration early under `stop_target/3`, falling outside the `1.25×` match band vs `rc2_banded` (`best_under_ceiling` preserved in `routing_holdout.json`).
- **2D Periodic Mild-Contrast Regret (`A-H3`):** Worst holdout oracle regret (`1.55×` on `A-H3@1e-07`, `1.34×` on `A-H3@1e-05`) occurs where frozen `a3_cand1` picks `sparse_lu_sym_reuse` while fixed oracle `s04_dc1` wins.
- **Cold Coverage & Regime Semantics:** `15/16` holdout rows executed in-process cache-cleared cold-workspace mode (`a3_ws.clear()` / fresh `PreparedSparseCache::new`, 0 warmups, 5 blocks); `A-H8@1e-07` is explicitly recorded `NOT_RUN` under the predeclared `>= 2000 ms` warm guard on `n > 4608` (`rc2_banded` warm median `2293.987 ms`).
- **Exact Non-Matched Ledger Breakdown (`590` total = `558 MATCHED`, `24 UNMATCHED`, `8 CENSORED`):**
  - `8 CENSORED`: `p2` hit the predeclared 45s calibration wall cap on `UC-S1` sphere cases (`{'UC_S1_64x128 (vs p2)': 4, 'UC_S1_96x192 (vs p2)': 4}`).
  - `24 UNMATCHED`: `8` `A-H7`/`A-H8` vs `p2` pairs (over-accuracy `~6e-11..9e-11` outside `1.25×` band) + `16` `UC_S1_96x192` candidate pairs (`{'A-H7 (vs p2)': 4, 'A-H8 (vs p2)': 4, 'UC_S1_96x192 (vs rc2_banded)': 4, 'UC_S1_96x192 (vs fixed_simple_rule)': 4, 'UC_S1_96x192 (vs sparse_lu_sym_reuse)': 4, 'UC_S1_96x192 (vs pc_reuse)': 4}`).
- **Protocol Notes:** Bootstrap percentiles for `n >= 4` use descriptive flat-row resampling (not clustered by model family; not a formal CI) and are suppressed for `n < 4`. `A_RTOLS_7` executed `3e-8` as its 7th nominal tolerance (vs `1e-8` noted in `r_spec_and_denominators.json`; `<= 7` cap satisfied, zero numerical impact because all matched rtols `>= 1e-7`).

## 4. Support Scope & C9 Review

- **Supported Scope:** Endpoint `[t0, t1]` only via opt-in `VigilODE::solve_routed_causal[_with_workspace]`.
- **0-Callback Pre-Callback Refusals (`A-H1`):** `dense_output: true` (`11pt` schedule), `events`, `mass`, and `SeparableMode::Trusted` refused with `callbacks_entered = 0`.
- **Ledger Replay:** `590` replay-verified observations (`split_counts={'holdout': 330, 'historical': 260}`, `status_counts={'MATCHED': 558, 'UNMATCHED': 24, 'CENSORED': 8}`).
- **Independent C9 Review:** Independent read-only C9 audit verified 0 blockers, zero retuning, zero library edits, <=1e-14 operator parity, Radau-vs-BDF/expm-vs-Radau references, 0-callback refusals, and 590/590 replay-verified observations. Bounded artifact-layer repair resolved M1 (UC_S1_64x128@1e-04 cross-port consistency via pairwise_extra_bench -> 2/4 matched across all ports), M2 (full UC-S1 0.107x/0.104x and A-H8/A-H3 regression disclosures, exact 8 CENSORED / 24 UNMATCHED breakdown, explicit 16-row cold denominator with A-H8@1e-07 NOT_RUN, and suppression of n<4 bootstrap), and minors m1-m4.
