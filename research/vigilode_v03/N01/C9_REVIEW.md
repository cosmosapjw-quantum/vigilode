# V03-N01 C9 independent implementation and evidence review

## Disposition

**No BLOCKER found in the reviewed N01 implementation, runtime evidence or execution-overlay change.** The evidence supports the declared finite characterization and the proposed `qualified_limited` node outcome. Two NON-BLOCKER record defects were found, communicated and corrected during this single review pass. Neither required a production change or a scientific rerun.

This is `/root/n01_review` continuing the one independent review assigned to N01. The existing R6 result is reused; no new mathematical review, recursive reviewer, solver run, benchmark, test campaign, publication or repository mutation was performed by this reviewer. The only owned output is `n01_work/C9_REVIEW.md`.

The node's final structural validation, final manifests, C10 publication receipt and execution-overlay promotion remain parent-owned and pending at the review boundary. Their pending status is correctly represented in the inspected drafts and is not a defect in the completed scientific checks. This review grants no independent release or generic solver certification.

`skill_context_used`: the actual parent-materialized PhysMath Research Loop 1.3.0 instructions and stage guide, selected C9 instruction, `POLICY_INTEGRATION.md`, `MATHBOX_COMPUTATION_AUDIT.md`, the original N01 contract and `COMMON_CONTRACTS.md`. The R6 formulas, source semantics and counterexamples are reused from `R6_REVIEW.md`; this pass examines the new code, actual execution evidence and bounded control-plane delta.

## Scope and inspected identities

Base commit: `6e4d94d1d5d004fb4707bcf715997e7305cf3a3b`. Record root: `n01_payload/research/vigilode_v03/N01/`. The original node contract remains `plan_repo/docs/ssot/vigilode-v0.3-frg-20261130/nodes/V03-N01.md`.

| Reviewed executable/input | SHA-256 |
|---|---|
| `crates/vigilode/tests/frg_representation_bridge.rs` | `deb8106e863b07f5b0df3baadaf1fbf4cb4a326e4d9526959182e9d42a4e43ed` |
| `research/vigilode_v03/N01/exact_bridge_checks.py` | `f201fb508f16561636ba8c7acf96abe03b0418d2f0086bb53a24d3374d2f730f` |
| `EXACT_BRIDGE_RESULTS.json` | `ee563d88cf4b1a28ac7de0f8f8c84837bf653d7d33cf2a9fe9092c08f52bee62` |
| `BRIDGE_FIXTURE_SPEC.json` | `cfdf43ce228b5f75842dd1b3b0c91df191f2df15b968a660db864e4146a5c088` |
| `run_focused_validation.py` | `5db3280e1ea4e67abbc42e81f499e6f157b82ce822e99ae7660c3cab40f178cf` |
| `plan_repo/tools/validate_vigilode_v03_plan.py` | `32237981fa289ca91419204e8caa708bc95260f016ee6e3ab338ba643e0ad0fd` |
| `n01_work/EXECUTION_STATE_DRAFT.json` | `049c8d089f74420243204be19deb74a72e16f93aed1a530a4b243060f5dd38a1` |

The exact script, exact result and fixture specification are byte-identical to the R6-reviewed versions. Their mathematical review is therefore reused. The new 326-line Rust test file and 74-line focused runner were read in full. Both runtime attempts, their archived code and all referenced stdout/stderr were inspected. The validator was compared against `control_plane_before`, including its unchanged graph checks and new execution checks. The draft overlay and `CONTROL_PLANE_CHANGE.md` were read.

The following interpretation records were also inspected against code and evidence: `SOURCE_BRIDGE.json`, `BRIDGE_TEST_RESULTS.json`, `CALLBACK_ACCOUNTING_RESULTS.json`, `READOUT_MAP.json`, `TARGET_DEFECT_MAP.md`, `BRIDGE_COUNTEREXAMPLES.json`, `SEMANTIC_SCOPE.json`, `EXECUTION_INPUTS.json`, `DELTA_VALIDATION.json`, `EXECUTION_RECORD.json` and `NODE_CLOSEOUT.json`.

## Test implementation assessment

### Native representation characterization is meaningful for N01-A2

`actual_tableau_preserves_main_embedded_and_dense_rows` uses the production coefficient loader and an explicit nonzero two-component, eight-stage array. It compares the stored K readout rows against raw-U rows after the declared triangular transform. The explicit wrong-h and wrong-embedded-weight controls do differ by more than the fixed negative-test threshold in the supplied successful execution. This is a coefficient/readout characterization, not a convergence test. The exact linear identity being tested is intentional: the implementation test concerns the actual stored rows and floating evaluation, while R6 supplies its derivation.

