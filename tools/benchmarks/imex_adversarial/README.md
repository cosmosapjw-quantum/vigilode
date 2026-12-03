# Adversarial Cross-Ecosystem IMEX Benchmark (`tools/benchmarks/imex_adversarial`)

Compares **VigilODE (`ros_imex_ark43` / FRG)** against adversarial external IMEX & stiff ODE comparators across 10 benchmark PDE/ODE models (`IMEX-1..6`, `ADV-1..4`):

- **Rust (VigilODE)**: `imex_adversarial_bench` (`--export-fixtures`, `--run-rust`)
- **C (SUNDIALS ARKODE + FFTW3)**: [`sundials_arkode_bench.c`](sundials_arkode_bench.c) (timing + `LD_PRELOAD` allocation interposition `--alloc-audit`)
- **Fortran (`gfortran -O3 -march=native -fstack-arrays` — 4 Lineages, 10 Arms)**: [`fortran_imex_bench.f90`](fortran_imex_bench.f90), [`fortran_imex_cases.f90`](fortran_imex_cases.f90), [`farkode_linsol_bridge.c`](farkode_linsol_bridge.c), built reproducibly via [`fetch_and_build_fortran_bench.sh`](fetch_and_build_fortran_bench.sh) (third-party Fortran sources verified by SHA256 under `/tmp/imex_adversarial_ext/fortran_deps/`):
  - **SUNDIALS v6.4.1 Fortran 2003 `FARKode`**: `ARK324/436/548` + `fftw3.f03`/Thomas (`19` cells), `ARK436/548` + `FSUNLinSol_KLU` (`31` cells), `ARK436/548` + `FSUNLinSol_SPGMR` (`15` cells)
  - **Netlib `IRKC`** (Shampine–Sommeijer–Verwer 2006): Reversed-split explicit Chebyshev diffusion + implicit cell-local reaction + `IRKC_VAL` dense output on the 6 pure diffusion-reaction cases (`19` cells; non-self-adjoint `ADV-4` excluded)
  - **Abdulle–Vilmart `PIROCK`** (2013): 3-way partitioned diffusion `F_D` + advection `F_A` + cell-local implicit reaction `F_R` across all 10 cases (`31` cells, native `IWORK(3)=0` controller across output intervals)
  - **Hairer & Wanner `RODAS`** (`rodas.f` + `dc_lapack.f` + OpenBLAS/LAPACK): Unsplit Rosenbrock 4(3) with analytical banded (`IMEX-6`) / dense (`IMEX-5, ADV-1, ADV-4`) Jacobian + `DFX` + `CONTRO` (`12` cells)
- **Julia (SciML `OrdinaryDiffEq` + `FFTW` + `SparseArrays`)**: [`julia_sciml_imex_bench.jl`](julia_sciml_imex_bench.jl)
  - Adaptive sparse CSC (`UMFPACK`) & 2D RFFT `Diagonal` spectral: `KenCarp3`, `KenCarp4`, `KenCarp47`, `KenCarp5`
  - Fixed-step sparse & 2D RFFT `Diagonal` spectral (`[20..5120]`): `IMEXSSP222`, `IMEXSSP3433`, `SBDF2`, `SBDF3`, `SBDF4`
- **Python (JAX/Diffrax x64 + SciPy Sparse)**: [`python_diffrax_imex_bench.py`](python_diffrax_imex_bench.py)
  - `@jax.jit` `diffrax.KenCarp3`, `KenCarp4`, `KenCarp5`, `Sil3` on `IMEX-5`, `IMEX-6`, `ADV-1`, `ADV-4`, plus an `IMEX-3` (`n=4096`) dense-Jacobian XLA scaling probe (15 s subprocess timeout cap)
  - `@jax.jit` 2D RFFT `LinearDiagRootFinder` (`KenCarp3/4/5`, `Sil3`) on 2D separable periodic cases (`IMEX-1`, `IMEX-2`, `IMEX-3`, `ADV-2`, `ADV-3`)
  - `scipy.integrate.solve_ivp` (`Radau`, `BDF`) with analytical sparse CSC Jacobians (`L_csc + dN_dy_csc`)

## E4 Offline Freeze Isolation

