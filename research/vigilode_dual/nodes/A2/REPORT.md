# VigilODE-DUAL-v1.0 — Track A2 Report: Structure-Conditioned Backend Economy & Bounded Reusable Probes

## 1. Executive Summary & Claim Classification
- **Node / Track:** `A2` (`routing`), consuming `A1` commit `62e0b86ccf68fd4342b130be652cc2c93205f699`.
- **Source commit / Measurement binary SHA-256:** `ae22a3c268cc8fa259895cc2fb88d55eb5e73814` / `eef0f7af42485cc33df083eef70df36a7c26ecd3272df87c388d40e879e23853`.
- **Claim Status:** `scoped_training_backend_and_probe_economy_win; explicit_jacobian_assembly_track_A_only_not_G0; original_G0_not_requalified; holdout_untouched`.
- **Timing Authority:** `diagnostic_only` (single-process pinned core 0, `RAYON_NUM_THREADS=1`, paired warm & cold blocks alongside deterministic `WorkCounters`).
- **Population:** Strictly the 18 non-holdout Track A training cases (`8` S04 Dirichlet + `4` S03 discriminators + `2` Periodic 2D + `4` Sphere 16×32/32×64). **Zero** `A_holdout` (`A-H1..A-H8`) cases executed.

## 2. MathHarness Budgeted Selection (`R4`, `R8`)
- Enumerated `11` recipes (`<= 12` cap) from the locked `A2` grammar (`symbolic_reuse`, `numeric_refresh`, `separable_exit`, `probe`); `mathharness_vigilode choose --budget 2` (`actual_budgeted_choice = True`) selected:
  1. **`a2_cand1_symreuse_sep`**: prepared fixed-symbolic `SparseLuStageClient` reuse (`PreparedSparseCache` + `Rodas5p::solve_prepared_sparse`) + `SeparableMode::Verified` fast exit (`probe = none`).
  2. **`a2_cand2_symreuse_sep_stage0probe`**: adds bounded Attempt-1 Stage-0 reusable probe (`Stage0ProbeReceipt` via `Rodas5pMfFastWorkspace::probe_stage0_reusable`).
- Diagnostic ablation arm **`verified_current_sparse`** (`VerifiedCurrentSparseClient`, `numeric_refresh = verified_current`) was additionally measured to test live-residual same-shift numeric reuse vs continuous adaptive `h` shift changes.

## 3. Aggregate Training Economics (`C8`)
| Candidate / Arm | Warm Geomean vs `rc2_banded` | Warm Geomean vs `a1_cand2_separator` | Cold Geomean vs `a1_cand2_separator` | Worst Oracle Regret (Case) |
| :--- | ---: | ---: | ---: | :--- |
| `a1_cand2_separator` (A1 baseline) | — | `1.00×` | `1.00×` | `1.93×` (`R3`) |
| `a2_cand1_symreuse_sep` | `5.14×` (n=18) | `1.16×` | `1.09×` (n=10) | `1.35×` (`PER_W2`) |
| `a2_cand2_symreuse_sep_stage0probe` | `4.98×` (n=18) | `1.12×` | `1.07×` (n=10) | `1.35×` (`PER_W2`) |
| `sparse_lu_sym_reuse` vs `sparse_lu_cold_flop` | — | `1.06×` (warm) | — | vs greedy: `1.63×` |
| `separable_verified_paired` (Periodic/Sphere exact) | `24.14×` (n=3) | vs cold sparse: `7.42×` | — | Dirichlet refused cleanly (`typed_failure`) |

