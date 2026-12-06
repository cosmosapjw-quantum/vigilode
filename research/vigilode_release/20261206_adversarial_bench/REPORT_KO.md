# VigilODE `0.3.0-exp.2` 5-생태계 적대적 크로스-솔버 벤치마크 보고서 (`VIGILODE-ADV-BENCH-20261206`)

> [!IMPORTANT]
> **거버넌스 비혼동 선언 (Non-Conflation Banner)**
> - **대상 기준선**: `vigilode 0.3.0-exp.2` (Commit `3c7a34b16c233ef834cf6ee23d2c6fa2dec2295b`, Tree `0b57b946348295f7ddf5f5b3dbe21f95eca34e48`)
> - **공식 릴리즈 상태**: **`HOLD`** (`official_release = "HOLD"`)
> - **원래 G0 달성 여부**: **`false`** (`original_G0_achieved = false`, `external_wins_substitute_for_G0 = false`)
> - **프로덕션 기본 솔버 변경 여부**: **`false`** (`production_default_changed = false`)
> - **자동 `wave07` 개설 금지**: **`true`** (`no_wave07 = true`)
> - **타이밍 권한**: **`diagnostic_only`** (외부 솔버 대비 우세는 어떠한 경우에도 원래 G0 게이트 또는 공식 릴리즈 자격을 대체하지 않음)
> - **기준 코드 불변성**: `crates/**`, 루트 `Cargo.toml`, 루트 `Cargo.lock`, `.cargo/**`, `crates/vigilode-bench/**`, `tools/**`, `bench/**`, `SELECTED_EPOCH_V2_BASELINE.json` 및 60개 불변 핀(immutable pin)은 `0` 바이트 변경됨.

---

## 1. 요약 (Executive Summary)

본 보고서는 `vigilode 0.3.0-exp.2`를 대상으로 Rust (`diffsol 0.16.1`), Fortran 77/90 (Netlib `DVODE`, Hairer `RADAU5`/`RODAS`, Netlib `IRKC`, Abdulle–Vilmart `PIROCK`), C (`SUNDIALS 6.4.1` `CVODE`/`ARKODE`/`IDA` + `SuiteSparse KLU` + `FFTW3`), Julia (`1.12.7` `SciML/OrdinaryDiffEq 7.8.1`), Python (`SciPy 1.18.1` + `JAX 0.12.1 / Diffrax 0.7.2`)의 **5개 생태계** 프로덕션 솔버들과 수행한 적대적 벤치마킹(`VIGILODE-ADV-BENCH-20261206`) 결과를 기술한다.

