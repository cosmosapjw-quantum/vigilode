# H22 — Coupled Schur Whole-Vector Forward-Error Certification (`coupling`)

## R1–R10 / C1–C10 Mapping
- **R1–R2 (Problem & Section 4.2 Counterexample)**: In v1 `H20`, `coupled_schur_residual_accurate` bounded componentwise error solely via `|r_k| / |U_{kk}|`, assuming local diagonal pivot dominance. Section 4.2 exhibits the exact 3×3 counterexample ($\varepsilon = 2^{-24}$, $\delta = 2^{-45}$, $W = \begin{bmatrix}1&1&0\\1/2&0&1\\0&1/4&-1/2+\varepsilon\end{bmatrix}$, $\hat{x}=[0,1,0]^T$, $b=[1,\delta,1/4]^T$, scale $= 10^{-7}$):
  - Residual $r = b - W\hat{x} = [0, \delta, 0]^T$, so local $|r_1| / |U_{11}| = 2^{-44} \ll 10^{-7}$.
  - True exact correction $\Delta x = W^{-1} r = \frac{\delta}{\varepsilon}[-(1 - 2\varepsilon), 1 - 2\varepsilon, 1/2]^T \approx [-4.768\times 10^{-7}, 4.768\times 10^{-7}, 2.384\times 10^{-7}]^T$, whose exact componentwise-scaled WRMS is **`4.129530487142016`** ($\gg 1$, catastrophic failure of local-pivot acceptance!).
  - **Strict Separation (Section 4.2)**: We explicitly separate (i) the synthetic approximate candidate $\hat{x}=[0,1,0]^T$ fed directly to `coupled_schur_forward_error_certified` (which MUST refuse across `n=3, 64, 65`, both unpermuted and pivot-permuted) from (ii) the actual LU solver output on $W x = b$ (since $\kappa(W) \approx 2^{24}$ is well-conditioned in binary64, actual LU computes $x_{\text{true}}$ accurately to residual $< 10^{-13}$!).
- **R3–R6 (Comparison of Section 4.2 Alternatives A–E)**:
  - **Option A (LU iterative refinement alone)**: Estimates signed correction $\delta x = U^{-1} L^{-1} P r$ using the existing LU factors, but without a certified rounding envelope or backward-stability verification of $(L, U)$, an unstable factor can under-estimate its own error.
  - **Option B (Compensated / extended-precision residual + Higham Thm 9.4 + Skeel/LAPACK monotone bound)**: Uses IEEE-754 `mul_add` TwoProd + Knuth TwoSum (106-bit effective residual accuracy, zero heap allocs via `f64_slab[10n..12n]`), checks Higham Thm 9.4 `(L, U)` stability across all $n$ rows, forms Ogita-Rump-Oishi Thm 4.4 error envelope $\bar{r}$, propagates the **monotone nonnegative triangular upper bound** $\bar{\delta} = |U|^{-1} |L|^{-1} P \bar{r}$ alongside the signed LU correction $\delta x = U^{-1} L^{-1} P r$, and requires BOTH componentwise and global WRMS of $\max(\bar{\delta}_j, |\delta x_j|) / \text{scale}_j \le \text{CANCELLATION\_TOL} = 0.25$ in original state coordinates $j \in 0..n$.
  - **Option C (General inverse norm / Hager-Higham 1-norm estimator)**: Requires extra transpose solves and only gives normwise (not componentwise) estimates; misses componentwise scale disparities.
  - **Option D (Special-block proof only)**: Too narrow for general non-diagonal singular-mass DAEs such as E3 transistor amplifier with arbitrary row permutations.
  - **Option E (Safe refusal when certified evidence is insufficient)**: Enforced whenever ANY stage of Option B overflows, fails Higham Thm 9.4, violates componentwise/WRMS bound `0.25`, or lacks finite factors.
  - **Selected Design**: **Option B + Option E fallback** (`coupled_schur_forward_error_certified`), distinguishing (1) backward error (compensated residual & Higham Thm 9.4), (2) forward-error estimate ($\delta x$), and (3) monotone triangular amplification upper bound ($\bar{\delta}$, valid conditioned on non-singular backward-stable $LU \approx PW$ verified by Thm 9.4 and finite positive pivots).
- **Additional J10 Repairs Included**:
  - `MAJOR-J10-02` + `MINOR-J10-03`: Always populate `f64_slab[5n..6n]` (`rhs_abs_bound_quarter`) in `observe_stage_rhs_assembly` (retaining `rhs_bq_all_safe_base` fast-path skip for normal call order) and reset `rhs_bq_all_safe_base = false` on `configure_step_scales` and dimension mismatch.
  - `MINOR-J10-04`: Corrected `RESIDUAL_TOL_FACTOR = 1024.0` doc comment.
  - Zero hot-loop heap allocations: `f64_slab` is pre-sized once in `MassDenseLuClient::new` to `10 * n` for `MassStore::Diagonal` (preserving exact non-aliasing `full_alloc_bytes`) and `12 * n` for `MassStore::Dense` (where `coupled_schur_forward_error_certified` is called, guarded by `if self.f64_slab.len() < 12 * n { return false; }`).

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| Exact 3×3 counterexample has local `|r_1|/|U_11| = 2^-44` and exact correction WRMS `4.129530487142016` | `derived` | Exact rational/IEEE-754 computation |
| Synthetic `x_hat = [0,1,0]` refused by `coupled_schur_forward_error_certified` for `n=3, 64, 65`, unpermuted & pivot-swapped | `implementation_verified` | `h22_coupled_schur_3x3_counterexample_refused_unpermuted_and_permuted_and_64_65` PASS |
| Real LU solve on 3×3 $Wx=b$ returns accurate $x_{\text{true}}$ (`<1e-13` residual) across in-place (`n=3,64`) and faer (`n=65`), strictly separated from synthetic `x_hat` | `implementation_verified` | `h22_coupled_schur_3x3_exact_counterexample_refused_in_place_and_faer` PASS |
| Zero heap allocations in `coupled_schur_forward_error_certified` and hot steady loop (`0 req / 0 B`) | `implementation_verified` | `mass_dense_alloc_contracts` PASS + `H24` `cost-measurement` |
| `MAJOR-J10-02` state-machine safe across all call orders | `implementation_verified` | `h22_observe_rhs_copy_elision_state_machine_safe_across_all_call_orders` PASS |
