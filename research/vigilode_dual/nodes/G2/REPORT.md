# VIGILODE-DUAL-v1.0 Node G2 Report: Constructive Low-Depth Stage Graph & Tableau Mutation

## 1. Executive Summary & Claim Classification
- **Node / Track:** `G2` (`g0`), consuming `G1` commit `b625257881bf0b82016d16c5a875c84dfe3bc157`.
- **Source commit / Measurement binary SHA-256:** `0e79bbd12dbffb2c3cc85edd4f2ab99658d4cd81` / `614dac044576881b094a8c59d1428e4307f7abcdd9c3fb64be0eeeb8875bcf49` (`rustc 1.94.1`, profile `measurement`, `AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)`).
- **Timing Authority:** `diagnostic_only` (single-process pinned core 0, `RAYON_NUM_THREADS=1`, paired warm & cold blocks alongside deterministic `WorkCounters` and `LowDepthRowDepthStats`).
- **MathHarness Budgeted Search (`R4`, `R8`):** Evaluated `20` recipes (`<= 24` cap; `12` `mutate-tableau` + `8` constructive, `3` legal, `17` refuted); `choose --budget 2` (`actual_budgeted_choice = True`) selected **`g2_cand1_row54s6_d5`** (`ROW5(4)`, `s=6, d=5`) and **`g2_cand2_row43s5_d4`** (scoped sub-order `ROW4(3)+PR3`, `s=5, d=4`), while preserving **`g2_exp_row54s7_d5_pr3`** (`s=7, d=5, ROW5(4)+PR3`) per the termination rule.
- **Strict Non-Claims:** `g2_cand1_row54s6_d5` is an exact-`J` `ROW5(4)` method (NOT an arbitrary-`T` `W`-method); `g2_cand2_row43s5_d4` is explicitly a scoped sub-order `4(3)` method with `PR3` stiff accuracy (NOT 5th-order and NOT G0); `w5_frozen` is a direct dense-LU small autonomous comparator (NOT JVP-only G0); **original 2026-08-11 G0 mission remains `NOT_REQUALIFIED`**; **zero `G_holdout` (`G-H1..G-H12`) cases executed**; **zero production defaults or released `RODAS5P` coefficients modified**.

## 2. Algebraic Proofs, Numerical Placement Diagnostics & Upstream MathHarness 3.1.0 Screening (`R1`–`R10`)
- **Lemma `G2-L1` (Exact Symbolic Sharp Depth Floor, Scoped to Real Single-Pole Methods):** Exact polynomial analysis of `120 g^4 - 240 g^3 + 120 g^2 - 20 g + 1 = 0` proves that **no real single-pole Rosenbrock/ROW/W method of critical depth `d <= 4` (any stage count `s`) can simultaneously achieve scalar order `p = 5` and A-stability** (`all_roots_fail_A_stability = True`). Per `R10`, this exact no-go is NOT generalized to multi-pole, exponential (`pexprb54s4` depth 3), or multivalue methods.
- **Constructive Embedded Placement (`G2-L2`, `G2-L3`) vs Numerical Multi-Start Diagnostics (Distinguished from Symbolic Proofs):** Multi-start numerical least-squares diagnostics (NOT exact symbolic/Gröbner proofs) stalled above machine precision for serial `[1,1,1,1,1]` (`min_res=1.638e-03`, 2 starts), early-parallel `[1,1,2,1,1]` (`2.810e-04`, 2 starts), serial `[1,1,1,1]` (`6.257e-03`, 2 starts), and `[1,1,1,2,1] + PR_q=2` (`5.142e-05`, 5 starts). Placing the 2-wide parallel batch at level 4 (`[1,1,1,2,1]`, `s=6, d=5`) constructively yields L-stable main + A-stable embedded `ROW5(4)` **`g2_cand1_row54s6_d5`** (`res80=1.31e-82`, `res64=4.44e-16`, `max|c|=2.97`), and placing the 2-wide batch at level 3 (`[1,1,2,1]`, `s=5, d=4`) yields L-stable main + A-stable embedded `ROW4(3)+PR3` **`g2_cand2_row43s5_d4`** (`res80=1.72e-83`, `res64=3.61e-16`, `PR_q1..3 == 0`).
- **Authenticated Upstream MathHarness General `3.1.0` (`154/154` SHA-256 `MATCH`):** `g2_cand1_row54s6_d5` passes `exact-J p=5` (`max_def=3.82e-40`, `depth=5`) and FAILS `W p=5` (`max_def=8.63e-02`, confirming exact-`J` ROW vs `W`); `g2_cand2_row43s5_d4` passes `exact-J p=4` (`max_def=1.52e-40`, `depth=4`) and fails `exact-J p=5` (`max_def=2.73e-02`, confirming honest 4th-order scope).

