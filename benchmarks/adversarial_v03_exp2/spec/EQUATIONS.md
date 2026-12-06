# Canonical Mathematical Specification (`VIGILODE-ADV-BENCH-20261206`)

All indices below are **0-based** (`y[0..n-1]`). Fortran uses 1-based (`y(1..n)` = `y[0..n-1]`).
All tolerances use scalar `rtol` and scalar `atol = max(atol_floor, rtol * atol_factor)` from `spec_fixtures.json` (except where a case declares vector tolerances).

## Suite A — Stiff, Nonnormal, Zero-Crossing & Multi-Regime Switching ODEs

### `A1_robertson_1e11` (n = 3, autonomous)
- `f[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2]`
- `f[1] =  0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1]`
- `f[2] =  3.0e7 * y[1] * y[1]`

### `A2_hires` (n = 8, autonomous)
- `f[0] = -1.71*y[0] + 0.43*y[1] + 8.32*y[2] + 0.0007`
- `f[1] =  1.71*y[0] - 8.75*y[1]`
- `f[2] = -10.03*y[2] + 0.43*y[3] + 0.035*y[4]`
- `f[3] =  8.32*y[1] + 1.71*y[2] - 1.12*y[3]`
- `f[4] = -1.745*y[4] + 0.43*y[5] + 0.43*y[6]`
- `f[5] = -280.0*y[5]*y[7] + 0.69*y[3] + 1.71*y[4] - 0.43*y[5] + 0.69*y[6]`
- `f[6] =  280.0*y[5]*y[7] - 1.81*y[6]`
- `f[7] = -280.0*y[5]*y[7] + 1.81*y[6]`

### `A3_oregonator` (n = 3, autonomous)
- Constants: `s = 77.27`, `w = 0.161`, `q = 8.375e-6`
- `f[0] = s * (y[1] - y[0]*y[1] + y[0] - q*y[0]*y[0])`
- `f[1] = (-y[1] - y[0]*y[1] + y[2]) / s`
- `f[2] = w * (y[0] - y[2])`

### `A4_vdp_mu10`, `A5_vdp_mu1000`, `A6_vdp_mu1e6`, `B2_midpoint_bubble_vdp50` (n = 2, autonomous)
- Standard Hairer–Wanner unscaled form with parameter `mu`:
- `f[0] = y[1]`
- `f[1] = mu * (1.0 - y[0]*y[0]) * y[1] - y[0]`

### `A7_pollution20` (n = 20, autonomous — Mazzia / Hairer–Wanner 25-reaction model)
- Rate constants (1-based `k1..k25`):
  - `k1=0.350`, `k2=0.266e2`, `k3=0.123e5`, `k4=0.860e-3`, `k5=0.820e-3`,
  - `k6=0.150e5`, `k7=0.130e-3`, `k8=0.240e5`, `k9=0.165e5`, `k10=0.900e4`,
  - `k11=0.220e-1`, `k12=0.120e5`, `k13=0.188e1`, `k14=0.163e5`, `k15=0.480e7`,
  - `k16=0.350e-3`, `k17=0.175e-1`, `k18=0.100e9`, `k19=0.444e12`, `k20=0.124e4`,
  - `k21=0.210e1`, `k22=0.578e1`, `k23=0.474e-1`, `k24=0.178e4`, `k25=0.312e1`.
- Reactions (0-based `y[0..19]` = 1-based `y1..y20`):
  - `r1=k1*y[0]`, `r2=k2*y[1]*y[3]`, `r3=k3*y[4]*y[1]`, `r4=k4*y[6]`, `r5=k5*y[6]`,
  - `r6=k6*y[6]*y[5]`, `r7=k7*y[8]`, `r8=k8*y[8]*y[5]`, `r9=k9*y[10]*y[1]`, `r10=k10*y[10]*y[0]`,
  - `r11=k11*y[12]`, `r12=k12*y[9]*y[1]`, `r13=k13*y[13]`, `r14=k14*y[0]*y[5]`, `r15=k15*y[2]`,
  - `r16=k16*y[3]`, `r17=k17*y[3]`, `r18=k18*y[15]`, `r19=k19*y[15]`, `r20=k20*y[16]*y[5]`,
  - `r21=k21*y[18]`, `r22=k22*y[18]`, `r23=k23*y[0]*y[3]`, `r24=k24*y[18]*y[0]`, `r25=k25*y[19]`.
