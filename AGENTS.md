# Standing holdout and independent-review rule (2026-12-08 Asia/Seoul, OQ-6)

A `BLOCKER` or `MAJOR` finding of an independent review that bears on an owner approval goes back to the owner before any holdout or confirmatory corpus is generated or read. Approved by owner decision on 2026-12-08 (`VIGILODE-REFEREE-EXEC-FIX-20261208`, `OQ-6`).

---

# Active owner-decisions release-prep closeout (2026-12-06 Asia/Seoul)

Read RELEASE_SSOT.json and RELEASE_SSOT.md for VIGILODE-OWNER-DECISIONS-20261206. Starting from 3673ed96608060fe81d0ee47099fdce1b22c72a5, this finite unit executed all three owner decisions across two strictly separated commits (Commit 1 `dc938dd74c22eb995dab5eafa1d4df2baf833a08` for code + pre-cutover gates, Commit 2 for Epoch v2 cutover activation + closeout):
- Decision 1 (`OPT_IN_R2_SBP_FV4`): Implemented opt-in `r=2` Cartesian SBP, reaction-diffusion, Sphere FV4, structure-based weighted NSD certifier, non-periodic/periodic pentadiagonal and mathematically guaranteed W-SPD low-order line preconditioners, zero-alloc W-CG, and real ODE consumer integration (`mol_v2_r2_contracts` 13/13 PASS, 0 hot-loop allocs, `Serial == RayonParallel` bitwise, same-error benchmark `SAME_ERROR_BENCH.json`, quantitative Sphere transition-ring study `SPHERE_TRANSITION_RING_IMPACT.json`). Existing `r=1`, `c1_secondary`, and frozen `r=1` MOL failures (`FAIL_PRESERVED`) remain untouched.
- Decision 2 (`DUAL_EPOCH_V2`): Enforced VR2-A no-repin (`g3`/`h2` byte-identical, reported post-cutover as `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`), passed all 5 gates `G-E2-1`–`G-E2-5` on Commit 1 (`22/22` native consumer binaries, `6/6` feature-matrix/downstream builds, 4/4 `lib.rs` AST controls, documented non-equivalences), and activated `SELECTED_EPOCH_V2_BASELINE.json` + `LIB_RS_SYMBOL_EXPORT_MANIFEST.json` + `epoch_v2_source_baseline_contracts.rs` (3/3 PASS without `.git`) in Commit 2.
- Decision 3 (`PROFILED_SHARDED_COVERAGE`): Verified `spatial_adjoint_contracts` 58/58 PASS under `--profile measurement` (`332.0s`, 0 omissions/duplicates/timeouts) and executed `c5` `n=25..800` profiled sharded coverage (`2215.0s`, 0 timeouts/budget exhaustions; `n=25..400` 6/6 arms `COMPLETE_OK`, `n=800` `dense` 7/7 `COMPLETE_OK` vs all 5 unpreconditioned MF arms 0/7 `GMRES_EXHAUSTED`, refusing unfair speed comparisons).

Read `research/vigilode_release/20261206_owner_decisions/{RESULT.json,REPORT_KO.md,TRACEABILITY.json,HANDOFF_PROMPT_KO.txt}` and external `/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/PUBLISHED_CLOSEOUT.json`. Package remains `0.3.0-exp.2` and official release remains **`HOLD`** (`original_G0_achieved = false`, `production_default_changed = false`, `official_tag_or_release_created = false`, `no_wave07 = true`, Phase A outward-interval optimization preserved as post-unit candidate). Do not rerun completed units automatically, weaken G0/thresholds, mutate `g3`/`h2`, promote production defaults, open `wave07`, or create official tags/releases. Normal research commit/push/readback and verified preservation remain authorized.

---

# Active release-blocker repair & diagnostic closeout (2026-12-06 Asia/Seoul)

