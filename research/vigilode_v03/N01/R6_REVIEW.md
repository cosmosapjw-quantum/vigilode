# V03-N01 R6 independent theory/source review

## Disposition and scope

**R6 disposition: confirmed within the stated fixed-attempt algebra and source-inspection scope.** No material mathematical error or current-task source-semantic contradiction was found in the reviewed representation bridge. One delivered-record reference mismatch is confirmed and has a two-field correction; it does not affect the mathematical result. Native BR03 characterization and final node disposition remain the parent's work.

Reviewer: the separate `/root/n01_review` agent, using the supplied source snapshots rather than constructor conclusions. This is the sole fresh-context review pass for this bounded objective. No child agents, solver benchmarks, Rust tests, production edits, commits or publications were performed. This reviewer wrote only this review file. Later C9 review, if dispatched, is limited to the new implementation and evidence; this report does not require a repeated theory review.

Base commit: `6e4d94d1d5d004fb4707bcf715997e7305cf3a3b`; recorded base tree: `3cec59e09a8364fc4eb23569c3b3e103bab66202`. SSOT: `plan_repo/docs/ssot/vigilode-v0.3-frg-20261130/` and specifically `nodes/V03-N01.md` and `COMMON_CONTRACTS.md`.

`skill_context_used`: the actual parent-materialized **PhysMath Research Loop 1.3.0** instructions at `n01_work/PHYSMATH_1_3_SKILL.md`, `PHYSMATH_STAGE_GUIDE.md` and the selected R6 instruction supplied in the task; `n01_work/POLICY_INTEGRATION.md`; `MATHBOX_COMPUTATION_AUDIT.md`; N01 and the common contracts. The initially discovered executor skill identifies itself as built-in 1.0.0; it was read before the actual 1.3 packet arrived and is **not** the selected authority. The reviewed 1.3 definition is independent examination of derivations, counterexamples and errors. The parent's later instruction added inspection of the exact calculation code as supporting R6/R7 evidence, without authorizing solver execution by this reviewer.

## Reviewed identities and source trust boundary

The four constructor artifacts at the start of review were:

| Artifact in `n01_payload/research/vigilode_v03/N01/` | SHA-256 |
|---|---|
| `REPRESENTATION_BRIDGE.md` | `96f5099b0887686dead26c7e439e6587ec3654fd449c0579ce92613a0bc9c69a` |
| `BRIDGE_FIXTURE_SPEC.json` | `cfdf43ce228b5f75842dd1b3b0c91df191f2df15b968a660db864e4146a5c088` |
| `CALLBACK_MAPPING.md` | `2bcd9189bdcf8f386d69484ee21c92d30fe9aa539bdac49fe2da0aa23fc1e88b` |
| `CALLBACK_WORK_CONTRACT.json` | `0e9ef069f48d3cd4dd1991b00de257781f0ccf359c2f84d09ebe5a823a7add27` |

The later exact artifacts inspected were `exact_bridge_checks.py` at SHA-256 `f201fb508f16561636ba8c7acf96abe03b0418d2f0086bb53a24d3374d2f730f` and `EXACT_BRIDGE_RESULTS.json` at SHA-256 `ee563d88cf4b1a28ac7de0f8f8c84837bf653d7d33cf2a9fe9092c08f52bee62`.

I independently recomputed SHA-256 and Git blob SHA-1 for every local entry of the supplied manifests: 19 entries in `n01_work/source/SOURCE_SNAPSHOT.json`, 15 in `source/SOURCE_CLOSURE.json`, and 3 in `callback_sources/MANIFEST.json`. All 37 local entries matched the recorded hashes and current blob identities. The first 13 listed core/integrator/coupled files have identical theory/RC2/current blob values in the source manifest. The facade files and the actual `vigilode/src/switching.rs` were treated separately. Historical commit membership is adopted from the parent-captured manifest, N01 source bindings and current host records; this reviewer did not re-fetch the repository or independently re-run a historical checkout. Local byte integrity and semantic inspection are separate conclusions.

No author `PASS` label was used as proof. Mathematical claims below were re-derived from the actual code expressions and explicit constants. Existing test bodies and historical qualification records were read as source-bound existing evidence, not represented as tests run by this reviewer.

## Mathematical findings

### 1. K/U stage transform and mass coupling — confirmed

`coefficients.rs:193–201` constructs

