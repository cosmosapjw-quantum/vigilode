# Node J10 — Independent Adversarial Audit (`antigravity-independent-reviewer-j10-v1`)

- **DAG Node**: `J10` (`mode: review`, `artifact: adversarial_audit`)
- **Reviewed Target**:
  - Branch: `research/vigilode-rc-post-h00-20261214`
  - Audited `J00` Commit: `b734598e758a33c9037c804bf977a60eb69b6dae` (base `168888608966eb1bddd6c5ad11644bfd26196a7c`, pre-`H00` parent `eeef8f42141296a608c1843a7a0bb7646af6f7e2`)
  - Audited `crates` Tree: `6d084f84df811423396573dea694608b158b1e1b` (`crates/` kept 100% untouched at this commit during `J10` closeout)
  - Independent Reviewer Subagent Conversation: `19560eaa-08d0-46b2-919a-a666f37317c9` (`actor: antigravity-independent-reviewer-j10-v1`, read-only audit)
- **Ledger Governance Mapping (`PLAN_KO.md` lines 35 & 57, `track.py:67-82`)**:
  - Reviewer returned `REOPEN` due to **2 empirically live-reproduced `MAJOR` code defects** (`MAJOR-J10-01`, `MAJOR-J10-02`), `0` `BLOCKER`, `4` `MINOR`, `1` `NOTE`, and `0` evidence/provenance defects.
  - Per `PLAN_KO.md` line 35 ("모든 MAJOR·BLOCKER 소유자 환류") and line 57 ("J10 이후 심사 실패, MAJOR/BLOCKER, 반복 상한, 권위 충돌은 HALT와 소유자 검토로 귀결한다. 원장 폐기·덮어쓰기 없이 직전 종료 digest를 새 계획에 포함한다"), this node is recorded honestly in the external hash-chained ledger as **`decision: "HALT"`, `severity: "MAJOR"`**, leaving `stopped = "OWNER_REVIEW_OR_NEW_REVISION"` with zero ledger rewrite and zero severity downgrade.
- **Release & Governance Posture**: `0.3.0-exp.2 HOLD`, `OQ-6 LOCKED` (`protected_on_disk == 0`), `original_G0_achieved = false`, `timing_authority = "diagnostic_only"`, `production_default_changed = false`, `epoch_changed = false`.

## Summary Verdict

| Severity | Count | Finding IDs |
| :--- | :---: | :--- |
| **BLOCKER** | **0** | — |
| **MAJOR** | **2** | `MAJOR-J10-01`, `MAJOR-J10-02` |
| **MINOR** | **4** | `MINOR-J10-01`, `MINOR-J10-02`, `MINOR-J10-03`, `MINOR-J10-04` |
| **NOTE** | **1** | `NOTE-J10-01` |

## Detailed Findings & Live Reproductions

### 1. `MAJOR-J10-01` — Dropped `midpoint` Finiteness Check in `Workspace::assemble_mass_interior_defect_into`
- **Classification**: `implementation_verified` (bug empirically reproduced live against compiled HEAD rlibs)
- **Files & Lines**:
  - `crates/rodas5p-integrators/src/rodas5p_fast.rs:1171-1274` (`Workspace::assemble_mass_interior_defect_into`)
  - `crates/rodas5p-integrators/src/rodas5p_fast_dense.rs:951-971` (`DenseSink::estimate`)
- **Root Cause**:
  - At base `16888860`, `rodas5p_fast_dense.rs:964-971` checked finiteness of all three buffers (`midpoint`, `defect`, `work.stage_rhs`).
  - `H20` (`307bf6232`) moved this logic into `Workspace::assemble_mass_interior_defect_into`, which dropped the `midpoint` finiteness check in **both** `MassStore::Diagonal` (lines 1179–1250) and non-diagonal `Dense`/`Banded`/`SparseCsc` (lines 1251–1273).
  - Because `midpoint[c] = 0.5 * y[c] + 0.5 * (y_new[c] + 0.5 * (d[0] + 0.5 * (d[1] + 0.5 * d[2])))` includes `d[0]` while `defect[c] = (y_new[c] - y[c] + 0.25 * (d[1] + d[2])) / h` omits `d[0]`, and `OdeProblem::eval_rhs_into` (`problem.rs:649-668`) validates only output `out`, a step can have finite `y`, `y_new`, `u`, `defect`, and `f(t + 0.5h, midpoint)` while `midpoint[c]` overflows to `+Inf`/`NaN`.
