# VIGILODE-EVO-v1.0 Wave 04 (`W4`) 최종 결과 보고서

- **웨이브**: `W4` (`SOURCE_SPATIAL`, `CAUSAL_CHART`, `SHIFTED_STRUCTURE`)
- **브랜치**: `research/vigilode-coevolution-20261204-wave04`
- **출발 베이스 (`wave03`)**: `d6ff7b533e06b78e2a6fcd924126f2768e2090c0`
- **측정 실행 커밋 (`EXEC_SHA`)**: `5a9b17086db5d7c347f43f42ed3e329e1b753cb7`
- **상태**: **`WAVE04_R1_R10_C1_C10_COMPLETED_STOPPED_AT_BOUNDARY`** (`W5` 자동 실행 안 함)
- **거버넌스 불변식**: `original_G0_achieved: false`, `production_default_changed: false`, `fresh_holdout_executed: false`, `timing_authority: "diagnostic_only"`, `unavailable_wins_counted: 0`, `Cargo.toml`/`Cargo.lock`/`EVOLUTION_SSOT.*`/`crates/rodas5p-integrators/**`/`wave01..wave03`/`vigilode_rdi/**` 수정 `0`건.

---

## 1. R1–R10 이론 도출 및 12개 제안 전수 처분 (`implementations_per_wave = 3`)

`PREFLIGHT_VERIFIED` (`82/82` 핀 일치), 활성 제안 `12`건(비활성 별칭 `0`건)에 대해 `R1–R10` 이론 도출과 정밀 유리수/수치 반례 검증(`17/17` SHA-256 동결: [R10_THEORY_FREEZE.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave04/theory/R10_THEORY_FREEZE.json))을 완료했습니다.

| 구분 | 제안 | 문법 / 파라미터 | 처분 및 핵심 근거 |
| :--- | :--- | :--- | :--- |
| **채택 (1/3)** | **`#03` `SP-03`** (`ccead4ea61ad`) | `SOURCE_SPATIAL` `{cartesian, dim=1, affine-phi}` | **선정·구현 (`ADOPT_SCOPED_OPT_IN_1D_CARTESIAN_AFFINE_PHI`)**. `ARK43_D_LIFT` 결합 차수 $\le 4$ 잔차 `6.38e-27 < 1e-25`, 도함수 미허용(`forbidden`) 조건에서 강성 비자율 `PR2`/`IMEX-6` 대폭 가속. |
| **채택 (2/3)** | **`#04` `SS-04`** (`5dba194f8c88`) | `SHIFTED_STRUCTURE` `{checked-periodic, rank=0, every-change}` | **선정·구현 (`ADOPT_SCOPED_OPT_IN_CHECKED_PERIODIC_FOURIER`)**. Shewchuk TwoSum 정확 평형 검증 후 푸리에 대각 shift 풀이; 1-ULP 섭동·반올림 3D `[3.2,1.6,0.8]`·비주기·구면 연산자 즉시 거절. |
| **채택 (3/3)** | **`#11` `CC-11`** (`1e18904c0026`) | `CAUSAL_CHART` `{retrospective, window=1, degree=3}` | **선정·구현 (`HOLD_SCOPED_STIFF_NONAUTONOMOUS_CHART`)**. 비필터 Hermite 발산 반례(`R6`)를 대체한 `(0, 83/250, 31/50, 1)` 경계 stage-Lagrange 차트 + 잔차-암시 분할(`R(inf)=0`, 1 LU/스텝). |
| 반박/기각 | `#09` (`ff219de19bfb`) | `SOURCE_SPATIAL` `{spherical, dim=1, native}` | **`REFUTED_THEORY_GEOMETRY_DOMAIN_MISMATCH`**: 구면 $S^2$는 본질 차원이 2이므로 `dimension=1`은 위상 불일치(코드에서도 거부). |
| 반박/기각 | `#05`, `#08` | `CAUSAL_CHART` `{identity, window=4/2, deg=3}` | **`REFUTED_THEORY_SINGLE_THREAD_CAUSAL_SLAB`**: 단일 수치 스레드에서 항등 차트 멀티스텝 슬랩은 오버헤드만 증가. |
| 선행 기각 | `#01`, `#07` | `SHIFTED_STRUCTURE` `{generic, rank=2/1}` | **`REJECTED_PRIOR_WAVE02_EVIDENCE`**: `wave02` Woodbury 저랭크 반례 `W-W2-01`과 동일 계열. |
| 보류/대조 | `#10` (`248a3c00d4a6`) | `SHIFTED_STRUCTURE` `{band-lowrank, rank=0}` | **`DEFERRED_ALREADY_BUILT_WAVE02_CONTROL`**: `wave02::SS-07` 기구현 대조군(`ss-07`)으로 유지. |
| 예산 보류 | `#02`, `#06`, `#12` | 항등 차트 deg=4 / 2D·3D native | **`DEFERRED_BUDGET`**: `implementations_per_wave = 3` 상한. |

