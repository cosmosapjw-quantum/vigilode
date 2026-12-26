# `autosim-vigilode` (`VIGILODE-AUTOSIM-EVOLUTION-v1.0`)

Project-local typed evolutionary algorithm discovery, exact mathematical verification (`AS-G0..AS-G9`), SakanaAI/AutoSim `0.1.2` native `bwrap` integration adapter, and SQLite provenance harness for `cosmosapjw-quantum/vigilode`.

## Governance Boundaries
- **Strictly development-only**: `official_release = "0.3.0-exp.2 HOLD"`, `oq6_locked = true`, `production_default_changed = false`, `timing_authority = "diagnostic_only"`.
- **Shared CTXC / REC Isolation**: Never sends VigilODE data to `ctxc-web-autosim evaluate` (`REC W17 manufactured benchmark only`), never modifies `/home/cosmosapjw/.local/share/cosmo-autosim`, `/home/cosmosapjw/.local/opt/cosmo-autosim/0.1.2`, MCP settings, or REC SQLite databases.
- **Native AutoSim Route vs Offline Evolution**: Strictly tags every provenance row with `execution_route` (`sakana_autosim_0.1.2_native_kb` vs `offline_typed_evolution`), separating real native `autosim problem new` + `autosim run` (`bwrap` + `kb.sqlite`) executions from high-throughput offline typed evolutionary search.

## CLI Subcommands
```bash
PYTHONPATH=tools/autosim_vigilode:tools/mathharness_vigilode python3 -m autosim_vigilode.cli <cmd>
```
Supported subcommands:
- `inventory` — Verify 398+ Rust sources, 26 module groups (`M01..M26`), baselines, and non-summed search-space cardinalities.
- `validate` — Validate a typed candidate JSON against the 24-axis DSL schema and canonicalize its content-addressed ID.
- `enumerate` — Stream and partition typed (`20,650,245`) & powerset (`2,960,130,048`) spaces with exact equivalence and shard checkpoints.
- `propose` — Generate typed mutation / crossover proposals using all 15 operators.
- `evaluate` — Run exact algebraic (`AS-G0..AS-G3`), stability, oracle, and native Rust evaluation on one candidate.
- `evolve` — Execute multi-generation evolutionary search + native SakanaAI/AutoSim `0.1.2` runs (`Numerical`, `Closure`, `Discovery`) with SQLite resume support.
- `ablate` — Run factorial module-interaction ablations (`I_AB = log(C_AB C_0 / (C_A C_B))`).
- `replay` — Deterministic offline replay of stored SQLite provenance jobs & AutoSim native KBs.
- `verify` — Run independent verification + negative controls + 2x2 evaluator coevolution audit.
- `report` — Emit all packet summaries (`RESULT.json`, `PARETO.json`, `COVERAGE.json`, etc.).
- `resume` — Resume an interrupted evolutionary or shard run from SQLite checkpoints.

## Development evaluator v3

Use a new SQLite path for each study. Supply the actual source revision and compiler
via `--source-sha` and `--rustc-version`. The default `v3_fixed_suite` checks the
fixed Rust ABI before launch. Variants outside that binding are UNBOUND or fail the
earlier algebra gate. `native_processes_launched` counts launches including timeouts.
`sqlite_reuses` counts matching context reads. Neither counts unique algorithms.
Fixed-suite measurements cannot populate the matched-error Pareto front.
See `research/vigilode_release/20261226_convergence/AS.md` for the test procedure.
