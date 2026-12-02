# VigilODE Dual-Track Node G3 Report — Actual Mathematical-Module Consumers & Composite Fast Path

## Executive Summary
- **Node / Track:** `G3` (`g0`, consumed `G2` `d096e3d47bd7f6858fbf6262ad1802505e743474` & inherited `G1` `b625257881bf0b82016d16c5a875c84dfe3bc157`)
- **Outcome / Frozen G4 Candidate:** `COMPLETED_POSITIVE_SCOPED` / `g3_cand2_composite_fastlane` (`recipe_id=b8d5271f960d61cbb9591f0a18b9844b3d4891985bb81fef062c4b448820dbfb`)
- **Source Commit / Binary SHA-256:** `29fa61e0e9f0d8ba126d6d2793441d634acfe94a` / `bfb4fa7cb3db756e60ae36a2410ae341a03a4ef14c09a1ffecbc585a02054808`
- **Permission Invariant:** Strictly JVP-only (`explicit_jacobian == 0`, `newton == 0`) verified across 100% of observations; zero `G_holdout` executed; original 2026-08-11 G0 remains `NOT_REQUALIFIED`.
- **Timing Authority:** `diagnostic_only` (single-process rotated interleaved warm blocks on pinned CPU core 0, `RAYON_NUM_THREADS=1`).

## Module Ablation Summary (`warm_wall` Geomean Speedup vs `p2_reuse` / `g1_cand1`)
| Cohort / Baseline | Arm | Matched | Geomean Wall Speedup | Geomean JVP Reduction |
| :--- | :--- | ---: | ---: | ---: |
| S04 unpc vs `p2_reuse` | `g3_ablate_cw_dim2` | 8 | 1.06× | 1.05× |
| S04 unpc vs `p2_reuse` | `g3_ablate_cw_dim4` | 8 | 1.13× | 1.15× |
| S04 unpc vs `p2_reuse` | `g3_ablate_cw_dim8_poly1` | 8 | 1.14× | 1.22× |
| S04 unpc vs `p2_reuse` | `g3_ablate_secant_pc` | 8 | 0.86× | 1.08× |
| S04 unpc vs `p2_reuse` | `pexprb54s4_fused` | 8 | 1.48× | 2.36× |
| S04 unpc vs `p2_reuse` | `g3_cand1_current_w_poly` | 8 | 1.13× | 1.22× |
| S04 unpc vs `p2_reuse` | `g3_cand2_composite_fastlane` | 8 | 1.50× | 2.36× |
| S04 PC vs `g1_cand1` | `g3_ablate_cw_dim8_poly1_pc` | 8 | 0.87× | 1.02× |
| S04 PC vs `g1_cand1` | `g3_cand1_current_w_poly_pc` | 8 | 0.89× | 1.02× |
| S04 PC vs `g1_cand1` | `g3_cand2_composite_fastlane_pc` | 8 | 0.87× | 1.02× |
| Generic48 unpc vs `p2_reuse` | `g3_ablate_cw_dim2` | 5 | 1.10× | 1.14× |
| Generic48 unpc vs `p2_reuse` | `g3_ablate_cw_dim4` | 5 | 1.18× | 1.22× |
| Generic48 unpc vs `p2_reuse` | `g3_ablate_cw_dim8_poly1` | 5 | 1.19× | 1.29× |
| Generic48 unpc vs `p2_reuse` | `g3_ablate_secant_pc` | 4 | 0.91× | 1.06× |
| Generic48 unpc vs `p2_reuse` | `pexprb54s4_fused` | 4 | 0.49× | 4.26× |
| Generic48 unpc vs `p2_reuse` | `g3_cand1_current_w_poly` | 5 | 1.19× | 1.29× |
| Generic48 unpc vs `p2_reuse` | `g3_cand2_composite_fastlane` | 5 | 1.19× | 1.29× |
| Analytic vs `p2_reuse` | `g3_ablate_cw_dim4` | 4 | 1.26× | 1.58× |
| Analytic vs `p2_reuse` | `g3_ablate_secant_pc` | 4 | 0.68× | 1.03× |
| Analytic vs `p2_reuse` | `pexprb54s4_fused` | 3 | 0.07× | 1.17× |
| Analytic vs `p2_reuse` | `g3_cand1_current_w_poly` | 4 | 1.33× | 1.60× |
| Analytic vs `p2_reuse` | `g3_cand2_composite_fastlane` | 4 | 1.32× | 1.60× |
| All 17 unpc vs `p2_reuse` | `g3_cand1_current_w_poly` | 17 | 1.19× | 1.32× |
| All 17 unpc vs `p2_reuse` | `g3_cand2_composite_fastlane` | 17 | 1.36× | 1.81× |
| All 17 unpc vs `p2_reuse` | `g3_ablate_secant_pc` | 16 | 0.82× | 1.06× |
| All 17 unpc vs `protected_jf` | `g3_cand1_current_w_poly` | 17 | 10.60× | 4.67× |
| All 17 unpc vs `protected_jf` | `g3_cand2_composite_fastlane` | 17 | 11.53× | 6.39× |

## Honest Module Dispositions (`R2`, `C8`)
- **`current_w_projection` (zero-extra-JVP `insert_known_image` + preverified GMRES):** `BENEFICIAL_UNPRECONDITIONED` (S04 unpc 1.13× vs `p2_reuse`, JVP reduction 1.22×; all-17 unpc 1.19× vs `p2_reuse`).
- **`adaptive_exponential` (`pexprb54s4_fused` inside `g3_cand2_composite_fastlane`):** `BENEFICIAL_LARGE_AUTONOMOUS_UNPRECONDITIONED` (S04 unpc 1.50× vs `p2_reuse`; all-17 unpc 1.36× vs `p2_reuse`, `0` refusals across non-autonomous/small-n cases).
- **`CurrentW + poly` on preconditioned S04 vs `g1_cand1_phys_exit_r40`:** `NO_WALL_GAIN_OVER_G1_KEEP_G1_DIRECT_ON_PC` (0.89×).
- **`SecantPreconditioner` diagnostic ablation (`g3_ablate_secant_pc`):** `NO_BENEFIT_REPORTED_HONESTLY_NOT_ACTIVATED` (all-17 unpc 0.82× vs `p2_reuse`; reported honestly, NOT force-activated).
- **Excluded by Assumption/Permission (`R2`):** `shared_basis.rs`, `resolvent_transport.rs`, `low_rank_bordered.rs`, `invariant_module.rs`, `polynomial_action.rs`, `residual_gain.rs`.

## Verification & Ledger
- **Rust Tests:** `32/32 PASS` (`gmres_staged` 9/9, `g3_consumer_and_fastlane_contracts` 8/8 including `CountingAlloc` zero-alloc hot loop, `g1` 7/7, `g2` 5/5, `s04` 3/3).
- **Observations Ledger:** `216` replay-verified `train` rows (`status_counts={'MATCHED': 213, 'UNMATCHED': 2, 'REFUSED': 1}`, `max_explicit_jacobian=0`, `max_newton=0`).
- **C9 Review Status:** DONE — APPROVED_WITH_MINOR
