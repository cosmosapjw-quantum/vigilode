# W4 R5 — Order, Stability, Residual Transport, and Error-Bound Proofs

## 1. `SP-03` (`SOURCE_SPATIAL` `#03`: Affine-`phi` Source Lift on 1D Cartesian Line)
- **Repartitioning Identity**: On step `[t_n, t_n + h]`, set `G_n(t, u) = L u + N_0 + (t - t_n) sigma_1` (implicit tableau `A`) and `F_n(t, u) = N(t, u) - N_0 - (t - t_n) sigma_1` (explicit tableau `At`). Then `G_n(t, u) + F_n(t, u) == L u + N(t, u)` identically, and `d G_n / du == L` is exact.
- **Stage RHS Simplification**: Since `sum_j A_{i,j} = c_i = sum_j At_{i,j}`, `N_0` cancels identically; the linear slope contributes `+ h^2 d_i sigma_1` with `d_i = c_i^2 / 2 - sum_{j<i} At_{i,j} c_j` (`d_1 = 1/8`).
- **Exact Rational Colored-Tree Proof**: `run_w4_r5_r7_checks.py` verifies all order `<= 4` main and order `<= 3` embedded coupled conditions `max(|sum b_i d_i|, |sum bhat_i d_i|, |sum b_i c_i d_i|, |sum b_i At_{i,j} d_j|, |sum b_i A_{i,j} d_j|) = 6.378e-27 < 1e-25` (while order-4 embedded `sum bhat_i At_{i,j} d_j` and order-5 main terms are recorded as principal truncation coefficients). Thus classical nonlinear order 4 (main) and order 3 (embedded) hold for ANY step-constant `sigma_1`, verified on noncommuting 2x2 NL2 (observed main order `4.0036` and dense order `4.0292`).
- **Stiff Prothero–Robinson Gain**: At `L ~ -1.6e4`, `SP-03` reduces endpoint error by `22.829x` and interior dense error by `97.163x` with zero extra RHS/solve calls on continuation steps and zero division by `L`.

## 2. `SS-04` (`SHIFTED_STRUCTURE` `#04`: Checked-Periodic Fourier Kernel)
- **Exact Operator Equivalence**: `SeparableImexLinear::from_checked_sparse_periodic_diffusion` checks every stored CSC entry, every periodic wrap neighbor, and exact TwoSum expansion balance `diag + sum_a 2 r_a == 0`. On admitted operators, `(I - h gamma L)^{-1}` solves the exact same linear system as `SS-seed` (`SparseDirectImexLinear`) up to binary64 FFT rounding (`~1e-14`), preserving identical `ARK4(3)6L[2]SA` order 4/3, L-stability, and step sequence.

## 3. `CC-11` (`CAUSAL_CHART` `#11`: Residual-Implicit Retrospective Degree-3 Stage Chart)
- **Chart Transformation**: `y(t_n + theta h) = c_n(theta) + z(theta)` with `P(t) = I`, `z(0) = 0`, where `c_n(theta)` is the degree-3 Lagrange polynomial in `JetTable(1, 3)` (`R[theta]/(theta^4)`) interpolating bounded Pass 0 stage states `(y_n, U_2, U_3, y_{n+1}^{(0)})` at `(0, 83/250, 31/50, 1)`.
- **Residual-Implicit Splitting**: `z'(t) = [L(z + c_n) + N(t, c_n) - c_n']_imp + [N(t, c_n + z) - N(t, c_n)]_exp` keeps the implicit Jacobian equal to `L`, reusing the cached `(I - h gamma L)` factor (`direct_factorizations == 1`/step) while placing `L c_n + N(t, c_n)` jointly in the stage-order-2 implicit tableau `A`.
- **L-Stability**: `R_CC11(-1e12) = 6.616e-12` (`R(inf) = 0`, strictly L-stable).
- **Order & Stiff Accuracy**: Noncommuting NL2 main order `4.0076`, dense order `3.9875`; stiff PR (`-1.6e4`) endpoint gain `22.251x`, dense gain `13.893x`.
- **Outward Transformation Error Bound**: Physical reconstruction `y(theta) = c_n(theta) + z_n(theta)` is enclosed via `rodas5p_core::directed::Interval` Horner evaluation plus upward addition rounding.
