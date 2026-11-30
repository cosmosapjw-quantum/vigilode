# V03-N03 implementation record

## Delivered scope and authority

Base commit: 231bfbb9d2c2ad00dc3ea7d53c30b568db4aab81. The work is confined to the N03 analytic stage enclosure module and integration tests, one module export, and the five approved read-only N02 context accessors (tableau, t, h, y0, arithmetic). N01/N02 evidence, raw handoff inputs, existing core arithmetic and residual/gain code are unchanged.

The implementation supplies a real producer → stage composer → three distinct readout consumers. Fixed buffers admit n ≤ 8 and s ≤ 8; the node pilot ceiling of 16 stages is not a claim that this implementation accepts 16 stages. Executed scientific models have n = 1 or 2 and s = 3 or 8; the arithmetic failure discriminator uses n = 1, s = 2.

Evidence status is qualified_limited. The finite tests support the listed analytic models and gain routes. There is no claim about arbitrary callbacks, all dimensions, full solver endpoint acceptance, global error, equal-error speedup, or G0 requalification.

## Mathematical binding

AnalyticProblem has private fields and admits two concrete autonomous fields: affine f(y) = J y + offset and scalar quadratic f(y) = a y² + b y + c. Their finite binary64 coefficients denote exact real inputs. There is no public constructor that accepts an arbitrary asserted derivative, residual, radius, or inverse-gain bound.

For a represented target, D is the authoritative exact binary64 matrix. Given the frozen L and tableau gamma, the corresponding mass matrix is defined by M = D + h gamma L; no rounded equality of two independently assembled pencils is used as proof. For a shifted target, L must match the target's stored Jacobian and M = I. The model requires the N02 represented-binary64 arithmetic semantics and exact assembly declaration. Uncertain targets are rejected.

The stage argument is recomputed with interval operations:
Yhat_i = y0 + sum_{j<i} alpha_ij khat_j.
This includes the exact real sum despite any rounded center used elsewhere. The argument radius is R_i = sum_{j<i} |alpha_ij| a_j. Coordinate q of the derivative tube is the argument interval enlarged by state_scale[q] R_i. A quadratic model requires an explicit finite domain enclosing this whole tube; a missing tube/domain or a tube leaving it produces a stage-specific failure. An affine derivative is global and constant.

The interval RHS is h f(Yhat_i) + h sum_{j<i} Gamma_ij L khat_j. The admitted fields are autonomous, so the time derivative term is exactly zero. The source tableau convention uses strict lower alpha/Gamma and the separate diagonal scalar gamma. K has state units.

The N02 witness is called with the current candidate and the lower endpoint of each computed RHS interval. Its original GainEvidence is retained. The complete interval residual is the verified point-RHS residual plus the outward interval RHS-minus-point correction. Thus the residual bound covers the actual model RHS, not an arbitrary point assertion.

BetaMode::DirectBlock encloses h(alpha_ij f_y(Q_i) + Gamma_ij L) before taking the induced frozen infinity norm. BetaMode::Triangle takes the separate norm sum. The composer uses a_i = kappa (eta_i + sum_{j<i} beta_ij a_j) with checked outward, finite, nonnegative scalar bounds.

## Admitted gain routes and limits

The state and equation frozen metrics must match. N03 does not supply general two-space norm transport.

| Route | Current admitted evidence | Restriction |
| --- | --- | --- |
| ExistingWitness | Original N02 stage evidence exposing inverse_gain_inf; the exercised route is represented dense 2×2 | Original evidence/status remains intact; no conversion of a correction-only certificate into a gain |
| ScalarTargetInverse | n = 1, existing current point witness verified, actual represented or shifted D interval separated from zero | New explicitly named analytic leaf: outward 1/mig(D), with matched scalar norm and full current target/context binding |
| Other route/dimension without inverse_gain_inf | MissingInverseGain | Buffer capacity does not imply an inverse-gain certificate for n = 3…8 |

All returned gains and scalar outward add/multiply/divide results are checked after outward adjustment. Nonfinite results are ArithmeticOverflow. This includes the MAX-plus-small case where a directed primitive can return Ok(infinity) after stepping a finite rounded value upward. The local guard does not change the core primitive.

## Readout API and interpretation

StageEnclosure privately retains the analytic problem, current context, candidates, arguments, tubes, residual intervals, original stage GainEvidence, beta matrix, radii and work receipt. OutputContamination privately retains the source model/candidates/context. A caller cannot author certified radii or replace the row through public field mutation.

- main uses the source b row.
- embedded uses the source btilde difference row without subtracting b again.
- dense uses C_i(theta) = theta b_i + theta(1−theta)[d0_i + theta d1_i + theta² d2_i].

