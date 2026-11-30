# Coding record: unified-combination referee run, 2026-12-01

Ten stages per node, in the order of the research-code harness: contract, baseline, localization,
bounded design, minimal patch, unit and contract validation, numerical validation, scientific
validation, review, reproducibility closeout. Five nodes changed code. Parent: `f16a45f7`.

Environment: Linux x86-64, 2 cores, 7 GB; `RUSTUP_TOOLCHAIN=stable` (rustc 1.97.0), because the pinned
1.94.1 cannot be downloaded on this host; profile `measurement` (no LTO); Python 3.13 with NumPy and
SciPy for the emulations. `CARGO_TARGET_DIR` outside the repository.

## Stage 1. Contract (all nodes)

- No default route, no protected driver, no golden file, no fixture, no manifest and no ledger row
  changes. Every addition is opt-in.
- A new entry point with a "same as" relation to an existing one is tested for bit identity with it.
- A refusal that can be decided from declared facts is typed and precedes every callback.
- Repository style rules of the switcher task family are kept in `crates/*/src`: no `unsafe`, no
  `#[allow(`, no `todo!`, no `unwrap()`, no printing, no clock.
- A node that evaluates a gate is preregistered and committed before its native run
  (`PREREGISTRATION.md`; commits `9327781a`, `3ff26cec`, `f93e14ad`).

## Stage 2. Baseline

- `cargo build -p vigilode --profile measurement` at `f16a45f7`: success.
- Lagged test binaries at the parent (`b1_lagged_contracts`, `b1b_gmres_contracts`,
  `b1c_staleness_contracts`, `b1d_resolvent_contracts`, re-audit binaries): 24 passed, 0 failed,
  4 ignored.
- `cargo fmt --check` with the stable toolchain reports differences in files of the parent
  (`rodas5p-core/src/lib.rs`, `rodas5p-integrators/src/lib.rs`, five `mol_*` test files). They are not
  touched; files written by this run are checked one by one with `rustfmt --edition 2024 --check`.
- `python3 tools/validate_vigilode_v03_plan.py`: PASS before and after the changes.

## Stages 3 to 5. Localization, design and patch, by node

| Node | Where | Design | Rejected alternative |
|---|---|---|---|
| UC-C1 | new `rodas5p-core/src/resolvent_transport.rs` (226 lines), one `pub mod` line | A value type `CayleyTransport { omega, kappa, stored_shift }` with `new`, `from_steps`, `terms_for`, `contraction_with_drift`, `apply(terms, b, term, work, solve_stored)`; free functions for a complex target shift. The stored solve is a closure, so the kernel knows no storage format. | Extending `shared_shift_jet.rs`: its centering has the rate `|gamma - gamma0|/gamma0`, which is the unrelaxed one. |
| UC-C2 | `rodas5p_lagged.rs` | `enum LaggedRelaxation { Unit, Cayley, .. }` and a new entry `integrate_rodas5p_lagged_relaxed_observed`; the registered entry delegates with `Unit`. `Cayley` is refused outside the plain Richardson arm. | A field in `Rodas5pLaggedOptions`: a test builds that struct exhaustively, so a field would break it. |
| UC-C3 | `rodas5p_lagged.rs` | Variant `CayleyTransport { terms }` (at most 8), one method `precondition` that all stage solves of the arm go through; every stored-factor application is charged. | Transport inside the GMRES arm: left for a node of its own. |
| UC-C4 | `vigilode/src/selection/{frontend,adapters}.rs`, `selection.rs`, `unified/mod.rs` | Three fields in `MethodParams` (`stages`, `separable`, `lagged_relaxation`), a pure `rodas5p_stage_refusal`, route qualification `ImplementedUnqualified` for a candidate stage solver, `ExplicitChoiceOnly` under the general surface and the ranking. No catalog entry changes. | New variant labels in the catalog: would change the catalog version; left to an owner decision. |
| UC-C5 | `stage_clients/sparse_lu.rs` (was one line) | `SparseLuStageClient` over `assembly::SparsityPattern`: Jacobian from one JVP per colour group, `SparseDirectSolver` with one symbolic analysis, uncovered rows checked for an exact zero. | A sparse back end inside `AssemblyStageClient`: that client builds the Jacobian by finite differences and owns threading; the sparse client needs neither. |

Code delta against the parent: 20 files under `crates/`, 3737 insertions, 21 deletions, of which 841
inserted lines in `src/` and the rest in tests and examples.

## Stage 6. Unit and contract validation

