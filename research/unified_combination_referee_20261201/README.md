# Unified-combination referee run, 2026-12-01

Parent: `research/v0.3-frg-plan-20261130` at `f16a45f7`. Branch:
`research/unified-combination-referee-20261201`. Nothing here is a release, a default route or a
change of the root SSOT.

| File | Content |
|---|---|
| `REPORT_KO.md` | Referee report (Korean): verdicts, strengths, fatal and major weaknesses, priorities, what was not done |
| `THEORY.md` | Ten theory stages: contract, evidence with sources, claim audit, hypotheses, review, theorem T1 with proofs, tests and results, decisions, formalization, closeout |
| `CODING.md` | Ten coding stages for the five code nodes |
| `PREREGISTRATION.md` | Protocols of UC-C2, UC-C3 and UC-N3-local, each committed before its native run |
| `NEXT_PLAN.json` | Follow-up plan: 15 nodes with dependencies, files, steps, acceptance and kill criteria; 7 owner decisions |
| `CODING_AGENT_KO.txt` | Prompt for a coding agent that executes the plan |
| `CAPABILITY_MATRIX.json` | 28 capability units over the module inventory, 24 combination pairs, shortlist |
| `NEGATIVE_RECYCLE.json` | 15 negative results with a changed experiment for each and what was done about it |
| `NEGATIVE_INDEX.json` | The 92 ledger rows that are not PASS |
| `LINEAGE.json` | 190 pull requests, 468 branches, the chain to the head |
| `RUN.json` | Environment, commits, commands, test counts, verdicts, artifact hashes, deviations |
| `scripts/` | Inventory and table builders; the emulation laboratory `rowlab.py` with experiments E1, E3 to E7; summaries |
| `results/` | Native outputs (`UC_*`), emulation outputs (`E*`), module inventory, logs |

Verdicts in one place:

| Node | Kind | Verdict |
|---|---|---|
| UC-C1 transport kernel (theorem T1) | proof and contract tests | holds |
| UC-C2 Cayley relaxation of the lagged driver | preregistered count gate | FAIL (0.525, 0.561 against 0.4) |
| UC-C3 transported preconditioner | preregistered count gate | PASS (0.300, 0.193); wall time 8 to 14 times the protected driver on the gate cases |
| UC-N3-local dense cost diagnostic | preregistered | REFUTED at n = 600 (1.71 to 2.81) |
| UC-C4 registry parameters | contract tests | holds; no default changed |
| UC-C5 sparse direct stage client | contract tests and route comparison | fastest route in 2D; second to the matrix-free policy P2 in 3D |
| UC-C6 numeric path of the sparse LU (added after the closeout) | contract tests, kernel and end-to-end measurements | the supernodal path is 1.35 to 3.3 times faster end to end where the library selects the simplicial one (2D, 576 to 6400 unknowns); default unchanged |
| Correction of the record | `THEORY.md` Addenda A and B, `REPORT_KO.md` section 8 | "no configuration reaches a threshold" is withdrawn; emulation ratios are restated at interpolated error (`results/MATCHED_ERROR_SUMMARY.json`); the decisions stand on a restated basis |
| E3 to E7 | emulations | W5 tables: order reduction on stiff nonlinear problems; a stale-step factor works for W-methods on the parabolic problem; low-rank remainder and cost-aware refresh ruled out |

Reproduce a native result (stable toolchain shown; use the pinned one where it installs):

    export RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR=/tmp/vigilode-target
    cargo test  --locked -p rodas5p-core        --profile measurement --test resolvent_transport_contracts
    cargo test  --locked -p rodas5p-integrators --profile measurement --test uc_lagged_cayley_contracts --test uc_sparse_lu_client_contracts
    cargo test  --locked -p vigilode            --profile measurement --test uc_registry_method_params
    cargo run   --locked -p rodas5p-integrators --profile measurement --example uc_lagged_relaxation
    cargo run   --locked -p rodas5p-integrators --profile measurement --example uc_dense_cost_model -- 600 1
    cargo run   --locked -p rodas5p-integrators --profile measurement --example uc_sparse_factor_rates -- 3 12 16 24 32
    cargo run   --locked -p vigilode            --profile measurement --example uc_grid_routes -- 2 96 1e-4 1e-6
    cargo test  --locked -p rodas5p-core        --profile measurement --test uc_sparse_lu_path_contracts
    cargo run   --locked -p rodas5p-core        --profile measurement --example uc_sparse_lu_paths -- 2 48 80 96
    UC_ONLY_SPARSE=1 cargo run --locked -p vigilode --profile measurement --example uc_grid_routes -- 2 80 1e-4 1e-6
    python3 -I scripts/c6_summarize.py results && python3 -I scripts/regime_thresholds.py results
    python3 -I scripts/matched_error.py results

Emulations need Python 3 with NumPy and SciPy: `python3 scripts/e7_stale_scaled_w.py out.json`.
