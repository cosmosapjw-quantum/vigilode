# VIGILODE-EVO-v1.0 — Wave 6 (`W6`, 최종 6/6) 및 전체 프로그램 (`P0–W6`) 종결 보고서

> **최종 판정 요약**
> - **프로그램 상태**: `VIGILODE-EVO-v1.0` 유한 6-wave 계획(`W1–W6`) **전 과정 완결 및 정상 종료** (`plan_exhausted: true`, `no_wave07: true`).
> - **핵심 거버넌스 불변식**:
>   - `original_G0_achieved`: **`false`** (7항목 명시 감사 중 `G0-2` Midpoint-Bubble Obstruction, `G0-4` accepted steps ratio `1.50 > 1.20`, `G0-7` `STATISTICAL_AUTHORITY_HOLD` 미충족)
>   - `production_default_changed`: **`false`** (기존 기본 적분기·고정 82개 `source_pins`·`Cargo.toml`/`Cargo.lock` 무수정)
>   - `timing_authority`: **`"diagnostic_only"`** (공유 로컬 Linux 호스트 Core 0 단일 스레드 측정)
>   - `holdout_learning`: **`false`** (`performance.jsonl` 62건 전부 `split == "train"`, `witnesses.jsonl` 6건 전부 `train`/`diagnostic`, 홀드아웃 학습 0건)
>   - `unavailable_wins_counted`: **`0`** (`16`개 외부 비교 중 `unsupported 1`·`timeout 1` 승수 미산입, `FC01` `W6-C3` `UNMATCHED` 0승)

---

## 1. 실행 신원 (Identity) 및 시간순 무누출 장벽 (Chronological Zero-Leakage Barrier)

| 항목 | 값 |
| :--- | :--- |
| 작업 트리 | `/home/cosmosapjw/worktrees/vigilode-coevolution-20261204` |
| 브랜치 | `research/vigilode-coevolution-20261204-wave06` |
| 계보 기준 커밋 (`lineage_anchor_commit`) | `a890b8c9f7f68765897f9856f6bcdceb74cb943e` |
| P0 기준 커밋 (`p0_commit`) | `7086b2021b6092ddb77f646b797c701154ba5f00` |
| W5 인계 기준 커밋 (`handoff_base_commit`) | `4f6b926fb81ac03d1e3b36e4e6606a00f235634a` |
| **Commit 1 (`EXEC_SHA`, 홀드아웃 이전 동결)** | **`2e50e6bfd5f23bf1da3129ba945df7bb1cd406a2`** |
| `EXEC_SHA` 측정 바이너리 (`rdi_evo_wave06`) | `a626560c6bd8d943b1ef7bcfff6ac18238d6b167a6c18c1c94143702daa8f761` |
| `EXEC_SHA` 할당 바이너리 (`rdi_evo_wave06_alloc`) | `9e2fb1c17c2b16ea3a8d23877605f37bf4a7fa2eab8b2963edf5a111c3321101` |
| Post-`C9` 바이너리 (`rdi_evo_wave06`) | `3a3d7a92d1e8d378457dd564cca1050f2767a52eb67247c3d349fcd3b12ab5f2` |
| Post-`C9` 할당 바이너리 (`rdi_evo_wave06_alloc`) | `0c8309d3268ac7f3cb2692b3ce1930f51cdc0c246e94fa0d173e8ad786bcbb0e` |
| 기존 추적 파일 수정 | `crates/vigilode/src/lib.rs` 단 1개 (`+2` lines: doc + `pub mod evo_wave06;`), 82개 `source_pins` 100% 무변경 |

