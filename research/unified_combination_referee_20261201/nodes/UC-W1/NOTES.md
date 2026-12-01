# UC-W1 노트: D6 표, 고정 행렬, stale-step 인자의 native W-method 드라이버

판정: **FAIL, 중단 기준 K1과 K2 발생.** 노선을 음성으로 닫는다.
코드와 사전등록 커밋 `359fbc36`(gate는 이 커밋의 binary, sha256은 RESULT.json). gate 실행 1회.

## 한 일
- `rodas5p-integrators/src/w5_frozen.rs`: `integrate_w5_frozen_observed`. D6 표의 블록 형식(16단계 표를
  비트로 재구성하는 test), `StageLinearSystem` client(dense, sparse 등), 저장 인자 solve 1회 × `h/h_p`,
  재선형화(나이 50, 거절), 재인수분해(`|h-h_p|/(h+h_p) > 0.5`), step-ratio monitor와 형식 있는 중단 사유.
  opt-in이며 facade, 카탈로그, 기본 경로에는 연결하지 않았다.
- 계약 test 14개(`uc_w5_frozen_contracts`): 차수(정확/영/무작위 행렬, 관측 차수 ≥ 4.6), k-형식과의 비교로
  stale-step 항등식, 카운터 항등식, dense/sparse 일치, monitor(Robertson, HIRES에서 중단, Brusselator에서는
  중단 없음), 콜백 전 거절, 부분 결과.

## 결과 (gate, 진단용 시간)
목표 오차 = 기준 경로의 rtol 1e-6 끝점 오차. 비율은 candidate / baseline.

| 크기 | 기준 경로 | 시간 비율 | 수락 스텝 비율 | 인수분해 (w5 / 기준) | solve (w5 / 기준) |
|---|---|---:|---:|---:|---:|
| 2D m=96 | sparse | 1.450 | 1.666 | 19 / 46 | 1362 / 368 |
| 2D m=160 | sparse | 1.743 | 1.973 | 20 / 50 | 1763 / 400 |
| 3D m=20 | P2 | 3.852 | 1.452 | 12 / 0 | 912 / 0 |
| 3D m=24 | P2 | 5.899 | 1.694 | 16 / 0 | 1140 / 0 |

(w5 쪽 횟수는 두 tolerance 사이의 보간값. P2는 인수분해가 없고 JVP 5709, 6710회를 쓴다.)
오차 1e-6, 1e-8에서의 서술용 비교는 `UC_W1_SUMMARY.json`: 잴 수 있는 일곱 점에서 스텝 비율 1.38–2.05.

## 왜 (관측과 해석을 구분)
- 관측: 같은 rtol 1e-6에서도 스텝이 1.24–1.42배다(2D 1.33, 1.42). 같은 rtol에서 오차는 2D m=160만
  기준보다 작고(0.5배) 나머지는 2.1–12.2배 크다. 오차가 tolerance에 대해 단조가 아니다.
- 관측: 시도 1회의 시간은 2D에서 sparse RODAS5P 한 스텝의 0.73–0.96배였다(계획의 예측 0.61–0.97과 겹친다).
  예측과 어긋난 것은 스텝 비율이다(예측 0.60–0.72, 실측 1.67–1.97). 스텝이 같았어도 2D 시간 비율은 0.8 근처다.
- 관측: rtol 1e-6에서 실행 전체가 스텝 46–50개인 짧은 문제이고, `h0 = 1e-6`에서 5배씩 커지는 구간마다 인수분해가
  든다(step 인수분해 6–8회).
- 해석(확인하지 않음): E7의 1D Brusselator는 스텝이 많고 재선형화가 드문 문제라 이 grid 문제로 옮겨지지 않았다.

## 사후 점검 (`scripts/posthoc.py`, gate 뒤에 작성, 판정에 쓰지 않음)
- bracket 규칙을 바꿔도 K1은 남는다: 2D m=160에는 bracket이 둘 있고 느슨한 쪽은 시간 1.15, 스텝 1.30이다.
  m=96은 bracket이 하나뿐이다(1.45, 1.67; K2도 이것만으로 발생).
