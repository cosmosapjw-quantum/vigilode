# M22 (`structure`) — Contract, Claims, and Resolution Report

**DAG**: `VIGILODE-RC-PRODUCTION-DAG`  
**Node**: `M22` (`structure`: Structural & Mathematical Transforms + `missing_bridge` Resolution + 5,140-Mask Classification)  
**Base Commit**: `f02d91fdcac409914fcef4bf66651e83559d8b45` (`crates/` tree `b4d37898613f47e6361202337d8b6f861d0f22c2`)  
**Release Posture**: `0.3.0-exp.2 HOLD` (no production default change, no G0 or speedup claim, `OQ-6` locked with `0` holdout/confirmatory paths accessed)

---

## 1. Frozen R1–R10 / C1–C10 Contract Compliance

- **R1 / C1 (Frozen Worktree & Inputs)**: All `608/608` files listed in `research/vigilode_release/20261213_rc_production_dag/INPUTS.sha256` verified byte-for-byte untouched (`0` missing, `0` mismatched). No `cargo`, `git commit`, or `track.py --record` executed.
- **R2 / C2 (Fast Lock-Free Native Build)**: `m22_structure_probe.rs` compiled cleanly with zero errors and zero warnings via `harness/rustc_link.sh` against prebuilt measurement rlibs into `$RUN/m22_structure_probe`.
- **R3 / C3 (14-Domain Native Structured Consumer + Independent Oracle + Ablation + Fault Suite)**: Every structured mathematical domain (`M05..M16`, `M18..M21`) executed natively (`14/14 PASS`) and independently cross-checked in `analyze_m22.py` (`14/14 PASS`) using `numpy` / `scipy.linalg.expm` / `scipy.integrate.solve_ivp` (Radau, DOP853) / exact companion traces / exact algebraic proofs.
- **R4 / C4 (18 non-`[M14, M24]` `missing_bridge` Pairs Resolved)**: All `8` `M22`-owned pairs plus all `10` cross-node non-`[M14, M24]` pairs explicitly resolved without fabricating false equivalence (`4 NATIVE_TESTED`, `6 TYPE_REJECTED`, `8 UNBOUND`; `[M14, M24]` remains `M23`-owned `PENDING`).
- **R5 / C5 (Complete 5,140-Mask Classification)**: Every `M22`-owned mask from `M10/masks_7315_shards.jsonl.gz` classified into `m22_masks_5140_classified.jsonl.gz` (`5,140` unique rows, `0` drops, `0` duplicates, **`0 PENDING`**, `66 NATIVE_TESTED`, `5,074 UNBOUND`, `0 TYPE_REJECTED`).
- **R6 / C6 (Epistemic & Feature-Gate Honesty)**:
  - Feature-gated modules off in prebuilt measurement rlibs (`retro-dictionary`, `polynomial-events`, `structured`) are explicitly documented as NOT executed (while compiled `research-gates` N01 source owners and `rodas5p_integrators::source_owned_graph_schur::GraphSchurStageClient` ARE executed and verified).
  - Discrete recurrence certification (`retro_temporal` CRT) is kept strictly distinct from continuous IVP certification (`retro_green`).
  - `8` `dae_mol` masks containing `M11` are honestly resolved from `PENDING` to `UNBOUND` (never fabricated as `NATIVE_TESTED`) because `VerifiedContinuousProblem` only binds identity-mass models (`Pr101Model` / `BoundCollectiveProblem`) and `vigilode::dae_evolution` is feature-gated off (`polynomial-events`) with zero `MolOperator` wiring.
  - `4` `M16` `missing_bridge` pairs (`[M13,M16]`, `[M16,M19..M21]`) are honestly retained as `UNBOUND` because `FourierModel` is hard-sealed to the 2-mode resonant invariant leaf $|a|^2 + 2|b|^2 = 9/16$.
