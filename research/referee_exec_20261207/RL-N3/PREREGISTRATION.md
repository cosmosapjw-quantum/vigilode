# RL-N3 Preregistration — Reuse-Capable Stiff Leg: Variable-Order Sparse BDF with Jacobian & LU Reuse

- **Unit**: `VIGILODE-REFEREE-EXEC-20261207`
- **Node**: `RL-N3` (`order_index: 16` in `PLAN.json["order"]`)
- **Governance**: `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts
- **`L-0141` (`FAIL`)**: Lagging LU inside RODAS5P (`B1c-staleness` family) failed its HIRES gate (`0.588 > 0.4` factorizations/step, `75/210` checks unbounded); B1 RODAS5P-lagging family closed.
- **`docs/vigilode_vr3b_offline_w5_tableau_20261129`, `vr3c`, `vr3d`**: Order-5 W-methods required 10–13 stages and showed negative payoff in `VR3-D`.
- **Why variable-order sparse BDF with modified Newton has a different cost model**:
  - Unlike Rosenbrock/W-methods (which perform 8–13 linear solves per step and require fresh or high-stage-count linearizations), variable-order BDF (orders 1..=5) solves **one** nonlinear system per step (`y_{n+1} - y_pred - h * beta_0 * f(t_{n+1}, y_{n+1}) = 0`) with 1–3 chord-Newton iterations (1 RHS + 1 sparse triangular back-solve per iter).
  - Both the CPR-coloured sparse Jacobian `J` (typically 1–4 builds per IVP) AND the numeric sparse LU factorization `LU(I - gamma_lu * J)` (typically 10–25 factorizations per IVP) are reused across steps whenever contraction `theta < 0.3` and step-scale drift `0.8 <= (h * beta_0) / gamma_lu <= 1.25`.
  - Furthermore, on the `C4–C6` parameter-sweep reuse lens (`b_reuse_seq = [2.8, 2.9, 3.0, 3.1, 3.2]`), symbolic CSC pattern + CPR coloring + `SparseDirectSolver` symbolic LU are constructed ONCE and reused across all 5 solves.
- **Frozen external baselines (`20261206-adversarial-bench/raw_runs/RAW_RUNS.jsonl`)**:
  - `C4_brusselator_2d_sparse_n512`: `julia_fbdf_klu` (`1e-6`: `fac=18`, `4.72 ms`; `1e-8`: `fac=27`, `8.50 ms`), `julia_fbdf_klu_reuse` (`1e-6`: `fac=22`, `4.52 ms`; `1e-8`: `fac=34`, `7.76 ms`), `cvode_bdf_klu_reuse` (`1e-6`: `fac=12`, `6.53 ms`; `1e-8`: `fac=19`, `11.07 ms`), `vigilode_rodas5p_prepared_sparse` (`1e-6`: `fac=27`, `10.96 ms`; `1e-8`: `fac=55`, `22.42 ms`).
  - `C5_brusselator_2d_sparse_n2048`: `julia_fbdf_klu_reuse` (`1e-6`: `fac=25`, `45.27 ms`; `1e-8`: `fac=29`, `63.00 ms`), `cvode_bdf_klu_reuse` (`1e-6`: `fac=14`, `61.56 ms`; `1e-8`: `fac=20`, `100.54 ms`), `vigilode_rodas5p_prepared_sparse` (`1e-6`: `fac=29`, `70.33 ms`; `1e-8`: `fac=60`, `147.03 ms`).
  - `C6_brusselator_2d_sparse_n4096`: `julia_fbdf_klu_reuse` (`1e-6`: `fac=30`, `140.68 ms`; `1e-8`: `fac=33`, `185.47 ms`), `diffsol_bdf_sparse` (`1e-6`: `fac=14`, `139.77 ms`; `1e-8`: `fac=15`, `168.95 ms`), `vigilode_rodas5p_prepared_sparse` (`1e-6`: `fac=30`, `161.41 ms`; `1e-8`: `fac=63`, `344.44 ms`).

## 2. Scope & Invariants
- **New unpinned modules**:
  - `crates/rodas5p-integrators/src/stage_clients/sparse_bdf_reuse.rs` (exported from `stage_clients/mod.rs`)
  - `crates/vigilode/src/sparse_bdf_reuse.rs` (exported from `crates/vigilode/src/lib.rs`, full rustdocs)
- **Opt-in & default untouched (`I1`/`I2`)**: Zero changes to `Rodas5p::solve`, `GeneralOde`, or pinned files.

## 3. Verification, Acceptance & Kill Criteria (`PLAN.json` Revision 2)
- **Order verification**:
  - Stiff Prothero–Robinson convergence order `>= 3` (`~3..5`).
  - Lagged-Jacobian convergence order `>= 3` (with frozen/lagged Jacobian across steps).
  - **Kill #1**: Lagged-Jacobian order `< 3` -> `KILLED_NEGATIVE` (`N`).
- **C4–C6 reuse lens (`6` cells = 3 cases × `{1e-6, 1e-8}` across `b_reuse_seq = [2.8, 2.9, 3.0, 3.1, 3.2]`)**:
  - **Kill #2 (`UNGROUNDED`, `Q9`)**: Factorizations `> 2x` of `julia_fbdf_klu_reuse` (`C4`: `44`/`68`, `C5`: `50`/`58`, `C6`: `60`/`66`) -> `KILLED_NEGATIVE` (`N`).
  - **Provisional acceptance (`UNGROUNDED` 4-of-6 / `REPO_PRECEDENT` `<= 1.25x` matched-error ratio)**: Compare against frozen external best and same-process `vigilode_rodas5p_prepared_sparse` under `timing_authority = "diagnostic_only"`, reporting `NUMBERS_REPORTED_PROVISIONAL_THRESHOLD` if neither kill triggers.
