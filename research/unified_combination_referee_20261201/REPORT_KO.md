# 심사 보고서 — 통합·결합 심사 루프 (2026-12-01)

대상: `research/v0.3-frg-plan-20261130` @ `f16a45f7` (최신 코드). 이번 실행 브랜치:
`research/unified-combination-referee-20261201`. 심사 범위: 2026-11-24 심사 루프 이후의 전 갱신
(RETRO/WARP, M0–M2, VR0–VR6, v0.3 FRG N01–N14)과 "타 solver와 구별되는 production solver"라는 목표.

근거 표기: **측정** = 이 저장소의 native 실행 파일이 이 호스트에서 낸 값, **모사** = Python 실험실
(`scripts/rowlab.py`)의 값으로 예측일 뿐 라이브러리 근거가 아님, **추론** = 측정값에서 계산으로 얻은 결론.
이 호스트의 wall time은 저장소 규칙상 권위가 없고 진단용이다.

## 0. 판정

**최종 권고: Major revision.** 연구 플랫폼으로서의 규율(음성 결과 보존, 사전등록, typed refusal,
bit-for-bit 계약)은 강하다. 그러나 "타 solver 대비 구별되는 장점"은 현재 근거로 주장할 수 없다. 이번
실행의 결론은 다음 다섯 가지다.

1. **지연 인수분해(lagged LU) 노선은 횟수로는 성공, 비용으로는 실패다.** 정리 T1(증명·수치검증 완료)을
   적용한 transport arm은 B1의 kill gate를 처음으로 통과했다(HIRES 0.300, Brusselator 0.193 인수분해/승인
   스텝, 한도 0.4). 그러나 같은 arm이 측정한 모든 사례에서 보호 드라이버보다 2.2–14배 느리다. 원인은
   gate가 비용이 아닌 횟수를 세기 때문이다. 가속기로서는 기각을 권고한다. 마지막으로
   남았던 체제(3D 희소 인수)는 matrix-free P2가 이미 지배한다.
2. **희소 직접 stage client는 2D 비분리 문제에서 가장 빠른 경로이고, 3D에서는 아니다.** 예약만 되어 있던
   1줄짜리 `stage_clients/sparse_lu.rs`를 구현했다. 2D 변계수 반응-확산에서 2304 미지수부터 banded 대비
   2.4–36배, 더 나은 matrix-free 정책 대비 1.9–87배 빠르다. 3D에서는 banded보다 13–33배 빠르지만
   matrix-free P2 정책이 희소 직접 경로보다 1.5–5.5배 빠르다(측정, 진단용 시간). 방법·제어기·출력은
   보호 드라이버 그대로다.
3. **W5 표는 stiff 비선형 문제에서 차수 저하를 겪는다.** 정확한 Jacobian을 주어도 RODAS5P 대비 스텝이
   2.8–22배다(모사). 반면 포물형 문제(Brusselator)에서는 동결 Jacobian + 지난 스텝 인수 그대로 쓰기만으로
   RODAS5P의 0.44–0.81배 스텝, 스텝당 인수분해 0.11–0.29회가 나온다(모사). 이것이 다음 후보다.
4. **프로젝트의 동기 문장은 현재 코드의 직접 경로에서는 사실과 다르다.** 동일 오차에서 RODAS5P는 BDF보다
   스텝이 3–5배 적지만 인수분해 수는 비슷하고 Jacobian 평가가 6–10배 많다(모사, SciPy BDF). 병목은
   "8회의 순차 stage"가 아니라 "매 스텝의 Jacobian과 인수분해"다.
5. **단일 프런트엔드는 한 걸음 전진했다.** `MethodParams`에 `stages`, `separable`, `lagged_relaxation`을
   더해 `VigilODE::solve_method` 하나로 RODAS5P의 모든 stage 선형대수와 lagged 완화에 도달한다. 기본 경로와
   카탈로그는 바뀌지 않았다(회귀 122개 + 신규 8개 통과).

## 1. 강점

