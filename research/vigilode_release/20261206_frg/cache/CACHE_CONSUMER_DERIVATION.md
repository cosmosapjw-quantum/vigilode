# VigilODE release preparation: completed dense-row observation cache

Date: 2026-12-06 (Asia/Seoul). Source basis: `472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a` and the supplied FRG/HoTT research package. This is one bounded constructive R2–R6 pass. The recommendation is **a private W6-C2/C3 cache of the final three dense rows**, materialized after all stage correction and replay. This agent did not change the canonical Rust repository or run Cargo.

## 1. Authority and actual use of the attachment

The PDF, *Filtered Relational Geometry and Homotopy Type Theory: Witnesses, Descent, and Geometric Realization*, physical pages 15–16, §I.B, Eq. (5), defines an observation `q : X → Y` and its ordinary kernel pair. It immediately distinguishes ordinary, scheme-theoretic and homotopy comparisons and warns that future contexts can reveal distinctions hidden by `q`. The numerical application here is an ordinary finite-dimensional observation factorization, with a single completed stage record as the common witness for all dense consumers. It does not use or establish a HoTT extraction theorem.

The accompanying package narrows this to VigilODE:

- `theory/algebra_raw_derivation.md`, completed readout versus future primitive interfaces, supplies the relevant finite linear algebra. Its reported forward-only prefix ranks are `[0,1,2,3,4,5,6,5,5]`; replay-live ranks are `[0,1,2,3,4,5,6,7,8]`.
- `theory/IMPLEMENTATION_CONTRACTS.md`, §1 and §4, explicitly requires a source-bound immutable dense record, captured basis constants, final stage generation and original summation order.
- `inventory/snapshots/crates/vigilode/src/evo_wave06.rs` gives the current W6-C2 and W6-C3 consumers and mutation boundaries.
- `fixtures/c2_dense_export/native_export.json` gives two accepted native C2 records, including actual `s4_half` and `d_inf` bits.
- `theory/continuous_certificate.md` and `theory/CONTINUOUS_RESULTS.md` supply a separate represented-polynomial path certificate for the declared scalar and triangular polynomial cases. This result is reusable as a downstream semantic oracle; it does not by itself implement a generic Rust certificate provider.

Read-only SHA-256 checking found that all 260 files listed by `PACKAGE_MANIFEST.json` match their declared digests. This checks the bytes against the supplied manifest, not independent scientific authenticity. Input copies, checksums, exact computation contract and raw run logs are retained beside this document.

## 2. Derived factorization and its premises

Fix the source-specific auxiliary data

\[
 a=(\text{method/model identity},t_0,h,y_0,y_1,\text{basis constants},\ldots),\qquad h>0.
\]

Let `S` be the **completed** eight-stage record in the coordinate system consumed by the source. In C2, these are state increments `k_stages[j]`, and the coefficient matrix is `dense_d`. In C3, these are raw increments `u[j*n+c]`, and the matrix is `dense_h`. They must not be interchanged. Both dense matrices are dimensionless in these source conventions.

For each physical component, define

\[
 q(S)=d=(d_0,d_1,d_2),\qquad d_r=\sum_{j=0}^7 H_{rj}S_j.
\]

Here `H` is notation for the appropriate source-specific dense matrix; the finite fixture calculation below uses the C3 `dense_h` matrix. The quartic consumer is

\[
 p_4(\theta)=(1-\theta)y_0+\theta\{y_1+(1-\theta)[d_0+\theta(d_1+\theta d_2)]\}.
\]

Its ascending power coefficients are

\[
 [y_0,\ y_1-y_0+d_0,\ d_1-d_0,\ d_2-d_1,\ -d_2].
\]

Writing `A(θ)=d0+θ(d1+θd2)`, its physical derivative is

\[
 \frac{dp_4}{dt}=\frac{y_1-y_0+(1-2\theta)A(\theta)+\theta(1-\theta)(d_1+2\theta d_2)}{h}.
\]

The derivative therefore has state/time units; the value, rows and stage increments have state units. The midpoint defect is multiplied by `0.5*h` in the current source, so the subsequent `E1/E2` shifted solves again act on state-valued vectors. No rescaling of these quantities is part of the proposal.

For fixed auxiliary inputs, every current quartic value/derivative consumer has a map `Φ` with `F(S)=Φ(q(S))`. Once `d` is fixed, the midpoint state and derivative are fixed. With the same deterministic callbacks, solve inputs, tolerances and arithmetic order, the lift outputs are unchanged. The later quintic value and outward-width consumers use the same rows and lift outputs. Thus the completed record is a common witness for these observations, and materializing `q(S)` once changes no exact algebraic expression.

