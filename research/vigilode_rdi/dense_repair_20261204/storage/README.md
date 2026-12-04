# Requested-only IMEX dense storage repair

Base: `a5851be45950459db82a86d5e3c225573a2e3aed`. This is an opt-in storage/observation change. The existing full-retention API, solver coefficients, accepted-step controller, linear backend policy, defaults, frozen references, and earlier benchmark results are unchanged.

## Implemented contract

`ImexRosenbrockWorkspace::integrate_sampled_dense_observed(problem, linear, t_span, y0, adaptive, output, config)` returns `(ImexRosenbrockResult, ImexDenseSamplingStats)`.

The new path runs the same adaptive loop with an endpoint-only clock. It samples each requested interior time from the accepted interval containing it; requests do not clip steps, change error control, or trigger additional model/linear calls. It forms the same d1/d2/d3 coefficients and uses the same Horner evaluation as `ImexDenseSegments::evaluate_into`, including direct copies at represented step endpoints. The stage-by-stage `eval_dense_into` uses a different summation order and is deliberately not substituted for the full-store formula.

Requested state rows are allocated once. An interval prepares all its due rows before advancing the published prefix; rejected attempts never call the sampler. Only intervals with an interior request form coefficients. A successful solve returns the requested grid; an unsuccessful normal result (for example an attempt limit or a fatal callback) returns the initial row plus its completed requested prefix. An interpolation `CoreResult::Err` returns no result or prefix; interval atomicity prevents publishing a partially prepared interval. No accepted-step segments are retained, and arbitrary post-solve queries are not supported by the new API. `integrate_dense_observed` continues to provide that full-history contract.

Let n be dimension, q the requested sample count, and m the accepted step count. The initialized full IMEX payload contains `(4*m*n + n + m + 1)` f64 values: boundary states, three coefficient vectors per interval, and boundary clocks. The new output payload contains `q*(n+1)` f64 values, with three n-element temporary coefficient buffers. The solver workspace and the small endpoint collector are common/additional implementation storage excluded from these payload formulas. The implementation has O(q*n) requested output plus O(n) coefficient scratch, independent of m.

Both stats types derive `Serialize`:

- `ImexDenseSegments::storage_stats()` reports segment count, dimension, initialized/capacity payload bytes, and time/state/coefficient capacities (capacities are counts of f64 values).
- `ImexDenseSamplingStats` reports requested/emitted samples, accepted intervals, coefficient builds, retained segments (zero), retained payload bytes, observation capacity bytes, row metadata capacity bytes, temporary coefficient scratch capacity bytes, and maximum rows prepared by an accepted interval.

Payload/capacity measurements are allocation-buffer accounting, not RSS. They exclude allocator headers, solver workspace, and the endpoint collector. Sampling observation capacity is measured before truncating unfilled rows in an incomplete solve; scratch is freed before return. Output-row metadata is reported separately.

## Executed checks

The measurement-profile offline integration suite passed **7/7** with two Cargo jobs, one numerical/test thread, a 120-second command deadline, and an 8 GiB address-space limit. The separate late-failure atomicity unit test passed **1/1**. The existing `dense_output_v2_contracts` suite passed **15/15**, and `dopri5_dense_contracts` passed **11/11**; the two-file regression command took 2.18 seconds, with all 233 recorded source inputs unchanged. Its receipt and raw log are in `existing_dense_contracts/`. See `after/RUN.json`, `after/run.log`, `after/ATOMICITY_RUN.json`, and `after/atomicity.log`.

1. Sparse direct, reset Krylov, and transported Krylov each used 86 accepted steps and one rejected step. Requested state bits, every recorded prepare(t, shift) pair across all attempts, and all WorkCounters matched the unchanged full-store path.
2. Adding requested times left the attempted clock/shift trace, work, and common requested values unchanged.
3. Requesting every accepted boundary copied states exactly and performed zero coefficient builds.
4. A three-attempt incomplete solve stopped at accepted time 0.03 and published only `[0, 0.0031, 0.007, 0.017]`; later requests and the final time were not fabricated.
5. A zero-duration solve returned its initial time/state without an attempted step or coefficient build.
6. A prepared interval with a valid earlier interior row and a failing later final row published neither row.
7. Increasing accepted steps while keeping n and q fixed separated full-history memory from requested-only memory and allocation counts, as below.

| n=8, q=12 | m=64 | m=512 |
|---|---:|---:|
| Full initialized payload, B | 16,968 | 135,240 |
| Full payload capacity, B | 17,184 | 137,472 |
| Sampled retained output payload, B | 864 | 864 |
| Sampled coefficient scratch, B | 192 | 192 |
| Sampled row metadata capacity, B | 288 | 288 |
| Full API allocation/reallocation calls | 39 | 54 |
| Sampled API allocation/reallocation calls | 42 | 42 |
| Sampled coefficient builds | 9 | 10 |

