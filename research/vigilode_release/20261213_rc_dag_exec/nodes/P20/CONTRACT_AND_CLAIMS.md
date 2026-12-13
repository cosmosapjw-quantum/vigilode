# Node P20 — 공간 통합 회귀 (Spatial Integration Regression, 58 Adjoint Contracts & C5 n=400/800)

- **Node ID**: `P20` (`mode: dev`, `deps: ["P10", "P11", "P12"]`, `artifact: spatial`, `attempt_cap: 3`)
- **Release Posture**: `0.3.0-exp.2 HOLD`, `OQ-6 LOCKED`, zero unauthorized scope shrinkage (`0` frozen `r=1` failures closed by `r=2`).

## R1–R10 / C1–C10 Contract Correspondence

| Stage | Scope in `P20` | Evidence / Verification |
|---|---|---|
| R1–R4 | Unify `P10` (`c1` `FAIL_PRESERVED`), `P11` (`c7` `FAIL_PRESERVED`), `P12` (`c2` `FAIL_PRESERVED`) with opt-in `r=2` SBP/FV4 (`mol_v2_r2_contracts`), line preconditioner/stage client, transport, geometry, release MOL, separable/upwind/diffusion spatial suites, 58 `spatial_adjoint_contracts`, and `c5` `n=400, 800` Fisher crossover. | `spatial.json` |
| R5–R10 | Explicitly separate opt-in `r=2` PASS (`13/13`) from frozen `r=1` `FAIL_PRESERVED` (`c1`, `c7`, `c2`) and disclose `c5 n=800` unpreconditioned GMRES(600) exhaustion (`0/5` MF arms vs `dense COMPLETE_OK`) without substituting `r=2` or hiding solver failures behind outer exit 0. | `spatial.json`, `validation.json` |
| C1–C6 | Execute 10 Cargo integration test suites under `--profile measurement` (`107` active tests passed, `0` failed, incl. `58/58` `spatial_adjoint_contracts` in `345.75s` and `13/13` `mol_v2_r2_contracts` in `1.13s`). | `raw_manifest.json` |
| C7–C8 | Execute `c5_profiled_sharded_runner` (`n=400`, `n=800`, unmodified Fisher workload) recording terminal-state counts (`COMPLETE_OK` vs `GMRES_EXHAUSTED`) and refusal of unfair winner comparisons when MF arms fail. | `c5_n400.json`, `c5_n800.json` |
| C9–C10 | Verify zero edits to frozen `r=1` tests/operators and `INPUTS.sha256` (`check.sh` exit 0); commit & record `P20 PASS` in external ledger. | `review.json` |

## Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| Opt-in `mol_v2_r2_contracts` (`13/13`), line preconditioner/stage client (`4/4`), transport (`4/4`), geometry (`5/5`), release MOL (`1/1`), diffusion (`7/7`), separable (`11/11` active), upwind (`4/4` active) all pass under `--profile measurement`. | `implementation_verified` | `P20` Cargo logs |
| All `58/58` `spatial_adjoint_contracts` pass under `--profile measurement` (`0` failed, `0` timed out, `0` external holdout file access). | `implementation_verified` | `spatial_adjoint_contracts.log` |
| Frozen `r=1` failures (`c1`, `c7`, `c2`) remain `FAIL_PRESERVED` and are NOT closed by `r=2` opt-in. | `implementation_verified` | `P10`, `P11`, `P12`, `spatial.json` |
| `c5` `n=400` completes all 6 arms (`COMPLETE_OK`), whereas `c5` `n=800` reproduces unpreconditioned `GMRES_EXHAUSTED` on all 5 matrix-free arms vs `dense` `COMPLETE_OK` (`winner_comparison_refusal_reason` enforced). | `implementation_verified` | `c5_n400.json`, `c5_n800.json` |
| `c5 n=800` unpreconditioned GMRES(600) exhaustion and `r=1` MOL `c1/c7/c2` remain open spatial blockers awaiting owner architecture decision. | `unresolved` | Preserved in `spatial.json` & `OWNER_REVIEW_QUEUE` |
