# Source-pin history review — legacy FAIL preserved

Date: 2026-12-06 Asia/Seoul. Status: **SOURCE_PIN_REVIEW_COMPLETE_POLICY_HOLD**.

## Decision

The existing `ppsw1_6b_contracts::g3_protected_sources_are_byte_identical` and `ptsw2b_contracts::h2_protected_sources_are_byte_identical` source files, embedded hashes and g3 lib.rs allowlist are unchanged. Their original FAIL evidence remains authoritative for their historical source-protection contract. No test was renamed, ignored, removed, re-pinned or replaced. No Cargo command was executed by this lane.

The VR2-A preregistration explicitly says to protect the existing source pins, report their failures and not rewrite hashes. This review obeys that restriction. The coordinator confirmed that the current unit does not automatically override it. `OLD_PIN_MIGRATION.json` therefore records **DEFERRED_NOT_APPLIED**, not an approved migration.

`472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a` is the selected input tree for current release preparation. It is already a failed full-release-gate source input. Selecting its identity neither approves a solver release nor asserts equivalence with the historical protected implementations. `SELECTED_SOURCE_BASELINE.json` names its exact bytes separately from the legacy pins.

## What was actually inspected

Read the two complete guard bodies, the five changed source diffs, the historical lib allowlist and its expanded current declarations/exports, the source commit histories, and the linked scope/review records. Git SHA1 blob identity and file SHA256 identity are kept separate. Each old hash below was located in a real ancestor blob; the raw blob and original native tests are preserved under this folder. The five ordinary mismatches are common to both sentinels. The original native guards stop at their first failing sequential.rs assertion, so the additional mismatches and latent lib mismatch below are static provenance findings rather than five newly executed native failures.

| Source | Old blob / observed commit | Subsequent source change to selected baseline |
|---|---|---|
| sequential.rs | 1e5e94d7b02e6846bc425036981cb2169a7c0efb / 1403e1082c3a8d0d52d33a85924791238460b9d6 | f95b3cdf9: N02 optional attempt observer; 164-line diff |
| rodas5p_matrix_free_fast.rs | 8c389ca973568402125b48e5574304d31640e9d2 / 1d421b17dec522e4cc39d9d57b81ba9bd7cf4223 | 13 subsequent source commits through d4501ffb5; 2670-line diff |
| problem.rs | eebdd1e077d5887ebc7b6b5b12b5215ef3c4e797 / ad10357ad915332740fb69e8a9af6cccdf642f5a | e229277da: model-epoch declaration presence accessor; 15-line diff |
| integrate.rs | 02282136fb16376406a92de360596a36a965d6ce / 3e450ad9be7409047284814f98cd34409c02acf6 | e229277da: N04 trace and named acceptance predicate; 157-line diff |
| core/norms.rs | 1e8b3c844d7ccbc7bbde221fa7379ee1d79a4aa5 / 58acfeba309d551df9dbbb7079eeb6d25910e02b | 3e5034efc: R2-N02 caller-owned scale storage; 54-line diff |

The old commit named here is an observed commit containing the matching blob, not a claim that the old sentinel was first created at that commit. `HISTORY_DISCOVERY.json` records the exact old/current SHA256, both blob IDs, ancestor checks and later commit subjects.

## Semantics of the changes

### sequential.rs, problem.rs and integrate.rs

N02 adds `NativeAttemptObserver` plumbing at the live stage solve and exposes a new observer entry point. Existing calls pass None; the new entry point also records work and terminal/accepted disposition. This is a functional/API addition to an actual protected file. Its report and source diff describe the opt-in scope. The historical N02 report records parity fixtures but the current pin review did not rerun them.

N04 adds `frg_has_model_epoch()` as a presence check, without invoking the epoch callback. It adds optional before/after attempt trace data and extracts the old conjunction into `frg_guard::actual_accepts`. The latter was read directly: `report_accepted && error <= 1. && y.iter().all(|v| v.is_finite())`. That expression matches the old inline predicate. This local source correspondence does not establish every old/new execution trace or allocation as identical. The historical N04 report expressly distinguishes branch equality from next-step/grid equality and records its review limitations.

### norms.rs

R2-N02 adds `error_scale_into`, exact output-shape validation, shared input validation and shared scale filling. The old allocating API now allocates a zero-initialized vector and uses the same fill helper; the new API permits partially written output on an arithmetic error and grants no authority to such output. This is a documented storage/API change with historical parity/allocation tests. The mathematical scale formula is still visible in the diff, but byte identity is false and no global semantic-equivalence claim is made here.

### matrix-free driver

This is a substantial evolution, not a formatting drift. The inspected change introduces current-W projection storage and configuration, right-preconditioner interfaces and physical-coordinate scaling, bounded defect correction, stage0 probe receipts and invalidation, counted physical Krylov paths, FRG transpose-sensitive tolerances, additional statistics, and new public entry points. Legacy fallback branches remain present, but the workspace constructor also computes sensitivity weights and prepares JVP operator storage. Therefore even blanket setup/cost identity with the old driver cannot be inferred from opt-in flags being None.

