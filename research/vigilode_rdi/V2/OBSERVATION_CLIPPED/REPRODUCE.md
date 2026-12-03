# Reproduce V2 frozen evaluation

Native measured source: `6c6ee63b47c8da3a0dbb8fc492660a8f82d5862f`.
Candidate source: `b3522ac3fc9e72c213e883e52099519c9e662078`.
Native binary SHA256: `ccaf6e9feb278fd35b2161934fde8864176b8e7af116c9b69e4e6f5bda5de183`.
The exact candidate library pins are in SOURCE_PINS.json. The training example changed only by H2 test additions after its frozen source. The independent observation harness is new; no candidate coefficient, tolerance or recycling rule changed.

Build in an isolated checkout with Rust1.94.1 and the existing offline vendor:

```bash
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-v2-20261203
bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor build --frozen --profile measurement -j4 -p vigilode --example rdi_validation
export RDI_VALIDATION_BIN="$CARGO_TARGET_DIR/measurement/examples/rdi_validation"
"$RDI_VALIDATION_BIN" fixture H05
"$RDI_VALIDATION_BIN" solve H03 k1 1e-6
"$RDI_VALIDATION_BIN" singular
```

Each native solve returns actual requested states and native work. References and raw initial/operator fixtures are preserved here; independent construction and80tightenedreference executions are in V1. Exact clocks, represented ICs, finite state and terminal completion are checked by the metric reader. The RDI metric never uses the historical max(norm,1) floor.

Original finite execution commands (the repository files are immutable evidence; do not append new results there):

```bash
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1 python3 research/vigilode_rdi/V2/run.py calibrate --hours 3 --core 0
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 python3 research/vigilode_rdi/V2/external.py
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 python3 research/vigilode_rdi/V2/analyze.py checks
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 python3 research/vigilode_rdi/V2/analyze.py calibration
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1 python3 research/vigilode_rdi/V2/run.py replay --pairs research/vigilode_rdi/V2/PAIRS.json --hours 2 --core 0
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 python3 research/vigilode_rdi/V2/analyze.py timing
```

## Fresh local coding-agent benchmark

Use a new checkout at the final published closure commit and a new output directory below that checkout. The unchanged harness now supports `--output-dir`; reference/plan/source authority stays in the frozen evidence folder. Every phase budget persists an absolute deadline, including resumes; a new output directory gives a genuinely new run instead of skipping the archived calibration. Default total node budget is8hours, native-call120s and8GiB. Do not delete or modify old evidence to trigger fresh runs.

```bash
export RDI_VALIDATION_BIN=/absolute/path/to/authenticated/rdi_validation
export RDI_SUNDIALS_BIN=/absolute/path/to/authenticated/sundials_single
export RDI_REPLAY_DIR="$PWD/research/local_benchmark/rdi_fresh_001"
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1 python3 research/vigilode_rdi/V2/run.py replay --pairs research/vigilode_rdi/V2/PAIRS.json --hours 2 --core 0 --output-dir "$RDI_REPLAY_DIR"
```

The replay consumes all252frozen selected pairs and recomputes each fresh trajectory's error; the original330cells reference these pairs. A different compiled executable requires `--allow-rebuilt-binary`: the source and candidate pins are then authenticated and the new binary identity is recorded separately. No claim of byte-identical replay is made for a rebuilt binary. A literal frozen executable is preferable for the first exact replay. A new calibration is also available with the same `--output-dir`; `analyze.py` supports a separate result directory while reading frozen reference authority. Do not widen the15rtol grid or add new candidates within this DAG.

Use idle host conditions and document core0and its SMT sibling12. Do not kill or move unrelated jobs. If the host remains busy, preserve diagnostic timing authority. Three warmups and15alternating paired blocks always include backend/workspace setup, solve, rejection/rollback and output evaluation; every native call reconstructs its backend. Process startup, input fixture construction and serialization are separately reported. The historical factory constructs all ten fixtures per call; its `input_seconds` is a benchmark implementation cost and is not a minimal production cold-start claim.

## C SUNDIALS comparator

The original pinned historical C source is included unchanged by `sundials_single.c`; the adapter uses current RDI fixture JSON, exact output clock and independent Python errors. Existing installed SUNDIALS6.4.1 andFFTW3.3.10are used, with no installation. Only historical ten model adapters exist. Their cross-backend results remain separate from the native same-backend comparison. The original C per-solve inner wall guard remains3s (process cap120s), and this stricter censoring is explicit.

```bash
gcc -Wall -Wextra -O3 -march=native -DNDEBUG -I/usr/include/suitesparse research/vigilode_rdi/V2/sundials_single.c -o /absolute/output/sundials_single -lsundials_arkode -lsundials_nvecserial -lsundials_sunlinsolklu -lsundials_sunlinsolspgmr -lsundials_sunmatrixsparse -lfftw3 -lm -ldl
```

To summarize a fresh replay, run `python3 research/vigilode_rdi/V2/analyze.py timing --data-dir "$RDI_REPLAY_DIR"`. For a fresh calibration, run both `run.py calibrate --output-dir "$RDI_REPLAY_DIR"` and `external.py --output-dir "$RDI_REPLAY_DIR"`, then `analyze.py calibration --data-dir "$RDI_REPLAY_DIR"`; frozen source/reference authority remains in V2.

No frozen Fortran dependency tree, Julia project manifest or Diffrax virtual environment remained at the original recorded paths. ENVIRONMENT.json records actual checks. They are unavailable in this execution; historical57arm results are contextual evidence, not freshly measured V2 rows. Calibration trajectories are retained as gzip per call with recorded raw checksums. Paired timing uses the exact calibration trajectory when its hash matches; changed trajectories after the observation repair are retained in separate raw files. Before that repair,57CFFTWrepeat rows across7parameter pairs retained inline full/endpoint error values but no vectors; those specific arrays cannot be independently reconstructed. Seven fresh full-raw observations provide separate repeatability witnesses and never replace the missing arrays. Original paired timing rows remain intact; one interrupted two-call block has an explicit allowlisted replacement in TIMING_REPLACEMENT.jsonl. All remaining15block selections and candidate/source settings stay unchanged.