- **R7–R10 / C7–C10 (Bitwise Determinism & Complete Artifact Set)**:
  - Native probe run 1 and run 2 match bit-for-bit (`sha256 = 70f6ae4f2e905c2e1053b05b97f488dc6add0611acb01719710a87f5d6f72d49`).
  - `analyze_m22.py` across `$RUN/run1`, `$RUN/run2`, and `$OUT` matches bit-for-bit for both `structure.json` (`5b3b665114be664d8f81f086ec380d2639505a4e0c7caa3a95f83c789a65eb5e`) and `m22_masks_5140_classified.jsonl.gz` (`f00ed1893566ce5e8c41f64b158cda9ebf409e1b0b66866ea93fc507c03687d3`).
  - All 4 JSON deliverables (`structure.json`, `raw_manifest.json`, `validation.json`, `review.json`) are non-empty, valid JSON, with 4 distinct SHA-256 digests.

---

## 2. Structured Domain Matrix (`D01..D14`: 14/14 Native PASS + 14/14 Python Oracle PASS)

| ID | Modules | Native Consumers Exercised | Key Independent Python Oracle Residual | Ablation Highlight | Fault Injections Caught |
|---|---|---|---|---|---|
| `D01` | `M05` | `SparseDirectSolver` (Simplicial/Supernodal), `BorderedBandedPreconditioner`, `GraphSchurStageClient` | Sparse `8.33e-17`, Bordered `5.55e-17`, GraphSchur vs `scipy Radau` `4.92e-11` | `416` certified GraphSchur stages (`52` facts) vs dense `128` facts / `1024` solves | Bad CSC pattern, rank-0 singular Schur border (`!is_valid()`), non-diagonally-dominant band |
| `D02` | `M06` | `CayleyTransport`, `integrate_rodas5p_lagged_relaxed_observed`, `InvariantModulePlan` | Cold/Cayley/Transport vs `scipy.linalg.expm` `<= 8.65e-12`; InvariantModule vs full `0.0` | Factorizations `27 (cold) -> 3 (Cayley) -> 1 (CayleyTransport)` | Drifted contraction `q=1.182>=1`, non-dissipative residual `25.43`, leaking subspace, wrong epoch |
| `D03` | `M07` | `ExchangeCollisionProvider`/`DeclaredPolynomialResolvent`, `CubicPacket`, `trace_quotient` | Poly vs direct `8.88e-16`, Cubic eval `2.78e-17`, all 7 exact companion traces `[4,0,2,-3,4,-5,8]` enclosed (`0` root enums) | `8` poly actions vs `4` direct full solves | Violated polynomial relation rejected, stale provider epoch rejected, NaN parameter rejected |
| `D04` | `M08` | `polynomial_router` (`EnclosedLeja`, `Chebyshev`, `Laguerre`), `dense_phi_combination`, `dense_fused_phi_action`, `certify_fused_phi_total_normalized`, `nonnormal_certificate` | `dense_phi_combination` vs augmented `expm` `8.33e-17`, `dense_fused_phi_action` `1.11e-16`, Router `1.72e-12`, Nonnormal `4.44e-16` (`3.336x` transient hump) | `CompareAll` (`3` admitted) vs `FirstAdmitted` (`1` attempt); Osborne vs Euclidean upper `1.63e-14` | Non-symmetric rejected, unverified declared enclosure abstained (`Domain`), corrupted candidate lower bound `0.0471` |
| `D05` | `M09` | `N01MassActionOwner`, `N01FrozenSourceProblem`, `N01PointOwner`, `ResidualGainWitness` | Robertson mass defect `0.0` (all positive), N01 point commit vs `numpy` `0.0` | `Verified` gain (`1.00e-7`) strictly separated from `Estimated` (`projected_nu_estimate`) | Stale epoch, swapped RHS, swapped Jacobian, corrupted candidate (buffers unchanged), unverified JVP, mismatched witness `Unavailable` |
| `D06` | `M10` | `frg_inner_budget::BudgetWorkspace`, `vigilode::causal_budget` | Backward influence vs exact `(I-P^T)^{-1} w` `1.55e-15`; weighted dot `<= 1e-6` | Sensitivity-weighted vs uniform allowance ratio `1.51x` (stage 0) / `0.67x` (stage 7); Off vs Certified | Fatal pilot fault, no-permission `Unavailable`, over-budget rejected, stale `CausalTargetKey`, `lambda != 1` |
| `D07` | `M11` | `integrate_verified_residual` (`Pr101Model`), `VerifiedGlobalBudget` | `5/5` outputs strictly enclosed in `sin(t)` tube (`max err/rad = 4.24e-4`, `max err = 7.01e-14`, `max rad = 1.65e-10`) | Verified (`51` segments, certified curve bound) vs local-only `Rodas5p` (`4` steps, err `6.28e-7`) | Excessive initial radius, relaxed replay budget (`10x atol`), impossible budget (`1e-18`), jump separation (`> 10x rad`) |
| `D08` | `M12` | `LawsonDopri5` (`DampedRotationFlow`), `VigilODE::solve_modal`, `ModalRodas5pStep` | Lawson vs `scipy DOP853` `2.02e-8` (phase err `2.14e-9`); Modal vs exact exp `6.96e-12` | Lawson `65` steps / `475` RHS vs `Rodas5p` `207` / `2459` & `Dopri5` `309` / `1993` | Positive rate, zero step, NaN transactional preservation, phase overflow `1e308*10`, negative damping, mass refused, omitted chart `dt` err `0.239` |
| `D09` | `M13` | `CollectiveRodas5pWorkspace`, `packet_window` (`compile_packet`, `compute_certificate`, `reconstruct_modes`) | Collective vs full `Rodas5p` `7.26e-13`; packet `t=0.1` recon `1.75e-10 <= 3.25e-10` | Collective `1760` Schur cert ops vs full `Rodas5p` `7` facts / `56` solves | Mean-preserving mode corruption (`mean_diff=0.0`, `mode_diff=0.1`) caught by full-mode norm; non-unit weights rejected |
| `D10` | `M14` | `vigilode_coupled` (`coupled_step`, `residual_first`, `causal`, `integrate_coupled_observed`, `MeanFieldAffine`, `rhs_homotopy`) | Coupled vs `scipy Radau` `1.37e-12`; `MeanFieldPlan` vs direct `6.66e-16` | `residual_first` avoids `28` unused JVPs (`76` vs `96` eager); causal forward `12` JVPs | Non-contractive polynomial map refused, invalid mean-field rejected, `max_jvp=1` returns `Budget` failure |
| `D11` | `M15` | `retro_green` (continuous IVP), `retro_temporal` (discrete CRT/Scan/Sequential) | Continuous `retro_green` vs analytical `1.11e-16`; discrete CRT vs Python recurrence `2.22e-16` | CRT, Scan, Sequential all accepted (`24` residual rows certified); `retro-dictionary` feature gate honestly OFF | Corrupted recurrence rejected (`err_upper > 1e-2`), non-power-of-2 cycles rejected, NaN Green model rejected |
| `D12` | `M16` | `fourier_path_certificate` (`run_driver`, `build_trial`, `certificate`, `commit`), `fourier_path_candidate` (`fft_rhs_h`, `conj_on_grid_values`), `trace_certificate` | FFT vs direct parity `8.67e-19`; invariant leaf $|a|^2+2|b|^2 = 9/16$ defect `5.48e-12` | `4` steps, `8` builds, `24` RHS calls, `120` fwd + `48` inv 2D FFTs | Axis-reversal conjugation fault (`rel_diff = 0.7071`), corrupted path (`start_mismatch = 0.05`) refused by `commit`, bad trace slabs rejected |
| `D13` | `M18` | `VigilODE::solve_mass_fast`, `Rodas5p::solve`, `Rodas5p::solve_row_scaled_with_hints` (`2^20` scale) | DAE fast/seq vs `scipy.linalg.expm` on reduced ODE `2.27e-12`; algebraic residual `2.78e-17`; identity-mass & `2^20` row-scaled diff `0.0` | `13` steps & `13` facts across fast, seq, and row-scaled; `polynomial-events` feature gate honestly OFF | Singular nonlinear algebraic IC failed, zero-pencil row refused, missing algebraic row hint refused, `solve_mass_fast` event request refused |
| `D14` | `M19..M21` | `CartesianLaplacian`, `CartesianLaplacian4Sbp`, `SphereLaplacian`, `SphereLaplacian4Fv`, `ConservativeRemapWorkspace`, `SeparableImexLinear`, `SeparablePreconditioner`, `SpatialAdjointWorkspace`, `ShiftedAdjointWorkspace`, `SpatialPrimalReplayWorkspace` | Exact 2D discrete eigenvalue diff `0.0`; IMEX 2D `2.41e-8`; Sphere area-weighted symmetry `1.44e-15` vs unweighted Euclidean `14.716` | 4th-order SBP `49x` lower error (`1.28e-4` vs `6.27e-3`); `SeparablePreconditioner` cuts GMRES JVPs `423 -> 72` (`5.88x`); Fourier transpose `0` vs `2` iters | Sphere Euclidean symmetry fault (`14.716`), corrupted primal endpoint shifts certified goal interval strictly negative `[-0.3119, -0.00058]`, impossible budget `1e-18` rejected, dimension mismatch rejected |