The 13 later source commits cover VR2-A, UC-P2, S04, Dual G1/G3, WS integration and adversarial fixes. Relevant recorded scope includes `docs/vigilode_vr2a_current_w_projection_20261129/PREREGISTRATION.md`, UC preregistration, `research/structured_routing/S04/PROTOCOL.json`, and Dual G1/G3 node contracts. The IMEX-FRG audit records and source history cover later fixes. These are traceable project records. They are not an independently recovered signed user approval for every commit, nor do their historical PASS entries override the current full-release FAIL.

## lib.rs is a real additional mismatch

The last sentinel update is `9daf78fdb5e76db0b5ecb522c0fef86b3027e01f`. Its lib.rs blob is `73b0ec6316d42715ba19751b9d6b3013a7734f54`, raw SHA256 `2908c18999457347499606995a9813fcdc736b05e1274d63665c96b203ce45ba`. Applying the four exact original allowlist removals reproduces the historical expected digest `1ad6c849a4e8ccd3aed86979e603d7365a8e78215fddf4001b2d00a9897402a9`.

The selected baseline lib.rs raw SHA256 is `cf722a1d8b3b8c70e50e84063c4d8590d2e194c15d7580476fc54e8a68e2c34f`. The original normalization produces `6757ba12ff09a4725792de0ce4f7dff1ae06598790c11ed8bbbf149795db9883`, so the historical lib contract still fails after ordinary pins are considered.

The full 441-line diff adds 30 public module declarations and 95 public re-export names under a flat pub-use inventory. No existing public module or re-export name disappeared in that inventory, but multiple existing modules/exports became conditional on `research-gates`. Therefore this count does not establish backward-compatible visibility. New groups include affine/FRG witnesses, RETRO/event/DAE modules, low-depth ROW and composite drivers, IMEX and RDI drivers, evolution consumers, DOPRI stage kernels, reusable output arenas, dense controls, lagged relaxation and matrix-free projection/preconditioner APIs. Full exact names, removed-name lists, all old allowlist strings and later history are in `LIB_ALLOWLIST_REVIEW.json`; the raw diff is in `diffs/lib.rs.patch`.

Expanding the old four-block allowlist to swallow these additions would change the old guard's authority. That action is not applied or approved here.

## Read-only verification and optional candidate

The read-only `verify_source_baseline.py` checks (1) 16 selected source/test files against the exact selected Git tree and blob IDs, (2) unchanged original sentinel files and archived snapshots, (3) five old matching blobs and ancestor relations, and (4) exact reproduction of the old lib normalization. It also reports current worktree identity separately. The executed provenance mode passed its stated identity checks, and the worktree comparison happened to match at the recorded observation. This is not a native test, numerical validation or release pass. `PROVENANCE_RUN.json` records the real command, Python version, wall time and exit0; `PROVENANCE_CHECK.json` contains all comparisons.

Commands for a later reader:

```sh
python3 research/vigilode_release/20261206_frg/source_pins/verify_source_baseline.py --repo . --scope provenance
python3 research/vigilode_release/20261206_frg/source_pins/verify_source_baseline.py --repo . --scope worktree
```

The second command is the strict current-source guard and exits nonzero if the selected files differ. An authorized later source repair must be recorded as a new source identity, not silently written into this manifest. The provenance command still distinguishes historical identity from current changes.

An optional new native test is provided only as `OPTIONAL_BASELINE_GUARD.patch` and `candidate/release_frg_source_baseline_contracts.rs`. It adds a separate test of the 16 selected identities and leaves both old sentinels unchanged. `git apply --check` succeeds; no source application or native compile/run occurred. Adding this extra native guard is not needed to decide the legacy failures; the manifest verifier already provides a reviewable current-source identity check. The candidate therefore remains **NOT_APPLIED**.

If explicitly selected later, its target is:

```sh
cargo test --locked -p rodas5p-integrators --test release_frg_source_baseline_contracts -- --exact selected_release_source_baseline_is_byte_identical --nocapture
```

That new test could pass while both historical tests still fail. A green new test would not close B4's old protection-policy issue.

## Remaining policy decision and relation to FRG consumer identity

The five changed source files plus expanded lib.rs history remain an explicit protection-policy decision. Current source ancestry and recorded work make the changes traceable; they do not make old and new programs mathematically interchangeable. Any future active-epoch transition must say what source it protects, preserve the old tests/results, identify reviewed authorized deltas, and keep numerical/accuracy gates separate. Until that decision exists, the legacy source guard FAIL remains a release blocker.

The attachment's consumer/representation identity principle applies directly: byte identity selects a representation. A hash change is neither a proof of invalid numerical behavior nor a proof of semantic transport. A new hash guard protects a different representation and cannot retroactively satisfy the old representation's immutable-byte claim. This review therefore keeps provenance checks, old guard failure, semantic scope and original G0 disposition separate.

`skill_context_used`: physmath-research-loop1.3.0, CODING_LOOP C1-C3, POLICY_INTEGRATION (one primary pass, preserve frozen failures and scope), attached IMPLEMENTATION_CONTRACTS/DECISIONS, AGENTS.md/RELEASE_SSOT. No new reviewer or subagent. Router correction already owned by the earlier task was not touched.
