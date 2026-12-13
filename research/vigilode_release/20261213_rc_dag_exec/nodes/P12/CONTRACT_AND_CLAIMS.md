# Node P12 — Sphere r=1 (`SphereLaplacian` Spherical-Harmonic Oracle, Region-Separated Error & Spatial/Temporal Separation)

- **Node ID**: `P12` (`mode: dev`, `deps: ["S02"]`, `artifact: sphere`, `attempt_cap: 3`)
- **Operator Under Study**: Frozen radius-1 `rodas5p_integrators::mol::SphereLaplacian` (`crates/rodas5p-integrators/src/mol/sphere.rs`, SHA-256 `9bd218be23463fa82ac4443ad3051f59e837fc24c953da721b723969252fe669`)
- **Frozen Contract Test**: `crates/rodas5p-integrators/tests/mol_sphere_contracts.rs` (SHA-256 `f81d0451b2b95c14ad22346e85a2f410f9be445595cddaa57af29588028da7be`)
- **Pre-Captured Frozen Log**: `/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/logs/p12_mol_sphere_frozen.log` (SHA-256 `0c997efbc64dfc8ed6fb1fce9da7c6220d7e8e1d432c110ea219ba1af0fc2f43`, exit `101`: `3 passed; 1 failed; 0 ignored`)
- **Governance & Anti-Substitution Locks**:
  - Frozen `mol_sphere_contracts::c2_second_order_away_from_the_poles_and_first_order_pole_rings` is preserved verbatim as **`FAIL_PRESERVED`** (release blocker `B2`).
  - Opt-in radius-2 `SphereLaplacian4Fv` (`v2_r2`) is **NEVER** imported, executed, or substituted to claim `r=1` sphere `c2` passes (`r2_substitution_used = false`, statically verified by `analyze_p12.py`).
  - Zero edits to any existing worktree file; zero `cargo`, `git commit`, or `track.py --record` calls; zero access to any `*holdout*` or `*confirmatory*` path (`OQ-6` locked).

---

## 1. R1–R10 / C1–C10 Contract Correspondence

