# VIGILODE-DUAL-v1.0 Node G1 Report: Physical-Coordinate Krylov Economy & Exact Separable Fast Exit

- **Node:** `G1` (Track G: Jacobian-Free G0 Redesign)
- **Outcome:** `COMPLETED_POSITIVE_SCOPED` (physical-coordinate right-preconditioned GMRES + preserved exact separable fast exit strictly improves PC-application and wall-time stage economy across all 8/8 declared-PC S04 training cases and exact-diagonal `G_TR_DIAG_48`, while preserving JVP-only `explicit_jacobian == 0`, `newton == 0`, and original stage thresholds; **original 2026-08-11 G0 mission remains `NOT_REQUALIFIED`**; **zero holdout cases executed**; **zero production defaults changed**).
- **Consumed Predecessor (`B0`):** `8d545385c2b9692f5c2547480edc2d8dc862d4a4`
- **Source Implementation Commit (`G1_SRC`):** `b63fd49e2d8c72603e903fc07e2fcb375acfce52`
- **Measurement Binary SHA-256:** `48d087d975e7da0daa075956153ade11ce9c69a30be429ad050f4368b4a52bfd` (`rustc 1.94.1`, profile `measurement`, `AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)`)
- **MathHarness Budgeted Search (`R8`):** `12`-recipe bounded pool (`10` legal, `2` excluded [`unsupported`, `refuted`]), `actual_budgeted_choice = True` (`budget = 2`), selected `g1_cand1_phys_exit_r40` (`b8fcf0593b77`) and `g1_cand2_phys_zero_r40` (`cfda110c7162`).

## 1. Mathematical Formulation, Wolfram Proofs & Stage Residual Audit (R1–R10, C6, C7)

- **Target Work Bottleneck (`R1`–`R5`):** In right-preconditioned staged GMRES (`pc_reuse` / `s04_dc1`), forming `U_new = P_h^{-1}(v_start + Q y)` repeats inverse preconditioner maps at every restart and final recovery (`1 + C + K` PC applies per stage in `pc_reuse`; `4 + C + K` warm in `s04_dc1`). Caching the physical images `z_j = P_h^{-1} q_j` lazily in `z_basis` and updating `U_new = U_start + Z y` reduces PC applications to strictly **`K`** (`g1_cand2_phys_zero_r40`) or **`1 + K`** warm / **`1`** exact exit (`g1_cand1_phys_exit_r40`), saving **`1 + C`** applies/stage vs `pc_reuse` and **`3 + C`** applies/stage warm vs `s04_dc1`.
- **Wolfram Exact & Ill-Conditioned Verification (`raw/wolfram_g1_checks.json`):** Exact rational `3x3` nonnormal `W_h` + imperfect `P_h` confirms `U_phys == U_right` identically for `k=1,2,3` (`exact_rational_diff_zero = true`). On an ill-conditioned binary64 fixture (`cond(P) = 1e+08`), projected residual reaches `5.495e-19 <= 1.732e-10` while live physical residual is `8.420` (`projected_passes_while_true_fails = true`), proving live `W_h` residual confirmation is non-negotiable.
- **C6 Focused Contracts & Regressions:** `g1_physical_krylov_contracts` (`7/7`), `s04_defect_contracts` (`3/3`), `uc_mf_preconditioner_slot_contracts` (`7/7`), and `rodas5p-krylov --lib gmres_staged` (`9/9`) all PASS with `#![forbid(unsafe_code)]`, `explicit_jacobian == 0`, `newton == 0`, and zero default changes.
- **C7 External Raw-`U` Stage Residual Audit (`raw/c7_stage_residual_audit.json`):** Independently reconstructed `b_i` and `||b_i - W_h U_i||_2` across **`104` stages** (`13` jobs including `R3` baseline controls `p2`, `pc_reuse`, `s04_dc1`). Live driver residual passes everywhere (`max_drv_over_thr = 0.6632 <= 1.0`). On `R3` (`h=0.005`) embedded-error stage 7, `||b_7||_2 = 1.7178e-05` cancels from constituent stage term scale `108.4` (`~6.3e6x` cancellation), producing identical Rust-vs-Python summation-order raw ratios across all arms (`p2 = 1.475`, `pc_reuse = 1.379`, `s04_dc1 = 1.416`, `g1_cand1 = 1.423`, `g1_cand2 = 1.414`). Under the constituent roundoff bound `thr + 16*eps*term_scale`, all 104 stages pass (`max_ext_over_eff_thr = 0.5896 <= 1.005`, `all_pass = True`).

## 2. S04 Declared-PC Training Economy (`8` Cases, Target `1e-6`, Warm 5-Block Medians) (C4, C5, C7, C8)