**엄격한 시간순 봉인(Chronological Barrier)** (`C9` 독립 감사자 검증 완료):
1. `R1–R10` 이론 동결 (`theory/R10_THEORY_FREEZE.json`, 18개 파일 SHA-256)
2. `C1–C7` 네이티브 구현 및 Commit 1 `EXEC_SHA` 확정 (`FC01..FC06` 명세 부재 상태에서 빌드)
3. `C8A` 훈련 교정 동결 (`campaigns/C8A_CALIBRATION_FREEZE.json`) 및 훈련/진단 페어드 측정 (`C8A_TRAIN_CAMPAIGN_SUMMARY.json`)
4. `C8A` 동결 **이후** 미관측 신선 홀드아웃 6종 생성 (`W6_FRESH_HOLDOUT_SPECS.json`, `W6_FRESH_HOLDOUT_REFERENCES.json`, `fresh_specs/FC01..FC06.json`)
5. `C8B` 무튜닝 동결 `rtol` 전이·매칭 오차 확인 (`C8B_FRESH_HOLDOUT_CONFIRMATION.json`) 및 외부 16-job 비교 (`C8_EXTERNAL_COMPARISON.json`)
6. 독립 읽기 전용 `C9` 감사 및 단일 외과적 수정 (`review/C9_REVIEW.{json,md}`, `6/6` `EXEC_SHA` 비트 단위 동치 확인)
7. 분리 원장 (`ledgers/{performance,witnesses,harness_changes}.jsonl`) 및 `C10` 최종 마감

---

## 2. `R1–R10` 이론 검증, 반증 및 3개 조합 후보 선택 (`implementation_budget = 3`)

`wave06` 사전 준비(`evolution.py prepare --wave 6`)에서 **활성 제안 12건**과 비활성 별칭(`sweeps=0`) 2건 폐기를 확인하였다. `theory/run_w6_r5_r7_checks.py` (`ALL_W6_R5_R7_CHECKS_PASSED`)로 아래 수식을 사전 검증하였다:

1. **`TRI_GARK5` 3건(`#01`, `#05`, `#09`) 코딩 전 정확 대수 반증**:
   - `#05`·`#09`: 유리수 정확 산술(`Fraction`)에서 2차 IMEX 교차 결합 조건 결함이 각각 `-419/1536 != 0`, `-35/768 != 0`.
   - `#01`: 2차 결합 결함 `-0.06118004`, 3차 결함 `-0.19281266`.
   - 순수 `I`-분할 ARK43의 5차 조건 결함 `27463/3000000 != 0` (최대 4차 상한).
   - Rust 실행 증인 `evo_wave06::verify_tri_gark5_refutation_witness()`로 계약 테스트에 영구 보존.
2. **선정된 3개 조합 후보 (`R8_SELECTION_DECISION.json`)**:
   - **`W6-C1` (`w6-ss03-cc02`, `#03` `5dba194f8c88` + W5 `CC-02` `0924d3512ed0`)**: TwoSum 균형 검증 1D/2D/3D 주기 Fourier 대각 시프트 풀이와 스텝 국소 인과 아핀 차트(`2 apply_l/step` vs `6`, `derivative_permission = "forbidden"`, 스택 `[usize; 3]`) 조합. 1D/2D/3D Fourier 동치 `<= 3.47e-16`, 2D 강성 비자율 이득 `3.81x` (`64/192` matvecs, 정확히 `3.00x` 절감).
   - **`W6-C2` (`w6-rl02-dd12`, `#02` `af52aafa7e4e` + `#12` `2a805cae622a`)**: 범용 `&mut dyn ImexStiffLinear` (SparseDirect / CheckedPeriodic Fourier / TridiagonalBand) 위의 2-sweep `omega=1` 원 8-stage RODAS5P 상태단위 `K` 잔차 상승과 지연 내부 전용 `W_0`-이중 레졸번트 5차 밀집 상승(`p_5(theta)`) 조합. 비가환 비선형 강성 `PR2` (`J_N != 0`)에서 추가 분해 0회·추가 `J_N` JVP 0회로 강성 내부 차수를 **`4.118 -> 5.025`** (세밀 구간 `4.057 -> 5.536`, `h=0.05`에서 `15.18x`, `h=0.025`에서 `42.30x` 오차 개선)로 상승.
   - **`W6-C3` (`w6-dd12-gc06`, `#12` `2a805cae622a` + W5 `GC-06` `d64002899c49`)**: 엄격 무행렬 `full_jvp_only` (`jacobian_builds == 0`, `BorrowedShiftedJvp (I - h gamma J_0)` + `StagedGmresWorkspace`) 위에서 8x8 이산 스테이지 수반(adjoint) 허용오차 배분, 인과 다단계 `B_dual` 폴백(`k = worst_stage..8`), `W`-필터 중점 제어 및 지연 내부 5차 상승 + 유향 외향 Krylov 상계 `B_{lift,krylov}` (`W6_C_Q_UPPER = 0.5703`, `W6_C_B5_UPPER = 0.2863`; 실측 `2.543e-8 <= 상계 2.283e-7`) 조합.
