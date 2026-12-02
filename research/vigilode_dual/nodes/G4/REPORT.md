# VigilODE Dual-Track Node G4 Report — Frozen Holdout Qualification & Original-G0 Decision

## Executive Summary
- **Node / Track:** `G4` (`g0`, consumed `G3` `ee4f28b747a28f978d47c102f8ba718cfd798e14`)
- **Outcome:** `COMPLETED_POSITIVE_SCOPED` (`max_native_new_candidates = 0`, `max_theory_recipes = 0`, zero retuning)
- **Original 2026-08-11 G0 Status:** `NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED` (original external cohort untouched per `HOLDOUT_HYGIENE`; new 36 `G_holdout` rows cannot substitute)
- **Source Commit / Binary SHA-256:** `51e3b8991879777eff6af8fe7eeb925cc80d6ef9` / `54d2bf75c36009ab948c47d78dd305850768abcc736aa9aad3b93da05f65a933`
- **Permission Invariants:** JVP-only `explicit_jacobian == 0`, `newton == 0`; separate `rhs_only_fd` `jvp_calls == 0`
- **Timing Authority:** `diagnostic_only` (pinned single core `taskset -c 0`, `RAYON_NUM_THREADS=1`, warmups=3, blocks=15, cold=5)

## `G_holdout` (36 Rows: 12 Models × 3 Targets `[1e-4, 1e-6, 1e-8]`, `uniform11`)
| Pair | Matched | Unmatched | Non-Success | Median Speedup (95% Boot CI) | Geomean Speedup | Accepted Step Ratio (Med / Max) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `g3_cand2_composite_fastlane__vs__protected_jf` | 23/36 | 13 | 0 | 9.17× ([6.52×, 12.42×]) | 9.39× | 1.00 / 2.31 |
| `g3_cand2_composite_fastlane__vs__p2_reuse` | 23/36 | 13 | 0 | 1.22× ([1.03×, 1.26×]) | 1.02× | 1.00 / 2.31 |
| `g3_cand1_current_w_poly__vs__protected_jf` | 26/36 | 10 | 0 | 10.35× ([8.18×, 13.97×]) | 11.27× | 1.00 / 2.31 |
| `g3_cand1_current_w_poly__vs__p2_reuse` | 26/36 | 10 | 0 | 1.23× ([1.19×, 1.27×]) | 1.16× | 1.00 / 2.31 |
| `g3_cand2_composite_fastlane__vs__g3_cand1_current_w_poly` | 27/36 | 9 | 0 | 1.00× ([1.00×, 1.00×]) | 0.92× | 1.00 / 1.00 |

## Original 2026-08-11 G0 Criteria Evaluation (on `G_holdout` & Historical Suites)
| Criterion | Tier | `g3_cand2_composite_fastlane` | `g3_cand1_current_w_poly` |
| :--- | :--- | :--- | :--- |
| `G0-1` explicit_jacobian == 0 | mandatory | 0 (PASS) | 0 (PASS) |
| `G0-2` newton_iterations == 0 | mandatory | 0 (PASS) | 0 (PASS) |
| `G0-3` depth_median <= 8 (< 8 preferred) | mandatory | median=8 (PASS) | median=8.0 (PASS) |
| `G0-4` depth_p95 <= 6 | target | max=8, med=8 (MISS) | max=8, med=8.0 (MISS) |
| `G0-5` fallback_fraction <= 0.10 | mandatory | switch_fb med=0.000, max=0.767 (calib_max=0.990); non_phi med=1.000 | switch_fb med=0.000, max=0.000 (calib_max=0.000); non_phi med=1.000 |
| `G0-6` observed_global_order >= 4.8 | mandatory | min=3.11, med=5.79, max=6.00 (endpoint n<=64; see C7 caveats) | min=3.11, med=5.79, max=6.00 (endpoint n<=64; see C7 caveats) |
| `G0-7` median_wall_speedup >= 1.15 vs protected_jf | mandatory | med 9.17× / gm 9.39× vs pjf; med 1.22× / gm 1.02× (min 0.62×) vs p2 | med 10.35× / gm 11.27× vs pjf; med 1.23× / gm 1.16× (min 0.64×) vs p2 |
| `G0-8` accepted_steps <= 1.2 * protected_jf | mandatory | med=1.00, max=2.31 | med=1.00, max=2.31 |