`native_affine_coordinates_readouts_and_work_are_typed` does more than compare a value with an expression built from itself:

- It invokes the actual sequential K step and the distinct raw-U fast step on a fixed nonautonomous two-component affine problem.
- It compares both native endpoints to independently generated exact-decimal tableau oracles, with the expected h values 1/8 and 1/3.
- It compares the signed K embedded row to the exact oracle. For the raw path, the exposed quantity is the embedded WRMS norm; the test compares that norm to the independently assembled expected norm. The record correctly does not claim runtime access to a signed raw-U last stage that this API does not return.
- It runs the native fast dense driver with `FastInteriorControl::Off` and asserts exactly one accepted attempt, zero rejected attempts and no partial stop before comparing three interior values to the sequential curve and the oracle. This prevents a successful multi-step adaptive trajectory from being mistaken for the same fixed attempt.
- It observes the actual setup callback order and distinguishes `jacobian_matvecs` between routes. It also confirms that the native raw-U entry point refuses the nonidentity mass fixture; it does not implement mass support.

The fixed-attempt outer `atol=1` intentionally admits the chosen step. It is separate from the comparison criterion and does not weaken a pre-existing accuracy campaign. All endpoint/dense comparisons use `1e-12 * max(1, state scale)`; coefficient and embedded comparisons use `1e-12` times an explicit sum-of-absolute-terms scale. These match the declared characterization scope and the prior source-bound comparison convention. The test computes represented `h=t1-t0` and the actual query theta for native cross-comparison; the exact-decimal oracle comparison remains a finite f64 tolerance check, not a rigorous rounding enclosure.

The runtime stdout reports at both h values `K_rhs=8`, `U_rhs=8`, `K_Jmv=15`, `U_Jmv=0`. Its reported embedded norms are approximately `2.768441416281031e-7` and `2.814372797113152e-5`. These are actual printed observations of the passing test, not reconstructed nominal counts. The fixture does not claim temporal order, speedup, bit identity, complete trace equivalence, native matrix-free stage equality or generic mass support.

### Callback coverage is narrow and correctly described for N01-A4

The new `recoverable_rhs_preserves_attempt_work_and_then_completes` uses an independent atomic entry counter and injects one Recoverable on RHS entry 12. It checks later success, the exact recoverable/fatal/short-circuit counts, equality between real RHS entries and the admitted native counter, at least one rejection and the attempts partition. The observed result is 44 RHS entries, 6 attempts, 5 accepted and 1 rejected.

That new test does not directly compare the physical state immediately before and after the rejected attempt. `CALLBACK_ACCOUNTING_RESULTS.json` explicitly says that no per-attempt trajectory oracle is claimed for CB01, so its result is not overstated. The unchanged source-level rollback analysis is reused from R6.

The selected existing fatal test supplies the stronger accepted-prefix evidence for its declared cases: it compares accepted-time bit patterns and state prefixes against a truncated control run, asserts no callback entry after fatal, and checks returned counter/status behavior across its finite route menu. The compressed-color test asserts actual entry 2 Recoverable followed by entry 5 Fatal and `jvp_vectors=5`; it does not use colors times builds. The malformed-RHS test and sparse-Jacobian positive control preserve their separate vector-poison and zero-filled-matrix contracts.

The six mode labels summarize coverage, not six total callback invocations or six total internal cases. Seven Rust test functions ran under five Cargo commands. The records correctly leave batch scheduling, private guard units, switcher ordering and matrix-free cache rollback as source-inspected semantics, and malformed JVP/ft cases outside this newly executed subset. Aggregate Stats are not promoted into unavailable per-kind or per-attempt receipts.

### Exact and derived artifacts retain their R6 scope

The exact script/result identities are unchanged from R6. Its seven exact families and 70 registered checks therefore retain the previous code/derivation assessment. BR03 is now supplied by the new native test rather than relabelled exact execution. Every `(family, assertion)` reference in `BRIDGE_COUNTEREXAMPLES.json` resolves to an actual registered exact result entry.

`READOUT_MAP.json` and `TARGET_DEFECT_MAP.md` preserve the separate raw-G/raw-D/K normalization, residual sign, state/equation units, target-used terms and effective floating-coefficient defects confirmed in R6. The readout map explicitly says that native dense values were tested, while a native dense-derivative enclosure provider was not executed by BR03. No new derived equation was needed in C9.