| Stage | Scope in `P12` | Evidence / Verification |
|---|---|---|
| **R1–R3** | Freeze worktree/log SHA-256 digests (`sphere.rs`, `mol_sphere_contracts.rs`, `p12_mol_sphere_frozen.log`), capture exact frozen `c2` failure (`exit 101`) alongside passing `c3`, `c4_c5_c6`, and constructor refusals, and lock analytical oracle eigenvalues $\lambda_\ell = -D \ell(\ell+1)/R^2$ ($R=2.0, D=0.5 \implies \lambda_1=-0.25, \lambda_2=-0.75, \lambda_3=-1.5$). | `raw_manifest.json`, `sphere.json#frozen_contract_status` |
| **R4–R6** | Derive closed-form discrete truncation theorems for `SphereLaplacian` (`r=1`): exact `Y10` eigenvector identity $\lambda_h = \lambda_1 \sin d / d$; exact `Y20` residual proving moving-band-boundary parity jumps on $N_t = 2^k \not\equiv 0 \pmod 6$; exact `Y11` residual separating pole ring ($k=0$), transition rings ($k=1,2$), equator interior maximum, $O(d^2\sqrt{\ln N_t})$ global $L^2$ drift, and azimuthal aspect-ratio pole law $(\frac{5}{24}-\frac{1}{3r^2})d$; and general polar-cap cancellation invariant $C(m)=(3^m-1)-2m^2$. | `analyze_p12.py#verify_analytical_theorems`, `sphere.json#analytical_verification` |
| **R7–R10** | Pre-seal discriminators separating (a) frozen sampled-band max vs area-weighted band $L^2$ vs exact cell-centre nested fixed-point refinement (`[18,54,162]`) vs divisible-by-6 ladder (`[12..192]`), (b) pole/transition/interior regions across axisymmetric ($m=0$) and non-axisymmetric ($m=1,2,3$) modes, and (c) temporal refinement vs spatial refinement on $u_t = D\Delta_S u$ with native 5th-order `RODAS5P`. | `p12_sphere.rs`, `analyze_p12.py` |
| **C1–C3** | Compile standalone native Rust study `p12_sphere.rs` via zero-lock `harness/rustc_link.sh` to external run dir `$RUN/p12_sphere` (zero edits to frozen `r=1` crate sources/tests; static guard confirming zero `v2_r2`/`SphereLaplacian4Fv` symbols). | `raw_manifest.json`, `sphere.json#r2_substitution_guard` |
| **C4–C6** | Execute `$RUN/p12_sphere` twice independently; cross-verify frozen log (`c2` max diff `2.22e-16`, `c3` max diff `0.0`, `c4-c6` max diff `0.0`); verify closed-form analytical theorems (`<4e-14` on frozen `[16..128]`, `<=1.30e-12` on `Y10/Y20` and `<=1.14e-11` on `Y11` pole ring through `nt=256`); verify exact `C3` conservation (`<=3.75e-19`), `C4-C6` JVP/CSC/FD/bandwidth/`stencil_radius=1`/weighted self-adjoint NSD certificate, constructor refusals, and native `RODAS5P` spatial-vs-temporal floor separation. | `p12_sphere_raw.json`, `p12_sphere_raw_run2.json`, `analyze_p12.py` |
| **C7–C8** | Confirm bitwise numeric determinism across both native runs (numeric payload SHA-256 `acf53e0d4fd7158a3fb7383300414af8277e8966391d14d2169b8bbbcd082369`), verify disjoint phase clocks (`sum(disjoint_phases_ns) <= total_ns`), and enforce strict finite JSON with no duplicate keys. | `sphere.json#determinism_and_clocks` |
| **C9–C10** | Emit all 5 P12 artifacts (`CONTRACT_AND_CLAIMS.md`, `sphere.json`, `raw_manifest.json`, `validation.json`, `review.json`) with 4 strictly distinct SHA-256 JSON digests, preserving frozen `c2` as `FAIL_PRESERVED` (`P12-B2-C2-FAIL-PRESERVED`) for owner scope adjudication in `J20`. | `validation.json`, `review.json` |

---

## 2. Frozen Contract Evidence Summary (`p12_mol_sphere_frozen.log`, exit `101`)

| Contract Test | Status | Key Measured Metrics (`R=2.0, D=0.5`) |
|---|---|---|
| `c2_second_order_away_from_the_poles_and_first_order_pole_rings` | **`FAIL_PRESERVED`** | `band_pass=false` (`Y10` band orders `[1.8531, 2.0226, 1.9679]`, `Y20` `[1.4895, 2.0727, 1.8962]` below `1.9`); `Y11/Y21/Y22` band PASS (`>=1.9892`); `pole_first_order_pass=true` (`Y11` pole orders `[0.9762, 0.9941, 0.9985] in [0.8, 1.2]`). |
| `c3_sphere_conserves_the_area_weighted_integral` | **PASS** | `max_defect = 3.7515e-19 <= 1e-12` across `rings in {16, 32, 64, 128}` on random and smooth fields. |
| `c4_c5_c6_sphere_jvp_structure_weights_and_certificate` | **PASS** | Bitwise `jvp == apply`, `csc_rel <= 1.41e-16`, `fd_rel <= 5.71e-11`, `outside == 0.0`, `stencil_radius == 1`, `weight_sum_rel <= 1.41e-16`, `WeightedSelfAdjointCertificate` Ok (`sym <= 1.57e-16`, `diss <= 8.35e-17 <= 1.42e-14`), `constant_mode_max == 0.0`, `random_rayleigh < 0`. |
| `sphere_constructors_refuse_invalid_input` | **PASS** | All 6 invalid inputs refused (`rings<2`, `longitudes<2`, `R<=0`, `R=inf`, `D<0`, `D=NaN`). |

Fresh native replay in `p12_sphere.rs` reproduces the frozen log with maximum discrepancy `2.22e-16` on `c2`, `0.0` on `c3`, and `0.0` on `c4_c5_c6`.

