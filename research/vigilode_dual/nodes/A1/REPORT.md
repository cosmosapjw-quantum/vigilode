# VIGILODE-DUAL-v1.0 Node A1 Report: Mechanism-Aware Structural Features & Falsifiable Cost Models

- **Node:** `A1` (Track A: Structural Routing)
- **Outcome:** `COMPLETED_POSITIVE_SCOPED` (training-only mechanism-aware structural features and interval cost-abstention routing; **zero holdout cases executed**; **zero production default changes**; explicit Jacobian assembly on Track A is **never** counted toward G0, and original 2026-08-11 G0 remains `NOT_REQUALIFIED`).
- **Consumed Predecessor (`B0`):** `8d545385c2b9692f5c2547480edc2d8dc862d4a4`
- **Source Implementation Commit (`A1_SRC`):** `8af62796c95be28a7d2232dbaf1beec7047d195b`
- **Measurement Binary SHA-256:** `eca72ff043fa6b1006bfe3c4761591d981c885a1880bc880451f36d89d537ded` (`rustc 1.94.1`, profile `measurement`, `AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)`)
- **MathHarness Budgeted Search (`R8`):** `9` unique mutated recipes (`<= 12` limit), `legal_count = 10`, `actual_budgeted_choice = True` (`budget = 2`), selected `a1_cand1_symbolic` (`02c0da6ec461`) and `a1_cand2_separator` (`d11bda822a7b`).

## 1. Scientific Scope, Feature Separation & Symbolic Verification (R1–R6, C1–C3, C6)

- **Decision Problem (`R1`–`R3`):** Select from `{rc2_banded, sparse_lu, p2, pc_reuse, s04_dc1, separable_direct, abstain}` under explicit permissions (`M=I`, `SparsityPattern + JVP`, declared `SeparablePreconditioner`, `endpoint_only`, scalar `atol`). Structural proxies (`separator_width`, `banded_lu_work_proxy`, `cpr_colours`) are strictly separated from actual `faer` symbolic fill (`SparseSymbolicReport`) and runtime shift-dependent separability (`OneReusableStage` probe: 1 RHS, 1 PC apply, 1 JVP -> `probe_rho_sep`).
- **Wolfram Symbolic Checks (`raw/wolfram_a1_checks.json`):** Interval-dominance abstention rule `U_a + C_probe < (1 - m) L_base` proven sound (`interval_abstention_sound = True`); exact K=1 defect scaling `z(h) = (dV*gamma*h)/(1 + gamma*h*lmin)` has strictly positive derivative `(dV*gamma)/(1 + gamma*h*lmin)^2` (`dz_dh_K1_strictly_positive = True`); exact separability probe vanishes identically (`separability_probe_identity_zero = True`); on `R3` (`K=1, q=32`), mid-step `h=0.005` yields counterexample defect `rho_sep = 0.267018`.
- **Native Seams & C6 Legality Tests:** Added read-only `SparseSymbolicReport` (`dimension`, `nnz_a`, `requested_path`, `selected_supernodal`, `numeric_scratch_bytes`, `solve_scratch_bytes`, `factor_nnz`) in `crates/rodas5p-core/src/sparse_direct.rs`, `SparseLuStageClient::symbolic_report()` in `crates/rodas5p-integrators/src/stage_clients/sparse_lu.rs`, `SparsityPattern::lower_bandwidth()`/`upper_bandwidth()` in `crates/vigilode/src/coloring.rs`, and opt-in `crates/vigilode/src/routing_a1.rs`. Focused tests pass: `a1_feature_and_legality_contracts` (`7/7`), `uc_sparse_route_contracts` (`7/7`), `unified_frontend_contracts` (`31/31`), `uc_sparse_lu_path_contracts` (`5/5`).
- **Independent Physical References (`C7`):** All 18 non-holdout training models (`8` S04 Dirichlet, `4` S03 Dirichlet, `2` Periodic 2D, `4` Sphere `16x32`/`32x64`) verified against Python oriented-face incidence `A = -M^-1 B^T G B - rho I` with backward-scaled RHS/JVP discrepancy `<= 1e-14` and independent `expm_multiply`/`DOP853`/`Radau` disagreement `proxy_a001 <= 1.71e-11 << 1e-8`.

## 2. Training Work-Precision & Regret Results (`18` Cases, Target `1e-6`, Warm 5-Block Medians) (C4, C5, C7, C8)