## Actual runtime evidence and provenance

The failed and repaired attempts tell a consistent, source-bound history:

| Attempt | Observed result | Interpretation |
|---|---|---|
| `attempt01_compile` | Cargo exit 101; two E0593 closure-arity errors; empty test stdout and no test summaries | Implementation error in the new test before any tests ran. `tests_failed=0` is not a test success; manifest status is correctly `INCOMPLETE_OR_FAILED`. |
| `attempt02_api_repair` | Five completed Cargo commands, each exit 0; summaries 3+1+1+1+1 passed, 0 failed, 0 ignored among selected functions | Seven selected test functions passed on the repaired test source and pinned offline environment. |

The archived first Rust source hashes to `4882191368ea4342be35cf97d0a3b2c410135338ded4108634a196e010da9a4f`, matching its manifest. Diffing it against the tested current file shows only the two expected callback repairs: `(t,y)->Vec` becomes `(t,y,out)->()` for RHS and partial_t. The equations, tolerance, tests and production source were not altered by that repair. The compile stderr retains the actual E0593 diagnostics and existing warnings.

The current focused runner uses fixed command arguments, frozen offline Cargo, two build jobs, a 600-second timeout per command, unique attempt directories, output hashing, input hashes before/after, and stops after the first nonzero/timeout result. Its success condition requires all five commands, seven passed tests, zero failed tests and unchanged recorded inputs. The actual selected test names in stdout match the intended filters. No full-suite or benchmark claim is made.

Independent read-only metadata checks during C9 established:

- All twelve stdout/stderr hash references across the one failed and five repaired command records match the delivered files. The archived first-attempt log copies match their original retained root-evidence copies.
- The current `RUNTIME_VALIDATION.json` is byte-identical to the archived successful attempt02 manifest. Its before/after input hash maps agree.
- The current new Rust test, exact result, coefficient snapshot, focused runner, offline Cargo wrapper and three selected existing test sources match the attempt02 input hashes.
- `Cargo.lock` and `rust-toolchain.toml` have no local byte copy in the reviewed materialization. Their hashes, tool versions, cwd and base commit are retained in the remote execution manifest; this reviewer did not independently re-fetch those two bytes. This does not negate the observed completed commands or authorize stronger environment-reproduction claims.
- All 37 `SOURCE_BRIDGE.json` entries match the already captured local source bytes. Exact historical commit membership remains grounded in the parent-captured source manifests and host records, with the finite trust boundary stated in R6.
- The exact/runtime/spec evidence SHA references in `READOUT_MAP.json`, `BRIDGE_COUNTEREXAMPLES.json` and `SEMANTIC_SCOPE.json` match their actual target files.

These checks bind the reported test result to the reviewed new code. They are not a repeat execution by this reviewer. No evidence was discarded because the first compilation failed.

## Control-plane change assessment

The old validator required `node_execution=NOT_STARTED` and `next_node=N01` unconditionally. The change replaces only that permanent initial-state assumption with an optional execution overlay; the frozen graph, original support limitations and historical failures retain their checks.

Source inspection confirms that `graph_checks` still requires exactly `V03-N01` through `V03-N14`, all 140 theory and 140 coding sketch entries in their original planning state, the frozen topology, original G0 criteria, protected baseline identities and preserved failures. No node, required input, decision dependency or original scientific threshold is added or rewritten by the delta.

The new `execution_checks` validates the declared overlay path, active schema/status, plan ID/version, branch, actual frozen-graph digest, exact ordered 14-node universe, allowed execution states/outcomes, declared port ownership, node-bounded artifact paths, optional artifact hashes, and matching terminal closeout disposition. It checks required producer completion and available ports separately from terminal decision dependencies. The ready list and next-node pointer must agree.

The draft's graph SHA-256 matches the frozen DAG bytes: `cff708f1a444666b079bef29a661d09006cfec77f58817797432773132ad910a`. Its N02 readiness depends on N01 representation/callback ports; N12 readiness depends on N01 source_bridge, matching the actual frozen dependencies. Readiness is explicitly availability, not consumer scientific admission.

At inspection, the draft remained under `n01_work` with `status=DRAFT`; there was no installed `research/vigilode_v03/EXECUTION_STATE.json`. Root SSOT still said `NOT_STARTED`/N01. A DRAFT overlay would be rejected by the new active-status check. `EXECUTION_RECORD` still marked C9/C10 pending and `NODE_CLOSEOUT` publication pending, so the intended two-commit publication sequence had not been falsely recorded as finished.

