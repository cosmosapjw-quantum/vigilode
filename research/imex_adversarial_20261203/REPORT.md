# Adversarial Cross-Ecosystem IMEX Solver Evaluation Report

- **Primary VigilODE Arm**: `vigilode_ros_imex_ark43`
- **Timing Authority**: `diagnostic_only` (pinned `taskset -c 0`, single-threaded across Rust/C/Fortran/Julia/Python; `7` timed repeats per frontier winner, `3` for solves `>= 0.3s`, `±10%` noise tie band `[0.90x, 1.10x]`)
- **CPU**: `AMD Ryzen 9 5900X 12-Core Processor` (24 logical CPUs), Kernel `Linux 7.0.0-44-generic`
- **Toolchains**: `rustc 1.94.1 (e408947bf 2026-03-25)`, `gcc (Ubuntu 13.3.0-6ubuntu2~24.04.1) 13.3.0`, `GNU Fortran (Ubuntu 13.3.0-6ubuntu2~24.04.1) 13.3.0`, SUNDIALS `6.4.1` (C ARKODE + Fortran 2003 FARKode), FFTW3 `3.3.10`, Julia `julia version 1.12.7` (`KenCarp*` with `NLNewton(always_new=true)`), Python `3.13.7` (JAX `0.12.1`, Diffrax `0.7.2`, SciPy `1.18.1`)
- **Generated At (UTC)**: `2026-12-03T03:39:19.002256+00:00`

## 1. Cross-Language Fixture & Operator Parity (`--self-verify`)

- **Parity Norm**: Relative infinity norm `max_i |a_i - b_i| / (1 + max_i |b_i|)` verified against Rust-exported fixtures (`L_csc * y0`, `N(0, y0)`, 3-way `F_D + F_A + F_R` round-trip, and FFT spectral operator `F^{-1}(Lambda F y0)`).
- **rust_vigilode**: `PASS` (10/10 reference trajectories cross-verified (max_disagreement=7.77e-11); pos_ctrl_allocs=1)
- **c_sundials**: `PASS` (L_csc_err=1.37e-12, N_err=2.77e-14, FFTW_err=1.67e-14; LD_PRELOAD pos_ctrl={'calls': 1, 'bytes': 64})
- **fortran_imex**: `PASS` (10/10 PASS (L_csc=1.37e-12, N=2.77e-14, split=1.02e-12, FFTW=1.67e-14, FFTW_vs_KLU IMEX3=3.50e-16/IMEX4=1.82e-14; LD_PRELOAD pos_ctrl={'calls': 1, 'bytes': 64}))
- **julia_sciml**: `PASS` (10/10 cases PASS (max L_err=1.37e-12, max N_err=7.64e-15))
- **python_diffrax**: `PASS` (10/10 cases PASS (jax_x64=True, max L_err=1.64e-12, max N_err=1.92e-17))

### 1.1 Methodological & Fairness Disclosures

- **Backends Stratified (5 Ecosystems)**: Same-runtime Rust controls, same-backend Spectral FFT peers (`C FFTW`, `Fortran FARKode FFTW`, `Julia RFFT`, `Diffrax RFFT`), Reversed-Split Explicit-Diffusion IMEX-Chebyshev peers (`Fortran IRKC`, `Fortran PIROCK`), cross-backend general sparse LU comparators (`C KLU`, `Fortran FARKode KLU`, `Julia KLU`, `SciPy Sparse`), and Matrix-Free Krylov arms (`VigilODE GMRES`, `C SPGMR`, `Fortran FARKode SPGMR`) are reported in separate tables so linear-algebra and splitting structure differences are never conflated. Dense/banded unsplit scaling comparators (`diffrax_verychord` and `fortran-hairer-rodas`) are segregated into Section 6.
- **Spectral FFT Coverage**: `c-sundials_*_fftw` and `fortran-farkode-*-fftw` evaluate `19` cells (5 periodic 2D cases + `IMEX-4` sphere FFT-theta/Thomas), whereas `julia-*-fft` and `diffrax-*-fft` evaluate `16` cells (the 5 periodic 2D separable cases).
- **Fortran Solver Lineages (`gfortran -O3 -march=native -fstack-arrays`)**: (a) **SUNDIALS v6.4.1 Fortran 2003 `FARKode`** (`farkode_arkstep_mod`, `fftw3.f03` + Thomas embedded solver, `FSUNLinSol_KLU`, `FSUNLinSol_SPGMR`, `FARKStepSetStopTime(tf)`); (b) **Netlib `IRKC`** (Shampine–Sommeijer–Verwer 2006, reversed-split explicit Chebyshev diffusion + implicit cell-local reaction + native `IRKC_VAL` dense output on the **6 pure diffusion-reaction cases** `IMEX-1, IMEX-2, IMEX-3, IMEX-6, ADV-1, ADV-3` = `19` cells; non-self-adjoint `ADV-4` excluded); (c) **Abdulle–Vilmart `PIROCK`** (2013, 3-way partitioned diffusion `F_D` + explicit advection `F_A` + cell-local implicit reaction `F_R` across all 10 cases = `31` cells, with `ADV-4` decomposed symmetrically into `L_diff + L_adv`, native continuous `IWORK(3)=0` controller across the 11 `[t_eval(k), t_eval(k+1)]` output intervals, direct 64-bit `FD`/`FA`/`FR` counters, and unit 17 redirected to `/dev/null` to neutralize upstream `pirock.f:563` debug output without altering upstream source); (d) **Hairer & Wanner `RODAS`** (`rodas.f` + `dc_lapack.f` linked to OpenBLAS/LAPACK, unsplit 4(3) Rosenbrock with analytical Jacobian + `DFX` + native `CONTRO` dense output on `n<=512`: `O(n)` banded `MLJAC=1, MUJAC=1` on tridiagonal `IMEX-6`, `O(n^3)` dense on periodic `IMEX-5, ADV-1, ADV-4`).
- **Wall-Cap & Step-Ceiling Scope**: Solve-only wall-cap is `3.0s` on C/Fortran/Julia/Python and `10.0s` on Rust (`0` matched Rust cells exceeded `3.0s`). The `IMEX-3 n=4096` dense XLA probe uses an `8.0s` subprocess timeout. Dense `diffrax_verychord` uses XLA step ceilings (`1000` for `n>=512`, `4000` for `n=256`, each >`8-15s >> 3.0s`) and classifies exceeded solves as `WALL_CAP`.
- **Commensurable Work Ratios**: `Explicit N Ratio` compares strictly explicit nonlinear `N(t,y)` evaluations (`Rust rhs_evaluations` vs `C/Fortran FARKode nfe` vs `Julia nf2`; `—` for reversed-split Chebyshev `IRKC`/`PIROCK` and unsplit `SciPy`/`RODAS`); `Total L+N Ratio` compares total full-vector RHS calls (`Rust N+L` vs `C/Fortran FARKode nfe+nfi` vs `Julia nf+nf2` vs `SciPy/RODAS nfev`; `—` for 3-way split `PIROCK` on advection cases `IMEX-4, IMEX-5, ADV-2, ADV-4`).
- **Memory Audit Scopes (Not Directly Interchangeable)**: Rust `CountingAlloc` audits `[0, 0.15*tf]` hot-loop allocations (`pos_ctrl=1`); C & Fortran `LD_PRELOAD` interpose `malloc`/`calloc`/`realloc`/`memalign` over `[0, tf]` (`pos_ctrl=1 call / 64 B`); Julia reports both per-step `@allocated step!(integ)` and full `@allocated solve()` with an escaped non-zero canary; Python `tracemalloc` measures CPython heap objects only and excludes XLA/C++ buffers.
- **Known Upstream / Peer Caveats**: (a) `OrdinaryDiffEqBDF` `SBDF3/4` starts with 1st-order `SBDF1` on step 1, capping global convergence at `O(h^2)` on smooth PDEs; (b) `rust_peer_ark548l2sa` uses an `O(h^4)` cubic Hermite dense interpolant, matching `30/31` endpoint cells vs `21/31` dense cells; (c) Matrix-free Krylov arms run unpreconditioned `GMRES(30)` (`SUNLinSol_SPGMR`, `SUN_PREC_NONE`, `maxl=30` vs VigilODE unpreconditioned `GMRES(30)` + `CurrentW v2`); (d) `vigilode_ros_imex_ark43_dc` showed **zero speedup or accuracy benefit** over uncompensated `vigilode_ros_imex_ark43` on any evaluated cell (slower in all `28/28` matched dense cells by `1.15x-5.28x`).

### 1.2 Per-Arm Hot-Loop Allocation Audit Summary (`LD_PRELOAD` / `CountingAlloc`)

| Arm | Ecosystem | Audit Mechanism | Min / Max Measured Calls or Bytes Across Evaluated Cases |
| :--- | :--- | :--- | :--- |
| `c-sundials_ark324_fftw` | `c_sundials` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `c-sundials_ark436_fftw` | `c_sundials` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `c-sundials_ark436_klu` | `c_sundials` | `ld_preload_interpose` | `29`..`31` calls / `359408`..`29093720` B |
| `c-sundials_ark436_spgmr` | `c_sundials` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `c-sundials_ark437_fftw` | `c_sundials` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `c-sundials_ark548_fftw` | `c_sundials` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `c-sundials_ark548_klu` | `c_sundials` | `ld_preload_interpose` | `29`..`31` calls / `359408`..`29093720` B |
| `c-sundials_ark548_spgmr` | `c_sundials` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `diffrax-kencarp3` | `python_diffrax` | `python_tracemalloc` | `6440`..`6440` B Py-heap (excl. XLA) |
| `diffrax-kencarp3-fft` | `python_diffrax` | `python_tracemalloc` | `6288`..`6712` B Py-heap (excl. XLA) |
| `diffrax-kencarp4` | `python_diffrax` | `python_tracemalloc` | `6440`..`6440` B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `python_diffrax` | `python_tracemalloc` | `6288`..`6520` B Py-heap (excl. XLA) |
| `diffrax-kencarp5` | `python_diffrax` | `python_tracemalloc` | `6440`..`6440` B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `python_diffrax` | `python_tracemalloc` | `6288`..`6344` B Py-heap (excl. XLA) |
| `diffrax-sil3` | `python_diffrax` | `python_tracemalloc` | — |
| `diffrax-sil3-fft` | `python_diffrax` | `python_tracemalloc` | `6288`..`6288` B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `fortran_imex` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `fortran-farkode-ark436-fftw` | `fortran_imex` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `fortran-farkode-ark436-klu` | `fortran_imex` | `ld_preload_interpose` | `29`..`31` calls / `359408`..`29093720` B |
| `fortran-farkode-ark436-spgmr` | `fortran_imex` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `fortran-farkode-ark548-fftw` | `fortran_imex` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `fortran-farkode-ark548-klu` | `fortran_imex` | `ld_preload_interpose` | `29`..`31` calls / `359408`..`29093720` B |
| `fortran-farkode-ark548-spgmr` | `fortran_imex` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `fortran-hairer-rodas` | `fortran_imex` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `fortran-irkc` | `fortran_imex` | `ld_preload_interpose` | `3979780`..`25130244` calls / `31846400`..`603142144` B |
| `fortran-pirock` | `fortran_imex` | `ld_preload_interpose` | `0`..`0` calls / `0`..`0` B |
| `julia-imexssp222-fft` | `julia_sciml` | `julia_post_warmup_allocated` | `3174344`..`4034504` B solve |
| `julia-imexssp222-sparse` | `julia_sciml` | `julia_post_warmup_allocated` | `277560`..`2840632` B solve |
| `julia-imexssp3433-fft` | `julia_sciml` | `julia_post_warmup_allocated` | `1054936`..`3374424` B solve |
| `julia-imexssp3433-sparse` | `julia_sciml` | `julia_post_warmup_allocated` | `295368`..`2989512` B solve |
| `julia-kencarp3-fft` | `julia_sciml` | `julia_post_warmup_allocated` | `256`..`256` B/step; `3547104`..`3547360` B solve |
| `julia-kencarp3-sparse` | `julia_sciml` | `julia_post_warmup_allocated` | — |
| `julia-kencarp4-fft` | `julia_sciml` | `julia_post_warmup_allocated` | `192`..`384` B/step; `1918016`..`3809120` B solve |
| `julia-kencarp4-sparse` | `julia_sciml` | `julia_post_warmup_allocated` | `0`..`0` B/step; `3249872`..`3249872` B solve |
| `julia-kencarp47-fft` | `julia_sciml` | `julia_post_warmup_allocated` | `448`..`448` B/step; `3946432`..`3946432` B solve |
| `julia-kencarp47-sparse` | `julia_sciml` | `julia_post_warmup_allocated` | — |
| `julia-kencarp5-fft` | `julia_sciml` | `julia_post_warmup_allocated` | `256`..`512` B/step; `2057984`..`4083808` B solve |
| `julia-kencarp5-sparse` | `julia_sciml` | `julia_post_warmup_allocated` | — |
| `julia-sbdf2-fft` | `julia_sciml` | `julia_post_warmup_allocated` | `3445552`..`3445552` B solve |
| `julia-sbdf2-sparse` | `julia_sciml` | `julia_post_warmup_allocated` | — |
| `julia-sbdf3-fft` | `julia_sciml` | `julia_post_warmup_allocated` | `3417088`..`3580864` B solve |
| `julia-sbdf3-sparse` | `julia_sciml` | `julia_post_warmup_allocated` | — |
| `julia-sbdf4-fft` | `julia_sciml` | `julia_post_warmup_allocated` | `3716176`..`3716176` B solve |
| `julia-sbdf4-sparse` | `julia_sciml` | `julia_post_warmup_allocated` | — |
| `rust_peer_ark324l2sa` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `rust_peer_ark548l2sa` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `rust_peer_ars443` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `rust_peer_bpr353` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `rust_peer_imex_ssp3_433` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `rust_peer_sbdf2` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `rust_peer_sbdf3` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `scipy-bdf-sparse` | `python_scipy` | `python_tracemalloc` | `153957`..`4145153` B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `python_scipy` | `python_tracemalloc` | `169171`..`5523073` B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `vigilode_mf_krylov_no_recycling` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `vigilode_ros_imex_ark43` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |
| `vigilode_ros_imex_ark43_dc` | `rust_vigilode` | `rust_counting_alloc` | `0` .. `0` allocs |

## 2A. Stratified Head-to-Head Speedups vs `vigilode_ros_imex_ark43` — Dense Trajectory Rel-L2 Frontier (`err_dense_l2 <= target`, 10 interior non-nodal + 2 boundary timestamps)

### 2A.1 Same-Runtime Zero-Alloc Rust Peer Controls

| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `rust_peer_sbdf2` | `rust_vigilode` | 23 | `5.69x` | `3.11x` | 0.13x / 31.22x | 18 / 0 / 5 | 5.43x | 9.24x |
| `vigilode_ros_imex_ark43_dc` | `rust_vigilode` | 28 | `1.71x` | `1.69x` | 1.15x / 5.28x | 28 / 0 / 0 | 1.00x | 1.00x |
| `rust_peer_imex_ssp3_433` | `rust_vigilode` | 25 | `1.24x` | `1.29x` | 0.45x / 5.44x | 16 / 0 / 9 | 2.08x | 2.14x |
| `rust_peer_bpr353` | `rust_vigilode` | 28 | `1.24x` | `1.39x` | 0.43x / 6.02x | 16 / 3 / 9 | 2.04x | 2.10x |
| `rust_peer_ars443` | `rust_vigilode` | 28 | `1.23x` | `1.29x` | 0.22x / 6.22x | 15 / 3 / 10 | 1.93x | 1.98x |
| `rust_peer_ark324l2sa` | `rust_vigilode` | 28 | `1.20x` | `1.17x` | 0.41x / 4.33x | 16 / 4 / 8 | 1.61x | 1.73x |
| `rust_peer_sbdf3` | `rust_vigilode` | 27 | `1.05x` | `0.99x` | 0.13x / 3.55x | 12 / 4 / 11 | 1.19x | 1.99x |
| `rust_peer_ark548l2sa` | `rust_vigilode` | 21 | `0.83x` | `0.89x` | 0.63x / 1.42x | 4 / 6 / 11 | 1.19x | 1.16x |

### 2A.2 Same-Backend Spectral FFT Peers (`C FFTW`, `Fortran FARKode FFTW`, `Julia RFFT`, `Diffrax RFFT`)

| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `julia-sbdf2-fft` | `julia_sciml` | 11 | `24.35x` | `15.02x` | 1.87x / 74.86x | 11 / 0 / 0 | 10.68x | 36.60x |
| `julia-imexssp222-fft` | `julia_sciml` | 12 | `15.83x` | `13.32x` | 1.89x / 148.18x | 12 / 0 / 0 | 7.81x | 20.10x |
| `julia-sbdf4-fft` | `julia_sciml` | 11 | `11.77x` | `12.89x` | 1.95x / 76.93x | 11 / 0 / 0 | 5.35x | 18.31x |
| `julia-sbdf3-fft` | `julia_sciml` | 11 | `11.55x` | `11.96x` | 1.95x / 45.44x | 11 / 0 / 0 | 5.35x | 18.31x |
| `fortran-farkode-ark324-fftw` | `fortran_imex` | 17 | `5.33x` | `4.59x` | 1.58x / 12.29x | 17 / 0 / 0 | 1.71x | 4.02x |
| `c-sundials_ark324_fftw` | `c_sundials` | 17 | `5.31x` | `4.78x` | 1.58x / 12.03x | 17 / 0 / 0 | 1.71x | 4.02x |
| `fortran-farkode-ark548-fftw` | `fortran_imex` | 17 | `4.11x` | `3.78x` | 1.43x / 7.19x | 17 / 0 / 0 | 1.42x | 3.35x |
| `c-sundials_ark437_fftw` | `c_sundials` | 16 | `4.07x` | `3.83x` | 1.64x / 6.05x | 16 / 0 / 0 | 1.25x | 3.04x |
| `c-sundials_ark548_fftw` | `c_sundials` | 17 | `4.07x` | `3.86x` | 1.42x / 7.12x | 17 / 0 / 0 | 1.42x | 3.35x |
| `diffrax-sil3-fft` | `python_diffrax` | 12 | `3.42x` | `3.14x` | 0.67x / 10.21x | 10 / 0 / 2 | — | — |
| `c-sundials_ark436_fftw` | `c_sundials` | 17 | `3.39x` | `3.18x` | 1.32x / 4.92x | 17 / 0 / 0 | 1.15x | 2.79x |
| `julia-imexssp3433-fft` | `julia_sciml` | 14 | `3.37x` | `4.01x` | 2.36x / 17.65x | 14 / 0 / 0 | 1.64x | 4.21x |
| `fortran-farkode-ark436-fftw` | `fortran_imex` | 17 | `3.06x` | `3.09x` | 1.33x / 4.99x | 17 / 0 / 0 | 1.07x | 2.55x |
| `julia-kencarp3-fft` | `julia_sciml` | 11 | `1.79x` | `1.82x` | 0.89x / 3.14x | 9 / 1 / 1 | 1.12x | 2.01x |
| `diffrax-kencarp3-fft` | `python_diffrax` | 14 | `1.54x` | `1.53x` | 0.53x / 4.37x | 9 / 3 / 2 | — | — |
| `julia-kencarp5-fft` | `julia_sciml` | 13 | `1.52x` | `1.48x` | 0.68x / 2.29x | 12 / 0 / 1 | 0.83x | 1.71x |
| `julia-kencarp47-fft` | `julia_sciml` | 10 | `1.43x` | `1.40x` | 1.00x / 1.93x | 8 / 2 / 0 | 0.72x | 1.41x |
| `julia-kencarp4-fft` | `julia_sciml` | 13 | `1.13x` | `1.13x` | 0.52x / 1.51x | 8 / 3 / 2 | 0.68x | 1.29x |
| `diffrax-kencarp5-fft` | `python_diffrax` | 14 | `1.04x` | `1.02x` | 0.36x / 1.60x | 6 / 6 / 2 | — | — |
| `diffrax-kencarp4-fft` | `python_diffrax` | 14 | `0.96x` | `0.91x` | 0.51x / 1.29x | 2 / 6 / 6 | — | — |

### 2A.3 Reversed-Split Explicit-Diffusion IMEX-Chebyshev Peers (`Fortran IRKC`, `Fortran PIROCK` — explicit Chebyshev diffusion + implicit cell-local reaction)

| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `fortran-pirock` | `fortran_imex` | 13 | `94.37x` | `88.21x` | 20.58x / 1192.89x | 13 / 0 / 0 | — | 22.49x |
| `fortran-irkc` | `fortran_imex` | 3 | `65.04x`* | `38.07x` | 12.28x / 69.09x | 3 / 0 / 0 | — | 9.65x |

_*Note: `Joint < 5` — small survivorship-filtered sample; interpret median cautiously alongside Section 5 coverage._

### 2A.4 Cross-Backend General Sparse LU Comparators (`C KLU`, `Fortran FARKode KLU`, `Julia KLU`, `SciPy Sparse` — includes linear-algebra backend delta)

| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `julia-imexssp3433-sparse` | `julia_sciml` | 20 | `100.43x` | `44.90x` | 2.97x / 282.29x | 20 / 0 / 0 | 1.90x | 4.92x |
| `julia-imexssp222-sparse` | `julia_sciml` | 14 | `80.50x` | `50.87x` | 1.67x / 460.90x | 14 / 0 / 0 | 2.67x | 6.87x |
| `julia-kencarp3-sparse` | `julia_sciml` | 15 | `65.03x` | `29.39x` | 1.45x / 181.26x | 15 / 0 / 0 | 0.89x | 1.68x |
| `julia-kencarp5-sparse` | `julia_sciml` | 15 | `62.41x` | `21.89x` | 1.35x / 141.34x | 15 / 0 / 0 | 0.74x | 1.55x |
| `julia-kencarp47-sparse` | `julia_sciml` | 15 | `62.18x` | `24.52x` | 0.60x / 152.10x | 14 / 0 / 1 | 0.63x | 1.24x |
| `julia-kencarp4-sparse` | `julia_sciml` | 18 | `43.14x` | `15.45x` | 0.35x / 162.41x | 16 / 1 / 1 | 0.53x | 1.07x |
| `julia-sbdf4-sparse` | `julia_sciml` | 14 | `25.69x` | `18.08x` | 0.17x / 309.43x | 12 / 0 / 2 | 1.74x | 5.93x |
| `julia-sbdf2-sparse` | `julia_sciml` | 13 | `25.26x` | `18.56x` | 0.15x / 420.86x | 11 / 0 / 2 | 3.57x | 12.21x |
| `julia-sbdf3-sparse` | `julia_sciml` | 14 | `23.12x` | `17.60x` | 0.16x / 300.02x | 12 / 0 / 2 | 1.74x | 5.93x |
| `fortran-farkode-ark436-klu` | `fortran_imex` | 28 | `14.98x` | `7.43x` | 0.55x / 70.26x | 25 / 0 / 3 | 1.04x | 2.50x |
| `c-sundials_ark436_klu` | `c_sundials` | 28 | `14.92x` | `7.52x` | 0.51x / 67.81x | 25 / 0 / 3 | 1.07x | 2.54x |
| `scipy-bdf-sparse` | `python_scipy` | 27 | `13.55x` | `7.98x` | 0.03x / 80.64x | 24 / 0 / 3 | — | 0.56x |
| `fortran-farkode-ark548-klu` | `fortran_imex` | 28 | `9.67x` | `8.90x` | 1.30x / 87.07x | 28 / 0 / 0 | 1.31x | 3.15x |
| `scipy-radau-sparse` | `python_scipy` | 28 | `9.46x` | `7.33x` | 0.04x / 121.12x | 25 / 0 / 3 | — | 0.53x |
| `c-sundials_ark548_klu` | `c_sundials` | 28 | `9.22x` | `8.79x` | 1.27x / 82.77x | 28 / 0 / 0 | 1.31x | 3.15x |

## 2B. Stratified Head-to-Head Speedups vs `vigilode_ros_imex_ark43` — Endpoint Rel-L2 Frontier (`err_endpoint_l2 <= target`)

### 2B.1 Same-Runtime Zero-Alloc Rust Peer Controls

| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `rust_peer_sbdf2` | `rust_vigilode` | 25 | `5.38x` | `3.58x` | 0.30x / 52.82x | 19 / 0 / 6 | 3.07x | 5.19x |
| `rust_peer_bpr353` | `rust_vigilode` | 29 | `1.89x` | `1.75x` | 0.63x / 6.02x | 22 / 5 / 2 | 2.72x | 2.80x |
| `rust_peer_imex_ssp3_433` | `rust_vigilode` | 27 | `1.86x` | `1.91x` | 0.51x / 213.70x | 19 / 1 / 7 | 3.51x | 3.61x |
| `rust_peer_ark324l2sa` | `rust_vigilode` | 29 | `1.79x` | `1.55x` | 0.36x / 4.48x | 20 / 2 / 7 | 2.05x | 2.20x |
| `rust_peer_ars443` | `rust_vigilode` | 29 | `1.77x` | `1.60x` | 0.54x / 6.22x | 20 / 4 / 5 | 2.72x | 2.80x |
| `vigilode_ros_imex_ark43_dc` | `rust_vigilode` | 29 | `1.71x` | `1.68x` | 1.15x / 5.28x | 29 / 0 / 0 | 1.00x | 1.00x |
| `rust_peer_sbdf3` | `rust_vigilode` | 28 | `1.16x` | `1.03x` | 0.08x / 3.79x | 15 / 4 / 9 | 1.16x | 1.95x |
| `rust_peer_ark548l2sa` | `rust_vigilode` | 29 | `0.76x` | `0.76x` | 0.40x / 1.91x | 4 / 3 / 22 | 1.05x | 1.02x |

### 2B.2 Same-Backend Spectral FFT Peers (`C FFTW`, `Fortran FARKode FFTW`, `Julia RFFT`, `Diffrax RFFT`)

| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `julia-imexssp222-fft` | `julia_sciml` | 12 | `15.73x` | `13.25x` | 1.89x / 148.18x | 12 / 0 / 0 | 8.29x | 21.31x |
| `julia-sbdf4-fft` | `julia_sciml` | 12 | `14.53x` | `9.47x` | 1.01x / 43.29x | 10 / 2 / 0 | 5.94x | 20.35x |
| `julia-sbdf3-fft` | `julia_sciml` | 12 | `10.89x` | `8.35x` | 1.03x / 42.81x | 11 / 1 / 0 | 4.46x | 15.27x |
| `julia-sbdf2-fft` | `julia_sciml` | 12 | `8.42x` | `8.80x` | 0.99x / 42.36x | 10 / 2 / 0 | 4.17x | 14.26x |
| `fortran-farkode-ark324-fftw` | `fortran_imex` | 17 | `6.04x` | `5.24x` | 1.60x / 12.29x | 17 / 0 / 0 | 2.13x | 4.98x |
| `c-sundials_ark324_fftw` | `c_sundials` | 17 | `5.00x` | `5.08x` | 1.58x / 12.03x | 17 / 0 / 0 | 1.98x | 4.64x |
| `c-sundials_ark548_fftw` | `c_sundials` | 17 | `4.62x` | `4.18x` | 1.35x / 7.95x | 17 / 0 / 0 | 1.59x | 3.73x |
| `fortran-farkode-ark548-fftw` | `fortran_imex` | 17 | `4.39x` | `3.72x` | 1.22x / 5.49x | 17 / 0 / 0 | 1.44x | 3.37x |
| `c-sundials_ark437_fftw` | `c_sundials` | 17 | `4.15x` | `3.83x` | 1.90x / 5.72x | 17 / 0 / 0 | 1.25x | 3.05x |
| `diffrax-sil3-fft` | `python_diffrax` | 12 | `3.91x` | `3.74x` | 0.67x / 15.08x | 10 / 0 / 2 | — | — |
| `julia-imexssp3433-fft` | `julia_sciml` | 14 | `3.70x` | `4.71x` | 2.46x / 17.65x | 14 / 0 / 0 | 1.90x | 4.92x |
| `c-sundials_ark436_fftw` | `c_sundials` | 17 | `3.41x` | `3.28x` | 1.89x / 5.02x | 17 / 0 / 0 | 1.07x | 2.55x |
| `fortran-farkode-ark436-fftw` | `fortran_imex` | 17 | `3.12x` | `3.18x` | 1.69x / 4.84x | 17 / 0 / 0 | 1.07x | 2.57x |
| `julia-kencarp3-fft` | `julia_sciml` | 11 | `2.54x` | `2.16x` | 0.91x / 3.58x | 9 / 2 / 0 | 1.28x | 2.44x |
| `diffrax-kencarp3-fft` | `python_diffrax` | 14 | `1.94x` | `1.69x` | 0.46x / 4.37x | 12 / 0 / 2 | — | — |
| `julia-kencarp5-fft` | `julia_sciml` | 14 | `1.33x` | `1.22x` | 0.54x / 1.86x | 9 / 4 / 1 | 0.75x | 1.44x |
| `julia-kencarp4-fft` | `julia_sciml` | 13 | `1.23x` | `1.25x` | 1.03x / 1.82x | 11 / 2 / 0 | 0.67x | 1.33x |
| `julia-kencarp47-fft` | `julia_sciml` | 12 | `1.18x` | `1.26x` | 0.93x / 1.93x | 8 / 4 / 0 | 0.59x | 1.27x |
| `diffrax-kencarp4-fft` | `python_diffrax` | 14 | `0.82x` | `0.89x` | 0.66x / 1.43x | 1 / 5 / 8 | — | — |
| `diffrax-kencarp5-fft` | `python_diffrax` | 14 | `0.82x` | `0.81x` | 0.39x / 1.59x | 2 / 4 / 8 | — | — |

### 2B.3 Reversed-Split Explicit-Diffusion IMEX-Chebyshev Peers (`Fortran IRKC`, `Fortran PIROCK` — explicit Chebyshev diffusion + implicit cell-local reaction)

| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `fortran-pirock` | `fortran_imex` | 13 | `91.77x` | `98.68x` | 20.58x / 879.39x | 13 / 0 / 0 | — | 22.49x |
| `fortran-irkc` | `fortran_imex` | 3 | `61.62x`* | `64.00x` | 61.59x / 69.09x | 3 / 0 / 0 | — | 11.33x |

_*Note: `Joint < 5` — small survivorship-filtered sample; interpret median cautiously alongside Section 5 coverage._

### 2B.4 Cross-Backend General Sparse LU Comparators (`C KLU`, `Fortran FARKode KLU`, `Julia KLU`, `SciPy Sparse` — includes linear-algebra backend delta)

| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `julia-imexssp3433-sparse` | `julia_sciml` | 22 | `113.17x` | `52.09x` | 3.39x / 355.10x | 22 / 0 / 0 | 2.22x | 5.73x |
| `julia-imexssp222-sparse` | `julia_sciml` | 15 | `92.22x` | `59.15x` | 1.90x / 586.27x | 15 / 0 / 0 | 2.96x | 7.63x |
| `julia-sbdf2-sparse` | `julia_sciml` | 17 | `51.71x` | `30.00x` | 0.32x / 370.23x | 15 / 0 / 2 | 2.97x | 10.17x |
| `julia-kencarp3-sparse` | `julia_sciml` | 16 | `48.38x` | `27.88x` | 1.65x / 256.77x | 16 / 0 / 0 | 1.03x | 2.04x |
| `julia-kencarp4-sparse` | `julia_sciml` | 20 | `44.43x` | `16.38x` | 1.04x / 129.14x | 19 / 1 / 0 | 0.58x | 1.23x |
| `julia-kencarp47-sparse` | `julia_sciml` | 19 | `41.36x` | `18.72x` | 1.20x / 131.45x | 19 / 0 / 0 | 0.50x | 1.09x |
| `julia-sbdf3-sparse` | `julia_sciml` | 16 | `40.49x` | `17.92x` | 0.08x / 376.46x | 14 / 0 / 2 | 1.50x | 5.10x |
| `julia-kencarp5-sparse` | `julia_sciml` | 21 | `39.49x` | `21.52x` | 1.16x / 122.13x | 21 / 0 / 0 | 0.53x | 1.16x |
| `julia-sbdf4-sparse` | `julia_sciml` | 16 | `27.89x` | `11.40x` | 0.04x / 320.11x | 13 / 0 / 3 | 1.50x | 5.10x |
| `fortran-farkode-ark436-klu` | `fortran_imex` | 29 | `13.22x` | `8.31x` | 0.89x / 80.20x | 28 / 0 / 1 | 1.07x | 2.55x |
| `c-sundials_ark436_klu` | `c_sundials` | 29 | `12.58x` | `8.90x` | 0.97x / 79.55x | 28 / 1 / 0 | 1.08x | 2.57x |
| `scipy-bdf-sparse` | `python_scipy` | 29 | `12.05x` | `9.77x` | 0.09x / 91.75x | 27 / 0 / 2 | — | 0.70x |
| `c-sundials_ark548_klu` | `c_sundials` | 29 | `10.92x` | `9.52x` | 0.77x / 101.86x | 27 / 0 / 2 | 1.53x | 3.62x |
| `fortran-farkode-ark548-klu` | `fortran_imex` | 29 | `10.10x` | `8.39x` | 0.71x / 66.98x | 27 / 0 / 2 | 1.44x | 3.37x |
| `scipy-radau-sparse` | `python_scipy` | 29 | `7.01x` | `8.30x` | 0.11x / 96.72x | 27 / 0 / 2 | — | 0.47x |

## 3. Matrix-Free Krylov Track (`vigilode_mf_krylov_current_w_v2` vs Krylov Peers)

| Comparator Arm | Ecosystem | Joint Matched | Median Speedup | Geomean Speedup | Min / Max | W / ±10% Tie / L | Median JVP Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: |
| `vigilode_mf_krylov_no_recycling` | `rust_vigilode` | 10 | `1.15x` | `1.15x` | 0.99x / 1.32x | 6 / 4 / 0 | 1.15x |
| `c-sundials_ark436_spgmr` | `c_sundials` | 10 | `2.72x` | `2.34x` | 0.57x / 4.51x | 9 / 0 / 1 | 0.70x |
| `c-sundials_ark548_spgmr` | `c_sundials` | 9 | `4.57x` | `4.07x` | 2.68x / 5.03x | 9 / 0 / 0 | 1.09x |
| `fortran-farkode-ark436-spgmr` | `fortran_imex` | 10 | `2.73x` | `2.32x` | 0.57x / 4.50x | 9 / 0 / 1 | 0.68x |
| `fortran-farkode-ark548-spgmr` | `fortran_imex` | 9 | `4.30x` | `4.04x` | 2.62x / 5.02x | 9 / 0 / 0 | 1.08x |

## 4. Adversarial Fault Lines, Capability Gaps & Transparent Competitor Wins (`err_dense_l2`)

### 4.1 Cells Where `vigilode_ros_imex_ark43` Failed to Match (`3` of `31` dense cells) — Competitor Capability Wins

| Case | Target | Primary Status | Competitors Matching | Fastest Matched Peers (Top 5) |
| :--- | :---: | :---: | :---: | :--- |
| `ADV-2` | `<= 1e-08` | `UNMATCHED` | 17 | `diffrax-kencarp4-fft` (72.00 ms), `diffrax-kencarp5-fft` (90.28 ms), `rust_peer_ark324l2sa` (198.91 ms), `c-sundials_ark548_fftw` (204.34 ms), `fortran-farkode-ark548-fftw` (206.69 ms) |
| `ADV-3` | `<= 1e-09` | `UNMATCHED` | 14 | `diffrax-kencarp4-fft` (30.00 ms), `fortran-farkode-ark436-fftw` (74.75 ms), `c-sundials_ark436_fftw` (84.08 ms), `rust_peer_imex_ssp3_433` (93.34 ms), `rust_peer_sbdf3` (107.09 ms) |
| `ADV-4` | `<= 1e-08` | `UNMATCHED` | 13 | `fortran-farkode-ark436-klu` (34.27 ms), `c-sundials_ark436_klu` (35.68 ms), `scipy-radau-sparse` (37.89 ms), `scipy-bdf-sparse` (46.52 ms), `rust_peer_ark324l2sa` (60.88 ms) |

### 4.2 `ADV-1` Semi-Stiff Reaction Leak: `vigilode_ros_imex_ark43_dc` vs Uncompensated & Best External (Negative Result)

Note: `vigilode_ros_imex_ark43_dc` incurred per-step pencil-probe overhead with identical `N` evaluations and achieved **no speedup or accuracy gain** over uncompensated `vigilode_ros_imex_ark43` on any evaluated cell (`0.69x-0.73x` on `ADV-1`; slower across all `28/28` matched dense cells).

| Target | `DC` Time (`N` evals) | Uncomp `vigilode_ros_imex_ark43` (`N` evals) | `DC` vs Uncomp | Best External Arm | Best External Time | `DC` vs Best Ext |
| :--- | ---: | ---: | ---: | :--- | ---: | ---: |
| `<= 1e-04` | 19.81 ms (918) | 13.68 ms (918) | `0.69x` | `c-sundials_ark436_klu` | 15.52 ms | `0.78x` |
| `<= 1e-06` | 60.63 ms (2856) | 42.99 ms (2856) | `0.71x` | `c-sundials_ark548_klu` | 63.20 ms | `1.04x` |
| `<= 1e-08` | 211.53 ms (9234) | 153.71 ms (9234) | `0.73x` | `c-sundials_ark548_klu` | 194.76 ms | `0.92x` |

### 4.3 All Jointly Matched Cells Where a Competitor Beat `vigilode_ros_imex_ark43` (`119` cells on `err_dense_l2`)

| Case | Target | Faster Comparator | Ecosystem | Competitor Time | VigilODE Time | Competitor Faster By |
| :--- | :---: | :--- | :--- | ---: | ---: | ---: |
| `IMEX-1` | `<= 1e-08` | `diffrax-kencarp4-fft` | `python_diffrax` | 14.83 ms | 29.24 ms | `1.97x` |
| `IMEX-1` | `<= 1e-08` | `diffrax-kencarp5-fft` | `python_diffrax` | 18.66 ms | 29.24 ms | `1.57x` |
| `IMEX-1` | `<= 1e-08` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 21.91 ms | 29.24 ms | `1.33x` |
| `IMEX-1` | `<= 1e-08` | `rust_peer_ars443` | `rust_vigilode` | 25.87 ms | 29.24 ms | `1.13x` |
| `IMEX-1` | `<= 1e-08` | `rust_peer_ark324l2sa` | `rust_vigilode` | 25.99 ms | 29.24 ms | `1.12x` |
| `IMEX-1` | `<= 1e-08` | `julia-kencarp4-fft` | `julia_sciml` | 26.00 ms | 29.24 ms | `1.12x` |
| `IMEX-1` | `<= 1e-06` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 2.90 ms | 6.47 ms | `2.23x` |
| `IMEX-1` | `<= 1e-06` | `rust_peer_sbdf3` | `rust_vigilode` | 5.14 ms | 6.47 ms | `1.26x` |
| `IMEX-1` | `<= 1e-06` | `diffrax-kencarp4-fft` | `python_diffrax` | 6.07 ms | 6.47 ms | `1.07x` |
| `IMEX-1` | `<= 1e-06` | `rust_peer_ark324l2sa` | `rust_vigilode` | 6.30 ms | 6.47 ms | `1.03x` |
| `IMEX-1` | `<= 1e-06` | `rust_peer_bpr353` | `rust_vigilode` | 6.41 ms | 6.47 ms | `1.01x` |
| `IMEX-1` | `<= 1e-04` | `rust_peer_ark324l2sa` | `rust_vigilode` | 2.15 ms | 5.20 ms | `2.42x` |
| `IMEX-1` | `<= 1e-04` | `rust_peer_sbdf3` | `rust_vigilode` | 2.24 ms | 5.20 ms | `2.33x` |
| `IMEX-1` | `<= 1e-04` | `rust_peer_sbdf2` | `rust_vigilode` | 2.61 ms | 5.20 ms | `1.99x` |
| `IMEX-1` | `<= 1e-04` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 2.90 ms | 5.20 ms | `1.79x` |
| `IMEX-1` | `<= 1e-04` | `rust_peer_bpr353` | `rust_vigilode` | 3.34 ms | 5.20 ms | `1.56x` |
| `IMEX-1` | `<= 1e-04` | `rust_peer_ars443` | `rust_vigilode` | 3.42 ms | 5.20 ms | `1.52x` |
| `IMEX-1` | `<= 1e-04` | `diffrax-kencarp3-fft` | `python_diffrax` | 3.43 ms | 5.20 ms | `1.52x` |
| `IMEX-1` | `<= 1e-04` | `diffrax-kencarp4-fft` | `python_diffrax` | 3.82 ms | 5.20 ms | `1.36x` |
| `IMEX-1` | `<= 1e-04` | `diffrax-sil3-fft` | `python_diffrax` | 3.91 ms | 5.20 ms | `1.33x` |
| `IMEX-1` | `<= 1e-04` | `rust_peer_ark548l2sa` | `rust_vigilode` | 4.34 ms | 5.20 ms | `1.20x` |
| `IMEX-1` | `<= 1e-04` | `julia-kencarp3-fft` | `julia_sciml` | 4.65 ms | 5.20 ms | `1.12x` |
| `IMEX-1` | `<= 1e-04` | `diffrax-kencarp5-fft` | `python_diffrax` | 4.84 ms | 5.20 ms | `1.07x` |
| `IMEX-2` | `<= 1e-08` | `rust_peer_sbdf3` | `rust_vigilode` | 16.56 ms | 17.28 ms | `1.04x` |
| `IMEX-2` | `<= 1e-06` | `rust_peer_ars443` | `rust_vigilode` | 3.40 ms | 7.11 ms | `2.09x` |
| `IMEX-2` | `<= 1e-06` | `rust_peer_sbdf3` | `rust_vigilode` | 5.03 ms | 7.11 ms | `1.41x` |
| `IMEX-2` | `<= 1e-06` | `rust_peer_ark324l2sa` | `rust_vigilode` | 5.23 ms | 7.11 ms | `1.36x` |
| `IMEX-2` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 5.38 ms | 7.11 ms | `1.32x` |
| `IMEX-2` | `<= 1e-06` | `rust_peer_bpr353` | `rust_vigilode` | 6.29 ms | 7.11 ms | `1.13x` |
| `IMEX-2` | `<= 1e-06` | `diffrax-kencarp4-fft` | `python_diffrax` | 6.97 ms | 7.11 ms | `1.02x` |
| `IMEX-2` | `<= 1e-04` | `rust_peer_ark324l2sa` | `rust_vigilode` | 2.13 ms | 5.23 ms | `2.45x` |
| `IMEX-2` | `<= 1e-04` | `rust_peer_sbdf3` | `rust_vigilode` | 2.22 ms | 5.23 ms | `2.36x` |
| `IMEX-2` | `<= 1e-04` | `rust_peer_sbdf2` | `rust_vigilode` | 2.56 ms | 5.23 ms | `2.04x` |
| `IMEX-2` | `<= 1e-04` | `diffrax-kencarp3-fft` | `python_diffrax` | 2.79 ms | 5.23 ms | `1.87x` |
| `IMEX-2` | `<= 1e-04` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 2.88 ms | 5.23 ms | `1.81x` |
| `IMEX-2` | `<= 1e-04` | `rust_peer_bpr353` | `rust_vigilode` | 3.27 ms | 5.23 ms | `1.60x` |
| `IMEX-2` | `<= 1e-04` | `rust_peer_ars443` | `rust_vigilode` | 3.40 ms | 5.23 ms | `1.54x` |
| `IMEX-2` | `<= 1e-04` | `diffrax-sil3-fft` | `python_diffrax` | 3.48 ms | 5.23 ms | `1.50x` |
| `IMEX-2` | `<= 1e-04` | `rust_peer_ark548l2sa` | `rust_vigilode` | 4.25 ms | 5.23 ms | `1.23x` |
| `IMEX-2` | `<= 1e-04` | `diffrax-kencarp4-fft` | `python_diffrax` | 4.63 ms | 5.23 ms | `1.13x` |
| `IMEX-2` | `<= 1e-04` | `julia-kencarp3-fft` | `julia_sciml` | 4.75 ms | 5.23 ms | `1.10x` |
| `IMEX-3` | `<= 1e-08` | `diffrax-kencarp5-fft` | `python_diffrax` | 18.72 ms | 52.69 ms | `2.82x` |
| `IMEX-3` | `<= 1e-08` | `julia-kencarp4-fft` | `julia_sciml` | 27.62 ms | 52.69 ms | `1.91x` |
| `IMEX-3` | `<= 1e-08` | `julia-kencarp5-fft` | `julia_sciml` | 35.59 ms | 52.69 ms | `1.48x` |
| `IMEX-3` | `<= 1e-08` | `diffrax-kencarp4-fft` | `python_diffrax` | 36.05 ms | 52.69 ms | `1.46x` |
| `IMEX-3` | `<= 1e-08` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 42.72 ms | 52.69 ms | `1.23x` |
| `IMEX-3` | `<= 1e-08` | `rust_peer_bpr353` | `rust_vigilode` | 49.23 ms | 52.69 ms | `1.07x` |
| `IMEX-3` | `<= 1e-08` | `rust_peer_ars443` | `rust_vigilode` | 50.89 ms | 52.69 ms | `1.04x` |
| `IMEX-3` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 6.37 ms | 9.94 ms | `1.56x` |
| `IMEX-3` | `<= 1e-04` | `rust_peer_sbdf3` | `rust_vigilode` | 2.50 ms | 4.70 ms | `1.88x` |
| `IMEX-3` | `<= 1e-04` | `rust_peer_ark324l2sa` | `rust_vigilode` | 2.60 ms | 4.70 ms | `1.81x` |
| `IMEX-3` | `<= 1e-04` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 2.75 ms | 4.70 ms | `1.71x` |
| `IMEX-3` | `<= 1e-04` | `rust_peer_ark548l2sa` | `rust_vigilode` | 2.95 ms | 4.70 ms | `1.59x` |
| `IMEX-3` | `<= 1e-04` | `rust_peer_bpr353` | `rust_vigilode` | 3.13 ms | 4.70 ms | `1.50x` |
| `IMEX-3` | `<= 1e-04` | `rust_peer_ars443` | `rust_vigilode` | 3.23 ms | 4.70 ms | `1.45x` |
| `IMEX-3` | `<= 1e-04` | `diffrax-kencarp5-fft` | `python_diffrax` | 4.34 ms | 4.70 ms | `1.08x` |
| `IMEX-3` | `<= 1e-04` | `diffrax-kencarp3-fft` | `python_diffrax` | 4.43 ms | 4.70 ms | `1.06x` |
| `IMEX-4` | `<= 1e-06` | `rust_peer_sbdf3` | `rust_vigilode` | 1.68 ms | 3.24 ms | `1.93x` |
| `IMEX-4` | `<= 1e-06` | `rust_peer_ark324l2sa` | `rust_vigilode` | 1.77 ms | 3.24 ms | `1.83x` |
| `IMEX-4` | `<= 1e-06` | `rust_peer_ars443` | `rust_vigilode` | 2.79 ms | 3.24 ms | `1.16x` |
| `IMEX-4` | `<= 1e-04` | `rust_peer_sbdf2` | `rust_vigilode` | 1.31 ms | 2.84 ms | `2.16x` |
| `IMEX-4` | `<= 1e-04` | `rust_peer_ark324l2sa` | `rust_vigilode` | 1.37 ms | 2.84 ms | `2.08x` |
| `IMEX-4` | `<= 1e-04` | `rust_peer_sbdf3` | `rust_vigilode` | 1.68 ms | 2.84 ms | `1.69x` |
| `IMEX-4` | `<= 1e-04` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 2.48 ms | 2.84 ms | `1.15x` |
| `IMEX-4` | `<= 1e-04` | `rust_peer_bpr353` | `rust_vigilode` | 2.70 ms | 2.84 ms | `1.05x` |
| `IMEX-4` | `<= 1e-04` | `rust_peer_ars443` | `rust_vigilode` | 2.79 ms | 2.84 ms | `1.02x` |
| `IMEX-5` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 1.47 ms | 1.84 ms | `1.25x` |
| `IMEX-5` | `<= 1e-04` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 678.6 us | 853.9 us | `1.26x` |
| `IMEX-5` | `<= 1e-04` | `rust_peer_bpr353` | `rust_vigilode` | 706.9 us | 853.9 us | `1.21x` |
| `IMEX-5` | `<= 1e-04` | `rust_peer_ars443` | `rust_vigilode` | 712.1 us | 853.9 us | `1.20x` |
| `IMEX-5` | `<= 1e-04` | `rust_peer_ark324l2sa` | `rust_vigilode` | 778.4 us | 853.9 us | `1.10x` |
| `IMEX-5` | `<= 1e-04` | `rust_peer_ark548l2sa` | `rust_vigilode` | 798.7 us | 853.9 us | `1.07x` |
| `IMEX-5` | `<= 1e-04` | `rust_peer_sbdf3` | `rust_vigilode` | 809.2 us | 853.9 us | `1.06x` |
| `IMEX-6` | `<= 1e-08` | `fortran-hairer-rodas` | `fortran_imex` | 16.87 ms | 1.146 s | `67.92x` |
| `IMEX-6` | `<= 1e-08` | `scipy-bdf-sparse` | `python_scipy` | 31.30 ms | 1.146 s | `36.61x` |
| `IMEX-6` | `<= 1e-08` | `scipy-radau-sparse` | `python_scipy` | 40.96 ms | 1.146 s | `27.98x` |
| `IMEX-6` | `<= 1e-08` | `rust_peer_sbdf3` | `rust_vigilode` | 181.66 ms | 1.146 s | `6.31x` |
| `IMEX-6` | `<= 1e-08` | `c-sundials_ark436_klu` | `c_sundials` | 585.63 ms | 1.146 s | `1.96x` |
| `IMEX-6` | `<= 1e-08` | `rust_peer_bpr353` | `rust_vigilode` | 613.77 ms | 1.146 s | `1.87x` |
| `IMEX-6` | `<= 1e-08` | `rust_peer_ars443` | `rust_vigilode` | 616.25 ms | 1.146 s | `1.86x` |
| `IMEX-6` | `<= 1e-08` | `fortran-farkode-ark436-klu` | `fortran_imex` | 630.13 ms | 1.146 s | `1.82x` |
| `IMEX-6` | `<= 1e-08` | `rust_peer_ark548l2sa` | `rust_vigilode` | 870.95 ms | 1.146 s | `1.32x` |
| `IMEX-6` | `<= 1e-08` | `rust_peer_ark324l2sa` | `rust_vigilode` | 943.89 ms | 1.146 s | `1.21x` |
| `IMEX-6` | `<= 1e-06` | `fortran-hairer-rodas` | `fortran_imex` | 5.57 ms | 179.00 ms | `32.14x` |
| `IMEX-6` | `<= 1e-06` | `scipy-radau-sparse` | `python_scipy` | 13.47 ms | 179.00 ms | `13.28x` |
| `IMEX-6` | `<= 1e-06` | `scipy-bdf-sparse` | `python_scipy` | 14.70 ms | 179.00 ms | `12.18x` |
| `IMEX-6` | `<= 1e-06` | `rust_peer_sbdf2` | `rust_vigilode` | 24.28 ms | 179.00 ms | `7.37x` |
| `IMEX-6` | `<= 1e-06` | `rust_peer_sbdf3` | `rust_vigilode` | 24.55 ms | 179.00 ms | `7.29x` |
| `IMEX-6` | `<= 1e-06` | `julia-sbdf2-sparse` | `julia_sciml` | 27.23 ms | 179.00 ms | `6.57x` |
| `IMEX-6` | `<= 1e-06` | `julia-sbdf3-sparse` | `julia_sciml` | 28.83 ms | 179.00 ms | `6.21x` |
| `IMEX-6` | `<= 1e-06` | `julia-sbdf4-sparse` | `julia_sciml` | 30.47 ms | 179.00 ms | `5.88x` |
| `IMEX-6` | `<= 1e-06` | `rust_peer_bpr353` | `rust_vigilode` | 78.10 ms | 179.00 ms | `2.29x` |
| `IMEX-6` | `<= 1e-06` | `rust_peer_ars443` | `rust_vigilode` | 78.50 ms | 179.00 ms | `2.28x` |
| `IMEX-6` | `<= 1e-06` | `c-sundials_ark436_klu` | `c_sundials` | 105.12 ms | 179.00 ms | `1.70x` |
| `IMEX-6` | `<= 1e-06` | `fortran-farkode-ark436-klu` | `fortran_imex` | 107.91 ms | 179.00 ms | `1.66x` |
| `IMEX-6` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 169.72 ms | 179.00 ms | `1.05x` |
| `IMEX-6` | `<= 1e-04` | `fortran-hairer-rodas` | `fortran_imex` | 1.44 ms | 22.38 ms | `15.57x` |
| `IMEX-6` | `<= 1e-04` | `rust_peer_sbdf2` | `rust_vigilode` | 2.94 ms | 22.38 ms | `7.62x` |
| `IMEX-6` | `<= 1e-04` | `rust_peer_sbdf3` | `rust_vigilode` | 3.02 ms | 22.38 ms | `7.42x` |
| `IMEX-6` | `<= 1e-04` | `julia-sbdf2-sparse` | `julia_sciml` | 3.49 ms | 22.38 ms | `6.41x` |
| `IMEX-6` | `<= 1e-04` | `scipy-radau-sparse` | `python_scipy` | 3.74 ms | 22.38 ms | `5.99x` |
| `IMEX-6` | `<= 1e-04` | `julia-sbdf3-sparse` | `julia_sciml` | 4.12 ms | 22.38 ms | `5.43x` |
| `IMEX-6` | `<= 1e-04` | `julia-sbdf4-sparse` | `julia_sciml` | 4.13 ms | 22.38 ms | `5.42x` |
| `IMEX-6` | `<= 1e-04` | `rust_peer_ars443` | `rust_vigilode` | 4.96 ms | 22.38 ms | `4.52x` |
| `IMEX-6` | `<= 1e-04` | `scipy-bdf-sparse` | `python_scipy` | 7.09 ms | 22.38 ms | `3.16x` |
| `IMEX-6` | `<= 1e-04` | `julia-kencarp4-sparse` | `julia_sciml` | 7.80 ms | 22.38 ms | `2.87x` |
| `IMEX-6` | `<= 1e-04` | `rust_peer_bpr353` | `rust_vigilode` | 9.62 ms | 22.38 ms | `2.33x` |
| `IMEX-6` | `<= 1e-04` | `c-sundials_ark436_klu` | `c_sundials` | 11.62 ms | 22.38 ms | `1.93x` |
| `IMEX-6` | `<= 1e-04` | `fortran-farkode-ark436-klu` | `fortran_imex` | 12.38 ms | 22.38 ms | `1.81x` |
| `IMEX-6` | `<= 1e-04` | `julia-kencarp47-sparse` | `julia_sciml` | 13.52 ms | 22.38 ms | `1.66x` |
| `IMEX-6` | `<= 1e-04` | `rust_peer_ark548l2sa` | `rust_vigilode` | 14.77 ms | 22.38 ms | `1.52x` |
| `ADV-1` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 28.97 ms | 42.99 ms | `1.48x` |
| `ADV-2` | `<= 1e-06` | `rust_peer_ark548l2sa` | `rust_vigilode` | 17.09 ms | 22.23 ms | `1.30x` |
| `ADV-2` | `<= 1e-04` | `rust_peer_ark548l2sa` | `rust_vigilode` | 5.84 ms | 7.65 ms | `1.31x` |
| `ADV-3` | `<= 1e-08` | `diffrax-kencarp4-fft` | `python_diffrax` | 16.96 ms | 18.99 ms | `1.12x` |
| `ADV-3` | `<= 1e-04` | `rust_peer_imex_ssp3_433` | `rust_vigilode` | 1.54 ms | 2.69 ms | `1.75x` |
| `ADV-3` | `<= 1e-04` | `diffrax-kencarp4-fft` | `python_diffrax` | 2.20 ms | 2.69 ms | `1.23x` |
| `ADV-3` | `<= 1e-04` | `rust_peer_sbdf3` | `rust_vigilode` | 2.20 ms | 2.69 ms | `1.23x` |
| `ADV-4` | `<= 1e-04` | `rust_peer_bpr353` | `rust_vigilode` | 2.01 ms | 2.27 ms | `1.13x` |

