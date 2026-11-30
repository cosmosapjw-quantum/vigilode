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

Code delta against the parent: 20 files under `crates/`, 3737 insertions, 21 deletions, of which 820
inserted lines in `src/` (`git diff --numstat`; an earlier text of this record said 841) and the rest in
tests and examples. With node UC-C6 (below): 23 files, 4363 insertions, 23 deletions, 893 inserted
lines in `src/`.

## Stage 6. Unit and contract validation

| Binary | Result | What it pins |
|---|---|---|
| `rodas5p-core` `resolvent_transport_contracts` | 8 passed | formulas; transport against a direct solve within `kappa^(m+1)`; relaxed contraction where the unrelaxed iteration diverges; drift bound; term count; complex shift; scratch and error paths |
| `rodas5p-integrators` `uc_lagged_cayley_contracts` | 9 passed | `Unit` is the registered driver bit for bit; refusals; accounting identities; end-point error and step ratio; zero extra terms equal `Cayley` bit for bit; the three criteria of B1's gate for two transport terms, and the registered driver still failing the first |
| `rodas5p-integrators` `uc_sparse_lu_client_contracts` | 4 passed | coloured products equal single-column products bit for bit; a client run takes the steps of the dense driver in 2D and 3D; counters; refusals |
| `vigilode` `uc_registry_method_params` | 8 passed | defaults are the shipped adapters; every stage policy, the separable solver and the relaxations through the registry equal their direct entry bit for bit; refusals with the direct entry's reason and no callback; general surface and ranking refuse a stage declaration |
| regression, `vigilode` | 122 passed, 0 failed, 3 ignored in 11 binaries | `unified_frontend_contracts` 31, `registry_contracts` 5, `portfolio` 5, `banded_stage_policy` 3, `matrix_free_portfolio` 2, `spatial_separable` 11, `default_path_golden` 11, `unified_router_contracts` 36, `unified_production_solver_contracts` 6, `unified_method_capabilities` 6, `unified_method_sessions` 6 |
| regression, `rodas5p-integrators` | 23 passed, 0 failed, 4 ignored | `b1_lagged_contracts` 5, `b1b_gmres_contracts` 8, `b1c_staleness_contracts` 6, `b1d_resolvent_contracts` 4 |
| after node UC-C6, all of the above again | `vigilode` 130 passed, 0 failed, 3 ignored in 12 binaries; `rodas5p-integrators` 37 passed, 4 ignored in 6 binaries; `rodas5p-core` 17 passed in 4 binaries | the final code of the branch; `uc_sparse_lu_client_contracts` has 5 tests and `uc_sparse_lu_path_contracts` 4 |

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
| `examples/uc_sparse_factor_rates` at small sizes | `UC_K2_SPARSE_RATES_SMALL.jsonl` | the ratio on the library's selection of the LU path, two runs (node UC-C6) |
| `rodas5p-core` `examples/uc_sparse_lu_paths` | `UC_K2B_LU_PATHS_2D.jsonl`, `UC_K2B_LU_PATHS_3D.jsonl` | each numeric path of the sparse LU forced, and the library's selection (node UC-C6) |
| `vigilode` `examples/uc_grid_routes` with `UC_ONLY_SPARSE` | `UC_C6_SPARSE_PATHS.jsonl`, `UC_C6_SUMMARY.json` | the sparse client on the two paths, end to end (node UC-C6) |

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
- After node UC-C6 the same two checks were repeated on the 23 changed files: no lint diagnostic in
  any of them (the library targets still carry 8, 67 and 28 warnings in files of the parent), and 21 of
  23 pass the format check, with the same two crate roots differing in lines of the parent only.

## Stage 10. Reproducibility closeout

Commands, commits, file list, verdicts and open items: `RUN.json`. Decision for every code node: keep
on the research branch, opt-in, unqualified; no merge into the default branch and no release.

---

