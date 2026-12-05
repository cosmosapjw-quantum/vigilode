# 0.3.0-exp.2 candidate usage contract

Start with RELEASE_SSOT.md and research/vigilode_release/20261205/REPORT_KO.md.
This source candidate exposes research paths through explicit APIs. Existing
production defaults retain their earlier qualification limits.

## Reproduce a packaged native consumer

Use Rust 1.94.1 and Cargo 1.94.1. After verifying the archive against its external
receipt, run from the extracted workspace:

```bash
cargo metadata --locked --offline --format-version 1 --no-deps
cargo test --locked --offline -p vigilode --test release_prep_native_contracts -- --test-threads=1
OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 RAYON_NUM_THREADS=1 \
  cargo run --locked --offline --profile measurement -p vigilode --example rdi_evo_wave06 -- run IMEX-5 w6-ss03-cc02 plain fresh 3e-6
```

Offline operation requires the locked dependency artifacts already present in
the local Cargo cache. The candidate does not vendor them. Standard Cargo
dependency resolution can populate that cache in an authorized network
environment.

The example uses a real native public consumer and emits requested states,
completion status and work metadata. Its output is an execution record; a
performance comparison requires the paired harness and independent reference.

## Choose by the declared problem

| Path | Required contract | Current evidence limit |
|---|---|---|
| W6-C1 | Checked periodic fixed linear operator in 1D/2D/3D; nonlinear RHS; no derivative permission | Scoped geometry, full-cost overhead remains case dependent |
| W6-C2 | Fixed L shifted solve plus nonlinear JVP; explicit request of dense samples | No general fifth-order or certified interior-error claim |
| W6-C3 | Full JVP; explicit resolvent assumptions where bounds are interpreted | B_dual is a frozen-model diagnostic for general nonlinear/time-dependent problems |
| Protected RODAS5P / DOPRI / Auto | Existing Problem/Options/derivative contracts | Unchanged default routing and prior scope |

Fixed-L APIs reject a backend that declares time dependence. Supply the exact
requested endpoint values and sorted representable interior times (duplicates are allowed).
Strict maximum-step policy may be impossible at a large epoch if its cap is
below one representable clock step; an explicit failure is the correct result.
Do not reinterpret partial output as a completed solution.

At a large absolute epoch, binary64 time resolution can limit nonautonomous
accuracy even when clock and panic contracts are satisfied. The recorded
cofactor example at t0=1e12 has a time ULP of about 1.22e-4 and did not improve
under the smaller tested maximum step. For time-sensitive models, formulate
the callback using a suitable relative epoch and verify the achieved error;
rtol is not a global error certificate. See the recorded epoch observations.

Workspace reuse does not transfer ownership of a backend's factorization.
Every supplied backend remains responsible for its own preparation/cache.

## Provenance and rollback

Use tools/vigilode_release/paired_benchmark.py for new raw-pair runs in a pinned
Git checkout. The source archive has no .git directory; its offline verify
subcommand can replay an included run without Git or a native binary.
Do not import the historical W6 summary-only ledger as raw timing evidence.
Use tools/vigilode_release/source_archive.py to verify source-archive payloads.
A valid payload hash alone is not an execution or scientific qualification.

Rollback is to the preserved f02d91fdcac409914fcef4bf66651e83559d8b45 research
checkpoint or an earlier explicitly supported version, retaining all experiment
evidence. There is no data migration or production-default activation.
