# V2 — adversarial work–precision, corrected frozen H2 observer

## Decision

The finite V2 evaluation is complete. The frozen candidate is not promoted to a new integrated or default solver. It remains an explicitly scoped fixed-L K1 kernel combined with existing ARK43, with its original legal domain unchanged. This conclusion is about the evaluated candidate, grid and corpora; it is not an impossibility theorem for transport or all future solvers. Original G0 is unchanged and no original-G0 PASS is claimed.

## Source and material correction

The core candidate is source `b3522ac3fc9e72c213e883e52099519c9e662078`. Corrected measured native observation source is `00366d6a1e9f4ede2567b2ea27e5a1390f10dbc3`, binary SHA256 `deedef50a7f7f74d275e126cfc43646185a4ccd03f4395d2c8e7ecee5853139a`. Six library/dependency pins and seven original source pins were authenticated. The new evaluation harness initially called an endpoint-clipping observer for K1/reset/ARK43; this violated the frozen H2 dense-observation path. The repair changed only this adapter to endpoint-only integration followed by native cubic dense evaluation. No candidate parameter or case changed.

All 900 affected native rows were measured again. All 1420 unaffected numerical control paths and 900 external schedule entries were reused with original measurement-source provenance. Their calibration timings come from the original native executable, while every final paired native role uses the corrected executable. The separate single-sample frontier therefore does not assert identical whole-executable bytes. The old complete calibration and unfinished 7804-row timing campaign remain in OBSERVATION_CLIPPED, with original raw bytes and executable retained; they are excluded from final candidate claims. Their unexecuted follow-up witness/replacement plans were cancelled. The old 57 unretained FFTW repeat vectors remain an explicit archival limitation, without contaminating the corrected ledger.

The actual H01 regression distinguishes these semantics: corrected native [0,T] integration has 8 segments and 0 interior boundary hits, versus 10 interior clips previously. At rtol 1e-4 its full dense error is 6.308082292818054e-4, whereas the clipped experiment's 1.374399897999723e-7 was a different observation result. Independent review authenticated all 789 complete affected trajectories as using endpoint-only native integration, 0 interior boundary hits and 0 output clips. Exact initial state, requested clock, terminal completion and full-vector norms were independently rechecked.

## Coverage and failures

The canonical calibration has 3220 scheduled rows and 2427 verified successes, with dispositions `{"incomplete": 60, "not_run_adapter": 450, "success": 2427, "timeout": 6, "unsupported": 277}`. All 20 references satisfy their empirical proxy gates. Frozen K1 covers 20/30 new and 28/30 historical error-ceiling cells; unsupported H06/H10 remain in the new denominator. Strict selection admits 308/600 target/comparator cells represented by 282 distinct parameter pairs. The new and historical cohorts each have 10 cases and 3 targets; targets sharing a selected pair are correlated aliases, not independent experiments.

Failure taxonomy: `{"declared_fixed_L_permission": 142, "external_backend_applicability": 135, "external_inner_3s_censor": 6, "missing_model_adapter": 450, "numerical_nonfinite_fixed_step": 4, "step_or_attempt_budget": 56}`. Four coarse ADV-1 SBDF3 states are nonfinite; step/attempt budget failures are separate. No OOM is asserted. Missing external adapters are not mathematical unsupported cases.

## Repeated strict-matched timing

Ratios are candidate/control; values above 1 mean the candidate is slower. The main estimate balances cases, then targets within a case. The table separately reports the median of per-case target medians. Bootstrap 10000 draws, seed 20261203, resamples cases and paired blocks, preserving shared-target aliases and independently resampling repeated case occurrences. All intervals have diagnostic authority because the host and SMT sibling were not exclusively isolated.

| Cohort | Control | Cases /10 | Strict cells /30 | Case-balanced ratio [95% bootstrap CI] | Median of case medians | Worst cell |
|---|---|---:|---:|---:|---:|---:|
| new | ark43 | 8 | 20 | 1.8902 [0.97275, 3.345] | 2.6092 | 7.8933 |
| new | ark548 | 7 | 13 | 2.2275 [0.87568, 5.0729] | 4.7524 | 7.3158 |
| new | composite | 6 | 13 | 2.4502 [1.4542, 4.0072] | 3.1755 | 4.9714 |
| new | dopri5 | 4 | 10 | 5.7445 [1.3787, 23.822] | 10.218 | 37.929 |
| new | reset | 8 | 20 | 1.0485 [0.93545, 1.1392] | 1.0795 | 1.3655 |
| new | rodas | 7 | 17 | 5.1381 [1.3042, 28.41] | 6.9996 | 434.04 |
| new | sbdf3 | 7 | 13 | 0.86545 [0.52107, 1.6518] | 0.79068 | 7.4225 |
| new | sundials_ark436_spgmr | 0 | 0 | unavailable | unavailable | unavailable |
| new | sundials_ark548_fftw | 0 | 0 | unavailable | unavailable | unavailable |
| new | sundials_ark548_klu | 0 | 0 | unavailable | unavailable | unavailable |
| historical | ark43 | 10 | 28 | 9.9353 [6.0479, 17.589] | 10.623 | 87.987 |
| historical | ark548 | 10 | 20 | 12.935 [8.0828, 22.084] | 13.508 | 88.35 |
| historical | composite | 7 | 18 | 2.6094 [0.90988, 7.6399] | 1.495 | 42.14 |
| historical | dopri5 | 9 | 20 | 2.7986 [1.3, 6.4569] | 1.6441 | 33.94 |
| historical | reset | 10 | 28 | 1.043 [0.92798, 1.1227] | 1.102 | 1.2909 |
| historical | rodas | 9 | 18 | 4.758 [1.2492, 20.898] | 3.2085 | 408.38 |
| historical | sbdf3 | 10 | 22 | 9.4835 [4.3555, 21.719] | 11.447 | 173.66 |
| historical | sundials_ark436_spgmr | 5 | 10 | 0.44906 [0.31788, 0.63109] | 0.4746 | 1.2049 |
| historical | sundials_ark548_fftw | 6 | 15 | 1.1101 [0.60977, 2.0395] | 1.2609 | 6.1517 |
| historical | sundials_ark548_klu | 10 | 23 | 1.6051 [0.78011, 3.4478] | 1.3572 | 16.975 |

