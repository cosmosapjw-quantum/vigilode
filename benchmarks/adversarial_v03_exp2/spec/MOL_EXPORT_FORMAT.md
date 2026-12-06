# Suite D Exported Discrete MOL Operator Format (`mol_operators/`)

To ensure exact 2x2 factorial comparison (`{r=1, r=2} x {VigilODE, External Solvers}`) on identical discrete operators, `rust_runner --mode export-mol --mol-dir <dir>` exports each discrete Suite D grid case into `<dir>/<mol_id>.json` plus little-endian binary arrays:

- `<mol_id>.json`:
  - `id`: string (e.g. `D1_r1_8x8x8`, `D1_r2_8x8x8`, `D5_r2_24x48`)
  - `base_case`: string (`D1_helmholtz_3d_pnd`, `D2_allen_cahn_2d`, `D3_gray_scott_2d`, `D4_sphere_diffusion_band_y22`, `D5_sphere_diffusion_zonal_y10_adversarial`)
  - `radius`: `1` or `2`
  - `n`: total ODE state dimension (`usize`)
  - `nnz`: number of nonzeros in linear spatial operator CSC matrix `L`
  - `t0`, `t1`: float64 endpoints
  - `t_eval`: list of float64 output times (endpoints `[t0, t1]` or 12 points)
  - `reaction_kind`: `"linear_forced"` | `"allen_cahn"` | `"gray_scott_interleaved"` | `"sphere_linear"`
  - `params`: object (`feed`, `kill`, `decay`, `rho_estimate`, etc.)
  - `has_exact`: bool (true for `D1`, `D4`, `D5`; false for `D2`, `D3` which use fine-grid PDE reference)
  - `has_forcing`: bool (true for `D1` where `f(y) = L*y + forcing`, note `-decay*y` is already folded into `L` or specified in `params.decay` — specifically, `L` ALWAYS already includes the diffusion coefficient `D` and `-decay*I` when linear, so for `"linear_forced"` `f(y) = L*y + forcing` with exact Jacobian `J = L`!)
  - For `"allen_cahn"`: `f(y) = L*y + y - y^3`, exact Jacobian `J = L + diag(1 - 3*y^2)`.
  - For `"gray_scott_interleaved"`: state is interleaved `[u_0, v_0, u_1, v_1, ...]` of length `n = 2*ncells`, `L` is already `n x n` block-diagonal CSC containing `D_u * Lap` on even indices and `D_v * Lap` on odd indices! So:
    - `f[2*p]   = (L*y)[2*p]   - u*v*v + feed*(1.0 - u)`
    - `f[2*p+1] = (L*y)[2*p+1] + u*v*v - (feed + kill)*v`
  - For `"sphere_linear"`: `f(y) = L*y` (`D` already folded into `L`), exact Jacobian `J = L`.
- Binary files (little-endian):
  - `<mol_id>.col_ptrs.i64`: `(n + 1)` signed 64-bit integers (0-based CSC column pointers)
  - `<mol_id>.row_idx.i64`: `nnz` signed 64-bit integers (0-based row indices)
  - `<mol_id>.values.f64`: `nnz` IEEE-754 float64 values (`L` in CSC)
  - `<mol_id>.y0.f64`: `n` float64 initial state
  - `<mol_id>.weights.f64`: `n` float64 quadrature weights `W` for weighted `L2_W` norm `sqrt(sum_i W[i] * e[i]^2 / sum_i W[i] * ref[i]^2)`
  - `<mol_id>.forcing.f64`: `n` float64 forcing vector (present iff `has_forcing == true`)
  - `<mol_id>.exact.f64`: `n` float64 exact PDE state at `t1` (present iff `has_exact == true`)
  - `<mol_id>.probe_y.f64`, `<mol_id>.probe_v.f64`: `n` float64 parity check vectors
  - `index.json`: list of all exported `<mol_id>` strings.