## 3. Empirical Convergence Order Ladders (`C7`, Steps `[4, 8, 16, 32, 64]`)
| Problem | `rodas5p_mf` slopes (`L2`) | `g2_cand1_row54s6_d5` (`d=5, 5(4)`) | `g2_cand2_row43s5_d4` (`d=4, 4(3)+PR3`) | `pexprb54s4_fused` (`d=3`) |
| :--- | :--- | :--- | :--- | :--- |
| `nonaut_nonlinear_3d` | `[5.108, 5.053, 5.025, 4.999]` (e64=`6.90e-14`) | `[4.894, 4.945, 4.972, 4.986]` (e64=`1.38e-12`) | `[3.746, 3.859, 3.925, 3.962]` (e64=`2.88e-09`) | `skipped_nonautonomous` |
| `G_TR_ROT_48` | `[5.528, 5.961, 5.998, 5.996]` (e64=`7.17e-09`) | `[3.801, 4.612, 4.891, 4.97]` (e64=`2.05e-06`) | `[1.45, 2.756, 3.626, 3.899]` (e64=`5.67e-04`) | `[-1.263, 2.265, -0.823, 7.517]` (e64=`1.84e-14`) |
| `G_TR_NONNORMAL_48` | `[5.872, 5.559, 5.682, 5.827]` (e64=`1.14e-12`) | `[4.58, 4.738, 4.858, 4.927]` (e64=`4.88e-10`) | `[3.291, 3.484, 3.694, 3.836]` (e64=`2.23e-07`) | `[-0.536, 1.321, 0.204, -1.31]` (e64=`3.04e-14`) |
| `prothero_robinson_1e4` | `[2.978, 3.114, 3.3, 3.652]` (e64=`2.51e-14`) | `[2.228, 2.502, 4.024, -0.086]` (e64=`3.06e-08`) | `[0.775, 0.92, 1.001, 1.075]` (e64=`6.58e-08`) | `skipped_nonautonomous` |
| `prothero_robinson_1e6` | `[2.896, 2.953, 2.988, 3.0]` (e64=`6.11e-16`) | `[2.031, 2.018, 2.014, 2.018]` (e64=`5.04e-08`) | `[1.152, 0.946, 0.957, 0.977]` (e64=`7.57e-10`) | `skipped_nonautonomous` |
| `G_TR_REENTRANT_48` | `[88.3, 3.208, 3.561, 3.792]` (e64=`7.46e-09`) | `[7.719, 1.882, 2.588, 3.254]` (e64=`1.40e-07`) | `[7.023, 2.723, 2.704, 2.674]` (e64=`1.71e-06`) | `skipped_nonautonomous` |

## 4. Aggregate Causal & Matched-Error Wall Economy (`C8`, Target `1e-6`, `a_k = 0.001`)