3. **비선정 9개 제안 전체 분모 처분**:
   - 이론 반증(4건): `#01`, `#05`, `#09` (`TRI_GARK5` 차수 결합 결함), `#04` (3-probe 4차 열등).
   - 선행 파동 증거 기각(3건): `#07` (W2 증거), `#08` (W5 증거), `#10` (W1/W3 증거).
   - 기구현 대조군/조합 소비(2건): `#06` (W3 `RL-04` 대조군), `#11` (W2 `SS-07` Band 백엔드로 `W6-C2+Band`에 소비).

---

## 3. `C8A` 훈련(Train) 및 과거 진단(`H07`/`H08`) 정량 결과

- **실행 규모**: `121`개 매칭 훈련 명세 -> `242`건 훈련 페어드 행(공식 시드 학습 적격 `62`건), 과거 진단 페어드 `12`건(`H07`/`H08`, `not_fresh_holdout: true`, `eligible_learning: false`), 진단 스윕 `90`건(`H01..H10`). 프로토콜: `3` 워밍업 + `15` 교대 페어드 블록, 부트스트랩 `10,000`회(seed `20261204`).

### 3.1 훈련(`split == "train"`) 주요 매칭 오차 결과 (`timing_authority: diagnostic_only`)

| 후보 vs 기준 | 문제 / 목표 | Fresh 배수 | Reuse 배수 | 수용 스텝 (후보/기준) | 후보 오차 / 기준 오차 | 핫 루프 할당 (F, R) |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: |
| `W6-C1` vs `ss-seed` | `IMEX-5 @1e-4` | **1.120x** | **1.044x** | `9 / 9` | `1.37e-5 / 1.26e-5` | `(0, 0)` |
| `W6-C1` vs `ss-seed` | `IMEX-5 @1e-6` | **1.167x** | **1.151x** | `16 / 17` | `4.47e-7 / 4.84e-7` | `(0, 0)` |
| `W6-C1` vs `ss-seed` | `IMEX-5 @1e-8` | **1.375x** | **1.368x** | `44 / 51` | `5.35e-9 / 4.80e-9` | `(0, 0)` |
| `W6-C2` vs `rl-seed` | `NC2 @1e-6` | **6.126x** | **7.323x** | `38 / 1161` | `3.17e-8 / 3.42e-8` | `(8, 0)` |
| `W6-C2` vs `rl-seed` | `PR2 @1e-8` | **4.020x** | **4.795x** | `45 / 835` | `2.78e-9 / 2.48e-9` | `(8, 0)` |
| `W6-C2` vs `rl-seed` | `IMEX-5 @1e-8` | **4.927x** | **4.896x** | `54 / 1038` | `4.40e-9 / 4.52e-9` | `(8, 0)` |
| `W6-C2` vs `rl-seed` | `IMEX-6 @1e-8` | **5.035x** | **5.036x** | `132 / 2277` | `1.04e-9 / 1.06e-9` | `(8, 0)` |
| `W6-C3` vs `rodas-mf` | `NL2 @1e-4` | **2.689x** | **3.214x** | `20 / 21` | matched | `(0, 0)` |
| `W6-C3` vs `rodas-mf` | `PR2 @1e-4` | **2.091x** | **2.697x** | `72 / 43` | matched | `(0, 0)` |
| `W6-C3` vs `rodas-mf` | `IMEX-5 @1e-4..1e-8` | **2.893x–3.013x** | **2.790x–2.893x** | `12–16 / 12–22` | matched | `(0, 0)` |
| `W6-C3` vs `rodas-mf` | `IMEX-6 @1e-4` | **3.462x** | **3.473x** | `233 / 172` | matched | `(0, 0)` |
| `W6-C3` vs `dd-seed-jvp` | Train 전 구간 | `0.69x–1.08x` | `0.69x–1.08x` | 동등~소폭 증가 | matched | `(0, 0)` |

