# V03-N03 — independent R6/C9 review

## Final disposition

Primary mathematical verdict: **proved as written**, for the conditional V1 / Proposition S statement under its fixed-attempt, norm, inverse-gain and tube-wide derivative hypotheses.

**C9 disposition: accepted within the declared finite analytic scope.** One material finding, N03-R1, was reproduced, repaired and closed. There is no remaining current-task blocker from this review. The final N03 runtime evidence is 14 tests passed, 0 failed, exit 0. The unchanged N02 regression evidence is 14 tests passed, 0 failed, exit 0. These are implementation results on the registered finite fixtures, not a blanket production-solver qualification.

The supported claim is an opt-in enclosure for a declared represented autonomous affine or scalar-quadratic problem, with matched frozen state/equation infinity norms, admitted original N02 evidence, and valid tube/arithmetic leaves. Implemented storage capacity is n<=8, s<=8; actual runtime fixtures exercise n=1,2 and s=2,3,8. Parent-owned node disposition/publication remains separate.

Base commit: 231bfbb9d2c2ad00dc3ea7d53c30b568db4aab81. The initial complete code pass and targeted repair are tied to independent_review/AUDITED_SOURCE_INITIAL.json and AUDITED_SOURCE_FINAL.json. The preserved pre-repair source matches the initially reviewed module. All final runtime input hashes match the current files.

## Claim, dependencies and mathematical review

With the same starting state and fixed target,
D=M−h gamma L, r_i=rhs_i(khat_<i)−D khat_i, d_i=k_i−khat_i.
Direct subtraction and the segment integral give
D d_i=r_i+sum_(j<i) h(alpha_ij Jbar_i+Gamma_ij L)d_j.
R_i=sum_(j<i)|alpha_ij|a_j encloses the argument displacement using only prior stage radii. The convex tube therefore contains the complete exact-to-computed argument segment. A tube-wide coupling bound beta_ij and a matching inverse gain kappa imply
a_i=kappa(eta_i+sum_(j<i)beta_ij a_j).

No contraction involving the unknown a_i, replacement L=J, or commutation of matrix blocks occurs. K-stage increments have state units and readouts contain no additional h. The scaled norm maps are X→E for beta and E→X for kappa. The norm bound controls same-row exact assembly, with main, already-differenced embedded and dense rows kept distinct.

The dependency leaves are fixed equations/conventions, direct integral/norm arguments, and the explicitly named residual/gain/derivative input assumptions. The exact examples test discriminating finite cases; they do not replace the proof. The detailed normalized claim, direct reconstruction, units, obligation matrix and independent provenance are in independent_review/MATHEMATICAL_REVIEW.md.

## Finding N03-R1 — closed

**Object:** crates/rodas5p-integrators/src/frg_stage_enclosure.rs scalar upward-bound helpers and output accumulation, using the existing directed arithmetic primitives.

**Observed defect:** an Ok result from an upward f64 operation was assumed to be finite. Core add_up checks the nearest result before its final outward adjustment. For add_up(f64::MAX,1), the nearest result is f64::MAX, the exact TwoSum remainder is 1, and next_up returns +infinity. The original N03 code could return a successful OutputContamination with an infinite bound.

**Valid counterexample:** two stages, scalar represented D=1/2, h=1/2, affine f(y)=1, L=0, y0=0, khat=(0,0), alpha=Gamma_off=0 and finite main row (f64::MAX,1). The exact stage radii are (1,1). The final main-bound sum is add_up(MAX,1). This is an admitted scalar/tableau input and does not use an arbitrary callback.

**Actual red evidence:** implementation_evidence/attempt02_red/EXECUTION.json and its stdout/stderr preserve the unmodified production module with the new regression. The test printed a successful bound of inf and failed with exit 101: 0 passed, 1 failed. The preserved source hash is adbcc796349546c133af825342f53e43bfd063606a8fa6feb499a007fe5f7eb6.

