# Z1 — Interpretation of the finite research result

This closure consumes exact V1 and V2 terminal results. It adds no tableau,
candidate, tuning, corpus row or research node. The current owner request
authorizes V1/V2 and then Z1 in this turn, replacing the usual one-node execution
default for this request only. The frozen 12-node graph and its source contracts
remain unchanged.

## Original objective and current object

The original G0 authority is commit
`8985ad6299ef34ca155b693302e801f69112b8ec`,
`research/generic_vectorized_jf_v1/00_SCOPE_LOCK_KO.md`, SHA-256
`95e89f702882081e1e7b09a8ae93b42849a4d810bce19b70ece83e830db461dd`.
Its base is `71608a0b160a410dccbe0bf54827e748d01d79fc`.
It requires observed global order at least 4.8, same-error median wall speedup
at least 1.15 against protected sequential matrix-free RODAS5P, accepted steps
at most 1.2 times that control, median common-W critical depth at most 8,
protected fallback fraction at most 0.10, zero explicit Jacobian construction
and zero fast-path Newton iterations. P95 depth at most 6 is a target.

H2's evaluated successor is `RDI-K1-ARK43-TRANSPORT-FIXED-L`, an existing
ARK4(3)6L2SA method with an altered linear-solve cache. It is restricted to a
declared immutable homogeneous linear implicit part, identity mass and
preconditioner, fixed physical Euclidean coordinates, and dimension at most
8192. Smooth nonlinear/nonautonomous explicit terms are legal. This scope and
the observed classical fourth-order endpoint behavior do not satisfy the
original generic G0 objective. A declared matrix and a permitted JVP-only
interface are different input permissions.

The corpus is dimensionless and finite dimensional. Periodic spatial operators
are fixed semidiscretizations. These experiments make no continuum, DAE,
singular-mass, event, variable-operator reuse or general nonlinear-implicit
support claim.

## What the mathematical work actually contributed

H1 constructs coefficient maps between the raw RODAS displacement stages and
canonical state-unit stage increments K (not the native derivative buffers). With the conventions in its exact source,
`Gamma = (I/gamma - C_U)^(-1)`, `U = Gamma K`, with the native nonzero
RODAS gamma=0.21193756319429014. Both U and K have state units; native DOPRI
derivative buffers become K through one multiplication by h. All stage/output
rows transform with the same matrix. Main, embedded and dense outputs remain distinct. The
native mapping was checked against the original RODAS, DOPRI and ARK controls;
setting a Rosenbrock operator to zero does not identify its tableau with DOPRI.

T1 provides actual mixed-stage classical-order constructions and certificates.
T2 preserves their stiff-order tests and exact stability counterexamples. The
failure of those finite recipes does not exclude every possible mixed method.
P1 supplies partition and commutator diagnostics whose tested selector was
insufficient. P2 derives and implements an affine stage-residual propagation
budget, including the direct residual contribution of raw stage recovery.
K1 implements physical-space image transport in the native solver. K2's
adaptive basis and bordered-solve ablations did not justify replacing it.
H2 implements a shared-start additive Richardson graph and evaluates it, then
freezes the narrower existing-method K1 recipe after the mixed graph fails its
stability/economy selection.

For K1, let `W_sigma = I - sigma L`, and let `C_tau = W_tau V` for a retained
physical basis `V`. For a nonzero source shift `tau` and the same operator and
coordinates,

```text
C_sigma = V - sigma L V
        = (1 - sigma/tau) V + (sigma/tau) C_tau.
```

This identity explains the potential saved operator actions. The implementation
still checks the current true residual, periodically refreshes images and
resets according to its frozen policy. Floating-point image transport is not a
global forward-error certificate. A current residual check does not establish
that orthogonalization, refresh and cache work are economically worthwhile.

P2's relevant sign convention is `r = p_hat - D U_hat`, `R = D^(-1)`, with
`D = I - gamma h L` and exact-minus-computed stage errors at a common step
origin and the same fixed operator. Then

