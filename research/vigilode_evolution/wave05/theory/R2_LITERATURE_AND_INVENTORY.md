# W5 R2 Literature & Module-Port Asset Inventory

Every module port listed in `EVOLUTION_SSOT.json` for `CAUSAL_CHART`, `DENSE_DEFECT`, and `GOAL_CONSTRAINT` is accounted for in `R2_LITERATURE_AND_INVENTORY.json`:
- **Active hot-loop consumers**: `ARK4_3_6L2SA_TABLEAU` + `ExponentialCofactor` (`CC-02`), `rodas5p_coefficients` + `DenseDefectRunner` + `directed::Interval` (`DD-04`), `allocate_transpose_stage_tolerances` + `solve_staged_gmres` (`GC-06`).
- **Contract & witness consumers**: `spatial/adjoint.rs`, `invariant_module.rs`, `frg_discrete_goal.rs`, `laguerre_adjoint.rs`.
- **Documented non-consumed / refused boundaries**: `oscillatory_chart.rs` (`#05`), `retro_nonlinear.rs` (`#12`), `packet_trajectory.rs` (requested-only storage), `dopri5_dense.rs` (explicit stiff instability), `dae_evolution.rs` (feature-gated singular-mass contract).