---

## 2. 공간-시간 오차 분리 및 C6/C7·C9 검증 요약

- **공간-시간 오차 분리 (`verify_spatial_temporal_separation`)**:
  - Cartesian 1D(Periodic/Neumann/Dirichlet), 2D, 3D 공간 절단 차수 **$\ge 1.99$**, 고정 격자 시간 차수 **$\ge 3.85$**.
  - 구면 $S^2$ `Y_1^1`: 극점 링 차수 **`[0.9657, 0.9915]`** ($O(\Delta\theta)$) vs 내부 대역 **`[1.9815, 1.9954]`** ($O(\Delta\theta^2)$), 이산 질량 보존 표류 **`< 1e-13`**.
- **독립 적대적 감사 (`C9`, `48c80cb6-1af7-4a60-842d-b6b05062c162`) 및 1회 집중 수정**:
  - 초기 판정: `0 BLOCKER`, `6 MAJOR`, `6 MINOR`, `3 INFO`.
  - 수정 반영: 단구간 거절 스핀 방지(`MAJOR-01`), 대형 에폭 시계 진행 가드 및 `R3-TIME-01` 표현 스텝 `step_h = t_next - t` 통일(`MAJOR-02`), 비재시도 계약 오류(`InvalidInput`/`Dimension`) 즉시 전파(`MAJOR-03`), 원자적 밀집 출력 검증 및 `rodas5p_core::directed::Interval` 완전 Horner 포괄(`MAJOR-04`), 순환 Sherman–Morrison 비대칭 이류(`r = sqrt(2)`)·초강성 SPD(`r = 1e11, 1e15`) 및 `sm_z` 유한성 보강(`MAJOR-05`), `CC-11` 차트·`/ step_h` 유한성 가드(`MAJOR-06`), `Phase::Integration` 외부로 JSON 직렬화 분리(`MINOR-01`, 재사용 통합 할당 `(0, 0)` 확인), `requested_times` 종점 검증(`MINOR-02`), 유형별 실패 카운터·`chart_rollbacks` 게이트(`MINOR-03`), `SS-04` `prepared` 플래그(`MINOR-04`), 1D/2D `SS-04` 및 fresh/reuse `CC-*` `VG-1` 테스트 확장(`MINOR-05`), `WAVE_WALL_CAP_S`·금지 도함수 제거(`MINOR-06`), `h08_policy` 명시(`INFO-01`).
  - 수정 후 검증: `rustfmt --edition 2024 --check` 통과, `wave04` clippy 진단 **`0`건**, `evo_wave04_contracts` **`6/6` 통과**, `evo_wave04_alloc_contracts -- --test-threads=1` **`3/3` 통과 (`(0, 0)` 핫 루프 할당)**, `EXEC_SHA` 대비 핵심 `WorkCounters` 6/6 완전 일치 (`ss-04` 비트 단위 `0.0` 동치, `sp-03`/`cc-11` 오차 `1.92e-12..1.01e-8` 일치).

---

## 3. C8 네이티브 측정 결과 (`EXEC_SHA = 5a9b1708...`, `diagnostic_only`)

총 `5,472`회 호출(`5,432` 성공, `31` `unsupported`, `9` `incomplete`, `0` 타임아웃, `0` 오류, `910.7s`). 전체 `110/110` 학습 쌍 + `10/10` 진단 쌍 **`parity_ok = true`**, **`exclusive_accounting_valid = true` (`240/240`)**.

| 후보 vs 공식 시드 | 문제 / 분할 | 허용오차 목표 | 속도비 (fresh / reuse) | 수용 스텝 (후보 / 시드) | 오차 (후보 / 시드) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`SP-03` vs `SP-seed`** | `IMEX-6` (train, `forbidden`) | `1e-4` | **`4.999x` / `5.014x`** | `49` / `247` | `6.27e-5` / `7.79e-5` |
| **`SP-03` vs `SP-seed`** | `IMEX-6` (train, `forbidden`) | `1e-6` | **`10.147x` / `10.146x`** | `187` / `1997` | `6.23e-7` / `7.38e-7` |
| **`SP-03` vs `SP-seed`** | `PR2` (train, `forbidden`) | `1e-4` / `1e-6` / `1e-8` | **`2.03x–3.79x` / `2.75x–4.05x`** | `672` / `2811` (`1e-8`) | `5.32e-9` / `4.39e-9` |
| **`SP-03` vs `SP-seed`** | `NL2` / `IMEX-5` / `H07` | `1e-4..1e-8` | `1.03x–1.32x` / `0.95x–1.07x` / `1.00x` | `46/67`, `18/19`, `16/17` | 동등 오차 |
| **`SS-04` vs `SS-seed`** | `IMEX-5` (1D periodic, train) | `1e-4` / `1e-6` / `1e-8` | **`1.54x–1.61x` / `1.48x–1.55x`** | `8/8`, `19/19`, `53/53` | 완전 일치 (`4.43e-9`) |
| **`SS-04` vs `SS-seed`** | `H07` (1D periodic, diag) | `1e-6` | **`1.352x` / `1.267x`** | `17` / `17` | `5.01e-7` / `5.01e-7` |
| **`SS-04` vs `SS-seed`** | `H08` (2D periodic, diag, `not_fresh_holdout`) | `1e-6` | **`10.847x` / `11.255x`** | `10` / `10` | `5.69e-7` / `5.69e-7` |
| **`CC-11` vs `CC-seed`** | `IMEX-6` (train, `forbidden`) | `1e-4` / `1e-6` | **`1.233x–1.224x` / `1.270x–1.235x`** | `75/247`, `626/1997` | `6.49e-5`, `7.05e-7` |
| **`CC-11` vs `CC-seed`** | `NC2`, `NL2`, `PR2`, `IMEX-5`, `H07`, `H08` | `1e-4..1e-8` | `0.429x–0.884x` (Pass-1 2배 비용) | 스텝 감소 `< 2.5x` | 동등 오차 |

