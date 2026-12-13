# VIGILODE-RC-MASS-COST Pre-Registered Development Contract (2026-12-13 KST)

## 1. Authoritative Identities & Governance
- Repository: `cosmosapjw-quantum/vigilode`
- Work branch: `research/vigilode-rc-mass-cost-20261213`
- Base (`rc_extent`): `bcc65791b599f34635eb5f2356292f3ae06c9e79` (tree `0086010b887c438e40da470f10fe33fe6f823b9e`, crates tree `069baddad1541873436ab8c79224646b25904b79`)
- Parent (`safe_mass`): `da25e5cd1074b33acbf15836cc41cfa9618d7412`
- Guard denominator (`rc_rows`): `928f9952aba9da27ef0e41bc6ecc7fecc5fb10a8`
- Release posture: Official `0.3.0-exp.2` remains **HOLD**. No default route promotion, Candidate B remains strictly opt-in, no Epoch change or repin, no `G-E3-6` / `G0` / `wave07`, no `band_as_dense` or `r=1` MOL scope, no official tag/release.
- OQ-6: No holdout or confirmatory content created, checked out, or opened. `crates/rodas5p-core/tests/laguerre_adjoint_holdout.rs` (`5acf70125bd130c384044e292dd8636c63d1aa0c`) verified by `git ls-tree HEAD` metadata only.
- Environment: Rust `1.94.1`, `--locked --offline`, `CARGO_BUILD_JOBS=4`, `RUST_TEST_THREADS=1`, single solver thread (`OPENBLAS/MKL/OMP/RAYON=1`), `timeout 600` per Cargo build/suite, `timeout 150` per probe binary, external `CARGO_TARGET_DIR` only.

## 2. R1–R10 / C1–C10 One-to-One Unit Map
- **R1 / C1 (Preregistration)**: Freeze baseline receipts, OQ-6 sparse worktree, `CONTRACT.md`, selection rule, and rejection criteria.
- **R2 / C2 (First Experiment — 9-Stage WF Breakdown)**: In a separate instrumented build (never reused for C8 timing), measure call count, logical/touched bytes, and elapsed time on diagonal `M` for `n in {64, 65, 180}` full WF solves (`t in [0, 0.25]`, `rtol=1e-6, atol=1e-8`, `WFilteredEnforce`) across all 9 disjoint stages:
  1. `assembly`
  2. `nonfinite_check`
  3. `w_copy`
  4. `row_span_and_norm`
  5. `pivot_lu`
  6. `triangular_solve`
  7. `residual` (also decomposing `residual_eta` vs `residual_cancel`)
  8. `stage_rhs_check`
  9. `dense_wf`
  Prove quantitatively why direct 8-solve micro-benchmarks are not full-run call counts (`f_sol = 126 != 112` at `n=64, 65`; `f_sol = 187 != 168` at `n=180`).
- **R3 / C3 (Independent Rational / High-Precision Oracle)**: Pure Python `fractions.Fraction` + 80-digit `decimal.Decimal` oracle (`oracle.py` -> `ORACLE.json`) + Rust probe (`oracle_probe.rs`) validating all 8 families:
  - `ORC-1`: `r = 51 / 52` Schur threshold & 0-state column invariance (`r in {0, 51, 52, 100}`, `n in {3, 64, 65, 180}`, `end/off/wf`, both APIs)
  - `ORC-2`: Non-identity pivot permutations (`perm[k] != k`, exact `Fraction` inverse & defect `orig_row` attribution)
  - `ORC-3`: Signed zero (`±0`) in `M`, `J`, `W`, `b`, and `RowScalePlan`
  - `ORC-4`: Changing row support across refactors on the same `MassDenseLuClient` (`n in {4, 64, 65, 180}`)
  - `ORC-5`: Extreme exponents (overflow `> 2^1023`, subnormal `< 2^-969`, `> 100`-bit row spread, and 1-ULP straddling across the IEEE-754 normal fast-path vs `frexp_pos` boundary)
  - `ORC-6`: Multiple singleton algebraic rows (`n - 2` rows at `n in {6, 64, 65, 180}`), confirming `O(n)` single `x_max` scan and rejection on any single bad row
  - `ORC-7`: Singleton exception non-misfire on coupled algebraic rows, off-diagonal permuted singleton rows, and differential singleton rows
  - `ORC-8`: `RowScaledMassWorkspace` hint cache transitions in both directions (`None -> Some([]) -> None` AND `Some([]) -> None -> Some([])`)
