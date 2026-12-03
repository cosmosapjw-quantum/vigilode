# Execution handoff
Read RDI_SSOT.json, RDI_SSOT.md, DAG.json, VALIDATION.md, CORPUS.json and selected
node contract. Use actual remote commit, not stale inherited DUAL/FRG pointers.
Run python3 tools/vigilode_rdi.py status; choose one ready node unless owner
explicitly authorizes parallel wave. R1–R10 then C1–C10; no auto next execution.
Independent branches from required predecessor(s), separate worktrees/targets,
serialized timing windows. Coordinator owns state. For a join use exact
published predecessor refs and only compatible patches; no forced merge.
Result under research/vigilode_rdi/ID/RESULT.json with node,outcome,consumed_nodes,
stages (all 20 status/evidence),ports (exact declared keys; available path+sha256
or unavailable reason), scope, limitations, actual_commands. Publish result
branch research/vigilode-rdi-ID-lowercase-20261203 and readback; coordinator
records via tools/vigilode_rdi.py record ID --commit SHA. H0 is on coordinator
itself. Keep earlier graph immutable. Every node preserves reproducible backup,
cleans only verified superseded worktrees and reports next ready. No release.