- **Empirical Live Reproduction**:
  - 2D autonomous ODE `y0' = y1`, `y1' = -2*A/h` with `h = 100.0`, `y0 = [1.797259981109602e308, 1.0e303]` (`A*h = 1.0e305`), `rtol = 1e-6`, `atol = 1e-8`, `FastInteriorControl::WFilteredEnforce`, via `integrate_rodas5p_fast_client_dense_observed_with_interior`:
    - `Diagonal M = I_2`: `success=true, accepted=1, rejected=0, int_rej=0`, yet `segments.evaluate_into(50.0, &mut out)` returns `Err(NonFinite("RODAS5P fast dense output contains NaN/Inf"))`.
    - `Dense M = [[1, 0.25], [0, 1]]`: `success=true, accepted=1, rejected=0, int_rej=0`, yet `segments.evaluate_into(50.0, &mut out)` returns `Err(NonFinite("RODAS5P fast dense output contains NaN/Inf"))`.
  - Facade masking note: `vigilode`'s `Guard::vector_call` (`solve.rs:2872`) checks input `y` finiteness before invoking user `rhs`, masking the defect on `Rodas5p::solve`/`VigilODE::solve_mass_fast` while leaving the public `rodas5p-integrators` driver broken.
- **Rev2 Repair Spec (~4 lines)**:
  - Diagonal branch (`rodas5p_fast.rs:1179-1250`): fold `midpoint[k] * 0.0` into `in0..in3`.
  - Non-diagonal branch (`rodas5p_fast.rs:1251`): prepend `!crate::stage_clients::mass_dense::slice_all_finite_simd(midpoint) ||`.
  - Add regression test in `crates/vigilode/tests/rc_dag_h20_assembly_and_coupled_dae.rs` covering both diagonal and dense mass via `integrate_rodas5p_fast_client_dense_observed_with_interior`.

### 2. `MAJOR-J10-02` — Stale-Buffer Read & Silent `StageRhsCancellationLoss` Bypass in `MassDenseLuClient` Copy-Elision State Machine
- **Classification**: `implementation_verified` (bug empirically reproduced live against compiled HEAD rlibs)
- **Files & Lines**:
  - `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs:2917-2920, 2973-2975` (`solve_in_place`)
  - `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs:2991-3015` (`configure_step_scales`)
  - `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs:3017-3029` (`set_auxiliary_rhs_scale`)
  - `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs:3032-3075` (`observe_stage_rhs_assembly`)
- **Root Cause**:
  - `observe_stage_rhs_assembly` elides copying `rhs_abs_bound_quarter` into `f64_slab[5*n..6*n]` whenever `perm_is_identity && step_scale_configured && all_ok`, leaving stale bytes in `f64_slab[5*n..6*n]`.
  - (a) `set_auxiliary_rhs_scale` after an elided `observe_stage_rhs_assembly` clears `rhs_bq_all_safe_base = false` while leaving `rhs_bound_valid = true`, causing `solve_in_place` to read stale `f64_slab[5*n..6*n]` (either false `StageRhsCancellationLoss` rejection or silent bypass).
  - (b) `configure_step_scales` after an elided `observe_stage_rhs_assembly` fails to clear `rhs_bq_all_safe_base`, and `solve_in_place` snapshots `rhs_bq_all_safe_base = true` before `refresh_safe_thresholds()`, silently bypassing `StageRhsCancellationLoss`.
- **Empirical Live Reproductions (`n = 4`, `W = I_4`, `factor(1.0)`)**:
  - **2A-i (stale leak / false rejection)**: Solve 1 stores `1e30` (`Err(StageRhsCancellationLoss)`); Solve 2 runs `observe(&[1.0; 4])` (elided) -> `set_auxiliary_rhs_scale(0.99)` -> `solve(&mut [1.0; 4])` -> falsely returns `Err(StageRhsCancellationLoss)` instead of `Ok(())`.
  - **2A-ii (silent bypass via `set_auxiliary_rhs_scale`)**: Fresh client `configure_step_scales(1.0, ...)` -> `observe(&[1e10; 4])` (elided, slab stays `0.0`) -> `set_auxiliary_rhs_scale(1e-20)` -> `solve(&mut [0.0; 4])` -> returns `Ok(())` (reference order returns `Err(StageRhsCancellationLoss)`).
  - **2B (silent bypass via `configure_step_scales`)**: Fresh client `configure_step_scales(1.0, ...)` -> `observe(&[1e10; 4])` -> `configure_step_scales(1e-20, ...)` -> `solve(&mut [0.0; 4])` -> returns `Ok(())` (reference order returns `Err(StageRhsCancellationLoss)`).