모든 실행은 5개 언어 영구 워커(`--worker`)를 통한 블록 단위 순환 교차 실행(`(base_shift_sha256 + block + slot) % M`, `2 warmup + 7 retained` 반복, 주 트랙 `1T` `taskset -c 2` 고정, 경합 배제)으로 수행되었으며, 총 **`3,176`건의 중복 없는 불변 원시 레코드**(`duplicate_key_count = 0`)를 수집하고 `claude-opus-5-5-high` 외부 적대적 감사(Audit Gate 1 사전 감사 및 단일 보완 완료; Audit Gate 2 Round 1 `HOLD` [`0 BLOCKER / 7 MAJOR / 7 MINOR / 3 NOTE`] 분석·보고 보완 후 Round 2 `HOLD` [`0 BLOCKER / 2 서술 MAJOR / 6 서술 MINOR`, 전 수치·통계 표 검증 완료]의 서술·표 항목을 `REPORT_KO.md`에 반영하고 감사 재귀 금지 규칙에 따라 종료, [`AUDIT_GATE2_REMEDIATION_RECEIPT.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/audit/AUDIT_GATE2_REMEDIATION_RECEIPT.json) 기록)를 거쳤다.

### 핵심 정량 결과 (`RESULT.json`, `timing_authority = diagnostic_only`)

| 평가 축 (Lens / Sub-track) | 범위 | VigilODE 우세 | 외부 솔버 우세/동등 | 비고 |
| --- | --- | ---: | ---: | --- |
| **Lens A (`L1_blackbox`)** (동일 오차 `≤ 1.25×`, 블록 ID 짝지음, ref 격리 적용) | `516` 중복제거 쌍 | **`398/516` (`77.1%`)** (`exact98`: `381`, `boot95`: `394`) | `118/516` (`22.9%`) (`exact98`: `104`, `boot95`: `113`) | 다중비교 미보정 기술통계; `188`쌍 ref 격리 제외 |
| **Lens A (`L1_blackbox`) vs Netlib `DVODE`** (`IOPT=1` 예산 매칭) | `65` 쌍 | **`48/65` (`73.8%`)** | `17/65` (`26.2%`) | 중앙 비율 `vig/dvode = 0.071×` |
| **Lens A (`L2_structured`)** (`wall_cap_s` 초과 `WALL_CAP_EXCEEDED` 제외) | `33` 중복제거 쌍 | **`25/33` (`75.8%`)** (`exact98`: `25`) | `8/33` (`24.2%`) (`exact98`: `8`) | `D6_n1600 w6_c3_jvp` 5개 rtol은 `WALL_CAP_EXCEEDED`로 분리 |
| **Lens B (`L1_blackbox`) vs 단일 최고 외부 솔버 (5생태계 최강)** | `99` 평가 셀 | **`47/99` (`47.5%`)** | **`52/99` (`52.5%`)** | `dense_trajectory`: `33/74` (`44.6%`), `endpoint`: `14/25` (`56.0%`); `E4/E5` 이벤트 완전성 게이트 적용 |
| **Lens B (`L1_blackbox`) vs Netlib `DVODE`** (`IOPT=1`) | `69` 셀 | **`55/69` (`79.7%`)** | `14/69` (`20.3%`) | `dense`: `44/56`, `endpoint`: `11/13` |
| **Lens B (`L2_structured`)** | `50` 평가 셀 | **`25`** 우세 + **`15`** 단독 통과 | **`8`** 외부 우세 + **`2`** 외부 단독 통과 | **커버리지 주의**: L2 `dense`는 외부 피어가 희소(`15` 단독 통과); 외부 단독 `2`셀은 `C4/C5`에 VigilODE L2 arm 미배치(`n_vig=0`) |
| **Suite D MOL** (동일 수출 CSC 연산자·동일 `r` 적분기 속도 비교) | `20` CSC 케이스 | **`2/20` (`10.0%`)** | **`18/20` (`90.0%`)** | `D4_r2_24x48` (`0.90×`), `D5_r1_24x48` (`0.90×`)만 우세 (`D2/D3`는 완전 2×2 요인격자가 아니며 기준해 보간 편향 공개) |
| **Workspace Reuse (`C4..C6`, `rtol` 매칭 `1e-6`/`1e-8`)** | `6` 셀 | **`0/6`** (최고 외부 대비) | **`6/6`** (`julia_fbdf_klu_reuse` `4/6`, `diffsol_bdf_sparse` `2/6`) | 오차 매칭 기준으로도 최소 `5/6` 열세 (`C4/C5`는 `julia_rodas5p_klu_reuse`가 오차·속도 모두 우세; `C6 1e-6`은 `diffsol@1e-8`이 우세) |
| **6-Thread Scaling (`taskset -c 0-5`)** | `3` PDE 케이스 | `1.00–1.02×` (단일스레드 동작) | Julia `D3_r2`: `2.18–2.24×` (`D1`/`D7`은 `7–11×` 저하) | 짝지음 블록 비율 중앙값 `median_b(t1_b/t6_b)`; 전 항목 `diff=0.0` |
| **Counterexample Ledger** | 전체 캠페인 | — | **`263`건** 반례, **`153`건** 미완료/실패 기록 | 은폐 없이 전량 기재 |

**종합 진단 (`diagnostic_only`)**: 본 진단 벤치마크에서 VigilODE `0.3.0-exp.2`는 **소·중규모 강성 밀집 ODE (`A1–A3, A5–A6, A8`, `A7` `1e-6`; 단 `A7` `1e-8`은 `1.19×` 열세, `A3`/`A6` `1e-8`은 기준해 격리)**, **1D 대역 `D6_c5` L1 (`n=200..1600`, `0.78–0.93×`; 단 L2 `1e-6`에서는 CVODE `bandpre`에 `4/4` `1.20–1.46×` 열세)**, **L2 구조화 IMEX/Fourier(`C1–C3`, `1.6–3.6×` 우세) 및 `D7` 선분리 전처리(L2에서 `7.8×` 우세)**에서 5개 생태계 최강 솔버들과 대등하거나 앞선 속도가 관측되었다. 또한 `B1/B2`에서는 **연속 오차 제어 기본 ON(`vigilode_rodas5p_dense`)의 허용오차 비례성·중간점 거품 억제 효과**와 별개로, **Lens B 속도 우세(`1e-6`/`1e-8` 4셀 `0.30–0.80×`; `1e-4` 포함 6셀 중 `5/6`)는 대부분 연속 오차 제어를 끈 `vigilode_rodas5p_dense_off`에서 발생**했다(`dense` ON 우승은 `B1 1e-8` `0.80×` 1셀).

반대로 L1 전체 Lens B는 **`47/99` (`47.5%`)로 과반 미만**이며, 다음의 5가지 구체적 약점이 수치로 확인되었다:
1. **다중 출력 격자 API 결손 (`OUTPUT_GRID_UNSUPPORTED`)**: `vigilode_rodas5p_sparse`, `vigilode_auto`, `vigilode_switching`이 엔드포인트 전용이어서 `C3`(12점 격자)에서 `O(N^3)` dense로 강등되어 `12.19×` 패배.
2. **질량행렬 DAE·대역·MOL 경로의 스텝당 선형해법 배수 및 미분해 구현 오버헤드**: `E1` `rtol=1e-6`에서 `vigilode_rodas5p_mass`는 `julia_rodas5p_mass` 대비 총 선형해법 횟수가 `1.49×` (`1,796` vs `1,208`) 많고 실행 시간은 `3.22×` (`0.917` vs `0.285 ms`; Lens B는 `4.90–5.24×`) 느려, 선형해법 횟수(`~1.5×`) 외에 약 `2.2×`의 미분해 스텝/해법당 구현 오버헤드가 시사된다. Suite D MOL에서도 `18/20` 패배 중 2건은 `julia_rodas5p_klu`/`gmres` 대비, 16건은 BDF 대비 열세였다.
3. **solve당 총 힙 할당(설정+적분 합산) 과다**: `vigilode_rodas5p_sparse` (`C4`: `4.88 MB / 6,622 calls`), `vigilode_rodas5p_banded` (`C1`: `2.43 MB / 127 calls`) 등은 `DVODE` (`A1/C1/D6`: `0 B / 0 calls`) 및 `CVODE` dense/band (`240 B – 10.4 KB`)보다 크게 높다(단 `C4`에서 `cvode_klu`는 `1.56 MB`, `diffsol_bdf_sparse`는 `17.08 MB`, `D1` `cvode_klu`는 `3.98 MB`를 할당).
4. **고밀도 쿼리(`B3/B4 m=1024`, `w6_c2_quintic_band` `B3` `41.0×` / `B4` `35.0×` 급증), 다항식 이벤트(`E5` `vigilode_poly_events` `104.8 ms` vs `julia_callback` `0.33 ms`, `321×` 열세), `E5` `T=1e-6` 이벤트 완전성 열세 (`1.14×`), `w6_c3_jvp` `D6_n1600` `wall_cap_s=60 s` 초과 (`5/5` `WALL_CAP_EXCEEDED`)**.
5. **`N ≤ 4096`에서 6코어 병렬화 미가동 (`1.00–1.02×`)**.

---

## 2. 기존 4세대 벤치마크 감사 및 Netlib `DVODE` 예산 문제 해결

저장소 내 기존 4세대 벤치마크(`crates/vigilode-bench`, `tools/`, `bench/`, `research/vigilode_release/20261205`)에서 다음의 구조적 편향을 확인하고 본 캠페인에서 전면 교정하였다.

1. **Netlib `DVODE` `IOPT=0` (`MXSTEP=500`) 인위적 제약 해소 (`self_tests/DVODE_BUDGET_SELFTEST.json`)**:
   - 주 비교군으로 **`IOPT=1`, `IWORK(6)=100000`, `ITASK=5` (단일 스텝) + `TCRIT=t1` (오버슈트 금지) + `DVINDY` (Nordsieck 연속 보간)** 네이티브 Fortran 드라이버(`fortran_runner/driver_dvode.f90`)를 적용하고 `NETF+NCFN` 및 실사용 `lenrw_used`/`leniw_used`를 기록하였다.
   - `A3_oregonator` (`rtol=1e-6`): `IOPT=0`은 정확히 `500` 스텝에서 `STEP_LIMIT_EXCEEDED`, `IOPT=1`은 `4,177` 스텝으로 `COMPLETE_OK`.
   - `C1_imex6_noncommuting_band_n256`: `MF=24` vs `MF=21` 비교에서 `LENRW 4,118 vs 133,398` (`32.4×` 감소), `1.586 ms vs 5.488 ms` (`3.46×` 가속), 최종 상태 상대 오차 `0.0`으로 대역 경로 활성화를 독립 검증하였다.
   - 역사적 재현용 `dvode_mf21_iopt0` `14`행(`A3`/`A5` 각 7개 `rtol`)은 `dvode_iopt0_historical_diagnostic`으로 완전 격리(`14/14 STEP_LIMIT_EXCEEDED`, `steps=500`)하여 리그 집계에서 배제했다.
2. **기타 공정성 교정**: **34개 시간적분 이중 기준해(`REF_DISPUTE_LEDGER.json`)**에서 `Rodas5P` 자기-참조 기준해 전면 배제(`rodas5p_reference_count = 0`; 단 §7.1에 오염 진단치로 격하·공개된 `D2/D3` `48×48` MOL 공간 기준해만 VigilODE `Rodas5P` 예외), 5개 생태계 `native_x86_64` (`-O3 -march=native -fno-fast-math -ffp-contract=off`, Rust `RUSTFLAGS="-C target-cpu=native" --profile measurement`, Julia `--optimize=3 --math-mode=ieee`, JAX `float64`) 대칭 통일(`EXT_ENV_MANIFEST.json`, `PROTOCOL_MANIFEST.json`), 스텝 클리핑 금지.

---

## 3. 외부 적대적 감사 Gate 1 (`claude-opus-5-5-high`) 보완 및 5종 자가 검증

사전 감사 Gate 1A (`AUDIT_GATE1A_RUNNERS_OPUS55.json`: `1 BLOCKER / 6 MAJOR / 7 MINOR / 2 NOTE`) 및 Gate 1B (`AUDIT_GATE1B_PROTOCOL_STATS_OPUS55.json`: `2 BLOCKER / 18 MAJOR / 7 MINOR`)의 모든 `BLOCKER`/`MAJOR` 항목을 단일 사전 패스(`audit/AUDIT_GATE1_OPUS55.json`)로 해소하였다(Diffsol 영구 `FaerSparseLU` 재사용 복원 `23.34 -> 10.99 ms`, 5개 언어 영구 `--worker` 블록 순환 교차 실행 및 블록 ID 짝지음 통계, 전 생태계 Suite D MOL PDE 오차 계산, `A9`/`C3` 격자 준수, `fortran_irkc` `L2_structured` 재배치, `C IDA` 힙 할당, Julia RFFT `abstol*sqrt(n)` 정규화, `E5` 2-solve API 공개 및 fail-closed 등).

| 자가 검증 파일 (`run_selftests.py` -> `EXIT 0`, `5/5 PASS`) | 검증 내용 | 실측 결과 | 판정 |
| --- | --- | --- | :---: |
| [`PARITY_SELF_VERIFY.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/self_tests/PARITY_SELF_VERIFY.json) | 5개 언어 `rhs`/`jvp`/`df_dt` 및 내부 Jacobian/IMEX/mass/event 일치 | **`136/136` 쌍 통과**, 최대 오차 **`2.818e-14`** (`≤ 1e-12`), 실패 `0` | **PASS** |
| [`DVODE_BUDGET_SELFTEST.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/self_tests/DVODE_BUDGET_SELFTEST.json) | `A3` `IOPT=0` vs `IOPT=1` 및 `C1_n256` `MF=24` 대역 경로 검증 | `IOPT=0` `500`스텝 실패, `IOPT=1` `4,177`스텝 완료; `LENRW 4,118 vs 133,398` (`1.59ms vs 5.49ms`) | **PASS** |
| [`NO_STEP_CLIPPING_SELFTEST.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/self_tests/NO_STEP_CLIPPING_SELFTEST.json) | 출력 밀도 변화(`m=16` vs `m=128`, `2pt` vs `64pt`) 시 내부 스텝 불변성 | Rust Dopri5 `82==82`, Fortran DVODE `55==55`, Fortran RADAU5 `18==18`, C CVODE `55==55` (`clipped=0`) | **PASS** |
| [`ARKODE_GAMMA_SELFTEST.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/self_tests/ARKODE_GAMMA_SELFTEST.json) | `ARKODE` FFTW 선형해법 `gamma` 추적 및 `C3` E2E 검증 | 단위 잔차 `2.62e-16`, `48`개 고유 `gamma`, `fftw_vs_klu = 3.95e-14` | **PASS** |
| [`ALLOC_AUDIT_SELFTEST.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/self_tests/ALLOC_AUDIT_SELFTEST.json) | Rust `CountingAlloc` 및 C `LD_PRELOAD` 양성·음성 대조군 | 양성: Rust `1024B/1`, C `128B/1`; 음성(0-alloc): Rust `0B/0`, C `0B/0` | **PASS** |

---

## 4. 방법군 독립 이중 기준해 검증 및 전체 셀 정합표 (`REF_DISPUTE_LEDGER.json`)

전 34개 수치 기준해 대상 케이스에 대해 서로 다른 방법군(Fortran `Radau IIA` vs C `SUNDIALS BDF`, C `CVODE KLU` vs Rust `Diffsol ESDIRK34`, 해석해)으로 이중 기준해를 생성하였다(`rodas5p_reference_count = 0`, `34/34` 양측 수렴).

### 4.1 목표 오차별 기준해 격리 규칙 (`dispute > 1e-9` 또는 `dispute > 0.01 × target`)

절대 상한 `1e-9` 기준으로는 `33/34` 케이스가 통과하고 **`E3_transistor_amplifier_dae` `1/34`만 전 목표 오차(`1e-4..1e-10`)에서 전면 격리**(`radau5_mass` vs `julia_radauiia5_mass`, `fallback_used=true`, `dispute=2.720e-8`)된다. 여기에 **목표 대비 1% 상한(`dispute > 0.01 × target`)**을 적용한 결과, 목표 오차별 격리 현황은 다음과 같다:
- **`T = 1e-4`**: `1/34` 격리 (`E3`)
- **`T = 1e-6`**: `1/34` 격리 (`E3`)
- **`T = 1e-8`** (`dispute > 1e-10`): **`7/34` 격리** (`A3` `1.14e-10`, `A6` `4.15e-10`, `C2` `2.17e-10`, `C5` `2.61e-10`, `C6` `5.75e-10`, `D7` `6.33e-10`, `E3` `2.72e-8`)
- **`T = 1e-10`** (`dispute > 1e-12`): **`26/34` 격리** (`A8`, `B1`, `D6_n200..n1600`, `E4`, `E5`의 `8/34`만 비격리 평가)
- **Lens A 기준해 격리 규칙**: `aggregate.py`는 Lens A 후보 쌍에도 `dispute > 1e-9` 또는 `dispute > 0.01 × min(e_v, e_e)`를 동일 적용하여 총 **`188`개 후보 쌍**(`lens_a_ref_disputed_skipped_count = 188`)을 제외하였다.

### 4.2 전체 Lens B 슬롯 정합표 (`212` 전체 슬롯 -> `201` 기록 셀 -> `149` 평가 셀)

`(case_id, league)` 조합 `53`개(`L1`: `34`, `L2`: `19`) × 목표 오차 `4`개(`1e-4, 1e-6, 1e-8, 1e-10`) = 총 **`212` 슬롯**의 완전한 분해는 다음과 같다(`RESULT.json` `lens_b_cell_reconciliation`):

| 구분 | 전체 슬롯 | `EVALUATED` (평가) | `REFERENCE_DISPUTED` (기준해 격리) | `NO_ARM_PASSED` (도달 Arm 없음) | `lens_b_pareto_cells` 기록 수 |
| --- | ---: | ---: | ---: | ---: | ---: |
| **L1_blackbox** | 136 | **99** | 35 | 2 | 134 |
| **L2_structured** | 76 | **50** | 17 | 9 | 67 |
| **합계** | **212** | **149** | **52** | **11** | **201** |
| `T = 1e-4` | 53 | 51 | 1 | 1 | 52 |
| `T = 1e-6` | 53 | 49 | 1 | 3 | 50 |
| `T = 1e-8` | 53 | 39 | 11 | 3 | 50 |
| `T = 1e-10` | 53 | 10 | 39 | 4 | 49 |

---

## 5. League 1 (`L1_blackbox`) 및 League 2 (`L2_structured`) 결과

### 5.1 Lens A: 엄격 동일 오차 비교 (`max(e_v, e_e) / min(e_v, e_e) ≤ 1.25`, 블록 ID 짝지음)

> [!NOTE]
> **소표본 신뢰구간 통계 주의 (`n = 7` 블록)**: `n = 7`에서는 백분위 부트스트랩 95% CI가 `[x_(2), x_(6)]`에 근접하여 실제 분포-무관 포함률이 ~`87.5%`로 과소 포함된다. 따라서 아래 표에서는 **정확 분포-무관 `98.4%` 구간 `[x_(1), x_(7)]`**(`exact98`)을 주 지표로, `10,000`회 부트스트랩 95% 구간(`boot95`)을 참고로 병기하며, `549`개 쌍(`L1 516 + L2 33`)에 대한 다중비교 보정은 적용하지 않았으므로 기술통계(descriptive)로 해석한다.

| 외부 솔버 패밀리 (`L1_blackbox`) | 매칭 쌍 (`n`) | VigilODE 우세 (`n`, `%`) | 중앙 비율 `vig / ext` | 최솟값 (최대 우세) | 최댓값 (최대 열세) |
| --- | ---: | ---: | ---: | ---: | ---: |
| **Python SciPy 1.18.1** (`Radau`/`BDF`/`DOP853`/`LSODA`) | 75 | **74 (98.7%)** | **0.011×** | 0.001× | 1.85× |
| **Python JAX/Diffrax 0.7.2** (JIT warm) | 22 | **18 (81.8%)** | **0.019×** | 0.002× | 11.28× |
| **Hairer `RADAU5`** (Fortran 77) | 45 | **34 (75.6%)** | **0.628×** | 0.094× | 4.07× |
| **Julia SciML 1.12.7** (`OrdinaryDiffEq`) | 160 | **118 (73.8%)** | **0.516×** | 0.002× | 27.67× |
| **Netlib `DVODE`** (`IOPT=1`, Fortran 77) | 65 | **48 (73.8%)** | **0.071×** | 0.006× | 2.37× |
| **Rust `diffsol 0.16.1`** (`faer`) | 80 | **58 (72.5%)** | **0.454×** | 0.004× | 9.45× |
| **Hairer `RODAS`** (Fortran 77) | 29 | **21 (72.4%)** | **0.263×** | 0.005× | 3.71× |
| **SUNDIALS C 6.4.1** (`CVODE`/`IDA`) | 40 | **27 (67.5%)** | **0.619×** | 0.039× | 16.32× |
| **합계 (`L1_blackbox`)** | **516** | **398 (77.1%)** | — | `exact98<1`: `381` (`boot95`: `394`) | `exact98>1`: `104` (`boot95`: `113`) |
| **합계 (`L2_structured`)** | **33** | **25 (75.8%)** | — | `exact98<1`: `25` (`boot95`: `25`) | `exact98>1`: `8` (`boot95`: `8`) |

- **극단치 원인**: `L1_blackbox` 패밀리별 최대 열세 극단치는 `A1_robertson_1e11` 유한차분 야코비안(`vigilode_rodas5p_dense_fd` vs `julia_rodas5p_dense` `27.67×`, vs `scipy_lsoda` `1.85×`), `D7_adr_2d_mf_n4096` 무전처리 Krylov(`vigilode_rodas5p_mf` vs `cvode_bdf_spgmr` `16.32×`), `A10_kreiss_nonnormal_zerocross` 암시적 FD(`vigilode_rodas5p_dense_fd` vs `diffrax_tsit5_jit` `11.28×`, vs `diffsol_tsit45` `9.45×`), `C2_imex6_noncommuting_band_n1024`(`vigilode_rodas5p_banded_fd` vs `radau5_band` `4.07×`, vs `rodas_band` `3.71×`, vs `dvode_mf25` `2.37×`)에서 발생한다. `L2_structured` 최대 열세 극단치는 `D6_n800` `vigilode_w6_c3_jvp` vs `cvode_bdf_spgmr_bandpre` (`405.78×`), `D6_n200` `vigilode_w6_c3_jvp` vs `cvode_bdf_spgmr_bandpre` (`27.52×`), `C3` `vigilode_w6_c2_quintic_fourier` vs `diffrax_kencarp4_fft_jit` (`8.23×`)이다(`D6_n1600` `w6_c3_jvp` 5개 rtol은 `WALL_CAP_EXCEEDED`로 분리).

### 5.2 Lens B (`L1_blackbox`): 목표 오차 도달 최속 파레토 비교 (`target = 1e-6`, `1e-8`)

`L1_blackbox` 전체 `99`개 평가 셀에서 VigilODE는 5개 생태계 단일 최고 외부 솔버 대비 **`47/99` (`47.5%`) 우세, `52/99` (`52.5%`) 열세/동등**을 기록했다(`dense_trajectory`: `33/74` [`44.6%`], `endpoint_final_time`: `14/25` [`56.0%`]). 예산 매칭 Netlib `DVODE` (`IOPT=1`) 단독 비교에서는 **`55/69` (`79.7%`) 우세, `14/69` (`20.3%`) 열세**였다.

| 케이스 | 목표 오차 | VigilODE 최속 Arm (`ms`, 우승 `rtol`) | 5생태계 최속 외부 Arm (`ms`) | `vig/ext` | `DVODE` (`IOPT=1`, `ms`) | `vig/dvode` |
| --- | :---: | --- | --- | ---: | --- | ---: |
| `A1_robertson_1e11` | `1e-6` / `1e-8` | `rodas5p_dense` (`0.220` / `0.466`) | `julia_rodas5p_dense` (`0.292` / `0.662`) | **`0.75×` / `0.70×`** | `mf22`/`mf21` (`5.90` / `7.88`) | `0.04×` / `0.06×` |
| `A2_hires` | `1e-6` / `1e-8` | `rodas5p_dense_fd`/`dense` (`0.151` / `0.343`) | `julia_rodas5p_dense` (`0.189` / `0.575`) | **`0.80×` / `0.60×`** | `mf21` (`2.50` / `5.27`) | `0.06×` / `0.06×` |
| `A3_oregonator` | `1e-6` (`1e-8`: 격리) | `rodas5p_dense` (`0.808`) | `julia_radauiia5_dense` (`1.150`) | **`0.70×`** | `mf21` (`19.97`) | `0.04×` |
| `A4_vdp_mu10` | `1e-6` / `1e-8` | `dopri5_dense` (`0.172` / `0.258`) | `diffsol_tsit45` (`0.120` / `0.230`) | `1.43×` / `1.12×` | `mf22`/`mf10` (`5.82` / `31.31`) | `0.03×` / `0.01×` |
| `A5_vdp_mu1000` | `1e-6` / `1e-8` | `rodas5p_dense_fd`/`dense` (`0.461` / `1.253`) | `julia_auto_tsit5_rodas5p` (`0.654` / `1.379`) | **`0.70×` / `0.91×`** | `mf22` (`13.33`) / `NONE` | `0.03×` / `N/A` |
| `A6_vdp_mu1e6` | `1e-6` (`1e-8`: 격리) | `rodas5p_dense_fd` (`0.650`) | `julia_rodas5p_dense` (`1.225`) | **`0.53×`** | `mf22` (`18.85`) | `0.03×` |
| `A7_pollution20` | `1e-6` / `1e-8` | `rodas5p_dense_fd`/`dense` (`0.127` / `0.303`) | `rodas_dense` (`0.170`) / `julia_rodas5p` (`0.256`) | **`0.75×`** / `1.19×` | `mf21`/`mf22` (`0.94` / `1.75`) | `0.14×` / `0.17×` |
| `A8_e5_ultrascale` | `1e-6` / `1e-8` | `rodas5p_dense_fd` (`0.150` / `0.150`) | `rodas_dense` (`0.336`) / `julia_rodas5p` (`0.347`) | **`0.45×` / `0.43×`** | `mf22` (`5.26` / `8.45`) | `0.03×` / `0.02×` |
| `A9_regime_burst` (12-pt) | `1e-6` / `1e-8` | `rodas5p_dense` (`0.596` / `1.589`) | `julia_auto` (`0.547`) / `diffsol_bdf` (`1.346`) | `1.09×` / `1.18×` | `mf21` (`6.37` / `11.94`) | `0.09×` / `0.13×` |
| `A10_kreiss_nonnormal` | `1e-6` / `1e-8` | `dopri5_dense` (`1.140` / `2.672`) | `julia_auto` (`0.508`) / `julia_vern7` (`0.712`) | `2.25×` / `3.75×` | `mf10` (`19.24` / `33.75`) | `0.06×` / `0.08×` |
| `B1_midpoint_prothero` | `1e-6` / `1e-8` | `dense_off` (`0.043`, `1e-7`) / `dense` (`0.126`, `1e-7`) | `diffsol_bdf_dense` (`0.120` / `0.157`) | **`0.36×` / `0.80×`** | `mf21` (`0.47` / `0.75`) | `0.09×` / `0.17×` |
| `B2_midpoint_vdp50` | `1e-6` / `1e-8` | `dense_off` (`0.030`, `1e-5` / `0.067`, `1e-7`) | `rodas_dense` (`0.098`) / `julia_rodas5p` (`0.158`) | **`0.30×` / `0.42×`** | `mf21` (`1.32` / `2.05`) | `0.02×` / `0.03×` |
| `B3_n64` (`m=16/128/1024`) | `1e-6` | `rodas5p_banded` (`0.162` / `0.285` / `0.872`) | `radau5`/`rodas_band` (`0.186` / `0.225` / `0.554`) | **`0.87×`** / `1.27×` / `1.58×` | `mf24` (`0.39` / `0.42` / `0.65`) | `0.41×` / `0.67×` / `1.34×` |
| `B4_n256` (`m=16/128/1024`) | `1e-6` | `rodas5p_banded` (`0.620` / `0.935` / `2.809`) | `radau5`/`diffsol_bdf` (`0.562` / `0.715` / `1.673`) | `1.10×` / `1.31×` / `1.68×` | `mf24` (`0.95` / `1.04` / `2.04`) | `0.65×` / `0.90×` / `1.38×` |
| `C1_imex6_band_n256` | `1e-6` / `1e-8` | `rodas5p_banded` (`4.179` / `9.456`) | `radau5_band` (`1.700`) / `dvode_mf25` (`4.300`) | `2.46×` / `2.20×` | `mf24`/`mf25` (`2.19` / `4.30`) | `1.91×` / `2.20×` |
| `C2_imex6_band_n1024` | `1e-6` (`1e-8`: 격리) | `rodas5p_banded` (`18.331`) | `dvode_mf25` (`6.343`) | `2.89×` | `mf25` (`6.34`) | `2.89×` |
| `C3_burgers_n256` (12-pt) | `1e-6` / `1e-8` | `rodas5p_dense` (`23.481` / `59.455`) | `julia_rodas5p_klu` (`2.292` / `4.879`) | **`10.25×` / `12.19×`** | `NONE` | `N/A` |
| `C4_bruss_2d_n512` | `1e-6` / `1e-8` | `rodas5p_sparse` (`9.605` / `23.934`) | `julia_fbdf`/`rodas5p_klu` (`4.716` / `9.757`) | `2.04×` / `2.45×` | `NONE` | `N/A` |
| `C5_bruss_2d_n2048` | `1e-6` (`1e-8`: 격리) | `rodas5p_sparse` (`54.317`) | `julia_rodas5p_klu` (`43.979`) | `1.24×` | `NONE` | `N/A` |
| `C6_bruss_2d_n4096` | `1e-6` (`1e-8`: 격리) | `rodas5p_sparse` (`130.028`) | `julia_rodas5p_klu` (`120.761`) | `1.08×` | `NONE` | `N/A` |
| `D6_fisher_n200/400/800/1600` | `1e-6` | `rodas5p_banded` (`0.39`/`0.78`/`1.69`/`3.23`, `1e-4`*) | `radau5_band` (`0.50`/`0.93`/`1.83`/`3.58`, `1e-4`*) | **`0.78×–0.93×`** | `mf24` (`0.63`/`1.21`/`2.04`/`3.76`) | **`0.62×–0.86×`** |
| `D6_fisher_n200/400/800/1600` | `1e-8` | `rodas5p_banded` (`0.39`/`0.78`/`1.69`/`3.23`, `1e-4`*) | `radau5_band` (`0.50`/`0.93`/`1.83`/`3.58`, `1e-4`*) | **`0.78×–0.93×`** | `mf24` (`1.56`/`2.33`/`3.91`/`7.18`) | **`0.25×–0.45×`** |
| `D7_adr_2d_mf_n4096` | `1e-6` (`1e-8`: 격리) | `rodas5p_sparse` (`92.113`) | `julia_fbdf_gmres` (`22.417`) | `4.11×` | `NONE` | `N/A` |
| `E1_robertson_dae` | `1e-6` / `1e-8` | `rodas5p_mass` (`0.917` / `2.059`) | `julia_rodas5p_mass` (`0.187` / `0.393`) | **`4.90×` / `5.24×`** | `NONE` | `N/A` |
| `E2_akzo_nobel_dae` | `1e-6` / `1e-8` | `rodas5p_mass` (`0.470` / `1.103`) | `radau5`/`julia_radau` (`0.142` / `0.342`) | **`3.31×` / `3.22×`** | `NONE` | `N/A` |
| `E4_high_freq_events` (9/9 게이트) | `1e-6` / `1e-8` | `rodas5p_events` (`0.331`, `1e-6` / `0.532`, `1e-8`) | `julia_callback` (`0.597` / `1.237`) | **`0.55×` / `0.43×`** | `NONE` | `N/A` |
| `E5_grazing_events` (`B=4/4` 게이트) | `1e-6` / `1e-8` | `rodas5p_events` (`0.252`, **`1e-8`** / `0.252`, `1e-8`) | `cvode_root` (`0.221`, **`1e-7`**) / `julia_callback` (`0.501`, `1e-8`) | **`1.14×`** / **`0.50×`** | `NONE` | `N/A` |

- **`B1`/`B2` 기능 귀속 분리 (허용오차 비례성 vs Lens B 속도)**:
  - **연속 오차 제어 기본 ON(`vigilode_rodas5p_dense`)의 실제 효과는 허용오차 비례성(tolerance proportionality) 및 중간점 거품 억제**이다: `B1` `rtol=1e-6`에서 ON은 `err=4.63e-8` (`0.092 ms`)을 달성하는 반면 OFF(`dense_off`)는 `1.03e-5` (`10×` 이탈), `radau5_dense`는 `9.81e-4`, `julia_radauiia5_dense`는 `3.83e-3`으로 거품 오차가 크게 발생한다.
  - 반면 **Lens B 파레토 속도**에서는 `B1/B2` `1e-6`/`1e-8` 4셀 중 3셀(`B1 1e-6` `0.36×`, `B2 1e-6` `0.30×`, `B2 1e-8` `0.42×`; `T=1e-4`의 `B1` `0.56×`, `B2` `0.30×`까지 포함하면 **6셀 중 `5/6`**)을 **`vigilode_rodas5p_dense_off`**가 우승했고, `dense` (ON)는 `B1 1e-8` (`0.126 ms` @ `rtol=1e-7`, `0.80×` vs `dense_off` `0.131 ms` @ `rtol=1e-9`)에서만 우승했다. 오차-대-`rtol` 곡선은 `B1` 전 7단(`1e-4..1e-10`)에서 엄격 단조 감소하며 `B2`에서는 `1e-9`까지 단조 감소 후 `1e-9`/`1e-10`에서 기준해 불일치 바닥(`1.42e-11`)에 포화(plateau)하므로 비단조 '행운 단(lucky rung)'은 없다. 동일 스텝 수 기준 연속 오차 제어 ON의 추가 비용은 `B2`에서 **`1.24–1.85×`**(`40`스텝 `1.85×`, `83`스텝 `1.55×`, `180`스텝 `1.33×`, `376/377`스텝 `1.25×`, `735`스텝 `1.24×`; `B1` 스텝당 비 `~1.1–1.6×`) 수준이다.
- **(*) `D6_c5` 허용오차 사다리 하한 효과 (Tolerance-Ladder Floor)**: `D6_c5`에서는 `vigilode_rodas5p_banded`와 `vigilode_mf_precond_line_spd` (및 L1 `radau5_band`) 모두 가장 느슨한 `rtol=1e-4` 단에서 이미 `err=3.74e-9` (4자릿수 과잉 정밀)에 도달하므로 `1e-6`과 `1e-8`이 동일한 실행 시간을 공유한다. 이로 인해 L2 `mf_precond_line_spd`는 `1e-6`에서 `cvode_bdf_spgmr_bandpre`에 `1.20–1.46×` 패배하고 `1e-8`에서는 `0.43–0.51×` 승리한다. 로그-선형 파레토 보간 시간(`interpolated_pareto_seconds`)을 적용해도 `D6_n1600` L2 `1e-8`에서 `18.97 ms` vs `cvode_bdf_spgmr_bandpre` 보간 `27.77 ms` (`0.68×`)로 방향은 동일하다(`n=200..800` 보간: `2.42/4.76/9.57 ms` vs `4.18/7.51/14.37 ms`).
- **`A9` 엔드포인트 전용 격리 진단 (`endpoint_only_subchecks`, `14`행)**: `vigilode_auto`(`0.98–7.90 ms`)와 `vigilode_switching`(`0.48–7.34 ms`)은 종단 오차 `2.1e-7..4.1e-13`을 달성했으나 12점 궤적 미지원으로 `OUTPUT_GRID_UNSUPPORTED`로 격리되었다.

### 5.3 Lens B (`L2_structured`): 구조 활용 경로 비교 및 커버리지 주의

> [!WARNING]
> **L2 `dense_trajectory` 커버리지 희소성 주의**: `L2_structured_dense_trajectory` (`30` 평가 셀: VigilODE 우세 `15`, VigilODE 단독 통과 `15`, 외부 우세 `0`)는 `B3`/`B4`와 `E4`/`E5`에 구조화 외부 피어가 거의 없기 때문에(예: `B3`/`B4`는 `fortran_irkc` 1종 또는 `NONE`, `E4`/`E5`는 `ne=0`) 나타난 결과이며 절대 우위를 뜻하지 않는다. 특히 `B3_n64_m16` L2에서 `vigilode_w6_c2_quintic_band` (`1.048 ms`)는 `fortran_irkc` (`6,967 ms`)를 이기지만 VigilODE 자체의 L1 `vigilode_rodas5p_banded` (`0.162 ms`)보다는 **`6.5×` 느리다**.

| 케이스 | 목표 오차 | VigilODE L2 최속 Arm (`ms`) | 외부 L2 최속 Arm (`ms`, 보간 `ms`) | `vig/ext` | 비고 |
| --- | :---: | --- | --- | ---: | --- |
| `C1_imex6_band_n256` | `1e-6` / `1e-8` | `vigilode_imex_ark` (`10.10` / `45.71`) | `arkode_imex_klu` (`35.64` / `142.53`) | **`0.28×` / `0.32×`** | VigilODE IMEX가 `3.1–3.5×` 우세 |
| `C2_imex6_band_n1024` | `1e-6` (`1e-8`: 격리) | `vigilode_imex_ark` (`73.36`) | `arkode_imex_klu` (`118.26`) | **`0.62×`** | `1.61×` 우세 |
| `C3_burgers_n256` | `1e-6` / `1e-8` | `vigilode_w6_c1_fourier` (`3.63` / `9.76`) | `diffrax_kencarp4_fft_jit` (`10.46`) / `NONE` | **`0.35×`** / 단독 | `1e-8`은 `w6_c1_fourier`만 달성 |
| `D6_fisher_n200..1600` | `1e-6` | `mf_precond_line_spd` (`2.42`/`4.76`/`9.57`/`18.97`) | `cvode_spgmr_bandpre` (`2.01`/`3.55`/`6.69`/`13.03`) | `1.20×–1.46×` | 사다리 하한 효과로 `1e-6` 4/4 열세 |
| `D6_fisher_n200..1600` | `1e-8` | `mf_precond_line_spd` (`2.42`/`4.76`/`9.57`/`18.97`) | `cvode_spgmr_bandpre` (`5.64`/`9.97`/`19.32`/`37.29`; 보간 `4.18`/`7.51`/`14.37`/`27.77`) | **`0.43×–0.51×`** (보간 `0.58–0.68×`) | `1e-8`에서 `line_spd` 우세 |
| `D7_adr_2d_mf_n4096` | `1e-6` (`1e-8`: 격리) | `mf_precond_separable` (`123.21`) | `cvode_spgmr_bandpre` (`964.04`) | **`0.13×`** | L2 `7.8×` 우세 (단 L1 `julia_fbdf_gmres` `22.4 ms`보다 느림) |
| `B3/B4` (`m=16..1024`) | `1e-6` / `1e-8` | `w6_c2_quintic_band` (`1.05..167.34`) | `fortran_irkc` (`6,894..6,967`) / `NONE` | `0.00×` / 단독 | 커버리지 희소 + `m=16->1024`에서 `B3` `41.0×` / `B4` `35.0×` 급증 |
| `C4/C5` (`target=1e-4`) | `1e-4` | 없음 (`n_vigilode_arms = 0`) | `fortran_irkc` (`11,825` / `45,259`) | 커버리지 갭 `2`셀 | 반례 라벨: `vigilode_no_l2_arm_coverage_gap` |

---

## 6. 생애주기 분리: Cold Process vs Warm Single-Solve vs Workspace Reuse

### 6.1 Cold Process 시작-종료 비용 (`cold_process_seconds`, `rtol=1e-6`)

| 케이스 | VigilODE (`ms`) | Diffsol (`ms`) | C SUNDIALS (`ms`) | Fortran (`ms`) | SciPy (`ms`) | Diffrax JIT (`ms`) | Julia JIT (`ms`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `A1_robertson_1e11` | `rodas5p_dense`: **`6.03`** | `bdf_dense`: **`5.83`** | `cvode`: `44.49` | `radau5`: `56.55` / `dvode`: `61.65` | `348.82` | `2,186.55` | `19,588.50` |
| `C3_burgers_n256` | `w6_c2_fourier`: **`24.02`** | — | `arkode_fftw`: `52.70` | — | — | `1,852.61` | `39,203.15` |
| `C4_bruss_2d_n512` | `rodas5p_sparse`: **`27.56`** | `bdf_sparse`: `28.48` | `cvode_klu`: `50.47` | — | — | — | `19,701.91` |

단발 프로세스 실행에서는 AOT Rust(`VigilODE`, `Diffsol`)가 `6–28 ms`로 Julia(`19.6–39.2 s`) 및 Diffrax(`1.85–2.19 s`) 대비 압도적으로 빠르나, `A1`에서는 `diffsol_bdf_dense` (`5.83 ms`)가 `vigilode_rodas5p_dense` (`6.03 ms`)보다 앞서 1건의 반례(`vigilode_slower_cold_process`)로 기록되었다.

### 6.2 심볼릭 분해 재사용 (`workspace_reuse_solve_seconds`, `rtol` 매칭 기준)

> [!NOTE]
> 아래 `0/6` 패배는 **동일 `rtol` 매칭** 기준이며, 각 셀 실제 우승 Arm은 `C4`/`C5` 4셀에서 **`julia_fbdf_klu_reuse`**, `C6` 2셀에서 **`diffsol_bdf_sparse`**이다(`cvode_bdf_klu_reuse`는 0승). 각 셀 우승 Arm 대비 `vigilode_rodas5p_prepared_sparse`의 실제 오차 우세는 `julia_fbdf_klu_reuse` 대비 **`2.8–7.7×`**(`C4 1e-6` `3.6×`, `C4 1e-8` `7.7×`, `C5 1e-6` `3.5×`, `C5 1e-8` `2.8×`), `diffsol_bdf_sparse` 대비 **`11.7–36.4×`**(`C6 1e-6` `11.7×`, `C6 1e-8` `36.4×`)이다. 단 **오차 매칭 기준으로 재비교해도 VigilODE는 최소 `5/6` 셀에서 열세**다(`C4`/`C5` 4셀 모두에서 `julia_rodas5p_klu_reuse`가 VigilODE보다 **더 작은 오차와 더 빠른 속도**를 동시 달성하며, `C6 1e-6`에서도 `diffsol_bdf_sparse@1e-8` [`5.60e-8`, `126.10 ms`]가 VigilODE@`1e-6` [`1.02e-7`, `161.41 ms`]를 앞선다; 유일한 오차-매칭 우세 가능 구간은 `C6 ~1.5e-9` 수준뿐). 또한 `vs_fresh = 0.0` 비트 일치는 `julia_rodas5p_klu_reuse`와 `cvode_bdf_klu_reuse`에서도 동일하게 달성되므로 VigilODE 고유 이점이 아니다(반면 `julia_fbdf_klu_reuse` 및 `diffsol_bdf_sparse`는 비-0 `vs_fresh` `1.1e-10..8.5e-7`를 보임).

| 케이스 (`rtol`) | `vigilode_prepared_sparse` (`ms` / `err` / `vs_fresh`) | `diffsol_bdf_sparse` (`ms` / `err` / `vs_f`) | `cvode_klu_reuse` (`ms` / `err` / `vs_f`) | `julia_rodas5p_klu_reuse` (`ms` / `err` / `vs_f`) | `julia_fbdf_klu_reuse` (`ms` / `err` / `vs_f`) |
| --- | --- | --- | --- | --- | --- |
| `C4_n512` (`1e-6`) | `10.96` / `1.08e-7` / `0.0` | `10.87` / `1.16e-6` / `7.8e-7` | `6.53` / `1.02e-6` / `0.0` | `6.06` / `5.80e-8` / `0.0` | **`4.52`** / `3.89e-7` / `8.5e-7` |
| `C4_n512` (`1e-8`) | `22.42` / `1.43e-9` / `0.0` | `12.56` / `5.03e-8` / `1.1e-10` | `11.07` / `3.55e-8` / `0.0` | `13.26` / `8.47e-10` / `0.0` | **`7.76`** / `1.10e-8` / `9.5e-9` |
| `C5_n2048` (`1e-6`) | `70.33` / `1.08e-7` / `0.0` | `111.74` / `1.34e-6` / `2.2e-8` | `61.56` / `1.26e-6` / `0.0` | `60.90` / `4.21e-8` / `0.0` | **`45.27`** / `3.79e-7` / `9.7e-8` |
| `C5_n2048` (`1e-8`) | `147.03` / `1.53e-9` / `0.0` | `119.00` / `4.41e-8` / `1.2e-10` | `100.54` / `2.74e-8` / `0.0` | `133.88` / `6.40e-10` / `0.0` | **`63.00`** / `4.35e-9` / `5.7e-9` |
| `C6_n4096` (`1e-6`) | `161.41` / `1.02e-7` / `0.0` | **`94.79`** / `1.20e-6` / `6.1e-7` | `158.17` / `1.18e-6` / `0.0` | `186.19` / `4.22e-8` / `0.0` | `140.68` / `4.18e-7` / `9.7e-8` |
| `C6_n4096` (`1e-8`) | `344.44` / `1.54e-9` / `0.0` | **`126.10`** / `5.60e-8` / `4.4e-8` | `319.04` / `1.88e-8` / `0.0` | `400.84` / `6.41e-10` / `0.0` | `185.47` / `1.15e-8` / `4.3e-9` |

`C6_n4096`에서 동일 알고리즘인 `julia_rodas5p_klu_reuse` 대비로는 `1.15–1.16×` 우세하나, BDF 재사용군 대비로는 `6/6` 전 셀 열세(`C6 1e-8` `diffsol_bdf_sparse` 대비 `2.73×` 느림)로 전량 반례 기록되었다.

---

## 7. Suite D: `mol::v2_r2` 연산자 비교(20케이스) 및 `D6_c5` 대규모 전처리·Wall-Cap 분석

### 7.1 `mol::v2_r2` 20케이스 결과 및 `D2`/`D3` 기준해 이중선형 보간 편향 공개

> [!WARNING]
> **`D2`/`D3` 비단조 격자 세분화 결함 (`mol_reference_bilinear_interp_nonmonotone`) 및 비-요인 설계 공개**
> - **설계 비대칭**: `D1` (`8³`/`12³`), `D4` (`16×32`/`24×48`), `D5` (`16×32`/`24×48`)는 해석적 닫힌해(exact closed-form PDE truth)를 사용하는 **정확한 2×2 요인 설계**이다. 반면 `D2`·`D3`는 `r=1`이 `24/32`, `r=2`가 `16/24` 격자이므로 `24×24` 한 격자만 겹치는 **부분 중첩 설계**이다(완전 2×2 요인 아님).
> - **비단조 세분화 원인 규명**: `D2_r2` (`16×16`: `1.270e-3` -> `24×24`: `5.822e-3`, **`4.58×` 악화**) 및 `D3_r2` (`16×16`: `2.348e-5` -> `24×24`: `5.897e-4`, **`25.1×` 악화**)의 격자 세분화 역전은 적분기가 아니라 [`mol_suite.rs:265-280`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/benchmarks/adversarial_v03_exp2/rust_runner/src/mol_suite.rs#L265-L280)의 **2차 이중선형 보간 투영 결함** 때문이다. 기준 격자 `m_ref=48` (자체도 VigilODE `Rodas5P` `rtol=1e-9`로 적분)에서 홀수 비율 `m=16` (`48/16=3`)은 셀 중심이 정확히 일치(`tx=ty=0.0`, 보간 오차 `0`)하는 반면, 짝수 비율 `m=24` (`48/24=2`)은 모든 셀 중심이 미세 셀 정중앙(`tx=ty=0.5`)에 놓여 `O((1/48)^2)` 2차 보간 편향이 4차 `r=2` 이산화 오차를 압도한다. 이 2건은 반례 장부(`mol_reference_bilinear_interp_nonmonotone`)에 등록했으며, `D2/D3` 공간 오차는 **오염된 진단치**로 격하한다(동일 수출 CSC 행렬을 푸는 시간적분기 속도 비교는 영향 없음).

| MOL 케이스 | `r` | VigilODE 최속 (`ms`) | 외부 최속 (`ms`) | `vig/ext` | 실측 PDE 상대 $L^2_W$ 오차 (전 케이스 `tdom=False`) |
| --- | :-: | --- | --- | ---: | ---: |
| `D1_r1_8x8x8` / `12x12x12` | 1 | `line_penta` (`8.48` / `40.61`) | `julia_fbdf_gmres` (`1.93` / `6.43`) | `4.40×` / `6.31×` | `3.423e-2` / `1.481e-2` (해석해) |
| `D1_r2_8x8x8` / `12x12x12` | 2 | `line_spd` (`8.47` / `35.83`) | `julia_fbdf_gmres` (`2.21` / `9.09`) | `3.83×` / `3.94×` | **`7.613e-3` / `1.837e-3`** (`r1/r2`: `4.50×` / `8.06×`) |
| `D2_r1_24x24` / `32x32` | 1 | `line_penta` (`4.83` / `8.78`) | `cvode_bdf_spgmr` (`2.17` / `3.83`) | `2.23×` / `2.29×` | `1.089e-2` / `7.136e-3` *(보간 오염)* |
| `D2_r2_16x16` / `24x24` | 2 | `line_penta` (`1.55` / `4.13`) | `cvode_bdf_spgmr` (`1.19` / `2.29`) | `1.31×` / `1.80×` | `1.270e-3` / `5.822e-3` *(세분화 `4.58×` 역전; `24²` `r1/r2=1.87×`)* |
| `D3_r1_24x24` / `32x32` | 1 | `line_spd`/`penta` (`5.86` / `11.45`) | `cvode_bdf_spgmr` (`1.83` / `3.22`) | `3.21×` / `3.56×` | `6.476e-4` / `4.744e-4` *(보간 오염)* |
| `D3_r2_16x16` / `24x24` | 2 | `line_spd` (`2.44` / `5.72`) | `cvode_bdf_spgmr` (`0.93` / `1.91`) | `2.61×` / `3.00×` | `2.348e-5` / `5.897e-4` *(세분화 `25.1×` 역전; `24²` `r1/r2=1.10×`)* |
| `D4_r1_16x32` / `24x48` | 1 | `line_penta` (`2.70` / `7.49`) | `julia_fbdf`/`rodas5p_klu` (`1.65` / `4.61`) | `1.64×` / `1.63×` | `1.002e-3` / `4.461e-4` (해석해) |
| `D4_r2_16x32` / `24x48` | 2 | `line_penta` (`3.10` / `9.49`) | `julia_fbdf_gmres` (`2.12` / `10.60`) | `1.46×` / **`0.90×`** | **`2.289e-4` / `7.517e-5`** (`r1/r2`: `4.38×` / `5.93×`) |
| `D5_r1_16x32` / `24x48` (구면 `Y10`) | 1 | `line_spd` (`0.97` / `2.45`) | `julia_rodas5p_gmres`/`klu` (`0.66` / `2.72`) | `1.46×` / **`0.90×`** | `2.477e-4` / `1.101e-4` (해석해) |
| `D5_r2_16x32` / `24x48` (구면 `Y10`) | 2 | `line_spd` (`3.07` / `9.66`) | `julia_fbdf_gmres` (`1.90` / `7.44`) | `1.62×` / `1.30×` | **`4.928e-4` / `2.210e-4`** (`r1/r2`: **`0.50×`, `2.0×` 악화**) |

- **전 격자 매칭 `r=2 vs r=1` 정확도 요약**: `D1` `8³` `4.50×` / `12³` `8.06×`, `D4` `16×32` `4.38×` / `24×48` `5.93×` 개선; `D5` 구면 축대칭 `Y10`은 극 전이 링 때문에 `16×32`·`24×48` 모두 **`0.50×` (`2.0×` 악화)**; `D2 24²` (`1.87×`)·`D3 24²` (`1.10×`)는 보간 편향 오염.
- **동일 `r` 적분기 패배(`18/20`)의 정확한 원인**: 16건은 BDF 계열(`julia_fbdf_gmres`, `cvode_bdf_spgmr`) 대비 열세였으나, **`D4_r1_24x48` (`julia_rodas5p_klu`, `1.63×`)** 및 **`D5_r1_16x32` (`julia_rodas5p_gmres`, `1.46×`)** 2건은 **동일 8단계 `Rodas5P` 방법군**인 Julia 구현에 패배하였다. 따라서 `18/20` 열세는 단순한 방법군 차이(Rodas5P vs BDF)뿐 아니라 **VigilODE `Rodas5P`의 스텝당 선형해법·구현 오버헤드**가 복합 작용한 결과이다.

### 7.2 `D6_c5_fisher_kpp` (`n=800, 1600`, `rtol=1e-5`) 전처리 효과 및 `WALL_CAP_EXCEEDED` 재분류

| Arm (`D6_c5_fisher_kpp`, `rtol=1e-5`) | `n=800` 시간 (`ms`) / `err` / `iters` | `n=1600` 시간 (`ms`) / `err` / `iters` |
| --- | --- | --- |
| **`dvode_mf24` (L1, Fortran, `rtol=1e-5` 최속)** | **`2.04 ms`** / `6.15e-8` / direct | **`3.76 ms`** / `6.14e-8` / direct |
| `vigilode_rodas5p_banded` (L1) | `2.45 ms` / `6.98e-10` / direct | `4.74 ms` / `6.99e-10` / direct |
| `radau5_band` (L1, Fortran) | `2.47 ms` / `2.47e-9` / direct | `4.89 ms` / `2.47e-9` / direct |
| `diffsol_bdf_sparse` (L1, Rust) | `4.41 ms` / `4.86e-8` / direct | `12.46 ms` / `4.99e-8` / direct |
| `cvode_bdf_band` (L1, C) | `5.41 ms` / `6.15e-8` / direct | `10.74 ms` / `6.14e-8` / direct |
| `cvode_bdf_spgmr_bandpre` (L2, C) | `9.74 ms` / `3.18e-7` / `81` | `19.08 ms` / `9.42e-8` / `84` |
| `vigilode_mf_precond_line_spd` (L2) | `14.31 ms` / `6.98e-10` / `831` | `28.03 ms` / `6.99e-10` / `831` (차원 무관) |
| `fortran_pirock` (L2) | `743.2 ms` / `3.05e-8` / `0` | `1,676.5 ms` / `1.36e-8` / `0` |
| `julia_fbdf_gmres` / `julia_rodas5p_gmres` / `cvode_spgmr` (무전처리) | `921` / `1,980` / `2,710 ms` | `7,165` / `15,436` / `14,725 ms` |
| `vigilode_w6_c3_jvp` (L2, 무전처리) | `11,347.5 ms` / `2.87e-10` / `445,924` | **`WALL_CAP_EXCEEDED`** (진단 원시: `85.60 s > 60 s`, 전 5단 `78.1–113.0 s`) |
| `vigilode_rodas5p_mf` (L1, 무전처리) | `29,409.5 ms` / `7.00e-15` / `1,012,640` | **`TIMEOUT_INCOMPLETE`** (`5/5` 전 `rtol`) |
| `fortran_irkc` (L2) | `36,264.2 ms` / `1.23e-8` / `0` | **`TIMEOUT_INCOMPLETE`** |

`aggregate.py`는 `warm_single_solve_seconds > wall_cap_s` (`60 s`) 규칙을 전 Arm에 균일 적용하여 `D6_n1600` `vigilode_w6_c3_jvp` 5개 rtol(`78.13, 85.60, 92.22, 98.04, 112.98 s`)을 **`WALL_CAP_EXCEEDED`**로 재분류하고 Lens A/B에서 제외(`failure_ledger` + `wall_cap_overrun_diagnostic` 별도 보존)하였다.

---

## 8. Suite E: Index-1 DAE (`E1–E3`) 및 적대적 이벤트 근 탐지 (`E4–E5`)

### 8.1 Index-1 질량행렬 DAE (`E1`, `E2`, `E3`)
- `E1_robertson_dae`: 두 비교를 구분한다. (1) **동일 `rtol=1e-6`**에서 `vigilode_rodas5p_mass` (`0.917 ms`, `98`스텝, `1,796`회 선형해법 = `18.3회/스텝`)는 동일 8단계 `Rodas5P`인 `julia_rodas5p_mass` (`0.285 ms`, `151`스텝, `1,208`회 = `8.0회/스텝`) 대비 **`3.22×` 느리다**. 총 선형해법 횟수 비율은 `1,796/1,208 = 1.49×`에 불과하므로, 선형해법 횟수는 `3.22×` 격차 중 **최대 ~`1.5×`만 설명**하며 나머지 **~`2.2×`는 미분해된 해법당/스텝당 구현·할당 오버헤드**에 해당하는 것으로 추정된다(정밀 프로파일링은 후속 과제). (2) **Lens B 파레토**(`T=1e-6 / 1e-8`)에서는 `julia_rodas5p_mass`가 더 느슨한 `rtol`(`1e-4` `0.187 ms`, `1e-7` `0.393 ms`)로 목표 오차를 달성해 격차가 **`4.90–5.24×`**로 벌어진다.
- `E2_akzo_nobel_dae`: Lens B 우승군은 다른 방법군인 Radau IIA (`radau5_mass` `0.142 ms` @ `1e-6`, `julia_radauiia5_mass` `0.342 ms` @ `1e-8`)로서 VigilODE가 **`2.84–3.31×` 열세**이다. 참고로 동일 `rtol=1e-6`에서 `vigilode_rodas5p_mass` (`0.697 ms`, `56`스텝, `1,008`회 선형해법) vs `julia_rodas5p_mass` (`0.257 ms`, `92`스텝, `736`회) 역시 `1.37×` 선형해법 비 대비 `2.71×` 시간 비를 보여, `E2` 열세는 VigilODE 구현 오버헤드와 Radau IIA의 방법군 이점이 복합 작용한 결과로 해석된다.
- `E3_transistor_amplifier_dae` (기준해 `2.72e-8` 격리, 참고 진단): `rtol=1e-6`에서 `vigilode_rodas5p_mass`는 `COMPLETE_OK` (`err=1.98e-7`)로 수렴한 반면 `diffsol_bdf_mass` (`7/7 STAGNATION`)와 `julia_fbdf_mass` (`STEP_LIMIT_EXCEEDED`/`STAGNATION`)는 실패했다. 단 **속도 측면에서 `vigilode_rodas5p_mass` (`59.09 ms`)는 `radau5_mass` (`5.70 ms`) 대비 `10.4×`, `julia_radauiia5_mass` (`6.35 ms`) 대비 `9.3×`, `julia_rodas5p_mass` (`12.70 ms`) 대비 `4.7×` 느렸다**(`ida_dense`는 `71.93 ms`).

### 8.2 적대적 이벤트 탐지 (`E4` 9근, `E5` 접선 `A` 2근 + 스텝내 이중교차 `B` 4근)

| 케이스 (`rtol`) | Arm | 시간 (`ms`) | `E4` (9근) / `E5-A` 접선 (2근) | `E5-B` 스텝내 이중교차 (4근) | 최대 근 시각 오차 (`s`) |
| --- | --- | ---: | :---: | :---: | ---: |
| `E4` (`1e-6`) | **`vigilode_rodas5p_events`** | **`0.331`** | **`9/9`** (`miss=0, spur=0`) | — | `1.84e-7` |
| `E4` (`1e-6`) | `julia_callback` / `cvode_root` | `0.597` / `0.629` | `9/9` / `9/9` | — | `2.29e-7` / `1.56e-5` |
| `E4` (`1e-6`) | `scipy_events` / `vigilode_poly_events` | `110.21` / **`128.16`** | `9/9` / `9/9` | — | `4.03e-8` / `1.84e-7` |
| `E5` (`1e-5`) | `vigilode_rodas5p_events` / `julia_callback` / `vigilode_poly` | `0.104` / `0.297` / `84.01` | `0/2` | **`4/4`** / **`4/4`** / **`4/4`** | `4.59e-5` / `2.73e-5` / `4.59e-5` |
| `E5` (`1e-6`) | **`julia_callback`** (L1, 10-pt interp) / **`vigilode_poly_events`** (L2) | **`0.326`** / **`104.79`** | `0/2` | **`4/4`** / **`4/4`** | `3.21e-6` / `2.14e-6` |
| `E5` (`1e-6`) | `vigilode_rodas5p_events` / `cvode_root` / `scipy` | `0.134` / `0.144` / `17.70` | `0/2` | **`0/4`** (전량 누락 -> 이벤트 게이트 탈락) | `N/A` |
| `E5` (`1e-7`) | **`cvode_root`** / `julia_callback` / `vigilode_poly` | **`0.221`** / `0.394` / `147.27` | `0/2` | **`4/4`** / **`4/4`** / **`4/4`** | `4.36e-5` / `4.47e-7` / `8.30e-8` |
| `E5` (`1e-7`) | `vigilode_rodas5p_events` / `scipy_events` | `0.181` / `30.34` | `0/2` | **`0/4`** / **`2/4`** (이벤트 게이트 탈락) | `N/A` / `5.27e-7` |
| `E5` (`1e-8`) | `vigilode_rodas5p_events` / `julia_callback` / `scipy` / `vigilode_poly` | **`0.252`** / `0.501` / `51.32` / `194.57` | `0/2` | **`4/4`** (4종) | **`2.88e-9`** / `4.85e-8` / `9.20e-8` / `2.88e-9` |
| `E5` (`1e-8`) | `cvode_root` | `0.266` | `0/2` | **`0/4`** (다시 누락) | `N/A` |

- **이벤트 완전성 게이트 효과 및 설계 한계 공개**: `aggregate.py`의 이벤트 게이트는 매칭 허용폭 `match_tol = 5e-2 s`에서 **근 개수 완전성(count-only: `E4` `9/9`, `E5` `event_b` `4/4`, 허위근 `0`)만 검사**하며 근 시각 정확도 상한은 두지 않았다. 이 기준에서 `E5 T=1e-6`은 `vigilode_rodas5p_events` (`1e-6` `0.134 ms`, `1e-7` `0.181 ms` 모두 `B=0/4` 탈락 -> `1e-8` `0.252 ms`, `B=4/4`)가 `cvode_root` (`1e-7`, `0.221 ms`, `B=4/4`, 단 최대 근 시각 오차 `4.36e-5 s`로 목표 `1e-6`의 `44×`)에 **`1.14×` 패배**로 집계된다(`event_incomplete_subchecks` `13`건 기록; 만약 근 시각 정확도 상한 `≤ 1e-5 s`를 추가하면 `cvode_root`가 탈락해 VigilODE `0.252 ms` vs `julia_callback@1e-7` `0.394 ms`로 역전된다). 또한 `RESULT.json`의 `interpolated_pareto_seconds` (`E5 T=1e-6` VigilODE `0.11 ms`)는 이벤트 게이트를 통과한 `1e-5` (`0.104 ms`)와 `1e-8` (`0.252 ms`) 두 단 사이를 보간하면서 중간의 미탐지 구간(`1e-6`/`1e-7`)을 가로지르므로 승자 판정에는 사용하지 않고 이산 단(`0.252 ms`)만 사용한다. 한편 `E5` `1e-6`에서 `vigilode_poly_events` (`104.79 ms`, `B=4/4`)는 `julia_callback` (`0.326 ms`, `B=4/4`) 대비 **`321×` 느리다**. 접선 근 `event_a`는 전 5개 Arm이 `0/2`를 기록했다.

---

## 9. `6T` 멀티코어 스케일링 및 solve당 총 힙 할당 감사

### 9.1 `6T` 스케일링 서브트랙 (`SCALING_6T_SUMMARY.json`, 교대 `1T`/`6T` 7쌍 블록)

아래 `가속비 1T/6T`는 **7개 짝지음 블록 각각의 비율의 중앙값 `median_b(t1_b / t6_b)`**이다(표의 중앙값 단순비 `median(t1)/median(t6)`와 소수 둘째 자리에서 최대 `0.02×` 차이, 예: `D3_r2` `julia_rodas5p` `median_b=2.18×` vs 단순비 `2.16×`).

| 케이스 (`rtol=1e-6`) | Arm | `1T` 중앙 (`ms`) | `6T` 중앙 (`ms`) | 짝지음 가속비 `median_b(t1/t6)` | `cpu/wall` (`1T` / `6T`) | 상태 차이 (`1T vs 6T`) |
| --- | --- | ---: | ---: | ---: | :---: | ---: |
| `D1_r2_12x12x12` | `vigilode_mol_mf_line_penta` / `line_spd` | `35.70` / `35.95` | `35.67` / `35.39` | `1.00×` / `1.02×` | `0.97/0.96` · `0.96/0.96` | `0.0` |
| `D1_r2_12x12x12` | `julia_rodas5p_gmres` / `fbdf_gmres` | `8.96` / `7.59` | `102.64` / `76.53` | **`0.09×` / `0.10×`** | `1.00/1.18` · `1.00/1.17` | `0.0` |
| `D3_r2_24x24` | `vigilode_mol_mf_line_penta` | `5.72` | `5.62` | `1.01×` | `0.84` / `0.86` | `0.0` |
| `D3_r2_24x24` | `julia_rodas5p_gmres` / `fbdf_gmres` | `554.49` / `165.46` | `257.24` / `73.88` | **`2.18×` / `2.24×`** | `1.00/1.20` · `1.00/1.16` | `0.0` |
| `D7_adr_2d_mf_n4096` | `vigilode_mf_precond_line_spd` / `separable` | `204.91` / `125.04` | `202.56` / `122.53` | `1.01×` / `1.01×` | `0.98/0.98` · `0.97/1.00` | `0.0` |
| `D7_adr_2d_mf_n4096` | `julia_rodas5p_gmres` / `fbdf_gmres` | `80.94` / `20.95` | `634.77` / `142.57` | **`0.13×` / `0.15×`** | `1.00/1.38` · `1.00/1.19` | `0.0` |

### 9.2 분리 힙 할당 감사 (`ALLOC_AUDIT_SUMMARY.json`, `rtol=1e-6`, **solve당 설정+적분 총 할당량**)

> [!WARNING]
> - 아래 수치는 **단발 solve당 총 힙 할당량(초기 설정 + 적분 루프 합산)**이며 설정 할당과 핫루프 할당을 분리하지 않았다.
> - `C4`에서 `vigilode_rodas5p_prepared_sparse`는 단발 `--mode alloc` 미지원(`terminal_state = UNSUPPORTED`, `work = null`)이므로 `6 calls / 827 B`는 오류 경로 할당일 뿐 실제 적분 할당이 아니며 **`UNSUPPORTED / UNMEASURED`**로 명시한다.
> - `C CVODE`는 dense/band(`A1`: `240 B`, `C1`: `10.4 KB`)에서는 매우 작으나, `KLU`/`SPGMR`(`C4`: `1.56 MB`, `D6_n400`: `258 KB`, `D1`: `3.98 MB`)에서는 수백 KB~수 MB를 할당한다. `C4`에서 `diffsol_bdf_sparse` (`17.08 MB`)는 `vigilode_rodas5p_sparse` (`4.88 MB`)보다 `3.5×` 더 많이 할당한다.

| 케이스 | Arm (생태계) | 상태 | 힙 할당 횟수 (`calls`) | 총 힙 할당량 (`bytes`) | 수락 스텝 |
| --- | --- | :---: | ---: | ---: | ---: |
| `A1_robertson` | `dvode_mf21` (F77) / `radau5_dense` (F77) / `cvode_bdf_dense` (C) | `OK` | **`0`** / `1` / `5` | **`0 B`** / `24 B` / `240 B` | `913` / `208` / `911` |
| `A1_robertson` | `vigilode_rodas5p_dense` (Rust) / `diffsol_bdf_dense` (Rust) | `OK` | `303` / `2,899` | `136,152 B` / `280,361 B` | `208` / `672` |
| `C1_imex6_n256` | `dvode_mf24` (F77) / `radau5_band` (F77) / `cvode_bdf_band` (C) | `OK` | **`0`** / `1` / `5` | **`0 B`** / `2,048 B` / `10,416 B` | `139` / `42` / `139` |
| `C1_imex6_n256` | `vigilode_w6_c2_quintic_band` / `vigilode_rodas5p_banded` | `OK` | `69` / **`127`** | `138,305 B` / **`2,426,172 B`** | `89` / `38` |
| `C3_burgers_n256` | `arkode_imex_fftw` (C) / `vigilode_w6_c1_fourier` / `w6_c2_fourier` | `OK` | `60` / `75` / `92` | `35,936 B` / `127,023 B` / `145,456 B` | `63` / `52` / `80` |
| `C4_bruss_n512` | `cvode_bdf_klu` (C) / `vigilode_rodas5p_sparse` / `diffsol_bdf_sparse` | `OK` | `35` / **`6,622`** / `2,343` | `1,556,312 B` / **`4,877,686 B`** / `17,076,049 B` | `72` / `25` / `84` |
| `C4_bruss_n512` | `vigilode_rodas5p_prepared_sparse` | **`UNSUPPORTED`** | *(미측정)* | *(미측정: `--mode alloc` 미지원)* | `null` |
| `D6_fisher_n400` | `dvode_mf24` / `vigilode_rodas5p_banded` / `w6_c3_jvp` / `cvode_bandpre` / `line_spd` | `OK` | **`0`** / `60` / `86` / `311` / `140` | **`0 B`** / `99,014 B` / `255,456 B` / `258,136 B` / `319,428 B` | `117` / `31` / `201` / `117` / `31` |
| `D1_r2_8x8x8` | `vigilode_mol_mf_line_spd` / `line_penta` / `cvode_bdf_klu` | `OK` | `200` / `196` / `35` | `705,717 B` / `883,093 B` / `3,978,624 B` | `10` / `10` / `49` |

---

## 10. 무삭제 반례 장부 요약 (`COUNTEREXAMPLE_LEDGER.json`, 263건) 및 우선 개선 과제

### 반례 12개 유형 전체 집계 (`263`건 반례 + `153`건 미완료/실패 실행)
1. `vigilode_slower_than_external_lens_a`: **`126`건** (`L1 118 + L2 8`)
2. `vigilode_slower_than_external_lens_b`: **`60`건** (`L1 52 + L2 8`; 최악 10건: `C3 1e-8` `12.19×`, `C3 1e-6` `10.25×`, `C3 1e-4` `9.57×`, `E1 1e-8` `5.24×`, `E1 1e-6` `4.90×`, `D7 1e-6` `4.11×`, `A10 1e-8` `3.75×`, `D7 1e-4` `3.75×`, `E2 1e-6` `3.31×`, `E2 1e-8` `3.22×`)
3. `vigilode_incomplete_or_failed`: **`19`건** (`C3` `rodas5p_sparse` `OUTPUT_GRID_UNSUPPORTED` 6건 — `C3`는 `PROTOCOL_MANIFEST.json`의 6단 `medium_1d_pde_n_le_256` 사다리 `1e-4..1e-9` 사용, `D6_n1600` `rodas5p_mf` `TIMEOUT_INCOMPLETE` 5건, `D6_n1600` `w6_c3_jvp` `WALL_CAP_EXCEEDED` 5건, `A1` `rodas5p_dense_fd` `STEP_LIMIT_EXCEEDED` 3건)
4. `vigilode_slower_or_failed_suite_d_mol`: **`18`건** (`20`케이스 중 `18`건 열세)
5. `vigilode_endpoint_only_on_dense_grid`: **`14`건** (`A9` `vigilode_auto`/`switching` 각 7개 `rtol`)
6. `vigilode_e5_grazing_or_substep_root_miss`: **`8`건** (`E5` 접선 근 `A` 및 `rodas5p_events` `1e-6`/`1e-7` `B` 미탐지)
7. `sphere_fv4_zonal_y10_transition_ring_l2w_probe`: **`6`건** (`D5_r2` 구면 극 전이 링 $L^2_W$ `2.0×` 악화)
8. `vigilode_slower_workspace_reuse`: **`6`건** (`C4–C6` 재사용 `rtol` 매칭 전 6셀)
9. `vigilode_no_l2_arm_coverage_gap`: **`2`건** (`C4/C5` L2 `n_vigilode_arms = 0` 커버리지 공백)
10. `mol_reference_bilinear_interp_nonmonotone`: **`2`건** (`D2_r2` `4.58×` 및 `D3_r2` `25.1×` 비단조 세분화 — `m_ref=48` 이중선형 보간 결함)
11. `vigilode_slower_cold_process`: **`1`건** (`A1` `diffsol_bdf_dense` `5.83 ms` vs `6.03 ms`)
12. `vigilode_structural_api_gap_endpoint_only`: **`1`건** (`auto`/`switching`/`rodas5p_sparse`/`prepared_sparse`/`rodas5p_mf` 구조적 API 결손)

### 데이터 기반 최우선 엔지니어링 개선 과제 (본 릴리즈 준비 단위 범위 외, 후속 후보)
1. **다중 출력 격자 지원 확장 (`C3` `12.19×` 해소)**: `vigilode_rodas5p_sparse`, `vigilode_auto`, `vigilode_switching`에 연속 밀집 출력/관측기 지원 추가.
2. **질량행렬·대역·희소 경로의 스텝당 선형해법 배수 및 미분해 구현 오버헤드·힙 할당 절감 (`E1/E2` `3–5×`, `C1/C2` `2–3×`, `C4` `4.88 MB`, Suite D MOL `18/20` 개선)**: `E1`에서 `1.49×` 해법 수 대비 `3.22×` 시간 격차를 유발하는 미분해 스텝/해법당 오버헤드 프로파일링·제거 및 BDF/SDIRK 계열 보강.
3. **고차 적분기(`Vern7`/`DOP853`급) 및 고속 연속 이벤트 탐지 보강**: `A10` (`3.75×` 열세) 및 `E5` 다항식 이벤트(`104.8 ms` vs `julia_callback` `0.33 ms`, `321×` 열세)를 경량 다점 보간 루트 파인더로 대체.
4. **Phase A Outward-Interval 쿼리 최적화 (`B3/B4 m=1024`)**: 소유자 결정에 별도 보존된 Phase A 최적화를 통해 `w6_c2_quintic_band` `B3` `41.0×` / `B4` `35.0×` 급증 해소.
5. **안전 가드·벤치마크 인프라 보강**: `w6_c3_jvp` 내부 `wall_cap` 중단 추가, `prepared_sparse` 전용 재사용 할당 계측 모드 추가, `mol_suite.rs` `D2/D3` 기준해 고차 투영(또는 홀수 비율 `m_ref=96/144`·독립 솔버 기준해) 교체, `SphereLaplacian4Fv` 극 전이 링 $L^2_W$ 개선.

---

## 11. 주요 산출물 추적 링크

- [`PROTOCOL_MANIFEST.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/PROTOCOL_MANIFEST.json) / [`EXT_ENV_MANIFEST.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/EXT_ENV_MANIFEST.json)
- [`RESULT.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/RESULT.json) / [`COUNTEREXAMPLE_LEDGER.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/COUNTEREXAMPLE_LEDGER.json) / [`REF_DISPUTE_LEDGER.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/REF_DISPUTE_LEDGER.json)
- [`SCALING_6T_SUMMARY.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/SCALING_6T_SUMMARY.json) / [`ALLOC_AUDIT_SUMMARY.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/ALLOC_AUDIT_SUMMARY.json) / [`TRACEABILITY.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/TRACEABILITY.json)
- Audit Gate 1: [`AUDIT_GATE1A_RUNNERS_OPUS55.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/audit/AUDIT_GATE1A_RUNNERS_OPUS55.json), [`AUDIT_GATE1B_PROTOCOL_STATS_OPUS55.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/audit/AUDIT_GATE1B_PROTOCOL_STATS_OPUS55.json), [`AUDIT_GATE1_OPUS55.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/audit/AUDIT_GATE1_OPUS55.json)
- Audit Gate 2: [`AUDIT_GATE2_INITIAL_OPUS55.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/audit/AUDIT_GATE2_INITIAL_OPUS55.json), [`AUDIT_GATE2_FINAL_OPUS55.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/audit/AUDIT_GATE2_FINAL_OPUS55.json), [`AUDIT_GATE2_REMEDIATION_RECEIPT.json`](file:///home/cosmosapjw/worktrees/vigilode-adversarial-bench-20261206/research/vigilode_release/20261206_adversarial_bench/audit/AUDIT_GATE2_REMEDIATION_RECEIPT.json)
- 보존 원시 데이터: [`RAW_RUNS.jsonl`](file:///home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/raw_runs/RAW_RUNS.jsonl) (`3,176`건), [`REFERENCES.json`](file:///home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/references/REFERENCES.json) (`34`건)