All timings include full feature extraction, probe, symbolic setup (when run), routing, solve, and output cost on pinned CPU core 0 (`RAYON_NUM_THREADS=1`). The `cand2 vs rc2` column reports the **median of 5 paired block ratios** (`min–max` spread recorded in `training_costs.json` per `VALIDATION.md #4`; note 5-block small-sample dispersion on short `<10 ms` runs can cause the paired median to differ from the ratio of unpaired medians). Per `VALIDATION.md #3`, each matched arm uses its timing-blind matched `rtol`; this is a conditional work-precision evaluation, not a turnkey tolerance selector.

| Case | Group | n | bw | sep_w | Oracle Fixed (ms) | `rc2_banded` (ms) | `sparse_lu` (ms) | `p2` (ms) | `simple` (arm / ms) | `cand1_sym` (arm / ms / feat µs) | `cand2_sep` (arm / ms / feat µs) | `cand2` vs `rc2` | `cand2` Regret |
|---|---|---:|---:|---:|---|---:|---:|---:|---|---|---|---:|---:|
| E2 | dirichlet_2d | 1008 | 28 | 28 | `s04_dc1` (6.00) | 23.27 | 21.62 | 23.20 | `s04_dc1` / 6.19 | `s04_dc1` / 7.09 / 1122 | `s04_dc1` / 6.22 / 295 | 3.79× | 1.04× |
| E3 | dirichlet_3d | 1680 | 120 | 120 | `s04_dc1` (4.67) | 175.34 | 55.99 | 17.83 | `s04_dc1` / 4.96 | `s04_dc1` / 6.66 / 1954 | `s04_dc1` / 4.98 / 325 | 35.55× | 1.07× |
| W2 | dirichlet_2d | 1008 | 28 | 28 | `sparse_lu` (22.78) | 23.57 | 22.78 | 25.46 | `sparse_lu` / 21.92 | `rc2_banded` / 24.37 / 1169 | `rc2_banded` / 23.79 / 324 | 0.99× | 1.04× |
| W3 | dirichlet_3d | 1680 | 120 | 120 | `p2` (18.11) | 174.61 | 57.64 | 18.11 | `p2` / 18.23 | `pc_reuse` / 24.75 / 2014 | `pc_reuse` / 22.93 / 345 | 7.56× | 1.27× |
| N2 | dirichlet_2d | 1008 | 28 | 28 | `sparse_lu` (14.78) | 15.67 | 14.78 | 22.56 | `sparse_lu` / 20.29 | `rc2_banded` / 16.13 / 1016 | `rc2_banded` / 15.24 / 208 | 1.01× | 1.03× |
| N3 | dirichlet_3d | 1680 | 120 | 120 | `p2` (18.04) | 179.87 | 56.52 | 18.04 | `p2` / 18.29 | `pc_reuse` / 23.82 / 2021 | `pc_reuse` / 22.50 / 366 | 7.76× | 1.25× |
| X2 | dirichlet_2d | 1008 | 28 | 28 | `sparse_lu` (22.41) | 22.56 | 22.41 | 24.90 | `sparse_lu` / 22.18 | `rc2_banded` / 24.65 / 1128 | `rc2_banded` / 23.51 / 309 | 0.96× | 1.05× |
| R3 | dirichlet_3d | 1680 | 120 | 120 | `p2` (27.81) | 312.85 | 91.47 | 27.81 | `p2` / 28.23 | `pc_reuse` / 56.13 / 1944 | `pc_reuse` / 54.37 / 333 | 5.70× | 1.95× |
| S03_A2 | dirichlet_2d | 1008 | 28 | 28 | `sparse_lu` (15.42) | 19.52 | 15.42 | 21.40 | `sparse_lu` / 19.88 | `rc2_banded` / 21.28 / 818 | `rc2_banded` / 16.75 / 192 | 1.00× | 1.09× |
| S03_A4 | dirichlet_2d | 1008 | 28 | 28 | `sparse_lu` (15.10) | 15.84 | 15.10 | 19.24 | `sparse_lu` / 15.09 | `rc2_banded` / 16.61 / 755 | `rc2_banded` / 15.95 / 195 | 1.00× | 1.06× |
| S03_C1 | dirichlet_2d | 1008 | 28 | 28 | `sparse_lu` (19.92) | 21.26 | 19.92 | 20.88 | `sparse_lu` / 20.20 | `rc2_banded` / 22.16 / 758 | `rc2_banded` / 21.47 / 181 | 0.99× | 1.08× |
| S03_D1 | dirichlet_3d_thin | 1536 | 384 | 32 | `sparse_lu` (26.51) | 1265.85 | 26.51 | 38.03 | `sparse_lu` / 26.27 | `sparse_lu` / 27.04 / 1401 | `sparse_lu` / 26.50 / 303 | 42.79× | 1.00× |
| PER_E2 | periodic_2d | 768 | 744 | 48 | `s04_dc1` (1.42) | 140.19 | 12.78 | 4.03 | `s04_dc1` / 1.53 | `s04_dc1` / 2.02 / 605 | `s04_dc1` / 1.54 / 116 | 91.27× | 1.08× |
| PER_W2 | periodic_2d | 768 | 744 | 48 | `s04_dc1` (13.17) | 204.47 | 17.56 | 15.08 | `sparse_lu` / 17.38 | `sparse_lu` / 18.22 / 632 | `sparse_lu` / 17.37 / 142 | 11.44× | 1.32× |
| SPH_16x32_E | sphere | 512 | 32 | 32 | `s04_dc1` (0.77) | 5.13 | 4.30 | `UNMATCHED` | `s04_dc1` / 0.85 | `s04_dc1` / 1.15 / 383 | `s04_dc1` / 0.86 / 89 | 5.96× | 1.11× |
| SPH_16x32_V | sphere | 512 | 32 | 32 | `sparse_lu` (4.68) | 5.89 | 4.68 | 7.80 | `sparse_lu` / 4.76 | `rc2_banded` / 6.03 / 392 | `rc2_banded` / 5.82 / 94 | 1.01× | 1.24× |
| SPH_32x64_E | sphere | 2048 | 64 | 64 | `s04_dc1` (3.21) | 61.87 | 21.69 | `UNMATCHED` | `s04_dc1` / 3.48 | `s04_dc1` / 4.59 / 1304 | `s04_dc1` / 3.51 / 314 | 17.71× | 1.09× |
| SPH_32x64_V | sphere | 2048 | 64 | 64 | `sparse_lu` (25.06) | 77.05 | 25.06 | 154.28 | `p2` / 155.32 | `pc_reuse` / 31.53 / 1321 | `pc_reuse` / 32.69 / 342 | 2.52× | 1.30× |

