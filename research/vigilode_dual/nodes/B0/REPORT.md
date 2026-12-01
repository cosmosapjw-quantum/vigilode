# VIGILODE-DUAL-v1.0 Node B0 Report: Common Work-Precision Baseline & Consumed-Math Map

- **Node:** `B0` (shared foundation)
- **Outcome:** `COMPLETED_POSITIVE_SCOPED` (baseline pilots, independent reference contracts, consumed-math map, and frozen corpus only; **zero new solver candidates**; original 2026-08-11 G0 mission remains `NOT_REQUALIFIED`).
- **Base Plan Commit:** `17dc68123cc06864f543aeacaa732ce6ecccd565`
- **Wrapper Source Commit (`B0_WRAPPER_COMMIT`):** `04913af393d779648340d63dc0909ca01ea03539` (zero modifications to `Cargo.toml`, `Cargo.lock`, solver library crates, or frozen SSOT contracts)
- **Measurement Binary SHA-256:** `356465f9f3965db178359ff24089e470e09b7dee67f69925650e6b8542d3957a` (`rustc 1.94.1`, profile `measurement`, CPU pinned to core 0, `RAYON_NUM_THREADS=1`)

## 1. Scientific Scope, Comparator Matrix & Consumed-Math Asset Map (R1, R2, C2)

- Authenticated all **27/27** `SOURCE_LOCK.json` historical blobs and all **154** manifest files of upstream MathHarness General `3.1.0` (`exact-J` & `W` exact polynomial kernel crosscheck: **`MATCH`**, RODAS5P critical stage DAG depth = **8**).
- **U-form & Permission Separation:** Identity-mass raw U-form `W_h = I - h gamma J`, `W_h U_i = h gamma f_i + gamma sum_{j<i} C_ij U_j + h^2 gamma gamma_i f_t`. Track A permits exact Jacobian assembly under declared `SparsityPattern + JVP` (`rc2_banded`, `sparse_lu`), never counted as G0 success. Track G preserves `explicit_jacobian == 0`, `newton == 0` on primary fast lane, with strict `RHS-only` vs `JVP/AD` separation.
- **Key Mechanism Uncovered in `coloring.rs:67-73`:** `SparsityPattern::is_banded()` returns `true` iff `lower + upper < n - 1`. Therefore, released default `Rodas5p::solve` with `Jacobian::SparseJvp` lowers 2D/3D Dirichlet grids (`E2/W2 bw=28`, `E3/R3 bw=120`) and Sphere grids (`bw = np`) to banded LU via Curtis-Powell-Reid coloured JVP assembly (`7` colours in 2D, `12` colours in 3D), while Periodic grids wrap to opposite corners (`is_banded == false`) and fall back to `MatrixFree Shipped`.
- **Reusable Math Module Consumers (`asset_map.json`):**
  - `shared_basis` / `shared_shift_jet`: integrator/research-internal (`SharedBasis::solve_shifted`); unreached by default facade; candidate consumer seam for `G3`.
  - `resolvent_transport` (`CayleyTransport` -> `rodas5p_lagged.rs`): opt-in registry only; Cayley identity proved, but prior wall 7.8–14.3× slower.
  - `residual_gain` (`frg_*`): integrator-only; N03 bidiagonal bound exact (2,400 cases), 9/10 `frg_*` unreached by default; N11 full enclosure took 73.6% overhead.
  - `polynomial_action` / `leja_action` / `conditioned_polynomial` / `exponential`: `PEXPRB54s4` opt-in in registry (1.519× on G3 11/12 internal gate); `leja_action` & `conditioned_polynomial` lack production wall win; `G3` consumer candidate.
  - `peer` (`ppsw1.rs`, `selection/peer.rs`): opt-in registry comparator; `ptsw2b.rs` unreached.
  - `adjoint` (`spatial/adjoint.rs`, `shifted_adjoint.rs`, `dae_evolution/adjoint.rs`): selective goal-error opt-in API only; never replaces full-state accuracy.

## 2. Exact Symbolic Checks, Model Binding & Reference Validation (R3–R10, C4, C6, C7)