- RHS:
  - `f[0]  = -(r1+r10+r14+r23+r24) + (r2+r3+r9+r11+r12+r22+r25)`
  - `f[1]  = -(r2+r3+r9+r12) + (r1+r21)`
  - `f[2]  = -r15 + (r1+r17+r19+r22)`
  - `f[3]  = -(r2+r16+r17+r23) + r15`
  - `f[4]  = -r3 + 2.0*r4 + r6 + r7 + r13 + r20`
  - `f[5]  = -(r6+r8+r14+r20) + (r3+2.0*r18)`
  - `f[6]  = -(r4+r5+r6) + r13`
  - `f[7]  = r4 + r5 + r6 + r7`
  - `f[8]  = -(r7+r8)`
  - `f[9]  = -r12 + r7 + r9`
  - `f[10] = -(r9+r10) + r8 + r11`
  - `f[11] = r9`
  - `f[12] = -r11 + r10`
  - `f[13] = -r13 + r12`
  - `f[14] = r14`
  - `f[15] = -(r18+r19) + r16`
  - `f[16] = -r20`
  - `f[17] = r20`
  - `f[18] = -(r21+r22+r24) + r23 + r25`
  - `f[19] = -r25 + r24`

### `A8_e5_ultrascale` (n = 4, autonomous)
- Constants: `A = 7.89e-10`, `B = 1.1e7`, `C = 1.13e3`, `M = 1.0e6`
- `f[0] = -A*y[0] - B*y[0]*y[2]`
- `f[1] =  A*y[0] - M*C*y[1]*y[2]`
- `f[2] =  A*y[0] - B*y[0]*y[2] - M*C*y[1]*y[2] + C*y[3]`
- `f[3] =  B*y[0]*y[2] - C*y[3]`

### `A9_regime_burst_oscillator` (n = 3, autonomous)
- `z = y[2]`, `w = 0.45`, centers `c in {5.0, 15.0, 25.0}`
- `g_m(z) = exp(-((z - c_m)/w)^2)`
- `sigma(z) = 1.0 + 4000.0 * sum_m g_m(z)`
- `sigma'(z) = 4000.0 * sum_m g_m(z) * (-2.0 * (z - c_m) / (w*w))`
- `f[0] = y[1]`
- `f[1] = -y[0] - sigma(z)*(y[1] - cos(z)) - sin(z) + 0.35*sin(2.3*z)`
- `f[2] = 1.0`

### `A10_kreiss_nonnormal_zerocross` (n = 16, autonomous)
- `d[i] = -0.5 - 3.0 * (i / 15.0)^2`
- `f[i] = d[i]*y[i] - 0.05*y[i]^3 + (18.0*y[i+1] if i < 15 else 0.0) + (6.0*y[i+1] if i%2==0 else -6.0*y[i-1])`

## Suite B — Adversarial Dense Output

### `B1_midpoint_bubble_prothero` (n = 2, autonomous)
- `lam = -1.0e4`
- `f[0] = lam * (y[0] - cos(y[1])) - sin(y[1])`, `f[1] = 1.0`
- Exact solution: `y(t) = [cos(t), t]`

### `B3_query_density_n64_m*`, `B4_query_density_n256_m*` (n in {64, 256}, ml = mu = 1)
- `dx = 1.0 / (n + 1)`, `inv = 1.0 / (dx * dx)`, `D = 0.05`, `r = 2.0`, Dirichlet zero ghost (`u[-1] = u[n] = 0`):
- `f[i] = D * inv * (u[i-1] - 2*u[i] + u[i+1]) + r * u[i] * (1.0 - u[i])`

## Suite C — Banded, Periodic IMEX & Sparse PDEs

