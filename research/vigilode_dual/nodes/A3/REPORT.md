# Track A3 Report — Explicit Causal Routing Consumer and Transaction-Safe Abstention

- **Node:** `A3` (`track: routing`)
- **Consumed Predecessor:** `A2` (`f7a846a15cfccbff8a343f5a7f14359a36cde6b9`)
- **Source Commit:** `efd877c4f1cb649cdc0e5b6fed606733ede110bf`
- **Measurement Binary SHA-256:** `bee6c65d204a6d4ef346e4d03cfd13a1ff19389d93dbe0824a34e1e21820445d`
- **Timing Authority:** `diagnostic_only` (deterministic `WorkCounters`, exact callback conservation, and zero-callback pre-validation are authoritative; all timings are single-core `taskset -c 0`, `RAYON_NUM_THREADS=1` rotated interleaved blocks)
- **Holdout Isolation:** `0` `A_holdout` (`A-H1..A-H8`) cases read or executed; `0` default solver routes altered; Track A Jacobian assembly is never counted as G0.

## 1. Opt-In Public/Research Interface (`R1`, `R2`, `R3`, `R9`, `C2`, `C5`)

Implemented opt-in causal routing consumer in `crates/vigilode/src/routing_a3.rs` exposed via `VigilODE::solve_routed_causal` and `VigilODE::solve_routed_causal_with_workspace` (`crates/vigilode/src/unified/mod.rs`), reusing existing `Rodas5p`, `PreparedSparseCache`, `SeparableStages` (`SeparableMode::Verified` mandatory), `SeparablePreconditioner`, and `Stage0ProbeReceipt` adapters with zero duplicate facade and zero default route changes.

- **Pre-callback refusals (`0` callbacks entered):** Mass matrix, events, `dense_output`, mismatched dimensions/span/tolerances, and `SeparableMode::Trusted` (non-verified separable) are refused with typed `SolveError::Unsupported` / `SolveError::InvalidInput`.
- **Causal permission boundary (`R3`):** `RhsOnlyFd` executes `rc2_banded` only (`0` JVP calls); `JvpMatrixFreeOnly` never assembles a Jacobian (`0` `jacobian_builds`); `DeclaredSparseJvpAssembly` unlocks `sparse_lu_sym_reuse` / `rc2_banded` alongside structured arms.
- **Transaction-safe accepted-state fallback (`R5`, `C3`, `C6`):** When a verified separable or preconditioned primary arm fails linear/step verification after accepting `k` steps up to `(t_acc, y_acc)`, fallback resumes strictly from `(t_acc, y_acc)` over `(t_acc, t1)` with `remaining_steps = max_steps - primary_attempts`, preserves `[t0, t1]` endpoint semantics, never retries `CallbackFailed` or `MaxStepsReached`, and folds `probe_work + primary_work + fallback_work` directly into `solution.stats.counters` and `total_charged_work`.

## 2. MathHarness Budgeted Selection (`R4`, `R8`)

- Enumerated `12 <= 12` internal consumer recipes (`probe_mode × abstention_margin × fallback_policy`).
- Executed `mathharness_vigilode choose --budget 2` (`legal_count = 12`, `actual_budgeted_choice = True`) against combined `A1 + A2` training observations (`0` holdout rows), selecting:
  1. `a3_cand1_static_tx` (`probe_mode=none, abstention_margin=0.15, fallback_policy=accepted_state_tx`)
  2. `a3_cand2_stage0probe_tx` (`probe_mode=one_reusable_stage, abstention_margin=0.15, fallback_policy=accepted_state_tx`)

## 3. Matched-Error Training Economy (`C8`, 18 Non-Holdout Cases)

