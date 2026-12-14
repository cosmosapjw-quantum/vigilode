# Research Contract — `VIGILODE-AUTOSIM-EVOLUTION-v1.0`

- **Campaign ID**: `VIGILODE-AUTOSIM-EVOLUTION-v1.0`
- **Date**: `2026-12-14` (Asia/Seoul)
- **Repository**: `cosmosapjw-quantum/vigilode`
- **Authoritative Baseline**:
  - Branch: `research/vigilode-continuation-exec-20261214`
  - Commit: `7f5ba96497eb9dc27a6551a2329e066c8f669d9b`
  - Root tree: `f98a045b29317cfd4371ab3926ee73c2425f24cd`
  - Crates tree: `cef5ae9fac44b10b5835c0b3e8a5319049d4a29d`
  - External receipt: `/home/cosmosapjw/vigilode-preserved/20261214-continuation-exec/PUBLISHED_CLOSEOUT.json` (`SHA-256: 76a95d73fd7b84832380f490fb958f1354e978e9c52a75ef9dbbf2664a130d59`)
- **Side-Research Branch**: `research/vigilode-autosim-evolution-20261214`
- **Packet Directory**: `research/vigilode_release/20261214_autosim_evolution/`
- **External Preservation**: `/home/cosmosapjw/vigilode-preserved/20261214-autosim-evolution/`

## Governance & Non-Negotiable Boundaries
1. **Development-Only Side Research**: This campaign does NOT advance, modify, or overwrite the official `20261213/20261214` production DAG ledger (`P21` remains `HALT/MAJOR`).
2. **Release & Authority Locks**:
   - `official_release = "0.3.0-exp.2 HOLD"`
   - `oq6_locked = true` (`0` `*holdout*` or `*confirmatory*` files read, created, or included in the sparse worktree)
   - `original_G0_achieved = false`
   - `production_default_changed = false`
   - `no_wave07 = true`
   - `timing_authority = "diagnostic_only"`
3. **Immutable Code & Evidence Pins**:
   - `120/120` Epoch v3 pinned files verified untouched (`pins.py`).
   - `crates/vigilode/src/solve.rs` has `0` diff.
   - All 6 frozen `r=1` MOL files have `0` diff.
   - Shared SakanaAI/AutoSim (`~/.local/opt/cosmo-autosim/0.1.2`), `$HOME/ctxc`, and REC W17 DBs remain read-only and completely unmodified (`BLOCKED_SHARED_REC_ONLY_SCOPE` for `ctxc-web-autosim`).
   - Concurrent worktree `/home/cosmosapjw/worktrees/vigilode-adv-bench-20261215` and scheduled benchmark timer remain completely untouched.
4. **Allowed Scope**:
   - Strictly opt-in Rust module `crates/vigilode/src/autosim_evolution.rs` (exported via `pub mod autosim_evolution;` in `crates/vigilode/src/lib.rs`), integration tests `crates/vigilode/tests/autosim_evolution_contracts.rs`, and un-instrumented / allocation-audit example binaries `autosim_evolution_bench.rs` and `autosim_evolution_alloc.rs`.
   - `rust-toolchain.toml` updated from `"1.94.1"` to `"stable"` (`rustc 1.100.1 (20ddd0171 2026-11-25)`) in accordance with `AGENTS.md` local toolchain defaults (not one of the 120 Epoch v3 pinned files; recorded in `INPUTS.sha256`).
   - Project-local Python harness `tools/autosim_vigilode/` with 11 CLI subcommands, 15 typed mutation/crossover operators, SQLite WAL provenance, and project-local double-`bwrap` SakanaAI/AutoSim `0.1.2` adapter.
   - Research packet deliverables under `research/vigilode_release/20261214_autosim_evolution/` (32 files).

## Epistemic Discipline
Every claim distinguishes:
- `PROVED_EXACT_CERTIFICATE` (exact `fractions.Fraction` / Sturm / Routh-Hurwitz proofs),
- `IMPLEMENTATION_VERIFIED` (compiled Rust tests, bitwise parity, `CountingAlloc` zero-alloc proofs),
- `DIAGNOSTIC_TIMING_ONLY` (un-instrumented Williams 12-block CPU 8 + CPU 9 timings on shared workstation),
- `QUARANTINED_DISCOVERY` (new integration methods `F02`/`F03`/`F04`, never inheriting production approval).
