# Node P10 — Cartesian `r=1` (`cartesian`: Frozen Contract Preservation, Exact Algebraic Proof & Space-Time Separation)

- **Node ID**: `P10` (`mode: dev`, `deps: ["S02"]`, `artifact: cartesian`, `attempt_cap: 3`)
- **Release Posture**: `0.3.0-exp.2 HOLD`
- **Frozen `r=1` Status**: **`FAIL_PRESERVED`** (`mol_cartesian_contracts::c1_helmholtz_solution_converges_at_second_order_for_every_boundary` exits `101` with `min_order = 1.7849483342823311 < 1.9`).
- **Governance Locks Enforced**:
  - Frozen `r=1` operator (`crates/rodas5p-integrators/src/mol/cartesian.rs`) and test suite (`crates/rodas5p-integrators/tests/mol_cartesian_contracts.rs`) are **untouched** (zero repository edits outside `$OUT`).
  - Opt-in `r=2` (`mol::v2_r2`) results are **NOT substituted** as closing the frozen `r=1` failure.
  - Zero access to any `*holdout*` or `*confirmatory*` path (`OQ-6 LOCKED`).

---

## R1–R10 / C1–C10 Contract Correspondence

| Stage | Scope in `P10` | Evidence / Verification |
|---|---|---|
| R1–R3 | Freeze `r=1` source digests (`cartesian.rs`, `mol_cartesian_contracts.rs`) and read pre-captured frozen logs (`p10_mol_cartesian_frozen.log`, exit `101`; `p10_c1_secondary.log`, exit `0`). Extract all `V11_QUAL` metrics for `c1`, `c1_secondary`, `c3`, `c4_c5_c6`. | `cartesian.json`, `raw_manifest.json` |
| R4–R6 | Derive exact rational (`fractions.Fraction`) Taylor proofs for (i) `DirichletZero` ghost reflection $u_{-1} = -u_0$ truncation $\tau_0 = -\frac{1}{4} u''(0) + \frac{5}{64} h^2 u^{(4)}(0) + \frac{1}{24} h^3 u^{(5)}(0)$ and exact-data boundary flux error $+\frac{1}{4} h u''(0)$, (ii) 1D discrete Dirichlet Green's-function supraconvergence $v_i = \frac{h^2}{2}(1 - x_i/L)$ and exact $O(h)$ solved-flux cancellation, (iii) `NeumannZero` asymmetric $\tau_0 = +\frac{1}{24} h u'''(0)$, and (iv) `Periodic` dispersion symbol $-1 + \frac{\theta^2}{12} - \frac{\theta^4}{360} + \frac{\theta^6}{20160}$ + independent Python DFT verification of coarse `N=8 -> 16` order `< 1.9`. | `analyze_p10.py#exact_rational_proofs`, `cartesian.json` |
| R7–R10 | Define space-time separation protocol: fix spatial grids (`1D-D N=32,64`, `1D-P N=32`, `1D-N N=32`, `2D-DD 16x16`) and sweep both fixed-step (`integrate_fixed`) and adaptive (`integrate_rodas5p_fast_observed`, `rtol = 1e-3..1e-11`) RODAS5P to prove temporal order $\ge 4.8$ cannot eliminate the `r=1` spatial error floor or Dirichlet boundary truncation/flux defects; perform 3D anisotropic `[P,N,D]` axis-by-axis ablation. | `p10_cartesian.rs`, `cartesian.json` |
| C1–C4 | Compile standalone native Rust study `p10_cartesian.rs` via `harness/rustc_link.sh` (zero Cargo locks) to `$RUN/p10_cartesian` and execute across 1D/2D/3D steady Helmholtz (`N=16..256`, 3D extended to `64^3` and `[64,64,32]`), parabolic PDEs (`1D` direct RODAS5P + `2D/3D` matrix-free GMRES RODAS5P), fixed-grid temporal refinement, and independent `c1_secondary`/`c3`/`c4`/`c5`/`c6` regression. | `$RUN/p10_cartesian_raw.json` (`113 KiB`) |
| C5–C7 | Run `analyze_p10.py` (assertions enabled) to cross-check every Rust convergence order (`< 1e-12`), verify agreement with frozen logs (`< 1e-10`), confirm `DirichletZero` `N=256` $O(h^2)$ residual matches $\frac{5}{64} h^2 g_D^{(4)}(0)$ to `0.0247%`, confirm RODAS5P temporal order $\ge 4.8$ across all 5 grids, and verify static (`1.25e-18`) and dynamic RODAS5P (`7.02e-16`) conservation plus `C4`/`C5`/`C6` certificates. | `validation.json` |
| C8–C10 | Emit 4 non-empty strict JSON artifacts with 4 distinct SHA-256 digests; preserve `FAIL_PRESERVED` disposition for frozen `r=1` `c1` without `r=2` substitution; document exact handoff to `P20` and `J20`. | `cartesian.json`, `raw_manifest.json`, `validation.json`, `review.json` |

