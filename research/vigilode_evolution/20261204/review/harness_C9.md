# Independent harness C9 pass

Reviewer: native subagent `kernweave_method`, independently read root-authored code. One C9 pass; no production source edits. Date: 2026-12-04 Asia/Seoul. Status at initial review: **TWO ACTIONABLE FINDINGS; TARGETED CLOSURE PENDING**.

## Scope and identities

Reviewed the complete contents of:

| File | SHA256 at initial review |
|---|---|
| tools/vigilode_evolution/evolution.py | f17b0aa94789fc4ff8527987b303d0f881bc2c51cdc0fa476b4fa704d19c4e57 |
| tools/vigilode_evolution/inventory.py | 2e21772a6f24ab7ff63e91aa55e6dd72293e0c89c7aacfc02f772581ffb46a1a |
| tools/vigilode_evolution/test_evolution.py | 1518f30d1354f2129efb38f1c9c2f7eaa43a28e68f602f7b5dd5eaf0977d9f77 |

The evolution.py hash was unchanged before/after the focused synthetic probes. Current config/docs were still being authored and were outside this initial inspection. Final integration checks may be appended to this same pass; they do not constitute another independent review layer.

Reviewed finite proposal construction, identity/context binding, train/holdout/refused/censored separation, witness deduplication, evaluator-change evidence, project path containment and claims about online learning. Existing MathHarness source was previously read in full for its exposed APIs; its mathematical limitations are preserved.

## C9-H01: caller event_id overrides generated identity

**Severity: material implementation defect. Initial status: reproduced.**

`append_event` writes `{"event_id": key, **body}`. A caller-supplied `event_id` in body overwrites the generated key. Duplicate checking searches existing stored event IDs for the generated key, so the same witness can be appended repeatedly while the stored key remains a different caller value.

Synthetic reproduction used valid in-root evidence hashes and:

- split=diagnostic, kind=measurement;
- fixed case/assertion/source_identity;
- event_id="caller-controlled";
- two consecutive calls to witness with identical data and ledger.

Both calls returned RECORDED with the same generated key:

`638071846ba8e3dd69473eff64ec679d1161d2e8523335cde7e47cb3c18864f2`

The ledger contained two rows whose event_id was `caller-controlled`. Both performance_reward returns were null. Thus this is a **deduplication failure**, not evidence of a performance reward being assigned.

Smallest correction: reject caller-reserved generated fields and write the generated ID last. Focused acceptance: first normal witness accepted, duplicate refused with one ledger row; supplied event_id refused before mutation. The same helper is used by harness-change events.

## C9-H02: evaluator adoption uses unbound booleans and lacks valid controls

**Severity: material measurement/acceptance defect. Initial status: reproduced.**

`change` verifies source file hashes and common input hashes but does not require before/after output bytes. It accepts supplied `before_detected/after_detected` booleans and considers false→true an improvement without defining whether the row is a harmful fault or a valid normal control.

A synthetic event with different preserved before/after source files, pinned input, and supplied false→true rows labelled fault and valid-control returned:

```json
{"status":"RECORDED","performance_reward":null,"disposition":"ADOPTABLE_SCOPED"}
```

There was no evaluator output receipt. The probe demonstrates **acceptance of an insufficient declared panel**; it did not execute a real research evaluator or produce native performance evidence. In particular, the contract cannot distinguish better fault detection from a reject-all evaluator that introduces false positives.

Smallest correction: require at least a fault and a normal control with explicit expected ACCEPT/REFUSE; bind each before/after result JSON to the exact source, same input, case and observed outcome; derive correctness from preserved outputs instead of independent booleans. An adoptable scoped panel should retain valid controls, introduce a real correctness improvement and have no regression. Alternatively the label must be weakened to a declared-panel observation that does not imply adoption. Root has chosen the stronger output-bound correction.

Focused acceptance: a reject-all after evaluator must retain/unadopt or refuse; good-control regression must not be counted as an improvement; missing or tampered output receipts and wrong source/input binding must refuse. A valid old-bug/new-fix pair plus unchanged valid control should be adoptable only for that fixed panel.

