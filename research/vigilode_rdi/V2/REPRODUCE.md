# Reproduce the corrected V2 frozen evaluation

Candidate source: `b3522ac3fc9e72c213e883e52099519c9e662078`.
Corrected native observation source: `00366d6a1e9f4ede2567b2ea27e5a1390f10dbc3`.
Corrected native binary SHA256: `deedef50a7f7f74d275e126cfc43646185a4ccd03f4395d2c8e7ecee5853139a`.
Corrected driver SHA256: `347364343ebc392ddba193c3d475ae2978774c8fecbae7c815d27cb696c635c2`.
Exact candidate library pins are in SOURCE_PINS.json. The terminal H2 training example changed by tests after its frozen source; this exception is explicit. No candidate coefficient, tolerance, recycling rule, corpus case or grid changed.

## Native build and observation contract

Build in an isolated checkout with Rust1.94.1 and the existing offline vendor. Set an explicit target directory and executable path in the new checkout; do not accidentally invoke an older absolute binary.

```bash
export CARGO_TARGET_DIR="$PWD/target-rdi-local"
bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor build --frozen --profile measurement -j4 -p vigilode --example rdi_validation
export RDI_VALIDATION_BIN="$CARGO_TARGET_DIR/measurement/examples/rdi_validation"
"$RDI_VALIDATION_BIN" fixture H05
"$RDI_VALIDATION_BIN" solve H01 k1 1e-4
"$RDI_VALIDATION_BIN" singular
```

Adaptive K1/reset/ARK43 integrate with native `integrate_dense_observed` and output schedule `[0,T]`, then evaluate the native cubic continuous extension at the frozen12-point requested clock. Every success records native endpoint schedule/time, dense segment count and the number of interior requested times coinciding with an internal boundary. H01 k1 at rtol1e-4 has8segments and0interior boundary hits in the authenticated smoke witness, whereas the superseded endpoint-clipped experiment clipped10interior outputs. A shape-only test is insufficient to certify these semantics. Fixed-step diagnostics use the unchanged native dense collector.

Every native solve returns actual states and work. Metric readers require exact initial values, requested times, finite full states and completed terminal time. They use max(norm(reference),1e-30), never the older historical max(norm,1). V1 records independent model/operator parity and80tightened reference executions; V2 carries their authenticated reference arrays without creating a new reference authority.

## Published finite evidence

The corrected canonical calibration contains2320native schedule rows:900newly measured K1/reset/ARK43 rows plus1420source-identical unaffected control rows retained with explicit provenance. The external schedule has900entries,450of which invoke historical C models. Strict selection produces308matched target/comparator cells from600possible cells, represented by282distinct parameter pairs. The final timing ledger uses freshly executed pairs,3warmup blocks and15alternating timed blocks, totaling10152calls if the declared budget permits all of them. Numerical outcomes and completion counts must be read from the final receipts, not assumed from this schedule.

The earlier flawed observer experiment is preserved in OBSERVATION_CLIPPED. Its original source, old executable (`ccaf6e9feb278fd35b2161934fde8864176b8e7af116c9b69e4e6f5bda5de183`), indices and7804unfinished timing rows remain auditable. Original raw files retain their original paths and bytes; corrected raw names begin `dense-cal-` or `dense-timing-`. The old campaign is excluded from final frozen-candidate scientific/economy claims. Its57pre-repair FFTW rows had inline errors but no retained vectors; their specific arrays cannot be reconstructed. Proposed replacement/witness jobs for that now-superseded campaign were cancelled unexecuted. They are never described as measurements.

## Fresh local coding-agent benchmark

Use the final published closure commit, a separate checkout/branch and a new output directory below that checkout. Existing V2 evidence must remain immutable. `--output-dir` directs new measurements while frozen source/reference/plan authority stays in V2; it avoids skipping cached calibration rows. Absolute phase and8hnode deadlines persist across resumes. Single-call caps are120s and8GiB; native inner guard105s, external C inner guard3s.