### S04 Declared-PC Training Cohort (`8` Cases, Endpoint, Warm 5-Block Medians)
| Candidate vs Baseline | All 8 S04 | Exact (`E2,E3`) | Weak (`W2,W3,N2,N3`) | Controls (`X2,R3`) | Executed Levels Reduction (All 8) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `g2_cand1_row54s6_d5 vs protected_jf` | `10.71×` (`7.87×–20.64×`, n=8/8) | `10.18×` (`8.65×–11.98×`, n=2/2) | `10.07×` (`8.29×–12.26×`, n=4/4) | `12.75×` (`7.87×–20.64×`, n=2/2) | `0.88×` (`0.74×–1.45×`, n=8/8) |
| `g2_cand1_row54s6_d5 vs p2_reuse` | `0.78×` (`0.72×–1.17×`, n=8/8) | `0.73×` (`0.73×–0.73×`, n=2/2) | `0.73×` (`0.72×–0.74×`, n=4/4) | `0.93×` (`0.74×–1.17×`, n=2/2) | `0.88×` (`0.74×–1.45×`, n=8/8) |
| `g2_cand1_row54s6_d5_pc vs protected_jf` | `13.42×` (`6.52×–39.59×`, n=8/8) | `38.88×` (`38.18×–39.59×`, n=2/2) | `9.99×` (`9.35×–10.74×`, n=4/4) | `8.36×` (`6.52×–10.71×`, n=2/2) | `0.88×` (`0.74×–1.45×`, n=8/8) |
| `g2_cand1_row54s6_d5_pc vs p2_reuse` | `0.97×` (`0.60×–3.21×`, n=8/8) | `2.76×` (`2.37×–3.21×`, n=2/2) | `0.73×` (`0.63×–0.86×`, n=4/4) | `0.60×` (`0.60×–0.60×`, n=2/2) | `0.88×` (`0.74×–1.45×`, n=8/8) |
| `g2_cand1_row54s6_d5_pc vs g1_cand1_phys_exit_r40` | `0.72×` (`0.61×–1.15×`, n=8/8) | `0.69×` (`0.65×–0.73×`, n=2/2) | `0.67×` (`0.61×–0.71×`, n=4/4) | `0.86×` (`0.65×–1.15×`, n=2/2) | `0.88×` (`0.74×–1.45×`, n=8/8) |
| `g2_cand2_row43s5_d4 vs protected_jf` | `5.25×` (`3.77×–12.46×`, n=8/8) | `4.80×` (`4.20×–5.49×`, n=2/2) | `4.81×` (`4.12×–5.61×`, n=4/4) | `6.85×` (`3.77×–12.46×`, n=2/2) | `0.42×` (`0.32×–0.98×`, n=8/8) |
| `g2_cand2_row43s5_d4 vs p2_reuse` | `0.38×` (`0.33×–0.71×`, n=8/8) | `0.34×` (`0.33×–0.35×`, n=2/2) | `0.35×` (`0.35×–0.36×`, n=4/4) | `0.50×` (`0.35×–0.71×`, n=2/2) | `0.42×` (`0.32×–0.98×`, n=8/8) |
| `g2_cand2_row43s5_d4_pc vs protected_jf` | `6.13×` (`2.77×–18.01×`, n=8/8) | `17.36×` (`16.73×–18.01×`, n=2/2) | `4.37×` (`4.06×–4.49×`, n=4/4) | `4.26×` (`2.77×–6.56×`, n=2/2) | `0.42×` (`0.32×–0.98×`, n=8/8) |
| `g2_cand2_row43s5_d4_pc vs p2_reuse` | `0.44×` (`0.26×–1.41×`, n=8/8) | `1.24×` (`1.09×–1.41×`, n=2/2) | `0.32×` (`0.27×–0.38×`, n=4/4) | `0.31×` (`0.26×–0.37×`, n=2/2) | `0.42×` (`0.32×–0.98×`, n=8/8) |
| `g2_cand2_row43s5_d4_pc vs g1_cand1_phys_exit_r40` | `0.33×` (`0.27×–0.70×`, n=8/8) | `0.30×` (`0.28×–0.33×`, n=2/2) | `0.29×` (`0.27×–0.31×`, n=4/4) | `0.44×` (`0.28×–0.70×`, n=2/2) | `0.42×` (`0.32×–0.98×`, n=8/8) |
| `pexprb54s4_fused vs protected_jf` | `19.99×` (`16.25×–25.64×`, n=8/8) | `21.26×` (`17.63×–25.64×`, n=2/2) | `20.53×` (`17.86×–23.85×`, n=4/4) | `17.82×` (`16.25×–19.53×`, n=2/2) | `3.02×` (`2.67×–3.47×`, n=8/8) |
| `pexprb54s4_fused vs p2_reuse` | `1.46×` (`1.10×–1.60×`, n=8/8) | `1.54×` (`1.49×–1.60×`, n=2/2) | `1.50×` (`1.43×–1.58×`, n=4/4) | `1.30×` (`1.10×–1.54×`, n=2/2) | `3.02×` (`2.67×–3.47×`, n=8/8) |

