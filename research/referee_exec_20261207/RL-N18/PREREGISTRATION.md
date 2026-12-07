# PREREGISTRATION — RL-N18 (Freeze the pre-registration of the mass promotion gate)

- **Node ID**: `RL-N18`
- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Owner Decision**: `OD-R3 ("사전 등록")` + Owner Q4–Q6 approval `"(open question은 전부 proposal 승인)"`.
- **Governance**: `official_release = HOLD`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts

1. **`docs/HOLDOUT_HYGIENE.md` (rules 1, 2, 4)**:
   - Confirmatory corpus, generators, reference generators, and verdict script must be frozen and hashed BEFORE any fast-route run on confirmatory cases; calibration data (`E1–E3`, `mass_fast_client_contracts.rs`, `mass_fast_contracts.rs`) is excluded from the verdict; confirmatory rows are read first by the committed verdict script only.
2. **`docs/TIMING_DESIGN_CONTRACT.md` & `crates/rodas5p-fair-ab/src/timing_authority.rs` (`R2-REV-03`)**:
   - Compiled `timing_authority_registry()` currently has **0 `Admissible` entries** (`L-0007` Hold/FAIL, `L-0010` Hold/FAIL, `L-0025` Hold awaiting R4 independent domain review). Per approved Q5, `G-MF-4` evaluates the compiled registry and quiet-host status honestly and returns `INCONCLUSIVE` (preventing an overall `PASS`) alongside WorkModel V2 instruction counts and diagnostic paired wall-clock ratios.
3. **`research/LEDGER.jsonl` `L-0313`**: default-path golden oracle (`crates/vigilode/tests/default_path_golden.rs`).
4. **`research/vigilode_release/20261206_adversarial_bench/PROTOCOL_MANIFEST.json`**: campaign grid error metric, `lens_a_max_err_ratio = 1.25`, reference dispute rule (`abs_cap = 1e-9`, `target_ratio = 0.01`).
5. **`docs/vigilode_vr2a_current_w_projection_20261129/PREREGISTRATION.md`**: repository pre-registration precedent (`attempts ratio <= 1.2`).
6. **`crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs`**: `0` allocations in prewarmed hot loop (`G-MF-5`, Q6).

## 2. Restated Contract, Acceptance & Kill

- **Contract**:
  1. Freeze the promotion gate in the successor unit directory `research/referee_exec_20261207/prereg/` (leaving `research/referee_loop_20261207/prereg/*` untouched as `"DRAFT_NOT_FROZEN"`).
  2. Resolve every `TBD` with the owner's verbatim Q4–Q6 approval (`"(open question은 전부 proposal 승인)"`), commit `generate_confirmatory_corpus.py`, `generate_references.py`, and `verdict_mass_gate.py`, and record their SHA-256 digests in `MASS_FAST_PROMOTION_GATE_PREREGISTRATION.md` and `MASS_FAST_PROMOTION_GATE.json` with `"status": "FROZEN"` in one freeze commit.
  3. Zero fast-route runs on any confirmatory `CM1..CM6` case before the freeze commit; `research/referee_exec_20261207/prereg/confirmatory/` must NOT exist at the freeze commit.
- **Acceptance**: `C-01` — no `TBD` remaining, all script SHA-256 hashes present, `confirmatory/` absent at the freeze commit, pin checks `60/60` and `3/3` pass.
- **Kill**: `none`.

## 3. Threshold Provenance

- All numeric thresholds in `G-MF-1..G-MF-10` are `DESIGN_RULE` or `REPO_PRECEDENT` (no `UNGROUNDED` or `ANALOGY` items).