First replay the exact frozen parameter pairs with the authenticated executable or a source-identical rebuilt executable. Set both executable paths explicitly:

```bash
export RDI_VALIDATION_BIN="$CARGO_TARGET_DIR/measurement/examples/rdi_validation"
export RDI_SUNDIALS_BIN="$CARGO_TARGET_DIR/sundials_single"
export RDI_REPLAY_DIR="$PWD/research/local_benchmark/rdi_fresh_001"
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1 python3 research/vigilode_rdi/V2/run.py replay --pairs research/vigilode_rdi/V2/PAIRS.json --hours 2 --core 0 --output-dir "$RDI_REPLAY_DIR" --allow-rebuilt-binary
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 python3 research/vigilode_rdi/V2/analyze.py timing --data-dir "$RDI_REPLAY_DIR"
```

`--allow-rebuilt-binary` verifies candidate and harness source pins and records the new executable identity; it does not falsely assert old binary byte identity. Omit this flag when replaying literal stored corrected executable bytes. Fresh full error is checked on every call. Hash-identical trajectories are reconstructible from the selected calibration raw; changed trajectories are retained as separate gzip raw records before arrays leave the index. Failed or nonstrict repeated rows remain in coverage.

A fresh complete finite calibration is optional follow-on work, using the same frozen grids and a fresh directory:

```bash
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1 python3 research/vigilode_rdi/V2/run.py calibrate --hours 3 --core 0 --output-dir "$RDI_REPLAY_DIR"
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 python3 research/vigilode_rdi/V2/external.py --hours 1 --core 0 --output-dir "$RDI_REPLAY_DIR"
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 python3 research/vigilode_rdi/V2/analyze.py calibration --data-dir "$RDI_REPLAY_DIR"
```

Do not widen the15rtol ladder or alter the candidate within this closed DAG. Do not mix a freshly selected pair set with timing from a different pair set: use a separate timing output directory or explicit fresh ledger for that second campaign. The exact frozen-pair replay above tests repeatability; a new calibration tests fresh availability/selection. Both are useful but have distinct provenance.

Use idle-host conditions and document core0and its SMT sibling12. Do not kill, migrate or modify unrelated jobs. If isolation is unavailable, retain diagnostic timing authority. Backend/workspace setup, accepted/rejected work, probes, rollback and output evaluation remain charged every call. Whole process wall/CPU, model construction, pre-serialization complete time and native VmHWM are separate fields. The historical factory builds all ten fixtures per call; its input_seconds are harness overhead, not a minimal production cold-start claim.

## C SUNDIALS comparator and unavailable peers

The original historical C source is included unchanged by sundials_single.c. The adapter validates F/G at a noninitial fixture probe, uses exact current initial data and the RDI clock, and returns vectors for independent Python errors. Installed SUNDIALS6.4.1 andFFTW3.3.10 were authenticated without installation. C source/binary pins are in EXTERNAL_SOURCE_PINS.json; original binary SHA256 is `02299c384ac74b2154bf215f54338a77a28a7719173af32ca3a57341540ea5be`.

```bash
gcc -Wall -Wextra -O3 -march=native -DNDEBUG -I/usr/include/suitesparse research/vigilode_rdi/V2/sundials_single.c -o "$CARGO_TARGET_DIR/sundials_single" -lsundials_arkode -lsundials_nvecserial -lsundials_sunlinsolklu -lsundials_sunlinsolspgmr -lsundials_sunmatrixsparse -lfftw3 -lm -ldl
```

Only the ten historical models have C adapters; new-corpus C entries are NOT_RUN_ADAPTER. External censoring uses the preserved3sinner guard and stays separate from native fair-cap results. Fortran dependency/binary, Julia project manifest and Diffrax virtual environment were absent at the recorded original paths. ENVIRONMENT.json preserves those checks. A Julia launcher or Fortran compiler alone is insufficient evidence of a usable pinned peer. If the local environment lacks an authenticated external dependency, record it as unavailable and preserve those selected-pair coverage gaps; do not install dependencies or silently replace arms.