Read RELEASE_SSOT.json and RELEASE_SSOT.md for VIGILODE-REL-BLOCKERS-20261206. Starting from 341a1239222d17721e319c39c9abda23196a4f6d, this finite three-lane unit resolved all-target Clippy (0 diagnostics across vigilode and rodas5p-core, 14/14 primary suite PASS, 58/58 vigilode-bench PASS, 38/38 immutable pins verified), decomposed spatial_adjoint_contracts and c5 runtime bottlenecks, delivered the VR2-A-preserving Dual-Epoch v2 migration proposal, completed the 6-axis spatial operator candidate study, and executed the predeclared 12-cell K=64 cache phase-decomposition probe while keeping 20261206_frg/cache/raw/** untouched. Read research/vigilode_release/20261206_blockers/RESULT.json, REPORT_KO.md, HANDOFF_PROMPT_KO.txt, and external /home/cosmosapjw/vigilode-preserved/20261206-release-blockers/PUBLISHED_CLOSEOUT.json.

Package remains 0.3.0-exp.2 and official release remains HOLD. Three frozen MOL gates, two legacy source-pin contracts (g3/h2), incomplete full normal/ignored coverage, and original G0 require explicit owner decisions before any cutover. Do not rerun completed units automatically, weaken G0/thresholds, repin g3/h2 without approval, change production defaults, open wave07, or create official tags/releases. Normal research commit/push/readback and verified preservation remain authorized.

---

# Active release preparation with FRG applications (2026-12-06 Asia/Seoul)

Read RELEASE_SSOT.json and RELEASE_SSOT.md for VIGILODE-REL-FRG-20261206. The local full gate at 4720040 is FAIL_NOT_QUALIFIED. The finite review/repair/cache unit is complete with official release HOLD; read research/vigilode_release/20261206_frg/RESULT.json, REPORT_KO.md and the external PUBLISHED_CLOSEOUT.json named by RELEASE_SSOT. Follow HANDOFF_PROMPT_KO.txt for a newly authorized bounded release-blocker unit; do not rerun this completed unit automatically. Reuse attached completed R1–R10 evidence with exact provenance. Preserve original G0, all historical failure bytes and the three MOL finite-grid blockers. No automatic wave07, solver-default promotion or official tag/release. Normal research commit/push/readback and preservation remain authorized.

---

# Active release preparation (2026-12-05 Asia/Seoul)

Read RELEASE_SSOT.json and RELEASE_SSOT.md first for the current request. Local W1–W6 completed at f02d91fdcac409914fcef4bf66651e83559d8b45; the finite plan is exhausted and there is no wave07. The explicitly requested VIGILODE-REL-PREP-20261205 unit reviews and repairs this result for the 0.3.0-exp.2 experimental source candidate. Its frozen R1–R10 contract and current evidence are under research/vigilode_release/20261205/. Historical execution pointers below are superseded for this release-preparation unit.

Preserve frozen history and original G0. W6 performance ledger has62 summary-only rows and is excluded from current release learning/promotion; use the new raw-pair admission/replay tool. Mathematical errata narrow the claimed C2 resolvent theorem and C3 nonlinear certificate. No automatic production-default promotion, new wave or official tag/release. Current normal research commit/push/readback and preservation authorization continues.

---

# Active VigilODE evolution research (2026-12-04 KST)

For the explicitly authorized cost/accuracy and fusion/coevolution research line, use EVOLUTION_SSOT.json, EVOLUTION_SSOT.md, docs/plans/2026-12-04-vigilode-evolution.md and research/vigilode_evolution/HANDOFF_PROMPT_KO.txt. P0 computations are complete; wave01 is prepared but unexecuted and the next actual stage is R1. Execute one selected finite wave through R1–R10 then C1–C10, at most3 native implementations, then checkpoint and stop. Do not revive historical RDI/DUAL/FRG graphs, lower G0, expand to wave7, change production defaults or release authority. All prior failures/raw records and source pins remain evidence. Use actual consumers, same-error/full-cost comparisons, independent witness counts, one complementary review, and no holdout learning. Source presence or prepared proposals are not scientific success. Existing host access/approval controls remain authoritative.

Normal research commit/push/readback, verified backup and cleanup of owned superseded worktrees are authorized by the existing task. Keep all unrelated/main worktrees intact. Read the final publication receipt named in EVOLUTION_SSOT.md for the exact handoff commit. Later edits require a new candidate/source identity rather than silent replacement of seed pins.

---

# Active VigilODE RDI research (2026-12-03)

For this research line use RDI_SSOT.json, RDI_SSOT.md, and the selected node in docs/ssot/vigilode-rdi-20261203/nodes/. The inherited DUAL/FRG/R2 pointers below are historical. Execute only selected node or explicitly authorized wave; no automatic graph growth. Preserve original G0 and release authority; allocation is an optimization target. Publish and back up each node, clean only verified superseded worktrees.

---

# Active VigilODE dual-track research (2026-12-02 KST)

For subsequent VigilODE research-node requests on this development line, read
DUAL_SSOT.json, DUAL_SSOT.md and the named node in
docs/ssot/vigilode-dual-20261202/nodes/. The fixed graph and current execution
state there are authoritative for this line. The FRG and R2 graphs below are
historical closed research lines; do not revive or rewrite them. Only the
selected node or explicitly selected R/C stage(s) may execute. See the new
parallel integration and MathHarness contracts; no automatic node growth,
production default change or release without owner approval.

---

# VigilODE next-version research instructions

For VigilODE v0.3 research/development, read `SSOT.json` and `SSOT.md`, then the named node contract in `docs/ssot/vigilode-v0.3-frg-20261130/`. This routing was requested by the user on 2026-11-30 Asia/Seoul. It supersedes older next-task planning pointers for this development line only.

- The active finite graph has exactly V03-N01 through V03-N14. No automatic node additions, audit subgraphs, or new version cycles.
- Execute only the user-selected node or R/C stage. A request for a whole node permits that fixed contract and its necessary theory/coding stages, with valid existing evidence reused.
- Treat the detailed sketches as planned work. Do not convert a completed planning artifact, exact fixture, source hash or schema check into solver/runtime/scientific PASS.
- Preserve `v0.2.0-scoped-rc2`, its exact package bytes, original spatial failures and original G0 thresholds. The new plan does not expand the released support scope.
- Preserve immutable raw inputs, append-only historical ledgers and old task state. Record current node evidence separately under `research/vigilode_v03/Nxx/`.
- Maintain true residual sign, K-stage units, distinct main/embedded/dense outputs, P versus U, actual WRMS/history, named global reference and one owner per defect.
- Apply existing derivative and replay permissions. Required witness absence is explicit Unavailable; optional routes may remain disabled.
- Every numerical run has finite parameters/resource limits before execution. Productive repairs stay inside the same node; repeated unchanged failures and reviewer recursion do not create work.
- Use focused verification and actual logs. Keep theoretical, numerical, implementation, environment and access-policy failures distinct.
- Commit and push authorized artifacts; verify the remote commit/paths and preserve the original attachment identity. Do not publish a solver version without corresponding user authorization.

The historical switcher-v2 workflow in `CLAUDE.md` continues to apply when that legacy task family is actually selected. Its gate state and ledger procedures are not altered by this planning migration. Current host access controls always remain in force.