\[
B=\gamma^{-1}I-C,\qquad \Gamma=B^{-1},\qquad
\alpha=A\Gamma,\quad d=\Gamma\mathbf1.
\]

The code reads raw A/C and transformed alpha/Gamma as distinct arrays. `sequential.rs:455–485` uses strict-lower alpha and Gamma with the diagonal pencil `D=M-h gamma L`. Its stacked equation is

\[
(I\otimes M-h\Gamma\otimes L)K=hF(K)+h^2d\otimes f_t.
\]

Substitution of `K=(B tensor I)U` yields

\[
(B\otimes M-hI\otimes L)U=hF(BU)+h^2d\otimes f_t.
\]

Thus `U=Gamma K`, with no h factor, and the U stage point is `y+A U`. Isolating the diagonal and dividing by h gives

\[
\left(\frac{M}{h\gamma}-L\right)U_i
=f_i+\frac{M}{h}\sum_{j<i}C_{ij}U_j+h d_i f_t.
\]

Multiplication by `h gamma` gives the raw-U D-normalized equation in the artifact. No commutation of physical M and L was used. The synthetic fixture's matrices explicitly satisfy

\[
ML-LM=\begin{pmatrix}1&-3\\1&-1\end{pmatrix}\ne0.
\]

For the synthetic three-stage tableau, nilpotency gives `Gamma=gamma I+gamma^2 C+gamma^3 C^2`. This independently recovers rows `(1/2,0,0)`, `(1/12,1/2,0)`, `(-11/240,1/10,1/2)` and row sums `1/2,7/12,133/240`.

The native dense/banded/client raw route uses `G=I/(h gamma)-L` (`rodas5p_fast.rs:1141–1145,1415–1462`). The matrix-free raw route uses `D=I-h gamma L` (`rodas5p_matrix_free_fast.rs:3038–3045,3117–3152`). The actual facade sends a declared mass matrix to the sequential route (`solve.rs:1488–1492`; `lib.rs:51–58,74–82`). The artifact correctly presents general-mass U equations as a derived oracle, without claiming native raw-U mass support.

Assumptions are sufficient: finite forward h, nonzero gamma, strict-lower C, common tableau and fixed physical operators/functions at the same candidate arguments. D invertibility provides unique sequential stage solutions. Singular M does not invalidate this coordinate algebra when D is invertible. No DAE flow theorem is inferred.

### 2. Main, embedded and dense readouts — confirmed

The loader computes `bK=Gamma^T bU`, `btilde=last_row(Gamma)`, and `dense_d=H Gamma`. Actual `finish_step` applies b and btilde directly (`sequential.rs:837–842`); the fast route applies raw b and takes its last U stage as the embedded difference (`rodas5p_fast.rs:1456–1473`). Consequently the same stage array gives the same main increment and embedded difference. Adding h to either state readout or interpreting btilde as the full embedded solution weight changes the quantity.

Both inspected dense evaluators use

\[
Y(\theta)=(1-\theta)y+\theta\{y_++(1-\theta)
[q_0+\theta q_1+\theta^2q_2]\},\qquad q_r=H_rU=(H_r\Gamma)K.
\]

This is generically quartic; the old source comment saying third-degree is not the expression's degree. The derivative follows by the product rule:

\[
\frac{dY}{dt}=\frac{y_+-y+(1-2\theta)q+
\theta(1-\theta)(q_1+2\theta q_2)}{\Delta},\qquad
\Delta=t_{new}-t_{old}.
\]

`dense_output_v2.rs:870–929` implements this derivative through interval operations. Its `from_step:364–389` and `normalize_time:521–547` bind the actual endpoint difference and, for that verified provider, require an exact positive normal represented interval. The artifact's formula is correct on that admitted domain; it does not imply that every positive nominal h produces an admitted verified segment. The exact-state readout has no h multiplier, while physical-time differentiation has one inverse-time factor.

### 3. Residual normalizations, target defects and projected signs — confirmed

With physical residual convention RHS minus LHS and the same candidate `Uhat=Gamma Khat`, the identities imply

\[
r^K=h r^{U,G},\qquad r^{U,D}=h\gamma r^{U,G},
\qquad r^K=r^{U,D}/\gamma.
\]

