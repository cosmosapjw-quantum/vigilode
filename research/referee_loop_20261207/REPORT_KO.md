# VigilODE 심사 루프 2026-12-07 — 보고서

- 기준: `a14de2aa` (`research/vigilode-adversarial-bench-20261206`, 사용자 고지 SHA `85f3387c`의 후속 1커밋)
- 브랜치: `research/vigilode-referee-loop-20261207`
- 거버넌스(변경 없음): `official_release = HOLD`, `original_G0_achieved = false`,
  `production_default_changed = false`, `no_wave07 = true`,
  `timing_authority = diagnostic_only`, `external_wins_substitute_for_G0 = false`
- 주장 등급: D 유도 / I 문헌·FRG·기존 ledger 인용 / A 가정 / T 이번에 수치 검증 / N 부정 결과 / P 계획 / C 추측 / O 미해결
- 기계용 파일: `AUDIT.json`, `STEPS.json`, `PLAN.json`, `IDEA_SOLVER_MATRIX.json`,
  `LINEAGE.json`, `RUN.json`, `data/`, `mathharness/`, 검증기 `verify_run.py`
- 이론 본문: `THEORY.md` (영문)

## 1. 판정

**프로덕션 솔버가 아니다. HOLD 유지.** 근거(`AUDIT.json` V1–V6):

1. G0 미달성이고, 이번 개선은 전부 opt-in 진입점이다. 기본 경로는 한 비트도 바뀌지 않았다. [I]
2. 기본 프론트엔드가 문제군 전체를 느리거나 제한된 드라이버로 보낸다: 질량행렬 → 순차 연구 드라이버,
   출력 격자가 있는 희소 문제 → dense LU 또는 거부, JVP 문제 → 내부 허용오차 1e-10 고정 + 재시작 길이 전체 실행. [T]
3. 방법 범위: 양함수는 5(4)차 하나, 재사용 가능한 3차 이상 강성 방법 없음, 샘플링 이벤트는 스텝 내부 이중근을 놓치고
   인증 경로는 약 320배 느리다. [T]
4. 측정된 어떤 arm도 스레드를 쓰지 않는다(6T 1.00–1.02×, CPU/wall 0.96). [T]
5. 같은 오차 기준 최선 외부 arm 대비 47/99. 손실은 재사용(0/6), MOL(2/20), DAE, 고차 양함수, matrix-free에 몰려 있다. [I]
6. 사용자가 바로 부딪히는 부채(고정 툴체인 1.94.1): `-D warnings` clippy가 `rodas5p-integrators`에서 84건,
   `rodas5p-krylov`에서 1건(린트 게이트는 `vigilode`만 덮는다). 할당 계약 테스트 바이너리 5개는 병렬 실행에서 실패하고
   `--test-threads=1`에서만 통과한다. [T]
7. `rodas5p-integrators` 테스트 스위트는 **기준 커밋에서 이미 빨갛다**: MOL 계약 3건이 자기 2차 수렴 요건을 못 맞추고
   (`mol_cartesian` c1, `mol_reaction` c7, `mol_sphere` c2; Cartesian 한 사례 1.78차), 레거시 소스 센티널 2건(g3, h2)은
   `sequential.rs`에 대해 낡은 해시를 들고 있다. [T]

차별점으로 남는 것: 타입이 있는 거부와 완전한 실행 기록(S1), 연속 확장의 W-filtered 내부 오차 제어(S2, 이제 질량형도 고속
드라이버에서), 부정확한 Rosenbrock 스테이지 풀이의 수송 잔차 예산(S3, 아직 결과가 아니라 추측), 인증된 다항식 이벤트(S4,
너무 느림), 격자 구조를 정확히 쓰는 스테이지 풀이(S5, 계획).

## 2. 실패 항목별 원인과 조치

