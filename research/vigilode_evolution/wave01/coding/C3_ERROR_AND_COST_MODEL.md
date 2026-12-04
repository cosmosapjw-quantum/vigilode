# Wave01 C3: Error Budgets & Full-Cost Accounting Model

## 1. Error Decomposition
1. **Discretization & Sweep Error (`RESIDUAL_LIFT`)**:
   - Original 8-stage RODAS5P target has exact-J classical order 5 (`raw_stage_allowance` bounds exact vs IEEE-754 snapshot coefficient discrepancy `d_gamma_max`, `d_alpha_max`).
   - `RL-seed` (`sweeps=0`, `W_0=L`) carries classical order 2 (`NL2`) and stiff PR2 order ~1.11.
   - `RL-02` (`sweeps=2, omega=1`) annihilates degree-3 bivariate defects, achieving classical order 3 (`NL2`), stiff PR2 order ~4.42, and pure-`L` (`N=0`) exact order 5.
   - Adaptive error estimate uses distinct RODAS5P embedded map `btilde` (`estimator_order = 4` for `sweeps >= 2, omega = 1`, `3` for `sweeps = 1, omega = 1`, `2` for `sweeps = 0` seed / under-relaxed sweeps per R7 `embedded_leading_power = 2`).
2. **Inner Linear Residual Transport (`KRYLOV_TRANSPORT`)**:
   - For `ARK4(3)6L[2]SA`, exact stage-to-endpoint sensitivity is `c_sens = gamma / ||b||_1 = 0.16124028...`.
   - `inner_fraction` `eta in {1/10, 1/5}` sets `linear_rtol_factor = eta * c_sens` (`0.016124` for `seed`/`#03`, `0.032248` for `#06`), actively controlling stage linear tolerance `tol_i = clamp(linear_rtol_factor * rtol, 1e-13, 1e-6) * max(||b_i||_2, atol)`.
   - Every shifted solve enforces `||b_i - W_sigma u_i||_2 <= tol_i` (with live operator verification on carried-image projections so stale-operator faults are detected and recovered).
3. **Dense Output & Observed Error Metric**:
   - Both consumers emit requested-time samples directly (`retained_segments = 0`, zero output step clipping) using their native continuous extensions (RODAS5P quartic `dense_d`, ARK43 cubic `dense_d1/d2/d3`).
   - Primary accuracy metric: requested-time max relative-`L2` (`1e-30` norm floor) with independent reference disagreement proxy `d <= target / 100`, `E + d <= target`, `min(E - d) > 0`, `max(E + d) / min(E - d) <= 1.25`.

## 2. Full-Cost Accounting Model
- **`fresh` lifecycle**: `solver_seconds = caller_setup + integration_api + post_output` (includes backend/workspace allocation, CSC symbolic/numeric setup for direct controls, GMRES/transport scratch allocation).
- **`reuse` lifecycle**: primes backend/workspace once with a full validated solve, then measures `integration_api + post_output` on the identical backend/workspace instance.
- **Deterministic `WorkCounters` (Promotion Authority)**: tracks `rhs_calls`, `jvp_calls`, `linear_matvecs`, `linear_solves`, `linear_iterations`, `direct_factorizations`, `orthogonalization_inner_products`, `orthogonalization_vector_updates`, `accepted_steps`, `rejected_steps`, plus `KrylovTransportStats` / `ResidualLiftStats`.
- **Separated Audits**: Callback timing (`callbacks` mode) and global allocator auditing (`allocation` mode via `rdi_evo_wave01_alloc`) run in separate invocations outside plain timing blocks, checked for exact `vector_sha256` and `WorkCounters` parity.
- **Single-Host Wall Timing**: explicitly labeled `"timing_authority": "diagnostic_only"`, measured on `taskset -c 0` with `1` numerical thread (`3` warmups + `15` alternating `AB/BA` blocks, `10000`-draw bootstrap `seed = 20261204`).
