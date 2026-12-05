# V03-N02: independent R6 and C9 review

Date: 2026-11-30 UTC  
Reviewer: /root/review_n02  
Source base: 35650deae0fa6bcfcfec65e3931214e5dcbb5e98  
Reviewed worktree: /home/cosmosapjw/worktrees/vigilode-v03-n02-20261130

## Decision and finite scope

**R6: DERIVED_AND_EXACT_CHECKED, with the fixed-attempt and actual-shift hypotheses below.**  
**C9: COMPLETE_NO_OPEN_BLOCKERS_SCOPED, for the source identities and attempt02 evidence below.**

This is one independent review pass, split across the mathematical derivation and the completed implementation. Corrections found during that pass were checked in the final source. It does not certify the whole solver, establish a global ODE error bound, reopen historical failures, or add a research node or gate. No second reviewer tree or duplicate Rust test execution was used.

The review consumed AGENTS.md, the V03-N02 node contract, COMMON_CONTRACTS.md, N01/SEMANTIC_SCOPE.json, the N02 derivation and exact computation, the new attempt adapter and tests, and the sequential/lib integration diff. The skill context used was mathbox:proof-audit and the parent-supplied PhysMath 1.3.0 finite-node, evidence, and failure-classification requirements. Source and mathematical evidence, not reviewer agreement, determine this decision.

## R6: independent derivation and exact computation

For the same frozen attempt, time, initial state, step size, stage arguments, candidate stages, and effective sequential coefficients, define

\[
D^{(a)}=M^{(a)}-h\gamma L^{(a)},\qquad
b_i^{(a)}=h f_i^{(a)}+h^2g_i f_t^{(a)}
+h\sum_{j<i}\Gamma^{\mathrm{seq}}_{ij}L^{(a)}\widehat k_j ,
\qquad
r_i^{(a)}=b_i^{(a)}-D^{(a)}\widehat k_i .
\]

Here \(a\) denotes used or target and every delta is target minus used. Direct entrywise subtraction gives

\[
r_i^{(t)}-r_i^{(u)}
=h\delta f_i+h^2g_i\delta f_t
+h\sum_{j<i}\Gamma^{\mathrm{seq}}_{ij}\delta L\,\widehat k_j
+h\gamma\delta L\,\widehat k_i-\delta M\,\widehat k_i .
\]

Both the diagonal \(+h\gamma\delta L\,\widehat k_i\) and the negative mass term are required. This identity does not require either mass matrix or shifted operator to be invertible. The correction statement \(d_i=D^{-1}r_i\) requires the target shifted operator to be nonsingular at the actual shift \(h\gamma\). Regularity of a matrix pencil alone is insufficient at a particular shift.

For positive frozen diagonal state/equation scales \(S_X,S_E\),

\[
\|S_X^{-1}d_i\|_\infty
\leq
\|S_X^{-1}D^{-1}S_E\|_\infty
\|S_E^{-1}r_i\|_\infty .
\]

For equal-dimensional WRMS norms in both spaces, the corresponding induced gain is the matrix 2-norm. An infinity-norm gain cannot simply be renamed a WRMS gain. The correction is local to the frozen stage equation; nonlinear stage propagation, step truncation, global accumulation, and singular-DAE flow require separate results.

The effective sequential tableau uses the stored strictly lower coefficients, scalar gamma on the diagonal, and zero upper entries. Raw transformed tableau entries can have floating-point leakage and are not an exact triangularity test. The source binds the tableau actually read by the sequential path; the report does not claim equivalence to a full-block path that reads all entries. The small rational example uses synthetic algebraic coefficients and is not an order/consistency test for a complete Rosenbrock method.

### Actual independent computation

The reviewer ran a separate SymPy program, without importing the author's exact-check script or trusting its verdict. The program expands a generic 2-by-2 target-minus-used residual entry by entry, then computes the rational correction as \(D^{-1}b-\widehat k\), independently of the author's inverse-times-residual construction. It also calculates the scaled inverse and its row sums.

The executed environment was the available local reviewer runtime, Python 3.12.14 with SymPy 1.14.0. This was not a remote Python execution. The exact script, output, empty stderr, and execution record were subsequently copied into the repository and their hashes checked.

- Execution record: independent_review/RUN.json.
- Actual start: 2026-11-30T07:41:08.394191+00:00.
- Actual finish: 2026-11-30T07:41:08.852813+00:00.
- Timeout: 30 seconds; observed exit code: 0.
- Actual argv: /opt/codex/runtimes/codex-primary-runtime/dependencies/python/bin/python3 /workspace/scratch/58953b0be9b7/n02_independent_review/r6_symbolic_check.py.
- Actual cwd: /workspace/scratch/58953b0be9b7.
- Reproduction from repository root, with SymPy available: python3 research/vigilode_v03/N02/independent_review/r6_symbolic_check.py.

Observed independent results:

| Object | Exact result |
| --- | --- |
| Generic entrywise identity difference | [0, 0] |
| Target shifted matrix | [[19/8, 13/48], [-1/32, 1/4]] |
| Target shifted determinant | 925/1536 |
| Target mass determinant | 0 |
| Target residual | [-2109/12320, -229021/443520] |
| Target-minus-used residual | [-24811/221760, -3631/887040] |
| Correction from inverse times RHS minus candidate | [37567/233100, -62434/30525] |
| Scaled inverse for S_X=diag(2,3), S_E=diag(5,7) | [[192/185, -1456/925], [16/185, 8512/925]] |
| Absolute row sums | [2416/925, 8592/925] |
| Infinity gain | 8592/925 |

The author's rational exact-check output independently includes nonzero differences for omitting the diagonal operator term and reversing the mass sign. Those mutants demonstrate sensitivity to the two requested algebraic faults. The same-target tautological subtraction in the Python script is only a sanity check; the Rust adapter has a separate same-target behavior test.

### Exact-computation artifact identities

All paths in this table are relative to research/vigilode_v03/N02/.

| Artifact | SHA-256 |
| --- | --- |
| exact_checks.py | 5347e9a9e61c1eaa3d493d39baf22d07488985862da28ef3f8ad7f0789b62e17 |
| EXACT_RESULTS.json | 2713f6adbfa538cc46c4ec5c3ce85e6eb10ceb748f3dcf0e8844e2e691270c44 |
| THEORY.md | 744a297458c15a5050c79e4949c247c5d759115a5cdd2db6a83975edb8857edc |
| independent_review/r6_symbolic_check.py | 35fbad5962b9cea78a438cfc94ae6208d891c5ca2bb286cfb0e242e24369dde5 |
| independent_review/stdout.txt | 0697e1dcbcbcb0cb8cd9f486df7a3ab050999122b00803bb377598f1d3840818 |
| independent_review/stderr.txt | e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 |
| independent_review/RUN.json | ceadfc02e48714991f2bf046fdc85b3458385af96f65c0c6a7ef2d7062f57521 |

## C9: reviewed implementation and authoritative execution evidence

The source review covered the attempt adapter, current-input witness construction, point-defect translation, native observer, sequential call-site integration, and all 14 new Rust tests. The reviewer read the final attempt02 execution record and complete test stdout, checked the current source hashes against its before/after hashes, and did not rerun that Rust suite.

The authoritative record is implementation_evidence/attempt02/EXECUTION.json, SHA-256 b831c20bba3ae5df37ef4e11195147d47a35899e12618a3648d0d646c39e250a. It records Rust 1.94.1 and Cargo 1.94.1, build exit 0, test exit 0, and unchanged input hashes. The observed test stdout reports **14 passed, 0 failed, 0 ignored, 0 measured, 0 filtered out**. The first build/test attempt is retained but is nonauthoritative because its inputs changed and the initial version query used the wrong cwd; its passing test count is not used to close C9.

The final build used the frozen offline vendor wrapper, package rodas5p-integrators, measurement profile, two jobs, and the frg_attempt_contract test target with --no-run --message-format=json. The resulting executable was run with --test-threads=1 --nocapture. Its SHA-256 is 70cb0859b04822ef3c5bad1beda58a72ca92f4e421fa61a94e5becec6063c0ca. The exact argv, environment bounds, timestamps, and stdout/stderr paths are preserved in EXECUTION.json.

The pilot kept dimension at most 8, four canonical numerical operators, 14 registered tests within the 16-family cap, one runtime thread, 512 MiB address space, 300 CPU seconds, and a 30-second suite timeout. The separately bounded build used a 600-second timeout and two jobs. The canonical operators are target_2x2, used_2x2, singular_2x2, and native_shifted_scalar.

### Source identities

Paths are relative to the repository root. These are the reviewed final source identities, and the attempt02 record contains the same before/after identities.

| Source | SHA-256 |
| --- | --- |
| crates/rodas5p-integrators/src/frg_attempt.rs | 5e1de8c5533e5ec7cfbbc48f4d21526586be87edf4abb2611098c9a3edaf6883 |
| crates/rodas5p-integrators/src/sequential.rs | 3fb7a08a5cd02ce404aebbf8a598252c5f3e034e69a4f265e48a91e25c08ffcf |
| crates/rodas5p-integrators/src/lib.rs | e8492f3dd2edce1281c6284360033851f8b447ed2a300cd3ace275f96b0d294c |
| crates/rodas5p-integrators/tests/frg_attempt_contract.rs | 494e7d9bdb59c3675df314c59bd176c2b03a4881d4d8a34b5f36327c4b6ac5bb |
| Cargo.lock | 9aae832df381d97b2f6775f97037c346ab1acc6dd0245e34eb43a6fdab4985df |

### Resolved findings and their smallest repairs

