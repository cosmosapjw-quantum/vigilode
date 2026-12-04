# VIGILODE-EVO-v1.0 Wave 05 (`W5`) 최종 결과 보고서

- **웨이브**: `W5` (`GOAL_CONSTRAINT`, `DENSE_DEFECT`, `CAUSAL_CHART`)
- **브랜치**: `research/vigilode-coevolution-20261204-wave05`
- **출발 베이스 (`wave04`)**: `8a4579e1b01a347eabe2264e6cba192df3cf76d2`
- **측정 실행 커밋 (`EXEC_SHA`)**: `4a70413c67ee0307bf26ce18054b2149a09cf274`
- **상태**: **`WAVE05_R1_R10_C1_C10_COMPLETED_STOPPED_AT_BOUNDARY`** (`W6` 자동 실행 안 함)
- **거버넌스 불변식**: `original_G0_achieved: false`, `production_default_changed: false`, `fresh_holdout_executed: false`, `timing_authority: "diagnostic_only"`, `unavailable_wins_counted: 0`, `Cargo.toml`/`Cargo.lock`/`EVOLUTION_SSOT.*`/`crates/rodas5p-integrators/**`/`wave01..wave04`/`vigilode_rdi/**` 수정 `0`건, `crates/vigilode/src/lib.rs` 정확히 `+2`줄.

---

## 1. R1–R10 이론 도출 및 12개 제안 전수 처분 (`implementations_per_wave = 3`)

`PREFLIGHT_VERIFIED` (`82/82` 핀 일치), 활성 제안 `12`건(비활성 별칭 `0`건)에 대해 `R1–R10` 이론 도출과 정밀 수치/반례 검증(`17/17` SHA-256 동결: [R10_THEORY_FREEZE.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave05/theory/R10_THEORY_FREEZE.json))을 완료했습니다.

| 구분 | 제안 | 문법 / 파라미터 | 처분 및 핵심 근거 |
| :--- | :--- | :--- | :--- |
| **채택 (1/3)** | **`#02` `CC-02`** (`0924d3512ed0`) | `CAUSAL_CHART` `{affine, window=1, deg=3}` | **선정·구현 (`ADOPT_SCOPED_OPT_IN_CAUSAL_AFFINE_CHART`)**. 상쇄 제거 스케일 증분 `H_gz[i] = 4(z_i - prev_sum)`로 `apply_l`을 `6 -> 2`회/스텝으로 감축, 일반 1D/2D/3D 희소 고정 `L` 및 선택적 `ExponentialCofactor` 지원(`derivative_permission='forbidden'`). |
| **채택 (2/3)** | **`#04` `DD-04`** (`2a805cae622a`) | `DENSE_DEFECT` `{["1/2"], W, requested, deg=5}` | **선정·구현 (`ADOPT_SCOPED_OPT_IN_STIFF_QUINTIC_DENSE_LIFT`)**. 요청 내부점이 존재하는 스텝에만 지연 2중 레졸벤트 5차 리프트 `p_5(theta)` 적용; 강성 Prothero–Robinson 국소 밀집 차수 `O(h^4) -> O(h^5)` (`3.982 -> 4.918`, `43.74x` 이득) 향상, 양 끝점 비트 동치 및 L-안정성 보존. |
| **채택 (3/3)** | **`#06` `GC-06`** (`d64002899c49`) | `GOAL_CONSTRAINT` `{full-state, discrete-stage, none}` | **선정·구현 (`ADOPT_SCOPED_OPT_IN_DISCRETE_STAGE_JVP_BUDGET`)**. 엄격한 JVP 전용(`jacobian_builds == 0`) raw-`U` RODAS5P에 8x8 이산 스테이지 수반 허용오차 배분 및 외향 `B_dual` 상계 적용. |
| 반박 | `#01` (`2381d90923e5`) | `DENSE_DEFECT` `{["1/2"], W, requested, deg=3}` | **`REFUTED_THEORY_DEGREE3_ORDER_DROP_AND_DEFECT_INFLATION`**: 비강성 밀집 차수 `4 -> 3` 하락 및 중점 결함 `O(h^3)` 악화. |
| 계약 분리 | `#03` (`0debf2967040`) | `GOAL_CONSTRAINT` `{full-state, off, declared-invariant}` | **`DEFERRED_CONTRACT_SEPARATE_DECLARED_INVARIANT_MANIFOLD`**: `InvariantModulePlan`은 비보존 강제계(`PR2`/`IMEX-6`)를 안전 거절하므로 비제약 `GC-seed`와 동일 비교 계약 공유 불가(증인 테스트로 검증). |
| 반박 | `#05` (`d5e7d9e24136`) | `CAUSAL_CHART` `{oscillatory, window=1, deg=3}` | **`REFUTED_THEORY_NON_OSCILLATORY_DISSIPATIVE_DOMAIN_AND_TOL_INFLATION`**: `ExponentialChirpChart`는 블랙박스 주파수 추정을 금지하며 소산 PDE 코퍼스에 선언된 2계 `(x,v)` 쌍 부재. |
| 보류/대조 | `#07` (`b76520105666`) | `DENSE_DEFECT` `{["1/3","2/3"], W, requested, deg=4}` | **`DEFERRED_ALREADY_BUILT_WAVE03_CONTROL`**: `wave03::DD-08`과 동일 `recipe_id`; `C8`에서 실시간 대조군(`dd-08`)으로 유지. |
| 예산 보류 | `#08`, `#11` | `CAUSAL_CHART` `{identity, window=1, deg=5/4}` | **`DEFERRED_BUDGET`**: 항등 차트는 좌표 수송이 없으며 `ARK4(3)6L[2]SA` 종점 차수 4 상한에 제약됨. |
| 반박 | `#09` (`a0f4f150d622`) | `GOAL_CONSTRAINT` `{declared-linear-observable, off, none}` | **`REFUTED_THEORY_UNWEIGHTED_OBSERVABLE_BLIND_TO_HIDDEN_MODE_COUPLING`**: 국소 관측 오차 `0.0` vs 전파 오차 `0.9516` 영공간 맹점(`verify_observable_nullspace_and_laguerre_witness` 검증). |
| 선행 반박 | `#10` (`0cc0cc57265b`) | `DENSE_DEFECT` `{["1/2"], dual-weighted, requested, deg=4}` | **`REFUTED_PRIOR_WAVE03_EVIDENCE_AND_NULLSPACE`**: `wave03 #05` 선행 반박과 동일. |
| 반박 | `#12` (`ff32c9bf75c0`) | `GOAL_CONSTRAINT` `{full-state, nonlinear-slab, none}` | **`REFUTED_THEORY_FULL_STATE_NONLINEAR_SLAB_DUAL_SCALING_AND_DIM_CAP`**: `retro_nonlinear` `MAX_N = 32` 상한 및 전-상태 $O(n)$ 역방향 슬랩 비용. |

