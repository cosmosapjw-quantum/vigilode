# M46 — 10-Arm G0 Development Rehearsal Under Frozen M41 Rules (`candidate`)

- **Governance**: `original_G0_achieved = false`, `timing_authority = diagnostic_only`, `0.3.0-exp.2 HOLD`, `OQ-6 LOCKED` (`0` confirmation/holdout files used), frozen `M41` rule digest `e39d1c215e467be0c0fee26a9ba7d7600eec14fee47f638e3faa064ce700e755`, dual-family reference agreement floor `6.889e-14`.
- **Execution**: Un-instrumented 10-arm Williams balanced rotation (`5` blocks × `3` reps) on `taskset -c 0` (sibling `CPU 12`, `busy_pre = 83.8384%`, `busy_post = 22.9167%`, `host_multitenant_contention_disclosed = True`) over all 11 development regular ODE problems (`9` core 3×3 + `2` expensive-PC).
- **Witness & Determinism Integrity**: `0` non-composite witness mismatches (confirming **`0` route flips** on `composite_portfolio_v2_deterministic`, contrasted with `4` live-timer route flips on legacy `composite_portfolio_abstention` under multi-tenant CPU jitter!).
- **Coarse Fixed-Step Stiff Disclosure (`M41` G5 Alignment)**: `g3_composite_proj8_poly1` achieves both `0/81` adaptive overlap exceedances AND `4/4` stiff fixed-step convergence, whereas `frg_default` achieves `0/81` adaptive overlap exceedances and `4/4` classical orders but `2/4` coarse fixed-step stiff convergence (`stiff_nl_coupled_24/64` unconverged). Expensive-PC speedups below are raw-tolerance medians (with `< 1%` peak error parity across all RODAS5P arms verified in `candidate.json`).

## 10-Arm G0 Rehearsal Table (Development Only; `diagnostic_only` timing)
| Candidate | G5 Class / Stiff (Conv) | G6 Med Speedup | G7 Hist Geomean | G7 PtMax (Exc/81) | Expensive-PC Raw-Tol Speedup | M41 Adjudication |
|---|---|---:|---:|---|---|---|
| `protected_jf_rodas5p` | 4.9994 / 2.0455 (4/4) | 1.0x | 1.0 | 1.0 (0/81) | {'stiff_expensive_pc_64': 1.0, 'stiff_expensive_pc_128': 1.0} | `BASELINE_COMPARATOR` |
| `frg_default` | 4.9994 / 2.0455 (2/4) | 14.3468x | 1.044526 | 1.155132 (0/81) | {'stiff_expensive_pc_64': 7.0971, 'stiff_expensive_pc_128': 9.599} | `UNQUALIFIED_GENERIC_G0_DEV_PASS` |
| `frg_current_w_002a8c19` | 4.9981 / 2.0455 (4/4) | 16.5193x | 1.00761 | 1.027301 (0/81) | {'stiff_expensive_pc_64': 7.3826, 'stiff_expensive_pc_128': 9.3969} | `DIAGNOSTIC_CORNER_FALSIFIED_DEFAULT` |
| `frg_current_w_projection_only_poly1` | 4.9962 / 2.0455 (4/4) | 13.2101x | 1.169355 | 2.329832 (6/81) | {'stiff_expensive_pc_64': 7.9975, 'stiff_expensive_pc_128': 9.4002} | `REGIME_CONDITIONAL_DEV_PASS_POINTWISE_EXCEEDED` |
| `low_depth_row_row54s6d5` | 4.9629 / 0.5962 (4/4) | 9.551x | 3.100622 | 4.978619 (81/81) | {'stiff_expensive_pc_64': 5.905, 'stiff_expensive_pc_128': 6.8076} | `REGIME_SPECIALIZED_LOW_DEPTH_MISS_G7` |
| `g3_composite_proj8_poly1` | 4.9993 / 2.0455 (4/4) | 11.1078x | 1.000035 | 1.000127 (0/81) | {'stiff_expensive_pc_64': 6.8838, 'stiff_expensive_pc_128': 8.4465} | `UNQUALIFIED_GENERIC_G0_DEV_PASS` |
| `composite_portfolio_abstention` | 4.995 / 2.0455 (4/4) | 13.7653x | 1.169355 | 2.329832 (6/81) | {'stiff_expensive_pc_64': 2.9836, 'stiff_expensive_pc_128': 3.801} | `REGIME_CONDITIONAL_DEV_PASS_POINTWISE_EXCEEDED` |
| `frg_current_w_projection_only_poly1_no_pc` | 4.995 / 2.0455 (4/4) | 8.9741x | 1.156178 | 3.014789 (4/81) | {'stiff_expensive_pc_64': 3.0065, 'stiff_expensive_pc_128': 3.8501} | `REGIME_CONDITIONAL_DEV_PASS_POINTWISE_EXCEEDED` |
| `frg_current_w_exact_exit_false_proj16_poly1` | 4.995 / 2.0455 (4/4) | 12.8431x | 1.17019 | 2.470273 (6/81) | {'stiff_expensive_pc_64': 8.2542, 'stiff_expensive_pc_128': 10.0062} | `REGIME_CONDITIONAL_DEV_PASS_POINTWISE_EXCEEDED` |
| `composite_portfolio_v2_deterministic` | 4.995 / 2.0455 (4/4) | 13.5417x | 1.17019 | 2.470273 (6/81) | {'stiff_expensive_pc_64': 3.0313, 'stiff_expensive_pc_128': 3.7747} | `REGIME_CONDITIONAL_DEV_PASS_POINTWISE_EXCEEDED` |

## Claim Matrix
| Claim | Classification | Evidence |
|---|---|---|
| All 10 candidates evaluated on the same single-tree build (`a5aecab283`, crates `cef5ae9fac...`) with `0` confirmation data and honest multi-tenant load disclosure | `implementation_verified` (`diagnostic_only` timing) | `candidate.json#candidates_10arm_evaluation` |
| `composite_portfolio_v2_deterministic` achieves `0` route flips across all timed blocks (while legacy wall-clock `composite_portfolio_abstention` flips `4` times under host jitter) | `implementation_verified` | `candidate.json#witness_integrity`, `#candidates_10arm_evaluation` |
| `g3_composite_proj8_poly1` & `frg_default` achieve `0/81` pointwise G7 exceedance, strictly separated from regime-conditional `FrgCurrentW` arms, `low_depth_row_row54s6d5` (`depth=5`, fails G7), and `frg_current_w_002a8c19` (falsified default) | `implementation_verified` | `candidate.json#generic_vs_specialized_separation` |
| `original_G0_achieved` remains `false` pending owner `OQ-6` approval and post-OQ6 confirmation `V12` | `blocked` (governance) | `candidate.json` |