## Focused checks actually run

Command:

```sh
PYTHONDONTWRITEBYTECODE=1 python3 -B -m unittest discover -s tools/vigilode_evolution -p test_evolution.py -v
```

Initial result: exit 0, **12 tests in 0.023 s, OK**. The two independent probes above still reproduced their defects on the same source hash. Existing green tests therefore did not discharge these behaviors.

All probe inputs were synthetic temporary files under a fresh `/tmp/vigilode-c9-*` directory. They were not appended to a research observation ledger, used for training, used as a solver measurement, or counted as scientific tests. The temporary directory was cleaned by Python TemporaryDirectory. Native solver experiments were not run by this reviewer.

## Contracts found sound within inspected scope

- The CLI resolves project-relative output and ledger paths through `under`; outside-project traversal is refused. Wave output directories are new-only.
- prepare/propose run preflight, produce internal parameter mutations and explicitly report PROPOSED_UNBUILT / zero native trials / zero performance updates. There is no fabricated online learning claim.
- Wave number and exposed caps are bounded; proposals returned to one wave are capped. Actual native execution is not implemented by this module, so native caps are handoff obligations rather than an enforced native process sandbox.
- bound_record hashes the expanded comparison contract into the existing MathHarness scope and checks both arm contracts against it. It therefore catches declared interior/cache mismatches that the legacy record alone cannot represent.
- Existing evaluate continues to withhold learning from holdout/historical/diagnostic and censored/refused/failed/unmatched rows. No speed statistic is created for the timeout probe.
- Hash validation and declared metadata checks are explicitly distinguished from verification of the truth of untrusted metadata. The wrapper does not claim to repair all prior native evidence producers.
- Inventory records lexical-only references and an explicit module-on/off obligation. It does not claim imports or names prove actual runtime consumption.

## Integration acceptance notes, not additional defects

Run the final inventory after all intended new Rust files are tracked, or its stated git-tracked population legitimately excludes new untracked files. Working-file hashes may differ from HEAD while work is in progress; the report should identify the baseline/working identity correctly rather than treating the HEAD string as the content identity of every row.

Existing `screen_imex_ark` remains an order4/tolerance screen, not full nonlinear W order5 or full half-plane stability proof. Existing paired median/range is not a confidence interval. The new harness may bind these results without promoting their authority.

A final config should pin its concrete grammar/module/consumer source and keep next wave prepared vs executed distinct. Inspection of that concrete configuration can be included in this same bounded pass.

## Closure record

Root acknowledged both findings and is implementing the reserved-field and output-bound-panel repairs. No closure is claimed until the exact corrected source and targeted tests/readback have been inspected.

## Targeted closure, same C9 pass

Both findings are **CLOSED** for the corrected API source below. The reviewer read the corrected append_event/change functions and regression tests, then reran the focused synthetic suite. No additional broad audit or native experiment was performed.

| Corrected file | Observed SHA256 before and after tests |
|---|---|
| evolution.py | a84acebc79056e8609cd056ceaf849d9373d525796aefc0cb08b55bf4a41f04c |
| test_evolution.py | 005fd3952a9088d0e6d9669d3c68ab8a42be28c486b9f4f4c8367999cb63fda6 |
| inventory.py, unchanged | 2e21772a6f24ab7ff63e91aa55e6dd72293e0c89c7aacfc02f772581ffb46a1a |

Focused command was unchanged. Result: exit 0, **14 tests in 0.033 s, OK**; source hashes before=after. This is synthetic software verification only.

C9-H01: caller event_id now refuses before creating the ledger; generated event_id is written last. Ordinary duplicate witness still refuses and preserves one row.

C9-H02: a panel now requires both expected ACCEPT and expected REFUSE, preserved input and before/after output JSON, output-to-source/input/case binding, and recognized outcomes. Correctness is computed from the hashed output outcome against the expected outcome. A scoped adoptable decision requires at least one correction and every after output correct. The reject-all normal-control regression returns RETAIN_UNADOPTED; missing normal control and changed input binding refuse. Supplied independent detection booleans no longer determine adoption.