The sampled API has an upfront allocation cost, so it does not promise fewer allocation calls for every short solve: at 64 steps, 42 exceeds the full path's 39. The observed benefit is independence from accepted-step count, elimination of full-history retention, and coefficient construction only where requested. Full-store Vec growth reallocates geometrically; its allocation call count is not one allocation per accepted step. These tests establish no wall-time speedup or accuracy improvement.

## Before/after identity

`SOURCE_BEFORE.json` records the unchanged base IMEX implementation SHA-256 `744815413592f05a21437510584bd8463d0a477444e5026cb1cce6dc2c792c89`. The full-retention baseline was executed before changing that implementation, then rerun after the opt-in API was added. `before/full_retention.json` and `after/full_retention.json` are byte-identical, SHA-256 `3f6b095cc08ef5937e42a696daa98f090137f3fba59895a01154d0c9a8d544cf`. Their raw data include requested state bits, accepted clock bits, all prepare time/shift bits, and work counters for all three backends. `BASELINE_IDENTITY.json` records the direct byte comparison.

The first baseline invocation rejected the test's invalid initial-step/max-step configuration before solving. Its log/receipt remain under `before/RUN_FAILED_INITIAL_STEP.json` and `before/run_failed_initial_step.log`. The corrected baseline used `initial_step=min(0.1,max_step)` and passed. This setup failure is not classified as a solver failure.

`after/SOURCE_INPUTS.json` records the files used for the executed tests. `SOURCE_AFTER.json` confirms those inputs were unchanged afterward and the owned-file whitespace diff check passed.

## Native-path diagnosis retained in scope

- **IMEX:** the historical adaptive research consumer retained a boundary state and three n-vectors for every accepted interval, then queried only 12 times. The new API fixes that consumer/storage mismatch without changing its continuous extension. The mathematical interpolation error is unchanged.
- **DOPRI:** `integrate_dopri5_dense_observed` already uses requested-only sampling. Its `Dopri5OutputSession` has an endpoint-only adaptive clock, four n-element coefficient buffers, requested output rows, and transactional pending rows. It retains no accepted-step stage history. Its endpoint-clipped `integrate_dopri5_observed` API has different semantics; consumers must select explicitly.
- **RODAS fast dense:** `FastDenseSegments` retains one boundary state plus eight transformed U-stage rows per accepted interval. Ignoring capacities, its f64 payload is `9*m*n + n + m + 1`; the high-level solution then clones accepted endpoint states and clocks, adding `(m+1)*(n+1)` f64 values. Thus the combined payload is approximately `10*m*n` for large m,n. Full arbitrary `Solution::at()`/stage-row/certificate consumers justify retained history, although a small fixed requested grid does not need it. No RODAS public contract is changed here.
- **RODAS sequential alternative:** `integrate_adaptive_dense_observed_with_config` delegates to the shared dense driver without the optional segment store. `integrate_adaptive_dense_observed_with_segments` opts into retained history. The fast dense facade still selects a full store. A future fast requested-only sink can reuse the accepted-step observer pattern, but is not implemented or claimed in this repair.
- No single native `None/Endpoints/Full` retention enum was found in the inspected output paths. Existing contracts are selected through separate observed/dense APIs and `Options::dense_output`; named policies should not be inferred from unrelated enums or external harness options.

Relevant source entry points: `imex_rosenbrock.rs` (`ImexDenseSegments`, `ImexDenseSamples`, `integrate_sampled_dense_observed`), `dopri5_dense.rs` (`DenseSamples`, `Dopri5OutputSession`), `rodas5p_fast_dense.rs` (`FastDenseSegments`), `dense_output_v2.rs` (`integrate_adaptive_dense_observed_with_config` and optional segments), and `vigilode/src/solve.rs` (copying segment boundary states into `Solution`).

## Reproduction

```sh
CARGO_TARGET_DIR=/path/to/isolated-target CARGO_BUILD_JOBS=2 RAYON_NUM_THREADS=1 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 \
  cargo test --offline --profile measurement -j 2 -p rodas5p-integrators \
  --test imex_dense_sampling_contracts -- --test-threads=1

CARGO_TARGET_DIR=/path/to/isolated-target CARGO_BUILD_JOBS=2 RAYON_NUM_THREADS=1 \
  cargo test --offline --profile measurement -j 2 -p rodas5p-integrators \
  --lib sampled_dense_tests::failed_dense_preparation_does_not_publish_earlier_rows \
  -- --test-threads=1
```

Set `VIGILODE_STORAGE_EVIDENCE` to a fresh directory to capture raw JSON. Enforce the same 120-second/8 GiB limits in the invoking process. Baseline output files are preserved evidence and must not be used as a new output directory. Actual frozen-corpus accuracy/timing results belong to the parent dense-repair driver and are not replaced by these focused storage contracts.
