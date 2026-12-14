# J00 Contract, Single-Tree Integration Receipt, and Claim Matrix

## Scope & Gate
- **Node**: `J00` (`mode: dev`, `artifact: integrated`, depends on `H30`, `H40`, `M40`, `P20`, `Q20`, `Q30`).
- **Gate**: `단일 트리 빌드, 기본 경로 불변, 상호 간섭 0`.
- **Governance**: `0.3.0-exp.2` = `HOLD`, `OQ-6` = `LOCKED` (`protected_on_disk == 0`), `original_G0_achieved = false`, `timing_authority = diagnostic_only`, `crates/vigilode/src/solve.rs` untouched (`0` diff lines), `120/120` Epoch v3 pins intact.

## Single-Tree Confirmation Results (`implementation_verified` / `numerically_checked`)
1. **Mass C8 Confirmation (Built from Integrated `J00` Tree, Solo CPU 8, 4 Blocks × 3 Reps vs `guard`)**:
   - `n = 64`: `1.0851x` (`< 1.20`), `0/0` direct/steady allocs, H30 witness bit-identical.
   - `n = 65`: `1.1138x` (`< 1.20`), `0/0` direct/steady allocs, H30 witness bit-identical.
   - `n = 180`: `1.1038x` (`< 1.20`), `0/0` direct/steady allocs, H30 witness bit-identical.
2. **Opt-In `vigilode::composite_portfolio` Generic G0 Development Rehearsal (`development_rehearsal_only: true`, `original_G0_achieved: false`)**:
   - `composite_portfolio_abstention`: `7/7` dev gates (`19.13x` median speedup, `1.00x` max step ratio, observed order `5.21`, `0` explicit J, `0` Newton, `0` fallbacks).
   - `frg_current_w_projection_only_poly1`: `7/7` dev gates (`18.97x`, `1.00x`, order `5.21`).
   - `g3_composite_proj8_poly1`: `7/7` dev gates (`13.88x`, `1.00x`, order `5.21`).
3. **Cross-Track & Non-Interference Matrix**:
   - Feature profiles (`--no-default-features`, default, `--all-features`): PASS.
   - Clippy warnings in `composite_portfolio.rs`, `rc_dag_j00_integrated_contracts.rs`, `mass_dense.rs`: `0`.
   - `rc_dag_j00_integrated_contracts`: `4/4` PASS (`RAYON_NUM_THREADS=1`) & `4/4` PASS (`RAYON_NUM_THREADS=4`).
   - `default_path_golden` (`11/11`), `epoch_v3_mass_default_witness` (`3/3`), `spatial_adjoint_contracts` (`58/58`), `rc_dag_h20_assembly_and_coupled_dae` (`4/4`), `rodas5p-fair-ab` unit (`10/10`) + `adaptive_global_error_contracts` (`4/4`) + `external_comparator_contracts` (`9/10`; 1 sparse-checkout `NotFound` on non-checked-out `v2_1` oracle/tool files, `0` code regressions).
