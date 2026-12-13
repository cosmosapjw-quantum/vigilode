# Node Q20 — 공정한 실측 조건 (Fair Timing Authority, Host Isolation & 10-Criteria External Adapter Audit)

- **Node ID**: `Q20` (`mode: dev`, `deps: ["Q10", "M23"]`, `artifact: timing`, `attempt_cap: 3`)
- **Release Posture**: `0.3.0-exp.2 HOLD`, `OQ-6 LOCKED`, `timing_authority = diagnostic_only` (`0` Admissible entries in compiled registry).

## R1–R10 / C1–C10 Contract Correspondence

| Stage | Scope in `Q20` | Evidence / Verification |
|---|---|---|
| R1–R4 | Verify compiled `timing_authority_registry` (`L-0007`, `L-0010`, `L-0025` all `Hold`), `TwoArmAdmissibility` (`output_admissibility.rs`), `validate_reference_policy` (`vigilode-bench/src/reference_policy.rs`), and cross-reference `Q10` quarantine + `M23` common-clock storage/output policies. | `timing.json` |
| R5–R10 | Audit external adapter harnesses (`rodas5p-fair-ab`, `vigilode-bench`, 5-ecosystem R2 deterministic parity) against all **10 Section 10 fair-comparison criteria** (`same equation`, `same initial state`, `same observation clock`, `same physical norm`, `same requested output`, `comparable achieved error`, `setup & transfer costs`, `failure inclusion`, `raw timing preservation`, `actual API route`). | `timing.json`, `validation.json` |
| C1–C7 | Execute full `cargo test --locked --offline --profile measurement -p rodas5p-fair-ab -- --test-threads=1` (covering `r2_timing_authority_contracts`, `r4_statistics_contracts`, and all fair-ab unit/integration tests) and capture live host CPU/governor/thermal/affinity/thread isolation snapshot. | `fair_ab_tests.log`, `host_env_snapshot.json` |
| C8–C10 | Explicitly keep all host wall-clock observations classified as `diagnostic_only` until `L-0025` completes independent domain review; cross-reference `MAJOR-Q10-SAFE-MASS-COUPLED-DAE`; self-review, commit, record `Q20 PASS` in external ledger. | `review.json` |

## Claim Matrix

| Claim | Classification | Evidence |
|---|---|---|
| Compiled `timing_authority_registry()` contains exactly 3 entries (`L-0007`, `L-0010`, `L-0025`), all `TimingAuthorityStatus::Hold` (`0 Admissible`); `admissible_decision().admissible()` returns `None` for all covered designs. | `implementation_verified` | `rodas5p-fair-ab` test suite + `timing_authority.rs` |
| All `rodas5p-fair-ab` unit and contract tests (including `r2_timing_authority_contracts` and `r4_statistics_contracts`) pass under `--profile measurement` (`0` failed). | `implementation_verified` | `fair_ab_tests.log` |
| Host supports pinned single-core execution (`taskset -c 8` -> `Cpus_allowed_list: 8`), single-thread numerical envs (`RAYON/OPENBLAS/MKL/OMP=1`), and thermal/load monitoring; shared-host timings remain strictly `diagnostic_only`. | `implementation_verified` | `host_env_snapshot.json` |
| External adapter contracts (`rodas5p-fair-ab` + `vigilode-bench` MSRV `1.94.1` aligned) satisfy all 10 Section 10 fair-comparison criteria, with `Q10` E3 & `1e-10` reference quarantines strictly enforced (zero disputed cells admitted). | `implementation_verified` | `timing.json` |
| Statistical timing promotion authority remains locked (`Hold`) pending independent domain review of `L-0025` (`r4_session_median_coverage_20261001`). | `blocked` | `timing_authority.rs`, `OWNER_REVIEW_QUEUE` |
