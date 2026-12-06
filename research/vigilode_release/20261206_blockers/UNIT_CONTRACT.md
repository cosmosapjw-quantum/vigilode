# VIGILODE-REL-BLOCKERS-20261206: Frozen Finite Release-Blocker Repair & Diagnostic Unit

- **Date**: 2026-12-06 (Asia/Seoul)
- **Baseline**: `research/vigilode-frg-release-20261206` @ `341a1239222d17721e319c39c9abda23196a4f6d` (tree `fd3f0ae872195f2dd7a41acabc050e6d78746e8b`)
- **External Baseline Authority**: `/home/cosmosapjw/vigilode-preserved/20261206-frg-release/PUBLISHED_CLOSEOUT.json`
- **Owned Worktree / Branch**: `/home/cosmosapjw/worktrees/vigilode-release-blockers-20261206` (`research/vigilode-release-blockers-20261206`)
- **Owned External Preservation Root**: `/home/cosmosapjw/vigilode-preserved/20261206-release-blockers`
- **Package Version / Release Posture**: `0.3.0-exp.2` / official release **`HOLD`** (no official tag/release, no production default change, no `wave07`, no frozen threshold/source-pin weakening, original `G0` preserved).

## Scope & Bounded Implementation Budget (Max 3 New Diagnostic Probe Examples)

1. **Lane A — Release Engineering (All-Target Clippy)**:
   - Ordered minimal batches A1–A6 derived from `20261206_frg/engineering/{CLIPPY_ALL_TARGET_INVENTORY.json,CLIPPY_DIAGNOSTICS.csv,CLIPPY_NEXT_MINIMAL_BATCHES.md}` (323 unique diagnostics, 69 files).
   - Preserve exact numerical coefficients (no literal truncation for `excessive_precision`; exact item-level `#[expect(..., reason = "...")]` only), exact `0..n` floating-point arithmetic order, public APIs, allocation behavior, and byte-identical `crates/vigilode-bench/src/**`. No crate/module blanket `#[allow]`.
   - Authoritative gate: `cargo clippy -p vigilode -p rodas5p-core --all-targets --locked --no-deps -- -D warnings` must exit `0` before recording all-target PASS.
2. **Lane B — Coverage & Provenance**:
   - Bounded runtime localization of `spatial_adjoint_contracts` / `source_owned_primal_replay_portfolio` (`frg_spatial_portfolio_probe`, example #1) and `ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved` (`frg_c5_crossover_arm_probe`, example #2), preserving unmodified solver semantics and unmodified legacy test files, recording empirical wall-time/step/stagnation locus separately from static guard absence.
   - Source-pin Epoch v2 migration specification (`source_pins/EPOCH_MIGRATION_SPEC.json`, `EPOCH_MIGRATION_PROPOSAL_KO.md`) honoring VR2-A no-repin protection and preserving `g3`/`h2` legacy FAIL without overwrite/ignore/rename.
3. **Lane C — Numerical Contracts & Cost**:
   - Spatial operator candidate study (`numerical_and_cost/spatial_candidates/`): spectral/algebraic uniqueness proofs for radius-1 Cartesian (`c1` vs `c1_secondary`) and sphere (`Y10`/`Y20` sampled-band jump), plus quantitative evaluation of radius-2 conservative $W$-symmetric candidates across all 6 fixed axes (conservation, weighted self-adjointness, boundary/pole behavior, Jacobian/JVP consistency, stencil radius, operator/solve cost), keeping all 3 frozen MOL tests and `src/mol/*.rs` unmodified (`FAIL` preserved).
   - Predeclared phase-decomposed dense-row cache cost probe (`frg_dense_cache_phase_probe`, example #3; frozen `PROBE_PLAN.json` before timing): 12 cells including both regression cells (`C3 n=32 m=1 lift=on reuse`, `C2 n=32 m=16 lift=off fresh`), `K=64` batched uninstrumented + phase-split (`setup`, `stage_and_replay`, `row_formation`, `midpoint_lift`, `consumer_eval_load`, `output_commit`), `1` warmup + `7` alternating AB/BA blocks × `3` reps + `2` `GlobalAlloc` runs, preserving `20261206_frg/cache/raw/**` untouched.

## Execution & Resource Limits
- Sole Cargo and native-timing owner: root coordinator. Subagents may edit disjoint source files or perform read-only audits only; zero `cargo`/`rustc` calls in subagents.
- Fixed environment: Rust/Cargo `1.94.1`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=1`, `RAYON_NUM_THREADS=1`, `OMP_NUM_THREADS=1`, `OPENBLAS_NUM_THREADS=1`, `MKL_NUM_THREADS=1`, `CARGO_NET_OFFLINE=true`, `--locked`. (Single-arm `c5` historical `par6` diagnostic probe explicitly sets Rayon pool `6` as defined by `c5` and logs this override.)
- Caps: build `1200s`, focused test `300s`, standalone portfolio probe `120s`–`180s`, per-arm `c5` subprocess `15s` (36 arms max), per-grid spatial subprocess `60s`, Python spatial study `60s`. Any log `> 10 MiB` is preserved losslessly via gzip with original SHA-256 receipt.

## Acceptance & Stop Conditions
- Close with primary verification suite, at most ONE complementary read-only independent review (plus at most one targeted fix pass), clean commit, complete source archive including `research/rnext04_laguerre_admission_20261003/cases.json`, fresh compile and consumer execution inside the extracted git-less restored tree, authorized normal `git push`, remote SHA + blob readback, and external `PUBLISHED_CLOSEOUT.json`.
- Stop after this finite unit completes; retain `HOLD` unless all frozen MOL/source-pin/coverage gates and original `G0` are actually satisfied with explicit owner approval.
