# M44 — Algebraic Validity Filters, Rational Sequential Partitions & Cross-Grammar Mutations (`mutations`)

## R1–R10 / C1–C10 Summary
- **GARK Cross-Coupling Counterexample (`SEARCH_KO.md` §3)**: Explicitly constructed two individually order-2 methods (`(b^E)^T A^E 1 = 1/2`, `(b^I)^T A^I 1 = 1/2`) whose cross terms equal `(b^E)^T A^I 1 = 1` and `(b^I)^T A^E 1 = 1/4`, verifying exact rational rejection (`0` false positives).
- **G2 (`186`) & RDI (`4`) Regression Preservation**: Verified all 4 RDI blind spots (`color-balanced`, `embedded`, `dense-interior`, `compose-blind-spots`) and G2 perturbations (`A76_0`, `A76_999/1000`, `A76_1001/1000`) with **`0` false positives**.
- **Deduplicated Rational Sequential Partitions**: Enumerated `88` unique positive rational partitions over denominators `{3,4,6,8}`, lengths `1..4` (`4584` `{D,R,A}` sequences with reserved homogeneous `DDD/RRR/AAA` controls at identical partitions) and verified `80` native multi-regime runs (constant, zero-split, backward `dt < 0`, noncommuting linear, nonlinear stiff; max error `2.776e-11`).
- **Cross-Grammar Candidates Promoted to `M45`/`M46`**:
  - `frg_current_w_exact_exit_false_proj16_poly1`: eliminates `exact_exit=true` linear-residual floor on `osc_stiff_coupled_64@1e-8` (`err = 2.466e-09`, `steps = 167` vs `projection_only_poly1` `err = 7.362e-10`, `steps = 167`).
  - `composite_portfolio_v2_deterministic`: **`0 / 20` route flips** and **`0 / 20` bit mismatches** across repeated solves.

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| GARK cross-coupling `(1, 1/4)` counterexample rejected by exact rational filter despite individual order-2 | `derived` + `implementation_verified` | `mutations.json#gark_cross_coupling_misuse_counterexample` |
| All 4 RDI blind spots and G2 perturbations rejected with `0` false positives | `derived` + `implementation_verified` | `mutations.json#g2_and_rdi_regression_suite` |
| `88` deduplicated rational partitions enumerated and `80` native multi-regime runs verified | `implementation_verified` | `mutations.json#native_sequential_partition_verification` |
| `frg_current_w_exact_exit_false_proj16_poly1` & `composite_portfolio_v2_deterministic` eliminate `osc_stiff@1e-8` floor and wall-clock route flips (`0/20`) | `implementation_verified` | `mutations.json#cross_grammar_refinement_candidates` |