- **Rev2 Repair Spec (~4 lines)**:
  - Always copy `rhs_abs_bound_quarter` into `self.f64_slab[5 * n..6 * n]` inside `observe_stage_rhs_assembly` (preserving the `rhs_bq_all_safe_base` fast-path skip in `check_post_solve_safety_with_base` for normal call order).
  - Clear `self.rhs_bq_all_safe_base = false` in `configure_step_scales` (and on `b.len() != n` early error in `solve_in_place`).
  - Add regression tests covering Repros 2A-i, 2A-ii, and 2B.

### 3. `MINOR` & `NOTE` Items (Low-Risk Hardening in Rev2)
- `MINOR-J10-01` (`crates/vigilode/src/composite_portfolio.rs:246-250, 635-647`): guard `!alpha_hat.is_finite() || alpha_hat < 0.0` in `run_live_probe` and verify `(1.0 / shift).is_finite()` in `DiagonalShiftPreconditioner::prepare`.
- `MINOR-J10-02` (`crates/vigilode/src/composite_portfolio.rs:759, 762-765, 811-816`): validate `t_span.1 >= t_span.0` and `adaptive.validate()` before `run_live_probe`, and document/harmonize counter accounting on `Err(_)` transactional fallback.
- `MINOR-J10-03` (`crates/rodas5p-integrators/src/stage_clients/mass_dense.rs:385-386`): fix stale doc comment citing `RESIDUAL_TOL_FACTOR = 64.0` / `0.515625` (actual constant is `1024.0`, margin `0.5 + 2/1024 ≈ 0.502 < 1.0`).
- `MINOR-J10-04` (`crates/rodas5p-integrators/src/stage_clients/mass_dense.rs:2910-2914`): clear `self.rhs_bq_all_safe_base = false` on `b.len() != n` early error.
- `NOTE-J10-01` (`mass_dense.rs:3167, 3375, 3389, 3421`): 4-way `abs_sum` in `dot_and_abs_sum_fast4` differs by `O(n u) ~ 1e-13` from sequential at knife-edge `max_safe_den` (strictly more accurate relative to exact sum).

## Verification Pillar Matrix (Passed Pillars)

| Pillar | Result | Claim Status | Evidence |
| :--- | :---: | :--- | :--- |
| SIMD Finiteness (`slice_all_finite_simd`, `copy_and_check_finite_simd`) | PASS | `derived` + `implementation_verified` | Exact IEEE-754 binary64 across `±0.0`, subnormals, `±f64::MAX`, `±Inf`, `qNaN`, `sNaN`. |
| Single-Pass Jacobian Scan (`scan_jacobian_finite_and_extents`) | PASS | `derived` + `numerically_checked` | Verified `EXP_MASK`, `chunk_or << 1`, `n_chunks == 64`, `n >= 520`, fuzzed `n in 1..=521`. |
| LU Band-Prefix Induction (`safe_lu_in_place`) | PASS | `derived` + `numerically_checked` | Induction verified; fuzz-verified **1,025/1,025** randomized trials bit-for-bit identical to full scan. |
| Fast4 Residual Gate (`dot_and_abs_sum_fast4`) | PASS *(MINOR-J10-03)* | `derived` | Margin `0.5 + 2/1024 ≈ 0.502 << 1.0`; `NaN`/`+Inf` routes to slow path (`SolveNonFinite` priority preserved). |
| Coupled DAE Higham Thm 9.4 Cert (`coupled_schur_residual_accurate`) | PASS | `derived` + `implementation_verified` | Indexing (`k` vs `orig_row`) verified for both `in_place` and `faer`; cannot bypass `ORC-7`/`Split`/`Tiny`. |
| Slab Slicing (`f64_slab`, `span_slab`, `idx_slab`) | PASS | `implementation_verified` | All 41 sites audited; strictly non-overlapping, zero OOB risk. |
| Single-Tree Portfolio (`composite_portfolio.rs`, `lib.rs`, `solve.rs`) | PASS *(MINOR-J10-01/02)* | `implementation_verified` | `#![forbid(unsafe_code)]`, `0` unsafe blocks, `solve.rs` `0` diff lines, `lib.rs` `+2` lines. |
| Governance, Epoch v3 Pins, OQ-6 Lock | PASS | `implementation_verified` | `119` byte-verified + `1` metadata-only Epoch v3 pins (`120/120`), `protected_on_disk == 0`. |
| Evidence Provenance, SHA-256 & Ledger Chain | PASS | `implementation_verified` | **39/39** manifest SHA-256s match disk; **7/7** J00 sources + **3/3** compile inputs match HEAD; **6/6** H30 replay SHAs match; **24/24** ledger records verified. |
