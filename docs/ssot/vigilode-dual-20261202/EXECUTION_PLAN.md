# VigilODE Dual-Track Implementation Plan

**Goal:** 실제 지원 구조에 맞는 backend 계산경제와 original Jacobian-free G0를 독립적으로 개선하고, 두 연구축의 실질적 결과를 유한 종결한다.

**Architecture:** B0 common baseline 후 A1–A4 / G1–G4 independent chains; Z1 evidence join. Each node contract includes R1–R10 and C1–C10, actual computation sketches, output ports, native code seams and finite stop. Separate worktrees, targets and ledgers.

**Tech Stack:** Rust 1.94.1 pinned repository toolchain, current VigilODE / rodas5p native crates, Python/SciPy independent reference, MathHarness General 3.1.0 authenticated local upstream and versioned MathHarness-VigilODE 0.1.0 extension. Use CAS and literature where mathematically necessary. No requirement to use all plugins in every stage.

## Global constraints

Read CONSTITUTION.md, VALIDATION.md, CORPUS.json and SOURCE_LOCK.json first.
Do not reopen R2/FRG, change main, release tags, published default, or
publish a new solver. No heap-allocation gate. No performance reward for
a missing/failed comparator; no held-out feedback. B0 locks the actual
physical model/source and baseline before training. Historic references
may be reused only under the correct identity; otherwise explicitly
record absence. Never use a progress count as scientific evidence.

## Six finite waves

| Wave | Track A / shared | Track G | Actual handoff |
|---|---|---|---|
| 0 | B0 common baseline, reference/input identity | same | actual baseline pilots, corpus, asset map, benchmark |
| 1 | A1 structural features / cost ranges | G1 physical-coordinate GMRES and S04 | cost contracts, native kernel candidates |
| 2 | A2 concrete backend economy / one-stage probe | G2 constructive low-depth internal mutation | backend and tableau candidates or nulls |
| 3 | A3 opt-in causal consumer / abstain | G3 actual module consumer and composite fast lane | frozen candidate(s), tested interfaces |
| 4 | A4 locked routing holdout | G4 locked original-mission/independent generic holdout | measured outcomes and support per track |
| 5 | Z1 combined evidence, optional compatible integration | same | finite close, next=null |

Every wave stops before the next. The user can name a node, select specific
R/C stages, or explicitly authorize a parallel wave; do not infer whole
DAG execution. When only one ready node is selected the other stays ready.
A negative/inconclusive terminal predecessor provides its actual evidence
or an explicit unavailable port, not a success prerequisite. For example
A2 can keep existing native backend even if A1 rejects a complex model.
G3 can use G1's exact separable improvement even if G2 finds no new tableau.
A4/G4 are fixed candidate evaluations: not search nodes.

## Branch and execution commands

Start on the coordinator branch, in an isolated existing worktree:
    git fetch origin research/vigilode-dual-track-20261202
    git switch research/vigilode-dual-track-20261202
    git status --porcelain
    python3 tools/vigilode_dual.py status
    python3 tools/vigilode_dual.py validate --check-sources

For a named ready node read its JSON/Markdown (e.g. nodes/B0.md).
Use a fresh named research branch from the actual required predecessor
commit. Do not copy a dirty checkout or share Cargo targets. For two
parallel tracks use disjoint CPU sets if possible and serialize timing
windows otherwise. Use the existing pinned vendor:
    /home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
Example focused native command (adapt to the node's actual target):
    bash tools/cargo-offline.sh --vendor-dir "$VENDOR" test --frozen -p rodas5p-integrators --profile measurement -j2 --test s04_defect_contracts -- --test-threads=1
For science experiments record actual complete commands, build identity,
profile, CPU affinity and chosen caps; don't claim a test passed from
this example. B0 no new solver; A/G implementation only in named nodes.

Commit result at research/vigilode_dual/nodes/ID/RESULT.json and named
ports, report and needed evidence. Use expected node branch name:
research/vigilode-dual-b0-20261202, research/vigilode-dual-a1-20261202,
... research/vigilode-dual-g4-20261202, research/vigilode-dual-z1-20261202.
Before push confirm owned worktree and exact staged paths. Push normally,
read back exact commit and output bytes, archive incremental bundle and
manifest. No automatic PR. A worker never edits coordinator state.
Coordinator fetches the exact node branch, then:
    python3 tools/vigilode_dual.py record B0 --commit <actual-published-commit>
    python3 tools/vigilode_dual.py status
Record only a terminal actual result; per-stage interim checkpoint is
not terminal. The CLI checks expected ref, actual Git blobs, direct
dependency identities, node port names and graph order. It never executes
a scientific command or launches another node. Inspect actual claim
evidence before recording; mechanical validation isn't scientific PASS.
Commit/push the updated EXECUTION_STATE.json on coordinator after readback.

## Result contract

RESULT.json at research/vigilode_dual/nodes/ID/ must contain:
- node: exact ID; outcome: one of COMPLETED_POSITIVE_SCOPED,
  COMPLETED_NEGATIVE_SCOPED, COMPLETED_INCONCLUSIVE, BLOCKED_EXTERNAL.
- consumed_nodes: map direct prerequisite IDs to published evidence commits
  from coordinator state (empty B0). Other transitive sources may be listed
  in source evidence, not implicit cross-track dependencies.
- scope, claim_status, reason, actual_commands, resource_limits, next_action:
  truthful nonempty scope/evidence summary (commands can be [] only if actual
  outcome is not executed and reason explicitly explains).
- stages: map all R1–R10/C1–C10 to {status, evidence, reason}, status
  DONE / REUSED / NOT_APPLICABLE / NOT_RUN / FAILED / BLOCKED. Evidence is a
  relative path or an explicit explanation; DONE needs actual material
  output. Do not create empty files to satisfy stages.
- ports: exact keys of DAG node output_ports, each
  {availability:"available",path:"research/vigilode_dual/nodes/ID/...",
  sha256:"..."} or {availability:"unavailable",reason:"..."}.
  Null candidate represented by an actual decision artifact or explicit
  unavailable port. No fake PASS. BLOCKED_EXTERNAL allowed.
- tests / scientific results / limitations / source/binary identities
  as appropriate to real outputs. Never claim hash verification equals
  mathematical validity. Report field values beyond CLI structural checks
  in REPORT.md.

## Decisions made at planning time

New graph shape, new holdout descriptors and finite execution ceilings chosen
here, not a user-specified performance result. G0 original metric unchanged.
A primary endpoint scope chosen because actual released supported routes
are endpoint-oriented; G new generic uses 11 times. B0 binds actual reference
data and original G0 availability. Native route, precise candidate math and
whether new API or only research example needed are delegated to each bounded
node. No official publication authorization follows from this plan.
