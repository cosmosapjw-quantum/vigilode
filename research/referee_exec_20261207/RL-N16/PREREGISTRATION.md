# PREREGISTRATION — Node RL-N16 (Evaluate Existing In-Driver Stage Targets & Projections)

- **Node:** `RL-N16` (order index 6 of 18, `VIGILODE-REFEREE-EXEC-20261207`, rows `B-01..B-04`)
- **Owner Authority:** `OD-R2` (`"새 epoch 개시"`) + `Q2` proposal approved verbatim (`2026-12-07T18:19:43+09:00`): Epoch v3 opens **only** if `RL-N16` identifies a driver delta that no existing configuration can express and that is warranted under the registered rules; otherwise `RL-N5` and `RL-N17` close as negative results (`N`).
- **Zero solver edits (`RL-N16` contract):** No file under `crates/` is modified in this node.
- **Governance (unchanged):**
  `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts (`B-01`)

| Ledger / Doc Ref | Construction | Registered Verdict | Relevance to RL-N16 |
|---|---|---|---|
| `L-0090`, `L-0093` (`ALG01`) | `StageTargetPolicy::{ProjL2, L2Coupled, Coupled, CoupledGuarded}` | `FAIL` (29/31 within 1.5× dense twin; `vig1b-k20` 37.1× and 4.4×) | Registered 1.5× dense-twin rule; already implemented in `rodas5p_matrix_free_fast.rs`. |
| `L-0092` (`ALG03`) | Stagnation guard + production fallback on coupled stage targets | `FAIL` | Already ported via `StageTargetOptions`. |
| `L-0094` (`ALG04`) | `StageTargetPolicy::{DupFix, CoupledGuarded2}` | `FAIL` | Already ported in `rodas5p_matrix_free_fast.rs`. |
| `L-0096`, `L-0097` (`ALG06`) | `effective_cycle_overrun`, `floor_at_confirmations`, `charge_fallback_residual` | `PASS` by registered rule, documented "not robust" | Already ported via `StageTargetOptions`. |
| `L-0106` | `set_g3_current_w` (current-W projection recycling) | `FAIL` on gate items 4–6 | Already ported in `rodas5p_matrix_free_fast.rs` + `current_w_projection.rs`. |
| `L-0209`, `L-0315` | Shared per-step Krylov basis | `FAIL` (fewer JVPs, higher instructions; 1.12–1.78 JVP ratio) | Bears on `RL-N4` / projection design. |
| `L-0318`, `L-0325`, `L-0335` (`V17`, `V24`) | `KrylovStageClient::with_step_tied_tolerance` (`KAPPA = 1e-3`); `MfStageSolvePolicy::{ColumnTested, ColumnTestedDoubling}` | Client `PASS` (`0.10–0.15` Ir at matched error); `P2` doubling `FAIL` on `cusp1d` budget rule (`13` vs `11`) | Direct comparison between in-driver policies and external step-tied `KrylovStageClient`. |
| `docs/vigilode_vr1b_adaptive_krylov_20261129/` (`VR1-B`) | 8 cases × 4 tols (`32` cells) + `cusp1d(400)` replay | `S` `790,640` cols / `830,174` JVPs; `P1` `124,506` cols / `164,026` JVPs; `cusp1d` `S/P1/P2 = 11/11/13` budget-exhausted | Primary baseline reproduction (`B-02`). |
| `docs/vigilode_vr2a_current_w_projection_20261129/` (`VR2-A`) | Current-W projection start from completed stages | Scoped negative result (`438×–702×` `P1` on `nonnormal`/`osc` @ `1e-9`) | Registered `<= 3× P1` and `<= 1.2×` attempts rules. |
| `research/vigilode_v03/N11`, `N13` | `set_frg_current_w` (FRG transpose-weighted inner budget) | `qualified_limited`; baseline retained | Already ported in `rodas5p_matrix_free_fast.rs`. |

## 2. Arms, Corpora & Registered Rules

### Arms (all via public workspace API, zero solver edits)
1. `dense_twin` (column-assembled exact dense Jacobian, VR1-B only)
2. `S` (`MfStageSolvePolicy::Shipped`)
3. `P1` (`MfStageSolvePolicy::ColumnTested`)
4. `P2` (`MfStageSolvePolicy::ColumnTestedDoubling`)
5. `RL_N2_REG` (`MethodRegistry::solve(Explicit("rodas5p"), MatrixFreeRegistered)` — `ColumnTested` + fast kernels at routed `1e-10`)
6. `ProjL2`, `L2Coupled`, `Coupled`, `CoupledGuarded`, `CoupledGuarded2`, `DupFix` (`StageTargetOptions::new(...)`)
7. `CoupledGuarded2_ALG06` (`CoupledGuarded2` + `stagnation_guard + effective_cycle_overrun + floor_at_confirmations + charge_fallback_residual`)
8. `FRG_CurrentW` (`set_frg_current_w(Some(FrgCurrentWConfig::default()))`), `FRG_TolOnly` (`projection_dim: 0`, `transpose_adaptive_tol: true`)
9. `G3_CurrentW` (`set_g3_current_w(Some(G3CurrentWConfig::default()))`)
10. `StepTied_Client` (`KrylovStageClient::per_stage` + `with_step_tied_tolerance(StepTiedTolerance::declared(rtol, atol))` on `integrate_rodas5p_fast_client_observed_with_atol`, outside the MF driver)
11. `P1_plus_CoupledGuarded2` (refusal probe: attempting to combine `ColumnTested` with `StageTargetPolicy::CoupledGuarded2`)

### Corpora
1. **VR1-B 32 cells** (`docs/vigilode_vr1b_adaptive_krylov_20261129/REFERENCES.json`, `atol = 1e-3 * rtol`, `h0 = 0.02`, `max_attempts = 10_000`)
2. **`cusp1d(400)` replay** (`n = 1200`, `span = (0, 0.7)`, `rtol = atol = 1e-6`, `h0 = 0.001`, non-LS workspace; asserts `S/P1/P2 = 11/11/13` budget-exhausted solves)
3. **Frozen MF benchmark cases**: `D7_adr_2d_mf_n4096` (`rtol ∈ {1e-4, 1e-6}`) and `D6_c5_fisher_kpp_n200` (`rtol ∈ {1e-4, 1e-6}`)
4. **ALG01 31-cell suite**: verified via `cargo test --locked -p rodas5p-integrators --release --test alg01_coupled_stage_target` + citing `research/alg01_coupled_stage_target_20261008/RESULTS.json`.

### Registered Thresholds (`REPO_PRECEDENT`, all sourced)
- Error vs `dense_twin` on VR1-B: cells `> 1.5×` dense twin `⊆ P1`'s two (`nonnormal@1e-9`, `stiff@1e-9`) (`L-0090/L-0093/L-0094`).
- Same-tolerance error vs `P1` on VR1-B: `<= 3.0×` on all 32 cells (`VR2-A` preregistration).
- Attempts ratio vs `S`/`P1`: `<= 1.2×` on all 32 cells (`VR2-A` / original G0).
- `cusp1d` budget-exhausted solves: `<= 11` (`S`/`P1` count, `L-0335` / `VR1-B`).
- Work gain threshold (for candidate promotion / delta justification): JVP total `>= 1.15×` smaller than `RL_N2_REG` (`docs/TIMING_DESIGN_CONTRACT.md` / original G0), with WorkModel V2 `Ir` (`integer_work_v2_from_counters`, `R2-REV-05`) recorded alongside.
- Verdict: `NO_DELTA` or `DELTA_REQUIRED` (itemized), strictly grounded in the measured table.