---

## 3. Resolution of All 18 non-`[M14, M24]` `missing_bridge` Pairs

| Pair | M10 Owner | M10 Initial | M22 Resolution | Evidence / Proof |
|---|---|---|---|---|
| `[M13, M14]` | `M22` | `UNBOUND` | **`NATIVE_TESTED`** | `B01_bridge_M13_M14`: `CollectiveModel::to_ode_problem` solved natively by `vigilode_coupled::integrate_coupled_observed` vs `CollectiveRodas5pWorkspace` (`linf_diff = 3.16e-12`) |
| `[M15, M19]` | `M22` | `UNBOUND` | **`NATIVE_TESTED`** | `B02_bridge_M15_M19`: `CartesianLaplacian` exact propagator $T=(I-\Delta t L)^{-1}$ certified by `retro_temporal` CRT (`err < 1e-14`) + eigenmode certified by `retro_green` |
| `[M15, M20]` | `M22` | `UNBOUND` | **`NATIVE_TESTED`** | `B03_bridge_M15_M20`: `SeparableStages` FFT propagator certified by `retro_temporal` CRT + native `vigilode::spatial::adaptive_stage` directly consuming `retro_portfolio::Portfolio` |
| `[M15, M21]` | `M22` | `UNBOUND` | **`NATIVE_TESTED`** | `B04_bridge_M15_M21`: `retro_green` continuous physical diffusion endpoint certified by `SpatialAdjointWorkspace::certify_into` with goal enclosed |
| `[M13, M16]` | `M22` | `UNBOUND` | **`UNBOUND`** | `B05_boundary_M13_M16`: `FourierModel` sealed to 2-mode resonant leaf $|a|^2+2|b|^2=9/16$; no `CollectiveModel` adapter |
| `[M16, M19]` | `M22` | `UNBOUND` | **`UNBOUND`** | `B06_boundary_M16_M19`: `FourierModel` sealed to constant-norm leaf; parabolic `CartesianLaplacian` strictly decays $\|u\|^2$, no `MolOperator` adapter |
| `[M16, M20]` | `M22` | `UNBOUND` | **`UNBOUND`** | `B07_boundary_M16_M20`: `FourierModel` sealed to 2-mode resonant leaf; no `SeparableStages` / `SeparableImexLinear` adapter |
| `[M16, M21]` | `M22` | `UNBOUND` | **`UNBOUND`** | `B08_boundary_M16_M21`: `FourierModel` sealed to 2-mode resonant leaf; no `SpatialAdjointWorkspace` adapter |
| `[M07, M18]` | `M20` | `TYPE_REJECTED` | **`TYPE_REJECTED`** | `B09_reject_M07_M18` + `O13`: Concrete singular mass $M=\mathrm{diag}(1,0)$ has $\det(M)=0$, `direct_solve(M,b)` fails, no explicit $A=M^{-1}J$ for polynomial relation $P(A)=0$ (`R_TYPE_M18_M07`) |
| `[M08, M18]` | `M20` | `TYPE_REJECTED` | **`TYPE_REJECTED`** | `B10_reject_M08_M18` + `O13`: Concrete singular mass $M=\mathrm{diag}(1,0)$ has $\det(M)=0$, no explicit generator $A=M^{-1}J$ for $\varphi_k(hA)$ (`R_TYPE_M18_M08`) |
| `[M16, M18]` | `M20` | `TYPE_REJECTED` | **`TYPE_REJECTED`** | `B11_reject_M16_M18` + `O13`: Concrete singular mass $M=\mathrm{diag}(1,0)$ incompatible with explicit Volterra integral $y(t)=y_0+\int f$ (`R_TYPE_M18_M16`) |
| `[M19, M24]` | `M23` | `TYPE_REJECTED` | **`TYPE_REJECTED`** | `R_TYPE_M24_SPATIAL`: `vigilode-hybrid` certificates strictly bind sealed 1D reflecting-path ODE, never arbitrary `M19` meshes |
| `[M20, M24]` | `M23` | `TYPE_REJECTED` | **`TYPE_REJECTED`** | `R_TYPE_M24_SPATIAL`: `vigilode-hybrid` certificates incompatible with `M20` separable PDE operators |
| `[M21, M24]` | `M23` | `TYPE_REJECTED` | **`TYPE_REJECTED`** | `R_TYPE_M24_SPATIAL`: `vigilode-hybrid` certificates incompatible with `M21` spatial adjoint operators |
| `[M06, M24]` | `M23` | `UNBOUND` | **`UNBOUND`** | `U2_UNWIRED_M24_KERNEL`: companion crate `vigilode-hybrid` (MSRV 1.99.0 vs host 1.94.1) has zero adapter for `M06` |
| `[M07, M24]` | `M23` | `UNBOUND` | **`UNBOUND`** | `U1_ZERO_ACTIVE_MODULE` + separate companion crate: zero adapter for `M07` |
| `[M08, M24]` | `M23` | `UNBOUND` | **`UNBOUND`** | `U2_UNWIRED_M24_KERNEL`: separate companion crate has zero adapter for `M08` |
| `[M16, M24]` | `M23` | `UNBOUND` | **`UNBOUND`** | `U1_ZERO_ACTIVE_MODULE` + sealed 2-mode leaf: zero adapter for `M16` |