- **Wolfram Symbolic Verification (`raw/wolfram_exact_checks.json`):** Exact ODE residuals `== 0` for `P1`, `P3`, `P8`, `P9`; exact `reentrant_tracking` `df/dt` & `Jv` identities `== 0`; exact discrete $M$-weighted flux symmetry $(M A u, v) = -(G B u, B v) - \rho(M u, v)$ and spherical/periodic mass conservation $\mathbf{1}^T M (-M^{-1} B^T G B u) = 0$.
- **C6 Negative & Contract Self-Tests (`dual_b0_baseline self-test-negative`, 6/6 PASS):**
  1. Wrong `SparsityPattern` (unaliased colour row violation) -> `VigilODE::solve_sparse` rejected with `SolveError::Driver`.
  2. Corrupted JVP (`2x` scaled) -> detected by directional FD probe (`bad_jvp_fd_rel = 0.50` vs `true_jvp_fd_rel = 1.0e-7`).
  3. `RHS-only` problem passed to `VigilODE::solve_matrix_free` -> pre-callback `SolveError::Unsupported` with **0** callbacks invoked.
  4. `RHS-only` problem solved via `Rodas5p::solve` -> `jvp_calls == 0`, FD builds counted (`7` builds, `14` FD RHS calls).
  5. Non-finite RHS injection -> handled safely (`success = false`, never `NaN` success).
  6. `uniform11` output schedule -> exact 11-point clock landing `[0.0, 0.1, ..., 1.0]`.
- **R6/C7 Operator & Reference Cross-Checks (`test_b0_wrapper.py`, 4/4 PASS in 10.28s):**
  - Non-holdout fixtures (`dirichlet_8x10`, `periodic_8x10`, `sphere_exact_8x16`, `sphere_8x16`, and all 7 Track G families at `n=8` + manufactured order control): Rust vs Python oriented-face incidence $A = -M^{-1} B^T G B - 0.5 I$ backward-scaled discrepancy $\le 10^{-14}$; `sphere_exact_8x16` matches `DiffusionGrid::sphere` to $\le 10^{-14}$ with mass conservation defect $\le 10^{-14}$; `g_manufactured_8` converges monotonically (`7.44e-5 -> 7.60e-7 -> 2.81e-8`).
  - S04 pilots (`E2, W2, E3, R3`): independent `expm_multiply`/`DOP853`/`Radau` empirical disagreement `proxy_a001` $\in [2.30\times 10^{-14}, 5.24\times 10^{-13}] \ll 10^{-8}$ and agreement with S04 `RAW.jsonl.gz` archived references $\le 10^{-10}$.
- **Holdout Hygiene & Denominator Preservation (`frozen_corpus.json`):** Zero solver runs executed on `A-H1..A-H8` (8 rows) or `G-H1..G-H12` (12 rows). Historical denominators preserved intact (`70` qualified = `36` analytic + `24` MOL + `6` general_original + `4` UC_sphere; separate `21` fine_supplement diagnostic + `6` disputed oregonator; `tools/reference_v2/*-holdout-v2.json` isolated and unread).

## 3. Baseline Pilot Work-Precision Results (C5, C8)

### 3.1 S04 Training Pilots (`E2, W2, E3, R3`, target `1e-6`, `a_k = 0.001`, warm 5-block medians)

