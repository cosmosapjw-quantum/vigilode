# W5 R5 Order, Stability, and Cancellation Proofs

## 1. `CC-02` (`CAUSAL_CHART`: `chart=affine, window=1, degree=3`)
- **Algebraic cancellation-free identity**: From `(I - h gamma L) dv = h(L_0 + N_0) + gamma h^2 sigma_1`, we have `h(L_0 + N_0) - dv = -gamma(h L dv + h^2 sigma_1)`. For `i = 1..5`, `(I - h gamma L) z_i = gamma h_ri + prev_sum` gives `h L z_i + h_ri = (z_i - prev_sum) / gamma = 4 (z_i - prev_sum)` identically, eliminating both stage `apply_l` matvecs (`2` vs `6` per step) and `O(|h L| eps)` subtractive cancellation (`|R(-1e12)| = 9.333e-12` vs naive `4.578e-05`).
- **Nonstiff nonlinear noncommuting order (`NL2`)**: endpoint `4.040`, interior dense `4.097`.
- **Stiff Prothero–Robinson (`PR2`, `M=128`)**: endpoint gain `203.28x`, dense gain `60.98x`.

## 2. `DD-04` (`DENSE_DEFECT`: `probe_nodes=[1/2], filter=W, storage=requested, degree=5`)
- **Universal stiff-order-4 residual polynomial**: Solving `(I + A) u_inf = c^4 / 24` gives `d_inf = H u_inf` and `S_4(1/2) = -2.731296444868254e-04`. With `Q_stiff(theta) = -S_4(theta)/S_4(1/2)` and `B_5(theta) = 32 theta^2(1-theta)^2(theta - 1/2)`:
  - **Stiff limit (`z -> -inf`)**: `E_{1/2}^{(2)} = O(1/|z|) -> 0` (L-stable, observed ratio `9.428e-04`), while `2 gamma Q_stiff(theta)(E_0.5 - E_0.5^2)` cancels `100%` of `S_4(theta) h^4 g^4`, lifting stiff local dense order from `3.982` (`O(h^4)`) to `4.918` (`O(h^5)`), a `43.74x` error reduction at `h=0.05`.
  - **Nonstiff limit (`h J_0 -> 0`)**: `E_0.5 - E_0.5^2 = O(h^6)` and analytical midpoint defect order jumps from `4.926` to `5.925` (`O(h^6)`), while the single-midpoint bubble `b(theta) = theta^2(1-theta)^2` satisfies `b'(1/2) = 0`, establishing the exact Midpoint-Bubble Order-5 Obstruction (nonstiff global order remains `4`, never overclaimed as `5`).

## 3. `GC-06` (`GOAL_CONSTRAINT`: `goal=full-state, dual_budget=discrete-stage, constraint=none`)
- **Exact 8x8 discrete-stage adjoint**: Applying `allocate_transpose_stage_tolerances` over `beta_{ij} = |A_{ij}| + |gamma C_{ij}|` yields `max(omega)/min(omega) = 82177.7x`, concentrating Krylov precision on early coupled stages while relaxing terminal stages within the certified outward transport majorant `B_dual = sum omega_i ||r_i||_2`.
- **Discriminating check (`N=48` stiff diffusion-reaction)**: GMRES matvecs drop from `120` to `94` (`21.7%` reduction) at rel error `3.475e-09` (`<< rtol=1e-5`, `B_dual=1.069e-06`).