---

## 3. Exact Mathematical Root Cause of Frozen `c2` Failure & Region Separation

With $d = \Delta\theta = \pi / N_t$, $\Delta\phi = 2\pi / N_p$, $\nu = D/R^2$, and exact ring areas $A_i = R^2\Delta\phi \cdot 2\sin(d/2)\sin\theta_i$ at $\theta_i = (i + \tfrac{1}{2})d$:

1. **`Y10` Exact Eigenvector Theorem (Axisymmetric $\ell=1, m=0$)**:
   $$L_h Y_1^0 = \lambda_1 \frac{\sin d}{d} Y_1^0 \quad \text{on every cell (pole rings included)}.$$
   Hence $e_{\text{pole}}(Y_1^0) = e_{L^2}(Y_1^0) = 1 - \frac{\sin d}{d} = \frac{d^2}{6} + O(d^4)$ (strict 2nd order: `[1.9979, 1.9995, 1.9999, 2.0000]`), while the pointwise error on $[\pi/6, 5\pi/6]$ peaks strictly on the **moving band boundary** ring $\theta_{\min}^{\text{band}}(N_t) = \min\{\theta_i \ge \pi/6\}$:
   $$e_{\text{band}}(Y_1^0) = \left(1 - \frac{\sin d}{d}\right) \frac{\cos\theta_{\min}^{\text{band}}(N_t)}{\cos(d/2)}.$$
2. **`Y20` Exact Discrete Residual & Moving-Boundary Parity Jump (Axisymmetric $\ell=2, m=0$)**:
   $$(L_h Y_2^0 - \lambda_2 Y_2^0)_i = \frac{3\nu}{2}\left[\left(1 - \frac{\sin(2d)}{2d}\right) + \left(3 - \frac{\sin d + \sin(2d)}{d}\right)\cos(2\theta_i)\right] = \nu d^2\left(1 + \frac{9}{4}\cos(2\theta_i)\right) + O(d^4).$$
   The prefactor $1 + \frac{9}{4}\cos(2\theta)$ attains its band maximum at $\theta = \pi/6$ (`2.125`) with steep boundary slope $-\frac{9\sqrt{3}}{4} \approx -3.897$. On $N_t = 2^k$, $N_t \bmod 6$ alternates between $4$ ($N_t=16,64,256 \implies \theta_{\min} = \frac{\pi}{6} + \frac{5}{6}d$: `39.375°, 32.344°, 30.586°`) and $2$ ($N_t=32,128 \implies \theta_{\min} = \frac{\pi}{6} + \frac{1}{6}d$: `30.938°, 30.234°`). On every even-to-odd doubling ($16\to 32$, $64\to 128$), $\theta_{\min}$ jumps toward $\pi/6$, inflating the prefactor and depressing the apparent band order by $\approx 6.23/N_t$ (`1.4895` at `16->32`, `1.8962` at `64->128`; predicted to `1.62e-10`!). On odd-to-even doublings ($32\to 64$, $128\to 256$), $\theta_{\min}$ jumps away from $\pi/6$, yielding super-convergent orders (`2.0727`, `2.0167`).