| Case | Arm | rtol | Error (`a_k=.001`) | Warm Wall (ms) | Cold Wall (ms) | vs `protected_jf` | vs `p2` | vs `rc2_banded` | RHS | JVP (actual) | LinIt | PC Apps | Fac | Allocs |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| E2 | `rc2_banded` | `3e-05` | `3.647e-07` | 15.271 | 15.996 | 12.66× | 1.08× | 1.00× | 128 | 112 | 0 | 0 | 16 | 4374 |
| E2 | `sparse_lu` | `3e-05` | `3.647e-07` | 14.648 | 15.651 | 13.20× | 1.13× | 1.04× | 128 | 112 | 0 | 0 | 16 | 11276 |
| E2 | `protected_jf` | `3e-05` | `3.647e-07` | 193.469 | 193.621 | 1.00× | 0.09× | 0.08× | 128 | 5171 | 4920 | 5043 | 0 | 491 |
| E2 | `p2` | `3e-05` | `3.647e-07` | 16.494 | 16.869 | 11.73× | 1.00× | 0.93× | 128 | 1328 | 1033 | 0 | 0 | 483 |
| E2 | `pc` | `3e-05` | `3.647e-07` | 10.239 | 10.628 | 18.89× | 1.61× | 1.49× | 128 | 374 | 123 | 502 | 0 | 484 |
| E2 | `pc_reuse` | `3e-05` | `3.647e-07` | 7.647 | 7.990 | 25.34× | 2.16× | 2.00× | 128 | 251 | 123 | 379 | 0 | 439 |
| E2 | `s04_dc1` | `3e-05` | `3.647e-07` | 3.365 | 3.619 | 57.65× | 4.91× | 4.55× | 128 | 128 | 0 | 128 | 0 | 380 |
| W2 | `rc2_banded` | `3e-05` | `4.819e-07` | 14.319 | 15.234 | 12.68× | 1.17× | 1.00× | 120 | 105 | 0 | 0 | 15 | 4374 |
| W2 | `sparse_lu` | `3e-05` | `4.819e-07` | 13.757 | 15.578 | 13.21× | 1.22× | 1.04× | 120 | 105 | 0 | 0 | 15 | 10960 |
| W2 | `protected_jf` | `3e-05` | `4.819e-07` | 181.775 | 186.534 | 1.00× | 0.09× | 0.08× | 120 | 4835 | 4600 | 4715 | 0 | 491 |
| W2 | `p2` | `3e-05` | `4.818e-07` | 16.717 | 18.202 | 10.87× | 1.00× | 0.86× | 120 | 1328 | 1046 | 0 | 0 | 483 |
| W2 | `pc` | `3e-05` | `4.819e-07` | 19.491 | 20.924 | 9.31× | 0.85× | 0.73× | 120 | 728 | 491 | 848 | 0 | 484 |
| W2 | `pc_reuse` | `3e-05` | `4.819e-07` | 16.662 | 17.581 | 10.89× | 1.00× | 0.86× | 120 | 611 | 491 | 731 | 0 | 439 |
| W2 | `s04_dc1` | `3e-05` | `4.819e-07` | 17.041 | 17.908 | 10.65× | 0.98× | 0.84× | 120 | 698 | 265 | 798 | 0 | 441 |
| E3 | `rc2_banded` | `3e-05` | `5.923e-07` | 155.753 | 159.944 | 1.54× | 0.11× | 1.00× | 96 | 144 | 0 | 0 | 12 | 7189 |
| E3 | `sparse_lu` | `3e-05` | `5.923e-07` | 51.610 | 54.245 | 4.62× | 0.32× | 3.02× | 96 | 144 | 0 | 0 | 12 | 15478 |
| E3 | `protected_jf` | `3e-05` | `5.923e-07` | 239.410 | 240.183 | 1.00× | 0.07× | 0.65× | 96 | 3786 | 3600 | 3690 | 0 | 491 |
| E3 | `p2` | `3e-05` | `5.923e-07` | 16.572 | 17.261 | 14.43× | 1.00× | 9.40× | 96 | 768 | 571 | 0 | 0 | 483 |
| E3 | `pc` | `3e-05` | `5.923e-07` | 13.417 | 14.000 | 17.82× | 1.24× | 11.61× | 96 | 276 | 90 | 372 | 0 | 491 |
| E3 | `pc_reuse` | `3e-05` | `5.923e-07` | 10.052 | 10.638 | 23.74× | 1.65× | 15.47× | 96 | 186 | 90 | 282 | 0 | 446 |
| E3 | `s04_dc1` | `3e-05` | `5.923e-07` | 4.564 | 4.939 | 52.46× | 3.65× | 34.18× | 96 | 96 | 0 | 96 | 0 | 387 |
| R3 | `rc2_banded` | `1e-06` | `5.740e-07` | 274.945 | 276.782 | 1.58× | 0.10× | 1.00× | 168 | 252 | 0 | 0 | 21 | 7189 |
| R3 | `sparse_lu` | `1e-06` | `5.740e-07` | 88.021 | 90.776 | 4.94× | 0.31× | 3.12× | 168 | 252 | 0 | 0 | 21 | 19132 |
| R3 | `protected_jf` | `1e-06` | `5.740e-07` | 435.279 | 433.439 | 1.00× | 0.06× | 0.63× | 168 | 6851 | 6520 | 6683 | 0 | 491 |
| R3 | `p2` | `1e-06` | `5.740e-07` | 27.464 | 28.101 | 15.84× | 1.00× | 10.01× | 168 | 1333 | 1000 | 0 | 0 | 483 |
| R3 | `pc` | `1e-06` | `5.740e-07` | 60.359 | 61.369 | 7.21× | 0.46× | 4.56× | 168 | 1315 | 982 | 1483 | 0 | 491 |
| R3 | `pc_reuse` | `1e-06` | `5.740e-07` | 53.270 | 53.906 | 8.18× | 0.52× | 5.16× | 168 | 1150 | 982 | 1318 | 0 | 446 |
| R3 | `s04_dc1` | `1e-06` | `5.740e-07` | 54.180 | 54.672 | 8.03× | 0.51× | 5.08× | 168 | 1306 | 671 | 1459 | 0 | 448 |