## 5. Arm Coverage & Failure Taxonomy (`err_dense_l2`)

| Arm | Ecosystem | Mode | Evaluated | `MATCHED` | `DIVERGED` | `WALL_CAP` | `MAX_STEPS` | `UNMATCHED` | `OOM_OR_ERROR` |
| :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `c-sundials_ark324_fftw` | `c_sundials` | `sundials_fftw` | 19 | 19 | 0 | 0 | 0 | 0 | 0 |
| `c-sundials_ark436_fftw` | `c_sundials` | `sundials_fftw` | 19 | 18 | 0 | 0 | 0 | 1 | 0 |
| `c-sundials_ark436_klu` | `c_sundials` | `sundials_klu` | 31 | 30 | 0 | 0 | 0 | 1 | 0 |
| `c-sundials_ark436_spgmr` | `c_sundials` | `sundials_spgmr` | 15 | 14 | 0 | 1 | 0 | 0 | 0 |
| `c-sundials_ark437_fftw` | `c_sundials` | `sundials_fftw` | 19 | 16 | 0 | 0 | 0 | 3 | 0 |
| `c-sundials_ark548_fftw` | `c_sundials` | `sundials_fftw` | 19 | 18 | 0 | 0 | 0 | 1 | 0 |
| `c-sundials_ark548_klu` | `c_sundials` | `sundials_klu` | 31 | 29 | 0 | 0 | 0 | 2 | 0 |
| `c-sundials_ark548_spgmr` | `c_sundials` | `sundials_spgmr` | 15 | 12 | 0 | 2 | 0 | 1 | 0 |
| `diffrax-kencarp3` | `python_diffrax` | `diffrax_verychord` | 12 | 5 | 0 | 7 | 0 | 0 | 0 |
| `diffrax-kencarp3-fft` | `python_diffrax` | `diffrax_rfft_diag` | 16 | 16 | 0 | 0 | 0 | 0 | 0 |
| `diffrax-kencarp4` | `python_diffrax` | `diffrax_verychord` | 12 | 4 | 0 | 8 | 0 | 0 | 0 |
| `diffrax-kencarp4-fft` | `python_diffrax` | `diffrax_rfft_diag` | 16 | 16 | 0 | 0 | 0 | 0 | 0 |
| `diffrax-kencarp5` | `python_diffrax` | `diffrax_verychord` | 12 | 4 | 0 | 8 | 0 | 0 | 0 |
| `diffrax-kencarp5-fft` | `python_diffrax` | `diffrax_rfft_diag` | 16 | 15 | 0 | 0 | 0 | 1 | 0 |
| `diffrax-sil3` | `python_diffrax` | `diffrax_verychord` | 12 | 2 | 0 | 10 | 0 | 0 | 0 |
| `diffrax-sil3-fft` | `python_diffrax` | `diffrax_rfft_diag` | 16 | 13 | 0 | 0 | 0 | 3 | 0 |
| `fortran-farkode-ark324-fftw` | `fortran_imex` | `farkode_fftw` | 19 | 19 | 0 | 0 | 0 | 0 | 0 |
| `fortran-farkode-ark436-fftw` | `fortran_imex` | `farkode_fftw` | 19 | 18 | 0 | 0 | 0 | 1 | 0 |
| `fortran-farkode-ark436-klu` | `fortran_imex` | `farkode_klu` | 31 | 30 | 0 | 0 | 0 | 1 | 0 |
| `fortran-farkode-ark436-spgmr` | `fortran_imex` | `farkode_spgmr` | 15 | 14 | 0 | 1 | 0 | 0 | 0 |
| `fortran-farkode-ark548-fftw` | `fortran_imex` | `farkode_fftw` | 19 | 18 | 0 | 0 | 0 | 1 | 0 |
| `fortran-farkode-ark548-klu` | `fortran_imex` | `farkode_klu` | 31 | 29 | 0 | 0 | 0 | 2 | 0 |
| `fortran-farkode-ark548-spgmr` | `fortran_imex` | `farkode_spgmr` | 15 | 12 | 0 | 2 | 0 | 1 | 0 |
| `fortran-hairer-rodas` | `fortran_imex` | `hairer_rodas` | 12 | 12 | 0 | 0 | 0 | 0 | 0 |
| `fortran-irkc` | `fortran_imex` | `irkc_chebyshev` | 19 | 3 | 0 | 16 | 0 | 0 | 0 |
| `fortran-pirock` | `fortran_imex` | `pirock_chebyshev` | 31 | 13 | 0 | 18 | 0 | 0 | 0 |
| `julia-imexssp222-fft` | `julia_sciml` | `fft` | 16 | 12 | 0 | 0 | 0 | 4 | 0 |
| `julia-imexssp222-sparse` | `julia_sciml` | `sparse` | 31 | 14 | 0 | 11 | 0 | 6 | 0 |
| `julia-imexssp3433-fft` | `julia_sciml` | `fft` | 16 | 16 | 0 | 0 | 0 | 0 | 0 |
| `julia-imexssp3433-sparse` | `julia_sciml` | `sparse` | 31 | 21 | 0 | 6 | 0 | 4 | 0 |
| `julia-kencarp3-fft` | `julia_sciml` | `fft` | 16 | 11 | 0 | 0 | 0 | 5 | 0 |
| `julia-kencarp3-sparse` | `julia_sciml` | `sparse` | 31 | 15 | 0 | 0 | 0 | 16 | 0 |
| `julia-kencarp4-fft` | `julia_sciml` | `fft` | 16 | 13 | 0 | 0 | 0 | 3 | 0 |
| `julia-kencarp4-sparse` | `julia_sciml` | `sparse` | 31 | 18 | 0 | 0 | 0 | 13 | 0 |
| `julia-kencarp47-fft` | `julia_sciml` | `fft` | 16 | 10 | 0 | 0 | 0 | 6 | 0 |
| `julia-kencarp47-sparse` | `julia_sciml` | `sparse` | 31 | 15 | 0 | 0 | 0 | 16 | 0 |
| `julia-kencarp5-fft` | `julia_sciml` | `fft` | 16 | 13 | 0 | 0 | 0 | 3 | 0 |
| `julia-kencarp5-sparse` | `julia_sciml` | `sparse` | 31 | 15 | 0 | 0 | 0 | 16 | 0 |
| `julia-sbdf2-fft` | `julia_sciml` | `fft` | 16 | 11 | 0 | 0 | 0 | 5 | 0 |
| `julia-sbdf2-sparse` | `julia_sciml` | `sparse` | 31 | 13 | 0 | 13 | 0 | 5 | 0 |
| `julia-sbdf3-fft` | `julia_sciml` | `fft` | 16 | 11 | 0 | 0 | 0 | 5 | 0 |
| `julia-sbdf3-sparse` | `julia_sciml` | `sparse` | 31 | 14 | 0 | 12 | 0 | 5 | 0 |
| `julia-sbdf4-fft` | `julia_sciml` | `fft` | 16 | 11 | 0 | 0 | 0 | 5 | 0 |
| `julia-sbdf4-sparse` | `julia_sciml` | `sparse` | 31 | 14 | 0 | 12 | 0 | 5 | 0 |
| `rust_peer_ark324l2sa` | `rust_vigilode` | `rust_primary` | 31 | 30 | 0 | 0 | 0 | 1 | 0 |
| `rust_peer_ark548l2sa` | `rust_vigilode` | `rust_primary` | 31 | 21 | 0 | 0 | 0 | 10 | 0 |
| `rust_peer_ars443` | `rust_vigilode` | `rust_primary` | 31 | 31 | 0 | 0 | 0 | 0 | 0 |
| `rust_peer_bpr353` | `rust_vigilode` | `rust_primary` | 31 | 31 | 0 | 0 | 0 | 0 | 0 |
| `rust_peer_imex_ssp3_433` | `rust_vigilode` | `rust_primary` | 31 | 28 | 0 | 0 | 0 | 3 | 0 |
| `rust_peer_sbdf2` | `rust_vigilode` | `rust_primary` | 31 | 23 | 0 | 0 | 0 | 8 | 0 |
| `rust_peer_sbdf3` | `rust_vigilode` | `rust_primary` | 31 | 30 | 0 | 0 | 0 | 1 | 0 |
| `scipy-bdf-sparse` | `python_scipy` | `scipy_sparse` | 31 | 28 | 0 | 0 | 0 | 3 | 0 |
| `scipy-radau-sparse` | `python_scipy` | `scipy_sparse` | 31 | 31 | 0 | 0 | 0 | 0 | 0 |
| `vigilode_mf_krylov_current_w_v2` | `rust_vigilode` | `rust_krylov` | 15 | 10 | 0 | 0 | 0 | 5 | 0 |
| `vigilode_mf_krylov_no_recycling` | `rust_vigilode` | `rust_krylov` | 15 | 10 | 0 | 0 | 0 | 5 | 0 |
| `vigilode_ros_imex_ark43` | `rust_vigilode` | `rust_primary` | 31 | 28 | 0 | 0 | 0 | 3 | 0 |
| `vigilode_ros_imex_ark43_dc` | `rust_vigilode` | `rust_primary` | 31 | 28 | 0 | 0 | 0 | 3 | 0 |

## 6. Non-Peer Dense/Banded Unsplit Scaling Arms (`diffrax_verychord`, `fortran-hairer-rodas`) & `IMEX-3` (`n=4096`) Probe

Note: Diffrax lacks a sparse LU backend on CPU, so `diffrax_verychord` runs dense `O(n^3)` Jacobians on `n<=512` (`IMEX-5, IMEX-6, ADV-1, ADV-4`). Classic Fortran Hairer `RODAS` (`fortran-hairer-rodas`, unsplit 4(3) Rosenbrock) uses exact `O(n)` banded LAPACK (`MLJAC=1, MUJAC=1`) on tridiagonal `IMEX-6` and exact `O(n^3)` dense LAPACK on periodic `IMEX-5, ADV-1, ADV-4`. These arms evaluate only the 4 small (`n<=512`) cases (`12` cells) and are segregated here so dense/unsplit scaling is never conflated with general IMEX peers.

| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |
| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |
| `diffrax-kencarp3` | `python_diffrax` | 5 | `2050.41x` | `1689.86x` | 324.00x / 6632.82x | 5 / 0 / 0 | — | — |
| `diffrax-kencarp4` | `python_diffrax` | 4 | `892.20x`* | `753.90x` | 249.59x / 2245.05x | 4 / 0 / 0 | — | — |
| `diffrax-kencarp5` | `python_diffrax` | 4 | `490.47x`* | `602.55x` | 400.55x / 1370.20x | 4 / 0 / 0 | — | — |
| `diffrax-sil3` | `python_diffrax` | 2 | `276.88x`* | `132.31x` | 33.66x / 520.09x | 2 / 0 / 0 | — | — |
| `fortran-hairer-rodas` | `fortran_imex` | 11 | `16.24x` | `3.44x` | 0.01x / 32.44x | 8 / 0 / 3 | — | 0.54x |

_*Note: `Joint < 5` — small survivorship-filtered sample; interpret median cautiously alongside Section 5 coverage._

### 6.1 Hairer `RODAS` Two-Regime Breakdown (`O(n)` Banded vs `O(n^3)` Dense)

- **Banded Tridiagonal `O(n)` (`IMEX-6`, `3/3` matched)**: `fortran-hairer-rodas` beats `vigilode_ros_imex_ark43` on **all `3/3` cells** by `15.57x`–`67.92x` (median `32.14x` faster than VigilODE — fastest solver across all 5 ecosystems on noncommuting stiff `IMEX-6`).
- **Dense Periodic `O(n^3)` (`IMEX-5, ADV-1, ADV-4`, `8` jointly matched)**: `vigilode_ros_imex_ark43` beats dense `fortran-hairer-rodas` on **all `8/8` cells** by `14.94x`–`32.44x` (median `20.05x`), reflecting `O(n^3)` dense OpenBLAS LU scaling vs `O(n)` sparse LU.

- `diffrax-kencarp4-dense-probe` on `IMEX-3` (`n=4096`): status=`WALL_CAP`, elapsed=`8.12s` (Dense Jacobian XLA compilation/solve exceeded subprocess wall cap)

## 7. Same-Achieved-Error Frontier Tables (`err_dense_l2 <= target`)

### `IMEX-1` (`n=8192`, `tf=0.5`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 14.87 ms | 55.34 ms | 3.713e-05 | 1.407e-05 | 10/0 | 43/73/0/30 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 18.79 ms | 55.32 ms | 7.071e-05 | 6.204e-05 | 8/0 | 51/91/0/40 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 348.96 ms | 256.2 us | 7.071e-05 | 6.204e-05 | 8/0 | 51/91/8/40 | 31 calls / 29093720 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 24.93 ms | 55.32 ms | 4.573e-05 | 1.542e-05 | 9/0 | 66/120/0/54 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 30.80 ms | 55.32 ms | 8.715e-05 | 8.715e-05 | 9/0 | 86/149/0/63 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 415.18 ms | 85.1 us | 8.715e-05 | 8.715e-05 | 9/0 | 86/149/9/63 | 31 calls / 29093720 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 3.43 ms | 1.186 s | 6.411e-05 | 3.367e-05 | 8/0 | None/None/None/None | 6776 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 3.82 ms | 1.153 s | 3.109e-05 | 4.620e-06 | 6/0 | None/None/None/None | 6600 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 4.84 ms | 1.137 s | 5.734e-05 | 6.859e-07 | 6/0 | None/None/None/None | 6424 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 3.91 ms | 1.163 s | 8.501e-05 | 7.686e-05 | 11/0 | None/None/None/None | 6312 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 11.76 ms | 55.02 ms | 8.436e-05 | 8.436e-05 | 8/0 | 35/59/0/24 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 16.24 ms | 54.99 ms | 3.340e-05 | 6.919e-06 | 7/0 | 45/80/0/35 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 289.06 ms | 55.1 us | 3.340e-05 | 6.919e-06 | 7/0 | 45/80/7/35 | 31 calls / 29093720 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 26.76 ms | 54.99 ms | 2.051e-05 | 8.094e-07 | 8/0 | 78/134/0/56 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 348.57 ms | 85.1 us | 2.051e-05 | 8.094e-07 | 8/0 | 78/134/8/56 | 31 calls / 29093720 B (solve) |
| `fortran-irkc` | `MATCHED` | 359.57 ms | 0.0 us | 4.940e-05 | 4.481e-05 | 13/0 | None/160/159/None | 19169284 calls / 460324864 B (solve) |
| `fortran-pirock` | `MATCHED` | 107.09 ms | 1.0 us | 3.661e-05 | 3.338e-05 | 22/0 | None/241/22/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 9.85 ms | 10.09 ms | 9.913e-06 | 7.910e-06 | 20/0 | 40/81/40/80 | 3055304 B solve |
| `julia-imexssp222-sparse` | `MATCHED` | 500.12 ms | 485.96 ms | 9.913e-06 | 7.910e-06 | 20/0 | 40/81/40/80 | 5057592 B solve |
| `julia-imexssp3433-fft` | `MATCHED` | 19.09 ms | 19.07 ms | 9.474e-08 | 5.428e-08 | 20/0 | 80/161/80/160 | 3329624 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 980.82 ms | 1.015 s | 9.474e-08 | 5.428e-08 | 20/0 | 80/161/80/160 | 5321160 B solve |
| `julia-kencarp3-fft` | `MATCHED` | 4.65 ms | 11.37 ms | 6.218e-05 | 5.750e-05 | 6/0 | 18/30/27/33 | 256 B/step; 3527392 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 348.90 ms | 274.91 ms | 8.350e-05 | 6.996e-05 | 6/0 | 18/30/27/33 | 0 B/step; 5517520 B solve |
| `julia-kencarp4-fft` | `MATCHED` | 5.84 ms | 6.11 ms | 1.268e-05 | 3.750e-06 | 5/0 | 25/38/35/40 | 384 B/step; 3800672 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 348.44 ms | 321.60 ms | 6.626e-05 | 9.328e-06 | 3/0 | 15/27/24/27 | 0 B/step; 5782224 B solve |
| `julia-kencarp47-fft` | `MATCHED` | 5.66 ms | 5.93 ms | 3.817e-05 | 1.059e-06 | 4/0 | 24/38/35/39 | 448 B/step; 3936576 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 409.77 ms | 520.84 ms | 5.106e-05 | 2.330e-06 | 3/0 | 18/33/30/33 | 0 B/step; 5914160 B solve |
| `julia-kencarp5-fft` | `MATCHED` | 8.16 ms | 8.13 ms | 1.480e-05 | 1.980e-07 | 5/0 | 35/50/47/52 | 512 B/step; 4073568 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 425.13 ms | 446.12 ms | 5.428e-05 | 1.026e-06 | 3/0 | 21/37/34/37 | 0 B/step; 6046288 B solve |
| `julia-sbdf2-fft` | `MATCHED` | 9.91 ms | 5.35 ms | 8.471e-05 | 1.159e-05 | 40/0 | 41/121/40/80 | 3120432 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 514.19 ms | 246.19 ms | 8.471e-05 | 1.159e-05 | 40/0 | 41/121/40/80 | 5121952 B solve |
| `julia-sbdf3-fft` | `MATCHED` | 10.16 ms | 5.79 ms | 8.372e-05 | 2.003e-05 | 40/0 | 41/121/40/80 | 3255744 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 499.11 ms | 279.65 ms | 8.372e-05 | 2.003e-05 | 40/0 | 41/121/40/80 | 5253168 B solve |
| `julia-sbdf4-fft` | `MATCHED` | 10.13 ms | 5.54 ms | 8.372e-05 | 2.145e-05 | 40/0 | 41/121/40/80 | 3391056 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 551.76 ms | 265.37 ms | 8.372e-05 | 2.145e-05 | 40/0 | 41/121/40/80 | 5384384 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 2.15 ms | 0.0 us | 7.214e-05 | 5.726e-05 | 8/0 | 33/9/8/24 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 4.34 ms | 0.0 us | 6.592e-05 | 9.130e-07 | 7/0 | 57/8/7/49 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 3.42 ms | 0.0 us | 3.762e-06 | 2.556e-06 | 10/0 | 51/11/5/40 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 3.34 ms | 0.0 us | 6.982e-06 | 4.814e-06 | 10/0 | 51/11/5/40 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 2.90 ms | 0.0 us | 7.014e-07 | 4.085e-07 | 10/0 | 51/11/5/40 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 2.61 ms | 0.0 us | 6.946e-05 | 5.851e-05 | 20/0 | 26/21/14/24 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 2.24 ms | 0.0 us | 3.456e-05 | 3.027e-05 | 10/0 | 23/13/5/18 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 259.55 ms | — | 5.097e-05 | 2.198e-05 | —/— | None/None/5/None | 3927914 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 485.23 ms | — | 4.065e-05 | 2.428e-06 | —/— | None/None/6/None | 4398565 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 5.20 ms | 0.0 us | 9.341e-05 | 2.473e-05 | 7/0 | 42/7/7/35 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 8.92 ms | 0.0 us | 9.341e-05 | 2.473e-05 | 7/0 | 42/7/7/42 | 0 allocs (hot-loop) |

### `IMEX-1` (`n=8192`, `tf=0.5`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 42.12 ms | 55.34 ms | 4.772e-07 | 4.394e-07 | 28/0 | 115/199/0/84 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 31.85 ms | 55.32 ms | 4.570e-07 | 1.064e-07 | 14/0 | 87/157/0/70 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 438.98 ms | 256.2 us | 4.570e-07 | 1.064e-07 | 14/0 | 87/157/9/70 | 31 calls / 29093720 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 39.14 ms | 55.32 ms | 9.894e-07 | 4.394e-07 | 14/0 | 101/185/0/84 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 46.09 ms | 55.32 ms | 6.917e-07 | 1.149e-07 | 14/0 | 126/224/0/98 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 535.80 ms | 85.1 us | 6.917e-07 | 1.149e-07 | 14/0 | 126/224/11/98 | 31 calls / 29093720 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 10.08 ms | 1.186 s | 5.032e-07 | 2.690e-07 | 27/0 | None/None/None/None | 6744 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 6.07 ms | 1.153 s | 7.317e-07 | 1.539e-07 | 10/0 | None/None/None/None | 6568 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 8.74 ms | 1.137 s | 3.942e-07 | 4.846e-09 | 11/0 | None/None/None/None | 6376 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 25.03 ms | 1.163 s | 7.949e-07 | 7.949e-07 | 80/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 40.11 ms | 55.02 ms | 4.689e-07 | 4.461e-07 | 28/0 | 115/199/0/84 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 32.32 ms | 54.99 ms | 4.570e-07 | 1.063e-07 | 14/0 | 87/157/0/70 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 454.84 ms | 55.1 us | 4.570e-07 | 1.063e-07 | 14/0 | 87/157/10/70 | 31 calls / 29093720 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 46.57 ms | 54.99 ms | 6.917e-07 | 5.018e-08 | 14/0 | 126/224/0/98 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 563.62 ms | 85.1 us | 6.917e-07 | 5.018e-08 | 14/0 | 126/224/12/98 | 31 calls / 29093720 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 19169284 calls / 460324864 B (solve) |
| `fortran-pirock` | `MATCHED` | 659.97 ms | 1.0 us | 5.841e-07 | 5.841e-07 | 145/1 | None/1049/145/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 38.90 ms | 10.09 ms | 6.104e-07 | 4.916e-07 | 80/0 | 160/321/160/320 | 3066824 B solve |
| `julia-imexssp222-sparse` | `MATCHED` | 1.974 s | 485.96 ms | 6.104e-07 | 4.916e-07 | 80/0 | 160/321/160/320 | 5057592 B solve |
| `julia-imexssp3433-fft` | `MATCHED` | 19.09 ms | 19.07 ms | 9.474e-08 | 5.428e-08 | 20/0 | 80/161/80/160 | 3329624 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 980.82 ms | 1.015 s | 9.474e-08 | 5.428e-08 | 20/0 | 80/161/80/160 | 5321160 B solve |
| `julia-kencarp3-fft` | `MATCHED` | 14.44 ms | 11.37 ms | 6.816e-07 | 6.326e-07 | 23/0 | 69/85/82/105 | 256 B/step; 3531744 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 1.173 s | 274.91 ms | 4.910e-07 | 4.579e-07 | 26/0 | 78/96/93/119 | 0 B/step; 5517520 B solve |
| `julia-kencarp4-fft` | `MATCHED` | 9.72 ms | 6.11 ms | 8.723e-07 | 2.310e-07 | 9/0 | 45/61/58/67 | 384 B/step; 3802208 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 1.051 s | 321.60 ms | 5.343e-07 | 1.689e-07 | 9/0 | 45/65/62/71 | 0 B/step; 5782224 B solve |
| `julia-kencarp47-fft` | `MATCHED` | 11.28 ms | 5.93 ms | 8.682e-07 | 2.920e-08 | 9/0 | 54/73/70/79 | 448 B/step; 3938816 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 984.59 ms | 520.84 ms | 9.071e-07 | 5.047e-08 | 8/0 | 48/69/66/74 | 0 B/step; 5914160 B solve |
| `julia-kencarp5-fft` | `MATCHED` | 14.83 ms | 8.13 ms | 6.855e-07 | 1.276e-08 | 10/0 | 70/90/87/97 | 512 B/step; 4076128 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 914.95 ms | 446.12 ms | 8.598e-07 | 3.426e-08 | 8/0 | 56/79/76/84 | 0 B/step; 6046288 B solve |
| `julia-sbdf2-fft` | `MATCHED` | 157.61 ms | 5.35 ms | 4.243e-07 | 4.449e-08 | 640/0 | 641/1921/640/1280 | 3158832 B solve |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `MATCHED` | 160.67 ms | 5.79 ms | 3.712e-07 | 7.973e-08 | 640/0 | 641/1921/640/1280 | 3294144 B solve |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `MATCHED` | 163.15 ms | 5.54 ms | 3.982e-07 | 8.540e-08 | 640/0 | 641/1921/640/1280 | 3429456 B solve |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 6.30 ms | 0.0 us | 5.406e-07 | 5.011e-07 | 25/0 | 100/25/25/75 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 6.62 ms | 0.0 us | 8.433e-07 | 1.468e-08 | 11/0 | 89/12/11/77 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 6.63 ms | 0.0 us | 4.967e-07 | 3.322e-07 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 6.41 ms | 0.0 us | 9.545e-07 | 6.418e-07 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 2.90 ms | 0.0 us | 7.014e-07 | 4.085e-07 | 10/0 | 51/11/5/40 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 29.95 ms | 0.0 us | 2.890e-07 | 2.312e-07 | 320/0 | 326/321/214/324 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 5.14 ms | 0.0 us | 6.723e-07 | 4.845e-07 | 40/0 | 52/42/21/48 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 522.03 ms | — | 4.352e-07 | 2.520e-07 | —/— | None/None/10/None | 4060020 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 784.08 ms | — | 4.591e-07 | 1.549e-08 | —/— | None/None/10/None | 4466391 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 6.47 ms | 0.0 us | 7.892e-07 | 2.611e-07 | 10/0 | 60/10/10/50 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 12.80 ms | 0.0 us | 7.892e-07 | 2.611e-07 | 10/0 | 60/10/10/60 | 0 allocs (hot-loop) |

