# Wave02 R3 — Strict Separation of Assumptions & Domains

1. **Original-Algebra-Preserving vs New Discretization**:
   - `SS-07` (`SHIFTED_STRUCTURE`) and `KT-05` / `KT-pooled-0` / `KT-seed` (`KRYLOV_TRANSPORT`) preserve the **exact `ARK4(3)6L[2]SA` stage equations, controller, and cubic dense output** (`derivative_permission = "forbidden"`, fixed linear `L`).
   - `PS-12` and `PS-seed` (`PHI_SOURCE`) define a **distinct Variation-of-Constants exponential integrator** (`ETD3RK` order 3 vs `ETD1` order 1, `derivative_permission = "forbidden"`, requiring **symmetric nonpositive** `L == L^T` with Gershgorin `spec(L) in [-rho, -lambda]`).
2. **Domain Boundaries (Explicit Typed Refusal, Never Silent Fallback)**:
   - `SS-07` (`band-lowrank, rank=0`): admits ONLY square `2 <= n <= 8192` CSC matrices with `|i - j| <= 1` and strict row diagonal dominance of `I - sigma L`. Refuses cyclic periodic (`IMEX-5`, `H07`), 2D stencils (`H08`, `H09`), time-varying `L(t)` (`H06`), and nonlinear `G(y)` (`H10`).
   - `KT-05` / `KT-pooled-0` / `KT-seed`: admits immutable time-independent `L` (`n <= 8192`); refuses `H06` and `H10`.
   - `PS-12` / `PS-seed`: admits ONLY symmetric nonpositive `L == L^T` with Gershgorin `lambda >= 0`; refuses non-symmetric `NC2, NL2, PR2, H05`, time-varying `H06`, and nonlinear `H10`.
3. **Unconfounded Attribution Separation**:
   - `KT-05` vs `KT-seed` mixes physical transport (`k=4`) with `solve_gmres_into` vs `solve_gmres` workspace/QR differences.
   - `KT-05` vs `KT-pooled-0` isolates pure `k=4` physical image transport (`W_sigma U = U - sigma L U`) on identical pre-sized `GmresWorkspace::with_ls_workspace()`.