3. **Why `Y11, Y21, Y22` Pass the Frozen Band While `Y11, Y21` Are 1st-Order on Pole & Transition Rings**:
   For $N_p = 2 N_t$ ($\Delta\phi = d$), `Y11` satisfies the exact closed-form identity on all rings $k = 0,\dots,N_t-1$:
   $$(L_h Y_1^1 - \lambda_1 Y_1^1)_{k,j} = \nu\left[\left(\frac{\sin d}{d} - \frac{2\sin(d/2)}{d}\right)\frac{1}{\sin\theta_k} + 2\left(1 - \frac{\sin d}{d}\right)\sin\theta_k\right]\cos\phi_j \approx \nu d^2\left(-\frac{1}{8\sin\theta_k} + \frac{1}{3}\sin\theta_k\right)\cos\phi_j.$$
   - **Pole ring ($k=0$, $\theta_0 = d/2$)**: relative error $\frac{1}{8}d + O(d^3)$ (**1st order**: `[0.9762, 0.9941, 0.9985, 0.9996]`). For general azimuthal aspect ratio $r = N_p / N_t$, the leading pole coefficient is $\left(\frac{5}{24} - \frac{1}{3r^2}\right)d$, which **increases** from `0.125` ($r=2$) to `0.1875` ($r=4$) and `0.2031` ($r=8$) toward `5/24 = 0.2083` — proving azimuthal refinement cannot cure the `r=1` polar-cap error.
   - **Transition rings ($k=1, 2$)**: relative error $\frac{1}{8(2k+1)}d$ — still **asymptotically 1st order** (`trans1: [0.7362, 0.9402, 0.9854, 0.9964]`; `trans2` crosses the zero of $-\frac{1}{8\sin\theta} + \frac{1}{3}\sin\theta$ near $37.8^\circ$ at coarse `nt=16` before settling to `0.9898`).
   - **Away-from-poles interior band $[\pi/6, 5\pi/6]$**: argmax lies at the **equator** ($\theta \approx 90^\circ$, interior stationary point, `is_band_boundary_ring = false` at all levels), immune to boundary quantization, giving clean 2nd order `[1.9919, 1.9980, 1.9995, 1.9999]`. Similarly `Y21` peaks strictly inside the band ($\approx 54.5^\circ$) and `Y22` peaks at the equator ($\approx 90^\circ$).
   - **Global weighted $L^2$ norm of $|m|=1$ modes**: $\int_{d/2}^{\pi/2} (d^2/\theta)^2 \sin\theta\,d\theta \sim d^4 \ln N_t \implies \|e\|_{L^2(W)} = O(d^2\sqrt{\ln N_t})$, explaining the slow logarithmic convergence `[1.8723, 1.8933, 1.9075, 1.9181]` (`Y11`) and `[1.8455, 1.8779, 1.8969, 1.9102]` (`Y21`).
4. **General Polar-Cap Cancellation Law ($C(m) = (3^m - 1) - 2m^2$)**:
   Near $\theta_0 = d/2$, $\sin^m\theta\cos(m\phi)$ yields leading polar mismatch $2^{1-m}((3^m-1) - 2m^2)d^{m-2}$:
   - $m=0$ (`Y10, Y20, Y30`): exact axisymmetric cancellation $\implies$ **2nd order** on pole/transition rings and global $L^2$.
   - $|m|=1$ (`Y11, Y21, Y31`): $C(1) = 0$ cancels $O(d^{-1})$, leaving **$O(d^1)$ 1st order** on pole/transition rings and $O(d^2\sqrt{\ln N_t})$ global $L^2$.
   - $|m|=2$ (`Y22, Y32`): $C(2) = 8 - 8 = 0$ cancels $O(1)$, leaving **$O(d^2)$ 2nd order** on pole/transition rings (`1.9995`) and global $L^2$ (`1.9999`).
   - $|m|=3$ (`Y33`): $C(3) = 26 - 18 = +8 \neq 0$, leaving **$O(d^{3-2}) = O(d^1)$ 1st order** on pole/transition rings (`[0.9489, 0.9871, 0.9968, 0.9992]`).

### Region-Separated Order Table (`pow2` `[16, 32, 64, 128, 256]` and Exact Nested `factor-3` `[18, 54, 162]`)