### 3.2 과거 진단 `H07`/`H08` (`split == "diagnostic"`, `not_fresh_holdout: true`, 학습 미반영)

- **`H07 @1e-6`** (1D 주기): `W6-C1` vs `ss-seed` `1.157x / 1.074x` (`1.31ms`, `(0,0)`), vs `w6-ss03-only` `0.914x / 0.919x`; `W6-C2+Fourier` vs `rl-seed` `1.549x / 1.486x` (`5.03ms`, `(0,0)`).
- **`H08 @1e-6`** (2D 주기 `36x28`): `W6-C1` vs `ss-seed` **`3.835x / 3.470x`** (`4.59ms`, `(0,0)`), vs `w6-ss03-only` `0.856x / 0.850x` (매끄러운 자율 2D 문제에서 아핀 차트 오버헤드 정직 기록); `W6-C2+Fourier` vs `rl-seed` **`7.011x / 7.020x`** (`28.25ms`, `(0,0)`).

---

## 4. 봉인 해제 신선 홀드아웃 (`C8B`, `FC01..FC06`) 및 외부 솔버 대조 결과

`EXEC_SHA` 및 `C8A_CALIBRATION_FREEZE.json` 동결 이후 생성된 미관측 6종 홀드아웃 (`FC01..FC06`, 독립 SciPy `Radau` vs `BDF` `reference_proxy` `6.88e-13..4.57e-12 <= 1e-10`)에 대해 **학습 갱신 0회(`holdout_learning: false`)**로 검증하였다.

### 4.1 무튜닝 동결 `rtol` 전이(`@1e-6`) 성공률
- **`W6-C1`**: **`3/3`** (`FC01..FC03` 100% 충족; `FC04..FC06` 정직한 `unsupported`)
- **`W6-C2`**: **`5/5`** (`FC01..FC05` 100% 충족; `FC06` 정직한 `unsupported`); **`W6-C2+Fourier`**: **`3/3`**; **`W6-C2+Band`**: **`1/1`** (`FC04`)
- **`W6-C3`**: **`6/6`** (`FC01..FC06` 시간 변화 `L(t)` 포함 100% 충족, `jacobian_builds == 0`)

### 4.2 신선 홀드아웃(`split == "holdout"`, `@1e-6`) 15-블록 매칭 오차 및 SciPy 대조

