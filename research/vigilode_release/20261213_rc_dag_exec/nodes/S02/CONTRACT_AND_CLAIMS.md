# Node S02 — 증거 계측 교정 (Evidence & Measurement Harness Hardening + Numerical Counterexamples)

- **Node ID**: `S02` (`mode: dev`, `deps: ["S01"]`, `artifact: evidence`, `attempt_cap: 3`)
- **MAJOR Owner-Review Flag**: `MAJOR-S02-PREDICATE` (preserved in `OWNER_REVIEW_QUEUE`; parent `20261213_rc_mass_cost/verify.py` stays immutable while all 8 newly discovered predicate gaps are closed in `20261213_rc_dag_exec/harness/hardened_verify.py`).

## R1–R10 / C1–C10 Contract Correspondence

| Stage | Scope in `S02` | Evidence / Verification |
|---|---|---|
| R1–R2 | Formalize the 8 synthetic mutation blind spots in parent individual predicates (`negative_position`, `cpu`, `truncated_state`, `NaN`, `finite_rewrite`, `reorder`, `duplicated_oracle`, `false_error`) and 8 IEEE-754/MassDenseLu numerical counterexamples. | `hardened_verify.py`, `evidence.json` |
| R3–R6 | Exact `Fraction` oracle for `2^-1022` ties-to-even (`2^-1075` deficit), `2^-1021` `NORMAL_FAST_FLOOR`, `(1+2^-52)(1-2^-52)=1-2^-104` vs rounded `1.0`, and `±2^600 * 2^500` exact cancellation `0`. | `hardened_verify.py#verify_exact_arithmetic_identities` |
| R7–R10 | Specify phase-separated clock discipline (`sum(disjoint_phases_ns) <= total_ns`) and compile-input provenance binding (`fixtures/rodas5p_coefficients_snapshot.json`, `Cargo.lock`, `Cargo.toml`). | `hardened_verify.py` (`NC19`, `NC20`) |
| C1–C4 | Port all 10 original + 8 new `audit_parent.py` + 2 provenance/clock negative controls (20/20) into `harness/hardened_verify.py`; add permanent Cargo integration test `crates/vigilode/tests/rc_dag_s02_numerical_contracts.rs` covering all 8 Section 4 counterexamples. | `rc_dag_s02_numerical_contracts.rs`, `s02_hardened_verify.json` |
| C5–C7 | Execute isolated `private_checks.rs` replay (`5 passed; 0 failed`), run `cargo test --locked --offline -p vigilode --test rc_dag_s02_numerical_contracts`, confirm frozen `check.sh` still exits 0 (0 edits to 608 pinned files). | `raw_manifest.json`, `validation.json` |
| C8–C10 | No timing speedup claimed; verify `cargo fmt --check`, self-review, commit, record `S02 PASS` in external ledger while preserving `MAJOR-S02-PREDICATE` for owner review before `OQ6`. | `review.json`, ledger `00002.json` |

## Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| `u=nextafter(0.5,0)`, `scale=2^-1021`: `u*scale == 2^-1022` in binary64 while exact deficit is `2^-1075`, proving necessity of `NORMAL_FAST_FLOOR = 2^-1021`. | `derived` | `hardened_verify.py`, `private_checks.rs` |
| `(1+2^-52)(1-2^-52) = 1 - 2^-104` in $\mathbb{R}$ vs `1.0` in binary64. | `derived` | `hardened_verify.py`, `private_checks.rs` |
| `±2^600 * 2^500` overflows binary64 while exact scaled residual is `0` with `RowDenom::Scaled{mant:1.0, exp:1101}`. | `derived` + `implementation_verified` | `private_checks.rs`, `rc_dag_s02_numerical_contracts.rs` |
| Hardened verifier rejects 20/20 synthetic mutations (10 original + 8 `audit_parent.py` + 2 provenance/clock). | `implementation_verified` | `s02_hardened_verify.json` |
| Later-row `AssemblyNonFinite` takes priority over earlier-row `ZeroPencilRow` uniformly across `n ∈ {2, 64, 65, 180}`, with strict factor invalidation and clean post-refactor recovery. | `implementation_verified` | `rc_dag_s02_numerical_contracts.rs`, `private_checks.rs` |
| `ORC-7` off-diagonal singleton triggers `EliminationMultiplierLoss` at factor and `ComponentwiseResidualExceeded` at post-solve when factored cleanly. | `implementation_verified` | `rc_dag_s02_numerical_contracts.rs`, `private_checks.rs` |
| Parent `RC-MASS-COST` predicate gap (`MAJOR-S02-PREDICATE`) requires explicit owner review before `OQ6`. | `unresolved` | Queued in `OWNER_REVIEW_QUEUE` |
