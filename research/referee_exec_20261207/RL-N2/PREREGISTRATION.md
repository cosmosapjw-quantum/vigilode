# PREREGISTRATION — RL-N2 (Register the three opt-in routes as explicit-only RODAS5P route variants)

- **Node ID**: `RL-N2`
- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Owner Decision**: `OD-R1 ("등록")` + Owner Q1 approval `"(open question은 전부 proposal 승인)"`.
- **Governance**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts

1. **`crates/vigilode/src/capabilities.rs` (`FacadeRoute::SparseDirect`)** — precedent: an opt-in RODAS5P variant that `Rodas5p::capabilities` never answers and that `MethodChoice::Auto`/`General` refuse with `MethodRefusalReason::ExplicitChoiceOnly`.
2. **`research/LEDGER.jsonl` `L-0090`, `L-0093`, `L-0094`** — `FAIL`: registered accuracy rule for inexact matrix-free stage solves (`error <= 1.5x` dense twin).
3. **`docs/vigilode_vr2a_current_w_projection_20261129/PREREGISTRATION.md`** — `scoped negative`: same-tolerance error against `P1 <= 3x` on every cell.
4. **`docs/vigilode_vr1b_adaptive_krylov_20261129/REPORT_KO.md`** — `P1` (`ColumnTested`) strong comparator, not promoted; exceeds `1.5x` dense twin on 2/32 cells (`stiff@1e-9`: `22.3x`, `nonnormal@1e-9`: `2.18x`).
5. **`research/LEDGER.jsonl` `L-0335`** — `FAIL`: `ColumnTestedDoubling` (`P2`) fails the budget-exhausted-solves rule on `cusp1d` (`13 > 11`); NOT registered.
6. **`research/LEDGER.jsonl` `L-0313`** — default-path golden oracle (`crates/vigilode/tests/default_path_golden.rs`).
7. **`research/referee_loop_20261207/data/vr1b_lineage_probe*.jsonl`** (`D-R2-1`): `MfCoupledOptions::default()` with `inner_rtol_factor = 0.01` puts `8/32` VR1-B cells `> 1.5x` twin and `2/32 > 3x P1`; at routed inner tolerance `1e-10` with `FastKernelScope`, it matches `P1`'s exact 2 cells (`0 > 3x P1`, `163,999` JVPs).

## 2. Restated Contract (C1–C7 + D-R2-1), Acceptance & Kill

- **Step 1 (Defect D-R2-1, A-01)**: `MfCoupledOptions::default()` stops loosening (`inner_rtol(rtol) == 1e-10` at every valid `rtol` using `f64::MIN_POSITIVE`, preserving `inner_rtol_factor: f64` public field and `<= 0.0` `InvalidInput` refusal); `inner_rtol_factor` remains an explicit research parameter documenting the VR1-B envelope.
- **C1 (explicit only, A-02)**: Three variants (`mass-fast`, `sparse-direct-dense`, `matrix-free-column-tested-fast-kernels`) are reachable via `MethodChoice::Explicit("rodas5p")` + explicit `MethodParams::opt_in_route`, and refused under `MethodChoice::Auto` and `MethodChoice::General` with `MethodRefusalReason::ExplicitChoiceOnly`.
- **C2 (defaults untouched, A-03)**: `Rodas5p::solve`, `Rodas5p::capabilities`, `MethodChoice::General`, and `MethodChoice::Auto` return bit-identical plans and solutions (`default_path_golden` + all existing registry tests pass unchanged, except the catalog `route_variants` label-list test updated in the same change).
- **C3 (truthful catalog, A-04)**: Executed route of every solution maps to a `MethodRouteVariant` whose support flags (`supports_mass`, `supports_dense_output`, `supports_events`) cover the features used; `SolutionView` names the driver, stage client, and entry point.
- **C4 (typed fallback, A-05)**: Each `MassFastRefusal` and `Unsupported` refusal is returned as a typed reason before any callback; when `fallback_to_shipped: true`, `Rodas5p::solve` executes and the typed fallback reason is recorded on `MethodSolution`.
- **C5 (adapter parity, A-06)**: States and counters through `MethodRegistry::solve` are bit-for-bit identical to direct `VigilODE::solve_mass_fast`, `VigilODE::solve_sparse_dense`, and `VigilODE::solve_matrix_free_coupled(..., MfCoupledOptions::default())`.
- **C6 (registered MF configuration on VR1-B, A-07)**: `ColumnTested` + `FastKernelScope` + routed inner tolerance (`1e-10`); cells `> 1.5x` dense twin are a subset of `P1`'s two (`stiff@1e-9`, `nonnormal@1e-9`) and `0` cells `> 3x P1`.
- **C7 (label & envelope)**: Qualification is `MethodQualification::ImplementedUnqualified`; catalog variant `notes` document the VR1-B two-cell envelope at `rtol = 1e-9` and `L-0335`.
- **Acceptance**: `A-01..A-09` all pass; zero pinned files modified (`60/60` and `3/3`); `vigilode` clippy `-D warnings` and `cargo fmt --check` clean.
- **Kill**: A pinned file would have to change (e.g., an exhaustive match in `solve.rs`). Stop and report.

## 3. Threshold Provenance

| Quantity | Value | Class | Source |
|---|---|---|---|
| Error vs dense twin on VR1-B (beyond P1's 2 cells) | `<= 1.5` (subset of P1's 2) | `REPO_PRECEDENT` | `L-0090`, `L-0093`, `L-0094`; `VR1-B` report |
| Same-tolerance error vs P1, every cell | `<= 3.0` | `REPO_PRECEDENT` | `docs/vigilode_vr2a_current_w_projection_20261129/PREREGISTRATION.md` |