---

## Exact Frozen Log Extraction (`V11_QUAL`)

- **Suite**: `mol_cartesian_contracts` (`p10_mol_cartesian_frozen.log`, exit `101`: `4 passed; 1 failed`)
  - **`c1_helmholtz_solution_converges_at_second_order_for_every_boundary`**: **`FAIL_PRESERVED`** (`rule: every consecutive order >= 1.9`, `min_order = 1.7849483342823311`, 9/11 passing, 2/11 failing):
    1. `3D ["P","P","P"]`, `cells = [8,8,8] -> [16,16,16] -> [32,32,32]`:
       - Errors: `[0.08491466995120063, 0.02464107987947439, 0.0063042856034745435]`
       - Consecutive orders: **`[1.7849483342823311, 1.966660682702479]`** (fails on coarse `8 -> 16`; extended `32 -> 64` recovers to `1.9925`).
    2. `3D-anisotropic-box ["P","N","D"]`, `cells = [8,8,4] -> [16,16,8] -> [32,32,16]`, `lengths = [1.0, 2.0, 0.5]`, `D = [1.0, 0.5, 0.1]`:
       - Errors: `[0.07138517379846869, 0.019594121708386994, 0.004911796369436344]`
       - Consecutive orders: **`[1.8652035610118043, 1.9960982500810764]`** (fails on coarse `[8,8,4] -> [16,16,8]`; extended `[32,32,16] -> [64,64,32]` reaches `1.9978`).
  - **`c1_secondary_eigenvectors_are_exact_and_periodic_truncation_is_second_order`** (`p10_c1_secondary.log`, exit `0`): **`PASS`**
    - 6/6 discrete eigenvectors exact: max relative defect **`4.5439537304958115e-14`** (`<= 1e-10`).
    - Periodic truncation orders: `2D-PP (16..128) = [1.8780, 1.9696, 1.9924]`, `3D-PPP (8..32) = [1.4840, 1.8780]` (extended `32 -> 64`: `1.9696`).
  - **`c3_cartesian_conservation`**: **`PASS`** (`max_defect = 1.2536487379935408e-18 <= 1e-12`, 40/40 closed `P`/`N` rows).
  - **`c4_c5_c6_cartesian`**: **`PASS`** (10/10 configs: bitwise JVP, CSC `<= 1.88e-16`, FD `<= 9.37e-11`, `stencil_radius = 1`, `SpatialOrder::Second`, weighted self-adjoint NSD certificate `Ok`).
  - **`constructors_refuse_invalid_input`**: **`PASS`**.

---

## Space-Time Error Separation Summary (`T = 0.25`, `phi(t) = exp(-0.5 t) + 0.3 sin(2 pi t)`)

| Fixed Grid | Spatial Floor $\|u_{h,\text{ref}}(T) - u_{\text{exact}}(T)\|_\infty$ | RODAS5P Fixed-Step Orders (`4->8->16->32->64`) | Pure Temp Error (`rtol=1e-11`) | Total / Spatial Floor (`rtol=1e-11`) | Exact RHS Truncation at $T$ |
|---|---:|---|---:|---:|---:|
| `1D-D (N=32)` | `2.7433e-03` | `[5.0192, 5.0492, 5.0906, 5.0823]` | `1.149e-12` | `1.000000` | `5.0764` ($O(1)$) |
| `1D-D (N=64)` | `6.8523e-04` | `[4.9680, 5.0517, 5.0801, 5.0794]` | `1.172e-12` | `1.000000` | `5.0559` ($O(1)$) |
| `1D-P (N=32)` | `1.0230e-02` | `[4.2366, 4.6748, 4.8792, 5.0151]` | `2.616e-12` | `1.000000` | `1.5553` ($O(h^2)$) |
| `1D-N (N=32)` | `2.4724e-03` | `[4.8800, 5.0090, 5.0635, 5.0681]` | `3.757e-12` | `1.000000` | `1.0072e-01` ($O(h^2)$) |
| `2D-DD (16x16)` | `1.8552e-02` | `[4.9253, 5.1302, 5.1558, 5.0957]` | `2.015e-12` | `1.000000` | `8.9504` ($O(1)$) |

---

## Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| Frozen `r=1` `c1_helmholtz_solution_converges_at_second_order_for_every_boundary` fails (exit `101`, `min_order = 1.7849483342823311 < 1.9`) on `3D [P,P,P]` (`8->16`: `1.7849`) and `3D-anisotropic-box [P,N,D]` (`[8,8,4]->[16,16,8]`: `1.8652`), while 9/11 cases and fine transitions (`1.9667/1.9925`, `1.9961/1.9978`) exceed `1.9`. | `FAIL_PRESERVED` + `implementation_verified` | `p10_mol_cartesian_frozen.log`, `p10_cartesian.rs`, `cartesian.json` |
| Isolated 1D periodic Helmholtz error on $g_P(x)=\exp(\sin(2\pi x))$ already converges at `1.7921 < 1.9` on `8->16` (independently confirmed by exact Python DFT and Rust CG), proving coarse pre-asymptotic `r=1` dispersion drives `3D-PPP` (`1.7849`) and jointly with coarse `N_z=4` Dirichlet drives `3D-anisotropic-box [P,N,D]` (`1.8652`). | `derived` + `implementation_verified` | `analyze_p10.py`, `p10_cartesian.rs` (`anisotropic_3d_pnd_axis_ablation`) |
| Cell-centered `DirichletZero` ghost reflection $u_{-1} = -u_0$ yields exact boundary truncation $\tau_0 = -\frac{1}{4} u''(0) + \frac{5}{64} h^2 u^{(4)}(0) + \frac{1}{24} h^3 u^{(5)}(0) + O(h^4)$: $O(1)$ in $L_\infty$, $O(h^{1/2})$ in $L_{2,W}$, $O(h)$ in $L_{1,W}$, and exact-data boundary flux error $+\frac{1}{4} h u''(0) = O(h)$ whenever $u''|_{\partial\Omega} \neq 0$ (confirmed to `0.0247%` on the $O(h^2)$ term at `N=256`, and absent on eigenfunction $\sin(\pi x)$ where $u''|_{\partial\Omega}=0$). | `derived` + `implementation_verified` | `analyze_p10.py`, `p10_cartesian.rs` (`1D-D`, `1D-D-eigenfunction`) |
| Exact 1D discrete Dirichlet Green's function $v_i = \frac{h^2}{2}(1 - x_i/L)$ (proved in `Fraction` for `N=4,8,16,32`) damps the $O(1)$ boundary truncation by $O(h^2)$, producing $O(h^2)$ supraconvergent state accuracy and exact leading cancellation $-\frac{1}{8} + \frac{1}{8} = 0$ in solved boundary flux, while boundary operator/initial-derivative defects remain $O(1)$. | `derived` + `implementation_verified` | `analyze_p10.py`, `p10_cartesian.rs` |
| Cell-centered `NeumannZero` ghost reflection $u_{-1} = u_0$ has exact leading boundary truncation $\tau_0 = +\frac{1}{24} h u'''(0) + \frac{1}{12} h^2 u^{(4)}(0) + O(h^3)$ ($O(h)$ for asymmetric $x^3(1-x)^2$; $O(h^2)$ for even $\exp(\cos(\pi x))$). | `derived` + `implementation_verified` | `analyze_p10.py`, `p10_cartesian.rs` (`1D-N`, `1D-N-asymmetric`) |
| Native RODAS5P time integration achieves order $\ge 4.8$ (`4.88..5.16`) on fixed grids across 1D/2D `P`/`N`/`D`, yet driving temporal error to $\sim 10^{-12}$ leaves total PDE error locked at `total / spatial_floor = 1.000000` and leaves Dirichlet $O(1)$ RHS truncation and $O(h)$ exact-data boundary flux defects untouched. | `implementation_verified` | `p10_cartesian.rs`, `cartesian.json` |
| All auxiliary `r=1` contracts pass independently: `c1_secondary` eigenvectors (`max_defect = 4.54e-14 <= 1e-10`), `c3` static (`1.25e-18`) and dynamic RODAS5P conservation (`7.02e-16 <= 1e-12`), and `c4`/`c5`/`c6` JVP/CSC/FD/structure/weighted-self-adjoint NSD certificate (`100% PASS`). | `implementation_verified` | `p10_c1_secondary.log`, `p10_cartesian.rs`, `validation.json` |
| Frozen `r=1` Cartesian `c1` remains `FAIL_PRESERVED` (Blocker `B2`); opt-in `r=2` (`mol::v2_r2`) is never substituted as closing `r=1`. | `FAIL_PRESERVED` | `review.json`, `validation.json` |