**Smallest repair inspected:** a local finite_nonnegative check now validates the final returned scalar values after upward add/multiply/divide. It covers stage bound sums/products, existing and scalar inverse gains, residual normalization and output accumulation. The original core directed.rs and residual_gain.rs remain unchanged. The repair neither clamps the value nor weakens the test.

**Closure evidence:** the exact new regression finite_readout_overflow_after_outward_adjustment_is_rejected passed in the final 14-test suite and now requires ArithmeticOverflow. The targeted before-to-after source diff was read once; the final actual logs and their source identities were read. N03-R1 is closed, with the red evidence retained. No additional reviewer or Rust execution was used.

No other material defect was found in the one source-reading pass.

## Source-to-mathematics correspondence checked

| Obligation | Disposition | Actual basis |
|---|---|---|
| True residual sign and same start | passed | Formula reconstruction and exact block/scalar fixtures |
| Noncircular tube | passed | Exact interval Yhat assembly and inflation by scale*R_i from prior radii |
| Whole-tube derivative leaf | passed for declared classes | Constant affine derivative or scalar polynomial interval derivative with explicit domain containment |
| Current target/RHS/candidate | passed | Original N02 current-pair witness, lower-endpoint point RHS and complete RHS interval-minus-point defect |
| Gain origin and scalar extension | passed | Original GainEvidence retained; scalar reciprocal of actual target interval excludes zero |
| Norm transport | passed within restriction | Matching frozen metrics required; distinct state/equation metrics explicitly unavailable |
| L distinct from J / noncommuting blocks | passed | Separate fields and direct block norm; independent full block solves and order mutant |
| Output coefficient identity and units | passed | Bound context supplies actual b/btilde/dense rows; no extra h or redifferencing |
| Dense whole-domain bound | passed mathematically and source-inspected | Interval evaluation of actual polynomial over declared Theta; runtime domain and endpoint assertions |
| Outward arithmetic finite results | passed after R1 repair | Local post-adjustment checks and observed red-to-green regression |
| Arbitrary native callback equality, general norm transport | out of scope / unavailable | No such leaf is manufactured |
| Rounded endpoint/dense assembly, LTE, global flow, adaptive branch, speedup | out of scope | Not included in the returned stage-contamination quantity |

The represented target D is authoritative and the declared mass is M=D+h gamma L. A shifted target requires bit-exact correspondence between the supplied frozen L and the target's stored Jacobian. Only Exact assembly uncertainty and represented binary64 analytic input are admitted. The caller must preserve the existing directed-arithmetic environment assumptions during use.

The original N02 witness certifies its recorded point RHS and current candidate. Adding the analytic RHS interval minus that point correctly encloses the true stage residual; a forward-correction bound is not substituted for eta and multiplied by kappa twice. Original GainEvidence, the actual analytic problem, candidates and context remain bound to their derived outputs.

Actual dense source gives
C_i(theta)=theta*b_i+theta*(1−theta)*(d0_i+theta*(d1_i+theta*d2_i)).
Every coefficient is interval-enclosed on the declared Theta subset of [0,1]. Point checks are explicitly finite checks; interval algebra and the norm inequality supply the uniform statement.

Existing-file changes are five read-only AttemptContext getters and one module export. No N02 algorithm or acceptance threshold was changed.

## Actual computation and runtime evidence

| Evidence | Observed result | Interpretation |
|---|---|---|
| independent_review/RUN.json | 27 assertions, exit 0, Python 3.12.3 / SymPy 1.14.0, 0.382 s | Independent exact finite examples |
| EXACT_RUN.json | 8 fixed cases, 190 assertions, exit 0, 0.135 s | Primary exact rational oracle using actual represented coefficient arrays |
| implementation_evidence/attempt01 | N03 13/13 and N02 14/14, exit 0 | Initial finite implementation pass; predates the newly found R1 regression |
| implementation_evidence/attempt02_red | New regression 0/1, exit 101, bound inf observed | Reproduced material defect on pre-repair code |
| implementation_evidence/attempt03_final | Build exit 0; N03 14/14, exit 0; empty test stderr | Authoritative final N03 runtime |
| Final allocation/work fixture | stage enclosure 0 allocations; three readouts 0 allocations | Measured for the registered represented affine fixture, not every admitted route |

