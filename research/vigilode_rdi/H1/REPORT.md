# H1. One-step equivalence for DOPRI5, RODAS5P and ARK43

**Outcome: COMPLETED_POSITIVE_SCOPED.** The new research evaluator imports all three native coefficient sets, executes the typed stage graph, and exposes stage states, state increments, main/embedded/defect and dense results. The executable accepts arbitrary finite two-dimensional matrices, a positive step and a starting state within its documented model class. The algebra and its limits are the two public H1 ports. The current research harness is MathHarness-VigilODE 0.3.0+rdi.

## Numerical results

Five fixtures used h=1/8: the H0 noncommuting pair, the two zero-partition cases, a scalar operator, and a split system with a quadratic explicit term. All 15 rows passed both comparisons. Numbers below are maximum absolute differences across inspected channels, including stage vectors. The WRMS metric is included where exposed by the original driver.

| Control | Stage layers | Sequential shifted solves | Existing native vs evaluator | Independent 80-decimal oracle vs evaluator |
|---|---:|---:|---:|---:|
| DOPRI5 | 7 | 0 | 4.44e-16 | 1.11e-15 |
| RODAS5P | 8 | 8 | 5.24e-15 | 3.33e-15 |
| ARK43 | 6 | 5 | 4.44e-16 | 4.44e-16 |

DOPRI and ARK native callback states were observed directly. DOPRI increments and ARK's two increments and embedded output can be rebuilt from these states. ARK's native weighted error norm checks that reconstruction. RODAS exposes the raw U stages. The three native high endpoints and all dense midpoints were obtained from the original drivers/official dense APIs. The oracle lifts independent SciPy DOPRI coefficients, ARK fixture rationals, and RODAS snapshot decimal literals, and solves a monolithic block system for each linear fixture. The nonlinear fixture uses its own stage recurrences. Signed defects use high minus low. NATIVE_CONTROL_COMPARISON.json and INDEPENDENT_ORACLE.json retain channel-level errors.

At (1,2) the sum of H0's two noncommuting matrices acts along a single eigenvector. The independent reviewer added caller-specified off-axis linear and nonlinear inputs plus the doubly zero field (9 additional comparisons, largest scaled error 7.70e-16). A second black-box experiment held F+G fixed at (2,−1) and reallocated the whole field to each partition. DOPRI gave identical endpoints, unsplit RODAS changed by at most 1.67e-16, and ARK's endpoint changed by 6.75917e-5 and 6.28823e-5 respectively. The independent oracle reproduced each map. Both-zero controls were exactly constant. See C9_PROBE.json and LIMIT_REPLAY.json.

## Two distinct precision limits

1. In exact stage coordinates U=ΓK maps the raw and canonical RODAS forms. At binary64 precision the existing directed module bounds the coefficient discrepancies by 1.94e-14 for the Γ identity and 1.71e-13 for dense rows. These are coefficient enclosures, distinct from measured trajectory errors. Setting W=0 in the pinned RODAS tuple gives scalar cubic coefficient 0.12305527569942785, which differs from DOPRI's 1/6.
2. For the implicit-only ARK scalar test u=(I−z A_I)⁻¹1, write u=w+s/z+O(z⁻²). The explicit first row fixes w₁=1 and s₁=0. The remaining rows solve A_I w=0 and A_I s=w−1. An output with row b has expansion z bᵀw+(1+bᵀs)+O(z⁻¹). Exact rational arithmetic on the Kennedy–Carpenter endpoint fixture gives limits 0 (main) and −3/20 (embedded). Lifting the **compiled binary64** endpoints to exact dyadics gives a main limit −6.155671947386296e-16 and a nonzero embedded leading coefficient 4.3383277312445964e-18. The compiled midpoint dense leading coefficient is 8.828510432966069e-19. At z=−10²⁰ the latter two scalar responses are approximately −433.983 and −87.785. These rational probes characterize a formal large-|z| limit of the represented tableau. They do not describe the observed H0 stiffness range. The harness now distinguishes tolerance-screened constants from exact existence of the endpoint/dense limits. Exact fractions are in ARK_STIFF_LIMIT.json.

## Mutation and module reuse

H0's reference arrays (11×512 and 11×256) and all 34 pilot output arrays were read back against the pinned commit. An independent stdlib norm replay differed from the recorded errors by at most 4.24e-22 and reproduced 0/6 strict matches and 4/6 joint ceilings. Twelve of sixteen ARK pilot rows had a larger full-trajectory error than terminal error, and a calibration run took 2001 accepted steps. These facts motivated full stage, estimator and dense probes alongside the main endpoint.

Round one changed equal-and-opposite coupling weights, an embedded-weight pair, and an endpoint-preserving dense coefficient pair. Round two combined the three blind spots of the scalar/main-only check. This used one baseline plus four changed recipes, one native evaluator and zero new solver candidates. Equal-scalar main output detected 0/4 perturbations. Noncommuting stages, embedded and half-step dense outputs together detected 4/4, as did the inherited coefficient admission screen. The dense-only difference at half step is exactly (−2,−4)/2048.

The existing directed interval verifier produced finite reports for the unmodified and dense-only recipes. Three modified recipes try to construct an infinite interval in the legacy finite-interval type. The native error is retained for each; exact nonzero embedded leading terms independently explain the divergence. Their statuses are verifier errors, not native mathematical certificates. The nonzero values in recipe order are −8091305/3092754432, 1/32 and 88557271/3092754432. No new holdout, reward update or solver promotion occurred.

The harness cubic envelope previously used a sampled maximum. For p(t)=t−t³, finite rational samples miss the interior maximum 2/(3√3). The new routine isolates derivative roots on monotone intervals and uses a rational Lipschitz upper bound. Constant-term bounds and actual stiff-limit existence are independently reported. The native package version and 17-file manifest now agree; the historical v0.1 manifest identity is preserved in the updated provenance.

## Cost, validation and handoff

An optimized single-core diagnostic used 32 warmups per arm and seven paired batches of 1000 calls. On the same 2D evaluator with identical outputs, revalidating the graph at every step added median paired deltas of 168 ns (DOPRI), 142 ns (RODAS) and 85 ns (ARK); the prevalidated path is the default in this example. Native-control timings use their original GMRES/sparse LU or explicit workspaces, counters, and their own acceptance machinery. These different cost bundles supply no G0 or end-to-end speedup claim.

Rust interval/ARK contracts passed 4/4 and existing IMEX driver contracts 5/5. MathHarness passed 24/24; the oracle rejected four deliberately invalid records. The source review corrected DOPRI defect-weight rounding and added checks for nonfinite stage components and true residuals; all comparisons were rerun on the final binary. Existing compiler warnings remain visible in the logs. These focused tests cover H1; no full workspace release test or new original-G0 measurement was performed.

T1 consumes these coefficients and distinct exact-J/independent-W semantics for mixed tree equations. P1 consumes the split identity and noncommuting witnesses. K1 consumes the shifted operators and raw/canonical residual conventions. Start each authorized future branch from the same published H1 evidence. The coordinator is updated separately. This submission executes H1 only.
