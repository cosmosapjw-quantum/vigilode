# Wave06 Error and Cost Model (`C3`)

## 1. Error Models by Composed Candidate

### `W6-C1` (`w6-ss03-cc02`, `SHIFTED_STRUCTURE #03 + CAUSAL_CHART CC-02`)
- **Spectral parity**: For verified periodic constant-coefficient CSC `L` on `N_0 x ... x N_{d-1}` (`d in {1, 2, 3}`), TwoSum balance verifies exact circulant/tensor-circulant match; `(I - h gamma L)^{-1}` is exact to machine precision (`< 1e-14` relative L2).
- **Affine chart accuracy**: Eliminates stage-wise stiff nonautonomous order reduction in `ARK4(3)6L[2]SA` while cutting `apply_l` evaluations from `6` to `2` per step (`3x` exact matvec reduction).
- **Refusal boundary**: Non-periodic, variable-coefficient, Dirichlet, or mismatched operators fail cleanly before step 0 (`CoreError::InvalidInput`).

### `W6-C2` (`w6-rl02-dd12`, `RESIDUAL_LIFT #02 + DENSE_DEFECT #12 + SHIFTED_STRUCTURE #03/#11`)
- **Stage equations**: 2-sweep `omega=1` original-stage RODAS5P state-unit `K` residual lift over `&mut dyn ImexStiffLinear` (`SparseDirect`, `#03` Fourier, `#11` tridiagonal band). Endpoint state `y_trial` and `WorkCounters` match `evo_wave01::ResidualLiftWorkspace` bit-for-bit on fixed-`h` steps.
- **Lazy `W_0`-double-resolvent quintic lift**: Triggered strictly on accepted steps containing interior requested output times (`t < t_q < t_next`). Computes `E_{1/2} = W_0^{-1}(0.5 h d_4(1/2))` and `E_{1/2}^{(2)} = W_0^{-1} E_{1/2}` using the already-prepared `W_0 = I - h gamma L` (`0` extra factorizations, `0` extra `J_N` JVPs). Because `(I - h gamma(L + J_N))^{-1} - (I - h gamma L)^{-1} = O(1/(h lambda^2))` for bounded `J_N`, stiff local dense order lifts `4 -> 5` (`R7` verified `4.118 -> 5.025`, `15.18x` at `h=0.05` and `42.30x` at `h=0.025` on noncommuting nonlinear PR2 with `J_N != 0`).
- **Interior control**: `interior_control = "off"` (matching official seed `rl-seed`).

### `W6-C3` (`w6-dd12-gc06`, `DENSE_DEFECT #12 + GOAL_CONSTRAINT GC-06`)
- **Permission & scope**: Strict `full_jvp_only` (`explicit_jacobian_builds == 0`, `direct_factorizations == 0`, `newton_iterations == 0`). Admits time-varying `L(t)` (`H06`/`FC06`) and nonlinear stiff `G(y)` (`H10`).
- **Discrete-stage adjoint Krylov tolerances**: `8x8` backward transpose sensitivities `omega_i` yield stage tolerances `eta_i = 1 / (8 omega_i)` (`omega_0 / omega_7 = 82177.66`), with causal multi-stage `B_dual` fallback tightening stages `k = worst_stage..8` using outward `Interval::sub_up` residual norms.
- **W-filtered midpoint control + lazy quintic lift**: Every step evaluates `E_{1/2}` via `BorrowedShiftedJvp` + `StagedGmresWorkspace` (`interior_control = "w_filtered_midpoint_1_2"`). Accepted steps with interior requested output times perform 1 lazy GMRES solve `E_{1/2}^{(2)}` and certify the Krylov lift perturbation via outward `directed::Interval` using exact upper constants:
  - `C_Q = 0.5703 >= max_{[0,1]} |2 gamma Q_stiff(theta)| = 0.57026888`
  - `C_B5 = 0.2863 >= max_{[0,1]} |B_5(theta)| = 16 / (25 sqrt(5)) = 0.28621670`
  - `B_{lift,krylov} = (C_Q (kappa + kappa^2) + C_B5 kappa^2) ||r_1||_2 + (C_Q + C_B5) kappa ||r_2||_2` (all operations outward-rounded in `Interval`).

## 2. Cost & Authority Accounting
- All timing measurements are strictly `"timing_authority": "diagnostic_only"`.
- Deterministic promotion evidence uses `WorkCounters` (`rhs_calls`, `jvp_calls`, `ft_calls`, `explicit_jacobian_builds`, `direct_factorizations`, `linear_solves`, `krylov_matvecs`, `accepted_steps`, `rejected_steps`) and `VG-1` `hot_loop_allocations == (0, 0)`.
- `max_attempts = 10_000` enforced per IVP across all drivers and CLI runners.