| Case | Cohort | `p2` (ms / JVP) | `pc_reuse` (ms / JVP / PC) | `s04_dc1` (ms / JVP / PC) | `g1_cand1` (ms / JVP / PC / Exact) | `g1_cand2` (ms / JVP / PC) | `cand1` vs `p2` | `cand1` vs `pc_reuse` | `cand1` vs `s04_dc1` | PC Reduction vs `s04_dc1` |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| E2 | exact | 22.06 / 1328 | 14.66 / 251 / 379 | 6.33 / 128 / 128 | 6.02 / 128 / 128 / 128 | 8.51 / 251 / 123 | 3.66× | 2.43× | 1.05× | +0.0% |
| E3 | exact | 22.84 / 768 | 17.96 / 186 / 282 | 7.99 / 96 / 96 | 7.49 / 96 / 96 / 96 | 10.81 / 186 / 90 | 3.07× | 2.41× | 1.07× | +0.0% |
| W2 | weak | 16.94 / 1328 | 17.38 / 611 / 731 | 19.46 / 698 / 798 | 14.21 / 611 / 498 / 7 | 14.53 / 611 / 491 | 1.19× | 1.26× | 1.40× | +37.6% |
| W3 | weak | 17.65 / 777 | 22.76 / 447 / 543 | 23.18 / 496 / 564 | 19.02 / 447 / 360 / 9 | 19.03 / 447 / 351 | 0.93× | 1.19× | 1.19× | +36.2% |
| N2 | weak | 17.06 / 1320 | 16.14 / 551 / 671 | 16.56 / 625 / 717 | 12.46 / 544 / 433 / 9 | 13.37 / 551 / 431 | 1.35× | 1.27× | 1.30× | +39.6% |
| N3 | weak | 22.43 / 774 | 34.18 / 432 / 528 | 34.40 / 481 / 549 | 26.20 / 426 / 340 / 10 | 26.78 / 432 / 336 | 0.84× | 1.29× | 1.30× | +38.1% |
| X2 | contrast_control | 18.27 / 1427 | 25.32 / 847 / 975 | 25.03 / 969 / 1087 | 21.22 / 852 / 730 / 6 | 21.75 / 847 / 719 | 0.82× | 1.20× | 1.20× | +32.8% |
| R3 | reaction_control | 27.73 / 1333 | 59.87 / 1150 / 1318 | 59.71 / 1306 / 1459 | 50.99 / 1152 / 991 / 7 | 54.01 / 1150 / 982 | 0.54× | 1.15× | 1.16× | +32.1% |

### S04 Cohort Summary (`g1_cand1_phys_exit_r40` & `g1_cand2_phys_zero_r40`)

- **All 8 S04 cases (warm):** `g1_cand1_phys_exit_r40` beats `pc_reuse` by **1.45×** geomean (`1.15×–2.43×`) and beats `s04_dc1` by **1.20×** geomean (`1.05×–1.40×`), beating BOTH controls on **`8/8`** cases! Cold-regime 4-case (`E2, W2, E3, R3`) geomean speedup of `g1_cand1` is **1.71×** vs `pc_reuse` and **1.16×** vs `s04_dc1`.
- **Exact separable (`E2, E3`):** `g1_cand1_phys_exit_r40` preserves `0` Arnoldi columns (`128/128` on `E2`, `96/96` on `E3`), delivering **3.35×** geomean vs `p2` and **40.37×** vs `protected_jf`, whereas `g1_cand2_phys_zero_r40` (no exact exit) drops to **2.33×** vs `p2`.
- **2D weakly nonseparable (`W2, N2`):** Prior S04 `pc_reuse`/`s04_dc1` lost to `p2` on `W2` (`0.94×`/`0.85×`); eliminating redundant PC transforms flips `W2` and `N2` into **wall-time wins over `p2`** (`g1_cand1`: **1.19×** on `W2`, **1.35×** on `N2`; geomean **1.27×**).
- **Negative / Scoped Boundaries (`W3, N3, X2, R3` vs `p2`):** On 3D weakly nonseparable (`W3, N3`), strong diffusion contrast (`X2`), and strong nonlinear reaction (`R3`), `g1_cand1` still improves over `pc_reuse`/`s04_dc1` by **1.24×** (3D weak) and **1.17×** (`X2/R3`), but unpreconditioned `p2` stays faster (`cand1` vs `p2`: `0.93×` on `W3`, `0.84×` on `N3`, `0.82×` on `X2`, `0.54×` on `R3`).

## 3. Generic Stiff `n=48` (`uniform11`) & Analytic `B0` Pilot (`P1/P3/P8/P9`) Results