There are no remaining material findings in the inspected API changes. The stated limitation remains: a hash authenticates supplied bytes, not whether an untrusted producer executed them truthfully. Concrete finite config integration, final inventory population and actual research run evidence are separate from this API closure and can be checked in this same pass when supplied.

## Same-pass configuration integration closure — 2026-12-04

This is the bounded integration continuation of the same C9 pass, not a second review layer. No native solver experiment, performance update, `prepare`, commit, push, or source change was executed by the reviewer.

Observed configuration bytes: `EVOLUTION_SSOT.json`, SHA256 `2f31c2a699f0726b22faa72b55f39e356b38ed2fb11f75c49e0beb0ed5ba97ca` (unchanged across this inspection); canonical configuration identity returned by preflight `f23df88d2c7e7c1bb197f20b89894561b785d6ac4f7558469a10ac04e2a104c4`. Observed plan: `docs/plans/2026-12-04-vigilode-evolution.md`, SHA256 `193144ab1b3c85ad7962e60107eb4d2648ae156ede7f0841fdc3ea02fc0c1e53` (177 lines). The reviewed harness source is the corrected `evolution.py` SHA256 `a84acebc79056e8609cd056ceaf849d9373d525796aefc0cb08b55bf4a41f04c`.

Executed read-only CLI checks from the new worktree with Python bytecode writing disabled:

```bash
python3 -B tools/vigilode_evolution/evolution.py preflight EVOLUTION_SSOT.json
python3 -B tools/vigilode_evolution/evolution.py propose EVOLUTION_SSOT.json --wave 1
```

Both exited 0 with empty stderr. Preflight verified 80 unique pinned paths at observed HEAD `a890b8c9f7f68765897f9856f6bcdceb74cb943e`; all 39 unique module-port paths from the nine grammars exist and are pinned. Preflight explicitly returns `scientific_validation=NOT_PERFORMED_BY_PREFLIGHT`. The plan distinguishes current working-file identities from historical baselines and does not turn lexical source inventory into runtime-consumer evidence.

The actual W1 result contains exactly 12 unique recipe identities, four per selected grammar (`TRI_GARK5`, `RESIDUAL_LIFT`, `KRYLOV_TRANSPORT`), each with parent, concrete mutation, equations, module ports, obligations, `native_implementation=null`, and `status=PROPOSED_UNBUILT`. The returned counters are `native_trials=0`, `performance_updates=0`, `actual_budgeted_choice=false`. The six-wave, 12-proposal, three-implementation, four-build-job, one-numerical-thread, 120-second, 8-GiB bounds match the plan. Native memory/time/attempt/wave-wall limits are declared future executor obligations; this preparation CLI does not enforce resource limits on a native executor it does not run.

Original G0 thresholds remain order >= 4.8, same-error speedup >= 1.15, accepted-step ratio <= 1.2, common-W depth <= 8, fallback fraction <= 0.1, explicit Jacobian builds 0 and Newton iterations 0. The pinned Z1 disposition still states `NOT_ACHIEVED_BY_FROZEN_RDI_CANDIDATE`; fourth-order ARK success is not promoted to the original generic fifth-order qualification. The strict paired-error conditions, original comparator/cohort, training/holdout separation, mandatory baseline retention if no superior candidate, and owner decision for production adoption are stated consistently.

### Required scientific acceptance note, not a packet-preparation blocker

Two actual W1 `RESIDUAL_LIFT` proposals change only relaxation while `sweeps=0`:

- `1c15b4acd4fe182b1e4c910077af34c501cbe2734bdf087898eee86108eddf4c`: relaxation `3/4`.
- `b64ec42888c109a1a8096029297d932914a20fbf0ae5ffa42926c6cadb74ad4e`: relaxation `1/2`.