---

## 2. C6/C7 검증 및 C9 독립 적대적 감사·단일 수정 패스 요약

- **독립 적대적 감사 (`C9`, 읽기 전용 서브에이전트 `edc5852d-4b62-4cbf-8db8-a6fe36960b12`)**:
  - 초기 판정: `CONDITIONAL_PASS_SINGLE_FIX_PASS` (`2 BLOCKER`, `5 MAJOR`, `6 MINOR`, `6 INFO`; 거버넌스·해시·권한·홀드아웃 위반 `0`건).
  - **`B-1` 해결**: `GC-06` `B_dual` 폴백 시 `worst_stage..RODAS_STAGES` 전 하류 스테이지를 인과적으로 재풀이하고 실패/잔존 초과 시 `StepAttemptError::Retryable(LinearSolve)`로 거절(강성 48차원 PDE 강제 폴백 회귀 테스트 `< 1e-4` 통과).
  - **`B-2` 해결**: 핫 루프 내부 재시도 실패를 무할당 `StepAttemptError`로 전환하여 `rdi_evo_wave05_alloc` 실측에서 `IMEX-5 gc-06` (`4`회 GMRES 거절) `(4, 184B) -> (0, 0B)`, `IMEX-5 gc-seed` (`5`회 거절) `(5, 230B) -> (0, 0B)`로 완전 제거.
  - **`M-1..M-5` 및 `MINOR-1..6` 해결**: 2단계 원자적 지연 `e_half_2`/밀집 방출, `ExponentialCofactor` 적응형 브래킷(`t0 = 0.5 > t_init`, 강성 `rate = 1e6`, 대형 에폭), `DriverPartial.y` 물리 상태 일치 및 `cofactor`/`cofactor_component` 불일치 거절, 완전 `directed::Interval` 외향 폭(`d_inf_iv`, `theta_iv`, `sub_up`), `probe_weight == 0.5` 강제, 초단구간 `(0, 1e-15)` 보호, `FatalCallback` 정상 `DriverPartial` 반환, `max_attempts = 20_000` 베이스라인 관대 상한 문서화([C9_REVIEW.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave05/review/C9_REVIEW.json)).
- **수정 후 검증**: `rustfmt --edition 2024 --check` 통과, `wave05` `clippy` 진단 **`0`건**, `evo_wave05_contracts` **`7/7` 통과**, `evo_wave05_alloc_contracts -- --test-threads=1` **`4/4` 통과 (`(0, 0)`)**, 재빌드 측정 바이너리 6개 핵심 셀에서 **`EXEC_SHA` 대비 `WorkCounters` 100% 일치 및 오차 비트 동치(`rel_err_diff = 0.0`)** 확인.