Equivalently, `q(S)=q(S')` implies equality of this declared family of **completed dense consumers**. It does not imply equality of every future stage computation, norm, controller history or replay context. The proposal retains all stage storage and changes only repeated row formation. In particular, the packet's prefix-7 rank 5 cannot justify replacing seven live stages before C3 suffix replay: the supplied replay-live interface has rank 7 there.

### Machine arithmetic obligation

The proof above is exact algebra. Native equality additionally requires rebuilding each row with the same stage order `j=0..7`, the same coefficient bits and the same multiplication/addition grouping. Do not change to a reassociated dot product or introduce fused operations. A private cache can store the three already rounded row values; consumers then receive identical row bits under the same arithmetic environment. Native Rust parity tests are still required: the finite Python exact calculation below does not prove compiler or hardware behavior.

Preserve `basis.s4_half` exactly as captured by the source. The represented polynomial using separately rounded `d_inf` and a captured rounded denominator is a precise object; replacing the denominator with a rational re-evaluation changes it. Exact coefficient equality, bit equality and mathematical approximation quality are separate assertions.

## 3. Placement and minimal Rust contract

The smallest implementation needs no new public solver API. Add one constructor-allocated `Vec<[f64; 3]>` of length `n`, or an equivalent three-row buffer, to each W6 workspace. Use private construction/read methods and a clear generation invariant. A validity flag or generation stamp may enforce that invariant; an inaccessible cache rebuilt at the single dominating boundary is also sufficient if all source paths are checked.

| Consumer | Existing source location in supplied snapshot | Safe cache boundary |
|---|---|---|
| W6-C2 `dense_rows_k` | around line 694; midpoint around 1134; output validation/commit around 1226/1290 | After final residual sweep and endpoint acceptance; build only when `has_int`, before midpoint or either output phase |
| W6-C3 `dense_rows_u` | around line 1774; midpoint around 2103; output validation/commit around 2276/2340 | After the last fallback/suffix replay and endpoint assembly; before the mandatory midpoint probe |

The current C3 replay can mutate `u` around lines 2032–2070. A cache built before that region is invalid. Subsequent attempted steps, including retries after a rejected step, require a fresh generation. Workspace reuse must not let an earlier interval's cache escape. Changes of coefficients or coordinate convention invalidate the source identity as well.

C2 must preserve the endpoint-only lazy path: with no interior query, it forms no dense rows and performs no lazy lift solves. C3 already needs the midpoint probe even without an interior output request, so it forms one cache per completed stage attempt. A failure before that point must not fabricate a cache or successful work count.

Both output loops currently validate every sample and outward width in Phase A before touching committed output in Phase B. Cache construction must preserve this two-phase boundary. A validation failure must leave committed outputs unchanged and retain attempted-work accounting. Keep `E1/E2` solve policy, tolerance/controller choices, interval widths, protected thresholds and the G0 same-error qualification contract fixed.

## 4. Cost prediction, not a benchmark result

Let `m` count actual interior sample evaluations on a successfully accepted step. Each row-set build performs 24n source-level products and 24n accumulations: three rows times eight stages times `n` components. This is a source arithmetic count, not an instruction count or elapsed-time estimate.

| Route | Old builds | Proposed builds | Savings in products and, separately, accumulations |
|---|---:|---:|---:|
| C2 lifted, m ≥ 1 | 1+2m | 1 | 48mn |
| C2 unlifted, m ≥ 1 | 2m | 1 | 24n(2m−1) |
| C2, m = 0 | 0 | 0 | 0 |
| C3, m ≥ 0 | 1+2m | 1 | 48mn |

For a C3 attempted step that reaches the mandatory midpoint probe but produces no committed outputs, use `m=0`: no arithmetic saving is claimed on that attempt. The workspace increase is 3n binary64 values, or 24n bytes, plus ordinary container metadata. At `n=512`, the data buffer is 12 KiB. Constructor/setup cost, added memory traffic, rejected work and output cost belong in the full benchmark. There is no claim of an automatic 2×/4× gain or satisfaction of the frozen crossover target.

## 5. Executed finite checks and adversarial discriminators

The Mathbox contract was fixed before subprocess execution. The first runner preflight rejected `mathematics.conventions` as an array where the schema requires a string; no computation started. The original contract and raw error are retained in `cache_contract_schema_rejected.json` and `runner_preflight_failure.json`. Converting that field to the required string changed no scientific bounds or claim.

The actual run used CPython 3.12.16 with exact `Fraction` arithmetic, 30 s wall cap, 10 s CPU cap, 256 MiB memory cap, one core and one thread. It finished in 0.066999 s with exit 0. The unmodified Mathbox manifest validator returned exit 0 and `valid evidence record (run status: completed)`.

### 5.1 Observation and physical derivative

