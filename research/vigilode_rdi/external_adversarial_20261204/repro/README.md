# External adapter reproduction and preservation

This directory closes the missing-source and transient-input dependencies of the 2026-12-04 adapter repair. Historical `results/`, `SUMMARY.json`, and `REPORT_KO.md` remain the original campaign evidence. The repair's receipts belong under `../repair_001/`; they do not replace the old campaign or establish a new performance ranking.

## Preserved inputs

- `vendor/fortran/`: exact IRKC, PIROCK, RODAS, and dc_lapack source bytes; PIROCK upstream ZIP, source/license/metadata; the exact Ubuntu SUNDIALS Fortran module package. `UPSTREAM_SOURCES.json` records the historical fetch locations and content hashes. Build uses the preserved bytes rather than network fetches.
- `fixtures.tar.gz`, `FIXTURE_FILES.json`: deterministic archive and SHA-256/size manifest for all 242 exported files across 20 cases. The reference is the existing V2 reference, not a new reference computation. Both portable exporter invocation styles reproduce every byte; see `PORTABLE_EXPORT_VERIFICATION.json`.
- `julia/Project.toml` and `julia/Manifest.toml`: exact original Julia 1.12.7 environment definition. Julia package/artifact caches are not vendored.
- `python/requirements.lock` and `python/ENVIRONMENT.json`: every installed distribution's exact version, Python/runtime identity, direct URL and available license metadata. The captured runtime was Python 3.13.7. Package wheels/caches and the virtual environment are not vendored; a fresh install still requires compatible package distribution sources.
- `historical_sources/`: original bridge, malloc interposer, and upstream fetch/build script, retained as provenance. The repaired build consumes the current `harnesses/rdi_fortran_bridge.c` and `harnesses/malloc_counter_preload.c`, not these historical copies.
- `PRESERVED_INPUTS.json`: original binary hashes, shared-library hashes, compiler reports, source/result identity, and copied historical environment lock. The Rust executable hash is `deedef50a7f7f74d275e126cfc43646185a4ccd03f4395d2c8e7ecee5853139a`.

PIROCK's MIT license is retained. SUNDIALS copyright is inside the preserved Debian package and extracted into each clean build. IRKC and RODAS/dc_lapack retain their complete original source headers and notices; no separate license file for them existed in the captured input directory. No new license grant is inferred from public availability.

## Clean C/Fortran build and bounded callback verification

From any directory, invoke the script with a new, nonexistent output directory:

```bash
python3 -B /path/to/repo/research/vigilode_rdi/external_adversarial_20261204/repro/build_clean.py \
  --build-dir /path/to/new-build-001
```

The build requires Python 3.12 or newer, GCC/GFortran, `dpkg-deb`, and compatible installed SUNDIALS 6.4.1, SuiteSparse/KLU, FFTW3, BLAS, and LAPACK development/runtime libraries. It records actual package and compiler versions, CPU information, exact compile/link argument vectors, header/source hashes, output hashes, `ldd` dependencies and their hashes. The archived `.mod` package is specific to the captured Ubuntu x86_64/gfortran ABI; this is an explicitly recorded system dependency, not a promise that the module files work with every Fortran compiler.

The script refuses an existing build directory, snapshots all consumed adapter/vendor sources, unpacks fresh Fortran modules and fixtures, compiles every C/Fortran object and the allocation interposer, and links new executables. It never consumes the old `/tmp/rdi_external_adversarial_20261204` binaries or objects. It runs only the two 20-case callback/fixture self-verifications, with all documented numerical thread environment settings fixed to one. It does not run a solver campaign.

`BUILD_RECEIPT.json` is written in the new build directory even on failure. Successful status means clean build plus callback verification only. The original source/input hashes before and after must match; concurrent source edits produce failure and require a fresh build. A source snapshot preserves exactly what was compiled. A later adapter edit invalidates the prior build as evidence for those new bytes.

System libraries and the compiler are versioned and hashed external dependencies. This is a locally verified source/build closure on the recorded host, not a fully hermetic operating-system image or cross-host bitwise reproducibility claim. `-march=native` is explicit in recorded commands and makes CPU identity relevant.

To export fresh fixtures using the current repository:

```bash
python3 -B /path/to/repo/research/vigilode_rdi/external_adversarial_20261204/harnesses/export_rdi_fixtures.py \
  --repo /path/to/repo --output /path/to/new-fixtures
```

The legacy positional output argument remains supported. Without `--repo`, the exporter derives the checkout root from its own path. The default output is the repair directory, never historical results.

For Python, use a compatible fresh environment and install `python/requirements.lock`; for Julia, select the preserved `julia/` project and instantiate that manifest with Julia 1.12.7. Those network/package installation steps are not performed by `build_clean.py` and are not claimed to be verified by the C/Fortran closure receipt.

## Solver source identity is distinct from result identity

The original measured native solver source is `71f474088370cec3e75c4262ae48e2b3e6dab5c8`; internal results were committed at `64135d786f96406a107c922f3079b7634cf81bed`, and the original external results at `c155d0fc5aaeea626d5c45c3f26a28a0671c954b`. These are different provenance roles. New repair code and evidence form a further commit; an adapter repair does not retroactively change the measured native solver.

The original `Z1/local_smoke.py` and `prepare_local_bench.py` reject a mismatch between actual checkout HEAD and the requested source. Preserve that guard. The old copied launch command points at a worktree whose HEAD advanced when results were committed, so reusing that command at the advanced checkout is expected to fail.

For exact original-source reproduction, create a fresh detached checkout at the measured source and a separate fresh output path:

```bash
git -C /path/to/repo worktree add --detach /path/to/new-native-source \
  71f474088370cec3e75c4262ae48e2b3e6dab5c8
```

Then follow that source's Z1 preparation/build/smoke contract from the new checkout, using its exact source argument and a fresh result directory. Do not reset or reuse an evidence-bearing result checkout, weaken the identity guard, or rewrite previous receipts. If instead benchmarking a newer native source, declare that new source explicitly and generate a new source/build identity before comparison.

## Recorded repair verification

The final clean build (`clean-build-004`) completed successfully on the captured host with CPU affinity `[0]`: both newly compiled adapters passed all 20 callback/fixture cases, all 242 extracted fixture file hashes matched, and all 124 consumed inputs were unchanged during the build and match the final source. The canonical compile/link/dependency receipt is `../repair_001/PRESERVATION_BUILD_RECEIPT.json`; `PRESERVATION_VALIDATION.json` is the canonical preservation result. This is build and callback evidence, not a new performance campaign.

Historical builds are retained with their exact receipts. Build001 was superseded by additional per-repeat validation schema fields; build002 by the IRKC allocation scope correction; build003 by terminal whitespace cleanup in the two Fortran source files. The build003 receipt, validation and preservation manifest are retained as `PRESERVATION_BUILD_003_RECEIPT.json`, `PRESERVATION_VALIDATION_003.json` and `PRESERVATION_MANIFEST_003.json`.

The final cleanup changes source byte identity, so a fresh build004 was required regardless of whether the resulting binary bytes changed. `PRESERVATION_BUILD_004_COMPARISON.json` records every changed compilation input, terminal-whitespace-stripped equality, and exact 003/004 SHA-256 and byte comparisons for C, Fortran and the allocation interposer. Z1 exact-source guards remain unchanged.