- monitor를 끈 arm(서술용): 2D 시간 1.30, 1.13, 스텝 1.73, 1.31. 역시 K1. monitor 비용이 원인이 아니다.
- 오차 추정 보강(다섯째 sweep)은 gate arm에서 한 번도 거절을 만들지 않았다. 보강이 원인이 아니다.
- 커널 최소제곱(잔차 ≤ 8% 2D, ≤ 3% 3D): F/S(우변 포함) 12.9, 12.8(2D), 39, 41(3D).
- 3D에서 w5는 *sparse* RODAS5P 대비로는 같은 rtol 1e-6에서 시간 0.71(m=20), 0.76(m=24)이다(오차는 더 크다).
  그러나 기준은 P2이고 P2가 훨씬 빠르다.

## 중요한 발견: 표의 embedded 추정은 다섯째 sweep을 보지 않는다
계약 test 중 1D Brusselator rtol 1e-4에서, 다섯째 sweep이 폭발해 크기 1e44인 상태가 추정값 8e-26으로
**수락됐다**(`max(|y|, |y_new|)` 척도가 폭발한 상태로 커진 탓). 표는 넷째 sweep만 읽는다. 드라이버는 두
sweep에 같은 가중치를 적용해 큰 쪽으로 제어한다. E3, E4, E7의 emulation(`rowlab.py`)에는 이 보강이
없다(그 기록을 다시 돌리지 않았고, VR3 예제 드라이버는 확인하지 않았다).

## 계획과 다르게 하거나 해석한 곳
사전등록 부록의 "Interpretations" 절 그대로다: monitor의 추정은 RODAS5P 시험 스텝, 추정 보강, supernodal 경로.
NEXT_PLAN에 적힌 "dense와 sparse 인자 위"는 client로 만족한다. monitor의 dense relaxation 문제(n=300)는
test하지 않았다(Robertson, HIRES만). `MethodFallback` 연결은 files 목록에 없어 하지 않았다.

## 검증
- integrator 10 binary: 72 통과, 0 실패, 2 ignored. `vigilode` 전체(`--no-fail-fast`): 704 통과, 0 실패, 7 ignored.
  둘 다 `359fbc36`에서, profile `measurement`, 1.94.1.
- 변이 24개: 23개는 처음부터 검출, 1개(비유한 해 검사 제거)는 살아남아 test를 더해 검출했다. 24개 실행 뒤
  내부 루프와 인자 묶음만 다시 썼다(반올림 순서만 바뀜, 14개 test 통과).
- clippy: 새 파일 세 개에 진단 없음(`-D warnings`는 쓰지 않음). 금지 경로 diff 없음. validator exit 0.
- 하지 않음: 독립 검토, release profile(fat LTO), 전체 workspace test, 할당 검사, hosted CI.

## 측정 조건
한 코어 고정, 크기마다 시작 시 1분 load 1.78–1.98(기준 < 2). 끝에는 2.36–3.30으로 이 프로세스 외의 부하가
있었다(`results/RUN_LOG.txt`). 시작 전 크기 사이 대기 있음. 기준 arm의 rtol 1e-6 시간 범위는 2D 533–560,
2263–2569 ms로 배수에 비해 작다. 시간은 권위 없는 호스트의 진단용이다.

## 하지 않은 것 / 다음
- 상수를 바꾸지 않았다. 노선은 닫는다. 드라이버는 시험 경로로 남기며 카탈로그에 올리지 않는다.
- UC-W2, UC-N5, UC-N6은 UC-W1에 의존한다. 세 노드는 UC-W1의 결과를 전제로 하므로 소유자에게 묻는다.
- 의존이 없는 다음 노드: UC-S1, UC-P3(둘 다 UC-P1만 필요).
