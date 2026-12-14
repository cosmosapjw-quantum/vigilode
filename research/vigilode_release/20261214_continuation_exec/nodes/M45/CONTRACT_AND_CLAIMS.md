# M45 — Catalog 32/256 Pilot, Rule-Proved Partition Manifests, Native Smoke & 4-Cell Coevolution (`frontier`)

## R1–R10 / C1–C10 Summary
- **Catalog 32-Row Schema & 256-Row Pilot Benchmark**:
  - `typed` (`20,650,245` questions, `256` shards): `256` rows in `0.42566s` (`601.42 rows/s`, compression `5.281x`, projected `1.86 GiB` gzipped).
  - `powerset` (`2,960,130,048` questions, `4096` shards): `256` rows in `0.435052s` (`588.44 rows/s`, projected `370.06 GiB` gzipped).
  - Overlap (`6995` distinct optional bitsets, `19,746,885` pairs) is explicitly disclosed and **NEVER summed**.
- **Exact Mutually Exclusive Question-ID Reconciliation (Strict Question-ID vs Execution-Job-ID Separation)**:
  - `typed` (`20,650,245`) = `TYPE_REJECTED (1,462,314)` + `PROVED_EQUIVALENT (44,496)` + `UNBOUND (18,897,162)` + `NATIVE_TESTED (3 distinct catalog-bound (mask_id, recipe_id) pairs)` + `PENDING (246,270)`.
  - Execution jobs (`22` across `M43=11`, `M44=5`, `M45=6`) are recorded strictly separately (`SEARCH_KO.md` §1.4–1.5 many-to-many relation, `0` duplicates on the question partition).
  - Both-side boundary probe `E_EQ_01` (`poly_degree=1`, inert `contraction_gate` across `432` recipes) verified **bit-identical state & identical counters**; zero optimality claimed on `PENDING` budget.
- **Native Smoke, True 2×2 Matched-Error Factorial $I_{AB}$ & 4-Cell Coevolution Cross-Play**:
  - `advisor.py --native` verified `6` native jobs on an independent fresh 48D nonautonomous coupled damped-wave development panel (`0` holdout/confirmatory access).
  - Executed the complete 4-corner 2×2 factorial on `Rodas5pMfFastWorkspace` (`FRG projection × DiagonalShiftPreconditioner`): `C00=(frg=off, pc=off)`, `C10=(frg=on, pc=off)`, `C01=(frg=off, pc=on)`, `C11=(frg=on, pc=on)` across `rtol in {1e-6, 1e-8, 1e-10}`, obtaining **matched same-error median $I_{AB} = -0.14071$** (and raw `rtol=1e-8` $I_{AB} = 0.042429$).
  - Separated evaluator-only change (`Cell 3 - Cell 1`, solver unchanged) from pure solver gain (`Cell 4 - Cell 3`: matched same-error median JVP ratio **`3.991x`**, raw `rtol=1e-8` JVP ratio `8.431x` with `pc_apps=2854` and error ratio `31.39x`, `0` route flips).

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| `typed` (`20,650,245`) and `powerset` (`2,960,130,048`) 32/256 pilots measured with exact conservation (`0` omissions/duplicates), explicit question-ID vs job-ID separation (`3` distinct catalog pairs vs `22` execution jobs), and no forbidden stream summation | `implementation_verified` | `frontier.json#catalog_32_256_pilots`, `#resumable_partition_manifest` |
| Equivalence reduction `E_EQ_01` (`432` inert `poly_degree=1` `contraction_gate` recipes) verified bit-identically on both sides; type-rejection boundaries refused | `implementation_verified` | `frontier.json#both_side_boundary_probes` |
| True 2×2 factorial (`FRG projection × DiagonalShift PC` on `Rodas5pMfFastWorkspace`) yields matched same-error median $I_{AB} = -0.14071$; 4-cell coevolution separates evaluator change from matched same-error `3.991x` JVP reduction (`0` route flips) | `implementation_verified` | `frontier.json#coevolution_4cell_crossplay_fresh_dev_panel` |
