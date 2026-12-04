# Native API profiling consumer (stage ③)

This is an opt-in research consumer of the public `vigilode::api_policy` execution functions. It does not change a default solver, the frozen references, stage ② implementation, or the release decision. The coordinator owns the paired timing campaign and its error/claim gates.

## Final implementation identity

The final successful build is `build_004`. It includes API policy source 002 and the five profiling source files listed in `build_004/SOURCE_INPUTS.json`. Both binaries were built with:

```text
cargo build --offline --profile measurement -j 2 -p vigilode --example rdi_profile --example rdi_profile_alloc
```

The invocation was limited to 120 seconds and 8 GiB. It completed in 4.323074945976259 seconds with exit code 0 and no input hash changes. The following focused checks completed after that build; no timing campaign was run by this consumer's implementer.

| Evidence | Observed result |
|---|---|
| `checks_001/RESULT.json` | 295 checks passed; zero failed |
| Native commands in that focused check | 53, including four fixture commands and one refusal control |
| Focused-suite elapsed time | 1.0678634089999832 seconds |
| Final plain binary SHA-256 | `0026a130a470894389d0f4053d39fbddb26ce86dd2d7a31c8491c9fe31642e3f` |
| Final allocation binary SHA-256 | `5026fea78a5a68fc19d7144ca2b8d9b0a06baddf4ba9a24f7294a28667b8696a` |

The build and focused-check process had exited before handoff to the coordinator. Sources were frozen before the campaign. Documentation and manifest writes do not change either executable.

## CLI and admitted scope

```text
rdi_profile fixture CASE
rdi_profile run CASE ARM RTOL Q MODE LIFECYCLE
rdi_profile_alloc run CASE ARM RTOL Q allocation LIFECYCLE
```

The four required thread environment variables are `OMP_NUM_THREADS=1`, `OPENBLAS_NUM_THREADS=1`, `MKL_NUM_THREADS=1`, and `RAYON_NUM_THREADS=1`. The executable checks them. The plain executable admits `MODE=plain|callbacks`. The separate allocator executable admits `MODE=allocation` only. The lifecycle is `fresh|reuse`; Q is 2 or 12. Q=2 selects the original first and last reference times, and Q=12 uses the original full requested grid.

| Arm | Actual policy request / native family |
|---|---|
| `ark43-full` | IMEX retained continuous history |
| `ark43-sampled` | IMEX requested samples, streaming coefficients |
| `ark43-endpoints` | IMEX endpoint output, Q=2 only |
| `k1-sampled`, `reset-sampled` | IMEX requested samples with the existing K1/default-reset Krylov backends |
| `dopri-clipped` | DOPRI StepLandings; requested times may constrain the step mesh |
| `dopri-sampled` | DOPRI RequestedSamples; native dense sampling |
| `rodas-sequential-full`, `rodas-sequential-sampled` | Sequential RODAS retained segments / requested samples |
| `rodas-fast-full` | General RODAS facade retained continuous history |
| `rodas-prepared-full` | PreparedSparseCache retained continuous history |

All profiled requests use `InteriorError::Off`. Numerical differences between methods or observer contracts are preserved. Identical nominal tolerances do not establish matched accuracy. In particular, DOPRI StepLandings and RequestedSamples are semantic diagnostics, not an interchangeable timing pair. The RODAS facade, sequential, and prepared paths are also separate declared entry points.

The coordinator's primary suite compares the same ARK43 integration and returned values: H01/H04/H08/IMEX-1 at rtol 1e-8, Q=2/full-versus-endpoints and Q=12/full-versus-sampled, separately for fresh and reuse. H04 K1/reset at rtol 1e-6 is an additional measured-work stratum, subject to the coordinator's error gate.

## Measurement boundary

The JSON schema is `vigilode-api-profile-v1`. Every successful run preserves actual requested and emitted times, returned states, native final time, attempts/accepted/rejected counts, native WorkCounters, API receipt, storage statistics, and validation. A typed failure is a recorded failure, not a fabricated successful cost row. An incomplete native result retains the returned prefix when the native result provides it.

| Phase | Included work |
|---|---|
| `model_setup` | Frozen model factory and callbacks; historical factory constructs its original collection |
| `caller_setup` | Caller-created backend/workspace and observer configuration |
| `integration_api` | The actual public policy execution call; includes initialization performed inside that API |
| `post_output` | Requested-time queries and output materialization; full-history discard after those queries |
| `validation` | Shape, finiteness, clock, initial-state, and completion checks |

For a fresh call:
`solver_call_seconds = caller_setup + integration_api + post_output`.

For the measured second call in reuse:
`solver_call_seconds = integration_api + post_output`.