### Per-Case S04 Breakdown (`p2_reuse` / `g1_cand1` / `g2_cand1[_pc]` / `g2_cand2[_pc]` / `pexprb54s4`)
| Case | `p2_reuse` (ms) | `g1_cand1` (vs `p2`) | `g2_cand1` (vs `p2`) | `g2_cand1_pc` (vs `g1`) | `g2_cand2` (vs `p2`) | `g2_cand2_pc` (vs `g1`) | `pexprb54s4` (vs `p2`) |
| :--- | ---: | :--- | :--- | :--- | :--- | :--- | :--- |
| `E2` | 13.01 | 2.60 ms (`5.00×`) | 17.93 ms (`0.73×`) | 4.05 ms (`0.65×`) | 36.75 ms (`0.35×`) | 9.20 ms (`0.28×`) | 8.70 ms (`1.49×`) |
| `E3` | 14.33 | 4.37 ms (`3.26×`) | 19.66 ms (`0.73×`) | 6.04 ms (`0.73×`) | 42.81 ms (`0.33×`) | 13.26 ms (`0.33×`) | 9.82 ms (`1.60×`) |
| `W2` | 13.66 | 10.63 ms (`1.29×`) | 18.60 ms (`0.73×`) | 16.52 ms (`0.64×`) | 37.47 ms (`0.36×`) | 37.95 ms (`0.28×`) | 9.11 ms (`1.56×`) |
| `W3` | 14.71 | 16.60 ms (`0.88×`) | 19.67 ms (`0.74×`) | 23.86 ms (`0.71×`) | 42.35 ms (`0.35×`) | 52.78 ms (`0.31×`) | 10.43 ms (`1.43×`) |
| `N2` | 13.38 | 9.45 ms (`1.41×`) | 18.44 ms (`0.72×`) | 15.49 ms (`0.61×`) | 37.42 ms (`0.36×`) | 34.69 ms (`0.27×`) | 8.46 ms (`1.58×`) |
| `N3` | 14.75 | 16.12 ms (`0.91×`) | 19.87 ms (`0.74×`) | 22.81 ms (`0.71×`) | 42.42 ms (`0.35×`) | 54.59 ms (`0.30×`) | 10.18 ms (`1.44×`) |
| `X2` | 14.39 | 15.53 ms (`0.93×`) | 19.66 ms (`0.74×`) | 23.78 ms (`0.65×`) | 41.24 ms (`0.35×`) | 55.86 ms (`0.28×`) | 9.63 ms (`1.54×`) |
| `R3` | 23.23 | 43.99 ms (`0.52×`) | 19.82 ms (`1.17×`) | 38.22 ms (`1.15×`) | 32.85 ms (`0.71×`) | 62.55 ms (`0.70×`) | 20.99 ms (`1.10×`) |

