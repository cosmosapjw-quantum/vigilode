# PREREGISTRATION — Node RL-N11 (Mass Promotion Gate Confirmatory Run)

- **Node:** `RL-N11` (order index 8 of 18, `VIGILODE-REFEREE-EXEC-20261207`)
- **Owner Authority:** `OD-R3 ("사전 등록")`, `Q4–Q6` verbatim approval (`2026-12-07T18:19:43+09:00`).
- **Frozen Pre-registration Source:**
  - Freeze commit: `19cdeea323d48cd607d62128404ee9d1a8ab10ac` (`RL-N18`)
  - Frozen spec: `research/referee_exec_20261207/prereg/MASS_FAST_PROMOTION_GATE_PREREGISTRATION.md`
  - Machine-readable twin: `research/referee_exec_20261207/prereg/MASS_FAST_PROMOTION_GATE.json` (`status = "FROZEN"`, 0 TBD)
- **Governance (unchanged):**
  `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts

| Source | Prior Verdict | Relevance to RL-N11 |
|---|---|---|
| `research/LEDGER.jsonl` `L-0007`, `L-0010`, `L-0025` | `Hold` (`0` `Admissible` entries in `timing_authority_registry()`) | Under frozen Q5, `G-MF-4` MUST return `INCONCLUSIVE` (never `PASS`) while recording diagnostic wall speedup and WorkModel V2 Ir. |
| `research/LEDGER.jsonl` `L-0313` & `default_path_golden.rs` | `PASS` | Defines `G-MF-6` golden oracle (exact 9 declared mass keys listed by frozen `list_declared_mass_golden_keys.py`). |
| `research/referee_loop_20261207/data/e_mass_interleaved_owner_host.tsv` | Calibration only (`T`) | Excluded from confirmatory verdict per `HOLDOUT_HYGIENE.md` rule 4. |
| `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs` | `PORTED` (`RL-C2`) | Notes `in_place = n <= RODAS5P_FAST_SMALL_LU_MAX (64)`; orders `> 64` use faer `LuFactorization::new`, tested strictly and honestly under `G-MF-5` (`Q6`). |

## 2. Execution Protocol & Holdout Hygiene (`G-MF-10`)

1. Run committed `generate_confirmatory_corpus.py` and `generate_references.py` (untouched SHA-256 verified) to materialize `research/referee_exec_20261207/prereg/confirmatory/{corpus,references}.json`.
   - Note: `MASS_FAST_PROMOTION_GATE.json` / `.md` specifies `atol = max(1e-12, 1e-2 * rtol)`; the confirmatory runner applies that frozen spec verbatim (disclosing that `corpus.json` metadata field `atol_factor` carries `1e-3` from the frozen script, which is NOT edited to preserve SHA-256).
2. Run standalone binary `rl_n11_mass_gate` writing `research/referee_exec_20261207/prereg/confirmatory/CONFIRMATORY_RUNS.jsonl` covering all 48 pre-fold cells (`CM1..CM6` × `1e-4..1e-9`), 6 `CM6I` impasse cells, prewarmed hot-loop allocations across admissible orders (`CM1..CM6` including `n=256`), `G-MF-6` shadow golden oracle (without editing pinned `crates/vigilode/src/solve.rs`), `G-MF-7` refusal parity, `G-MF-9` two isolated test-only mutations, `REF-DISPUTE`, and `timing_authority_meta`.
3. Immediately invoke committed `verdict_mass_gate.py` BEFORE inspecting `CONFIRMATORY_RUNS.jsonl`, emitting `research/referee_exec_20261207/prereg/VERDICT.json`.
4. Confirm `crates/vigilode/src/solve.rs` is byte-identical (`C-05`), `production_default_changed = false`, `60/60` pins, `3/3` Epoch-v2 contracts.