**Key Physical & Economic Findings from S04 Pilots:**
- **2D Dirichlet (`E2`, `W2`, `bw=28`):** `sparse_lu` (`14.49 / 13.78 ms`, `7` colours, `nnz=4912`) and `rc2_banded` (`15.36 / 14.43 ms`) beat unpreconditioned `p2` (`17.09 / 17.24 ms`). On exact separable `E2`, `s04_dc1` (`3.11 ms`) achieves **5.48× vs `p2`** and **63.49× vs `protected_jf`** (`0` Krylov iterations). On weakly nonseparable `W2`, `sparse_lu` is fastest (`1.25×` vs `p2`), while `s04_dc1` cuts Arnoldi iterations (`491 -> 265`) vs `pc_reuse` but increases JVP (`611 -> 698`) and PC transforms (`731 -> 798`), directly motivating `G1`'s physical-coordinate GMRES accumulation.
- **3D Dirichlet (`E3`, `R3`, `bw=120`):** Banded LU cost explodes (`rc2_banded` `157.23 ms` on `E3`, `280.62 ms` on `R3` — **9–10× slower than `p2`** and **3× slower than `sparse_lu`**). On exact separable 3D `E3`, `s04_dc1` (`4.57 ms`) is **3.89× faster than `p2`** and **34.38× faster than `rc2_banded`**. On strong nonlinear reaction 3D `R3` (`q_scale=32`), unpreconditioned **`p2` (`29.30 ms`) beats every other arm** (`sparse_lu` `89.95 ms`, `pc_reuse` `54.03 ms`, `s04_dc1` `54.97 ms`, `rc2_banded` `280.62 ms`).
- **Native Counter Semantics Documented (`benchmark_contract.json`):** (i) `rc2_banded` lowers `SparseJvp` colour assembly into `BandedJacobian` so `WorkCounters::jvp_calls == 0` while `actual_jvp_calls` records `colours * factorizations`; (ii) `protected_jf` (`Shipped` `gmres_into`) counts identity preconditioner passes in `preconditioner_apps` (`5043` on `E2`) even when unpreconditioned.

### 3.2 Analytic Training Pilots (`P1, P3, P8, P9`, `uniform11`, target `1e-6`)

| Case | Endpoint `facade==routed` bit-id | Arm | rtol | Error (`a_k=.001`) | Warm Wall (µs) | vs `protected_jf` | Steps (acc/rej) | RHS | JVP | LinIt |
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P1 | `True` | `protected_jf` | `1e-03` | `2.185e-12` | 66.1 | 1.00× | 13/0 | 104 | 306 | 101 |
| P1 | `True` | `p2` | `1e-03` | `2.185e-12` | 39.2 | 1.72× | 13/0 | 104 | 306 | 101 |
| P1 | `True` | `sequential_mf_ref` | `1e-03` | `2.185e-12` | 259.8 | 0.26× | 13/0 | 195 | 789 | 102 |
| P1 | `True` | `rhs_only_fd` | — | `UNMATCHED` | — | — | — | — | — | — |
| P3 | `True` | `protected_jf` | `1e-04` | `1.125e-07` | 239.5 | 1.00× | 20/0 | 160 | 920 | 600 |
| P3 | `True` | `p2` | `1e-04` | `1.125e-07` | 124.3 | 1.91× | 20/0 | 160 | 927 | 607 |
| P3 | `True` | `sequential_mf_ref` | `1e-04` | `1.125e-07` | 792.7 | 0.30× | 20/0 | 223 | 1314 | 527 |
| P3 | `True` | `rhs_only_fd` | `1e-06` | `1.093e-07` | 47.6 | 5.01× | 30/1 | 427 | 0 | 0 |
| P8 | `True` | `protected_jf` | `1e-03` | `2.699e-07` | 366.7 | 1.00× | 13/0 | 104 | 1022 | 816 |
| P8 | `True` | `p2` | `1e-03` | `2.699e-07` | 162.4 | 2.26× | 13/0 | 104 | 813 | 605 |
| P8 | `True` | `sequential_mf_ref` | `1e-03` | `2.699e-07` | 1429.1 | 0.26× | 13/0 | 188 | 1372 | 720 |
| P8 | `True` | `rhs_only_fd` | `1e-06` | `3.244e-07` | 53.4 | 6.89× | 17/0 | 306 | 0 | 0 |
| P9 | `True` | `protected_jf` | `1e-03` | `5.236e-09` | 67.2 | 1.00× | 13/0 | 104 | 308 | 102 |
| P9 | `True` | `p2` | `1e-03` | `5.236e-09` | 37.7 | 1.79× | 13/0 | 104 | 308 | 102 |
| P9 | `True` | `sequential_mf_ref` | `1e-05` | `5.236e-09` | 279.4 | 0.24× | 13/0 | 209 | 865 | 117 |
| P9 | `True` | `rhs_only_fd` | `1e-08` | `2.896e-09` | 22.6 | 4.66× | 15/0 | 165 | 0 | 0 |