### `IMEX-1` (`n=8192`, `tf=0.5`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 161.98 ms | 55.34 ms | 4.704e-09 | 3.950e-09 | 111/0 | 447/780/0/333 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 69.91 ms | 55.32 ms | 8.765e-09 | 4.254e-09 | 31/0 | 189/344/0/155 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 609.06 ms | 256.2 us | 8.765e-09 | 4.254e-09 | 31/0 | 189/344/11/155 | 31 calls / 29093720 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 124.05 ms | 55.32 ms | 8.064e-10 | 2.060e-10 | 45/0 | 318/588/0/270 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 64.73 ms | 55.32 ms | 9.634e-09 | 2.472e-09 | 20/0 | 174/314/0/140 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 680.97 ms | 85.1 us | 9.634e-09 | 2.472e-09 | 20/0 | 174/314/12/140 | 31 calls / 29093720 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 44.32 ms | 1.186 s | 4.238e-09 | 2.364e-09 | 122/0 | None/None/None/None | 6712 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 14.83 ms | 1.153 s | 5.892e-09 | 1.217e-09 | 26/0 | None/None/None/None | 6520 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 18.66 ms | 1.137 s | 7.537e-09 | 7.628e-11 | 24/0 | None/None/None/None | 6344 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 229.23 ms | 1.163 s | 7.939e-09 | 7.939e-09 | 776/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 156.73 ms | 55.02 ms | 5.089e-09 | 5.089e-09 | 111/0 | 447/780/0/333 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 71.31 ms | 54.99 ms | 8.765e-09 | 1.716e-09 | 31/0 | 189/344/0/155 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 606.57 ms | 55.1 us | 8.765e-09 | 1.716e-09 | 31/0 | 189/344/12/155 | 31 calls / 29093720 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 66.36 ms | 54.99 ms | 9.634e-09 | 1.219e-09 | 20/0 | 174/314/0/140 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 645.40 ms | 85.1 us | 9.634e-09 | 1.219e-09 | 20/0 | 174/314/13/140 | 31 calls / 29093720 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 19169284 calls / 460324864 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.0 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 316.31 ms | 10.09 ms | 9.516e-09 | 7.670e-09 | 640/0 | 1280/2561/1280/2560 | 3174344 B solve |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 75.79 ms | 19.07 ms | 1.510e-09 | 8.895e-10 | 80/0 | 320/641/320/640 | 3348824 B solve |
| `julia-imexssp3433-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-fft` | `MATCHED` | 51.14 ms | 11.37 ms | 8.538e-09 | 8.052e-09 | 84/0 | 252/271/268/352 | 256 B/step; 3547360 B solve |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-fft` | `MATCHED` | 26.00 ms | 6.11 ms | 4.023e-09 | 1.211e-09 | 27/0 | 135/156/153/180 | 384 B/step; 3809120 B solve |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-fft` | `MATCHED` | 29.28 ms | 5.93 ms | 5.633e-09 | 3.161e-10 | 26/0 | 156/180/177/203 | 448 B/step; 3946432 B solve |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-fft` | `MATCHED` | 32.42 ms | 8.13 ms | 5.718e-09 | 5.789e-11 | 25/0 | 175/200/197/222 | 512 B/step; 4083808 B solve |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-fft` | `MATCHED` | 1.287 s | 5.35 ms | 6.619e-09 | 1.673e-09 | 5120/0 | 5121/15361/5120/10240 | 3445552 B solve |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `MATCHED` | 1.329 s | 5.79 ms | 5.818e-09 | 2.274e-09 | 5120/0 | 5121/15361/5120/10240 | 3580864 B solve |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `MATCHED` | 1.323 s | 5.54 ms | 6.233e-09 | 2.362e-09 | 5120/0 | 5121/15361/5120/10240 | 3716176 B solve |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 25.99 ms | 0.0 us | 5.958e-09 | 5.958e-09 | 102/0 | 408/102/102/306 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 25.87 ms | 0.0 us | 7.889e-09 | 5.353e-09 | 80/0 | 400/80/53/320 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 49.75 ms | 0.0 us | 1.968e-09 | 1.334e-09 | 160/0 | 800/160/85/640 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 21.91 ms | 0.0 us | 1.510e-09 | 8.895e-10 | 80/0 | 400/80/53/320 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 233.45 ms | 0.0 us | 4.530e-09 | 3.614e-09 | 2560/0 | 2566/2561/1366/2564 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 32.14 ms | 0.0 us | 1.405e-09 | 9.481e-10 | 320/0 | 332/322/213/328 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 723.03 ms | — | 8.582e-09 | 8.582e-09 | —/— | None/None/14/None | 4145153 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 1.239 s | — | 4.669e-09 | 7.668e-11 | —/— | None/None/14/None | 5523073 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 29.24 ms | 0.0 us | 1.587e-09 | 3.392e-10 | 36/0 | 216/36/36/180 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 53.92 ms | 0.0 us | 1.587e-09 | 3.392e-10 | 36/0 | 216/36/36/216 | 0 allocs (hot-loop) |

### `IMEX-2` (`n=8192`, `tf=0.5`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 10.40 ms | 87.6 us | 5.929e-05 | 4.196e-05 | 7/0 | 31/52/0/21 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 15.98 ms | 87.0 us | 5.471e-05 | 4.371e-05 | 7/0 | 45/80/0/35 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 296.13 ms | 61.3 us | 5.471e-05 | 4.371e-05 | 7/0 | 45/80/7/35 | 31 calls / 29093720 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 16.59 ms | 88.4 us | 7.501e-05 | 9.270e-06 | 6/0 | 45/81/0/36 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 23.23 ms | 95.7 us | 5.103e-05 | 1.120e-05 | 7/0 | 70/119/0/49 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 315.14 ms | 83.1 us | 5.103e-05 | 1.120e-05 | 7/0 | 70/119/7/49 | 31 calls / 29093720 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 2.79 ms | 1.060 s | 8.890e-05 | 5.179e-05 | 7/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 4.63 ms | 1.411 s | 5.111e-05 | 6.500e-06 | 6/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 5.28 ms | 1.340 s | 8.131e-05 | 7.961e-06 | 6/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 3.48 ms | 1.253 s | 9.455e-05 | 8.577e-05 | 8/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 9.74 ms | 79.4 us | 9.928e-05 | 9.561e-05 | 6/0 | 27/45/0/18 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 14.41 ms | 81.3 us | 3.245e-05 | 1.011e-05 | 6/0 | 39/69/0/30 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 272.40 ms | 59.9 us | 3.245e-05 | 1.011e-05 | 6/0 | 39/69/6/30 | 31 calls / 29093720 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 22.83 ms | 81.5 us | 2.335e-05 | 4.997e-06 | 7/0 | 70/119/0/49 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 323.19 ms | 61.6 us | 2.335e-05 | 4.997e-06 | 7/0 | 70/119/7/49 | 31 calls / 29093720 B (solve) |
| `fortran-irkc` | `MATCHED` | 340.00 ms | 0.0 us | 7.003e-05 | 7.003e-05 | 12/0 | None/131/130/None | 7577604 calls / 182124544 B (solve) |
| `fortran-pirock` | `MATCHED` | 493.29 ms | 1.8 us | 2.929e-05 | 2.929e-05 | 67/0 | None/516/67/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 20.35 ms | 10.53 ms | 4.799e-05 | 4.799e-05 | 40/0 | 80/161/80/160 | 3059144 B solve |
| `julia-imexssp222-sparse` | `MATCHED` | 991.09 ms | 498.39 ms | 4.799e-05 | 4.799e-05 | 40/0 | 80/161/80/160 | 5057592 B solve |
| `julia-imexssp3433-fft` | `MATCHED` | 19.47 ms | 19.24 ms | 2.995e-06 | 2.995e-06 | 20/0 | 80/161/80/160 | 3329624 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 983.20 ms | 997.65 ms | 2.995e-06 | 2.995e-06 | 20/0 | 80/161/80/160 | 5321160 B solve |
| `julia-kencarp3-fft` | `MATCHED` | 4.75 ms | 4.70 ms | 8.897e-05 | 8.123e-05 | 6/0 | 18/28/25/31 | 256 B/step; 3527392 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 251.72 ms | 171.65 ms | 5.257e-05 | 4.870e-05 | 4/0 | 12/23/20/24 | 0 B/step; 5517520 B solve |
| `julia-kencarp4-fft` | `MATCHED` | 5.92 ms | 6.05 ms | 1.375e-05 | 2.770e-06 | 5/0 | 25/37/34/39 | 384 B/step; 3800672 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 300.37 ms | 230.57 ms | 5.348e-05 | 8.446e-06 | 3/0 | 15/27/24/27 | 0 B/step; 5782224 B solve |
| `julia-kencarp47-fft` | `MATCHED` | 5.96 ms | 7.14 ms | 2.592e-05 | 1.083e-06 | 4/0 | 24/38/35/39 | 448 B/step; 3936576 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 376.57 ms | 604.26 ms | 5.589e-05 | 2.150e-06 | 3/0 | 18/33/30/33 | 0 B/step; 5914160 B solve |
| `julia-kencarp5-fft` | `MATCHED` | 7.58 ms | 8.69 ms | 1.163e-05 | 9.611e-07 | 5/0 | 35/49/46/51 | 512 B/step; 4073568 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 333.95 ms | 322.25 ms | 5.016e-05 | 7.968e-06 | 2/0 | 14/27/24/26 | 0 B/step; 6046288 B solve |
| `julia-sbdf2-fft` | `MATCHED` | 9.78 ms | 5.46 ms | 3.572e-05 | 1.489e-05 | 40/0 | 41/121/40/80 | 3120432 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 545.06 ms | 289.96 ms | 3.572e-05 | 1.489e-05 | 40/0 | 41/121/40/80 | 5122032 B solve |
| `julia-sbdf3-fft` | `MATCHED` | 10.81 ms | 5.52 ms | 3.342e-05 | 1.510e-05 | 40/0 | 41/121/40/80 | 3255744 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 514.90 ms | 248.09 ms | 3.342e-05 | 1.510e-05 | 40/0 | 41/121/40/80 | 5253168 B solve |
| `julia-sbdf4-fft` | `MATCHED` | 10.76 ms | 5.83 ms | 3.361e-05 | 1.643e-05 | 40/0 | 41/121/40/80 | 3391056 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 514.38 ms | 546.80 ms | 3.361e-05 | 1.643e-05 | 40/0 | 41/121/40/80 | 5384384 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 2.13 ms | 0.0 us | 7.454e-05 | 5.954e-05 | 8/0 | 33/9/8/24 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 4.25 ms | 0.0 us | 7.185e-05 | 6.847e-06 | 7/0 | 57/8/7/49 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 3.40 ms | 0.0 us | 9.285e-07 | 8.607e-07 | 10/0 | 51/11/5/40 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 3.27 ms | 0.0 us | 2.332e-06 | 2.214e-06 | 10/0 | 51/11/5/40 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 2.88 ms | 0.0 us | 2.293e-05 | 2.293e-05 | 10/0 | 51/11/5/40 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 2.56 ms | 0.0 us | 4.625e-05 | 4.579e-05 | 20/0 | 26/21/14/24 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 2.22 ms | 0.0 us | 2.972e-05 | 2.972e-05 | 10/0 | 23/13/5/18 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 266.81 ms | — | 6.951e-05 | 4.784e-05 | —/— | None/None/5/None | 3865769 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 330.44 ms | — | 4.135e-05 | 4.685e-06 | —/— | None/None/4/None | 4074315 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 5.23 ms | 0.0 us | 7.337e-05 | 1.190e-05 | 7/0 | 42/7/7/35 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 8.92 ms | 0.0 us | 7.337e-05 | 1.190e-05 | 7/0 | 42/7/7/42 | 0 allocs (hot-loop) |

### `IMEX-2` (`n=8192`, `tf=0.5`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 25.76 ms | 87.6 us | 4.659e-07 | 3.264e-07 | 18/0 | 75/129/0/54 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 18.72 ms | 87.0 us | 8.291e-07 | 2.954e-07 | 8/0 | 51/91/0/40 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 284.17 ms | 61.3 us | 8.291e-07 | 2.954e-07 | 8/0 | 51/91/7/40 | 31 calls / 29093720 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 25.22 ms | 88.4 us | 7.189e-07 | 2.595e-07 | 9/0 | 66/120/0/54 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 33.64 ms | 95.7 us | 4.836e-07 | 3.988e-07 | 10/0 | 94/164/0/70 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 331.98 ms | 83.1 us | 4.836e-07 | 3.988e-07 | 10/0 | 94/164/7/70 | 31 calls / 29093720 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 7.15 ms | 1.060 s | 6.885e-07 | 6.885e-07 | 19/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 6.97 ms | 1.411 s | 8.206e-07 | 2.168e-07 | 10/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 7.47 ms | 1.340 s | 6.840e-07 | 5.710e-08 | 9/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 19.38 ms | 1.253 s | 8.566e-07 | 8.454e-07 | 53/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 26.30 ms | 79.4 us | 4.659e-07 | 4.496e-07 | 18/0 | 75/129/0/54 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 20.23 ms | 81.3 us | 8.291e-07 | 2.881e-07 | 8/0 | 51/91/0/40 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 318.97 ms | 59.9 us | 8.291e-07 | 2.881e-07 | 8/0 | 51/91/8/40 | 31 calls / 29093720 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 34.38 ms | 81.5 us | 4.836e-07 | 1.023e-07 | 10/0 | 94/164/0/70 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 381.77 ms | 61.6 us | 4.836e-07 | 1.023e-07 | 10/0 | 94/164/8/70 | 31 calls / 29093720 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 7577604 calls / 182124544 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.8 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 158.58 ms | 10.53 ms | 8.034e-07 | 8.034e-07 | 320/0 | 640/1281/640/1280 | 3112904 B solve |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 38.75 ms | 19.24 ms | 3.826e-07 | 3.826e-07 | 40/0 | 160/321/160/320 | 3336024 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 2.007 s | 997.65 ms | 3.826e-07 | 3.826e-07 | 40/0 | 160/321/160/320 | 5321160 B solve |
| `julia-kencarp3-fft` | `MATCHED` | 12.73 ms | 4.70 ms | 8.757e-07 | 8.422e-07 | 19/0 | 57/73/70/89 | 256 B/step; 3530720 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 874.69 ms | 171.65 ms | 7.183e-07 | 7.183e-07 | 18/0 | 54/72/69/87 | 0 B/step; 5517520 B solve |
| `julia-kencarp4-fft` | `MATCHED` | 9.65 ms | 6.05 ms | 4.908e-07 | 2.170e-07 | 9/0 | 45/61/58/67 | 384 B/step; 3802208 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 683.64 ms | 230.57 ms | 5.425e-07 | 2.306e-07 | 8/0 | 40/59/56/64 | 0 B/step; 5782224 B solve |
| `julia-kencarp47-fft` | `MATCHED` | 10.54 ms | 7.14 ms | 9.082e-07 | 5.858e-08 | 8/0 | 48/67/64/72 | 448 B/step; 3938368 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 866.29 ms | 604.26 ms | 8.178e-07 | 6.839e-08 | 8/0 | 48/70/67/75 | 0 B/step; 5914160 B solve |
| `julia-kencarp5-fft` | `MATCHED` | 12.76 ms | 8.69 ms | 7.418e-07 | 6.781e-08 | 9/0 | 63/82/79/88 | 512 B/step; 4075616 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 957.38 ms | 322.25 ms | 6.832e-07 | 7.648e-08 | 7/0 | 49/70/67/74 | 0 B/step; 6046288 B solve |
| `julia-sbdf2-fft` | `MATCHED` | 78.61 ms | 5.46 ms | 6.858e-07 | 2.334e-07 | 320/0 | 321/961/320/640 | 3138352 B solve |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `MATCHED` | 82.14 ms | 5.52 ms | 5.961e-07 | 2.498e-07 | 320/0 | 321/961/320/640 | 3273664 B solve |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `MATCHED` | 83.69 ms | 5.83 ms | 6.401e-07 | 2.680e-07 | 320/0 | 321/961/320/640 | 3408976 B solve |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 5.23 ms | 0.0 us | 3.844e-07 | 3.710e-07 | 21/0 | 84/21/21/63 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 5.38 ms | 0.0 us | 9.858e-07 | 8.972e-08 | 9/0 | 73/10/9/63 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 3.40 ms | 0.0 us | 9.285e-07 | 8.607e-07 | 10/0 | 51/11/5/40 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 6.29 ms | 0.0 us | 3.168e-07 | 3.023e-07 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 10.83 ms | 0.0 us | 3.826e-07 | 3.826e-07 | 40/0 | 200/40/21/160 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 15.06 ms | 0.0 us | 7.648e-07 | 7.499e-07 | 160/0 | 166/161/86/164 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 5.03 ms | 0.0 us | 5.564e-07 | 5.564e-07 | 40/0 | 52/42/21/48 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 495.53 ms | — | 2.961e-07 | 1.865e-07 | —/— | None/None/9/None | 3997145 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 544.90 ms | — | 8.934e-07 | 4.712e-08 | —/— | None/None/6/None | 4271713 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 7.11 ms | 0.0 us | 6.323e-07 | 1.729e-07 | 11/0 | 66/11/11/55 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 13.80 ms | 0.0 us | 6.323e-07 | 1.729e-07 | 11/0 | 66/11/11/66 | 0 allocs (hot-loop) |

