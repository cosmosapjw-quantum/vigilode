# PREREGISTRATION — Node RL-N10 (Mass Hook for Banded and Sparse Stage Clients)

- **Node:** `RL-N10` (order index 7 of 18, `VIGILODE-REFEREE-EXEC-20261207`)
- **Governance (unchanged):**
  `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts

| Source | Prior Verdict | Relevance to RL-N10 |
|---|---|---|
| `research/referee_loop_20261207/LINEAGE.json` | `PORTED` (dense mass client only; gap `RL-N10`) | `MassDenseLuClient` (`RL-C2`) supports dense/diagonal mass via `StageMass::{Diagonal, Dense}`; MOL DAEs need banded and sparse CSC mass clients without `O(n^2)` dense storage. |
| `crates/rodas5p-integrators/tests/mass_fast_client_contracts.rs` | `PASS` (calibration) | Defines the `<= 1e-9` relative equivalent-ODE and exact-solution index-1 DAE contract (class `EXPLORATORY_DATA`). |
| `crates/vigilode/tests/mass_fast_contracts.rs` | `PASS` | Preserves default-off bit-identity (`I1`) and refusal of problem-level `mass_matrix` in the fast driver. |

## 2. Scope (Strictly Unpinned Files Only; `lib.rs` Untouched)

- `crates/rodas5p-integrators/src/stage_clients/mass_dense.rs`: add `StageMass::Banded { lower, upper, values }` and `StageMass::SparseCsc { col_ptr, row_idx, values }` + `O(nnz)` zero-alloc `MassStore::{product_into, add_product_into}`.
- `crates/rodas5p-integrators/src/rodas5p_fast.rs`: use `MassStore::add_product_into` in stage RHS assembly (`None` and `Diagonal` paths untouched bit-for-bit).
- `crates/rodas5p-integrators/src/stage_clients/banded_tight.rs`: opt-in `BandedTightStageLu::with_mass(StageMass)` (`Diagonal` / `Banded` within client band).
- `crates/rodas5p-integrators/src/stage_clients/banded_two_way.rs`: opt-in `BandedTwoWayStageLu::with_mass(StageMass)` (`Diagonal` / `Banded` within client band).
- `crates/rodas5p-integrators/src/stage_clients/sparse_lu.rs`: opt-in `SparseLuStageClient::with_mass(StageMass)` (`Diagonal` / `SparseCsc` within client sparsity pattern, pre-indexed `(csc_slot, m_val)` for `O(nnz(M))` zero-alloc `factor()`).

## 3. Acceptance & Thresholds

- **Default-off bit-identity (`I1`, `DESIGN_RULE`):** clients without `with_mass` match existing runs bit-for-bit; identity diagonal mass matches `None` bit-for-bit.
- **Equivalent-ODE & singular MOL DAE agreement (`EXPLORATORY_DATA`, `<= 1e-9` relative):** tridiagonal FEM consistent mass (`StageMass::Banded` and `StageMass::SparseCsc`) and singular Dirichlet algebraic boundary 1D RD MOL DAE (`diag(0, 1, ..., 1, 0)`) agree with equivalent ODE / `MassDenseLuClient` to `<= 1e-9` relative for both endpoint and `FastInteriorControl::WFilteredEnforce` dense output.
- **Refusals (`DESIGN_RULE`):** malformed band/CSC sizes, out-of-band or out-of-pattern mass entries, and NaN/Inf rejected before step 0.
- **Pins:** `verify_immutable_pins.py` 60/60, `epoch_v2_source_baseline_contracts` 3/3 (`lib.rs` untouched).
- **Kill criterion:** none.
