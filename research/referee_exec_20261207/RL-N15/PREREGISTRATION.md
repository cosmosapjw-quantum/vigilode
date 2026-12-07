# RL-N15 Preregistration — Stage-Parallel Peer Method (`PPSW1-6b`) on Six Threads

- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Node**: `RL-N15` (`order_index: 18` in `PLAN.json["order"]`)
- **Governance**: `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts
- **`docs/vigilode_vr3e_peer_modal_mutations_20261129/REPORT_KO.md` (`VR3-E`, negative overall payoff)**:
  - Evaluated `PPSW1-6b`, `6c`, `R110`, `M1`, `M2`, `SC1` on small `N = 16..128` fixed-step problems (`vr3e_peer_common_w.rs`) using an actual P1 matrix-free forward starter over `[0, 2h]` (avoiding the `5n x 5n` dense Newton starter of `ppsw1::start`).
  - Recorded `T1/T3` same-input diagnostic median speedup `1.296x / 1.354x` across `N = 16..128`, negative matched-error payoff vs adaptive P1 RODAS5P (`0.26x–0.33x` median speedup), and preserved the raw-vs-anchored residual normalization blocker.
- **Why `RL-N15` tests `n = 4096` (`D7`) on 6 threads via `ppsw1::linear_backend::LinearBackend::MatrixFree`**:
  - `crates/rodas5p-integrators/src/ppsw1.rs` (pinned, untouched) and `ppsw1_linear_backend.rs` already implement `LinearBackend::MatrixFree(MatrixFreeConfig::independent(gmres_cfg))` with exact true-residual verification and `ParallelExecution::rayon(threads)` dispatching all 6 independent GMRES stage solves and 6 stage RHS evaluations across 6 Rayon workers with only 2 synchronization barriers per step.
  - Existing facade `PeerOde::solve` (`crates/vigilode/src/selection/peer.rs`) only calls the dense `5n x 5n` starter (`ppsw1::start`) and `LinearBackend::Dense`, so large matrix-free problems (`n = 4096`) cannot run on it.
  - Adding an opt-in `PeerOde::solve_matrix_free` method (using a matrix-free power-iteration `h0` rule, a matrix-free RODAS5P starter over `[t0, t0 + 2*h0]` on the 6 exact PPSW1 nodes, and `ppsw1::Session::with_linear_backend(LinearBackend::MatrixFree(...))`) enables direct `1T` vs `6T` stage-parallel evaluation on `D7_adr_2d_mf_n4096` (`n = 4096`) without touching `PeerOde::solve` or any pinned file.

## 2. Scope & Invariants
- **Modified unpinned file**: `crates/vigilode/src/selection/peer.rs` (and re-export of `PeerMatrixFreeOptions` in `crates/vigilode/src/selection/mod.rs` if needed).
- **Zero pinned edits**: `crates/rodas5p-integrators/src/ppsw1.rs`, `crates/vigilode/src/solve.rs`, and `PeerOde::solve` remain completely untouched (`I1`).
- **State & counter parity**: `threads = 6` vs `threads = 1` on `PeerOde::solve_matrix_free` must agree within `rel_l2 <= 1e-11` with identical step counts and `WorkCounters`.

## 3. Evaluation Corpus, Arms & Decision Rule (`PLAN.json` Revision 2)
- **Case**: `D7_adr_2d_mf_n4096` (`n = 4096`, `rtol = 1e-6`, `atol = 1e-9`, pinned on 6 physical cores `taskset -c 0-5`, two passes, minimum ratio, `/proc/loadavg` stated).
- **Arms**:
  - `peer_mf_1t`: `PeerOde::solve_matrix_free(..., threads = 1)`
  - `peer_mf_6t`: `PeerOde::solve_matrix_free(..., threads = 6)`
  - Diagnostic context arm: same-process `rodas5p_mf_1t` (`Rodas5p::solve` on the same JVP problem) to preserve `VR3-E` whole-solver context honestly.
- **Decision rule (`ANALOGY`, `L-0331` moved to stage parallelism, `Q9`)**:
  - **Kill**: `peer_mf_6t` vs `peer_mf_1t` matched-error wall-clock speedup `< 1.5x` -> `KILLED_NEGATIVE` (`N`).
  - **If `>= 1.5x`**: report `NUMBERS_REPORTED_PROVISIONAL_THRESHOLD` (`Q9` `ANALOGY` threshold, `timing_authority = "diagnostic_only"`), clearly distinguishing `6T/1T` stage-parallel scaling from `Peer` vs `RODAS5P` absolute wall-clock comparison.