| 케이스 (차원/구조) | `W6-C1` vs `ss-seed` (vs `ss03-only`) | `W6-C2` (+특화 백엔드) vs `rl-seed` | `W6-C3` vs `rodas-mf` (vs `dd-seed-jvp`) | SciPy `Radau` / `BDF` (참고, diagnostic) |
| :--- | :--- | :--- | :--- | :--- |
| **`FC01`** 1D 주기 비자율 (`n=256`) | **1.157x / 1.068x** `1.47ms` `(0,0)` (`0.942x/0.920x`) | `+Fourier`: **1.307x / 1.273x** `3.26ms` `(0,0)` (`0.618x` vs `rl02-only`) | **`UNMATCHED`** (반-데케이드 격자, 0승) | `3.84ms` (`7.33e-7`) / `5.46ms` (`7.45e-7`) |
| **`FC02`** 2D 주기 비자율 (`24x20=480`) | **6.156x / 5.980x** `4.34ms` `(0,0)` (**`1.250x/1.257x`**) | `+Fourier`: **6.922x / 7.449x** `15.22ms` `(0,0)` (`Sparse`: `3.307x`) | **6.312x / 6.415x** `23.13ms` `(0,0)` (`0.943x/0.930x`) | `22.81ms` (`6.97e-7`) / `19.74ms` (`9.39e-7`) |
| **`FC03`** 3D 주기 비자율 (`10x8x6=480`) | **14.858x / 15.783x** `5.48ms` `(0,0)` (**`1.420x/1.423x`**) | `+Fourier`: **4.196x / 4.592x** `15.95ms` `(0,0)` | **10.934x / 10.961x** `25.44ms` `(0,0)` (`0.862x/0.868x`) | `73.23ms` (`4.33e-7`) / `48.21ms` (`7.97e-7`) |
| **`FC04`** 1D Dirichlet 삼중대각 (`n=160`) | `unsupported` (비주기) | `+Band`: **1.435x / 1.447x** `7.44ms` `(0,0)` (`Sparse`: `1.579x`) | **9.686x / 10.013x** `20.97ms` `(0,0)` (`1.035x/1.008x`) | `9.71ms` (`9.56e-7`) / `14.36ms` (`4.44e-7`) |
| **`FC05`** 2D 가변계수 비분리 (`18x16=288`) | `unsupported` (비상수계수) | `Sparse`: **2.610x / 2.735x** `16.54ms` (LU 할당 공시) | **7.577x / 7.006x** `21.94ms` `(0,0)` (`1.009x/1.006x`) | `16.33ms` (`6.97e-7`) / `19.46ms` (`3.05e-7`) |
| **`FC06`** 1D 시간변화 `L(t)` (`n=40`) | `unsupported` (비고정 `L`) | `unsupported` (비고정 `L`) | **30.273x / 31.746x** `3.69ms` `(0,0)` (`0.970x/0.995x`) | `11.39ms` (`2.08e-7`) / `12.13ms` (`3.95e-7`) |

- **외부 16-job 다중 생태계 비교 (`C8_EXTERNAL_COMPARISON.json`, `218.8s`, `timing_authority: diagnostic_only`, warm-process 전용, `16/16` 할당 미측정)**:
  - 전체 처분: **`14 success / 1 unsupported (fortran_irkc on H08) / 1 timeout (diffrax_kencarp4_jit on H07)`**, `unavailable_wins_counted: 0`, 아카이브 라운드트립 검증 완료 (`16`행 / `42`샘플).
  - `H07 @1e-6`: `w6-ss03-cc02` `1.18ms` (`2.88e-6`) vs `c_ark436_klu` `0.91ms` (`3.86e-6`), `scipy_radau_sparse` `10.52ms` (`9.43e-8`), `julia_kencarp4_gmres` `12.08ms` (`5.90e-6`), `c_ark436_spgmr` `22.01ms` (`3.86e-6`).
  - `H08 @1e-6`: `w6-ss03-cc02` `4.59ms` (`4.56e-7`), `w6-rl02-dd12-fourier` `28.25ms` (`1.54e-7`) vs `c_cvode_bdf_spgmr` `4.32ms` (`3.07e-6`), `julia_rodas5p_sparse` `6.26ms` (`1.48e-9`), `c_ark436_spgmr` `8.17ms` (`2.03e-6`), `c_ark436_klu` `20.73ms` (`2.03e-6`), `scipy_bdf_sparse` `27.93ms` (`1.03e-6`).
  - 전역 생태계 순위나 콜드스타트/JIT 우위를 주장하지 않는다.

---

## 5. 원래 `G0` 7항목 명시 감사 (`8985ad62... / 00_SCOPE_LOCK_KO.md`)