### Aggregate Policy Comparison (`18` Training Cases, Warm & Cold Regimes)

| Policy | Warm Geomean vs `rc2_banded` | Warm Median vs `rc2_banded` | Min / Max vs `rc2_banded` | Cold Geomean vs `rc2_banded` (`9` cases) | Geomean Regret vs Oracle | Worst-Case Regret (Case) | Feature Overhead Min / Med / Max (µs) |
|---|---:|---:|---|---:|---:|---|---|
| `simple_structural` | 4.46× | 4.92× | 0.50× / 91.61× | 8.73× | 1.18× | 6.20× (`SPH_32x64_V`) | 76 / 222 / 298 |
| `a1_cand1_symbolic` | 4.03× | 3.85× | 0.92× / 69.13× | 8.54× | 1.29× | 2.02× (`R3`) | 383 / 1125 / 2021 |
| `a1_cand2_separator` | 4.47× | 4.75× | 0.96× / 91.27× | 9.67× | 1.15× | 1.95× (`R3`) | 89 / 299 / 366 |

### Separate Best-Under-Ceiling & `UNMATCHED` Arm Disclosures (`VALIDATION.md #3/#5`)

Arms that succeeded below target `1e-6` but fell outside the `1.25×` matched-error band relative to the `sparse_lu` anchor are preserved below without relaxing the gate or claiming a matched ratio (also recorded as `UNMATCHED` in `observations.jsonl`):

| Case | Arm | Status | Best-Under-Ceiling rtol | Error (`a_k=.001`) | Calib Wall (ms) | Accepted/Rejected | LinIt / JVP | Anchor `sparse_lu` Error / Wall (ms) |
|---|---|---|---:|---:|---:|---|---:|---|
| SPH_16x32_E | `p2` | `UNMATCHED` | `3e-07` | `4.513e-11` | 3.00 | 9/0 | 255 / 395 | `2.620e-12` / 4.30 |
| SPH_32x64_E | `p2` | `UNMATCHED` | `3e-07` | `8.698e-11` | 45.49 | 9/0 | 938 / 1111 | `3.680e-11` / 21.69 |

## 3. Key Scientific Mechanisms, Failures & Uncertainties (R6, C8, C9)

