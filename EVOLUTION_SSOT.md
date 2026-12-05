> **2026-12-05 execution-state correction:** The W1–W6 finite plan completed at `f02d91fdcac409914fcef4bf66651e83559d8b45`; no next wave remains. [RELEASE_SSOT.md](RELEASE_SSOT.md) is the current explicitly authorized release-preparation route. The P0/wave01 pointers below are preserved historical planning state, not current execution instructions.

# VIGILODE-EVO-v1.0 — 비용·정확성 및 유한 공진화 연구 정본

기준일: 2026-12-04 Asia/Seoul. 사용자 요청으로 시작한 후속 연구 계보다. 실행 설정의 정본은 EVOLUTION_SSOT.json, 전체 수학·코딩 계획은 docs/plans/2026-12-04-vigilode-evolution.md다.

## 현재 결정

P0의 비용·정확성 각각 R1–R10 후 C1–C10의 계산·구현·검증 자료가 완성됐다. 첫 후속 wave는 PREPARED_NOT_EXECUTED이며 다음 실제 단계는 **wave01 R1**이다. 연구 branch는 research/vigilode-coevolution-20261204이고 출발 commit은 a890b8c9f7f68765897f9856f6bcdceb74cb943e다.

- 비용: 전체 CSC와 정확히 일치하는 선언된 scalar periodic diffusion에 한정해 checked Fourier 경로를 명시적으로 선택할 수 있다. H08 strict target1e-6에서 paired speed ratio fresh10.924437, reuse12.014061을 관측했다.
- 정확성: PreparedSparse의 WFilteredEnforce를 실제 native dense controller/auxiliary solve로 연결했고 cache 복구와 실제 작업 계수를 검증했다. 지원하지 않는 요청은 명시적으로 거절한다.
- 후속 fusion: typed DOPRI–ROS–ARK stage, residual lifting, resolvent, Krylov, dense defect, phi source, causal chart, spatial, goal/constraint를 9개 grammar로 구성했다. 첫 wave는 12개 PROPOSED_UNBUILT이며 새로운 solver의 차수·속도·G0를 채택한 것이 아니다.
- 원 G0와 baseline/release 권한은 그대로다. production default와 공식 release는 이번에 변경하지 않았다.
- 게시 commit과 remote-readback/backup/cleanup의 최종 identity는 commit 이후 생성하는 /home/cosmosapjw/vigilode-preserved/20261204-coevolution/PUBLISHED_CLOSEOUT.json에 있다. 현재 보고서의 self-referential commit hash를 만들지 않는다.

## 읽을 순서와 권한

1. 이 파일, EVOLUTION_SSOT.json, AGENTS.md.
2. research/vigilode_evolution/20261204/REPORT_KO.md 및 RESULT.json.
3. design/KERNWEAVE_METHOD.md와 design/MODULE_CONSUMER_ABLATION_MAP.md.
4. docs/plans/2026-12-04-vigilode-evolution.md.
5. research/vigilode_evolution/wave01/{PREFLIGHT,PROPOSALS,TASKS}.json.
6. research/vigilode_evolution/HANDOFF_PROMPT_KO.txt.

원 RDI/DUAL/FRG의 정본·frozen hash·과거 실패·raw output을 보존한다. RDI의 Z1 실질 결과는 종료/후보 불채택이고, 역사적 EXECUTION_STATE.json은 Z1 READY를 담고 있다. 새 계보는 이 불일치를 명시하며 과거 파일을 덮어쓰거나 Z1을 임의 재실행하지 않는다.

새 수학 정의/implementation source가 변경되면 현재 seed pins를 몰래 갱신하지 않는다. 새 candidate source identity와 부모 recipe, 변경 사유, 실행 결과를 별도 기록하고 R10에서 freeze한다. source pin이 불일치하면 원인을 확인하고 범위가 다른 결과를 합치지 않는다.

## 완료한 P0의 증거

- 비용: research/vigilode_evolution/20261204/cost/{THEORY_COST.md,TRACEABILITY.json,RESULT.json,REPORT_KO.md}.
- 정확성: research/vigilode_evolution/20261204/accuracy/{THEORY_ACCURACY.md,RESULT.json,REPORT_KO.md,C9_REVIEW.md}.
- 최종 source에서 서로 다른 계약 사례 accuracy41개, cost9개가 통과했다. accuracy41은 마지막13개 및 같은 production source의28개를 합한 수이며 한 번의41-test run이라고 부르지 않는다.
- H08 최종 campaign80/80 호출 유효, lifecycle별15paired blocks, 별도 audit8개의 bit/work parity. 최종 preflight4를 더하면84 profile 호출이며 이전 preflight4는 보존하되 통계에 합치지 않는다.
- dense 제조해의 sampled accuracy 개선은 uniform/global theorem이 아니다. H08 개선은 이미 병목을 확인한 known-case diagnostic이다. 새 external solver campaign이나 fresh holdout은 이번 결과에 포함하지 않는다.
- 원 source/input/실행 binary와 실패·성공 로그는 최종 보존 script의 EXECUTION_INPUTS와 backup receipt가 지목한다.

## 유한 장기 연구 계약

최대6 waves, wave당12 proposals 및 최대3 native implementations. 각 wave는 R1–R10을 완료한 뒤 C1–C10으로 간다. wave boundary에서 scoped 결정과 재개 packet을 저장하고 멈춘다. 새 wave7이나 자동 무한 재귀는 없다.