### Generic Stiff `n=48` (`5` Cases, `uniform11`) & Analytic `B0` Pilot (`P1, P3, P8, P9`, `uniform11`)
| Candidate vs Baseline | Generic All 5 | Generic Auto 4 | Analytic All 4 |
| :--- | :--- | :--- | :--- |
| `g2_cand1_row54s6_d5 vs protected_jf` | `9.18×` (`5.78×–15.45×`, n=4/5) | `10.71×` (`6.77×–15.45×`, n=3/4) | `1.60×` (`1.39×–1.95×`, n=3/4) |
| `g2_cand1_row54s6_d5 vs p2_reuse` | `0.73×` (`0.66×–0.90×`, n=4/5) | `0.68×` (`0.66×–0.72×`, n=3/4) | `0.86×` (`0.62×–1.29×`, n=3/4) |
| `g2_cand1_row54s6_d5_pc vs g1_cand1_phys_exit_r40` | `0.66×` (`0.54×–0.83×`, n=4/5) | `0.62×` (`0.54×–0.68×`, n=3/4) | N/A (no PC) |
| `g2_cand2_row43s5_d4 vs protected_jf` | `4.04×` (`2.63×–6.13×`, n=4/5) | `4.13×` (`2.63×–6.13×`, n=3/4) | `0.62×` (`0.54×–0.71×`, n=2/4) |
| `g2_cand2_row43s5_d4 vs p2_reuse` | `0.33×` (`0.24×–0.62×`, n=4/5) | `0.26×` (`0.24×–0.28×`, n=3/4) | `0.30×` (`0.24×–0.37×`, n=2/4) |
| `g2_cand2_row43s5_d4_pc vs g1_cand1_phys_exit_r40` | `0.29×` (`0.18×–0.56×`, n=4/5) | `0.23×` (`0.18×–0.27×`, n=3/4) | N/A (no PC) |
| `pexprb54s4_fused vs protected_jf` | `7.50×` (`3.60×–12.59×`, n=4/5) | `7.50×` (`3.60×–12.59×`, n=4/4) | `0.12×` (`0.10×–0.18×`, n=3/4) |
| `w5_frozen vs protected_jf` | `41.26×` (`26.23×–66.21×`, n=4/5) | `41.26×` (`26.23×–66.21×`, n=4/4) | `8.40×` (`8.40×–8.40×`, n=1/4) |

### Per-Case Generic `n=48` & Analytic Breakdown (Warm Wall vs `protected_jf`)
| Case | `protected_jf` (ms) | `g2_cand1` (vs `prot`) | `g2_cand1_pc` (vs `g1`) | `g2_cand2` (vs `prot`) | `g2_cand2_pc` (vs `g1`) | `pexprb54s4` (vs `prot`) | `w5_frozen` (vs `prot`, LU) |
| :--- | ---: | :--- | :--- | :--- | :--- | :--- | :--- |
| `G_TR_DIAG_48` | 37.399 | 5.52 ms (`6.77×`) | 0.92 ms (`0.54×`) | 14.20 ms (`2.63×`) | 2.77 ms (`0.18×`) | 10.39 ms (`3.60×`) | 1.43 ms (`26.23×`) |
| `G_TR_ROT_48` | 119.936 | UNMATCHED | UNMATCHED | UNMATCHED | UNMATCHED | 10.24 ms (`12.59×`) | 1.81 ms (`66.21×`) |
| `G_TR_NONNORMAL_48` | 30.136 | 2.57 ms (`11.73×`) | 2.69 ms (`0.65×`) | 6.93 ms (`4.35×`) | 7.10 ms (`0.25×`) | 4.87 ms (`7.06×`) | 0.79 ms (`38.02×`) |
| `G_TR_REENTRANT_48` | 59.903 | 9.71 ms (`5.78×`) | 8.89 ms (`0.83×`) | 15.85 ms (`3.78×`) | 14.48 ms (`0.56×`) | REFUSED (`typed_failure`) | REFUSED (`typed_failure`) |
| `G_TR_MIXED_48` | 29.784 | 1.93 ms (`15.45×`) | 1.96 ms (`0.68×`) | 4.86 ms (`6.13×`) | 4.95 ms (`0.27×`) | 3.14 ms (`9.90×`) | 0.68 ms (`43.88×`) |
| `P1` | 0.069 | UNMATCHED | REFUSED (no PC) | UNMATCHED | REFUSED (no PC) | UNMATCHED | UNMATCHED |
| `P3` | 0.245 | 0.16 ms (`1.50×`) | REFUSED (no PC) | 0.35 ms (`0.71×`) | REFUSED (no PC) | 1.35 ms (`0.18×`) | 0.03 ms (`8.40×`) |
| `P8` | 0.377 | 0.27 ms (`1.39×`) | REFUSED (no PC) | 0.70 ms (`0.54×`) | REFUSED (no PC) | 3.73 ms (`0.10×`) | UNMATCHED |
| `P9` | 0.075 | 0.04 ms (`1.95×`) | REFUSED (no PC) | UNMATCHED | REFUSED (no PC) | 0.73 ms (`0.10×`) | UNMATCHED |