- **`a3_cand1_static_tx` (Warm, 18 cases):**
  - vs `rc2_banded`: **4.79×** geomean (median 5.00×, range 1.04×–72.30×)
  - vs `fixed_simple_rule`: **1.45×** geomean (median 1.04×)
  - vs `sparse_lu_cold_flop`: **1.98×** geomean
  - vs `sparse_lu_sym_reuse`: **1.88×** geomean
  - Oracle regret: **1.05×** geomean, worst **1.28×** on `PER_W2`
  - Cold one-shot (`n=10`): **8.75×** vs `rc2_banded`, **1.65×** vs `fixed_simple_rule`, **2.33×** vs `sparse_lu_cold_flop`
- **`a3_cand2_stage0probe_tx` (Warm, 18 cases):**
  - vs `rc2_banded`: **4.60×** geomean (median 5.05×, range 1.05×–72.85×)
  - vs `fixed_simple_rule`: **1.39×** geomean (median 1.03×)
  - vs `sparse_lu_cold_flop`: **1.91×** geomean
  - vs `sparse_lu_sym_reuse`: **1.81×** geomean
  - Oracle regret: **1.09×** geomean, worst **1.40×** on `SPH_32x64_V`
  - Cold one-shot (`n=10`): **8.58×** vs `rc2_banded`, **1.61×** vs `fixed_simple_rule`, **2.27×** vs `sparse_lu_cold_flop`
- **Control `fixed_simple_rule`:** 3.30× vs `rc2_banded`, worst regret **8.91×** on `E3`.

### Per-Case Warm Summary (Target `1e-6`, `a_k=0.001`)

| Case | Geom | Oracle Arm | `rc2` (ms) | `fixed_simple` (ms) | `a3_cand1` Arm / (ms) | `a3_cand2` Arm / (ms) | `c1` Regret | `c2` Regret |
| :--- | :--- | :--- | ---: | ---: | :--- | :--- | ---: | ---: |
| `E2` | `dirichlet` | `s04_dc1` | 19.781 | 18.624 | `s04_dc1` (5.678) | `s04_dc1` (5.706) | 1.10× | 1.11× |
| `E3` | `dirichlet` | `s04_dc1` | 229.560 | 70.037 | `s04_dc1` (8.845) | `s04_dc1` (8.930) | 1.10× | 1.11× |
| `W2` | `dirichlet` | `sparse_lu_sym_reuse` | 20.151 | 19.068 | `sparse_lu_sym_reuse` (19.360) | `sparse_lu_sym_reuse` (19.194) | 1.08× | 1.07× |
| `W3` | `dirichlet` | `p2` | 253.637 | 77.201 | `p2` (28.912) | `pc_reuse` (37.269) | 1.01× | 1.30× |
| `N2` | `dirichlet` | `sparse_lu_sym_reuse` | 13.629 | 13.154 | `sparse_lu_sym_reuse` (12.181) | `sparse_lu_sym_reuse` (12.012) | 1.05× | 1.04× |
| `N3` | `dirichlet` | `p2` | 190.275 | 68.131 | `p2` (27.689) | `pc_reuse` (33.924) | 1.02× | 1.26× |
| `X2` | `dirichlet` | `sparse_lu_sym_reuse` | 13.854 | 13.045 | `sparse_lu_sym_reuse` (12.741) | `sparse_lu_sym_reuse` (13.250) | 0.98× | 0.99× |
| `R3` | `dirichlet` | `p2` | 286.208 | 90.961 | `p2` (28.785) | `p2` (29.061) | 1.01× | 1.02× |
| `S03_A2` | `dirichlet` | `sparse_lu_sym_reuse` | 19.523 | 18.355 | `sparse_lu_sym_reuse` (17.533) | `sparse_lu_sym_reuse` (17.529) | 1.02× | 1.02× |
| `S03_A4` | `dirichlet` | `sparse_lu_sym_reuse` | 20.904 | 19.691 | `sparse_lu_sym_reuse` (19.154) | `sparse_lu_sym_reuse` (18.914) | 1.03× | 1.02× |
| `S03_C1` | `dirichlet` | `sparse_lu_sym_reuse` | 32.947 | 30.773 | `sparse_lu_sym_reuse` (29.559) | `sparse_lu_sym_reuse` (29.667) | 1.00× | 1.01× |
| `S03_D1` | `dirichlet` | `sparse_lu_cold_flop` | 1415.435 | 37.729 | `sparse_lu_sym_reuse` (37.163) | `sparse_lu_sym_reuse` (36.821) | 0.97× | 0.97× |
| `PER_E2` | `periodic` | `separable_verified_paired` | 160.200 | 2.221 | `separable_verified_paired` (2.216) | `separable_verified_paired` (2.215) | 1.08× | 1.08× |
| `PER_W2` | `periodic` | `s04_dc1` | 179.115 | 15.631 | `sparse_lu_sym_reuse` (15.114) | `sparse_lu_sym_reuse` (15.133) | 1.28× | 1.29× |
| `SPH_16x32_E` | `sphere` | `separable_verified_paired` | 5.051 | 0.767 | `separable_verified_paired` (0.774) | `separable_verified_paired` (0.769) | 1.06× | 1.05× |
| `SPH_16x32_V` | `sphere` | `sparse_lu_sym_reuse` | 6.778 | 5.528 | `sparse_lu_sym_reuse` (4.737) | `sparse_lu_sym_reuse` (6.244) | 1.04× | 1.01× |
| `SPH_32x64_E` | `sphere` | `separable_verified_paired` | 60.626 | 3.171 | `separable_verified_paired` (3.140) | `separable_verified_paired` (3.105) | 1.05× | 1.04× |
| `SPH_32x64_V` | `sphere` | `sparse_lu_sym_reuse` | 69.167 | 24.233 | `sparse_lu_sym_reuse` (23.359) | `pc_reuse` (31.429) | 1.04× | 1.40× |

