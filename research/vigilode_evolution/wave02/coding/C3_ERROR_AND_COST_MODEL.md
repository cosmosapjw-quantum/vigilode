# Wave02 C3 — Error Model & Deterministic Cost Model

## 1. `SS-07` (`ShiftedStructureBandLinear`)
- **Algebraic Equivalence**: Solves exact `ARK4(3)6L[2]SA` shifted tridiagonal linear stages `(I - sigma L) u = b` to certified original-CSC residual `||b - (u - sigma L u)||_2 <= tol`.
- **Cost vs `SS-seed` (`SparseDirectImexLinear`)**:
  - `SS-seed`: generic CSC symbolic + numeric LU (`O(nnz)` with indirect pivot/fill bookkeeping and heap/index indirection).
  - `SS-07`: packed contiguous `3n` band factorization + `O(n)` no-pivot Thomas-style elimination via `LowRankBorderedPreconditioner(rank=0)` + `0` heap allocations after setup + `same_shift_hits` reuse.

## 2. `KT-05` (`KrylovTransportW2Linear`, `k=4`) vs `KT-pooled-0` (`k=0` pooled) & `KT-seed` (`k=0` bypass)
- **Error Model**: Exact `ARK4(3)6L[2]SA` linear stage residual certified live by `solve_gmres_into(..., Some(&x0), ...)` against `tol = clamp((1/10)*(8211/50924)*rtol, 1e-13, 1e-6) * max(||b||_2, atol)`.
- **Unconfounded Attribution**:
  - `KT-05 vs KT-seed`: total end-to-end speedup (includes `solve_gmres_into` pooled workspace vs allocating `solve_gmres` bypass).
  - `KT-05 vs KT-pooled-0`: isolates pure `k=4` physical basis/image transport (`W_sigma U = U - sigma L U`, `every-shift` QR) with identical pre-sized `GmresWorkspace::with_ls_workspace()`.
  - `KT-05 vs KT-03`: isolates raising `recycle_dimension` `2 -> 4`.

## 3. `PS-12` (`PhiSourceWorkspace`, `leja, deg=8, source_order=3`) vs `PS-seed` (`source_order=1`)
- **Separated Error Components** (never muddled into one number):
  1. `truncation_bound` (`t1`): outward polynomial remainder over verified Gershgorin `[-h*rho, -h*lambda]` using `leja_node_bounds_with_setup_work`.
  2. `divided_difference_bound` (`t2`): outward Opitz divided-difference radius `sum_j d_rad[j][k] * ||r_j||_2`.
  3. `recurrence_bound` (`t3`): outward sparse-CSC Newton recurrence defect propagated via `leja_suffix_bounds_with_setup_work`.
  4. `summation_bound` (`t4`): outward interval replay of polynomial accumulation and scaling.
  5. `source_interpolation_defect`: ODE embedded error norm `||y_{n+1} - Y_4||_wrms` (`estimator_order = 2` for `PS-12`, `estimator_order = 1` for `PS-seed`).
- **Action Admission Gate**: Reject step (transactional atomicity, `phi_truncation_rejections += 1`) whenever `t1 + t2 + t3 + t4 > 0.25 * (atol + rtol * ||y||_2)` or `h * rho > 600.0`.
- **Stiffness Budget Honesty**: `degree = 8` requires `h * rho <= ~4-12` depending on target accuracy; `IMEX-6` (`rho = 200,001.5`) will hit `max_attempts = 10,000` cleanly while `IMEX-5` (low/mid targets) and `H08` (`rho = 208`) converge cleanly.