수치는 같은 프로세스에서 번갈아 잰 비율이다. 측정 중 소유자 호스트에 다른 작업이 돌고 있었으므로(load 6–13, 코어 2의 SMT
짝이 사용 중) 절대 시간은 쓰지 않았고, "이후" 렌즈 B 값은 동결 기록 ÷ 측정 비율로 낸 **추정**이다.

| 실패 | 원인 | 조치 | 결과 | 상태 |
|---|---|---|---|---|
| E1 3.19–5.24×, E2 2.84–3.31×, E3 3.17–7.58× | 질량 arm이 순차 연구 드라이버(`rodas5p-sequential-dense-v2`)에서 실행됨. "미설명 2.2× 오버헤드"는 이 드라이버의 할당형 스텝 | 고속 client 드라이버에 질량형 스테이지 연산자 + `MassDenseLuClient`, `VigilODE::solve_mass_fast` / `solve_mass` | 수락 스텝 17개 구간 전부 동일, 거부 스텝 16개 동일(E3 1e-8: 155 대 156), 격자 오차 상대차 ≤1.4%, 8.2–9.1× / 6.4–7.1× / 6.1–6.9× 빠름. 렌즈 B 추정 0.35–0.62 / 0.44–0.51 / 1.13·1.16·0.47 | opt-in으로 해소 |
| C3 `rodas5p_sparse` OUTPUT_GRID_UNSUPPORTED ×6 | 솔버 한계가 아니라 arm 구성. prepared-client 경로는 이미 dense output 지원 | `VigilODE::solve_sparse_dense` | dense arm 대비 4.8–6.0× 빠름, 오차·스텝 동일, 격자 반환 | opt-in으로 해소 |
| C1/C2 2.20–2.89× | Rust 모델만 매 RHS·Jacobian마다 격자점당 sin 2회·cos 1회 재계산(Julia·Fortran 모델은 1회 계산). 프로파일 sin 31% + cos 12% | 동결 러너는 그대로 두고 후속 러너에 `banded_hoisted` arm | 상태 비트 동일, 2.2–2.3× 빠름 → 렌즈 B 추정 0.97–1.30 | 교란 제거(추정) |
| D7·D6 matrix-free 1–27 s | (a) shipped 정책이 매 사이클 40열 전부 실행 (b) 내부 rtol 1e-10 고정 (c) 직교화 커널이 순차합: MGS 54% + safe norm 14%, 연산자 20% | `FastKernelScope`(8누산기 내적, DGKS 재직교화), `VigilODE::solve_matrix_free_coupled`(열 검사 정책, 내부 rtol = 계수·rtol) | D7: 열 검사 5.0×, 합계 8.4×(계수 0.01)–14.4×(0.1). 그래도 FBDF+GMRES에 3–5× 뒤짐 | 개선, 여전히 손실 |
| Suite D MOL 18/20 | 위 (a)(b)(c) + 스텝당 8회 풀이 | 계획 RL-N4/N5/N8/N9 | MOL 빌더가 동결 러너 내부 전용이라 재측정 못 함 | 계획 |
| C4–C6 재사용 0/6 | Rosenbrock은 매 스텝 재분해. RODAS5P의 W-차수 2라 지연 불가(L-0141) | 계획 RL-N3 (W-차수 ≥3 Rosenbrock-W 또는 Newton 재사용 BDF) | — | 계획 |
| A10 1.91–3.75× | 5차 대 7–8차. 손실이 목표 정밀도와 함께 커짐 | 계획 RL-N7 (DOP853) | — | 계획 |
| E5 poly events 321×, grazing 0/2 | 실행의 약 77%가 큰 유리수 연산(GCD 정규화). 접선 이벤트는 근 개수 문제가 아님 | 계획 RL-N6 (구간 필터 → dyadic 정확 연산, 허용오차가 선언된 near-tangency) | — | 계획 |
| 6T 1.00–1.02× | 스레드 미사용 | 계획 RL-N13 | — | 계획 |
| D5_r2 극 전이 고리 2× | 극 옆 고리의 저차 폐합 | 계획 RL-N8 | 모형 계산: 극 건너 스텐실은 max-norm 4.00차 유지, 2차 폐합은 3차/2차 | 계획(모형 근거) |
| D2/D3 m=24 보간 패리티 | 벤치마크 기준해 투영 | 계획 RL-N12 | 재유도하지 않음 | 미해결 |