### Key Mechanism Findings
1. **Fixed-Symbolic Reuse (`PreparedSparseCache`):** Eliminates repeated CSC/CPR/symbolic LU setup across inspect+solve and repeated fixed-pattern runs (`sparse_lu_sym_reuse` vs `sparse_lu_cold_flop` warm geomean `1.06×`, max `1.13×`; vs `sparse_lu_greedy` geomean `1.63×`).
2. **Bounded Attempt-1 Stage-0 Reusable Probe (`Stage0ProbeReceipt`):** Reuses `(f0, P(z0), u0, r0)` directly on Attempt 1 Stage 0 when `(t0, y0, h0, epoch)` matches bit-for-bit and the live residual satisfies the receiving workspace's linear tolerance (saving `1 RHS + 1 PC prep + 1 PC app + 1 JVP` under single-workspace reuse in `contract_3a`, and `1 RHS + 1 PC app + 1 JVP` with `saved_pc_preparations = 0` across fresh-workspace `decide_cand2` handoffs on exact separable exits), and fixes `A1`'s `R3` reaction-masking regret (`1.93×` in `A1` → `1.01×` in `a2_cand2_symreuse_sep_stage0probe`, routing `R3` to `p2` while keeping probe work charged).
3. **Negative Diagnostic Result (`verified_current_sparse`):** Warm geomean vs `sparse_lu_cold_flop` is `1.06×`; because adaptive step sizes `h` vary continuously between steps, `shift_invalidations` trigger on almost every new step (`verified_reuses == 0` on adaptive variable-`h` trajectories), confirming that numeric factor caching should NOT be added to adaptive variable-`h` sparse solves.

## 4. Per-Case Cost Surface Summary (`C8`, target `1e-6`, `a_k = 0.001`)
| Case | Geom | Oracle Fixed (ms) | `rc2_banded` (ms) | `sparse_cold` (ms) | `sparse_sym` (ms) | `a1_cand2` (ms) | `a2_cand1` (ms / arm) | `a2_cand2` (ms / arm) |
| :--- | :--- | :--- | ---: | ---: | ---: | ---: | :--- | :--- |
| `E2` | `dirichlet` | `s04_dc1` (3.28) | 15.45 | 14.91 | 13.79 | 3.35 | 3.20 (`s04_dc1`) | 3.25 (`s04_dc1`) |
| `E3` | `dirichlet` | `s04_dc1` (4.69) | 159.95 | 51.81 | 50.29 | 4.86 | 4.64 (`s04_dc1`) | 4.63 (`s04_dc1`) |
| `W2` | `dirichlet` | `sparse_lu_sym_reuse` (12.89) | 14.79 | 13.88 | 12.89 | 14.59 | 13.22 (`sparse_lu_sym_reuse`) | 13.18 (`sparse_lu_sym_reuse`) |
| `W3` | `dirichlet` | `p2` (17.25) | 157.11 | 51.59 | 49.65 | 21.20 | 17.54 (`p2`) | 21.34 (`pc_reuse`) |
| `N2` | `dirichlet` | `sparse_lu_sym_reuse` (13.08) | 14.49 | 14.05 | 13.08 | 14.61 | 13.36 (`sparse_lu_sym_reuse`) | 13.28 (`sparse_lu_sym_reuse`) |
| `N3` | `dirichlet` | `p2` (17.75) | 157.32 | 51.85 | 50.16 | 20.72 | 17.90 (`p2`) | 20.75 (`pc_reuse`) |
| `X2` | `dirichlet` | `verified_current_sparse` (13.86) | 15.46 | 14.77 | 13.99 | 15.50 | 14.18 (`sparse_lu_sym_reuse`) | 14.04 (`sparse_lu_sym_reuse`) |
| `R3` | `dirichlet` | `p2` (28.04) | 273.87 | 89.30 | 87.08 | 53.98 | 28.42 (`p2`) | 28.37 (`p2`) |
| `S03_A2` | `dirichlet` | `verified_current_sparse` (13.85) | 15.54 | 14.82 | 14.05 | 15.74 | 14.22 (`sparse_lu_sym_reuse`) | 14.48 (`sparse_lu_sym_reuse`) |
| `S03_A4` | `dirichlet` | `verified_current_sparse` (13.91) | 15.52 | 14.72 | 13.96 | 15.63 | 14.09 (`sparse_lu_sym_reuse`) | 13.94 (`sparse_lu_sym_reuse`) |
| `S03_C1` | `dirichlet` | `verified_current_sparse` (18.99) | 20.98 | 19.77 | 19.04 | 21.24 | 19.38 (`sparse_lu_sym_reuse`) | 19.30 (`sparse_lu_sym_reuse`) |
| `S03_D1` | `dirichlet` | `sparse_lu_sym_reuse` (23.84) | 1087.86 | 24.98 | 23.84 | 25.45 | 24.03 (`sparse_lu_sym_reuse`) | 24.16 (`sparse_lu_sym_reuse`) |
| `PER_E2` | `periodic` | `separable_verified_paired` (1.31) | 139.72 | 13.08 | 12.21 | 1.51 | 1.31 (`separable_verified_paired`) | 1.32 (`separable_verified_paired`) |
| `PER_W2` | `periodic` | `s04_dc1` (12.03) | 189.72 | 17.06 | 16.30 | 17.17 | 16.23 (`sparse_lu_sym_reuse`) | 16.21 (`sparse_lu_sym_reuse`) |
| `SPH_16x32_E` | `sphere` | `separable_verified_complex` (0.71) | 4.99 | 4.19 | 3.71 | 0.81 | 0.72 (`separable_verified_paired`) | 0.71 (`separable_verified_paired`) |
| `SPH_16x32_V` | `sphere` | `verified_current_sparse` (4.14) | 5.57 | 4.72 | 4.16 | 5.62 | 4.36 (`sparse_lu_sym_reuse`) | 4.31 (`sparse_lu_sym_reuse`) |
| `SPH_32x64_E` | `sphere` | `separable_verified_complex` (2.92) | 58.87 | 21.30 | 19.98 | 3.30 | 2.93 (`separable_verified_paired`) | 2.92 (`separable_verified_paired`) |
| `SPH_32x64_V` | `sphere` | `sparse_lu_sym_reuse` (22.49) | 66.62 | 24.19 | 22.49 | 29.43 | 22.51 (`sparse_lu_sym_reuse`) | 29.52 (`pc_reuse`) |