| Classification / source object | Evidence and possible consequence | Smallest repair present in final source | Status |
| --- | --- | --- | --- |
| Implementation: complete target metadata at AttemptContext witness construction | The existing core witness comparison alone did not compare supplied assembly uncertainty and declared structure. Reusing an Exact witness for a different assembly declaration could understate that uncertainty. | The adapter compares epoch, operator kind/digest, metric, assembly uncertainty, declared structure, and the full target before asking the existing core witness to certify. Dedicated assembly/structure mismatch tests pass. | Resolved |
| Implementation: StageWitness and TargetResidualEstimate ownership | A bare stage index and GainEvidence would lose the originating context and current RHS/candidate association. | Output types borrow the immutable original AttemptContext; StageWitness retains the actual current RHS and candidate. Construction recomputes through witness.certify for these inputs. The distinct-RHS test verifies differing results and retained bindings. | Resolved |
| Numerical semantics: exposed inverse gain versus two metric spaces | The existing core gain is computed under its original matched metric. It cannot justify transport to an arbitrary distinct equation norm. | inverse_gain_inf returns NormTransportUnavailable when equation and state metrics differ. It exposes the original gain only under the matched metric. The original verified correction remains a bound in its declared state metric. | Resolved |
| Theory scope: singular mass and regular pencil | A singular mass can coexist with an invertible shifted operator. Pencil regularity does not establish invertibility at a specific shift. | THEORY.md requires target D nonsingular at the actual h*gamma shift for correction/gain statements; the residual identity itself remains unconditional algebra. | Resolved |
| Implementation meaning: stored versus effective sequential tableau | Exact triangularity/diagonal-equality checks on rounded transformed storage would reject coefficients whose sequential semantics deliberately use lower entries and scalar gamma. | Final documentation fixes effective sequential coefficients and binds the source tableau actually used. No invalid blanket exact-triangularity gate was added. | Resolved by scope clarification |
| Ownership scope: DefectOwner | A consumed token detects its own reuse; another token can be minted. This is not a global uniqueness registry. | API and theory scope one caller-registered owner per run/attempt/stage/target. Duplicate-use and wrong-sign tests cover the local token protocol; no global deduplication claim remains. | Resolved by scope clarification |
| Execution/provenance: operator count and version query | An early fixture inventory exceeded four numeric contexts; early version metadata was queried outside the repository cwd. Inputs also changed during attempt01. | The discriminator fixture reuses native_shifted_scalar, giving four numeric operators. Final versions are queried in the repository. Frozen attempt02 preserves matching input hashes; attempt01 is retained as nonauthoritative. | Resolved |

No outstanding item in this table requires a code change for the fixed N02 contract. The existing core comparator was not broadened by this review; the new adapter enforces the complete-target boundary before using it.

### Runtime behavior actually supported by the record

The successful native comparison reports 8 RHS calls, 1 time-derivative call, 36 JVP calls, 8 linear solves, and 8 retained stage observations. The tests compare the baseline and observed state, stages, error vector, and work counters. The observer uses values already produced by the stage solve and makes no extra RHS, JVP, operator, or witness callback.

The failed-callback fixture reports 2 RHS calls, 1 time-derivative call, 4 JVP attempts including the failing call, and 1 linear solve. Its retained work equals the actual attempt work; completion/acceptance remain false for the solver failure. Stale-epoch and wrong-tableau diagnostic failures leave the underlying solver execution unchanged and retain a diagnostic failure status.

The allocation fixture reports 0 allocations for the new algebra plus verified witness operation, 366 for the baseline native step, and 366 for the observed step. This establishes zero incremental allocations in the tested observer path. It does not establish an allocation-free solver, a timing improvement, or a speedup.

Tests also cover all five translation ports against the rational oracle, same-target identity, repeated token use, explicit residual-sign adaptation, nonfinite arithmetic without owner consumption or clamping, current RHS/candidate recomputation, complete target metadata, invalid bounds, epoch/tableau/model mismatch, singular/shifted/mass target distinctions, arithmetic status, and unavailable norm transport.

## Claim boundary retained after review

1. Native matrix-free observations expose the actual attempted stage data and work. They do not prove a generic callback's equality to a declared mathematical operator. NativeTargetUnbound and NativeResidualVectorUnavailable remain explicit limitations.
2. PointCallbacks evidence is not promoted to Verified. Point-defect translation is a point diagnostic. Callback error, model approximation, assembly error, and floating-point rounding need their own valid evidence; metadata identity alone is insufficient.
3. RepresentedBinary64 certification is limited to the represented target and the existing interval witness/environment contract. It does not prove that represented coefficients equal the intended physical model.
4. Distinct equation/state norm transport is derived mathematically, but the adapter intentionally declines to expose a transported gain without corresponding evidence.
5. Defect ownership is scoped to the registered local token protocol. Caller registration remains a premise; cloning diagnostics or minting separate owners does not become global uniqueness evidence.
6. This is a lower-level sequential-step observer seam. An adaptive/public-endpoint FRG frontend, global error propagation, general singular-DAE flow, and performance economics are outside N02.
7. This review does not convert historical baseline failures, RC2 status, frozen-plan checks, or other research nodes into passing results. The root agent's distinct public-facade regression and final publication manifest are separate evidence.

Within those boundaries, the residual identity is derived and independently exact-checked; the final adapter and observer have source-level and bounded runtime evidence supporting the N02 contract. **There are no open code blockers from this R6/C9 pass.**
