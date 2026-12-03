# V1 reproduction

The complete scientific inputs, 80 reference solver records/arrays, 49 native fixed-step trajectories and all300corrected frozen-candidate adaptive observations are retained in this node. The old300endpoint-clipped adaptive observations and their superseded claims are separately retained under OBSERVATION_CLIPPED. Only dense-cal-* observations support current adaptive conclusions. Adaptive observations are the same raw native batch used by V2; V1 independently implements and checks equations, references, the metric and output completeness. This is an independent scientific evaluation, not a second independent native batch. V1 consumes only H2's declared port; all required V2-generated driver bytes and candidate observations are copied here with hashes.

## Identity

- H2 terminal: `f00eba07920eceff652c880aeaafa5b3d0ba4fdf`.
- Frozen candidate source: `b3522ac3fc9e72c213e883e52099519c9e662078`; seven original pins in `SOURCE_PINS.json` checked at that source. Six runtime/library files are unchanged; H2 terminal adds tests to the old training example only.
- Shared observation-driver source: `00366d6a1e9f4ede2567b2ea27e5a1390f10dbc3`. The exact same `crates/vigilode/examples/rdi_validation.rs` is included in the V1 commit, SHA-256 `347364343ebc392ddba193c3d475ae2978774c8fecbae7c815d27cb696c635c2`.
- Corrected adaptive executable SHA-256 `deedef50a7f7f74d275e126cfc43646185a4ccd03f4395d2c8e7ecee5853139a`.
- Actual source and solver configurations are fixed. Reference package versions are recorded in `REFERENCES.json`; Python3.12.3, NumPy2.4.2, SciPy1.17.0.

## Build and native replay

Create an isolated checkout of this node's exact terminal commit. Use Rust1.94.1 and the preexisting offline vendor tree; do not install dependencies or change Cargo.lock. In that checkout:

```bash
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-v1-replay
bash tools/cargo-offline.sh --vendor-dir /home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor build --frozen --profile measurement -j4 -p vigilode --example rdi_validation
export RDI_NATIVE_BIN="$CARGO_TARGET_DIR/measurement/examples/rdi_validation"
taskset -c 0 prlimit --as=8589934592:8589934592 timeout 120s "$RDI_NATIVE_BIN" fixture H03
taskset -c 0 prlimit --as=8589934592:8589934592 timeout 120s "$RDI_NATIVE_BIN" solve H03 k1 1e-7 0
taskset -c 0 prlimit --as=8589934592:8589934592 timeout 120s "$RDI_NATIVE_BIN" solve H05HL k1 1e-9 512
"$RDI_NATIVE_BIN" singular
```

For adaptive calls the final argument is zero. For fixed calls it is the requested uniform step count; fixed native integration internally uses attempt rtol=atol=1e-12, so the CLI rtol is not its linear-solve policy. Every model uses the 12 exact RDI fractions. Native final time is supported by native success and actual terminal output, with the actual observed clock checked when exposed; RODAS additionally checks its internal terminal time. Compare states/work/status, not timing or process RSS, for deterministic replay.

## Scientific replay

Preserve the tracked evidence and run a new isolated branch/checkpoint for fresh measurements. The existing `run` and `fixed` orchestrators reuse already stored records; this behavior supports interrupted runs and does not mean they rerun existing evidence. To execute a fresh reference call directly, after saving the tracked evidence elsewhere in the new run directory:

```bash
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 taskset -c 2 prlimit --as=8589934592:8589934592 timeout 300s python3 research/vigilode_rdi/V1/references.py worker H03 Radau 3e-14
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 taskset -c 2 prlimit --as=8589934592:8589934592 timeout 300s python3 research/vigilode_rdi/V1/references.py worker H03 BDF 3e-14
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 python3 research/vigilode_rdi/V1/references.py assemble
PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 python3 research/vigilode_rdi/V1/checks.py H01,H02,H03,H04,H05,H06,H07,H08,H09,H10,IMEX-1,IMEX-2,IMEX-3,IMEX-4,IMEX-5,IMEX-6,ADV-1,ADV-2,ADV-3,ADV-4
```

The direct worker deliberately writes the named reference record in that isolated checkout. Repeat the finite preregistered case/method/tolerance Cartesian product only when a full fresh reproduction is desired. Do not overwrite the original branch's archived raw evidence. Equation checks consume the included native fixtures, whereas fresh fixture export is available via `run_science.py fixtures --binary <path>`.

All supported native solves, unsupported rows, attempt-cap incompletes, floor flags and target denominators are retained. The empirical reference proxy is not a rigorous enclosure. The scientific conclusion is scoped to the represented semidiscrete systems and fixed output clock, with separate classical, finite-stiff and fixed-hL diagnostics. No continuum, positivity, general stiff-order, novelty, economy, release or original G0 claim is created by reproducing these files.

## Observer repair provenance

Current adaptive source00366d6a uses integrate_dense_observed([0,T]) followed by evaluate_into at12times, as frozen by H2. Fixed49, fixtures, model parity and singular probe were executed using the earlier binaryccaf6e9feb278fd35b2161934fde8864176b8e7af116c9b69e4e6f5bda5de183; those unchanged driver paths remain valid and are not relabeled as executions of the new binary. Their exact record-level hashes and commands are retained. Reproduction with the current driver has unchanged fixed/fixture/singular semantics. OBSERVER_REPAIR.json identifies the implementation failure and all reused versus recomputed dependencies.
