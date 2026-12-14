# H20 (Rev2) — Fused Mass Assembly, Pre-Callback Midpoint Guard & Whole-Vector Coupled Schur Certification (`assembly`)

## R1–R10 / C1–C10 Mapping
- **Superseding Context**: Original `H20` (`307bf623` / `3e4907546`) was invalidated (`MAJOR-J10-01`, `MAJOR-J10-02`, unapproved `rodas5p_fast.rs` / `rodas5p_fast_dense.rs` cost-refactor scope expansion, and `H22` local-pivot-only coupled Schur justification). This Rev2 `H20` satisfies every additional dependency (`B00`, `B01`, `B02`, `H21`, `H22`, `H23`, `H24`) strictly BEFORE base-ledger recording (`original_count = 21 -> 22`, `invalid == []`).
- **Authorized Scope Compliance**:
  - `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs`: All `H00`-authorized assembly, extent/norm packing, exact `tridiag_prefix`, diagonal-aware `10*n` / dense `12*n` `f64_slab`, single-pass `any_subnormal_col` gate, `MAJOR-J10-02`/`MINOR-J10-03`/`MINOR-J10-04` state-machine repairs, and `H22` whole-vector `coupled_schur_forward_error_certified` (Options B + E).
  - `crates/rodas5p-integrators/src/rodas5p_fast_dense.rs`: ONLY the owner-mandated Section 4.1 `H21` pre-callback midpoint finiteness guard (`mid_nonfinite |= !m.is_finite()`) and removal of the now-redundant post-callback midpoint scan (zero cost-optimization refactor).
  - `crates/rodas5p-integrators/src/rodas5p_fast.rs`: **`0` diff lines** vs `eeef8f42`.
  - `crates/vigilode/src/solve.rs` and all `120/120` Epoch v3 pinned files: **`0` diff lines**.
- **Verification Summary**:
  - `16/16` `rodas5p-integrators --lib` unit tests PASS; `12/12` Cargo integration test suites PASS (`default_path_golden` 11/11, `epoch_v3_mass_default_witness` 3/3, `mass_dense_alloc_contracts` 2/2, `mass_banded_sparse_client_contracts` 3/3, `mass_cost_contracts` 8/8, `mass_fast_contracts` 4/4, `mass_range_regression` 4/4, `mass_residual_extent` 4/4, `mass_safe_regression` 6/6, `rc_dag_h20_assembly_and_coupled_dae` 6/6, `rc_dag_h40_mass_safety_contracts` 7/7, `rc_dag_s02_numerical_contracts` 4/4).
  - `H23`: `30/30` E3 API cells + `20/20` comparators (`0` false successes, `0` LegacyGuard regressions, `10/10` API bit-parity, `18/18` valid cells matching dual SciPy `Radau@1e-13`/`BDF@1e-13`), `377/377` H40 rows (`4/4` NC rejected), `1,202/1,202` upstream 6-probe rows bit-identical (`0` diffs).
  - `H24`: 6-arm Section 4.4 ablation (`1.140x / 1.117x / 1.051x`, `< 1.20` all 3 dims, `0/0` direct/steady allocs, 100% witness bit parity).
  - `cargo fmt --all -- --check`: `0` diffs; incremental Clippy warnings in modified files: `0`.

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| Rev2 `H20` resolves all `J10` MAJOR/MINOR findings and `B02` scope boundary with `0` diffs on `rodas5p_fast.rs` & `solve.rs` | `implementation_verified` | `H21/midpoint.json`, `H22/coupling.json`, `H24/build.json` |
| All 12 Cargo suites + 30 E3 API cells + 377 H40 rows + 1,202 upstream rows pass with `0` false successes | `implementation_verified` | `H23/dae.json` |
| `0 req / 0 B` direct & steady-loop heap allocations preserved across diagonal and coupled dense mass | `implementation_verified` | `mass_dense_alloc_contracts` + `H24/build.json` |
| Authoritative 12-block Williams C8 timing (`< 1.20`) remains pending `H30` / `H31` | `unresolved` | Scheduled immediately in Wave 3 (`H30`, `H31`) |
