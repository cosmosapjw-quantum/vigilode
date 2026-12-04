# Explicit output and permission policy (③)

This opt-in layer calls existing public integration APIs. The caller still chooses
one of the five numerical families. No case name, reference solution, measured
runtime, stiffness guess or benchmark-derived ranking enters the policy.

Base: `7479a6bad6d955fb45771c63af064d355b43da1d`.

## Public execution contract

`vigilode::api_policy` exports `execute_dopri5`, `execute_imex`,
`execute_rodas_sequential`, `execute_rodas_facade` and
`execute_prepared_sparse`. Every admitted call returns `ApiRun<T>` containing an
actual native result and a serializable `ApiReceipt`.

`ApiRequest` supplies an `OutputRequest`, an explicit `InteriorError` and
`ApiPermissions`. Permission metadata is admission authority, not evidence that
a numerical family is accurate or efficient on a problem. `max_dense_dimension`
is a resource ceiling for paths materializing a dense Jacobian; it is not an
automatic crossover threshold. `allow_matrix_free` governs the full-Jacobian
RODAS route. An explicitly supplied physical IMEX split operator has separate
caller authority and does not grant permission to assemble a full Jacobian.

| Caller choice | Output contract | Actual execution API | Retained accepted-state segments |
|---|---|---|---|
| DOPRI5 | Endpoints | `Dopri5::solve` | None |
| DOPRI5 | RequestedSamples | `Dopri5::solve_dense_observed` | None |
| DOPRI5 | StepLandings | `Dopri5::solve_observed` | None |
| DOPRI5 | RetainedContinuous | Typed refusal | — |
| IMEX ARK43 | Endpoints or StepLandings | `ImexRosenbrockWorkspace::integrate_observed` | None |
| IMEX ARK43 | RequestedSamples | `ImexRosenbrockWorkspace::integrate_sampled_dense_observed` | None |
| IMEX ARK43 | RetainedContinuous | `ImexRosenbrockWorkspace::integrate_dense_observed` | Native `ImexDenseSegments` |
| Sequential RODAS | Endpoints, RequestedSamples or StepLandings | `integrate_adaptive_dense_observed_with_partial` | None |
| Sequential RODAS | RetainedContinuous | `integrate_adaptive_dense_observed_with_segments` | Native `Rodas5pDenseSegment` vector |
| Ordinary RODAS facade | Endpoints or RetainedContinuous | `Rodas5p::solve` | Native `Solution`, as requested |
| Prepared sparse RODAS | Endpoints or RetainedContinuous | `PreparedSparseCache::solve` | Native `Solution`, as requested |
| Either facade | RequestedSamples or StepLandings | Typed refusal | — |

Retained IMEX and sequential calls use only the span endpoints in the requested
schedule. Later queries consume retained native segments; they do not impose
integration landings. `StepLandings` is a deliberately separate contract: it
permits observation times to shorten steps. The policy does not disguise this
as dense sampling.

`Endpoints` is explicit. A two-time `RequestedSamples` schedule is not silently
lowered to `Endpoints`; the profiling consumer can compare all three explicit
choices (two samples, endpoints, retained output) without ambiguity.

## Legacy option flags and accuracy requests

For APIs with `Options`, `OutputRequest` is authoritative for the old
`dense_output` boolean. RetainedContinuous derives `true`; every other admitted
request derives `false`. Both values appear in the receipt. This is a declared
retention choice, not an accuracy-control override.

In contrast, `Options::interior_error` must exactly equal
`ApiRequest::interior_error`. Conflicts are rejected. The policy never changes
WFilteredEnforce or Enforce to Off.

| Execution surface | Admitted interior control |
|---|---|
| Every Endpoints/StepLandings call | Off |
| DOPRI requested samples | Off |
| IMEX requested samples/retained output | Off |
| Prepared sparse retained output | Off |
| Ordinary facade retained output | Existing facade-supported control/feature combinations |
| Sequential requested samples/retained output | Existing explicit-Jacobian sequential controls; interior sampling is EveryStep |

The receipt distinguishes endpoint local-estimate control, endpoint control
with unchecked interpolated interior, and endpoint plus interior local-estimate
control. None is a global error certificate. No accuracy claim follows from a
nominal tolerance alone. An algorithm-performance comparison still requires
matched observed accuracy on a specified workload and consistent timing scope.

### Confirmed prepared-sparse mismatch in the legacy surface

In the base source, `PreparedSparseCache::solve` calls
`Rodas5p::solve_prepared_sparse`, then the fast-client dense driver. The latter
constructs its dense sink with `FastInteriorControl::Off`, while the facade stats
can retain an `Options` clone containing WFilteredEnforce. Consequently recording
only the requested `Options` does not establish that this estimator executed.

The new policy admits only Off on this surface and refuses WFilteredEnforce,
Enforce and unsupported requested-only output before a model callback or cache
client take. Existing production APIs/defaults remain unchanged. The contract
test then executes a valid Off call with the same cache, which verifies that
these refusals did not consume it.

Ordinary `Rodas5p::solve` is a different surface. Its retained dense route really
executes the W-filtered estimator. The direct comparison test observed 11 extra
interior RHS calls and 11 back-solves, and matched the direct facade result and
work counters. The recorded backend is taken from the actual result's route,
not guessed from the wrapper function name.

## Derivative/backend authority and state

DOPRI performs RHS-only work. Derivative-forbidden requests are therefore
admissible there. IMEX accepts its explicitly supplied physical split backend;
its optional nonlinear-JVP defect sweep cannot be enabled under forbidden
derivative permission.