| Case | `protected_jf` (ms) | `p2` (ms) | `p2_reuse` (ms) | `pc_reuse` (ms / PC) | `s04_dc1` (ms / PC) | `g1_cand1` (ms / PC) | `g1_cand2` (ms / PC) | `cand1` vs `p2` | `cand1` vs `pc_reuse` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| G_TR_DIAG_48 | 41.023 | 4.336 | 4.132 | 0.905 / 1052 | 0.543 / 352 | 0.517 / 352 | 0.909 / 348 | 8.38× | 1.75× |
| G_TR_ROT_48 | 146.996 | 5.486 | 5.181 | 5.756 / 11671 | 5.292 / 13466 | 5.549 / 8832 | 5.984 / 8583 | 0.99× | 1.03× |
| G_TR_NONNORMAL_48 | 30.223 | 1.750 | 1.706 | 1.870 / 3114 | 1.653 / 3519 | 1.715 / 2505 | 1.903 / 2474 | 1.02× | 1.09× |
| G_TR_REENTRANT_48 | 65.026 | 10.254 | 9.835 | 8.421 / 7658 | 8.895 / 8571 | 8.564 / 6551 | 8.449 / 6237 | 1.20× | 0.98× |
| G_TR_MIXED_48 | 33.652 | 1.408 | 1.331 | 1.598 / 2714 | 1.296 / 3056 | 1.353 / 2054 | 1.535 / 2026 | 1.04× | 1.11× |

- **Mechanism on Cheap Diagonal PC (`n=48`):** On exact diagonal `G_TR_DIAG_48`, `g1_cand1` achieves **8.38×** vs `p2` (**80.19×** vs `protected_jf`) with `0` Arnoldi columns. On the 4 non-diagonal generic cases (`ROT`, `NONNORMAL`, `REENTRANT`, `MIXED`), `g1_cand1` reduces `preconditioner_apps` by **`14%–24%`** vs `pc_reuse` (and `24%–34%` vs `s04_dc1`), while wall time stays near parity (`0.98×–1.11×` vs `pc_reuse`) because storing and combining the `48 x 40` `Z` basis offsets the negligible cost of `O(48)` scalar diagonal divisions.
- **Analytic `B0` Pilot (`P1, P3, P8, P9`, `uniform11`):** All 4 cases refuse `g1_cand1_phys_exit_r40` pre-callback (`typed_failure`, `0` callbacks) because no preconditioner is declared (recorded as `4` `REFUSED` rows in `observations.jsonl`). Unpreconditioned `p2_reuse` achieves `1.03×–1.11×` over `p2` and `1.71×–2.39×` over `protected_jf`.
- **Memory & Ledger Accounting:** Lazy `z_basis` adds `0` `staged_bytes` on exact-exit-only solves (`E2/E3` `g1_cand1` `staged_bytes = 0` / `0`, while `driver_scratch_bytes` adds `2*n*8` bytes for `physical_u0`/`physical_r0`: `121088` vs `104960` on `E2`), and `n * m * 8` bytes when Krylov runs (`W2`: `735504` bytes vs `pc_reuse` `411408` bytes). Recorded **`195`** replay-verified training observations in `observations.jsonl` (`status_counts = {'MATCHED': 191, 'REFUSED': 4}`, `0` holdout rows; `G-H1..G-H12` untouched).

## 4. Independent Scientific Review (`C9`)

- **Reviewer:** `native research subagent (ba4d62dd-98fb-44d8-b329-3f528b8e3b04)` (`PASS_WITH_MINOR`)
- **Summary:** Independent C9 review of Node G1 (b63fd49e2d8c, binary 48d087d975e7) returned PASS_WITH_MINOR (0 BLOCKER, 0 MAJOR, 5 MINOR), confirming zero modifications to Cargo.toml/Cargo.lock, SSOT files, or default routes, strict JVP-only execution (jacobian_builds==0, newton==0, forbid(unsafe_code)), exact preconditioner accounting, live current-operator W_h residual confirmation with zero stale Z-basis recycling, 104/104 externally audited stages, and zero G_holdout execution across all 195 replay-verified training observations. All artifact/documentation minor items (exact API signatures, programmatic analytic range & stage7_term_scale, aligned vendor path, and workspace-byte clarity) were applied cleanly before C10 publication without altering measured binary b63fd49e2d8c.

## 5. Handoff to `G2`

- Retain **`g1_cand1_phys_exit_r40`** as the primary opt-in declared-PC physical-coordinate kernel and **`p2_reuse`** as the unpreconditioned control. `G2` proceeds independently to investigate low-depth stage graph / tableau mutations (targeting stage critical depth < 8).