| Mode | Pole Ring (`16..256`) | Trans. Ring 1 (`16..256`) | Frozen Band Max (`16..256`) | Band Argmax on Boundary? | Band $L^2(W)$ (`16..256`) | Global $L^2(W)$ (`16..256`) | Exact Nested Fixed-Pt (`18,54,162`) |
|---|---|---|---|---|---|---|---|
| `Y10` | `1.998, 2.000, 2.000, 2.000` | `1.955, 1.989, 1.997, 1.999` | **`1.853`**, `2.023, 1.968, 2.005` | **Yes (all 5)** | `1.998, 2.000, 2.000, 2.000` | `1.998, 2.000, 2.000, 2.000` | **`2.0019, 2.0002`** |
| `Y20` | `1.993, 1.998, 2.000, 2.000` | `1.873, 1.969, 1.992, 1.998` | **`1.489`**, `2.073`, **`1.896`**, `2.017` | **Yes (all 5)** | `1.933, 2.025, 1.986, 2.007` | `1.993, 1.998, 2.000, 2.000` | **`2.0045, 2.0005`** |
| `Y11` | `0.976, 0.994, 0.999, 1.000` | `0.736, 0.940, 0.985, 0.996` | `1.992, 1.998, 2.000, 2.000` | No (equator) | `2.002, 1.999, 2.000, 2.000` | `1.872, 1.893, 1.908, 1.918` | **`2.0051, 2.0006`** |
| `Y21` | `0.957, 0.990, 0.997, 0.999` | `0.389, 0.876, 0.970, 0.993` | `1.994, 2.003, 2.000, 2.000` | No ($\approx 54.5^\circ$) | `2.048, 1.972, 2.013, 1.993` | `1.845, 1.878, 1.897, 1.910` | **`1.9989, 1.9999`** |
| `Y22` | `1.967, 1.992, 1.998, 2.000` | `1.673, 1.927, 1.982, 1.996` | `1.989, 1.997, 1.999, 2.000` | No (equator) | `1.998, 1.997, 2.000, 2.000` | `1.995, 1.999, 2.000, 2.000` | **`2.0153, 2.0017`** |
| `Y30` | `1.986, 1.996, 1.999, 2.000` | `1.733, 1.938, 1.985, 1.996` | `1.998, 2.008, 1.980, 2.018` | Mixed | `1.941, 2.018, 1.988, 2.005` | `1.985, 1.996, 1.999, 2.000` | **`2.0099, 2.0011`** |
| `Y31` | `0.887, 0.966, 0.995, 0.999` | `-0.852, 0.729, 0.941, 0.985` | `2.013, 1.981, 2.000, 2.001` | Coarse only | `2.037, 1.971, 2.012, 1.994` | `1.847, 1.884, 1.903, 1.915` | **`2.0114, 1.9994`** |
| `Y32` | `1.961, 1.988, 1.996, 2.000` | `1.624, 1.912, 1.978, 1.995` | `2.026, 1.986, 1.995, 1.999` | No ($\approx 60^\circ$) | `2.004, 1.991, 2.003, 1.998` | `1.990, 1.997, 1.999, 2.000` | **`2.0051, 2.0006`** |
| `Y33` | `0.949, 0.987, 0.997, 0.999` | `0.632, 0.896, 0.974, 0.993` | `1.985, 1.996, 1.999, 2.000` | No (equator) | `1.988, 1.997, 1.999, 2.000` | `1.972, 1.982, 1.984, 1.985` | **`2.0303, 2.0033`** |

On the divisible-by-6 ladder (`[12, 24, 48, 96, 192]`), removing parity oscillation yields monotone `Y10` band orders `[1.9379, 1.9709, 1.9859, 1.9931]` and `Y20` `[1.7796, 1.9030, 1.9543, 1.9778]` (coarse `12->24` still reflects monotone $\frac{1}{2}d$ boundary drift), while band $L^2(W)$ is `>= 1.9855` across all 5 core modes.

---

## 4. Spatial vs Temporal Refinement Separation (Native 5th-Order `RODAS5P`)

Integrating $u_t = D \Delta_S u$ via `mol::ode_problem(Arc::new(SphereLaplacian))` with native `integrate_rodas5p_fast_client_observed_with_atol` and `KrylovStageClient::per_stage_line(axis=0)` (periodic longitude line preconditioner):

