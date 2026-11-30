# Reproduce the bounded N01 evidence

Run from the VigilODE repository root at the published N01 commit. The source base was `6e4d94d1d5d004fb4707bcf715997e7305cf3a3b`; production solver source is unchanged. The complete frozen plan and original FRG attachment remain under `docs/ssot/vigilode-v0.3-frg-20261130/`.

## Exact fixtures

Observed environment: Python3.12.14, SymPy1.14.0. Generate a separate result rather than replacing the canonical evidence file, because that file is included by the Rust characterization target.

```bash
python research/vigilode_v03/N01/exact_bridge_checks.py \
  --snapshot fixtures/rodas5p_coefficients_snapshot.json \
  --output /tmp/vigilode-n01-exact-reproduction.json
```

Expected bounded result: 70 assertions, seven exact families BR01,BR02,BR04–BR08. BR03 is the native Rust characterization; the exact script supplies its independent affine oracle. Runtime duration is noncanonical and can vary. Compare mathematical values/checks and input coefficient hash, not wall time bytes.

## Native characterization

Observed compiler/toolchain: Rust1.94.1/Cargo1.94.1. The offline vendor used by the recorded run is specified in `RUNTIME_VALIDATION.json`. Substitute a verified available vendor path and an available Cargo target directory on the replay machine.

```bash
python3 research/vigilode_v03/N01/run_focused_validation.py \
  --attempt-id attempt03_reproduction \
  --vendor-dir /absolute/path/to/verified/offline/vendor \
  --target-dir /absolute/path/to/cargo-target
```

The runner creates a new evidence directory and refuses to reuse an existing attempt ID. It also updates the top-level latest runtime record, so use a disposable checkout if preserving the published worktree byte identity is required. Five frozen/offline commands run with the measurement profile and two Cargo jobs, each with a 600-second limit. They select three new and four existing test functions. They do not start convergence sweeps, performance benchmarks or a full regression suite.

The exact equivalent new-test command is:

```bash
bash tools/cargo-offline.sh --vendor-dir /absolute/path/to/verified/offline/vendor \
  test --frozen -p vigilode --profile measurement -j 2 \
  --test frg_representation_bridge -- --nocapture
```

## Record integrity and plan state

```bash
python3 tools/validate_vigilode_v03_plan.py --require-repo
```

This checks the frozen graph, original attachment identities, generated planning views and the installed execution overlay. Its PASS is a structural result; it reads scientific dispositions from node closeouts and does not independently establish solver correctness.

`ARTIFACT_MANIFEST.json` lists hashes relative to the repository root. Its own bytes are covered by Git, not by a recursive self-hash. `PLAN_MANIFEST.json` independently covers the frozen plan and current routing/checker files. A later source change must update its declared scope and identities before reusing these results.

## Scope and recovery

The original failed compile is preserved under `evidence/attempt01_compile/`. The successful run is `evidence/attempt02_api_repair/`. Existing source warnings are retained in stderr; they are not silently relabelled as new test failures. Native dense derivatives, rigorous floating enclosures, general raw-U mass support, convergence and performance remain outside this run.

Rollback is the ordinary revert of the N01 research-branch commit(s), restoring the prior SSOT pointer to N01. There is no production-data migration. Preserve the evidence archive and keep RC2 tag/assets and default main at their original identities.
