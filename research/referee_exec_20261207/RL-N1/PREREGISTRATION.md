# PREREGISTRATION — Node RL-N1 (Follow-up Arms Re-measurement on R2 Runner)

- **Node:** `RL-N1` (order index 5 of 18, `VIGILODE-REFEREE-EXEC-20261207`)
- **Depends on:** `RL-N12` (`30d997982`, `benchmarks/adversarial_r2/`, Gate 1 & Gate 2 cleared)
- **Owner Authority:** `Q8` proposal approved verbatim (`2026-12-07T18:19:43+09:00`).
- **Governance (unchanged):**
  `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts

| Source | Prior Verdict | Relevance to RL-N1 |
|---|---|---|
| `research/referee_loop_20261207/AUDIT.json` `RL-A2..A8` | `T` (tested) | Prior follow-up measurements (`E1–E3`, `C1/C2`, `C3`, `D7`) ran on a noisy host (`load 6–13`, SMT sibling busy) and outside the unified R2 runner. |
| `research/referee_loop_20261207/data/e_mass_interleaved_owner_host.tsv` | Calibration (`T`) | Prior interleaved same-process ratios on `E1–E3` (`6.1x–9.1x`), excluded from `RL-N11` confirmatory gate. |
| `research/vigilode_release/20261207_adversarial_r2/MODEL_COST_TABLE.json` | `RL-N12` (`T`) | 34/34 cases flagged under provisional `1.25x` `Q7(c)` analogy bound; `C1` hoist `12.42x`, `C2` hoist `8.74x` isolated RHS speedup. |

## 2. Measurement Cells, Arms & Protocol

Executed via `benchmarks/adversarial_r2/orchestrator/run_block_rotated.py` (`2` passes × `2 warmup + 7 retained repeats`, cyclic block rotation, `1T` `taskset -c 2`, recording `/proc/loadavg`, `cpu2` busy-%, and `cpu14` SMT sibling busy-% per block):

1. `C1_imex6_noncommuting_band_n256` @ `rtol=1e-6`: `vigilode_rodas5p_banded` (hoisted), `vigilode_rodas5p_banded_unhoisted`, `cvode_bdf_band`, `rodas_band`
2. `C2_imex6_noncommuting_band_n1024` @ `rtol=1e-6`: `vigilode_rodas5p_banded` (hoisted), `vigilode_rodas5p_banded_unhoisted`, `cvode_bdf_band`, `rodas_band`
3. `C3_periodic_burgers_react_n256` @ `rtol=1e-6`: `vigilode_reg_sparse_dense`, `vigilode_rodas5p_dense`, `cvode_bdf_klu`
4. `D7_adr_2d_mf_n4096` @ `rtol ∈ {1e-4, 1e-6}`: `vigilode_reg_mf_column_tested_fast`, `vigilode_rodas5p_mf`, `cvode_bdf_spgmr`, `julia_fbdf_gmres`
5. `E1_robertson_dae`, `E2_akzo_nobel_dae`, `E3_transistor_amplifier_dae` @ `rtol ∈ {1e-4, 1e-6, 1e-8}`: `vigilode_reg_mass_fast`, `vigilode_rodas5p_mass`, `radau5_mass`, `rodas_mass`

## 3. Thresholds & Reporting Rule (`Q8`)

- **Quiet-host / quotability thresholds (`UNGROUNDED` / provisional per `PLAN.json` & `Q8`):**
  - Revision-1 rule: `load < 0.5`, SMT sibling idle, frozen arms within `5%` of frozen record.
  - Q8 rule: block is marked `quotable_q8 = true` when the rerun frozen arm median falls inside the frozen `RAW_RUNS.jsonl` 7-repeat `[min, max]` range.
- **Verdict policy:** Because `Q8` thresholds are class `UNGROUNDED`, `RL-N1` reports `verdict = "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD"` (never `PASS`), states host state and quotability per block, and keeps `timing_authority = "diagnostic_only"`.
- **Kill criterion:** none.