`CONTROL_PLANE_CHANGE.md` records the constructor's two positive/seven negative branch checks and preserves the distinction from a full `main()` validator run. This reviewer inspected the code and those reported checks without re-executing the validator. The parent must perform the already planned final structural run after installing actual artifacts and updating the existing manifest, and again after real completion receipt/overlay promotion. This is the original completion work, not a new scientific gate imposed by C9.

## Findings and resolution

| ID | Classification | Original requirement | Observed defect and smallest correction | Status at review close |
|---|---|---|---|---|
| C9-REF-01 | NON-BLOCKER; record-reference defect | N01-A1/A5 and common evidence/handoff contract | Several record-relative paths used four parent traversals from `research/vigilode_v03/N01`, escaping the repository root. Use three traversals for docs/crates targets in SOURCE_BRIDGE, DELTA_VALIDATION, EXECUTION_RECORD and NODE_CLOSEOUT. | **Closed.** Parent corrected them; all five corrected record-relative targets resolve in the combined repository layout. The Rust `include_str!` path was already correct and unchanged. |
| C9-COUNT-01 | NON-BLOCKER; counter-namespace wording | N01-A4 and callback-work contract | N01-CE10 called the observed difference “JVP work,” but the test asserts `jacobian_matvecs`, i.e. explicit Jacobian matrix-vector products. Replace that wording with “Jacobian matrix-vector work.” | **Closed.** Parent changed only the actual-result wording; readback confirms it. Code and runtime evidence are unchanged. |

R6-REF-01 was also read back as corrected: `CALLBACK_WORK_CONTRACT` points to the existing adjacent `CALLBACK_MAPPING.md` and `CALLBACK_SOURCE_MANIFEST.json`.

No test-threshold relaxation, production patch, broad replay, new reviewer or new mathematical obligation is warranted by these corrections. No open BLOCKER or NON-BLOCKER finding remains in the reviewed payload. Pending parent-owned finalization is listed below rather than presented as a defect.

## Assessment against the original N01 acceptance criteria

| Criterion | C9 assessment |
|---|---|
| N01-A1 | Source bridge has the three exact commit labels, relevant blob/hash identities, 13 reused core files and a separately inspected facade closure. Local captured bytes agree. Source identity is not confused with whole-driver equivalence. |
| N01-A2 | R6 derivation plus unchanged exact families and native BR03/readout tests support the scoped equality of endpoint, embedded quantities and dense values, with fixed stated f64 criteria and negative wrong-h/row controls. Native dense-derivative enclosure and general mass raw-U runtime support are not claimed. |
| N01-A3 | Typed physical/projected signs, raw-G/raw-D normalization, target-used terms, off-image residual and P/Ueq maps remain consistent with R6 and the actual exact assertion references. |
| N01-A4 | The selected callback evidence preserves actual attempt/entry work and finite fatal-prefix behavior. Results name the newly observed subset and the source-only/unavailable richer receipt semantics. |
| N01-A5 | New implementation is test/calculation code; runtime FRG adapters and N02 APIs remain proposed. Derived, exact-checked, finite-native and unavailable evidence are separated. The two record corrections are closed. |

**Positive next action:** retain the reviewed code/results, attach this C9 result, finish the parent-owned final structural/manifest validation, publish and read back the node payload, then record the real C10 completion receipt and promote the execution overlay in the planned docs-only follow-up. N02 is the next pointer, not work executed by N01 or by this reviewer.

## Commands and review limits

Read-only inspection used `cat`, bounded `sed -n`, `rg`, `wc -l`, and `diff -u` for the archived/current test and pre-change/current validator. The test diff returning exit 1 denotes actual differences and is not a test failure. Bounded `python -` metadata reads recomputed delivered artifact/log hashes, matched manifest inputs, checked exact assertion references, compared the draft's IDs/dependencies/digest to the original DAG, and resolved corrected record paths. Those metadata commands exited 0. No Python scientific script, Cargo command or full structural validator was executed by this reviewer.

The outcome is an independent audit of the supplied implementation and actual evidence, with R6 mathematics reused. It is not a new proof of temporal order, generic callback validity, DAE flow accuracy, rigorous enclosure, wall-time performance or full regression health. Those distinctions are already present in the admitted N01 scope and are preserved here.
