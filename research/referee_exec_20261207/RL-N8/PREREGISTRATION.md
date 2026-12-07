# RL-N8 Preregistration — Across-Pole Fourth-Order Sphere Operator and Separable Stage Client

- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Node**: `RL-N8` (`order_index: 14` in `PLAN.json["order"]`)
- **Governance**: `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts
- `crates/rodas5p-integrators/tests/mol_{cartesian,reaction,sphere}_contracts.rs`: immutable tests with frozen thresholds; three `r = 1` contracts fail their `1.9` rule at the base (`mol_r1_closed_by_epoch_v2 = false`). `RL-N8` adds a new operator module outside `mol/**` and edits none of the frozen tests.
- `crates/rodas5p-integrators/src/mol/v2_r2/sphere_fv4.rs` (pinned Epoch-v2 delta): conservative area-weighted FV4 sphere Laplacian. Away from the poles it is fourth order, while at the pole/transition rings the truncation error drops (causing polar transition-ring `L2_W` regression on zonal `D5_sphere_diffusion_zonal_y10_adversarial`).

## 2. Scope & Invariants
- **New unpinned module**: `crates/vigilode/src/sphere_across_pole.rs` (exported from `crates/vigilode/src/lib.rs`, `#![forbid(unsafe_code)]`, full rustdocs). Zero edits to `crates/rodas5p-integrators/src/mol/**` or `crates/vigilode/src/spatial.rs`.
- **Across-pole great-circle continuation**:
  - Cell-centered latitude-longitude grid matching `SphereGrid::new(nlat, nlon, radius)` (`nlat >= 4`, `nlon >= 4` even): `theta_i = (i + 0.5) * pi / nlat`, `phi_j = (j + 0.5) * 2*pi / nlon`, row-major cell `i * nlon + j`.
  - Ghost colatitude stencils across North/South poles map directly along the great circle (`phi -> phi + pi`, i.e., `j_opp = (j + nlon/2) % nlon`): `(-1, j) -> (0, j_opp)`, `(-2, j) -> (1, j_opp)`, `(nlat, j) -> (nlat - 1, j_opp)`, `(nlat + 1, j) -> (nlat - 2, j_opp)`.
  - Uniform 4th-order centered stencils for `u_{theta theta} + cot(theta) u_theta + csc^2(theta) u_{phi phi}` divided by `radius^2`, scaled by `diffusivity`.
- **Separable Zero-Krylov Stage Client**:
  - Implements `rodas5p_integrators::StageLinearSystem` solving `(I / (h * gamma) - diff * L) x = b` via 1D `rustfft` along `phi` (mode `m` picks up exact across-pole parity `s_m = (-1)^m` and exact 4th-order periodic azimuthal symbol `lambda_phi(m) = (16 cos(m dphi) - cos(2 m dphi) - 15) / (6 dphi^2)`) and direct 5-diagonal Gaussian elimination along `theta` per Fourier mode (`0` Krylov iterations, preallocated scratch buffers).

## 3. Arms, Corpus & Thresholds (`PLAN.json` Revision 2)
- **Truncation order test**: Maximum-norm (`L_inf`) truncation error on `Y_1^0 = cos(theta)`, `Y_2^2 = sin^2(theta) cos(2 phi)`, and `Y_3^2 = sin^2(theta) cos(theta) cos(2 phi)` across grids `(16, 32) -> (32, 64) -> (64, 128)`.
  - Provisional acceptance (`ANALOGY`, `Q9`): observed `L_inf` order `>= 3.9` on every adjacent pair.
  - Kill criterion (`UNGROUNDED`, `Q9`): observed `L_inf` order `< 3.5` -> `KILLED_NEGATIVE` (`N`).
- **Stage solver & PDE corpus**: `D4_sphere_diffusion_band_y22` (`Y_2^2`, `diff = 0.2`, `t1 = 0.25`) and `D5_sphere_diffusion_zonal_y10_adversarial` (`Y_1^0`, `diff = 0.2`, `t1 = 0.25`) on `(16, 32)`, `(24, 48)`, `(32, 64)` comparing `SphereAcrossPole4` + separable stage client (`0` Krylov iterations) against `r = 1` `SphereLaplacian` and `r = 2` `SphereLaplacian4Fv` on `L_inf` and area-weighted `L2_W` error and wall time (`diagnostic_only`).