- **음성 결과를 지우지 않는다.** 원장 262행 중 FAIL 70, INCONCLUSIVE 15, INVALID 7이 그대로 남아 있고
  (`NEGATIVE_INDEX.json`), original C1/C2/C7 공간 gate 실패와 `v0.2.0-scoped-rc2`가 보존되어 있다.
- **typed refusal과 bit-for-bit 계약.** 레지스트리 어댑터는 직접 호출과 비트 단위로 같고, 거절은 사용자
  콜백 진입 전에 일어난다. 이번 변경도 이 계약 위에서 검증할 수 있었다.
- **직접 경로의 경쟁력.** 2026-11-29 mid-adversarial 비교에서 dense/banded 직접 경로는 최선의 외부 solver
  대비 1–2배 이내다(`docs/vigilode_mid_adversarial_20261129/`).
- **구조-정확 stage solver.** 구면·상자의 분리 가능(Fourier) stage solver, banded two-way, 구조/Schur 경로.
- **N14 패키지 재현성.** 결정적 archive 2회 동일, 18개 binary 108개 test 통과
  (`research/vigilode_v03/N14/REPORT_KO.md`).

## 2. 치명적 약점 (그대로면 reject 사유)

**F1. 구별되는 장점의 실증이 없다.** SSOT 스스로 `NO_SOLVER_RELEASE / SCIENTIFIC_HOLD`, G0
`NOT_REQUALIFIED`, production `HOLD`로 기록한다. 직접 경로는 "경쟁력 있음"이지 "우위"가 아니다. 이번 모사
(E3)에서 동일 오차 1e-6 기준 Robertson은 RODAS5P 인수분해 102회 대 BDF 92회, HIRES는 208 대 147이다.
스텝 수 우위가 인수분해 수 우위로 이어지지 않는다.

**F2. gate가 비용이 아닌 대리 지표를 잰다.** B1/B1c의 gate "승인 스텝당 인수분해 0.4 이하"(L-0141)는
횟수다. 이번 실행에서 그 gate를 통과한 transport arm이 full Jacobian n = 600에서 2.15–2.81배, gate 사례에서
8–14배 느렸다(`UC_N3_LOCAL_n600.jsonl`, `UC_C3_NATIVE.jsonl`). 이 호스트에서 인수분해 1회의 시간은 solve
34회분으로, 연산 수 모델(n/3 = 200)의 6분의 1이다. 소거는 blocked(faer)이고 solve와 행렬-벡터 곱은 인수
전체를 한 번씩 훑는 단일 합이기 때문이다(`UC_K1_KERNEL_RATES.jsonl`). L-0316의 gate는 보호 방법이 허용오차
2% 변화만으로 자기 자신에게 실패한다. INVALID 7행은 실행 산출물이 아닌 literal table이었다.

**F3. 비교 기준이 섞여 있다.** "external/P1 = 0.016" 계열 수치는 전처리 없는 matrix-free 정책과 banded
직접 solver의 비교다. 이번 측정(UC-C5)에서 출하 matrix-free 정책은 2D 9216 미지수에서 선형 해 실패로
스텝을 21회 거절하고 희소 직접 경로보다 62배 느리며, 25600 미지수에서는 100배 느리다. 반대로 3D에서는
P2 정책이 네 경로 중 가장 빠르다. 경로의 우열이 차원과 크기에 따라 뒤집히는데, 어느 쪽도 선언된
구조에 따라 한 프런트엔드에서 선택되지 않는다. matrix-free 경로에는 전처리기 자리도 없다.

## 3. 중요 약점 (major revision 사유)

**M1. 진입점이 흩어져 있다.** facade에 14개 이상의 solve 진입점이 있고, 레지스트리 카탈로그는 9개
항목(`v03-2026-11-17`)이다. stage 정책·분리 stage·lagged 완화는 이번에 레지스트리로 들어왔지만
`release_endpoint`, `release_mol`, `structured`/`graph_schur`, `low_rank_endpoint`, `adaptive_modal`, DAE
evolution, `Dopri5Ensemble`, 공간 adjoint, `SwitchingSolver`는 여전히 별도다(계획 UC-P3).

