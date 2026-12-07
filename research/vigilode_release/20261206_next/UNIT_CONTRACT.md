# VIGILODE-REL-NEXT-20261206: Frozen Finite Release-Preparation Unit (Owner Decisions 1–3)

- **Date**: 2026-12-06 (Asia/Seoul)
- **Baseline**: `research/vigilode-release-blockers-20261206` @ `3673ed96608060fe81d0ee47099fdce1b22c72a5` (tree `e0c51dd68245306657f51ec5d752b83743cc860e`)
- **External Baseline Authority**: `/home/cosmosapjw/vigilode-preserved/20261206-release-blockers/PUBLISHED_CLOSEOUT.json`
- **Owned Worktree / Branch**: `/home/cosmosapjw/worktrees/vigilode-release-next-20261206` (`research/vigilode-release-next-20261206`)
- **Owned External Preservation Root**: `/home/cosmosapjw/vigilode-preserved/20261206-release-next`
- **Package Version / Release Posture**: `0.3.0-exp.2` / official release **`HOLD`** (`original_G0_achieved = false`, `production_default_changed = false`, `official_tag_or_release_created = false`, `no_wave07 = true`; Phase A outward-interval optimization deferred to post-unit candidate).

## Owner-Approved Scope (3 Parallel Research/Implementation Lanes)

1. **Decision 1 — `OPT_IN_R2_SBP_FV4` (`mol/v2_r2`)**:
   - Implement opt-in `r=2` spatial operators (`CartesianLaplacian4Sbp`, `GrayScott4Sbp`, `Brusselator4Sbp`, `AllenCahn4Sbp`, `SineGordon4Sbp`, `SphereLaplacian4Fv`), structure-based weighted self-adjoint NSD certifier (`certify_weighted_self_adjoint_nsd`), non-periodic and periodic pentadiagonal line preconditioner (`LinePentadiagonalPreconditioner`), mathematically guaranteed SPD low-order comparator (`LineLowOrderSpdPreconditioner`), and reusable zero-allocation $W$-weighted CG/PCG (`WeightedCgWorkspace`).
   - Preserve existing `r=1` operators (`cartesian.rs`, `reaction.rs`, `sphere.rs`, `advection.rs`, `line.rs`), `c1_secondary`, frozen MOL tests/thresholds, and `crates/rodas5p-integrators/src/lib.rs` byte-identically.
   - NEVER use indefinite tridiagonal truncation. Handle Dirichlet $N < 4$ via default explicit refusal (`RefuseUnsupported`) or opt-in fallback disclosing exact method identity (`FallbackUniformWPoly` + `SpatialOrder::Second`). Quantitatively evaluate Sphere transition-ring physical impact. Verify hot-loop zero heap allocations, SIMD-friendly contiguous loops, `Serial` vs `RayonParallel` bit-identity, real ODE consumers, and same-PDE-error full wall-clock/work cost.
2. **Decision 2 — `DUAL_EPOCH_V2` (`source_pins/`)**:
   - Preserve `g3`/`h2`, historical Epoch v1 `FAIL` receipts, and VR2-A no-repin protection untouched.
   - Execute all 5 gates `G-E2-1`..`G-E2-5` on **Commit 1 (`CODE_AND_GATES_BASELINE_COMMIT`)** — including `21/21` native consumer tests, `5/5` `rodas5p-integrators` feature-matrix builds + `vigilode --all-targets`, deterministic `lib.rs` AST symbol-export manifest + negative controls, explicit acknowledgment of documented non-equivalences, and strict non-conflation with MOL/coverage/G0.
   - Activate Epoch v2 (`SELECTED_EPOCH_V2_BASELINE.json`, `LIB_RS_SYMBOL_EXPORT_MANIFEST.json`, `epoch_v2_source_baseline_contracts.rs`) ONLY in a separate **Commit 2 (`EPOCH_V2_CUTOVER_COMMIT`)** after all 5 gates pass on Commit 1.
3. **Decision 3 — `PROFILED_SHARDED_COVERAGE` (`coverage_sharded/`)**:
   - Preserve original workloads, numerical acceptance criteria, and all existing raw evidence.
   - `spatial_adjoint_contracts`: manifest all 58 exact selectors (0 omissions, 0 duplicates), run in `--profile measurement` (`60s` standard, `300s` portfolio, `90m` suite budget).
   - `c5_measured_crossover_paired_interleaved`: `n=25..200` (`60s`/integration, `45m`/dimension), `n=400` (`180s`/integration, `90m`/dimension, preflight + 2 warmup + 7 retained rotated), `n=800` (`600s`/integration, `3h`/dimension, preflight + 2 warmup + 7 retained rotated). Separate outer exit 0 from solver `COMPLETE_OK`; distinguish `COMPLETE_OK`, `GMRES_EXHAUSTED`, `SOLVER_ERROR_OTHER`, `NUMERICAL_STAGNATION`, `TIMEOUT_INCOMPLETE`, `PROTOCOL_INCOMPLETE`; never compare incomplete vs complete timing for winner claims.

## Execution Discipline
- Sole Cargo & native-timing owner: root coordinator (`rustc/cargo 1.94.1`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1` default, `RAYON_NUM_THREADS=6` explicitly logged for `c5` `par6` arms, `CARGO_NET_OFFLINE=true`, `--locked`). Zero Cargo in subagents; zero overlap between native timing and builds.
- Close with single read-only independent review (+ at most 1 fix pass), Commit 1 + Commit 2 clean commits, complete source archive (including `cases.json`), fresh git-less restored-source compile & execution verification, normal push + remote readback of both commits, clean worktrees, and external `PUBLISHED_CLOSEOUT.json`.
