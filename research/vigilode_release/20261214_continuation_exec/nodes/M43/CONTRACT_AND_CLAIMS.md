# M43 — Opt-In Native Consumer Bridges, Activation Counters & Leave-One-Out Ablations (`adapters`)

## R1–R10 / C1–C10 Summary
- **Solver Commit Separation**: All opt-in Rust consumer implementations (`crates/vigilode/src/composite_portfolio.rs`, `crates/vigilode/src/module_bridges.rs`, `crates/vigilode/src/lib.rs`, `crates/vigilode/tests/rc_dag_m43_portfolio_and_bridges.rs`) are committed in dedicated Solver Commit `a5aecab283b90dfe3716e65d79c729c12e7dff30` (`0` diff lines on `solve.rs` and `rodas5p_fast.rs`; `120/120` Epoch v3 pins intact; `0` Clippy warnings).
- **Native Evidence Interface (`advisor.py --native`)**: Executed `11` native consumer jobs covering representative bridge-level composite consumers across all 7 priority groups of `SEARCH_KO.md` §2 plus the 4 `CompositePortfolioWorkspace` routes, each with `active_calls > 0`, same-input before/after & leave-one-out ablations, and 4 distinct `<digest>.blob` artifacts (`binary`, `raw`, `ablation`, `counters`) verified by `advisor.py --native` (`native_records = 11`, exit `0`).
- **Explicit Debt Accounting & Scope Qualification**: The 7 priority bridges provide **representative bridge-level composite consumers** targeting the 7 `SEARCH_KO.md` §2 priority groups (`944` historical single-rule debt masks); they do **not** claim exhaustive direct wiring of every individual building-block struct across `crates/*/src/*.rs`. Individual unbound structs and the remaining `5,750` multi-blocker combinations remain explicitly classified as `UNBOUND` debt (never deleted or falsely credited).

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| Representative bridge-level composite consumers across all 7 `SEARCH_KO.md` §2 priority groups + 4 `CompositePortfolioWorkspace` candidates execute natively with `active_calls > 0` and verified leave-one-out ablations | `implementation_verified` | `adapters.json#native_jobs_tested`, `advisor.py --native` (`11` records) |
| `MINOR-J10-01` & `MINOR-J10-02` fixed and `CompositePortfolioV2Deterministic` verified with `0` route flips | `implementation_verified` | `rc_dag_m43_portfolio_and_bridges` PASS |
| Individual unbound building-block structs and remaining `5,750` multi-blocker combinations remain explicitly documented as `UNBOUND` debt | `unresolved` | `adapters.json#explicit_unimplemented_multi_blocker_debt` |