## 4b. Mechanism & Negative Findings (Same-Krylov Trade-Offs & Boundary Regimes)
1. **Decisive Same-Krylov Trade-Off (`COMPLETED_NEGATIVE_SCOPED`):** While `g2_cand1_row54s6_d5` (`d=5, s=6`) beats shipped `protected_jf` by `~9×–13×`, that speedup comes primarily from the `P2`/`G1` Krylov engine (`ColumnTestedDoubling + ReuseConfirmed + physical Z-basis`), NOT from the reduced stage graph. On the **same Krylov engine** (`p2_reuse` / `g1_cand1_phys_exit_r40`), `RODAS5P` (`d=8, s=8`) wins `13/17` training cases (`g2_cand1` geomean `0.78×` vs `p2_reuse` and `0.72×` vs `g1_cand1` on S04; `0.73×`/`0.66×` on Generic `n=48`; `0.86×` on Analytic) because `RODAS5P`'s 8-stage rational stability function has **6th-order linear stability superconvergence** (`|R(z) - e^z| = O(z^7)`, verified in C7 on `G_TR_ROT_48` slope `5.996` and `G_TR_NONNORMAL_48` slope `5.827`), requiring `~2×` fewer adaptive steps than the unique L-stable `d=5` denominator `(1 - gamma_5 z)^5` (`|R(z) - e^z| = O(z^6)`). That `~2×` step penalty outweighs the `25%` per-step solve saving (`6/8`) on diffusion- and linear-dominated cases. Only on strongly nonlinear cases where nonlinear truncation equalizes step counts (`R3` `q_scale=32`: `1.17×` vs `p2_reuse`, `1.15×` vs `g1_cand1`, `1.45×` fewer total executed levels; `P9` quadratic: `1.29×` vs `p2_reuse`) does `g2_cand1` beat same-Krylov `RODAS5P`. Scoped sub-order `g2_cand2_row43s5_d4` (`d=4, s=5`) loses all same-Krylov comparisons (`0.18×–0.71×`).
2. **Breaking the Real Single-Pole Barrier (`pexprb54s4_fused`, `d=3, s=4`):** VigilODE's existing autonomous exponential integrator `pexprb54s4_fused` escapes the `Lemma G2-L1` real single-pole rational bound and beats `p2_reuse` on **`8/8` S04 cases** (`1.46×` geomean, `1.10×–1.60×`, `3.02×` fewer executed levels) and beats `g1_cand1` on `6/8` non-exact S04 cases (`W2, W3, N2, N3, X2, R3`) as well as oscillatory `G_TR_ROT_48`, while `g1_cand1_phys_exit_r40` remains fastest on exact separable `E2, E3` and required on non-autonomous `G_TR_REENTRANT_48` (`pexprb54s4_fused` refuses non-autonomous problems pre-callback). After fixing `pexprb_phi_config` augmented Krylov dimension (`(n + 6).clamp(12, 48)`), `pexprb54s4_fused` achieves `0` `FAILURE` rows across the entire 17-case corpus (matching `P3`, `P8`, `P9` cleanly at `0.10×–0.18×` vs tiny-`n` `protected_jf` where Krylov setup overhead dominates).
3. **Genuine `UNMATCHED` Calibration Causes & `best_under_ceiling` Preservation:** On oscillatory `G_TR_ROT_48`, `g2_cand1` (`3.01e-6`) and `g2_cand2` (`3.35e-5`) do not cross the `1e-6` ceiling at the pre-registered `rtol = 1e-8` floor due to the 5th/4th vs 6th linear-stability gap. On 1D `P1`, `OutputCollector` `uniform11` step-clipping (`h <= 0.1`) pushes `RODAS5P` to `~2e-12` while `g2_cand1` lands at `~1e-9` (both far under `1e-6`, but error ratio `> 1.25×` -> honestly preserved as `UNMATCHED`, with `best_under_ceiling` reported separately in `causal_graph.json`).
4. **Prothero-Robinson Intermediate-Stiff Slopes (`PR3` vs Stiffly Accurate):** In `C7`, `g2_cand2_row43s5_d4` (`PR_q=1..3 == 0`) eliminates the `lambda -> -inf` (`O(|lambda|^0)`) stiff order-reduction floor (verified at `lambda = -1e9` in `g2_low_depth_contracts.rs`, and `66×` more accurate than `g2_cand1` at `lambda = -1e6`: `7.57e-10` vs `5.04e-08`), while showing slope `~1.0` at intermediate `lambda = -1e4, -1e6` due to uncancelled `O(h / |lambda|)` terms (whereas stiffly-accurate `RODAS5P` achieves `O(h^3 / |lambda|)`).