1. **Cost-Interval Abstention Prevents `simple_structural` Sphere Catastrophe:** On `SPH_32x64_V` (`n=2048, K=2, q=1, sep_w=64 > 48`), `simple_structural` switches to `p2`, which takes `10` accepted / **`0` rejected steps** but requires **`2653` unpreconditioned GMRES iterations** (`2904` JVPs) due to polar mesh stiffness and runs in **155.32 ms** (**6.20×** regret vs oracle `sparse_lu` `25.06 ms`). Both `a1_cand1_symbolic` (`pc_reuse`, `31.53 ms`) and `a1_cand2_separator` (`pc_reuse`, `32.69 ms`, `616` preconditioned linear iters) achieve **5.07×** paired speedup over `simple_structural` and **2.52×** over `rc2_banded`.
2. **Thin-3D & Periodic Structural Gains:** On `S03_D1` (`[48,8,4]`, `bw=384, sep_w=32`), `a1_cand2_separator` picks `sparse_lu` (**26.50 ms** vs `rc2_banded` **1265.85 ms**, **42.79×** paired median). On periodic wrap (`PER_E2`, `PER_W2`), where `rc2_banded` has `is_banded=false` and falls back to `MatrixFree Shipped`, `a1_cand2_separator` achieves **91.27×** (`s04_dc1`, `1.54 ms`) and **11.44×** (`sparse_lu`, `17.37 ms`).
3. **Un-Reused Symbolic LU Extraction Overhead (`cand1` vs `cand2`):** `a1_cand1_symbolic` and `a1_cand2_separator` make the exact same arm decisions on all 18 training cases, but `a1_cand1_symbolic` pays **383–2021 µs** (median `1125 µs`) vs **89–366 µs** (median `299 µs`, **3.77×** overhead) because `SparseLuStageClient` does not yet pass its symbolic factorization from extraction into the solve. This directly guides `A2` (`symbolic_reuse: true`).
4. **Real Failure / Uncertainty — Mode-Masked Strong Reaction (`R3`):** On `R3` (`K=1, q=32`), `dual_a1_routing.rs` probes at `h_rep = 0.05 * T = 0.005` (the same `h=0.005` as Wolfram's low-frequency modal bound `0.2670`), yet measures `probe_rho_sep = 2.0408e-02` (~13× smaller) because initial `b_0 = h*gamma*f(y_0)` is dominated by high-frequency modes (`lambda_k >> l_min`), masking the low-frequency `l_min` modal defect that dominates later smooth steps. Consequently `a1_cand2_separator` selects `pc_reuse` (`54.37 ms`, **5.70×** faster than `rc2_banded`, but **1.95×** slower than oracle `p2` `27.81 ms`).
5. **MathHarness Ledger & Holdout Hygiene:** `396` replay-verified training rows recorded in `observations.jsonl` (`status_counts = {'MATCHED': 384, 'UNMATCHED': 12}`, `splits = ['train']`, `0` holdout rows; `A-H1..A-H8` completely untouched).

## 4. Independent Scientific Review (`C9`)

- **Reviewer:** `native research subagent (881cbef1-3ee4-4a7f-afc8-f7fe01fd1a13)` (`FAIL_NEEDS_REPAIR_THEN_REPAIRED_SINGLE_PASS` -> repaired in 1 bounded pass)
- **Summary:** Independent C9 audit verified zero A_holdout (A-H1..A-H8) contamination, strict decision-time causality, honest full-overhead timing windows, and zero changes to protected/default solvers or SSOT files, and identified 3 MAJOR + 6 MINOR repairable defects (routing_a1.rs zero-RHS/illegal-baseline legality edge cases, prose/schema factual mismatches on SPH_32x64_V/R3/symbol names, and omitted p2 UNMATCHED work/best-under-ceiling disclosures on SPH_*_E). All 3 MAJOR and 6 MINOR findings were fixed in a single coherent bounded repair pass, verified by 7/7 focused + 43/43 regression tests and zero-warning clippy on all A1 Rust files, rebuilt in measurement profile, and re-measured on pinned core 0 with full 396-row replay-verified observations.jsonl.

## 5. Handoff to `A2`

- Carry forward **`a1_cand2_separator`** as the low-overhead structural+probe+abstention candidate, and target native symbolic LU reuse (`SparseLuStageClient` `symbolic_reuse: true`) and smooth-mode / multi-shift awareness for strong-reaction regimes in `A2`.