RODAS requires derivative permission. ProvidedOnly requires a supplied Jacobian
or JVP and either autonomy or a supplied time derivative. Finite differences
require AllowFiniteDifference. A bare JVP never grants permission to materialize
a dense Jacobian. A declared sparse pattern permits the corresponding existing
compressed-JVP assembly. The sequential execution family uses its existing
direct dense route and enforces the configured dense dimension ceiling. If
lowering a nonband SparseJvp declaration provides only a JVP, this family returns
`SequentialNeedsExplicitJacobian` before callbacks. It neither synthesizes a new
dense assembly nor changes the selected linear method.

Prepared sparse caches are caller-provided, with no claimed proof of prior reuse
or of pattern equality. The cache's private identity is unavailable to this
layer; callers must bind it to the exact declared pattern throughout its
lifetime. The receipt records `CallerProvided`, not an inferred amortization or
cache-hit claim. The policy does not repair the legacy cache's error recovery or
make broader resource guarantees.

The receipt records the actual family, public/native entry points, driver,
observer, local-estimator contract, requested permissions, backend authority,
cache authority and both dense flags. The profiler stores this receipt outside
the timed region. Its separate lifecycle protocol is responsible for proving
which caller-owned workspace or backend was reused.

## Storage and failure semantics

RequestedSamples does not retain an accepted-state segment store. This is not a
claim that every solver has total O(QN) memory. In particular the sequential
native path still retains per-attempt scalar/String diagnostics, and interior
control can retain a report. These costs remain visible to the profiler.

Native unsuccessful integration statuses, work counters, available observation
prefixes and last-accepted-state partial payloads remain in the corresponding
native result. Native errors are wrapped without inventing missing state. A
policy refusal is distinct from a numerical failure or an execution error.

No tableau, adaptive controller, numerical default, release choice, global
selection registry or SSOT/G0 claim is changed by this layer.

## Verification evidence

The initial implementation ran ten executable API contract tests in the actual
worktree. These tests exercise API execution and native parity, not merely a
string selector. The raw first run is `test-001.log`, with structured receipt
`test-001.json` and exact compressed source bytes `source-001.json.gz`.

The command was:

```sh
cargo test -p vigilode --profile measurement --offline -j2 \
  --test api_policy_contracts -- --test-threads=1 --nocapture
```

It ran under an external 120-second timeout and an 8-GiB virtual-memory ceiling,
with Cargo jobs 2 and OMP/OpenBLAS/Rayon threads 1. Process 1680604 exited 0 in
67.38 seconds. The log reports 10 passed, 0 failed, 0 ignored. Compiler warnings
are retained in the unedited log; no compilation error occurred.

The ten tests cover:

1. DOPRI requested-sample bitwise/work parity with its actual public dense API,
   plus endpoint invariance.
2. DOPRI unsupported retention and control refusal with zero callbacks.
3. IMEX requested/retained/endpoint final-state, accepted/rejected-step and work
   equality, requested row equality to retained evaluation, and native parity.
4. IMEX unsupported control refusal before operator callbacks.
5. Sequential requested sampling against its actual native API, with no segment
   retention and matching retained-run numerical work.
6. Ordinary facade's actual WFiltered execution and direct-facade parity.
7. Prepared sparse unsupported-control/output refusal before callbacks/cache
   take, followed by a successful admissible call on that cache.
8. Derivative and unauthorized assembly refusals before callbacks.
9. Failed native runs preserving status, work and available partial state.
10. Explicit landing semantics distinguished from interpolated observations.

One independent source review found no additional API blocker. A concrete
classification improvement identified during that review was applied: a
nonband SparseJvp declaration lowered to JVP-only was already refused by the
native Direct driver before callbacks, but surfaced as a generic native input
error. The final policy now returns the explicit
`ApiRefusal::SequentialNeedsExplicitJacobian`. Public field documentation was
also completed. Admitted numerical execution paths were unchanged.

A focused regression exercises that refusal under both Off and
WFilteredEnforce, with zero RHS/JVP callbacks. Process 1708374 exited 0 in
16.98 seconds under the same limits. `test-002.log` reports 1 passed, 0 failed,
10 filtered out; `test-002.json` and `source-002.json.gz` preserve the command,
source identity and exact source bytes. Thus eleven distinct contract tests
were executed across the two source revisions. The full set of eleven was not
rerun on revision 002. The two durations include compilation and are not solver
performance measurements.

`source-check-002.json` records final rustfmt and diff whitespace checks, both
exit 0. The final source is frozen for the profiling consumer:

| Source | SHA-256 |
|---|---|
| `crates/vigilode/src/api_policy.rs` | `16ac5e2b19467e3d173d37a4cf37a3b84cc88eb36c008e035c2c03b75a2aedf2` |
| `crates/vigilode/src/lib.rs` | `6bc4f022ff8fbb58095aca20dda34e6f593bd978d01fa51f0978b7b776b5b6c2` |
| `crates/vigilode/tests/api_policy_contracts.rs` | `64372404549b726e56c74e72ab5d35c2dd4e356d216d03aebdc83085c7a9b5b1` |

The source export is at `lib.rs` and actual entry functions start at lines 437
(DOPRI), 482 (IMEX), 557 (ordinary facade), 614 (prepared sparse), and 664
(sequential) of this final `api_policy.rs`. The explicit-Jacobian refusal is at
line 720. These locators refer to the hash above.

The independent review's project-level conclusions are recorded by the review
owner under the enclosing profile-policy evidence tree. These small
deterministic contract cases do not establish numerical-family dominance on
the scientific benchmark corpus. Matched-accuracy numerical performance and
retention/allocation comparisons belong to the separately bounded consumer
experiment, which calls this real public layer.
