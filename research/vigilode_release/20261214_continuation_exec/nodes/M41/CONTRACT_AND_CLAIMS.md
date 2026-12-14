# M41 — Historical M30/M40 Metric Reconstruction, G5/G7 Sensitivity & Frozen Pre-Confirmation Rules (`metrics`)

## R1–R10 / C1–C10 Summary
- **M30 Status Reproduction**: Independently verified `NATIVE_TESTED = 103`, `TYPE_REJECTED = 518`, `UNBOUND = 6694`, `PENDING = 0`, `TOTAL = 7315` across all 12 families, reconciling the `status` vs `final_status` check defect via `B01`.
- **M40 G7 Aggregation Sensitivity**: Reproduced `frg_current_w_projection_only_poly1` and `composite_portfolio_abstention` historical per-problem-max geomean `1.1693547703020357` vs pointwise max `2.3298322664651243` on `osc_stiff_coupled_64` (`1.2154e-9`) with `6 / 81` exceeded mesh points, contrasted with `0 / 81` exceeded for `g3_composite_proj8_poly1` (`1.000127`), `frg_default` (`1.155132`), and `frg_current_w_002a8c19` (`1.027301`).
- **G5 Classical vs Stiff Effective Order Decomposition**: Separated (1) algebraic stiff order reduction (`Row54S6D5` `PR_q2 = -6.74e-3 != 0`, slow-manifold order `0.60–2.93`, `81/81` exceeded), (2) Krylov `exact_exit=true` linear residual floor (`~1.22e-9` on `osc_stiff@1e-8`, cured by `exact_exit=false`), (3) dual-reference floor (`<= 6.89e-14`), and (4) implementation error (`0`).
- **Probe Nondeterminism**: Reproduced the `1 / 792` live probe route flip on `osc_stiff_coupled_24@1e-6` caused by wall-clock microsecond jitter, motivating deterministic contraction-benefit abstention in `M43/M44`.
- **Frozen Pre-Confirmation Rules**: Sealed canonical adjudication specification BEFORE opening confirmation data (`OQ-6 LOCKED`) with SHA-256 `e39d1c215e467be0c0fee26a9ba7d7600eec14fee47f638e3faa064ce700e755`.

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| Historical `M30` mask breakdown is exactly `103 / 518 / 6694 / 0` (`7315` total) | `implementation_verified` | `metrics.json#m30_status_reproduction` |
| `projection_only_poly1` G7 passes historical geomean (`1.1694 <= 1.20`) yet exceeds `1.20` on `6/81` mesh points (max `2.3298x` on `osc_stiff_coupled_64`) due to `exact_exit=true` `1.22e-9` residual floor | `numerically_checked` | `metrics.json#m40_g7_grid_reproduction` |
| `Row54S6D5` stiff slope collapse (`0.60–2.93`) stems from `PR_q2 != 0`, distinct from Krylov residual floor and `<= 6.89e-14` reference floor | `derived` + `numerically_checked` | `metrics.json#g5_classical_vs_stiff_order_decomposition` |
| Pre-confirmation G7 adjudication rules frozen (`e39d1c215e467be0...`) under `OQ-6 LOCKED` | `implementation_verified` | `metrics.json#frozen_preconfirmation_adjudication_rules` |
