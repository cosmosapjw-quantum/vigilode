# Wave02 C9 — Independent Read-Only Adversarial Audit & Single Surgical Fix Pass

- **Independent Auditor**: `Wave02 Independent Adversarial Auditor` (read-only `research` subagent, conversation `8f136eac-fe00-4d3a-9e08-d0d1e1c96aa5`)
- **Audited `EXEC_SHA`**: `3e283493bf559ff49f73c6630c49e267d85f2a23`
- **Initial Audit Verdict**: `BLOCKED` (0 `BLOCKER`, 1 `MAJOR`, 5 `MINOR`, 3 `INFO`)
- **Post-Fix Disposition**: **`RESOLVED_FOR_C10`** (single surgical fix pass completed + regression test + bit-for-bit parity verified against `EXEC_SHA` C8 receipts)

## Findings & Single Surgical Fix Pass Resolution
1. **`C9-W2-MAJOR-01` (FIXED)**: `div_up_inl` / `div_down_inl` (`evo_wave02.rs:1599-1631`) guarded only `q.abs() < EXACT_FMA_FLOOR` instead of `q.abs() < EXACT_FMA_FLOOR || (q * b).abs() < EXACT_FMA_FLOOR` (`directed.rs:141`), violating outward rounding on subnormal-product inputs like `(1e-308, 7e-30)`, `(1.01e-304, 1e-15)`, `(1e-307, 3e-20)`.
   - **Resolution**: Added `|| (q * b).abs() < EXACT_FMA_FLOOR` to both helpers and added `c9_regression_inline_outward_division_matches_directed_in_subnormal_product_regime` verifying exact `to_bits()` equality against `rodas5p_core::directed::{div_down, div_up}` on all adversarial witnesses.
   - **C8 Validity**: Confirmed zero C8 cells reach `scale < 1e-14`; rebuilt `--profile measurement` binary reproduced bit-identical `vector_sha256` and `WorkCounters` on `IMEX-6 ss-07`, `IMEX-5 kt-05`, `IMEX-5 ps-12`, and `H08 ps-12`.
2. **`C9-W2-MINOR-01` (FIXED)**: Added scalar-branch Lipschitz interval-width term `derivative_exp * (sub_up(b, a) / (k+1)!) * w_norm` to `t2` in `run_preloaded_phi`.
3. **`C9-W2-MINOR-02` (FIXED)**: Updated `SymmetricSparseSpectrum` doc comment to `-16*eps*rho_max_neg <= lambda_min_neg <= rho_max_neg`.
4. **`C9-W2-MINOR-03` (NOTED)**: `R7` 2x2 diagonal-dominance margins used placeholder 2x2 matrices; actual `H2` `NC2/NL2/PR2` matrices satisfy even stronger strict diagonal dominance (`>= 1 + 3*sigma >= 1`). Frozen `R10` files left intact.
5. **`C9-W2-MINOR-04` (FIXED)**: Replaced `r_sq.sqrt()` in `SS-07` live residual check with in-place `safe_l2(&self.lu_buf)`.
6. **`C9-W2-MINOR-05` (FIXED)**: Removed leftover untracked `fort.17` from worktree root.

## Independently Confirmed Sound Properties
- All 5 Hochbruck–Ostermann (2005) strong stiff order-3 conditions and shortcut identity `y_{n+1} = Y_4 + h (phi_3 - 1/4 phi_2) d_2` verified identically for `PS-12`.
- `16*eps*rho` conservative-Laplacian Gershgorin ULP slack verified mathematically sound (no positive-eigenvalue smuggling; positive `b` preserved honestly in `[a, b]` and `exp_interval(b.max(0))`).
- `168/168` C8 timed cells `parity_ok == true`, `exclusive_accounting_valid == true`, `error_ratio_upper <= 1.25`; `0` unavailable external wins; `H08` strictly `diagnostic` / `not_fresh_holdout` / `eligible_learning: false`; `timing_authority == "diagnostic_only"`.