## 5. Verification, Observations Ledger & Independent Review (`C6`, `C9`, `C10`)
- **Rust contract & regression tests (`C6`):** `33/33` PASS (`g2_low_depth_contracts` 5/5 + `g1_physical_krylov_contracts` 7/7 + `s04_defect_contracts` 3/3 + `uc_w5_frozen_contracts` 14/14 + `exponential` 4/4).
- **Observations ledger:** `217` replay-verified training observations in `research/vigilode_dual/nodes/G2/observations.jsonl` (`status_counts = {'MATCHED': 187, 'UNMATCHED': 18, 'REFUSED': 12}`, `all_train_only = True`, `0` holdout rows).
- **C9 independent review:** `PASSED (PASS)` — Independent read-only C9 audit (4a5e4a71) verified frozen/default/holdout integrity, SymPy validity of Lemma G2-L1 and G2-L2/L3, and bit-exact Rust-vs-JSON tableaus while identifying 1 schema BLOCKER, 3 MAJORs, and 4 MINORs; all items were resolved in a single bounded repair pass (0e79bbd1, 33/33 Rust tests PASS) and re-measured, closing G2 honestly as COMPLETED_NEGATIVE_SCOPED while preserving Lemma G2-L1, both constructive tableaus, the nonlinear R3/P9 niche, and the depth-3 pexprb54s4_fused S04 finding for G3.

## 6. Handoff to `G3`
- Per `G2.json` C10 (*"G3 can use G1 even when G2 negative"*), `G3` should keep `G1`'s `g1_cand1_phys_exit_r40` (`d=8`) and `p2_reuse` as the primary general/non-autonomous Krylov-ROW workhorses, combine them with VigilODE's autonomous depth-3 `pexprb54s4_fused` on non-exact autonomous PDE/oscillatory regimes, and retain `g2_cand1_row54s6_d5` (`d=5, s=6`) strictly as a scoped nonlinear-reaction candidate (`R3`/`P9`) alongside the proved real single-pole depth barrier `Lemma G2-L1`.