### `C1_imex6_noncommuting_band_n256`, `C2_imex6_noncommuting_band_n1024` (ml = mu = 1)
- `dx = 1.0 / (n + 1)`, `x_i = (i + 1) * dx`, Dirichlet zero ghost (`u[-1] = u[n] = 0`):
- `D_plus(i)  = 0.02 + 0.08 * sin(pi * (x_i + 0.5*dx))^2`
- `D_minus(i) = 0.02 + 0.08 * sin(pi * (x_i - 0.5*dx))^2`
- `a_i = 0.5 * cos(2*pi*x_i)`
- Stiff linear part `L(u)[i] = (D_plus(i)*(u[i+1] - u[i]) - D_minus(i)*(u[i] - u[i-1])) / (dx*dx)`
- Nonstiff part `N(u)[i] = -a_i * (u[i+1] - u[i-1]) / (2*dx) + 25.0 * u[i] * (1.0 - u[i]) * (u[i] - 0.25)`
- Full `f(u)[i] = L(u)[i] + N(u)[i]`.

### `C3_periodic_burgers_react_n256` (n = 256, periodic)
- `dx = 2*pi / n`, `nu = 0.05`, `r = 4.0`, indices modulo `n`:
- Stiff linear part `L(u)[i] = nu * (u[i-1] - 2*u[i] + u[i+1]) / (dx*dx)` (exact RFFT eigenvalues `lam_k = 2*nu/dx^2 * (cos(2*pi*k/n) - 1)`)
- Nonstiff part `N(u)[i] = -u[i] * (u[i+1] - u[i-1]) / (2*dx) + r * u[i] * (1.0 - u[i])`
- Full `f(u)[i] = L(u)[i] + N(u)[i]`.

### `C4/C5/C6_brusselator_2d_sparse` (n = 2*nx*ny, NeumannZero FV)
- `dx = 1.0/nx`, `dy = 1.0/ny`, `A = 1.0`, `B = 3.0` (or reuse sequence `[2.8, 2.9, 3.0, 3.1, 3.2]`), `alpha = 0.02`.
- Cell `(ix, iy)` -> `p = iy*nx + ix`, `u = y[2*p]`, `v = y[2*p + 1]`.
- Clamped neighbors: `xm = max(ix-1, 0)`, `xp = min(ix+1, nx-1)`, `ym = max(iy-1, 0)`, `yp = min(iy+1, ny-1)`.
- `Lap(u) = (u(xm,iy) - 2*u(ix,iy) + u(xp,iy))/dx^2 + (u(ix,ym) - 2*u(ix,iy) + u(ix,yp))/dy^2`.
- `f[2*p]   = alpha * Lap(u) + A + u*u*v - (B + 1.0)*u`
- `f[2*p+1] = alpha * Lap(v) + B*u - u*u*v`

## Suite D — Same-PDE-Error Spatial (`mol::v2_r2`) & Matrix-Free Krylov Crossover

### `D1..D5` (`mol_v2_r2_factorial`)
- Canonical operators exported from VigilODE `mol` (`r=1`) and `mol::v2_r2` (`r=2`) to CSC JSON/binary under `/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/mol_operators/` so external solvers (CVODE, Julia, Fortran IRKC/RADAU5) evaluate bit-identical discrete operators.

### `D6_c5_fisher_kpp_n{200,400,800,1600}` (ml = mu = 1)
- Exact `c5_profiled_sharded_runner.rs`: `dx = 1.0/(n + 1)`, `inv = 1.0/(dx*dx)`, Dirichlet zero ghost:
- `f[i] = (u[i-1] - 2*u[i] + u[i+1]) * inv + u[i] * (1.0 - u[i])`