- **R4–R5 / C4 (Single-Site Optimization Rule)**:
  - Prior hypothesis `H0`: fuse original-`W` generation, finiteness, exact row span `[lo, hi)`, and `w_row_norm` in `factor`.
  - Pre-registered deterministic selection rule: among the 9 measured `SafeDefault - LegacyGuard` excess stages from C2, optimize **ONLY ONE** single stage — whichever has the highest median share of `SafeDefault` excess across `n in {64, 65, 180}` (`H1`: `residual` in `solve_in_place` vs `H0`: `w_copy + row_span_and_norm` in `factor`).
  - Zero weakening of non-finite, diagonal cancellation, full row norm, cancellation, risky arithmetic, or factor-invalidation checks; zero regression to global mixed denominators; row support rebuilt in original row order on every refactor.
- **R6 / C5–C6 (Controlled Ablation & Full Accuracy Replay)**:
  - Preserve the non-selected hypothesis (`H0` `fused_w` if `H1` wins) as an isolated single-site ablation (`fused_w.patch.gz` + `raw/ablation-fused-w.json`) without combining two sites in `final`.
  - Do not repeat completed historical full campaigns; verify `final` (both `measurement` and `dev` profiles, byte-identical!) against frozen references across:
    - 255-condition matrix (`765` rows + frozen `guard` `255` = `1020` rows)
    - `ADV-01..12` (`201` rows + frozen `guard` `48` = `249` rows)
    - 48-condition masked-residual suite + direct LU + cache (`108` rows: A `0` wrong / `48` stopped, B `48/48` accurate `<= 1e-12` incl. passive entries & 129 dense samples)
    - Producer 108 rows (`ADV-03-{1023,1022,0}`, 6-way partitioned in `dev` within `150 s/binary`)
    - 180-dim Dirichlet boundary (`2` rows: both modes reach `0.5` in `9` attempts, bit-identical `t/y`/dense 129/counters)
    - New `oracle_probe` suite (all 8 families, both APIs full `t/y`, dense 129, completion time & counters)
    - C7 Cargo regressions (`24`-dim `singular_mol_rd_dae`, `180`-dim witness, `mass_range_regression`, `mass_fast_contracts`, `mass_residual_extent`, `mass_safe_regression`, `mass_cost_contracts`, `default_path_golden`, `mass_dense_alloc_contracts` + `faer_factor_bits`, `mass_banded_sparse_client_contracts`, `mass_scaling` & `mass_dense` lib tests, `epoch_v3_source_baseline_contracts` AST test, `pins.py`, `cargo fmt --check`, library `clippy` with 0 warnings in touched files).
- **R8 / C8 (Four-Build Williams Timing Panel)**:
  - Un-instrumented `--profile measurement` builds of `guard` (`928f9952a`), `safe_mass` (`da25e5cd1`), `rc_extent` (`bcc65791b`), and `final` (`4` builds).
  - Cyclic sizes `[64, 65, 180]`, 4-period Williams 12 blocks (`432` runs = `12 x 3 x 4 x 3`), 3 reps per cell, single logical CPU via `os.sched_setaffinity`.
  - Report median across 12 blocks of the paired ratios of 3-rep cell medians (`final/guard`, `final/safe_mass`, `final/rc_extent`).
  - Reference `rc_extent / guard`: `2.581, 1.492, 1.388`. Cost target: **`< 1.20` at ALL three dimensions (`n = 64, 65, 180`)**.
  - Separate direct/observed steady allocations (`0 req / 0 B` mandatory!) from full setup allocations.
- **R7, R9, R10 / C9, C10 (Verifier, Negative Controls, Review, Preservation & Rejection Rules)**:
  - Reject candidate and preserve minimal counterexample on ANY false success, normal trajectory/counter drift, check weakening, stale-factor reuse, or steady allocation regression.
  - Report cost target miss honestly (`speed_target = false`, `RESEARCH_ONLY_COST_TARGET_MISSED`, official `0.3.0-exp.2` **HOLD**); never spin a miss as approval.
  - Strengthened `verify.py` with `>= 10` self-failing negative controls, selected-path archive & git-less offline restore verification, normal research-branch push, remote blob SHA verification, and external `PUBLISHED_CLOSEOUT.json`.