1. **Temporal refinement at fixed spatial grids (`nt=16, 32`, $T=0.5$, `rtol = 1e-2 .. 1e-12`)**:
   - On `Y10`, `RODAS5P` matches the exact analytical semi-discrete eigenvector decay $e^{\lambda_h T} Y_1^0$ to `2.40e-15` (`nt=16`) and `1.51e-15` (`nt=32`).
   - Across `rtol = 1e-2 .. 1e-12`, temporal error vs semi-discrete plunges to `<= 2.40e-15` (e.g. `Y11` `nt=16`: `1.27e-8 -> 7.45e-11 -> 2.76e-12 -> 8.71e-14 -> 1.40e-15`), while total PDE error remains **completely frozen** at the `r=1` spatial truncation floor (`< 1e-6` relative change across 10 decades of `rtol`):
     - `nt=16`: `Y10` band `6.229269e-4`, `Y20` band `3.633603e-3`, `Y11` band `4.785081e-4` / pole `4.453851e-4`.
     - `nt=32`: `Y10` band `1.723718e-4`, `Y20` band `1.276823e-3`, `Y11` band `1.203503e-4` / pole `7.558796e-5`.
2. **Spatial refinement at tight fixed time tolerance (`rtol=1e-11, atol=1e-13`, `nt=16, 32, 64`)**:
   - Time-evolved `Y10` and `Y20` sampled-band orders STILL fail `< 1.9` on `16->32` at both short time $T=0.01$ (`Y10: 1.8531`, `Y20: 1.4898`) and $O(1)$ diffusion time $T=0.5$ (`Y10: 1.8535`, `Y20: 1.5088`), proving 5th-order time stepping cannot repair `r=1` spherical FV truncation.
   - Positive-mass time evolution ($u_0 = 1 + Y_1^1 + 0.5 Y_2^0$) preserves area-weighted mass to **0.0 relative drift** (`0.0` ULP) across all grids and horizons.

---

## 5. Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| Frozen `r=1` `mol_sphere_contracts::c2` fails (`Y10` `1.8531 < 1.9`; `Y20` `1.4895, 1.8962 < 1.9`) while `Y11` pole first-order (`[0.976, 0.999]`), `c3` conservation (`<=3.75e-19`), `c4-c6` JVP/CSC/FD/NSD, and constructor refusals PASS. | `FAIL_PRESERVED` (`c2`) / `implementation_verified` (`c3–c6`) | `p12_mol_sphere_frozen.log`, `sphere.json` |
| `c2` failure on `Y10`/`Y20` is caused strictly by moving sampled-band boundary parity oscillation on $N_t = 2^k \not\equiv 0 \pmod 6$, verified to `<4e-14` on `[16..128]` (`<=1.30e-12` through `256`). | `derived` + `implementation_verified` | `analyze_p12.py`, `sphere.json#analytical_verification` |
| `SphereLaplacian` (`r=1`) is genuinely 2nd-order pointwise away from the poles for all 9 tested harmonics `l<=3` (`[1.999, 2.030] -> [1.9994, 2.0033]` on exact nested `[18, 54, 162]`). | `derived` + `implementation_verified` | `p12_sphere.rs`, `sphere.json#exact_nested_factor3_fixed_point_18_54_162` |
| Polar-cap cancellation law $C(m)=(3^m-1)-2m^2$ governs pole & transition rings: $m=0,2$ are 2nd-order; $|m|=1$ and $m=3$ are 1st-order; azimuthal refinement worsens `Y11` pole error toward $\frac{5}{24}d$. | `derived` + `implementation_verified` | `p12_sphere.rs`, `analyze_p12.py` |
| Higher-order 5th-order `RODAS5P` time stepping reduces temporal error to `<=2.4e-15` (0.0 ULP mass drift) without moving the `r=1` spatial truncation floor or closing `c2`. | `implementation_verified` | `p12_sphere.rs`, `sphere.json#spatial_vs_temporal_separation` |
| Opt-in `r=2` `SphereLaplacian4Fv` does not close frozen `r=1` `c2` and is prohibited from substitution. | `governance_locked` (`unresolved` release scope `B2` -> `J20`) | `review.json`, `validation.json` |