native wall120초/메모리8GiB/attempt10,000, wave wall7,200초, build jobs합계4, numerical thread1. 준비 CLI는 native를 실행하지 않으므로 이 cap을 집행했다고 주장하지 않는다. 실제 local executor가 child process 및 solver attempt budget에 적용해야 한다. 같은 상태의 재시도는1회까지다.

| Wave | 중심 질문 | Grammar |
|---|---|---|
| W1 | 실제 mixed stage의 coupled order와 residual correction | TRI_GARK5, RESIDUAL_LIFT, KRYLOV_TRANSPORT |
| W2 | 원 연산자를 보존하는 shifted solve 비용 | SHIFTED_STRUCTURE, KRYLOV_TRANSPORT, PHI_SOURCE |
| W3 | dense/continuous accuracy와 source budget | DENSE_DEFECT, PHI_SOURCE, RESIDUAL_LIFT |
| W4 | causal chart·시간/공간 연산 결합 | SOURCE_SPATIAL, CAUSAL_CHART, SHIFTED_STRUCTURE |
| W5 | 실제 observable와 제약의 총비용 | GOAL_CONSTRAINT, DENSE_DEFECT, CAUSAL_CHART |
| W6 | 호환되는 생존 후보 결합 후 fresh confirmation | TRI_GARK5, RESIDUAL_LIFT, SHIFTED_STRUCTURE, DENSE_DEFECT |

전수 source catalog와26개 의미 그룹에서 후보 scope의 모든 관련 자산을 검토한다. 호환되지 않는 모듈도 이유를 기록한다. export/import나 source hash를 실제 native 소비로 세지 않는다. 각 소비는 함수·equation·runtime call·output 및 같은 계약의 module-on/off ablation에 연결한다.

원 G0: observed global order≥4.8, 보호된 순차 matrix-free RODAS 대비 same-error median wall speedup≥1.15, accepted step ratio≤1.2, depth≤8, fallback≤0.1, explicit Jacobian builds0, Newton0. 원 G0를 목표로 한 후보에는 이 결합 gate 전체가 필요하다. 다른 scope의 유용한 backend/accuracy 수리는 별도 채택한다.

## 두 하네스와 증거

연구 하네스1.0.0은 원 MathHarness0.3.0+rdi를 재사용하면서 equation/derivative/output/interior/cache/setup/split/norm을 포함한 완전한 비교 계약을 hash로 묶는다. 실제 observer clock과 primitive work, source/input/output, stale cache, same-error/full-cost의 출처를 지목한다. submitter가 허위 metadata를 만들지 않았음을 hash만으로 증명하지 않는다.

Mutation 하네스1.1.0은 내부 parameter recipe를 제안하고 선언된 inactive-parameter 동치만 제거한다. zero-sweep relaxation 및 영구적으로 재활용을 끈 GMRES bypass의 refresh는 비활성이다. 후자는 GCRO-DR recycle_dim=0이나 일시적으로 비어 있는 SharedBasis와 다르다. 실제 recipe-to-native 구현은 R9/C5의 의무다. 일반적인 프로그램 동치 판정기는 아니다.

성능, 독립 witness, harness change는 별도 ledger다. train에서 실제 matched native pair만 성능 선택에 반영한다. diagnostic/historical/holdout/censored/unsupported를 가짜0 reward로 입력하지 않는다. 현재 P0는 diagnostic이며 adaptive performance update0, budgeted native selection0이다.

Kernweave R74의 핵심 방법은 current-context matched observation, 독립 witness 분모, train/confirmation 분리, 정상 대조를 포함한 하네스 변경이다. 훈련 개선이 fresh aggregate에서 사라지면 baseline을 유지한다. 그 프로젝트의 검색 구조나 하드웨어 IR은 이식하지 않는다. 상세 provenance는 KERNWEAVE_METHOD.md에 있다.

공진화 변경은 실제 non-holdout 실패 → before/after source와 같은 input의 fault/normal output → 회귀 및 중복 확인 → versioned scoped 채택 순서다. 이번에는 zero-sweep alias를2→0개로 줄이고 실제 one-sweep proposal2개를 보존한 fixed panel을 실행했다. ADOPTABLE_SCOPED 한 건과 witness 한 건을 기록했으며 solver speedup claim은 없다.

## 실행 방법

현재 준비 상태 확인:
python3 -B tools/vigilode_evolution/local_handoff.py

프롬프트 출력:
python3 -B tools/vigilode_evolution/local_handoff.py --print-prompt

기존 권한 설정을 그대로 쓰는 interactive Codex 시작:
python3 -B tools/vigilode_evolution/local_handoff.py --launch

launcher의 --launch는 terminal에서 local 사용자가 실행한다. 이번 세션에서는 준비 확인만 했고 장기 agent process를 시작하지 않았다. wave01 packet은 이미 존재하므로 prepare를 같은 경로에 반복하지 않는다. 이후 선택한 wave만 새 디렉터리에 준비한다.

후속 후보가 없거나 proof/환경이 막히면 그 상태를 typed unresolved/blocked로 저장하고 가능한 다른 실제 수학·native 일을 수행한다. 실패를 숨기거나 G0를 낮추거나 검증 전 결론을 채택하지 않는다.
