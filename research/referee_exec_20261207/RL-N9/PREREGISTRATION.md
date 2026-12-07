# RL-N9 Preregistration — Tensor Fast-Diagonalization Stage Client for Cartesian SBP4

- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Node**: `RL-N9` (`order_index: 15` in `PLAN.json["order"]`)
- **Governance**: `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts
- `docs/vigilode_vr2b_mol_line_stage_20261129` (`VR2-B`, diagnostic): Line-tridiagonal/pentadiagonal right preconditioning along one Cartesian axis (`MolLineStagePreconditioner`). Speeds up strongly anisotropic grids, while isotropic 2D/3D grids still require multiple Krylov columns per stage along the non-preconditioned axes.
- `docs/vigilode_vr2c_source_aware_line_20261129` (`VR2-C`, diagnostic): Source-aware axis selection + exact shift cache. Found that separable FFT solves outperform line preconditioners on 2D periodic grids (`2.525 ms` vs `15.681 ms`), motivating full tensor fast diagonalization for mixed-BC Cartesian SBP4 (`Periodic`, `NeumannZero`, `DirichletZero`).

## 2. Scope & Invariants
- **New unpinned module**: `crates/rodas5p-integrators/src/stage_clients/tensor_sbp4.rs` (exported from unpinned `crates/rodas5p-integrators/src/stage_clients/mod.rs`). Zero edits to pinned `lib.rs` or `mol/**`.
- **Mathematical construction**:
  - For each axis `a` of a 1D/2D/3D `CartesianGrid` (`Periodic`, `NeumannZero`, or `DirichletZero` with `N_a >= 4`), extract the exact unit-diffusivity 1D SBP4 operator `A_a` and diagonal quadrature weights `W_a` directly from `CartesianLaplacian4Sbp::new(grid_1d, &[1.0])`.
  - Form the real symmetric matrix `S_a = W_a^{1/2} A_a W_a^{-1/2}` (verified symmetric `<= 1e-13`), compute its real symmetric eigendecomposition `S_a = Q_a diag(lambda_a) Q_a^T` once at construction (`faer::Mat::self_adjoint_eigen`), and precompute `F_a = Q_a^T W_a^{1/2}` and `B_a = W_a^{-1/2} Q_a` (so `B_a = F_a^{-1}`).
  - For any diagonal linear shift `alpha > 0` and species diffusivity/reaction `(d_s, c_s)` (supporting scalar 1D/2D/3D as well as interleaved multi-species like `D3` Gray-Scott `[u, v]`!), the exact inverse `(alpha * I - c_s * I - sum_a d_{s,a} A_a)^{-1}` applies in `O(sum_a N_a * prod_b N_b)` via 1D mode contractions (`F_a`, spectral diagonal division, `B_a`) in preallocated buffers with **zero hot-loop heap allocations**.
  - Implements BOTH `StageLinearSystem` (exact direct linear solve for `D1` linear stages) AND `StagePreconditioner` (for `integrate_rodas5p_mf_fast_observed_preconditioned` on semilinear `D1`, `D2`, `D3`).

## 3. Arms, Corpus & Thresholds (`PLAN.json` Revision 2)
- **Corpus**:
  - `D1_helmholtz_3d_pnd` (`12^3 = 1728`, `Periodic x NeumannZero x DirichletZero`, `lengths = [1.0, 1.2, 0.9]`, `diff = [0.15, 0.12, 0.18]`, `decay = 1.5`, `t in [0, 0.25]`)
  - `D2_allen_cahn_2d` (`24x24`, `Periodic x Periodic`, `eps = 0.08`, `t in [0, 0.5]`)
  - `D3_gray_scott_2d` (`24x24 x 2 = 1152` interleaved `[u, v]`, `Periodic x Periodic`, `du = 2e-4, dv = 1e-4, feed = 0.04, kill = 0.06`, `t in [0, 2.0]`)
- **Acceptance & Kill (`PLAN.json` Revision 2)**:
  - Linear stage solve residual at rounding level (`< 1e-12`) for the linear part of `D1–D3`.
  - As a preconditioner on `D1–D3`: `<= 3` GMRES columns per solve (`UNGROUNDED`, `Q9`).
  - Kill criterion: one-time eigendecomposition setup wall time `> 10` steps of `MolLineStagePreconditioner::pentadiagonal_linear` at `n = 1728` (`D1 12^3`) (`UNGROUNDED`, `Q9`; if triggered -> `KILLED_NEGATIVE` (`N`), else `NUMBERS_REPORTED_PROVISIONAL_THRESHOLD`).