| 기준 | 내용 | 판정 | 관측 근거 |
| :--- | :--- | :--- | :--- |
| `G0-1` | 동일 외부 전역 오차 (`ratio <= 1.25`) | `PASS_ON_W6_FRESH_SUBSET` | `FC02..FC06` `5/6` 매칭 (`FC01` `UNMATCHED` 0승) |
| **`G0-2`** | 필수 차수 `>= 4.8` (비강성 내부 포함) | **`FAIL_MIDPOINT_BUBBLE_OBSTRUCTION`** | 끝점 5차·강성 내부 `4->5`이나, 대칭 4차 버블 `b_4(theta)=theta^2(1-theta)^2`의 중점 도함수 `b_4'(1/2) = 0` (`B_5(1/2)=0, B_5'(1/2)=2`)으로 비강성 전역 밀집 차수 4 상한 |
| `G0-3` | 보호된 `rodas-mf` 대비 속도 `>= 1.15x` | `DIAGNOSTIC_ONLY_PASS` | `FC02..FC06`: `min 6.31x / med 9.69x / max 30.27x` (단 `diagnostic_only`) |
| **`G0-4`** | 수용 스텝 비 `<= 1.2` vs `rodas-mf` | **`FAIL_INTERIOR_CONTROL_EXTRA_STEPS`** | 내부 제어로 최대 스텝 비 `1.50` (`FC04: 30/20`, `FC05: 25/19`) |
| `G0-5` | 엄격 JVP 전용 (`jacobian_builds == 0`) | `PASS` | 전 실행 `max_jacobian_builds == 0` |
| `G0-6` | 핫 루프 무할당 `VG-1 (0,0)` | `PASS` | `FC02..FC06` 전량 `(0, 0)` vs `rodas-mf` `35,045–63,989` allocs |
| **`G0-7`** | 범용 코퍼스 & 통계적 타이밍 권위 | **`FAIL_STATISTICAL_AUTHORITY_HOLD`** | `timing_authority = diagnostic_only`; 6종 신선 홀드아웃은 범용 G0 승인 불충분 |

> **결론**: **`original_G0_achieved = false`**, **`production_default_changed = false`**.

---

## 6. `C9` 독립 감사, 단일 외과적 수정 및 투명 공시 (`NOTE-1..NOTE-7`)

독립 읽기 전용 오프라인 감사 서브에이전트(`b44f0fe4-1cad-428b-b5f1-437262d7fec8`) 검토 결과 **`0 BLOCKER, 3 MAJOR, 6 MINOR, 7 NOTE`**를 수령하였으며, **단일 외과적 수정 루프 1회**로 모든 `MAJOR`/`MINOR`를 해소하였다:
- **`MAJOR-1`**: `ComposedResidualQuinticWorkspace::try_step_internal`의 워크스페이스 단위 `prepared_shift_bits` 캐시를 제거하고 무조건 `linear.prepare_shifted(t, shift, counters)?`에 위임 + 회귀 테스트 `w6_c2_backend_swap_without_reset_prepares_cleanly_contract` 추가.
- **`MAJOR-2`**: `rdi_evo_wave06_support/mod.rs` 및 `coding/C1_CONTRACT.json`의 불일치 64-hex `recipe_id`를 `PROPOSALS.json` / `wave05/PROPOSALS.json` 정본 해시로 교정하고 패밀리 공통 `contract_metadata.equations` 통합. 동결된 `R8_SELECTION_DECISION.json` 14행의 `parent_recipe_id` 접미사 오타는 18개 `R10_THEORY_FREEZE.json` 해시 무결성 보존을 위해 무수정 유지하고 `TRACEABILITY.json`에 명시 공시.
- **`MAJOR-3`**: `evo_wave06_contracts.rs`의 `ResidualLiftWorkspace::step_into` `(atol=1e-10, rtol=1e-6)` 인수 순서 교정 및 `assert_eq!(err_ref.to_bits(), err_w6.to_bits())` 추가.
- **`MINOR-1..6`**: 테스트 주석 `/FC06` 제거, `G0-2` Midpoint-Bubble Obstruction 문구(`b_4'(1/2)=0`) 교정, `VIG-A04` `is_finite()` 가드·`full interval width` 독스트링·미사용 `W6-C3::prepared` 정리, `C8_EXTERNAL_COMPARISON.json` 실측 `disposition`/`dense_error`/`warm_wall_seconds` 반영, 행별 `timing_authority` 추가, `C2_EQUATION_TO_CODE_MAP.json` `(I - h gamma J_0)` 정합, `.mypy_cache` 정리.
- **수정 후 재검증**: `evo_wave06_contracts` **`7/7`**, `evo_wave06_alloc_contracts` **`3/3`** `(0,0)`, 그리고 Post-`C9` 바이너리 vs `EXEC_SHA` **`6/6` 비트 단위 완전 동치** (`PR2`, `FC02..FC06` 모두 `diff = 0.00e+00`, `WorkCounters` 100% 일치).

