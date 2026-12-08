# Pre-registration — `AF-3` (Quiet-Host Re-measurement of `RL-N13`, `RL-N15`, and `RL-N1`)

- **Unit**: `VIGILODE-REFEREE-EXEC-FIX-20261208`
- **Audit Item**: `AF-3` (from `research/referee_exec_audit_20261208/FIX_PLAN.json`)
- **Base Commit**: `af020d3eff7fa82bec8a1bbcf1e7403a71171d83` (`AF-5` head `cc877bee1f31bb411f85e26765220031930382a4`)
- **Governance**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.
- **Operative Owner Default (`OQ-5`)**: Measure **only** when the Revision-1 quiet precondition holds; skip and record any block that fails the precondition; **never** stop, pause, or re-nice other processes; if no quiet window occurs during the session, record attempts and leave `AF-3` open (`O`).

## 1. Lineage & Prior Inadmissible Load Conditions
- `RL-N13` (`research/referee_exec_20261207/RL-N13/`): ran at `loadavg 16.86 / 33.14` -> `D1 12^3 = 1.790x`, `D7 n=4096 = 1.229x` over fast 1T.
- `RL-N15` (`research/referee_exec_20261207/RL-N15/`): ran at `loadavg 31.17 / 50.51` -> raw `6T/1T = 12.76x`; Peer 6T (`3.79 s`, `40,296` JVPs, `rel_l2 = 2.24e-10`) vs RODAS5P 1T (`2.25 s`, `7,056` JVPs, `rel_l2 = 5.87e-8`) at same `rtol = 1e-6` without matched-error WPD comparison.
- `RL-N1` (`research/referee_exec_20261207/RL-N1/`): ran at `loadavg 17.15–27.73` -> `0/14` blocks quotable under `Q8`.

## 2. Host Topology & Strict Revision-1 Quiet Precondition (Per Block)
- Host CPU: AMD Ryzen 9 5900X (`12` physical cores / `24` logical CPUs; physical core `c in 0..11` maps to SMT sibling pair `(c, c + 12)`).
  - `1T` pinned to `taskset -c 2` (`RAYON_NUM_THREADS=1`): SMT sibling is **CPU `14`**.
  - `6T` pinned to `taskset -c 0-5` (`RAYON_NUM_THREADS=6`): SMT siblings are **CPUs `12, 13, 14, 15, 16, 17`**.
- **Precondition checked at BOTH block start AND block end**:
  1. `1-minute load < 0.5` read from `/proc/loadavg`.
  2. Per-CPU busy percentage measured over a `1.0 s` `/proc/stat` window on all SMT siblings of the block's pinned CPUs (`CPU 14` for `1T`; `CPUs 12..17` for `6T`/mixed) is `< 5.0%` (and pre-start pinned CPUs are also `< 5.0%` busy).
  3. `/proc/loadavg` and all 24 logical CPUs' busy `%` are recorded with every block or skipped attempt.
  4. A block failing start check is **SKIPPED** (`SKIPPED_PRECONDITION_FAILED`), never run; a block failing end check is **INVALIDATED** (`INVALIDATED_END_PRECONDITION_FAILED`), never quoted.

## 3. Measurement Protocol & Rules (Diagnostic Only)
- Frozen measurement contract: `2` warmups, `7` retained repeats, cyclic arm rotation across `2` passes; `1T` pinned to `taskset -c 2`, `6T` pinned to `taskset -c 0-5`.
- **`RL-N13` (`rl_n13_eval_r2`)**: `D1 12^3` and `D7 n=4096`, `ParallelKernelScope 6T` against `fast 1T` and `strict 1T`; state parity `<= 1e-11`; rule `>= 1.5x` over `fast 1T` on every qualifying run (`L-0331`, `REPO_PRECEDENT`).
  - Correction rule: if both cells reach `>= 1.5x` with parity `<= 1e-11` on a quiet host, append `"kill measurement inadmissible; quiet re-measurement meets L-0331 (diagnostic)"`; else append `"kill confirmed on a quiet host"` with the numbers.
- **`RL-N15` (`rl_n15_eval_r2`)**:
  - `Peer 1T` vs `Peer 6T` on `D7 n=4096` (bit-identical states => equal error by construction);
  - `Peer 6T` vs `RODAS5P 1T` work-precision curves across `rtol in {1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 1e-8}`, interpolating `log(wall)` vs `log(error)` and reporting wall ratios **only** over errors reached by both methods.
  - Rule `>= 1.5x` at equal error (`Q9 ANALOGY`, provisional: numbers only). Replace `"kill not triggered"` with quiet `6T/1T` ratio and matched-error comparison.
- **`RL-N1` (`run_block_rotated.py` wrapped under strict quiet precondition)**: the 14 cells (`C1`, `C2`, `C3`, `D7 x2`, `E1 x3`, `E2 x3`, `E3 x3`), quotability by `Q8` (`UNGROUNDED`, provisional: numbers only — rerun frozen arm median inside frozen 7-repeat `[min, max]`).

## 4. Stop Rule
- No quiet window within the session: record timestamped precondition attempts (with `/proc/loadavg` and all 24 CPUs' busy `%`) in `AF-3/QUIET_PRECONDITION_ATTEMPTS.json`, leave `AF-3` open (`O`), and do **not** measure under load.