```text
delta U = R (delta p + r)
delta I = ((R-I) delta p + R r) / gamma.
```

The residual's direct contribution survives recovery of the implicit stage.
The affine block propagation and output budget follow from this formula.
The derived budget remains an affine, fixed-operator result; its tested native
consumer did not establish a useful new tolerance controller.

For H2's ideal rational implicit stability map,

```text
R0(z) = -4 (7z^4 + 8z^3 - 96z^2 - 192z + 768) / (3 (z-4)^5)
Rfine(z) = R0(z/2)^2
Rrich(z) = (16 R0(z/2)^2 - R0(z)) / 15.
```

The strict left-half-plane witness `z = -1/1000 + 10i` gives
`|Rrich(z)|^2 = 1.0754719445578085 > 1`. It excludes A-stability of this Rich
recipe. The Fine readout and the compiled native fixed-L candidate have their
own finite stiff-order and cost results; the scalar witness is not reused as a
proof about a different method.

## Scientific and performance semantics

For each requested output clock, the measured error is

```text
E = max_t || y(t)-y_ref(t) ||_2 / max(|| y_ref(t) ||_2, 1e-30).
```

Endpoint and interior-output errors are retained separately. `d` is an
empirical disagreement proxy from tightened independent references. A strict
pair must satisfy `E+d <= target` for both arms, `d <= target/100`,
`min(E-d)>0`, and `max(E+d)/min(E-d) <= 1.25`. Pair selection uses errors only:
largest minimum lower error, then smallest interval ratio, then deterministic
parameter order. The fastest arm below an error ceiling is a separate,
retrospective frontier diagnostic, not a deployable routing policy.

V1's 49 complete finite fixed-step observations are not 49 accuracy passes.
Unstable coarse runs and reference/roundoff floors remain explicit. The
constant-hL tracking ladder changes the problem family; its approximately
first-order behavior does not refute eventual classical order for one fixed
smooth ODE as h tends to zero. The observed finite stiff reduction does rule
out a uniform high-order claim justified solely by these experiments.

V2 measures candidate/control wall ratios, so values greater than one mean
the candidate is slower. A case-balanced geometric mean, per-case medians,
coverage and worst harm have different meanings and are labeled separately.
The hierarchical bootstrap samples cases, then paired blocks; repeated draws
of a case get separate block resamples while aliases of one measured pair
remain correlated. Missing matches and censored/unsupported cases remain in
the full denominators.

The primary native timer includes backend/workspace preparation, integration,
rejected work, rollback and output evaluation. Process startup, model fixture
construction and serialization are separately recorded. The historical factory
constructs all ten fixtures per invocation, so its input time is not a minimal
production cold-start cost. External C peers retain their original 3-second
inner guard; native callbacks use 105 seconds, both under an outer 120-second
cap. The strata and their different censoring must remain explicit.

All timing is diagnostic on a pinned but nonexclusive host. Native and external
output policies are stated explicitly: ARK43/K1/reset use the frozen cubic dense
path, ARK548/SBDF use their cubic Hermite interval evaluator, and native sparse
RODAS uses its dense expansion. The existing DOPRI endpoint API clips steps at
requested outputs. Composite uses DOPRI dense on its fast lane and endpoint
clipping on its Current-W fallback. The common contract is the same physical
problem, exact requested output clock and external error; the full cost of each
method's own output policy is charged.

A material evaluation-harness error was found before publication: adaptive
K1/reset/ARK43 initially used `integrate_observed` with all requested output
times, which clipped steps rather than observing the frozen H2 interpolant.
Those observations can be numerically well formed yet evaluate a different
execution policy. They were preserved as `OBSERVATION_CLIPPED` and excluded
from the final frozen-candidate science, pair selection and timing. The repair
uses `integrate_dense_observed` with `[0,T]`, then evaluates the returned cubic
dense representation at the requested times, exactly as H2 did. All affected
adaptive measurements and their dependent selections/timings were rerun;
unchanged reference, fixed-step and other-control evidence was reused with its
own original identity. The candidate library/configuration was not retuned.