### 투명 공시 요약 (`NOTE-1..NOTE-7`)
1. `SparseDirectImexLinear` 내부 LU 재분해는 동결된 `rodas5p-core` 내부에서 2D fill-in 그래프(`FC02`, `FC05`) 시 할당을 발생시키는 반면, `W6-C1`, `W6-C2+Fourier`, `W6-C2+Band`, `W6-C3`는 fresh/reuse 전 구간 엄격 `(0,0)`이다.
2. `FC01`에서 `W6-C3` 쌍(`vs dd-seed-jvp`, `vs rodas-mf`)은 반-데케이드 `rtol` 격자상 명시적 `UNMATCHED`이며 0승 처리되었다.
3. `W6-C2` 지연 5차 상승은 4차 `p_4`가 이미 `1e-6`을 충족하는 문제에서 `w6-rl02-only` 대비 `0.60x–0.82x` 벽시계 오버헤드가 존재하며, 강성 내부 차수 `4->5` 향상이 필요한 경우에 opt-in하는 것이 적합하다.
4. `W6-C1`은 2D/3D 비자율 주기 홀드아웃(`FC02 1.25x`, `FC03 1.42x`)에서 순수 Fourier(`w6-ss03-only`)를 상회하지만, 1D·매끄러운 자율 소수 스텝 문제(`FC01 0.92x–0.94x`, `H07 0.91x–0.92x`, `H08 0.85x–0.86x`)에서는 소폭 열세이다. `W6-C3`은 `rodas-mf` 대비 `6.31x–31.75x`이나 `dd-seed-jvp` 대비 `0.86x–1.04x` 절충이다.
5. `W6-C3`의 `tol_e1` 조임은 내부 출력 스텝에서 완만한 관찰자 결합을 유발하며, `B_dual`·`B_{lift,krylov}`는 사용자 지정 `resolvent_kappa >= ||W^{-1}||_2` (기본 `1.0`, 소산 `mu_2(J_0) <= 0`에서 건전)에 의존한다.
6. 외부 16-job 비교는 `diagnostic_only`, warm-process 전용, `16/16` 할당 미측정이며 `H07`/`H08`은 `not_fresh_holdout: true`이다.
7. 동결 `R8_SELECTION_DECISION.json:14`의 `parent_recipe_id` 오타를 보존·공시하였다.

---

## 7. `P0–W6` 전체 6-Wave 프로그램 종합 및 오너 의사결정 표

