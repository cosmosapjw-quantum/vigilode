# V1 — Scientific validation of the frozen fixed-L candidate

## Decision

V1 is **COMPLETED_NEGATIVE_SCOPED** for broad solver promotion. The frozen existing ARK43 + K1 transport implementation has verified finite trajectories on supported declared fixed-L systems, classical endpoint behavior approaching fourth order, and explicit rejection of unsupported/singular inputs. It does not establish a uniformly high-order stiff solver or complete target coverage. No candidate, controller, tolerance policy or frozen source was changed after observing the corpus.

All 20 primary models received independent references: ten new RDI cases and ten historical adversarial regression cases. Eighty Radau/BDF calls completed, with two tolerances per method. All 20 tight independent disagreement proxies are below 1e-10, the 1% reference threshold for the strictest target 1e-8. The largest proxy is 1.2675138462824437e-11 on H04. These are empirical proxies, not certified enclosures.

The 300 adaptive candidate rows comprise **263 completed finite trajectories, 30 unsupported rows and seven attempt-cap incompletes**. The independent observation checker found no false successful completion among the 263 success rows. Target attainment, using the complete RDI requested-time metric and reference proxy, is **20/30 new case-target cells** and **28/30 historical cells**. These cohorts remain separate. Unsupported rows and misses remain in the denominator.

## Identity and actual implementation

H2 terminal f00eba07920eceff652c880aeaafa5b3d0ba4fdf froze source b3522ac3fc9e72c213e883e52099519c9e662078 as `RDI-K1-ARK43-TRANSPORT-FIXED-L`. The candidate is existing `ImexRosenbrockWorkspace` ARK4(3)6L2SA with `MatrixFreeKrylovImexLinear` fixed-source physical-image transport. It is not H2's rejected Richardson mixed graph. Source pins and their original commit/tree are independently authenticated in `SOURCE_PINS.json`. The six runtime/library pins remain byte-identical; the old training example has later test-only additions.

The independent observation driver was compiled from 00366d6a1e9f4ede2567b2ea27e5a1390f10dbc3, SHA-256 347364343ebc392ddba193c3d475ae2978774c8fecbae7c815d27cb696c635c2. The exact driver bytes are included in this V1 branch, so reproduction requires H2 plus V1 rather than a V2 terminal port. Measured binary SHA-256 is deedef50a7f7f74d275e126cfc43646185a4ccd03f4395d2c8e7ecee5853139a. The candidate's GMRES restart40/maxArnoldi400, native stage tolerance override, cap8/prefix4 transport policy and identity preconditioner remain frozen.

The current adaptive trajectories are the corrected native cubic-dense batch also used by V2. The first observation driver mistakenly used integrate_observed, which clipped steps at every requested interior time. That experiment was authentic but did not match the frozen H2 output policy. Its300raw trajectories and prior reports/results remain under OBSERVATION_CLIPPED, with old terminal5d1ed32 retained in ancestry. The corrected driver calls integrate_dense_observed with only [0,T] as the integration schedule, then native dense.evaluate_into at all12 requested times. This implementation/observer error changed no candidate coefficients, controller or linear policy. All300affected K1 rows were rerun. References80, fixed49, fixtures and model checks are reused with their original binary provenance; their paths were unaffected. See OBSERVER_REPAIR.json and OBSERVER_AUTHENTICATION_REVIEW.json.

The adaptive trajectories are the same actual native calibration batch used by V2. V1 copies all 300 raw candidate observations and authenticates their hashes, independently checks equations/inputs/references and recomputes the metric. This is independent scientific validation of shared native observations, not a second native experiment. V1's graph dependency remains H2 only; no conclusion or output port from V2 is consumed.

## Equations, references and structural checks

The exact semidiscrete models and derivative formulas are in `THEORY.md` and `models.py`. H02/H03/H04 use exp((L+A)t)y0, crosschecked with tightened independent Radau/BDF. Nonlinear references use independent SciPy analytic sparse Jacobians at rtol2e-11 and3e-14 with atol0.01rtol. H05/H06 primary initial deviations are nonzero and use integrated references; g(t) is used only for separately declared exact manufactured order controls.

Native and independent F/G/full-RHS/JVP evaluations agree on a nontrivial diagnostic state/time for all 20 models. All represented initial vectors and probe vectors match exactly. Maximum full-RHS relative difference is 1.0345e-14 (IMEX-2 cancellation); maximum native/independent JVP difference is about 1.3e-15. Independent analytic-Jacobian versus central directional finite-difference checks have maximum relative error 1.2491e-9 (ADV-1), below the preregistered 2e-7 check threshold.

Periodic diffusion checks verify constant annihilation, zero row/column sums, symmetric positive face conductances and negative sampled quadratic forms. Maximum row/column-sum discrepancy is 2.49e-14. Full reaction-diffusion mass is not conserved: the correct sum(rhs)=sum(reaction) identity agrees to 1.71e-13. H08's centered periodic advection is exactly skew in the assembled matrix. No continuum/spatial convergence claim is made.

H03 is a genuine nonnormal amplification case. The sampled Euclidean semigroup norm reaches 1642.621945414167 at T=0.4 despite all eigenvalue real parts <=-20; the nonzero commutator norm is 1587.4507866387544. Negative eigenvalues alone would not justify a non-amplification claim. References and errors use the same represented finite-dimensional problem.

