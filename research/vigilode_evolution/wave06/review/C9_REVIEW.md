# Wave06 Independent Adversarial Audit & Single Surgical Fix Pass (`C9`)

- **Auditor**: Independent read-only offline `research` subagent (`b44f0fe4-1cad-428b-b5f1-437262d7fec8`)
- **Audited `EXEC_SHA`**: `2e50e6bfd5f23bf1da3129ba945df7bb1cd406a2` (preserved unchanged in git history)
- **Initial Verdict**: `FIX_REQUIRED` (`0 BLOCKER`, `3 MAJOR`, `6 MINOR`, `7 NOTE`)
- **Post-Fix Verdict**: `APPROVED_AFTER_SINGLE_SURGICAL_FIX_PASS` (`1` surgical fix pass, `6/6` bit-exact `EXEC_SHA` parity verified)

## 1. Surgical Fixes Applied (3 `MAJOR`, 6 `MINOR`)

1. **`MAJOR-1` (`evo_wave06.rs`)**: Removed stale workspace-level `prepared_shift_bits` cache on `ComposedResidualQuinticWorkspace` and delegated unconditionally to `linear.prepare_shifted(t, shift, counters)?` (matching `evo_wave01.rs:289`; all `ImexStiffLinear` backends cache internally). Added regression test `w6_c2_backend_swap_without_reset_prepares_cleanly_contract` in `evo_wave06_contracts.rs`.
2. **`MAJOR-2` (`rdi_evo_wave06_support/mod.rs`, `coding/C1_CONTRACT.json`)**: Replaced all divergent 64-hex `recipe_id` suffixes with exact canonical SHA-256 IDs from `PROPOSALS.json` / `wave05/PROPOSALS.json`, and unified shared family `contract_metadata.equations` (`arm_implementation_metadata.arm_equations` holds arm-specific details). Preserved frozen `R8_SELECTION_DECISION.json` so all 18 `R10_THEORY_FREEZE.json` hashes stay intact, disclosing the `R8:14` parent typo in `TRACEABILITY.json`.
3. **`MAJOR-3` (`evo_wave06_contracts.rs`)**: Fixed swapped `(atol=1e-10, rtol=1e-6)` argument order on `ResidualLiftWorkspace::step_into` and added `assert_eq!(err_ref.to_bits(), err_w6.to_bits())`.
4. **`MINOR-1` (`evo_wave06_contracts.rs:514`)**: Removed `/FC06` from Rust test comment (zero holdout case names anywhere in Rust files).
5. **`MINOR-2` (`run_wave06_c8b_fresh_and_external.py`, `C8B_FRESH_HOLDOUT_CONFIRMATION.json`)**: Corrected `G0-2` Midpoint-Bubble Obstruction description to symmetric quartic bubble derivative `b_4'(1/2) = 0` (while `B_5(1/2) = 0, B_5'(1/2) = 2`).
6. **`MINOR-3` (`evo_wave06.rs`)**: Hardened `VIG-A04` NaN checks (`err_end.is_finite() && eta_mid.is_finite()`, `rep.residual_norm.is_finite()`), corrected docstrings `"half-width"` -> `"full interval width"`, and removed write-only `prepared` field on `W6-C3`.
7. **`MINOR-4` (`C8_EXTERNAL_COMPARISON.json`)**: Populated actual solver `disposition`, `dense_error`, and `warm_wall_seconds` directly from `archive/MEASUREMENTS.jsonl.gz` (explicitly showing `fortran_irkc (H08) -> unsupported` and `diffrax_kencarp4_jit (H07) -> timeout`).
8. **`MINOR-5` (`C8A_TRAIN_CAMPAIGN_SUMMARY.json`, `C8B_FRESH_HOLDOUT_CONFIRMATION.json`, `run_wave06_c8b_fresh_and_external.py`)**: Tagged per-row `"timing_authority": "diagnostic_only"` on sweep/transfer/unmatched rows and aligned `G0-6` observed dict.
9. **`MINOR-6` (`C2_EQUATION_TO_CODE_MAP.json`)**: Aligned `W6-C3` operator form to `(I - h gamma J_0)` matching `BorrowedShiftedJvp`.
10. **`NOTE-7` cleanup**: Removed untracked `.mypy_cache` and `__pycache__` directories.

## 2. Post-Fix Verification & Bit-Exact `EXEC_SHA` Parity
- `evo_wave06_contracts`: **7 passed; 0 failed** (including `w6_c2_backend_swap_without_reset_prepares_cleanly_contract` & bit-exact WRMS parity).
- `evo_wave06_alloc_contracts -- --test-threads=1`: **3 passed; 0 failed** (`(0, 0)` across all composed candidates and live GMRES rejections).
- **`EXEC_SHA` vs post-C9 binary parity (6/6 exact)**:
  - `PR2` (`w6-rl02-dd12`), `FC02` (`w6-ss03-cc02`), `FC03` (`w6-ss03-cc02`), `FC04` (`w6-rl02-dd12-band`), `FC05` (`w6-dd12-gc06`), `FC06` (`w6-dd12-gc06`): ALL `err_exact = True` (`diff = 0.00e+00`) and `work_exact = True`!
- Binary provenance preserved transparently:
  - `EXEC_SHA` (`2e50e6bfd5f23bf1da3129ba945df7bb1cd406a2`): `rdi_evo_wave06 = a626560c...`, `rdi_evo_wave06_alloc = 9e2fb1c1...`
  - Post-C9 (`Commit 2`): `rdi_evo_wave06 = 3a3d7a92...`, `rdi_evo_wave06_alloc = 0c8309d3...`