벤치마크 자체에서 찾은 것: 동결 기록의 `linear_solves`는 직접 풀이를 두 번 센다(`direct_solve_calls + linear_solves`;
dense 경로의 "18회/시도"는 실제 9회). 보고서의 "E1 선형 풀이 1.49배"는 이 합에 기대고 있다(RL-A1).

## 3. 이론 10단계 (요약, 본문은 `THEORY.md`)

- **T1** 비용 식별: 위 표의 원인 분해. [T]
- **T2** 질량형 RODAS5P: 좌곱 불변성(정칙 M이면 `y' = M⁻¹f`와 스테이지가 일치) [D], index-1 극한 [I,T],
  질량형 W-filtered 추정 `(M − hγJ)e = (h/2)(M P′ − f)` [D], impasse 점은 실패로 보고 [T].
- **T3** 재사용 경제: `N_R(c_J + c_F + 8c_S + 8c_f)` 대 `N_fac(c_J + c_F) + N_B k(c_S + c_f)`; BDF arm은 총 12–37회 분해. [D,T]
- **T4** all-shift closure: `a₂₁/γ + c₂₁ = 0`이므로 `u₂ = (1 − a₂₁)u₁ + W⁻¹R₂` — 선형 문제에서 2단계는 풀이가 필요 없다
  (MathHarness `C568a82cc9d`, PROVED_EXACT_CERTIFICATE). 이전 스테이지 우변에 대한 투영 시작(Fischer)은 D7 한 스텝에서
  Arnoldi 열을 21–37% 줄인다. [D,T]
- **T5** Rosenbrock 스테이지 풀이는 얼마나 정확해야 하나: Newton 반복이 없어 잔차가 그대로 스텝에 들어간다. 재야 할 양은
  출력으로 수송된 잔차 `‖W⁻¹r‖`(FRG LIV.D)이고 상대 잔차는 `κ(W)`를 거쳐서만 이를 묶는다. 7사례×3허용오차×4계수 스윕:
  계수 0.01은 오차를 1.18×(rtol ≤ 1e-6)·2.68×(1e-4) 안에 두고 열을 20–24% 줄임; 0.1은 최대 6.6×; 1은 최대 35×.
  그래서 opt-in 기본 계수를 0.01로 잡았다. guard 항등식은 MathHarness `Cb8262783ad`. [D,I,T]
- **T6** 이벤트: 계수는 dyadic 유리수라 GCD가 필요 없다; 접선은 "임계점에서 `|g| ≤ τ`"로만 판정 가능. [D]
- **T7** 양함수 차수 격차. [T,I]
- **T8** 8단계: 한 γ를 가진 Rosenbrock의 스테이지 결합은 변수 변환으로 분리할 수 없다(펜슬의 고유값이 `1/γ` 하나뿐이므로
  대각화 가능하면 `C + A/γ = 0`). RODAS5P는 A, C가 꽉 찬 하삼각이라 의존 깊이 8. 직접 경로에서 스테이지 풀이는 실행의
  9–26%라 스테이지 병렬의 상한은 1.11–1.35×; 폭이 있는 곳은 스테이지 **안**(커널·연산자), 같은 W를 공유하는 스테이지
  **사이**(투영 시작·재활용), 예측-보정 격자, 그리고 다른 방법(peer, Radau). [D,T]