| Binary | Result | What it pins |
|---|---|---|
| `rodas5p-core` `resolvent_transport_contracts` | 8 passed | formulas; transport against a direct solve within `kappa^(m+1)`; relaxed contraction where the unrelaxed iteration diverges; drift bound; term count; complex shift; scratch and error paths |
| `rodas5p-integrators` `uc_lagged_cayley_contracts` | 9 passed | `Unit` is the registered driver bit for bit; refusals; accounting identities; end-point error and step ratio; zero extra terms equal `Cayley` bit for bit; the three criteria of B1's gate for two transport terms, and the registered driver still failing the first |
| `rodas5p-integrators` `uc_sparse_lu_client_contracts` | 4 passed | coloured products equal single-column products bit for bit; a client run takes the steps of the dense driver in 2D and 3D; counters; refusals |
| `vigilode` `uc_registry_method_params` | 8 passed | defaults are the shipped adapters; every stage policy, the separable solver and the relaxations through the registry equal their direct entry bit for bit; refusals with the direct entry's reason and no callback; general surface and ranking refuse a stage declaration |
| regression, `vigilode` | 122 passed, 0 failed, 3 ignored in 11 binaries | `unified_frontend_contracts` 31, `registry_contracts` 5, `portfolio` 5, `banded_stage_policy` 3, `matrix_free_portfolio` 2, `spatial_separable` 11, `default_path_golden` 11, `unified_router_contracts` 36, `unified_production_solver_contracts` 6, `unified_method_capabilities` 6, `unified_method_sessions` 6 |
| regression, `rodas5p-integrators` | 23 passed, 0 failed, 4 ignored | `b1_lagged_contracts` 5, `b1b_gmres_contracts` 8, `b1c_staleness_contracts` 6, `b1d_resolvent_contracts` 4 |

Not run: the full `vigilode` suite (10 to 20 minutes with the pinned profile), the workspace suite,
`--all-features`, and the 317 integrator test files other than the ones listed.

## Stage 7. Numerical validation

Native executables, output under `results/`:

| Executable | Output | Role |
|---|---|---|
| `examples/uc_lagged_relaxation` | `UC_C2_NATIVE.jsonl`, `UC_C3_NATIVE.jsonl` | counts of the lagged arms on HIRES, Brusselator (n = 100, 400), Robertson at rtol 1e-4, 1e-6, 1e-8 |
| `examples/uc_dense_cost_model` | `UC_N3_LOCAL_n300.jsonl`, `UC_N3_LOCAL_n600.jsonl` | the same arms on a full Jacobian with wall time |
| `examples/uc_kernel_rates` | `UC_K1_KERNEL_RATES.jsonl` | elimination, solve and product rates |
| `examples/uc_sparse_factor_rates` | `UC_K2_SPARSE_RATES_2D.jsonl`, `UC_K2_SPARSE_RATES_3D.jsonl` | sparse LU against its solve |
| `vigilode` `examples/uc_grid_routes` | `UC_C5_ROUTES_2D.jsonl`, `UC_C5_ROUTES_3D.jsonl` | four stage linear algebra routes on one problem |

Counts are deterministic and were reproduced by the contract tests where a test asserts them. Wall
times are single runs or medians of three, on a shared two-core host.

## Stage 8. Scientific validation

- **Identity with the method.** A lagged arm solves the RODAS5P stage equations to a stage tolerance.
  For the relaxed arms the accepted steps stay within 1.2 percent of the protected driver's and the
  end-point error within a factor 0.75 to 1.13 of it on the gate cases (`UC_C3_NATIVE.jsonl`); the
  registered arm has the factor 1.59 on HIRES.
- **Same method, different elimination.** The four routes of `uc_grid_routes` take the same number of
  accepted steps and report the same end-point error to three digits wherever none of them rejects a
  step for a linear-solve failure. The sparse client and the dense driver agree step for step.
- **Limits.** `h = h_p` gives `omega = 1`, `kappa = 0`, one stored solve (tested). Zero transport
  terms give the Cayley arm bit for bit (tested). A dissipative Jacobian gives a contraction below
  `|kappa|` (E1); a non-dissipative one does not, and the driver's refresh rules take over (E5).
- **Pattern safety.** A dependence the pattern does not declare is detected when its row is not
  covered by the colour group; the undetectable case is stated in the module documentation.

## Stage 9. Review

- Mutation checks, each applied, run and reverted: `omega` with the two shifts swapped (4 of 8 kernel
  tests fail); transport terms ignored in the driver (2 of 9 lagged tests fail); stage policy and
  relaxation ignored by the adapters and the separable refusal dropped (5 of 8 registry tests fail).
- One expectation of a new test was wrong and was corrected against the code, not the reverse: a JVP
  problem with dense output is refused by the capability query itself, so the registry returns that
  reason; the test now requires the registry's reason to equal the direct entry's.
- **Not done:** review by a reviewer who did not write the code.
- Lint: `cargo clippy --locked --profile measurement --no-deps` (clippy 0.1.97, stable toolchain) on
  the three library targets and on the tests and examples of this run, without `-D warnings`. No
  diagnostic lies in any of the 20 files written or changed by this run. The library targets carry
  8, 67 and 28 warnings (`rodas5p-core`, `rodas5p-integrators`, `vigilode`) in files of the parent, so
  `-D warnings` fails on the parent under this toolchain. The lint was not run with the pinned
  toolchain, which cannot be installed here.
- Format: 18 of the 20 files pass `rustfmt --edition 2024 --check`. The two crate roots (`lib.rs` of
  `rodas5p-core` and of `rodas5p-integrators`) report differences only in lines of the parent (order
  of the `frg_*` module declarations and one re-export list), none in a line added by this run.

## Stage 10. Reproducibility closeout

Commands, commits, file list, verdicts and open items: `RUN.json`. Decision for every code node: keep
on the research branch, opt-in, unqualified; no merge into the default branch and no release.