These are candidate identities, not claims that separately solved inexact stage arrays already coincide. The artifact states this condition. With state unit X and equation unit E, K and U carry X, K/D residuals carry E, and G residuals carry E/time. The stated factors are dimensionally consistent.

Expanding the difference of the two declared K targets at fixed stages gives

\[
r_i^{target}-r_i^{used}
=h\delta f_i-\delta M\widehat K_i
+h\delta L\sum_{j\le i}\Gamma_{ij}\widehat K_j
+h^2d_i\delta f_t.
\]

The diagonal `j=i` contribution has the required positive sign because the residual subtracts `D Khat`. This agrees with handoff equation (15). Changing stage points, time abscissae or tableau would require additional discrepancies, and the artifact already limits the identity accordingly.

`residual_first.rs:67–78` forms projected LHS minus RHS, and `correct:200–203` solves against its negative. The two-point counterexample is exact: with `W=diag(2,3), Q=e1, b=(2,3)` the projected residual is `2z-2`, whereas `Q^T(b-WQz)=2-2z`. At z=1 the full residual remains `(0,3)` although the projection vanishes. The sign correction and off-image obligation are therefore confirmed. The document appropriately does not identify this projected relative norm with a full physical equation norm.

### 4. State/equation connection and rational counterexample — confirmed

Multiplying the proposed computed-vector identity by Dbar reduces its right side to `Ueq D xhat-Dbar xbarhat-ED xhat`, hence to `Dbar(P xhat-xbarhat)`. This verifies the signs without assuming an exact solve or requiring D to be invertible; only Dbar inversion is used in this particular computed-vector identity.

For the given rational fixture, direct multiplication gives

\[
D=\begin{pmatrix}9/4&-1/4\\0&7/2\end{pmatrix},\quad
\bar D=23/4,\quad E_D=(-5/4,-11/4),
\]
\[
\rho=(1/5,27/10),\quad\bar\rho=-10/21,\quad
P\widehat x-\widehat{\bar x}=-16/105.
\]

The physical readout difference is `13/15-6/7=1/105`. Replacing only `Ueq rho` by `P rho` changes the connection result by `(1/5)/(23/4)=4/115`. This is a valid counterexample to an inconsistent replacement. It does not refute a consistently redefined connection with equal state/equation maps. The artifact makes that distinction correctly.

### 5. Floating coefficient defects — confirmed as exact defect algebra

The source uses numerically computed full Gamma for coefficient construction, strict-lower entries for stage coupling, and the supplied gamma on the diagonal pencil. Therefore the effective stage matrix is correctly identified as `Gamma_s=gamma I+strictLower(Gamma_tilde)`. At `U=Gamma_s K`, subtraction of the two represented residual expressions gives

\[
r^K-h r^{U,G}=h(F_K-F_U)
+((B\Gamma_s-I)\otimes M)K+h^2(d_K-d_U)\otimes f_t.
\]

The sign of the `B Gamma_s-I` defect is positive. Stage-point separation is `(A_K-A_U Gamma_s)K`; readout discrepancies are the respective coefficient differences acting on K. This checks the nontrivial floating-tableau correction in section 7. Arithmetic evaluation/assembly errors still require separate treatment, exactly as stated. A sum-of-terms f64 comparison is not a rigorous enclosure; the artifact does not promote it to one.

## Callback and work mapping findings

The current mapping is **confirmed by source inspection** for its stated routes and counter namespaces:

- `problem.rs:643–675` precharges attempted RHS operations; callback failure is not dropped. `695–719` separately precharges scheduled batch/vector work. These are not all universal actual-user-entry counts.
- `problem.rs:738–847` counts requested partial-time evaluations, including autonomous zero returns on callers that invoke that path; finite-difference fallback contributes its actual attempted RHS requests. The fast autonomous path may skip the ft evaluator altogether. The mapping's qualified ft statement is correct.
- `problem.rs:880–967` distinguishes attempted Jacobian builds, column JVP requests and explicit Jacobian matrix products. `solve.rs:1194–1201,1645–1653` adds actual entered compressed-color JVPs to `jvp_vectors`, not to `jvp_calls`.
- `fd.rs:113–135,160–195` supports the distinction among pre-entry invalid-state refusal, recoverable errors, terminal errors, fatal-latch short circuits and malformed vector output. Dense/band matrix finite checks are a separate NonFinite route (`solve.rs:1523–1542,1614–1621`).
- Private guard units charge Ok/Recoverable but not the explicit Fatal branch. This does not erase the already charged public native operation; the artifact correctly keeps these metrics separate rather than manufacturing a complete receipt from private units.
- `rodas5p_fast.rs:3041–3129` increments attempts, retains rejected/fatal work, preserves the physical accepted prefix and exits on fatal without a numerical retry. Native cache validity is route-specific. `adaptive.rs:649–705` preserves pending rejection history across an accepted clipped sliver; `integrate.rs:917–941,1031–1033` restores Krylov reuse state while retaining counters.
- `solve.rs:1203–1258` preserves fatal precedence and available accepted partial states. `release_mol.rs:114–116,241–257` preserves returned native records and does not restart. Missing receipts on certain Err paths remain unavailable.
- The live facade switching file is `vigilode/src/switching.rs`, independently captured in `callback_sources`, not the similarly named coupled file. Its records distinguish committed state and internally accepted/discarded work, include prescreen costs separately, retain accounting incompleteness and use disposition rather than execution order. These qualifications match the inspected fields and control branches.

I read the cited fatal/color/partial-time/malformed-output test bodies. The RC2 inventory names these tests, and the historical qualification JSON reports vigilode 216 passed, 0 failed, 3 ignored in its original scope. The historical total also retains the existing integrator failures; no clean full-repository result is inferred. Current node runtime results cannot be obtained from these historical counts.

## Exact calculation implementation and finite coverage

The full 210-line `exact_bridge_checks.py` was inspected. Its K and raw-G U recursions are separately assembled from the same declared rational tableau, and they match the source-derived equations above. The script explicitly treats public decimal coefficient strings as an exact-decimal model. It does not misidentify them as authoritative original exact method coefficients or Rust floating-point enclosures.

The actual loop ranges account for the result's 70 registered checks:

| Family | Registered checks | Audited finite coverage |
|---|---:|---|
| BR01 | 8 | exact Gamma, noncommuting mass, independent K/U recursions and two negative constructions at h=1/8,1/3 |
| BR02 | 13 | main/embedded/three dense row identities using the actual 8-stage decimal tableau; wrong embedded interpretation and extra-h negatives |
| BR04 | 15 | all three residual normalizations and wrong scale/sign negatives at all three candidate stages |
| BR05 | 3 | typed V5 connection, physical readout and inconsistent equation-map counterexample |
| BR06 | 3 | projected sign at z=0,1 and nonzero off-image residual |
| BR07 | 15 | target-used identity at three stages and detection of omission of each of the four nonzero defect terms |
| BR08 | 13 | same quartic, nonzero quartic coefficient, values/derivatives at four theta values, endpoints and inverse-interval negative |

Two additional ordinary assertions check K/U equality while generating actual-tableau BR03 oracles; the snapshot digest is also asserted. They are not included in the 70 registered scientific-check count. The result contains two oracle rows for h=1/8,1/3 and correctly labels BR03 runtime as separate.

**Review status:** implementation and assertions audited, supplied exact result inspected; this reviewer did not rerun the script. The parent reported exit 0. Final execution provenance must be bound to that parent's command/log record, not to this review's source inspection. The general identities are supported by the independent derivations above; finite checks are corroboration within their stated inputs.

The BR08 derivative checks compare differentiated equivalent polynomials at an exact declared Delta. They do not themselves test floating endpoint normalization in the native API. That is an evidence-scope qualification, not an additional R6 blocker: the inspected native normalization already states its admitted domain, and BR03/native characterization remains separate.

## Confirmed current-task correction

**R6-REF-01 — confirmed; representation/reference issue; nonblocking to theory.** In the delivered `CALLBACK_WORK_CONTRACT.json`, `full_mapping` is `callback_mapping.md` and `extra_captured_sources_manifest` is `callback_sources/MANIFEST.json`. The actual adjacent packet files are `CALLBACK_MAPPING.md` and `CALLBACK_SOURCE_MANIFEST.json`. A consumer resolving the declared relative references in the delivered packet would not find those two targets.

Smallest correction: change those two string values to the actual adjacent filenames when integrating the delivered packet. Preserve the old constructor artifact identity in this report. The parent acknowledged this correction during the review. No source or mathematical change and no new audit cycle are required.

## N01 acceptance assessment and actual remaining obligations

