# H24 — Authorized Minimal Assembly & Section 4.4 6-Arm Ablation (`build`)

## R1–R10 / C1–C10 Mapping
- **R1–R2 (Scope Governance)**: Enforces `B02` scope boundary: `rodas5p_fast.rs` has `0` diff lines vs `eeef8f42`, `solve.rs` has `0` diff lines vs `eeef8f42`, `120/120` Epoch v3 pins remain untouched, all performance optimizations reside solely inside `H00`-authorized `stage_clients/mass_dense.rs`, and `rodas5p_fast_dense.rs` carries ONLY the owner-mandated Section 4.1 `H21` pre-callback midpoint finiteness guard (zero unapproved cost refactor).
- **R3–R9 (Discovery & Repair of `n=65` 10*n vs 12*n Heap-Aliasing Stall)**:
  - Initial `H24` ablation caught a real `n=65` regression (`1.209x` -> `1.225x` on `client_plus_dense_h21_final` and `1.240x` on `v1`) caused by unconditionally sizing `f64_slab` to `12 * n` (`+1,040 = 0x410` bytes at `n=65`, colliding mod-4K with `DenseSink::scratch` and shifting `jacobian`/`FaerInPlaceLu::lu` into a Zen 4/5 16-byte store-forwarding stall documented in `H10/alias_panel.json`).
  - Because `coupled_schur_forward_error_certified` is ONLY ever entered when `!diagonal` (`MassStore::Dense`), sizing `f64_slab` to `10 * n` for `MassStore::Diagonal` and `12 * n` for `MassStore::Dense` (plus fusing the single-pass `any_subnormal_col` gate in `FaerInPlaceLu::assemble_and_factor`) restored exact non-aliasing `full_alloc_bytes = 313,134 / 324,846 / 1,927,694` and brought ALL 3 dimensions strictly below `1.15x`!
- **C1–C10 (6-Arm Section 4.4 Ablation on Quiet CPU 8)**:
  - All 6 mandatory Section 4.4 arms (`Frozen LegacyGuard`, `Frozen H1`, `Mass client only`, `Mass client + stage RHS` [diag], `Mass client + dense [H21 — AUTHORIZED FINAL]`, `Mass client + stage RHS + dense [v1]` [diag]) built in OQ-6-safe clean-room extractions with full SHA-256 compile-input binding (`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `fixtures/rodas5p_coefficients_snapshot.json`, crate sources, binary SHAs).
  - Authorized final arm (`client_plus_dense_h21_final`) measured across 6 balanced blocks × 3 reps on `CPU 8`:
    - `n=64`: **`1.140277x`** (`< 1.20` PASS; `frozen_h1 = 2.200440x`)
    - `n=65`: **`1.117228x`** (`< 1.20` PASS; `frozen_h1 = 1.386470x`)
    - `n=180`: **`1.051024x`** (`< 1.20` PASS; `frozen_h1 = 1.565140x`)
  - 100% bit-identical witness & work counters across all 6 arms; `0 req / 0 B` direct & steady-loop allocations on all 3 dims.

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| `rodas5p_fast.rs` and `solve.rs` have `0` diff lines vs `eeef8f42` in authorized final build | `implementation_verified` | `H24/build.json` (`compile_inputs_sha256` assertions) |
| All 6 Section 4.4 ablation arms produce bit-identical witness bytes & counters and `0 req / 0 B` direct/steady allocations | `implementation_verified` | `H24/build.json` (`total_runs = 324`, `all_6_arms_bit_identical_witness_and_counters = true`) |
| Authorized final arm (`client_plus_dense_h21_final`) measures `< 1.20x` on `n ∈ {64, 65, 180}` (`1.140x / 1.117x / 1.051x`) | `numerically_checked` | `H24/build.json` (diagnostic 6-block ablation; authoritative 12-block Williams C8 follows in `H30`/`H31`) |
