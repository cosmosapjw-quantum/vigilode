# Accuracy lane: R1–R10 theory and coding contract

Base: a890b8c9f7f68765897f9856f6bcdceb74cb943e. This unit is a correctness repair and bounded numerical validation of the prepared sparse RODAS5P dense API. It is not a new tableau, default solver choice, general dense-error theorem, or original-G0 promotion.

## R1 — Calculable question and domain

For an identity-mass ODE y'=f(t,y), a declared exact sparse JVP, finite forward span, and scalar or componentwise absolute tolerances, can the prepared sparse route enforce the already existing W-filtered interior estimate using its own factors, charge the additional work exactly once, and return reusable symbolic storage after recoverable/error outcomes?

Current direct call accepts Options::interior_error=WFilteredEnforce but calls integrate_rodas5p_fast_client_dense_observed, whose sink is Off. The protected api_policy wrapper prevents this with a refusal, but the legacy direct entry still exposes the mismatch. PreparedSparseCache also removes its client before calling an API that cannot return it on Err.

Completion requires a genuine WFiltered path, unchanged Off arithmetic, explicit refusal of unsupported Enforce, true counters, meaningful manufactured-solution/partial/error tests, and an error-safe cache. Original G0, frozen RDI plans, tableau, controller formula and production defaults remain unchanged. Empty span must execute no estimates.

## R2 — Reused and primary evidence

The authoritative current source identities are in SOURCE_MAP.json. Existing quartic construction is in rodas5p_fast_dense.rs; the protected dense route already uses DenseSink. Existing sequential and fast tests distinguish endpoint from dense error and contain Prothero–Robinson witnesses. Historical docs may describe earlier sampling policies; the current code samples every embedded-accepted attempt, independently of requested observation times.

Primary source: G. Steinebach, BIT Numerical Mathematics 63, 27 (2023), DOI 10.1007/s10543-023-00967-x, https://link.springer.com/article/10.1007/s10543-023-00967-x. Section 3, equations (3.4)–(3.6), constructs a quartic continuous extension; Section 4 distinguishes interpolated from step-end work-precision errors. The paper supports the dense-extension/order context. The W-filter transport below is a direct derivation of the repository's estimator, not a theorem quoted from that paper.

## R3 — Definitions, signs and scope

Time has units T; state components have units Y_i; f_i has units Y_i/T; J_ij has units Y_i/(T Y_j). Gamma and gamma are dimensionless. In transformed stage coordinates U=Gamma K, U_i has state units. The same dense rows satisfy D K = H Gamma K = H U.

Let p(theta), theta=(t-t_n)/h, be the dense polynomial, d=p'_t-f(t,p), and e=p-y. Taylor expansion gives e'=J(t,y)e+d+O(||e||^2); the plus sign follows from the chosen e=p-y. Initial carried error, nonlinearity, nonnormality and time variation remain separate from the sampled local defect. A single midpoint estimate is not a uniform interpolation or global-error bound.

## R4 — Competing constructions and decision

A. Refuse every non-Off prepared request. This repairs misleading semantics but yields no requested local accuracy control.

B. Reuse DenseSink and the prepared client's current W factorization for one auxiliary solve on every embedded-accepted attempt. It retains the existing polynomial, norm, controller and one-factor-per-attempt design. This is selected.

C. Reassemble/factor an independent midpoint Jacobian, or route automatically to sequential Enforce. This changes derivative/cost semantics and does not fulfill the same prepared-sparse path. It is deferred.

The old low-level client-dense function remains explicitly Off for compatibility. A new function with an explicit FastInteriorControl argument admits the additional client solve. Arbitrary stage clients must opt in to that function; callers that assume exactly eight stage solves are not silently changed.

## R5 — Constructive transport

Write d_r=sum_j H_rj U_j and Delta=y_{n+1}-y_n. The actual native form is

p(theta)=(1-theta)y_n+theta[y_{n+1}+(1-theta)(d_0+theta(d_1+theta d_2))].

Expanding gives coefficients y_n, Delta+d_0, d_1-d_0, d_2-d_1, -d_2. Therefore p(0)=y_n, p(1)=y_{n+1}, and

p'_t(1/2)=[Delta+(d_1+d_2)/4]/h.

