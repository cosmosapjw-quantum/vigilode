# Wave01 R5: Exact Order, Residual-Transport, Stability & Complexity Proofs

All exact rational computations are reproducible via `PYTHONDONTWRITEBYTECODE=1 python3 -B research/vigilode_evolution/wave01/theory/run_r5_r7_checks.py` (`R7_DISCRIMINATING_CHECKS.json`).

## 1. `TRI_GARK5` (`#01, #04, #07, #10`) — Exact Order Obstructions
1. **Coupled Order-2 Obstruction (Sandu & Günther 2015, Eq. 2.9)**:
   For a partitioned GARK method to attain coupled order 2 on noncommuting `[f^q, f^r] != 0`, every ordered pair `(q, r)` must satisfy `(b^q)^T c^{q,r} = 1/2`.
   - Each wave01 `TRI_GARK5` proposal leaves 5 of the 6 off-diagonal coupling blocks identically zero (`c^{q,r} = 0 => (b^q)^T c^{q,r} = 0`, exact defect `-1/2`).
   - On the single nonzero edge `A^{q,r} = theta_{qr} P^{q,r}`, row sums equal `c_0^{q,r} = 0` and `c_i^{q,r} = theta_{qr}` for `i >= 1`, yielding `(b^q)^T c^{q,r} = theta_{qr} (1 - b_0^q) != 1/2` and violating shared-clock consistency `c_i^{q,r} = c_i^q`.
   - Confirmed empirically on the 2×2 noncommuting, nonautonomous ODE: all 4 recipes exhibit global slope **1.010–1.011** (order 1).
2. **Pure-`I` Zero-Partition Order-4 Ceiling**:
   When `f^E = f^R = 0`, partition `I` reduces to `ARK4(3)6L[2]SA`. Exact `Fraction` quadrature yields:
   - Orders 1–4: exact zero defect (`sum b_i c_i^k = 1/(k+1)` for `k=0..3`).
   - Order 5 (`k=4`): `sum b_i c_i^4 - 1/5 = 27463/3000000` (`9.154333e-03 != 0`).
   Hence no coupling of `ARK43` without replacing/lifting the `I` base can reach order 5.

## 2. `RESIDUAL_LIFT` (`#02, #05, #08, #11` + seed `sweeps=0`) — Exact Bivariate Order & Stiff PR Lift
1. **Target**: Original 8-stage RODAS5P state-unit stage system `A(K*) = b` (exact-J scalar order 5, snapshot decimal max defect `5.52e-15`; independent-W has `15` nonzero defects starting at degree `1`).
2. **Error Propagation of Finite Sweeps**:
   Let `e^(nu) = K^(nu) - K*` and `B = partial_K A|_L` (lower-triangular split-`L` operator with `B_{ii} = I - h gamma L`, `B_{ij} = -h L (alpha_{ij} + Gamma_{ij})`), while `Delta B = partial_K A - B = O(h J_N)`. Then:
   `e^(nu+1) = ((1 - omega) I - omega B^-1 Delta B) e^(nu) + O(||e^(nu)||^2)`.
   - **Under-relaxation Refutation (`omega != 1`)**: `(1 - omega) I` is `O(1)`, leaving `(1 - omega)^m e^(0)` uncancelled!
     - `#08` (`m=1, omega=3/4`): `(1-omega)^1 = 1/4`; bivariate order stays **2**, `NL2 = 1.990`, stiff `PR2 = 1.101`.
     - `#11` (`m=2, omega=1/2`): `(1-omega)^2 = 1/4`; bivariate order stays **2**, `NL2 = 1.991`, stiff `PR2 = 1.103`.
   - **Full Relaxation (`omega = 1`)**: `(1 - omega) = 0` identically, so each sweep multiplies stage error by `-B^-1 Delta B = O(h (I - h gamma L)^-1 J_N)`:
     - Seed (`m=0`): bivariate order **2**, `NL2 = 1.996`, stiff `PR2 = 1.106`.
     - `#05` (`m=1, omega=1`): bivariate order **2** (`deg3` reduced from `0.036` to `0.014`), `NL2 = 1.977`, stiff `PR2 = 1.915`.
     - `#02` (`m=2, omega=1`): **`deg2 == 0`, `deg3 == 0`** -> bivariate order **3**, `NL2 = 3.030`, stiff **`PR2 = 4.423`** (+3.3 orders over seed!), and pure-`L` (`N=0`) preserves exact RODAS5P order 5 (`defect = 5.52e-15`).
3. **Stability & Regime Boundary**:
   Contraction requires `rho(B^-1 Delta B) < 1`, i.e., `h gamma ||(I - h gamma L)^-1 J_N|| < 1`. In stiff nonlinear coupling (`H10`, where `||h J_N|| >> 1`), finite sweeps can diverge and MUST be explicitly guarded/rejected without corrupting accepted state.
   Main (`b`), embedded (`btilde`), and quartic dense (`dense_d`) readouts remain distinct; finite sweeps `m=2` define an order-3 (nonstiff-`N`) / order-5 (pure-`L`) method, NOT general order-5 RODAS5P.

## 3. `KRYLOV_TRANSPORT` (`#03, #06, #09, #12` + seed `recycle_dimension=0`)
1. **Stage-to-Output Sensitivity (`inner_fraction`)**:
   In `ARK4(3)6L[2]SA` (`gamma = 1/4`), exact stage residual `r_i = b_i - W_sigma u_i` perturbs stage state by `delta u_i = W_sigma^-1 r_i` and stage increment `h k_{I,i}` by `delta u_i / gamma`, hence endpoint perturbation satisfies:
   `||delta y_{n+1}||_2 <= (||b||_1 / gamma) max_i ||W_sigma^-1||_2 ||r_i||_2`.
   Exact `Fraction` values: `||b||_1 = 12731/8211`, so `c_sens = gamma / ||b||_1 = 8211/50924 (~0.161240)`.
   - Seed / `#03` / `#12` / `#09` (`eta = 1/10`): `eta * c_sens = 0.016124`.
   - `#06` (`eta = 1/5`): `eta * c_sens = 0.032248`.
   - Under dissipative `Re<Lv, v> <= 0` and `sigma >= 0`, `||(I - sigma L)^-1||_2 <= 1`, bounding inner residual contribution to `<= eta * rtol`; for nonnormal `L`, live residual check + adaptive outer error controller enforce actual requested-time accuracy.
2. **Physical Image Transport & Zero-Dimension Bypass**:
   - `recycle_dimension = 0` (`seed`, `#06`): `GcrodrConfig.recycle_dim = 0` is illegal; explicit `solve_gmres` bypass carries `0` vectors, `0` refreshes, and charges full setup/workspace cost.
   - `recycle_dimension = k > 0` (`#03` `k=2`, `#12` `k=4`, `#09` `k=8`): exact identity `W_sigma U = U - sigma (L U)` verified to exact `0` defect on 4-site periodic stencil; mutated `L'` without invalidation yields exact nonzero defect `['1', '-1', '1', '-1']` and is refused via epoch/live-residual guards.
   - **Complexity Trade-Off (`R7` 20-shift sequence)**: `every-shift` QR costs `O(n k^2)` orthogonalization per shift. While `k=8` (`#09`) minimizes matvecs (`1141+761`), its net vector-op cost (`79,170 n` flops) is **worse** than `seed` (`72,325 n`). Among positive-`k`, **`#03` (`k=2`)** achieves the lowest total flop cost (`73,121 n` vs `73,958 n` for `#12` `k=4`), and **`#06` (`k=0, eta=1/5`)** achieves the lowest overall cost (`67,128 n`).
