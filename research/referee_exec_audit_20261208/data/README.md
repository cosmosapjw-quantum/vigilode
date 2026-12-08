# data/ — evidence of the audit of 2026-12-08

Every file here was produced outside the audited unit and changes nothing in it. Hashes are checked by
`../verify_audit.py`.

| File | Produced where | What it is |
|---|---|---|
| `cusp1d_as_committed_harness.jsonl` | container, rustc 1.97.0 stable, profile measurement | `cusp1d_audit` without arguments: the RHS closure returns `Ok` even when its output is non-finite, as RL-N16's facade arm does. All five arms stop at t = 2e-4 with `CallbackFailed`. |
| `cusp1d_recoverable_callback.jsonl` | same binary, argument `recoverable` | Same problem; a non-finite output is returned as `CallbackError::Recoverable`, as the facade's callback contract asks. All five arms succeed (547 accepted, 306 rejected). |
| `container_test_subset.txt` | container, rustc 1.97.0 stable, `RUST_TEST_THREADS=1` | 23 targeted test binaries: 151 passed, 0 failed, 5 ignored (ignores predate the exec run). |
| `host_suite_receipt_0aa5022f.json` | owner host, rustc 1.94.1, unit discipline | Full labelled suite at the audited head; byte copy of the host's `.work/audit_suite_receipt.json` (sha256 `0f1b8186…`). `node_id` inside is a constant of the suite script. |
| `host_audit_progress.log` | owner host | Timeline of the host run (verifiers, clippy, fmt, suite); byte copy (sha256 `a2221c66…`). |
| `host_audit_exec.sh` | owner host | The script that produced the two files above; byte copy (sha256 `5d3cf0cd…`). |
| `host_lint_summary.json` | built from the host's clippy/fmt logs | Per-crate clippy and fmt results, the 84-error baseline and the 10 new lint locations. Raw logs are not committed; their hashes are. |
| `reproductions.json` | — | RL-N16 rerun (byte-identical), RL-N11 verdict recompute (byte-identical), RL-N2 recompute, suite and subset runs. |
| `derived_numbers.json` | Claude Science compute cell over the committed records | Ratios quoted in `../AUDIT.json` and `../REPORT_KO.md` (cusp1d JVP ratios, L2Coupled vs P1, RL-N3 per-cell ratios). |

The binary that produced the two cusp1d files is committed with this unit:
`benchmarks/referee_20261207/runner/src/bin/cusp1d_audit.rs`. To rerun:

```
cd benchmarks/referee_20261207/runner
cargo run --locked --profile measurement --bin cusp1d_audit                 # as committed harness
cargo run --locked --profile measurement --bin cusp1d_audit -- recoverable  # contract honoured
```