The midpoint defect is d_m=p'_t(1/2)-f(t_n+h/2,p(1/2)). With A=I-h gamma J_0, the existing estimator is

E=A^{-1}(h/2)d_m.

The prepared client factors the unscaled W=I/(h gamma)-J_0=A/(h gamma). If W q=(h/2)d_m, then q=h gamma E, hence E=q/(h gamma). The extra division is essential. W has inverse-time units, (h/2)d_m has state units, q has state*time units, and E again has state units.

Define s_i=atol_i+rtol max(|y_{n,i}|,|y_{n+1,i}|). The native zero-scale convention is z_i=0 when E_i=s_i=0 and |z_i|=infinity when s_i=0 but E_i!=0. Otherwise z_i=E_i/s_i. The interior norm is eta=sqrt(sum_i z_i^2/n). The controller receives max(eta_embedded,eta) for both the accept/reject decision and its next step proposal. Any failed RHS or auxiliary solve is an attempt failure; no dense segment is appended.

The prepared solve already holds W for all eight transformed stages. An auxiliary solve must add one linear_solves charge in the driver and let the client charge direct_solve_calls or iterative work. Charging direct_solve_calls in both places is incorrect. No new Jacobian/factorization is needed for the estimate.

For the scalar constant-defect linear model with lambda<0 and zero initial error, e(h/2)=d*expm1(h lambda/2)/lambda. The estimator ratio is R(z)=z/[2(1-gamma z)expm1(z/2)]. Its limiting values are 1 as z->0 and 1/(2 gamma) as z->-infinity. This diagnoses stable filtering; it is not a bound for nonlinear/vector solutions.

## R6 — Adversarial checks and independence

The expanded quartic derivative, W scaling, zero-scale convention, accounting ownership, no-new-factor requirement and empty-span case were checked against the actual code. Independent parent R6 review confirmed e=p-y gives the plus-defect sign, W scaling and state units, and the midpoint-indicator limitation. It requested a large-step interior-rejection witness, not only nonzero estimate counters, and checks that Off has unchanged control/reuse behavior. Parent also cross-checked the polynomial derivative with Wolfram; that separate tool receipt belongs to the integrated unit evidence.

Counterexample to a stronger inference: for arbitrary p(theta)=theta^2(1-theta)^2 and f=0, endpoint residual states and midpoint defect vanish but the midpoint state error is 1/16. This is an arbitrary quartic witness, not a polynomial generated by a native RODAS step. It excludes treating midpoint-defect sampling alone as a uniform theorem.

## R7 — Executed lightweight checks

math_check.py executed with exit 0. MATH_CHECK.json records three rational endpoint/derivative checks, three exact scalar W-scaling checks, six finite stable-filter ratios and the quartic witness. MATH_RECEIPT.json records command, hashes and duration. These assertions are finite algebra checks, not convergence or implementation validation. No Rust build ran in the theory phase.

## R8 — Scientific judgment

The transport identity is derived exactly under nonsingular W, h>0, gamma!=0, identity mass and matching current J_0. Native floating evaluation will retain the existing operation order. The prepared sparse omission is an implementation/API defect, not an order-condition defect. Reuse of the existing estimator is justified; improved actual dense accuracy remains a finite numerical claim to establish on manufactured witnesses.

Generic stiff dense/global accuracy and original G0 remain unresolved by this repair. Successful tests will not authorize a default/release change.

## R9 — Computational contract and ownership

- rodas5p-integrators/src/rodas5p_fast.rs: an auxiliary solve entry that charges linear_solves and dispatches Client through its own solve_in_place accounting, while preserving existing dense/banded arithmetic and checks.
- rodas5p-integrators/src/rodas5p_fast_dense.rs: DenseSink uses the counted auxiliary solve; new explicit-control client dense entry; old function forwards Off.
- rodas5p-integrators/src/lib.rs and client_stage.rs: export and document the new opt-in contract.
- vigilode/src/solve.rs: actual requested WFiltered dispatch, explicit Enforce refusal, and an internal return-on-error helper for prepared clients.
- vigilode/src/routing_a2.rs: validate before taking client and restore it on every native return.
- vigilode/src/api_policy.rs: admit WFiltered only for retained continuous output; keep endpoint Off and unsupported requests before callback/cache take.
- vigilode/src/error.rs: precise prepared-control refusal.
- vigilode/src/solution.rs: new non-exhaustive sparse-dense work variant containing actual interior counters; preserve existing Off record shape.
- vigilode/src/selection/frontend.rs: map the new work variant to the existing sparse route.
- New focused prepared_sparse_interior_contracts tests; minimally update the old wrapper test so only Enforce remains unsupported.