- **T9** 아이디어×솔버 행렬: `IDEA_SOLVER_MATRIX.json`. [D]
- **T10** 구면·2D·3D: 극 건너 고리는 경도 π만큼 민 자기 자신 → 4차 유지 + 경도 DFT 후 모드별 5중대각 → 확산 스테이지의
  직접 풀이. Cartesian SBP는 텐서 고속 대각화. [T,D,P]

## 4. 코딩 10단계

| 단계 | 내용 | 상태 |
|---|---|---|
| C1 | 후속 러너 `benchmarks/referee_20261207/runner` (동결 러너를 라이브러리로 읽기만 함) | 완료 |
| C2 | `StageLinearSystem::stage_mass` 훅, 질량형 스테이지 우변·내부 추정, `MassDenseLuClient` | 완료 (테스트 6+3, 변이 검사 2종) |
| C3 | `vigilode::mass_fast`, `VigilODE::solve_mass_fast` / `solve_mass`(거부 사유와 함께 보호 경로로 fallback) | 완료 (테스트 4) |
| C4 | E1–E3 전후 측정 | 완료 |
| C5 | `VigilODE::solve_sparse_dense` | 완료 (테스트 2) |
| C6 | `rodas5p_krylov::FastKernelScope` (스레드 로컬, 기본 꺼짐; 꺼진 상태는 비트 동일) | 완료 (테스트 4) |
| C7 | `vigilode::mf_coupled`, `VigilODE::solve_matrix_free_coupled` | 완료 (테스트 3) |
| C8 | 감사 arm: 올바른 카운터, `banded_hoisted` | 완료 |
| C9 | 단일 프론트엔드: `VigilODE` 위의 opt-in 진입점 4개 + 행렬/계보 파일. **MethodRegistry 등록은 하지 않음**(RL-N2; 카탈로그가 고정 테스트에 묶임) | 부분 |
| C10 | 검증 | `RUN.json`의 validation 블록 |

통합 계보(이미 포팅된 것과 아닌 것)는 `LINEAGE.json`. 파일 근거가 없는 주제는 symbolic dynamics, algebraic topology 둘이고
각각 포팅 계획을 적었다.

## 5. 검증 (`RUN.json` validation)

- 핀: `verify_immutable_pins.py` 60/60, `epoch_v2_source_baseline_contracts` 3/3, 동결 벤치 트리는 기준 커밋과 바이트
  동일(`verify_run.py`, 54개 검사 PASS).
- **정정**: `verify_external_audit.py`는 벤치 브랜치의 범위 게이트(3c7a34b1 이후 벤치 밖 경로 변경 금지)라서 기준 커밋에서는
  PASS이고 이 브랜치에서는 설계상 FAIL이다(솔버 코드를 바꿨으므로). 커밋 `327190a3` 메시지의 "external-audit verifier PASS"는
  커밋 전 트리에서 본 결과라 커밋된 상태에는 맞지 않는다.
- 소유자 호스트, 고정 툴체인 1.94.1: `cargo fmt --check` PASS, `clippy -p vigilode -D warnings` PASS,
  `rodas5p-krylov` 테스트 PASS.
- `cargo test -p vigilode --release --no-fail-fast`: 통과 143, 실패 바이너리 2(`evo_wave04_alloc_contracts`,
  `evo_wave06_alloc_contracts`). 둘 다 헤더가 `--test-threads=1`을 요구하고, 같은 호스트·툴체인에서 단일 스레드로 3/3, 3/3 통과.
- `cargo test -p rodas5p-integrators --release --no-fail-fast`: 통과 334, 실패 바이너리 8 — 할당 계약 3(단일 스레드에서 통과),
  MOL 계약 3과 g3/h2 센티널 2(기준 커밋에서도 동일하게 실패; 이번 변경과 무관함을 기준 worktree 실행과 해시로 확인).
- 새 테스트 22개 전부 통과. 변이 검사: 스테이지 질량항 제거 시 4개, 내부 추정의 질량 결손 제거 시 2개가 실패.
- 독립 리뷰는 별도 에이전트로 수행하지 않았다(자체 점검만).

