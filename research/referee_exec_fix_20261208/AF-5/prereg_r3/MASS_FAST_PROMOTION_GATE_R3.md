# PREREG-AF5-MASS-FAST-DEFAULT-R3-20261208 (FROZEN — Attempt 3)

- **Status**: `FROZEN` (committed and pushed prior to creating `confirmatory/` or generating any confirmatory instance or reference)
- **Unit**: `VIGILODE-REFEREE-EXEC-FIX-20261208`
- **Owner Authorization**: `research/referee_exec_fix_20261208/OWNER_DECISIONS_20261208_OQ7.json` (`OQ-7(a)` `Par::Seq` fix + Attempt 3 pre-registration & execution approved; default mass route promotion deferred until after adversarial benchmarking, decided 2026-12-08T12:30:04+09:00)
- **Governance (unchanged)**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.
- **Supersedes**:
  - `RL-N18` Attempt 1 (`FAIL` on `G-MF-5` at `CM4b` `n = 256`; `INCONCLUSIVE` on `G-MF-4` under `Q5`)
  - `AF-5` Attempt 2 (`PREREG-AF5-MASS-FAST-DEFAULT-R2-20261208`: `10/11` PASS; `FAIL` on `G-MF-5` at `CM4R2c` `n = 192` with `1` req / `40` B caused by `diffsol`/`faer/rayon` `spindle::with_lock` above `n * (n - 64) > 128 * 128`, resolved by `OQ-7(a)` explicit `Par::Seq` in `FaerInPlaceLu`).

## 1. Candidate Change Evaluated

For any constant-mass problem admitted by the fast mass route (explicit or finite-difference Jacobian, no events, no shift-`h/2` interior control), compare `VigilODE::solve_mass_fast` (`MassDenseLuClient` with preallocated `FaerInPlaceLu` using explicit `Par::Seq` above `n = 64`) against the unchanged baseline `Rodas5p::solve`. Per `OQ-7`, default mass route promotion (`crates/vigilode/src/solve.rs` Epoch cutover) is deferred until after adversarial benchmarking; a `PASS` changes no production default.

## 2. Disjoint Fresh Confirmatory Corpus (8 Pre-Fold × 6 Tolerances = 48 Cells + 6 Impasse Cells)

Strictly disjoint from `RL-N18` Attempt 1 (`CM1..CM6`, seeds `2026120702/03`), `AF-5` Attempt 2 (`CM1R2..CM6R2`, seeds `2026120802/03`), calibration cases `E1..E3`, and `AF-5a` synthetic exclusions (`0xAF50202612080001`, `n in {65, 128, 256}`):

| Instance | Kind | `n` | Mass / LU Regime | `t_span` | Reference Method |
|---|---|---:|---|---|---|
| `CM1R3_pendulum_idx1` | `cm1_pendulum_idx1` | 5 | `<= 64` diag singular | `[0, 1.85]` | Dual external (`DOP853`, `Radau`) |
| `CM2R3_linear_semiexplicit_s3` | `cm2_linear_dae` | 36 | `<= 64` diag singular | `[0, 1.2]` | Closed-form `expm` vs `Radau` |
| `CM3R3_left_transformed_s3` | `cm3_linear_dae_transformed` | 36 | `<= 64` dense singular | `[0, 1.2]` | Left-invariance `T2.1` (`CM2R3`) |
| `CM4R3a_rd_dirichlet_alg_n52` | `cm4_rd_dirichlet_alg` | 52 | `<= 64` diag singular | `[0, 0.40]` | Dual external (`Radau`, `BDF`) |
| `CM4R3b_rd_dirichlet_alg_n112` | `cm4_rd_dirichlet_alg` | 112 | `64 < n < 165` `FaerInPlaceLu` diag | `[0, 0.40]` | Dual external (`Radau`, `BDF`) |
| `CM4R3c_rd_dirichlet_alg_n224` | `cm4_rd_dirichlet_alg` | 224 | **`>= 165` (`n*(n-64)=35840>16384`) diag** | `[0, 0.40]` | Dual external (`Radau`, `BDF`) |
| `CM5R3_p1fem_heat_multimode_n175` | `cm5_p1fem_heat` | 175 | **`>= 165` (`n*(n-64)=19425>16384`) dense** | `[0, 0.40]` | Closed-form generalized eigen vs `Radau` |
| `CM6R3_vdp_reduced_prefold` | `cm6_vdp_reduced` | 2 | `<= 64` diag singular | `[0, 1.10]` | Dual external (`DOP853`, `Radau`) |
| `CM6R3I_vdp_reduced_impasse` | `cm6_vdp_reduced` | 2 | Impasse (`t_fold = 1.4068`) | `[0, 2.20]` | Impasse failure expected (`G-MF-8`) |

- Tolerance ladder: `[1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]`, `atol = max(1e-12, 1e-2 * rtol)`.
- Reference dispute rule (`REF-DISPUTE`): every non-impasse reference must satisfy `dispute <= 1e-9` and `dispute <= 0.01 * min_rtol = 1e-11`.

## 3. Gate Items (`G-MF-1` .. `G-MF-10`)

- **`G-MF-1`..`G-MF-3`**: 48/48 status parity, `max_err_ratio <= 1.25` (1e-15 floor), `max_attempts_ratio <= 1.20`.
- **`G-MF-4`**: `fast_work_ir / seq_work_ir <= 1.05` on every cell (diagnostic wall speedup recorded alongside under `timing_authority = diagnostic_only`; companion quiet-host paired timing protocol in `QUIET_PAIRED_TIMING_PROTOCOL_R3.json`).
- **`G-MF-5`**: `0` requests and `0` bytes across all 8 pre-fold instances, explicitly covering `n = 112`, `n = 175` (dense consistent mass, `>= 165`), and `n = 224` (diagonal singular mass, `>= 165`).
- **`G-MF-6`..`G-MF-10`**: 9/9 declared mass golden keys, 3/3 refusal parity bit-identical, 6/6 impasse failures, both mutations break `>= 1` cell, and frozen script SHA-256 verification before verdict computation.

## 4. Frozen Script SHA-256 Manifest

- `generate_confirmatory_corpus_r3.py`: `94914579c9d99268813b636a0a3cb7db0312444c8a8b099b4137be120520021f`
- `generate_references_r3.py`: `a4abde8af01a188fd36372683b275bc0344cf86756d842a5114005c26791e863`
- `verdict_mass_gate_r3.py`: `0b4185f19a308ace455b9980a9b45f6cf605ac7220f7f9ce3bab50a05aecc437`
- `list_declared_mass_golden_keys_r3.py`: `46a2e35c7e21e01e76a029a87937f797c5a7decb7b707e5bc4c3612de523c45a`
- `run_af5_quiet_paired_timing_r3.py`: `ad085fb6fcb57596ae0a5478ded7f8b09390deaf822899f06a65dcdffc7171f3`