## Critical Defects, Trade-Offs & C7/Scope Disclosures (for Z1)
- **Companion `g3_cand1_current_w_poly` Outperforms Frozen Primary `g3_cand2_composite_fastlane` on `G_holdout`:** Head-to-head `cand2 vs cand1` (`27/36` matched) has median `1.00×`, **geomean `0.92×`**, **min `0.47×`**; overall vs `p2_reuse`: `cand1` `26/36` matched (`1.16×` geomean) vs `cand2` `23/36` matched (`1.02×` geomean).
- **`shared_phi` Wall-Time Regression on `n >= 128` Autonomous Subset (`G-H2`, `G-H4`, `G-H6`, `G-H11`, 12 rows):** `cand2` matches only `4/12` vs `p2_reuse` (**geomean `0.62×`**, slower on every matched row) and `6/12` vs `cand1` (**geomean `0.67×`**, min `0.47×` on `G-H11`; `76.7%` matched phase-switch fallback on `G-H6`, up to `99.0%` in unmatched calibration on `G-H2@1e-8`), with up to `184,962` whole-solve allocations (vs `514–523` setup/output allocs and 0 hot-loop allocs for `cand1`).
- **`CurrentW` Tight-Tolerance (`1e-8`) Reachability Floor:** `protected_jf` and `p2_reuse` reach `<= 1e-8` on **12/12** cases, whereas `g3_cand1_current_w_poly` reaches `1e-8` on only **6/12** cases (stalling above `1e-8` on `G-H12, G-H2, G-H3, G-H4, G-H5, G-H6`) and `g3_cand2_composite_fastlane` reaches `1e-8` on **8/12** cases (`shared_phi` rescues `G-H4` and `G-H6`, while still missing `G-H12, G-H2, G-H3, G-H5`). This floor drives unmatched rows (`10/36` `cand1`, `13/36` `cand2`) and `1.60×–2.31×` accepted-step inflation (`G-H1@1e-8`, `G-H5@1e-6`, `G-H3@1e-6`).
- **C7 Order Ladder Caveats (`resolved_window` sanitized with `< 1.0` upper bound excluding `p2_reuse` `G-H9-MFG` `n_steps=8` blow-up `5.67e+95`):** C7 is endpoint-only on `n <= 64` cases (so `cand2` never triggers `n >= 128` `shared_phi` in C7; standalone `pexprb54s4_fused` reaches `5.04` on `P11` and hits roundoff floor on linear autonomous cases). Resolved slopes vary across cases (`G-H5` `64->128` drops to `3.11`; `G-H9-MFG` `16->32` is `4.11` after `n_steps=8` GMRES failure; `P11` `slope_a001` drops to `2.53`/`3.87`), and severely stiff non-autonomous/nonlinear order reduction is not measured by C7.

## Historical Regressions & Diagnostics
- **36 Historical Analytic (`P1..P12 × [1e-4, 1e-6, 1e-8]`):** `g3_cand2_composite_fastlane` 2.59× vs `protected_jf` (35/36 matched); `g3_cand1_current_w_poly` 2.51× vs `protected_jf`.
- **12 Internal G3 Rows:** `g3_cand2_composite_fastlane` 12/12 PASS (log-median 2.26× vs `protected_jf`); `g3_cand1_current_w_poly` 12/12 PASS (log-median 2.32×).
- **Cold 5-Block Check (6 reps @ `1e-6`):** `cand2` vs `protected_jf` 4/6 matched, median 6.22× (geomean 7.10×); `cand2` vs `p2_reuse` 4/6 matched, **median 0.86× (geomean 0.87×)**; `cand1` vs `protected_jf` 4/6 matched, median 7.35× (geomean 9.57×).
- **Endpoint Diagnostic (`1e-6`, 12 cases):** `g3_cand2_composite_fastlane` vs `protected_jf` median 10.51×.
- **Separate `rhs_only_fd` (`jvp_calls == 0`):** 8/12 matched vs `protected_jf` @ `1e-6` (median 15.95×).
- **Observations Ledger:** `480` replay-verified rows (`status_counts={'MATCHED': 401, 'UNMATCHED': 79}`).
- **C9 Review Status:** DONE — PASS (0 blockers; 2 artifact-layer majors M1/M2 and minors m1-m6 resolved in single bounded build_g4_artifacts.py repair pass; zero Rust edits, zero retuning, zero campaign rerun)