## 6. 한계

- 타이밍은 진단용이다. 소유자 호스트가 조용하지 않았다. 조용한 호스트 재측정은 RL-N1.
- E1–E3·C1/C2의 "이후" 렌즈 B 값은 추정이다.
- MOL(D1–D5) arm은 재측정하지 않았다.
- DOP853, 이벤트 필터, 투영 시작, 수송 잔차 정지, 레지스트리 등록은 구현하지 않았다.
- 내부 허용오차 계수 0.01은 7사례 스윕에 근거한 보수적 선택이지 정리가 아니다.
- `LINEAGE.json`의 단계별 귀속은 브랜치 이름과 날짜에 따른 것이고 커밋 단위로 재유도하지 않았다(파일 존재는 확인).


## 7. 개정 2 (2026-12-07 저녁): 소유자 결정 반영, 계보 정정, 추가 측정

### 7.1 반영한 결정

| 번호 | 지난 개정의 질문 | 답 | 인수인계에서의 처리 |
|---|---|---|---|
| OD-R1 | opt-in 경로 3개를 `MethodRegistry`의 RODAS5P 경로 변형으로 등록할 것인가 | 등록 | RL-N2를 다시 썼다. 명시 요청으로만 실행되는 변형으로 등록하고, 기본 경로·capability 응답·순위 선택은 한 비트도 바꾸지 않는다(등록 ≠ 승격). |
| OD-R2 | 고정된 matrix-free 드라이버를 고치려면 새 epoch인가, 병렬 드라이버 파일인가 | 새 epoch 개시 | Epoch v3 개시 절차를 Epoch v2 선례 그대로 명세했다(`epoch_v3/EPOCH_V3_OPENING_SPEC.md`). 단, 아래 7.2의 이유로 "실제로 고칠 차이가 확인될 때만" 연다. |
| OD-R3 | 빠른 질량 경로를 기본으로 올리는 게이트를 사전 등록할 것인가 | 사전 등록 | 사전 등록 초안을 썼다(`prereg/`). 상태는 `DRAFT_NOT_FROZEN`. 승격 자체는 결정되지 않았다. |
| OD-R4 | 비용이 같은 모델과 바로잡은 카운터를 가진 두 번째 벤치마크 정체성 | 새 벤치마크 실행기 작성 | RL-N12를 계약 10개(B1–B10)로 다시 썼다. 동결 러너와 그 증거는 읽기 전용. |

결정 원문과 "허가한 것 / 허가하지 않은 것"은 `OWNER_DECISIONS_20261207.json`.

### 7.2 지난 개정의 결함 (내가 놓친 것)

1. **계보 누락.** 고정 드라이버 안에는 결합 WRMS 스테이지 목표(ALG01–06), FRG 전치 가중 스테이지 허용오차,
   current-W 투영 두 가지가 이미 opt-in으로 들어 있고, 등록된 판정은 비정규(nonnormal) 셀에서 FAIL이거나
   "기준선 유지"(V03-N11)다. VR2-A는 완료된 스테이지 해로 시작 벡터를 만드는 투영을 이미 재서, 열은 39.3% 줄었지만
   같은 허용오차의 오차가 P1의 438–702배가 되어 기각했다. 지난 개정의 RL-N4·RL-N5와 질문 2는 이 이력 없이 쓴 것이다.
   그래서 RL-N16(기존 opt-in을 드라이버 수정 없이 한 코퍼스에서 평가)을 앞에 두고, 그 결과가 "고쳐야 할 차이 있음"일
   때만 RL-N5 → RL-N17(epoch 전환)로 간다.
