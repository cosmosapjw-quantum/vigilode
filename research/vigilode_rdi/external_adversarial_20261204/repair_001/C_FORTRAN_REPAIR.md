# C/Fortran adapter repair: implementation and bounded validation

## Scope and authority

This repair changes external benchmark adapters and their measurement/retention contracts. It does not change VigilODE production code, method coefficients, production defaults, the research DAG, or historical `results/`, `REPORT_KO.md`, and `SUMMARY` artifacts. All new outputs are under `repair_001`; clean builds are separately preserved with source snapshots and hash receipts.

The C/Fortran source was first verified by clean-build-002. The final source differs from that snapshot only by moving the IRKC allocation-counter start after its explicit `irkc_set` setup call. Final clean-build-003 and its targeted IRKC audit close that allocation-scope correction; clean-build-002 measurements retain their exact original source and binary provenance.

## Implemented contract

1. **Current shifted operator.** The C MATRIX_EMBEDDED FFT solve queries `ARKStepGetCurrentGamma` on every solve. A setup-time gamma is not termination or operator authority. Failed/nonfinite gamma queries fail closed. Singular/nonfinite Fourier denominators and nonfinite output also return solver failure. The Fortran bridge also fails closed on gamma API errors instead of silently substituting zero.
2. **Timer boundaries.** Wall time uses `CLOCK_MONOTONIC`. Each measured solve starts before vector/workspace/context/backend preparation and ends after integration and requested-output production. FFT plans and spectral solve setup are built inside this interval. Fixture loading, reference-error calculation, destruction, and JSON serialization are excluded. `timing_scope` is `solver_setup_integration_requested_output`; `cold_wall_seconds` is null because these calls are not separate fresh processes. First solve, warmup, and timed repeats are distinct fields.
3. **Allocation boundaries.** `--alloc-audit` is a separate run measuring `malloc`, `calloc`, and `realloc` request counts/bytes during integration plus requested-output production after explicit solver setup. The final IRKC counter now starts after `irkc_set`. A positive-control allocation is required before numeric values are emitted. Missing instrumentation yields null. Aligned allocation APIs, direct allocator paths, and mmap are not interposed; requested bytes are neither live bytes nor peak bytes. These are scoped measurements, not universal zero-allocation claims.
4. **Completion and output clocks.** SUNDIALS returned times must match requested times; PIROCK must reach each interval endpoint; RODAS and IRKC must reach their true terminal clock and populate all requested outputs. The previous IRKC fallback that filled remaining future output slots with the terminal state was removed. Incomplete integrations do not supply successful canonical trajectories.
5. **Repeat validation.** Every warmup and timed repetition records status, completion, reached count, final time, validity, clock validity, actual dense/interior/endpoint reference errors, and exact trajectory comparison with the primary run. Failed repetitions never enter `timed_samples`; any invalid repetition makes the row `repeat_invalid` and leaves its warm median null. A numerically valid trajectory difference is provenance, not automatically numerical failure: it sets `trajectory_reproducible=false` and preserves the complete variant trajectory.
6. **Accuracy used for selection.** Row dense/interior/endpoint errors are the respective maxima over the primary and valid timed repeats. `primary_validation` keeps the primary errors separately. Thus a primary passing a target cannot hide a worse timed repeat. Warmup records are retained but do not define the timed accuracy envelope.
7. **Canonical data.** Each successful primary contains `requested_times` (12 entries), `reached_times`, and `requested_states` (12 by N). A changed repeat is retained under `trajectory_variants` with `role`, zero-based `repeat_index`, times, and states. Root-level preservation independently verifies and compresses these arrays.
8. **Counter semantics.** `linear_iters` is the SUNDIALS Krylov iteration count only. `linear_solve_calls` is an actual custom FFT solve-callback count. Unavailable values are null, not zero. The legacy field `linear_rhs_evals` reports implicit/stiff RHS evaluations, not shifted linear solves. RODAS/PIROCK/IRKC counters retain their upstream meanings; they are not interchangeable unit-cost work estimates.
9. **Bounded CLI.** Existing normal, self-verify, and allocation-audit modes remain. `--case`, `--arm`, `--rtol`, and `--repeats 1..8` select bounded work. Invalid selectors fail rather than silently launching a full campaign. Each solve has an at-most-8-second wall cap; the check scripts add external subprocess and total-budget limits and single-thread CPU-0 execution.

## Tests actually executed

### Clean compilation and callback parity

Clean builds compile C, all Fortran lineages, the bridge and allocation preload library from preserved source inputs, not old `/tmp` objects. Their receipts preserve compiler commands, binary/dependency hashes, source snapshots and 242 fixture identities. Clean-build-002 passed both 20-case callback/self-verification suites. The Fortran FFT parity check now includes four different shifts and independent CSC true residuals.

### Embedded current-gamma tests

`rdi_c_sundials_bench --shift-self-test` drives the real C FFT solve callback without intervening setup calls. It checks a diagonal and a periodic system at gamma = 0.003, 0.2, 0.017, and 1.25 using independent spatial residuals. The largest observed C residual was 5.24e-16. A separate gamma-query failure must be rejected.