**M2. 고등수학 모듈의 다수가 어떤 solver에도 연결되어 있지 않다.** 정적 조사 361개 모듈 중 39개가
고립, 138개가 라이브러리 내부 전용이다. 예: `leja_action.rs` 4313줄, `polynomial_action.rs` 3477줄,
`packet_window.rs` 2151줄, `transactional_q1_q2.rs` 2001줄, `gcrodr.rs` 1310줄. 여러 모듈이 머리말에서
"research only, no integrator calls this"라고 스스로 밝힌다. `sparse_direct.rs`는 test에서만 쓰였고 sparse
stage client는 "Reserved" 한 줄이었다. 28개 능력 단위 사이의 조합 24쌍을 검토한 결과 16쌍은 한 번도 시도된 적이 없다
(`CAPABILITY_MATRIX.json`).

**M3. W5 노선(VR3)의 평가 체제가 맞지 않았다.** W-방법의 이점은 "낡은 행렬과 낡은 인수를 써도 차수가
유지된다"는 것인데, 평가는 정확한 JVP를 쓰는 matrix-free 체제에서만 이루어졌다(중앙값 0.18–0.43배).
표는 `docs/` 아래 오프라인 구성물로만 존재하고 crate에 드라이버가 없다.

**M4. O(n²) 커널.** 저장 인수 solve와 dense 곱이 행마다 단일 누적합이다. 8개 부분합 형태는 1.5–1.8배
빠르다(측정, 참고 커널). 반복 기반 stage solver 전부에 불리하게 작용하므로, 과거 반복 계열 음성 결과의
시간 수치 일부는 이 비대칭의 영향을 받았을 수 있다(추론; 재측정 전에는 주장하지 않는다).

**M5. v0.3 FRG N01–N14는 solver를 바꾸지 않았다.** N14 보고서가 "production solver source에는 변경이
없다"고 명시한다. 관측·보증 계층과 패키징의 진전이며, "completed / qualified_limited"는 capability 인증이
아니다. 외부 독자가 solver 진전으로 읽을 여지가 있다.

**M6. 고정 toolchain을 이 호스트에서 쓸 수 없다.** 1.94.1 설치 불가로 stable 1.97.0을 썼다. 이 조건에서
`cargo fmt --check`는 부모 커밋의 7개 파일에서 이미 차이를 낸다.

## 4. 사소한 약점

- `VigilodeOptions`의 세 옵션은 저장만 되고 읽히지 않는다(모듈 문서에 명시되어 있음).
- 카탈로그의 lagged 항목 evidence 문구는 이번 결과를 반영하지 않는다(카탈로그 버전 변경은 소유자 결정).
- lagged test binary에 ignored 4개.
- 모사 문제 `vdpol1000`은 기준해 교차검증에 실패해(proxy 2.8e5) 동일 오차 비교에서 제외했다.
- 모사 문제 `adr_osc_n200`은 LSODA가 Adams 모드로 푼다. stiff-진동 판별 문제로 부적합하다.

## 5. 이번 실행에서 실제로 바꾼 것

| 노드 | 내용 | 결과 |
|---|---|---|
| UC-C1 | `rodas5p_core::resolvent_transport::CayleyTransport` | 계약 test 8개 통과, 240개 행렬 사례 검증 |
| UC-C2 | lagged 드라이버 Cayley 완화 (사전등록) | count gate **FAIL** (0.525, 0.561) — 음성으로 기록 |
| UC-C3 | transport 전처리기 (사전등록) | count gate **PASS** (0.300, 0.193); gate 사례에서 시간은 8–14배 느림 |
| UC-N3-local | full Jacobian 비용 진단 (사전등록) | n = 600에서 **반증** (1.71–2.81배 느림) |
| UC-C4 | `MethodParams` 확장 | 신규 8 + 회귀 122 통과, 기본 경로 불변 |
| UC-C5 | `SparseLuStageClient` | 계약 test 4개 통과; 2D 최속, 3D는 matrix-free P2에 뒤짐 |