There is no extra step-size factor in any readout. Main and embedded rows are distinct. A supplied row comparison rejects a mismatched row. ThetaDomain requires finite 0 ≤ lo ≤ hi ≤ 1; a dense bound only covers its recorded domain. Dense coefficient intervals enclose the polynomial over that whole interval, not just the sampled theta values.

Each output bound is sum_i sup|C_i| a_i and covers the exact real same-row expression C(k−khat). It does not include rounded endpoint/dense assembly error, a changed coefficient row, main local truncation error, accumulated global error, or endpoint-dependent WRMS scaling. Those require separate terms/contracts.

## Work and allocation evidence

The receipt is a count of executed algorithmic operations, not a total hardware flop model. RHS/derivative evaluations, frozen-L applications, witness calls, scalar inverse setups and beta blocks are explicit counts. nonnegative_bound_operations counts the checked outward scalar add/multiply helper calls in tube/radius and induced-norm composition. It does not count every interval primitive, normalization division, comparison, or model construction. witness_verification_flops is the existing witness provider's own declared verification count; it is not a measured CPU instruction count.

For each executed eight-stage affine DirectBlock enclosure:
- RHS interval evaluations: 8
- derivative interval evaluations: 8
- cached L applications: 7
- current target witness calls: 8
- scalar inverse setups: 0
- beta blocks: 28
- counted nonnegative scalar add/multiply operations: 248
- existing witness verification flop count: 128

Each three-stage scalar DirectBlock enclosure records 3 RHS, 3 derivative, 2 L, 3 witness, 3 scalar inverse setups, 3 beta blocks, 21 counted scalar add/multiply operations and 12 witness verification flops. Missing-domain failure at stage 0 records the work already done: two cached L applications, one attempted derivative evaluation, and zero RHS or witness calls.

An eight-stage readout records 16 outward scalar multiply/add operations. Dense row construction additionally records 72 interval primitive operations (9 per stage). Main/embedded row loads have no dense polynomial work.

The final actual allocation test passed with stage_enclosure = 0 and readouts = 0 after setup for the exercised represented 2×2 case. It measures the hot-path operation and all three readouts using the test allocator; it does not claim allocation-free setup, arbitrary dimensions/providers, failure formatting or a speedup.

## Validation and repair provenance

All executions use Rust 1.94.1/Cargo 1.94.1 and the existing frozen offline vendor. Build budget is separate: two jobs, 600 seconds. Numerical tests run with one test thread, 512 MiB address-space limit, 300 CPU-second ceiling, 30-second suite timeout, and RAYON/OMP/OPENBLAS thread limits of one. This is a finite contract-validation pilot, not a benchmark.

- attempt01/EXECUTION.json: initial N03 13/13 pass and the approved N02 accessor regression 14/14 pass; all recorded inputs unchanged. Preserved as historical evidence, not as the final source result.
- attempt02_red/EXECUTION.json: the independently found N03-R1 post-outward overflow is reproduced on unchanged production source by the newly registered fourteenth test. Build exit 0, test exit 101; the admitted output is observed as bound = infinity. The before source is preserved beside it.
- attempt03_final/EXECUTION.json: authoritative repaired source, 14/14 pass, no failures/ignored/filtered tests; all recorded inputs unchanged. N02 regression is reused with explicit matching relevant source/oracle/Cargo.lock hashes.
- C9_REPAIR.md: minimal local arithmetic repair and exact discriminator, with the failed record retained.

The final run pins EXACT_RESULTS.json (independent full-block Fraction/scalar oracle), ACTUAL_TABLEAU.json, code, tests, core arithmetic/gain files and the runner/contract. Six affine sweep cases use actual loaded binary64 eight-stage coefficients. The scalar rational-original fixture is kept separate from its represented binary64 counterpart; the native interval comparisons use the latter. Huge exact-result numerator strings are never converted through f64; the oracle supplies upward conversion fields.

The scientific output remains deliberately limited: at h = 1/4 the affine main error is approximately 0.07924998, covered by DirectBlock 3.67877830 and Triangle 10.79854396. For D = diag(1/16,1), the actual main error is approximately 4.99534421, while the bounds grow to 456521.78 and 20734221.74. The latter is valid but very loose; enclosure validity is not useful sharpness or an economic win.

## Handoff

Implementation source and tests are frozen at the hashes in attempt03_final/EXECUTION.json. No additional numerical sweep or review loop is needed for this finite closeout. The parent owns the independent C9 record, reports/SSOT, publication and backup. The next pointer is V03-N04 (endpoint-dependent WRMS/full attempt guard); implementation stops at N03. N05/N06 readiness is a DAG matter for the parent, not permission to begin them here.

Applied skill context: physmath-research-loop 1.3.0 SKILL/CODING_LOOP with inherited project integration policy; Keystone implementation SKILL. The shared Keystone red.md locator was unavailable and did not change the acceptance contract. No preimplementation Rust red suite is claimed; the C9 arithmetic discriminator has an actual preserved red → local repair → green sequence.