Their recipe bytes differ, but the stated finite-sweep operation executes no correction and hence relaxation cannot change the numerical method. R4/R8 must record these inactive-gene aliases, collapse them for native implementation selection, and not count them as novel algorithms or independent performance evidence. The same semantic-activity check applies to refresh rules when the transported/recycled subspace has dimension zero. General source-port compatibility, a full concrete mixed coefficient table, nonlinear/clock/ROW order, stability, actual consumer, and matched-error gain are intentionally later R/C obligations, not certified by `propose`.

Integration disposition: **ACCEPTABLE_AS_BOUNDED_PROPOSAL_AND_EVIDENCE_INFRASTRUCTURE**, with the above explicit R4/R8 acceptance obligation and no native-algorithm or performance admission. Both material implementation findings from this single pass are closed by the previously recorded targeted 14-test run. No broader claim about pre-existing MathHarness limitations is made.

## Same-pass inactive-gene closure and final W1 packet — 2026-12-04

The preceding R4/R8 acceptance note led to a concrete, bounded mutation-harness change within this same review pass. This section supersedes the earlier pending inactive-gene note and the earlier 80-pin configuration observation; it does not reopen the numerical solver review.

### Code semantics and exact lineage

Mutation version is now `1.1.0`, research version remains `1.0.0`. The final reviewed `tools/vigilode_evolution/evolution.py` SHA256 is `79e2cc54e35f4c72bb6158d7765576c68ca8bf10de31d653b50305c0929defb2`. Its preserved predecessor `harness/versions/evolution_v1_0.py` independently matches the formerly reviewed bytes `a84acebc79056e8609cd056ceaf849d9373d525796aefc0cb08b55bf4a41f04c` exactly.

The reviewer read the new `effective_recipe_id` and `proposals` implementation. Normalization deep-copies the recipe, checks referenced parameter names, evaluates every conditional guard against the original parameters, and removes only explicitly declared inactive parameters from the normalized identity. Guard evaluation is data equality, not execution of code from a record. The original recipe and syntactic `recipe_id` remain available. Alias records remain visible rather than silently disappearing from the proposal history. These are narrowly declared equivalence rules, not a general symbolic equivalence prover or proof that any arbitrary rule supplied by a caller is mathematically justified.

For residual lifting, `when sweeps=0 -> ignore relaxation` follows directly from the zero-iteration update definition. The reviewer independently executed bounded in-memory checks for zero-sweep equality, positive-sweep inequality, original-input immutability, preservation of old identity when no rules exist, and refusal of unknown guard parameters. All passed; these were synthetic recipe checks, not native ODE experiments. The root's preserved `tests003.json` and matching stderr show 15 tests passed (unittest 0.031 seconds, process exit 0); test-source SHA256 is `3df021b8d6d02059128513b8426cfec1fd25f0912736263b2c562f0594eb26f0`.

### Actual fixed-panel change evidence

The reviewer read `harness/inactive_gene_panel.py`, its two fixed input files, four preserved before/after outputs, `CHANGE.json`, and the command receipt; independently rehashed all nine declared evidence references and checked case/input/source bindings. The runner actually imports both preserved mutation implementations and invokes `proposals` on each identical input. It does not populate the panel from caller-written correctness booleans.

| Fixed diagnostic case | Expected | Version 1.0.0 | Version 1.1.0 |
|---|---|---|---|
| Zero sweeps, relaxation-only edits | REFUSE aliases | ACCEPT, 2 proposals; incorrect | REFUSE, 0 proposals; correct |
| One sweep, relaxation-only edits | ACCEPT active edits | ACCEPT, 2 proposals; correct | ACCEPT, 2 proposals; correct |

`inactive_gene_panel/CHANGE.json` SHA256: `81bc48c817d60c51715b3451a6a52f09902a875ed3b98dfdc101a055db5fd422`. `change.receipt.json` SHA256: `d5194cdaeecff3722116fea5dd171365130a3f6b8667d28a1767d9074a0c12f4`; exit 0. The recorded event ID is `8b1e02d8f0f85dc93d08fd5f8128c55f23ed43c07d34f31a93549cc7ca491983`, disposition `ADOPTABLE_SCOPED`, performance reward null. This is one concrete diagnostic harness improvement with a preserved normal control, not online training or evidence of a faster solver. Native trials and performance updates remain zero for this panel.

