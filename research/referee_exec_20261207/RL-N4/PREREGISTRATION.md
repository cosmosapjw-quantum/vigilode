# PREREGISTRATION — Node RL-N4 (Residual-Derived Projection Start `W u = b - r`, Unpinned Client Scope)

- **Node:** `RL-N4` (order index 11 of 18, `VIGILODE-REFEREE-EXEC-20261207`)
- **Governance (unchanged):**
  `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts

| Source | Prior Verdict | Relevance to RL-N4 |
|---|---|---|
| `docs/vigilode_vr2a_current_w_projection_20261129/REPORT_KO.md` | Scoped negative (`N`) | Charged-image projection cut columns by 39.3% with ~equal JVPs, but failed nonnormal & oscillator at `rtol=1e-9` by `438x–702x P1`. Closing note asked for zero-extra-JVP `W u = b - r`. |
| `research/LEDGER.jsonl` `L-0106` | `FAIL` | Current-W recycling against staged solver on nonnormal families. |
| `research/LEDGER.jsonl` `L-0209` | `FAIL` | Shared per-step Krylov basis: fewer JVP vectors, more instructions. |
| `research/LEDGER.jsonl` `L-0315` | `FAIL` | Shared basis stage a: `1.12–1.78` JVP ratio, frozen rule not met. |
| `RL-N16` (`79482128`) | `NO_DELTA` | Closes the pinned driver (`rodas5p_matrix_free_fast.rs`) part of `RL-N4` as `N`; this node operates strictly in unpinned `current_w_projection.rs` and `stage_clients/krylov.rs`. |

## 2. Scope & Construction (Strictly Unpinned Files Only)

- `crates/rodas5p-integrators/src/current_w_projection.rs`: add zero-JVP residual-derived projection helper `project_residual_derived(&mut self, b, reduction_gate, ctr)` forming `x0 = V_k (C_k^T b)` and `r0 = b - C_k (C_k^T b)` with **0 operator applications**.
- `crates/rodas5p-integrators/src/stage_clients/krylov.rs`: opt-in `ResidualProjectionConfig` + `KrylovStageClient::with_residual_projection(config)` (default `None` -> bit-identical to existing `KrylovStageClient`).
  - After each converged stage solve `u`, forms `W u = b - r` from the already-computed true residual `r` (**0 added operator applications**) and inserts `(u, b - r)` via `insert_known_image_guarded` (reset on every `factor()`).
  - For subsequent stages of the same attempt (including stage 2), projects `b` onto `(V_k, C_k)` with 0 JVPs; if `||r_pred||_2 <= reduction_gate * ||b||_2`, starts GMRES from `(x0, r_pred)` while keeping the live true residual `||b - W x|| <= tau` as sole termination authority.

## 3. Acceptance & Kill Rules (VR2-A / REPO_PRECEDENT)

Evaluated across all 32 VR1-B cells + `cusp1d(400)` against P1 (`164,026` JVPs, `124,506` cols on VR1-B; `11` budget-exhausted solves on `cusp1d`):
1. **Default-off bit-identity (`I1`, `DESIGN_RULE`):** `with_residual_projection` unset matches baseline bit-for-bit.
2. **Zero added operator applications (`DESIGN_RULE`):** inserting `(u, b - r)` and projecting adds `0` JVP calls per stage solve.
3. **VR2-A admission (`REPO_PRECEDENT`):**
   - All 32 VR1-B cells succeed;
   - Same-tolerance error `<= 3x P1` on EVERY VR1-B cell (**KILL if any cell `> 3x P1`: close immediately as `N` without tuning**);
   - Attempts ratio `<= 1.2` on every cell;
   - `cusp1d` budget-exhausted solves `<= 11` (P1);
   - VR1-B JVP total at least `1.15x` smaller than P1 (`P1_jvps / cand_jvps >= 1.15`).