The C3 native coefficient strings were first parsed as binary64, then embedded exactly in Q. Three declared stage vectors and five dyadic `θ` values produced 15 observation points. At every point, the direct coefficient-expanded observation, the cached-row form and the quartic power form matched exactly. The physical derivative computed from the grouped formula and from differentiated power coefficients matched exactly as well. This is finite support for the displayed universal polynomial identity, not a substitute for its derivation.

### 5.2 Stale-generation counterexample

Hold `y0=1/4`, `y1=1/8`, `h=1/32`. Start with all stages zero, then change the final raw C3 stage by `1/1024` while retaining stale rows. Both endpoints are unchanged because the dense-row basis vanishes at `θ=0,1`. At `θ=1/2`, the new minus stale represented value is exactly

\[
 -\frac{41547840354211843}{73786976294838206464}
 \simeq -5.630782346764673\times10^{-4}.
\]

This is a finite counterexample to an endpoint-only cache validity test. It is a consumer-level stale-state example, not a claim that the perturbed record is itself a dynamically consistent solver step. A native regression must force a real correction/replay or rejected-attempt transition to exercise the corresponding implementation path.

### 5.3 Captured denominator discriminator

In **both supplied native C2 cases**, the captured denominator and exact re-evaluation of the separately rounded `d_inf` differ by

\[
 \widehat{s}_{4,1/2}-s_4^{\rm represented}(1/2)
 =\frac{7}{3458764513820540928}
 \simeq2.023844055306275\times10^{-18}.
\]

Consequently the rational represented basis has

\[
 q_{\rm stiff}^{\rm represented}(1/2)
 =-\frac{944691122023471}{944691122023464},
\]

not exactly −1. This is the expected distinction between rounded native constants and a newly normalized rational basis, not a demonstrated solver defect. Renormalizing it during export/cache/certification would change the represented path. The packet's implementation contract already guards this point; this pass independently supplies the explicit witness.

## 6. Native acceptance conditions and stop condition

These checks are **not yet run by this agent**:

1. Compare base versus patched C2/C3 output bits, accepted/rejected trace, counters and outward widths for `m=0`, `m=1`, multiple interior queries, lift disabled/enabled and workspace reuse. Endpoint-only C2 must retain zero dense-row builds and zero lift solves.
2. Force a C3 fallback/suffix replay, and a rejected-attempt retry. The test must consume an interior point after the last mutation; a comparison restricted to endpoints cannot catch the demonstrated defect.
3. Trigger an output-validation failure after a candidate step and check the preexisting transactional output guarantee and attempted-work accounting.
4. Re-export the two native C2 records. Require unchanged source-grouped samples and represented polynomial coefficients, including captured `s4_half`; then rerun the existing exact reconstruction and continuous-certificate witnesses against the new packet.
5. Measure setup, reused workspace, full integration/output and memory on the protected same-error corpus. Keep the original G0 and thresholds. If the target is missed, record a qualified local optimization only and retain a release `NOT_QUALIFIED` conclusion where appropriate.

One native implementation and these discriminating checks are sufficient for the next bounded coding pass. A generic polynomial certifier, stage-prefix compression, all-time outward evaluator and proof-assistant mechanization are separate larger candidates and are not prerequisites for evaluating this cache.

## 7. R2–R6 completion and evidence status

| Step | Concrete outcome | Status |
|---|---|---|
| R2 | Reused PDF observation/context distinction plus source-specific R9 dense cache contract | literature/source-supported |
| R3 | Separated completed consumer equivalence from replay-live quotient; fixed arithmetic and stage-coordinate assumptions | derived |
| R4 | Selected private C2/C3 final-row cache; gave source placements and complete cost/memory accounting | implementation proposal |
| R5 | Exact 15-point readout/derivative checks and two representation/staleness discriminators | numerically checked with exact arithmetic |
| R6 | Checked dimensions, endpoints, stale stages, denominator identity, m=0, replay and transactional output obligations | derived; native obligations unresolved |

The production optimization is **proposed, not implementation-verified** in this child task. The supplied continuous theorem is conditionally applicable to its named polynomial models and identity mass, with strict domain enclosure and incoming-radius obligations; it is not a universal certificate for arbitrary nonlinear callback code. The immutable completed-record route is selected because it improves a concrete repeated-cost path without changing any physical model or declared accuracy gate.

## 8. skill_context_used

- `physmath-research-loop` v1.3.0 main; `references/THEORY_LOOP.md` R2–R6; `references/POLICY_INTEGRATION.md`: bounded constructive pass, real mathematical application, no target relaxation, no recursive reviewer loop, preservation of failures and typed identity.
- `Mathbox/computation-audit` v4.0.0 main and `references/runner.md`: predeclared finite contract, bounded execution, raw stdout/stderr and hashed inputs/results, manifest validation, no inference from subprocess success alone.

No external tool or named plugin is claimed to have performed a symbolic proof in this pass. No Wolfram computation, Rust build, canonical source edit, remote publication or repository cleanup was performed by this agent.