### `D7_adr_2d_mf_n4096` (64x64, Dirichlet zero ghost, ml = mu = 64)
- `dx = 1.0/(nx + 1)`, `dy = 1.0/(ny + 1)`, `Dx = Dy = 0.02`, `ax = 0.4`, `ay = -0.3`, `r = 4.0`.
- `p = iy*nx + ix`, zero ghost outside `[0..nx-1] x [0..ny-1]`.
- `f[p] = Dx*(u_L - 2*u + u_R)/dx^2 + Dy*(u_D - 2*u + u_U)/dy^2 - ax*(u_R - u_L)/(2*dx) - ay*(u_U - u_D)/(2*dy) + r*u*(1.0 - u)`.

## Suite E — Singular-Mass Index-1 DAEs & Adversarial Events

### `E1_robertson_dae` (n = 3, M = diag(1, 1, 0), autonomous)
- `f[0] = -0.04*y[0] + 1.0e4*y[1]*y[2]`
- `f[1] =  0.04*y[0] - 1.0e4*y[1]*y[2] - 3.0e7*y[1]*y[1]`
- `f[2] =  y[0] + y[1] + y[2] - 1.0`

### `E2_akzo_nobel_dae` (n = 6, M = diag(1, 1, 1, 1, 1, 0), autonomous)
- Constants: `k1=18.7, k2=0.58, k3=0.09, k4=0.42, K=34.4, klA=3.3, Ks=115.83, pCO2=0.9, H=737.0`
- `r1 = k1 * y[0]^4 * sqrt(max(y[1], 0.0))` (note: in Jacobian, `y[1] > 0` along trajectory; guard `max(y[1], 1e-30)`)
- `r2 = k2 * y[2] * y[3]`, `r3 = (k2 / K) * y[0] * y[4]`, `r4 = k3 * y[0] * y[3]^2`, `r5 = k4 * y[5]^2 * sqrt(max(y[1], 0.0))`
- `Fin = klA * (pCO2 / H - y[1])`
- `f[0] = -2.0*r1 + r2 - r3 - r4`
- `f[1] = -0.5*r1 - r4 - 0.5*r5 + Fin`
- `f[2] =  r1 - r2 + r3`
- `f[3] = -r2 + r3 - 2.0*r4`
- `f[4] =  r2 - r3 + r5`
- `f[5] =  Ks * y[0] * y[3] - y[5]`

### `E3_transistor_amplifier_dae` (n = 8, non-diagonal rank-5 constant M, non-autonomous)
- Standard Hairer–Wanner / Mazzia 1-transistor amplifier:
  - `Ub = 6.0`, `Uf = 0.026`, `alpha = 0.99`, `beta = 1.0e-6`, `R0 = 1000.0`, `R1..R9 = 9000.0`, `C1..C5 = (1..5)*1.0e-6`.
  - `Ue(t) = 0.1 * sin(200.0 * pi * t)`, `Ue'(t) = 20.0 * pi * cos(200.0 * pi * t)`.
  - Nonzero entries of `M` (row-major 8x8):
    - `M[0,0]=-C1, M[0,1]=C1, M[1,0]=C1, M[1,1]=-C1`
    - `M[2,2]=-C2`
    - `M[3,3]=-C3, M[3,4]=C3, M[4,3]=C3, M[4,4]=-C3`
    - `M[5,5]=-C4`
    - `M[6,6]=-C5, M[6,7]=C5, M[7,6]=C5, M[7,7]=-C5`
  - Let `g1 = beta * (exp((y[1] - y[2])/Uf) - 1.0)` and `g2 = beta * (exp((y[4] - y[5])/Uf) - 1.0)`:
    - `f[0] = (y[0] - Ue(t)) / R0`
    - `f[1] = y[1]/R1 + (y[1] - Ub)/R2 + (1.0 - alpha)*g1`
    - `f[2] = y[2]/R3 - g1`
    - `f[3] = (y[3] - Ub)/R4 + alpha*g1`
    - `f[4] = y[4]/R5 + (y[4] - Ub)/R6 + (1.0 - alpha)*g2`
    - `f[5] = y[5]/R7 - g2`
    - `f[6] = (y[6] - Ub)/R8 + alpha*g2`
    - `f[7] = y[7]/R9`
  - Note: `df/dt = [-Ue'(t)/R0, 0, 0, 0, 0, 0, 0, 0]`.
  - Consistent `yp0` for IDA: derived directly from `M * yp0 = f(0, y0)` (for `y0 = [0, 3, 3, 6, 3, 3, 6, 0]`, `f(0, y0) = [0, 0, 3/9000, 0, 0, 3/9000, 0, 0]`, so `yp0 = [0, 0, -1/(3000*C2), 0, 0, -1/(3000*C4), 0, 0]` = `[0, 0, -166.66666666666666, 0, 0, -83.33333333333333, 0, 0]`,Wait: check `M*yp0`: row 2 gives `-C2 * yp0[2] = 3/9000 = 1/3000` => `yp0[2] = -1/(3000*2e-6) = -500/3`! Row 5 gives `-C4 * yp0[5] = 1/3000` => `yp0[5] = -1/(3000*4e-6) = -250/3`! Wait: check `f[1] = 3/9000 + (3-6)/9000 = 0`, `f[4] = 3/9000 + (3-6)/9000 = 0`, `f[0]=0, f[3]=0, f[6]=0, f[7]=0`! Exact!)

