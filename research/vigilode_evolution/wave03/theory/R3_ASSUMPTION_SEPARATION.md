# Wave03 R3: Explicit Assumption, Permission & Unit Separation

1. **`DENSE_DEFECT` (`DD-seed`, `DD-08`, `DD-off`)**:
   - Permissions: Identity mass `M = I`, full `f(t, y)`, exact `J(t, y) v` JVP + declared `SparsityPattern` (CPR coloured sparse LU via `SparseLuStageClient`), and `df/dt` for nonautonomous problems. Explicitly distinct from JVP-only `G0` (`explicit_jacobian_builds = 0`) and distinct from fixed-`L` IMEX.
   - Units: `U = Gamma K` has state units; `p(theta)` has state units; `p'_t(theta)` and `d(theta)` have state/time units; `W = I/(h gamma) - J_0` has 1/time units; `W q = omega h d(theta)` gives `q` in state*time units and `E_theta = q / (h gamma)` in state units.
   - Non-claim: Finite point defect probes at `{1/3, 2/3}` are an adaptive interior estimator, NOT a uniform global certificate (`q(1/2) = 7/288` counterexample in R6/R7).
2. **`PHI_SOURCE` (`PS-seed`, `PS-03`, `PS-12`)**:
   - Permissions: Identity mass `M = I`, declared immutable sparse CSC `L` satisfying exact `L == L^T` symmetry and outward Gershgorin `spec(L) subset [-rho, -lambda]` (with `<= 16*eps*rho` ULP slack honestly retained in `[a, b]` and `exp_interval(b.max(0))`), plus explicit `N(t, y)`. Non-symmetric (`NC2, NL2, PR2, H05, H09`) and non-fixed-`L` (`H06, H10`) fail closed with `status = unsupported`.
3. **`RESIDUAL_LIFT` (`RL-seed`, `RL-04`, `RL-02`)**:
   - Permissions: Identity mass `M = I`, declared immutable fixed-`L` sparse CSC + explicit `N(t, y)` + analytic nonlinear JVP `J_N(t, y) v` + `df/dt` when nonautonomous. Refuses `H06` (time-varying `L(t)`) and `H10` (nonlinear stiff `G(y)`) cleanly.
