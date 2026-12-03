# Production-default retention: precise scope

Read-only review of the existing public entry points in the coordinator source. This records what the proposed final decision can mean; it does not select a new global method or change any route.

**Recommended decision:** `KEEP_EXISTING_PRODUCTION_DEFAULT`, `ARCHIVE_K1_RESEARCH_ONLY`, `production_default_changed=false`, `release_created=false`.

The accurate prose is: **Retain the existing solver and routing behavior of each production API; do not promote K1 into a production default.** `Tier::Protected` is an execution contract tier, not a universal method-selection function.

| Public surface | Actual call path and meaning | Source |
|---|---|---|
| `Rodas5p::solve` | Calls `solve_observed_bounded` with shipped matrix-free and banded stage policies. The provider, structure, mass and output request select an existing dense, banded, matrix-free or sequential RODAS5P driver. Calling this particular facade does select the RODAS5P method family. | `crates/vigilode/src/solve.rs`, public solve near 339, plan construction near 1588–1640, routed call near 1874; documented route table in `crates/vigilode/src/lib.rs` near 47–61 |
| `Options::default` | `rtol=1e-6`, scalar `atol=1e-9`, `h0=1e-3`, `max_steps=100000`, `dense_output=false`, `InteriorError::WFilteredEnforce`, `Tier::Protected`. These are options, not an independent solver factory. | `crates/vigilode/src/options.rs`, `impl Default` near 125–139 |
| `PreparedSparseCache::solve` | Explicitly calls `Rodas5p::solve_prepared_sparse` using its owned sparse client, reclaiming and resetting numeric state afterward. The V2 sparse RODAS control uses this explicit API. | `crates/vigilode/src/routing_a2.rs`, near 220–244 |
| `AutomaticOde::solve` | A separately invoked RHS-first pilot chooses between DOPRI and an authorized RODAS route using observed work. Its default policy forbids derivative fallback, disallows matrix-free and callback replay, and limits dense dimension to 64. | `crates/vigilode/src/automatic.rs`, near 22–69 |
| `ProductionSolver::solve` | Requires an explicit `ProductionConfig`, validates the provider contract, then calls `SwitchingSolver::solve`. `ProductionConfig` has no `Default` implementation. `rhs_only` forbids derivatives; `selective_jvp` requires supplied JVP permissions and declared replay safety. | `crates/vigilode/src/production.rs`, config/factories near 19–127 and solve near 325–333 |

It is therefore valid to say “the existing protected RODAS5P driver family remains the `Rodas5p` facade's behavior.” It is inaccurate to say that every VigilODE production entry point, or every use of `Tier::Protected`, universally selects RODAS5P. No evidence from the RDI benchmark changes the explicit API choice, provider permissions or production configuration.
