# Wave03 R5: Exact Order, Defect-Transport, Stability & Complexity Proofs

All exact `Fraction` and numerical checks are reproducible via `run_w3_r5_r7_checks.py` (`R7_DISCRIMINATING_CHECKS.json`).

## 1. `DENSE_DEFECT` (`DD-seed`, `#08 DD-08`, `#11`, `#02`, `#05`)
1. **Exact Quartic Derivative**: For RODAS5P's quartic `p(theta) = (1-theta) y_n + theta(y_{n+1} + (1-theta)(d_0 + theta(d_1 + theta d_2)))` (`Delta = y_{n+1} - y_n`, `d_r = sum_j H_{r,j} U_j`), expanding in `theta` yields:
   `h p'_t(theta) = Delta + (1 - 2 theta) d_0 + (2 theta - 3 theta^2) d_1 + (3 theta^2 - 4 theta^3) d_2`.
   - At `theta = 1/2`: `Delta + (1/4)(d_1 + d_2)` (matches `rodas5p_fast_dense.rs:954` identically).
   - At `theta = 1/3`: `Delta + (1/3) d_0 + (1/3) d_1 + (5/27) d_2`.
   - At `theta = 2/3`: `Delta - (1/3) d_0 + 0*d_1 + (4/27) d_2`.
2. **Midpoint Blindness Elimination**: On `p(theta) = theta^2 (1 - theta)^2` (`f = 0`), `p'(1/2) = 0` (`DD-seed = 0`, true error `1/16 = 0.0625`), while `DD-08` at `{1/3, 2/3}` with `omega_k = 1/2` gives `|(1/2) p'(1/3)| = |(1/2) p'(2/3)| = 2/27 = 0.074074 > 1/16`.
3. **Stiff Stability of `W`-Filter vs Unfiltered `#02`**: On `y' = lambda y` with constant defect `d`, `R_W(z) = z / [2(1 - gamma z) expm1(z/2)] -> 1/(2 gamma) = 2.359185` as `z -> -inf`, whereas unfiltered `#02` gives `R_unfiltered(z) = z / (2 expm1(z/2)) -> +inf` (`500.0` at `z = -1000`), causing stiff step collapse.
4. **Non-Certificate Boundary**: Exact quartic `q(theta) = (2/9) theta - (13/18) theta^2 + theta^3 - (1/2) theta^4` satisfies `q(0) = q(1) = 0` and `q'(1/3) = q'(1/2) = q'(2/3) = 0` while `q(1/2) = 7/288 != 0`, proving finite probes remain an adaptive estimator, never a global certificate.

## 2. `PHI_SOURCE` (`PS-seed`, `#03 PS-03`, `#06`, `#09`, `#12`)
1. **Strong Stiff Order-2 Proof (`PS-03`)**: On `c = (0, 1)`, `a_{21}(z) = phi_1(z)`, `b_1(z) = phi_1(z) - phi_2(z)`, `b_2(z) = phi_2(z)` satisfy ALL Hochbruck-Ostermann (2005) strong stiff order-2 conditions identically for every matrix `z = hL` and noncommuting `J_N`: `psi_{1,2}(z) = a_{21}(z) - c_2 phi_1(c_2 z) == 0`, `b_1(z) + b_2(z) == phi_1(z)`, `b_2(z) c_2 == phi_2(z)`.
   - Multiscale stiff HO05 (`L = diag(-1, -1e5)`): `PS-03` end = `2.000`, dense = `2.066` (vs `PS-seed` `1.005`); `L=0` end/dense = `2.000` / `2.002`.
   - Purely ultra-stiff `L = diag(-1e5, -2.5e5)`: `h^3 [phi_3(hL) - (1/2) phi_2(hL)] = O(h / |lambda|^2)` super-damps endpoint error to `6.033e-13` (`19,300x` below `PS-seed`'s `1.166e-08`), and on stiff Prothero-Robinson `O(|lambda|)` forcing to `1.720e-08` (`150,000x` below `PS-seed`'s `2.593e-03`) with dense interior slope `2.001`.
   - Cost: **2** `phi` actions/step (identical to `PS-seed`, 50% fewer than `PS-12`'s 4 `phi` actions/step).
2. **Refutation of `#06` (`deg=12, order=1`) & `#12` (`deg=16, order=1`)**: Both stay capped at global/stiff order 1 while still requiring `~19,898` and `~12,971 > 10,000` steps on `IMEX-6` (`rho = 199,646.8`).

## 3. `RESIDUAL_LIFT` (`RL-seed`, `#04 RL-04`, `#01 RL-02`, `#07`, `#10`)
1. **Error Recursion**: `e^(nu+1) = ((1 - omega) I - omega B^-1 Delta B) e^(nu) + O(||e^(nu)||^2)`.
   - Under-relaxed `#07` (`m=1, omega=1/2`) leaves `1/2` of predictor defect; `#10` (`m=2, omega=3/4`) leaves `1/16`.
   - Full-relaxation `#04` (`RL-04`, `m=1, omega=1`) cancels `O(1)` term completely at `16` backsolves + `15` `J_N` JVPs/attempt (vs `24` backsolves + `30` JVPs for `RL-02` `m=2`).
   - Stiff `PR2` slopes: `RL-seed = 1.106`, `#04 RL-04 = 1.915`, `#01 RL-02 = 4.424`, `#07 (omega=1/2) = 1.104`, `#10 (omega=3/4) = 1.095`.