The discarded campaign also contains 57 early FFTW observations whose metrics
were computed inline but whose changed vectors were not retained. A later
witness cannot restore those vectors. Its partial-block repair plans were
superseded, not silently claimed as executed. The corrected final campaign
preserves raw changed trajectories and does not inherit that campaign's timing
claim. All source, binary, raw-output and supersession identities are retained.

## Cost mechanism and final-decision logic

A useful accounting decomposition is

```text
T = T_input + T_setup
  + N_F c_F + N_L c_L + N_factor c_factor + N_solve c_solve
  + T_orthogonalization + T_refresh + T_residual + T_output + T_transaction.
```

The categories in this accounting identity are mutually exclusive. All N counts
include accepted and rejected attempts. The c_solve term covers solve overhead
not already assigned to separately listed operator, orthogonalization, refresh
and residual work; T_transaction covers only remaining rollback/bookkeeping.
It must not be computed by summing overlapping counters from native backends.
This is an accounting model, not a fitted universal cost theorem. Transport
can reduce `N_L` or Krylov iterations and still increase total time when the
operator is cheap or cache/orthogonalization work is substantial. An available
sparse or spectral solver can be substantially cheaper than the matrix-free
backend. Same-backend comparisons quantify the transport change; the stronger
native controls quantify the attainable cost under their stated permissions.
Gains from different upstream experiments cannot be multiplied into an
integrated speedup.

The finite decision combines the actual implementation, V1 support and order,
V2 same-error cost/coverage, and the unchanged original objective. It does not
select a new universal solver by choosing each heldout row's time winner.
The final JSON states the selected research/production action explicitly;
the finite graph closes with `next=null` and no added node or automatic release.

The actual MathHarness version is `0.3.0+rdi`. Its H1 mutations and native
consumers are preserved, including the contrast between the scalar/main-only
probe detecting 0/4 altered recipes and the coupled stage/embedded/dense
observations detecting 4/4. The unchanged 24-test evidence is reused with its
source identity; no version bump or new scientific success is inferred from a
schema validator.

## Relationship to the IMEX-FRG baseline

The inherited baseline is commit
`5841f4ad208c7a8ab9eba067b65a1e969b60f56b`, including
`research/imex_frg_20261202/{REPORT.md,SUMMARY.json}`. Its A20, G84 and IMEX18
cohorts remain historical evidence with their original clocks, metrics, source
and timing limitations. They are not new RDI heldout rows. In particular its
G-holdout step-ratio gate remained failed for Current-W (6/36 rows, maximum
1.4386422976501305) and composite (12/36 rows, maximum 4.388059701492537), under
the unchanged 1.20 limit. Their substantial diagnostic speedups did not waive
that gate. ARK43 already exhibited classical fourth-order endpoints and finite
stiff Prothero–Robinson reduction in that baseline.

RDI adds the stage-algebra derivation, finite mixed-stage constructions and
counterexamples, residual propagation, actual K1 transport and heldout
validation. It does not turn the existing FRG switcher into a novel mixed
integrator by relabeling its routes, nor turn a kernel cost reduction into a
new order/stability theorem. Historical allocation results remain specific to
their measured paths. V1/V2 peak RSS is a different observable and is not a new
zero-allocation certificate.

## Meaning of retaining the production behavior

`Options::default().tier == Tier::Protected` specifies a contract tier, not a
universal numerical-method selector. The explicit `Rodas5p` facade retains its
existing protected RODAS5P dense/banded/matrix-free/sequential driver family,
chosen by its supplied provider, mass and output permissions. `AutomaticOde`
and `ProductionSolver` are separate APIs with their own explicit routing and
permission contracts. The final decision preserves these existing API-specific
behaviors. It does not select K1 as a new default, rewrite routing from heldout
timing winners, publish a solver release, or change the original release scope.
