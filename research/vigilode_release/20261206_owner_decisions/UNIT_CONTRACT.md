# VIGILODE-OWNER-DECISIONS-20261206: Finite Release-Preparation Unit (Owner Decisions 1–3)

- **Date / Timezone**: 2026-12-06 (Asia/Seoul)
- **Baseline Commit / Tree**: `3673ed96608060fe81d0ee47099fdce1b22c72a5` / `e0c51dd68245306657f51ec5d752b83743cc860e` (`research/vigilode-release-blockers-20261206`)
- **External Baseline Authority**: `/home/cosmosapjw/vigilode-preserved/20261206-release-blockers/PUBLISHED_CLOSEOUT.json` (archive SHA-256 `f84657d39cf7b079425bc8b1a16037b5a25da0aab9adb5581f12d59766edea1a`, `restore_execution.status = PASS_BOUNDED_RESTORED_CONSUMERS`)
- **Owned Branch / Worktree**: `research/vigilode-owner-decisions-20261206` @ `/home/cosmosapjw/worktrees/vigilode-owner-decisions-20261206`
- **Owned External Preservation Root**: `/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions`
- **Isolated Cargo Target Dir**: `/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/target`
- **Package Version / Official Release Posture**: `0.3.0-exp.2` / **`HOLD`** (`original_G0_achieved = false`, `production_default_changed = false`, `official_tag_or_release_created = false`, `no_wave07 = true`; Phase A outward-interval optimization preserved as post-unit candidate).

## Owner-Authorized Finite Scope (3 Disjoint Parallel Lanes)

1. **Decision 1 — `OPT_IN_R2_SBP_FV4` (`mol/v2_r2`)**:
   - Opt-in `r=2` Cartesian SBP (`CartesianLaplacian4Sbp`, `GrayScott4Sbp`, `Brusselator4Sbp`, `AllenCahn4Sbp`, `SineGordon4Sbp`) and Sphere FV4 (`SphereLaplacian4Fv`), structure-based weighted NSD certifier (`certify_weighted_self_adjoint_nsd`), non-periodic and periodic pentadiagonal line preconditioner (`LinePentadiagonalPreconditioner`), mathematically guaranteed $W$-SPD low-order comparator (`LineLowOrderSpdPreconditioner`, never indefinite tridiagonal truncation), reusable zero-allocation $W$-weighted CG/PCG (`WeightedCgWorkspace`), and real-consumer `StagePreconditioner` integration (`MolLineStagePreconditioner`).
   - Preserve existing `r=1`, `c1_secondary`, frozen MOL tests/thresholds, and `crates/rodas5p-integrators/src/lib.rs` untouched.
   - Explicit `DirichletSmallNPolicy` (`RefuseUnsupported` default or `FallbackUniformWPoly` disclosing `SpatialOrder::Second` and fallback axes). Quantitative physical impact evaluation of the Sphere transition-ring $L^2_W$ trade-off. Hot-loop zero heap allocations, SIMD-friendly contiguous sweeps, `Serial == RayonParallel` bit-identity, and same-PDE-error full-cost benchmarking.
2. **Decision 2 — `DUAL_EPOCH_V2` (`source_pins/`)**:
   - Non-destructive Dual-Epoch v2 preserving `g3`/`h2`, historical Epoch v1 `FAIL` receipts, and VR2-A no-repin protection untouched.
   - Execute all 5 gates `G-E2-1`..`G-E2-5` on **Commit 1 (`CODE_AND_GATES_BASELINE_COMMIT`)**: owner decision & non-equivalence disclosures, provenance + 100% `crates/**` delta enumeration since `472004029d`, `21/21` native consumer binaries + `epoch_v2_constructor_delta_contracts`, `5/5` `rodas5p-integrators` feature-matrix builds + `vigilode --all-targets` + deterministic `lib.rs` AST symbol-export manifest + negative controls, and strict non-conflation with MOL/coverage/`G0`.
   - Activate Epoch v2 (`SELECTED_EPOCH_V2_BASELINE.json`, `LIB_RS_SYMBOL_EXPORT_MANIFEST.json`, `epoch_v2_source_baseline_contracts.rs`) ONLY in a separate **Commit 2 (`EPOCH_V2_CUTOVER_COMMIT`)** after all 5 gates pass on Commit 1.
3. **Decision 3 — `PROFILED_SHARDED_COVERAGE` (`coverage_sharded/`)**:
   - Preserve original workloads, numerical acceptance criteria, and all prior raw evidence untouched.
   - Manifest all 58 exact `spatial_adjoint_contracts` selectors (0 omissions, 0 duplicates) and execute under `--profile measurement` (`60s` standard, `300s` portfolio, `90m` suite cap).
   - Execute `c5` under `--profile measurement`: `n=25..200` (`60s`/integration, `45m`/dimension), `n=400` (`180s`/integration, `90m`/dimension, 1-rep preflight + rotated `2 warmup + 7 retained`), `n=800` (`600s`/integration, `3h`/dimension, 1-rep preflight + rotated `2 warmup + 7 retained`). Separate harness exit `0` from solver `COMPLETE_OK`, distinguish `COMPLETE_OK`, `GMRES_EXHAUSTED`, `SOLVER_ERROR_OTHER`, `NUMERICAL_STAGNATION`, `TIMEOUT_INCOMPLETE`, `PROTOCOL_INCOMPLETE`, refuse winner timing comparisons on incomplete trajectories, and preserve any budget exhaustion as `INCOMPLETE`.

## Execution & Closeout Discipline

- Sole Cargo and native-timing owner: root coordinator (`rustc/cargo 1.94.1`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1` default, `RAYON_NUM_THREADS=6` local pool logged for `c5` `par6` arms, `CARGO_NET_OFFLINE=true`, `--locked`). Zero Cargo in subagents; zero overlap between builds and native timing.
- Re-verify affected primary gates, perform a single complementary read-only independent review (+ at most 1 fix pass), produce clean Commit 1 and Commit 2, complete source archive (including `cases.json`), git-less restored-source execution verification, authorized normal branch push, remote readback, and external `PUBLISHED_CLOSEOUT.json`.
