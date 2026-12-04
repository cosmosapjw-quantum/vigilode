# Wave02 R4 — Typed Stage & Operator Equations

1. **`SS-07` (`SHIFTED_STRUCTURE`: `kernel="band-lowrank", rank=0`)**:
   - Exact tridiagonal extraction `L = tridiag(sub, diag, sup)` (rejecting any nonzero with `|i - j| > 1`).
   - For each new shift `sigma >= 0`, build `W = I - sigma L` and factor via `LowRankBorderedPreconditioner::refactor(n, 0, 0, &W_band, ...)`; solve via `apply_with_workspace` and certify original-CSC residual `||b - (u - sigma L u)||_2 <= tol`.
2. **`KT-05` (`KRYLOV_TRANSPORT`: `recycle_dimension=4, refresh="every-shift", inner_fraction="1/10"`)**:
   - Maintain orthonormal physical basis `U` (`k <= 4`) and exact images `V = L U`. On every shift prepare, form `C_sigma = U - sigma V` and MGS-QR `C_sigma = Q R`.
   - Stage 1 live operator mismatch check `||C_sigma alpha - W_sigma x0||_2 <= min(1e-9*scale, 0.25*tol).max(64*eps*scale)`.
   - Pass `Some(&x0)` into `solve_gmres_into` with pre-sized `GmresWorkspace::with_ls_workspace()` to certify live true residual `||b - W_sigma u||_2 <= tol`.
   - Unconfounded control `KT-pooled-0`: identical `GmresWorkspace::with_ls_workspace()` + `solve_gmres_into(..., rhs, None, ...)` with `recycle_dimension = 0`.
3. **`PS-12` (`PHI_SOURCE`: `action="leja", degree=8, source_order=3`) vs `PS-seed` (`source_order=1`)**:
   - Symmetric nonpositive Gershgorin enclosure `spec(L) in [-rho, -lambda]`; certified Opitz Newton-Leja divided differences `d_{j,k}` (`degree_cap = 8`, `k in 0..=3`) with outward truncation/DD/recurrence/summation bounds recorded separately.
   - `PS-seed`: `y_{n+1} = phi_0(hL) y_n + h phi_1(hL) N(t_n, y_n)`; embedded defect `h phi_2(hL) (N(t_n+h, y_{n+1}) - N_1)`; VoC dense `phi_0(theta h L) y_n + (theta h) phi_1(theta h L) N_1`.
   - `PS-12` (4-stage strong-stiff-order-3 VoC ETD3RK on `c = (0, 1/2, 1/2, 1)`, resolving the naive 3-stage `b2(0) != 0` order-2 defect discovered in `R7`):
     * `N_1 = N(t_n, y_n)`
     * `Y_2 = phi_0(hL/2) y_n + (h/2) phi_1(hL/2) N_1`, `N_2 = N(t_n + h/2, Y_2)` (predictor stage, `b_2 == 0` identically)
     * `Y_3 = Y_2 + (h/2) phi_2(hL/2) (N_2 - N_1)`, `N_3 = N(t_n + h/2, Y_3)` (exact `psi_{2,3}(z) == 0` for all `z`)
     * `Y_4 = phi_0(hL) y_n + h phi_1(hL) N_1 + 2 h phi_2(hL) (N_3 - N_1)` (exact `psi_{2,4}(z) == 0` for all `z`; also exact stiff-order-2 embedded readout `y_hat`), `N_4 = N(t_n + h, Y_4)`
     * `d_1 = -3 N_1 + 4 N_3 - N_4`, `d_2 = 4(N_1 - 2 N_3 + N_4)` (exact identity `d_1 = 2(N_3 - N_1) - (1/4) d_2`)
     * Main strong-stiff-order-3 readout: `y_{n+1} = Y_4 + h (phi_3(hL) - (1/4) phi_2(hL)) d_2 == phi_0(hL) y_n + h phi_1(hL) N_1 + h phi_2(hL) d_1 + h phi_3(hL) d_2` (one fused `phi_2`/`phi_3` Newton-Leja pass on `d_2`!)
     * Embedded error vector: `e_{n+1} = y_{n+1} - Y_4 = h (phi_3(hL) - (1/4) phi_2(hL)) d_2` (`estimator_order = 2`, zero extra RHS or matvec passes)
     * Continuous VoC dense output at `theta in (0, 1)`: `phi_0(theta h L) y_n + (theta h) phi_1(theta h L) N_1 + (theta^2 h) phi_2(theta h L) d_1 + (theta^3 h) phi_3(theta h L) d_2`.
