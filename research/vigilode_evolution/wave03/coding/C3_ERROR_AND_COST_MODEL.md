# Wave03 C3: Error Decomposition & Full-Cost Model

## 1. `DENSE_DEFECT` (`DD-08` vs `DD-seed` vs `DD-off`)
- **Error components**: (a) RODAS5P endpoint embedded error `eta_emb` (`u_7`), (b) interior continuous-extension error `p(theta) - y(t_n + h theta)`, sampled via `W`-filtered local defect `E_theta = (I - h gamma J_0)^{-1} h omega_theta d(theta)` at `theta in {1/3, 2/3}` (`DD-08`) vs `{1/2}` (`DD-seed`) vs none (`DD-off`), (c) quartic interpolation evaluation roundoff at requested `OutputSchedule` points, (d) linear solve rounding of `SparseLuStageClient`.
- **Full-cost model**:
  - Setup (`fresh` charged per IVP; `reuse` amortized): CPR column colouring + symbolic sparse LU (`SparseLuStageClient::with_path`).
  - Per embedded-accepted attempt: `0` extra factorizations, `0` extra Jacobian builds; `DD-off` adds `0` RHS / `0` backsolves; `DD-seed` adds `+1` RHS / `+1` backsolve; `DD-08` adds `+2` RHS / `+2` backsolves (`+25%` backsolves over the 8 stages, `+12.5%` over `DD-seed`).
  - Storage: `storage = "requested"` retains `0` dense segments (`O(q * n)` preallocated output buffer only vs `O(m * 8 * n)` `FastDenseSegments`).

## 2. `PHI_SOURCE` (`PS-03` vs `PS-seed` vs `PS-12`)
- **Error components (all 5 tracked separately)**: (a) source interpolation defect `||e_2||_2 = ||h phi_2(hL)(N_2 - N_1)||_2`, (b) certified Leja truncation bound, (c) Opitz divided-difference outward bound, (d) recurrence roundoff bound, (e) summation roundoff bound.
- **Full-cost model**:
  - Per step: `PS-03` executes **2** sparse certified Newton-Leja `phi` actions and **2** `N` evaluations — **identical per-step cost to `PS-seed`** and **50% fewer `phi` actions than 4-stage `PS-12`** (`2` vs `4`), while lifting global/stiff/dense order from `1` to `2`.

## 3. `RESIDUAL_LIFT` (`RL-04` vs `RL-seed` vs `RL-02`)
- **Error components**: Predictor `W_0 = L` stage error `O(h^2)` contracted once by `-B^{-1} Delta B` (`sweeps = 1, omega = 1`), preserving exact order-5 in pure-`L` limit (`N = 0`) and lifting stiff `PR2` order from `~1.11` (`RL-seed`) to `~1.92` (`RL-04`).
- **Full-cost model**: Per attempt: `16` shifted backsolves + `15` `J_N` JVPs + `16` `N` evaluations (`2x` `RL-seed`, **33% fewer backsolves and 50% fewer `J_N` JVPs than `RL-02`**'s `24` backsolves / `30` JVPs).