### Krylov zero-dimension rule and its actual source boundary

Source inspection showed that existing GCRO-DR rejects `GcrodrConfig.recycle_dim == 0`; `SharedBasis` also requires a positive maximum dimension, and a transient current rank zero is seeded and can grow during a solve. Therefore neither condition can justify treating refresh as inactive in those actual native paths.

The final grammar now explicitly defines `recycle_dimension=0` as a permanently non-recycling bypass, using the existing public component `rodas5p_krylov::solve_gmres(op, pc, rhs, None, config, counters)`, with no carried basis/image and no refresh/probe action. Its fresh workspace setup must be charged. Under that explicit recipe definition, `when recycle_dimension=0 -> ignore refresh` is justified; `inner_fraction` remains active. The new recipe-to-native consumer is still an R9/C5 obligation and was not implemented or benchmarked by this review.

Exact native component source inspected:

- `crates/rodas5p-krylov/src/gmres.rs`: SHA256 `1a2eaaea9c95540b87592ef31f24a00a8deea491efe92fb7aed2e0ff2f8644fc`; non-recycling `solve_gmres` entry creates a fresh `GmresWorkspace` and has no recycle-state argument.
- `crates/rodas5p-krylov/src/lib.rs`: SHA256 `0a848bfb1d9b5a92b6f3c387db0d1f53dbf8d925db1421ee5d553981f6d33d66`; exports that entry.
- `crates/rodas5p-krylov/src/gcrodr.rs`: SHA256 `5bf15e3926b76fea10e3c566623d31e55e6c12b82dd4eaebfee28209347bec7b`; zero recycle dimension is invalid.
- `crates/rodas5p-krylov/src/shared_basis.rs`: SHA256 `0f7463136e3eb2144793bde016215b0f667f6c997173726de1d3cf10785891ed`; positive max dimension and rank-zero seeding distinguish a temporarily empty basis from disabled reuse.

### Final observed configuration and prepared packet

Final `EVOLUTION_SSOT.json` SHA256 is `2c5025a9686d30790bda57f9887e1d052ca3fbaa7c5b47f3e36427f6be2fd738`; canonical identity is `ca9d8f9ac7b34507c7297df95c6e8f897c76161041151da8938d8e23836a90c1`. It has 82 source pins, including both new GMRES component paths. The reviewer read the final two conditional rules, their mathematical basis, `preflight003` receipt/output, `prepare001` receipt/output, and actual `wave01` files. Both root commands exited 0 with empty stderr.

The prepared W1 packet contains 12 remaining proposals (four per selected grammar) and separately records five inactive aliases: two residual-lifting aliases and three Krylov aliases, including a multi-axis recipe whose active inner-fraction change already has an equivalent representative. It states `PREPARED_NOT_EXECUTED`, next stage R1, native trials 0, performance updates 0, implementation budget 3, and an explicit stop before the next wave. Final packet identities:

- `research/vigilode_evolution/wave01/PROPOSALS.json`: `e0b50db8b407a3e77523864e9f0739bca131db60dd5cd274f44f8ebfadd38a45`.
- `research/vigilode_evolution/wave01/TASKS.json`: `c62104c3f21752c5137e4aafc2197104bdf161b8820a7434f61b2cf10d5a8cfd`.
- `research/vigilode_evolution/wave01/PREFLIGHT.json`: `68cce161df7fa683a1bf548779489a89c71030a47d7adb226c6491b055d948e9`.

Final same-pass disposition: **inactive-gene acceptance note CLOSED for the declared rules; bounded proposal/evidence infrastructure accepted within the stated scope.** No open material finding remains from this pass. Full mixed-method equations/order/stability, real native consumption, error-matched cost, and production adoption remain future scientific/implementation decisions; this closure does not certify them.