*(The 19th pair `[M14, M24]` is explicitly excluded as `M23`-owned `PENDING`.)*

---

## 4. Classification of All `5,140` `M22`-Owned Masks (`0 PENDING`)

- **Initial M10 counts**: `NATIVE_TESTED = 1`, `PENDING = 69`, `UNBOUND = 5,070`, `TYPE_REJECTED = 0`.
- **Final M22 counts** (`m22_masks_5140_classified.jsonl.gz`, SHA-256 `f00ed1893566ce5e8c41f64b158cda9ebf409e1b0b66866ea93fc507c03687d3`):
  - `NATIVE_TESTED`: **`66`** (`1` re-verified `coupled_trace`, `61` promoted from `PENDING` across `chart_packet` [4], `coupled_trace` [3], `dae_mol` non-M11 [8], `generic_jvp` [6], `mol_separable` [16], `spatial_adjoint` [24], and `4` promoted from `UNBOUND` `missing_bridge` `[M13,M14]`, `[M15,M19]`, `[M15,M20]`, `[M15,M21]`).
  - `UNBOUND`: **`5,074`** (`5,066` confirmed `UNBOUND` multi-module combinations + `8` `dae_mol` masks with `M11` honestly resolved from `PENDING -> UNBOUND`).
  - `PENDING`: **`0`**.
  - `TYPE_REJECTED`: `0` (all `TYPE_REJECTED` masks belong to `M20` or `M23`).

---

## 5. Claim Boundaries (What M22 Does and Does NOT Claim)

- **Claims Supported**: Mathematical accuracy, conservation, outward interval enclosure, ablation behavior, and negative-control fault detection of all 14 compiled structured domains (`M05..M16`, `M18..M21`); native execution of 4 new bridges and 61 pending masks; honest `UNBOUND`/`TYPE_REJECTED` boundaries; bitwise determinism; 608/608 frozen file integrity.
- **Claims Explicitly NOT Made**: No wall-clock speedup claim, no G0 benchmark promotion, no production default change, no `0.3.0-exp.2` release authorization, no holdout/confirmatory inspection (`OQ-6` locked), and no execution credit for feature-gated modules (`retro-dictionary`, `polynomial-events`, `structured`).