---

## 3. C8 네이티브 측정 결과 (`EXEC_SHA = 4a70413c...`, `diagnostic_only`)

총 `7,264`회 호출(`7,257` 성공, `6` `unsupported` [`H06`/`H10`], `1` `incomplete` [`H05 cc-seed 1e-8`], `0` 타임아웃, `0` 오류, `926.4s`). 전체 `166/166` 학습 쌍 + `12/12` 진단 쌍 **`parity_ok = true`**, **`exclusive_accounting_valid = true` (`178/178`)**.

| 후보 vs 공식 시드 | 문제 / 분할 | 허용오차 목표 | 속도비 (fresh / reuse) | 수용 스텝 (후보 / 시드) | 핵심 작업량 (후보 / 시드) | 오차 (후보 / 시드) |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`CC-02` vs `CC-seed`** | `IMEX-6` (train, `forbidden`) | `1e-4` | **`4.276x` / `4.315x`** | `48` / `246` | matvec `100` / `1,488` | `6.62e-5` / `6.06e-5` |
| **`CC-02` vs `CC-seed`** | `IMEX-6` (train, `forbidden`) | `1e-6` | **`9.626x` / `9.666x`** | `188` / `1,997` | matvec `384` / `12,006` | `7.04e-7` / `7.44e-7` |
| **`CC-02` vs `CC-seed`** | `IMEX-6` (train, `forbidden`) | `1e-8` | **`15.117x` / `15.177x`** | `778` / `12,378` | matvec `1,564` / `74,292` | `7.04e-9` / `7.62e-9` |
| **`CC-02` vs `CC-seed`** | `PR2` (train, `forbidden`) | `1e-4` / `1e-6` / `1e-8` | **`2.49x–4.01x` / `2.97x–4.05x`** | `672` / `2,811` (`1e-8`) | matvec `1,348` / `16,878` | `5.45e-9` / `5.68e-9` |
| **`CC-02` vs `CC-seed`** | `NL2` / `IMEX-5` (train) | `1e-4..1e-8` | **`1.16x–1.37x`** / `0.92x–1.05x` | `45/66`, `45/52` | matvec `90/396`, `90/312` | 동등 오차 |
| **`CC-02` vs `CC-seed`** | `H07` / `H08` (diag, `not_fresh_holdout`) | `1e-6` | `0.970x/0.962x` / `0.881x/0.866x` | `12/13`, `10/9` | matvec `24/78`, `20/54` | 동등 오차 (단기 스텝 고정비) |
| **`DD-04` vs `DD-seed`** | `PR2` (train, sparse-LU) | `1e-4`, `1e-6` | **`1.063x` / `1.418x`** | `11` / `18` | JVP `22` / `36` | `8.17e-7` / `7.62e-7` |
| **`DD-04` vs `DD-seed`** | `IMEX-6` (train, sparse-LU) | `1e-4` / `1e-6` / `1e-8` | `0.949x–0.982x` / `0.942x–0.975x` | `10/10`, `16/16`, `35/35` | 내부 스텝 `+1` 지연 역치환 | **`~19–20%` 밀집 오차 감소** (`4.22e-6` vs `5.23e-6`) |
| **`DD-04` vs `DD-seed`** | `IMEX-5` / `H07` / `H08` | `1e-4..1e-8` | `0.844x–0.949x` | 동일 스텝 | `IMEX-5` `rodas-mf` 대비 **`105.1x–111.9x`** | `H08@1e-6`: `3.27e-8` vs `3.93e-8` |
| **`GC-06` vs `GC-seed`** | `IMEX-5` (train, JVP-only) | `1e-4`, `1e-6` | **`1.187x` / `1.189x`** | `10` / `10` | JVP **`6,109` / `7,261`** (`-15.9%`) | `2.25e-7` / `2.52e-7` |
| **`GC-06` vs `GC-seed`** | `H07` (diag, JVP-only) | `1e-6` | **`1.127x` / `1.127x`** | `7` / `7` | JVP **`1,606` / `1,744`** (`-7.9%`) | `8.13e-7` / `8.11e-7` |
| **`GC-06` vs `GC-seed`** | `H08` (diag, `not_fresh_holdout`, JVP-only) | `1e-6` | **`1.153x` / `1.160x`** | `5` / `5` | JVP **`249` / `296`** (`-15.9%`) | `8.85e-7` / `8.83e-7` |
| **`GC-06` vs `GC-seed`** | `IMEX-6` (train, 극한 허용오차 경계) | `1e-8` | **`0.763x` / `0.767x`** (정직한 음의 경계) | `231` / `146` | JVP `197,926` / `149,989` | `1.67e-11` / `1.80e-11` |