경로 비교(UC-C5, 변계수 반응-확산, 진단용 단일 실행 시간, rtol 1e-4 / 1e-6):

| 문제 (시간: 초) | 희소 직접 | banded | matrix-free 출하 | matrix-free P2 |
|---|---:|---:|---:|---:|
| 2D 24^2 (n = 576) | 0.02 / 0.03 | 0.02 / 0.04 | 0.19 / 0.32 | 0.04 / 0.06 |
| 2D 48^2 (n = 2304) | 0.16 / 0.31 | 0.38 / 0.76 | 1.12 / 1.87 | 0.46 / 0.58 |
| 2D 96^2 (n = 9216) | 0.43 / 0.78 | 7.09 / 13.3 | 26.7 r / 12.4 | 16.4 r / 6.14 |
| 2D 160^2 (n = 25600) | 1.71 / 3.19 | 60.1 / 116.1 | 170.7 r / 174.8 r | 148.8 r / 121.0 r |
| 3D 12^3 (n = 1728) | 0.14 / 0.23 | 1.84 / 3.53 | 0.49 / 0.96 | 0.09 / 0.12 |
| 3D 16^3 (n = 4096) | 0.56 / 1.07 | 14.8 / 28.1 | 1.43 / 2.49 | 0.33 / 0.42 |
| 3D 20^3 (n = 8000) | 2.44 / 4.32 | 76.6 / 142.7 | 3.20 / 5.39 | 0.87 / 1.02 |
| 3D 24^3 (n = 13824) | 6.68 / 12.1 | - / - | 6.25 / 9.96 | 1.82 / 2.22 |

`r` = 선형 해 실패로 스텝이 거절된 실행. 네 경로는 거절이 없는 한 승인 스텝 수와 끝점 오차가 같다(같은
방법, 다른 소거). 2D에서는 모든 크기에서 희소 직접이, 3D에서는 모든 크기에서 matrix-free P2가 가장 빠르다.

## 6. 수정 우선순위

1. 희소 직접 경로를 facade와 레지스트리에 연결한다 — 2D의 경로 (UC-P1).
2. matrix-free 경로에 전처리기 자리를 만들고 분리 가능 연산자를 전처리기로 쓴다 — 3D의 경로이며,
   2D에서 본 스텝 거절의 처방이다 (UC-P2).
3. W5-D6 동결 Jacobian + 지난 스텝 인수 드라이버를 native로 만들고 비용 gate로 판정한다 (UC-W1).
   stiff 비선형 문제에서는 typed stop 후 RODAS5P로 fallback한다.
4. 구면 변계수 문제의 희소 pattern 제공자 (UC-S1), 분리 연산자를 행렬로 쓰는 W-방법 (UC-W2).
5. 남은 진입점의 레지스트리 어댑터 (UC-P3).
6. lagged 노선은 닫는다. UC-N4(희소 3D 시험)는 UC-P2가 실패할 때만 연다.
7. 구별을 주장하려면 사전에 고정한 문제 집합과 같은 호스트의 외부 기준선이 필요하다 (UC-B1).
8. gate는 비용을 재도록 고친다. L-0316 재보정 (UC-G1), 원장 행의 산출물 연결 (UC-G2).

## 7. 하지 않은 것, 확인하지 않은 것

- 산출자와 분리된 독립 심사를 돌리지 않았다. `THEORY.md` 8절의 결정은 모두 잠정이다.
- `vigilode` 전체 suite, workspace 전체, `--all-features`는 돌리지 않았다. 실행한 binary 목록은
  `CODING.md` 6절에 있다.
- 원장에 행을 추가하지 않았다(스크립트 경유만 허용, 소유자 결정 OD-2). root `SSOT.md`/`SSOT.json`도
  바꾸지 않았다(OD-1).
- 외부 solver(CVODE, RADAU5, Julia)와의 native 비교는 이 호스트에서 하지 않았다. 외부 수치는 SciPy 모사뿐이다.
- GPU 가설(H9)은 시험하지 않았다.
- DAE, adjoint, FRG 관측 계층은 문서로만 감사했고 실행하지 않았다.