| 파동 | 핵심 탐색 영역 | 스코프 채택(Opt-in) 자산 | 보류 / 반증 핵심 교훈 |
| :--- | :--- | :--- | :--- |
| **`P0`** | 주기 Fourier opt-in & `WFilteredEnforce` | 주기 스칼라 CSC Fourier opt-in (`H08` 진단 `10.9x–12.0x`), `PreparedSparse` 오류 복구 | 일반 mixed 채택·G0 확대 금지 |
| **`W1`** | `TRI_GARK5`, `RESIDUAL_LIFT`, `KRYLOV_TRANSPORT` | **`RL-02`** (2-sweep `omega=1` 원 RODAS5P 잔차 상승) | `TRI_GARK5` 대수 결합 반증; `KT-03` 풀링 교란 분리 필요 |
| **`W2`** | `SHIFTED_STRUCTURE`, `KRYLOV_TRANSPORT`, `PHI_SPECTRAL` | `SS-07` (무할당 삼중대각 Band 대조군), `PS-12` (대칭 비양성 ETD3RK) | `KT-05` 이득의 원천이 재활용이 아닌 `solve_gmres_into` 풀링임을 규명 |
| **`W3`** | `DENSE_DEFECT`, `PHI_SPECTRAL`, `RESIDUAL_LIFT` | **`DD-08`** (요청 전용 `W`-필터 RODAS5P 4차 밀집 제어, `retained_segments=0`) | `RL-04` 1-sweep 중정도 오차 파레토 대조군; `PS-03` 2차 상한 |
| **`W4`** | `SHIFTED_STRUCTURE`, `CAUSAL_CHART`, `SPLIT_PHI` | **`SS-04`** (TwoSum 검증 1D/2D/3D 주기 Fourier), **`SP-03`** (1D 아핀 phi IMEX) | `CC-11` 2-pass 후향 차트 비용 교훈 -> W5 단일 패스로 진화 |
| **`W5`** | `CAUSAL_CHART`, `DENSE_DEFECT`, `GOAL_CONSTRAINT` | **`CC-02`** (범용 2D/3D 고정-`L` 아핀 차트, `2 apply_l/step`), **`DD-04`** (지연 5차 밀집 상승), **`GC-06`** (8x8 이산 수반 JVP-only 예산) | **Midpoint-Bubble Obstruction** (`b_4'(1/2)=0`) 수학적 증명; 관측량 영공간 맹점(`#09`) 반증 |
| **`W6`** | 생존 메커니즘 조합·신선 홀드아웃·외부 비교 | **`W6-C1`** (`ADOPT_SCOPED_OPT_IN_PERIODIC_AFFINE_IMEX`), **`W6-C2`** (`ADOPT_SCOPED_OPT_IN_RESIDUAL_LIFT_QUINTIC`), **`W6-C3`** (`ADOPT_SCOPED_OPT_IN_JVP_DISCRETE_QUINTIC`) | 신선 홀드아웃 `FC01..FC06` 무튜닝 전이 100%, `original_G0_achieved = false`, `plan_exhausted = true` |

### 권한 계층별 오너 권장 Opt-In 계약
1. **계층 1 — `derivative_permission = "forbidden"` (고정 `L`, 비선형 JVP·`f_t` 금지)**:
   - 선언된 1D/2D/3D 상수계수 주기 격자 -> **`W6-C1`** (`ComposedPeriodicAffineImexWorkspace`, `FC02 6.16x`, `FC03 14.86x`, `(0,0)`).
   - 일반 비주기/가변계수 희소 고정 `L` -> **`W5 CC-02`** (`CausalAffineChartWorkspace`).
2. **계층 2 — 분할 고정 `L` + 해석적 `J_N` / 희소 Jacobian**:
   - 강성 내부 5차 밀집 정확도 필요 시 -> **`W6-C2`** (`ComposedResidualQuinticWorkspace` + Fourier/Band/Sparse 백엔드; `PR2` 내부 차수 `4.12 -> 5.03`, `FC02 6.92x`, `FC04 +Band 1.44x (0,0)`).
   - 4차 밀집 정확도로 충분한 경우 -> **`w6-rl02-only` / W1 `RL-02`**.
3. **계층 3 — 엄격 무행렬 `full_jvp_only` (`jacobian_builds == 0`, 시간변화 `L(t)` 포함)**:
   - 보호된 `rodas-mf` 대비 고속 무할당 대안 -> **`W6-C3`** (`ComposedJvpDiscreteQuinticWorkspace`, `FC02..FC06` `6.31x–31.75x`, `(0,0)`), 단 **기본 솔버 교체 및 원래 `G0` 달성 주장은 금지**.
4. **프로그램 종결 선언**: 본 `W6` 마감으로 `VIGILODE-EVO-v1.0`의 6개 파동 계획이 모두 완결되었으며 **`wave07`은 진행하지 않는다.**