2. **`mf_coupled` 기본값.** VR1-B 코퍼스 32셀에서 기본 계수 0.01은 밀집 쌍(dense twin) 오차의 1.5배를 넘는 셀이 8개다
   (P1은 2개). 6개가 느슨한 내부 허용오차 때문에 새로 생겼다. 모든 오차는 `rtol` 아래지만, 저장소가 등록해 둔 규칙
   (ALG01의 1.5배, VR2-A의 P1 대비 3배)을 어긴다. 라우팅된 내부 허용오차(1e-10)에서는 재결합 커널을 써도 P1과 같은
   2셀뿐이다. 따라서 등록할 matrix-free 변형은 "열 단위 검사 + 재결합 커널 + 라우팅 허용오차"이고, 기본값을 고치는 것이
   RL-N2의 첫 단계다(D-R2-1).
3. **스윕 기준 arm 표기.** `rtol = 1e-4`에서 기준 arm의 내부 허용오차는 1e-10이 아니라 1e-8이었다. 수치는 그대로이고
   설명이 틀렸다(`THEORY.md` 부록 A5).
4. **RL-N11 수락 기준.** "허용/거부 스텝 동일"은 이미 본 데이터(E3, 1e-8에서 155 대 156)와 맞지 않고, "오차 2% 이내"는
   1.4%를 본 뒤에 고른 값이었다. 철회하고 사전 등록 초안으로 대체했다.

### 7.3 이번에 잰 것 (컨테이너, stable 툴체인; 수치는 `verify_run.py`가 데이터에서 다시 계산)

- VR1-B 탐침(`benchmarks/referee_20261207/runner/src/bin/vr1b_lineage_probe.rs`): S와 P1의 합계가 VR1-B 기록과
  일치(열 790,640 / 124,506, JVP 830,174 / 164,026). 계수 0.01의 JVP 합계는 P1보다 8.5% 적다.
- D7(`rtol = 1e-6`, 14표본 최솟값): 열 검사 4.65배, 재결합 커널 1.55배, 느슨한 허용오차 1.35배. 등록 규칙을 P1보다
  나쁘지 않게 지키는 구성(앞의 둘)은 shipped 대비 7.24배, 느슨한 허용오차까지 쓰면 9.80배.
- 솔버 소스는 이번 개정에서 바꾸지 않았다.

### 7.4 임계값의 출처

`PLAN.json`의 모든 노드에 `threshold_basis`(저장소 선례 / 유추 / 설계 규칙 / 탐색 데이터 / 근거 없음)와
`prior_results`를 달았다. "근거 없음"과 "유추"로 분류된 숫자는 잠정값이고, 소유자가 확인하기 전에는 그 노드가 PASS를
주장하지 못한다. 질문 목록은 `handoff_r2/OPEN_QUESTIONS.md`(Q1–Q9).

### 7.5 라벨 정정

- g3/h2 센티널 실패는 고칠 "낡은 해시"가 아니라 의도적으로 보존된 기록이다:
  `HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206`.
- MOL r = 1 계약 3개의 실패는 알려진 미해결 항목이다(`mol_r1_closed_by_epoch_v2 = false`, 고정 임계값).
- 할당 계약 5개는 프로젝트의 단위 규율(`RUST_TEST_THREADS=1`)에서 통과한다. 병렬 실행 실패는 프로토콜 문제다.

### 7.6 한계

- 탐침은 컨테이너(stable)와 소유자 호스트(고정 툴체인 1.94.1) 양쪽에서 돌렸고, 두 결과 파일은 벽시계 시간을 빼면
  동일하다. D7 분해는 컨테이너에서만 쟀다.
- 계보 조사는 `research/LEDGER.jsonl`(262행)과 `docs/vigilode_vr*`의 키워드 검색이다. 빠진 것이 더 있을 수 있어서,
  노드마다 첫 측정 전에 계보 조사를 의무로 넣었다.
- ALG01의 31셀 코퍼스는 이번에 돌리지 않았다(RL-N16).
- 독립 리뷰는 수행하지 않았다.