The independent run uses an independently selected two-state, three-stage affine problem with unequal norms and a full 6x6 solve. Its coupling blocks, J and L do not commute; an incorrect operator-order rewrite is discriminated. It separately reconstructs the original scalar handoff:
- triangle radii (1/360, 51413/14515200, 10554700407289/948109639680000);
- direct radii (1/360, 44441/14515200, 9573389313841/948109639680000);
- exact main contamination 367103311/4063327027200;
- exact embedded contamination 12801860431/2708884684800.

The independent affine rows are explicitly synthetic. Actual native-row coverage comes from the separately read parent oracle and Rust tests. The parent oracle directly solves the full 16x16 affine block equation by Fraction Gaussian elimination, independently reassembles residuals, and uses actual exported main/embedded/dense rows. The actual coefficient-bit test passed. Original rational nonlinear inputs and their exact binary64 counterparts remain distinct.

The h-axis affine cases hold D and L fixed and therefore change the implied M=D+h gamma L. They are finite step/coupling stress cases, not a same-ODE step-size convergence experiment. Broad bounds in the kappa=16 case remain valid-but-wide; their practical usefulness is limited and no speedup/accuracy-order claim follows.

Final execution:
- runner: python3 research/vigilode_v03/N03/implementation_evidence/run_review_repair.py final;
- bounded offline Cargo build with --frozen, profile measurement, two jobs, the recorded preserved vendor;
- test executable run with --test-threads=1 --nocapture;
- Rust 1.94.1, Cargo 1.94.1;
- final build 51.25807460397482 s, final tests 0.02061037498060614 s;
- runtime ceiling 512 MiB, one thread, 30-second suite timeout; build ceiling 600 seconds;
- before/after inputs unchanged.

N02 regression is reused from attempt01: actual 14/14 and exit 0, with its relevant code/oracle/Cargo.lock identities unchanged. The only later production change was the independent N03 scalar-result validation, with no N02/core diff. No redundant N02 or reviewer Rust rerun was needed.

## Final identities and review provenance

Authoritative runtime record:
implementation_evidence/attempt03_final/EXECUTION.json
SHA256 a3e1d68cbf83e72702234e6ae6ec507c1b50dcbd4abfefcb1917ff6515549c36.

Final module SHA256:
4384b59bbc6d84ca1d96fdc9dfc6562490334f17e329648e7efa364db77573d3.

Final integration-test SHA256:
e28b97bc6a4684583e8d26e3a810b20a9d889d9b20f3c9d45b4ed4bd6157a554.

The reviewer read the initial full implementation/tests, the targeted R1 repair diff/regression, the runtime runner and final/negative logs. A final selective identity readback verified every runtime input against current bytes. Hashes link the actual source/run; they do not prove mathematical inequalities.

Review independence: delegated mathematical reconstruction and separately written exact computation from raw handoff equations; primary oracle and production code read afterward. One bounded independent pass with one productive repair episode. Reviewer Rust runs: zero. No recursive delegation, no source edits, no commits/pushes/deletions, no N04 execution. Reviewer writes are confined to REVIEW.md and independent_review/.

skill_context_used:
- physmath-research-loop 1.3.0: SKILL.md; POLICY_INTEGRATION.md; THEORY_LOOP.md R6; CODING_LOOP.md C9; SUBAGENT_MODE.md.
- mathbox:proof-audit 4.0.0: SKILL.md and the general-logic/computation-dependent obligation checklist.

The current review is complete. The strongest safe implementation statement is the finite analytic capability above with actual runtime evidence. Further native callback integration, generic derivative/gain certification and downstream global/adaptive claims remain separate existing-node work. No further execution is requested by this review.