### `IMEX-2` (`n=8192`, `tf=0.5`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 184.10 ms | 87.6 us | 1.789e-09 | 9.982e-10 | 127/1 | 511/892/0/381 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 63.16 ms | 87.0 us | 2.356e-09 | 7.627e-10 | 28/0 | 171/311/0/140 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 403.98 ms | 61.3 us | 2.356e-09 | 7.627e-10 | 28/0 | 171/311/7/140 | 31 calls / 29093720 B (solve) |
| `c-sundials_ark437_fftw` | `UNMATCHED` | — | 88.4 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 58.21 ms | 95.7 us | 2.570e-09 | 5.379e-10 | 17/0 | 150/269/0/119 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 310.53 ms | 83.1 us | 2.570e-09 | 5.379e-10 | 17/0 | 150/269/5/119 | 31 calls / 29093720 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 31.72 ms | 1.060 s | 6.429e-09 | 4.297e-09 | 86/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 17.35 ms | 1.411 s | 6.623e-09 | 1.488e-09 | 25/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 17.86 ms | 1.340 s | 5.280e-09 | 1.699e-10 | 22/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 165.76 ms | 1.253 s | 8.406e-09 | 8.398e-09 | 519/14 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 179.51 ms | 79.4 us | 1.789e-09 | 1.019e-09 | 127/1 | 511/892/0/381 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 66.18 ms | 81.3 us | 2.356e-09 | 7.749e-10 | 28/0 | 171/311/0/140 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 412.60 ms | 59.9 us | 2.356e-09 | 7.749e-10 | 28/0 | 171/311/8/140 | 31 calls / 29093720 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 57.06 ms | 81.5 us | 2.570e-09 | 7.444e-10 | 17/0 | 150/269/0/119 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 333.56 ms | 61.6 us | 2.570e-09 | 7.444e-10 | 17/0 | 150/269/6/119 | 31 calls / 29093720 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 7577604 calls / 182124544 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.8 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 2.561 s | 10.53 ms | 3.168e-09 | 3.168e-09 | 5120/0 | 10240/20481/10240/20480 | 4034504 B solve |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 158.64 ms | 19.24 ms | 6.074e-09 | 6.074e-09 | 160/0 | 640/1281/640/1280 | 3374424 B solve |
| `julia-imexssp3433-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-fft` | `MATCHED` | 48.87 ms | 4.70 ms | 5.437e-09 | 5.437e-09 | 83/0 | 249/269/266/349 | 256 B/step; 3547104 B solve |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-fft` | `MATCHED` | 21.50 ms | 6.05 ms | 6.323e-09 | 3.572e-09 | 22/0 | 110/131/128/150 | 384 B/step; 3807200 B solve |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-fft` | `MATCHED` | 27.68 ms | 8.69 ms | 6.425e-09 | 3.802e-10 | 21/0 | 147/171/168/189 | 512 B/step; 4081760 B solve |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-fft` | `MATCHED` | 1.294 s | 5.46 ms | 2.674e-09 | 1.647e-09 | 5120/0 | 5121/15361/5120/10240 | 3445552 B solve |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `MATCHED` | 652.59 ms | 5.52 ms | 9.382e-09 | 3.931e-09 | 2561/0 | 2562/7683/2561/5121 | 3417088 B solve |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `MATCHED` | 1.329 s | 5.83 ms | 2.514e-09 | 1.683e-09 | 5120/0 | 5121/15361/5120/10240 | 3716176 B solve |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 21.01 ms | 0.0 us | 4.011e-09 | 4.011e-09 | 85/0 | 340/85/85/255 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 25.63 ms | 0.0 us | 1.950e-09 | 1.846e-09 | 80/0 | 400/80/53/320 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 24.69 ms | 0.0 us | 5.221e-09 | 5.105e-09 | 80/0 | 400/80/53/320 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 43.05 ms | 0.0 us | 6.074e-09 | 6.074e-09 | 160/0 | 800/160/85/640 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 230.97 ms | 0.0 us | 3.009e-09 | 2.947e-09 | 2560/0 | 2566/2561/1366/2564 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 16.56 ms | 0.0 us | 9.059e-09 | 9.059e-09 | 160/0 | 172/162/85/168 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 711.36 ms | — | 5.272e-09 | 3.778e-09 | —/— | None/None/13/None | 4081472 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 1.001 s | — | 7.673e-09 | 1.330e-10 | —/— | None/None/10/None | 5522319 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 17.28 ms | 0.0 us | 7.845e-09 | 1.995e-09 | 24/0 | 144/24/24/120 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 34.15 ms | 0.0 us | 7.845e-09 | 1.995e-09 | 24/0 | 144/24/24/144 | 0 allocs (hot-loop) |

### `IMEX-3` (`n=4096`, `tf=0.5`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 12.85 ms | 65.1 us | 8.913e-05 | 5.709e-05 | 17/0 | 71/122/0/51 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 14.18 ms | 64.1 us | 4.086e-05 | 2.414e-05 | 12/0 | 75/135/0/60 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 216.58 ms | 38.6 us | 4.086e-05 | 2.414e-05 | 12/0 | 75/135/10/60 | 29 calls / 14678152 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 103.60 ms | 20.4 us | 3.332e-05 | 3.034e-05 | 12/0 | 75/135/0/60 | 0 calls / 0 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 15.58 ms | 62.8 us | 7.033e-05 | 1.833e-05 | 11/0 | 80/146/0/66 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 25.16 ms | 62.9 us | 7.198e-06 | 7.198e-06 | 15/0 | 134/239/0/105 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 190.05 ms | 44.0 us | 7.198e-06 | 7.198e-06 | 15/0 | 134/239/7/105 | 29 calls / 14678152 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 138.24 ms | 19.0 us | 7.198e-06 | 7.198e-06 | 15/0 | 134/239/0/105 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 4.43 ms | 1.057 s | 6.392e-05 | 2.816e-05 | 21/2 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 5.73 ms | 1.013 s | 3.097e-05 | 2.624e-06 | 14/2 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 4.34 ms | 1.032 s | 9.840e-05 | 1.364e-05 | 9/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 6.10 ms | 1.247 s | 7.774e-05 | 5.654e-05 | 33/5 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 12.33 ms | 56.8 us | 8.913e-05 | 8.397e-05 | 17/0 | 71/122/0/51 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 14.08 ms | 61.2 us | 4.086e-05 | 1.982e-05 | 12/0 | 75/135/0/60 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 204.27 ms | 33.8 us | 4.086e-05 | 1.982e-05 | 12/0 | 75/135/10/60 | 29 calls / 14678152 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 94.14 ms | 26.7 us | 3.332e-05 | 2.037e-05 | 12/0 | 75/135/0/60 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 25.30 ms | 59.0 us | 6.168e-06 | 1.140e-06 | 15/0 | 134/239/0/105 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 200.87 ms | 36.3 us | 6.168e-06 | 1.140e-06 | 15/0 | 134/239/8/105 | 29 calls / 14678152 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 130.00 ms | 22.0 us | 6.168e-06 | 1.140e-06 | 15/0 | 134/239/0/105 | 0 calls / 0 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 16515076 calls / 132251648 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 2.1 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 20.35 ms | 6.34 ms | 7.457e-05 | 7.198e-05 | 80/0 | 160/321/160/320 | 1538472 B solve |
| `julia-imexssp222-sparse` | `MATCHED` | 1.038 s | 243.72 ms | 7.457e-05 | 7.198e-05 | 80/0 | 160/321/160/320 | 2534456 B solve |
| `julia-imexssp3433-fft` | `MATCHED` | 11.11 ms | 9.71 ms | 2.587e-05 | 2.587e-05 | 20/0 | 80/161/80/160 | 1670584 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 537.76 ms | 509.78 ms | 2.587e-05 | 2.587e-05 | 20/0 | 80/161/80/160 | 2666952 B solve |
| `julia-kencarp3-fft` | `MATCHED` | 8.14 ms | 3.24 ms | 3.983e-05 | 3.675e-05 | 25/0 | 75/91/88/113 | 128 B/step; 1771776 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 505.81 ms | 138.70 ms | 5.054e-05 | 3.867e-05 | 22/0 | 66/83/80/102 | 0 B/step; 2765008 B solve |
| `julia-kencarp4-fft` | `MATCHED` | 4.88 ms | 4.05 ms | 7.010e-05 | 6.216e-05 | 9/0 | 45/61/58/67 | 192 B/step; 1908032 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 366.21 ms | 201.86 ms | 6.254e-05 | 3.290e-05 | 8/0 | 40/57/54/62 | 0 B/step; 2898640 B solve |
| `julia-kencarp47-fft` | `MATCHED` | 6.56 ms | 3.52 ms | 3.978e-05 | 9.790e-06 | 10/0 | 60/80/77/87 | 224 B/step; 1976992 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 412.82 ms | 171.64 ms | 6.613e-05 | 1.453e-05 | 8/0 | 48/69/66/74 | 0 B/step; 2965040 B solve |
| `julia-kencarp5-fft` | `MATCHED` | 6.45 ms | 6.01 ms | 7.130e-05 | 4.370e-05 | 9/0 | 63/80/77/86 | 256 B/step; 2045696 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 470.95 ms | 205.39 ms | 4.960e-05 | 3.030e-05 | 8/0 | 56/76/73/81 | 0 B/step; 3031632 B solve |
| `julia-sbdf2-fft` | `MATCHED` | 40.42 ms | 2.87 ms | 2.687e-05 | 7.985e-06 | 320/0 | 321/961/320/640 | 1573648 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 1.978 s | 130.84 ms | 2.687e-05 | 7.985e-06 | 320/0 | 321/961/320/640 | 2566048 B solve |
| `julia-sbdf3-fft` | `MATCHED` | 20.85 ms | 2.71 ms | 9.036e-05 | 2.830e-05 | 160/0 | 161/481/160/320 | 1636256 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 974.81 ms | 126.96 ms | 9.036e-05 | 2.830e-05 | 160/0 | 161/481/160/320 | 2631728 B solve |
| `julia-sbdf4-fft` | `MATCHED` | 20.33 ms | 3.10 ms | 9.606e-05 | 3.043e-05 | 160/0 | 161/481/160/320 | 1703984 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 996.71 ms | 126.64 ms | 9.606e-05 | 3.043e-05 | 160/0 | 161/481/160/320 | 2697408 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 2.60 ms | 0.0 us | 4.267e-05 | 3.566e-05 | 21/0 | 84/21/21/63 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 2.95 ms | 0.0 us | 8.655e-05 | 2.078e-05 | 10/0 | 80/10/10/70 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 3.23 ms | 0.0 us | 2.020e-05 | 9.622e-06 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 3.13 ms | 0.0 us | 1.998e-05 | 1.998e-05 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 2.75 ms | 0.0 us | 2.587e-05 | 2.587e-05 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 7.65 ms | 0.0 us | 3.778e-05 | 2.588e-05 | 160/0 | 166/161/86/164 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 2.50 ms | 0.0 us | 7.500e-05 | 2.440e-05 | 40/0 | 52/42/21/48 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 91.10 ms | — | 9.123e-05 | 1.950e-05 | —/— | None/None/8/None | 1933645 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 90.08 ms | — | 7.045e-05 | 1.629e-05 | —/— | None/None/6/None | 1978316 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 30.24 ms | 0.0 us | 2.834e-05 | 3.247e-06 | 15/0 | 90/595/0/75 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 32.78 ms | 0.0 us | 2.831e-05 | 3.250e-06 | 15/0 | 90/686/0/75 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 4.70 ms | 0.0 us | 2.831e-05 | 3.249e-06 | 15/0 | 90/15/15/75 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 9.38 ms | 0.0 us | 2.831e-05 | 3.249e-06 | 15/0 | 90/15/15/90 | 0 allocs (hot-loop) |

### `IMEX-3` (`n=4096`, `tf=0.5`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 52.78 ms | 65.1 us | 5.844e-07 | 4.184e-07 | 75/0 | 303/528/0/225 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 26.33 ms | 64.1 us | 6.125e-07 | 5.183e-07 | 23/0 | 141/256/0/115 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 251.83 ms | 38.6 us | 6.125e-07 | 5.183e-07 | 23/0 | 141/256/11/115 | 29 calls / 14678152 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 148.18 ms | 20.4 us | 6.125e-07 | 5.183e-07 | 23/0 | 141/256/0/115 | 0 calls / 0 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 39.15 ms | 62.8 us | 1.789e-07 | 6.573e-08 | 28/0 | 199/367/0/168 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 33.18 ms | 62.9 us | 8.631e-07 | 7.792e-07 | 20/0 | 174/314/0/140 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 201.93 ms | 44.0 us | 8.631e-07 | 7.792e-07 | 20/0 | 174/314/7/140 | 29 calls / 14678152 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 190.85 ms | 19.0 us | 5.232e-07 | 3.064e-07 | 22/0 | 190/344/0/154 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 24.16 ms | 1.057 s | 1.174e-07 | 1.001e-07 | 126/4 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 12.83 ms | 1.013 s | 5.377e-07 | 3.510e-08 | 37/3 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 10.25 ms | 1.032 s | 6.384e-07 | 3.618e-08 | 23/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 54.12 ms | 1.247 s | 7.743e-07 | 5.388e-07 | 314/18 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 52.97 ms | 56.8 us | 6.880e-07 | 6.880e-07 | 75/0 | 303/528/0/225 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 26.54 ms | 61.2 us | 6.125e-07 | 4.438e-07 | 23/0 | 141/256/0/115 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 262.71 ms | 33.8 us | 6.125e-07 | 4.438e-07 | 23/0 | 141/256/12/115 | 29 calls / 14678152 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 143.52 ms | 26.7 us | 6.125e-07 | 4.438e-07 | 23/0 | 141/256/0/115 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 33.35 ms | 59.0 us | 8.631e-07 | 1.838e-07 | 20/0 | 174/314/0/140 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 216.83 ms | 36.3 us | 8.631e-07 | 1.838e-07 | 20/0 | 174/314/8/140 | 29 calls / 14678152 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 186.57 ms | 22.0 us | 5.232e-07 | 1.396e-07 | 22/0 | 190/344/0/154 | 0 calls / 0 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 16515076 calls / 132251648 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 2.1 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 319.64 ms | 6.34 ms | 2.914e-07 | 2.800e-07 | 1281/0 | 2562/5123/2562/5122 | 1653768 B solve |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 39.06 ms | 9.71 ms | 4.468e-07 | 4.468e-07 | 80/0 | 320/641/320/640 | 1680184 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 1.970 s | 509.78 ms | 4.468e-07 | 4.468e-07 | 80/0 | 320/641/320/640 | 2666952 B solve |
| `julia-kencarp3-fft` | `MATCHED` | 21.11 ms | 3.24 ms | 9.911e-07 | 9.006e-07 | 72/0 | 216/235/232/304 | 128 B/step; 1777792 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 1.514 s | 138.70 ms | 7.462e-07 | 6.833e-07 | 78/0 | 234/253/250/328 | 0 B/step; 2765008 B solve |
| `julia-kencarp4-fft` | `MATCHED` | 10.71 ms | 4.05 ms | 8.696e-07 | 5.971e-07 | 22/0 | 110/129/126/148 | 192 B/step; 1910528 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 761.25 ms | 201.86 ms | 5.957e-07 | 4.637e-07 | 22/0 | 110/131/128/150 | 0 B/step; 2898640 B solve |
| `julia-kencarp47-fft` | `MATCHED` | 12.69 ms | 3.52 ms | 6.617e-07 | 2.343e-07 | 22/0 | 132/155/152/174 | 224 B/step; 1979680 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 903.31 ms | 171.64 ms | 5.476e-07 | 2.009e-07 | 21/0 | 126/151/148/169 | 0 B/step; 2965040 B solve |
| `julia-kencarp5-fft` | `MATCHED` | 13.95 ms | 6.01 ms | 6.257e-07 | 1.353e-07 | 21/0 | 147/169/166/187 | 256 B/step; 2048768 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 1.084 s | 205.39 ms | 3.599e-07 | 1.001e-07 | 21/0 | 147/172/169/190 | 0 B/step; 3031632 B solve |
| `julia-sbdf2-fft` | `MATCHED` | 334.35 ms | 2.87 ms | 4.213e-07 | 1.255e-07 | 2561/0 | 2562/7683/2561/5121 | 1645360 B solve |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `MATCHED` | 328.26 ms | 2.71 ms | 3.556e-07 | 1.113e-07 | 2561/0 | 2562/7683/2561/5121 | 1713088 B solve |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `MATCHED` | 335.65 ms | 3.10 ms | 3.809e-07 | 1.192e-07 | 2561/0 | 2562/7683/2561/5121 | 1780816 B solve |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 11.21 ms | 0.0 us | 3.902e-07 | 3.367e-07 | 91/0 | 364/91/91/273 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 6.37 ms | 0.0 us | 6.544e-07 | 5.302e-08 | 22/0 | 176/22/22/154 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 12.75 ms | 0.0 us | 3.171e-07 | 1.682e-07 | 80/0 | 400/80/53/320 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 12.31 ms | 0.0 us | 3.666e-07 | 3.666e-07 | 80/0 | 400/80/53/320 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 10.96 ms | 0.0 us | 4.468e-07 | 4.468e-07 | 80/0 | 400/80/53/320 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 56.51 ms | 0.0 us | 5.964e-07 | 4.049e-07 | 1280/0 | 1286/1281/854/1284 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 15.65 ms | 0.0 us | 1.588e-07 | 4.621e-08 | 320/0 | 332/322/213/328 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 156.00 ms | — | 4.301e-07 | 1.532e-07 | —/— | None/None/13/None | 1800553 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 176.63 ms | — | 8.281e-07 | 2.568e-08 | —/— | None/None/10/None | 2524639 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 71.09 ms | 0.0 us | 2.761e-07 | 1.909e-08 | 42/0 | 252/1501/0/210 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 70.51 ms | 0.0 us | 2.760e-07 | 1.912e-08 | 42/0 | 252/1605/0/210 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 9.94 ms | 0.0 us | 9.148e-07 | 5.956e-08 | 32/0 | 192/32/32/160 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 20.15 ms | 0.0 us | 9.148e-07 | 5.956e-08 | 32/0 | 192/32/32/192 | 0 allocs (hot-loop) |

### `IMEX-3` (`n=4096`, `tf=0.5`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 234.33 ms | 65.1 us | 6.541e-09 | 6.541e-09 | 340/1 | 1363/2383/0/1020 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 69.33 ms | 64.1 us | 7.031e-09 | 4.546e-09 | 61/0 | 369/674/0/305 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 1.027 s | 38.6 us | 7.031e-09 | 4.546e-09 | 61/0 | 369/674/54/305 | 29 calls / 14678152 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 322.98 ms | 20.4 us | 7.032e-09 | 4.547e-09 | 61/0 | 369/674/0/305 | 0 calls / 0 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 86.34 ms | 62.8 us | 7.319e-09 | 1.422e-09 | 63/0 | 444/822/0/378 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 75.03 ms | 62.9 us | 5.468e-09 | 4.683e-09 | 46/0 | 382/704/0/322 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 239.18 ms | 44.0 us | 5.468e-09 | 4.683e-09 | 46/0 | 382/704/5/322 | 29 calls / 14678152 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 365.22 ms | 19.0 us | 5.466e-09 | 4.683e-09 | 46/0 | 382/704/0/322 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 80.80 ms | 1.057 s | 6.617e-09 | 2.713e-09 | 413/8 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 36.05 ms | 1.013 s | 4.446e-09 | 2.440e-10 | 123/3 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 18.72 ms | 1.032 s | 8.724e-09 | 1.687e-09 | 45/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `UNMATCHED` | — | 1.247 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 239.48 ms | 56.8 us | 7.333e-09 | 7.333e-09 | 340/1 | 1363/2383/0/1020 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 69.84 ms | 61.2 us | 7.031e-09 | 4.365e-09 | 61/0 | 369/674/0/305 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 995.30 ms | 33.8 us | 7.031e-09 | 4.365e-09 | 61/0 | 369/674/54/305 | 29 calls / 14678152 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 321.68 ms | 26.7 us | 7.032e-09 | 4.365e-09 | 61/0 | 369/674/0/305 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 75.59 ms | 59.0 us | 5.468e-09 | 1.781e-09 | 46/0 | 382/704/0/322 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 255.90 ms | 36.3 us | 5.468e-09 | 1.781e-09 | 46/0 | 382/704/6/322 | 29 calls / 14678152 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 366.93 ms | 22.0 us | 5.466e-09 | 1.782e-09 | 46/0 | 382/704/0/322 | 0 calls / 0 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 16515076 calls / 132251648 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 2.1 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 162.32 ms | 9.71 ms | 7.230e-09 | 7.230e-09 | 320/0 | 1280/2561/1280/2560 | 1718584 B solve |
| `julia-imexssp3433-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-fft` | `MATCHED` | 27.62 ms | 4.05 ms | 8.810e-09 | 7.983e-09 | 61/0 | 305/327/324/385 | 192 B/step; 1918016 B solve |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-fft` | `MATCHED` | 35.59 ms | 6.01 ms | 7.512e-09 | 7.465e-10 | 57/0 | 399/425/422/479 | 256 B/step; 2057984 B solve |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 73.27 ms | 0.0 us | 1.244e-09 | 1.126e-09 | 609/0 | 2436/609/609/1827 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 50.89 ms | 0.0 us | 4.967e-09 | 2.727e-09 | 320/0 | 1600/320/213/1280 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 49.23 ms | 0.0 us | 6.144e-09 | 6.144e-09 | 320/0 | 1600/320/213/1280 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 42.72 ms | 0.0 us | 7.230e-09 | 7.230e-09 | 320/0 | 1600/320/213/1280 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 447.96 ms | 0.0 us | 9.346e-09 | 6.328e-09 | 10240/0 | 10246/10241/5462/10244 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 60.09 ms | 0.0 us | 2.512e-09 | 7.200e-10 | 1280/0 | 1292/1282/853/1288 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 278.00 ms | — | 9.630e-09 | 1.681e-09 | —/— | None/None/22/None | 1785911 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 222.66 ms | — | 8.879e-09 | 2.974e-10 | —/— | None/None/8/None | 2527054 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 52.69 ms | 0.0 us | 2.555e-09 | 1.840e-10 | 133/0 | 798/133/133/665 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 94.82 ms | 0.0 us | 2.555e-09 | 1.840e-10 | 133/0 | 798/133/133/798 | 0 allocs (hot-loop) |

### `IMEX-4` (`n=4608`, `tf=0.2`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 4.50 ms | 80.72 ms | 5.437e-05 | 3.540e-05 | 5/0 | 23/38/0/15 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 8.05 ms | 80.72 ms | 3.959e-05 | 3.959e-05 | 6/0 | 39/69/0/30 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 69.96 ms | 40.9 us | 3.959e-05 | 3.959e-05 | 6/0 | 39/69/6/30 | 29 calls / 14023984 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 9.57 ms | 80.72 ms | 5.753e-05 | 5.753e-05 | 6/0 | 45/81/0/36 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 13.53 ms | 80.72 ms | 2.028e-05 | 2.028e-05 | 7/0 | 70/119/0/49 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 88.62 ms | 37.7 us | 2.028e-05 | 2.028e-05 | 7/0 | 70/119/7/49 | 29 calls / 14023984 B (solve) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 4.49 ms | 81.83 ms | 1.658e-05 | 5.151e-06 | 5/0 | 23/38/0/15 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 8.12 ms | 81.84 ms | 2.059e-06 | 6.678e-07 | 6/0 | 39/69/0/30 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 69.59 ms | 35.5 us | 2.059e-06 | 6.678e-07 | 6/0 | 39/69/6/30 | 29 calls / 14023984 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 13.65 ms | 81.83 ms | 1.306e-06 | 4.991e-08 | 7/0 | 70/119/0/49 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 87.44 ms | 55.1 us | 1.306e-06 | 4.991e-08 | 7/0 | 70/119/7/49 | 29 calls / 14023984 B (solve) |
| `fortran-pirock` | `MATCHED` | 123.54 ms | 1.9 us | 5.000e-05 | 2.252e-05 | 21/1 | None/584/21/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `MATCHED` | 184.60 ms | 185.53 ms | 1.799e-06 | 1.660e-06 | 20/0 | 40/81/40/80 | 2840632 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 413.40 ms | 420.64 ms | 3.822e-07 | 3.160e-07 | 20/0 | 80/161/80/160 | 2989512 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 46.19 ms | 45.35 ms | 8.786e-06 | 6.033e-06 | 2/0 | 6/13/10/12 | 0 B/step; 3099856 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 76.81 ms | 70.48 ms | 1.732e-05 | 4.990e-07 | 2/0 | 10/19/16/18 | 0 B/step; 3249872 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 86.35 ms | 104.80 ms | 1.876e-05 | 9.003e-08 | 2/0 | 12/22/19/21 | 0 B/step; 3324464 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 93.74 ms | 109.40 ms | 3.955e-05 | 7.730e-07 | 2/0 | 14/24/21/23 | 0 B/step; 3399248 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 93.52 ms | 93.50 ms | 2.452e-05 | 2.114e-05 | 20/0 | 21/61/20/40 | 2876320 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 92.11 ms | 91.48 ms | 2.297e-05 | 1.959e-05 | 20/0 | 21/61/20/40 | 2950192 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 107.15 ms | 94.26 ms | 2.297e-05 | 2.108e-05 | 20/0 | 21/61/20/40 | 3024064 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 1.37 ms | 0.0 us | 4.500e-06 | 4.141e-06 | 6/0 | 25/7/6/18 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 3.38 ms | 0.0 us | 1.164e-06 | 3.648e-08 | 6/0 | 49/7/6/42 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 2.79 ms | 0.0 us | 9.858e-07 | 4.318e-08 | 10/0 | 51/11/7/40 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 2.70 ms | 0.0 us | 1.234e-06 | 5.064e-08 | 10/0 | 51/11/7/40 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 2.48 ms | 0.0 us | 1.646e-06 | 1.646e-06 | 10/0 | 51/11/7/40 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 1.31 ms | 0.0 us | 1.468e-05 | 1.468e-05 | 10/0 | 17/12/8/14 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 1.68 ms | 0.0 us | 7.552e-07 | 6.582e-07 | 10/0 | 23/13/7/18 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 34.28 ms | — | 6.830e-05 | 6.316e-05 | —/— | None/None/4/None | 2051688 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 40.38 ms | — | 3.085e-06 | 1.781e-07 | —/— | None/None/4/None | 2323253 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 2.84 ms | 0.0 us | 1.189e-06 | 3.323e-07 | 6/0 | 36/6/6/30 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 5.13 ms | 0.0 us | 1.189e-06 | 3.323e-07 | 6/0 | 36/6/6/36 | 0 allocs (hot-loop) |

### `IMEX-4` (`n=4608`, `tf=0.2`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 8.85 ms | 80.72 ms | 6.879e-07 | 3.467e-07 | 10/0 | 43/73/0/30 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 11.01 ms | 80.72 ms | 8.540e-07 | 8.540e-07 | 8/0 | 51/91/0/40 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 90.40 ms | 40.9 us | 8.540e-07 | 8.540e-07 | 8/0 | 51/91/8/40 | 29 calls / 14023984 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 13.60 ms | 80.72 ms | 8.512e-07 | 8.512e-07 | 8/0 | 59/107/0/48 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 16.33 ms | 80.72 ms | 5.250e-07 | 7.117e-08 | 8/0 | 78/134/0/56 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 99.80 ms | 37.7 us | 5.250e-07 | 7.117e-08 | 8/0 | 78/134/8/56 | 29 calls / 14023984 B (solve) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 8.75 ms | 81.83 ms | 6.879e-07 | 2.212e-07 | 10/0 | 43/73/0/30 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 9.87 ms | 81.84 ms | 5.813e-07 | 1.870e-07 | 7/0 | 45/80/0/35 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 78.70 ms | 35.5 us | 5.813e-07 | 1.870e-07 | 7/0 | 45/80/7/35 | 29 calls / 14023984 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 16.33 ms | 81.83 ms | 6.974e-07 | 7.871e-09 | 8/0 | 78/134/0/56 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 98.46 ms | 55.1 us | 6.974e-07 | 7.871e-09 | 8/0 | 78/134/8/56 | 29 calls / 14023984 B (solve) |
| `fortran-pirock` | `MATCHED` | 346.13 ms | 1.9 us | 3.908e-07 | 3.710e-07 | 65/0 | None/1122/65/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `MATCHED` | 366.71 ms | 185.53 ms | 4.328e-07 | 4.328e-07 | 40/0 | 80/161/80/160 | 2840632 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 413.40 ms | 420.64 ms | 3.822e-07 | 3.160e-07 | 20/0 | 80/161/80/160 | 2989512 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 128.94 ms | 45.35 ms | 9.041e-07 | 8.494e-07 | 6/0 | 18/32/29/35 | 0 B/step; 3099856 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 122.78 ms | 70.48 ms | 7.730e-07 | 2.554e-07 | 3/0 | 15/30/27/30 | 0 B/step; 3249872 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 136.24 ms | 104.80 ms | 9.507e-07 | 2.567e-08 | 3/0 | 18/34/31/34 | 0 B/step; 3324464 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 202.37 ms | 109.40 ms | 9.183e-07 | 3.956e-09 | 4/0 | 28/48/45/49 | 0 B/step; 3399248 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 731.03 ms | 93.50 ms | 4.105e-07 | 3.287e-07 | 160/0 | 161/481/160/320 | 2876320 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 765.31 ms | 91.48 ms | 3.529e-07 | 3.096e-07 | 160/0 | 161/481/160/320 | 2950192 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 740.60 ms | 94.26 ms | 3.759e-07 | 3.319e-07 | 160/0 | 161/481/160/320 | 3024624 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 1.77 ms | 0.0 us | 7.441e-07 | 4.862e-07 | 8/0 | 33/9/8/24 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 3.49 ms | 0.0 us | 7.820e-07 | 8.262e-09 | 7/0 | 57/8/7/49 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 2.79 ms | 0.0 us | 9.858e-07 | 4.318e-08 | 10/0 | 51/11/7/40 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 5.37 ms | 0.0 us | 3.883e-07 | 6.692e-09 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 4.99 ms | 0.0 us | 3.822e-07 | 3.160e-07 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 6.56 ms | 0.0 us | 2.597e-07 | 2.597e-07 | 80/0 | 86/81/30/84 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 1.68 ms | 0.0 us | 7.552e-07 | 6.582e-07 | 10/0 | 23/13/7/18 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 60.43 ms | — | 7.737e-07 | 6.475e-07 | —/— | None/None/7/None | 2182224 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 35.64 ms | — | 9.775e-07 | 2.277e-07 | —/— | None/None/4/None | 2177851 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 3.24 ms | 0.0 us | 8.523e-07 | 1.663e-07 | 7/0 | 42/7/7/35 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 5.98 ms | 0.0 us | 8.523e-07 | 1.663e-07 | 7/0 | 42/7/7/42 | 0 allocs (hot-loop) |

### `IMEX-4` (`n=4608`, `tf=0.2`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 51.40 ms | 80.72 ms | 7.392e-10 | 2.293e-10 | 60/0 | 243/423/0/180 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 25.79 ms | 80.72 ms | 1.015e-09 | 9.585e-10 | 19/0 | 117/212/0/95 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 115.61 ms | 40.9 us | 1.015e-09 | 9.585e-10 | 19/0 | 117/212/9/95 | 29 calls / 14023984 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 23.12 ms | 80.72 ms | 7.650e-09 | 1.105e-09 | 14/0 | 101/185/0/84 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 25.79 ms | 80.72 ms | 4.625e-09 | 8.028e-10 | 13/0 | 118/209/0/91 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 100.94 ms | 37.7 us | 4.625e-09 | 8.027e-10 | 13/0 | 118/209/7/91 | 29 calls / 14023984 B (solve) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 50.20 ms | 81.83 ms | 7.392e-10 | 2.905e-10 | 60/0 | 243/423/0/180 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 25.82 ms | 81.84 ms | 1.015e-09 | 1.014e-10 | 19/0 | 117/212/0/95 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 115.35 ms | 35.5 us | 1.015e-09 | 1.014e-10 | 19/0 | 117/212/9/95 | 29 calls / 14023984 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 25.74 ms | 81.83 ms | 4.625e-09 | 7.957e-11 | 13/0 | 118/209/0/91 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 105.97 ms | 55.1 us | 4.625e-09 | 7.957e-11 | 13/0 | 118/209/8/91 | 29 calls / 14023984 B (solve) |
| `fortran-pirock` | `MATCHED` | 1.689 s | 1.9 us | 9.739e-09 | 9.372e-09 | 329/0 | None/3345/329/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `MATCHED` | 2.940 s | 185.53 ms | 7.055e-09 | 7.055e-09 | 320/0 | 640/1281/640/1280 | 2840632 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 1.425 s | 420.64 ms | 7.809e-09 | 7.579e-09 | 80/0 | 320/641/320/640 | 2989512 B solve |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `MATCHED` | 296.52 ms | 70.48 ms | 9.333e-09 | 2.618e-09 | 10/0 | 50/71/68/78 | 0 B/step; 3249872 B solve |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 9.04 ms | 0.0 us | 2.153e-09 | 8.439e-10 | 41/0 | 164/41/41/123 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 21.84 ms | 0.0 us | 4.298e-09 | 8.673e-11 | 80/0 | 400/80/29/320 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 21.50 ms | 0.0 us | 7.713e-09 | 1.096e-10 | 80/0 | 400/80/29/320 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 19.66 ms | 0.0 us | 7.809e-09 | 7.579e-09 | 80/0 | 400/80/29/320 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 49.95 ms | 0.0 us | 4.115e-09 | 4.115e-09 | 640/0 | 646/641/350/644 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 13.21 ms | 0.0 us | 6.278e-09 | 1.925e-10 | 160/0 | 172/162/37/168 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 105.56 ms | — | 9.699e-09 | 7.295e-09 | —/— | None/None/11/None | 2256299 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 137.73 ms | — | 4.991e-09 | 2.944e-10 | —/— | None/None/14/None | 2478736 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 6.38 ms | 0.0 us | 6.038e-09 | 8.644e-10 | 14/0 | 84/14/14/70 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 11.97 ms | 0.0 us | 6.038e-09 | 8.644e-10 | 14/0 | 84/14/14/84 | 0 allocs (hot-loop) |