The same-backend aggregate estimates are close to unity and both confidence intervals cross unity; these data do not resolve an aggregate transport speedup. The candidate does have a scoped diagnostic advantage over historical SUNDIALS-SPGMR (ratio about0.449 on10/30 target cells), and some individual/native-control comparisons favor it. Those positive subsets are preserved rather than erased by the negative promotion decision. The strongest observed native error-ceiling frontier and original G0 qualification remain separate questions.

The corrected ledger contains 10152 calls, 282/282complete parameter pairs, 3 warmup blocks and 15 timed blocks each. Dispositions: `{"success": 10152}`. Trajectory audit: `{"exact_hash_reconstructible": 9979, "inline_only_unretained": 0, "retained_full_raw": 173}`. Changed trajectories are retained as fresh full raw gzip; hash-identical trajectories link exact calibration bytes. Actual repeated errors must remain strict for every admitted block. There is no cost-based deletion or posthoc parameter retuning.

## Native frontier and external scope

For the new cohort, the separate single-sample error-ceiling frontier has 20/30 joint K1/control cells and 0 K1 wins. Candidate/fastest-observed-native ratio ranges from 3.37912 to 733.134, median 8.67892. This is explicitly a time-selected error-ceiling diagnostic, not a strict same-error bootstrap result.

For the historical cohort, the separate single-sample error-ceiling frontier has 28/30 joint K1/control cells and 0 K1 wins. Candidate/fastest-observed-native ratio ranges from 5.66 to 546.288, median 22.4413. This is explicitly a time-selected error-ceiling diagnostic, not a strict same-error bootstrap result.

The strongest legal native controls include native spectral/sparse ARK43, ARK548, SBDF3, sparse RODAS and native composite/DOPRI. Different methods retain their declared native observation policies while evaluating the identical physical output clock. Analytical full JVP and partial-time callbacks are provided where the native interface uses them; no comparator is silently deprived of derivative information. Per-pair wall/CPU/work, accepted/rejected steps, RHS/JVP/solve counters, transport/fallback/depth metadata and sampled pre-serialization VmHWM are in COST_DETAILS.json. Unavailable counters remain unavailable.

The C SUNDIALS historical cohort uses installed 6.4.1, FFTW 3.3.10 and exact current fixtures. C fixture parsing and the independent F/G parity probe are recorded in input_seconds and complete/process costs; the solver timer begins before backend setup. Its original inner wall guard is 3 s, versus native 105 s; both have 120 s outer limits. External censoring is kept separate. The 900 planned C entries comprise 309 successes, 135 backend-unsupported, 6 inner-guard timeouts and 450 new-corpus missing adapters. No fresh Fortran, KenCarp/Julia-project or Diffrax execution is claimed because their pinned environment artifacts were absent. Historical 57-arm results are context only.

## Authority, finite closure and operational next step

All original absolute calibration/timing/node deadlines persist through the repair. Each timing leg launches a fresh process and constructs a fresh backend/workspace. The three warmups warm executable/OS/CPU state, while solver and Krylov caches do not persist across calls. Per-call solver setup/operator/workspace, accepted/rejected work, runtime residual probes, rollback and output evaluation remain charged. Whole subprocess cost and immutable model construction are reported separately. The historical factory builds all ten models per call; this is not a minimal production cold-start comparison. VmHWM is sampled within the native process before final JSON serialization and is not a certified workspace bound. Unrelated jobs were not altered.

The evaluator, independent source/selection review, all failure rows, immutable raw observations and corrected finite decision are available in this node. Root publication records and Z1 combine this result with V1; V2 does not mutate coordinator state or defaults. For operational timing authority, use the final published closure checkout, a new output directory, explicit authenticated binary paths and the frozen 282-pair replay described in REPRODUCE.md. Run on an idle host with documented affinity/SMT conditions. The local coding agent must retain all unsupported/missing/censored cells, recompute actual trajectory errors, and report any disagreement without tuning the frozen candidate. Any new recipe, extended domain or wider search is a separate research program.