## Fixed-step order and failure evidence

The fixed ladder has seven models/diagnostic families and seven step counts 8,16,32,64,128,256,512. All 49 runs return complete finite observations whose clocks and independently computed errors are verified. **This is observation validity, not 49 accuracy passes.** All original raw trajectories, large errors and floor flags remain in `FIXED_ANALYSIS.json`.

| Case | Endpoint behavior in resolved part of the ladder | Dense/interior interpretation |
|---|---|---|
| H01 | slopes4.126,4.065,4.033 before the conservative reference-floor flag | observed slopes near4 in resolved nonstiff range |
| H02 | slopes4.047,4.009,4.003,4.002 | coarse stiff interpolation transient; later finite slopes vary and approach4 |
| H03 | slopes3.158→3.952 as h decreases | nonnormal and off-grid transients; no single universal fitted dense order |
| H04 | resolved endpoint slopes3.461→3.981 | first coarse steps are unstable; later resolved dense slopes approach4 |
| H05EXACT | finite fixed-L stiff endpoint slopes2.869→1.092 | late interior slopes near2; no uniform fourth-order stiff claim |
| H05HL | fixed hL endpoint slopes0.761→0.994 | observed interior slopes near1; the problem family changes with h |
| H07 | endpoint slopes4.018,4.006,4.002 before floor | off-grid errors decrease, then approach reference/roundoff floor |

H04's step8 and step16 global errors are approximately 8.3859e19 and 3.3421e9. Corresponding huge adjacent log ratios are stability transitions, not order estimates. H05EXACT's step8/16/32 interior errors are approximately22.40,5.71,1.32; these coarse failures are explicitly retained. The fixed native API hardcodes attempt rtol=atol=1e-12 and uses its original shifted-solve policy. The CLI rtol value1e-9 is not the fixed-step linear tolerance. Stiff order observations include this actual policy.

For H05HL, L is scaled by nsteps/512 so hL stays fixed; exact g is the manufactured solution apart from represented initial/function evaluation roundoff. A 64epsilon floor is a diagnostic for excluding near-roundoff slopes, not an error certificate. H05EXACT keeps the original L but the tested range remains stiff. These finite results do not prove the eventual classical limit fails for one fixed smooth ODE, and they do not prove a general impossibility theorem.

## Adaptive support and missing targets

The native candidate is legal for declared immutable homogeneous linear G=Ly, identity mass, real physical coordinates, n<=8192, identity preconditioning, and smooth nonlinear/nonautonomous explicit F. H06's time-varying G and H10's nonlinear G are rejected before candidate stepping. Rewriting their split to enlarge support was not part of the frozen evaluation.

| Cohort/case | Target status | Smallest completed requested-time error |
|---|---|---:|
| New H01,H02,H07,H08,H09 | all three targets attained | see full per-case table in `SUPPORT_DOMAIN.json` |
| New H03 | 1e-4 and1e-6 attained;1e-8 missed on frozen grid | 1.2325164997484425e-8 |
| New H04 | 1e-4 and1e-6 attained;1e-8 missed on frozen grid | 2.8775676910169643e-8 |
| New H05 | 1e-4 attained;1e-6 and1e-8 missed; six tighter runs incomplete at10000 attempts | 5.9503708742066005e-6 |
| New H06,H10 | unsupported, all six case-target cells retained | unavailable |
| Historical ADV-2 | 1e-4 and1e-6 attained;1e-8 missed on frozen grid | 2.5034149633382458e-8 |
| Historical IMEX-6 | 1e-4 and1e-6 attained;1e-8 missed; tightest run incomplete | 2.2210497806379076e-8 |
| Other eight historical models | all three targets attained | per-case values retained |

Historical IMEX-6 has one incomplete tightest run and does not attain1e-8 on the frozen cubic-dense grid; no incomplete result was discarded. The smallest-error witness in this table is for scientific coverage only and is not a timing selection. V2 owns strict matched-error pair selection and economy.

## False success, review and final scope

Nine independent observation tests reject truncated arrays, NaNs, wrong clocks, incomplete/missing final time, a reported failure with a full array and changed represented initial data; they also distinguish the required1e-30 norm floor from the historical floor1. The actual frozen K1 backend was invoked on singular W=I-shiftL=0 with nonzero RHS. It returned typed GMRES Arnoldi-breakdown failure, with true residual1 exceeding1e-9; it did not report a successful solve. Native incomplete rows are never converted into accuracy successes.

The native subagent `closure_review` performed one independent review using the original saved arrays and equations. Its separate recomputation of all20 reference proxies differed by at most9.09e-28, and all49 fixed endpoint/interior/global errors agreed exactly. The review's substantive wording correction—distinguishing observation verification from accuracy and excluding unstable coarse slopes from order interpretation—is incorporated above. After the material observer defect was found, the same bounded review authenticated the exact H2 observer call path and rechecked the corrected300adaptive rows. This continuation addresses a changed implementation dependency; no candidate search was introduced.

A20/G84/IMEX18 historical archives and their original conclusions remain separately registered in `HISTORICAL_REGISTRY.json`; they are not relabeled as new candidate coverage. The original G0 was not requalified. The frozen classical order4 endpoint cannot support its mandatory observed order>=4.8 requirement. This node establishes a reproducible finite support/failure map for the narrower kernel; it grants no economy, production default, release or novel mixed-method adoption authority.