### `IMEX-5` (`n=512`, `tf=0.2`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 1.35 ms | 18.0 us | 9.848e-05 | 9.848e-05 | 8/0 | 51/91/7/40 | 29 calls / 736000 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 88.90 ms | 12.4 us | 8.388e-05 | 1.101e-05 | 18/2 | 111/201/0/90 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 2.47 ms | 14.5 us | 2.259e-05 | 3.435e-06 | 11/0 | 102/179/7/77 | 29 calls / 736000 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 159.23 ms | 14.9 us | 6.838e-05 | 9.408e-06 | 21/0 | 182/329/0/147 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `MATCHED` | 2.216 s | 1.443 s | 6.197e-07 | 4.062e-07 | 63/80 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `diffrax-kencarp4` | `MATCHED` | 361.79 ms | 1.446 s | 4.131e-05 | 9.664e-06 | 12/8 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `diffrax-kencarp5` | `MATCHED` | 342.05 ms | 1.413 s | 1.996e-05 | 1.053e-05 | 11/7 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `diffrax-sil3` | `MATCHED` | 444.13 ms | 1.627 s | 9.155e-05 | 8.360e-05 | 11/1 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 1.33 ms | 18.2 us | 6.121e-05 | 2.454e-05 | 8/0 | 51/91/7/40 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 89.71 ms | 14.0 us | 8.388e-05 | 6.007e-06 | 18/2 | 111/201/0/90 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 2.03 ms | 16.4 us | 7.503e-05 | 1.586e-05 | 9/0 | 86/149/8/63 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 160.46 ms | 15.4 us | 6.838e-05 | 1.882e-08 | 21/0 | 182/329/0/147 | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 15.08 ms | 1.4 us | 6.279e-05 | 4.320e-05 | 6/0 | None/None/6/36 | 0 calls / 0 B (solve) |
| `fortran-pirock` | `MATCHED` | 18.67 ms | 2.3 us | 6.337e-05 | 5.374e-05 | 30/0 | None/734/30/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `MATCHED` | 1.43 ms | 1.45 ms | 6.607e-05 | 5.478e-05 | 20/0 | 40/81/40/80 | 277560 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 2.82 ms | 3.00 ms | 2.112e-06 | 1.026e-06 | 20/0 | 80/161/80/160 | 295368 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 1.24 ms | 657.9 us | 6.208e-05 | 4.412e-05 | 10/0 | 30/45/42/52 | 0 B/step; 307408 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 911.9 us | 804.3 us | 7.152e-05 | 3.491e-05 | 4/0 | 20/34/31/35 | 0 B/step; 326352 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 1.09 ms | 745.8 us | 5.946e-05 | 3.822e-06 | 4/0 | 24/41/38/42 | 0 B/step; 335408 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 1.22 ms | 800.4 us | 5.939e-05 | 1.059e-05 | 4/0 | 28/45/42/46 | 0 B/step; 344656 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 2.85 ms | 903.3 us | 5.180e-05 | 1.494e-05 | 80/0 | 81/241/80/160 | 280480 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 2.90 ms | 917.1 us | 4.922e-05 | 1.805e-05 | 80/0 | 81/241/80/160 | 288816 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 2.86 ms | 929.3 us | 4.922e-05 | 1.928e-05 | 80/0 | 81/241/80/160 | 297152 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 778.4 us | 0.0 us | 6.464e-05 | 5.692e-05 | 11/0 | 44/11/11/33 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 798.7 us | 0.0 us | 6.249e-05 | 2.143e-05 | 7/0 | 57/8/7/49 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 712.1 us | 0.0 us | 2.574e-05 | 1.263e-05 | 10/0 | 51/11/7/40 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 706.9 us | 0.0 us | 1.178e-05 | 1.071e-05 | 10/0 | 51/11/7/40 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 678.6 us | 0.0 us | 1.657e-05 | 8.310e-06 | 10/0 | 51/11/7/40 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 1.23 ms | 0.0 us | 6.939e-05 | 6.086e-05 | 40/0 | 46/41/22/44 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 809.2 us | 0.0 us | 5.109e-05 | 3.142e-05 | 20/0 | 32/22/13/28 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 4.77 ms | — | 5.189e-05 | 1.985e-05 | —/— | None/None/6/None | 222829 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 3.09 ms | — | 7.408e-05 | 1.521e-05 | —/— | None/None/6/None | 249423 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 32.14 ms | 0.0 us | 2.609e-05 | 6.529e-06 | 9/0 | 54/2479/0/45 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 41.47 ms | 0.0 us | 2.611e-05 | 6.530e-06 | 9/0 | 54/3025/0/45 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 853.9 us | 0.0 us | 8.186e-05 | 1.651e-05 | 8/0 | 48/8/8/40 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 1.18 ms | 0.0 us | 8.186e-05 | 1.651e-05 | 8/0 | 48/8/8/48 | 0 allocs (hot-loop) |

### `IMEX-5` (`n=512`, `tf=0.2`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 2.89 ms | 18.0 us | 1.655e-07 | 5.628e-08 | 19/0 | 117/212/7/95 | 29 calls / 736000 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 143.32 ms | 12.4 us | 7.847e-08 | 1.548e-08 | 25/0 | 153/278/0/125 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 3.22 ms | 14.5 us | 2.364e-07 | 8.457e-08 | 15/0 | 134/239/4/105 | 29 calls / 736000 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 209.09 ms | 14.9 us | 7.989e-07 | 1.973e-07 | 27/0 | 230/419/0/189 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `MATCHED` | 2.216 s | 1.443 s | 6.197e-07 | 4.062e-07 | 63/80 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `diffrax-kencarp4` | `MATCHED` | 2.502 s | 1.446 s | 2.616e-08 | 2.677e-09 | 62/80 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `diffrax-kencarp5` | `MATCHED` | 2.520 s | 1.413 s | 5.989e-09 | 4.009e-10 | 59/76 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `diffrax-sil3` | `WALL_CAP` | — | 1.627 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 2.80 ms | 18.2 us | 1.655e-07 | 5.498e-08 | 19/0 | 117/212/8/95 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 145.43 ms | 14.0 us | 7.847e-08 | 1.528e-08 | 25/0 | 153/278/0/125 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 3.12 ms | 16.4 us | 2.364e-07 | 4.084e-08 | 15/0 | 134/239/5/105 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 211.77 ms | 15.4 us | 7.989e-07 | 1.907e-09 | 27/0 | 230/419/0/189 | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 29.87 ms | 1.4 us | 6.317e-07 | 2.419e-07 | 12/0 | None/None/12/72 | 0 calls / 0 B (solve) |
| `fortran-pirock` | `MATCHED` | 98.73 ms | 2.3 us | 7.811e-07 | 7.811e-07 | 172/0 | None/2277/172/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `MATCHED` | 10.71 ms | 1.45 ms | 9.976e-07 | 8.513e-07 | 160/0 | 320/641/320/640 | 277560 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 5.46 ms | 3.00 ms | 2.555e-07 | 1.280e-07 | 40/0 | 160/321/160/320 | 295368 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 3.39 ms | 657.9 us | 9.303e-07 | 8.788e-07 | 34/0 | 102/121/118/152 | 0 B/step; 307408 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 2.23 ms | 804.3 us | 8.116e-07 | 6.161e-07 | 13/0 | 65/85/82/95 | 0 B/step; 326352 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 2.53 ms | 745.8 us | 8.265e-07 | 9.203e-08 | 12/0 | 72/95/92/104 | 0 B/step; 335408 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 2.80 ms | 800.4 us | 7.175e-07 | 2.081e-07 | 12/0 | 84/107/104/116 | 0 B/step; 344656 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 21.58 ms | 903.3 us | 8.186e-07 | 2.319e-07 | 641/0 | 642/1923/641/1281 | 280480 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 21.69 ms | 917.1 us | 7.379e-07 | 2.851e-07 | 641/0 | 642/1923/641/1281 | 288816 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 21.73 ms | 929.3 us | 7.917e-07 | 3.053e-07 | 641/0 | 642/1923/641/1281 | 297152 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 2.20 ms | 0.0 us | 6.940e-07 | 6.439e-07 | 35/0 | 140/35/35/105 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 1.47 ms | 0.0 us | 6.433e-07 | 9.273e-08 | 14/0 | 112/14/14/98 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 2.29 ms | 0.0 us | 4.280e-07 | 2.092e-07 | 40/0 | 200/40/21/160 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 2.27 ms | 0.0 us | 2.297e-07 | 2.023e-07 | 40/0 | 200/40/21/160 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 2.18 ms | 0.0 us | 2.555e-07 | 1.280e-07 | 40/0 | 200/40/21/160 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 17.23 ms | 0.0 us | 2.767e-07 | 2.400e-07 | 640/0 | 646/641/350/644 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 1.92 ms | 0.0 us | 8.767e-07 | 4.846e-07 | 80/0 | 92/82/29/88 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 8.63 ms | — | 9.573e-07 | 3.170e-07 | —/— | None/None/10/None | 259081 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 7.39 ms | — | 8.307e-07 | 5.329e-08 | —/— | None/None/12/None | 318688 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 44.26 ms | 0.0 us | 4.534e-07 | 8.730e-08 | 19/0 | 114/4389/0/95 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 58.47 ms | 0.0 us | 4.534e-07 | 8.730e-08 | 19/0 | 114/5096/0/95 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 1.84 ms | 0.0 us | 4.534e-07 | 8.729e-08 | 19/0 | 114/19/19/95 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 2.58 ms | 0.0 us | 4.534e-07 | 8.729e-08 | 19/0 | 114/19/19/114 | 0 allocs (hot-loop) |

### `IMEX-5` (`n=512`, `tf=0.2`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 6.64 ms | 18.0 us | 3.933e-09 | 1.168e-09 | 46/0 | 279/509/7/230 | 29 calls / 736000 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 270.11 ms | 12.4 us | 3.923e-09 | 1.168e-09 | 46/0 | 279/509/0/230 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 6.75 ms | 14.5 us | 5.705e-09 | 4.778e-09 | 33/0 | 278/509/6/231 | 29 calls / 736000 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 346.87 ms | 14.9 us | 1.710e-09 | 3.177e-10 | 48/0 | 398/734/0/336 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `MATCHED` | 10.128 s | 1.443 s | 7.062e-09 | 4.486e-09 | 266/373 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `diffrax-kencarp4` | `MATCHED` | 11.089 s | 1.446 s | 1.311e-11 | 7.490e-12 | 262/367 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `diffrax-kencarp5` | `MATCHED` | 2.520 s | 1.413 s | 5.989e-09 | 4.009e-10 | 59/76 | None/None/None/None | 6440 B Py-heap (excl. XLA) |
| `diffrax-sil3` | `WALL_CAP` | — | 1.627 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 6.42 ms | 18.2 us | 3.933e-09 | 1.174e-09 | 46/0 | 279/509/8/230 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 271.21 ms | 14.0 us | 3.923e-09 | 1.173e-09 | 46/0 | 279/509/0/230 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 6.56 ms | 16.4 us | 5.705e-09 | 1.021e-09 | 33/0 | 278/509/7/231 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 344.40 ms | 15.4 us | 1.710e-09 | 5.135e-11 | 48/0 | 398/734/0/336 | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 73.82 ms | 1.4 us | 7.001e-09 | 2.712e-09 | 30/0 | None/None/30/180 | 0 calls / 0 B (solve) |
| `fortran-pirock` | `MATCHED` | 650.90 ms | 2.3 us | 7.872e-09 | 7.872e-09 | 1657/2 | None/12719/1657/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `MATCHED` | 177.40 ms | 1.45 ms | 3.881e-09 | 3.322e-09 | 2560/0 | 5120/10241/5120/10240 | 277560 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 21.39 ms | 3.00 ms | 3.977e-09 | 2.003e-09 | 160/0 | 640/1281/640/1280 | 295368 B solve |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 13.09 ms | 0.0 us | 2.329e-09 | 2.312e-09 | 218/0 | 872/218/218/654 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 7.41 ms | 0.0 us | 6.802e-09 | 3.337e-09 | 160/0 | 800/160/37/640 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 7.31 ms | 0.0 us | 3.823e-09 | 3.345e-09 | 160/0 | 800/160/37/640 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 6.93 ms | 0.0 us | 3.977e-09 | 2.003e-09 | 160/0 | 800/160/37/640 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 154.21 ms | 0.0 us | 4.326e-09 | 3.752e-09 | 5120/0 | 5126/5121/3101/5124 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 17.53 ms | 0.0 us | 1.764e-09 | 9.425e-10 | 640/0 | 652/642/349/648 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 16.31 ms | — | 6.141e-09 | 5.755e-09 | —/— | None/None/17/None | 258987 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 14.08 ms | — | 5.787e-09 | 2.167e-10 | —/— | None/None/14/None | 268968 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 4.94 ms | 0.0 us | 4.879e-09 | 9.128e-10 | 53/0 | 318/53/53/265 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 7.02 ms | 0.0 us | 4.879e-09 | 9.128e-10 | 53/0 | 318/53/53/318 | 0 allocs (hot-loop) |

### `IMEX-6` (`n=256`, `tf=0.5`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 11.62 ms | 15.1 us | 4.170e-05 | 3.639e-05 | 108/0 | 651/1191/8/540 | 29 calls / 359408 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 331.57 ms | 16.3 us | 5.758e-05 | 5.716e-05 | 104/0 | 627/1147/0/520 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 104.96 ms | 18.3 us | 9.128e-05 | 2.342e-05 | 717/0 | 5750/10769/6/5019 | 29 calls / 359408 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 2.261 s | 14.7 us | 9.057e-05 | 2.149e-05 | 717/0 | 5750/10769/0/5019 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `MATCHED` | 7.251 s | 1.537 s | 1.002e-05 | 1.002e-05 | 1262/1677 | None/None/None/None | 6664 B Py-heap (excl. XLA) |
| `diffrax-kencarp4` | `MATCHED` | 5.586 s | 1.500 s | 3.384e-06 | 2.554e-07 | 1002/1002 | None/None/None/None | 6664 B Py-heap (excl. XLA) |
| `diffrax-kencarp5` | `MATCHED` | 10.538 s | 1.542 s | 1.032e-06 | 1.032e-06 | 1713/1710 | None/None/None/None | 6664 B Py-heap (excl. XLA) |
| `diffrax-sil3` | `MATCHED` | 753.30 ms | 1.783 s | 4.479e-05 | 1.105e-05 | 134/4 | None/None/None/None | 6784 B Py-heap (excl. XLA) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 12.38 ms | 15.8 us | 4.170e-05 | 8.674e-06 | 108/0 | 651/1191/9/540 | 29 calls / 359408 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 332.72 ms | 16.3 us | 5.944e-05 | 1.885e-05 | 104/0 | 627/1147/0/520 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 114.52 ms | 17.4 us | 9.128e-05 | 1.166e-07 | 717/0 | 5750/10769/7/5019 | 29 calls / 359408 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 2.270 s | 19.2 us | 9.057e-05 | 1.234e-07 | 717/0 | 5750/10769/0/5019 | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 1.44 ms | 2.9 us | 5.307e-05 | 9.445e-06 | 14/0 | None/None/14/84 | 0 calls / 0 B (solve) |
| `fortran-irkc` | `MATCHED` | 274.87 ms | 0.0 us | 7.989e-05 | 8.794e-06 | 36/2 | None/2079/2078/None | 3979780 calls / 31846400 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.6 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `MATCHED` | 7.80 ms | 1.14 ms | 9.505e-05 | 9.362e-06 | 79/0 | 395/415/412/491 | 0 B/step; 170704 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 13.52 ms | 1.23 ms | 2.205e-05 | 5.725e-06 | 118/0 | 708/732/729/847 | 0 B/step; 175664 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 30.11 ms | 1.34 ms | 4.574e-05 | 1.198e-06 | 228/0 | 1596/1621/1618/1846 | 0 B/step; 180816 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 3.49 ms | 593.9 us | 5.268e-05 | 5.358e-06 | 160/0 | 161/481/160/320 | 145312 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 4.12 ms | 577.2 us | 4.921e-05 | 3.063e-07 | 160/0 | 161/481/160/320 | 149552 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 4.13 ms | 505.1 us | 7.810e-05 | 1.355e-07 | 160/0 | 161/481/160/320 | 153792 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 57.21 ms | 0.0 us | 1.571e-05 | 7.322e-07 | 1078/4 | 4324/1078/1082/3246 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 14.77 ms | 0.0 us | 9.953e-05 | 6.465e-06 | 147/0 | 1176/147/147/1029 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 4.96 ms | 0.0 us | 9.827e-05 | 7.224e-05 | 80/0 | 400/80/53/320 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 9.62 ms | 0.0 us | 2.528e-05 | 1.754e-05 | 160/0 | 800/160/85/640 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 2.94 ms | 0.0 us | 4.404e-05 | 5.298e-06 | 160/0 | 166/161/86/164 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 3.02 ms | 0.0 us | 4.001e-05 | 2.685e-07 | 160/0 | 172/162/85/168 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 7.09 ms | — | 4.396e-05 | 4.929e-06 | —/— | None/None/13/None | 149830 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 3.74 ms | — | 1.943e-05 | 9.235e-06 | —/— | None/None/10/None | 130963 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 582.25 ms | 0.0 us | 7.412e-05 | 5.268e-07 | 247/0 | 1482/89403/0/1235 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 688.54 ms | 0.0 us | 7.412e-05 | 5.268e-07 | 247/0 | 1482/102948/0/1235 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 22.38 ms | 0.0 us | 7.412e-05 | 5.268e-07 | 247/0 | 1482/247/247/1235 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 25.78 ms | 0.0 us | 7.412e-05 | 5.268e-07 | 247/0 | 1482/247/247/1482 | 0 allocs (hot-loop) |

### `IMEX-6` (`n=256`, `tf=0.5`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 105.12 ms | 15.1 us | 4.608e-07 | 2.195e-07 | 956/0 | 5739/10519/8/4780 | 29 calls / 359408 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 2.157 s | 16.3 us | 4.618e-07 | 2.139e-07 | 956/0 | 5739/10519/0/4780 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 598.60 ms | 18.3 us | 3.191e-07 | 2.379e-07 | 4074/0 | 32606/61124/6/28518 | 29 calls / 359408 B (solve) |
| `c-sundials_ark548_spgmr` | `WALL_CAP` | — | 14.7 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `WALL_CAP` | — | 1.537 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp4` | `WALL_CAP` | — | 1.500 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp5` | `WALL_CAP` | — | 1.542 s | — | — | —/— | None/None/None/None | — |
| `diffrax-sil3` | `WALL_CAP` | — | 1.783 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 107.91 ms | 15.8 us | 4.608e-07 | 3.426e-08 | 956/0 | 5739/10519/9/4780 | 29 calls / 359408 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 2.149 s | 16.3 us | 4.618e-07 | 3.452e-08 | 956/0 | 5739/10519/0/4780 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 636.78 ms | 17.4 us | 3.191e-07 | 2.145e-09 | 4074/0 | 32606/61124/7/28518 | 29 calls / 359408 B (solve) |
| `fortran-farkode-ark548-spgmr` | `WALL_CAP` | — | 19.2 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 5.57 ms | 2.9 us | 3.751e-07 | 6.944e-09 | 51/0 | None/None/55/330 | 0 calls / 0 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 3979780 calls / 31846400 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.6 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `MATCHED` | 27.23 ms | 593.9 us | 6.040e-07 | 8.654e-08 | 1281/0 | 1282/3843/1281/2561 | 145312 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 28.83 ms | 577.2 us | 7.777e-07 | 2.924e-08 | 1281/0 | 1282/3843/1281/2561 | 149552 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 30.47 ms | 505.1 us | 7.203e-07 | 1.942e-08 | 1281/0 | 1282/3843/1281/2561 | 153792 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 183.82 ms | 0.0 us | 5.887e-07 | 7.715e-08 | 3476/3 | 13913/3476/3479/10437 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 169.72 ms | 0.0 us | 3.666e-07 | 4.276e-08 | 1690/3 | 13541/1690/1693/11851 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 78.50 ms | 0.0 us | 2.967e-07 | 2.967e-07 | 1280/0 | 6400/1280/853/5120 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 78.10 ms | 0.0 us | 2.804e-07 | 2.804e-07 | 1280/0 | 6400/1280/853/5120 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 24.28 ms | 0.0 us | 7.328e-07 | 8.316e-08 | 1280/0 | 1286/1281/854/1284 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 24.55 ms | 0.0 us | 4.292e-07 | 2.693e-08 | 1280/0 | 1292/1282/853/1288 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 14.70 ms | — | 8.990e-07 | 3.796e-07 | —/— | None/None/22/None | 151704 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 13.47 ms | — | 5.858e-07 | 2.926e-07 | —/— | None/None/42/None | 140140 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 1.477 s | 0.0 us | 7.726e-07 | 1.454e-08 | 1997/3 | 12000/326950/0/10000 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 1.661 s | 0.0 us | 7.726e-07 | 1.454e-08 | 1997/3 | 12000/374743/0/10000 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 179.00 ms | 0.0 us | 7.726e-07 | 1.454e-08 | 1997/3 | 12000/2000/2000/10000 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 208.35 ms | 0.0 us | 7.726e-07 | 1.454e-08 | 1997/3 | 12000/2000/2000/12000 | 0 allocs (hot-loop) |

### `IMEX-6` (`n=256`, `tf=0.5`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 585.63 ms | 15.1 us | 8.247e-09 | 8.247e-09 | 5558/0 | 33351/61141/8/27790 | 29 calls / 359408 B (solve) |
| `c-sundials_ark436_spgmr` | `WALL_CAP` | — | 16.3 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 2.399 s | 18.3 us | 1.492e-09 | 1.228e-09 | 16323/0 | 130598/244859/7/114261 | 29 calls / 359408 B (solve) |
| `c-sundials_ark548_spgmr` | `WALL_CAP` | — | 14.7 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `WALL_CAP` | — | 1.537 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp4` | `WALL_CAP` | — | 1.500 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp5` | `WALL_CAP` | — | 1.542 s | — | — | —/— | None/None/None/None | — |
| `diffrax-sil3` | `WALL_CAP` | — | 1.783 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 630.13 ms | 15.8 us | 7.319e-09 | 2.576e-09 | 5558/0 | 33351/61141/9/27790 | 29 calls / 359408 B (solve) |
| `fortran-farkode-ark436-spgmr` | `WALL_CAP` | — | 16.3 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 2.559 s | 17.4 us | 1.497e-09 | 9.077e-11 | 16323/0 | 130598/244859/8/114261 | 29 calls / 359408 B (solve) |
| `fortran-farkode-ark548-spgmr` | `WALL_CAP` | — | 19.2 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 16.87 ms | 2.9 us | 8.643e-09 | 3.942e-10 | 161/0 | None/None/165/990 | 0 calls / 0 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 3979780 calls / 31846400 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.6 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 943.89 ms | 0.0 us | 7.134e-09 | 5.005e-09 | 17710/4 | 70852/17710/17714/53142 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 870.95 ms | 0.0 us | 3.352e-09 | 7.185e-10 | 8662/3 | 69317/8662/8665/60655 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 616.25 ms | 0.0 us | 6.402e-09 | 5.136e-09 | 10240/0 | 51200/10240/5461/40960 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 613.77 ms | 0.0 us | 6.300e-09 | 5.208e-09 | 10240/0 | 51200/10240/5461/40960 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 181.66 ms | 0.0 us | 3.615e-09 | 2.268e-10 | 10240/0 | 10252/10242/5461/10248 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 31.30 ms | — | 4.582e-09 | 1.503e-09 | —/— | None/None/38/None | 153957 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 40.96 ms | — | 4.528e-09 | 5.418e-10 | —/— | None/None/86/None | 169171 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 1.146 s | 0.0 us | 7.115e-09 | 3.435e-10 | 12378/3 | 74286/12381/12381/61905 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 1.373 s | 0.0 us | 7.115e-09 | 3.435e-10 | 12378/3 | 74286/12381/12381/74286 | 0 allocs (hot-loop) |

### `ADV-1` (`n=512`, `tf=0.15`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 15.52 ms | 21.1 us | 9.910e-05 | 4.177e-05 | 115/6 | 693/1268/20/575 | 31 calls / 719536 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 126.27 ms | 14.4 us | 9.902e-05 | 4.179e-05 | 115/6 | 693/1268/0/575 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 26.08 ms | 18.3 us | 8.630e-05 | 8.479e-06 | 137/6 | 1110/2069/26/959 | 31 calls / 719536 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 180.85 ms | 14.6 us | 8.362e-05 | 6.818e-06 | 141/6 | 1142/2129/0/987 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `WALL_CAP` | — | 1.401 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp4` | `WALL_CAP` | — | 1.477 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp5` | `WALL_CAP` | — | 1.442 s | — | — | —/— | None/None/None/None | — |
| `diffrax-sil3` | `WALL_CAP` | — | 1.456 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 15.58 ms | 18.4 us | 9.910e-05 | 4.091e-05 | 115/6 | 693/1268/21/575 | 31 calls / 719536 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 126.53 ms | 14.2 us | 9.902e-05 | 4.093e-05 | 115/6 | 693/1268/0/575 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 26.63 ms | 19.1 us | 8.630e-05 | 5.526e-06 | 137/6 | 1110/2069/27/959 | 31 calls / 719536 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 182.68 ms | 19.7 us | 8.362e-05 | 5.003e-06 | 141/6 | 1142/2129/0/987 | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 324.99 ms | 3.1 us | 6.765e-05 | 1.161e-05 | 126/7 | None/None/133/798 | 0 calls / 0 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 25130244 calls / 603142144 B (solve) |
| `fortran-pirock` | `MATCHED` | 1.637 s | 2.5 us | 9.561e-05 | 5.871e-05 | 5330/1 | None/15992/5331/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `MATCHED` | 183.86 ms | 1.22 ms | 6.380e-05 | 2.451e-05 | 2560/0 | 5120/10241/5120/10240 | 277560 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 91.51 ms | 2.03 ms | 2.322e-05 | 1.703e-05 | 640/0 | 2560/5121/2560/5120 | 295368 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 35.07 ms | 6.03 ms | 4.266e-05 | 1.286e-05 | 335/16 | 1053/1270/1267/1618 | 0 B/step; 307408 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 21.23 ms | 4.82 ms | 4.687e-05 | 1.291e-05 | 121/10 | 655/805/802/933 | 0 B/step; 326352 B solve |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `MATCHED` | 29.71 ms | 11.99 ms | 9.381e-05 | 3.366e-06 | 128/10 | 966/1165/1162/1300 | 0 B/step; 344656 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 186.74 ms | 557.6 us | 5.240e-05 | 2.609e-05 | 5120/0 | 5121/15361/5120/10240 | 280480 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 47.09 ms | 521.0 us | 8.110e-05 | 5.258e-05 | 1280/0 | 1281/3841/1280/2560 | 288816 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 49.13 ms | 521.4 us | 6.415e-05 | 4.018e-05 | 1280/0 | 1281/3841/1280/2560 | 297152 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 18.73 ms | 0.0 us | 3.546e-05 | 1.724e-05 | 342/3 | 1377/342/345/1035 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 15.64 ms | 0.0 us | 3.637e-05 | 3.521e-06 | 154/11 | 1309/154/165/1155 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 35.52 ms | 0.0 us | 2.663e-05 | 8.919e-06 | 640/0 | 3200/640/418/2560 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 34.86 ms | 0.0 us | 1.899e-05 | 1.210e-05 | 640/0 | 3200/640/418/2560 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 31.53 ms | 0.0 us | 2.322e-05 | 1.703e-05 | 640/0 | 3200/640/418/2560 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 97.75 ms | 0.0 us | 5.177e-05 | 2.088e-05 | 5120/0 | 5126/5121/1445/5124 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 37.36 ms | 0.0 us | 3.697e-05 | 1.525e-05 | 1280/0 | 1292/1282/761/1288 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 90.70 ms | — | 6.620e-05 | 3.962e-06 | —/— | None/None/75/None | 242785 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 90.35 ms | — | 6.923e-05 | 1.476e-05 | —/— | None/None/152/None | 269191 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 52.05 ms | 0.0 us | 5.398e-05 | 1.457e-05 | 142/11 | 918/8023/0/765 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 53.78 ms | 0.0 us | 5.398e-05 | 1.464e-05 | 142/11 | 918/8490/0/765 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 13.68 ms | 0.0 us | 5.398e-05 | 1.459e-05 | 142/11 | 918/153/153/765 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 19.81 ms | 0.0 us | 5.332e-05 | 1.414e-05 | 142/11 | 918/153/153/963 | 0 allocs (hot-loop) |

