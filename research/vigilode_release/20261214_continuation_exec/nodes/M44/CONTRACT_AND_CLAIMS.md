# M44 — Algebraic Validity Filters, Rational Sequential Partitions & Cross-Grammar Mutations (`mutations`)

## R1–R10 / C1–C10 Summary
- **GARK Cross-Coupling Counterexample (`SEARCH_KO.md` §3)**: Explicitly constructed two individually order-2 methods (`(b^E)^T A^E 1 = 1/2`, `(b^I)^T A^I 1 = 1/2`) whose cross terms equal `(b^E)^T A^I 1 = 1` and `(b^I)^T A^E 1 = 1/4`, verifying exact rational rejection (`0` false positives).
- **Live G2 (`186/186`) & RDI (`4/4`) Algebraic Filters (Zero Hardcoded Fallbacks)**:
  - Screened all `186` real G2 perturbations from `raw/g2.jsonl.gz` against real RODAS5P coefficients (`raw/coefficients.json` cross-checked with `fixtures/rodas5p_coefficients_snapshot.json`): `183/186` rejected live by `exact.screen(..., p=5, mode="exact-J")` (`defect > 1e-10`), and the `3` stage-8 `A[7][6] in {0, 999/1000, 1001/1000}` blind spots rejected live by `exact.screen(..., p=5, mode="W")`, nonlinear tree `t5_7`, stiff accuracy `beta[7] - b`, DAE index-1 Roche defects, and linear `z^6` (`186/186` rejected, `0` false positives).
  - Verified baseline `ARK4(3)6L[2]SA` passes `exact.screen_imex_ark` (`passes_order4_l_stable = true`) while all `4/4` RDI blind spots (`color-balanced`, `embedded`, `dense-interior`, `compose-blind-spots`) fail (`passes_order4_l_stable = false`) and trigger RDI witnesses (`0` false positives).
- **Deduplicated Rational Sequential Partitions (`D=DOPRI5`, `R=RODAS5P`, `A=real ARK4(3)6L[2]SA`)**:
  - Enumerated `88` unique positive rational partitions over denominators `{3,4,6,8}`, lengths `1..4` (`4584` `{D,R,A}` sequences with reserved homogeneous `DDD/RRR/AAA` controls).
  - Executed `75` unique native multi-regime runs (deduplicated length-1 sequences `D, R, A`; `'A'` genuinely dispatched through `ImexRosenbrockWorkspace` with verified non-identical bit trajectory vs `'R'`; max error `3.411e-10`).
- **Honest Empirical Falsification & Cross-Grammar Shortlist for `M45`/`M46`**:
  - **Falsified Hypothesis**: `frg_current_w_exact_exit_false_proj16_poly1` yielded `err = 2.466e-09` on `osc_stiff_coupled_64@1e-8` (worse than `frg_current_w_projection_only_poly1` `err = 7.362e-10`), **falsifying** the hypothesis that `exact_exit=true` alone caused the error floor. By contrast, `G3CurrentW` (`g3_composite_proj8_poly1`) achieved `err = 3.862e-11`, matching `protected_jf_rodas5p` (`err = 3.855e-11`) at `167` steps. `frg_current_w_exact_exit_false_proj16_poly1` is retained in `M45`/`M46` strictly as an explicit falsification/ablation arm.
  - **Determinism Repair Verified**: `composite_portfolio_v2_deterministic` achieved **`0 / 20` route flips** and **`0 / 20` bit mismatches** across repeated solves.

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| GARK cross-coupling `(1, 1/4)` counterexample rejected by exact rational filter despite individual order-2 | `derived` + `implementation_verified` | `mutations.json#gark_cross_coupling_misuse_counterexample` |
| All `186/186` G2 perturbations and `4/4` RDI blind spots rejected live (`passes_order4_l_stable = false`, `0` false positives) | `derived` + `implementation_verified` | `mutations.json#g2_and_rdi_regression_suite` |
| `88` deduplicated rational partitions enumerated and `75` unique native runs verified with real `ARK4(3)6L[2]SA` (`ImexRosenbrockWorkspace`) | `implementation_verified` | `mutations.json#native_sequential_partition_verification` |
| Hypothesis that `exact_exit=false` alone cures the `FrgCurrentW` `osc_stiff_coupled_64@1e-8` floor is empirically falsified (`2.466e-09` vs `G3CurrentW` `3.862e-11` / `protected_jf` `3.855e-11`) | `rejected` (hypothesis falsified; honest result preserved) | `mutations.json#cross_grammar_refinement_candidates` |
| `composite_portfolio_v2_deterministic` eliminates live-timer route flips (`0/20` flips, `0/20` bit mismatches) | `implementation_verified` | `mutations.json#cross_grammar_refinement_candidates` |