`rdi_fortran_bridge_selftest.c` exercises the actual Fortran bridge with independently checked diagonal and periodic linear systems and verifies that direct solve calls are not reported as Krylov iterations.

Compiling either test with `RDI_MUTATE_STALE_GAMMA=1` deliberately retains the old shift. Both mutants exit 2 and fail the residual test. This is mutation sensitivity, not merely checking a formula used by the implementation itself.

### Runtime/schema/retention checks

`c_fortran_smoke_002/CHECKS.json`: **35 command checks passed in 16.96 seconds**. These include all six C arms, all seven Fortran arms, canonical arrays, requested/reached clocks, initial states, independent reference-error recomputation, repeat validity and maximum-error semantics, allocation positive/missing controls, and deliberately invalid/changed-repeat mutations.

The initial `c_fortran_smoke_001` record is preserved as a failed test expectation: IRKC H02 at rtol=1e-6 correctly hit the known step cap and returned incomplete/flag_-10. The successful IRKC smoke uses the already-supported H02 at rtol=1e-3; H02 at 1e-6 remains an explicit expected-incomplete test. The failure was not converted to success by changing solver limits.

`c_fortran_repeat_policy_001/CHECKS.json`: **17 focused command checks passed in 12.94 seconds**. A larger test-only trajectory perturbation forces a timed-repeat error above the primary error. Both C and Fortran retained one variant and reported row error 1.7851607025211392e-4 while the primary error remained approximately 1.8062748e-6. A deliberately failed repetition was excluded from timed samples and produced `repeat_invalid` with no warm median. Mutants are scratch copies; adapter source is unchanged.

For H01 KLU allocation probes, the verified preload observed C 113 calls/26,424 requested bytes and Fortran 107 calls/25,448 requested bytes in the declared hot integration scope. With no preload both values were null. These are diagnostic scoped results.

### Requested IMEX-1 FFT follow-up

`c_fortran_imex1_fft_001/PROBE_RECEIPT.json`: four selected cells, each with three timed repeats, completed and independently validated in 1.80 seconds. C and Fortran produced identical errors at each tolerance:

| rtol | requested-time maximum relative error | endpoint relative error |
|---:|---:|---:|
| 1e-6 | 8.701184756578677e-7 | 8.816390986117486e-8 |
| 1e-9 | 6.097120937645445e-10 | 7.644395491703053e-11 |

The old approximately 7.9e-7 floor is not reproduced by the corrected C adapter in this case at rtol=1e-9. This is a bounded accuracy result for the declared frozen fixture; it does not establish a new performance frontier or solver adoption decision.

## Reproduction

Build from preserved inputs using `repro/build_clean.py --build-dir NEW_DIRECTORY`. Then run:

```sh
python3 harnesses/check_c_fortran_repair.py \
  --build-dir NEW_DIRECTORY \
  --output-dir repair_001/NEW_C_FORTRAN_CHECKS --cpu 0

python3 harnesses/run_c_fortran_fft_probe.py \
  --build-dir NEW_DIRECTORY \
  --output-dir repair_001/NEW_IMEX1_FFT_PROBE
```

Each output directory must be new. The checks use existing clean-build receipts and their source snapshot for mutation builds. They do not overwrite earlier binaries or logs. `--only-repeat-policy` runs only the embedded residual and repeat-policy mutation checks.

## Remaining limits

No full campaign, new global ranking, native solver promotion, or production performance claim is made. Current timing is diagnostic and nonexclusive. Source semantics and finite runtime checks are distinguished from a universal numerical guarantee. The native VigilODE dense-output/controller and memory issues identified in the earlier review are outside this adapter-only repair.

## Final closure

Clean-build-003 passed from a new directory with all 124 build inputs unchanged before/after and matching the final source. Both C and Fortran callback suites passed all 20 cases. Its final Fortran binary SHA-256 is `6e4fbe5e260053fa1583f8eef1810029f127186054844999b5af28df0e24385a`; the final C binary remains `e932452a1f0445cda8232bf076ae7eabbbc648a9f2c34d465902485937361d01`.

`irkc_audit_scope_001/RECEIPT.json` records the final targeted check on clean-build-003: H02 / IRKC / rtol=1e-3. With no preload the allocation fields are null; with verified preload the scoped integration observed 376,704 allocation requests and 3,013,632 requested bytes. The normal run reached the requested clock, verified its timed repeat, and retained exactly the same trajectory and error (5.539626022271509e-5) as clean-build-002. A later publication whitespace check removed only trailing blank lines from two Fortran sources. The precise old/new source identities are preserved in TERMINAL_WHITESPACE_CHANGE.json; clean-build-004 is the final published-source closure.

## Publication source closure (build004)

Only terminal blank lines changed after build003. The final clean-build-004 repeats 124 input identity checks, 242 fixture checks, and both 20-case callback suites. Final Fortran SHA-256: `6a147cf36cf27e5e5767f1cd41ef23924797064023a6d8f4797b47f74d73a471`. `build_bound_integration_002` verifies two fresh C/Fortran jobs and four timed repeats with the final build identity gate; numerical trajectories match the preceding build-bound check. Previous receipts and measurements remain attached to their original build/source identities.