- 교차 대조: `GC-06`은 보호된 `rodas-mf` 대비 `PR2` **`3.36x–4.00x`**, `IMEX-5` **`2.842x`**, `IMEX-6` **`3.236x` (fresh) / `3.209x` (reuse)** (`1.63s` vs `5.26s`). `CC-02` vs `CC-02-cofactor`(`coupling = 0.0` 배관 오버헤드)는 `IMEX-5`/`IMEX-6`에서 `1.001x–1.012x` (`< 1.2%`, 궤적 비트 동치). `DD-04`는 `PR2`에서 `wave03::dd-08` 대비 `1.055x` (fresh) / `1.580x` (reuse).

---

## 4. C8 16-Job 외부 솔버 비교 (`diagnostic_only`, `unavailable_wins_counted = 0`)

외부 16개 작업(`C/Fortran/Python/Julia`, `237.75s`, `14` 성공 / `1` `unsupported` [`fortran_irkc` on `H08`] / `1` `timeout` [`diffrax_kencarp4_jit` on `H07`]) 비교 결과([C8_EXTERNAL_COMPARISON.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave05/campaigns/C8_EXTERNAL_COMPARISON.json)):

- **`H07@1e-6` (동일 12점 RDI 시계)**: `cc-02` `1.21ms` (`3.28e-6`), `dd-04` `1.25ms` (**`6.12e-8`**), `gc-06` `12.08ms` (`9.27e-8`, JVP-only) vs `c_ark436_klu` `0.845ms` (`3.86e-6`), `scipy_radau_sparse` `6.52ms` (`9.43e-8`), `julia_kencarp4_gmres` `7.77ms` (`5.90e-6`), `c_ark436_spgmr` `17.61ms` (`3.86e-6`).
- **`H08@1e-6` (동일 12점 RDI 시계, `not_fresh_holdout: true`)**: `gc-06` `9.82ms` (**`3.98e-8`**, JVP-only), `cc-02` `12.59ms` (`5.22e-6`), `dd-04` `12.88ms` (**`3.27e-8`**) vs `c_cvode_bdf_spgmr` `3.22ms` (`3.07e-6`), `julia_rodas5p_sparse` `5.77ms` (**`1.48e-9`** — 전-야코비안 정밀도/속도 우위), `c_ark436_spgmr` `7.55ms` (`2.03e-6`), `c_ark436_klu` `13.68ms` (`2.03e-6`), `scipy_bdf_sparse` `20.54ms` (`1.03e-6`).
- **`IMEX-6@1e-6` (train 11점 vs 외부 시계 분리, 진단 전용)**: `dd-04` `5.28ms` (**`8.83e-8`**), 도함수 금지 `cc-02` `9.86ms` (`6.62e-6`) vs 전-희소 야코비안 `fortran_rodas` `5.67ms` (`3.31e-7`) 및 고정선형 Krylov `c_ark436_spgmr` `2,503.5ms` (`1.64e-7`).

---

## 5. 분리 원장, 범위 채택 판정 및 W6 인계

- **분리 원장**: [performance.jsonl](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave05/ledgers/performance.jsonl) (`88`건 순수 학습 공식 시드 쌍, `read_ledger` 통과, 홀드아웃/진단/실패 `0`건), [witnesses.jsonl](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave05/ledgers/witnesses.jsonl) (`6`건 `W-W5-01..06`), [harness_changes.jsonl](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave05/ledgers/harness_changes.jsonl) (`0`바이트).
- **범위 채택 판정**:
  - `CC-02`: **`ADOPT_SCOPED_OPT_IN_CAUSAL_AFFINE_CHART`** (일반 희소 고정 `L` 강성 비자율 IMEX, 도함수 불필요, `IMEX-6` `4.28x–15.18x`)
  - `DD-04`: **`ADOPT_SCOPED_OPT_IN_STIFF_QUINTIC_DENSE_LIFT`** (강성 RODAS5P 밀집 차수 `O(h^4)->O(h^5)` 향상, 내부 요청점 지연 실행)
  - `GC-06`: **`ADOPT_SCOPED_OPT_IN_DISCRETE_STAGE_JVP_BUDGET`** (엄격 JVP-only `IMEX-5`/`H07`/`H08` `1.13x–1.19x` 및 `rodas-mf` 대비 `2.84x–3.24x`; 극한 허용오차 `IMEX-6@1e-8` 경계 명시)
- **정지 경계 준수**: `W6` (`TRI_GARK5`, `RESIDUAL_LIFT`, `SHIFTED_STRUCTURE`, `DENSE_DEFECT`) 인계 패킷([NEXT_WAVE_PACKET.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave05/NEXT_WAVE_PACKET.json))만 준비하고 `wave05` 경계에서 정상 정지합니다.
