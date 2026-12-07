# PREREGISTRATION — Node RL-N12 (New Benchmark Runner `VIGILODE-ADV-BENCH-R2-20261207`)

- **Node:** `RL-N12` (order index 4 of 18, `VIGILODE-REFEREE-EXEC-20261207`)
- **Authority:** Owner decision `OD-R4` (`"새 벤치마크 실행기 작성"`) + `Q7` proposal approved verbatim (`2026-12-07T18:19:43+09:00`).
- **New Benchmark Identity (`Q7(a)`):**
  - Runner directory: `benchmarks/adversarial_r2/`
  - Output unit directory: `research/vigilode_release/20261207_adversarial_r2/`
  - Unit ID: `VIGILODE-ADV-BENCH-R2-20261207`
- **Governance (unchanged):**
  `official_release = "HOLD"`, `original_G0_achieved = false`, `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`, `external_wins_substitute_for_G0 = false`.

## 1. Lineage Scan & Prior Verdicts

| Source | Prior Verdict | Relevance to RL-N12 |
|---|---|---|
| `research/referee_loop_20261207/AUDIT.json` `RL-A1` | `T` (tested) | Frozen `rust_runner/src/arms_vigilode.rs::work_from_stats` summed `direct_solve_calls + linear_solves`, double-counting direct linear solves (18 vs 9 per step). Fixed in R2 (`B5`/`D-05`): single `linear_solves = c.linear_solves` plus explicit 5-ecosystem counter mapping table. |
| `research/referee_loop_20261207/AUDIT.json` `RL-A3` | `T` (tested) | Frozen Rust `C1/C2` recomputed `sin`/`cos` per grid point per RHS/Jac call while Julia and Fortran hoisted them (`2.0x–2.3x` confound). Fixed in R2 (`B3`/`B7`): hoisted coefficients by default, with `--legacy-unhoisted-c1c2` parity switch. |
| `research/referee_loop_20261207/AUDIT.json` `RL-A2, RL-A4, RL-A5, RL-A6` | `T` (tested) | Registered opt-in variants (`RL-N2`: `mass-fast`, `sparse-direct-dense`, `matrix-free-column-tested-fast-kernels`) must run in `L2_structured` (`Q7(b)`), never `L1_blackbox`. |
| `research/vigilode_release/20261206_adversarial_bench/PROTOCOL_MANIFEST.json` | Frozen (`VIGILODE-ADV-BENCH-20261206`) | Preserved byte-identical (`B2`/`D-01`). R2 retains `2 warmup + 7 repeats`, cyclic ecosystem rotation, `1T` `taskset -c 2`, `parity_tolerance = 1e-12`, and two-gate independent audit (`B10`/`D-08`). |
| `research/vigilode_release/20261206_adversarial_bench/REPORT_KO.md` / status block | Frozen | `vigilode_rodas5p_prepared_sparse` was `UNSUPPORTED` in alloc mode; R2 covers it (`B8`/`D-06`). |
| `research/LEDGER.jsonl` `L-0005`, `L-0006` | `INCONCLUSIVE` | Unfrozen/unpreregistered benchmark or package checks cannot claim speed; R2 keeps `timing_authority = "diagnostic_only"`. |

## 2. Arms, Corpus, and Thresholds

- **Frozen read-only trees (`B2`/`D-01`):** `benchmarks/adversarial_v03_exp2`, `research/vigilode_release/20261206_adversarial_bench`, `crates/vigilode-bench` — SHA-256 tree manifests verified byte-identical before and after.
- **Model value parity (`B4`/`D-03`):** `f(y0)` and `J(y0)` (or `J(y0) v`) across `Rust`, `C`, `Fortran`, `Julia`, `Python` agree to `<= 1e-12` (`REPO_PRECEDENT`, frozen `PROTOCOL_MANIFEST.json::parity_tolerance`).
- **Model cost bound (`B3`/`D-04`, `Q7(c)`):** isolated `ns/rhs` and `ns/jac_or_jvp` measured across all 5 ecosystems; cells whose cross-ecosystem cost ratio exceeds `1.25x` are flagged and excluded from league summaries. Threshold class: `ANALOGY` / provisional (`Q7(c)` analogy with `lens_a_max_err_ratio = 1.25`); numbers are reported transparently without claiming an ungrounded speed `PASS`.
- **Frozen-arm state reproduction (`D-02`):** representative frozen arms across Suites A, B, C, D, E rerun in R2 match frozen `RAW_RUNS.jsonl` states to `<= 1e-12` (`REPO_PRECEDENT`).
- **Counter correctness (`B5`/`D-05`):** `linear_solves == stats.counters.linear_solves` on every VigilODE arm (exact 0.5× of frozen double-counted count on direct arms); full 5-ecosystem counter mapping table committed in `PROTOCOL_MANIFEST_R2.json`.
- **League assignment (`B6`, `Q7(b)`):** `vigilode_reg_mass_fast`, `vigilode_reg_sparse_dense`, `vigilode_reg_mf_column_tested_fast` run in `L2_structured` via `MethodRegistry`.
- **Library builders (`B7`):** `adv_r2_runner::builders` exports problem builders for Suites A–E including MOL.
- **Allocation mode (`B8`/`D-06`):** `rust_bench_alloc` executes `vigilode_rodas5p_prepared_sparse` reporting prewarmed hot-loop allocations separately from one-time setup.
- **Host record (`B9`/`D-07`):** every block records `/proc/loadavg` plus `/proc/stat` busy-% on pinned core `2` and SMT sibling `14`.
- **Independent Audit (`B10`/`D-08`):** Gate 1 (pre-run) and Gate 2 (post-run) by an independent read-only reviewer subagent that did not author `benchmarks/adversarial_r2/`.
- **Kill criterion:** none (`PLAN.json`).
