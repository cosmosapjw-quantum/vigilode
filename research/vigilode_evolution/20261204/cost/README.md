# Checked periodic diffusion cost lane

This unit adds an opt-in constructor to the existing SeparableImexLinear backend:

    SeparableImexLinear::from_checked_sparse_periodic_diffusion(
        &original_csc, &cells, &rates, SpatialRows::Serial
    )

Cells are ordered with axis0 fastest; rates are already-discretized diffusivity/spacing² in 1/time units. The constructor accepts one, two or three periodic axes, each with at least two cells. It checks the full original CSC operator, including duplicated neighbors on two-cell axes and exact real diagonal balance. A one-ULP coefficient mismatch, nonuniform/extra edge, malformed CSC or unbalanced rounded diagonal is refused. No case-specific selection or silent fallback exists.

The exposed DiffusionGrid uses unit index coordinates. Physical cell measures cannot be reconstructed from rates alone. Retain the caller's physical geometry for observables using spatial integration weights.

## Actual execution evidence

- THEORY_COST.md, SOURCE_MAP.json: R1–R10 derivation, reuse decisions and source identities.
- R7_CHECK.json: 78 independent Fourier/resolvent finite checks and 2,048 exact expansion comparisons with rational arithmetic.
- test_red.json/log: before-change missing public constructor produced the expected compiler red signal.
- test_green001.json/log: nine native contracts passed, including original-CSC residual/LU parity and zero Rust allocation requests in backend apply/prepare/solve after setup.
- test_attempt001.json/log: a concurrent accuracy-lane missing trait import blocked the first attempted test build; this is not a cost red signal.
- build_001.json/log: consumer imports/permissions integration errors preserved; build_002.json/log: corrected native consumers compiled.
- preflight_001: four initial-source native trajectories and a frozen H08 fixture validated; preserved separately and excluded from final-source timings.
- build_003 + BUILD_INPUTS_FINAL.json: final consumers compiled; all 1,248 Rust/Cargo input hashes unchanged.
- preflight_003: four final-source native trajectories passed the strict same-error gate, fixture identity, and seven corruption controls per lifecycle.
- campaign_001: 80/80 native calls valid, all eight audit/plain parity checks passed, 15 paired timed blocks per lifecycle, unchanged source/input identities; preserved Mathbox manifest validated.
- RESULT.json, TRACEABILITY.json, REPORT_KO.md and C9_PARENT_REVIEW.md: typed outcome, all twenty executed stages, full Korean result and independent parent review.
- All raw stdout/stderr remain in gzip files; source snapshots and hashes retain the tested revisions.

## Commands

Run from the worktree root. Every cost native process requires numerical thread variables set to 1.

    cargo test -p vigilode --profile measurement --offline -j 2 \
      --test checked_periodic_imex_contracts -- --test-threads=1

    cargo build -p vigilode --profile measurement --offline -j 2 \
      --example rdi_evo_cost --example rdi_evo_cost_alloc

    OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 RAYON_NUM_THREADS=1 \
      target/measurement/examples/rdi_evo_cost \
      run H08 checked-periodic plain fresh 36,28 32.4,19.6

The last two arguments are explicit operator declarations. The native constructor uses the matrix and these declarations, never the case name.

The finite runner preserves v2 Mathbox manifests and requires a fresh run name:

    python3 research/vigilode_evolution/20261204/cost/launch_cost.py \
      --phase preflight --name preflight_new

    python3 research/vigilode_evolution/20261204/cost/launch_cost.py \
      --phase campaign --name campaign_new --preflight preflight_new

Only start the timing phase when owned builds/tests have stopped. It runs on core2 with one numerical thread, without reserving the SMT sibling. Shared-host load is recorded; outside processes are not altered.

## Meaning of the measurements

H08 is a targeted repair case after its bottleneck was observed. It is not an unseen generalization holdout. The actual sampled error is compared against the unchanged frozen reference, using the strict proxy-based 1e−6 admission rule. Nominal rtol1e−8 is not a global-error guarantee.

Plain binaries use the standard allocator with no callback timer wrappers. Allocator and callback audits execute separately and are excluded from time ratios. Fresh includes caller setup; reuse retains the same mutable backend/workspace and prime output, measures the second solve, and records the first separately. Generic sparse LU remains the baseline.

The spectral backend's legacy direct_factorizations counter means changed-shift preparation, not a sparse LU factorization. Work counters therefore cannot represent all backend arithmetic costs by themselves. The changed-shift formula, actual wall times, callback audits and allocator observations provide complementary evidence.

The native zero-allocation test is scoped to backend hot loops. Requested output and solver initialization can still allocate. Foreign allocations, peak live bytes and RSS remain unmeasured.

## Final result

At measured requested-output error about 3.3747e-8 and strict comparison target 1e-6, paired direct/checked time ratios were 10.924437 (95% CI [10.595959, 11.452567]) for fresh and 12.014061 ([11.885016, 12.162055]) for reuse. Fresh Rust allocation requests fell from 5,841 to 87; reuse from 4,902 to 27. Use RESULT.json and REPORT_KO.md for exact scope, provenance, allocation semantics and limitations. The actual local toolchain was Rust/Cargo 1.94.1; old profile timing from 1.99.0 is not pooled.
