# Wave02 R1 — Calculable Research Question & Comparison Contract

- **Wave**: `W2` (`SHIFTED_STRUCTURE`, `KRYLOV_TRANSPORT`, `PHI_SOURCE`)
- **Central Question**: Holding the original `ARK4(3)6L[2]SA` stage equations (for `SHIFTED_STRUCTURE` and `KRYLOV_TRANSPORT`) or exact Variation-of-Constants exponential integral (for `PHI_SOURCE`) fixed, which concrete internal mechanism produces genuine, unconfounded, zero-allocation work/wall improvements under matched physical requested-time error?
- **Key `wave01` Carry-Forward Requirements**:
  1. Include an explicit unconfounded `KT-pooled-0` (`solve_gmres_into` + pre-sized `GmresWorkspace::with_ls_workspace()`, `recycle_dimension = 0`) control alongside the SSOT-mandated `KT-seed` (`solve_gmres` bypass) so physical basis/image transport is never confounded by workspace/per-column-QR churn.
  2. Use a half-decade train calibration grid (`11` `rtol` values) and deduplicate identical `(case, cand_arm, base_arm, cand_rtol, base_rtol)` matches before paired timing and `performance.jsonl`.
  3. Enforce `VG-1` zero hot-loop allocation tests across ALL 3 selected native implementations and full callback audit instrumentation across ALL arm families.