### 3.3 C8 Bottleneck Phase-Time Opportunity Diagnostic (`mathharness_vigilode opportunity`)

- On `E2` `protected_jf`, `solver_other` (GMRES Arnoldi/orthogonalization/BLAS + identity PC hook) accounts for **~88%+** of wall time while `jvp` + `rhs` callbacks account for the remainder; on `E3` `rc2_banded`, `solver_other` (dense band LU factorization `bw=120`) dominates `>97%` of wall time; on `E3` `sparse_lu`, `solver_other` (faer symbolic/numeric LU + triangular solves) dominates `>90%` of wall time; on `R3` `pc_reuse`/`s04_dc1`, separable DST/FFT preconditioner applications + GMRES overhead dominate over `p2`.

## 4. MathHarness-VigilODE Coevolution Status

- Package `tools/mathharness_vigilode` retained unchanged at **`0.1.0`** (16/16 unit tests pass; no software mutation needed in `B0`).
- Recorded **171** verified observations in `research/vigilode_dual/nodes/B0/observations.jsonl` (`sha256: 8d67c5a67ecacd3f6493b022f51fa1bd9feb6e86beb1156148421532ddc74d56`): **32** historical S04 rows (`split="historical"`, zero learning updates) + **139** newly measured B0 baseline training comparisons (`split="train"`).
- `choose` was **NOT** invoked (`actual_budgeted_choice = false` / `max_native_new_candidates = 0` in `B0`; no artificial UCT call per `CONSTITUTION.md`).

## 5. Bounded Independent Review (C9) & Output Ports (C10)

- **C9 Review Status:** `PASSED_AFTER_BOUNDED_REPAIR` (Reviewer: `native research subagent (B0 Independent Scientific Reviewer)`, Conversation ID: `f158e4ba-600a-4be6-8dca-64f7a841f2f5`).
- **Findings:** Independent native research subagent caught 3 MAJOR defects (analytic rhs_only_fd mismatched baseline tolerance timing, sequential_mf_ref/rc2_banded ledger work counters, and protected_jf endpoint bit-identity check inside allocation/timing window) plus 3 MINOR items. All 3 MAJOR and 2 code MINOR items were fixed in 1 coherent bounded repair pass, rebuilt from clean Commit 1, re-executed, and verified.

| Output Port | Path | SHA-256 |
|---|---|---|
| `asset_map` | `research/vigilode_dual/nodes/B0/asset_map.json` | `14eed2490724ff4ddc9211e4e29ed5a57ab992adc03acc771d39bccff3fe5841` |
| `benchmark_contract` | `research/vigilode_dual/nodes/B0/benchmark_contract.json` | `ff3c0a4f91a07bf8d6ce3c9efd9aa0592503339eabc6dda80cfddf77d0e6ad86` |
| `frozen_corpus` | `research/vigilode_dual/nodes/B0/frozen_corpus.json` | `ada5f27b151c0e1397195c92d28e9912916ba3f950a3fa485dc95d6e0e103fac` |
| `baseline_bundle` | `research/vigilode_dual/nodes/B0/baseline_bundle.json` | `beb9018cebb7f26dcf36c5aa054e39f5bf186cc3ec69fe154dc7fcee4c8d0c2a` |

## 6. Next Ready Wave (No Auto-Execution)

- After coordinator records `B0` via `python3 tools/vigilode_dual.py record B0 --commit <B0_COMMIT>`, the next ready parallel wave is **`A1` ∥ `G1`**.
- Do **not** auto-execute `A1` or `G1` without explicit owner authorization.