### `ADV-1` (`n=512`, `tf=0.15`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 77.89 ms | 21.1 us | 2.991e-07 | 1.899e-07 | 585/0 | 3513/6438/72/2925 | 31 calls / 719536 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 390.81 ms | 14.4 us | 2.991e-07 | 1.899e-07 | 585/0 | 3513/6438/0/2925 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 63.20 ms | 18.3 us | 9.990e-07 | 2.080e-07 | 334/5 | 2686/5024/45/2338 | 31 calls / 719536 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 414.50 ms | 14.6 us | 3.082e-07 | 4.598e-08 | 413/2 | 3318/6209/0/2891 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `WALL_CAP` | — | 1.401 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp4` | `WALL_CAP` | — | 1.477 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp5` | `WALL_CAP` | — | 1.442 s | — | — | —/— | None/None/None/None | — |
| `diffrax-sil3` | `WALL_CAP` | — | 1.456 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 78.61 ms | 18.4 us | 2.991e-07 | 1.897e-07 | 585/0 | 3513/6438/73/2925 | 31 calls / 719536 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 393.44 ms | 14.2 us | 2.991e-07 | 1.897e-07 | 585/0 | 3513/6438/0/2925 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 65.12 ms | 19.1 us | 9.990e-07 | 2.039e-07 | 334/5 | 2686/5024/46/2338 | 31 calls / 719536 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 418.96 ms | 19.7 us | 3.082e-07 | 4.166e-08 | 413/2 | 3318/6209/0/2891 | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 964.16 ms | 3.1 us | 3.557e-07 | 1.050e-07 | 396/1 | None/None/397/2382 | 0 calls / 0 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 25130244 calls / 603142144 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 2.5 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-sparse` | `MATCHED` | 363.25 ms | 2.03 ms | 3.688e-07 | 2.749e-07 | 2560/0 | 10240/20481/10240/20480 | 295368 B solve |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 61.50 ms | 0.0 us | 8.296e-07 | 5.586e-07 | 1112/0 | 4448/1112/1112/3336 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 28.97 ms | 0.0 us | 2.921e-07 | 1.253e-07 | 308/6 | 2506/308/314/2198 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 123.91 ms | 0.0 us | 4.373e-07 | 1.494e-07 | 2560/0 | 12800/2560/1102/10240 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 123.03 ms | 0.0 us | 2.926e-07 | 1.937e-07 | 2560/0 | 12800/2560/1102/10240 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 108.36 ms | 0.0 us | 3.688e-07 | 2.749e-07 | 2560/0 | 12800/2560/1102/10240 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 98.76 ms | 0.0 us | 6.301e-07 | 2.342e-07 | 5120/0 | 5132/5122/1445/5128 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 239.96 ms | — | 4.765e-07 | 3.225e-08 | —/— | None/None/196/None | 228766 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 164.81 ms | — | 1.919e-07 | 3.899e-08 | —/— | None/None/208/None | 312744 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 123.53 ms | 0.0 us | 5.162e-07 | 3.019e-07 | 472/4 | 2856/19543/0/2380 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 125.19 ms | 0.0 us | 5.162e-07 | 3.018e-07 | 472/4 | 2856/20778/0/2380 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 42.99 ms | 0.0 us | 5.162e-07 | 3.015e-07 | 472/4 | 2856/476/476/2380 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 60.63 ms | 0.0 us | 5.162e-07 | 3.015e-07 | 472/4 | 2856/476/476/2856 | 0 allocs (hot-loop) |

### `ADV-1` (`n=512`, `tf=0.15`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 249.39 ms | 21.1 us | 3.903e-09 | 2.451e-09 | 1857/0 | 11145/20430/230/9285 | 31 calls / 719536 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 1.048 s | 14.4 us | 3.903e-09 | 2.452e-09 | 1857/0 | 11145/20430/0/9285 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 194.76 ms | 18.3 us | 6.578e-09 | 5.126e-10 | 1036/0 | 8302/15554/103/7252 | 31 calls / 719536 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 945.55 ms | 14.6 us | 6.566e-09 | 5.159e-10 | 1036/0 | 8302/15554/0/7252 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `WALL_CAP` | — | 1.401 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp4` | `WALL_CAP` | — | 1.477 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp5` | `WALL_CAP` | — | 1.442 s | — | — | —/— | None/None/None/None | — |
| `diffrax-sil3` | `WALL_CAP` | — | 1.456 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 250.12 ms | 18.4 us | 3.903e-09 | 2.448e-09 | 1857/0 | 11145/20430/231/9285 | 31 calls / 719536 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 1.050 s | 14.2 us | 3.903e-09 | 2.448e-09 | 1857/0 | 11145/20430/0/9285 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 202.30 ms | 19.1 us | 6.578e-09 | 3.703e-10 | 1036/0 | 8302/15554/104/7252 | 31 calls / 719536 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 954.20 ms | 19.7 us | 6.566e-09 | 3.723e-10 | 1036/0 | 8302/15554/0/7252 | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 2.350 s | 3.1 us | 8.764e-09 | 2.765e-09 | 962/0 | None/None/962/5772 | 0 calls / 0 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 25130244 calls / 603142144 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 2.5 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 417.00 ms | 0.0 us | 2.623e-09 | 1.919e-09 | 7502/1 | 30011/7502/7503/22509 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 465.00 ms | 0.0 us | 6.937e-09 | 2.377e-09 | 10240/0 | 51200/10240/3356/40960 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 459.29 ms | 0.0 us | 4.566e-09 | 3.046e-09 | 10240/0 | 51200/10240/3356/40960 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 396.84 ms | 0.0 us | 5.797e-09 | 4.332e-09 | 10240/0 | 51200/10240/3356/40960 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `scipy-radau-sparse` | `MATCHED` | 284.11 ms | — | 5.831e-09 | 4.897e-10 | —/— | None/None/244/None | 311937 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 153.71 ms | 0.0 us | 5.841e-09 | 3.196e-09 | 1539/0 | 9234/1539/1539/7695 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 211.53 ms | 0.0 us | 5.841e-09 | 3.196e-09 | 1539/0 | 9234/1539/1539/9234 | 0 allocs (hot-loop) |

### `ADV-2` (`n=2304`, `tf=0.35`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 51.71 ms | 87.47 ms | 5.520e-05 | 5.520e-05 | 124/1 | 499/871/0/372 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 25.41 ms | 87.47 ms | 9.060e-05 | 9.060e-05 | 37/1 | 225/410/0/185 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 95.28 ms | 28.6 us | 9.060e-05 | 9.060e-05 | 37/1 | 225/410/8/185 | 29 calls / 7778600 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 32.53 ms | 87.47 ms | 5.273e-05 | 5.273e-05 | 40/0 | 283/523/0/240 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 31.10 ms | 87.47 ms | 4.453e-05 | 2.242e-05 | 32/0 | 270/494/0/224 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 86.07 ms | 41.9 us | 4.453e-05 | 2.242e-05 | 32/0 | 270/494/5/224 | 29 calls / 7778600 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 18.69 ms | 1.021 s | 4.805e-05 | 4.805e-05 | 133/17 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 7.77 ms | 992.73 ms | 7.840e-05 | 7.786e-05 | 37/3 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 10.61 ms | 1.024 s | 3.634e-05 | 6.520e-06 | 38/2 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 22.69 ms | 1.168 s | 6.986e-05 | 6.986e-05 | 165/46 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 52.34 ms | 88.02 ms | 5.420e-05 | 5.420e-05 | 124/1 | 499/871/0/372 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 25.43 ms | 88.02 ms | 8.737e-05 | 8.737e-05 | 37/1 | 225/410/0/185 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 101.03 ms | 27.5 us | 8.737e-05 | 8.737e-05 | 37/1 | 225/410/9/185 | 29 calls / 7778600 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 31.43 ms | 88.02 ms | 4.453e-05 | 1.888e-05 | 32/0 | 270/494/0/224 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 92.30 ms | 30.1 us | 4.453e-05 | 1.888e-05 | 32/0 | 270/494/6/224 | 29 calls / 7778600 B (solve) |
| `fortran-pirock` | `MATCHED` | 420.28 ms | 1.9 us | 8.158e-05 | 8.158e-05 | 168/0 | None/504/168/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 203.28 ms | 3.75 ms | 5.090e-05 | 5.090e-05 | 1281/0 | 2562/5123/2562/5122 | 997128 B solve |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 49.24 ms | 6.48 ms | 7.507e-05 | 7.507e-05 | 160/0 | 640/1281/640/1280 | 977976 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 1.665 s | 200.45 ms | 7.507e-05 | 7.507e-05 | 160/0 | 640/1281/640/1280 | 1506072 B solve |
| `julia-kencarp3-fft` | `MATCHED` | 20.44 ms | 2.90 ms | 9.236e-05 | 9.236e-05 | 108/0 | 324/340/337/445 | 128 B/step; 1023616 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 929.12 ms | 581.93 ms | 6.832e-05 | 6.832e-05 | 117/0 | 351/366/363/480 | 0 B/step; 1560784 B solve |
| `julia-kencarp4-fft` | `MATCHED` | 11.14 ms | 3.54 ms | 8.671e-05 | 8.671e-05 | 37/0 | 185/203/200/237 | 192 B/step; 1096256 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 510.11 ms | 1.301 s | 7.534e-05 | 7.534e-05 | 38/0 | 190/209/206/244 | 0 B/step; 1637072 B solve |
| `julia-kencarp47-fft` | `MATCHED` | 14.77 ms | 14.16 ms | 4.533e-05 | 4.533e-05 | 43/0 | 258/278/275/318 | 224 B/step; 1138048 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 660.15 ms | 1.599 s | 8.040e-05 | 8.040e-05 | 37/0 | 222/242/239/276 | 0 B/step; 1674800 B solve |
| `julia-kencarp5-fft` | `MATCHED` | 11.63 ms | 12.90 ms | 7.213e-05 | 4.291e-05 | 29/0 | 203/221/218/247 | 256 B/step; 1175296 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 621.37 ms | 2.354 s | 4.691e-05 | 2.523e-05 | 30/0 | 210/229/226/256 | 0 B/step; 1712720 B solve |
| `julia-sbdf2-fft` | `MATCHED` | 199.23 ms | 1.67 ms | 5.102e-05 | 5.102e-05 | 2561/0 | 2562/7683/2561/5121 | 974128 B solve |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `MATCHED` | 49.69 ms | 1.78 ms | 7.019e-05 | 3.537e-05 | 640/0 | 641/1921/640/1280 | 951200 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 1.617 s | 50.99 ms | 7.019e-05 | 3.537e-05 | 640/0 | 641/1921/640/1280 | 1484848 B solve |
| `julia-sbdf4-fft` | `MATCHED` | 50.68 ms | 1.78 ms | 7.612e-05 | 5.921e-05 | 640/0 | 641/1921/640/1280 | 989744 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 1.606 s | 60.82 ms | 7.612e-05 | 5.921e-05 | 640/0 | 641/1921/640/1280 | 1521856 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 9.44 ms | 0.0 us | 6.799e-05 | 6.799e-05 | 115/0 | 460/115/115/345 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 5.84 ms | 0.0 us | 4.874e-05 | 2.808e-05 | 30/0 | 240/30/30/210 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 17.30 ms | 0.0 us | 8.782e-05 | 8.782e-05 | 160/0 | 800/160/93/640 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 16.70 ms | 0.0 us | 7.497e-05 | 7.497e-05 | 160/0 | 800/160/93/640 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 15.03 ms | 0.0 us | 7.507e-05 | 7.507e-05 | 160/0 | 800/160/93/640 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 74.32 ms | 0.0 us | 5.092e-05 | 5.092e-05 | 2560/0 | 2566/2561/1421/2564 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 19.90 ms | 0.0 us | 2.110e-05 | 2.110e-05 | 640/0 | 652/642/169/648 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 151.71 ms | — | 4.311e-05 | 4.311e-05 | —/— | None/None/22/None | 1118677 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 78.86 ms | — | 3.492e-05 | 2.345e-05 | —/— | None/None/6/None | 1652920 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 7.65 ms | 0.0 us | 6.567e-05 | 6.567e-05 | 38/0 | 228/38/38/190 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 40.38 ms | 0.0 us | 9.358e-05 | 9.358e-05 | 43/38 | 296/81/81/971 | 0 allocs (hot-loop) |

### `ADV-2` (`n=2304`, `tf=0.35`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 267.49 ms | 87.47 ms | 3.739e-07 | 3.739e-07 | 643/1 | 2575/4504/0/1929 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 86.93 ms | 87.47 ms | 4.439e-07 | 4.439e-07 | 127/0 | 765/1400/0/635 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 196.48 ms | 28.6 us | 4.439e-07 | 4.439e-07 | 127/0 | 765/1400/7/635 | 29 calls / 7778600 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 95.76 ms | 87.47 ms | 6.024e-07 | 6.024e-07 | 118/0 | 829/1537/0/708 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 65.65 ms | 87.47 ms | 9.634e-07 | 3.315e-07 | 68/0 | 558/1034/0/476 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 134.62 ms | 41.9 us | 9.634e-07 | 3.315e-07 | 68/0 | 558/1034/3/476 | 29 calls / 7778600 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 97.10 ms | 1.021 s | 3.396e-07 | 3.396e-07 | 704/96 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 24.08 ms | 992.73 ms | 6.655e-07 | 6.588e-07 | 120/7 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 35.47 ms | 1.024 s | 2.927e-07 | 1.126e-08 | 126/10 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 102.50 ms | 1.168 s | 3.455e-07 | 3.455e-07 | 836/179 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 273.26 ms | 88.02 ms | 3.700e-07 | 3.700e-07 | 643/1 | 2575/4504/0/1929 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 87.51 ms | 88.02 ms | 4.390e-07 | 4.390e-07 | 127/0 | 765/1400/0/635 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 202.83 ms | 27.5 us | 4.390e-07 | 4.390e-07 | 127/0 | 765/1400/8/635 | 29 calls / 7778600 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 66.18 ms | 88.02 ms | 9.634e-07 | 2.672e-07 | 68/0 | 558/1034/0/476 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 140.08 ms | 30.1 us | 9.634e-07 | 2.672e-07 | 68/0 | 558/1034/4/476 | 29 calls / 7778600 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.9 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 392.46 ms | 6.48 ms | 1.467e-07 | 1.467e-07 | 1281/0 | 5124/10245/5124/10244 | 1157336 B solve |
| `julia-imexssp3433-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-fft` | `MATCHED` | 30.17 ms | 12.90 ms | 9.185e-07 | 1.599e-07 | 76/0 | 532/554/551/627 | 256 B/step; 1187328 B solve |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 43.03 ms | 0.0 us | 6.715e-07 | 6.715e-07 | 526/0 | 2104/526/526/1578 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 17.09 ms | 0.0 us | 4.384e-07 | 6.669e-08 | 88/0 | 704/88/88/616 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 138.34 ms | 0.0 us | 1.715e-07 | 1.715e-07 | 1280/0 | 6400/1280/541/5120 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 133.80 ms | 0.0 us | 1.466e-07 | 1.466e-07 | 1280/0 | 6400/1280/541/5120 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 120.86 ms | 0.0 us | 1.467e-07 | 1.467e-07 | 1280/0 | 6400/1280/541/5120 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 78.84 ms | 0.0 us | 3.307e-07 | 3.307e-07 | 2560/0 | 2572/2562/1420/2568 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 301.26 ms | — | 8.702e-07 | 8.702e-07 | —/— | None/None/42/None | 1161124 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 134.99 ms | — | 6.101e-07 | 3.356e-07 | —/— | None/None/6/None | 1653343 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 22.23 ms | 0.0 us | 7.495e-07 | 7.495e-07 | 111/0 | 666/111/111/555 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 42.44 ms | 0.0 us | 7.495e-07 | 7.495e-07 | 111/0 | 666/111/111/666 | 0 allocs (hot-loop) |

### `ADV-2` (`n=2304`, `tf=0.35`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 1.256 s | 87.47 ms | 3.575e-09 | 3.575e-09 | 3009/1 | 12039/21066/0/9027 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `UNMATCHED` | — | 87.47 ms | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `UNMATCHED` | — | 28.6 us | — | — | —/— | None/None/None/None | 29 calls / 7778600 B (solve) |
| `c-sundials_ark437_fftw` | `UNMATCHED` | — | 87.47 ms | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 204.34 ms | 87.47 ms | 6.257e-09 | 1.179e-09 | 211/0 | 1702/3179/0/1477 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 387.04 ms | 41.9 us | 6.257e-09 | 1.179e-09 | 211/0 | 1702/3179/5/1477 | 29 calls / 7778600 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 447.95 ms | 1.021 s | 3.180e-09 | 3.180e-09 | 3395/274 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 72.00 ms | 992.73 ms | 5.552e-09 | 5.552e-09 | 377/6 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 90.28 ms | 1.024 s | 6.458e-09 | 9.408e-11 | 328/22 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 662.45 ms | 1.168 s | 6.764e-09 | 6.764e-09 | 5943/605 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 1.272 s | 88.02 ms | 3.565e-09 | 3.565e-09 | 3009/1 | 12039/21066/0/9027 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `UNMATCHED` | — | 88.02 ms | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `UNMATCHED` | — | 27.5 us | — | — | —/— | None/None/None/None | 29 calls / 7778600 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 206.69 ms | 88.02 ms | 6.257e-09 | 7.945e-10 | 211/0 | 1702/3179/0/1477 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 389.23 ms | 30.1 us | 6.257e-09 | 7.945e-10 | 211/0 | 1702/3179/6/1477 | 29 calls / 7778600 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.9 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 1.605 s | 6.48 ms | 2.292e-09 | 2.292e-09 | 5121/0 | 20484/40965/20484/40964 | 1771736 B solve |
| `julia-imexssp3433-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 198.91 ms | 0.0 us | 6.700e-09 | 6.700e-09 | 2439/0 | 9756/2439/2439/7317 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 549.10 ms | 0.0 us | 2.679e-09 | 2.679e-09 | 5120/0 | 25600/5120/2299/20480 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 538.75 ms | 0.0 us | 2.291e-09 | 2.291e-09 | 5120/0 | 25600/5120/2299/20480 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 483.78 ms | 0.0 us | 2.292e-09 | 2.292e-09 | 5120/0 | 25600/5120/2299/20480 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 313.02 ms | 0.0 us | 5.171e-09 | 5.171e-09 | 10240/0 | 10252/10242/5399/10248 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `scipy-radau-sparse` | `MATCHED` | 360.94 ms | — | 4.199e-09 | 1.050e-09 | —/— | None/None/6/None | 1652986 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |

### `ADV-3` (`n=2304`, `tf=0.4`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 8.83 ms | 79.6 us | 6.338e-05 | 3.978e-05 | 19/0 | 79/136/0/57 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 9.16 ms | 77.4 us | 6.362e-05 | 1.167e-05 | 12/0 | 75/135/0/60 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 70.20 ms | 28.5 us | 6.362e-05 | 1.167e-05 | 12/0 | 75/135/8/60 | 29 calls / 7778600 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 9.84 ms | 77.3 us | 9.610e-05 | 3.448e-06 | 11/0 | 80/146/0/66 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 13.02 ms | 79.2 us | 4.303e-05 | 4.649e-06 | 12/0 | 110/194/0/84 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 83.34 ms | 32.8 us | 4.303e-05 | 4.649e-06 | 12/0 | 110/194/9/84 | 29 calls / 7778600 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 2.89 ms | 1.174 s | 7.365e-05 | 5.796e-05 | 18/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 2.20 ms | 955.29 ms | 5.684e-05 | 1.582e-05 | 10/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 3.40 ms | 969.23 ms | 2.067e-05 | 4.405e-07 | 11/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 6.42 ms | 1.080 s | 7.167e-05 | 6.728e-05 | 50/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 8.03 ms | 76.0 us | 5.790e-05 | 4.546e-05 | 19/0 | 79/136/0/57 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 8.24 ms | 73.4 us | 6.362e-05 | 1.101e-05 | 12/0 | 75/135/0/60 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 68.75 ms | 25.7 us | 6.362e-05 | 1.101e-05 | 12/0 | 75/135/8/60 | 29 calls / 7778600 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 11.86 ms | 72.0 us | 4.303e-05 | 1.702e-06 | 12/0 | 110/194/0/84 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 88.02 ms | 32.4 us | 4.303e-05 | 1.702e-06 | 12/0 | 110/194/10/84 | 29 calls / 7778600 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 15448324 calls / 123660288 B (solve) |
| `fortran-pirock` | `MATCHED` | 178.77 ms | 1.6 us | 6.788e-05 | 6.443e-05 | 70/1 | None/457/70/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 14.47 ms | 3.89 ms | 2.701e-05 | 1.017e-05 | 80/0 | 160/321/160/320 | 881832 B solve |
| `julia-imexssp222-sparse` | `MATCHED` | 412.08 ms | 108.47 ms | 2.701e-05 | 1.017e-05 | 80/0 | 160/321/160/320 | 1430584 B solve |
| `julia-imexssp3433-fft` | `MATCHED` | 6.55 ms | 6.60 ms | 4.106e-06 | 1.114e-06 | 20/0 | 80/161/80/160 | 955576 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 202.86 ms | 197.34 ms | 4.106e-06 | 1.114e-06 | 20/0 | 80/161/80/160 | 1505736 B solve |
| `julia-kencarp3-fft` | `MATCHED` | 4.01 ms | 1.80 ms | 9.031e-05 | 7.060e-05 | 17/0 | 51/66/63/80 | 128 B/step; 1011968 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 175.25 ms | 90.76 ms | 6.256e-05 | 4.936e-05 | 19/0 | 57/74/71/90 | 0 B/step; 1560784 B solve |
| `julia-kencarp4-fft` | `MATCHED` | 3.38 ms | 2.94 ms | 6.354e-05 | 1.883e-05 | 9/0 | 45/60/57/66 | 192 B/step; 1090880 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 107.22 ms | 77.98 ms | 9.570e-05 | 4.805e-05 | 6/0 | 30/47/44/50 | 0 B/step; 1637072 B solve |
| `julia-kencarp47-fft` | `MATCHED` | 3.96 ms | 2.56 ms | 8.947e-05 | 5.074e-06 | 9/0 | 54/72/69/78 | 224 B/step; 1130432 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 144.84 ms | 74.72 ms | 9.986e-05 | 4.263e-06 | 7/0 | 42/62/59/66 | 0 B/step; 1674800 B solve |
| `julia-kencarp5-fft` | `MATCHED` | 4.98 ms | 3.72 ms | 8.998e-05 | 1.138e-06 | 9/0 | 63/81/78/87 | 256 B/step; 1170176 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 168.02 ms | 91.75 ms | 9.009e-05 | 1.294e-06 | 7/0 | 49/71/68/75 | 0 B/step; 1713728 B solve |
| `julia-sbdf2-fft` | `MATCHED` | 25.46 ms | 1.76 ms | 5.118e-05 | 2.423e-06 | 320/0 | 321/961/320/640 | 902416 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 806.78 ms | 52.97 ms | 5.118e-05 | 2.423e-06 | 320/0 | 321/961/320/640 | 1447840 B solve |
| `julia-sbdf3-fft` | `MATCHED` | 25.69 ms | 1.75 ms | 4.549e-05 | 4.825e-06 | 320/0 | 321/961/320/640 | 940960 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 808.45 ms | 54.40 ms | 4.549e-05 | 4.825e-06 | 320/0 | 321/961/320/640 | 1484848 B solve |
| `julia-sbdf4-fft` | `MATCHED` | 26.28 ms | 1.82 ms | 4.898e-05 | 5.158e-06 | 320/0 | 321/961/320/640 | 979504 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 833.82 ms | 53.85 ms | 4.898e-05 | 5.158e-06 | 320/0 | 321/961/320/640 | 1521856 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 2.91 ms | 0.0 us | 3.100e-05 | 2.610e-05 | 23/0 | 92/23/23/69 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 2.83 ms | 0.0 us | 7.237e-05 | 8.011e-07 | 10/0 | 81/11/10/70 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 3.27 ms | 0.0 us | 3.966e-05 | 1.175e-05 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 3.21 ms | 0.0 us | 7.348e-05 | 2.196e-05 | 20/0 | 100/20/13/80 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 1.54 ms | 0.0 us | 3.448e-05 | 7.674e-06 | 10/0 | 51/11/7/40 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 6.70 ms | 0.0 us | 5.471e-05 | 2.098e-05 | 160/0 | 166/161/38/164 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 2.20 ms | 0.0 us | 5.728e-05 | 1.990e-05 | 40/0 | 52/42/21/48 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 55.62 ms | — | 4.839e-05 | 6.653e-06 | —/— | None/None/9/None | 1101580 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 62.21 ms | — | 6.707e-05 | 7.009e-06 | —/— | None/None/10/None | 1136590 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 2.69 ms | 0.0 us | 6.849e-05 | 2.814e-05 | 10/0 | 60/10/10/50 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 4.53 ms | 0.0 us | 6.849e-05 | 2.814e-05 | 10/0 | 60/10/10/60 | 0 allocs (hot-loop) |