No cost-lane, original fixture, existing evidence, tableau, controller or frozen-plan edits.

## R10 — Checkpoint and next bounded execution

Theory artifacts and the independent R6 algebra review are complete for this narrow transport contract. Next is the coding contract below, after parent authorization of ownership. Historical evidence is reused as context, not marked rerun. Expected output is a native accuracy repair plus exact counters and typed failure preservation; a speed claim is outside this lane.

## C1–C10 execution contract

C1: freeze the base and source map above. Before production edits, add a focused existing-API red witness: prepared default WFiltered on y'=lambda(y-sin t)+cos t with lambda=-1e5, y(0)=0, [0,2], rtol=1e-6, atol=1e-8, h0=1e-3. A 201-point interior max must be <=2 tolerance units; baseline is expected to violate it. Another red witness requests Enforce or invalid inputs, then reuses the same cache on valid Off.

C2: use the exact code map in R9; identify control/readback and cache error sites before editing.

C3: implement R5 with no formula changes; distinguish endpoint embedded truncation, interpolant error, linear solve error and rounding. Same requested nominal tolerance does not imply matched global error.

C4: one accuracy build process, at most two cargo jobs, numerical threads one, no simultaneous build on the same target directory with another worker. Native/test command cap 120 seconds unless compilation needs its separately declared 600-second cap. Parent coordinates shared target/build timing.

C5: implement B, safe cache recovery, truthful sparse-dense stats and wrapper support. Preserve every old Off entry and route identity. Unsupported Enforce is explicit before callbacks. No automatic assembly permission is added.

C6: focused tests exercise direct legacy and policy entry, Off bit parity, scalar/uniform vector atol parity, zero-scale state, empty span, unsupported/input errors with callback0 and later cache reuse, native partial/fatal callback, and auxiliary-solve failure accounting.

C7: actual PR sinusoidal manufactured solution and exact constant-zero solution; verify nonautonomous partial_t=-lambda cos(t)-sin(t), sparse JVP=lambda*v, IC/solution, endpoint and requested-grid errors separately. Use retained polynomial through Solution::at, not solver endpoints disguised as dense samples.

C8: freeze rtol=[1e-4,1e-6,1e-8], atol=0.01rtol, lambda=-1e5; report max normalized and absolute dense errors and counts for Off/WFiltered at all three levels, compare native dense reference within numerical tolerance, record all failures. Work ledger must show exactly one additional RHS and one backsolve per successful sample, no extra factorization. Timing is diagnostic only. Add a nonstiff manufactured polynomial witness for actual dense order where feasible; do not claim formal order from tolerance sweeps.

C9: one independent root/dedicated review of dangerous numerical/accounting/cache paths, then only fixes driven by concrete findings. No recursive audits.

C10: preserve exact commands, input/source/binary hashes, failure and success logs and result summary; parent performs repository integration/backup/normal push/remote verification. Return verified scope and remaining obligations.

## Completion addendum — executed C9 scope and C10 evidence

The original contract above is preserved as the pre-implementation record. After root's actual code review, the same unit was narrowly extended to refuse non-Off at the private separable dense entry, whose selected router path otherwise silently executed Off. This is a C9 finding repair, not a new algorithm/research cycle. C9_REVIEW.md records the exact caller conditions, setup failure, meaningful guard-off RED, restored-guard GREEN, and limitations.

C1–C8 executed the initial3-case baseline RED, implemented the selected transport/cache correction, and passed40 contract cases with exact/reference manufactured checks. C9's final corrected focused suite passed13 cases; the other28 cases had already passed on the same final production sources. C10 records41 unique passing cases across those runs, full failure histories, bounded commands, exact source/binary identities and final historical Off parity in REPORT_KO.md, RESULT.json and FINAL_SOURCE_MAP.json. This is a completed bounded correctness unit; repository commit/backup/push/remote verification remains parent integration work. Final evidence does not promote original G0, production default, order or speed claims.
