# Wave02 R5 — Order, Stability & Residual Transport Proofs

1. **`SS-07` & `KT-05`**:
   - Both solve the exact shifted linear stage equations of `ARK4(3)6L[2]SA` to live residual `||b - W_sigma u||_2 <= tol_i`. Consequently, main (order 4), embedded (order 3), and cubic dense (order 3) accuracy orders match `ARK4(3)6L[2]SA` directly, with `tol_i = clamp(eta * (8211/50924) * rtol, 1e-13, 1e-6) * max(||b_i||_2, atol)`.
   - Exact row diagonal dominance margins verified in `R7`: `NC2/NL2` (`>= 3/4`), `PR2` (`>= 1250.875`), `IMEX-6` (`>= 1.000001`).
2. **`PS-12` (`source_order=3`) vs `PS-seed` (`source_order=1`)**:
   - **Pre-implementation R7 Catch**: Naive 3-stage ETD3RK on `c = (0, 1/2, 1)` drops to global order `1.987` on nonlinear problems because `b_2(0) = 4 phi_2(0) - 8 phi_3(0) = 2/3 != 0` multiplies `psi_{2,2} = -(1/4) phi_2(hL/2) != 0`.
   - **Frozen 4-Stage Strong-Stiff-Order-3 VoC Formulation (`c = (0, 1/2, 1/2, 1)`)**: Satisfies ALL FIVE Hochbruck–Ostermann (2005) strong stiff order-3 conditions identically for all `z = hL` and all non-commuting `J_N`: `sum b_i = phi_1`, `sum b_i c_i = phi_2`, `sum b_i c_i^2 = 2 phi_3`, `psi_{1,i} == 0`, and `b_2 == 0, psi_{2,3} == 0, psi_{2,4} == 0 => sum b_i J psi_{2,i} == 0`.
   - Exact Lagrange interpolation at `theta in {0, 1/2, 1}` yields `(1,0,0), (0,1,0), (0,0,1)` and exact algebraic shortcut `d_1 == 2(N_3 - N_1) - (1/4) d_2` verified in `Fraction` arithmetic.
   - Verified nonlinear nonautonomous convergence slopes (`R7`):
     * `PS-seed` (`source_order=1`): endpoint slope `1.009` (order 1).
     * `PS-12` (`L = 0` zero-partition limit): endpoint slope `3.000`, dense slope `2.989` (order 3).
     * `PS-12` (nonstiff nonlinear): endpoint slope `2.959`, VoC dense slope `2.945`, embedded local slope `3.006` (order 3 / embedded order 2).
     * `PS-12` (stiff symmetric nonlinear `lambda = -10^5`): endpoint slope `3.010`, VoC dense slope `2.985` (zero stiff order reduction!).
   - Stability under `degree_cap = 8`: Leja polynomial approximation on `[-h*rho, 0]` is admitted ONLY when outward `truncation_bound + divided_difference_bound <= step_phi_budget` and `h * rho <= LEJA_RANGE_LIMIT = 600`; excessive steps trigger clean adaptive step reduction.