The initial setup still has its own measured phase in reuse, with `charged_to_measured_call=false`. Model construction, metadata JSON-Value creation, independent reference-error calculations, JSON serialization, process startup, and stdout I/O are outside this solver-call sum. This sum is a declared caller workload, not a minimal integrator kernel or a complete cold process duration.

The retained API remains a retained API: this particular consumer queries its declared requested times and then discards history inside `post_output`. A user who keeps the history has a different lifetime. The endpoint and sampled arms move native requested output into the result.

There is exactly one timed JSON Value-to-String serialization pass. Its receipt is appended after that pass; receipt append and stdout I/O are excluded. Serialization does not include all earlier JSON-Value construction. `cold_lifecycle_seconds` and `process_cpu_seconds` are null.

## Three separate instrumentation modes

The plain entry point has the default allocator and does not install callback timer wrappers. It retains the shared coarse phase timers and the model's pre-existing WallCapGuard. The allocator entry point is a separate executable with a Rust GlobalAlloc wrapper. It is never the timing authority for a speed ratio.

Callback mode instruments exclusive top-level calls: IMEX explicit RHS, top-level L apply, shifted preparation, and shifted solve; or full RHS, full JVP, and partial-time RHS for the relevant other families. Counters and timers reset before each run, including between the prime and measured reuse calls.

Krylov inner operator applications and orthogonalization remain within the top-level shifted solve. They are not counted again as top-level L time. Native counters expose their work volume; the core has no separate timer hook for their subphases.

`driver_and_observer_residual_seconds` is integration-API wall time minus the nonoverlapping callback sum. It contains internal setup, stage/vector operations, norm/controller work, observer/storage work, and instrumentation overhead. It is not an exclusive measurement of observer cost. RODAS private factorization/solve timings remain unavailable/null rather than being inferred from counter values.

Allocation mode counts Rust allocator calls and requested byte volume per phase: alloc, zeroed alloc, realloc (old and new requested sizes separately), dealloc, and allocation failures. These quantities are not live memory or peak memory. Foreign malloc, including any unobserved library allocation, remains null. Dense payload/capacity statistics are independent storage measurements, with their own documented scope.

## Reuse semantics

Reuse creates a context once, performs one recorded prime integration, resets only audit timers, and then performs the measured second call using the same mutable workspace/backend or PreparedSparseCache. It does not reconstruct a backend and label it reused.

The prime record preserves its states, work, timings, validation, and monotonic invocation-relative start/finish timestamps. The measured call has matching timestamp fields. Prime output remains retained during the measured call; this fact is explicit in the receipt. The controller is recreated inside each native integration. Direct/spectral backend state is not explicitly reset by this consumer, so any native numeric last-shift behavior is part of the declared reuse stratum. PreparedSparse's own successful-return reset retains symbolic state but resets numeric state.

Krylov warm-history reuse and functional APIs without caller-held reusable state are refused in this consumer. This avoids interpreting transported Krylov history or a newly constructed API object as the same reuse experiment. A state-bit mismatch between prime and measured trajectories is recorded as a reuse trajectory mismatch. Native work counts are retained even if they differ due to an actual cache effect.

## Focused implementation verification

`check_profile.py` ran bounded native commands and preserved every stdout/stderr. Its checks include:

- Exact floating-point model fixture identity for H01, H04, H08, and IMEX-1 against stage ②.
- Independent exact requested clocks, state shape, finiteness, initial-state bits, and native completion.
- Phase-sum identities and absence of detailed timer/allocation reports in plain mode.
- Exclusive callback accounting and callback/work counts, including timer reset across reuse.
- Rust allocation availability and explicitly unknown foreign/peak memory.
- Bitwise trajectory plus native work/count parity across plain, callbacks, and allocation modes for the selected cases.
- Full/sample/endpoints output parity for H01 Q=2; full/sample parity for Q=12.
- Actual context reuse, prime/main timestamps, and fresh/reuse state parity.
- Sequential RODAS retained/sample parity, DOPRI semantic paths, prepared-cache reuse, and a Krylov-reuse refusal control.
- Both binary hashes unchanged across the suite.

The small focused-run timings are diagnostic observations and support no speed ranking. Its independent reference-error values are informational; the coordinator's frozen-contract validator and paired campaign are the claim authority.

## Preserved development failures

`build_001` failed to compile because the copied existing case module referred to `crate::peers`; both thin entry points now include the existing peer module. `build_002` compiled and produced the initial H01 sample. `build_003` exceeded the Rust `json!` macro recursion limit after adding reuse metadata; extracting the reuse receipt into its own Value fixed compilation without changing numerical work or adding compiler flags/dependencies. These original logs and receipts remain preserved. `build_004` is the final build and verification authority.

`MODEL_SOURCE.json` records the mechanical model extraction. `FINAL_MANIFEST.json` records current source/binary identities and final evidence. Original references and prior research artifacts are unchanged.
