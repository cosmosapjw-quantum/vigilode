# P21 — Spatial `r=1` `c1`/`c7`/`c2` 10-Factor Separation & Algebraic Impossibility (`spatial`)

- **Disposition**: **`HALT` (`MAJOR`)** — Original frozen `r=1` contracts (`c1`, `c7`, `c2`) remain **`FAIL_PRESERVED`** (`original_contract_passed = false`, `release_qualified = false`). Opt-in `r=2` (`v2_r2`) is **NEVER** substituted (`r2_substitution_used = false`), and all 6 frozen `r=1` operator/test files are **100% untouched** vs `eeef8f42`.

## Algebraic Impossibility Proof (Why `r=1` Cannot Be Patched Under Frozen Contracts)
1. **`c1` (Cartesian `1.7849483343 < 1.9`) & `c7` (Reaction `1.3328077124 < 1.9`)**:
   - Under `stencil_radius == 1` (`c4_c5_c6` exact face sparsity), conservation (`c3`: $w_{-1}+w_0+w_1 = 0$), weighted self-adjointness (`c6`: $w_1 - w_{-1} = 0$), and 2nd-order consistency (`c1_secondary`: $(w_1 + w_{-1})/2 = 1$), the 3-point periodic stencil has **ZERO degrees of freedom** — uniquely forced to $(w_{-1}, w_0, w_1) = (1, -2, 1)$.
   - **Kernel-Verified Proofs**:
     - `mathharness` Lean 4 **`PROVED_FORMAL_KERNEL`**: `claim_id = C43e52db9ef`, `theorem_name = mh_43e52db9ef82a368`, `status = KERNEL_ACCEPTED`.
     - `mathharness` exact ideal certificate **`PROVED_EXACT_CERTIFICATE`**: `claim_id = C081bcac10a`, witness `(1, -2, 1)`.
   - Exact Python DFT of the unique `(1, -2, 1)` periodic Helmholtz operator on `g_P(x) = exp(sin(2 pi x))` yields `8->16` order **`1.7100465885`** (`< 1.9`), uniquely forcing `c1` and `c7` coarse-grid dips below `1.9`.
2. **`c2` (Sphere `1.4895 < 1.9`)**:
   - Frozen `LADDER = [16, 32, 64, 128]` has `N_t mod 6 in {4, 2, 4, 2} != 0`, causing the band boundary ring `theta_min = min{theta_i >= pi/6}` to jump between `pi/6 + (5/6)d` and `pi/6 + (1/6)d` on every doubling.
   - Exact 401-point sweep over uniform $O(d^2)$ rescaled symmetric 3-ring conductances `G_{i+1/2}(c) = G_0(1 + c d^2)` (`c in [-2, 2]`) confirms **`any_passes_1_9_for_both_Y10_and_Y20 = False`** (best min order `1.847746`).
3. **10-Factor Native Replay**: Re-compiled and re-executed `p10_cartesian.rs`, `p11_reaction.rs`, and `p12_sphere.rs` at `68767fc81d4199b4c5db0170b693eee26abc3d2b` (`0` `v2_r2` symbols), independently separating all 10 Section-10 factors (spatial, temporal, manufactured, boundary, moving pole band, conservation, weighted NSD, line solve, preconditioning, adjoint & dense reconstruction).

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| Under `stencil_radius==1`, conservation (`c3`), symmetry (`c6`), and 2nd-order consistency, the periodic stencil is uniquely `(1, -2, 1)` (`0` DOF) | `derived` (`PROVED_FORMAL_KERNEL` Lean 4 `C43e52db9ef`) | `spatial.json#c1_c7_exact_uniqueness_and_impossibility_proof` |
| Unique `(1, -2, 1)` stencil forces isolated 1D periodic `8->16` order `1.7100465885 < 1.9`; `c1` (`1.7849`) & `c7` (`1.3328`) cannot pass without changing `r=1` or frozen coarse ladder | `derived` + `numerically_checked` | `spatial.json` |
| `c2` moving-band parity jump (`1.4895 < 1.9`) persists across uniform $O(d^2)$ 3-ring conductances (`best = 1.847746`) | `derived` + `numerically_checked` | `spatial.json#c2_sphere_conductance_moving_band_proof` |
| All 6 frozen `r=1` files untouched, `0` `r=2` substitution, honest `HALT` (`MAJOR`) escalated to owner `J20` | `blocked` (owner `J20` scope adjudication) | `spatial.json#owner_j20_decision_docket_item` |