### `ADV-3` (`n=2304`, `tf=0.4`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 35.35 ms | 79.6 us | 4.724e-07 | 3.351e-07 | 78/0 | 315/549/0/234 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 18.73 ms | 77.4 us | 4.247e-07 | 3.526e-07 | 25/0 | 153/278/0/125 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 92.39 ms | 28.5 us | 4.247e-07 | 3.526e-07 | 25/0 | 153/278/9/125 | 29 calls / 7778600 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 23.83 ms | 77.3 us | 6.499e-07 | 6.499e-07 | 27/0 | 192/354/0/162 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 21.23 ms | 79.2 us | 6.653e-07 | 6.653e-07 | 20/0 | 174/314/0/140 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 108.59 ms | 32.8 us | 6.653e-07 | 6.653e-07 | 20/0 | 174/314/11/140 | 29 calls / 7778600 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 12.03 ms | 1.174 s | 5.015e-07 | 5.015e-07 | 80/3 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 5.68 ms | 955.29 ms | 4.883e-07 | 2.131e-07 | 26/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 7.36 ms | 969.23 ms | 6.607e-07 | 5.606e-09 | 24/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `MATCHED` | 54.27 ms | 1.080 s | 7.030e-07 | 6.681e-07 | 474/1 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 32.17 ms | 76.0 us | 8.932e-07 | 8.932e-07 | 78/0 | 315/549/0/234 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 16.97 ms | 73.4 us | 4.247e-07 | 1.587e-07 | 25/0 | 153/278/0/125 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 89.00 ms | 25.7 us | 4.247e-07 | 1.587e-07 | 25/0 | 153/278/9/125 | 29 calls / 7778600 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 19.53 ms | 72.0 us | 1.987e-07 | 4.065e-08 | 20/0 | 174/314/0/140 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 107.09 ms | 32.4 us | 1.987e-07 | 4.065e-08 | 20/0 | 174/314/11/140 | 29 calls / 7778600 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 15448324 calls / 123660288 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.6 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 110.72 ms | 3.89 ms | 4.201e-07 | 1.585e-07 | 641/0 | 1282/2563/1282/2562 | 935688 B solve |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 13.05 ms | 6.60 ms | 5.351e-07 | 1.496e-07 | 40/0 | 160/321/160/320 | 958776 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 396.47 ms | 197.34 ms | 5.351e-07 | 1.496e-07 | 40/0 | 160/321/160/320 | 1505736 B solve |
| `julia-kencarp3-fft` | `MATCHED` | 16.68 ms | 1.80 ms | 6.436e-07 | 5.344e-07 | 75/0 | 225/244/241/316 | 128 B/step; 1019392 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 645.02 ms | 90.76 ms | 4.893e-07 | 4.565e-07 | 81/0 | 243/263/260/341 | 0 B/step; 1560784 B solve |
| `julia-kencarp4-fft` | `MATCHED` | 8.03 ms | 2.94 ms | 9.592e-07 | 3.947e-07 | 22/0 | 110/129/126/148 | 192 B/step; 1093376 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 297.45 ms | 77.98 ms | 7.764e-07 | 3.350e-07 | 20/0 | 100/123/120/140 | 0 B/step; 1637072 B solve |
| `julia-kencarp47-fft` | `MATCHED` | 9.47 ms | 2.56 ms | 9.045e-07 | 4.815e-08 | 22/0 | 132/155/152/174 | 224 B/step; 1133344 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 330.47 ms | 74.72 ms | 9.967e-07 | 6.832e-08 | 19/0 | 114/139/136/155 | 0 B/step; 1674800 B solve |
| `julia-kencarp5-fft` | `MATCHED` | 10.16 ms | 3.72 ms | 9.443e-07 | 8.560e-09 | 22/0 | 154/177/174/196 | 256 B/step; 1173504 B solve |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-fft` | `MATCHED` | 207.93 ms | 1.76 ms | 7.944e-07 | 8.206e-08 | 2560/0 | 2561/7681/2560/5120 | 974096 B solve |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `MATCHED` | 211.14 ms | 1.75 ms | 7.192e-07 | 1.353e-07 | 2560/0 | 2561/7681/2560/5120 | 1012640 B solve |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `MATCHED` | 221.20 ms | 1.82 ms | 7.709e-07 | 1.406e-07 | 2560/0 | 2561/7681/2560/5120 | 1051184 B solve |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 12.28 ms | 0.0 us | 3.463e-07 | 3.463e-07 | 99/0 | 396/99/99/297 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 7.52 ms | 0.0 us | 2.744e-07 | 2.508e-09 | 27/0 | 216/27/27/189 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 13.00 ms | 0.0 us | 6.379e-07 | 1.924e-07 | 80/0 | 400/80/29/320 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 25.61 ms | 0.0 us | 1.583e-07 | 4.774e-08 | 160/0 | 800/160/37/640 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 5.91 ms | 0.0 us | 5.351e-07 | 1.496e-07 | 40/0 | 200/40/21/160 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 52.16 ms | 0.0 us | 8.618e-07 | 3.267e-07 | 1280/0 | 1286/1281/542/1284 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 7.22 ms | 0.0 us | 9.628e-07 | 3.008e-07 | 160/0 | 172/162/37/168 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 88.33 ms | — | 5.087e-07 | 5.087e-07 | —/— | None/None/14/None | 1119950 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 100.06 ms | — | 9.258e-07 | 4.744e-08 | —/— | None/None/14/None | 1427423 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 5.31 ms | 0.0 us | 7.367e-07 | 3.991e-07 | 20/0 | 120/20/20/100 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 9.08 ms | 0.0 us | 7.367e-07 | 3.991e-07 | 20/0 | 120/20/20/120 | 0 allocs (hot-loop) |

### `ADV-3` (`n=2304`, `tf=0.4`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 214.35 ms | 79.6 us | 4.228e-09 | 1.401e-09 | 473/1 | 1895/3314/0/1419 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 83.22 ms | 77.4 us | 8.510e-10 | 1.062e-10 | 112/0 | 675/1235/0/560 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 190.38 ms | 28.5 us | 8.510e-10 | 1.062e-10 | 112/0 | 675/1235/8/560 | 29 calls / 7778600 B (solve) |
| `c-sundials_ark437_fftw` | `MATCHED` | 87.86 ms | 77.3 us | 1.114e-09 | 1.046e-09 | 100/0 | 703/1303/0/600 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `MATCHED` | 47.39 ms | 79.2 us | 3.917e-09 | 1.177e-09 | 45/0 | 374/689/0/315 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 136.44 ms | 32.8 us | 3.908e-09 | 1.172e-09 | 45/0 | 374/689/9/315 | 29 calls / 7778600 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 53.46 ms | 1.174 s | 4.933e-09 | 4.931e-09 | 372/3 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 16.96 ms | 955.29 ms | 4.010e-09 | 1.655e-09 | 78/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `MATCHED` | 22.31 ms | 969.23 ms | 4.049e-09 | 1.814e-11 | 74/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-sil3-fft` | `UNMATCHED` | — | 1.080 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 192.73 ms | 76.0 us | 4.228e-09 | 3.564e-09 | 473/1 | 1895/3314/0/1419 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 74.70 ms | 73.4 us | 8.510e-10 | 3.048e-10 | 112/0 | 675/1235/0/560 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 187.18 ms | 25.7 us | 8.510e-10 | 3.048e-10 | 112/0 | 675/1235/9/560 | 29 calls / 7778600 B (solve) |
| `fortran-farkode-ark548-fftw` | `MATCHED` | 43.09 ms | 72.0 us | 3.891e-09 | 2.945e-10 | 45/0 | 374/689/0/315 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 138.19 ms | 32.4 us | 3.906e-09 | 2.943e-10 | 45/0 | 374/689/10/315 | 29 calls / 7778600 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 15448324 calls / 123660288 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.6 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `MATCHED` | 902.25 ms | 3.89 ms | 6.559e-09 | 2.475e-09 | 5121/0 | 10242/20483/10242/20482 | 1365768 B solve |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 52.26 ms | 6.60 ms | 8.205e-09 | 2.465e-09 | 160/0 | 640/1281/640/1280 | 977976 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 1.642 s | 197.34 ms | 8.205e-09 | 2.465e-09 | 160/0 | 640/1281/640/1280 | 1505736 B solve |
| `julia-kencarp3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-fft` | `MATCHED` | 19.69 ms | 2.94 ms | 7.817e-09 | 4.748e-09 | 57/0 | 285/308/305/362 | 192 B/step; 1100096 B solve |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 82.24 ms | 0.0 us | 1.246e-09 | 1.246e-09 | 661/0 | 2644/661/661/1983 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 102.93 ms | 0.0 us | 1.264e-09 | 3.810e-10 | 640/0 | 3200/640/349/2560 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 101.98 ms | 0.0 us | 2.505e-09 | 7.553e-10 | 640/0 | 3200/640/349/2560 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 23.63 ms | 0.0 us | 8.205e-09 | 2.465e-09 | 160/0 | 800/160/37/640 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 53.78 ms | 0.0 us | 1.909e-09 | 5.818e-10 | 1280/0 | 1292/1282/541/1288 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 159.68 ms | — | 5.197e-09 | 5.197e-09 | —/— | None/None/24/None | 1009437 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 163.56 ms | — | 2.804e-09 | 2.512e-11 | —/— | None/None/14/None | 1175554 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 18.99 ms | 0.0 us | 3.131e-09 | 1.751e-09 | 70/0 | 420/70/70/350 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 32.01 ms | 0.0 us | 3.131e-09 | 1.751e-09 | 70/0 | 420/70/70/420 | 0 allocs (hot-loop) |

### `ADV-3` (`n=2304`, `tf=0.4`) — Target `<= 1e-09`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark324_fftw` | `MATCHED` | 462.04 ms | 79.6 us | 2.533e-10 | 2.533e-10 | 1016/1 | 4067/7115/0/3048 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_fftw` | `MATCHED` | 84.08 ms | 77.4 us | 8.510e-10 | 1.062e-10 | 112/0 | 675/1235/0/560 | 0 calls / 0 B (solve) |
| `c-sundials_ark436_klu` | `MATCHED` | 190.75 ms | 28.5 us | 8.510e-10 | 1.062e-10 | 112/0 | 675/1235/8/560 | 29 calls / 7778600 B (solve) |
| `c-sundials_ark437_fftw` | `UNMATCHED` | — | 77.3 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `c-sundials_ark548_fftw` | `UNMATCHED` | — | 79.2 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `UNMATCHED` | — | 32.8 us | — | — | —/— | None/None/None/None | 29 calls / 7778600 B (solve) |
| `diffrax-kencarp3-fft` | `MATCHED` | 115.38 ms | 1.174 s | 4.914e-10 | 4.914e-10 | 805/3 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp4-fft` | `MATCHED` | 30.00 ms | 955.29 ms | 4.156e-10 | 1.674e-10 | 139/0 | None/None/None/None | 6288 B Py-heap (excl. XLA) |
| `diffrax-kencarp5-fft` | `UNMATCHED` | — | 969.23 ms | — | — | —/— | None/None/None/None | — |
| `diffrax-sil3-fft` | `UNMATCHED` | — | 1.080 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark324-fftw` | `MATCHED` | 415.67 ms | 76.0 us | 3.597e-10 | 3.597e-10 | 1016/1 | 4067/7115/0/3048 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-fftw` | `MATCHED` | 74.75 ms | 73.4 us | 8.510e-10 | 3.048e-10 | 112/0 | 675/1235/0/560 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark436-klu` | `MATCHED` | 185.80 ms | 25.7 us | 8.510e-10 | 3.048e-10 | 112/0 | 675/1235/9/560 | 29 calls / 7778600 B (solve) |
| `fortran-farkode-ark548-fftw` | `UNMATCHED` | — | 72.0 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `UNMATCHED` | — | 32.4 us | — | — | —/— | None/None/None/None | 29 calls / 7778600 B (solve) |
| `fortran-irkc` | `WALL_CAP` | — | 0.0 us | — | — | —/— | None/None/None/None | 15448324 calls / 123660288 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 1.6 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp222-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-fft` | `MATCHED` | 210.72 ms | 6.60 ms | 1.301e-10 | 3.902e-11 | 641/0 | 2564/5125/2564/5124 | 1054936 B solve |
| `julia-imexssp3433-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-fft` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `WALL_CAP` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 205.07 ms | 0.0 us | 1.581e-10 | 4.767e-11 | 1280/0 | 6400/1280/541/5120 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 201.76 ms | 0.0 us | 3.136e-10 | 9.462e-11 | 1280/0 | 6400/1280/541/5120 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 93.34 ms | 0.0 us | 1.301e-10 | 3.901e-11 | 640/0 | 3200/640/349/2560 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 107.09 ms | 0.0 us | 2.390e-10 | 7.268e-11 | 2560/0 | 2572/2562/1462/2568 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `scipy-radau-sparse` | `MATCHED` | 238.62 ms | — | 4.148e-10 | 2.727e-12 | —/— | None/None/16/None | 1194587 B Py-heap (excl. XLA) |
| `vigilode_ros_imex_ark43` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |

### `ADV-4` (`n=512`, `tf=0.3`) — Target `<= 1e-04`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 4.94 ms | 27.1 us | 3.239e-05 | 2.605e-06 | 32/3 | 195/355/17/160 | 29 calls / 736000 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 144.11 ms | 11.9 us | 8.939e-05 | 5.059e-05 | 28/3 | 171/311/0/140 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 4.00 ms | 15.2 us | 9.939e-05 | 2.640e-05 | 18/0 | 158/284/10/126 | 29 calls / 736000 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 250.82 ms | 14.4 us | 3.119e-06 | 1.828e-06 | 36/0 | 302/554/0/252 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `MATCHED` | 15.074 s | 1.810 s | 2.477e-06 | 2.724e-07 | 407/553 | None/None/None/None | 6480 B Py-heap (excl. XLA) |
| `diffrax-kencarp4` | `WALL_CAP` | — | 1.480 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp5` | `WALL_CAP` | — | 1.440 s | — | — | —/— | None/None/None/None | — |
| `diffrax-sil3` | `WALL_CAP` | — | 1.490 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 4.56 ms | 20.4 us | 3.239e-05 | 2.512e-06 | 32/3 | 195/355/18/160 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 143.58 ms | 13.3 us | 8.939e-05 | 4.314e-05 | 28/3 | 171/311/0/140 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 3.72 ms | 18.4 us | 9.939e-05 | 1.227e-05 | 18/0 | 158/284/10/126 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 247.41 ms | 16.2 us | 3.119e-06 | 1.711e-07 | 36/0 | 302/554/0/252 | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 73.73 ms | 1.3 us | 2.946e-05 | 6.121e-06 | 26/4 | None/None/30/180 | 0 calls / 0 B (solve) |
| `fortran-pirock` | `MATCHED` | 2.711 s | 2.8 us | 5.561e-05 | 3.678e-05 | 6625/125 | None/22825/6625/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `MATCHED` | 23.12 ms | 1.68 ms | 3.858e-05 | 6.911e-06 | 320/0 | 640/1281/640/1280 | 277560 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 11.34 ms | 3.32 ms | 1.293e-05 | 8.682e-06 | 80/0 | 320/641/320/640 | 295368 B solve |
| `julia-kencarp3-sparse` | `MATCHED` | 4.78 ms | 1.13 ms | 5.897e-05 | 5.104e-05 | 46/0 | 138/157/154/200 | 0 B/step; 307408 B solve |
| `julia-kencarp4-sparse` | `MATCHED` | 2.86 ms | 1.20 ms | 7.017e-05 | 1.825e-05 | 16/0 | 80/100/97/113 | 0 B/step; 326352 B solve |
| `julia-kencarp47-sparse` | `MATCHED` | 4.82 ms | 1.21 ms | 2.417e-05 | 2.139e-06 | 24/0 | 144/169/166/190 | 0 B/step; 335408 B solve |
| `julia-kencarp5-sparse` | `MATCHED` | 4.01 ms | 1.34 ms | 8.328e-05 | 3.678e-06 | 17/0 | 119/143/140/157 | 0 B/step; 344656 B solve |
| `julia-sbdf2-sparse` | `MATCHED` | 22.82 ms | 872.7 us | 5.475e-05 | 9.428e-06 | 640/0 | 641/1921/640/1280 | 280480 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 11.57 ms | 976.2 us | 4.701e-05 | 6.745e-06 | 320/0 | 321/961/320/640 | 289808 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 11.97 ms | 1.01 ms | 5.043e-05 | 6.910e-06 | 320/0 | 321/961/320/640 | 297152 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 3.05 ms | 0.0 us | 4.396e-05 | 4.396e-05 | 51/0 | 204/51/51/153 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 2.73 ms | 0.0 us | 3.850e-05 | 1.054e-06 | 23/5 | 219/23/28/196 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 4.11 ms | 0.0 us | 1.308e-05 | 3.455e-06 | 80/0 | 400/80/35/320 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 2.01 ms | 0.0 us | 8.389e-05 | 5.517e-05 | 40/0 | 200/40/16/160 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 3.84 ms | 0.0 us | 1.293e-05 | 8.682e-06 | 80/0 | 400/80/35/320 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 18.88 ms | 0.0 us | 5.302e-05 | 8.378e-06 | 640/0 | 646/641/419/644 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 4.71 ms | 0.0 us | 5.688e-05 | 5.692e-06 | 160/0 | 172/162/97/168 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 10.21 ms | — | 6.849e-05 | 2.095e-05 | —/— | None/None/13/None | 224239 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 10.11 ms | — | 8.981e-05 | 4.198e-06 | —/— | None/None/16/None | 256367 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 53.98 ms | 0.0 us | 7.911e-05 | 7.638e-06 | 22/2 | 144/5453/0/120 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 69.62 ms | 0.0 us | 7.918e-05 | 7.634e-06 | 22/2 | 144/6378/0/120 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 2.27 ms | 0.0 us | 7.918e-05 | 7.632e-06 | 22/2 | 144/24/24/120 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 3.16 ms | 0.0 us | 7.918e-05 | 7.632e-06 | 22/2 | 144/24/24/144 | 0 allocs (hot-loop) |

### `ADV-4` (`n=512`, `tf=0.3`) — Target `<= 1e-06`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 9.45 ms | 27.1 us | 6.997e-07 | 1.201e-07 | 63/0 | 381/696/18/315 | 29 calls / 736000 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 316.36 ms | 11.9 us | 5.971e-07 | 1.413e-07 | 63/1 | 381/696/0/315 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `MATCHED` | 10.23 ms | 15.2 us | 2.226e-07 | 4.935e-08 | 48/1 | 398/734/21/336 | 29 calls / 736000 B (solve) |
| `c-sundials_ark548_spgmr` | `MATCHED` | 353.45 ms | 14.4 us | 7.277e-07 | 3.199e-07 | 48/0 | 398/734/0/336 | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `WALL_CAP` | — | 1.810 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp4` | `WALL_CAP` | — | 1.480 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp5` | `WALL_CAP` | — | 1.440 s | — | — | —/— | None/None/None/None | — |
| `diffrax-sil3` | `WALL_CAP` | — | 1.490 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 8.70 ms | 20.4 us | 6.997e-07 | 6.192e-08 | 63/0 | 381/696/19/315 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 315.67 ms | 13.3 us | 5.971e-07 | 1.036e-07 | 63/1 | 381/696/0/315 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `MATCHED` | 9.54 ms | 18.4 us | 2.226e-07 | 2.117e-08 | 48/1 | 398/734/22/336 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark548-spgmr` | `MATCHED` | 352.63 ms | 16.2 us | 7.277e-07 | 2.148e-08 | 48/0 | 398/734/0/336 | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 172.94 ms | 1.3 us | 5.858e-07 | 7.113e-08 | 70/1 | None/None/71/426 | 0 calls / 0 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 2.8 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `MATCHED` | 187.37 ms | 1.68 ms | 6.000e-07 | 1.075e-07 | 2560/0 | 5120/10241/5120/10240 | 277560 B solve |
| `julia-imexssp3433-sparse` | `MATCHED` | 44.99 ms | 3.32 ms | 2.004e-07 | 1.348e-07 | 320/0 | 1280/2561/1280/2560 | 295368 B solve |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `MATCHED` | 8.28 ms | 1.20 ms | 9.944e-07 | 1.719e-07 | 48/1 | 245/290/287/336 | 0 B/step; 326352 B solve |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `MATCHED` | 184.99 ms | 872.7 us | 8.569e-07 | 1.870e-07 | 5120/0 | 5121/15361/5120/10240 | 280480 B solve |
| `julia-sbdf3-sparse` | `MATCHED` | 101.46 ms | 976.2 us | 7.372e-07 | 5.012e-07 | 2560/0 | 2561/7681/2560/5120 | 288816 B solve |
| `julia-sbdf4-sparse` | `MATCHED` | 100.32 ms | 1.01 ms | 7.898e-07 | 5.038e-07 | 2560/0 | 2561/7681/2560/5120 | 297152 B solve |
| `rust_peer_ark324l2sa` | `MATCHED` | 12.93 ms | 0.0 us | 4.729e-07 | 4.729e-07 | 225/0 | 900/225/225/675 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `MATCHED` | 7.42 ms | 0.0 us | 1.248e-07 | 1.425e-09 | 77/1 | 623/77/78/546 | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 17.47 ms | 0.0 us | 2.030e-07 | 5.386e-08 | 320/0 | 1600/320/195/1280 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 17.76 ms | 0.0 us | 1.719e-07 | 1.123e-07 | 320/0 | 1600/320/195/1280 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 16.48 ms | 0.0 us | 2.004e-07 | 1.348e-07 | 320/0 | 1600/320/195/1280 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `MATCHED` | 99.68 ms | 0.0 us | 8.298e-07 | 1.312e-07 | 5120/0 | 5126/5121/1445/5124 | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 19.31 ms | 0.0 us | 8.913e-07 | 8.388e-08 | 640/0 | 652/642/419/648 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 23.99 ms | — | 4.955e-07 | 2.020e-07 | —/— | None/None/26/None | 210783 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 20.97 ms | — | 4.864e-07 | 9.971e-09 | —/— | None/None/20/None | 299469 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `MATCHED` | 70.20 ms | 0.0 us | 7.108e-08 | 1.378e-08 | 104/0 | 624/10429/0/520 | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `MATCHED` | 85.05 ms | 0.0 us | 7.108e-08 | 1.378e-08 | 104/0 | 624/12173/0/520 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `MATCHED` | 7.32 ms | 0.0 us | 2.295e-07 | 4.150e-08 | 80/0 | 480/80/80/400 | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `MATCHED` | 10.36 ms | 0.0 us | 2.295e-07 | 4.150e-08 | 80/0 | 480/80/80/480 | 0 allocs (hot-loop) |

### `ADV-4` (`n=512`, `tf=0.3`) — Target `<= 1e-08`

| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |
| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |
| `c-sundials_ark436_klu` | `MATCHED` | 35.68 ms | 27.1 us | 8.615e-10 | 4.340e-10 | 243/0 | 1461/2676/48/1215 | 29 calls / 736000 B (solve) |
| `c-sundials_ark436_spgmr` | `MATCHED` | 397.42 ms | 11.9 us | 7.813e-10 | 4.315e-10 | 243/0 | 1461/2676/0/1215 | 0 calls / 0 B (solve) |
| `c-sundials_ark548_klu` | `UNMATCHED` | — | 15.2 us | — | — | —/— | None/None/None/None | 29 calls / 736000 B (solve) |
| `c-sundials_ark548_spgmr` | `UNMATCHED` | — | 14.4 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `diffrax-kencarp3` | `WALL_CAP` | — | 1.810 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp4` | `WALL_CAP` | — | 1.480 s | — | — | —/— | None/None/None/None | — |
| `diffrax-kencarp5` | `WALL_CAP` | — | 1.440 s | — | — | —/— | None/None/None/None | — |
| `diffrax-sil3` | `WALL_CAP` | — | 1.490 s | — | — | —/— | None/None/None/None | — |
| `fortran-farkode-ark436-klu` | `MATCHED` | 34.27 ms | 20.4 us | 8.615e-10 | 2.273e-10 | 243/0 | 1461/2676/49/1215 | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark436-spgmr` | `MATCHED` | 411.66 ms | 13.3 us | 7.813e-10 | 2.268e-10 | 243/0 | 1461/2676/0/1215 | 0 calls / 0 B (solve) |
| `fortran-farkode-ark548-klu` | `UNMATCHED` | — | 18.4 us | — | — | —/— | None/None/None/None | 29 calls / 736000 B (solve) |
| `fortran-farkode-ark548-spgmr` | `UNMATCHED` | — | 16.2 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `fortran-hairer-rodas` | `MATCHED` | 550.44 ms | 1.3 us | 3.041e-09 | 7.538e-10 | 211/1 | None/None/212/1272 | 0 calls / 0 B (solve) |
| `fortran-pirock` | `WALL_CAP` | — | 2.8 us | — | — | —/— | None/None/None/None | 0 calls / 0 B (solve) |
| `julia-imexssp222-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-imexssp3433-sparse` | `MATCHED` | 182.87 ms | 3.32 ms | 3.118e-09 | 2.101e-09 | 1280/0 | 5120/10241/5120/10240 | 295368 B solve |
| `julia-kencarp3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp47-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-kencarp5-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf2-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf3-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `julia-sbdf4-sparse` | `UNMATCHED` | — | — | — | — | —/— | None/None/None/None | — |
| `rust_peer_ark324l2sa` | `MATCHED` | 60.88 ms | 0.0 us | 4.811e-09 | 4.811e-09 | 1038/0 | 4152/1038/1038/3114 | 0 allocs (hot-loop) |
| `rust_peer_ark548l2sa` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_ars443` | `MATCHED` | 70.88 ms | 0.0 us | 3.165e-09 | 8.411e-10 | 1280/0 | 6400/1280/760/5120 | 0 allocs (hot-loop) |
| `rust_peer_bpr353` | `MATCHED` | 70.17 ms | 0.0 us | 2.681e-09 | 1.762e-09 | 1280/0 | 6400/1280/760/5120 | 0 allocs (hot-loop) |
| `rust_peer_imex_ssp3_433` | `MATCHED` | 67.48 ms | 0.0 us | 3.118e-09 | 2.101e-09 | 1280/0 | 6400/1280/760/5120 | 0 allocs (hot-loop) |
| `rust_peer_sbdf2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `rust_peer_sbdf3` | `MATCHED` | 101.14 ms | 0.0 us | 1.737e-09 | 1.612e-10 | 5120/0 | 5132/5122/1445/5128 | 0 allocs (hot-loop) |
| `scipy-bdf-sparse` | `MATCHED` | 46.52 ms | — | 8.213e-09 | 4.528e-09 | —/— | None/None/48/None | 224097 B Py-heap (excl. XLA) |
| `scipy-radau-sparse` | `MATCHED` | 37.89 ms | — | 8.777e-09 | 1.621e-10 | —/— | None/None/20/None | 299517 B Py-heap (excl. XLA) |
| `vigilode_mf_krylov_current_w_v2` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_mf_krylov_no_recycling` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |
| `vigilode_ros_imex_ark43_dc` | `UNMATCHED` | — | 0.0 us | — | — | —/— | None/None/None/None | 0 allocs (hot-loop) |