- 교차 대조: `SP-03`는 `IMEX-6@1e-6`에서 `SS-seed` 대비 **`13.44x`**, `rodas-mf` 대비 **`63.60x`**, `IMEX-5`에서 `rodas-mf` 대비 **`134.9x–158.7x`**. `SS-04`는 `IMEX-5`에서 `rodas-mf` 대비 **`90.1x–110.8x`**. 2D `H08`·비주기·구면에서는 각 경계에 따라 `unsupported`로 안전 거절.

---

## 4. C8 16-Job 외부 솔버 비교 (`diagnostic_only`, `unavailable_wins_counted = 0`)

외부 16개 작업(`C/Fortran/Python/Julia`, `205.04s`, `14` 성공 / `1` `unsupported` [`fortran_irkc` on `H08`] / `1` `timeout` [`diffrax_kencarp4_jit` on `H07`]) 비교 결과([C8_EXTERNAL_COMPARISON.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave04/campaigns/C8_EXTERNAL_COMPARISON.json)):

- **`H07@1e-6` (동일 12점 RDI 시계)**: `sp-03` `0.263ms` (`2.93e-6`), `ss-04` `0.357ms` (`2.94e-6`) vs `c_ark436_klu` `0.877ms` (`3.86e-6`), `scipy_radau_sparse` `6.31ms` (`9.43e-8`), `julia_kencarp4_gmres` `14.71ms` (`5.90e-6`), `c_ark436_spgmr` `17.73ms` (`3.86e-6`).
- **`H08@1e-6` (동일 12점 RDI 시계, `not_fresh_holdout: true`)**: `ss-04` `0.877ms` (`5.50e-6`) vs `c_cvode_bdf_spgmr` `3.27ms` (`3.07e-6`), `c_ark436_spgmr` `7.70ms` (`2.03e-6`), `julia_rodas5p_sparse` `9.13ms` (**`1.48e-9`** — 전-야코비안 정밀도 우위), `c_ark436_klu` `16.17ms` (`2.03e-6`), `scipy_bdf_sparse` `21.05ms` (`1.03e-6`).
- **`IMEX-6@1e-6` (train 11점 vs 외부 시계 분리, 진단 전용)**: 도함수 금지 `sp-03` `6.56ms` (`6.68e-6`) vs 전-희소 야코비안 `fortran_rodas` `5.55ms` (**`3.31e-7`**) 및 고정선형 Krylov `c_ark436_spgmr` `2,563.1ms` (`1.64e-7`).

---

## 5. 분리 원장, 범위 채택 판정 및 W5 인계

- **분리 원장**: [performance.jsonl](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave04/ledgers/performance.jsonl) (`52`건 순수 학습 공식 시드 쌍, `read_ledger` 통과, 홀드아웃/진단/실패 `0`건), [witnesses.jsonl](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave04/ledgers/witnesses.jsonl) (`6`건 `W-W4-01..06`), [harness_changes.jsonl](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave04/ledgers/harness_changes.jsonl) (`0`바이트).
- **범위 채택 판정**:
  - `SP-03`: **`ADOPT_SCOPED_OPT_IN_1D_CARTESIAN_AFFINE_PHI`**
  - `SS-04`: **`ADOPT_SCOPED_OPT_IN_CHECKED_PERIODIC_FOURIER`**
  - `CC-11`: **`HOLD_SCOPED_STIFF_NONAUTONOMOUS_CHART`**
- **정지 경계 준수**: `W5` (`GOAL_CONSTRAINT`, `DENSE_DEFECT`, `CAUSAL_CHART`) 인계 패킷([NEXT_WAVE_PACKET.json](file:///home/cosmosapjw/worktrees/vigilode-coevolution-20261204/research/vigilode_evolution/wave04/NEXT_WAVE_PACKET.json))만 준비하고 `wave04` 경계에서 정상 정지합니다.
