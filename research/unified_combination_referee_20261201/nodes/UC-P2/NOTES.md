# UC-P2: matrix-free 경로의 전처리기 자리와 분리 가능 전처리

판정: **FAIL** (수용 기준 A3 미달, 중단 기준은 걸리지 않음). 사전등록 커밋 9f61412c, gate binary 커밋 5636b908, 최종 코드 58708021.
사전등록 규칙에 따라 노선을 닫지 않고 소유자에게 묻는다. UC-N4는 열리지 않는다(중단 기준 미발생).

## gate (주 arm: Dirichlet 전처리 + P2)
| 기준 | 1e-4 | 1e-6 | 결과 |
|---|---|---|---|
| A1 거절 스텝 ≤ 희소, 선형 실패 0 (다섯 크기) | 0 / 0 | 0 / 0 | 통과 |
| A2 2D m=96 승인 스텝당 JVP ÷ 출하 정책 ≤ 0.2 | 0.052 | 0.119 | 통과 |
| A3 3D m=24 wall ÷ P2 ≤ 0.7 (5회 중앙값) | 0.585 | **0.862** | **미달** |
| K1 m=48→96 stage당 반복 증가 > 1.5 | 1.05 | 1.05 | 미발생 |
| K2 JVP 감소 < 3 | 19.1 | 8.4 | 미발생 |

## 읽을 것
- 2D: 출하 정책과 P2는 m=160에서 스텝 59–86개를 거절한다. 전처리 arm은 희소 경로와 같은 스텝(25, 50)이고 거절 0.
  희소 경로 대비 wall은 m=48 1.22–1.26, m=96 1.29–1.32, m=160 0.86–0.93배(1회 측정, 진단용).
- 3D: 희소 경로 대비 m=16 0.46–0.49, m=24 0.13–0.14배. P2 대비는 m=16에서 0.99, 1.34(더 느림), m=24에서 0.585, 0.862.
  이 크기의 P2는 스텝당 JVP 168–227회로 이미 반복이 적고, 전처리 적용 1회가 JVP보다 비싸다.
- 원인(사후 진단, perf, 3D m=24, 1e-6, 주 arm만): 사인 변환과 FFT 약 절반, 직교화 약 1/4, JVP 약 1/8.
- 보조 arm(주기 전처리): 거절 0. A2 값은 0.140(1e-4), 0.292(1e-6)로 1e-6에서 기준을 넘고, A3 값은 0.643, 0.857이다.
  2D에서 반복이 격자와 함께 는다(m=48→96 열 수 1.30–1.32배). 판정에 쓰지 않는다.
- `vigilode` 전체 704개와 integrator 34 binary는 lint 수정(58708021) 직전 코드에서 돌렸다. 수정 뒤에는 새 test 둘과
  `spatial_separable`만 다시 돌렸다(통과).

## 계획과 다른 점
- 계획의 이름은 `SeparableStages::as_preconditioner`지만 그 해법은 주기 경계다. 문제는 Dirichlet 벽이라 정확한
  해법인 `SeparablePreconditioner::dirichlet_box`를 주 arm으로 추가했다. 실행 전에 사전등록에 적었다.
- files 목록 밖: `spatial/preconditioner.rs`(새 파일), `error.rs`, `solution.rs`, `solve.rs`, `spatial.rs`,
  `selection/frontend.rs`, 새 test 2개, 예제, `tests/uc_grid_problems/mod.rs`(필드 2개 추가).
- 출하 m=160의 1회 측정은 부하가 낮을 때 시작했으나 1코어 고정 외 조건을 통제하지 않았다.
- 사전등록 뒤 코드 결함 1건: 자리의 범위 검사가 rhs 평가 뒤였다. 계약 test가 찾아 gate 실행 전에 고쳤다.

## 하지 않은 것
독립 검토, release profile, workspace 전체 test, hosted CI, push(아래).

## 떠오른 가설 (열지 않음)
- 사인 변환을 짝수/홀수 대칭으로 절반 길이로 줄이면 3D 적용 비용이 줄 것이다.
- `ResidualAccounting::ReuseConfirmed`를 쓰면 stage마다 JVP와 적용이 한 번씩 준다(지금 P2와 같은 조건으로 두었다).
- 상태 의존 반응률을 쓰는 갱신과 계수 대칭 스케일링.

## 다음 최소 행동
소유자: 노선을 (a) 2D 전용 opt-in 경로로 남길지, (b) 위 커널 개선을 새 사전등록으로 할지, (c) 닫을지.
UC-W1은 UC-P1만 필요로 하므로 이 판정과 독립이다.
push하지 않았다: 프로젝트 설정이 `git push *`를 거부한다. 로컬 브랜치 `research/uc-od4-sparse-direct-variant-20261201`,
`research/uc-p2-mf-preconditioner-20261201`에만 있다.

## 소유자 결정 (2026-12-01, 판정 뒤에 추가)
물음 "(a) 2D용 opt-in으로 두기, (b) 사인 변환 커널을 줄여 새 사전등록, (c) 닫기"에 대한 답: **a**.
판정 FAIL과 숫자는 그대로다. 경로는 지금처럼 `MethodChoice::Explicit` opt-in, `ImplementedUnqualified`로
둔다. 사인 커널 개선은 계획에 올리지 않고, UC-N4는 열지 않는다.