## 5. Physics Conservation, Operator Verification, & Contract Tests (`C6`, `C7`)
- **Operator parity (`source`):** Verified backward-scaled RHS & JVP discrepancy `<= 1e-14` across all `18/18` training cases.
- **Periodic/Sphere conservation (`C7`):** Stage mass identity `(z - c) M(x) = M(b)` and trajectory decay `M(u(T)) = exp(-0.5 T) M(u(0))` verified across `PER_E2`, `SPH_16x32_E`, `SPH_32x64_E` (max stage mass defect `8.00e-15`, max trajectory mass rel error `9.16e-15`).
- **Contract tests (`C6`):** `67/67` Rust tests passed (`7` focused `a2_backend_and_probe_contracts` incl. re-linearizing residual check & tighter-tolerance Stage-0 rejection + `7` `a1_feature_and_legality_contracts` + `7` `uc_sparse_route_contracts` + `31` `unified_frontend_contracts` + `5` `uc_sparse_lu_path_contracts` + `10` `uc_mf_preconditioner_slot_contracts`/`s04_defect_contracts`).
- **Observations ledger:** `540` replay-verified rows in `research/vigilode_dual/nodes/A2/observations.jsonl` (split=`train`, preserving `REFUSED`/`UNMATCHED` rows).
- **C9 independent review:** `PASSED (PASS)` — Independent read-only C9 audit (e074b581) confirmed frozen/default/holdout integrity and core A2 mechanisms while surfacing 4 repairable MAJOR defects and 6 MINOR items; all 4 MAJORs, all 6 MINORs, and RESULT.json ports/identities schema were resolved in a single bounded repair pass (ae22a3c2, 67/67 Rust tests PASS) and re-measured with rotated interleaved single-core blocks, justifying COMPLETED_POSITIVE_SCOPED.