All external comparators (Fortran deps, Julia `OrdinaryDiffEq` / `FFTW` / `Sundials`, and Python `jax` / `diffrax` / `scipy`) live in isolated external environments under `/tmp/imex_adversarial_ext/`:
- **Fortran deps & binary**: `/tmp/imex_adversarial_ext/fortran_deps` & `/tmp/imex_adversarial_ext/fortran_imex_bench`
- **Julia project**: `/tmp/imex_adversarial_ext/julia_proj`
- **Python venv**: `/tmp/imex_adversarial_ext/py_venv`
- **Fixtures**: `/tmp/imex_adversarial_ext/fixtures`

`Cargo.toml`, `Cargo.lock`, and the offline `.cargo/` vendor graph are **never modified**, preserving `E4` offline build & checksum verification (`tools/test_e4_build_modes.py`, `tools/validate-cargo-vendor.py`).

## Reproduction

Run the full pinned Core-0 sequential campaign via [`run_imex_adversarial_campaign.py`](run_imex_adversarial_campaign.py):

```bash
taskset -c 0 \
  env RAYON_NUM_THREADS=1 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 \
      MKL_NUM_THREADS=1 JULIA_NUM_THREADS=1 \
      XLA_FLAGS="--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1" \
  python3 tools/benchmarks/imex_adversarial/run_imex_adversarial_campaign.py
```

### Individual Commands

1. **Self-verify parity (`L*y0`, `N(0, y0)`, and FFT eigenvalues)**:
   ```bash
   /home/cosmosapjw/.juliaup/bin/julia --project=/tmp/imex_adversarial_ext/julia_proj \
     tools/benchmarks/imex_adversarial/julia_sciml_imex_bench.jl \
     --fixtures /tmp/imex_adversarial_ext/fixtures \
     --out /tmp/imex_adversarial_ext/julia_self_verify.json --self-verify

   XLA_FLAGS="--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1" \
   /tmp/imex_adversarial_ext/py_venv/bin/python \
     tools/benchmarks/imex_adversarial/python_diffrax_imex_bench.py \
     --fixtures /tmp/imex_adversarial_ext/fixtures \
     --out /tmp/imex_adversarial_ext/python_self_verify.json --self-verify
   ```

2. **Full Julia benchmark**:
   ```bash
   taskset -c 0 env JULIA_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 \
     /home/cosmosapjw/.juliaup/bin/julia --project=/tmp/imex_adversarial_ext/julia_proj \
     tools/benchmarks/imex_adversarial/julia_sciml_imex_bench.jl \
     --fixtures /tmp/imex_adversarial_ext/fixtures \
     --out research/imex_adversarial_20261203/julia_results.json
   ```

3. **Full Python Diffrax + SciPy benchmark**:
   ```bash
   taskset -c 0 env OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 \
     XLA_FLAGS="--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1" \
     /tmp/imex_adversarial_ext/py_venv/bin/python \
     tools/benchmarks/imex_adversarial/python_diffrax_imex_bench.py \
     --fixtures /tmp/imex_adversarial_ext/fixtures \
     --out research/imex_adversarial_20261203/python_results.json
   ```

4. **Re-aggregate `SUMMARY.json` and `REPORT.md` from existing result JSONs**:
   ```bash
   python3 tools/benchmarks/imex_adversarial/run_imex_adversarial_campaign.py --aggregate-only
   ```

## Outputs (`research/imex_adversarial_20261203/` & Master Index)

- [`../../../research/IMEX_BENCHMARK_MASTER_SUMMARY_20261203.md`](../../../research/IMEX_BENCHMARK_MASTER_SUMMARY_20261203.md): Consolidated Korean executive benchmark summary covering both the internal IMEX-FRG unified suite (`research/imex_frg_20261202/`) and the full 5-ecosystem adversarial IMEX evaluation (57 arms × 10 cases).
- `ENVIRONMENT_LOCK.json`: Exact toolchain, library, CPU, OpenBLAS, Fortran dependency SHA256, and commit metadata.
- `SUMMARY.json`: Canonical normalized frontier tables (`err_dense_l2 <= target`, `err_endpoint_l2 <= target`), head-to-head median/geomean speedups, deterministic work counters, allocation audits, scaling probes, and failure taxonomy (`timing_authority: "diagnostic_only"`).
- `REPORT.md`: Markdown report rendered deterministically from `SUMMARY.json`.