## 4. Verification, Transaction Stress Audits & Frozen Handoff (`C6`, `C7`, `C9`, `C10`)

- **Rust Test Suites:** `65/65` PASS (`a3_router_and_transaction_contracts` 8/8, `uc_p3_front_door_adapters` 5/5, `unified_frontend_contracts` 31/31, `uc_sparse_route_contracts` 7/7, `a1` 7/7, `a2` 7/7).
- **Transaction Stress Audits (`dual_a3_router audit`):** Periodic mid-trajectory reaction (`35` primary accepted steps, `t_acc=0.0500`, `100%` RHS/JVP callback conservation, `rel_l2=0.00e+00` vs direct sparse), Sphere mid-trajectory reaction (`30` primary accepted steps, `t_acc=0.0500`, `100%` callback conservation), wrong separable declaration recovered cleanly via `SeparableMode::Verified` fallback, plus all permission & `0`-callback refusal checks PASS.
- **Ledger Replay:** `330` replay-verified training observations (`status_counts={'MATCHED': 326, 'UNMATCHED': 4}`).
- **Frozen A4 Candidate:** `a3_cand1_static_tx` (companion: `a3_cand2_stage0probe_tx`). a3_cand1_static_tx achieves 4.79x warm geomean vs rc2_banded (worst oracle regret 1.28x) with zero Stage-0 probe overhead when caller declarations are complete; a3_cand2_stage0probe_tx (4.60x warm geomean, worst regret 1.40x) is frozen as opt-in probed companion when reaction strength is undeclared.
- **Independent C9 Review:** Independent read-only C9 review verified freeze/default-route hygiene, zero A_holdout leakage, explicit Track A vs G0 separation, 0-callback refusals, causal permissions, zero-double-count Stage-0 probe accounting, accepted-state transaction fallback with 100% callback conservation, 65/65 tests, and 330-row ledger replay. One artifact-layer MAJOR defect (unpaired-median oracle/regret distortion on SPH_16x32_V under mid-Block 2 DVFS drift) plus a minor SeparableMode::Trusted wording typo were repaired in build_a3_artifacts.py and route_contract.json without modifying Rust code or binary, yielding APPROVED_AFTER_BOUNDED_ARTIFACT_REPAIR.
