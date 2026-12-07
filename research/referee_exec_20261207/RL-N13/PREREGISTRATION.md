# RL-N13 Preregistration — Width Inside a Stage: Threaded Krylov Kernels and Operator

- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Node**: `RL-N13` (`order_index: 17` in `PLAN.json["order"]`)
- **Governance**: `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts
- **`research/LEDGER.jsonl` `L-0331` (`FAIL`, commit `a7d1e824ed69d896334266132e5b04c16a8e6a0a`, 2026-11-23)**:
  - Thread-parallel finite-difference Jacobian assembly (`crates/rodas5p-integrators/src/stage_clients/assembly.rs`): achieved `1.82x`, `3.13x`, `4.16x` with 2, 4, 6 workers on the dense `n = 400` problem, `0.975x` and `0.983x` on the narrow-band problem with 5 colours, and `1.20x–1.62x` on the wide-band problem with 49 colours.
  - **Pre-declared strict rule (`REPO_PRECEDENT`)**: EVERY qualifying problem must achieve `>= 1.5x` speedup; under that rule `L-0331` closed as `FAIL`.
- **Motivation & Cost Model for `RL-N13`**:
  - Inside `rodas5p-krylov`, the strict-order `two_pass_mgs_into` runs 2 sequential column-by-column MGS passes (`2 * k` passes over length-`n` vectors), and `FastKernelScope` (`mgs_dgks_into`) runs 1–2 single-threaded MGS passes.
  - Adding a strictly opt-in, `#![forbid(unsafe_code)]`-clean, thread-local `ParallelKernelScope` (with zero `Cargo.toml`/`Cargo.lock` edits) enables parallel CGS-DGKS orthogonalization (only 2 parallel barriers per pass via disjoint row chunks + deterministic chunk-order reduction), parallel `column_norm`, and parallel `linear_combination_into` for `n >= min_dim` (`min_dim = 1024`), paired with a 6-thread parallel matrix-free operator (`RHS`/`JVP`) in `rl_n13_eval`.

## 2. Scope & Invariants
- **Modified unpinned crate**: `crates/rodas5p-krylov/src/{kernels,lib}.rs` (`#![forbid(unsafe_code)]`, zero edits to `Cargo.toml`/`Cargo.lock` or any pinned file).
- **Default-off bit-identity (`I1`)**: With `ParallelKernelScope` inactive (default), `two_pass_mgs_into`, `column_norm`, and `linear_combination_into` execute identically bit for bit.
- **State parity**: `6T` (`FastKernelScope` + `ParallelKernelScope` + parallel JVP/RHS) vs `1T` (`FastKernelScope` + serial JVP/RHS) must match final state within `rel_l2 <= 1e-11`.

## 3. Qualifying Corpus, Arms, and Pre-Declared Decision Rule (`PLAN.json` Revision 2)
- **Qualifying problems (`n >= 1024`)**:
  1. `D1_helmholtz_3d_pnd` (`12^3`, `n = 1728`, `rtol = 1e-6, atol = 1e-9`)
  2. `D7_adr_2d_mf_n4096` (`64^2`, `n = 4096`, `rtol = 1e-6, atol = 1e-9`)
- **Arms (pinned on 6 physical cores `taskset -c 0-5`, two passes, minimum ratio, host `loadavg` recorded)**:
  - `1T_fast`: serial operator + `FastKernelScope` (primary denominator isolating 6-thread parallel scaling; strict default `1T` also reported for context).
  - `6T_parallel`: 6-thread Rayon pool (`num_threads(6)`) + parallel operator + `FastKernelScope` + `ParallelKernelScope(threads=6, min_dim=1024)`.
- **Decision rule (`REPO_PRECEDENT`, `L-0331`)**:
  - **Acceptance**: `6T / 1T_fast` speedup `>= 1.5x` on **BOTH** `D1 12^3` and `D7`, with state parity `rel_l2 <= 1e-11`.
  - **Kill**: `6T / 1T_fast` speedup `< 1.5x` on **EITHER** `D1 12^3` or `D7` -> close immediately as `KILLED_NEGATIVE` (`N`) without lowering thresholds or post-hoc tuning.