### `E4_high_freq_oscillator_events` (n = 2, autonomous)
- `omega = 3.0`, `zeta = 0.05`, `f[0] = y[1]`, `f[1] = -omega^2 * y[0] - 2*zeta*omega*y[1]`.
- Event: `g(y) = y[0] - 0.25 = 0` on `t in [0, 20]`.

### `E5_grazing_double_root_events` (n = 2, autonomous)
- `f[0] = y[1]`, `f[1] = -y[0]`, `y0 = [0, 1]`, exact `y[0](t) = sin(t)` on `t in [0, 10]`.
- Event A (exact tangent touch): `g_A(y) = (y[0] - 1.0)^2 = 0` -> exact roots `pi/2, 5*pi/2`.
- Event B (sub-step double crossing): `g_B(y) = (y[0] - 1.0)*(y[0] - 0.9999) = y[0]^2 - 1.9999*y[0] + 0.9999 = 0` -> exact roots `arcsin(0.9999), pi/2, pi - arcsin(0.9999)`? Wait: `sin(t) = 1.0` is STILL tangent, whereas `g_B(y) = (y[0] - 0.99995)^2 - 0.00005^2` touches `1.0` tangentially; to have two genuine transverse roots separated by `~0.028` inside a step, set `g_B(y) = (y[0] - 0.9999) = 0`! Wait: `y[0] - 0.9999 = 0` has TWO roots around `t = pi/2` at `pi/2 +/- arccos(0.9999) = pi/2 +/- 0.014142` (`Delta t = 0.02828`) where `g_B` goes negative -> positive -> negative inside a single step (`h > 0.05`), so `g_B` has the SAME sign at both ends of a step! Both `g_A(y) = (y[0] - 1.0)^2` (quadratic tangent) and `g_B(y) = y[0] - 0.9999` (affine sub-step double crossing!) are exact `DeclaredPolynomial`s!

## Common Runner CLI & JSON Schema
Every language runner MUST accept:
- `--fixtures <spec_fixtures.json>`
- `--mode parity|solve|reuse|cold|alloc`
- `--case <case_id>`
- `--arm <arm_id>`
- `--rtol <float>`
- `--repeats <int>` (number of retained timed repeats after `--warmups <int>`)
- `--warmups <int>`
- `--wall-cap <float>`
- `--out <output.json>`
- (optional for Suite D `mol_v2_r2_factorial`) `--mol-dir <mol_operators_dir>`
And emit a single valid JSON object with fields:
`arm, language, league, case_id, rtol, atol, terminal_state, reached_t_end, t_reached, warm_single_solve_seconds, timed_samples_seconds, warmup_wall_seconds, cold_process_seconds, workspace_reuse_solve_seconds, states (N_eval x n), work (accepted_steps, rejected_steps, rhs_evals, jac_evals, jvp_evals, factorizations, linear_solves, linear_iters, output_clipped_steps), alloc_calls, alloc_bytes, events (optional), diagnostics`.
