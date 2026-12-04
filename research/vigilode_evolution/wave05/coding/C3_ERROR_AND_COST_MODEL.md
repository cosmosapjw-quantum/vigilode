# W5 C3 Error and Cost Model

## 1. `CC-02` (`CausalAffineChartWorkspace`) vs `CC-seed`
- **Linear cost per accepted step (n >= 1)**:
  - `CC-seed`: `1` `prepare_shift` (only on `h` change), `5` `solve_shifted`, `6` `apply_l`, `6` nonlinear RHS.
  - `CC-02`: `1` `prepare_shift` (only on `h` change), `6` `solve_shifted` (`+1` for `dv`), **`2` `apply_l` (`-4` matvecs/step)**, `6` nonlinear RHS (`+1` solve + `+1` RHS on step 0 only when no prior accepted step exists).
- **Accuracy**: Eliminates stiff source order reduction on `y' = L y + N(t, y)` across general 1D/2D/3D sparse operators (`>100x` endpoint gain on stiff `PR2`), with outward `Interval` Horner reconstruction bound over `(y_n + theta dv) + z(theta)`.

## 2. `DD-04` (`DenseDefectQuinticRunner`) vs `DD-seed`
- **Linear & RHS cost per accepted step**:
  - `DD-seed`: RODAS5P step (`1` LU + `8` backsolves) + `1` midpoint RHS + `1` `W`-filter backsolve `E_{1/2}`.
  - `DD-04`: Identical step + midpoint probe `E_{1/2}`, plus **`+1` reused LU backsolve `E_{1/2}^{(2)}` ONLY on accepted steps containing an interior requested time** (`0` extra RHS calls; `0` extra backsolves on steps with no interior requested sample).
- **Accuracy**: Lifts stiff dense local error from `O(h^4)` (`S_4(theta) h^4 g^{(4)}`) to `O(h^5)` (`>30x` stiff PR interior gain) while preserving exact endpoints and L-stability (`E_{1/2}^{(2)} = O(1/|z|)`).

## 3. `GC-06` (`GoalConstraintDiscreteStageWorkspace`) vs `GC-seed`
- **Linear & JVP cost per accepted step**:
  - Both execute identical 8-stage raw-`U` JVP-only RODAS5P (`explicit_jacobian_builds == 0`, `0` hot-loop heap allocs) with `solve_staged_gmres` (in-cycle projected exit + true-residual confirmation).
  - `GC-seed` (`dual_budget = "off"`) imposes uniform stage-blind `rtol_lin = min(1e-10, 1e-3 * rtol)` across all 8 stages.
  - `GC-06` (`dual_budget = "discrete-stage"`) solves the `8x8` discrete-stage adjoint (`< 1 us` stack algebra, `0` extra JVPs) to allocate Lagrange-optimal per-stage thresholds `tau_i` (`max(omega)/min(omega) = 82,178x`), reducing Arnoldi JVP columns on low-sensitivity stages while certifying `B_dual = sum omega_i ||r_i||_2` in outward `Interval` arithmetic.