| Criterion | R6 assessment | Actual remaining obligation |
|---|---|---|
| N01-A1 | **Confirmed at source-inspection level.** All local captured byte/blob identities match; the 13-file historical comparison and separate facade closure are explicit. | Parent assembles the final source-bridge record with historical/current commit labels and residual semantic obligations. This reviewer did not re-fetch commits. |
| N01-A2 | **Derived and exact-artifact-audited.** The actual stage/readout mapping, h powers, mass placement, embedded difference and dense derivative agree. | Native BR03 execution and its declared f64 criteria/results remain separate. No runtime PASS is granted here. |
| N01-A3 | **Confirmed.** Raw-G, raw-D and K residuals, projected opposite sign, off-image component, target-used defects and separate state/equation maps are identified correctly. | A future projected/full-space witness needs its actual lift, metric and target binding; the present contract explicitly exposes that missing scope. |
| N01-A4 | **Confirmed for source semantics and preserved historical evidence.** Failed/rejected/scheduled/entered/private work and accepted-prefix semantics are distinguished. | Parent records reused versus newly executed callback evidence. Rich per-attempt/per-kind receipts remain unavailable where the existing API exposes only aggregates. |
| N01-A5 | **Confirmed with R6-REF-01 correction.** Existing implementation, derived oracle and proposed N02 schema are distinguished. | Correct the two delivered references and preserve separate source/exact/native execution labels in closeout. |

Rejected candidate defects: an extra h is not required in `U=Gamma K`; raw-G and raw-D residuals do not have the same transport scalar; a nonidentity mass need not commute with L; the displayed dense expression is not cubic merely because a source comment says so; choosing equal state/equation maps consistently is not algebraically forbidden; a correct stage-coordinate bridge does not establish identical callback traces. Each rejection follows from the explicit source equations or counterexamples above.

Inconclusive/not assessed here: fresh native f64 characterization, new Rust tests, arbitrary generic callback certification, richer receipt instrumentation, general DAE flow accuracy, full-suite regression and performance. These are not inferred from the exact fixtures. Only the first two belong to the parent's subsequent focused implementation/evidence work in this node; the rest stay outside or explicitly unavailable according to N01.

**Positive next action:** integrate the two reference corrections, retain the confirmed formulas, finish the already planned bounded native/receipt evidence, and send only those new code/evidence artifacts for C9. R6 is complete; no N02 work was started.

## Commands and inspected source locations

Read-only commands used `rg --files`, `rg -n`, `cat`, bounded `sed -n` ranges and `wc -l` over the named workspace paths. Relevant source windows were:

- `coefficients.rs:150–235`; `sequential.rs:215–255,435–505,825–855`;
- `rodas5p_fast.rs:1120–1153,1355–1485,3030–3140,3170–3215`;
- `rodas5p_matrix_free_fast.rs:1–45,3000–3175`;
- `rodas5p_fast_dense.rs:335–390,1325–1408`; `dense_output_v2.rs:350–392,520–551,860–935,1090–1200`;
- `residual_first.rs:1–225`; `residual_gain.rs:1–160`; `norms.rs:1–180`;
- native `problem.rs:620–850,865–975`; facade `fd.rs:50–245`, `solution.rs:225–280`, `solve.rs:490–570,1180–1265,1488–1665`, `lib.rs:40–85`;
- `release_endpoint.rs:55–150`; `release_mol.rs:90–125,225–263`; `adaptive.rs:625–710`; `integrate.rs:900–950,1010–1040`;
- live facade `switching.rs:510–625,737–830,2170–2242,2480–2518,2625–2645,2830–2882`;
- cited historical callback test functions and the SSOT baseline inventory/qualification JSON;
- immutable handoff definition/target-residual/connection sections, including equations (1)–(3), (15), (33)–(36).

Two bounded `python -` read-only metadata commands were executed with exit 0. The first recomputed `sha256(data)` and the Git blob SHA-1 over the ASCII header `blob <byte length>`, one NUL byte and the data for the three source manifests and recorded the four artifact hashes. The second parsed the exact result, counted its checks by family, read its oracle rows and hashed the exact script/result. Neither executed the solver or the exact scientific script. All direct mathematical checks reported above were independent algebraic inspection and hand calculation. The only filesystem mutation by this reviewer was creation of `n01_work/R6_REVIEW.md`.
