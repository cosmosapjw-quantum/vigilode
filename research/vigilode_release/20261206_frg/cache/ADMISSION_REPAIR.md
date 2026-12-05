# Exact-grid admission repair — 2026-12-06

An independent review found a real defect in the first analyzer: two empty `records` arrays with `all_complete=true` could yield exit 0, semantic equality and zero cases. The pre-repair program is preserved as `analyze_cache_pairs_pre_admission_fix.py`. Empty observations are no longer an admissible experiment.

The repaired entry point requires `--plan` and `--campaign`. It accepts the parent's `vigilode.frg.completed-cache.paired-plan.v1` and `vigilode.cache-five-block-campaign.v1` schemas. The frozen five orders are AB, BA, AB, BA, AB. It requires all fourteen declared process records: two warmups, ten timing arms and two separate allocator arms. Every timing arm has the exact 144 keys from 2 routes × 2 dimensions × 3 query counts × 2 lift states × 3 technical iterations × 2 reuse states; warmup and allocator arms each have the corresponding 48 keys.

Admission checks every individual completion flag, finite state/sample bit representation, vector and sample-grid shape, final-time bits, work evidence and positive clocks. It rejects duplicate case keys, missing/extra rows, duplicate raw paths/content/file identities and duplicate binary-arm identities. It verifies the raw JSON digest/size, label and argv against the campaign receipt, then the actual binary digest/size, build-receipt digest, clean build result and source-manifest digest. The supplied plan bytes are bound to the receipt's `plan_sha256`. The analysis also records the digest of the campaign receipt itself.

These checks establish consistency of the declared complete input set and retained bytes. File hashes alone do not independently attest that a process was executed or that an ODE model is physically correct. Actual execution authority remains the preserved native command/campaign record. A synthetic test fixture must never be reported as a measured five-block campaign.

## Executed repair regressions

One predeclared Mathbox run used CPython 3.12.16, a 45-second wall cap, 30 CPU seconds, 512 MiB address-space cap and one core/thread. It completed in **1.774318 seconds, exit 0**, and the unmodified Mathbox manifest validator returned exit 0.

| Fixture | Expected result | Observed result |
|---|---|---|
| Complete synthetic fourteen-run control | Admit the finite valid representation | exit 0, 5 blocks, 48 comparison cells |
| Empty timing arm, with receipt hashes/count updated consistently | `EMPTY_RECORDS` | exit 2, `EMPTY_RECORDS` |
| One missing timing-grid row, with receipt hashes/count updated consistently | `MISSING_GRID_ROWS` | exit 2, `MISSING_GRID_ROWS` |
| Two timing arms reuse the same raw path, with receipt path/hash/argv updated | `DUPLICATE_ARM_PATH` | exit 2, `DUPLICATE_ARM_PATH` |

The positive control is deliberately synthetic. Its binaries are labeled non-executable dummy identities and its vectors/times are fabricated to test admission. No native solver benchmark was executed in this regression. For the two data mutations, digests and receipt counts were updated, so a stale-hash error cannot explain the observed rejection. For the duplicate arm, the common file remains hash-correct, and the path-uniqueness guard fires before interpreting its second label.

`computations/admission-001/evidence.json`, the four typed result files, raw stdout/stderr and `manifest.json` preserve the observed outcomes. `analyzer_admission_synthetic_inputs.zip` preserves the full 25,773,588-byte generated fixture tree in compressed form. Reproduction uses the two pinned Python scripts in a fresh directory with no existing `computations/admission-001` output, as required by their create-new policy.

Production Rust and solver thresholds were unchanged during this admission repair. A final claim of native full-grid/hash verification is permitted only after the real five-block campaign is supplied to this repaired analyzer.