## Node UC-C6: numeric path of the sparse LU (added after the closeout above)

The ten stages for one more code node. It came out of an audit of this record's own numbers: the
committed 2D file of K2 held a factorization-to-solve ratio of 69 at 2500 unknowns that the text had
left out (`THEORY.md`, Addendum A).

1. **Contract.** No existing entry point changes a bit. The path of the LU is stated by the caller
   through new entry points; the existing ones keep the library's selection.
2. **Baseline.** `sparse_direct_contract` (2) and `production_audit_sparse` (3) of `rodas5p-core` and
   `uc_sparse_lu_client_contracts` (4) pass before the change.
3. **Localization.** `SparseDirectSolver::try_new_symbolic` passes `LuSymbolicParams::default()`.
   faer 0.24.4 selects the supernodal path when `flops / nnz > 40` in `factorize_symbolic_lu`.
   `SparseDirectSolver` is used in `src/` by the sparse stage client only.
4. **Design.** `enum SparseLuPath { LibraryDefault, Simplicial, Supernodal }`;
   `SparseDirectSolver::try_new_symbolic_with_path` and `path()`;
   `SparseLuStageClient::with_path` and `lu_path()`. `try_new_symbolic` and `new` delegate with
   `LibraryDefault`, which passes the default parameters unchanged. Rejected: changing the default of
   the client to the supernodal path. It is the faster path on every grid measured, but nothing was
   measured on other patterns, and the recorded runs of UC-C5 would no longer be reproduced by `new`.
5. **Patch.** `rodas5p-core/src/sparse_direct.rs` (+54, -1), `rodas5p-core/src/lib.rs` (one export),
   `stage_clients/sparse_lu.rs` (+20, -2), `stage_clients/mod.rs` (one export); example
   `rodas5p-core/examples/uc_sparse_lu_paths.rs`; one more arm and the variable `UC_ONLY_SPARSE` in
   `vigilode/examples/uc_grid_routes.rs`.
6. **Contract validation.** `rodas5p-core` `uc_sparse_lu_path_contracts`: 4 passed (the default path
   is the existing constructor bit for bit in 2D and 3D on both sides of the library's switch; at 144
   unknowns the library's selection equals the simplicial path bit for bit and the supernodal path is
   another elimination with the same solution to 1e-12; both forced paths factor, solve and
   refactorize on one symbolic analysis; validation and the refusal of a solve without a factorization
   do not depend on the path). `uc_sparse_lu_client_contracts`: 5 passed, one of them new (a run on
   any path takes the steps and charges the counters of the library's selection; the states agree to
   1e-6 tolerance units; `LibraryDefault` equals `new` bit for bit). `sparse_direct_contract` 2 and
   `production_audit_sparse` 3 pass unchanged; `resolvent_transport_contracts` 8 and
   `uc_lagged_cayley_contracts` 9 pass after the change.
7. **Numerical validation.** `UC_K2B_LU_PATHS_*.jsonl` (kernel level, two runs) and
   `UC_C6_SPARSE_PATHS.jsonl` (end to end, two runs), summarized by `scripts/c6_summarize.py` in
   `UC_C6_SUMMARY.json`. Solve errors of both paths against a known solution: at most 7.1e-14.
8. **Scientific validation.** The path changes the order of the elimination, not the method: steps,
   rejections, counters and end-point error are equal in every pair of runs.
9. **Review.** Mutation checks, each applied, run and reverted: the two forced paths swapped in the
   core mapping (1 of 4 core tests fails); the existing constructor delegating with the supernodal
   path (1 of 4 fails); the client ignoring the stated path (1 of 5 client tests fails). Not done:
   independent review. The control sizes, where both arms run the same path, bound the timing noise
   at about 20 percent.
10. **Closeout.** Opt-in; the client's default is unchanged. Open: the rule for a default path
    (UC-P1, owner decision OD-7), which needs patterns that are not grids.
