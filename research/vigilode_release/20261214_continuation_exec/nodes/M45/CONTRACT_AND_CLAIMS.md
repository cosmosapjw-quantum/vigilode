# M45 — Catalog 32/256 Pilot, Rule-Proved Partition Manifests, Native Smoke & 4-Cell Coevolution (`frontier`)

## R1–R10 / C1–C10 Summary
- **Catalog 32-Row Schema & 256-Row Pilot Benchmark**:
  - `typed` (`20,650,245` questions, `256` shards): `256` rows in `0.452018s` (`566.35 rows/s`, compression `5.281x`, projected `1.86 GiB` gzipped).
  - `powerset` (`2,960,130,048` questions, `4096` shards): `256` rows in `0.448304s` (`571.04 rows/s`, projected `370.06 GiB` gzipped).
  - Overlap (`6995` distinct optional bitsets, `19,746,885` pairs) is explicitly disclosed and **NEVER summed**.
- **Exact Mutually Exclusive Reconciliation (`0` duplicates, `0` omissions)**:
  - `typed` (`20,650,245`) = `TYPE_REJECTED (1,462,314)` + `PROVED_EQUIVALENT (44,496)` + `UNBOUND (18,897,162)` + `NATIVE_TESTED (22)` + `PENDING (246,251)`.
  - Both-side boundary probe `E_EQ_01` (`exact_exit=false, poly_degree=1`) verified **bit-identical state & identical counters** across varied inert polynomial sub-axes.
  - Zero optimality claimed on `PENDING` powerset/typed budget; resumable shard/cursor manifest recorded.
- **Native Smoke & 4-Cell Coevolution Cross-Play**:
  - `advisor.py --native` verified `6` native jobs on an independent fresh 48D nonautonomous coupled damped-wave development panel (`0` holdout/confirmatory access).
  - Separated evaluator-only change (`Cell 3 - Cell 1`, solver unchanged) from pure solver gain (`Cell 4 - Cell 3`: `8.431x` JVP reduction with `0` route flips, $I_{AB} = 1.984187$).

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| `typed` (`20,650,245`) and `powerset` (`2,960,130,048`) 32/256 pilots measured with exact conservation (`0` omissions/duplicates) and no forbidden stream summation | `implementation_verified` | `frontier.json#catalog_32_256_pilots`, `#resumable_partition_manifest` |
| Equivalence reduction `E_EQ_01` verified bit-identically on both sides of the boundary; type-rejection boundaries refused | `implementation_verified` | `frontier.json#both_side_boundary_probes` |
| 4-cell coevolution cross-play on independent fresh 48D dev panel separates evaluator change from `8.431x` pure solver JVP gain | `implementation_verified` | `frontier.json#coevolution_4cell_crossplay_fresh_dev_panel` |
